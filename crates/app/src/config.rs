//! 配置装载：六份配置一次读定 + 推理服务拉起规格的独立一次读定 + env 读点集中收敛。

use core::fmt::Write as _;
use std::path::{Path, PathBuf};

/// 四份 worldsim YAML 所在的子目录名（`config_dir` 的相对子目录）。
const WORLDSIM_DIR: &str = "worldsim";

/// 推理客户端配置件的文件名（`rewrite/configs/strata.toml`）。
const STRATA_FILE: &str = "strata.toml";

/// 叙事域配置件的文件名（`rewrite/configs/narrative.toml`）。
const NARRATIVE_FILE: &str = "narrative.toml";

/// `strata.toml` 里承载 `model_name` 的段名与键名（取自 `[model].name`；
/// `refactor-spec-v2/03-推理后端与客户端.md:148`：模型 id 的唯一来源是 `[model].name`）。
const MODEL_SECTION: &str = "model";

/// `[model]` 段里的模型名键（`refactor-spec-v2/03-推理后端与客户端.md:148`）。
const MODEL_NAME_KEY: &str = "name";

/// `strata.toml` 里承载 `llm::client::Config` 六字段的段名。
const CLIENT_SECTION: &str = "client";

/// `strata.toml` 里承载静态白名单的段名（`refactor-spec-v2/03-推理后端与客户端.md:255`：
/// `[security].allow_hosts` 是唯一来源）。
const SECURITY_SECTION: &str = "security";

/// 静态白名单的键名（`[security].allow_hosts`；空数组是构造期失败，由
/// `llm::client::Config::validate` 判）。
const ALLOW_HOSTS_KEY: &str = "allow_hosts";

/// `RUST_LOG` 的 env 键（`refactor-spec-v2/10-能力-画面组合根与门禁.md:426`）。
const RUST_LOG_KEY: &str = "RUST_LOG";

/// `DEGRADE_STRICT` 的 env 键（`refactor-spec-v2/02-crate与目标文件.md:404`：取值由启动期
/// 读出并注入）。
const DEGRADE_STRICT_KEY: &str = "DEGRADE_STRICT";

/// 推理服务拉起规格的配置件名（`rewrite/configs/inference.toml`）。
const INFERENCE_FILE: &str = "inference.toml";

/// 拉起规格所在的表名（`[inference]`；该表**只**承载拉起规格 `program` / `args`——
/// 客户端六字段与 `[security].allow_hosts` 在 `strata.toml`，模型 id 在 `[model].name`，
/// 见 `refactor-spec-v2/03-推理后端与客户端.md:148` 与 `:255`）。
const INFERENCE_SECTION: &str = "inference";

/// `[inference]` 表里承载可执行文件路径的键名（`refactor-spec-v2/specs/app.md:79` 的
/// `program` 键）。
const INFERENCE_PROGRAM_KEY: &str = "program";

/// `[inference]` 表里承载参数表的键名（`refactor-spec-v2/specs/app.md:79` 的 `args` 键）。
const INFERENCE_ARGS_KEY: &str = "args";

/// 拉起规格的**诊断键名**（缺 `program` / `program` 为空时进 [`Error::Missing`] /
/// [`Error::BadValue`] 的 `key` 位）。
///
/// 口径与本文件既有键名同式（`strata.model_name` / `strata.client` /
/// `strata.security.allow_hosts`）：`<表>.<键>`。
const INFERENCE_PROGRAM_DIAG: &str = "inference.program";

/// 参数表的**诊断键名**（`args` 存在但不是字符串数组时进 [`Error::BadValue`] 的 `key` 位）。
const INFERENCE_ARGS_DIAG: &str = "inference.args";

/// 装配期一次取定的六份配置（四份 worldsim YAML + `strata.toml` + `narrative.toml`）。
#[derive(Debug)]
pub struct Config {
    /// 四份 worldsim YAML 一次反序列化出的八段不可变快照。
    pub worldsim: world::mech::config::Snapshot,
    /// 推理客户端配置（六字段闭集，`refactor-spec-v2/03-推理后端与客户端.md:76`）；明文
    /// `api_key` 键在反序列化期失败。
    pub strata: llm::client::Config,
    /// 叙事域配置（`refactor-spec-v2/02-crate与目标文件.md:538`；键面权威是
    /// `rewrite/configs/narrative.toml`）。
    pub narrative: mind::adapter::config::Config,
    /// 模型名：取自 `strata.toml` 的 `[model].name`
    /// （`refactor-spec-v2/03-推理后端与客户端.md:148`）。
    pub model_name: String,
    /// 可选 `[model].reasoning_effort`（来自同一次 `strata.toml` 读取，不再重复读盘）。
    pub reasoning_effort: Option<String>,
    /// 日志级别：`RUST_LOG` 解析结果；未设置 ⇒ [`tracing::Level::INFO`]
    /// （`refactor-spec-v2/10-能力-画面组合根与门禁.md:426`）。
    pub log_level: tracing::Level,
}

/// 配置装载的失败面（四变体，逐字抄 `refactor-spec-v2/01-契约与错误面.md:235`）。
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// 必读配置文件缺失（读盘失败 / 文件不存在）。
    #[error("必读配置缺失：{key}")]
    Missing {
        /// 缺失的配置件名（静态字面，便于 `rg` 判据）。
        key: &'static str,
    },

    /// TOML 解析失败（语法错或键面不合契约）。
    #[error("配置 TOML 解析失败：{path}：{source}")]
    BadToml {
        /// 出问题的配置件路径。
        path: PathBuf,
        /// TOML 解析器的原始错误（装箱：见上条载荷口径）。
        source: Box<toml::de::Error>,
    },

    /// YAML 解析失败。
    ///
    /// 载荷口径：worldsim 四件的 YAML 由 `world::mech::config::snapshot` 解析，它的
    /// `world::mech::config::Error` 不在本错误面的四个变体里 ⇒ 本件把它的失败面**折成本变体**，
    /// `path` 取它的 `origin`，`source` 承载一行诊断文本（原错误面经 `{:?}` 原样保留）。
    /// 本件不自己解析 YAML（`serde_yaml` 仅作本变体的载荷类型）。
    #[error("配置 YAML 解析失败：{path}：{source}")]
    BadYaml {
        /// 出问题的配置文件路径。
        path: PathBuf,
        /// YAML 失败面（消息里保留上游的判别面与行号）。
        source: serde_yaml::Error,
    },

    /// 值不成形（键缺失 / 类型不对 / 取值越界）。
    #[error("配置取值不合契约：{key}")]
    BadValue {
        /// 不合契约的键（静态键名）。
        key: &'static str,
    },
}

/// 一次读定：四份 worldsim YAML + `strata.toml` + `narrative.toml`（六份配置，每件只读一次）。
pub fn load(config_dir: &Path) -> Result<Config, Error> {
    let worldsim =
        world::mech::config::snapshot(&config_dir.join(WORLDSIM_DIR)).map_err(snapshot_failure)?;
    let (strata, model_name, reasoning_effort) = read_strata(config_dir)?;
    let narrative = read_toml::<mind::adapter::config::Config>(config_dir, NARRATIVE_FILE)?;
    let log_level = log_level()?;
    Ok(Config {
        worldsim,
        strata,
        narrative,
        model_name,
        reasoning_effort,
        log_level,
    })
}

/// Optional `[model].reasoning_effort` from `strata.toml` (e.g. `"low"` for Muse-Glimmer).
///
/// Kept for callers that only inspect `strata.toml`; [`load`] already parses it once into
/// [`Config::reasoning_effort`].
pub fn model_reasoning_effort(config_dir: &Path) -> Result<Option<String>, Error> {
    let (_strata, _model_name, effort) = read_strata(config_dir)?;
    Ok(effort)
}

/// `DEGRADE_STRICT` 的启动期读数（env 读点只在本文件）；注入点在 `app::wiring`。
pub fn degrade_strict() -> bool {
    let Ok(raw) = std::env::var(DEGRADE_STRICT_KEY) else {
        return false;
    };
    let raw = raw.trim();
    raw.eq_ignore_ascii_case("1")
        || raw.eq_ignore_ascii_case("true")
        || raw.eq_ignore_ascii_case("yes")
}

/// 推理服务进程的拉起规格（M9 · `app` 侧进程编排的唯一输入）。
#[derive(Clone, Debug)]
pub struct Inference {
    /// 推理服务可执行文件的路径（独立 workspace 产出的二进制，不在工作区成员表内）。
    pub program: PathBuf,
    /// 传给可执行文件的参数（不含可执行文件自身）。
    pub args: Vec<String>,
}

/// 读一次定：拉起规格。
pub fn inference(config_dir: &Path) -> Result<Inference, Error> {
    let text = read_text(config_dir, INFERENCE_FILE)?;
    let path = config_dir.join(INFERENCE_FILE);
    let doc = toml::from_str::<toml::Table>(&text).map_err(|source| Error::BadToml {
        path: path.clone(),
        source: Box::new(source),
    })?;

    let Some(section) = doc.get(INFERENCE_SECTION).and_then(toml::Value::as_table) else {
        return Err(Error::Missing {
            key: INFERENCE_PROGRAM_DIAG,
        });
    };
    let Some(program) = section
        .get(INFERENCE_PROGRAM_KEY)
        .and_then(toml::Value::as_str)
    else {
        return Err(Error::Missing {
            key: INFERENCE_PROGRAM_DIAG,
        });
    };
    let program = program.trim();
    if program.is_empty() {
        return Err(Error::BadValue {
            key: INFERENCE_PROGRAM_DIAG,
        });
    }

    let args = match section.get(INFERENCE_ARGS_KEY) {
        None => Vec::new(),
        Some(toml::Value::Array(items)) => {
            let mut out: Vec<String> = Vec::with_capacity(items.len());
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err(Error::BadValue {
                        key: INFERENCE_ARGS_DIAG,
                    });
                };
                out.push(text.to_string());
            }
            out
        }
        Some(_) => {
            return Err(Error::BadValue {
                key: INFERENCE_ARGS_DIAG,
            });
        }
    };

    Ok(Inference {
        program: PathBuf::from(program),
        args,
    })
}

/// 读一个必读配置件的全文（一次读定：每个路径只开一次读）。
fn read_text(dir: &Path, file: &'static str) -> Result<String, Error> {
    let path = dir.join(file);
    let Ok(text) = std::fs::read_to_string(path) else {
        return Err(Error::Missing { key: file });
    };
    Ok(text)
}

/// 读 `config_dir/<file>` 并反序列化成一个 `Deserialize` 配置件。
///
/// 语法错与键面不合契约（`deny_unknown_fields` 命中）都落在 [`Error::BadToml`]。
fn read_toml<T>(dir: &Path, file: &'static str) -> Result<T, Error>
where
    T: serde::de::DeserializeOwned,
{
    let text = read_text(dir, file)?;
    let path = dir.join(file);
    toml::from_str(&text).map_err(|source| Error::BadToml {
        path,
        source: Box::new(source),
    })
}

/// 读 `strata.toml`：一次解析取出 `[model].name`、可选 `[model].reasoning_effort` 与六字段客户端配置。
fn read_strata(dir: &Path) -> Result<(llm::client::Config, String, Option<String>), Error> {
    let text = read_text(dir, STRATA_FILE)?;
    let path = dir.join(STRATA_FILE);
    let doc = toml::from_str::<toml::Table>(&text).map_err(|source| Error::BadToml {
        path: path.clone(),
        source: Box::new(source),
    })?;

    let Some(name) = doc
        .get(MODEL_SECTION)
        .and_then(|section| section.get(MODEL_NAME_KEY))
        .and_then(toml::Value::as_str)
    else {
        return Err(Error::BadValue {
            key: "strata.model_name",
        });
    };
    if name.trim().is_empty() {
        return Err(Error::BadValue {
            key: "strata.model_name",
        });
    }
    let model_name = name.to_string();
    let reasoning_effort = doc
        .get(MODEL_SECTION)
        .and_then(|section| section.get("reasoning_effort"))
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let Some(client) = doc.get(CLIENT_SECTION).and_then(toml::Value::as_table) else {
        return Err(Error::BadValue {
            key: "strata.client",
        });
    };
    let Some(allow_hosts) = doc
        .get(SECURITY_SECTION)
        .and_then(|section| section.get(ALLOW_HOSTS_KEY))
    else {
        return Err(Error::BadValue {
            key: "strata.security.allow_hosts",
        });
    };
    let mut fields = client.clone();
    fields.insert(ALLOW_HOSTS_KEY.to_string(), allow_hosts.clone());
    let strata = toml::Value::Table(fields)
        .try_into::<llm::client::Config>()
        .map_err(|source| Error::BadToml {
            path,
            source: Box::new(source),
        })?;
    Ok((strata, model_name, reasoning_effort))
}

/// `world::mech::config::snapshot` 的失败面 → 本文件的四变体。
///
/// 映射口径（本件对「上游错误面不在四变体里」的处置，见 [`Error::BadYaml`] 的文档）：
/// `BadYaml` ⇒ [`Error::BadYaml`]（`path` = 上游 `origin`，`source` 承载带行号的诊断）；
/// `BadValue { why: MissingKey { key } }` ⇒ [`Error::Missing`]（上游用它表示「该件读不到」）；
/// 其余 `BadValue` ⇒ [`Error::BadValue`]（`key` 逐字透传上游的静态键）；上游闭集带
/// `#[non_exhaustive]`，末臂兜一个静态键。
fn snapshot_failure(err: world::mech::config::Error) -> Error {
    match err {
        world::mech::config::Error::BadYaml { origin, line, why } => {
            let mut detail = String::with_capacity(64);
            let _ = write!(detail, "第 {line} 行（{why:?}）");
            Error::BadYaml {
                path: origin,
                // 全限定路径：不把 `serde::de::Error` 作为具名导入，也不让它的
                // `custom` 在别处被误用。
                source: <serde_yaml::Error as serde::de::Error>::custom(detail),
            }
        }
        world::mech::config::Error::BadValue {
            why: world::mech::Config::MissingKey { key },
            ..
        } => Error::Missing { key },
        world::mech::config::Error::BadValue { key, .. } => Error::BadValue { key },
        _ => Error::BadValue { key: "worldsim" },
    }
}

/// `RUST_LOG` 的读数：未设置 ⇒ `INFO`；解析不成 ⇒ [`Error::BadValue`]。
///
/// 解析器是 `tracing::Level` 的 `FromStr`（`tracing-core` 0.1.36 的
/// `metadata.rs:561`-`:565`，`Err = ParseLevelError`）。该错误类型未从 `tracing` 根导出 ⇒
/// 本件把它**折成** `BadValue { key: "RUST_LOG" }`，不把 `ParseLevelError` 泄漏进 `app` 的
/// 公开面。
fn log_level() -> Result<tracing::Level, Error> {
    let Ok(raw) = std::env::var(RUST_LOG_KEY) else {
        return Ok(tracing::Level::INFO);
    };
    let Ok(level) = raw.parse::<tracing::Level>() else {
        return Err(Error::BadValue { key: RUST_LOG_KEY });
    };
    Ok(level)
}
