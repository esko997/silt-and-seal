use protocol::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sim_core::*;
use sim_modules::default_v1_modules;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{broadcast, RwLock};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakeupConfig {
    pub periodic_every_ticks: u64,
    pub max_wakeups_per_hour: usize,
    pub min_gap_ticks: u64,
    pub decree_bandwidth_per_season: u32,
}

impl Default for WakeupConfig {
    fn default() -> Self {
        Self {
            periodic_every_ticks: 30,
            max_wakeups_per_hour: 12,
            min_gap_ticks: 3,
            decree_bandwidth_per_season: 6,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBundle {
    pub world_id: String,
    pub gm_token: String,
    #[serde(default)]
    pub spectator_token: String,
    pub actors: BTreeMap<String, ActorTokenEntry>,
    #[serde(default)]
    pub nonstate_actors: BTreeMap<String, ActorTokenEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorTokenEntry {
    pub actor_id: ActorId,
    pub actor_name: String,
    pub token: String,
}

#[derive(Debug, Default)]
pub struct ActorWakeTracker {
    pub last_wake_tick: u64,
    pub recent_wake_times: VecDeque<Instant>,
    pub pending_ticket: Option<WakeTicket>,
    pub decrees_used_season: u32,
    pub last_season_index: u64,
    pub decree_order_ids: BTreeSet<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorActivity {
    pub actor_id: ActorId,
    pub state: String, // "thinking" | "tool" | "sleeping" | "error" | "backoff" | "exiled" | "retired" | "offline"
    pub detail: String,
    pub step: Option<u32>,
    pub max_steps: Option<u32>,
    pub model: Option<String>,
    pub tick: u64,
    #[serde(default)]
    pub updated_at_epoch: u64,
    #[serde(default)]
    pub error_count: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result_preview: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_per_sec: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct RegionHistoryRing {
    pub food_days: VecDeque<f64>,
    pub unrest: VecDeque<f64>,
    pub salinity: VecDeque<f64>,
}

impl RegionHistoryRing {
    pub fn push(&mut self, food_days: f64, unrest: f64, salinity: f64) {
        const CAP: usize = 24;
        for (q, v) in [
            (&mut self.food_days, food_days),
            (&mut self.unrest, unrest),
            (&mut self.salinity, salinity),
        ] {
            if q.len() >= CAP {
                q.pop_front();
            }
            q.push_back(v);
        }
    }
}

pub struct ServerRuntime {
    pub engine: SimEngine,
    pub store: SqliteStore,
    pub paused: bool,
    pub pause_reason: Option<String>,
    pub ignore_agent_health_pause: bool,
    pub tick_ms: u64,
    pub wakeup_cfg: WakeupConfig,
    pub gm_token: String,
    pub spectator_token: String,
    pub public_spectator: bool,
    pub token_to_actor: BTreeMap<String, ActorId>,
    pub actor_to_token: BTreeMap<ActorId, String>,
    pub wake_trackers: BTreeMap<ActorId, ActorWakeTracker>,
    pub wake_channels: BTreeMap<ActorId, broadcast::Sender<WakeTicket>>,
    pub actor_activities: BTreeMap<ActorId, ActorActivity>,
    pub region_history: BTreeMap<RegionId, RegionHistoryRing>,
    pub spectator_tx: broadcast::Sender<String>,
    pub last_persisted_seq: u64,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<RwLock<ServerRuntime>>,
    pub siltlang_library: Option<Arc<SiltLangLibraryStore>>,
    pub world_seed: u64,
}

impl AppState {
    pub fn bootstrap(
        world_id: impl Into<String>,
        seed: u64,
        db_path: Option<&Path>,
        tick_ms: u64,
        paused: bool,
    ) -> Result<(Self, TokenBundle), String> {
        Self::bootstrap_with_legends(world_id, seed, LegendsConfig::default(), db_path, tick_ms, paused)
    }

    pub fn bootstrap_with_legends(
        world_id: impl Into<String>,
        seed: u64,
        cfg: LegendsConfig,
        db_path: Option<&Path>,
        tick_ms: u64,
        paused: bool,
    ) -> Result<(Self, TokenBundle), String> {
        let wid = world_id.into();
        let (world, bus) = LegendsGenerator::generate(wid.clone(), seed, &cfg);
        let engine = SimEngine::new(world, bus, default_v1_modules());

        let store = match db_path {
            Some(p) => SqliteStore::open(p).map_err(|e| e.to_string())?,
            None => SqliteStore::open_in_memory().map_err(|e| e.to_string())?,
        };
        store.save_snapshot(&engine).map_err(|e| e.to_string())?;
        store
            .append_events(&engine.bus.history)
            .map_err(|e| e.to_string())?;
        let last_persisted_seq = engine.bus.next_seq;

        let gm_token = derive_token(seed, "gm", 0);
        let spectator_token = derive_token(seed, "spectator", 0);
        let mut token_to_actor = BTreeMap::new();
        let mut actor_to_token = BTreeMap::new();
        let mut wake_trackers = BTreeMap::new();
        let mut wake_channels = BTreeMap::new();
        let mut actor_entries = BTreeMap::new();
        let mut nonstate_entries = BTreeMap::new();

        for (&aid, actor) in &engine.world.graph.actors {
            let tok = derive_token(seed, &actor.name, aid.0);
            token_to_actor.insert(tok.clone(), aid);
            actor_to_token.insert(aid, tok.clone());
            wake_trackers.insert(aid, ActorWakeTracker::default());
            let (tx, _) = broadcast::channel(16);
            wake_channels.insert(aid, tx);
            let entry = ActorTokenEntry {
                actor_id: aid,
                actor_name: actor.name.clone(),
                token: tok,
            };
            if actor.actor_kind == ActorKind::Sovereign {
                actor_entries.insert(actor.name.clone(), entry);
            } else {
                nonstate_entries.insert(actor.name.clone(), entry);
            }
        }

        let (spectator_tx, _) = broadcast::channel(64);
        let bundle = TokenBundle {
            world_id: wid,
            gm_token: gm_token.clone(),
            spectator_token: spectator_token.clone(),
            actors: actor_entries,
            nonstate_actors: nonstate_entries,
        };

        let rt = ServerRuntime {
            engine,
            store,
            paused,
            pause_reason: if paused { Some("manual".into()) } else { None },
            ignore_agent_health_pause: false,
            tick_ms: tick_ms.max(50),
            wakeup_cfg: WakeupConfig::default(),
            gm_token,
            spectator_token,
            public_spectator: false,
            token_to_actor,
            actor_to_token,
            wake_trackers,
            wake_channels,
            actor_activities: BTreeMap::new(),
            region_history: BTreeMap::new(),
            spectator_tx,
            last_persisted_seq,
        };

        Ok((
            Self {
                inner: Arc::new(RwLock::new(rt)),
                siltlang_library: None,
                world_seed: seed,
            },
            bundle,
        ))
    }

    pub fn with_siltlang_library(mut self, library: Arc<SiltLangLibraryStore>) -> Self {
        self.siltlang_library = Some(library);
        self
    }

    pub async fn set_public_spectator(&self, enabled: bool) {
        let mut rt = self.inner.write().await;
        rt.public_spectator = enabled;
    }

    /// Advance the simulation by one tick, persist events/snapshots, notify spectators & wake scheduler.
    pub async fn step_once(&self) {
        let mut rt = self.inner.write().await;
        rt.step_one_tick_locked();
    }

    pub fn spawn_clock_loop(&self) -> tokio::task::JoinHandle<()> {
        let state = self.clone();
        tokio::spawn(async move {
            loop {
                let (paused, sleep_ms) = {
                    let rt = state.inner.read().await;
                    (rt.paused, rt.tick_ms)
                };
                tokio::time::sleep(Duration::from_millis(sleep_ms.min(250))).await;
                if paused {
                    continue;
                }
                if sleep_ms > 250 {
                    tokio::time::sleep(Duration::from_millis(sleep_ms - 250)).await;
                }
                let should_step = {
                    let mut rt = state.inner.write().await;
                    if rt.paused {
                        false
                    } else {
                        !rt.check_auto_pause_locked()
                    }
                };
                if should_step {
                    state.step_once().await;
                }
            }
        })
    }
}

impl ServerRuntime {
    /// Checks whether the simulation should automatically pause due to:
    /// 1) `era_ended`: all actors in the world have fallen/abdicated (`active == false`), OR
    /// 2) `all_agents_offline`: at least one agent connected, and every active tracked agent
    ///    is currently offline (>120s stale heartbeat) or in `error`/`backoff` state.
    /// Returns `true` if auto-paused.
    pub fn check_auto_pause_locked(&mut self) -> bool {
        if self.paused {
            return true;
        }
        let playable_actors: Vec<_> = self
            .engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| matches!(a.actor_kind, ActorKind::Sovereign | ActorKind::Exile))
            .collect();
        let any_active = playable_actors.iter().any(|a| a.active);
        if !any_active && !playable_actors.is_empty() {
            self.paused = true;
            self.pause_reason = Some("era_ended".into());
            let _ = self.spectator_tx.send(
                serde_json::json!({
                    "type": "auto_paused",
                    "reason": "era_ended",
                    "tick": self.engine.world.tick,
                })
                .to_string(),
            );
            return true;
        }

        if self.ignore_agent_health_pause || self.actor_activities.is_empty() {
            return false;
        }

        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut tracked_active = 0usize;
        let mut unhealthy = 0usize;
        for (aid, act) in &self.actor_activities {
            let is_active = self
                .engine
                .world
                .graph
                .actors
                .get(aid)
                .map(|a| a.active)
                .unwrap_or(false);
            if !is_active {
                continue;
            }
            tracked_active += 1;
            let stale = act.updated_at_epoch > 0 && now_epoch.saturating_sub(act.updated_at_epoch) > 120;
            let bad_state = matches!(act.state.as_str(), "error" | "backoff" | "offline");
            if stale || bad_state {
                unhealthy += 1;
            }
        }

        if tracked_active > 0 && unhealthy == tracked_active {
            self.paused = true;
            self.pause_reason = Some("all_agents_offline".into());
            let _ = self.spectator_tx.send(
                serde_json::json!({
                    "type": "auto_paused",
                    "reason": "all_agents_offline",
                    "tick": self.engine.world.tick,
                })
                .to_string(),
            );
            return true;
        }
        false
    }

    pub fn step_one_tick_locked(&mut self) {
        self.engine.tick();
        let tick = self.engine.world.tick;
        let season = self.engine.world.season();
        let season_idx = tick / 30;

        // Ensure newly splintered actors (from coups!) get tokens and wake channels automatically
        let new_actors: Vec<(ActorId, String)> = self
            .engine
            .world
            .graph
            .actors
            .iter()
            .filter(|(aid, _)| !self.actor_to_token.contains_key(aid))
            .map(|(&aid, a)| (aid, a.name.clone()))
            .collect();
        for (aid, name) in new_actors {
            let tok = derive_token(self.engine.world.seed, &name, aid.0);
            self.token_to_actor.insert(tok.clone(), aid);
            self.actor_to_token.insert(aid, tok);
            self.wake_trackers.insert(aid, ActorWakeTracker::default());
            let (tx, _) = broadcast::channel(16);
            self.wake_channels.insert(aid, tx);
        }

        // Refund seasonal decree budget ONLY for decree-consuming orders rejected on this tick
        // (never refunding free policy_v1 orders, archive_write, or send_courier).
        let resolved_orders: Vec<(ActorId, Option<u64>, bool)> = self
            .engine
            .bus
            .current_tick_events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::OrderRejected | EventKind::OrderExecuted))
            .map(|e| {
                let oid = e.payload.get("order_id").and_then(|v| v.as_u64());
                (e.primary_entity, oid, e.kind == EventKind::OrderRejected)
            })
            .collect();
        for (aid, oid_opt, is_rejected) in resolved_orders {
            if let (Some(oid), Some(tracker)) = (oid_opt, self.wake_trackers.get_mut(&aid)) {
                let was_decree = tracker.decree_order_ids.remove(&oid);
                if is_rejected && was_decree {
                    tracker.decrees_used_season = tracker.decrees_used_season.saturating_sub(1);
                }
            }
        }

        // Persist newly emitted events & periodic snapshot
        let new_events: Vec<WorldEvent> = self
            .engine
            .bus
            .current_tick_events
            .iter()
            .filter(|e| e.seq > self.last_persisted_seq)
            .cloned()
            .collect();
        if !new_events.is_empty() {
            let _ = self.store.append_events(&new_events);
            self.last_persisted_seq = self.engine.bus.next_seq;
        }
        if tick % 15 == 0 {
            let _ = self.store.save_snapshot(&self.engine);
        }

        // Record rolling sparkline samples for every region
        let rids: Vec<RegionId> = self.engine.world.graph.regions.keys().copied().collect();
        for rid in rids {
            let fd = self
                .engine
                .world
                .truth
                .get_measured(rid, "reported_food_days")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let unr = self
                .engine
                .world
                .truth
                .get_measured(rid, "unrest")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let sal = self
                .engine
                .world
                .truth
                .get_hidden(rid, "eco.salinity")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            self.region_history.entry(rid).or_default().push(fd, unr, sal);
        }

        // Broadcast spectator tick delta
        let delta = serde_json::json!({
            "type": "tick",
            "tick": tick,
            "season": season,
            "event_count": new_events.len(),
            "notable": new_events.iter().filter(|e| e.chronicle_tier >= ChronicleTier::Notable).collect::<Vec<_>>(),
        });
        let _ = self.spectator_tx.send(delta.to_string());

        // Evaluate budgeted Wake-Up Scheduler for each active actor
        let now = Instant::now();
        let hour_ago = now.checked_sub(Duration::from_secs(3600));
        let base_hourly = self.wakeup_cfg.max_wakeups_per_hour;
        let scaled_hourly_budget = (base_hourly.saturating_mul(10_000)
            / (self.tick_ms.max(1_000) as usize))
            .max(base_hourly);
        let actor_ids: Vec<ActorId> = self
            .engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active)
            .map(|a| a.id)
            .collect();

        for aid in actor_ids {
            let tracker = self.wake_trackers.entry(aid).or_default();
            if tracker.last_season_index != season_idx {
                tracker.last_season_index = season_idx;
                tracker.decrees_used_season = 0;
            }
            if let Some(cutoff) = hour_ago {
                while tracker.recent_wake_times.front().map(|&t| t < cutoff).unwrap_or(false) {
                    tracker.recent_wake_times.pop_front();
                }
            }

            let mut reasons = Vec::new();
            if self.wakeup_cfg.periodic_every_ticks > 0
                && tick % self.wakeup_cfg.periodic_every_ticks == 0
            {
                reasons.push(WakeReason::PeriodicSeason);
            }

            // Collect high-priority alerts & experiment completions emitted on this tick
            if let Some(ledger) = self.engine.world.ledgers.get(&aid) {
                for alert in ledger.pending_alerts.iter().filter(|a| a.tick == tick) {
                    if alert.tag == "courier_arrived" {
                        if let Some(cid) = alert.entity_id {
                            reasons.push(WakeReason::CourierArrivedDiplomatic(cid));
                        }
                    } else if alert.tag == "audit_discrepancy" {
                        if let Some(rid) = alert.entity_id {
                            reasons.push(WakeReason::AuditDiscrepancyFound(rid));
                        }
                    } else if alert.tag == "experiment_done" {
                        if let Some(rid) = alert.entity_id {
                            reasons.push(WakeReason::ExperimentCompleted(rid));
                        }
                    } else if alert.severity == AlertSeverity::High {
                        reasons.push(WakeReason::AlertHigh(alert.tag.clone()));
                    }
                }
            }

            if reasons.is_empty() {
                continue;
            }
            // Never drop PeriodicSeason or CourierArrivedDiplomatic to hourly cap or min_gap_ticks
            let has_protected_reason = reasons.iter().any(|r| {
                matches!(
                    r,
                    WakeReason::PeriodicSeason | WakeReason::CourierArrivedDiplomatic(_)
                )
            });
            let within_gap = tick.saturating_sub(tracker.last_wake_tick) < self.wakeup_cfg.min_gap_ticks;
            let over_hourly_budget = tracker.recent_wake_times.len() >= scaled_hourly_budget;
            if !has_protected_reason && (within_gap || over_hourly_budget) {
                continue;
            }

            tracker.last_wake_tick = tick;
            tracker.recent_wake_times.push_back(now);
            let ticket = if let Some(mut existing) = tracker.pending_ticket.take() {
                existing.tick = tick;
                existing.season = season;
                for r in reasons {
                    if !existing.reasons.contains(&r) {
                        existing.reasons.push(r);
                    }
                }
                existing
            } else {
                let mut deduped = Vec::new();
                for r in reasons {
                    if !deduped.contains(&r) {
                        deduped.push(r);
                    }
                }
                WakeTicket {
                    actor_id: aid,
                    tick,
                    season,
                    reasons: deduped,
                }
            };
            tracker.pending_ticket = Some(ticket.clone());
            if let Some(tx) = self.wake_channels.get(&aid) {
                let _ = tx.send(ticket);
            }
        }
    }

    pub fn decree_limit_for_actor(&self, actor_id: ActorId) -> u32 {
        let own_regions = self.engine.world.graph.actor_regions(actor_id).len() as u32;
        let scaled = 6u32
            .saturating_add(2u32.saturating_mul(own_regions.saturating_sub(1)))
            .min(18);
        scaled.max(self.wakeup_cfg.decree_bandwidth_per_season)
    }

    pub fn consume_decree_budget(&mut self, actor_id: ActorId) -> Result<(u32, u32), (u32, u32)> {
        let season_idx = self.engine.world.tick / 30;
        let limit = self.decree_limit_for_actor(actor_id);
        let tracker = self.wake_trackers.entry(actor_id).or_default();
        if tracker.last_season_index != season_idx {
            tracker.last_season_index = season_idx;
            tracker.decrees_used_season = 0;
        }
        if tracker.decrees_used_season >= limit {
            return Err((tracker.decrees_used_season, limit));
        }
        tracker.decrees_used_season += 1;
        Ok((tracker.decrees_used_season, limit))
    }

    pub fn register_decree_order(&mut self, actor_id: ActorId, order_id: u64) {
        self.wake_trackers
            .entry(actor_id)
            .or_default()
            .decree_order_ids
            .insert(order_id);
    }
}

fn derive_token(seed: u64, label: &str, id: u64) -> String {
    let mut h = Sha256::new();
    h.update(seed.to_le_bytes());
    h.update(label.as_bytes());
    h.update(id.to_le_bytes());
    let digest = hex::encode(h.finalize());
    format!("silt_{}", &digest[..24])
}
