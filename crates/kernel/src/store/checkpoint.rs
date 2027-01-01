//! 分区快照 + fork 代际：`meta.json` 五键、回合级指纹链、版本不符即拒。
//!
//! - crate 根 `Snap`：**分区快照面**（六变体：Corrupt / VersionMismatch / GenerationMismatch /
//!   Stale / PartitionNotRegistered / LoadFailed）。`load_latest` 与 `Registry::register` 的失败面
//!   在此：档面损坏走 `Snap::Corrupt`（载荷是 crate 根 `Why`），版本不符走
//!   `Snap::VersionMismatch`，代际不符走 `Snap::GenerationMismatch`，陈旧档走 `Snap::Stale`
//!   （**唯一可恢复**的一支），必集分区未注册走 `Snap::PartitionNotRegistered`，读档 IO 失败走
//!   `Snap::LoadFailed`。
//! - crate 根 `Error`：**流件 / 落盘面**。`Checkpointer::new` / `save` / `bump_generation` 的
//!   失败面在此：闸与落盘 IO 走 `Error::Fs`，契约校验走 `Error::Schema`。
//! - `Spec` 的取态 / 回填闭包用 crate 根 `Error`（调用方侧的通用失败面，规格 §3 `Spec` 类型面的
//!   `Error` 记法按 crate 根 `Error` 落笔）；`load_latest` 把闭包失败折进 `Snap`
//!   （见 [`snap_of_error`]）。
//!
//! 依赖方向：本模块只依赖本 crate 的 `fsio`（写盘与四闸唯一入口）、crate 根错误面与 L1
//! `kernel_schema`（`Checkpoint` / `Digest` / `PARTITIONS` / `canonical_json`），不反向依赖上层。

#![forbid(unsafe_code)]

use core::fmt::Write as _;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use crate::schema::consts::{PARTITIONS, SCHEMA_VERSION};
use crate::schema::model::{Checkpoint, Digest};
use crate::schema::port::Ledger;
use crate::schema::tuning::FIRST_GENERATION;
use crate::schema::value::canonical_json;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::store::{Error, Snap, Why};

/// `meta.json` 的档名（链头指针面，五键）。
const META_NAME: &str = "meta.json";

/// 快照档（八键的 L1 `Checkpoint`）的档名前缀。
const ARCHIVE_PREFIX: &str = "checkpoint-";

/// 快照档的档名后缀。
const ARCHIVE_SUFFIX: &str = ".json";

/// `meta.json` 的键面版本串（十进制串，与 L1 `SCHEMA_VERSION` 同值；不符即拒，不建迁移入口）。
///
/// 单一来源：写档时取 `SCHEMA_VERSION.to_string()`，读档时解析回 `i64` 与 `SCHEMA_VERSION` 比——
/// **不另立第二份手写版本字面量**。
fn meta_version() -> String {
    SCHEMA_VERSION.to_string()
}

/// 写进 L1 `Checkpoint` 八键面的生产者标识。
const PRODUCER: &str = "kernel_store.checkpoint";

/// `meta.json` 的键面：五键（`version` / `generation` / `created_wall` / `head_fingerprint` /
/// `prev_fingerprint`），由本 struct 的 serde 结构钉死——**不另立第二份手写键名清单**。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    /// 键面版本串（十进制串，与 L1 `SCHEMA_VERSION` 同值）。
    pub version: String,
    /// 代际号（fork 代；回退后由 `bump_generation` 推进）。
    pub generation: i64,
    /// 建档墙钟（ISO-8601 秒级串；墙钟读点唯一在 `fsio::now_iso8601`）。
    pub created_wall: String,
    /// 本档头指纹（链头）。
    pub head_fingerprint: Digest,
    /// 上一档头指纹（接上一快照的 `head_fingerprint`）。
    pub prev_fingerprint: Digest,
}

/// 一个分区的取态 / 回填两面（注册表项）。
pub struct Spec<S> {
    /// 分区名（L1 `PARTITIONS` 闭集成员）。
    pub name: &'static str,
    /// 取态面：把聚合体的这一分区取成 JSON 值。
    #[expect(
        clippy::type_complexity,
        reason = "规格 §3 checkpoint.rs 类型面逐字钉死该字段类型（Box<dyn Fn(&S) -> Result<Value, Error> + Send + Sync>），拆成类型别名即偏离规格字面"
    )]
    pub to_state: Box<dyn Fn(&S) -> Result<Value, Error> + Send + Sync>,
    /// 回填面：把 JSON 值写回聚合体的这一分区。
    ///
    /// 同上：类型面逐字取自规格，不拆别名。
    #[expect(
        clippy::type_complexity,
        reason = "规格 §3 checkpoint.rs 类型面逐字钉死该字段类型（Box<dyn Fn(&mut S, Value) -> Result<(), Error> + Send + Sync>），拆成类型别名即偏离规格字面"
    )]
    pub from_state: Box<dyn Fn(&mut S, Value) -> Result<(), Error> + Send + Sync>,
}

impl<S> fmt::Debug for Spec<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Spec").field("name", &self.name).finish()
    }
}

/// 分区注册表（进程内单源；分区名闭集取 L1 的 `crate::schema::consts::PARTITIONS`）。
pub struct Registry<S> {
    specs: BTreeMap<&'static str, Spec<S>>,
}

impl<S> Registry<S> {
    /// 空注册表。
    ///
    /// 规格 §3 只列了 `register` / `names` 两个方法面，未给构造面；本件按「字段面未定的部分
    /// 用最小实现」补一个空表构造入口（等价于 `Default`）。
    #[must_use]
    pub fn new() -> Self {
        Registry {
            specs: BTreeMap::new(),
        }
    }

    /// 注册一个分区：重名 / 未在 L1 分区闭集内 → `Err(Snap::PartitionNotRegistered { .. })`。
    pub fn register(&mut self, spec: Spec<S>) -> Result<(), Snap> {
        let name = spec.name;
        if !PARTITIONS.contains(&name) {
            return Err(Snap::PartitionNotRegistered { name });
        }
        if self.specs.keys().any(|k| *k == name) {
            return Err(Snap::PartitionNotRegistered { name });
        }
        self.specs.insert(name, spec);
        Ok(())
    }

    /// 已注册分区名（按名排序的回填序）。
    #[must_use]
    pub fn names(&self) -> Vec<&'static str> {
        self.specs.keys().copied().collect()
    }
}

impl<S> Default for Registry<S> {
    fn default() -> Self {
        Registry::new()
    }
}

impl<S> fmt::Debug for Registry<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("names", &self.names())
            .finish()
    }
}

/// 载入报告。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// 载入的快照档路径。
    pub path: PathBuf,
    /// 档的代际号。
    pub generation: i64,
    /// 档的回合号。
    pub round_no: i64,
    /// 已回填的分区名（按名排序）。
    pub partitions_loaded: Vec<&'static str>,
    /// 需要回放的起点。
    pub replay_needed_from: Option<i64>,
    /// 非致命的告警（册里有分区而档里缺等）。
    pub warnings: Vec<String>,
}

/// 分区快照器：三字段（`registry` / `dir` / `generation`）。
pub struct Checkpointer<S> {
    registry: Registry<S>,
    dir: PathBuf,
    generation: i64,
}

impl<S> fmt::Debug for Checkpointer<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checkpointer")
            .field("registry", &self.registry)
            .field("dir", &self.dir)
            .field("generation", &self.generation)
            .finish()
    }
}

/// 回合级指纹：`SHA-256(canonical_json({round_no, next_aid, next_eid, created_wall}))`。
///
/// 摘要一律走 L1 的 `crate::schema::model::Digest`（**禁自建第二份摘要实现**、禁引 `sha2`
/// crate 自算）；字节序一律走 L1 的 `crate::schema::value::canonical_json`。
#[must_use]
pub fn fingerprint(round_no: i64, next_aid: i64, next_eid: i64, created_wall: &str) -> Digest {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "created_wall".to_string(),
        Value::String(created_wall.to_string()),
    );
    obj.insert("next_aid".to_string(), Value::from(next_aid));
    obj.insert("next_eid".to_string(), Value::from(next_eid));
    obj.insert("round_no".to_string(), Value::from(round_no));
    match canonical_json(&Value::Object(obj)) {
        Ok(text) => Digest::of_text(&text),
        // 值面只有 i64 与字符串，canonical_json 的浮点闸不可达；此处给出确定性兜底，不 panic。
        Err(_) => {
            let mut buf = String::with_capacity(64);
            let _ = write!(buf, "{round_no}:{next_aid}:{next_eid}:{created_wall}");
            Digest::of_text(&buf)
        }
    }
}

/// 含分区内容指纹的回合级指纹：在基础元数据之外绑入 `partitions` 的 canonical JSON 摘要，
/// 确保同秒同回合号下内容不同的快照不会撞指纹。
fn fingerprint_with_partitions(
    round_no: i64,
    next_aid: i64,
    next_eid: i64,
    created_wall: &str,
    partitions: &BTreeMap<String, Value>,
) -> Digest {
    let mut obj = serde_json::Map::new();
    obj.insert(
        "created_wall".to_string(),
        Value::String(created_wall.to_string()),
    );
    obj.insert("next_aid".to_string(), Value::from(next_aid));
    obj.insert("next_eid".to_string(), Value::from(next_eid));
    obj.insert(
        "partitions".to_string(),
        Value::Object(
            partitions
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
        ),
    );
    obj.insert("round_no".to_string(), Value::from(round_no));
    match canonical_json(&Value::Object(obj)) {
        Ok(text) => Digest::of_text(&text),
        Err(_) => fingerprint(round_no, next_aid, next_eid, created_wall),
    }
}

impl<S> Checkpointer<S> {
    /// 建册：目录过路径闸；读回 `meta.json`（缺则建，键集越界即 `Err`）。
    ///
    /// 目录必须过 `fsio` 的四闸（相对路径、realpath 不越出当前工作目录），闸失败面经
    /// `Error::Schema` 出面（路径拒收是契约校验面）。`meta.json` 的键面越界（多喂一个键）
    /// 即 `Err(Error::Schema(..))`。
    pub fn new(registry: Registry<S>, dir: PathBuf) -> Result<Checkpointer<S>, Error> {
        let dir = crate::store::fsio::safe_dir(&dir)?;
        std::fs::create_dir_all(&dir).map_err(|source| Error::Fs(fsio_io(&dir, source)))?;
        let meta_path = dir.join(META_NAME);
        let generation = match std::fs::read_to_string(&meta_path) {
            Ok(text) => parse_meta(&meta_path, &text)?.generation,
            Err(source) if source.kind() == io::ErrorKind::NotFound => {
                let meta = Meta {
                    version: meta_version(),
                    generation: FIRST_GENERATION,
                    created_wall: crate::store::fsio::now_iso8601(),
                    head_fingerprint: genesis(),
                    prev_fingerprint: genesis(),
                };
                write_meta(&dir, &meta)?;
                meta.generation
            }
            Err(source) => return Err(Error::Fs(fsio_io(&meta_path, source))),
        };
        Ok(Checkpointer {
            registry,
            dir,
            generation,
        })
    }

    /// 存一份快照：逐分区取态 → 组装 L1 `Checkpoint`（8 键）→ 算指纹 → 落盘。
    ///
    /// 返回写入的档路径。落盘 IO 失败经 crate 根 `Error::Fs` 出面；取态闭包失败原样出面。
    /// 本方法以 `(next_aid = 0, next_eid = 0)` 计算指纹；需绑定真实流件水位请用 [`Checkpointer::save_with_watermarks`]。
    pub fn save(&mut self, source: &S, round_no: i64) -> Result<PathBuf, Error> {
        self.save_with_watermarks(source, round_no, 0, 0)
    }

    /// 存一份绑定真实流件水位 `(next_aid, next_eid)` 的快照。
    ///
    /// 注意：`Meta`（5 键）与 `Checkpoint`（8 键）线形契约保持冻结，故水位通过
    /// `head_fingerprint` 密码学绑定，不扩展额外 JSON 键。
    pub fn save_with_watermarks(
        &mut self,
        source: &S,
        round_no: i64,
        next_aid: i64,
        next_eid: i64,
    ) -> Result<PathBuf, Error> {
        let mut partitions = BTreeMap::new();
        for (name, spec) in &self.registry.specs {
            let value = (spec.to_state)(source)?;
            partitions.insert((*name).to_string(), value);
        }
        let created_wall = crate::store::fsio::now_iso8601();
        let prev_fingerprint = self.head_of_chain()?;
        let head_fingerprint =
            fingerprint_with_partitions(round_no, next_aid, next_eid, &created_wall, &partitions);
        let checkpoint = Checkpoint {
            version: SCHEMA_VERSION,
            producer: PRODUCER.to_string(),
            generation: self.generation,
            round_no,
            created_wall: created_wall.clone(),
            partitions,
            head_fingerprint,
            prev_fingerprint,
        };
        checkpoint.validate().map_err(Error::Schema)?;
        let value = serde_json::to_value(&checkpoint)
            .map_err(|e| Error::Schema(crate::schema::error::Error(e.to_string())))?;
        let text = canonical_json(&value).map_err(Error::Schema)?;
        let name = archive_name(self.generation, round_no);
        let path = crate::store::fsio::contained(&self.dir, &name)?;
        let mut sink = Ledger::new();
        crate::store::fsio::write_text(&path, &text, true, &mut sink)?;
        let meta = Meta {
            version: meta_version(),
            generation: self.generation,
            created_wall,
            head_fingerprint,
            prev_fingerprint,
        };
        write_meta(&self.dir, &meta)?;
        Ok(path)
    }

    /// 取最新一份快照并回填：闸序全过才碰 `source`（全过才动世界，零半载）。
    ///
    /// 闸序：① `meta.json` 可解析且键面合规 → ② 键面版本相符 → ③ 最新档可解析且八键合规 →
    /// ④ 档版本相符 → ⑤ 档分区键 ⊆ L1 闭集 → ⑥ `meta.json` 与档面对账（代际 / 墙钟 / 两枚
    /// 指纹）→ ⑦ 代际闸（`expect_generation` 与陈旧闸）→ ⑧ 必集分区在册闸 → ⑨ 回填。
    pub fn load_latest(
        &mut self,
        source: &mut S,
        expect_generation: Option<i64>,
    ) -> Result<Report, Snap> {
        let meta_path = self.dir.join(META_NAME);
        let meta_text = read_text(&meta_path)?;
        let meta = parse_meta_snap(&meta_path, &meta_text)?;
        // `meta.json` 的版本串是十进制串（与 L1 `SCHEMA_VERSION` 同值）；不是十进制即键面不合。
        let Some(found_version) = meta.version.parse::<i64>().ok() else {
            return Err(Snap::Corrupt {
                path: meta_path.clone(),
                why: Why::HeaderRejected,
            });
        };
        if found_version != SCHEMA_VERSION {
            return Err(Snap::VersionMismatch {
                got: found_version,
                want: SCHEMA_VERSION,
            });
        }
        let mut archives = list_archives(&self.dir)?;
        let Some(latest) = archives.pop() else {
            return Err(Snap::LoadFailed {
                path: meta_path.clone(),
                source: io::Error::new(io::ErrorKind::NotFound, "档目录内没有快照档"),
            });
        };
        let mut orphan_warning: Option<String> = None;
        let (archive, checkpoint) = match read_and_check_archive(&latest, &meta, &meta_path) {
            Ok(cp) => (latest, cp),
            Err(latest_err) => {
                // 若崩溃落在「新档已落盘、meta.json 尚未切换」窗口，允许回退到与 meta 精确对账的上一份已提交档。
                // 若没有任何档与 meta 对账（例如 meta 被篡改），仍 fail-closed 返回 latest_err。
                let mut matched = None;
                while let Some(candidate) = archives.pop() {
                    if let Ok(cp) = read_and_check_archive(&candidate, &meta, &meta_path) {
                        let mut note = String::with_capacity(64);
                        let _ = write!(
                            note,
                            "忽略未提交的孤立快照档：{}（回退至已提交档 {}）",
                            latest.path.display(),
                            candidate.path.display()
                        );
                        orphan_warning = Some(note);
                        matched = Some((candidate, cp));
                        break;
                    }
                }
                match matched {
                    Some(pair) => pair,
                    None => return Err(latest_err),
                }
            }
        };
        let path = archive.path.clone();
        if let Some(want) = expect_generation
            && checkpoint.generation != want
        {
            return Err(Snap::GenerationMismatch {
                got: checkpoint.generation,
                want,
            });
        }
        if checkpoint.generation < self.generation {
            return Err(Snap::Stale {
                got: checkpoint.generation,
                want: self.generation,
            });
        }
        // 闸：档里的分区必须都在册（否则无法回填）——未注册即拒。
        if let Some(name) = self.unregistered(&checkpoint.partitions) {
            return Err(Snap::PartitionNotRegistered { name });
        }

        // 闸全过，才动世界。
        let mut partitions_loaded = Vec::new();
        let mut warnings = Vec::new();
        if let Some(note) = orphan_warning {
            warnings.push(note);
        }
        for (name, spec) in &self.registry.specs {
            let Some(value) = checkpoint.partitions.get(*name) else {
                let mut note = String::with_capacity(32);
                let _ = write!(note, "档内缺分区：{name}");
                warnings.push(note);
                continue;
            };
            (spec.from_state)(&mut *source, value.clone()).map_err(|e| snap_of_error(&path, e))?;
            partitions_loaded.push(*name);
        }
        Ok(Report {
            path,
            generation: archive.generation,
            round_no: archive.round_no,
            partitions_loaded,
            replay_needed_from: None,
            warnings,
        })
    }

    /// 代际号推进（回退后由引擎调用），返回新代际。
    ///
    /// 代际只随下一次 `save` 落盘（`meta.json` 与档面同步更新），本方法不单独落盘——故
    /// `meta.json` 的代际恒等于最新档的代际，两者的对账闸（`load_latest` 第 ⑥ 步）恒成立。
    pub fn bump_generation(&mut self) -> Result<i64, Error> {
        let next = self.generation.checked_add(1).ok_or_else(|| {
            Error::Schema(crate::schema::error::Error(
                "checkpoint generation overflow".to_string(),
            ))
        })?;
        self.generation = next;
        Ok(next)
    }

    /// 校验当前 `meta.json` 指向的最新已提交快照是否与给定 `(round_no, next_aid, next_eid)` 一致。
    ///
    /// 返回 `Ok(true)` 表示 `head_fingerprint` 精确匹配；`Ok(false)` 表示水位不匹配
    /// （如崩溃后流件超前于快照，调用方应触发重放或审计）。
    pub fn verify_head_watermarks(
        &self,
        round_no: i64,
        next_aid: i64,
        next_eid: i64,
    ) -> Result<bool, Snap> {
        let meta_path = self.dir.join(META_NAME);
        let meta_text = read_text(&meta_path)?;
        let meta = parse_meta_snap(&meta_path, &meta_text)?;
        let mut archives = list_archives(&self.dir)?;
        while let Some(candidate) = archives.pop() {
            if let Ok(cp) = read_and_check_archive(&candidate, &meta, &meta_path) {
                let want = fingerprint_with_partitions(
                    round_no,
                    next_aid,
                    next_eid,
                    &cp.created_wall,
                    &cp.partitions,
                );
                return Ok(cp.head_fingerprint == want);
            }
        }
        Err(Snap::LoadFailed {
            path: meta_path,
            source: io::Error::new(io::ErrorKind::NotFound, "未找到与 meta.json 匹配的快照档"),
        })
    }

    /// 滚动保留最近 `keep` 份快照档，返回实际删除的份数。
    ///
    /// `keep == 0` 拒收（`Err(Error::Schema)`）；只操作匹配 `checkpoint-<gen>-<round>.json`
    /// 的快照档，绝不误删 `meta.json` 或其他非快照文件，也不删除当前 `meta.json` 指向的已提交档。
    pub fn prune_keep(&mut self, keep: usize) -> Result<usize, Error> {
        if keep == 0 {
            return Err(Error::Schema(crate::schema::error::Error(
                "checkpoint prune_keep: keep 必须 >= 1".to_string(),
            )));
        }
        let archives = list_archives(&self.dir).map_err(|err| match err {
            Snap::LoadFailed { path, source } => Error::Fs(fsio_io(&path, source)),
            other => Error::Schema(crate::schema::error::Error(other.to_string())),
        })?;
        if archives.len() <= keep {
            return Ok(0);
        }
        let meta_path = self.dir.join(META_NAME);
        let committed_meta = match std::fs::read_to_string(&meta_path) {
            Ok(text) => Some(parse_meta(&meta_path, &text)?),
            Err(source) if source.kind() == io::ErrorKind::NotFound => None,
            Err(source) => return Err(Error::Fs(fsio_io(&meta_path, source))),
        };
        let to_drop = archives.len() - keep;
        let mut removed = 0usize;
        for archive in archives.into_iter().take(to_drop) {
            if let Some(meta) = &committed_meta
                && let Ok(cp) = read_checkpoint(&archive.path)
                && cp.generation == meta.generation
                && cp.created_wall == meta.created_wall
                && cp.head_fingerprint == meta.head_fingerprint
                && cp.prev_fingerprint == meta.prev_fingerprint
            {
                // 永不删除 `meta.json` 当前指向的已提交档。
                continue;
            }
            std::fs::remove_file(&archive.path)
                .map_err(|source| Error::Fs(fsio_io(&archive.path, source)))?;
            if let Some(name) = archive.path.file_name().and_then(|n| n.to_str()) {
                for sidecar in [
                    format!("{name}.state.json"),
                    format!("{name}.cut.json"),
                    format!("{name}.cost.jsonl"),
                    format!("{name}.degrade.jsonl"),
                ] {
                    let path = archive.path.with_file_name(sidecar);
                    if path.is_file() {
                        let _ = std::fs::remove_file(&path);
                    }
                }
            }
            removed += 1;
        }
        Ok(removed)
    }

    /// 链头指纹：上一份快照的 `head_fingerprint`（链首取 genesis 值）。
    fn head_of_chain(&self) -> Result<Digest, Error> {
        let meta_path = self.dir.join(META_NAME);
        match std::fs::read_to_string(&meta_path) {
            Ok(text) => Ok(parse_meta(&meta_path, &text)?.head_fingerprint),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(genesis()),
            Err(source) => Err(Error::Fs(fsio_io(&meta_path, source))),
        }
    }

    /// 档里有而册里没注册的分区名（无则 `None`）。
    ///
    /// 档的键集已由 L1 的 `Checkpoint::validate` 收进 `PARTITIONS` 闭集，故此处只需在闭集里
    /// 找回 `'static` 名——**不另立第二份分区名表**。
    fn unregistered(&self, partitions: &BTreeMap<String, Value>) -> Option<&'static str> {
        for name in partitions.keys() {
            if self.registry.specs.contains_key(name.as_str()) {
                continue;
            }
            // `Checkpoint::validate` 已把键集收进 `PARTITIONS`，故闭集里必能找到；
            // 找不到就跳过（不 panic），由调用方的 validate 闸先出面。
            let Some(found) = PARTITIONS.iter().copied().find(|p| *p == name.as_str()) else {
                continue;
            };
            return Some(found);
        }
        None
    }
}

/// 快照档（八键的 L1 `Checkpoint`）在目录里的定位。
#[derive(Clone, Debug)]
struct Archive {
    generation: i64,
    round_no: i64,
    path: PathBuf,
}

/// 链首前驱：空字节摘要（首个快照的 `prev_fingerprint` 取此值）。
fn genesis() -> Digest {
    Digest::of_bytes(&[])
}

/// 快照档名：`checkpoint-{generation}-{round_no}.json`。
fn archive_name(generation: i64, round_no: i64) -> String {
    let mut name = String::with_capacity(32);
    let _ = write!(
        name,
        "{prefix}{generation}-{round_no}{suffix}",
        prefix = ARCHIVE_PREFIX,
        suffix = ARCHIVE_SUFFIX
    );
    name
}

/// 写 `meta.json`（canonical 字节序 + 原子写；路径过 `fsio::contained` 的组合闸）。
fn write_meta(dir: &Path, meta: &Meta) -> Result<(), Error> {
    let path = crate::store::fsio::contained(dir, META_NAME)?;
    let value = serde_json::to_value(meta)
        .map_err(|e| Error::Schema(crate::schema::error::Error(e.to_string())))?;
    let text = canonical_json(&value).map_err(Error::Schema)?;
    let mut sink = Ledger::new();
    crate::store::fsio::write_text(&path, &text, true, &mut sink)
}

/// 读 `meta.json` 并校键面（建册面：契约校验失败走 crate 根 `Error::Schema`）。
fn parse_meta(path: &Path, text: &str) -> Result<Meta, Error> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| Error::Schema(crate::schema::error::Error(e.to_string())))?;
    if !value.is_object() {
        let mut reason = String::with_capacity(32);
        let _ = write!(reason, "meta.json 不是对象：{}", path.display());
        return Err(Error::Schema(crate::schema::error::Error(reason)));
    }
    serde_json::from_value::<Meta>(value)
        .map_err(|e| Error::Schema(crate::schema::error::Error(e.to_string())))
}

/// 读 `meta.json` 并校键面（载入面：档面损坏走 `Snap::Corrupt`）。
fn parse_meta_snap(path: &Path, text: &str) -> Result<Meta, Snap> {
    let value: Value = serde_json::from_str(text).map_err(|_| Snap::Corrupt {
        path: path.to_path_buf(),
        why: Why::NotJson,
    })?;
    if !value.is_object() {
        return Err(Snap::Corrupt {
            path: path.to_path_buf(),
            why: Why::NotObject,
        });
    }
    serde_json::from_value::<Meta>(value).map_err(|_| Snap::Corrupt {
        path: path.to_path_buf(),
        why: Why::HeaderRejected,
    })
}

/// 读取并校验单份快照档与 `meta.json` 的对账关系。
fn read_and_check_archive(
    archive: &Archive,
    meta: &Meta,
    meta_path: &Path,
) -> Result<Checkpoint, Snap> {
    let checkpoint = read_checkpoint(&archive.path)?;
    if checkpoint.version != SCHEMA_VERSION {
        return Err(Snap::VersionMismatch {
            got: checkpoint.version,
            want: SCHEMA_VERSION,
        });
    }
    if checkpoint.validate().is_err() {
        return Err(Snap::Corrupt {
            path: archive.path.clone(),
            why: Why::HeaderRejected,
        });
    }
    if checkpoint.generation != meta.generation
        || checkpoint.created_wall != meta.created_wall
        || checkpoint.head_fingerprint != meta.head_fingerprint
        || checkpoint.prev_fingerprint != meta.prev_fingerprint
    {
        return Err(Snap::Corrupt {
            path: meta_path.to_path_buf(),
            why: Why::HeaderRejected,
        });
    }
    Ok(checkpoint)
}

/// 读快照档并校八键面。
fn read_checkpoint(path: &Path) -> Result<Checkpoint, Snap> {
    let text = read_text(path)?;
    let value: Value = serde_json::from_str(&text).map_err(|_| Snap::Corrupt {
        path: path.to_path_buf(),
        why: Why::NotJson,
    })?;
    if !value.is_object() {
        return Err(Snap::Corrupt {
            path: path.to_path_buf(),
            why: Why::NotObject,
        });
    }
    serde_json::from_value::<Checkpoint>(value).map_err(|_| Snap::Corrupt {
        path: path.to_path_buf(),
        why: Why::HeaderRejected,
    })
}

/// 读文件（IO 失败面：`Snap::LoadFailed`）。
fn read_text(path: &Path) -> Result<String, Snap> {
    std::fs::read_to_string(path).map_err(|source| Snap::LoadFailed {
        path: path.to_path_buf(),
        source,
    })
}

/// 列目录里的快照档（按代际、回合升序；非快照档名忽略）。
fn list_archives(dir: &Path) -> Result<Vec<Archive>, Snap> {
    let entries = std::fs::read_dir(dir).map_err(|source| Snap::LoadFailed {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| Snap::LoadFailed {
            path: dir.to_path_buf(),
            source,
        })?;
        let raw = entry.file_name();
        let Some(raw) = raw.to_str() else {
            continue;
        };
        let Some(rest) = raw
            .strip_prefix(ARCHIVE_PREFIX)
            .and_then(|rest| rest.strip_suffix(ARCHIVE_SUFFIX))
        else {
            continue;
        };
        let Some((generation, round_no)) = rest.split_once('-') else {
            continue;
        };
        let (Ok(generation), Ok(round_no)) = (generation.parse::<i64>(), round_no.parse::<i64>())
        else {
            continue;
        };
        out.push(Archive {
            generation,
            round_no,
            path: entry.path(),
        });
    }
    out.sort_by_key(|a| (a.generation, a.round_no));
    Ok(out)
}

/// crate 根 `Error` 的 IO 载荷（`crate::schema::fsio::Error::Io`）。
fn fsio_io(path: &Path, source: io::Error) -> crate::schema::fsio::Error {
    crate::schema::fsio::Error::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// 快照面失败的折面（crate 根 `Error` → `Snap`）。
///
/// `Error::Fs` 的 IO 载荷折进 `Snap::LoadFailed`；其余（契约校验等）折进
/// `Snap::Corrupt`（`Why::HeaderRejected`）。
fn snap_of_error(path: &Path, error: Error) -> Snap {
    match error {
        Error::Fs(crate::schema::fsio::Error::Io { path, source }) => {
            Snap::LoadFailed { path, source }
        }
        _ => Snap::Corrupt {
            path: path.to_path_buf(),
            why: Why::HeaderRejected,
        },
    }
}
