//! 创作侧配置单源：[`Config`] 与知识压缩预算常量。
//!
//! 纪律：
//!
//! - **零环境变量**：本件不 `use std::env`，预算值也不从 env 取（`10-能力-画面组合根与门禁.md:165`、
//!   `:269`：`std::env::var` 的命中文件集合恰为 `{app/src/config.rs}`）。
//! - **零模块级 `static`**：配置是 owned 值，经函数返回；不做全局单例
//!   （`02-crate与目标文件.md:24` 的只读登记表里没有本 crate 的配置项）。
//! - **不加工厂入口**：只读一次解析、不提供 `reload()` 之类的第二入口；每一轮都不重读配置
//!   （`10-能力-画面组合根与门禁.md:271`：配置读点从「每回合」移到「装配期一次」）。
//! - **未知键拒收**：`#[serde(deny_unknown_fields)]`（`02-crate与目标文件.md:16` 的闭集
//!   纪律）；[`load_from_file`] 在反序列化之前先过一遍键面闸，使「未知键 / 缺键」落成
//!   可判别的错误变体而不是一句解析消息。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 知识压缩的字符预算：**全仓唯一定义处在 `kernel::schema::tuning`**（总纲 §4.0
/// 「数值可调项单源」），本件只再导出，不读环境变量。
pub use kernel::schema::tuning::KB_CHAR_BUDGET;

/// 键面清单：本模块接受的键集**只此一处**，与 [`Config`] 的字段一一对应。
///
/// 参照实现 `storygen/config.py:45-47` 的 `aux_enabled` / `aux_api_base` 两键是运行模式
/// 判定的唯一输入（`storygen/cognition/mode.py:36-42`：`CFG.aux_enabled and
/// CFG.aux_api_base` ⇒ `cloud`，否则 `local`），故本件先把这两键落成字段面。
const KEYS: &[&str] = &["aux_enabled", "aux_api_base"];

/// 创作侧配置：从叙事域配置件反序列化，由 `app::config::Config` 的
/// `pub narrative` 字段持有（`10-能力-画面组合根与门禁.md:260`）。
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// 外部辅助模型是否启用（`cloud` 模式的第一个条件）。
    pub aux_enabled: bool,
    /// 外部辅助模型的基址（`cloud` 模式的第二个条件；空白串按「未配置」处理）。
    pub aux_api_base: String,
}

/// 配置装载的失败面：四个可判别变体，禁 `Other(String)` 兜底。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 配置件读不出来（缺档 / 权限 / 非 UTF-8）。
    ///
    /// 变体形状不含 `source`（规格钉死四字段面），故诊断只到路径一级。
    #[error("配置件读取失败：{path:?}")]
    Io {
        /// 读失败的配置件路径。
        path: PathBuf,
    },
    /// 配置件不是合法 JSON，或形不成 [`Config`]（类型面不符）。
    #[error("配置解析失败：{path:?}:{line}")]
    BadJson {
        /// 解析失败的配置件路径。
        path: PathBuf,
        /// 出错行号（从 1 起）；`0` 表示无行号（形状 / 类型面失败）。
        line: u64,
    },
    /// 配置件出现键面清单之外的键。
    #[error("配置出现未知键：{path:?}:{key}")]
    UnknownKey {
        /// 配置件路径。
        path: PathBuf,
        /// 表外的键名。
        key: String,
    },
    /// 配置件缺少必读键。
    #[error("配置缺少必读键：{path:?}:{key}")]
    MissingKey {
        /// 配置件路径。
        path: PathBuf,
        /// 缺的键名（静态键，取自私有常量 `KEYS`）。
        key: &'static str,
    },
}

/// 只读一次解析配置件；失败面见 [`Error`]。
///
/// 读序：`read_to_string`（一次开档）→ 键面闸（缺键 / 未知键）→ 反序列化成本件类型。
pub fn load_from_file(path: &Path) -> Result<Config, Error> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Err(Error::Io {
            path: path.to_path_buf(),
        });
    };

    let value = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(value) => value,
        Err(err) => {
            return Err(Error::BadJson {
                path: path.to_path_buf(),
                // `serde_json::Error::line()` 是 `usize`，本变体的 `line` 是 `u64`：
                // 用 `try_from` 收窄（不写 `as`）；越界不可能，兜底取 0 表示「无行号」。
                // 取 `unwrap_or` 而非 `unwrap`：库件零 `unwrap`（workspace deny）。
                line: u64::try_from(err.line()).unwrap_or(0),
            });
        }
    };

    check_keys(path, &value)?;

    serde_json::from_value(value).map_err(|_| Error::BadJson {
        path: path.to_path_buf(),
        // 键面已过关，此处的失败只可能是类型面（如布尔位写了字符串），无行号。
        line: 0,
    })
}

/// 键面闸：缺键与表外键各落一个可判别变体；键序按 `KEYS`，表外键按 JSON 对象的键序。
fn check_keys(path: &Path, value: &serde_json::Value) -> Result<(), Error> {
    for &key in KEYS {
        if value.get(key).is_none() {
            return Err(Error::MissingKey {
                path: path.to_path_buf(),
                key,
            });
        }
    }

    let Some(map) = value.as_object() else {
        // 非对象（数组 / 标量）在上一轮已按「缺键」拒收，此处不可达。
        return Ok(());
    };
    for key in map.keys() {
        if !KEYS.contains(&key.as_str()) {
            return Err(Error::UnknownKey {
                path: path.to_path_buf(),
                key: key.clone(),
            });
        }
    }
    Ok(())
}
