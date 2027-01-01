//! `crate::mech::economy` —— 唯一交割台：两闸 + 结算单点 + 交割行。
//!
//! 纪律：

use std::collections::{BTreeMap, BTreeSet};

use kernel::engine::space::{Cell, Space};
use kernel::schema::consts::{Axis, Domain, Model};
use kernel::schema::model::{Event, When};
use kernel::schema::port::{Ctx, Kind, Sink};
use kernel::schema::value::canonical_json;
use kernel::store::Store;
use serde::{Deserialize, Serialize};

use crate::mech::config;
use crate::mech::sight;
use crate::mech::worldview::View;
use crate::mech::{Config, Error, Trade};

// —— 闭集 ——

// 交割模式闭集（21 值）：产生口 4 + 消失口 5 + 转移口 11 + `credit`（`TX_MODES` 特有
// mode，账面归转移口）。
//
// 词面照参照实现 `worldsim/economy.py:40`（`TX_MODES`）与 `:42-45`（`LEDGER_KINDS`）
// 取单词名 `Mode`。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Mode {
    // 产生口（4）
    Work => "work",
    PitchMint => "pitch_mint",
    Import => "import",
    InterestIn => "interest_in",
    // 消失口（5）
    Consume => "consume",
    Decay => "decay",
    PayService => "pay_service",
    Confiscate => "confiscate",
    InterestOut => "interest_out",
    // 转移口（12）
    Trade => "trade",
    Gift => "gift",
    Repay => "repay",
    Labor => "labor",
    Tribute => "tribute",
    Steal => "steal",
    Transfer => "transfer",
    Deposit => "deposit",
    Withdraw => "withdraw",
    Borrow => "borrow",
    RepayLoan => "repay_loan",
    Credit => "credit",
});

// 科目三分类闭集：产生口 / 消失口 / 转移口。
//
// 分类名照参照实现 `worldsim/economy.py:42-45` 的三分类；**落盘字面不用中文**（总纲
// §4.0 单源纪律：落盘串走闭集表），中文分类名只在本模块的文档里出现。类型名规格未给，
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Cat {
    Produce => "produce",
    Destroy => "destroy",
    Transfer => "transfer",
});

// 助推物闭集（四值）：词面照参照实现 `worldsim/economy.py:41` 的 `BOOST_ITEMS`
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Boost {
    Turn => "turn",
    Recharge => "recharge",
    Advertise => "advertise",
    Build => "build",
});

// —— 货品与账号字面（参照实现 `worldsim/economy.py:46`） ——

/// 现金货品名（参照实现 `worldsim/economy.py:46` 的 `MONEY_GOOD`）。
pub(crate) const MONEY: &str = "钱";

/// 口粮货品名（参照实现 `worldsim/economy.py:46` 的 `FOOD_GOOD`）。
pub(crate) const FOOD: &str = "粮食";

/// 物料货品名（参照实现 `worldsim/economy.py:46` 的 `MAT_GOOD`）。
pub(crate) const MATERIAL: &str = "物料";

/// 银行账号名前缀（参照实现 `worldsim/economy.py:46` 的 `BANK_PFX`）。
const BANK: &str = "bank:";

/// 虚口名：只可作虚口端（产生口 / 消失口那侧），**不可**记账
/// （参照实现 `worldsim/economy.py:96-98` 的 `VOID`）。
const VOID: &str = "世界";

// —— 交割行 ——

/// 交割行（十键）。
///
/// 键面照参照实现 `worldsim/economy.py:151` 的交割行逐字：`cat` / `mode` / `src` /
/// `dst` / `good` / `qty` / `src_acct` / `dst_acct` / `evidence_aid` / `why`。
///
/// 具名结构，不使用元组位置语义（规格 §3「economy.rs」类型面）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// 科目三分类。
    pub cat: Cat,
    /// 交割模式。
    pub mode: Mode,
    /// 交付方（`steal` 侧为窃者）。
    pub src: String,
    /// 接收方（`steal` 侧为受害者）。
    pub dst: String,
    /// 货品名。
    pub good: String,
    /// 数量（恒为正）。
    pub qty: i64,
    /// 交付方账目串（虚口侧为空串）。
    pub src_acct: String,
    /// 接收方账目串（虚口侧为空串）。
    pub dst_acct: String,
    /// 证据号（本模块的交割面不带证据入参，故恒为 `None`）。
    pub evidence_aid: Option<i64>,
    /// 事由。
    pub why: String,
}

impl Row {
    /// 交割行的落盘面（十键的 JSON 对象）。
    ///
    /// 键序由 L1 的 `canonical_json` 单源定（对象按键升序），本方法只组装键面。
    fn to_value(&self) -> serde_json::Value {
        let mut map = serde_json::Map::new();
        map.insert("cat".to_string(), text(self.cat.as_str()));
        map.insert("mode".to_string(), text(self.mode.as_str()));
        map.insert("src".to_string(), text(&self.src));
        map.insert("dst".to_string(), text(&self.dst));
        map.insert("good".to_string(), text(&self.good));
        map.insert("qty".to_string(), serde_json::Value::from(self.qty));
        map.insert("src_acct".to_string(), text(&self.src_acct));
        map.insert("dst_acct".to_string(), text(&self.dst_acct));
        map.insert(
            "evidence_aid".to_string(),
            match self.evidence_aid {
                Some(aid) => serde_json::Value::from(aid),
                None => serde_json::Value::Null,
            },
        );
        map.insert("why".to_string(), text(&self.why));
        serde_json::Value::Object(map)
    }
}

// —— 幂等键 ——

/// 幂等键：mode + 两端 + 货品 + 回合号。
///
/// 回合号进键（参照实现 `worldsim/economy.py:137`、`:141-144`）：同回合同要素合法重复
/// 须改要素，重放被拒。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key {
    /// 交割模式。
    mode: Mode,
    /// 交付方。
    src: String,
    /// 接收方。
    dst: String,
    /// 货品名。
    good: String,
    /// 回合号。
    turn: i64,
}

// —— 余额镜像 ——

/// 一笔余额改动的落盘面（键 + 值 + 写入者）。
#[derive(Clone, Debug)]
struct Mirror {
    /// 状态键（`economy/<名>/...`）。
    key: String,
    /// 写入者（账目主人）。
    who: String,
    /// 新值。
    value: i64,
}

// —— 经济结算的持有体 ——

/// 经济结算的持有体：装配期由配置构造，`settle` 逐回合读写。
///
/// - `cfg`：`economy` 段（`crate::mech::config::Economy`），装配期一次给定；
/// - `installed`：交易台是否已装（未装 ⇒ 交割被拒为 `Trade::Uninstalled`）；
/// - `money` / `holdings` / `bank`：余额真源（内存面），落盘镜像经状态写口写；
/// - `keys`：幂等键记忆（键含回合号）。
pub struct Economy {
    /// `economy` 段（装配期给定）。
    cfg: config::Economy,
    /// 交易台是否已装。
    installed: bool,
    /// 现金：名 → 余额。
    money: BTreeMap<String, i64>,
    /// 持有：名 → 货品 → 量。
    holdings: BTreeMap<String, BTreeMap<String, i64>>,
    /// 银行：名 → 科目（`deposit` / `loan`）→ 余额。
    bank: BTreeMap<String, BTreeMap<String, i64>>,
    /// 幂等键记忆。
    keys: BTreeSet<Key>,
}

impl std::fmt::Debug for Economy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Economy")
            .field("installed", &self.installed)
            .field("money", &self.money)
            .field("holdings", &self.holdings)
            .field("bank", &self.bank)
            .field("keys", &self.keys.len())
            .finish_non_exhaustive()
    }
}

/// 交割账行的十键面（单源定义，供审计与回放共用）。
pub(crate) const LEDGER_KEYS: [&str; 10] = [
    "cat",
    "mode",
    "src",
    "dst",
    "good",
    "qty",
    "src_acct",
    "dst_acct",
    "evidence_aid",
    "why",
];

/// 解析后的交割账行（单源，供 `replay_from_ledger_events` 与 `audit::check_conservation` 共用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LedgerRow {
    /// 科目三分类。
    pub(crate) cat: Cat,
    /// 交割模式（旧测试行或未知模式为 `None`）。
    pub(crate) mode: Option<Mode>,
    /// 交付方。
    pub(crate) src: String,
    /// 接收方。
    pub(crate) dst: String,
    /// 货品名。
    pub(crate) good: String,
    /// 数量（正整数）。
    pub(crate) qty: i64,
    /// 来源账户（空串 = 无端点）。
    pub(crate) src_acct: String,
    /// 去向账户（空串 = 无端点）。
    pub(crate) dst_acct: String,
}

/// 严格解析一条十键交割账行文本；不合形时返回静态错误字段名。
pub(crate) fn parse_ledger_row(text: &str) -> Result<LedgerRow, &'static str> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| "text")?;
    let Some(object) = value.as_object() else {
        return Err("text");
    };
    for key in LEDGER_KEYS {
        if !object.contains_key(key) {
            return Err(key);
        }
    }
    let Some(cat_str) = object.get("cat").and_then(serde_json::Value::as_str) else {
        return Err("cat");
    };
    let Ok(cat) = Cat::try_from(cat_str) else {
        return Err("cat");
    };
    let mode = object
        .get("mode")
        .and_then(serde_json::Value::as_str)
        .and_then(|m| Mode::try_from(m).ok());
    let src = object
        .get("src")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let dst = object
        .get("dst")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_string();
    let Some(good) = object.get("good").and_then(serde_json::Value::as_str) else {
        return Err("good");
    };
    if good.is_empty() {
        return Err("good");
    }
    let Some(qty) = object.get("qty").and_then(serde_json::Value::as_i64) else {
        return Err("qty");
    };
    if qty <= 0 {
        return Err("qty");
    }
    let Some(src_acct) = object.get("src_acct").and_then(serde_json::Value::as_str) else {
        return Err("src_acct");
    };
    let Some(dst_acct) = object.get("dst_acct").and_then(serde_json::Value::as_str) else {
        return Err("dst_acct");
    };
    Ok(LedgerRow {
        cat,
        mode,
        src,
        dst,
        good: good.to_string(),
        qty,
        src_acct: src_acct.to_string(),
        dst_acct: dst_acct.to_string(),
    })
}

/// 转移口两端记账符号的唯一计算口径（`transact` 与回放共用）：
/// `Borrow` 借入增加 `bank.loan`（`+1`），`RepayLoan` 还款减少 `bank.loan`（`-1`）。
pub(crate) fn tx_signs(mode: Option<Mode>, src_acct: &str, dst_acct: &str) -> (i64, i64) {
    let src_sign = if mode == Some(Mode::Borrow) && src_acct.starts_with("bank.loan") {
        1
    } else {
        -1
    };
    let dst_sign = if mode == Some(Mode::RepayLoan) && dst_acct.starts_with("bank.loan") {
        -1
    } else {
        1
    };
    (src_sign, dst_sign)
}

impl Economy {
    /// 装配期构造：交易台**已装**（`economy` 段一次给定）。
    pub fn new(cfg: config::Economy) -> Economy {
        Economy {
            cfg,
            installed: true,
            money: BTreeMap::new(),
            holdings: BTreeMap::new(),
            bank: BTreeMap::new(),
            keys: BTreeSet::new(),
        }
    }

    /// 构造一个**未装**的交易台：交割一律被拒（`Trade::Uninstalled`）。
    ///
    /// 用途是装配期的 fail-closed 闸：漏装即拒，不静默按零账运行。
    pub fn blank(cfg: config::Economy) -> Economy {
        let mut economy = Economy::new(cfg);
        economy.installed = false;
        economy
    }

    /// 装上交易台：已装 ⇒ `Err(Trade::AlreadyInstalled)`（重复安装被拒）。
    pub fn install(&mut self, cfg: config::Economy) -> Result<(), Error> {
        if self.installed {
            return Err(economy_error(Trade::AlreadyInstalled));
        }
        self.cfg = cfg;
        self.installed = true;
        Ok(())
    }

    /// `economy` 段（只读）。
    pub fn cfg(&self) -> &config::Economy {
        &self.cfg
    }

    /// 交易台是否已装。
    pub fn installed(&self) -> bool {
        self.installed
    }

    /// 从持久化的 `Axis::Ledger` 事件回放内存账户余额与幂等键集合（供断点恢复重建）。
    ///
    /// 使用与 `transact` 完全一致的 `parse_ledger_row` 与 `tx_signs` 口径（`Borrow`/`RepayLoan`
    /// 符号严格对称），同时按 `(mode, src, dst, good, when.turn)` 重建 `keys`。
    /// 返回 `(applied, skipped)`。
    pub fn replay_from_ledger_events(&mut self, events: &[Event]) -> (usize, usize) {
        self.money.clear();
        self.holdings.clear();
        self.bank.clear();
        self.keys.clear();
        let mut applied = 0usize;
        let mut skipped = 0usize;
        for ev in events {
            let Ok(row) = parse_ledger_row(&ev.text) else {
                skipped = skipped.saturating_add(1);
                continue;
            };
            if self.apply_parsed_row(&row, Some(ev.when.turn)) {
                applied = applied.saturating_add(1);
            } else {
                skipped = skipped.saturating_add(1);
            }
        }
        (applied, skipped)
    }

    /// 从持久化的 `Axis::Ledger` 事件文本回放内存账户余额（兼容旧签名，不带回合号故不重建 `keys`）。
    ///
    /// 使用与 `transact` 一致的 `parse_ledger_row` 与 `tx_signs` 口径；坏行跳过并返回成功回放条数。
    pub fn replay_from_ledger_texts(&mut self, texts: &[String]) -> usize {
        self.money.clear();
        self.holdings.clear();
        self.bank.clear();
        self.keys.clear();
        let mut applied = 0usize;
        for text in texts {
            let Ok(row) = parse_ledger_row(text) else {
                continue;
            };
            if self.apply_parsed_row(&row, None) {
                applied = applied.saturating_add(1);
            }
        }
        applied
    }

    /// 按与 `transact` 相同的符号口径将已解析账行回放到内存账本（双端先校验，零半笔改动）。
    fn apply_parsed_row(&mut self, row: &LedgerRow, turn: Option<i64>) -> bool {
        let (src_sign, dst_sign) = tx_signs(row.mode, &row.src_acct, &row.dst_acct);
        match row.cat {
            Cat::Produce => {
                if !row.dst_acct.is_empty()
                    && self.apply(&row.dst_acct, &row.good, row.qty, 1).is_err()
                {
                    return false;
                }
            }
            Cat::Destroy => {
                if !row.src_acct.is_empty()
                    && self.apply(&row.src_acct, &row.good, row.qty, -1).is_err()
                {
                    return false;
                }
            }
            Cat::Transfer => {
                if !row.src_acct.is_empty()
                    && self
                        .check_apply(&row.src_acct, &row.good, row.qty, src_sign)
                        .is_err()
                {
                    return false;
                }
                if !row.dst_acct.is_empty()
                    && self
                        .check_apply(&row.dst_acct, &row.good, row.qty, dst_sign)
                        .is_err()
                {
                    return false;
                }
                if !row.src_acct.is_empty()
                    && self
                        .apply(&row.src_acct, &row.good, row.qty, src_sign)
                        .is_err()
                {
                    return false;
                }
                if !row.dst_acct.is_empty()
                    && self
                        .apply(&row.dst_acct, &row.good, row.qty, dst_sign)
                        .is_err()
                {
                    return false;
                }
            }
        }
        if let (Some(mode), Some(turn)) = (row.mode, turn) {
            self.keys.insert(Key {
                mode,
                src: row.src.clone(),
                dst: row.dst.clone(),
                good: row.good.clone(),
                turn,
            });
        }
        true
    }

    /// 纯预检余额增减（写前校验，防止溢出或转负造成半笔提交）。
    fn check_apply(&self, acct: &str, good: &str, qty: i64, sign: i64) -> Result<(), Error> {
        let Some((kind, rest)) = acct.split_once(':') else {
            return Err(economy_error(Trade::BadAccount("account_unparsable")));
        };
        let delta = sign.saturating_mul(qty);
        let (old, label) = match kind {
            "money" => (self.money.get(rest).copied().unwrap_or(0), "money"),
            "hold" => (
                self.holdings
                    .get(rest)
                    .and_then(|items| items.get(good))
                    .copied()
                    .unwrap_or(0),
                "hold",
            ),
            "bank.deposit" => (
                self.bank
                    .get(rest)
                    .and_then(|items| items.get("deposit"))
                    .copied()
                    .unwrap_or(0),
                "bank",
            ),
            "bank.loan" => (
                self.bank
                    .get(rest)
                    .and_then(|items| items.get("loan"))
                    .copied()
                    .unwrap_or(0),
                "bank",
            ),
            _ => return Err(economy_error(Trade::BadAccount("account_unparsable"))),
        };
        let Some(new) = old.checked_add(delta) else {
            return Err(economy_error(Trade::NegativeBalance {
                account: label,
                got: i64::MIN,
            }));
        };
        if new < 0 {
            return Err(economy_error(Trade::NegativeBalance {
                account: label,
                got: new,
            }));
        }
        Ok(())
    }

    /// 只读查询某角色的当前资产余额映射（`钱` / `粮食` / `物料`，以及非零存款/贷款）。
    pub fn balances_of(&self, who: &str) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        out.insert(
            MONEY.to_string(),
            self.balance(&format!("money:{who}"), MONEY),
        );
        out.insert(FOOD.to_string(), self.balance(&format!("hold:{who}"), FOOD));
        out.insert(
            MATERIAL.to_string(),
            self.balance(&format!("hold:{who}"), MATERIAL),
        );
        let deposit = self.balance(&format!("bank.deposit:{who}"), MONEY);
        if deposit > 0 {
            out.insert("bank.deposit".to_string(), deposit);
        }
        let loan = self.balance(&format!("bank.loan:{who}"), MONEY);
        if loan > 0 {
            out.insert("bank.loan".to_string(), loan);
        }
        out
    }

    /// 账目余额（真源面）：缺账目读作 0。
    fn balance(&self, acct: &str, good: &str) -> i64 {
        let Some((kind, rest)) = acct.split_once(':') else {
            return 0;
        };
        match kind {
            "money" => self.money.get(rest).copied().unwrap_or(0),
            "hold" => self
                .holdings
                .get(rest)
                .and_then(|items| items.get(good))
                .copied()
                .unwrap_or(0),
            "bank.deposit" => self
                .bank
                .get(rest)
                .and_then(|items| items.get("deposit"))
                .copied()
                .unwrap_or(0),
            "bank.loan" => self
                .bank
                .get(rest)
                .and_then(|items| items.get("loan"))
                .copied()
                .unwrap_or(0),
            _ => 0,
        }
    }

    /// 改一笔余额（真源面），返回落盘镜像。
    ///
    /// 余额转负即 `Err(Trade::NegativeBalance { .. })`（参照实现
    /// `worldsim/economy.py:112-127` 的「穿底」面）。
    fn apply(&mut self, acct: &str, good: &str, qty: i64, sign: i64) -> Result<Mirror, Error> {
        let Some((kind, rest)) = acct.split_once(':') else {
            return Err(economy_error(Trade::BadAccount("account_unparsable")));
        };
        let delta = sign.saturating_mul(qty);
        match kind {
            "money" => {
                let old = self.money.get(rest).copied().unwrap_or(0);
                let Some(new) = old.checked_add(delta) else {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "money",
                        got: i64::MIN,
                    }));
                };
                if new < 0 {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "money",
                        got: new,
                    }));
                }
                self.money.insert(rest.to_string(), new);
                Ok(Mirror {
                    key: format!("economy/{rest}/money"),
                    who: rest.to_string(),
                    value: new,
                })
            }
            "hold" => {
                let items = self.holdings.entry(rest.to_string()).or_default();
                let old = items.get(good).copied().unwrap_or(0);
                let Some(new) = old.checked_add(delta) else {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "hold",
                        got: i64::MIN,
                    }));
                };
                if new < 0 {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "hold",
                        got: new,
                    }));
                }
                items.insert(good.to_string(), new);
                Ok(Mirror {
                    key: format!("economy/{rest}/holding/{good}"),
                    who: rest.to_string(),
                    value: new,
                })
            }
            "bank.deposit" | "bank.loan" => {
                let field = if kind == "bank.deposit" {
                    "deposit"
                } else {
                    "loan"
                };
                let items = self.bank.entry(rest.to_string()).or_default();
                let old = items.get(field).copied().unwrap_or(0);
                let Some(new) = old.checked_add(delta) else {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "bank",
                        got: i64::MIN,
                    }));
                };
                if new < 0 {
                    return Err(economy_error(Trade::NegativeBalance {
                        account: "bank",
                        got: new,
                    }));
                }
                items.insert(field.to_string(), new);
                Ok(Mirror {
                    key: format!("economy/{rest}/bank/{field}"),
                    who: rest.to_string(),
                    value: new,
                })
            }
            _ => Err(economy_error(Trade::BadAccount("account_unparsable"))),
        }
    }

    /// 在册的名字（现金 / 持有 / 银行三面的并集）：回合结算的遍历面。
    fn names(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = BTreeSet::new();
        names.extend(self.money.keys().cloned());
        names.extend(self.holdings.keys().cloned());
        names.extend(self.bank.keys().cloned());
        names.into_iter().collect()
    }

    /// 在册名字（守恒对账的遍历面）。
    pub(crate) fn account_names(&self) -> Vec<String> {
        self.names()
    }

    /// 现金余额（缺账读 0）。
    pub(crate) fn cash_of(&self, who: &str) -> i64 {
        self.balance(&format!("money:{who}"), MONEY)
    }

    /// 持有量（缺账读 0）。
    pub(crate) fn holding_of(&self, who: &str, good: &str) -> i64 {
        self.balance(&format!("hold:{who}"), good)
    }

    /// 存款（缺账读 0）。
    pub(crate) fn deposit_of(&self, who: &str) -> i64 {
        self.balance(&format!("bank.deposit:{who}"), MONEY)
    }

    /// 贷款（缺账读 0）。
    pub(crate) fn loan_of(&self, who: &str) -> i64 {
        self.balance(&format!("bank.loan:{who}"), MONEY)
    }

    /// 账面是否有非零余额（缺事件流时的 fail-closed 判据）。
    pub(crate) fn has_nonzero_books(&self) -> bool {
        self.money.values().any(|v| *v != 0)
            || self
                .holdings
                .values()
                .any(|items| items.values().any(|v| *v != 0))
            || self
                .bank
                .values()
                .any(|items| items.values().any(|v| *v != 0))
    }

    /// 两本内存账是否在「缺键读 0」口径下相等。
    pub(crate) fn books_eq(&self, other: &Economy) -> bool {
        let mut names: BTreeSet<String> = BTreeSet::new();
        names.extend(self.account_names());
        names.extend(other.account_names());
        for name in names {
            if self.cash_of(&name) != other.cash_of(&name) {
                return false;
            }
            if self.deposit_of(&name) != other.deposit_of(&name) {
                return false;
            }
            if self.loan_of(&name) != other.loan_of(&name) {
                return false;
            }
            let mut goods: BTreeSet<String> = BTreeSet::new();
            if let Some(items) = self.holdings.get(&name) {
                goods.extend(items.keys().cloned());
            }
            if let Some(items) = other.holdings.get(&name) {
                goods.extend(items.keys().cloned());
            }
            for good in goods {
                if self.holding_of(&name, &good) != other.holding_of(&name, &good) {
                    return false;
                }
            }
        }
        true
    }
}

// —— 唯一交易台的依赖面 ——

/// 唯一交割台的依赖面。
///
/// 字段（规格 §3「economy.rs」类型面）：注入的账（`&mut dyn Sink`）、状态写口
/// （`kernel::store::Store<S>`——`kernel_store` **crate 根**的聚合体，写口经它的
/// `write_entry`）、经济结算的持有体、见证闸的空间面与朝贡礼制的世界观面。
///
/// **事件流不再单列**：交割行落事件流经同一个聚合体的 `events_mut()` 句柄口取
/// （`kernel::store::Store::events_mut`），故本类型只持一个 `&mut Store<S>`——同源
/// 聚合体的两个可变借用不能并存，分列两个字段会让调用方无法从同一个聚合体同时取到
/// 状态面与事件面。
///
/// 本 crate 不持全局态：本类型**不**持账本本体（账由调用方注入），也不持任何
/// `static`。
pub struct Deps<'a, S> {
    /// 注入的账（降级出口）：拒绝与坏行走这里出声，账上可查。
    pub sink: &'a mut dyn Sink,
    /// 状态写口：余额镜像的唯一写入口（`kernel::store::Store::write_entry`，crate 根
    /// 写口三）；事件流经同一聚合体的 `events_mut()` 句柄口取。
    pub store: &'a mut Store<S>,
    /// 经济结算的持有体（配置 + 余额真源 + 幂等键记忆）。
    pub economy: &'a mut Economy,
    /// 空间：见证闸的目击者面（`None` ⇒ 见证闸判不过）。
    pub space: Option<&'a Space>,
    /// 世界观：朝贡礼制的判据面（`None` ⇒ 礼制不在场）。
    pub worldview: Option<&'a View>,
}

impl<S> std::fmt::Debug for Deps<'_, S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deps")
            .field("economy", &self.economy)
            .field("space", &self.space.is_some())
            .field("worldview", &self.worldview.is_some())
            .finish_non_exhaustive()
    }
}

/// 回合经济结算的结构化反馈（供 `World` 将断粮/欠费/欠息转化为驱力压、声誉罚与债务）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SettleReport {
    /// 人读注记。
    pub notes: Vec<String>,
    /// 本拍断粮的角色名。
    pub food_short: Vec<String>,
    /// 本拍交不起维持费的角色及差额 `(name, shortfall)`。
    pub upkeep_short: Vec<(String, i64)>,
    /// 本拍无力支付贷息的角色及欠息金额 `(name, interest)`。
    pub loan_interest_short: Vec<(String, i64)>,
}

impl<'a, S> Deps<'a, S> {
    /// 唯一交割台：两闸 + 结算单点。
    ///
    /// 顺序（不可换）：
    ///
    /// 1. 交易台未装 ⇒ `Err(Trade::Uninstalled)`；
    /// 2. mode 表外 ⇒ `Err(Trade::BadMode(..))`；
    /// 3. 交割要素不合法（数量 ≤ 0 / 货品为空 / 转移口缺端点）⇒ `Err(Trade::BadDeal)`；
    /// 4. 幂等键重放 ⇒ 拒绝并出声（账上可查），**不**产生第二条账行；
    /// 5. 转移口两端同名 ⇒ `Err(Trade::SameEndpoint)`；
    /// 6. **前置闸**：数据驱动的充分性 + `steal` / `tribute` / `repay_loan` 特例；
    /// 7. **见证闸**：在场见证（消费 `crate::mech::sight` 的目击者面）；
    /// 8. **结算单点**：账行先落事件流，账目后改（顺序不可倒置）。
    ///
    /// 守恒不平**不在**本函数报错：守恒的唯一错误面是审计侧的守恒不平变体
    /// （`Reconcile` 的守恒变体，`02-crate与目标文件.md:170`），由
    /// `audit::check_conservation` 产出（本模块不持第二口径）。
    pub fn transact(
        &mut self,
        mode: &str,
        src: &str,
        dst: &str,
        good: &str,
        qty: i64,
        when: &When,
    ) -> Result<Row, Error> {
        if !self.economy.installed {
            return Err(economy_error(Trade::Uninstalled));
        }
        let Ok(mode) = Mode::try_from(mode) else {
            self.voice(
                Kind::CycleTicketReused,
                &format!("economy.mode_out_of_set:{mode}"),
            );
            return Err(economy_error(Trade::BadMode("mode_out_of_set")));
        };
        let cat = mode.cat();
        if qty <= 0 || good.is_empty() {
            return Err(economy_error(Trade::BadDeal));
        }
        if cat == Cat::Transfer && (src.is_empty() || dst.is_empty()) {
            return Err(economy_error(Trade::BadDeal));
        }
        let key = Key {
            mode,
            src: src.to_string(),
            dst: dst.to_string(),
            good: good.to_string(),
            turn: when.turn,
        };
        if self.economy.keys.contains(&key) {
            self.voice(
                Kind::CycleTicketReused,
                &format!("economy.dup_tx:{}/{}/{}/{}", mode.as_str(), src, dst, good),
            );
            return Err(economy_error(Trade::BadDeal));
        }
        if cat == Cat::Transfer && src == dst {
            return Err(economy_error(Trade::SameEndpoint));
        }

        // 账目面（参照实现 `worldsim/economy.py:140-143`）：`steal` 的两端对调
        // （`src` 侧为受害者失、`dst` 侧为窃者得）。
        let (src_acct, dst_acct) = if mode == Mode::Steal {
            (account_of(dst, good, mode)?, account_of(src, good, mode)?)
        } else {
            let src_acct = if cat == Cat::Produce {
                String::new()
            } else {
                account_of(src, good, mode)?
            };
            let dst_acct = if cat == Cat::Destroy {
                String::new()
            } else {
                account_of(dst, good, mode)?
            };
            (src_acct, dst_acct)
        };

        // 交割行先成形（纯计算、无副作用），两闸按行面校验。
        let row = Row {
            cat,
            mode,
            src: src.to_string(),
            dst: dst.to_string(),
            good: good.to_string(),
            qty,
            src_acct: src_acct.clone(),
            dst_acct: dst_acct.clone(),
            evidence_aid: None,
            why: String::new(),
        };

        // ① 前置闸。
        self.front_gate(&row)?;
        // ② 见证闸。
        self.witness_gate(mode, src, dst, when)?;

        // 结算单点：双端算术先预检，零半笔改动；账行先写（事件流），账目后改（状态写口）。
        let (src_sign, dst_sign) = tx_signs(Some(mode), &src_acct, &dst_acct);
        if !src_acct.is_empty() {
            self.economy.check_apply(&src_acct, good, qty, src_sign)?;
        }
        if !dst_acct.is_empty() {
            self.economy.check_apply(&dst_acct, good, qty, dst_sign)?;
        }
        self.write_ledger(&row, when)?;
        let old_src = (!src_acct.is_empty()).then(|| self.economy.balance(&src_acct, good));
        if !src_acct.is_empty() {
            let mirror = self.economy.apply(&src_acct, good, qty, src_sign)?;
            if let Err(err) = self.write_mirror(mirror) {
                let _ = self.economy.apply(&src_acct, good, qty, -src_sign);
                return Err(err);
            }
        }
        if !dst_acct.is_empty() {
            let mirror = self.economy.apply(&dst_acct, good, qty, dst_sign)?;
            if let Err(err) = self.write_mirror(mirror) {
                let _ = self.economy.apply(&dst_acct, good, qty, -dst_sign);
                if old_src.is_some() {
                    let _ = self.economy.apply(&src_acct, good, qty, -src_sign);
                }
                return Err(err);
            }
        }
        self.economy.keys.insert(key);
        Ok(row)
    }

    /// 买注意力（助推）：助推物表外 ⇒ `Err(Trade::BadBoostItem)`。
    ///
    /// 参照实现 `worldsim/economy.py:227-251`。助推的价 = `economy.attention_cost ×
    /// 回合数`；`build` 另耗物料，`recharge` 只付价（驱力回填由调用方的驱力面承担）。
    pub fn boost(&mut self, who: &str, item: &str, rounds: i64, when: &When) -> Result<Row, Error> {
        let Ok(item) = Boost::try_from(item) else {
            return Err(economy_error(Trade::BadBoostItem));
        };
        let rounds = rounds.max(1);
        let unit = to_qty(self.economy.cfg.attention_cost);
        let price = unit.saturating_mul(rounds);
        if price <= 0 {
            return Err(economy_error(Trade::BadDeal));
        }
        if item == Boost::Build {
            let have = self.economy.balance(&format!("hold:{who}"), MATERIAL);
            if have < rounds {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.boost_material_short:{who}"),
                );
                return Err(economy_error(Trade::NegativeBalance {
                    account: "hold",
                    got: have - rounds,
                }));
            }
            self.transact(Mode::Consume.as_str(), who, "", MATERIAL, rounds, when)?;
        }
        self.transact(Mode::PayService.as_str(), who, "", MONEY, price, when)
    }

    /// 回合结算单点（兼容接口）：返回注记列表，内部委托 [`Deps::settle_detailed`]。
    pub fn settle(&mut self, when: &When) -> Result<Vec<String>, Error> {
        Ok(self.settle_detailed(when)?.notes)
    }

    /// 回合结算单点（结构化反馈）：口粮、维持费、存息与贷息。
    pub fn settle_detailed(&mut self, when: &When) -> Result<SettleReport, Error> {
        let names = self.economy.names();
        let consume = to_count(self.economy.cfg.consume_per_agent);
        let upkeep = to_count(self.economy.cfg.upkeep_fee);
        let deposit_rate = self.economy.cfg.deposit_rate;
        let loan_rate = self.economy.cfg.loan_rate;
        let mut report = SettleReport::default();
        for name in names {
            let food = self.economy.balance(&format!("hold:{name}"), FOOD);
            if consume > 0 {
                if food >= consume {
                    self.transact(Mode::Consume.as_str(), &name, "", FOOD, consume, when)?;
                } else {
                    if food > 0 {
                        self.transact(Mode::Consume.as_str(), &name, "", FOOD, food, when)?;
                    }
                    report.food_short.push(name.clone());
                    report.notes.push(format!("{name} 断粮(驱力压)"));
                }
            }
            if consume > 0 && report.food_short.iter().any(|short| short == &name) {
                self.transact(Mode::Work.as_str(), "", &name, FOOD, consume, when)?;
                report.notes.push(format!("{name} 劳作得粮 {consume}"));
            }
            let cash = self.economy.balance(&format!("money:{name}"), MONEY);
            if upkeep > 0 {
                if cash >= upkeep {
                    self.transact(Mode::PayService.as_str(), &name, "", MONEY, upkeep, when)?;
                } else {
                    if cash > 0 {
                        self.transact(Mode::PayService.as_str(), &name, "", MONEY, cash, when)?;
                    }
                    let shortfall = upkeep.saturating_sub(cash);
                    report.upkeep_short.push((name.clone(), shortfall));
                    report.notes.push(format!("{name} 交不起维持(现金 {cash})"));
                }
            }
            let deposit = self.economy.balance(&format!("bank.deposit:{name}"), MONEY);
            if deposit > 0 {
                let interest = to_qty(to_f64(deposit) * deposit_rate);
                if interest > 0 {
                    self.transact(Mode::InterestIn.as_str(), "", &name, MONEY, interest, when)?;
                }
            }
            let loan = self.economy.balance(&format!("bank.loan:{name}"), MONEY);
            if loan > 0 {
                let interest = to_qty(to_f64(loan) * loan_rate);
                if interest > 0 {
                    let cash = self.economy.balance(&format!("money:{name}"), MONEY);
                    if cash >= interest {
                        self.transact(
                            Mode::InterestOut.as_str(),
                            &name,
                            "",
                            MONEY,
                            interest,
                            when,
                        )?;
                    } else {
                        report.loan_interest_short.push((name.clone(), interest));
                        report
                            .notes
                            .push(format!("{name} 贷息 {interest} 无力支付, 挂账下回合"));
                    }
                }
            }
        }
        Ok(report)
    }

    /// ① 前置闸：数据驱动的充分性 + `steal` / `tribute` / `repay_loan` 特例。
    ///
    /// 参照实现 `worldsim/economy.py:158-180`。闸不过 ⇒ 拒绝并出声（账上可查）；
    /// 拒绝面按 `Trade` 八变体闭集落 `BadDeal`（闭集里没有「闸不过」的专属
    /// 变体；待总纲补变体时改挂）。校验面读已成形的交割行（[`Row`]）。
    fn front_gate(&mut self, row: &Row) -> Result<(), Error> {
        let mode = row.mode;
        let src_acct: &str = row.src_acct.as_str();
        let dst_acct: &str = row.dst_acct.as_str();
        let good: &str = row.good.as_str();
        let qty = row.qty;
        let src: &str = row.src.as_str();
        let dst: &str = row.dst.as_str();
        if mode == Mode::Borrow && !src_acct.starts_with("bank.loan") {
            self.voice(
                Kind::CycleTicketReused,
                &format!("economy.borrow_non_bank:{src}:{dst}"),
            );
            return Err(economy_error(Trade::BadDeal));
        }
        let skip_borrow_bank = mode == Mode::Borrow && src_acct.starts_with("bank.loan");
        if !src_acct.is_empty() && !skip_borrow_bank {
            let have = self.economy.balance(src_acct, good);
            if have < qty {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.insufficient:{src}:{good}:{qty}"),
                );
                return Err(economy_error(Trade::NegativeBalance {
                    account: account_kind(src_acct),
                    got: have - qty,
                }));
            }
        }
        if mode == Mode::RepayLoan && !dst_acct.is_empty() {
            let have = self.economy.balance(dst_acct, good);
            if have < qty {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.loan_short:{dst}:{qty}"),
                );
                return Err(economy_error(Trade::NegativeBalance {
                    account: "bank.loan",
                    got: have - qty,
                }));
            }
        }
        if mode == Mode::Steal {
            let (src_cell, dst_cell) = match (self.cell_of(src), self.cell_of(dst)) {
                (Some(a), Some(b)) => (a, b),
                _ => {
                    self.voice(
                        Kind::CycleTicketReused,
                        &format!("economy.steal_no_cell:{src}"),
                    );
                    return Err(economy_error(Trade::BadDeal));
                }
            };
            if !same_or_adjacent(&src_cell, &dst_cell) {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.steal_far:{src}:{dst}"),
                );
                return Err(economy_error(Trade::BadDeal));
            }
            let relation = self.relation_of(src, dst);
            if relation >= self.economy.cfg.steal_hostility_threshold {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.steal_no_hostility:{src}:{dst}"),
                );
                return Err(economy_error(Trade::BadDeal));
            }
        }
        if mode == Mode::Tribute {
            let rite = self.rite_present();
            if !rite {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.tribute_no_rite:{src}:{dst}"),
                );
                return Err(economy_error(Trade::BadDeal));
            }
        }
        Ok(())
    }

    /// ② 见证闸：在场见证（消费 `crate::mech::sight` 的目击者面）。
    ///
    /// 参照实现 `worldsim/economy.py:181-186`：目击通道炸 ⇒ 出声降级不吞（本闸的
    /// 目击面不可用 ⇒ 见证不成立 ⇒ 拒绝）。
    fn witness_gate(&mut self, mode: Mode, src: &str, dst: &str, when: &When) -> Result<(), Error> {
        if mode != Mode::Steal {
            return Ok(());
        }
        let (Some(src_cell), Some(dst_cell)) = (self.cell_of(src), self.cell_of(dst)) else {
            return Err(economy_error(Trade::BadDeal));
        };
        let daylight = when.hour.map(kernel::engine::daylight::daylight_at);
        let lit = daylight.is_some_and(|light| light > kernel::schema::consts::DARK_LIGHT);
        if src_cell == dst_cell {
            if !lit {
                self.voice(
                    Kind::CycleTicketReused,
                    &format!("economy.steal_unseen:{src}:{dst}"),
                );
                return Err(economy_error(Trade::BadDeal));
            }
            return Ok(());
        }
        let mut occupants = self.living_occupants();
        occupants.insert(src.to_string(), src_cell);
        occupants.insert(dst.to_string(), dst_cell);
        let Some(space) = self.space else {
            self.voice(Kind::CycleTicketReused, "economy.witness_no_space");
            return Err(economy_error(Trade::BadDeal));
        };
        let params = steal_sight_params();
        let field = sight::light_field(space, &params, daylight);
        let witnesses = sight::witnesses_of(space, &dst_cell, &occupants, Some(&field), None)?;
        let colocated_lit = lit
            && occupants
                .iter()
                .any(|(name, cell)| name != src && *cell == dst_cell);
        if witnesses.observers.is_empty() && !colocated_lit {
            self.voice(
                Kind::CycleTicketReused,
                &format!("economy.steal_unseen:{src}:{dst}"),
            );
            return Err(economy_error(Trade::BadDeal));
        }
        Ok(())
    }

    /// 在册存活角色的落格（steal 见证集合；缺格者不入列）。
    fn living_occupants(&mut self) -> BTreeMap<sight::Name, Cell> {
        let mut out = BTreeMap::new();
        let names = self
            .store
            .state_mut()
            .read("agents")
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default();
        for item in names {
            let Some(name) = item.as_str() else {
                continue;
            };
            let alive = self
                .store
                .state_mut()
                .read(&format!("agent/{name}/alive"))
                .and_then(|entry| entry.value.as_bool())
                != Some(false);
            if !alive {
                continue;
            }
            if let Some(cell) = self.cell_of(name) {
                out.insert(name.to_string(), cell);
            }
        }
        out
    }

    /// 朝贡礼制是否在场（世界观面）。
    fn rite_present(&self) -> bool {
        let Some(view) = self.worldview else {
            return false;
        };
        view.constraints()
            .iter()
            .chain(view.econ_hints().iter())
            .any(|text| {
                text.contains("hierarchy") || text.contains("朝贡") || text.contains("礼制")
            })
    }

    /// 角色的落格（状态读面）：缺格 ⇒ `None`。
    ///
    /// 读面经 crate 根聚合体的 `state_mut()` 句柄口取组件本体（`kernel::store::Store`
    /// 只有三个写口与三个句柄口，无只读口；借用不绕闸）。
    fn cell_of(&mut self, name: &str) -> Option<Cell> {
        let entry = self.store.state_mut().read(&format!("agent/{name}/cell"))?;
        let items = entry.value.as_array()?;
        let x = items.first().and_then(serde_json::Value::as_i64)?;
        let y = items.get(1).and_then(serde_json::Value::as_i64)?;
        let z = items.get(2).and_then(serde_json::Value::as_i64)?;
        let (Ok(x), Ok(y), Ok(z)) = (i32::try_from(x), i32::try_from(y), i32::try_from(z)) else {
            return None;
        };
        Some(Cell(x, y, z))
    }

    /// 两人的关系值（状态读面）：统一取规范键 `rel/{src}/{dst}/trust`，缺键或非有限数读作 0。
    fn relation_of(&mut self, src: &str, dst: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("rel/{src}/{dst}/trust"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    }

    /// 账行先写：交割行落事件流（`kind = ledger`）。
    fn write_ledger(&mut self, row: &Row, when: &When) -> Result<(), Error> {
        let text =
            canonical_json(&row.to_value()).map_err(|_err| store_error("ledger.canonical_json"))?;
        let mut who: Vec<String> = Vec::new();
        for name in [&row.src, &row.dst] {
            if name.is_empty() || name.starts_with(BANK) {
                continue;
            }
            if !who.iter().any(|item| item == name) {
                who.push(name.clone());
            }
        }
        if who.is_empty() {
            who.push("world".to_string());
        }
        let event = Event {
            eid: 0,
            kind: Axis::Ledger.as_str().to_string(),
            who,
            when: when.clone(),
            r#where: String::new(),
            text,
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(false),
            death: Some(false),
        };
        self.store
            .events_mut()
            .append(&event)
            .map_err(|_err| store_error("eventlog.append"))?;
        Ok(())
    }

    /// 账目后改：余额镜像落状态写口（`kernel::store::Store::write_entry`，crate 根写口三）。
    fn write_mirror(&mut self, mirror: Mirror) -> Result<(), Error> {
        let value = serde_json::Value::from(mirror.value);
        self.store
            .write_entry(&mirror.key, &value, &mirror.who)
            .map_err(|_err| store_error("state.write_entry"))?;
        Ok(())
    }

    /// 出声（降级出口）：坏行与拒绝都经注入的账，账上可查。
    fn voice(&mut self, kind: Kind, note: &str) {
        self.sink.degrade(kind, ctx(), note);
    }
}

// —— 模式归类 ——

impl Mode {
    /// 科目三分类：`gift` 是纯转移、不进产生口（参照实现 `worldsim/economy.py:42-45`）。
    fn cat(self) -> Cat {
        match self {
            Mode::Work | Mode::PitchMint | Mode::Import | Mode::InterestIn => Cat::Produce,
            Mode::Consume
            | Mode::Decay
            | Mode::PayService
            | Mode::Confiscate
            | Mode::InterestOut => Cat::Destroy,
            _ => Cat::Transfer,
        }
    }
}

// —— 内部小工具 ——

/// 账目串（参照实现 `worldsim/economy.py:96-103`）。
///
/// 记账端必须可解析：端点名为空或为虚口 ⇒ `Err(Trade::BadAccount(..))`。
fn account_of(name: &str, good: &str, mode: Mode) -> Result<String, Error> {
    if name.is_empty() {
        return Err(economy_error(Trade::BadAccount("account_empty")));
    }
    if name == VOID {
        return Err(economy_error(Trade::BadAccount("account_void")));
    }
    if let Some(rest) = name.strip_prefix(BANK) {
        let field = match mode {
            Mode::Deposit | Mode::Withdraw => "deposit",
            Mode::Borrow | Mode::RepayLoan => "loan",
            _ => return Err(economy_error(Trade::BadAccount("account_bank_mode"))),
        };
        return Ok(format!("bank.{field}:{rest}"));
    }
    if good == MONEY {
        Ok(format!("money:{name}"))
    } else {
        Ok(format!("hold:{name}"))
    }
}

/// 账目串的科目标签（`NegativeBalance` 的静态载荷）。
fn account_kind(acct: &str) -> &'static str {
    let Some((kind, _)) = acct.split_once(':') else {
        return "account";
    };
    match kind {
        "money" => "money",
        "hold" => "hold",
        "bank.deposit" => "bank.deposit",
        "bank.loan" => "bank.loan",
        _ => "account",
    }
}

/// steal 见证用的缺省视线参数（数值取 `kernel::schema::tuning` 单源）。
fn steal_sight_params() -> sight::Params {
    sight::Params {
        light_decay: 0.80,
        light_min: 0.05,
        fog_k: 0.32,
        dust_block: u16::from(kernel::schema::tuning::DUST_BLOCK),
        daylight_default: kernel::schema::tuning::DAYLIGHT,
        dark_light: kernel::schema::consts::DARK_LIGHT,
        sight_range: u32::try_from(kernel::schema::tuning::SIGHT_RANGE).unwrap_or(60),
        hear_radius: 12.0,
        floor_weight: 3.0,
        sight_dust_damp: kernel::schema::tuning::SIGHT_DUST_DAMP,
    }
}

/// 两格是否同格或邻格（见证闸与窃取前置的判据面）。
fn same_or_adjacent(a: &Cell, b: &Cell) -> bool {
    let dx = i64::from(a.0) - i64::from(b.0);
    let dy = i64::from(a.1) - i64::from(b.1);
    let dz = i64::from(a.2) - i64::from(b.2);
    dx.abs() <= 1 && dy.abs() <= 1 && dz.abs() <= 1
}

/// 整数转浮点（不走 `as` 截断：走十进制字面解析）。
fn to_f64(value: i64) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

/// 浮点转整数数量（四舍五入后不足 1 记 0）。用于利率等可合法为 0 的折算。
///
/// 走十进制字面解析（`f64` → `String` → `i64`），不用 `as` 截断。
fn to_qty(value: f64) -> i64 {
    if !value.is_finite() {
        return 0;
    }
    let rounded = value.round();
    if rounded < 1.0 {
        return 0;
    }
    rounded.to_string().parse::<i64>().unwrap_or(0)
}

/// 计数数量：非正或非有限记 0；正配置至少收 1（避免 `0.1` 被 `to_qty` 吃成静默空转）。
fn to_count(value: f64) -> i64 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    let rounded = value.round();
    if rounded < 1.0 {
        return 1;
    }
    rounded.to_string().parse::<i64>().unwrap_or(1).max(1)
}

/// 文本 → JSON 值。
fn text(value: &str) -> serde_json::Value {
    serde_json::Value::String(value.to_string())
}

/// 交割失败面。
fn economy_error(why: Trade) -> Error {
    Error::Economy { why }
}

/// 写口 / 流件失败面。
///
/// crate 根错误面五变体固定（`01-契约与错误面.md:154`），本模块借 `Config` 这一支
/// 承载写口 IO 失败（待总纲补 crate 根变体时改挂）。
fn store_error(key: &'static str) -> Error {
    Error::Config {
        origin: std::path::PathBuf::from(key),
        line: 0,
        why: Config::BadType { key },
    }
}

/// 降级记录的 ctx 面。
///
/// L1 的 `Ctx.kind` 只有 LLM 闭集，世界域的记录没有专属位点；此处取世界域最接近的
/// 位点并在此登记口径（待总纲补世界域 ctx 位点）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Storygen,
        run_dir: None,
    }
}
