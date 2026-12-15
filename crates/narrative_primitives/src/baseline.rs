//! 常态基线派生核 + 并发宽度纯派生（纯函数、零 IO、零状态）。
//!
//! 边界：LLM 派发 / 提示词 / schema / 缓存 / 记账归 L6 侧（`02-crate与目标文件.md:249`）；
//! 本模块只做合成与档位映射，域闭集由 L6 的 schema 固定（`06-decon五相链.md:201`），
//! 本 crate 不另立域表。

use std::collections::{BTreeMap, HashSet};

/// 常态基线派生核（纯派生）：把「域 → 事实行表」合成「域 → 事实串」的落盘直键面。
///
/// 域内事实行**去重保序**后以「；」（U+FF1B）连接；空域不出现在结果里；
/// 输入空表 → 输出空表（不是默认表）。
#[must_use]
pub fn derive_normal_baseline(domains: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, String> {
    let mut baseline: BTreeMap<String, String> = BTreeMap::new();
    for (domain, facts) in domains {
        let mut seen: HashSet<&str> = HashSet::new();
        let mut ordered: Vec<&str> = Vec::with_capacity(facts.len());
        for fact in facts {
            if seen.insert(fact.as_str()) {
                ordered.push(fact.as_str());
            }
        }
        if ordered.is_empty() {
            continue;
        }
        let joined = ordered.join("；");
        if joined.is_empty() {
            continue;
        }
        baseline.insert(domain.clone(), joined);
    }
    baseline
}

/// 并发宽度纯派生：引擎档 → 宽度。
///
/// `engine == "local"` 取本档宽度，其余档取云档宽度（参照实现
/// `decon/psyche.py:246-249` 的档位分支）。本 crate **不读环境变量**
/// （宽度解析在配置面，`11-验收判据.md:165`），调用方把已解析的两档宽度传入。
#[must_use]
pub fn max_workers_for(engine: &str, local_width: usize, cloud_width: usize) -> usize {
    if engine == "local" {
        local_width
    } else {
        cloud_width
    }
}

#[cfg(test)]
mod tests {
    // 本模块测试只用 `assert_eq!`，无 `unwrap` 调用面；按纪律不必写
    // `#![expect(clippy::unwrap_used, ...)]`（未满足的 expectation 会被
    // `unfulfilled_lint_expectations` 判红）。

    use std::collections::BTreeMap;

    use super::{derive_normal_baseline, max_workers_for};

    fn domains(entries: &[(&str, &[&str])]) -> BTreeMap<String, Vec<String>> {
        let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (domain, facts) in entries {
            map.insert(
                (*domain).to_string(),
                facts.iter().map(|fact| (*fact).to_string()).collect(),
            );
        }
        map
    }

    #[test]
    fn facts_join_in_order_and_duplicates_collapse() {
        let baseline = derive_normal_baseline(&domains(&[
            ("经济", &["有集市", "有集市", "有客栈"]),
            ("气候", &["多雨"]),
        ]));
        assert_eq!(
            baseline.get("经济").map(String::as_str),
            Some("有集市；有客栈")
        );
        assert_eq!(baseline.get("气候").map(String::as_str), Some("多雨"));
    }

    #[test]
    fn empty_domain_is_absent_and_empty_table_gives_empty_table() {
        let baseline = derive_normal_baseline(&domains(&[("经济", &[])]));
        assert!(baseline.is_empty());
        assert!(derive_normal_baseline(&BTreeMap::new()).is_empty());
    }

    #[test]
    fn engine_pick_selects_local_or_cloud_width() {
        assert_eq!(max_workers_for("local", 4, 8), 4);
        assert_eq!(max_workers_for("cloud", 4, 8), 8);
        assert_eq!(max_workers_for("m3", 4, 8), 8);
    }
}
