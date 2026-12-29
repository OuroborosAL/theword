//! 缓存键：同输入两次逐字节相等；九个占位符各改一个 ⇒ 键必不同。

use kernel::schema::cache::{Parts, cache_key};
use kernel::schema::model::Digest;

/// 基准入参：九个占位符各取一个非空值。
fn parts() -> Parts {
    Parts {
        model: "model-a".to_string(),
        kind: "judge.classify".to_string(),
        system: "system prompt".to_string(),
        user: "user prompt".to_string(),
        schema_json: "{\"type\":\"object\"}".to_string(),
        temperature: 0.7,
        reasoning_effort: "none".to_string(),
        seed: Some(7),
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
fn key_is_sha256_of_the_placeholder_string() {
    let p = parts();
    let expected = format!(
        "llmcache|4|{}|{}|{}|{}|{}|{:.6}|{}|{}",
        p.model,
        p.kind,
        Digest::of_text(&p.system).to_hex(),
        Digest::of_text(&p.user).to_hex(),
        Digest::of_text(&p.schema_json).to_hex(),
        p.temperature,
        p.reasoning_effort,
        p.seed.expect("fixture seed"),
    );
    assert_eq!(cache_key(&p), Digest::of_text(&expected));
}

fn effort_and_seed_variants() -> Vec<Parts> {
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
    v.reasoning_effort = "low".to_string();
    variants.push(v);

    let mut v = parts();
    v.seed = Some(8);
    variants.push(v);

    variants
}

#[test]
fn each_placeholder_changes_the_key() {
    let base = cache_key(&parts());
    let variants = effort_and_seed_variants();
    assert_eq!(variants.len(), 8);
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
fn omitted_seed_differs_from_present_seed() {
    let mut omitted = parts();
    omitted.seed = None;
    let present = parts();
    assert_ne!(
        cache_key(&omitted).as_bytes(),
        cache_key(&present).as_bytes()
    );
}

#[test]
fn omitted_reasoning_effort_differs_from_none_literal() {
    let mut omitted = parts();
    omitted.reasoning_effort.clear();
    let present = parts();
    assert_ne!(
        cache_key(&omitted).as_bytes(),
        cache_key(&present).as_bytes()
    );
}

#[test]
fn the_variants_are_pairwise_distinct() {
    let variants = effort_and_seed_variants();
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
