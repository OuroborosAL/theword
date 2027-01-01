//! 确定性 Record-and-Replay 录制回放器（支撑无 GPU 回归压测）。
//!
//! - [`CassetteMode`]：`Off` / `Record` / `Replay` 三态；
//! - [`CassetteEntry`]：带顺序号与请求哈希的 JSONL 记录项；
//! - [`Cassette`]：线程安全内存录制/回放，支持 [`Cassette::save_jsonl`] 与
//!   [`Cassette::load_jsonl`] 落盘/加载；
//! - [`hash_request`]：确定性 64 位 FNV-1a 哈希，零新增依赖。

use std::fmt::Write as _;
use std::fs::File;
use std::io::{BufRead, BufReader, Write as _};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

/// 录制回放模式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CassetteMode {
    /// 关闭（直通真实请求）。
    #[default]
    Off,
    /// 录制模式（按顺序追加记录）。
    Record,
    /// 回放模式（严格按顺序与请求哈希匹配）。
    Replay,
}

/// 单条 JSONL 录制项。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CassetteEntry {
    /// 顺序号（从 0 起）。
    pub index: u64,
    /// 请求确定性哈希（由 [`hash_request`] 生成）。
    pub request_hash: String,
    /// 成功响应文本（与 `error` 互斥）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// 失败错误信息（与 `reply` 互斥）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// 录制回放错误面。
#[derive(Debug, thiserror::Error)]
pub enum CassetteError {
    /// 文件读写失败。
    #[error("cassette I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// JSONL 解析失败。
    #[error("cassette JSON error at line {line}: {message}")]
    Json {
        /// 物理行号（从 1 起）。
        line: usize,
        /// 错误详情。
        message: String,
    },
    /// 当前模式不允许该操作。
    #[error("cassette wrong mode: expected {expected:?}, got {actual:?}")]
    WrongMode {
        /// 期望模式。
        expected: CassetteMode,
        /// 实际模式。
        actual: CassetteMode,
    },
    /// 回放记录已耗尽。
    #[error("cassette exhausted at index {index} for request hash {expected_hash}")]
    Exhausted {
        /// 当前游标序号。
        index: u64,
        /// 本次请求哈希。
        expected_hash: String,
    },
    /// 回放请求哈希与录制项不匹配（错位或提示词漂移）。
    #[error("cassette hash mismatch at index {index}: expected {expected}, got {actual}")]
    HashMismatch {
        /// 当前游标序号。
        index: u64,
        /// 录制项哈希。
        expected: String,
        /// 本次请求哈希。
        actual: String,
    },
}

/// 会改变回包、因而必须进入磁带哈希的线上身份。
///
/// `captured == false` 表示未从客户端捕获：哈希退回 `Request.model`，且
/// `reasoning_effort` / `seed` 按缺席处理。`captured == true` 时三项以本结构为准
/// （`model == None` 仍退回 `Request.model`）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireIdentity {
    /// 覆盖后的模型名；`None` 表示使用请求里的 `model`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// 线上 `reasoning_effort`；省略该字段时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning_effort: Option<String>,
    /// 线上采样 `seed`；省略该字段时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// 是否已从客户端捕获身份（捕获后 effort/seed 以本结构为准）。
    #[serde(default)]
    pub captured: bool,
}

/// 将请求字段与线上身份编成确定性文本后做 [`hash_request`]。
#[must_use]
pub fn hash_wire_request(
    model: &str,
    kind: &str,
    system: &str,
    user: &str,
    schema_json: Option<&str>,
    temperature: f64,
    reasoning_effort: Option<&str>,
    seed: Option<u64>,
) -> String {
    let payload = serde_json::json!({
        "model": model,
        "kind": kind,
        "system": system,
        "user": user,
        "schema_json": schema_json,
        "temperature": temperature,
        "reasoning_effort": reasoning_effort,
        "seed": seed,
    });
    let text = serde_json::to_string(&payload).unwrap_or_default();
    hash_request(&text)
}

/// 确定性 64 位 FNV-1a 请求哈希（16 位小写十六进制，零外部依赖）。
#[must_use]
pub fn hash_request(text: &str) -> String {
    const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;

    let mut hash = FNV_OFFSET_BASIS;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    let mut out = String::with_capacity(16);
    let _ = write!(out, "{hash:016x}");
    out
}

#[derive(Debug)]
struct CassetteInner {
    mode: CassetteMode,
    entries: Vec<CassetteEntry>,
    cursor: usize,
    wire: WireIdentity,
}

/// JSONL 首行：捕获到的线上身份（旧磁带无此行，按未捕获处理）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct WireHeader {
    rec: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed: Option<u64>,
    #[serde(default)]
    captured: bool,
}

impl WireHeader {
    fn from_identity(wire: &WireIdentity) -> Self {
        Self {
            rec: String::from("cassette.wire"),
            model: wire.model.clone(),
            reasoning_effort: wire.reasoning_effort.clone(),
            seed: wire.seed,
            captured: wire.captured,
        }
    }

    fn into_identity(self) -> WireIdentity {
        WireIdentity {
            model: self.model,
            reasoning_effort: self.reasoning_effort,
            seed: self.seed,
            captured: self.captured,
        }
    }
}

/// 线程安全内存录制回放器。
#[derive(Clone, Debug)]
pub struct Cassette {
    inner: Arc<Mutex<CassetteInner>>,
}

impl Cassette {
    /// 以指定模式创建空录制回放器。
    #[must_use]
    pub fn new(mode: CassetteMode) -> Self {
        Self {
            inner: Arc::new(Mutex::new(CassetteInner {
                mode,
                entries: Vec::new(),
                cursor: 0,
                wire: WireIdentity::default(),
            })),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CassetteInner> {
        match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    /// 当前模式。
    #[must_use]
    pub fn mode(&self) -> CassetteMode {
        self.lock().mode
    }

    /// 已录制或已加载条目数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    /// 是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lock().entries.is_empty()
    }

    /// 当前回放游标。
    #[must_use]
    pub fn cursor(&self) -> usize {
        self.lock().cursor
    }

    /// 写入会进入请求哈希的线上身份（模型覆盖 / reasoning_effort / seed）。
    pub fn set_wire_identity(&self, wire: WireIdentity) {
        self.lock().wire = wire;
    }

    /// 当前线上身份快照。
    #[must_use]
    pub fn wire_identity(&self) -> WireIdentity {
        self.lock().wire.clone()
    }

    /// 返回所有条目的克隆快照。
    #[must_use]
    pub fn entries(&self) -> Vec<CassetteEntry> {
        self.lock().entries.clone()
    }

    /// 录制一条成功响应，返回分配的顺序号。
    pub fn record_reply(
        &self,
        request_hash: impl Into<String>,
        reply: impl Into<String>,
    ) -> Result<u64, CassetteError> {
        self.record(request_hash, Ok(reply.into()))
    }

    /// 录制一条失败响应，返回分配的顺序号。
    pub fn record_error(
        &self,
        request_hash: impl Into<String>,
        error: impl Into<String>,
    ) -> Result<u64, CassetteError> {
        self.record(request_hash, Err(error.into()))
    }

    /// 录制一条请求结局（`Ok(reply)` 或 `Err(error)`），返回分配的顺序号。
    pub fn record(
        &self,
        request_hash: impl Into<String>,
        outcome: Result<String, String>,
    ) -> Result<u64, CassetteError> {
        let mut inner = self.lock();
        if inner.mode != CassetteMode::Record {
            return Err(CassetteError::WrongMode {
                expected: CassetteMode::Record,
                actual: inner.mode,
            });
        }
        let index = u64::try_from(inner.entries.len()).unwrap_or(u64::MAX);
        let (reply, error) = match outcome {
            Ok(text) => (Some(text), None),
            Err(err) => (None, Some(err)),
        };
        inner.entries.push(CassetteEntry {
            index,
            request_hash: request_hash.into(),
            reply,
            error,
        });
        Ok(index)
    }

    /// 按顺序回放下一条记录：严格校验请求哈希匹配，耗尽或错位时返回明确错误且不推进游标。
    pub fn replay(&self, request_hash: &str) -> Result<Result<String, String>, CassetteError> {
        let mut inner = self.lock();
        if inner.mode != CassetteMode::Replay {
            return Err(CassetteError::WrongMode {
                expected: CassetteMode::Replay,
                actual: inner.mode,
            });
        }
        let cursor = inner.cursor;
        let index = u64::try_from(cursor).unwrap_or(u64::MAX);
        let Some(entry) = inner.entries.get(cursor) else {
            return Err(CassetteError::Exhausted {
                index,
                expected_hash: request_hash.to_owned(),
            });
        };
        if entry.request_hash != request_hash {
            return Err(CassetteError::HashMismatch {
                index: entry.index,
                expected: entry.request_hash.clone(),
                actual: request_hash.to_owned(),
            });
        }
        let outcome = match (&entry.reply, &entry.error) {
            (Some(text), _) => Ok(text.clone()),
            (None, Some(err)) => Err(err.clone()),
            (None, None) => Err("empty cassette entry".to_owned()),
        };
        inner.cursor = cursor.saturating_add(1);
        Ok(outcome)
    }

    /// 将当前记录项序列化并写入 JSONL 文件（每行一条 [`CassetteEntry`]）。
    pub fn save_jsonl(&self, path: &Path) -> Result<(), CassetteError> {
        let entries = self.entries();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let mut file = File::create(path)?;
        let wire = self.wire_identity();
        if wire.captured {
            let header = WireHeader::from_identity(&wire);
            let line = serde_json::to_string(&header).map_err(|err| CassetteError::Json {
                line: 1,
                message: err.to_string(),
            })?;
            writeln!(file, "{line}")?;
        }
        for entry in &entries {
            let line = serde_json::to_string(entry).map_err(|err| CassetteError::Json {
                line: usize::try_from(entry.index).unwrap_or(0).saturating_add(1),
                message: err.to_string(),
            })?;
            writeln!(file, "{line}")?;
        }
        file.flush()?;
        Ok(())
    }

    /// 从 JSONL 文件加载回放记录（自动置为 [`CassetteMode::Replay`]）。
    pub fn load_jsonl(path: &Path) -> Result<Self, CassetteError> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();
        let mut wire = WireIdentity::default();
        let mut saw_entry = false;
        for (idx, line) in reader.lines().enumerate() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if !saw_entry
                && let Ok(header) = serde_json::from_str::<WireHeader>(trimmed)
                && header.rec == "cassette.wire"
            {
                wire = header.into_identity();
                continue;
            }
            let entry: CassetteEntry =
                serde_json::from_str(trimmed).map_err(|err| CassetteError::Json {
                    line: idx.saturating_add(1),
                    message: err.to_string(),
                })?;
            saw_entry = true;
            entries.push(entry);
        }
        Ok(Self {
            inner: Arc::new(Mutex::new(CassetteInner {
                mode: CassetteMode::Replay,
                entries,
                cursor: 0,
                wire,
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Cassette, CassetteError, CassetteMode, WireIdentity, hash_request, hash_wire_request,
    };
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "theword-cassette-{tag}-{}-{nanos}.jsonl",
            std::process::id()
        ))
    }

    #[test]
    fn hash_request_is_deterministic_fnv1a_hex() {
        let h1 = hash_request("system:abc\nuser:xyz");
        let h2 = hash_request("system:abc\nuser:xyz");
        let h3 = hash_request("system:abc\nuser:xy!");
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 16);
        assert_ne!(h1, h3);
    }

    #[test]
    fn hash_wire_request_changes_with_effort_seed_and_model() {
        let base = hash_wire_request(
            "override-model",
            "judge.classify",
            "sys",
            "user",
            Some("{}"),
            0.0,
            Some("none"),
            None,
        );
        let other_model = hash_wire_request(
            "raw-req-model",
            "judge.classify",
            "sys",
            "user",
            Some("{}"),
            0.0,
            Some("none"),
            None,
        );
        let other_effort = hash_wire_request(
            "override-model",
            "judge.classify",
            "sys",
            "user",
            Some("{}"),
            0.0,
            Some("low"),
            None,
        );
        let other_seed = hash_wire_request(
            "override-model",
            "judge.classify",
            "sys",
            "user",
            Some("{}"),
            0.0,
            Some("none"),
            Some(9),
        );
        assert_ne!(base, other_model);
        assert_ne!(base, other_effort);
        assert_ne!(base, other_seed);
    }

    #[test]
    fn wire_identity_header_roundtrip() -> Result<(), CassetteError> {
        let path = temp_path("wire-header");
        let recorder = Cassette::new(CassetteMode::Record);
        recorder.set_wire_identity(WireIdentity {
            model: Some("override-model".to_owned()),
            reasoning_effort: Some("low".to_owned()),
            seed: Some(3),
            captured: true,
        });
        let hash = hash_wire_request(
            "override-model",
            "judge.classify",
            "sys",
            "user",
            None,
            0.2,
            Some("low"),
            Some(3),
        );
        recorder.record_reply(&hash, "{\"ok\":true}")?;
        recorder.save_jsonl(&path)?;
        let loaded = Cassette::load_jsonl(&path);
        let _ = std::fs::remove_file(&path);
        let player = loaded?;
        let wire = player.wire_identity();
        assert!(wire.captured);
        assert_eq!(wire.model.as_deref(), Some("override-model"));
        assert_eq!(wire.reasoning_effort.as_deref(), Some("low"));
        assert_eq!(wire.seed, Some(3));
        let replayed = player.replay(&hash);
        assert!(matches!(replayed, Ok(Ok(ref s)) if s == "{\"ok\":true}"));
        Ok(())
    }

    #[test]
    fn record_save_load_replay_roundtrip_and_errors() -> Result<(), CassetteError> {
        let path = temp_path("roundtrip");
        let recorder = Cassette::new(CassetteMode::Record);
        assert_eq!(recorder.mode(), CassetteMode::Record);
        let h1 = hash_request("req-1");
        let h2 = hash_request("req-2");

        assert_eq!(recorder.record_reply(&h1, "{\"ok\":true}").ok(), Some(0));
        assert_eq!(recorder.record_error(&h2, "503 busy").ok(), Some(1));
        assert!(recorder.replay(&h1).is_err());

        recorder.save_jsonl(&path)?;
        let loaded = Cassette::load_jsonl(&path);
        let _ = std::fs::remove_file(&path);
        let player = loaded?;

        assert_eq!(player.mode(), CassetteMode::Replay);
        assert_eq!(player.len(), 2);
        assert_eq!(player.cursor(), 0);

        // Wrong hash fails with HashMismatch and does not advance cursor.
        let mismatch = player.replay(&h2);
        assert!(matches!(
            mismatch,
            Err(CassetteError::HashMismatch { index: 0, .. })
        ));
        assert_eq!(player.cursor(), 0);

        // Matching sequence replays reply then error.
        let first = player.replay(&h1);
        assert!(matches!(first, Ok(Ok(ref s)) if s == "{\"ok\":true}"));
        let second = player.replay(&h2);
        assert!(matches!(second, Ok(Err(ref s)) if s == "503 busy"));
        assert_eq!(player.cursor(), 2);

        // Next call fails with Exhausted.
        let exhausted = player.replay(&h1);
        assert!(matches!(
            exhausted,
            Err(CassetteError::Exhausted { index: 2, .. })
        ));
        Ok(())
    }

    #[test]
    fn off_mode_rejects_record_and_replay() {
        let cassette = Cassette::new(CassetteMode::Off);
        assert!(matches!(
            cassette.record_reply("h", "v"),
            Err(CassetteError::WrongMode {
                expected: CassetteMode::Record,
                actual: CassetteMode::Off,
            })
        ));
        assert!(matches!(
            cassette.replay("h"),
            Err(CassetteError::WrongMode {
                expected: CassetteMode::Replay,
                actual: CassetteMode::Off,
            })
        ));
    }
}
