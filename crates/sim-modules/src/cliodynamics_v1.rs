use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::{LegendsCtx, OrderCtx, SimModule, TickCtx, WorldState};
use std::collections::{BTreeMap, BTreeSet};

const REFORM_COST_COIN: f64 = 120.0;
const REFORM_POSITION_WINDOW_TICKS: u64 = 180;
const REFORM_PHASE_WINDOW_TICKS: u64 = 120;
const CRISIS_MILESTONE_COOLDOWN_TICKS: u64 = 96;

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Strictly conserved transfer of `amount_coin` from treasury into alive citizens' `coin_savings`.
/// Returns exact coin absorbed so `total_world_coin` is conserved cent-for-cent.
fn distribute_reform_coin_conserved(
    people: &mut [Person],
    recipient_indices: &[usize],
    amount_coin: f64,
) -> f64 {
    let mut remaining_cents = (amount_coin.max(0.0) * 100.0).round() as i64;
    if remaining_cents <= 0 || recipient_indices.is_empty() {
        return 0.0;
    }
    let alive_indices: Vec<usize> = recipient_indices
        .iter()
        .copied()
        .filter(|&pi| people.get(pi).map(|p| p.alive).unwrap_or(false))
        .collect();
    if alive_indices.is_empty() {
        return 0.0;
    }

    let n = alive_indices.len() as i64;
    let base_share = remaining_cents / n;
    let mut absorbed_cents: i64 = 0;

    if base_share > 0 {
        for &pi in &alive_indices {
            if let Some(p) = people.get_mut(pi) {
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                p.coin_savings = round2(((cur_cents + base_share) as f64) / 100.0);
                remaining_cents -= base_share;
                absorbed_cents += base_share;
            }
        }
    }
    if remaining_cents > 0 {
        for &pi in &alive_indices {
            if remaining_cents <= 0 {
                break;
            }
            if let Some(p) = people.get_mut(pi) {
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                p.coin_savings = round2(((cur_cents + 1) as f64) / 100.0);
                remaining_cents -= 1;
                absorbed_cents += 1;
            }
        }
    }

    round2((absorbed_cents as f64) / 100.0)
}

fn ensure_contacted_dossiers(world: &mut WorldState, tick: u64) {
    let active_actors: Vec<ActorId> = world
        .graph
        .actors
        .values()
        .filter(|a| a.active && matches!(a.actor_kind, ActorKind::Sovereign | ActorKind::Exile))
        .map(|a| a.id)
        .collect();

    for &owner in &active_actors {
        for &rival in &active_actors {
            if owner == rival || !world.actor_knows_actor(owner, rival) {
                continue;
            }
            let key = dossier_key(owner, rival);
            world
                .rival_dossiers
                .entry(key)
                .or_insert_with(|| RivalDossier::new(owner, rival, tick));
        }
    }
}

/// Update (or create) an actor's explicit CoALA + CICERO Theory-of-Mind dossier of a contacted rival.
pub fn apply_dossier_update(
    world: &mut WorldState,
    owner: ActorId,
    rival: ActorId,
    trust: Option<f64>,
    hypothesis: Option<String>,
    needs: Option<Vec<String>>,
    tick: u64,
) -> Result<RivalDossier, String> {
    if owner == rival {
        return Err("cannot create a rival dossier about yourself".into());
    }
    if !world.graph.actors.contains_key(&rival) {
        return Err(format!("unknown rival actor {rival}"));
    }
    if !world.actor_knows_actor(owner, rival) {
        return Err(format!(
            "rival {rival} is not yet contacted (make first contact first)"
        ));
    }

    let key = dossier_key(owner, rival);
    let entry = world
        .rival_dossiers
        .entry(key)
        .or_insert_with(|| RivalDossier::new(owner, rival, tick));

    if let Some(t) = trust {
        if !t.is_finite() {
            return Err("dossier trust must be a finite number in -1.0..=1.0".into());
        }
        entry.trust_score = round3(t.clamp(-1.0, 1.0));
    }
    if let Some(h) = hypothesis {
        entry.strategic_hypothesis = h.trim().chars().take(240).collect();
    }
    if let Some(n) = needs {
        entry.inferred_needs = n
            .into_iter()
            .map(|s| s.trim().chars().take(40).collect::<String>())
            .filter(|s| !s.is_empty())
            .take(8)
            .collect();
    }
    entry.updated_tick = tick;
    Ok(entry.clone())
}

/// Record a new explicit diplomatic promise OR update the status of an existing open promise.
#[allow(clippy::too_many_arguments)]
pub fn apply_promise_action(
    world: &mut WorldState,
    actor: ActorId,
    rival: Option<ActorId>,
    summary: Option<String>,
    due_ticks: Option<u64>,
    promise_id: Option<u32>,
    status_override: Option<PromiseStatus>,
    tick: u64,
) -> Result<DiplomaticPromise, String> {
    // Mode 1: Update status of an existing promise by ID
    if let Some(pid) = promise_id {
        let target_status = status_override.unwrap_or(PromiseStatus::Kept);
        let Some(pos) = world.diplomatic_promises.iter().position(|p| p.id == pid) else {
            return Err(format!("diplomatic promise #{pid} not found"));
        };
        let (promisor, promisee, prev_status) = {
            let p = &world.diplomatic_promises[pos];
            if p.promisor != actor && p.promisee != actor {
                return Err(format!(
                    "actor {actor} is not a party to diplomatic promise #{pid}"
                ));
            }
            (p.promisor, p.promisee, p.status)
        };
        if prev_status == target_status {
            return Ok(world.diplomatic_promises[pos].clone());
        }
        world.diplomatic_promises[pos].status = target_status;
        let updated = world.diplomatic_promises[pos].clone();

        if prev_status == PromiseStatus::Open {
            match target_status {
                PromiseStatus::Kept => {
                    if world.actor_knows_actor(promisee, promisor) {
                        let key = dossier_key(promisee, promisor);
                        let d = world
                            .rival_dossiers
                            .entry(key)
                            .or_insert_with(|| RivalDossier::new(promisee, promisor, tick));
                        d.promises_kept = d.promises_kept.saturating_add(1);
                        d.trust_score = round3((d.trust_score + 0.15).clamp(-1.0, 1.0));
                        d.updated_tick = tick;
                    }
                }
                PromiseStatus::Broken => {
                    if world.actor_knows_actor(promisee, promisor) {
                        let key = dossier_key(promisee, promisor);
                        let d = world
                            .rival_dossiers
                            .entry(key)
                            .or_insert_with(|| RivalDossier::new(promisee, promisor, tick));
                        d.promises_broken = d.promises_broken.saturating_add(1);
                        d.trust_score = round3((d.trust_score - 0.30).clamp(-1.0, 1.0));
                        d.updated_tick = tick;
                    }
                }
                PromiseStatus::Open => {}
            }
        }
        return Ok(updated);
    }

    // Mode 2: Log a new explicit diplomatic promise from `actor` to `rival`
    let Some(target) = rival else {
        return Err(
            "promise requires a rival actor id, e.g. `! promise(e91, \"ship 40 grain\", 60)`"
                .into(),
        );
    };
    if target == actor {
        return Err("cannot log a diplomatic promise to yourself".into());
    }
    if !world.graph.actors.contains_key(&target) {
        return Err(format!("unknown rival actor {target}"));
    }
    if !world.actor_knows_actor(actor, target) {
        return Err(format!(
            "rival {target} is not yet contacted (make first contact first)"
        ));
    }
    let clean_summary: String = summary
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect();
    if clean_summary.is_empty() {
        return Err(
            "promise requires a non-empty summary, e.g. `! promise(e91, \"no border raids\", 90)`"
                .into(),
        );
    }

    let due_delta = due_ticks.unwrap_or(90).clamp(1, 2000);
    let next_id = world
        .diplomatic_promises
        .iter()
        .map(|p| p.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let rec = DiplomaticPromise {
        id: next_id,
        promisor: actor,
        promisee: target,
        summary: clean_summary,
        due_tick: tick.saturating_add(due_delta),
        status: PromiseStatus::Open,
    };
    world.diplomatic_promises.push(rec.clone());

    // Keep promise history bounded without dropping open promises
    if world.diplomatic_promises.len() > 256 {
        if let Some(old_resolved) = world
            .diplomatic_promises
            .iter()
            .position(|p| p.status != PromiseStatus::Open)
        {
            world.diplomatic_promises.remove(old_resolved);
        }
    }

    // Ensure dossiers exist for both contacted parties
    if world.actor_knows_actor(actor, target) {
        let k1 = dossier_key(actor, target);
        world
            .rival_dossiers
            .entry(k1)
            .or_insert_with(|| RivalDossier::new(actor, target, tick));
    }
    if world.actor_knows_actor(target, actor) {
        let k2 = dossier_key(target, actor);
        world
            .rival_dossiers
            .entry(k2)
            .or_insert_with(|| RivalDossier::new(target, actor, tick));
    }

    Ok(rec)
}

fn has_embargo(world: &WorldState, from: ActorId, against: ActorId) -> bool {
    world
        .trade_policies
        .get(&from)
        .map(|tp| {
            tp.embargo_all.contains(&against)
                || tp
                    .embargoes
                    .get(&against)
                    .map(|set| !set.is_empty())
                    .unwrap_or(false)
        })
        .unwrap_or(false)
}

fn has_seizure_or_siege(world: &WorldState, aggressor: ActorId, victim: ActorId) -> bool {
    let customs_seized = world.seized_customs.iter().any(|(&rid, &seizer)| {
        seizer == aggressor
            && world
                .graph
                .region_controller
                .get(&rid)
                .copied()
                .flatten()
                == Some(victim)
    });
    if customs_seized {
        return true;
    }
    world
        .active_sieges
        .iter()
        .any(|sg| sg.attacker_actor_id == aggressor && sg.defender_actor_id == Some(victim))
}

fn has_border_dispute(world: &WorldState, a: ActorId, b: ActorId) -> bool {
    world
        .border_disputes
        .iter()
        .any(|d| (d.actor_a == a && d.actor_b == b) || (d.actor_a == b && d.actor_b == a))
}

fn compute_actor_cliodynamics(
    world: &WorldState,
    aid: ActorId,
    tick: u64,
    prev: Option<&CliodynamicsState>,
) -> Option<CliodynamicsState> {
    let owned_regions = world.graph.actor_regions(aid);
    if owned_regions.is_empty() {
        return None;
    }
    let owned_set: BTreeSet<RegionId> = owned_regions.iter().copied().collect();

    let mut elite_aspirants: u32 = 0;
    for p in &world.people {
        if p.alive
            && owned_set.contains(&p.region_id)
            && (p.coin_savings >= 140.0 || p.skill >= 65)
        {
            elite_aspirants = elite_aspirants.saturating_add(1);
        }
    }

    let mut owned_workplaces: u32 = 0;
    let mut wage_sum: f64 = 0.0;
    for wp in &world.workplaces {
        if owned_set.contains(&wp.region_id) {
            owned_workplaces = owned_workplaces.saturating_add(1);
            wage_sum += wp.wage_offer as f64;
        }
    }

    let last_reform_tick = prev.map(|c| c.last_reform_tick).unwrap_or(0);
    let base_positions = ((owned_regions.len() as u32) * 6 + owned_workplaces / 2).max(6);
    let reform_positions_active =
        last_reform_tick > 0 && tick.saturating_sub(last_reform_tick) < REFORM_POSITION_WINDOW_TICKS;
    let elite_positions = if reform_positions_active {
        ((base_positions as f64) * 1.40).round().max(6.0) as u32
    } else {
        base_positions
    };

    let elite_overproduction_ratio =
        round2((elite_aspirants as f64 / elite_positions.max(1) as f64).clamp(0.2, 6.0));

    let avg_wage = if owned_workplaces > 0 {
        wage_sum / (owned_workplaces as f64)
    } else {
        15.0
    };
    let mut food_price_sum: f64 = 0.0;
    let mut food_price_count: u32 = 0;
    for &rid in &owned_regions {
        if let Some(mkt) = world.commodity_markets.get(&rid) {
            for c in [CommodityKind::Bread, CommodityKind::Grain] {
                if let Some(q) = mkt.get(&c) {
                    if q.spot_price > 0.0 {
                        food_price_sum += q.spot_price;
                        food_price_count += 1;
                    }
                }
            }
        }
    }
    let avg_food_price = if food_price_count > 0 {
        food_price_sum / (food_price_count as f64)
    } else {
        (CommodityKind::Bread.base_price() + CommodityKind::Grain.base_price()) * 0.5
    };
    let real_wage_index =
        round2(((avg_wage / avg_food_price.max(0.25)) / 12.0).clamp(0.15, 3.0));

    let treasury_coin = world
        .currencies
        .get(&aid)
        .map(|c| c.treasury_coin.max(0.0))
        .unwrap_or(0.0);
    let target_treasury = ((owned_regions.len() as f64) * 250.0).max(250.0);
    let active_debt: f64 = world
        .debts
        .iter()
        .filter(|d| d.debtor_actor_id == aid && !d.defaulted)
        .map(|d| d.principal.max(0.0))
        .sum::<f64>()
        + world
            .bilateral_credits
            .iter()
            .filter(|c| c.debtor_actor_id == aid && !c.defaulted)
            .map(|c| c.principal.max(0.0))
            .sum::<f64>();
    let debt_ratio = (active_debt / target_treasury).clamp(0.0, 1.5);
    let fiscal_stress =
        round2(((1.0 - (treasury_coin / target_treasury)).clamp(0.0, 1.0) + debt_ratio).clamp(0.0, 2.5));

    let mut unrest_sum: f64 = 0.0;
    let mut unrest_cnt: u32 = 0;
    for est in world.graph.estates.values() {
        if owned_set.contains(&est.region_id) {
            unrest_sum += est.unrest.clamp(0.0, 1.0);
            unrest_cnt += 1;
        }
    }
    let avg_unrest = if unrest_cnt > 0 {
        unrest_sum / (unrest_cnt as f64)
    } else {
        0.15
    };

    let eor_excess = (elite_overproduction_ratio - 1.25).max(0.0);
    let eor_component = (eor_excess * 18.0 + eor_excess * eor_excess * 6.0).min(48.0);
    let wage_deficit = (0.85 - real_wage_index).max(0.0);
    let wage_component = (wage_deficit * 35.0 + wage_deficit * wage_deficit * 30.0).min(25.0);
    let fiscal_component = (fiscal_stress * 20.0).min(30.0);
    let unrest_component = (avg_unrest * 28.0).min(28.0);
    let interaction = (eor_excess * fiscal_stress * 10.0).min(18.0);

    let raw_psi =
        (eor_component + wage_component + fiscal_component + unrest_component + interaction)
            .clamp(0.0, 100.0);
    let reform_phase_active =
        last_reform_tick > 0 && tick.saturating_sub(last_reform_tick) < REFORM_PHASE_WINDOW_TICKS;
    let target_psi = if reform_phase_active {
        (raw_psi - 18.0).clamp(0.0, 100.0)
    } else {
        raw_psi
    };
    let political_stress_index = match prev {
        Some(p) => round2((p.political_stress_index * 0.45 + target_psi * 0.55).clamp(0.0, 100.0)),
        None => round2(target_psi),
    };

    let counter_elites = elite_aspirants.saturating_sub(elite_positions);
    let secular_phase = if reform_phase_active {
        SecularPhase::Reform
    } else if political_stress_index >= 60.0 {
        SecularPhase::Crisis
    } else if political_stress_index >= 32.0 {
        SecularPhase::Stagflation
    } else {
        SecularPhase::Integrative
    };

    Some(CliodynamicsState {
        actor_id: aid,
        elite_aspirants,
        elite_positions,
        elite_overproduction_ratio,
        real_wage_index,
        fiscal_stress,
        political_stress_index,
        counter_elites,
        secular_phase,
        last_reform_tick,
    })
}

/// Phase 3 (v3.0) module implementing:
/// - A3: Turchin Cliodynamics / Structural-Demographic Theory (secular cycles, elite overproduction, PSI, institutional reform)
/// - A1: CoALA + CICERO Rival Theory-of-Mind dossier drift & explicit diplomatic promise tracking.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CliodynamicsV1Module {
    #[serde(default)]
    last_crisis_milestone_tick: BTreeMap<ActorId, u64>,
    #[serde(default)]
    last_clearing_shipments: BTreeMap<String, u32>,
    #[serde(default)]
    last_skirmish_id: u32,
    #[serde(default)]
    pending_skirmish_pairs: Vec<(ActorId, ActorId)>,
}

impl CliodynamicsV1Module {
    pub fn new() -> Self {
        Self::default()
    }

    fn scan_new_skirmishes(&mut self, world: &WorldState) -> BTreeSet<(ActorId, ActorId)> {
        let mut new_pairs = BTreeSet::new();
        let mut max_id = self.last_skirmish_id;
        for sk in &world.skirmishes {
            if sk.id > self.last_skirmish_id {
                if sk.id > max_id {
                    max_id = sk.id;
                }
                if sk.attacker_actor_id != sk.defender_actor_id {
                    new_pairs.insert((sk.attacker_actor_id, sk.defender_actor_id));
                    new_pairs.insert((sk.defender_actor_id, sk.attacker_actor_id));
                }
            }
        }
        self.last_skirmish_id = max_id;
        for &(a, b) in &new_pairs {
            if !self.pending_skirmish_pairs.contains(&(a, b)) {
                self.pending_skirmish_pairs.push((a, b));
            }
        }
        new_pairs
    }

    fn evaluate_diplomatic_promises(
        &self,
        world: &mut WorldState,
        tick: u64,
        new_skirmish_pairs: &BTreeSet<(ActorId, ActorId)>,
    ) {
        if world.diplomatic_promises.is_empty() {
            return;
        }
        let mut updates: Vec<(usize, PromiseStatus, ActorId, ActorId)> = Vec::new();
        for (idx, p) in world.diplomatic_promises.iter().enumerate() {
            if p.status != PromiseStatus::Open {
                continue;
            }
            let skirmished = new_skirmish_pairs.contains(&(p.promisor, p.promisee))
                || new_skirmish_pairs.contains(&(p.promisee, p.promisor));
            let embargoed = has_embargo(world, p.promisor, p.promisee);
            let seized = has_seizure_or_siege(world, p.promisor, p.promisee);

            if skirmished || embargoed || seized {
                updates.push((idx, PromiseStatus::Broken, p.promisor, p.promisee));
                continue;
            }

            if tick >= p.due_tick {
                let mutual_embargo = has_embargo(world, p.promisee, p.promisor);
                let disputed = has_border_dispute(world, p.promisor, p.promisee);
                let hostile_trust = world
                    .rival_dossiers
                    .get(&dossier_key(p.promisee, p.promisor))
                    .map(|d| d.trust_score < -0.10)
                    .unwrap_or(false);
                if mutual_embargo || disputed || hostile_trust {
                    updates.push((idx, PromiseStatus::Broken, p.promisor, p.promisee));
                } else {
                    updates.push((idx, PromiseStatus::Kept, p.promisor, p.promisee));
                }
            }
        }

        for (idx, new_status, promisor, promisee) in updates {
            world.diplomatic_promises[idx].status = new_status;
            if world.actor_knows_actor(promisee, promisor) {
                let key = dossier_key(promisee, promisor);
                let d = world
                    .rival_dossiers
                    .entry(key)
                    .or_insert_with(|| RivalDossier::new(promisee, promisor, tick));
                match new_status {
                    PromiseStatus::Broken => {
                        d.promises_broken = d.promises_broken.saturating_add(1);
                        d.trust_score = round3((d.trust_score - 0.30).clamp(-1.0, 1.0));
                    }
                    PromiseStatus::Kept => {
                        d.promises_kept = d.promises_kept.saturating_add(1);
                        d.trust_score = round3((d.trust_score + 0.08).clamp(-1.0, 1.0));
                    }
                    PromiseStatus::Open => {}
                }
                d.updated_tick = tick;
            }
        }
    }

    fn update_rival_dossiers_periodic(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        ensure_contacted_dossiers(ctx.world, tick);

        // 1. Active clearing house trade shipments nudge trust upward (+0.03)
        let mut trade_pairs: BTreeSet<(ActorId, ActorId)> = BTreeSet::new();
        for (pair_key, ch) in &ctx.world.clearing_houses {
            let prev = self
                .last_clearing_shipments
                .get(pair_key)
                .copied()
                .unwrap_or(0);
            if ch.total_shipments > prev {
                self.last_clearing_shipments
                    .insert(pair_key.clone(), ch.total_shipments);
                if ch.actor_a != ch.actor_b {
                    trade_pairs.insert((ch.actor_a, ch.actor_b));
                    trade_pairs.insert((ch.actor_b, ch.actor_a));
                }
            }
        }
        for (owner, rival) in trade_pairs {
            if ctx.world.actor_knows_actor(owner, rival) {
                let key = dossier_key(owner, rival);
                let d = ctx
                    .world
                    .rival_dossiers
                    .entry(key)
                    .or_insert_with(|| RivalDossier::new(owner, rival, tick));
                d.trust_score = round3((d.trust_score + 0.03).clamp(-1.0, 1.0));
                d.updated_tick = tick;
            }
        }

        // 2. Border disputes, skirmishes, sieges, or embargoes drop trust (-0.12)
        let mut hostile_pairs: BTreeSet<(ActorId, ActorId)> = BTreeSet::new();
        for &(a, b) in &self.pending_skirmish_pairs {
            if a != b {
                hostile_pairs.insert((a, b));
            }
        }
        self.pending_skirmish_pairs.clear();

        for bd in &ctx.world.border_disputes {
            if bd.actor_a != bd.actor_b {
                hostile_pairs.insert((bd.actor_a, bd.actor_b));
                hostile_pairs.insert((bd.actor_b, bd.actor_a));
            }
        }
        for sg in &ctx.world.active_sieges {
            if let Some(def) = sg.defender_actor_id {
                if sg.attacker_actor_id != def {
                    hostile_pairs.insert((def, sg.attacker_actor_id));
                    hostile_pairs.insert((sg.attacker_actor_id, def));
                }
            }
        }
        for (&embargoer, tp) in &ctx.world.trade_policies {
            for &target in &tp.embargo_all {
                if embargoer != target {
                    hostile_pairs.insert((target, embargoer));
                    hostile_pairs.insert((embargoer, target));
                }
            }
            for (&target, goods) in &tp.embargoes {
                if !goods.is_empty() && embargoer != target {
                    hostile_pairs.insert((target, embargoer));
                    hostile_pairs.insert((embargoer, target));
                }
            }
        }
        for (owner, rival) in hostile_pairs {
            if ctx.world.actor_knows_actor(owner, rival) {
                let key = dossier_key(owner, rival);
                let d = ctx
                    .world
                    .rival_dossiers
                    .entry(key)
                    .or_insert_with(|| RivalDossier::new(owner, rival, tick));
                d.trust_score = round3((d.trust_score - 0.12).clamp(-1.0, 1.0));
                d.updated_tick = tick;
            }
        }

        // 3. Espionage or recent epistemic contradictions increment suspected_lies
        let mut lie_pairs: BTreeSet<(ActorId, ActorId)> = BTreeSet::new();
        for (&owner, ledger) in &ctx.world.ledgers {
            for flag in ledger.contradictions.iter().rev().take(16) {
                if tick.saturating_sub(flag.detected_tick) >= 24 {
                    break;
                }
                if let Some(ctrl) = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&flag.entity_id)
                    .copied()
                    .flatten()
                {
                    if ctrl != owner {
                        lie_pairs.insert((owner, ctrl));
                    }
                }
            }
        }
        for ev in ctx.bus.history.iter().rev().take(120) {
            if tick.saturating_sub(ev.tick) >= 24 {
                break;
            }
            if matches!(
                ev.kind,
                EventKind::CourierIntercepted
                    | EventKind::CourierAltered
                    | EventKind::IntelLeaked
                    | EventKind::ArchiveStolen
            ) {
                let actors: Vec<ActorId> = std::iter::once(ev.primary_entity)
                    .chain(ev.secondary_entities.iter().copied())
                    .filter(|id| ctx.world.graph.actors.contains_key(id))
                    .collect();
                if actors.len() >= 2 && actors[0] != actors[1] {
                    lie_pairs.insert((actors[0], actors[1]));
                    lie_pairs.insert((actors[1], actors[0]));
                }
            }
        }
        for (owner, rival) in lie_pairs {
            if ctx.world.actor_knows_actor(owner, rival) {
                let key = dossier_key(owner, rival);
                let d = ctx
                    .world
                    .rival_dossiers
                    .entry(key)
                    .or_insert_with(|| RivalDossier::new(owner, rival, tick));
                d.suspected_lies = d.suspected_lies.saturating_add(1);
                d.trust_score = round3((d.trust_score - 0.05).clamp(-1.0, 1.0));
                d.updated_tick = tick;
            }
        }
    }

    fn update_cliodynamics_periodic(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        let active_sovereigns: Vec<ActorId> = ctx
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let active_set: BTreeSet<ActorId> = active_sovereigns.iter().copied().collect();
        ctx.world
            .cliodynamics
            .retain(|aid, _| active_set.contains(aid));

        for aid in active_sovereigns {
            let prev = ctx.world.cliodynamics.get(&aid).cloned();
            let Some(next_state) = compute_actor_cliodynamics(ctx.world, aid, tick, prev.as_ref())
            else {
                ctx.world.cliodynamics.remove(&aid);
                continue;
            };

            let in_crisis = next_state.secular_phase == SecularPhase::Crisis
                && next_state.political_stress_index >= 62.0
                && next_state.counter_elites > 0;
            let counter_elites = next_state.counter_elites;
            let psi = next_state.political_stress_index;
            let eor = next_state.elite_overproduction_ratio;

            ctx.world.cliodynamics.insert(aid, next_state);

            if in_crisis && tick > 1 {
                let owned_regions = ctx.world.graph.actor_regions(aid);
                let owned_set: BTreeSet<RegionId> = owned_regions.iter().copied().collect();
                for est in ctx.world.graph.estates.values_mut() {
                    if owned_set.contains(&est.region_id) {
                        est.unrest = (est.unrest + 0.015).clamp(0.0, 1.0);
                    }
                }

                let last_emit = self
                    .last_crisis_milestone_tick
                    .get(&aid)
                    .copied()
                    .unwrap_or(0);
                if last_emit == 0
                    || tick.saturating_sub(last_emit) >= CRISIS_MILESTONE_COOLDOWN_TICKS
                {
                    self.last_crisis_milestone_tick.insert(aid, tick);
                    let cap_rid = ctx
                        .world
                        .graph
                        .actor_capital_region(aid)
                        .or_else(|| owned_regions.first().copied())
                        .unwrap_or(aid);
                    let actor_name = ctx
                        .world
                        .graph
                        .actors
                        .get(&aid)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| aid.to_string());
                    let summary = format!(
                        "Counter-elite structural crisis in {actor_name}: {counter_elites} frustrated elite aspirants (EOR={eor:.2}, PSI={psi:.1}) stoke unrest."
                    );
                    ctx.bus.emit(
                        tick,
                        "cliodynamics_v1",
                        EventKind::CitizenMilestone,
                        cap_rid,
                        vec![aid],
                        serde_json::json!({
                            "milestone": "counter_elite_crisis",
                            "actor_id": aid,
                            "region": cap_rid,
                            "psi": psi,
                            "eor": eor,
                            "counter_elites": counter_elites,
                            "summary": summary,
                        }),
                        ChronicleTier::Notable,
                    );
                }
            }
        }
    }
}

impl SimModule for CliodynamicsV1Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "cliodynamics_v1".into(),
            slot: Some("cliodynamics".into()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec!["politics.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "cliodynamics.psi".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "score".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "cliodynamics.eor".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "reform_institutions".into(),
                    summary: "Spend 120 conserved coin to expand guild/council charters (+40% elite positions for 180t, -18 PSI, Reform phase, nudges ideology toward Commons/Open)".into(),
                },
                OrderVerbSpec {
                    verb: "dossier".into(),
                    summary: "Update Theory-of-Mind mental model of a contacted rival (0 decree cost)".into(),
                },
                OrderVerbSpec {
                    verb: "promise".into(),
                    summary: "Log or resolve an explicit diplomatic commitment with a contacted rival (0 decree cost)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        let active_sovereigns: Vec<ActorId> = ctx
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        for aid in active_sovereigns {
            if let Some(st) = compute_actor_cliodynamics(ctx.world, aid, 0, None) {
                ctx.world.cliodynamics.insert(aid, st);
            }
        }
        ensure_contacted_dossiers(ctx.world, 0);
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;

        // Track new skirmishes & evaluate explicit diplomatic promises promptly
        let new_skirmish_pairs = self.scan_new_skirmishes(ctx.world);
        if !ctx.world.first_contacts.is_empty() {
            ensure_contacted_dossiers(ctx.world, tick);
        }
        self.evaluate_diplomatic_promises(ctx.world, tick, &new_skirmish_pairs);

        // Seed on tick 1 and run full Cliodynamics + ToM drift every 24 ticks (blazing fast O(people + regions))
        if tick == 1 || (tick > 0 && tick % 24 == 0) {
            self.update_cliodynamics_periodic(ctx);
            if tick >= 24 {
                self.update_rival_dossiers_periodic(ctx);
            } else {
                ensure_contacted_dossiers(ctx.world, tick);
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "reform_institutions" => {
                let aid = order.actor_id;
                let owned_regions = ctx.world.graph.actor_regions(aid);
                if owned_regions.is_empty() {
                    return Some(OrderOutcome::Rejected {
                        reason: "reform_institutions requires at least one controlled region"
                            .into(),
                    });
                }
                let target_rid = if let Some(req) =
                    order.params.get("region").and_then(|v| v.as_entity())
                {
                    if ctx
                        .world
                        .graph
                        .region_controller
                        .get(&req)
                        .copied()
                        .flatten()
                        != Some(aid)
                    {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "actor {aid} does not control target region {req} for reform_institutions"
                            ),
                        });
                    }
                    req
                } else {
                    ctx.world
                        .graph
                        .actor_capital_region(aid)
                        .unwrap_or(owned_regions[0])
                };

                let treasury = ctx
                    .world
                    .currencies
                    .get(&aid)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if treasury + 1e-6 < REFORM_COST_COIN {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "reform_institutions requires {REFORM_COST_COIN:.0} coin (treasury={treasury:.1})"
                        ),
                    });
                }

                // Strictly conserve 120 coin by recycling it to citizens in target region (or all owned regions)
                let owned_set: BTreeSet<RegionId> = owned_regions.iter().copied().collect();
                let mut recipients: Vec<(u32, usize)> = ctx
                    .world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == target_rid)
                    .map(|(pi, p)| (p.id, pi))
                    .collect();
                if recipients.is_empty() {
                    recipients = ctx
                        .world
                        .people
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.alive && owned_set.contains(&p.region_id))
                        .map(|(pi, p)| (p.id, pi))
                        .collect();
                }
                recipients.sort_by_key(|&(pid, _)| pid);
                let rec_indices: Vec<usize> = recipients.into_iter().map(|(_, pi)| pi).collect();

                let absorbed = distribute_reform_coin_conserved(
                    &mut ctx.world.people,
                    &rec_indices,
                    REFORM_COST_COIN,
                );
                if absorbed > 0.0 {
                    if let Some(curr) = ctx.world.currencies.get_mut(&aid) {
                        curr.treasury_coin = round2((curr.treasury_coin - absorbed).max(0.0));
                    }
                }

                // Gently ease estate unrest in target region
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == target_rid {
                        est.unrest = (est.unrest - 0.04).clamp(0.0, 1.0);
                    }
                }

                // Gently nudge regional ideology toward Commons (negative commons_vs_guild) and Open (negative open_vs_secret)
                if let Some(ideo) = ctx.world.region_ideologies.get_mut(&target_rid) {
                    ideo.profile.commons_vs_guild =
                        ideo.profile.commons_vs_guild.saturating_sub(4).clamp(-100, 100);
                    ideo.profile.open_vs_secret =
                        ideo.profile.open_vs_secret.saturating_sub(4).clamp(-100, 100);
                    ideo.dominant_ethos = ideo.profile.dominant_ethos();
                }

                // Update CliodynamicsState immediately: +40% elite positions, -18 PSI, SecularPhase::Reform
                let prev = ctx.world.cliodynamics.get(&aid).cloned().or_else(|| {
                    compute_actor_cliodynamics(ctx.world, aid, ctx.tick, None)
                });
                let base_psi = prev.as_ref().map(|c| c.political_stress_index).unwrap_or(20.0);
                let mut updated = compute_actor_cliodynamics(ctx.world, aid, ctx.tick, prev.as_ref())
                    .unwrap_or(CliodynamicsState {
                        actor_id: aid,
                        elite_aspirants: 0,
                        elite_positions: 6,
                        elite_overproduction_ratio: 0.2,
                        real_wage_index: 1.0,
                        fiscal_stress: 0.0,
                        political_stress_index: base_psi,
                        counter_elites: 0,
                        secular_phase: SecularPhase::Reform,
                        last_reform_tick: ctx.tick,
                    });
                let owned_workplaces = ctx
                    .world
                    .workplaces
                    .iter()
                    .filter(|wp| owned_set.contains(&wp.region_id))
                    .count() as u32;
                let base_positions =
                    ((owned_regions.len() as u32) * 6 + owned_workplaces / 2).max(6);
                updated.last_reform_tick = ctx.tick;
                updated.elite_positions = ((base_positions as f64) * 1.40).round().max(6.0) as u32;
                updated.elite_overproduction_ratio = round2(
                    (updated.elite_aspirants as f64 / updated.elite_positions.max(1) as f64)
                        .clamp(0.2, 6.0),
                );
                updated.counter_elites = updated
                    .elite_aspirants
                    .saturating_sub(updated.elite_positions);
                updated.political_stress_index = round2((base_psi - 18.0).clamp(0.0, 100.0));
                updated.secular_phase = SecularPhase::Reform;

                let new_psi = updated.political_stress_index;
                let new_pos = updated.elite_positions;
                let new_eor = updated.elite_overproduction_ratio;
                ctx.world.cliodynamics.insert(aid, updated);

                let actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&aid)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| aid.to_string());
                let reg_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&target_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| target_rid.to_string());
                let summary = format!(
                    "{actor_name} enacted institutional reforms in {reg_name} (expanded charters to {new_pos} elite seats, EOR={new_eor:.2}, PSI={new_psi:.1}, phase=Reform)."
                );
                ctx.bus.emit(
                    ctx.tick,
                    "cliodynamics_v1",
                    EventKind::CitizenMilestone,
                    target_rid,
                    vec![aid],
                    serde_json::json!({
                        "milestone": "institutions_reformed",
                        "actor_id": aid,
                        "region": target_rid,
                        "cost_coin": absorbed,
                        "elite_positions": new_pos,
                        "psi": new_psi,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "institutions reformed in {target_rid}: recycled {absorbed:.0}c to citizens, elite_positions={new_pos}, PSI={new_psi:.1}, phase=reform"
                    ),
                })
            }
            "dossier" => {
                let Some(rival) = order.params.get("rival").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "dossier requires 'rival' actor id".into(),
                    });
                };
                let trust = order.params.get("trust").and_then(|v| v.as_f64());
                let hypothesis = order
                    .params
                    .get("hypothesis")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let needs = order.params.get("needs").and_then(|v| match v {
                    FieldValue::List(items) => Some(items.clone()),
                    FieldValue::Text(s) => Some(
                        s.split([',', '|'])
                            .map(|x| x.trim().to_string())
                            .filter(|x| !x.is_empty())
                            .collect(),
                    ),
                    _ => None,
                });
                match apply_dossier_update(
                    ctx.world,
                    order.actor_id,
                    rival,
                    trust,
                    hypothesis,
                    needs,
                    ctx.tick,
                ) {
                    Ok(d) => Some(OrderOutcome::Accepted {
                        note: format!(
                            "dossier updated for {} (trust={:+.2})",
                            d.rival_actor, d.trust_score
                        ),
                    }),
                    Err(reason) => Some(OrderOutcome::Rejected { reason }),
                }
            }
            "promise" => {
                let rival = order.params.get("rival").and_then(|v| v.as_entity());
                let summary = order
                    .params
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string());
                let due_ticks = order
                    .params
                    .get("due_ticks")
                    .and_then(|v| v.as_i64())
                    .filter(|&n| n > 0)
                    .map(|n| n as u64);
                let promise_id = order
                    .params
                    .get("promise_id")
                    .and_then(|v| v.as_i64())
                    .filter(|&n| n > 0)
                    .map(|n| n as u32);
                let status_override = order
                    .params
                    .get("status")
                    .and_then(|v| v.as_str())
                    .and_then(PromiseStatus::parse);
                match apply_promise_action(
                    ctx.world,
                    order.actor_id,
                    rival,
                    summary,
                    due_ticks,
                    promise_id,
                    status_override,
                    ctx.tick,
                ) {
                    Ok(p) => Some(OrderOutcome::Accepted {
                        note: format!(
                            "promise#{} {}->{} [{}] due t{}",
                            p.id,
                            p.promisor,
                            p.promisee,
                            p.status.code(),
                            p.due_tick
                        ),
                    }),
                    Err(reason) => Some(OrderOutcome::Rejected { reason }),
                }
            }
            _ => None,
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let entries: Vec<(ActorId, f64, f64, &'static str, u32)> = world
            .cliodynamics
            .values()
            .map(|c| {
                (
                    c.actor_id,
                    c.political_stress_index,
                    c.elite_overproduction_ratio,
                    c.secular_phase.code(),
                    c.counter_elites,
                )
            })
            .collect();
        for (aid, psi, eor, phase, counter_elites) in entries {
            world
                .truth
                .set_measured(aid, "cliodynamics.psi", FieldValue::Float(psi));
            world
                .truth
                .set_measured(aid, "cliodynamics.eor", FieldValue::Float(eor));
            world.truth.set_measured(
                aid,
                "cliodynamics.phase",
                FieldValue::Text(phase.to_string()),
            );
            world.truth.set_measured(
                aid,
                "cliodynamics.counter_elites",
                FieldValue::Int(counter_elites as i64),
            );
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        let parsed: Self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        *self = parsed;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{LegendsConfig, LegendsGenerator, SimEngine};

    fn total_world_coin(world: &WorldState) -> f64 {
        let treasuries: f64 = world.currencies.values().map(|c| c.treasury_coin).sum();
        let savings: f64 = world.people.iter().map(|p| p.coin_savings).sum();
        let exchange_reserves: f64 = world
            .exchange_houses
            .values()
            .map(|h| h.reserve_coin)
            .sum();
        round2(treasuries + savings + exchange_reserves + world.futures_escrow_coin)
    }

    #[test]
    fn cliodynamics_computes_elite_overproduction_psi_and_reform_relief() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("clio_sdt_test", 30301, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let aid = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let owned_regs = engine.world.graph.actor_regions(aid);
        let owned_set: BTreeSet<RegionId> = owned_regs.iter().copied().collect();

        engine.step_n(1);
        let initial = engine
            .world
            .cliodynamics
            .get(&aid)
            .expect("expected cliodynamics seeded on tick 1")
            .clone();
        assert!(initial.elite_positions >= 6);

        // Induce severe elite overproduction, fiscal stress, and estate unrest
        let mut template_person: Option<Person> = None;
        let mut boosted = 0usize;
        for p in &mut engine.world.people {
            if p.alive && owned_set.contains(&p.region_id) {
                p.coin_savings = 220.0;
                p.skill = 80;
                if template_person.is_none() {
                    template_person = Some(p.clone());
                }
                boosted += 1;
            }
        }
        assert!(boosted >= 5, "expected owned living citizens");
        let target_aspirants = (initial.elite_positions as usize).saturating_mul(3).max(24);
        if let Some(tpl) = template_person {
            while boosted < target_aspirants {
                let mut clone = tpl.clone();
                let next_id = engine.world.next_person_id.max(
                    engine
                        .world
                        .people
                        .iter()
                        .map(|p| p.id)
                        .max()
                        .unwrap_or(0)
                        + 1,
                );
                clone.id = next_id;
                engine.world.next_person_id = next_id + 1;
                engine.world.people.push(clone);
                boosted += 1;
            }
        }
        if let Some(curr) = engine.world.currencies.get_mut(&aid) {
            curr.treasury_coin = 25.0;
        }
        for &rid in &owned_regs {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        for est in engine.world.graph.estates.values_mut() {
            if owned_set.contains(&est.region_id) {
                est.unrest = 0.72;
            }
        }

        // Step to tick 48 (crossing ticks 24 and 48) so EMA PSI reaches Crisis and emits counter_elite_crisis
        engine.step_n(47);
        let crisis = engine
            .world
            .cliodynamics
            .get(&aid)
            .expect("expected cliodynamics state")
            .clone();
        assert!(
            crisis.elite_overproduction_ratio > 1.25,
            "expected elite overproduction ratio > 1.25, got {}",
            crisis.elite_overproduction_ratio
        );
        assert!(crisis.counter_elites > 0, "expected positive counter_elites");
        assert!(
            crisis.political_stress_index >= 60.0,
            "expected Crisis PSI >= 60.0, got {}",
            crisis.political_stress_index
        );
        assert_eq!(crisis.secular_phase, SecularPhase::Crisis);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["milestone"] == "counter_elite_crisis"
                    && e.secondary_entities.contains(&aid)
            }),
            "expected Notable counter_elite_crisis CitizenMilestone event"
        );

        // Fund treasury enough for institutional reform and verify strict coin conservation + PSI relief
        if let Some(curr) = engine.world.currencies.get_mut(&aid) {
            curr.treasury_coin = 220.0;
        }
        let coin_before = total_world_coin(&engine.world);
        let psi_before = crisis.political_stress_index;
        let pos_before = crisis.elite_positions;
        let cap_rid = engine
            .world
            .graph
            .actor_capital_region(aid)
            .unwrap_or(owned_regs[0]);

        let mut params = BTreeMap::new();
        params.insert("region".into(), FieldValue::Entity(cap_rid));
        engine.submit_order(aid, "reform_institutions", params);
        // Tick 49: executes reform_institutions cleanly without periodic tax/interest ticks
        engine.step_n(1);

        let coin_after = total_world_coin(&engine.world);
        assert!(
            (coin_after - coin_before).abs() < 0.05,
            "expected reform_institutions to conserve total world coin ({coin_before:.2} -> {coin_after:.2})"
        );
        let reformed = engine
            .world
            .cliodynamics
            .get(&aid)
            .expect("expected cliodynamics after reform");
        assert_eq!(reformed.secular_phase, SecularPhase::Reform);
        assert!(
            reformed.elite_positions > pos_before,
            "expected +40% elite positions ({pos_before} -> {})",
            reformed.elite_positions
        );
        assert!(
            reformed.political_stress_index <= psi_before - 17.5,
            "expected PSI relief of ~18 ({psi_before:.1} -> {:.1})",
            reformed.political_stress_index
        );
    }

    #[test]
    fn tom_dossier_and_promise_tracking_updates_trust_on_betrayal() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("tom_dossier_test", 30302, &cfg);
        let mut engine = SimEngine::new(w, b, crate::default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let cap_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Establish First Contact so ToM dossiers & promises are permitted
        engine.world.record_first_contact(
            actor_a,
            actor_b,
            0,
            128,
            128,
            cap_b,
            "Test contact".into(),
        );

        // 1. Actor A updates its explicit ToM mental model of Actor B
        let mut dos_params = BTreeMap::new();
        dos_params.insert("rival".into(), FieldValue::Entity(actor_b));
        dos_params.insert("trust".into(), FieldValue::Float(0.40));
        dos_params.insert(
            "hypothesis".into(),
            FieldValue::Text("wants copper corridor".into()),
        );
        dos_params.insert("needs".into(), FieldValue::Text("copper,grain".into()));
        engine.submit_order(actor_a, "dossier", dos_params);
        engine.step_n(1);

        let key = dossier_key(actor_a, actor_b);
        let d0 = engine
            .world
            .rival_dossiers
            .get(&key)
            .expect("expected dossier for contacted rival")
            .clone();
        assert!((d0.trust_score - 0.40).abs() < 1e-6);
        assert_eq!(d0.strategic_hypothesis, "wants copper corridor");
        assert_eq!(d0.inferred_needs, vec!["copper", "grain"]);

        // 2. Actor B logs an explicit diplomatic promise to Actor A
        let mut prom_params = BTreeMap::new();
        prom_params.insert("rival".into(), FieldValue::Entity(actor_a));
        prom_params.insert(
            "summary".into(),
            FieldValue::Text("open trade and no embargoes".into()),
        );
        prom_params.insert("due_ticks".into(), FieldValue::Int(60));
        engine.submit_order(actor_b, "promise", prom_params);
        engine.step_n(1);

        assert_eq!(engine.world.diplomatic_promises.len(), 1);
        assert_eq!(engine.world.diplomatic_promises[0].status, PromiseStatus::Open);

        // 3. Actor B betrays Actor A with an embargo -> auto-breaks promise & drops trust by -0.30
        engine
            .world
            .trade_policies
            .entry(actor_b)
            .or_default()
            .embargo_all
            .insert(actor_a);
        engine.step_n(1);

        assert_eq!(
            engine.world.diplomatic_promises[0].status,
            PromiseStatus::Broken,
            "expected embargo by promisor to auto-flag promise as Broken"
        );
        let d1 = &engine.world.rival_dossiers[&key];
        assert_eq!(d1.promises_broken, 1);
        assert!(
            (d1.trust_score - 0.10).abs() < 0.01,
            "expected trust_score to drop by -0.30 from 0.40 to 0.10, got {}",
            d1.trust_score
        );

        // Verify JSON serialization succeeds cleanly with string-keyed rival_dossiers & cliodynamics
        let json = serde_json::to_string(&engine.world)
            .expect("WorldState with rival_dossiers and cliodynamics must serialize to JSON");
        assert!(json.contains("rival_dossiers"));
        assert!(json.contains("cliodynamics"));
    }
}
