//! schema 注册表：每个位点的 schema 从只读注册表取；`schema_for` 对 41 个变体穷尽。
//!
//! 全内存构造：不发网络、不起服务。

use kernel_schema::consts::Model;
use llm_client::grammar::Registry;

/// 四份互不相同的 schema 文本（**测试夹具**）。
///
/// 生产侧各相的 schema 字面由 `app::wiring` 注入注册表（`Registry::new`）——本模块与
/// 本测试都不内联「某位点的 schema」（§5.4 grammar 行判据）。这里用四份文本轮换，
/// 是为了让「取错位点」这类缺陷在断言里露出来（返回值必须逐字等于登记的那份）。
const SCHEMAS: [&str; 4] = [
    r#"{"type":"object","required":["judge"]}"#,
    r#"{"type":"object","required":["narrator"]}"#,
    r#"{"type":"object","required":["chapter"]}"#,
    r#"{"type":"object","required":["agent"]}"#,
];

/// 装配期构造的注册表：每个位点各登记一份 schema 文本。
fn registry() -> Registry {
    let entries: Vec<(Model, &'static str)> = Model::ALL
        .iter()
        .enumerate()
        .map(|(i, kind)| (*kind, SCHEMAS[i % SCHEMAS.len()]))
        .collect();
    Registry::new(&entries)
}

#[test]
fn every_site_serves_its_schema_from_the_registry() {
    assert_eq!(Model::ALL.len(), 41);
    let reg = registry();
    for (i, kind) in Model::ALL.iter().enumerate() {
        assert_eq!(
            reg.schema_for(*kind),
            Some(SCHEMAS[i % SCHEMAS.len()]),
            "位点 {:?} 的 schema 必须逐字等于注册表里登记的那份",
            kind
        );
    }
}

#[test]
fn unregistered_site_has_no_schema() {
    let reg = Registry::new(&[]);
    for kind in Model::ALL {
        assert_eq!(reg.schema_for(*kind), None);
    }
}

#[test]
fn a_single_entry_serves_only_its_own_site() {
    let reg = Registry::new(&[(Model::JudgeClassify, SCHEMAS[0])]);
    assert_eq!(reg.schema_for(Model::JudgeClassify), Some(SCHEMAS[0]));
    for kind in Model::ALL {
        if *kind != Model::JudgeClassify {
            assert_eq!(reg.schema_for(*kind), None);
        }
    }
}
