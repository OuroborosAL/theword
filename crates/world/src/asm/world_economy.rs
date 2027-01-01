//! `world` 子模块：经济结算、债务追踪、开局注入、交易提案、
//! 死亡与遗产清算、天气暴露剂量、守恒校验与降级记账。

use super::*;

/// 默认债务账期（回合数）。
const DEFAULT_DEBT_TERM_TURNS: i64 = 6;

/// 暴露剂量超阈门槛（达到后扣减 `safety` 需求）。
const EXPOSURE_SAFETY_THRESHOLD: f64 = 1.0;

/// 公共遗产兜底账户名（非虚口 `VOID`，保证转移守恒）。
pub(super) const PUBLIC_ESTATE_ACCOUNT: &str = "world";

impl World {
    /// 读取角色当前天气/沙尘暴露剂量（缺键或非有限数按 `0.0`）。
    pub fn agent_exposure_dose(&mut self, name: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/exposure_dose"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
    }

    /// 记录一条债务（写穿状态仓 `agent/<债务人>/debts`，含到期回合 `due_turn` 与 `status`）。
    pub fn record_debt(&mut self, debtor: &str, creditor: &str, good: &str, qty: i64) {
        if qty <= 0 || debtor.trim().is_empty() || creditor.trim().is_empty() {
            return;
        }
        let turn = self.clock.turn();
        let mut debts = self.agent_debts(debtor);
        debts.push(serde_json::json!({
            "creditor": creditor,
            "good": good,
            "qty": qty,
            "turn": turn,
            "due_turn": turn.saturating_add(DEFAULT_DEBT_TERM_TURNS),
            "status": "open",
        }));
        if self
            .store
            .write_entry(
                &format!("agent/{debtor}/debts"),
                &serde_json::Value::Array(debts),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("debt write failed ({debtor} -> {creditor})"),
            );
        } else {
            self.last_metrics.debts_added = self.last_metrics.debts_added.saturating_add(1);
        }
    }

    /// 读取角色当前债务列表（`agent/<名>/debts`）。
    pub fn agent_debts(&mut self, name: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/debts"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 建档期开局资产注入（经 `crate::mech::economy::Deps::transact("import", ...)` 合法入账）。
    ///
    /// 组合根应经 [`World::new_with_opening_assets`] 在装配事务内调用本方法：入账失败时
    /// 装配入口会清掉本次流件，避免半成品运行目录挡住重试。
    pub fn credit_opening_assets(
        &mut self,
        who: &str,
        money: i64,
        food: i64,
        material: i64,
    ) -> Result<(), Error> {
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let mut deps = EconomyDeps {
            sink: &mut self.sink,
            store: &mut self.store,
            economy: &mut self.economy,
            space: Some(&self.space),
            worldview: self.worldview.as_ref(),
        };
        for (good, qty) in [
            (crate::mech::economy::MONEY, money),
            (crate::mech::economy::FOOD, food),
            (crate::mech::economy::MATERIAL, material),
        ] {
            if qty > 0 {
                deps.transact("import", "", who, good, qty, &when)
                    .map_err(|_| Error::Config)?;
            }
        }
        Ok(())
    }

    /// 检查并在生理/安全双枯竭（`libido_supply <= 0 && safety <= 0`）时落地死亡转移：
    /// 写 `agent/<名>/alive = false`、清算死者正余额遗产（先还债再转同阵营存活继承人或公共账户 `"world"`，
    /// 全程经 `Mode::Repay` / `Mode::Transfer` 保证守恒 0 差额）、并追加 `Axis::Death` 事件。
    pub(crate) fn check_and_apply_death(
        &mut self,
        name: &str,
        when: &When,
        where_: &str,
    ) -> Result<bool, Error> {
        if !self.agent_alive(name) {
            return Ok(false);
        }
        let libido = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/libido_supply"))
            .and_then(|entry| entry.value.as_f64());
        let safety = self
            .store
            .state_mut()
            .read(&format!("agent/{name}/safety"))
            .and_then(|entry| entry.value.as_f64());
        let (Some(libido), Some(safety)) = (libido, safety) else {
            return Ok(false);
        };
        if !libido.is_finite() || !safety.is_finite() || libido > 0.0 || safety > 0.0 {
            return Ok(false);
        }
        self.store
            .write_entry(
                &format!("agent/{name}/alive"),
                &serde_json::Value::Bool(false),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        if self.ring.remove_actor(name).is_err() {
            // 若角色本已不在轮转环中，保持幂等。
        }
        let estate_note = self.liquidate_estate(name, when);
        let text = if estate_note.is_empty() {
            format!("{name} 因身心枯竭倒下")
        } else {
            format!("{name} 因身心枯竭倒下（遗产：{estate_note}）")
        };
        let death_event = kernel::schema::model::Event {
            eid: 0,
            kind: kernel::schema::consts::Axis::Death.as_str().to_string(),
            who: vec![name.to_string()],
            when: when.clone(),
            r#where: where_.to_string(),
            text,
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(true),
            death: Some(true),
        };
        self.store
            .events_mut()
            .append(&death_event)
            .map_err(|_| Error::Config)?;
        Ok(true)
    }

    /// 死后遗产清算（严格守恒：先取出存款、偿还银行贷款与存活债权人 `open`/`overdue` 债务，
    /// 余产转同阵营存活继承人或 `"world"` 公共账户）。债务状态只在对应交割成功后改写。
    fn liquidate_estate(&mut self, deceased: &str, when: &When) -> String {
        let mut notes: Vec<String> = Vec::new();
        let bank_name = format!("bank:{deceased}");

        let deposit = self.economy.deposit_of(deceased);
        if deposit > 0 {
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            if deps
                .transact(
                    "withdraw",
                    &bank_name,
                    deceased,
                    crate::mech::economy::MONEY,
                    deposit,
                    when,
                )
                .is_ok()
            {
                notes.push(format!("取存款{deposit}"));
            }
        }

        let loan = self.economy.loan_of(deceased);
        let cash_for_loan = self.economy.cash_of(deceased);
        if loan > 0 && cash_for_loan > 0 {
            let pay = cash_for_loan.min(loan);
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            if deps
                .transact(
                    "repay_loan",
                    deceased,
                    &bank_name,
                    crate::mech::economy::MONEY,
                    pay,
                    when,
                )
                .is_ok()
            {
                notes.push(format!("还贷{pay}"));
            }
        }

        let mut remaining: std::collections::BTreeMap<String, i64> = self
            .economy
            .balances_of(deceased)
            .into_iter()
            .filter(|(k, v)| *v > 0 && !k.starts_with("bank."))
            .collect();

        // 按 (creditor, good) 汇总拟还额；债务状态留到交割成功后再改。
        let mut debts = self.agent_debts(deceased);
        let mut repay_plan: std::collections::BTreeMap<(String, String), i64> =
            std::collections::BTreeMap::new();
        let mut planned: Vec<(usize, String, String, i64, i64)> = Vec::new();
        for (idx, item) in debts.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let status = obj
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("open");
            if status != "open" && status != "overdue" {
                continue;
            }
            let Some(creditor) = obj
                .get("creditor")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let Some(good) = obj
                .get("good")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
            else {
                continue;
            };
            let qty = obj
                .get("qty")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if qty <= 0 || creditor == deceased {
                continue;
            }
            let creditor_ok = creditor == PUBLIC_ESTATE_ACCOUNT
                || creditor == "bank"
                || self.agent_alive(&creditor);
            if !creditor_ok {
                continue;
            }
            let avail = remaining.get(&good).copied().unwrap_or(0);
            if avail <= 0 {
                continue;
            }
            let pay = avail.min(qty);
            *remaining.entry(good.clone()).or_insert(0) -= pay;
            *repay_plan
                .entry((creditor.clone(), good.clone()))
                .or_insert(0) += pay;
            planned.push((idx, creditor, good, pay, qty));
        }

        let mut succeeded: std::collections::BTreeSet<(String, String)> =
            std::collections::BTreeSet::new();
        for ((creditor, good), qty) in repay_plan {
            if qty <= 0 {
                continue;
            }
            let ok = if creditor == "bank" {
                if good != crate::mech::economy::MONEY {
                    false
                } else {
                    let mut deps = EconomyDeps {
                        sink: &mut self.sink,
                        store: &mut self.store,
                        economy: &mut self.economy,
                        space: Some(&self.space),
                        worldview: self.worldview.as_ref(),
                    };
                    deps.transact("confiscate", deceased, "", &good, qty, when)
                        .is_ok()
                }
            } else {
                let mut deps = EconomyDeps {
                    sink: &mut self.sink,
                    store: &mut self.store,
                    economy: &mut self.economy,
                    space: Some(&self.space),
                    worldview: self.worldview.as_ref(),
                };
                deps.transact("repay", deceased, &creditor, &good, qty, when)
                    .is_ok()
            };
            if ok {
                succeeded.insert((creditor.clone(), good.clone()));
                notes.push(format!("还{creditor}{good}{qty}"));
            } else {
                *remaining.entry(good).or_insert(0) += qty;
            }
        }

        let mut debts_changed = false;
        for (idx, creditor, good, pay, qty) in planned {
            if !succeeded.contains(&(creditor, good.clone())) {
                continue;
            }
            let Some(obj) = debts
                .get_mut(idx)
                .and_then(serde_json::Value::as_object_mut)
            else {
                continue;
            };
            if pay == qty {
                obj.insert("status".to_string(), serde_json::Value::from("settled"));
            } else {
                obj.insert("qty".to_string(), serde_json::Value::from(qty - pay));
            }
            debts_changed = true;
        }
        if debts_changed
            && self
                .store
                .write_entry(
                    &format!("agent/{deceased}/debts"),
                    &serde_json::Value::Array(debts),
                    "engine",
                )
                .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("estate debt update failed ({deceased})"),
            );
        }

        let dead_faction = self.agent_faction(deceased);
        let mut heir = PUBLIC_ESTATE_ACCOUNT.to_string();
        if let Some(ref fac) = dead_faction {
            for candidate in self.agent_registry() {
                if candidate != deceased
                    && self.agent_alive(&candidate)
                    && self.agent_faction(&candidate).as_deref() == Some(fac.as_str())
                {
                    heir = candidate;
                    break;
                }
            }
        }
        for (good, qty) in remaining {
            if qty <= 0 {
                continue;
            }
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            if deps
                .transact("transfer", deceased, &heir, &good, qty, when)
                .is_ok()
            {
                notes.push(format!("转{heir}{good}{qty}"));
            }
        }
        notes.join("，")
    }

    /// 天气暴露剂量更新（零 LLM 物理联动）：室外角色随 `dose_rate * sky_level * hours` 累积，
    /// 室内或无风时按 `dose_decay * hours` 衰减；达到阈值后扣减 `safety` 需求。
    pub(crate) fn apply_weather_exposure(&mut self, sky_level: f64, hours: f64) -> Vec<String> {
        let mut notes = Vec::new();
        let dt = hours.max(0.0);
        if dt == 0.0 || !dt.is_finite() {
            return notes;
        }
        let dose_rate = self.weather.dose_rate.max(0.0);
        let dose_decay = self.weather.dose_decay.max(0.0);
        let level = sky_level.clamp(0.0, 1.0);
        let indoor = crate::mech::weather::indoor_mask(&self.space, 0);
        let (w, _) = self.space.size();
        let wu = usize::try_from(w).unwrap_or(1).max(1);
        let safety_drop = self
            .agents_cfg
            .as_ref()
            .map_or(0.05, |cfg| cfg.upkeep_safety_drop.max(0.0));
        let registry = self.agent_registry();
        for name in registry {
            if !self.agent_alive(&name) {
                continue;
            }
            let is_indoor = self
                .agent_location(&name)
                .and_then(|loc| self.place_cell(&loc))
                .and_then(|cell| {
                    let x = usize::try_from(cell.1).ok()?;
                    let y = usize::try_from(cell.2).ok()?;
                    indoor.get(y.saturating_mul(wu).saturating_add(x)).copied()
                })
                .unwrap_or(false);
            let old = self.agent_exposure_dose(&name);
            let next = if !is_indoor && level > kernel::schema::tuning::STORM_ON {
                (old + dose_rate * level * dt).clamp(0.0, 10.0)
            } else {
                (old - dose_decay * dt).clamp(0.0, 10.0)
            };
            if (next - old).abs() > f64::EPSILON
                && self
                    .store
                    .write_entry(
                        &format!("agent/{name}/exposure_dose"),
                        &serde_json::Value::from(next),
                        "engine",
                    )
                    .is_err()
            {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("exposure_dose write failed ({name})"),
                );
            }
            if next >= EXPOSURE_SAFETY_THRESHOLD && safety_drop > 0.0 {
                self.load_agent_cursor(&name);
                if let Some(safety_need) = kernel::schema::schema_actor::Need::ALL
                    .iter()
                    .copied()
                    .find(|n| n.as_str() == "safety")
                {
                    let delta = std::collections::BTreeMap::from([(safety_need, -safety_drop)]);
                    if self.apply_verdict_drive(&delta).is_ok() {
                        self.last_metrics.exposure_penalties =
                            self.last_metrics.exposure_penalties.saturating_add(1);
                        notes.push(format!("{name}:exposure={next:.2}"));
                    }
                }
            }
        }
        notes
    }

    /// 经济回合结算：驱动 `settle_detailed`，将断粮/欠费/欠息转化为驱力压、声誉罚与带到期日的债务，
    /// 并扫描全部在册存活角色的到期未清债务（逾期扣声誉、降债权人信任并唤醒债权人反应）。
    pub(crate) fn settle_economy(&mut self, when: &When) -> Result<Vec<String>, Error> {
        let report = {
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            deps.settle_detailed(when).map_err(|_| Error::Config)?
        };
        let mut notes = report.notes;
        let safety_drop = self
            .agents_cfg
            .as_ref()
            .map_or(0.05, |cfg| cfg.upkeep_safety_drop.max(0.0));
        // 1. 断粮 → 实际扣减 `safety` / `libido_supply`。
        for name in report.food_short {
            if !self.agent_alive(&name) {
                continue;
            }
            self.load_agent_cursor(&name);
            let mut delta = std::collections::BTreeMap::new();
            for &need in kernel::schema::schema_actor::Need::ALL {
                if need.as_str() == "safety" || need.as_str() == "libido_supply" {
                    delta.insert(need, -safety_drop);
                }
            }
            if !delta.is_empty() && self.apply_verdict_drive(&delta).is_ok() {
                notes.push(format!("{name}:food_pressure"));
            }
        }
        // 2. 交不起维持费 → 记带到期日债务并扣声誉。
        for (name, shortfall) in report.upkeep_short {
            if !self.agent_alive(&name) || shortfall <= 0 {
                continue;
            }
            self.record_or_increase_upkeep_debt(&name, shortfall);
            self.adjust_reputation(&name, -0.02);
            notes.push(format!("{name}:upkeep_debt={shortfall}"));
        }
        // 3. 贷息无力支付 → 记带到期日银行债务。
        for (name, unpaid) in report.loan_interest_short {
            if !self.agent_alive(&name) || unpaid <= 0 {
                continue;
            }
            self.record_or_increase_creditor_debt(&name, "bank", unpaid);
            notes.push(format!("{name}:interest_debt={unpaid}"));
        }
        // 4. 扫描逾期未还债务 → 置 `overdue`、罚声誉、降债权人信任、唤醒债权人 Reaction。
        let overdue_penalty = {
            let configured = self.economy.cfg().overdue_rep_penalty.abs();
            if configured > 0.0 && configured.is_finite() {
                configured.min(1.0)
            } else {
                0.10
            }
        };
        let cur_turn = when.turn;
        let registry = self.agent_registry();
        for debtor in registry {
            if !self.agent_alive(&debtor) {
                continue;
            }
            let mut debts = self.agent_debts(&debtor);
            let mut changed = false;
            let mut overdue_creditors = Vec::new();
            for item in &mut debts {
                let Some(obj) = item.as_object_mut() else {
                    continue;
                };
                let status = obj
                    .get("status")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("open");
                if status != "open" {
                    continue;
                }
                let due_turn = obj
                    .get("due_turn")
                    .and_then(serde_json::Value::as_i64)
                    .or_else(|| {
                        obj.get("turn")
                            .and_then(serde_json::Value::as_i64)
                            .map(|t| t.saturating_add(DEFAULT_DEBT_TERM_TURNS))
                    });
                if due_turn.is_some_and(|due| cur_turn >= due) {
                    obj.insert("status".to_string(), serde_json::Value::from("overdue"));
                    changed = true;
                    if let Some(creditor) = obj
                        .get("creditor")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string)
                    {
                        overdue_creditors.push(creditor);
                    }
                }
            }
            if changed {
                if self
                    .store
                    .write_entry(
                        &format!("agent/{debtor}/debts"),
                        &serde_json::Value::Array(debts),
                        "engine",
                    )
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("overdue debt write failed ({debtor})"),
                    );
                }
                for creditor in overdue_creditors {
                    self.adjust_reputation(&debtor, -overdue_penalty);
                    self.last_metrics.debts_overdue =
                        self.last_metrics.debts_overdue.saturating_add(1);
                    notes.push(format!("{debtor}:debt_overdue:{creditor}"));
                    if creditor != debtor
                        && creditor != "world"
                        && creditor != "bank"
                        && self.agent_alive(&creditor)
                    {
                        let raw_trust =
                            (self.agent_trust(&creditor, &debtor) - 0.15).clamp(-1.0, 1.0);
                        let next_trust =
                            if raw_trust.abs() < kernel::schema::tuning::KERNEL_SCHEMA_VALUE_EPS {
                                0.0
                            } else {
                                raw_trust
                            };
                        if self
                            .store
                            .write_entry(
                                &format!("rel/{creditor}/{debtor}/trust"),
                                &serde_json::Value::from(next_trust),
                                "engine",
                            )
                            .is_err()
                        {
                            self.record_degrade(
                                kernel::schema::port::Kind::StoreCorruptRow,
                                &format!("overdue trust write failed ({creditor} -> {debtor})"),
                            );
                        }
                        self.enqueue_reaction(&creditor, 0);
                    }
                }
            }
        }
        // 5. 按配置对存活角色施加轻量声誉衰减（向 0 收敛，并钳制在 `[reputation_min, reputation_max]`）。
        let decay = self.economy.cfg().reputation_decay.abs();
        if decay.is_finite() && decay > 0.0 {
            let min_rep = self
                .economy
                .cfg()
                .reputation_min
                .min(self.economy.cfg().reputation_max);
            let max_rep = self
                .economy
                .cfg()
                .reputation_max
                .max(self.economy.cfg().reputation_min);
            let (lo, hi) = if min_rep.is_finite() && max_rep.is_finite() && min_rep < max_rep {
                (min_rep, max_rep)
            } else {
                (-1.0, 1.0)
            };
            for name in self.agent_registry() {
                if !self.agent_alive(&name) {
                    continue;
                }
                let cur = self.agent_reputation(&name);
                let decayed = if cur > 0.0 {
                    (cur - decay).max(0.0)
                } else if cur < 0.0 {
                    (cur + decay).min(0.0)
                } else {
                    0.0
                }
                .clamp(lo, hi);
                if (decayed - cur).abs() > f64::EPSILON
                    && self
                        .store
                        .write_entry(
                            &format!("agent/{name}/reputation"),
                            &serde_json::Value::from(decayed),
                            "engine",
                        )
                        .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("reputation decay write failed ({name})"),
                    );
                }
            }
        }
        Ok(notes)
    }

    /// 执行一次由规划器提出并经判定通过的经济交易提案（`economy::Deps::transact`）。
    pub fn apply_trade(
        &mut self,
        mode: &str,
        src: &str,
        dst: &str,
        good: &str,
        qty: i64,
    ) -> Result<(), Error> {
        if !self.trade_endpoint_alive(src) || !self.trade_endpoint_alive(dst) {
            return Err(Error::Config);
        }
        if mode != "steal"
            && !src.starts_with("bank:")
            && !dst.starts_with("bank:")
            && src != dst
            && self.agent_location(src) != self.agent_location(dst)
        {
            return Err(Error::Config);
        }
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let commodity = matches!(
            good,
            crate::mech::economy::MONEY
                | crate::mech::economy::FOOD
                | crate::mech::economy::MATERIAL
        );
        if commodity {
            let mut deps = EconomyDeps {
                sink: &mut self.sink,
                store: &mut self.store,
                economy: &mut self.economy,
                space: Some(&self.space),
                worldview: self.worldview.as_ref(),
            };
            deps.transact(mode, src, dst, good, qty, &when)
                .map_err(|_| Error::Config)?;
        } else if mode == "steal" {
            self.transfer_named_item(dst, src, good)?;
        } else if matches!(mode, "transfer" | "gift" | "trade") {
            self.transfer_named_item(src, dst, good)?;
        } else {
            return Err(Error::Config);
        }
        self.last_metrics.traded = true;
        Ok(())
    }

    /// 交易端点存活：`bank:` / 空名不按角色死亡拦截；在册角色须仍存活。
    fn trade_endpoint_alive(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || name.starts_with("bank:") {
            return true;
        }
        self.agent_alive(name)
    }

    /// 把本回合未付维持费并入既有未清的 `world` 维持债；没有则新记一笔。
    fn record_or_increase_upkeep_debt(&mut self, debtor: &str, qty: i64) {
        self.record_or_increase_creditor_debt(debtor, "world", qty);
    }

    /// 把未付金额并入同一债权人的未清钱债；没有则新记一笔。
    fn record_or_increase_creditor_debt(&mut self, debtor: &str, creditor_name: &str, qty: i64) {
        if qty <= 0 {
            return;
        }
        let mut debts = self.agent_debts(debtor);
        let mut found = false;
        for item in &mut debts {
            let Some(obj) = item.as_object_mut() else {
                continue;
            };
            let creditor = obj
                .get("creditor")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let good = obj
                .get("good")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let status = obj
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("open");
            if creditor == creditor_name
                && good == crate::mech::economy::MONEY
                && (status == "open" || status == "overdue")
            {
                let old = obj
                    .get("qty")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0);
                obj.insert(
                    "qty".to_string(),
                    serde_json::Value::from(old.saturating_add(qty)),
                );
                found = true;
                break;
            }
        }
        if !found {
            self.record_debt(debtor, creditor_name, crate::mech::economy::MONEY, qty);
            return;
        }
        if self
            .store
            .write_entry(
                &format!("agent/{debtor}/debts"),
                &serde_json::Value::Array(debts),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("upkeep debt update failed ({debtor})"),
            );
        } else {
            self.last_metrics.debts_added = self.last_metrics.debts_added.saturating_add(1);
        }
    }

    /// 经济守恒对账：账行方程 + 回放余额对内存账 + 状态镜像；缺 `events.jsonl` 且账面非空则失败。
    /// 全新装配、尚无交割且账面为零时，缺流件仍视为守恒。
    pub fn check_conservation(&self) -> Result<(), Error> {
        let events_path = self.run_dir.join("events.jsonl");
        let state_nonzero = state_economy_nonzero(&self.run_dir);
        if !events_path.exists() {
            if self.economy.has_nonzero_books() || state_nonzero {
                return Err(Error::Config);
            }
            return Ok(());
        }
        let hi_round = u64::try_from(self.clock.turn().max(0)).unwrap_or(0);
        crate::mech::audit::Audit::new(&self.run_dir)
            .check_conservation_inclusive(0, hi_round)
            .map_err(|_| Error::Config)?;
        self.check_books_match_ledger_and_state()
    }

    /// 回放账行重建余额，并与内存账、`state.json` 镜像对账。
    fn check_books_match_ledger_and_state(&self) -> Result<(), Error> {
        let log = kernel::store::eventlog::Log::open_readonly(&self.run_dir)
            .map_err(|_| Error::Config)?;
        let mut ledger_events = Vec::new();
        for row in log.iter() {
            let event = row.map_err(|_| Error::Config)?;
            if event.kind == kernel::schema::consts::Axis::Ledger.as_str() {
                ledger_events.push(event);
            }
        }
        let mut replayed = Economy::new(self.economy.cfg().clone());
        let (_applied, skipped) = replayed.replay_from_ledger_events(&ledger_events);
        if skipped > 0 || !self.economy.books_eq(&replayed) {
            return Err(Error::Config);
        }
        if !state_matches_economy(&self.run_dir, &self.economy) {
            return Err(Error::Config);
        }
        Ok(())
    }

    /// 将主干运行期可恢复拒绝/异常显式记入本世界降级账本（避免仅 `eprintln!` 留盲区）。
    ///
    /// 口径：L1 `Model` 闭集当前仅含 LLM 调用位点、无通用世界运维变体，故与
    /// `mech::agents::ctx`、`mech::economy::ctx` 对齐统一取世界域占位 `Model::WorldlayersPatch`
    /// （不再误标为 `Model::JudgeAgency`）。
    pub fn record_degrade(&mut self, kind: kernel::schema::port::Kind, note: &str) {
        let ctx = kernel::schema::port::Ctx {
            kind: kernel::schema::consts::Model::WorldlayersPatch,
            domain: kernel::schema::consts::Domain::Storygen,
            run_dir: Some(&self.run_dir),
        };
        kernel::schema::port::Sink::degrade(&mut self.sink, kind, ctx, note);
    }
}

/// `state.json` 里是否有非零经济镜像。
fn state_economy_nonzero(run_dir: &std::path::Path) -> bool {
    let Some(entries) = read_state_entries(run_dir) else {
        return false;
    };
    entries.iter().any(|(key, value)| {
        key.starts_with("economy/") && value.as_i64().is_some_and(|qty| qty != 0)
    })
}

/// 状态镜像与内存账在「缺键读 0」口径下是否一致。
fn state_matches_economy(run_dir: &std::path::Path, economy: &Economy) -> bool {
    let Some(entries) = read_state_entries(run_dir) else {
        return !economy.has_nonzero_books();
    };
    let mut names: std::collections::BTreeSet<String> =
        economy.account_names().into_iter().collect();
    for key in entries.keys() {
        if let Some(rest) = key.strip_prefix("economy/")
            && let Some((name, _)) = rest.split_once('/')
        {
            names.insert(name.to_string());
        }
    }
    for name in names {
        let money_key = format!("economy/{name}/money");
        let state_money = entries
            .get(&money_key)
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        if state_money != economy.cash_of(&name) {
            return false;
        }
        let deposit_key = format!("economy/{name}/bank/deposit");
        let state_deposit = entries
            .get(&deposit_key)
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        if state_deposit != economy.deposit_of(&name) {
            return false;
        }
        let loan_key = format!("economy/{name}/bank/loan");
        let state_loan = entries
            .get(&loan_key)
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        if state_loan != economy.loan_of(&name) {
            return false;
        }
        let hold_prefix = format!("economy/{name}/holding/");
        let mut goods: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for key in entries.keys() {
            if let Some(good) = key.strip_prefix(&hold_prefix) {
                goods.insert(good.to_string());
            }
        }
        for good in [
            crate::mech::economy::FOOD,
            crate::mech::economy::MATERIAL,
            crate::mech::economy::MONEY,
        ] {
            goods.insert(good.to_string());
        }
        for good in goods {
            let state_hold = entries
                .get(&format!("{hold_prefix}{good}"))
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            if state_hold != economy.holding_of(&name, &good) {
                return false;
            }
        }
    }
    true
}

/// 读 `state.json` 的条目值表；缺件或坏档返回 `None`。
fn read_state_entries(
    run_dir: &std::path::Path,
) -> Option<std::collections::BTreeMap<String, serde_json::Value>> {
    let text = std::fs::read_to_string(run_dir.join("state.json")).ok()?;
    let snapshot: kernel::schema::model::Snapshot = serde_json::from_str(&text).ok()?;
    Some(
        snapshot
            .entries
            .into_iter()
            .map(|(key, entry)| (key, entry.value))
            .collect(),
    )
}
