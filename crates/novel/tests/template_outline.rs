//! 大纲模板树测试：`template_gate` / `select_chain` / `build_outline` 的确定性与纯函数性，
//! 以及短链不越界、不 panic。
//!
//! 不读仓库数据、不联网。需要剧情模板库的用例经**测试自建的临时目录** + 公开读面
//! `plot_chain::load_templates` 喂模板；改进程工作目录是进程级副作用，同一测试二进制里的用例
//! 并行跑，故全部磁盘场景收在同一个 `#[test]` 里顺序执行。
#![expect(clippy::unwrap_used, reason = "测试")]

use novel::plot_chain;
use novel::template_outline::{
    build_outline, main_character, psycho_state, score_templates, select_chain, template_gate,
};
use serde_json::{Value, json};

/// 带画像的主角字典（`d.dissection.characters`）：无画像者在前，带画像者在后。
fn dossier() -> Value {
    json!({
        "dissection": {"characters": [
            {"name": "无名氏"},
            {"name": "林昭", "psyche": {
                "accumulation": 0.4,
                "libido_supply": 0.6,
                "narcissistic_supply": 0.5,
                "freud": {"defenses": [{"mechanism": "理智化"}, {"mechanism": "升华"}]}
            }}
        ]}
    })
}

/// 临时模板库：建 `<tmp>/templates/plot.json`（`templates` 为 `None` 时不写该文件）并把工作目录
/// 切进去；`Drop` 复原工作目录并删临时目录。
struct Fixture {
    base: std::path::PathBuf,
    previous: std::path::PathBuf,
}

impl Fixture {
    fn new(tag: &str, templates: Option<Value>) -> Self {
        let base = std::env::temp_dir().join(format!(
            "novel-template-outline-{}-{tag}",
            std::process::id()
        ));
        remove(&base);
        let dir = base.join("templates");
        std::fs::create_dir_all(&dir).unwrap();
        if let Some(templates) = templates {
            std::fs::write(
                dir.join("plot.json"),
                serde_json::to_string(&json!({"templates": templates})).unwrap(),
            )
            .unwrap();
        }
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&base).unwrap();
        Self { base, previous }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        match std::env::set_current_dir(&self.previous) {
            Ok(()) | Err(_) => {}
        }
        remove(&self.base);
    }
}

/// 删临时目录（删不掉只说明系统占用了句柄，不影响断言）。
fn remove(path: &std::path::Path) {
    match std::fs::remove_dir_all(path) {
        Ok(()) | Err(_) => {}
    }
}

/// 四段模板：平→谜面、谜面→危机、真相→平、平→平。
fn four_templates() -> Value {
    json!([
        {"signature": "启程", "shape": "上升", "entry_state": "平",
         "exit_state": "谜面", "tension_exit": 2, "n": 3},
        {"signature": "对峙", "shape": "下降", "entry_state": "谜面",
         "exit_state": "危机", "tension_exit": 4, "n": 9},
        {"signature": "揭示", "shape": "转折", "entry_state": "真相",
         "exit_state": "平", "tension_exit": 3, "n": 5},
        {"signature": "余波", "shape": "收束", "entry_state": "平",
         "exit_state": "平", "tension_exit": 1, "n": 2}
    ])
}

/// 主角：带画像者胜出；无角色 / 无名角色给空对象。
#[test]
fn main_character_prefers_psyche() {
    assert_eq!(main_character(&dossier())["name"], json!("林昭"));
    assert_eq!(main_character(&json!({})), json!({}));
    assert_eq!(
        main_character(&json!({"dissection": {"characters": [{"name": ""}]}})),
        json!({})
    );
}

/// 状态快照：蓄积 / 信任 / 防御 / 层级取自画像；空角色给空名快照。
#[test]
fn psycho_state_reads_profile() {
    let state = psycho_state(&main_character(&dossier()));
    assert_eq!(state["name"], json!("林昭"));
    assert_eq!(state["psyche_present"], json!(true));
    assert_eq!(state["accumulation"], json!(0.4));
    assert_eq!(state["trust"], json!(0.5));
    assert_eq!(state["defense"], json!("理智化"));
    assert_eq!(state["defense_level"], json!(6.0));
    assert_eq!(state["trust_floor"], json!(0.35));

    let empty = psycho_state(&json!({}));
    assert_eq!(empty["name"], json!(""));
    assert_eq!(empty["psyche_present"], json!(false));
    assert_eq!(empty["defense_level"], json!(4.0));
}

/// 模板闸是纯函数：同一（模板, 状态）两次调用逐字相等；信任充足时通过。
#[test]
fn template_gate_is_pure() {
    let state = psycho_state(&main_character(&dossier()));
    let cyclic = json!({"signature": "循环", "entry_state": "平", "exit_state": "谜面",
                        "insertable": true, "tension_exit": 2});
    let first = template_gate(&cyclic, &state);
    assert_eq!(first, template_gate(&cyclic, &state));
    assert!(first.is_empty(), "信任 0.5 >= 0.35 应过闸: {first:?}");
}

/// 危机段要求低层防御：理智化（6）> 危机段所需（2）⇒ 报 OOC 违例。
#[test]
fn template_gate_rejects_high_defense_in_crisis() {
    let state = psycho_state(&main_character(&dossier()));
    let crisis = json!({"signature": "爆发", "entry_state": "平", "exit_state": "危机",
                        "tension_exit": 4});
    let violations = template_gate(&crisis, &state);
    assert_eq!(violations.len(), 1, "清单: {violations:?}");
    assert!(violations[0].contains("OOC"));
    assert_eq!(violations, template_gate(&crisis, &state));

    // 无可判角色时只按结构拼接，不假装判过。
    let anonymous = psycho_state(&json!({}));
    assert!(template_gate(&crisis, &anonymous).is_empty());
}

/// 信任匮乏：循环段在低信任角色上立不住。
#[test]
fn template_gate_rejects_low_trust() {
    let state = psycho_state(&json!({
        "name": "孤影",
        "psyche": {"libido_supply": 0.1, "narcissistic_supply": 0.2}
    }));
    let cyclic = json!({"signature": "循环", "entry_state": "平", "exit_state": "谜面",
                        "insertable": true, "tension_exit": 2});
    let violations = template_gate(&cyclic, &state);
    assert_eq!(violations.len(), 1, "清单: {violations:?}");
    assert!(violations[0].contains("信任匮乏"));
}

/// 打分只用真数据：命中数优先，其次语料支撑数，最后签名升序；两次调用逐字相等。
#[test]
fn score_templates_orders_by_real_data() {
    let anchors = vec![
        json!({"event": "背叛"}),
        json!({"event": "背叛"}),
        json!({"event": "重逢"}),
    ];
    let tpls = vec![
        json!({"signature": "乙", "example_triggers": ["重逢"], "n": 1}),
        json!({"signature": "甲", "example_triggers": ["背叛"], "n": 1}),
        json!({"signature": "丙", "example_triggers": [], "n": 9}),
    ];
    let scored = score_templates(&anchors, &tpls);
    assert_eq!(scored.len(), 3);
    assert_eq!(scored[0].1["signature"], json!("甲"));
    assert_eq!(scored[0].0, vec![String::from("2"), String::from("1")]);
    assert_eq!(scored[1].1["signature"], json!("乙"));
    assert_eq!(scored[2].1["signature"], json!("丙"));
    assert_eq!(scored, score_templates(&anchors, &tpls));
}

/// 模板库场景（同一用例内按序跑，独占进程工作目录）：
///
/// ① 四段库 + 请求 2 段 ⇒ 链条数恰 2，两次调用逐字相等，`build_outline` 逐字相等；
/// ② 四段库 + 请求 9 段 ⇒ 短链（不超过库长），不越界、不 panic；
/// ③ 单段库 + 请求 3 段 ⇒ 短链 1 段，短链本身合法；
/// ④ 库缺失 ⇒ 报告面写明原因、不阻塞（大纲原样返回）。
#[test]
fn library_scenarios_are_deterministic() {
    let character = main_character(&dossier());
    let anchors = vec![json!({"event": "启程"}), json!({"event": "对峙"})];

    // ① 四段库。
    let full = Fixture::new("full", Some(four_templates()));
    assert_eq!(plot_chain::load_templates().unwrap().len(), 4);

    let chain = select_chain(&anchors, 2, Some(&character));
    assert_eq!(
        chain["keys"].as_array().map(Vec::len),
        Some(2),
        "链: {chain}"
    );
    assert_eq!(chain["valid"], json!(true), "两段链应合法: {chain}");
    // 危机段（`对峙`）被精神分析闸排除（主防御层级 6 > 危机段所需 2）。
    assert!(
        chain["gated_out"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item.as_str() == Some("对峙"))),
        "链: {chain}"
    );
    assert_eq!(chain, select_chain(&anchors, 2, Some(&character)));

    // `build_outline`：同一组入参两次调用产出逐字相等；一章时贴一段模板。
    let outline = json!({"title": "题", "chapters": [{"no": 1, "pov": "林昭"}]});
    let first = build_outline(&outline, &anchors, &dossier());
    assert_eq!(first, build_outline(&outline, &anchors, &dossier()));
    assert_eq!(
        first["chain"]["valid"],
        json!(true),
        "报告: {}",
        first["chain"]
    );
    let chapters = first["outline"]["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 1);
    assert!(chapters[0]["剧情模板"].is_object());
    assert_eq!(chapters[0]["剧情模板"]["槽位"], json!("1/1"));
    assert_eq!(chapters[0]["no"], json!(1));
    assert!(first["outline"]["模板链"]["keys"].is_array());
    assert_eq!(first["chain"]["states"]["林昭"]["name"], json!("林昭"));

    // ② 请求 9 段：链条数不超过请求数，且不越界、不 panic（同签名不可连续重复，
    //    非相邻重复允许，故链可以比模板库长）。
    let long = select_chain(&anchors, 9, Some(&character));
    let keys = long["keys"].as_array().unwrap();
    assert!(!keys.is_empty());
    assert!(keys.len() <= 9, "链条数不该超过请求数: {keys:?}");
    assert!(
        keys.iter()
            .all(|key| key.as_str().is_some_and(|k| !k.is_empty()))
    );
    assert_eq!(long, select_chain(&anchors, 9, Some(&character)));
    drop(full);

    // ③ 单段库（「余波」不可连续重复）⇒ 请求 3 段给 1 段短链。
    let single = Fixture::new(
        "single",
        Some(
            json!([{"signature": "余波", "shape": "收束", "entry_state": "平",
                     "exit_state": "平", "tension_exit": 1, "n": 2}]),
        ),
    );
    let short = select_chain(&anchors, 3, Some(&character));
    assert_eq!(
        short["keys"].as_array().map(Vec::len),
        Some(1),
        "短链: {short}"
    );
    assert_eq!(short["keys"][0], json!("余波"));
    assert_eq!(short["valid"], json!(true), "短链本身应合法: {short}");
    assert_eq!(short, select_chain(&anchors, 3, Some(&character)));
    drop(single);

    // ④ 库缺失：链报告失败、大纲不阻塞（章原样留在 outline 里）。
    let bare = Fixture::new("bare", None);
    let report = select_chain(&[], 3, None);
    assert_eq!(report["valid"], json!(false));
    assert_eq!(report["keys"], json!([]));
    assert!(
        report["violations"]
            .as_array()
            .is_some_and(|items| !items.is_empty()),
        "报告: {report}"
    );

    let no_chapter = json!({"title": "题", "chapters": []});
    let degraded = build_outline(&no_chapter, &[], &dossier());
    assert_eq!(degraded["outline"]["title"], json!("题"));
    assert_eq!(degraded["chain"]["valid"], json!(false));
    assert_eq!(degraded["chain"]["violations"][0], json!("大纲没有章"));
    assert_eq!(degraded, build_outline(&no_chapter, &[], &dossier()));

    let with_chapter = json!({"title": "题", "chapters": [{"no": 1}]});
    let degraded = build_outline(&with_chapter, &[], &dossier());
    assert_eq!(degraded["chain"]["valid"], json!(false));
    assert_eq!(
        degraded["outline"]["chapters"].as_array().map(Vec::len),
        Some(1)
    );
    drop(bare);
}
