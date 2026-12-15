//! 双原子帧协议：state 帧（推演 → 舞台）与 input 帧（舞台 → 推演）同目录。
//!
//! - 字节序只经 `kernel_schema::value::canonical_json`（全仓唯一序列化出口），本件不
//!   自写第二份帧序列化器；
//! - 落盘只经 `crate::fsio::write_text`（canonical 原子写），本件不另写落盘原语；
//!   残 tmp 的记账（`Kind::AtomicWriteTmpLeft`）随之落在该薄壳内，本件不另记；
//! - 路径闸只经 `crate::fsio::contained`（四闸单源，containment 根 = 帧目录）；
//! - 降级账只经注入的 `&mut dyn Sink`，本件不持账本；
//! - 帧写闸（`readonly`）与事件轴同形：闸内写入一律 `Err`。
//!
//! 失败面只有 crate 根的两条：[`Error::FrameCorrupt`]（坏帧面，带 `side` 与
//! `byte_offset`）与 [`Error::Fs`]（落盘 IO 失败面）；路径闸拒收与写侧自闸拒收走
//! [`Error::Schema`]（契约校验面），帧写闸拒收走 [`Error::EventLogReadonly`]（闭集里
//! 唯一的可恢复闸面）。

#![forbid(unsafe_code)]

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Kind, Sink};
use kernel_schema::value::canonical_json;
use serde_json::Value;

use crate::Error;

/// state 帧的 `side` 串（`Error::FrameCorrupt` 的载荷）。
const SIDE_STATE: &str = "state";

/// input 帧的 `side` 串（`Error::FrameCorrupt` 的载荷）。
const SIDE_INPUT: &str = "input";

/// 坏帧降级记账的 note 串（规格 §1.7 口径注 4：固定串）。
const BAD_FRAME_NOTE: &str = "bridge.bad_frame";

/// input 帧的消费幂等闸键名（帧载荷内的整数字段）。
const SEQ_KEY: &str = "seq";

/// 双原子帧桥：state 帧与 input 帧必须同目录（containment 根 = 帧目录，§11.4.6 用途行）。
///
/// 字段私有（规格 §3 `bridge.rs` 类型面）：
///
/// - `state_path` / `input_path`：两帧路径（各自过路径闸后的路径）；
/// - `last_seq`：消费幂等闸（单调不回退，首闸 = 0；`seq` 不大于已消费水位则跳过生效）；
/// - `last_good_state`：渲染侧坏帧回退缓存（写侧最近一次确认的好帧载荷）；
/// - `readonly`：帧写入闸（与事件轴同形：闸内写入一律 `Err`）。
///
/// 坏帧同时经注入的 sink 记一条降级：**kind 用 world 域既有的
/// `kernel_schema::port::Kind::StoreCorruptRow`，note 串固定 `bridge.bad_frame`**
/// （规格 §1.7 口径注 4：world 域 `Kind` 是 27 变体闭集且无桥接变体，禁新增变体）。
pub struct Bridge {
    /// state 帧路径（过闸后的路径）。
    state_path: PathBuf,
    /// input 帧路径（过闸后的路径）。
    input_path: PathBuf,
    /// 消费幂等闸水位（单调不回退，首闸 = 0）。
    last_seq: i64,
    /// 渲染侧坏帧回退缓存：写侧最近一次确认的好帧载荷。
    last_good_state: Option<Value>,
    /// 帧写入闸：置位期间 `write_state` / `write_input` 一律 `Err`。
    readonly: bool,
}

impl fmt::Debug for Bridge {
    /// 手写实现：字段面封闭，逐字段列出（缓存只报「有无」，不打印帧内容）。
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bridge")
            .field("state_path", &self.state_path)
            .field("input_path", &self.input_path)
            .field("last_seq", &self.last_seq)
            .field("has_last_good_state", &self.last_good_state.is_some())
            .field("readonly", &self.readonly)
            .finish()
    }
}

impl Bridge {
    /// 建桥：两路径各自过路径闸（containment 根 = 各自的帧目录）；两帧不同目录 → `Err`。
    ///
    /// 错误面：路径闸拒收经 `crate::fsio` 的出口面（契约校验面 `Error::Schema`）；
    /// 两帧不同目录是桥接自身的同目录约束，按规格 §3 `bridge.rs` 走 `Error::Fs`。
    pub fn new(state_path: &Path, input_path: &Path) -> Result<Bridge, Error> {
        let state = gate_frame(state_path)?;
        let input = gate_frame(input_path)?;
        if state.parent() != input.parent() {
            return Err(Error::Fs(kernel_schema::fsio::Error::Io {
                path: input_path.to_path_buf(),
                source: std::io::Error::other(format!(
                    "桥接两帧必须同目录：state={} input={}",
                    state.display(),
                    input.display()
                )),
            }));
        }
        Ok(Bridge {
            state_path: state,
            input_path: input,
            last_seq: 0,
            last_good_state: None,
            readonly: false,
        })
    }

    /// 帧写入闸开关：置位期间 `write_state` / `write_input` 一律 `Err`（与事件轴同形）。
    pub fn set_readonly(&mut self, readonly: bool) {
        self.readonly = readonly;
    }

    /// 写 state 帧：校验不过不写半帧；写走 `crate::fsio::write_text` 的 canonical 原子写。
    ///
    /// `durable` 取真：帧是跨进程交接件，rename 前的 sync 保证接收侧永不读到半截帧
    /// （帧内容坏 ⇒ 坏帧面 + 降级账，不靠 fsync 兜底）。
    ///
    /// 写成功后刷新渲染侧坏帧回退缓存（`last_good_state`）：写侧确认的好帧是渲染侧
    /// 兜底的唯一来源。
    pub fn write_state(&mut self, payload: &Value, sink: &mut dyn Sink) -> Result<(), Error> {
        self.check_writable()?;
        let text = encode_frame(payload, false)?;
        crate::fsio::write_text(&self.state_path, &text, true, &mut *sink)?;
        self.last_good_state = Some(payload.clone());
        Ok(())
    }

    /// 写 input 帧（舞台侧修法引本函数）：与 `write_state` 同校验面、同原子写路径。
    pub fn write_input(&mut self, payload: &Value, sink: &mut dyn Sink) -> Result<(), Error> {
        self.check_writable()?;
        let text = encode_frame(payload, true)?;
        crate::fsio::write_text(&self.input_path, &text, true, &mut *sink)?;
        Ok(())
    }

    /// 读 state 帧：无帧 → `Ok(None)`；坏帧 → `Err(Error::FrameCorrupt { side, byte_offset })`。
    ///
    /// 坏帧同时经注入的 sink 记一条降级（`Kind::StoreCorruptRow` + note `bridge.bad_frame`）。
    pub fn read_state(&self, sink: &mut dyn Sink) -> Result<Option<Value>, Error> {
        let Some(bytes) = read_frame_bytes(&self.state_path)? else {
            return Ok(None);
        };
        let value = parse_frame(&bytes, SIDE_STATE, &self.state_path, &mut *sink)?;
        Ok(Some(value))
    }

    /// 读 input 帧：无帧 → `Ok(None)`；坏帧 → `Err(Error::FrameCorrupt { side, .. })`。
    ///
    /// `consume = true` 时读后焚毁（**与帧好坏无关**：坏帧也焚）；`seq` 不大于已消费
    /// 水位则跳过生效（返回 `Ok(None)`，水位单调不回退）。坏帧同时经注入的 sink 记
    /// 一条降级（`Kind::StoreCorruptRow` + note `bridge.bad_frame`）。
    pub fn read_input(
        &mut self,
        consume: bool,
        sink: &mut dyn Sink,
    ) -> Result<Option<Value>, Error> {
        let Some(bytes) = read_frame_bytes(&self.input_path)? else {
            return Ok(None);
        };
        if consume {
            burn(&self.input_path)?;
        }
        let value = parse_frame(&bytes, SIDE_INPUT, &self.input_path, &mut *sink)?;
        let Some(seq) = input_seq(&value) else {
            return Err(report_bad_frame(
                SIDE_INPUT,
                0,
                &self.input_path,
                &mut *sink,
            ));
        };
        if seq <= self.last_seq {
            // 跳过生效：水位单调不回退（首闸 = 0，故 `seq` 须为正才生效）。
            return Ok(None);
        }
        self.last_seq = seq;
        Ok(Some(value))
    }

    /// 帧写入闸：闸内写入一律 `Err`。
    ///
    /// 失败面：crate 根 `Error` 的变体集按规格 §1.7 口径注 2 钉死（不加其它变体），
    /// 而闭集里唯一语义贴合「写入闸关闭」的是 `Error::EventLogReadonly`——按契约表
    /// `01-契约与错误面.md:152`，它是本 crate 唯一标注为可恢复的闸面（捕获后可继续），
    /// 与本闸「闸放开后可再写」的语义同形；且规格 §3 `bridge.rs` 的 `readonly` 字段
    /// 本身即写作「与事件轴同形」。
    fn check_writable(&self) -> Result<(), Error> {
        if self.readonly {
            return Err(Error::EventLogReadonly);
        }
        Ok(())
    }
}

/// 单帧过路径闸（containment 根 = 该帧所在目录），返回过闸后的路径。
///
/// 闸的拒收面（缺帧目录 / 缺档名 / 越界 / 含入外）一律经 `crate::fsio::contained`
/// 出口，本件不自造第二套路径校验、也不另立闸失败变体。
fn gate_frame(path: &Path) -> Result<PathBuf, Error> {
    let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) else {
        return Err(Error::Schema(kernel_schema::error::Error(
            "桥接帧路径缺帧目录".to_string(),
        )));
    };
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(Error::Schema(kernel_schema::error::Error(
            "桥接帧路径缺档名".to_string(),
        )));
    };
    crate::fsio::contained(dir, name)
}

/// 帧载荷的写侧校验与 canonical 编码（字节序只经 `canonical_json`）。
///
/// `require_seq` 为真时额外要求整数字段 `seq`（input 帧的消费幂等闸键）。
fn encode_frame(payload: &Value, require_seq: bool) -> Result<String, Error> {
    if !payload.is_object() {
        return Err(Error::Schema(kernel_schema::error::Error(
            "桥接帧载荷必须是 JSON 对象".to_string(),
        )));
    }
    if require_seq && input_seq(payload).is_none() {
        return Err(Error::Schema(kernel_schema::error::Error(
            "桥接 input 帧缺整数字段 seq".to_string(),
        )));
    }
    Ok(canonical_json(payload)?)
}

/// input 帧的消费幂等闸键（整数字段 `seq`）。
///
/// 缺键或非整数 ⇒ `None`（写侧：契约拒收；读侧：坏帧）。
fn input_seq(payload: &Value) -> Option<i64> {
    payload.get(SEQ_KEY).and_then(Value::as_i64)
}

/// 读帧字节：无帧 → `Ok(None)`；IO 失败 → `Err(Error::Fs(..))`。
fn read_frame_bytes(path: &Path) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::Fs(kernel_schema::fsio::Error::Io {
            path: path.to_path_buf(),
            source,
        })),
    }
}

/// 读后焚毁：帧文件删除（与帧好坏无关）。IO 失败 → `Err(Error::Fs(..))`。
fn burn(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(Error::Fs(kernel_schema::fsio::Error::Io {
            path: path.to_path_buf(),
            source,
        })),
    }
}

/// 帧字节的解析：坏帧 → 经 sink 记一条降级并出 `Err(Error::FrameCorrupt { .. })`。
///
/// 严格解码（UTF-8 非严格即坏帧，不做有损解码——帧是协议字节，不是有损语料）；
/// JSON 语法错误按 `serde_json` 的行列定位换算字节偏移。
fn parse_frame(
    bytes: &[u8],
    side: &'static str,
    path: &Path,
    sink: &mut dyn Sink,
) -> Result<Value, Error> {
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(err) => return Err(report_bad_frame(side, err.valid_up_to(), path, sink)),
    };
    let value: Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(err) => {
            return Err(report_bad_frame(
                side,
                json_error_offset(text, &err),
                path,
                sink,
            ));
        }
    };
    if !value.is_object() {
        return Err(report_bad_frame(side, 0, path, sink));
    }
    Ok(value)
}

/// 坏帧出账：先经注入的 sink 记一条降级，再出 `Err(Error::FrameCorrupt { .. })`。
///
/// kind 用 world 域既有的 `Kind::StoreCorruptRow`，note 串固定 `bridge.bad_frame`
/// （规格 §1.7 口径注 4：不新增 `Kind` 变体）。
fn report_bad_frame(
    side: &'static str,
    byte_offset: usize,
    path: &Path,
    sink: &mut dyn Sink,
) -> Error {
    sink.degrade(Kind::StoreCorruptRow, frame_ctx(path), BAD_FRAME_NOTE);
    Error::FrameCorrupt { side, byte_offset }
}

/// 帧事件的降级 ctx。
fn frame_ctx(path: &Path) -> Ctx<'_> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: path.parent(),
    }
}

/// JSON 语法错误的字节偏移（近似指向出错字节）。
///
/// 口径：`serde_json` 的 `from_str` 走 `SliceRead`，`line()` 是 1-based 行号、
/// `column()` 是行内字节偏移；本件按「行首字节偏移 + 行内字节偏移」换算成整档字节
/// 偏移（切片读侧的行内列号与出错字节可能相差一字节，故本值是近似定位）。
/// UTF-8 非严格解码的坏帧由 `from_utf8` 的 `valid_up_to` 精确给出。
fn json_error_offset(text: &str, err: &serde_json::Error) -> usize {
    let target_line = err.line().max(1);
    let mut line_start = 0usize;
    for (line_no, chunk) in (1usize..).zip(text.split('\n')) {
        if line_no == target_line {
            break;
        }
        line_start += chunk.len() + 1;
    }
    (line_start + err.column()).min(text.len())
}
