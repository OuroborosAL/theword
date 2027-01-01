//! 经济交割的验收用例（`specs/world_mech.md` §3「economy.rs」测试清单 + §4.4 测试文件
//! 清单）。
//!
//! 零网络：状态写口用 `kernel::store::Store`（crate 根聚合体）的临时目录实例，账口用本
//! 文件里的计数替身（实现 `kernel::schema::port::Sink`），事件流经同一聚合体的
//! `events_mut()` 句柄口取。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::sync::Mutex;

use kernel::schema::consts::{Axis, Domain, Model};
use kernel::schema::model::When;
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use kernel::store::eventlog::Log;
use support::assert_matches;

use world::mech::config;
use world::mech::economy::{Deps, Economy};
use world::mech::{Error, Trade};

#[path = "mech_common/mod.rs"]
mod common;

/// 计数替身账口：实现 `port::Sink`，只记条数与备注。
///
/// 生产面的降级账本由 `app::wiring` 持有；本文件只在测试里替身（永不联网、零 IO）。
struct Ledger {
    /// 已记条目（降级 / 丢弃 / 计数各记一条）。
    entries: Mutex<Vec<(Kind, String)>>,
}

impl Ledger {
    /// 新替身账本（空）。
    fn new() -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
        }
    }

    /// 已记条数。
    fn count(&self) -> usize {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .len()
    }

    /// 记一条。
    fn push(&mut self, kind: Kind, note: &str) {
        self.entries
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((kind, note.to_string()));
    }
}

impl Sink for Ledger {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.push(kind, note);
    }

    fn drop_item(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.push(kind, note);
    }

    fn tick(&mut self, kind: Kind, _n: u64) {
        self.push(kind, "tick");
    }

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        self.push(kind, note);
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// `economy` 段（测试夹具；键面照 `crate::config::Economy` 的字段面）。
fn cfg() -> config::Economy {
    config::Economy {
        evidence_threshold: 2.0,
        attention_cost: 3.0,
        boost_per_round: 1.0,
        boost_max_stock: 5.0,
        deposit_rate: 0.1,
        loan_rate: 0.2,
        ledger_sources: Vec::new(),
        reputation_decay: 0.0,
        reputation_min: -100.0,
        reputation_max: 100.0,
        pitch_reward: 1.0,
        pitch_period_rounds: 3.0,
        pitch_vote_enabled: false,
        steal_hostility_threshold: 0.5,
        consume_per_agent: 1.0,
        upkeep_fee: 2.0,
        overdue_rep_penalty: 5.0,
    }
}

/// 时刻（回合 1）。
fn when() -> When {
    When {
        turn: 1,
        hour: Some(8.0),
        tick: 0,
        day: None,
    }
}

/// 跑一段交割：crate 根聚合体（状态写口 + 事件流）+ 计数替身账口。
///
/// 返回（用例返回值、账上已记条数）。
fn bench<F, R>(tag: &str, f: F) -> (R, usize)
where
    F: FnOnce(&mut Deps<'_, ()>) -> R,
{
    let mut fx = common::Fixture::open(tag).unwrap();
    let mut ledger = Ledger::new();
    let mut economy = Economy::new(cfg());
    let out = {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut economy,
            space: None,
            worldview: None,
        };
        f(&mut deps)
    };
    let count = ledger.count();
    (out, count)
}

/// 账上的账行条数（`kind = ledger`）：另开一册读回流件。
fn ledger_rows(dir: &std::path::Path) -> usize {
    let reader = Log::open(dir).unwrap();
    reader
        .iter()
        .filter_map(|item| item.ok())
        .filter(|event| event.kind == Axis::Ledger.as_str())
        .count()
}

/// 表外 mode ⇒ `Trade::BadMode`。
#[test]
fn out_of_set_mode_is_refused() {
    let (result, _) = bench("eco-mode", |deps| {
        deps.transact("nope", "a", "b", "钱", 1, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::BadMode(..)
        })
    );
}

/// 转移口两端同名 ⇒ `Trade::SameEndpoint`。
#[test]
fn same_endpoint_is_refused() {
    let (result, _) = bench("eco-same", |deps| {
        deps.transact("gift", "a", "a", "钱", 1, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::SameEndpoint
        })
    );
}

/// 数量 ≤ 0 ⇒ `Trade::BadDeal`。
#[test]
fn non_positive_qty_is_refused() {
    let (result, _) = bench("eco-qty", |deps| {
        deps.transact("gift", "a", "b", "钱", 0, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::BadDeal
        })
    );
}

/// 账目串不可解析 ⇒ `Trade::BadAccount`。
#[test]
fn unparsable_account_is_refused() {
    let (result, _) = bench("eco-acct", |deps| {
        deps.transact("consume", "", "", "粮食", 1, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::BadAccount(..)
        })
    );
}

/// 余额转负 ⇒ `Trade::NegativeBalance`。
#[test]
fn negative_balance_is_refused() {
    let (result, _) = bench("eco-neg", |deps| {
        deps.transact("gift", "a", "b", "钱", 5, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::NegativeBalance { account, got }
        }) if account == "money" && got == -5
    );
}

/// 助推物表外 ⇒ `Trade::BadBoostItem`。
#[test]
fn out_of_set_boost_item_is_refused() {
    let (result, _) = bench("eco-boost", |deps| deps.boost("a", "nope", 1, &when()));
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::BadBoostItem
        })
    );
}

/// 幂等键重放：被拒并出声（账上可查），且不产生第二条账行。
#[test]
fn replayed_transaction_is_refused_and_voiced() {
    let mut fx = common::Fixture::open("eco-dup-store").unwrap();
    let dir = fx.path().to_path_buf();
    let mut ledger = Ledger::new();
    let mut economy = Economy::new(cfg());
    let (first, second) = {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut economy,
            space: None,
            worldview: None,
        };
        // 先铸一点现金（产生口：虚口 → 甲方）。
        deps.transact("work", "", "a", "钱", 10, &when()).unwrap();
        let first = deps.transact("gift", "a", "b", "钱", 1, &when());
        let second = deps.transact("gift", "a", "b", "钱", 1, &when());
        (first, second)
    };
    assert!(first.is_ok(), "首次交割应成立");
    assert_matches!(
        second,
        Err(Error::Economy {
            why: Trade::BadDeal
        })
    );
    assert_eq!(ledger.count(), 1, "重放应出声一次（账上可查）");
    assert_eq!(
        ledger_rows(&dir),
        2,
        "账行只有两条（铸息 + 首次赠与），重放不产生第三条"
    );
}

/// 守恒口径唯一：经济侧不产出 `Error::Audit`（该错误面只从
/// `audit::check_conservation` 出）。
#[test]
fn conservation_error_face_is_not_in_economy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mech/economy.rs");
    let source = std::fs::read_to_string(&path).unwrap();
    for line in source.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            continue;
        }
        assert!(
            !trimmed.contains("Audit"),
            "经济侧不得产出守恒错误面：{line}"
        );
    }
}

/// 交割行十键齐备，账行先写、账目后改（余额镜像落状态写口）。
#[test]
fn settled_row_writes_ledger_then_accounts() {
    let mut fx = common::Fixture::open("eco-row-store").unwrap();
    let dir = fx.path().to_path_buf();
    let mut ledger = Ledger::new();
    let mut economy = Economy::new(cfg());
    let row = {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut economy,
            space: None,
            worldview: None,
        };
        deps.transact("work", "", "a", "钱", 10, &when()).unwrap()
    };
    assert_eq!(row.src_acct, "");
    assert_eq!(row.dst_acct, "money:a");
    assert_eq!(row.qty, 10);
    assert_eq!(row.evidence_aid, None);
    assert_eq!(ledger_rows(&dir), 1);
    let mirror = fx.store.state_mut().read("economy/a/money").unwrap();
    assert_eq!(mirror.value.as_i64(), Some(10));
}

/// 正的小数口粮/维持费按计数至少扣 1；交不起维持费时先扣光现金再记差额。
#[test]
fn settle_positive_fractional_counts_charge_and_partial_upkeep_takes_cash() {
    let mut fx = common::Fixture::open("eco-settle-count").unwrap();
    let mut ledger = Ledger::new();
    let mut economy_cfg = cfg();
    economy_cfg.consume_per_agent = 0.1;
    economy_cfg.upkeep_fee = 0.2;
    economy_cfg.deposit_rate = 0.0;
    economy_cfg.loan_rate = 0.0;
    let mut economy = Economy::new(economy_cfg);
    {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut economy,
            space: None,
            worldview: None,
        };
        deps.transact("import", "", "a", "粮食", 5, &when())
            .unwrap();
        deps.transact("import", "", "a", "钱", 5, &when()).unwrap();
        deps.settle_detailed(&when()).unwrap();
    }
    assert_eq!(
        economy.balances_of("a").get("粮食").copied(),
        Some(4),
        "0.1 口粮应按计数扣 1"
    );
    assert_eq!(
        economy.balances_of("a").get("钱").copied(),
        Some(4),
        "0.2 维持费应按计数扣 1"
    );

    let mut short_cfg = cfg();
    short_cfg.consume_per_agent = 0.0;
    short_cfg.upkeep_fee = 5.0;
    short_cfg.deposit_rate = 0.0;
    short_cfg.loan_rate = 0.0;
    let mut short_econ = Economy::new(short_cfg);
    let report = {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut short_econ,
            space: None,
            worldview: None,
        };
        deps.transact("import", "", "b", "钱", 1, &when()).unwrap();
        deps.settle_detailed(&when()).unwrap()
    };
    assert_eq!(
        short_econ.balances_of("b").get("钱").copied(),
        Some(0),
        "交不起维持费时应扣光现有现金"
    );
    assert_eq!(report.upkeep_short, vec![("b".to_string(), 4)]);
}

/// RC11：非 bank 端点的 `borrow` 不得跳过余额门，也不得伪装成转移。
#[test]
fn borrow_on_non_bank_endpoint_is_refused() {
    let (result, _) = bench("eco-borrow-agent", |deps| {
        deps.transact("import", "", "a", "钱", 10, &when()).unwrap();
        deps.transact("borrow", "a", "b", "钱", 3, &when())
    });
    assert_matches!(
        result,
        Err(Error::Economy {
            why: Trade::BadDeal
        })
    );
}

/// RC11：同格 steal 以共处为见证；见证集合覆盖在册存活角色，并使用真实光场。
#[test]
fn same_cell_steal_is_witnessed_when_lit() {
    let mut fx = common::Fixture::open("eco-steal-same").unwrap();
    let mut ledger = Ledger::new();
    let mut economy = Economy::new(cfg());
    let space = common::scene(4, 4);
    fx.store
        .write_entry("agents", &serde_json::json!(["thief", "victim"]), "test")
        .unwrap();
    for name in ["thief", "victim"] {
        fx.store
            .write_entry(
                &format!("agent/{name}/alive"),
                &serde_json::json!(true),
                name,
            )
            .unwrap();
        fx.store
            .write_entry(
                &format!("agent/{name}/cell"),
                &serde_json::json!([0, 0, 0]),
                name,
            )
            .unwrap();
    }
    let when_noon = When {
        turn: 1,
        hour: Some(12.0),
        tick: 0,
        day: None,
    };
    let stolen = {
        let mut deps = Deps {
            sink: &mut ledger,
            store: &mut fx.store,
            economy: &mut economy,
            space: Some(&space),
            worldview: None,
        };
        deps.transact("import", "", "victim", "粮食", 4, &when_noon)
            .unwrap();
        deps.transact("steal", "thief", "victim", "粮食", 1, &when_noon)
    };
    assert!(
        stolen.is_ok(),
        "lit same-cell steal must settle: {stolen:?}"
    );
    assert_eq!(economy.balances_of("thief").get("粮食").copied(), Some(1));
    assert_eq!(economy.balances_of("victim").get("粮食").copied(), Some(3));
}

/// 降级 ctx 面用得到（`Ctx` 的构造面在本测试里取一处样例，保证替身账口签名与 L1 一致）。
#[test]
fn sink_context_is_constructible() {
    let ctx = Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Storygen,
        run_dir: None,
    };
    assert_eq!(ctx.kind, Model::WorldlayersPatch);
}
