//! 弧线级预演：跨章四查 + 审查不丢项 + 报告定稿。
//!
//! 三处定型：
//!
//! 五个错误变体与判定语义的映射（变体名逐字来自 `01-契约与错误面.md:193`）：
//!
//! | 变体 | 判定 |
//! |---|---|
//! | `ChapterGap` | 输入章节号不连续（须自 1 起逐章 +1）；预演体章号与输入不对位 |
//! | `EmptyChapter` | 输入章节无事件；某章素材查把「已选依赖」丢成 `not_required`（该章素材需求被清空） |
//! | `DuplicateName` | 主角表的姓名重复（不静默去重） |
//! | `CoverageIncomplete` | 覆盖不全：漏章 / 漏主角 / 漏契约 / 漏素材条目，或造出输入之外的条目 |
//! | `EmptyField` | 字段为空：必填字段缺席、枚举值越界，或原值被改写而失效（`current_goal` 与能力需求） |

use kernel_schema::Digest;
use kernel_schema::material_pack::Authority;
use serde_json::{Map, Value};

/// 版本串（参照实现 `storygen/arc_rehearsal.py:28` 的 `VERSION`）。
const VERSION: &str = "arc-rehearsal.v1";

/// 契约评估的取值闭集（参照实现 `storygen/arc_rehearsal.py:33` 的 `ASSESSMENTS`）。
const ASSESSMENTS: [&str; 4] = [
    "plausible",
    "conditional",
    "unresolved",
    "infeasible_prediction",
];

/// 素材状态的取值闭集（参照实现 `storygen/arc_rehearsal.py:34` 的 `STATUSES`）。
const STATUSES: [&str; 4] = ["available", "missing", "unclear", "not_required"];

/// 「本章不需要素材」的状态字面：把这道状态丢掉即「已选依赖被丢成不需要」。
const NOT_REQUIRED: &str = "not_required";

/// 预演体每章必填的四条字段面（参照实现 `storygen/arc_rehearsal.py:159-161` 的逐字段非空检查）。
const CHAPTER_FIELDS: [&str; 4] = [
    "conditional_forecast",
    "causal_links",
    "time_resource_checks",
    "assumptions",
];

/// 弧线预演的模块级错误面：五个变体，无载荷（判定只给类别，明细由调用方的输入定位）。
///
/// 闭集，不加 `#[non_exhaustive]`：新增变体时每一处 `match` 由编译器报出未处理点。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 章号不连续：输入章节号须自 1 起逐章 +1；预演体的章号须与输入逐章对位。
    #[error("chapter numbers must be contiguous from 1")]
    ChapterGap,
    /// 空章：输入章节无事件，或某章素材查把已选依赖丢成 `not_required`（该章素材需求被清空）。
    #[error("a chapter has no events or lost its required materials")]
    EmptyChapter,
    /// 重名：主角表的姓名重复（不静默去重）。
    #[error("duplicate principal name")]
    DuplicateName,
    /// 覆盖不全：预演体漏章 / 漏主角 / 漏契约 / 漏素材条目，或造出输入之外的条目。
    #[error("coverage is incomplete")]
    CoverageIncomplete,
    /// 字段为空：必填字段缺席、枚举值越界，或原值被改写而失效。
    #[error("a required field is empty or was rewritten")]
    EmptyField,
}

/// 弧线预演的定稿报告（九字段逐字抄自 `05-涌现叙事与小说构造.md:405`）。
#[derive(Clone, Debug)]
pub struct Report {
    /// 版本串，恒为 `arc-rehearsal.v1`。
    pub version: String,
    /// 权威位，恒为 [`Authority::Speculative`]：条件预测而非执行回执。
    pub authority: Authority,
    /// 弧线的章范围标签（`ch1..chN`；无章节时为 `ch0`）。
    pub arc: Value,
    /// 输入面（弧线输入定稿）的摘要。
    pub input_digest: Digest,
    /// 预演草稿体的摘要。
    pub draft_digest: Digest,
    /// 报告自身（除本字段外八个字段）的摘要；`Display` 为 `sha256:` + 64 位十六进制。
    pub report_digest: Digest,
    /// 是否可进细纲阶段：复审面无未决契约 / 无缺位素材 / 未决项为空时为 `true`。
    pub ready_for_detail: bool,
    /// 复审体（`review`）原样落账——定稿报告承载的是复审后的体，不是草稿体。
    pub body: Value,
    /// 未决项（取自复审体的 `unresolved_items`；空白项按参照实现口径丢弃）。
    pub unresolved_items: Vec<String>,
}

/// 全量校验预演体：漏项、已选依赖被丢、能力需求被改写一律当场拒。
///
/// 拒收口径逐条对应五变体（见模块文档的映射表）；参照实现 `storygen/arc_rehearsal.py:144`
/// 的「覆盖不许漏、引用不许造、枚举不许越」三条在这里各自落成具体的 `Err`。
///
/// # Errors
///
/// 见 [`Error`] 的五个变体。
pub fn validate_body(input: &Value, body: &Value) -> Result<(), Error> {
    let chapters = array(input, "chapters");
    if chapters.is_empty() {
        return Err(Error::EmptyChapter);
    }

    // 输入侧章查：章号自 1 起逐章 +1，且每章必须有事件。
    let mut expected: u64 = 0;
    for chapter in chapters {
        let Some(next) = expected.checked_add(1) else {
            return Err(Error::ChapterGap);
        };
        expected = next;
        if chapter.get("no").and_then(Value::as_u64) != Some(expected) {
            return Err(Error::ChapterGap);
        }
        if texts(chapter, "events").is_empty() {
            return Err(Error::EmptyChapter);
        }
    }

    let names = principal_names(input)?;

    if text_field(body, "summary").is_empty() {
        return Err(Error::EmptyField);
    }
    let body_chapters = array(body, "chapters");
    if body_chapters.len() != chapters.len() {
        return Err(Error::CoverageIncomplete);
    }
    for (index, entry) in body_chapters.iter().enumerate() {
        let Some(source) = chapters.get(index) else {
            return Err(Error::CoverageIncomplete);
        };
        if entry.get("no").and_then(Value::as_u64) != source.get("no").and_then(Value::as_u64) {
            return Err(Error::ChapterGap);
        }
        for field in CHAPTER_FIELDS {
            if !filled(entry, field) {
                return Err(Error::EmptyField);
            }
        }
    }

    check_characters(input, body, &names)?;
    check_contracts(input, body)?;
    check_materials(input, body, &names)?;
    Ok(())
}

/// 审查不丢项：复审体先过全量校验，再逐条比对草稿体。
///
/// 三条当场拒（参照实现 `storygen/arc_rehearsal.py:202`）：丢了草稿的素材查项、把已选依赖
/// 丢成 `not_required`、改写能力需求（`key` 或 `need` 任一变动即拒）。
///
/// # Errors
///
/// 复审体自身不成形时透传 [`validate_body`] 的拒收；丢项落 [`Error::CoverageIncomplete`]，
/// 依赖被丢落 [`Error::EmptyChapter`]，能力需求被改写落 [`Error::EmptyField`]。
pub fn validate_review(input: &Value, draft: &Value, review: &Value) -> Result<(), Error> {
    validate_body(input, review)?;

    let draft_items = array(draft, "material_checks");
    let review_items = array(review, "material_checks");
    for (index, original) in draft_items.iter().enumerate() {
        let Some(candidate) = review_items.get(index) else {
            return Err(Error::CoverageIncomplete);
        };
        if text_field(original, "operation") != text_field(candidate, "operation") {
            return Err(Error::CoverageIncomplete);
        }
        if text_field(original, "status") != NOT_REQUIRED
            && text_field(candidate, "status") == NOT_REQUIRED
        {
            return Err(Error::EmptyChapter);
        }
        if requirements(original) != requirements(candidate) {
            return Err(Error::EmptyField);
        }
    }
    Ok(())
}

/// 报告定稿：三枚摘要 + 就绪闸 + 未决项。
pub fn finalize(input: &Value, draft: &Value, review: &Value) -> Report {
    let head = Head {
        version: VERSION.to_string(),
        authority: Authority::Speculative,
        arc: arc_label(input),
        input_digest: digest_of(input),
        draft_digest: digest_of(draft),
        ready_for_detail: is_ready(review),
        body: review.clone(),
        unresolved_items: texts(review, "unresolved_items"),
    };
    // 摘要在装配完整面之后一次算出：`report_digest` 覆盖除自身之外的八个字段，
    // 因此同输入两次定稿逐位相等，且不存在「先占位再覆盖」的中间态。
    let report_digest = digest_of(&facet(&head));
    Report {
        version: head.version,
        authority: head.authority,
        arc: head.arc,
        input_digest: head.input_digest,
        draft_digest: head.draft_digest,
        report_digest,
        ready_for_detail: head.ready_for_detail,
        body: head.body,
        unresolved_items: head.unresolved_items,
    }
}

/// 摘要面的八个字段（报告去掉 `report_digest` 自身）：摘要的取处，不承担对外语义。
#[derive(Debug)]
struct Head {
    /// 见 [`Report::version`]。
    version: String,
    /// 见 [`Report::authority`]。
    authority: Authority,
    /// 见 [`Report::arc`]。
    arc: Value,
    /// 见 [`Report::input_digest`]。
    input_digest: Digest,
    /// 见 [`Report::draft_digest`]。
    draft_digest: Digest,
    /// 见 [`Report::ready_for_detail`]。
    ready_for_detail: bool,
    /// 见 [`Report::body`]。
    body: Value,
    /// 见 [`Report::unresolved_items`]。
    unresolved_items: Vec<String>,
}

/// 取一个键下的值数组；缺键、非对象、非数组一律视为空数组（参照实现的 `or []` 缺省口径）。
fn array<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    match value.get(key) {
        Some(Value::Array(items)) => items.as_slice(),
        _ => &[],
    }
}

/// 取一个标量的文本形态；非字符串与缺席同为 `""`（不做字符串化，避免把数字当名字）。
fn text(value: &Value) -> &str {
    value.as_str().map(str::trim).unwrap_or("")
}

/// 取一个键下的文本；缺键或非字符串为 `""`。
fn text_field(value: &Value, key: &str) -> String {
    value
        .get(key)
        .map(|item| text(item).to_string())
        .unwrap_or_default()
}

/// 取一个键下的文本数组：逐项 `trim`，空白项丢弃（参照实现 `str(x or "").strip()` 的过滤口径）。
fn texts(value: &Value, key: &str) -> Vec<String> {
    array(value, key)
        .iter()
        .map(|item| text(item).to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

/// 章查的「该字段非空」判据：**数组与标量两形态都算填了**。
fn filled(entry: &Value, field: &str) -> bool {
    match entry.get(field) {
        Some(Value::Array(items)) => items.iter().any(|item| !text(item).is_empty()),
        Some(other) => !text(other).is_empty(),
        None => false,
    }
}

/// 主角表：姓名逐条非空且不重复（变体判定见模块文档的映射表）。
fn principal_names(input: &Value) -> Result<Vec<String>, Error> {
    let mut names: Vec<String> = Vec::new();
    for character in array(input, "characters") {
        let name = text_field(character, "name");
        if name.is_empty() {
            return Err(Error::EmptyField);
        }
        if names.contains(&name) {
            return Err(Error::DuplicateName);
        }
        names.push(name);
    }
    Ok(names)
}

/// 输入表里某主角的目标（须原样保留到预演体的 `current_goal`）；无此人为 `""`。
fn goal_of(input: &Value, name: &str) -> String {
    for character in array(input, "characters") {
        if text_field(character, "name") == name {
            return text_field(character, "goal");
        }
    }
    String::new()
}

/// 人物冲突查：有条目的人须是输入主角、目标逐字一致、冲突项非空，且不漏任何主角。
fn check_characters(input: &Value, body: &Value, names: &[String]) -> Result<(), Error> {
    let mut seen: Vec<String> = Vec::new();
    for entry in array(body, "character_conflicts") {
        let name = text_field(entry, "character");
        if !names.contains(&name) {
            return Err(Error::CoverageIncomplete);
        }
        if text_field(entry, "current_goal") != goal_of(input, &name) {
            return Err(Error::EmptyField);
        }
        if texts(entry, "conflicts").is_empty() {
            return Err(Error::EmptyField);
        }
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    if names.iter().any(|name| !seen.contains(name)) {
        return Err(Error::CoverageIncomplete);
    }
    Ok(())
}

/// 契约查：每条判定须对输入契约、评估在闭集内、条件项非空，且输入契约逐条被覆盖。
fn check_contracts(input: &Value, body: &Value) -> Result<(), Error> {
    let contracts = texts(input, "contracts");
    let mut covered: Vec<String> = Vec::new();
    for entry in array(body, "contract_checks") {
        let contract = text_field(entry, "contract");
        if !contracts.contains(&contract) {
            return Err(Error::CoverageIncomplete);
        }
        let assessment = text_field(entry, "assessment");
        if !ASSESSMENTS.contains(&assessment.as_str()) {
            return Err(Error::EmptyField);
        }
        if texts(entry, "conditions").is_empty() {
            return Err(Error::EmptyField);
        }
        if !covered.contains(&contract) {
            covered.push(contract);
        }
    }
    if contracts.iter().any(|contract| !covered.contains(contract)) {
        return Err(Error::CoverageIncomplete);
    }
    Ok(())
}

/// 素材查：逐章一一对应（参照实现 `draft_body` 每章产一条，次序即章序）。
///
/// 三条判定落在这里：条目缺章（`CoverageIncomplete`）、已选依赖被丢成 `not_required`
/// （`EmptyChapter`）、能力需求的 `key` 集合被改写（`EmptyField`）；资源引用不许造
/// （`CoverageIncomplete`）。
fn check_materials(input: &Value, body: &Value, names: &[String]) -> Result<(), Error> {
    let chapters = array(input, "chapters");
    let materials = array(body, "material_checks");
    if materials.len() != chapters.len() {
        return Err(Error::CoverageIncomplete);
    }
    let known = texts(input, "known");
    for (index, entry) in materials.iter().enumerate() {
        let Some(source) = chapters.get(index) else {
            return Err(Error::CoverageIncomplete);
        };
        if text_field(entry, "operation").is_empty() || text_field(entry, "explanation").is_empty()
        {
            return Err(Error::EmptyField);
        }
        let status = text_field(entry, "status");
        if !STATUSES.contains(&status.as_str()) {
            return Err(Error::EmptyField);
        }
        let mut participants = texts(source, "participants");
        if !participants.is_empty() && status == NOT_REQUIRED {
            return Err(Error::EmptyChapter);
        }
        // 能力需求须恰为本章「参演主角」的 key 集合（参照实现只给主角发需求）。
        participants.retain(|name| names.contains(name));
        participants.sort();
        participants.dedup();
        if requirement_keys(entry) != participants {
            return Err(Error::EmptyField);
        }
        for reference in texts(entry, "resource_refs") {
            if !names.contains(&reference) && !known.contains(&reference) {
                return Err(Error::CoverageIncomplete);
            }
        }
    }
    Ok(())
}

/// 能力需求的 key 集合（去重并按升序，比较不依赖条目次序）。
fn requirement_keys(item: &Value) -> Vec<String> {
    let mut keys: Vec<String> = array(item, "capability_requirements")
        .iter()
        .map(|entry| text_field(entry, "key"))
        .filter(|key| !key.is_empty())
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// 能力需求的 `(key, need)` 全量（保留 `need`，因此「改写需求」与「删需求」都可检出）。
fn requirements(item: &Value) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = array(item, "capability_requirements")
        .iter()
        .map(|entry| (text_field(entry, "key"), text_field(entry, "need")))
        .filter(|(key, _)| !key.is_empty())
        .collect();
    pairs.sort();
    pairs.dedup();
    pairs
}

/// 就绪闸：复审面无未决 / 不可行契约、无缺位 / 不明素材、未决项为空时方可进细纲。
///
/// 参照实现 `storygen/arc_rehearsal.py:255-264`；`ready_for_detail` 只是出声与入账，
/// 不拦渲染（`05-涌现叙事与小说构造.md:405` 旁的「有意偏差」段）。
fn is_ready(review: &Value) -> bool {
    let contracts_settled = array(review, "contract_checks").iter().all(|entry| {
        let assessment = text_field(entry, "assessment");
        assessment != "unresolved" && assessment != "infeasible_prediction"
    });
    let materials_settled = array(review, "material_checks").iter().all(|entry| {
        let status = text_field(entry, "status");
        status != "missing" && status != "unclear"
    });
    contracts_settled && materials_settled && texts(review, "unresolved_items").is_empty()
}

/// 弧线标签：`ch1..chN`（参照实现 `storygen/arc_rehearsal.py:265` 的 `f"ch1..ch{N}"`）。
fn arc_label(input: &Value) -> Value {
    let count = array(input, "chapters").len();
    let mut label = String::with_capacity(16);
    if count == 0 {
        label.push_str("ch0");
    } else {
        label.push_str(&format!("ch1..ch{count}"));
    }
    Value::String(label)
}

/// 值树的摘要：canonical JSON 后取摘要（键序稳定，故同输入逐位相等）。
///
/// `canonical_json` 的失败面是「装不进 canonical 口径的浮点」（`kernel_schema::value` 的
/// 值域闸）；`finalize` 签名没有失败通道，故退到 `serde_json` 的默认序列化（仍确定），
/// 再退到空文本——两级退化只防不可表示的值，不改变可表示值的摘要，且两个退路都不 panic。
fn digest_of(value: &Value) -> Digest {
    if let Ok(canonical) = kernel_schema::canonical_json(value) {
        return Digest::of_text(&canonical);
    }
    if let Ok(fallback) = serde_json::to_string(value) {
        return Digest::of_text(&fallback);
    }
    Digest::of_text("")
}

/// 报告的摘要面：除 `report_digest` 自身之外的八个字段。
///
/// 一次 `extend` 装配八键：`Map::insert` 返回旧值（`Option<Value>`，`#[must_use]`），
/// 逐键 `insert` 只能靠吞掉返回值消警，故这里改用 `Extend`——键面固定为八键，
/// 不产生「旧值被覆盖」的分支，语义上也没有可丢的信号。
fn facet(head: &Head) -> Value {
    let mut map = Map::new();
    map.extend([
        ("version".to_string(), Value::String(head.version.clone())),
        (
            "authority".to_string(),
            Value::String(head.authority.as_str().to_string()),
        ),
        ("arc".to_string(), head.arc.clone()),
        (
            "input_digest".to_string(),
            Value::String(head.input_digest.to_string()),
        ),
        (
            "draft_digest".to_string(),
            Value::String(head.draft_digest.to_string()),
        ),
        (
            "ready_for_detail".to_string(),
            Value::Bool(head.ready_for_detail),
        ),
        ("body".to_string(), head.body.clone()),
        (
            "unresolved_items".to_string(),
            Value::Array(
                head.unresolved_items
                    .iter()
                    .map(|item| Value::String(item.clone()))
                    .collect(),
            ),
        ),
    ]);
    Value::Object(map)
}
