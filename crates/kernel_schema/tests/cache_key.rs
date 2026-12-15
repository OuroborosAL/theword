//! 缓存键：同输入两次逐字节相等；七个占位符各改一个 ⇒ 键必不同。

use kernel_schema::cache::{Parts, cache_key};
use kernel_schema::model::Digest;

/// 基准入参：七个占位符各取一个非空值。
fn parts() -> Parts {
    Parts {
        model: "model-a".to_string(),
        kind: "judge.classify".to_string(),
        system: "system prompt".to_string(),
        user: "user prompt".to_string(),
        schema_json: "{\"type\":\"object\"}".to_string(),
        temperature: 0.7,
        max_new: 512,
    }
}

#[test]
fn same_input_gives_byte_equal_key() {
    let first = cache_key(&parts());
    let second = cache_key(&parts());
    assert_eq!(first.as_bytes(), second.as_bytes());
    assert_eq!(first, second);
}

#[test]
fn key_is_sha256_of_the_seven_placeholder_string() {
    let p = parts();
    let expected = format!(
        "llmcache|2|{}|{}|{}|{}|{}|{:.6}|{}",
        p.model,
        p.kind,
        Digest::of_text(&p.system).to_hex(),
        Digest::of_text(&p.user).to_hex(),
        Digest::of_text(&p.schema_json).to_hex(),
        p.temperature,
        p.max_new,
    );
    assert_eq!(cache_key(&p), Digest::of_text(&expected));
}

#[test]
fn each_of_the_seven_placeholders_changes_the_key() {
    let base = cache_key(&parts());

    let mut variants: Vec<Parts> = Vec::new();

    let mut v = parts();
    v.model = "model-b".to_string();
    variants.push(v);

    let mut v = parts();
    v.kind = "judge.cause".to_string();
    variants.push(v);

    let mut v = parts();
    v.system = "system prompt (2)".to_string();
    variants.push(v);

    let mut v = parts();
    v.user = "user prompt (2)".to_string();
    variants.push(v);

    let mut v = parts();
    v.schema_json = "{\"type\":\"array\"}".to_string();
    variants.push(v);

    let mut v = parts();
    v.temperature = 0.8;
    variants.push(v);

    let mut v = parts();
    v.max_new = 1024;
    variants.push(v);

    assert_eq!(variants.len(), 7);
    for variant in &variants {
        assert_ne!(cache_key(variant).as_bytes(), base.as_bytes());
    }
}

#[test]
fn temperature_is_fixed_to_six_decimals() {
    // 六位定点下的舍入差异不改变键：0.75 与 0.7500001 都落成 "0.750000"。
    let mut a = parts();
    a.temperature = 0.75;
    let mut b = parts();
    b.temperature = 0.7500001;
    assert_eq!(cache_key(&a).as_bytes(), cache_key(&b).as_bytes());

    // 超过六位定点即分键：0.75 与 0.751 落成不同的六位定点。
    let mut c = parts();
    c.temperature = 0.751;
    assert_ne!(cache_key(&a).as_bytes(), cache_key(&c).as_bytes());
}

#[test]
fn the_seven_variants_are_pairwise_distinct() {
    // 两两互异：七个占位符各改一个 ⇒ 七个键互不相同（不只是「都不同于基准」）。
    let mut variants: Vec<Parts> = Vec::new();

    let mut v = parts();
    v.model = "model-b".to_string();
    variants.push(v);

    let mut v = parts();
    v.kind = "judge.cause".to_string();
    variants.push(v);

    let mut v = parts();
    v.system = "system prompt (2)".to_string();
    variants.push(v);

    let mut v = parts();
    v.user = "user prompt (2)".to_string();
    variants.push(v);

    let mut v = parts();
    v.schema_json = "{\"type\":\"array\"}".to_string();
    variants.push(v);

    let mut v = parts();
    v.temperature = 0.8;
    variants.push(v);

    let mut v = parts();
    v.max_new = 1024;
    variants.push(v);

    let keys: Vec<Vec<u8>> = variants
        .iter()
        .map(|v| cache_key(v).as_bytes().to_vec())
        .collect();

    for (i, left) in keys.iter().enumerate() {
        for (j, right) in keys.iter().enumerate() {
            if i != j {
                assert_ne!(left, right, "第 {i} 与第 {j} 个变体键相同");
            }
        }
    }
}

#[test]
fn the_key_is_a_thirty_two_byte_digest() {
    // 键是 sha256 摘要：32 字节，不带 `sha256:` 前缀的十六进制串是它的另一种表示。
    let key = cache_key(&parts());
    assert_eq!(key.as_bytes().len(), 32);
    assert_eq!(key.to_hex().len(), 64);
    assert!(!key.to_hex().starts_with("sha256:"));
}
