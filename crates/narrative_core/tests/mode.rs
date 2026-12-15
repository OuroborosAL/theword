//! 运行模式单源的用例。
//!
//! 零环境变量、零文件：模式只从注入的配置派生（`10-能力-画面组合根与门禁.md:165`、`:269`）。
//!
//! 本文件零 `unwrap` / `expect`：全部断言用 `assert_eq!` / `assert!`，故不需要
//! `clippy::unwrap_used` 的测试豁免（未兑现的 `#[expect]` 会触发
//! `unfulfilled_lint_expectations`）。

use narrative_core::cognition::{Mode, current_mode};
use narrative_core::config::Config;

/// 注入的配置（`Config` 两字段全 `pub`，测试直接构造，不读任何配置件）。
fn config(aux_enabled: bool, aux_api_base: &str) -> Config {
    Config {
        aux_enabled,
        aux_api_base: aux_api_base.to_owned(),
    }
}

#[test]
fn same_config_twice_returns_the_same_mode() {
    let cfg = config(true, "https://api.example.invalid/v1");
    assert_eq!(current_mode(&cfg), current_mode(&cfg));
    assert_eq!(current_mode(&cfg), Mode::Cloud);

    let local = config(false, "https://api.example.invalid/v1");
    assert_eq!(current_mode(&local), current_mode(&local));
    assert_eq!(current_mode(&local), Mode::Local);
}

#[test]
fn mode_follows_config_changes() {
    let mut cfg = config(false, "https://api.example.invalid/v1");
    assert_eq!(current_mode(&cfg), Mode::Local);

    cfg.aux_enabled = true;
    assert_eq!(current_mode(&cfg), Mode::Cloud);

    cfg.aux_enabled = false;
    assert_eq!(current_mode(&cfg), Mode::Local);

    cfg.aux_api_base = String::new();
    cfg.aux_enabled = true;
    assert_eq!(current_mode(&cfg), Mode::Local, "基址未配置时回退本地");
}

#[test]
fn blank_api_base_counts_as_unconfigured() {
    // 参照实现 `storygen/cognition/mode.py` 的旧件把 `"   "` 当已配置（其真值判定），
    // 本件按「已配 = 非空白」修正（`refactor-spec-v2/_work/chain-batch-WN10-b1.md:447`）。
    let cfg = config(true, "   ");
    assert_eq!(current_mode(&cfg), Mode::Local);
}

#[test]
fn mode_has_exactly_two_variants_and_matches_exhaustively() {
    fn label(mode: Mode) -> &'static str {
        match mode {
            Mode::Local => "local",
            Mode::Cloud => "cloud",
        }
    }
    assert_eq!(label(Mode::Local), "local");
    assert_eq!(label(Mode::Cloud), "cloud");
    assert_ne!(Mode::Local, Mode::Cloud);
}
