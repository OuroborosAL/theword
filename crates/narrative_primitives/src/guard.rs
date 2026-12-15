//! 载荷闸（纯函数、零 IO、零状态、零账本）。
//!
//! 行为口径取参照实现 `decon/p5_evidence.py:78-91`（object / array 递归、
//! 字符串比 `cap`），短截口径取 `:71-74`。禁表键表本体在 decon 侧
//! （`06-decon五相链.md:524`），本 crate 只作入参接收。
//!
//! 本 crate 唯一的错误面就在本模块（§1.6 / §1.7 D4）：不新立第二个错误枚举。

use serde_json::Value;

/// 载荷闸的失败面。唯一错误面，直接出现在 `payload_gate` 的公开签名上
/// （本 crate 无 crate 级错误根：`01-契约与错误面.md:163-161` / `:163-202` 无本 crate 行）。
///
/// 写法口径：`01-契约与错误面.md:160`（`#[derive(Debug, thiserror::Error)]` + 每变体一条
/// `#[error("…")]`），跨 crate 消费 ⇒ 加 `#[non_exhaustive]`（`:143`、`:233`）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 载荷里出现禁表键（键名由调用方以 `forbidden` 入参给出，本 crate 零字面）。
    #[error("载荷含禁表键({where}): {key}")]
    ForbiddenKey {
        /// 归因标签（调用方给的 `where`）。
        r#where: String,
        /// 命中的禁表键。
        key: String,
    },
    /// 载荷里的某个字符串超过长度帽。
    #[error("载荷超长串({where}): {len}>{cap}")]
    TooLong {
        /// 归因标签（调用方给的 `where`）。
        r#where: String,
        /// 超长串的字符数。
        len: usize,
        /// 本次闸的长度帽。
        cap: usize,
    },
}

/// 载荷短截 / 超长闸的缺省长度帽：定义点已迁入 `kernel_schema::tuning`
/// （总纲 §4.0「数值可调项单源」）。
///
/// 本处只做**路径再导出**：既有引用路径 `narrative_primitives::guard::INPUT_CAP` 不变，
/// 定义点与文档正文见 [`kernel_schema::tuning`]。
pub use kernel_schema::tuning::INPUT_CAP;

/// 派发前载荷闸（纯函数、零 IO）：禁表键 + 超长串 → `Err`；其余 `Ok`。
///
/// 禁表键表由调用方以 `forbidden` 传入（本 crate 零字面、零 L6 依赖，
/// `02-crate与目标文件.md:245`）。递归下探 `Value` 的 object / array 分支；
/// 字符串节点长度超过 `cap` 即 `TooLong`。
///
/// 长度口径按**字符数**计（与参照实现 `decon/p5_evidence.py:84` 的 `len(str)` 一致，
/// 也与 [`clip_input`] 的按字符短截同尺——先短截再过闸才不制造拦死自己的雷）。
// 规格 §3.1 的签名块不带 `#[must_use]`：`Result` 已自带 `must_use`，
// 再加一层会触发 `clippy::double_must_use`。
pub fn payload_gate(
    payload: &serde_json::Value,
    r#where: &str,
    cap: usize,
    forbidden: &[&str],
) -> Result<(), Error> {
    walk(payload, r#where, cap, forbidden)
}

/// 递归下探载荷面：object 查禁表键、array 逐项下探、string 比长度帽。
fn walk(value: &Value, r#where: &str, cap: usize, forbidden: &[&str]) -> Result<(), Error> {
    match value {
        Value::Object(entries) => {
            for (key, item) in entries {
                if forbidden.contains(&key.as_str()) {
                    return Err(Error::ForbiddenKey {
                        r#where: r#where.to_string(),
                        key: key.clone(),
                    });
                }
                walk(item, r#where, cap, forbidden)?;
            }
            Ok(())
        }
        Value::Array(items) => {
            for item in items {
                walk(item, r#where, cap, forbidden)?;
            }
            Ok(())
        }
        Value::String(text) => {
            let len = text.chars().count();
            if len > cap {
                return Err(Error::TooLong {
                    r#where: r#where.to_string(),
                    len,
                    cap,
                });
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// 进 prompt 的自由文本先短截（先短截再过闸，不制造拦死自己的雷）。
///
/// 取前 `n` 个**字符**；`n` 大于串长时返回全串（参照实现
/// `decon/p5_evidence.py:71-74` 的 `value[:n]` 口径）。
#[must_use]
pub fn clip_input(value: &str, n: usize) -> String {
    let mut out = String::new();
    for ch in value.chars().take(n) {
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use serde_json::json;
    use support::assert_matches;

    use super::{Error, INPUT_CAP, clip_input, payload_gate};

    #[test]
    fn forbidden_key_is_rejected() {
        let payload = json!({ "system": "x", "ok": 1 });
        let err = payload_gate(&payload, "p5", INPUT_CAP, &["system"]).unwrap_err();
        assert_matches!(err, Error::ForbiddenKey { .. });
    }

    #[test]
    fn forbidden_key_inside_nested_array_is_rejected() {
        let payload = json!([{ "inner": [{ "system": "x" }] }]);
        let err = payload_gate(&payload, "p5", INPUT_CAP, &["system"]).unwrap_err();
        assert_matches!(err, Error::ForbiddenKey { .. });
    }

    #[test]
    fn over_cap_string_is_rejected_and_exact_cap_passes() {
        let over = "x".repeat(INPUT_CAP + 1);
        let err = payload_gate(&json!({ "text": over }), "p5", INPUT_CAP, &[]).unwrap_err();
        assert_matches!(err, Error::TooLong { .. });

        let exact = "x".repeat(INPUT_CAP);
        assert_eq!(
            payload_gate(&json!({ "text": exact }), "p5", INPUT_CAP, &[]).unwrap(),
            ()
        );
    }

    #[test]
    fn clip_takes_leading_characters_and_keeps_all_when_short() {
        assert_eq!(clip_input("柳娘在擦刀", 3), "柳娘在");
        assert_eq!(clip_input("柳娘", 10), "柳娘");
        assert_eq!(clip_input("", 5), "");
    }

    #[test]
    fn default_cap_is_three_hundred() {
        assert_eq!(INPUT_CAP, 300);
    }
}
