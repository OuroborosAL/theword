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
const MONEY: &str = "钱";

/// 口粮货品名（参照实现 `worldsim/economy.py:46` 的 `FOOD_GOOD`）。
const FOOD: &str = "粮食";

/// 物料货品名（参照实现 `worldsim/economy.py:46` 的 `MAT_GOOD`）。
const MATERIAL: &str = "物料";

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

    /// 从持久化的 `Axis::Ledger` 事件文本回放内存账户余额（供断点恢复重建 `money`/`holdings`/`bank`）。
    ///
    /// 只读历史已落盘且通过两闸验证的账行；坏行跳过并返回已成功回放的条数。
    pub fn replay_from_ledger_texts(&mut self, texts: &[String]) -> usize {
        self.money.clear();
        self.holdings.clear();
        self.bank.clear();
        let mut applied = 0usize;
        for text in texts {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
                continue;
            };
            let Some(obj) = value.as_object() else {
                continue;
            };
            let Some(cat) = obj.get("cat").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(good) = obj.get("good").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(qty) = obj.get("qty").and_then(serde_json::Value::as_i64) else {
                continue;
            };
            if qty <= 0 {
                continue;
            }
            let src_acct = obj
                .get("src_acct")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let dst_acct = obj
                .get("dst_acct")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let ok = match cat {
                "produce" => {
                    dst_acct.is_empty() || self.apply(dst_acct, good, qty, 1).is_ok()
                }
                "destroy" => {
                    src_acct.is_empty() || self.apply(src_acct, good, qty, -1).is_ok()
                }
                "transfer" => {
                    let s_ok = src_acct.is_empty() || self.apply(src_acct, good, qty, -1).is_ok();
                    let d_ok = dst_acct.is_empty() || self.apply(dst_acct, good, qty, 1).is_ok();
                    s_ok && d_ok
                }
                _ => false,
            };
            if ok {
                applied = applied.saturating_add(1);
            }
        }
        applied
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
        self.witness_gate(mode, src, dst)?;

        // 结算单点：账行先写（事件流），账目后改（状态写口）。
        self.write_ledger(&row, when)?;
        let src_sign = if mode == Mode::Borrow && src_acct.starts_with("bank.loan") {
            1
        } else {
            -1
        };
        let dst_sign = if mode == Mode::RepayLoan && dst_acct.starts_with("bank.loan") {
            -1
        } else {
            1
        };
        if !src_acct.is_empty() {
            let mirror = self.economy.apply(&src_acct, good, qty, src_sign)?;
            self.write_mirror(mirror)?;
        }
        if !dst_acct.is_empty() {
            let mirror = self.economy.apply(&dst_acct, good, qty, dst_sign)?;
            self.write_mirror(mirror)?;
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

    /// 回合结算单点：口粮、维持费、存息与贷息。
    ///
    /// 参照实现 `worldsim/economy.py:303-330`（`settle_round`）。断粮与交不起维持
    /// 产出一句注记（驱力压由调用方的驱力面承担）；账目变更一律经 [`Deps::transact`]。
    pub fn settle(&mut self, when: &When) -> Result<Vec<String>, Error> {
        let names = self.economy.names();
        let consume = to_qty(self.economy.cfg.consume_per_agent);
        let upkeep = to_qty(self.economy.cfg.upkeep_fee);
        let deposit_rate = self.economy.cfg.deposit_rate;
        let loan_rate = self.economy.cfg.loan_rate;
        let mut notes: Vec<String> = Vec::new();
        for name in names {
            let food = self.economy.balance(&format!("hold:{name}"), FOOD);
            if food > 0 && consume > 0 {
                let qty = food.min(consume);
                self.transact(Mode::Consume.as_str(), &name, "", FOOD, qty, when)?;
            } else {
                notes.push(format!("{name} 断粮(驱力压)"));
            }
            let cash = self.economy.balance(&format!("money:{name}"), MONEY);
            if upkeep > 0 && cash >= upkeep {
                self.transact(Mode::PayService.as_str(), &name, "", MONEY, upkeep, when)?;
            } else {
                notes.push(format!("{name} 交不起维持(现金 {cash})"));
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
                        notes.push(format!("{name} 贷息 {interest} 无力支付, 挂账下回合"));
                    }
                }
            }
        }
        Ok(notes)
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
        if !src_acct.is_empty() && mode != Mode::Borrow {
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
    fn witness_gate(&mut self, mode: Mode, src: &str, dst: &str) -> Result<(), Error> {
        if mode != Mode::Steal {
            return Ok(());
        }
        let (Some(src_cell), Some(dst_cell)) = (self.cell_of(src), self.cell_of(dst)) else {
            return Err(economy_error(Trade::BadDeal));
        };
        let Some(space) = self.space else {
            self.voice(Kind::CycleTicketReused, "economy.witness_no_space");
            return Err(economy_error(Trade::BadDeal));
        };
        let mut occupants: BTreeMap<sight::Name, Cell> = BTreeMap::new();
        occupants.insert(src.to_string(), src_cell);
        occupants.insert(dst.to_string(), dst_cell);
        let witnesses = sight::witnesses_of(space, &dst_cell, &occupants, None, None)?;
        if witnesses.observers.is_empty() {
            self.voice(
                Kind::CycleTicketReused,
                &format!("economy.steal_unseen:{src}:{dst}"),
            );
            return Err(economy_error(Trade::BadDeal));
        }
        Ok(())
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

    /// 两人的关系值（状态读面）：缺关系读作 0。
    fn relation_of(&mut self, src: &str, dst: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("relation/{src}/{dst}"))
            .and_then(|entry| entry.value.as_f64())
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

/// 浮点转整数数量（向下取整到 1；小数不足 1 记 0）。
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
