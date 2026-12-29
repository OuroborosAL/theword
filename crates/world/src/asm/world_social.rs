//! `world` 子模块：角色画像/BDI、声誉与有向信任、派系外交/转派、
//! ToM 主观信念与多跳谣言传播。

use super::*;

/// 信念表上限（每角色最多保留 32 条）。
const MAX_BELIEFS_PER_AGENT: usize = 32;

/// 谣言元数据上限（每角色最多保留 32 条）。
const MAX_RUMOR_META_PER_AGENT: usize = 32;

/// 谣言单跳置信度衰减因子。
const RUMOR_CONF_DECAY: f64 = 0.7;

/// 状态仓拒收 `0 < |x| < 1e-4`。信任加减后的近零残差必须归零，否则落盘失败。
fn snap_store_float(value: f64) -> f64 {
    if value.abs() < kernel::schema::tuning::KERNEL_SCHEMA_VALUE_EPS {
        0.0
    } else {
        value
    }
}

impl World {
    /// 写入角色演化后的画像 JSON（并同步 `consistency_rules` 字符串列表若存在）。
    pub fn set_agent_persona(
        &mut self,
        name: &str,
        persona: &serde_json::Value,
    ) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("agent/{name}/persona"), persona, name)
            .map_err(|_| Error::Config)?;
        if let Some(rules) = persona
            .get("consistency_rules")
            .and_then(serde_json::Value::as_array)
        {
            let encoded: Vec<serde_json::Value> = rules
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(serde_json::Value::from)
                .collect();
            self.store
                .write_entry(
                    &format!("agent/{name}/consistency_rules"),
                    &serde_json::Value::Array(encoded),
                    name,
                )
                .map_err(|_| Error::Config)?;
        }
        Ok(())
    }

    /// 读取角色当前画像 JSON（未写入时 `None`）。
    pub fn agent_persona(&mut self, name: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/persona"))
            .map(|entry| entry.value.clone())
    }

    /// 持久化跨回合 `BdiSnapshot` JSON（`agent/<actor>/bdi`）。
    pub fn set_agent_bdi_json(
        &mut self,
        actor: &str,
        bdi: &serde_json::Value,
    ) -> Result<(), Error> {
        if actor.trim().is_empty() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("agent/{actor}/bdi"), bdi, actor)
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取角色持久化的 `BdiSnapshot` JSON（缺键返回 `None`）。
    pub fn agent_bdi_json(&mut self, actor: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{actor}/bdi"))
            .map(|entry| entry.value.clone())
    }

    // —— 派系动态组织 & 外交立场 ——

    /// 写入派系元信息（`faction/<name>`，如 `{leader, goals, treasury, motto}`）。
    pub fn set_faction_meta(&mut self, name: &str, meta: &serde_json::Value) -> Result<(), Error> {
        let name = name.trim();
        if name.is_empty() || !meta.is_object() {
            return Err(Error::Config);
        }
        self.store
            .write_entry(&format!("faction/{name}"), meta, "engine")
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取派系元信息（`faction/<name>`）。
    pub fn faction_info(&mut self, name: &str) -> Option<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("faction/{name}"))
            .map(|entry| entry.value.clone())
    }

    /// 设置两派系之间的有向外交立场（钳制至 `[-1.0, 1.0]`，存 `faction_stance/<a>/<b>`）。
    pub fn set_faction_stance(&mut self, a: &str, b: &str, stance: f64) -> Result<(), Error> {
        let a = a.trim();
        let b = b.trim();
        if a.is_empty() || b.is_empty() || a == b || !stance.is_finite() {
            return Err(Error::Config);
        }
        let clamped = stance.clamp(-1.0, 1.0);
        self.store
            .write_entry(
                &format!("faction_stance/{a}/{b}"),
                &serde_json::Value::from(clamped),
                "engine",
            )
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 按当前在册阵营补齐缺省外交立场：异阵营 `-0.25`。已有非零立场不覆盖。
    /// 同阵营加成仍走社交更新里的二元相等回退，因为 `set_faction_stance` 拒绝同名对。
    pub fn seed_faction_stances(&mut self) {
        let mut factions = Vec::new();
        for name in self.agent_registry() {
            if let Some(faction) = self.agent_faction(&name)
                && !factions.iter().any(|seen| seen == &faction)
            {
                factions.push(faction);
            }
        }
        for (i, a) in factions.iter().enumerate() {
            for b in factions.iter().skip(i + 1) {
                if self.faction_stance(a, b) == 0.0 {
                    let _ = self.set_faction_stance(a, b, -0.25);
                }
                if self.faction_stance(b, a) == 0.0 {
                    let _ = self.set_faction_stance(b, a, -0.25);
                }
            }
        }
    }

    /// 查询两派系之间的有向外交立场（缺键或非有限数返回 `0.0`）。
    pub fn faction_stance(&mut self, a: &str, b: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("faction_stance/{a}/{b}"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
    }

    /// 角色变更阵营（写状态并落一条正式事件留痕，不静默转派）。
    pub fn change_agent_faction(&mut self, agent: &str, new_faction: &str) -> Result<i64, Error> {
        let agent = agent.trim();
        let new_faction = new_faction.trim();
        if agent.is_empty() || new_faction.is_empty() {
            return Err(Error::Config);
        }
        let old_faction = self.agent_faction(agent);
        self.store
            .write_entry(
                &format!("agent/{agent}/faction"),
                &serde_json::Value::from(new_faction),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        let text = match old_faction.as_deref() {
            Some(old) if old != new_faction => {
                format!("{agent} 脱离「{old}」转投「{new_faction}」")
            }
            Some(_) => format!("{agent} 确认隶属「{new_faction}」"),
            None => format!("{agent} 加入「{new_faction}」"),
        };
        self.inject_director_event(agent, &text, &[])
    }

    // —— ToM 主观信念与秘密层 ——

    /// 记录一条主观信念（`agent/<holder>/beliefs`，上限 32 条；`secret=true` 禁止经谣言传播）。
    pub fn record_belief(
        &mut self,
        holder: &str,
        subject: &str,
        claim: &str,
        confidence: f64,
        source: &str,
        secret: bool,
    ) -> Result<(), Error> {
        let holder = holder.trim();
        let claim = claim.trim();
        if holder.is_empty() || claim.is_empty() || !confidence.is_finite() {
            return Err(Error::Config);
        }
        let conf = confidence.clamp(0.0, 1.0);
        let turn = self.clock.turn();
        let mut beliefs = self.beliefs_of(holder);
        // 同主体+同主张覆写刷新，避免重复挤占容量。
        if let Some(existing) = beliefs.iter_mut().find(|item| {
            item.get("subject").and_then(serde_json::Value::as_str) == Some(subject)
                && item.get("claim").and_then(serde_json::Value::as_str) == Some(claim)
        }) {
            *existing = serde_json::json!({
                "subject": subject,
                "claim": claim,
                "confidence": conf,
                "source": source,
                "secret": secret,
                "turn": turn,
            });
        } else {
            beliefs.push(serde_json::json!({
                "subject": subject,
                "claim": claim,
                "confidence": conf,
                "source": source,
                "secret": secret,
                "turn": turn,
            }));
        }
        if beliefs.len() > MAX_BELIEFS_PER_AGENT {
            beliefs.sort_by(|a, b| {
                let ca = a
                    .get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                let cb = b
                    .get("confidence")
                    .and_then(serde_json::Value::as_f64)
                    .unwrap_or(0.0);
                cb.total_cmp(&ca).then_with(|| {
                    let ta = a
                        .get("turn")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    let tb = b
                        .get("turn")
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(0);
                    tb.cmp(&ta)
                })
            });
            beliefs.truncate(MAX_BELIEFS_PER_AGENT);
        }
        self.store
            .write_entry(
                &format!("agent/{holder}/beliefs"),
                &serde_json::Value::Array(beliefs),
                "engine",
            )
            .map(|_| ())
            .map_err(|_| Error::Config)
    }

    /// 读取角色当前主观信念列表（`agent/<holder>/beliefs`）。
    pub fn beliefs_of(&mut self, holder: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{holder}/beliefs"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 读取角色当前收到的结构化谣言元数据（`agent/<name>/rumor_meta`）。
    pub fn rumor_meta_of(&mut self, name: &str) -> Vec<serde_json::Value> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/rumor_meta"))
            .and_then(|entry| entry.value.as_array().cloned())
            .unwrap_or_default()
    }

    /// 角色声誉（状态仓 `agent/<名>/reputation`）：缺键或非有限数按 `0.0` 处理。
    pub fn agent_reputation(&mut self, name: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/reputation"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    /// 角色间信任度（状态仓 `rel/<from>/<to>/trust`）：缺键或非有限数按 `0.0` 处理。
    pub fn agent_trust(&mut self, from: &str, to: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("rel/{from}/{to}/trust"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
    }

    /// 写入角色创伤应激（`agent/<名>/trauma`，钳制到 `[0, 1]`）。
    pub fn set_agent_trauma(&mut self, name: &str, trauma: f64) {
        if !trauma.is_finite() {
            return;
        }
        let clamped = trauma.clamp(0.0, 1.0);
        if self
            .store
            .write_entry(
                &format!("agent/{name}/trauma"),
                &serde_json::Value::from(clamped),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("trauma write failed ({name})"),
            );
        }
    }

    /// 角色创伤应激；缺键或非有限数按 `0.0`。
    #[must_use]
    pub fn agent_trauma(&mut self, name: &str) -> f64 {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/trauma"))
            .and_then(|entry| entry.value.as_f64())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0)
            .clamp(0.0, 1.0)
    }

    /// 角色阵营（状态仓 `agent/<名>/faction`；缺键或空串即 `None`）。
    pub fn agent_faction(&mut self, name: &str) -> Option<String> {
        self.store
            .state_mut()
            .read(&format!("agent/{name}/faction"))
            .and_then(|entry| entry.value.as_str().map(str::to_string))
            .filter(|f| !f.trim().is_empty())
    }

    /// 设置角色阵营（写穿状态仓 `agent/<名>/faction`）。
    pub fn set_agent_faction(&mut self, name: &str, faction: &str) {
        let trimmed = faction.trim();
        if trimmed.is_empty() {
            return;
        }
        if self
            .store
            .write_entry(
                &format!("agent/{name}/faction"),
                &serde_json::Value::from(trimmed),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("faction write failed ({name})"),
            );
        }
    }

    /// 谣言 / 耳闻多跳信息传播：发言者把亲眼目击过的最近 `seen_eids` 或已耳闻 `heard_eids`（最多 `limit` 条）
    /// 转述给同场听众（写入 `heard_eids` ≤64、`whispers` ≤32 与结构化 `rumor_meta` ≤32）。
    /// 听众实际收下新耳闻后，同步写入一条非秘密主观信念（来源 `"耳闻"`，置信度为该跳 `conf`）。
    /// 每跳置信度乘以 `0.7`；匹配发言者 `secret=true` 主观信念的内容将被拦截不外传。
    pub fn propagate_rumor(&mut self, speaker: &str, listeners: &[String], limit: usize) -> usize {
        if limit == 0 || listeners.is_empty() {
            return 0;
        }
        let secret_claims: Vec<String> = self
            .beliefs_of(speaker)
            .into_iter()
            .filter(|b| b.get("secret").and_then(serde_json::Value::as_bool) == Some(true))
            .filter_map(|b| {
                b.get("claim")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
            .filter(|c| !c.is_empty())
            .collect();
        let speaker_seen = self.read_eid_list(&format!("agent/{speaker}/seen_eids"));
        let speaker_heard = self.read_eid_list(&format!("agent/{speaker}/heard_eids"));
        let speaker_seen_set: std::collections::BTreeSet<i64> =
            speaker_seen.iter().copied().collect();
        let speaker_meta_by_eid: std::collections::BTreeMap<i64, (u32, f64)> = self
            .rumor_meta_of(speaker)
            .into_iter()
            .filter_map(|m| {
                let eid = m.get("eid").and_then(serde_json::Value::as_i64)?;
                let hops = m
                    .get("hops")
                    .and_then(serde_json::Value::as_u64)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let conf = m
                    .get("conf")
                    .and_then(serde_json::Value::as_f64)
                    .filter(|v| v.is_finite())
                    .unwrap_or(RUMOR_CONF_DECAY);
                Some((eid, (hops, conf)))
            })
            .collect();
        let mut share_ids: Vec<i64> = speaker_seen.into_iter().rev().take(limit).collect();
        if share_ids.len() < limit {
            for eid in speaker_heard.into_iter().rev() {
                if !share_ids.contains(&eid) {
                    share_ids.push(eid);
                }
                if share_ids.len() >= limit {
                    break;
                }
            }
        }
        if share_ids.is_empty() {
            return 0;
        }
        let wanted: std::collections::BTreeSet<i64> = share_ids.iter().copied().collect();
        let mut text_by_eid: std::collections::BTreeMap<i64, String> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            if secret_claims.iter().any(|secret| ev.text.contains(secret)) {
                continue;
            }
            text_by_eid.insert(ev.eid, ev.text);
        }
        let mut propagated = 0usize;
        for listener in listeners {
            if listener == speaker || !self.agent_alive(listener) {
                continue;
            }
            let heard_key = format!("agent/{listener}/heard_eids");
            let mut heard = self.read_eid_list(&heard_key);
            let seen = self.read_eid_list(&format!("agent/{listener}/seen_eids"));
            let whispers_key = format!("agent/{listener}/whispers");
            let mut whispers = self.read_string_list(&whispers_key);
            let meta_key = format!("agent/{listener}/rumor_meta");
            let mut rumor_meta = self.rumor_meta_of(listener);
            let mut changed = false;
            for eid in &share_ids {
                if seen.contains(eid) || heard.contains(eid) {
                    continue;
                }
                let Some(ev_text) = text_by_eid.get(eid) else {
                    continue;
                };
                let (hops, conf) = if speaker_seen_set.contains(eid) {
                    (1_u32, RUMOR_CONF_DECAY)
                } else if let Some(&(prev_hops, prev_conf)) = speaker_meta_by_eid.get(eid) {
                    (
                        prev_hops.saturating_add(1),
                        (prev_conf * RUMOR_CONF_DECAY).clamp(0.05, 1.0),
                    )
                } else {
                    (
                        2_u32,
                        (RUMOR_CONF_DECAY * RUMOR_CONF_DECAY).clamp(0.05, 1.0),
                    )
                };
                heard.push(*eid);
                if heard.len() > 64 {
                    let drop_n = heard.len().saturating_sub(64);
                    heard.drain(0..drop_n);
                }
                let whisper_text = if hops > 1 {
                    format!("{speaker} 转述（{hops}跳）: {ev_text}")
                } else {
                    format!("{speaker} 转述：{ev_text}")
                };
                whispers.push(whisper_text);
                if whispers.len() > 32 {
                    let drop_n = whispers.len().saturating_sub(32);
                    whispers.drain(0..drop_n);
                }
                rumor_meta.push(serde_json::json!({
                    "eid": eid,
                    "text": ev_text,
                    "hops": hops,
                    "conf": conf,
                    "from": speaker,
                }));
                if rumor_meta.len() > MAX_RUMOR_META_PER_AGENT {
                    let drop_n = rumor_meta.len().saturating_sub(MAX_RUMOR_META_PER_AGENT);
                    rumor_meta.drain(0..drop_n);
                }
                if self
                    .record_belief(
                        listener,
                        speaker,
                        ev_text,
                        conf.clamp(0.0, 1.0),
                        "耳闻",
                        false,
                    )
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("heard belief write failed ({listener})"),
                    );
                }
                changed = true;
                propagated = propagated.saturating_add(1);
            }
            if changed {
                let encoded_ids: Vec<serde_json::Value> =
                    heard.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(&heard_key, &serde_json::Value::Array(encoded_ids), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("heard_eids write failed ({listener})"),
                    );
                }
                let encoded_w: Vec<serde_json::Value> =
                    whispers.into_iter().map(serde_json::Value::from).collect();
                if self
                    .store
                    .write_entry(
                        &whispers_key,
                        &serde_json::Value::Array(encoded_w),
                        "engine",
                    )
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("whispers write failed ({listener})"),
                    );
                }
                if self
                    .store
                    .write_entry(&meta_key, &serde_json::Value::Array(rumor_meta), "engine")
                    .is_err()
                {
                    self.record_degrade(
                        kernel::schema::port::Kind::StoreCorruptRow,
                        &format!("rumor_meta write failed ({listener})"),
                    );
                }
            }
        }
        propagated
    }

    /// 根据本回合判定结果更新行动者声誉及在场/目击者**对行动者的信任度**
    /// （`rel/{other}/{actor}/trust`，含派系立场/同异阵营修正，钳制至 `[-1.0, 1.0]`）。
    pub(crate) fn update_reputation_and_social(
        &mut self,
        actor: &str,
        targets: &[String],
        verdict_ok: bool,
        superego_violation: bool,
    ) {
        let rep_delta = if superego_violation {
            -0.15
        } else if verdict_ok {
            0.05
        } else {
            -0.05
        };
        let next_rep = (self.agent_reputation(actor) + rep_delta).clamp(-1.0, 1.0);
        if self
            .store
            .write_entry(
                &format!("agent/{actor}/reputation"),
                &serde_json::Value::from(next_rep),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("reputation write failed ({actor})"),
            );
        }
        let base_trust_delta = if superego_violation {
            -0.20
        } else if verdict_ok {
            0.05
        } else {
            0.0
        };
        let actor_faction = self.agent_faction(actor);
        for other in targets {
            if other == actor {
                continue;
            }
            let other_faction = self.agent_faction(other);
            let faction_bonus = match (actor_faction.as_deref(), other_faction.as_deref()) {
                (Some(a), Some(b)) => {
                    let stance = self.faction_stance(a, b);
                    if stance != 0.0 {
                        stance * 0.03
                    } else if a == b {
                        0.03
                    } else {
                        -0.02
                    }
                }
                _ => 0.0,
            };
            let mut delta = base_trust_delta + faction_bonus;
            // 败判 / 判定缺席不得因同阵营加成抬升信任；`snap_store_float` 仍用于近零落盘。
            if !verdict_ok && delta > 0.0 {
                delta = 0.0;
            }
            if delta == 0.0 {
                continue;
            }
            let next_trust =
                snap_store_float((self.agent_trust(other, actor) + delta).clamp(-1.0, 1.0));
            if self
                .store
                .write_entry(
                    &format!("rel/{other}/{actor}/trust"),
                    &serde_json::Value::from(next_trust),
                    "engine",
                )
                .is_err()
            {
                self.record_degrade(
                    kernel::schema::port::Kind::StoreCorruptRow,
                    &format!("trust edge write failed ({other} -> {actor})"),
                );
            }
        }
    }

    /// 增量调整声誉并钳制在配置区间（回退 `[-1.0, 1.0]`）。
    pub(super) fn adjust_reputation(&mut self, actor: &str, delta: f64) {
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
            (min_rep.max(-1.0), max_rep.min(1.0))
        } else {
            (-1.0, 1.0)
        };
        let next = (self.agent_reputation(actor) + delta).clamp(lo, hi);
        if self
            .store
            .write_entry(
                &format!("agent/{actor}/reputation"),
                &serde_json::Value::from(next),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("reputation adjust failed ({actor})"),
            );
        }
    }
}
