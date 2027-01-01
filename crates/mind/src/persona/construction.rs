//! 洞识判定：一个泛型 [`judge`] 骨架 + crate 级错误根的 `Judge` 失败面。
//!
//! 三条硬纪律：

use core::fmt::Write as _;

use kernel::schema::consts::Model;
use kernel::schema::port::{Ask, Request};
use kernel::schema::tuning::NARRATIVE_AGENT_PERSONA_TEMPERATURE;
use serde::{Deserialize, Serialize};

use crate::persona::error::{Cause, Error};
use crate::persona::persona::{PROFILE_CONFLICT_CRITERION, Persona, render};

/// 判定重试总次数（含首次）。
pub use kernel::schema::tuning::ATTEMPTS;

/// 应答信封里的错误键：命中即 `Mismatch`（应答是错误信封而不是判定载荷）。
const ENVELOPE_ERROR: &str = "error";

/// 请求侧模型名（本 crate 的判定请求统一用这一个模型名）。
const MODEL: &str = "narrative-agent";

/// `construction.judge` 位点在 `Profile` 面上的系统提示词（判据段 + 契约段）。
///
/// **判据段**：命中 ⟺ 被判对象与送入的画像面（或被判对的文本）相抵触；`Profile` 面的判定式
/// 是「抵触则 `consistent` 为假、抵触点逐条落 `notes`；不抵触则 `consistent` 为真且
/// `notes` 为空」。逐条抵触点都要指明抵触的是画像面哪一处、待判文本哪一处（引用域 =
/// 画像面与待判文本的逐字片段）。重试与失败语义（五个 `Cause` 变体）由骨架承担，提示词
/// 不写重试策略。
///
/// **契约段**：回包面即 `T`；`Profile` 面 = `consistent`（布尔）+ `notes`（字符串数组，缺省
/// 为空数组）；`consistent` 与 `notes` 不得互相矛盾（`notes` 非空 ⇒ `consistent` 为假）。
/// 本位点请求的 `schema_json` 与 [`Profile`] 严格同源，约束结构化输出。
///
/// **不写段**（本位点提示词不写什么）：不写示例（不写样例画像、不写样例违例、不写示例
/// JSON）；不写位点串（位点串是代码事实，由 `Request.kind` 承载，模型不据位点串反推任务
/// 范围）；不写画像八键的键名清单副本（画像面由入参承载）；不写「什么字算违背」的词表
/// （判据只写「抵触与否」的判定式，被违反的字面由画像输入面给定）。
///
/// **判据句不在本件**：「待判文本与画像面是否相抵触」的判定句住在 `crate::persona::persona` 的
/// [`PROFILE_CONFLICT_CRITERION`]——`construction.profile_consistency`（画像一致性位点）
/// 与本位点判的是同一件事，判定句只此一处（两份字面各改一条就会漂移）。本件只自持
/// **本回包面**的契约段（`consistent` + `notes`），与画像一致性位点的回包面
/// （`consistent` + `violations`）各是各的（一位点一套契约）。
const PROFILE_CONTRACT: &str = "\
判定式：相抵触则 consistent 为假、抵触点逐条落 notes；不相抵触则 consistent 为真且 notes 为空。\
notes 的每一项都要指明抵触的是画像面的哪一处、待判文本的哪一处，两处都逐字取自送入材料。\
回包只有两个键：consistent（布尔）与 notes（字符串数组）。\
consistent 必给；notes 缺省为空数组。consistent 与 notes 不得互相矛盾：notes 非空时 consistent 必为假。\
notes 的每一项只引送入的画像面与待判文本两处的逐字片段，不得引入送入材料之外的事实。";

/// 本位点的系统提示词：共用的判定句 + 本位点的契约段。
///
/// 拼装进已有 `String`（`RUST-FEATURES.md`「`format_into` / `write!`」的同一意图：
/// 不产中间串）；`String` 的写入不可失败，故不存在可上抛的错误信号。
fn profile_system() -> String {
    let mut out = String::with_capacity(512);
    let _ = writeln!(out, "{PROFILE_CONFLICT_CRITERION}");
    let _ = write!(out, "{PROFILE_CONTRACT}");
    out
}

/// 洞识判定：一次 LLM 派发 + 校验 + 降级；`T` 是判定结果的结构化载荷。
///
/// 端口形参只收 `Ask`（不收 `Client`），失败语义由本 crate 的单一错误枚举承载
/// （`spec:180-185` 逐字）。重试与五变体的映射见模块文档。
pub async fn judge<T: serde::de::DeserializeOwned>(
    port: &impl Ask,
    req: &Request,
) -> Result<T, Error> {
    let mut previous: Option<Cause> = None;
    for _ in 0..ATTEMPTS {
        let why = match attempt::<T>(port, req).await {
            Ok(value) => return Ok(value),
            Err(why) => why,
        };
        // 语义性失败与「同因复现」都立即上抛：重试改变不了结论。
        if terminal(why) || previous == Some(why) {
            return Err(Error::Judge { why });
        }
        previous = Some(why);
    }
    Err(Error::Judge {
        why: Cause::Exhausted,
    })
}

/// 单次判定：一次 `ask` + 载荷分类 + 反序列化。
async fn attempt<T: serde::de::DeserializeOwned>(
    port: &impl Ask,
    req: &Request,
) -> Result<T, Cause> {
    let reply = port.ask(req).await.map_err(|_| Cause::Unavailable)?;
    let text = reply.text.trim();
    if text.is_empty() {
        return Err(Cause::Empty);
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| Cause::Malformed)?;
    match value {
        serde_json::Value::Null => Err(Cause::Empty),
        serde_json::Value::Object(ref map)
            if map
                .get(ENVELOPE_ERROR)
                .is_some_and(|inner| !inner.is_null()) =>
        {
            Err(Cause::Mismatch)
        }
        other => serde_json::from_value(other).map_err(|_| Cause::Malformed),
    }
}

/// 该失败原因是否是语义性的（重试无意义）。
const fn terminal(why: Cause) -> bool {
    matches!(why, Cause::Empty | Cause::Mismatch)
}

/// 画像判定的结果面：判定方是**本模块**的真实调用方，使 [`judge`] 不是死代码（`spec:190`）。
///
/// `persona` / `personality_evolution` / `psyche_conf` 三个 S3 同胞模块也经 [`judge`] 派发；
/// 这里给出 construction 自己那一面（心理配置的一致性判定）。
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Profile {
    /// 画像是否自相一致。
    pub consistent: bool,
    /// 逐条备注（不一致的原因、或为空）。
    #[serde(default)]
    pub notes: Vec<String>,
}

/// 画像一致性判定（`construction.judge` 位点）：经 [`judge`] 派发，返回 [`Profile`]。
///
/// 与 [`judge`] 同一条失败面（[`Error::Judge`]），不另立错误枚举
/// （`01-契约与错误面.md:156`）；判定不可用时的记账在调用点做（`05-涌现叙事与小说构造.md:496`）。
pub async fn profile(port: &impl Ask, persona: &Persona, text: &str) -> Result<Profile, Error> {
    let req = request(persona, text);
    judge::<Profile>(port, &req).await
}

/// `construction.judge` 位点的 JSON Schema（与 [`Profile`] 严格同源）。
pub(crate) const PROFILE_SCHEMA: &str = r#"{"type":"object","required":["consistent"],"properties":{"consistent":{"type":"boolean"},"notes":{"type":"array","items":{"type":"string"}}},"additionalProperties":false}"#;

/// 本位点的请求面：位点 + 本模块自持的系统提示词 + 画像面与待判文本的渲染。
fn request(persona: &Persona, text: &str) -> Request {
    Request {
        model: String::from(MODEL),
        kind: Model::ConstructionJudge,
        system: profile_system(),
        user: render(persona, text),
        schema_json: Some(String::from(PROFILE_SCHEMA)),
        temperature: NARRATIVE_AGENT_PERSONA_TEMPERATURE,
        timeout: None,
    }
}

#[cfg(test)]
#[expect(clippy::panic, reason = "测试：未就绪即失败")]
mod tests {
    use super::{ATTEMPTS, PROFILE_SCHEMA, Profile, judge, profile, profile_system};
    use crate::persona::error::{Cause, Error};
    use crate::persona::persona::Persona;
    use kernel::schema::consts::Model;
    use kernel::schema::port::{Ask, Kind, Loud, Pending, Reply, Request};
    use std::future::Future;
    use std::pin::pin;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context, Poll, Waker};
    use support::assert_matches;

    /// 假判定端口的一步脚本。
    #[derive(Clone, Debug)]
    enum Script {
        /// 给出一段原始载荷文本。
        Text(&'static str),
        /// 端口失败（零应答）。
        Fail,
    }

    /// 假判定端口：按序吐脚本，取尽后一律失败；不触网络（`spec:190` 的 Fake 口径）。
    ///
    /// 同时记下发出的请求面（位点 / 系统段 / schema 面），供「本位点请求面自持」断言。
    #[derive(Debug, Default)]
    struct Fake {
        script: Vec<Script>,
        cursor: AtomicUsize,
        seen: Mutex<Vec<(Model, String, Option<String>)>>,
    }

    impl Fake {
        fn new(script: Vec<Script>) -> Self {
            Self {
                script,
                cursor: AtomicUsize::new(0),
                seen: Mutex::new(Vec::new()),
            }
        }

        /// 已发出的请求面（位点、系统段、schema 面）逐条。
        fn seen(&self) -> Vec<(Model, String, Option<String>)> {
            self.seen
                .lock()
                .map(|held| held.clone())
                .unwrap_or_default()
        }
    }

    impl Ask for Fake {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            let index = self.cursor.fetch_add(1, Ordering::SeqCst);
            let step = self.script.get(index).cloned().unwrap_or(Script::Fail);
            if let Ok(mut held) = self.seen.lock() {
                held.push((req.kind, req.system.clone(), req.schema_json.clone()));
            }
            Box::pin(async move {
                match step {
                    Script::Text(text) => Ok(Reply {
                        text: text.to_owned(),
                    }),
                    Script::Fail => Err(Loud {
                        kind: Kind::JsonCallError,
                        note: "fake 端口失败".to_owned(),
                    }),
                }
            })
        }
    }

    /// 最小执行器：假端口的 future 恒就绪，故用空 `Waker` 直接轮询（本 crate 不引 `tokio`）。
    fn block_on<F: Future>(future: F) -> F::Output {
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut future = pin!(future);
        for _ in 0..64 {
            if let Poll::Ready(output) = future.as_mut().poll(&mut cx) {
                return output;
            }
        }
        panic!("测试用 future 未就绪：假端口必须立即返回");
    }

    fn request() -> Request {
        Request {
            model: "fake".to_owned(),
            kind: Model::ConstructionJudge,
            system: "s".to_owned(),
            user: "u".to_owned(),
            schema_json: Some(String::from(PROFILE_SCHEMA)),
            temperature: 0.0,
            timeout: None,
        }
    }

    /// 画像夹具：六必填齐、两可选缺省。
    fn persona() -> Persona {
        Persona {
            freud_id: String::from("林"),
            freud_core_conflict: String::from("索取与自守"),
            freud_defenses: vec![String::from("理智化")],
            jung_archetype: String::from("孤儿"),
            jung_individuation_stage: String::from("分离"),
            consistency_rules: vec![String::from("不轻信承诺")],
            freud_superego: None,
            jung_shadow: None,
        }
    }

    #[test]
    fn ok_payload_deserializes() {
        let port = Fake::new(vec![Script::Text(r#"{"consistent":true,"notes":["a"]}"#)]);
        let profile = block_on(profile(&port, &persona(), "正文"));
        let Ok(profile) = profile else {
            panic!("合法载荷必须解析成功");
        };
        assert_eq!(
            profile,
            Profile {
                consistent: true,
                notes: vec!["a".to_owned()],
            }
        );
    }

    #[test]
    fn the_site_request_face_is_owned_by_this_module() {
        // 位点归属：construction.judge 的位点类别、系统提示词与 schema 面都在本模块自持
        // （一位点一套，§1.8）——调用方给不了提示词，也就写不出第二份字面。
        let port = Fake::new(vec![Script::Text(r#"{"consistent":true,"notes":[]}"#)]);
        let Ok(_) = block_on(profile(&port, &persona(), "正文")) else {
            panic!("合法载荷必须解析成功");
        };
        let seen = port.seen();
        assert_eq!(seen.len(), 1);
        let (kind, system, schema) = &seen[0];
        assert_eq!(*kind, Model::ConstructionJudge);
        assert_eq!(system.as_str(), profile_system().as_str());
        // schema 面非空且为闭合对象 JSON Schema（与 Profile 同源）。
        let schema_text = schema.as_deref().unwrap_or("");
        assert!(!schema_text.is_empty());
        let parsed: serde_json::Value = match serde_json::from_str(schema_text) {
            Ok(val) => val,
            Err(err) => panic!("PROFILE_SCHEMA 必须为合法 JSON：{err}"),
        };
        assert_eq!(
            parsed.get("type").and_then(serde_json::Value::as_str),
            Some("object")
        );
        assert_eq!(
            parsed
                .get("additionalProperties")
                .and_then(serde_json::Value::as_bool),
            Some(false)
        );
        // 系统提示词不许带位点串（位点串是代码事实，由 `Request.kind` 承载）。
        assert!(!system.contains(kind.as_str()));
        // 不许写示例（提示词里出现带值的 JSON 片段即示例）。
        assert!(!system.contains('{'));
    }

    #[test]
    fn unavailable_is_the_port_failure_surface() {
        // 同一原因连续两次 ⇒ 直接上抛 `Unavailable`（不折叠成 Exhausted）。
        let port = Fake::new(vec![Script::Fail, Script::Fail]);
        let error = block_on(judge::<Profile>(&port, &request()));
        assert_matches!(
            error,
            Err(Error::Judge {
                why: Cause::Unavailable
            })
        );
    }

    #[test]
    fn empty_payload_is_its_own_surface() {
        let port = Fake::new(vec![Script::Text("   ")]);
        assert_matches!(
            block_on(judge::<Profile>(&port, &request())),
            Err(Error::Judge { why: Cause::Empty })
        );
    }

    #[test]
    fn envelope_error_is_a_structural_mismatch() {
        let port = Fake::new(vec![Script::Text(r#"{"error":"bad"}"#)]);
        assert_matches!(
            block_on(judge::<Profile>(&port, &request())),
            Err(Error::Judge {
                why: Cause::Mismatch
            })
        );
    }

    #[test]
    fn repeated_malformed_is_reported_as_malformed() {
        let port = Fake::new(vec![
            Script::Text("not json"),
            Script::Text("still not json"),
        ]);
        assert_matches!(
            block_on(judge::<Profile>(&port, &request())),
            Err(Error::Judge {
                why: Cause::Malformed
            })
        );
    }

    #[test]
    fn transient_malformed_recovers_on_retry() {
        let port = Fake::new(vec![
            Script::Text("not json"),
            Script::Text(r#"{"consistent":false,"notes":[]}"#),
        ]);
        let Ok(profile) = block_on(judge::<Profile>(&port, &request())) else {
            panic!("第二次应答合法，必须解析成功");
        };
        assert!(!profile.consistent);
    }

    #[test]
    fn alternating_reasons_end_as_exhausted() {
        // 三次预算、每次原因都不同（不可用 / 坏载荷 / 不可用）⇒ 收口为 `Exhausted`。
        let port = Fake::new(vec![Script::Fail, Script::Text("not json"), Script::Fail]);
        assert_matches!(
            block_on(judge::<Profile>(&port, &request())),
            Err(Error::Judge {
                why: Cause::Exhausted
            })
        );
        // 预算计数与规格锁定值一致（改次数要同时改 ///）。
        assert_eq!(ATTEMPTS, 3);
    }
}
