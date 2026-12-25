//! crate 级错误根实例化（契约表 01:240-241）：每个 crate 自带一条 `assert_project_error`。
//!
//! 跨 crate 的全表汇总由 `app` 侧的 `project_error_root` 承担（表一 / 表二覆盖全部
//! crate）；本测试因此不依赖任何工作区 crate，也不触网、不写盘。

use kernel::schema::port::{Class, Error, Kind, Loud};

/// 契约表 01:240-241：把一个错误类型钉进 `port::Error` 的类型类。
fn assert_project_error<E: Error>() {}

#[test]
fn crate_level_roots_are_project_errors() {
    assert_project_error::<kernel::schema::error::Error>();
    assert_project_error::<Loud>();
}

/// crate 根的短名 `Error` 只登记一处：归契约错误根 `error::Error`（struct newtype），
/// `port::Error`（根 trait）走全路径 `kernel::schema::port::Error`。
#[test]
fn crate_root_registers_one_error_name() {
    fn same_type<T>(_: &T, _: &T) {}

    let root = kernel::schema::Error("同一类型".to_string());
    let module = kernel::schema::error::Error("同一类型".to_string());
    same_type(&root, &module);
}

#[test]
fn crate_level_roots_are_instantiable() {
    // 表一行：`pub struct Error(pub String)`——细分诊断由载荷字符串承载。
    let contract = kernel::schema::error::Error("契约校验失败：缺字段".to_string());
    assert!(contract.to_string().contains("契约校验失败"));

    // 表一行：`pub struct Loud { kind: Kind, note: String }`。
    let loud = Loud {
        kind: Kind::LlmTimeout,
        note: "上游超时".to_string(),
    };
    assert!(loud.to_string().contains("上游超时"));
    assert!(
        !loud.to_string().contains("LlmTimeout"),
        "Display 走串名（llm_timeout 一类）而不是 Rust 变体名"
    );
    // `Loud::class()` 恒为 `Runtime`（契约表 01:133 / 01:242）。
    assert_eq!(loud.class(), Class::Runtime);
}
