//! canonical JSON 字节序单源：递归按键升序、无空白、非 ASCII 原样 UTF-8。
//!
//! 本 crate 是全项目**唯一**浮点序列化出口：值域不合口径时显式失败（fail-closed），
//! 不静默写出一份对不上的字节。本文件**零** `struct` / `enum` 定义，只有一个类型别名。

use core::fmt::Write as _;

use serde_json::{Map, Value};

// `crate::schema::tuning`；本模块只 `use`，不就地定义。
use crate::schema::tuning::KERNEL_SCHEMA_VALUE_EPS;

/// JSON 对象别名：供下游装配出口的返回位使用（别名不占闭集位）。
pub type Object = Map<String, Value>;

/// canonical JSON 字节序单源：递归按 Unicode 码点升序排键。
///
/// 产出字节满足：① 键按码点升序（Rust `&str` 的 `Ord` 是 UTF-8 字节序，而 UTF-8 字节序
/// 与 Unicode 码点序一致）；② 分隔符恰为 `,` 与 `:`，无空格；③ 非 ASCII 不转义（原样
/// UTF-8）；④ 无尾随换行（换行由调用方决定）。
///
/// 值域闸：`0 < |x| < 1e-4` 的非零浮点、以及非有限值，一律返回 `Err`。`serde_json::Value`
/// 装不下非有限浮点（`Number::from_f64` 对 `NaN` / `Infinity` 返回 `None`，解析期也
/// 拒绝这类字面量），故非有限分支是防御性的；闸的主体落在 `as_f64()` 与绝对值口径上。
pub fn canonical_json(obj: &Value) -> Result<String, crate::schema::error::Error> {
    let mut out = String::with_capacity(64);
    write_value(&mut out, obj)?;
    Ok(out)
}

/// 递归写出一棵值树：对象按键升序、数组保序、分隔符无空白。
///
/// 递归拼装直接写进同一支 `String`（不造 `Vec<String>` 中间层）；字符串的转义规则与
/// 数字的格式口径都交给 `serde_json`（全项目唯一序列化器），本文件只管**键序**与
/// **分隔符**这两件 canonical 独有的事。
fn write_value(out: &mut String, value: &Value) -> Result<(), crate::schema::error::Error> {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_unstable_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
            out.push('{');
            for (idx, (key, val)) in entries.iter().copied().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_escaped(out, key.as_str())?;
                out.push(':');
                write_value(out, val)?;
            }
            out.push('}');
            Ok(())
        }
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
            Ok(())
        }
        Value::Number(num) => {
            check_number(num)?;
            // 数字格式走 `serde_json::Number` 的 `Display`（与 serde_json 的浮点格式同源，
            // 逐字节一致）；`write!` 直接落进同一支 `String`，不造中间串。
            write!(out, "{num}").map_err(write_error)?;
            Ok(())
        }
        Value::String(text) => {
            write_escaped(out, text.as_str())?;
            Ok(())
        }
        Value::Bool(flag) => {
            out.push_str(if *flag { "true" } else { "false" });
            Ok(())
        }
        Value::Null => {
            out.push_str("null");
            Ok(())
        }
    }
}

/// 浮点值域闸：非有限值与 `0 < |x| < 1e-4` 的非零浮点一律拒收。
fn check_number(num: &serde_json::Number) -> Result<(), crate::schema::error::Error> {
    let Some(x) = num.as_f64() else {
        return Ok(());
    };
    if !x.is_finite() {
        return Err(crate::schema::error::Error(format!(
            "canonical_json: 非有限浮点被拒：{x}"
        )));
    }
    if x != 0.0 && x.abs() < KERNEL_SCHEMA_VALUE_EPS {
        return Err(crate::schema::error::Error(format!(
            "canonical_json: 浮点 {x} 落在 0 < |x| < 1e-4 闸内"
        )));
    }
    Ok(())
}

/// 把一个字符串按 JSON 规则（含首尾引号）写进同一支 `String`。
///
/// 转义规则由 `serde_json` 承担（本 crate 不另写第二份转义表，故不存在第二份序列化
/// 出口）：`serde_json::to_writer` 只在这一处调用，字节直接落进同一支 `String`，不产生
/// 中间 `String`（与「格式化进已有 String」同一条纪律）。
fn write_escaped(out: &mut String, text: &str) -> Result<(), crate::schema::error::Error> {
    serde_json::to_writer(Sink(&mut *out), text)
        .map_err(|e| crate::schema::error::Error(format!("canonical_json: 字符串序列化失败：{e}")))
}

/// `String` 的 `io::Write` 适配器：只做「字节 → UTF-8 → 同一支 `String`」。
///
/// `String` 自身实现的是 `fmt::Write`，而 `serde_json::to_writer` 的界是 `io::Write`；
/// 这个适配器让字节直接落进同一支 `String`，不产生中间 `String`。
#[derive(Debug)]
struct Sink<'a>(&'a mut String);

impl std::io::Write for Sink<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let text = core::str::from_utf8(buf)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        self.0.push_str(text);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// `fmt::Write` 的失败诊断（`String` 不会失败，此处只是把失败面收成一条错误）。
fn write_error(err: core::fmt::Error) -> crate::schema::error::Error {
    crate::schema::error::Error(format!("canonical_json: 写出失败：{err}"))
}
