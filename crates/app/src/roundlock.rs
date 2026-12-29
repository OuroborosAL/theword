//! 轮锁：带 owner 与有效期的租约锁（跨轮互斥）。
//!
//! 租约语义（逐项写死）：持有者 = 锁文件里存 `Lease { owner, expires_at_ms, ttl_ms }`，
//! owner 含 pid + owner token（pid 会被复用，单靠 pid 判不出原主）；有效期 = 租约有到期
//! 时刻，到期后锁视为陈旧；接管 = acquire 遇陈旧锁改写为新租约并取得锁（**不**报 `Held`）；
//! 续租 = 到期时刻后推，锁已被接管则 `Err(Lost)`；释放 = 只删「owner 仍是本 owner」的
//! 锁文件（不误删别人的锁），重复释放幂等。
//!
//! 锁文件首次取得：先把完整租约写入同目录临时档，再 `hard_link` 到锁路径（并发同抢只一方成功；
//! 读者不会看到空档或半写入）。不可读锁按陈旧锁走 `.takeover` 接管；崩溃残留的 `.takeover`
//! 在超过租约期限后可回收。

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use kernel::schema::port::Ledger;

/// 默认租约期限（毫秒）：取得锁时的默认期限。
pub use kernel::schema::tuning::DEFAULT_TTL_MS;

/// 轮锁的持有者身份：进程 pid + owner token（pid 会被复用，单靠 pid 判不出原主）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    /// 进程号。
    pub pid: u32,
    /// owner token（区分同 pid 的两次运行与不同进程）。
    pub token: String,
}

/// 轮锁的租约：owner + 到期时刻 + 期限。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    /// 持有者。
    pub owner: Owner,
    /// 租约到期时刻（UNIX 毫秒）。
    pub expires_at_ms: u64,
    /// 租约期限（毫秒）。
    pub ttl_ms: u64,
}

/// 轮锁句柄：持有一个已取得的租约；`Drop` 时幂等释放。
#[derive(Debug)]
pub struct Lock {
    /// 锁文件路径。
    pub path: PathBuf,
    /// 本句柄持有的租约。
    pub lease: Lease,
    /// 是否已释放。
    pub released: bool,
}

/// 轮锁错误面（三变体，按 §11.13.21 签名块）。
///
/// 口径：IO 面（读 / 写 / 解析）统一落 `Unreadable`——本件只有三个变体，不另立 IO 变体。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 锁被他人持有且租约未过期。
    #[error("round lock held by {holder} at {path}")]
    Held {
        /// 持有者进程号。
        holder: u32,
        /// 锁文件路径。
        path: PathBuf,
    },
    /// 锁文件不可读 / 不可写 / 不可解析。
    #[error("round lock unreadable: {path}")]
    Unreadable {
        /// 锁文件路径。
        path: PathBuf,
    },
    /// 租约已被别人接管或已过期（续租时）。
    #[error("round lock lease lost at {path}")]
    Lost {
        /// 锁文件路径。
        path: PathBuf,
    },
}

/// 陈旧锁接管的最大重试次数（应对并发竞争与接管后立即被释放）。
const TAKEOVER_MAX_ATTEMPTS: usize = 8;

/// 取得轮锁：不存在 → 原子发布本进程租约；存在且未过期 → `Err(Held)`；
/// 存在但已过期或不可读 → 通过同目录 `.takeover` 互斥令牌序列化接管（避免双进程 TOCTOU 覆盖）。
pub fn acquire_round_lock(path: &Path) -> Result<Lock, Error> {
    let lease = Lease {
        owner: current_owner(),
        expires_at_ms: now_ms().saturating_add(DEFAULT_TTL_MS),
        ttl_ms: DEFAULT_TTL_MS,
    };
    for _ in 0..TAKEOVER_MAX_ATTEMPTS {
        match publish_new_lease(path, &lease)? {
            true => {
                return Ok(Lock {
                    path: path.to_path_buf(),
                    lease,
                    released: false,
                });
            }
            false => {
                match read_lease(path) {
                    Ok(existing) if existing.expires_at_ms > now_ms() => {
                        return Err(Error::Held {
                            holder: existing.owner.pid,
                            path: path.to_path_buf(),
                        });
                    }
                    Ok(_) | Err(Error::Unreadable { .. }) => {}
                    Err(other) => return Err(other),
                }
                let takeover_path = takeover_claim_path(path);
                reclaim_leftover_takeover(&takeover_path);
                reclaim_orphan_lease_tmps(path);
                let _claim = match OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&takeover_path)
                {
                    Ok(mut file) => {
                        let _ = writeln!(file, "{}", std::process::id());
                        TakeoverClaim {
                            path: takeover_path,
                            _file: file,
                        }
                    }
                    Err(claim_err) if claim_err.kind() == std::io::ErrorKind::AlreadyExists => {
                        // 另一进程正在执行接管；重读锁状态（若已更新则为 Held）。
                        match read_lease(path) {
                            Ok(recheck) if recheck.expires_at_ms > now_ms() => {
                                return Err(Error::Held {
                                    holder: recheck.owner.pid,
                                    path: path.to_path_buf(),
                                });
                            }
                            Ok(_) | Err(Error::Unreadable { .. }) => {}
                            Err(other) => return Err(other),
                        }
                        reclaim_leftover_takeover(&takeover_path);
                        std::thread::yield_now();
                        continue;
                    }
                    Err(_) => {
                        return Err(Error::Unreadable {
                            path: path.to_path_buf(),
                        });
                    }
                };
                // 已持有接管互斥令牌：再次确认目标锁仍过期或不可读后再原子改写。
                match read_lease(path) {
                    Ok(current) if current.expires_at_ms > now_ms() => {
                        return Err(Error::Held {
                            holder: current.owner.pid,
                            path: path.to_path_buf(),
                        });
                    }
                    Ok(_) | Err(Error::Unreadable { .. }) => {
                        write_lease(path, &lease)?;
                        return Ok(Lock {
                            path: path.to_path_buf(),
                            lease,
                            released: false,
                        });
                    }
                    Err(other) => return Err(other),
                }
            }
        }
    }
    Err(Error::Unreadable {
        path: path.to_path_buf(),
    })
}

/// 首次取得：完整租约写入临时档后 `hard_link` 到锁路径。
///
/// 返回 `Ok(true)` 表示本进程抢到空位；`Ok(false)` 表示锁路径已存在。
fn publish_new_lease(path: &Path, lease: &Lease) -> Result<bool, Error> {
    let text = lease_text(path, lease)?;
    let tmp = lease_tmp_path(path);
    let write_tmp = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| Error::Unreadable {
                path: path.to_path_buf(),
            })?;
        file.write_all(text.as_bytes())
            .map_err(|_| Error::Unreadable {
                path: path.to_path_buf(),
            })?;
        file.sync_all().map_err(|_| Error::Unreadable {
            path: path.to_path_buf(),
        })?;
        Ok(())
    })();
    if let Err(err) = write_tmp {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => Err(Error::Unreadable {
            path: path.to_path_buf(),
        }),
    }
}

/// 首次发布用的同目录临时档路径。
fn lease_tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(format!(".{:x}.lease-tmp", now_nanos()));
    path.with_file_name(name)
}

/// 崩溃残留的 `.takeover`：过期、内容不可读、或写入的 pid 已退出，都可删。
fn reclaim_leftover_takeover(takeover_path: &Path) {
    let Ok(meta) = fs::metadata(takeover_path) else {
        return;
    };
    let expired = meta
        .modified()
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age.as_millis() >= u128::from(DEFAULT_TTL_MS));
    let owner_dead = fs::read_to_string(takeover_path)
        .ok()
        .and_then(|text| text.lines().next()?.trim().parse::<u32>().ok())
        .is_none_or(|pid| !pid_alive(pid));
    if expired || owner_dead {
        let _ = fs::remove_file(takeover_path);
    }
}

/// 清掉本锁路径旁崩溃残留的 `*.lease-tmp`。
fn reclaim_orphan_lease_tmps(lock_path: &Path) {
    let Some(dir) = lock_path.parent() else {
        return;
    };
    let Some(lock_name) = lock_path.file_name().and_then(|name| name.to_str()) else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(lock_name) && name.ends_with(".lease-tmp") {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(windows)]
    {
        let output = std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
            .output();
        match output {
            Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()),
            Err(_) => true,
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        true
    }
}

/// 接管互斥令牌路径（与目标锁同目录）。
fn takeover_claim_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(".takeover");
    path.with_file_name(name)
}

/// RAII 接管互斥令牌：`Drop` 时清理同目录 `.takeover` 文件。
struct TakeoverClaim {
    path: PathBuf,
    _file: fs::File,
}

impl Drop for TakeoverClaim {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// 续租：仅当 owner 仍是本 owner 且租约未过期时成功；已被接管 → `Err(Lost)`。
pub fn renew_round_lock(lock: &mut Lock) -> Result<(), Error> {
    if lock.released {
        return Err(Error::Lost {
            path: lock.path.clone(),
        });
    }
    let current = read_lease(&lock.path)?;
    if current.owner != lock.lease.owner || current.expires_at_ms <= now_ms() {
        return Err(Error::Lost {
            path: lock.path.clone(),
        });
    }
    let mut lease = lock.lease.clone();
    lease.expires_at_ms = now_ms().saturating_add(lock.lease.ttl_ms);
    write_lease(&lock.path, &lease)?;
    lock.lease = lease;
    Ok(())
}

/// 主动释放：仅当锁文件当前 owner 是本 owner 时删锁文件；重复释放幂等。
///
/// 锁已被别人接管时不删别人的锁文件（本进程此时已不持有锁，按幂等成功收口）。
pub fn release_round_lock(lock: &mut Lock) -> Result<(), Error> {
    if lock.released {
        return Ok(());
    }
    lock.released = true;
    match read_lease(&lock.path) {
        Ok(current) if current.owner == lock.lease.owner => {
            fs::remove_file(&lock.path).map_err(|_| Error::Unreadable {
                path: lock.path.clone(),
            })?;
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(Error::Unreadable { .. }) => Ok(()),
        Err(err) => Err(err),
    }
}

impl Drop for Lock {
    /// 幂等释放：仅当 `lease.owner` 仍是本 owner 时才删锁文件。
    fn drop(&mut self) {
        match release_round_lock(self) {
            Ok(()) => {}
            Err(_) => {
                // 释放失败（锁文件不可读）不在 Drop 里上报：Drop 无返回面；
                // 「不误删别人的锁文件」已由 release 内部保证。
            }
        }
    }
}

/// 本进程的 owner 身份：pid + owner token（token 含取时刻的纳秒数，同 pid 两次运行可区分）。
fn current_owner() -> Owner {
    let pid = std::process::id();
    let token = format!("{pid}-{:x}", now_nanos());
    Owner { pid, token }
}

/// 当前时刻（UNIX 毫秒）。
fn now_ms() -> u64 {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    u64::try_from(dur.as_millis()).unwrap_or(u64::MAX)
}

/// 当前时刻（UNIX 纳秒）。
fn now_nanos() -> u128 {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO);
    dur.as_nanos()
}

/// 读盘上的租约。
fn read_lease(path: &Path) -> Result<Lease, Error> {
    let raw = fs::read_to_string(path).map_err(|_| Error::Unreadable {
        path: path.to_path_buf(),
    })?;
    serde_json::from_str(&raw).map_err(|_| Error::Unreadable {
        path: path.to_path_buf(),
    })
}

/// 把租约写成 canonical JSON 文本。
fn lease_text(path: &Path, lease: &Lease) -> Result<String, Error> {
    let value = serde_json::to_value(lease).map_err(|_| Error::Unreadable {
        path: path.to_path_buf(),
    })?;
    kernel::schema::value::canonical_json(&value).map_err(|_| Error::Unreadable {
        path: path.to_path_buf(),
    })
}

/// 改写锁文件里的租约（接管 / 续租走这条）。
///
/// 走 L1 唯一原子写原语（`kernel::schema::fsio::atomic_write_text`），本件不造第二份原子写；
/// 残 tmp 的记账落本函数内的一份临时账本（decon 域的常设账本实例由编排层持有）。
fn write_lease(path: &Path, lease: &Lease) -> Result<(), Error> {
    let text = lease_text(path, lease)?;
    let mut sink = Ledger::new();
    kernel::schema::fsio::atomic_write_text(path, &text, true, &mut sink).map_err(|_| {
        Error::Unreadable {
            path: path.to_path_buf(),
        }
    })?;
    Ok(())
}
