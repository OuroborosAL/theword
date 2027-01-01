//! `world` 子模块：定时事件与反应队列防饿死调度、导演事件注入、
//! 目击记录、私有记忆召回与结构化 `MemoryRecord` 导出。

use super::world_economy::PUBLIC_ESTATE_ACCOUNT;
use super::*;

/// 反应队列连续抢占上限（避免双角色乒乓饿死定时队列与主轮转环）。
const MAX_CONSECUTIVE_REACTIONS: u32 = 3;

/// 亲历优先选取召回 eid；`limit > 1` 且亲历已占满名额时，为未亲历的耳闻保留 1 席。
fn select_recall_sources(
    seen_ids: Vec<i64>,
    heard_ids: Vec<i64>,
    limit: usize,
) -> Vec<(i64, bool)> {
    if limit == 0 {
        return Vec::new();
    }
    let seen_set: std::collections::BTreeSet<i64> = seen_ids.iter().copied().collect();
    let mut heard_unique: Vec<i64> = Vec::new();
    let mut heard_picked: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for eid in heard_ids.into_iter().rev() {
        if !seen_set.contains(&eid) && heard_picked.insert(eid) {
            heard_unique.push(eid);
        }
    }
    let mut seen_unique: Vec<i64> = Vec::new();
    let mut seen_picked: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for eid in seen_ids.into_iter().rev() {
        if seen_picked.insert(eid) {
            seen_unique.push(eid);
        }
    }
    let seen_take = if limit > 1 && !heard_unique.is_empty() && seen_unique.len() >= limit {
        limit.saturating_sub(1)
    } else {
        limit
    };
    seen_unique.truncate(seen_take);
    let mut selected: Vec<(i64, bool)> = seen_unique.into_iter().map(|eid| (eid, false)).collect();
    for eid in heard_unique {
        if selected.len() >= limit {
            break;
        }
        selected.push((eid, true));
    }
    selected
}

/// 角色私有记忆结构化记录（供 `app` 经 `mind::sim::memory::rank_memories` 排序压实）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemoryRecord {
    /// 事件号。
    pub eid: i64,
    /// 事件文本摘要。
    pub text: String,
    /// 事件发生回合号。
    pub turn: i64,
    /// 是否重大事件。
    pub is_major: bool,
    /// 来源标签（`"seen"` 或 `"heard"`）。
    pub source: String,
    /// 事件参与角色列表。
    pub actors: Vec<String>,
    /// 事件发生地点（未落位时 `None`）。
    pub location: Option<String>,
}

impl World {
    /// 通过正式 `eventlog` + `atomlog` 写口注入一条导演级/世界级事件，并同步目击记忆与反应队列。
    pub fn inject_director_event(
        &mut self,
        actor: &str,
        text: &str,
        others: &[String],
    ) -> Result<i64, Error> {
        let text = text.trim();
        if text.is_empty() {
            return Err(Error::Config);
        }
        let actor_clean = actor.trim();
        let mut who: Vec<String> = Vec::new();
        if !actor_clean.is_empty() {
            who.push(actor_clean.to_string());
        }
        for other in others {
            let trimmed = other.trim();
            if !trimmed.is_empty() && !who.iter().any(|w| w == trimmed) {
                who.push(trimmed.to_string());
            }
        }
        if who.is_empty() {
            who.push(PUBLIC_ESTATE_ACCOUNT.to_string());
        }
        let when = When {
            turn: self.clock.turn(),
            hour: self.clock.hour(),
            tick: 0,
            day: Some(self.clock.day()),
        };
        let where_ = if actor_clean.is_empty() {
            String::new()
        } else {
            self.agent_location(actor_clean).unwrap_or_default()
        };
        let event = kernel::schema::model::Event {
            eid: 0,
            kind: kernel::schema::consts::Axis::Act.as_str().to_string(),
            who: who.clone(),
            when: when.clone(),
            r#where: where_.clone(),
            text: text.to_string(),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(true),
            death: Some(false),
        };
        let eid = self
            .store
            .events_mut()
            .append(&event)
            .map_err(|_| Error::Config)?;
        let atom = kernel::schema::model::Atom {
            aid: 0,
            kind: kernel::schema::consts::Type::Event.as_str().to_string(),
            who: if actor_clean.is_empty() {
                PUBLIC_ESTATE_ACCOUNT.to_string()
            } else {
                actor_clean.to_string()
            },
            when,
            r#where: where_.clone(),
            content: text.to_string(),
            prev: None,
            evidence: Vec::new(),
            tags: vec!["director".to_string()],
        };
        let aid = self.store.append_atom(&atom).map_err(|_| Error::Config)?;
        let aid_i64 = i64::try_from(aid).map_err(|_| Error::Config)?;
        self.store
            .write_entry(
                &format!("event/{eid}/aid"),
                &serde_json::Value::from(aid_i64),
                "engine",
            )
            .map_err(|_| Error::Config)?;
        self.last_metrics.major_event = true;
        for name in &who {
            if name == PUBLIC_ESTATE_ACCOUNT {
                continue;
            }
            self.append_seen_eid(name, eid);
            if name != actor_clean && self.agent_alive(name) {
                self.enqueue_reaction(name, eid);
            }
        }
        // 导演事件同样按落点记录在场目击者，避免只写点名 `who` 而漏掉同场旁观者。
        let witnesses = self.record_witnesses(eid, actor_clean, &where_, self.ambient_light());
        for witness in &witnesses {
            if witness != actor_clean {
                self.enqueue_reaction(witness, eid);
            }
        }
        Ok(eid)
    }

    /// 将 `eid` 追加进 `agent/<名>/seen_eids`（去重，最多保留最近 64 条）。
    fn append_seen_eid(&mut self, name: &str, eid: i64) {
        if name.is_empty() {
            return;
        }
        let seen_key = format!("agent/{name}/seen_eids");
        let mut seen = self.read_eid_list(&seen_key);
        if seen.contains(&eid) {
            return;
        }
        seen.push(eid);
        if seen.len() > 64 {
            let drop_n = seen.len().saturating_sub(64);
            seen.drain(0..drop_n);
        }
        let encoded: Vec<serde_json::Value> =
            seen.into_iter().map(serde_json::Value::from).collect();
        if self
            .store
            .write_entry(&seen_key, &serde_json::Value::Array(encoded), "engine")
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("seen_eids write failed ({name})"),
            );
        }
    }

    pub(super) fn read_eid_list(&mut self, key: &str) -> Vec<i64> {
        self.store
            .state_mut()
            .read(key)
            .and_then(|entry| entry.value.as_array().cloned())
            .map(|items| items.iter().filter_map(serde_json::Value::as_i64).collect())
            .unwrap_or_default()
    }

    pub(super) fn read_string_list(&mut self, key: &str) -> Vec<String> {
        self.store
            .state_mut()
            .read(key)
            .and_then(|entry| entry.value.as_array().cloned())
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// 调度一条未来定时事件（按当前世界日序 `self.clock.day()` 走 `Queue::schedule_at`）。
    pub fn schedule_event(&mut self, evt_time: f64, eid: i64) -> Result<(), Error> {
        self.schedule_event_at(self.clock.day(), evt_time, eid)
    }

    /// 按绝对世界时刻 `(day, hour)` 调度未来定时事件（跨午夜安全，随检查点持久化）。
    pub fn schedule_event_at(&mut self, day: u32, hour: f64, eid: i64) -> Result<(), Error> {
        self.event_queue
            .schedule_at(day, hour, eid)
            .map_err(|_| Error::Config)?;
        if !self.scheduled_events.iter().any(|&(_, id)| id == eid) {
            self.scheduled_events.push((hour, eid));
        }
        Ok(())
    }

    /// 将一名存活目击者压入 `Reaction` 反应队列（持久化至 `schedule/reactions` 并去重）。
    pub fn enqueue_reaction(&mut self, actor: &str, cause_eid: i64) {
        if !self.agent_alive(actor) {
            return;
        }
        let mut items = self.read_reactions();
        if items.iter().any(|(a, c)| a == actor && *c == cause_eid) {
            return;
        }
        items.push((actor.to_string(), cause_eid));
        self.write_reactions(&items);
    }

    /// 按调度优先级返回下一回合 `(actor, class, cause_eid)`：
    /// ① `Reaction` 反应队列（连续抢占受 `MAX_CONSECUTIVE_REACTIONS` 限制，防乒乓饿死）
    /// → ② 定时 `event_queue`（保留其余到期项）→ ③ `RingOrder` 存活轮转。
    ///
    /// 出队前拍下调度面快照：本轮若中止，反应 / 定时事件 / 环序游标一并滚回。
    pub fn next_scheduled_turn(&mut self) -> Option<(String, Class, Option<i64>)> {
        if self.schedule_guard.is_none() {
            self.schedule_guard = Some(super::ScheduleGuard {
                ring: self.ring.clone(),
                event_queue: self.event_queue.clone(),
                scheduled_events: self.scheduled_events.clone(),
                consecutive_reactions: self.consecutive_reactions,
                reactions: self.read_reactions(),
            });
        }
        if self.consecutive_reactions < MAX_CONSECUTIVE_REACTIONS {
            let mut reactions = self.read_reactions();
            let mut dirty = false;
            let mut picked: Option<(String, i64)> = None;
            while !reactions.is_empty() {
                let (actor, cause_eid) = reactions.remove(0);
                dirty = true;
                if self.agent_alive(&actor) {
                    picked = Some((actor, cause_eid));
                    break;
                }
            }
            if dirty {
                self.write_reactions(&reactions);
            }
            if let Some((actor, cause_eid)) = picked {
                self.consecutive_reactions = self.consecutive_reactions.saturating_add(1);
                return Some((actor, Class::Reaction, Some(cause_eid)));
            }
        }
        // 已达到连续反应上限或无可用反应：让出调度片给定时事件/常规轮转，重置连发计数。
        self.consecutive_reactions = 0;
        if let Some(hour) = self.clock.hour() {
            let day = self.clock.day();
            let before_items = self.event_queue.snapshot();
            let due = self.event_queue.pop_due_at(day, hour);
            if let Some(&eid) = due.first() {
                if let Some(actor) = self.ring.next().ok().map(str::to_string)
                    && self.agent_alive(&actor)
                {
                    // 将其余到期事件按原 `(day, hour)` 压回队列，避免静默丢失。
                    for &rest in due.iter().skip(1) {
                        if let Some(item) = before_items.iter().find(|it| it.eid == rest) {
                            let _ = self.event_queue.schedule_at(item.day, item.hour, rest);
                        } else {
                            let _ = self.event_queue.schedule_at(day, hour, rest);
                        }
                    }
                    self.scheduled_events = self
                        .event_queue
                        .snapshot()
                        .into_iter()
                        .map(|it| (it.hour, it.eid))
                        .collect();
                    return Some((actor, Class::Director, Some(eid)));
                }
                // 无可用存活行动者：全部到期事件按原 `(day, hour)` 保留在队列中。
                for &id in &due {
                    if let Some(item) = before_items.iter().find(|it| it.eid == id) {
                        let _ = self.event_queue.schedule_at(item.day, item.hour, id);
                    } else {
                        let _ = self.event_queue.schedule_at(day, hour, id);
                    }
                }
                self.scheduled_events = self
                    .event_queue
                    .snapshot()
                    .into_iter()
                    .map(|it| (it.hour, it.eid))
                    .collect();
            }
        }
        let total = self.ring.actors().len();
        for _ in 0..total {
            let Ok(candidate) = self.ring.next().map(str::to_string) else {
                break;
            };
            if self.agent_alive(&candidate) {
                return Some((candidate, Class::Regular, None));
            }
        }
        None
    }

    /// 检索角色私有记忆结构化记录（亲历优先，耳闻补位；供 `mind::sim::memory::rank_memories` 使用）。
    pub fn recall_agent_memory_records(
        &mut self,
        actor: &str,
        max_items: usize,
    ) -> Vec<MemoryRecord> {
        if max_items == 0 {
            return Vec::new();
        }
        let seen_ids = self.read_eid_list(&format!("agent/{actor}/seen_eids"));
        let heard_ids = self.read_eid_list(&format!("agent/{actor}/heard_eids"));
        if seen_ids.is_empty() && heard_ids.is_empty() {
            return Vec::new();
        }
        let selected = select_recall_sources(seen_ids, heard_ids, max_items);
        let wanted: std::collections::BTreeSet<i64> =
            selected.iter().map(|&(eid, _)| eid).collect();
        let mut ev_by_eid: std::collections::BTreeMap<i64, kernel::schema::model::Event> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            ev_by_eid.insert(ev.eid, ev);
        }
        let mut out = Vec::with_capacity(selected.len());
        for (eid, is_heard) in selected {
            if let Some(ev) = ev_by_eid.remove(&eid) {
                out.push(MemoryRecord {
                    eid: ev.eid,
                    text: ev.text,
                    turn: ev.when.turn,
                    is_major: ev.is_major.unwrap_or(false),
                    source: if is_heard { "heard" } else { "seen" }.to_string(),
                    actors: ev.who,
                    location: (!ev.r#where.is_empty()).then_some(ev.r#where),
                });
            }
        }
        out
    }

    /// 基于 `agent/<名>/seen_eids`（亲历优先，按最近倒序）与 `agent/<名>/heard_eids`（耳闻补位）检索角色私有记忆摘要。
    pub fn recall_agent_memory(&mut self, name: &str, limit: usize) -> Vec<String> {
        if limit == 0 {
            return Vec::new();
        }
        let seen_ids = self.read_eid_list(&format!("agent/{name}/seen_eids"));
        let heard_ids = self.read_eid_list(&format!("agent/{name}/heard_eids"));
        if seen_ids.is_empty() && heard_ids.is_empty() {
            return Vec::new();
        }
        // 先选定精确的 `limit` 个目标 eid（亲历优先，最近优先；剩余名额由耳闻补位）。
        // `seen` 已满且仍有未亲历的耳闻时，为耳闻保留至少 1 个名额，避免 64/64 饿死。
        let selected = select_recall_sources(seen_ids, heard_ids, limit);
        let wanted: std::collections::BTreeSet<i64> =
            selected.iter().map(|&(eid, _)| eid).collect();
        let mut text_by_eid: std::collections::BTreeMap<i64, String> =
            std::collections::BTreeMap::new();
        for ev in self.store.events_mut().events_by_eids(&wanted) {
            text_by_eid.insert(ev.eid, ev.text);
        }
        let mut out = Vec::with_capacity(selected.len());
        for (eid, is_heard) in selected {
            if let Some(text) = text_by_eid.remove(&eid) {
                if is_heard {
                    out.push(format!("[耳闻] {text}"));
                } else {
                    out.push(text);
                }
            }
        }
        out
    }

    /// 读取持久化反应队列 `schedule/reactions`。
    pub(super) fn read_reactions(&mut self) -> Vec<(String, i64)> {
        let Some(entry) = self.store.state_mut().read("schedule/reactions") else {
            return Vec::new();
        };
        let Some(items) = entry.value.as_array() else {
            return Vec::new();
        };
        items
            .iter()
            .filter_map(|item| {
                let actor = item.get("actor").and_then(serde_json::Value::as_str)?;
                let cause = item.get("cause_eid").and_then(serde_json::Value::as_i64)?;
                Some((actor.to_string(), cause))
            })
            .collect()
    }

    /// 写回持久化反应队列 `schedule/reactions`。
    pub(super) fn write_reactions(&mut self, items: &[(String, i64)]) {
        let encoded: Vec<serde_json::Value> = items
            .iter()
            .map(|(actor, cause)| serde_json::json!({ "actor": actor, "cause_eid": cause }))
            .collect();
        if self
            .store
            .write_entry(
                "schedule/reactions",
                &serde_json::Value::Array(encoded),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                "reactions queue write failed",
            );
        }
    }

    /// 收集当前全部在册存活角色的网格落点（供 `sight::witnesses_of` 使用）。
    fn occupants_by_cell(
        &mut self,
    ) -> std::collections::BTreeMap<String, kernel::engine::space::Cell> {
        let mut out = std::collections::BTreeMap::new();
        for name in self.agent_registry() {
            if !self.agent_alive(&name) {
                continue;
            }
            if let Some(loc) = self.agent_location(&name)
                && let Some(cell) = self.place_cell(&loc)
            {
                out.insert(name, cell);
            }
        }
        out
    }

    /// 目击成立后写入一条非秘密主观信念；失败只降级，不中止本回合。
    fn record_witnessed_belief(&mut self, holder: &str, eid: i64, actor: &str, location: &str) {
        if holder.trim().is_empty() {
            return;
        }
        let wanted = std::collections::BTreeSet::from([eid]);
        let claim = self
            .store
            .events_mut()
            .events_by_eids(&wanted)
            .into_iter()
            .next()
            .map(|ev| ev.text)
            .filter(|text| !text.trim().is_empty())
            .unwrap_or_else(|| {
                if actor.trim().is_empty() {
                    format!("eid={eid}")
                } else {
                    format!("{actor}#{eid}")
                }
            });
        let subject = if !location.trim().is_empty() {
            location
        } else if !actor.trim().is_empty() {
            actor
        } else {
            holder
        };
        if self
            .record_belief(holder, subject, &claim, 0.9, "见证", false)
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("belief write failed ({holder})"),
            );
        }
    }

    /// 计算并持久化本事件的在场目击者（`sight::light_field` + `sight::witnesses_of`），
    /// 并同步追加进各目击者的 `agent/<名>/seen_eids`（最多保留最近 64 条，作为私有记忆底座）。
    /// 行动者本人始终记入自己的 `seen_eids`，但不进入返回的目击者名单（避免自我反应）。
    /// 目击者（含已记录自身 eid 的行动者）在目击成立后写入主观信念。
    pub(crate) fn record_witnesses(
        &mut self,
        eid: i64,
        actor: &str,
        location: &str,
        ambient_light: Option<f64>,
    ) -> Vec<String> {
        if !actor.is_empty() && self.agent_alive(actor) {
            self.append_seen_eid(actor, eid);
            self.record_witnessed_belief(actor, eid, actor, location);
        }
        if location.is_empty() {
            return Vec::new();
        }
        let Some(at) = self.place_cell(location) else {
            return Vec::new();
        };
        let occupants = self.occupants_by_cell();
        if occupants.is_empty() {
            return Vec::new();
        }
        self.sync_weather_dust();
        let params = *self.sight_params();
        let field = sight::light_field(&self.space, &params, ambient_light);
        let Ok(result) = sight::witnesses_of(&self.space, &at, &occupants, Some(&field), None)
        else {
            return Vec::new();
        };
        // 按当前天气强度折减跨格有效视距（沙尘暴压低跨格目击距离，不改 `Space` 约束）。
        let weather_level = self.weather.level().clamp(0.0, 1.0);
        let eff_f = (f64::from(params.sight_range)
            * (1.0 - params.sight_dust_damp * weather_level))
            .round()
            .max(1.0);
        let effective_range = eff_f.to_string().parse::<i64>().unwrap_or(1).max(1);
        let mut witnesses: Vec<String> = result
            .observers
            .into_iter()
            .filter(|name| {
                if name == actor {
                    return false;
                }
                if weather_level <= kernel::schema::tuning::STORM_ON {
                    return true;
                }
                let Some(cell) = occupants.get(name) else {
                    return false;
                };
                let dist = (i64::from(cell.0) - i64::from(at.0)).abs()
                    + (i64::from(cell.1) - i64::from(at.1)).abs()
                    + (i64::from(cell.2) - i64::from(at.2)).abs();
                dist <= effective_range && !(weather_level >= 0.9 && dist > 1)
            })
            .chain(result.subjects.into_iter().filter(|name| name != actor))
            .collect();
        // 同格在场角色在已知且非全黑的环境下才是直接目击者。未知天光不得当成全亮。
        if ambient_light.is_some_and(|light| light > kernel::schema::consts::DARK_LIGHT) {
            for (name, cell) in &occupants {
                if name != actor && *cell == at {
                    witnesses.push(name.clone());
                }
            }
        }
        witnesses.sort();
        witnesses.dedup();
        if witnesses.is_empty() {
            return witnesses;
        }
        let values: Vec<serde_json::Value> = witnesses
            .iter()
            .map(|name| serde_json::Value::from(name.as_str()))
            .collect();
        if self
            .store
            .write_entry(
                &format!("event/{eid}/witnesses"),
                &serde_json::Value::Array(values),
                "engine",
            )
            .is_err()
        {
            self.record_degrade(
                kernel::schema::port::Kind::StoreCorruptRow,
                &format!("witnesses write failed (eid={eid})"),
            );
            return Vec::new();
        }
        for name in &witnesses {
            self.append_seen_eid(name, eid);
            self.record_witnessed_belief(name, eid, actor, location);
        }
        witnesses
    }

    /// 死亡事件落盘后补记目击者：`check_and_apply_death` 只追加事件，目击写入在此闭合。
    pub(crate) fn record_latest_death_witnesses(
        &mut self,
        name: &str,
        fallback_where: &str,
        ambient_light: Option<f64>,
    ) {
        let events = self.store.events_mut().events_by_who(name);
        let Some(ev) = events
            .into_iter()
            .rev()
            .find(|event| event.death == Some(true))
        else {
            return;
        };
        let location = if ev.r#where.is_empty() {
            self.agent_location(name)
                .unwrap_or_else(|| fallback_where.to_string())
        } else {
            ev.r#where
        };
        let eid = ev.eid;
        let witnesses = self.record_witnesses(eid, name, &location, ambient_light);
        for witness in witnesses {
            self.enqueue_reaction(&witness, eid);
        }
    }

    /// 检查当前钟面下已到期的定时事件数量（按 `(day, hour)` 绝对时刻比较，只读不消费队列）。
    pub(crate) fn due_scheduled_count(&self) -> usize {
        let Some(hour) = self.clock.hour() else {
            return 0;
        };
        let now = f64::from(self.clock.day()) * 24.0 + hour;
        self.event_queue
            .snapshot()
            .into_iter()
            .filter(|it| f64::from(it.day) * 24.0 + it.hour <= now)
            .count()
    }
}
