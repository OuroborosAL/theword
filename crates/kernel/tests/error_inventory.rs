//! 错误面清单核对（契约表 01:145-150 表一 / 01:163-168 表二；验收 01:243）。
//!
//! 表一 / 表二里属于 `kernel_schema` 的四行——`error::Error` / `port::Loud`（表一）与
//! `material_pack::Error` / `fsio::Error`（表二）——在目标树 `rewrite/crates/**` 的源码
//! 文本里各恰有一处定义，变体名与契约表逐字相等。纯只读扫描：不触网、不写盘。
//!
//! 其它 crate 的行待那些 crate 落地后由 `app` 侧的全表汇总测试承担（表一 / 表二跨 crate
//! 的 `impl Error` 核对落在 `app::project_error_root`），本测试因此只看本 crate 名下的行。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// 一条契约表里的错误面行。
struct Row {
    /// 契约表里的模块（= `src/` 下的文件名）。
    module: &'static str,
    /// 契约表里的类型名。
    name: &'static str,
    /// `enum` 或 `struct`。
    kind: &'static str,
    /// 枚举变体名（表一的两行是 `struct`，无变体）。
    variants: &'static [&'static str],
    /// `struct` 行的定义首行（枚举行不用）。
    signature: &'static str,
}

/// 表一 / 表二里属于 `kernel_schema` 的四行（变体名逐字取自契约表）。
fn rows() -> Vec<Row> {
    vec![
        Row {
            module: "error",
            name: "Error",
            kind: "struct",
            variants: &[],
            signature: "pub struct Error(pub String)",
        },
        Row {
            module: "port",
            name: "Loud",
            kind: "struct",
            variants: &[],
            signature: "pub struct Loud",
        },
        Row {
            module: "material_pack",
            name: "Error",
            kind: "enum",
            variants: &[
                // 13 条闸各一。
                "Shape",
                "VersionMismatch",
                "ContractDigestMismatch",
                "MaterialDigestMismatch",
                "BadEventRow",
                "BadEdgeRow",
                "BadAtomRow",
                "BadWorldState",
                "ClockStateMismatch",
                "AgentRowShape",
                "GateMismatch",
                "IndexInconsistent",
                "ReadReportMismatch",
                // 四个非闸变体。
                "Missing",
                "MissingFile",
                "BadFile",
                "KindOutOfSet",
            ],
            signature: "",
        },
        Row {
            module: "fsio",
            name: "Error",
            kind: "enum",
            variants: &["Io"],
            signature: "",
        },
    ]
}

/// 一处类型定义。
#[derive(Debug)]
struct Def {
    /// 定义所在文件（相对目标树根，`/` 分隔）。
    file: String,
    /// `enum` / `struct` / `trait`。
    kind: &'static str,
    /// 类型名。
    name: String,
    /// 枚举变体名集合（`struct` / `trait` 为空集）。
    variants: BTreeSet<String>,
    /// 归一化后的定义首行（空白折叠、去尾分号）。
    head: String,
}

/// 目标树根：`rewrite/`（本 crate 的 manifest 目录上溯两级）。
fn tree_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}

/// 递归收集目标树里的全部 `.rs` 源文件。
fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            rs_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// 扫一个文件里的全部 `pub enum` / `pub struct` / `pub trait` 定义点。
fn scan(text: &str, file: &str, out: &mut Vec<Def>) {
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let head = line.trim();
        for (kw, kind) in [
            ("pub enum ", "enum"),
            ("pub struct ", "struct"),
            ("pub trait ", "trait"),
        ] {
            let Some(rest) = head.strip_prefix(kw) else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.is_empty() {
                let variants = if kind == "enum" {
                    enum_variants(text, offset)
                } else {
                    BTreeSet::new()
                };
                out.push(Def {
                    file: file.to_string(),
                    kind,
                    name,
                    variants,
                    head: normalize(head),
                });
            }
            break;
        }
        offset += line.len();
    }
}

/// 取一个 `pub enum` 定义体里的变体名集合。
fn enum_variants(text: &str, header_offset: usize) -> BTreeSet<String> {
    let Some(body) = block_after(text, header_offset) else {
        return BTreeSet::new();
    };
    let mut out = BTreeSet::new();
    for segment in split_top_level(body) {
        let stripped = strip_leading_attrs(segment);
        if stripped.is_empty() || stripped.starts_with("//") {
            continue;
        }
        let name: String = stripped
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

/// 取 `pub enum` 定义的花括号体（跳过字符串 / 字符字面量与注释）。
fn block_after(text: &str, header_offset: usize) -> Option<&str> {
    let bytes = text.as_bytes();
    let start = text[header_offset..].find('{')? + header_offset;
    let mut depth = 1i32;
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                // 块注释：扫到 `*/` 收尾。相邻字节对用窗口扫描，不用手写下标
                // （RUST-FEATURES 铁律：相邻定长窗口一律 `array_windows` 口径）。
                let tail = &bytes[i..];
                let end = tail.windows(2).position(|pair| pair == b"*/");
                i += match end {
                    Some(offset) => offset + 2,
                    None => tail.len(),
                };
            }
            b'"' => {
                i = skip_string(bytes, i);
                continue;
            }
            b'\'' if is_lifetime(bytes, i) => {
                i += 1;
                continue;
            }
            b'\'' => {
                i = skip_char(bytes, i);
                continue;
            }
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[start + 1..i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// 按顶层逗号切分（忽略字符串 / 字符字面量、注释与括号内的逗号）。
fn split_top_level(body: &str) -> Vec<&str> {
    let bytes = body.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2;
                // 块注释：扫到 `*/` 收尾。相邻字节对用窗口扫描，不用手写下标
                // （RUST-FEATURES 铁律：相邻定长窗口一律 `array_windows` 口径）。
                let tail = &bytes[i..];
                let end = tail.windows(2).position(|pair| pair == b"*/");
                i += match end {
                    Some(offset) => offset + 2,
                    None => tail.len(),
                };
                continue;
            }
            b'"' => {
                i = skip_string(bytes, i);
                continue;
            }
            b'\'' if is_lifetime(bytes, i) => {
                i += 1;
                continue;
            }
            b'\'' => {
                i = skip_char(bytes, i);
                continue;
            }
            b'{' | b'(' | b'[' => depth += 1,
            b'}' | b')' | b']' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&body[start..]);
    out
}

/// 去掉一段变体文本前面的文档注释与属性。
fn strip_leading_attrs(segment: &str) -> &str {
    let mut rest = segment;
    loop {
        let trimmed = rest.trim_start();
        if trimmed.starts_with("//") {
            let Some(nl) = trimmed.find('\n') else {
                return "";
            };
            rest = &trimmed[nl + 1..];
            continue;
        }
        if trimmed.starts_with("#[") {
            let Some(end) = matching_bracket(trimmed) else {
                return trimmed;
            };
            rest = &trimmed[end..];
            continue;
        }
        return trimmed;
    }
}

/// 找到 `#[` 那一段的匹配 `]`，返回其后的下标。
fn matching_bracket(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i = skip_string(bytes, i);
                continue;
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// 跳过字符串字面量（含转义），返回结束后的下标。
fn skip_string(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

/// 跳过字符字面量（含转义），返回结束后的下标。
fn skip_char(bytes: &[u8], start: usize) -> usize {
    let mut i = start + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'\'' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

/// 判断 `'` 处是生命周期标注（`'a` / `'static`）而不是字符字面量。
fn is_lifetime(bytes: &[u8], at: usize) -> bool {
    let Some(first) = bytes.get(at + 1) else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || *first == b'_') {
        return false;
    }
    let mut j = at + 2;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
        j += 1;
    }
    !matches!(bytes.get(j), Some(&b'\''))
}

/// 归一化一行：折叠空白、去尾分号。
fn normalize(line: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in line.chars() {
        if ch.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    while out.ends_with(';') || out.ends_with(' ') {
        out.pop();
    }
    out
}

#[test]
fn kernel_schema_error_surfaces_are_inventoried() {
    let root = tree_root();
    let mut files = Vec::new();
    rs_files(&root.join("crates"), &mut files);
    files.sort();
    assert!(!files.is_empty(), "目标树里应至少扫到本 crate 的源码文件");

    let mut defs: Vec<Def> = Vec::new();
    for file in &files {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        let rel = file
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        scan(&text, &rel, &mut defs);
    }

    for row in rows() {
        let expected_file = format!("crates/kernel/src/schema/{}.rs", row.module);
        let sites: Vec<&Def> = defs
            .iter()
            .filter(|d| d.file == expected_file && d.name == row.name)
            .collect();
        assert_eq!(
            sites.len(),
            1,
            "{}::{} 在目标树里应恰有一处定义（实得 {sites_len} 处）",
            row.module,
            row.name,
            sites_len = sites.len()
        );
        let site = sites[0];
        assert_eq!(
            site.kind, row.kind,
            "{}::{} 的定义形态（enum / struct）",
            row.module, row.name
        );

        if row.kind == "enum" {
            let expected: BTreeSet<String> = row.variants.iter().map(|v| v.to_string()).collect();
            assert_eq!(
                site.variants, expected,
                "{}::{} 的变体名与契约表逐字相等",
                row.module, row.name
            );
            // 「同变体集的枚举恰有一处」的扫描范围限定在本 crate 的源码内。
            // 约束的是同一错误面不得有第二份定义，而**不是**说全目标树不得出现形态相同的
            // 枚举——`kernel::store::diagnostics::Error`（`specs/kernel_store.md:540-545-504`）
            // 由规格明文要求「沿 L1 的 `Error` 形态」，变体集与 `fsio::Error` 同为 `Io`，
            // 是规格指定的第二处定义，把全局同形枚举当重复即误报。本文件头也已写明
            // 「本测试因此只看本 crate 名下的行」，故此处与上面的 `sites` 断言保持同一范围。
            let same: Vec<&Def> = defs
                .iter()
                .filter(|d| d.kind == "enum" && d.name == row.name && d.variants == expected)
                .filter(|d| d.file.starts_with("crates/kernel/src/schema/"))
                .collect();
            assert_eq!(
                same.len(),
                1,
                "本 crate 里与 {}::{} 同变体集的枚举应恰有一处",
                row.module,
                row.name
            );
        } else {
            assert!(
                site.head.starts_with(row.signature),
                "{}::{} 的定义首行应为 `{signature}`，实为 `{head}`",
                row.module,
                row.name,
                signature = row.signature,
                head = site.head
            );
            let same: Vec<&Def> = defs
                .iter()
                .filter(|d| d.kind == row.kind && d.head.starts_with(row.signature))
                .collect();
            assert_eq!(
                same.len(),
                1,
                "目标树里 `{signature}` 应恰有一处定义",
                signature = row.signature
            );
        }
    }
}
