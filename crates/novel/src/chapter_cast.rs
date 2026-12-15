//! 按章激活：一章的登场名单、简报、缺席主角与群演坐标。
//!
//! 两处定型：
//!
//! 坐标是**指派出来的寻址方案，不是世界事实**（参照实现 `locate` 的文档段）：同一 (章号,
//! 姓名) 恒得同一格，渲染面据此写相对方位，不冒充推演产物。

use kernel_schema::Digest;
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{GRID, SPREAD};
use serde_json::map::Entry as Slot;
use serde_json::{Map, Value};

/// 策略串：本轮激活策略的版本号（参照实现 `storygen/chapter_cast.py:20`）。
pub const POLICY: &str = "cast-activation.v1";

/// 一章的激活：计划参演者 ∪ 主角名册，每人给 `{tier, source}` 两键。
///
/// 产出三键：`policy`（传入的策略串原样落账）、`chapter`（章的 `no`；缺键为 `null`）、
/// `cast`（姓名 → `{tier, source}`）。同输入两次调用逐字相等（纯函数，无随机、无 IO）。
///
/// 席位口径（参照实现 `storygen/chapter_cast.py:23`）：计划参演者里在主角名册内的记
/// `principal`、否则 `support`，来源记 `plan`；主角名册里计划未点名的补记 `principal` +
/// `roster`——「计划外缺席」是结构发现，交由编剧室 facts 官出白名单警告。
pub fn activate(chapter: &Value, principal_names: &[String], policy: &str) -> Value {
    let principals = trimmed(principal_names);
    let mut cast = Map::new();
    for participant in texts(chapter, "participants") {
        let tier = if principals.contains(&participant) {
            "principal"
        } else {
            "support"
        };
        // 计划参演者先到先得：同名重复只留首次（席位不因重复而翻面）——
        // 「键已存在」是**预期分支**（重复出现即保留首次），故显式列出 `Occupied` 而非吞掉。
        match cast.entry(participant) {
            Slot::Vacant(slot) => {
                slot.insert(seat(tier, "plan"));
            }
            Slot::Occupied(_) => {}
        }
    }
    for principal in &principals {
        // 名册补席：计划未点名的主角记 `roster` 来源（计划外的缺席是结构发现）。
        match cast.entry(principal.clone()) {
            Slot::Vacant(slot) => {
                slot.insert(seat("principal", "roster"));
            }
            Slot::Occupied(_) => {}
        }
    }
    let mut result = Map::new();
    let chapter_no = chapter.get("no").cloned().unwrap_or(Value::Null);
    result.extend([
        ("policy".to_string(), Value::String(policy.to_string())),
        ("chapter".to_string(), chapter_no),
        ("cast".to_string(), Value::Object(cast)),
    ]);
    Value::Object(result)
}

/// 登场名单 → 提示词简报（渲染的显式登场约束；给了坐标面时附相对方位）。
///
/// 第一行给主角与配角（各自按名升序、以 `、` 连接；主角为空时写 `无`，配角为空则省去该段）；
/// 第二行只在坐标面里确有 `x`/`y` 的成员时出现。字符串直接写进同一支 `String`，不造中间串。
pub fn brief(cast_result: &Value, coords: Option<&Value>) -> String {
    let mut principals: Vec<&String> = Vec::new();
    let mut supports: Vec<&String> = Vec::new();
    for (name, seat) in entries(cast_result, "cast") {
        if text_field(seat, "tier") == "principal" {
            principals.push(name);
        } else {
            supports.push(name);
        }
    }
    principals.sort();
    supports.sort();

    let mut out = String::with_capacity(96);
    out.push_str("登场名单(白名单): 主角 ");
    push_joined(&mut out, &principals, '、', "无");
    if !supports.is_empty() {
        out.push_str("；配角 ");
        push_joined(&mut out, &supports, '、', "无");
    }

    let Some(coords) = coords else {
        return out;
    };
    let mut placed: Vec<(&String, &Value)> = coords
        .as_object()
        .map(|map| map.iter().collect())
        .unwrap_or_default();
    placed.retain(|(_, cell)| cell.get("x").is_some() && cell.get("y").is_some());
    placed.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    if placed.is_empty() {
        return out;
    }
    out.push_str("\n登场坐标(寻址, 写相对方位用): ");
    for (index, (name, cell)) in placed.iter().enumerate() {
        if index > 0 {
            out.push('；');
        }
        let x = cell.get("x").cloned().unwrap_or(Value::Null);
        let y = cell.get("y").cloned().unwrap_or(Value::Null);
        out.push_str(&format!("{name}({x},{y})"));
    }
    out
}

/// 主角席整章未登场者（结构发现，评审面出白名单警告）。
///
/// 判定是「姓名是否出现在正文里」的朴素包含（参照实现 `storygen/chapter_cast.py:52`：
/// `n not in p`）—— 不做分词、不做别名归一；返回名单按名升序，故同输入可复现。
pub fn absent_principals(cast_result: &Value, prose: &str) -> Vec<String> {
    let mut absent: Vec<String> = entries(cast_result, "cast")
        .filter(|(name, seat)| {
            text_field(seat, "tier") == "principal" && !prose.contains(name.as_str())
        })
        .map(|(name, _)| name.clone())
        .collect();
    absent.sort();
    absent
}

/// 群演坐标：每个成员获稳定网格落点，输出 `姓名 → {x, y, home, tier, policy}`。
///
/// 有住址（`homes` 里给了初始地点）的人以地点为锚、在同地邻格 ±[`SPREAD`] 内确定性抖动；
/// 无住址的人按 `章号|姓名` 散布。无 `cast` 面（或 `cast` 为空）时返回空对象 —— 即
/// 「未定位」，不 panic。落点的派生只调 L1 的 [`Digest`]（全项目唯一指纹面），
/// 本模块不自写摘要算法。
pub fn locate(cast_result: &Value, homes: Option<&Value>, policy: &str) -> Value {
    let chapter_key = chapter_key(cast_result);
    let mut out = Map::new();
    for (name, seat) in entries(cast_result, "cast") {
        let home = homes
            .map(|homes| text_field(homes, name))
            .unwrap_or_default();
        let (x, y) = if home.is_empty() {
            let scatter = Digest::of_text(&joined(&[chapter_key.as_str(), name.as_str()]));
            (
                cell(scatter.as_bytes(), 0, GRID),
                cell(scatter.as_bytes(), 1, GRID),
            )
        } else {
            let anchor = Digest::of_text(&home);
            let jitter = Digest::of_text(&joined(&["j", name.as_str()]));
            let span = 2 * SPREAD + 1;
            let shift = |slot: usize| cell(jitter.as_bytes(), slot, span) + GRID - SPREAD;
            (
                (cell(anchor.as_bytes(), 0, GRID) + shift(0)) % GRID,
                (cell(anchor.as_bytes(), 1, GRID) + shift(1)) % GRID,
            )
        };
        let mut placed = Map::new();
        placed.extend([
            ("x".to_string(), Value::from(x)),
            ("y".to_string(), Value::from(y)),
            (
                "home".to_string(),
                if home.is_empty() {
                    Value::Null
                } else {
                    Value::String(home)
                },
            ),
            ("tier".to_string(), Value::String(text_field(seat, "tier"))),
            ("policy".to_string(), Value::String(policy.to_string())),
        ]);
        // 同一个姓名在同一章只出一格（`entries` 迭代的是对象键，键恒唯一）：
        // 覆盖即 `locate` 的既定语义（同输入逐字相等），故用赋值表达而非 `insert` 的返回值。
        *out.entry(name.clone()).or_insert(Value::Null) = Value::Object(placed);
    }
    Value::Object(out)
}

/// 席位表：`{tier, source}` 两键。
fn seat(tier: &str, source: &str) -> Value {
    let mut map = Map::new();
    map.extend([
        ("tier".to_string(), Value::String(tier.to_string())),
        ("source".to_string(), Value::String(source.to_string())),
    ]);
    Value::Object(map)
}

/// 一个对象键下的 `(姓名, 值)` 迭代；缺键、非对象为空（`or {}` 缺省口径）。
fn entries<'a>(value: &'a Value, key: &'a str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    value
        .get(key)
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|map| map.iter())
}

/// 章号文本：数字原样、字符串取原值、其余记 `0`（参照实现的 `cast_result.get('chapter')` 取值）。
fn chapter_key(cast_result: &Value) -> String {
    match cast_result.get("chapter") {
        Some(Value::Number(num)) => num.to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => String::from("0"),
    }
}

/// 名称列表的裁剪：逐项 `trim`、空白项丢弃、重复项只留首次出现。
fn trimmed(names: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if !name.is_empty() && !out.iter().any(|seen| seen == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// 一个键下的文本数组：逐项 `trim`、空白项丢弃（参照实现的 `str(x or "").strip()` 过滤口径）。
fn texts(value: &Value, key: &str) -> Vec<String> {
    match value.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().unwrap_or("").trim().to_string())
            .filter(|item| !item.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

/// 取一个键下的文本；缺键或非字符串为 `""`。
fn text_field(value: &Value, key: &str) -> String {
    match value.get(key) {
        Some(Value::String(text)) => text.trim().to_string(),
        _ => String::new(),
    }
}

/// 拼接若干 `&str`（分隔用 `|`，与参照实现的 `f"{a}|{b}"` 键形同源），不造 `format!` 串。
fn joined(parts: &[&str]) -> String {
    let mut out = String::with_capacity(32);
    for (index, part) in parts.iter().enumerate() {
        if index > 0 {
            out.push('|');
        }
        out.push_str(part);
    }
    out
}

/// 把名字列表按分隔符连接进 `out`；空列表时写 `empty`（参照实现的 `'、'.join(...) or '无'`）。
fn push_joined(out: &mut String, names: &[&String], separator: char, empty: &str) {
    if names.is_empty() {
        out.push_str(empty);
        return;
    }
    for (index, name) in names.iter().enumerate() {
        if index > 0 {
            out.push(separator);
        }
        out.push_str(name.as_str());
    }
}

/// 从摘要字节派生一格度数：`slot` 选八字节窗口（0 或 1），结果落在 `0..modulus`。
///
/// 逐字节移位累加，不写 `as` 截断；`modulus == 0` 时返回 0（不除零）。
fn cell(bytes: &[u8; 32], slot: usize, modulus: u64) -> u64 {
    if modulus == 0 {
        return 0;
    }
    let mut acc: u64 = 0;
    for byte in bytes.iter().skip(slot * 8).take(8) {
        acc = (acc << 8) | u64::from(*byte);
    }
    acc % modulus
}
