//! 指纹判据测试：sha256 口径、hex 形状、往返与失败面。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::model::Digest;

/// `sha256("abc")` 的标准摘要（64 位小写 hex）。
const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

#[test]
fn of_text_matches_known_sha256() {
    let digest = Digest::of_text("abc");
    assert_eq!(digest.to_hex(), ABC_SHA256);
    assert_eq!(digest.to_string(), format!("sha256:{ABC_SHA256}"));
}

#[test]
fn display_is_prefixed_lowercase_hex() {
    let text = Digest::of_text("abc").to_string();
    assert!(text.starts_with("sha256:"));
    let hex = &text["sha256:".len()..];
    assert_eq!(hex.len(), 64);
    assert!(
        hex.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "hex 必须是小写十六进制：{hex}"
    );
}

#[test]
fn of_text_equals_of_bytes() {
    assert_eq!(Digest::of_text("abc"), Digest::of_bytes(b"abc"));
    assert_ne!(Digest::of_text("abc"), Digest::of_text("abd"));
    assert_ne!(Digest::of_text(""), Digest::of_text(" "));
}

#[test]
fn as_bytes_is_32_bytes() {
    let digest = Digest::of_text("abc");
    assert_eq!(digest.as_bytes().len(), 32);
    assert_eq!(digest.as_bytes()[0], 0xba);
    assert_eq!(digest.as_bytes()[31], 0xad);
}

#[test]
fn try_from_rejects_malformed() {
    assert!(Digest::try_from("sha256:00".to_string()).is_err());
    assert!(Digest::try_from(String::new()).is_err());
    assert!(Digest::try_from("sha256:zz".to_string()).is_err());
    assert!(Digest::try_from(ABC_SHA256.to_string()).is_ok());
}

#[test]
fn try_from_round_trip() {
    let digest = Digest::of_text("abc");
    let back = Digest::try_from(digest.to_string()).unwrap();
    assert_eq!(back, digest);
    let back_from_string: String = digest.into();
    let again = Digest::try_from(back_from_string).unwrap();
    assert_eq!(again, digest);
}

#[test]
fn serde_uses_prefixed_hex() {
    let digest = Digest::of_text("abc");
    let json = serde_json::to_string(&digest).unwrap();
    assert_eq!(json, format!("\"sha256:{ABC_SHA256}\""));
    let back: Digest = serde_json::from_str(&json).unwrap();
    assert_eq!(back, digest);
    assert!(serde_json::from_str::<Digest>("\"sha256:00\"").is_err());
}

#[test]
fn digest_is_pure_function() {
    let first = Digest::of_text("kernel_schema");
    let second = Digest::of_text("kernel_schema");
    assert_eq!(first, second);
    assert_eq!(first.to_hex(), second.to_hex());
}

#[test]
fn to_hex_is_bare_64_char_lowercase_hex() {
    // `to_hex` 不带 `sha256:` 前缀（规格 §3 `model.rs` 的签名块注记）。
    let hex = Digest::of_text("abc").to_hex();
    assert_eq!(hex.len(), 64);
    assert!(!hex.starts_with("sha256:"));
    assert_eq!(hex, ABC_SHA256);
}

#[test]
fn display_agrees_with_to_hex() {
    // `Display` = `"sha256:"` + `to_hex()`：两条出口逐字节一致。
    let digest = Digest::of_text("abc");
    let displayed = digest.to_string();
    assert_eq!(displayed, format!("sha256:{}", digest.to_hex()));
    assert_eq!(displayed.len(), "sha256:".len() + 64);
}

#[test]
fn empty_input_still_digests() {
    // 空输入不特殊：仍是 32 字节 / 64 位 hex。
    let digest = Digest::of_text("");
    assert_eq!(digest.as_bytes().len(), 32);
    assert_eq!(digest.to_hex().len(), 64);
    assert_ne!(digest, Digest::of_text(" "));
}
