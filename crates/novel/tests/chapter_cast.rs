//! `novel::chapter_cast` 的验收：激活的确定性、缺席主角名单、无坐标面时的「未定位」、
//! 简报的换行形态与策略串落账。

#![expect(clippy::unwrap_used, reason = "测试")]

use serde_json::{Value, json};

use novel::chapter_cast::{POLICY, absent_principals, activate, brief, locate};

/// 一章的计划面：两名参演者（其中乙不在主角名册内）。
fn chapter() -> Value {
    json!({
        "no": 3,
        "title": "第三回",
        "participants": ["甲", "乙"]
    })
}

/// 主角名册：甲在册，丙在册但计划未点名（应补记 roster 席）。
fn principals() -> Vec<String> {
    vec!["甲".to_string(), "丙".to_string()]
}

#[test]
fn activate_is_deterministic() {
    let first = activate(&chapter(), &principals(), POLICY);
    let second = activate(&chapter(), &principals(), POLICY);
    assert_eq!(
        first, second,
        "同一 (chapter, principal_names, policy) 两次调用逐字相等"
    );
    assert_eq!(first.to_string(), second.to_string());
}

#[test]
fn activate_seats_plan_and_roster() {
    let cast = activate(&chapter(), &principals(), POLICY);
    assert_eq!(cast["policy"], json!(POLICY));
    assert_eq!(cast["chapter"], json!(3));
    // 计划参演者甲：principal + plan；乙不在名册：support + plan；
    // 名册里的丙计划未点名：principal + roster。
    assert_eq!(
        cast["cast"]["甲"],
        json!({"tier": "principal", "source": "plan"})
    );
    assert_eq!(
        cast["cast"]["乙"],
        json!({"tier": "support", "source": "plan"})
    );
    assert_eq!(
        cast["cast"]["丙"],
        json!({"tier": "principal", "source": "roster"})
    );
}

#[test]
fn activate_records_policy_verbatim() {
    // 策略按版本并存：传入的串原样落账，本模块不校验、不改写、不回落。
    let other = "cast-activation.v0";
    let cast = activate(&chapter(), &principals(), other);
    assert_eq!(cast["policy"], json!(other));
}

#[test]
fn activate_defaults_on_malformed_input() {
    // 不成形输入走缺省值语义（本模块零错误面）：缺键只有空 cast，非对象只有空面。
    let empty = json!({});
    let cast = activate(&empty, &[], POLICY);
    assert_eq!(cast["chapter"], Value::Null);
    assert_eq!(cast["cast"], json!({}));

    let not_object = json!("不是对象");
    let cast = activate(&not_object, &principals(), POLICY);
    assert_eq!(
        cast["cast"]["甲"],
        json!({"tier": "principal", "source": "roster"})
    );
}

#[test]
fn brief_lists_cast_and_omits_empty_support() {
    let cast = activate(&chapter(), &principals(), POLICY);
    let text = brief(&cast, None);
    assert!(
        text.starts_with("登场名单(白名单): 主角 丙、甲"),
        "实际：{text}"
    );
    assert!(text.contains("；配角 乙"), "实际：{text}");
    assert!(!text.contains('\n'), "无坐标面时不追加坐标行：{text}");

    // 配角为空则省去该段；主角为空时写「无」。
    let only_principals = json!({
        "cast": {"甲": {"tier": "principal", "source": "plan"}}
    });
    let text = brief(&only_principals, None);
    assert_eq!(text, "登场名单(白名单): 主角 甲");

    let nobody = json!({"cast": {}});
    assert_eq!(brief(&nobody, None), "登场名单(白名单): 主角 无");
}

#[test]
fn brief_appends_coords_line_when_given() {
    let cast = activate(&chapter(), &principals(), POLICY);
    let coords = json!({"甲": {"x": 1, "y": 2}, "乙": {"x": 7, "y": 9}});
    let text = brief(&cast, Some(&coords));
    assert!(
        text.contains("\n登场坐标(寻址, 写相对方位用): "),
        "实际：{text}"
    );
    assert!(text.contains("甲(1,2)"), "实际：{text}");
    assert!(text.contains("乙(7,9)"), "实际：{text}");

    // 坐标面里没有可用坐标时不追加空行。
    let empty = json!({});
    assert!(!brief(&cast, Some(&empty)).contains('\n'));
}

#[test]
fn absent_principals_reports_missing_names() {
    let cast = activate(&chapter(), &principals(), POLICY);
    // 正文只提甲：丙是主角却整章未登场 ⇒ 名单非空且只含丙。
    let absent = absent_principals(&cast, "甲推门而入，屋里空无一人。");
    assert_eq!(absent, vec!["丙".to_string()]);
    assert!(!absent.is_empty());

    // 主角都在场 ⇒ 空名单（配角乙不在场不算主角缺席）。
    let present = absent_principals(&cast, "甲与丙对坐，乙在门外。");
    assert!(present.is_empty(), "实际：{present:?}");
}

#[test]
fn locate_without_coordinate_face_is_unlocated() {
    // 没有 cast 面 ⇒ 空对象（「未定位」），不 panic。
    let nothing = json!({});
    let placed = locate(&nothing, None, POLICY);
    assert_eq!(placed, json!({}));

    // cast 为空同样给空对象。
    let empty_cast = json!({"chapter": 3, "cast": {}});
    assert_eq!(locate(&empty_cast, None, POLICY), json!({}));
}

#[test]
fn locate_is_deterministic_and_bounded() {
    let cast = activate(&chapter(), &principals(), POLICY);
    let first = locate(&cast, None, POLICY);
    let second = locate(&cast, None, POLICY);
    assert_eq!(first, second, "同一 cast 两次定位逐字相等");

    // 每个成员都落在网格内，且带上宿位/席位/策略三键。
    for name in ["甲", "乙", "丙"] {
        let cell = &first[name];
        let x = cell["x"].as_u64().unwrap();
        let y = cell["y"].as_u64().unwrap();
        assert!(x < 64, "{name} 的 x 越界：{x}");
        assert!(y < 64, "{name} 的 y 越界：{y}");
        assert_eq!(cell["home"], Value::Null);
        assert_eq!(cell["policy"], json!(POLICY));
        assert!(cell["tier"].as_str().is_some());
    }
}

#[test]
fn locate_anchors_on_home() {
    let cast = activate(&chapter(), &principals(), POLICY);
    let homes = json!({"甲": "城东旧宅"});
    let first = locate(&cast, Some(&homes), POLICY);
    let second = locate(&cast, Some(&homes), POLICY);

    // 有住址时宿位原样回显、定位仍确定，且每个成员都拿到落点。
    assert_eq!(first["甲"]["home"], json!("城东旧宅"));
    assert_eq!(first["甲"], second["甲"], "有住址时定位仍确定");
    assert_eq!(first.as_object().unwrap().len(), 3, "三名成员各一格");
    // 住址只锚定本人：没给住址的成员宿位仍为空。
    assert_eq!(first["乙"]["home"], Value::Null);
}
