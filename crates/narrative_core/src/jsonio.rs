//! 派生产物的原子写门面与坏档隔离。
//!
//! 本件是**门面**，不定义契约类型、也不自写 `tmp → sync → rename` 序列：两个落盘函数
//! 直接调用 L1 的 `kernel_schema::fsio::atomic_write_text`（唯一原子写原语，写序由 L1
//! 固定为 `create_new → write_all → sync_all → rename`）。字节序统一走 L1 的
//! `kernel_schema::value::canonical_json`（canonical 字节序单源，本件不造第二份序列化器）。
//!
//! 错误面：只出现 L1 的 `kernel_schema::fsio::Error` 与 `std::io::Error`
//! （`isolate_corrupt`）；**本模块不新立错误枚举**（L1 的 `fsio::Error` 只有 `Io` 一个
//! 变体，契约表 `01-契约与错误面.md:168` 定死）。

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use kernel_schema::fsio;
use kernel_schema::port::Sink;
use kernel_schema::value::canonical_json;

/// 落盘是否 durable：派生产物是**终态产物**（读者随后按路径读它），故取真。
const DURABLE: bool = true;

/// canonical JSON 落盘：字节序走 L1 的 `canonical_json`，写盘走 L1 的 `atomic_write_text`。
///
/// 落盘档在写入过程中要么是旧全量、要么是新全量（无半截档）——该保证由 L1 的
/// `atomic_write_text` 承担（`08-能力-底座与叙事侧.md:783`），本件不自写写序。
///
/// 失败面：`canonical_json` 的值级失败（非有限浮点 / 浮点闸）按 L1 的 `Io` 面折进去
/// （原诊断文本逐字留在 `source` 里）；落盘失败原样上抛 `fsio::Error::Io`。
pub fn atomic_dump_json(
    path: &Path,
    value: &serde_json::Value,
    sink: &mut dyn Sink,
) -> Result<(), fsio::Error> {
    let text = canonical_json(value).map_err(|err| value_error(path, err))?;
    atomic_dump_text(path, &text, sink)
}

/// 文本落盘：写盘走 L1 的 `atomic_write_text`（本件不自写 tmp → write → sync → rename）。
///
/// 文本逐字节落盘（不做任何转码或规范化）；调用方要 canonical 字节序时走
/// [`atomic_dump_json`]。
pub fn atomic_dump_text(path: &Path, text: &str, sink: &mut dyn Sink) -> Result<(), fsio::Error> {
    fsio::atomic_write_text(path, text, DURABLE, sink)
}

/// 坏派生产物隔离：把坏档改名成 `<原档名>.corrupt.<纳秒戳>`，返回**隔离后的新路径**。
///
/// 依据 `01-契约与错误面.md:308`：坏产物改名隔离后「调用方拿到的是隔离后的新路径，
/// 不是原路径上的坏文件」——故本函数返回新路径，原路径上的坏档随即不在原处。
///
/// 纳秒戳取 `SystemTime::now().duration_since(UNIX_EPOCH).as_nanos()`（`u128`，不做数值
/// 截断）；不引 `chrono`。
///
/// 事实口径：本函数是本 crate **唯一一处 std 文件系统写调用**，且它**确实被禁止 10 的
/// 扫描面命中**——`tools` 的写调用判据按 `fs::<写函数名>` 后缀匹配，不区分调用形态，
/// 故 `cargo run -p tools -- check-adapter-readonly` 对本行出红。
pub fn isolate_corrupt(path: &Path) -> std::io::Result<PathBuf> {
    let Some(base) = path.file_name() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "坏档路径没有档名，无法隔离",
        ));
    };
    let mut name = base.to_string_lossy().into_owned();
    write!(name, ".corrupt.{}", now_ns()).map_err(std::io::Error::other)?;
    let target = path.with_file_name(&name);
    fs::rename(path, &target)?;
    Ok(target)
}

/// 值级失败（`canonical_json` 的浮点闸）折进 L1 的 IO 失败面。
///
/// L1 的 `fsio::Error` 只有 `Io` 一个变体（契约表 `01-契约与错误面.md:168`），本模块
/// 不新立错误枚举，故值级失败按 `InvalidData` 折进 `Io`，原诊断文本逐字保留在 `source`。
fn value_error(path: &Path, err: kernel_schema::error::Error) -> fsio::Error {
    fsio::Error::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other(err),
    }
}

/// 墙钟纳秒戳（坏档隔离的唯一一处 `SystemTime::now`）。
///
/// 时钟早于 UNIX 纪元时取零（不 panic）；正常路径取 `as_nanos()` 的 `u128`，不截断。
fn now_ns() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}
