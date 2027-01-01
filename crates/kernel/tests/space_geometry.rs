//! 分层几何与寻路的验收用例（零网络、零 IO、无 Fake：全场景纯内存构造）。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use kernel::engine::space::{Cell, Exceeded, Form, Layer, Object, Role, Space, Terrain};
use serde_json::{Value, json};
use support::assert_matches;

/// 造一层全 `Ground` 的空间（`z = 0`）。
fn ground_space(w: i32, h: i32) -> Space {
    let mut space = Space::new(w, h, (0, 0));
    let _ = space.layer(0);
    space
}

/// 一行 `w` 格全 `Ground` 的空间（层 0）。
fn row(w: i32) -> Space {
    ground_space(w, 1)
}

/// 在基线档面上加一个多余键，返回加键后的 JSON 文本。
fn with_extra_key(base: &str, key: &str) -> String {
    let mut value: Value = serde_json::from_str(base).expect("基线档面应是合法 JSON");
    let obj = value.as_object_mut().unwrap();
    obj.insert(key.to_string(), Value::Bool(true));
    value.to_string()
}

#[test]
fn passable_rejects_water_and_accepts_ground() {
    let mut space = ground_space(2, 1);
    {
        let layer = space.layer(0);
        layer.terrain_mut()[0] = Terrain::Water;
        layer.terrain_mut()[1] = Terrain::SightBlock;
    }
    assert!(!space.passable(&Cell(0, 0, 0)), "水格不可通行");
    assert!(!space.passable(&Cell(0, 1, 0)), "阻光地形不可通行");
    assert!(!space.passable(&Cell(9, 0, 0)), "不存在的层不可通行");
    assert!(!space.passable(&Cell(0, 7, 0)), "越界格不可通行");

    // 关门格（含于 blocked 列）不可通行。
    {
        let layer = space.layer(0);
        layer.blocked_mut()[0] = true;
    }
    assert!(!space.passable(&Cell(0, 0, 0)), "关门格不可通行");

    // 地面格可通行。
    let plain = ground_space(1, 1);
    assert!(plain.passable(&Cell(0, 0, 0)), "地面格可通行");
}

#[test]
fn reach_splits_components_and_rejects_unstandable_cell() {
    let mut space = row(3);
    space.layer(0).terrain_mut()[1] = Terrain::Water;

    assert_eq!(space.reach(&Cell(0, 1, 0)), None, "水格不可站");
    assert_eq!(space.reach(&Cell(5, 0, 0)), None, "层不存在");
    let left = space.reach(&Cell(0, 0, 0));
    let right = space.reach(&Cell(0, 2, 0));
    assert!(left.is_some(), "左格应在某分量内");
    assert!(right.is_some(), "右格应在某分量内");
    assert_ne!(left, right, "隔水两侧分量号必须不同");
}

#[test]
fn path_returns_route_and_distinguishes_budget_from_disconnected() {
    let space = row(4);
    let a = Cell(0, 0, 0);
    let d = Cell(0, 3, 0);

    let route = space.path(&a, &d, 16).expect("连通时不应是错误");
    assert_eq!(
        route,
        Some(vec![a, Cell(0, 1, 0), Cell(0, 2, 0), d]),
        "最短路应逐格给出"
    );

    // 超预算：可判别错误，不是 None。
    let over = space.path(&a, &d, 1).expect_err("超预算必须是错误");
    assert_matches!(over, Exceeded::Budget { max_len: 1 });

    // 不连通：Ok(None)。
    let mut split = row(3);
    split.layer(0).terrain_mut()[1] = Terrain::Water;
    let none = split
        .path(&Cell(0, 0, 0), &Cell(0, 2, 0), 16)
        .expect("不连通不是预算断");
    assert_eq!(none, None, "不连通返回 Ok(None)");

    // 起终点同格：空路径。
    let same = space.path(&a, &a, 0).expect("同格不是错误");
    assert_eq!(same, Some(Vec::new()));
}

#[test]
fn three_faces_reject_unknown_key() {
    let layer_json = r#"{"z":0,"w":1,"h":1,"terrain":[0],"blocked":[false],"struct":[4],"open":[false],"dust":[0]}"#;
    assert!(
        serde_json::from_str::<Layer>(layer_json).is_ok(),
        "基线层档面应可解析"
    );
    assert!(
        serde_json::from_str::<Layer>(&with_extra_key(layer_json, "extra")).is_err(),
        "层档面多一个键必须失败"
    );

    let object_json = r#"{"id":"o1","kind":"door","name":"门","cell":[0,0,0],"closed":false,"lit":false,"carried_by":null,"hidden":false,"intensity":0.0}"#;
    assert!(
        serde_json::from_str::<Object>(object_json).is_ok(),
        "基线物件档面应可解析"
    );
    assert!(
        serde_json::from_str::<Object>(&with_extra_key(object_json, "extra")).is_err(),
        "物件档面多一个键必须失败"
    );

    let space_json = r#"{"version":1,"producer":"kernel_engine.space","w":2,"h":2,"origin":[0,0],"layers":{},"place_cells":{},"place_areas":{},"sources":[],"objects":[],"rev":0,"city":{},"entrance":{},"groups":{},"footprint":{}}"#;
    assert!(
        serde_json::from_str::<Space>(space_json).is_ok(),
        "基线空间档面应可解析"
    );
    assert!(
        serde_json::from_str::<Space>(&with_extra_key(space_json, "extra")).is_err(),
        "空间档面多一个键必须失败"
    );
}

#[test]
fn lamp_role_is_rejected_at_deserialization() {
    let json = r#"{"version":1,"producer":"kernel_engine.space","w":1,"h":1,"origin":[0,0],"layers":{},"place_cells":{},"place_areas":{},"sources":[[[0,0,0],0.5,"lamp"]],"objects":[],"rev":0,"city":{},"entrance":{},"groups":{},"footprint":{}}"#;
    assert!(
        serde_json::from_str::<Space>(json).is_err(),
        "lamp 角色必须在反序列化期即拒收"
    );
}

#[test]
fn invalidate_bumps_revision_and_forces_recompute() {
    let mut space = row(3);
    let before = space.reach(&Cell(0, 2, 0));
    assert_eq!(before, Some(1), "未改几何时三格同属一个分量");

    // 直改几何：中间格变为不可站。
    space.layer(0).blocked_mut()[1] = true;

    let rev = space.revision();
    space.invalidate();
    assert!(space.revision() > rev, "invalidate 必须自增 rev");

    let after = space.reach(&Cell(0, 2, 0));
    assert_eq!(after, Some(2), "重算后分量号必须与改几何前不同");
}

/// 层档面落地形态：地形列与结构列都落成数字判别值；反序列化回同一值。
///
/// 断言必须逐字比 JSON 值（而非只做往返相等）：解码期数字与词面都收，
/// 只测往返的话，把地形输出从数字改成词面仍会自洽通过（`space.rs:46-58` 的宽容解码口径）。
#[test]
fn layer_wire_shape_is_numeric_terrain_and_numeric_struct() {
    let mut space = Space::new(2, 1, (0, 0));
    {
        let layer = space.layer(0);
        layer.terrain_mut()[0] = Terrain::Water;
        layer.terrain_mut()[1] = Terrain::SightBlock;
        layer.structs_mut()[0] = Form::Wall;
        layer.structs_mut()[1] = Form::Window;
    }

    let layer_json =
        serde_json::to_value(space.layer_of(0).expect("层 0 应存在")).expect("层档面应可序列化");

    assert_eq!(
        layer_json["terrain"],
        json!([2, 1]),
        "地形列必须落成数字判别值（Water=2 / SightBlock=1）"
    );
    assert_eq!(
        layer_json["struct"],
        json!([4, 7]),
        "结构列必须落成数字判别值（Wall=4 / Window=7，`04-世界推演.md:382`）"
    );

    // 反序列化回同一值。
    let back: Layer = serde_json::from_value(layer_json).expect("层档面应可反序列化");
    assert_eq!(
        back.terrain(),
        &[Terrain::Water, Terrain::SightBlock],
        "反序列化后地形列必须回同一值"
    );
    assert_eq!(
        back.structs(),
        &[Form::Wall, Form::Window],
        "反序列化后结构列必须回同一值"
    );
}

/// 缺省层：结构列整列填 `Form::None`（参照 `worldsim/space.py:63` 的 `STRUCT_NONE = 0`）。
#[test]
fn new_layer_defaults_struct_to_none() {
    let mut space = Space::new(3, 1, (0, 0));
    let layer = space.layer(0);
    assert_eq!(
        layer.structs(),
        &[Form::None, Form::None, Form::None],
        "新建层的结构列必须整列填 Form::None"
    );
}

/// 空间档面往返：层内两列的落地形态与往返等值。
#[test]
fn space_round_trip_keeps_numeric_terrain_and_numeric_struct() {
    let mut space = Space::new(2, 1, (0, 0));
    {
        let layer = space.layer(0);
        layer.terrain_mut()[1] = Terrain::Water;
        layer.structs_mut()[0] = Form::Door;
    }

    let value = serde_json::to_value(&space).expect("空间档面应可序列化");
    assert_eq!(
        value["layers"]["0"]["terrain"],
        json!([0, 2]),
        "空间档面里地形列必须落成数字判别值"
    );
    assert_eq!(
        value["layers"]["0"]["struct"],
        json!([5, 0]),
        "空间档面里结构列必须落成数字判别值"
    );

    let back: Space = serde_json::from_value(value).expect("空间档面应可反序列化");
    assert_eq!(back, space, "空间档面往返必须等值");
}

/// 光源角色闭集落成词面；往返后仍回同一角色。
#[test]
fn space_sources_role_lands_as_word() {
    let json_text = r#"{"version":1,"producer":"kernel_engine.space","w":1,"h":1,"origin":[0,0],"layers":{},"place_cells":{},"place_areas":{},"sources":[[[0,0,0],0.5,"window"]],"objects":[],"rev":0,"city":{},"entrance":{},"groups":{},"footprint":{}}"#;
    let space: Space = serde_json::from_str(json_text).expect("基线空间档面应可解析");
    assert_eq!(
        space.sources()[0].2,
        Role::Window,
        "词面 \"window\" 必须解成 Window 角色"
    );

    let value = serde_json::to_value(&space).expect("空间档面应可序列化");
    assert_eq!(
        value["sources"][0][2],
        json!("window"),
        "光源角色必须落成词面"
    );

    let back: Space = serde_json::from_value(value).expect("空间档面应可反序列化");
    assert_eq!(back, space, "含光源的空间档面往返必须等值");
}

/// 结构闭集落成数字判别值；保留空位（3 与 6）不收。
///
/// 结构闭集同时是 `Layer` 的 `struct` 列的值域（该列落数字判别值，`04-世界推演.md:382`），
/// 故此处既断言闭集本身的落地形态，也断言该列走同一套判别值。
/// 反序列化面见 `space.rs:165-192`。
#[test]
fn form_lands_as_numeric_discriminant() {
    let value = serde_json::to_value(Form::Wall).expect("结构闭集应可序列化");
    assert_eq!(value, json!(4), "结构闭集必须落成数字判别值（Wall=4）");

    let back: Form = serde_json::from_value(value).expect("结构闭集应可反序列化");
    assert_eq!(back, Form::Wall, "反序列化必须回同一变体");

    assert!(
        serde_json::from_value::<Form>(json!(3)).is_err(),
        "保留空位 3 必须拒收"
    );
    assert!(
        serde_json::from_value::<Form>(json!(6)).is_err(),
        "保留空位 6 必须拒收"
    );
}

/// 结构列吃参照实现的数字码：`4` 是墙、`5` 是门、`7` 是窗（`worldsim/space.py:19`）。
///
/// 这一条钉住「域对不上」不被兜底映射掩盖：若把 `4` 解成别的变体，参照档里的墙就变成别的东西。
#[test]
fn struct_column_reads_reference_numeric_codes() {
    let mut layer_value = json!({
        "z": 0,
        "w": 4,
        "h": 1,
        "terrain": [0, 0, 0, 0],
        "blocked": [false, false, false, false],
        "struct": [0, 4, 5, 7],
        "open": [false, false, false, false],
        "dust": [0, 0, 0, 0],
    });
    let layer: Layer = serde_json::from_value(layer_value.clone()).expect("参照数字码必须可解析");
    assert_eq!(
        layer.structs(),
        &[Form::None, Form::Wall, Form::Door, Form::Window],
        "结构列必须按 0/4/5/7 解成 None / Wall / Door / Window"
    );

    layer_value["struct"] = json!([6]);
    assert!(
        serde_json::from_value::<Layer>(layer_value).is_err(),
        "保留空位 6 必须拒收，不得静默解成某个合法变体"
    );
}
