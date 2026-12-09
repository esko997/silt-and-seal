use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::{OrderOutcomeRecord, WorldState};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::Duration;

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer "))
}

async fn auth_actor(state: &AppState, headers: &HeaderMap) -> Result<ActorId, (StatusCode, Json<ApiErrorBody>)> {
    let Some(tok) = bearer_token(headers) else {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "unauthorized".into(),
                message: "missing Authorization: Bearer <token>".into(),
            }),
        ));
    };
    let rt = state.inner.read().await;
    rt.token_to_actor.get(tok).copied().ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "unauthorized".into(),
                message: "invalid actor token".into(),
            }),
        )
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct ActorStatusExtended {
    #[serde(flatten)]
    pub base: ActorStatusResponse,
    pub treasury_coin: f64,
    pub fx_vs_salvage: f64,
    pub recent_order_outcomes: Vec<OrderOutcomeRecord>,
    pub advisories: Vec<String>,
}

fn actor_name_of(w: &WorldState, aid: ActorId) -> String {
    w.graph
        .actors
        .get(&aid)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| aid.to_string())
}

fn region_name_of(w: &WorldState, rid: RegionId) -> String {
    w.graph
        .regions
        .get(&rid)
        .map(|r| r.name.clone())
        .unwrap_or_else(|| rid.to_string())
}

fn clean_zero(v: f64) -> f64 {
    if v.abs() < 0.005 { 0.0 } else { v }
}

fn actor_has_readable_bp_codex(
    w: &WorldState,
    own_sites: &BTreeSet<SiteId>,
    bp: &TechBlueprint,
) -> bool {
    let direct_key = format!("codex_tech_{}", bp.code);
    let stolen_key = format!("stolen_codex_tech_{}", bp.code);
    let licensed_key = format!("licensed_codex_tech_{}", bp.code);
    let bp_tag = format!("BLUEPRINT #{}", bp.id);
    w.graph.archives.values().any(|a| {
        if !own_sites.contains(&a.site_id) {
            return false;
        }
        [direct_key.as_str(), stolen_key.as_str(), licensed_key.as_str()]
            .iter()
            .any(|k| {
                a.entries
                    .get(*k)
                    .map(|e| e.kind == EntryKind::CodexChip && e.clarity >= 0.55)
                    .unwrap_or(false)
            })
            || a.entries
                .values()
                .any(|e| e.kind == EntryKind::CodexChip && e.clarity >= 0.55 && e.body.contains(&bp_tag))
    })
}

fn compute_actor_advisories(w: &WorldState, aid: ActorId) -> Vec<String> {
    let mut adv: Vec<String> = Vec::new();
    let own_regions = w.graph.actor_regions(aid);
    let own_set: BTreeSet<RegionId> = own_regions.iter().copied().collect();

    // 0a. Active Settlement Sieges involving this actor
    for sg in &w.active_sieges {
        if own_set.contains(&sg.region_id)
            || sg.defender_actor_id == Some(aid)
            || sg.attacker_actor_id == aid
        {
            let rname = region_name_of(w, sg.region_id);
            if sg.attacker_actor_id == aid {
                adv.push(format!(
                    "ACTIVE SIEGE (attacking): your levy #{} besieging {} ({}) {}/{}t",
                    sg.levy_id, rname, sg.region_id, sg.ticks, sg.required_ticks
                ));
            } else {
                adv.push(format!(
                    "UNDER SIEGE: {} ({}) besieged by {} ({}) levy #{} ({}/{}t) — dispatch defending levy!",
                    rname,
                    sg.region_id,
                    actor_name_of(w, sg.attacker_actor_id),
                    sg.attacker_actor_id,
                    sg.levy_id,
                    sg.ticks,
                    sg.required_ticks
                ));
            }
        }
    }

    // 0b. Demographic collapse timers on owned settlements
    for &rid in &own_regions {
        if let Some(&cticks) = w.settlement_collapse_ticks.get(&rid) {
            if cticks > 0 {
                adv.push(format!(
                    "COLLAPSE RISK in {} ({rid}): {cticks}/120t before abandonment into ruins",
                    region_name_of(w, rid)
                ));
            }
        }
    }

    // 0c. Power grid brownouts (gen - loss < use)
    for &rid in &own_regions {
        if let Some(g) = w.power_grids.get(&rid) {
            let net_w = g.generated_watts.saturating_sub(g.line_loss_watts);
            if net_w < g.consumed_watts {
                adv.push(format!(
                    "POWER BROWNOUT in {} ({rid}): net {net_w}W < use {}W (gen={}W, loss={}W)",
                    region_name_of(w, rid),
                    g.consumed_watts,
                    g.generated_watts,
                    g.line_loss_watts
                ));
            }
        }
    }

    // 0d. Water-rights grievances (upstream effluent or river drain)
    for &rid in &own_regions {
        let has_ideo_grievance = w
            .region_ideologies
            .get(&rid)
            .map(|id| id.drift_summary.contains("water-rights"))
            .unwrap_or(false);
        if let Some(rm) = w.region_river_metrics.get(&rid) {
            if has_ideo_grievance || rm.effluent >= 0.35 || rm.water_flow < 0.65 {
                adv.push(format!(
                    "WATER-RIGHTS GRIEVANCE in {} ({rid}) on {}: flow={:.2} eff={:.2}",
                    region_name_of(w, rid),
                    rm.river_name,
                    rm.water_flow,
                    rm.effluent
                ));
            }
        } else if has_ideo_grievance {
            adv.push(format!(
                "WATER-RIGHTS GRIEVANCE in {} ({rid})",
                region_name_of(w, rid)
            ));
        }
    }

    // 1. Active BorderDisputes involving this actor
    let mut dispute_adv_count = 0usize;
    for d in &w.border_disputes {
        if d.actor_a != aid && d.actor_b != aid {
            continue;
        }
        let (own_claim, rival_claim, rival) = if d.actor_a == aid {
            (d.claim_a_id, d.claim_b_id, d.actor_b)
        } else {
            (d.claim_b_id, d.claim_a_id, d.actor_a)
        };
        let age = w.tick.saturating_sub(d.opened_tick);
        let rname = actor_name_of(w, rival);
        let esc = if age >= 12 { " [HARASSMENT/ESCALATING]" } else { "" };
        adv.push(format!(
            "BORDER DISPUTE #{}: own claim #{} vs {} ({}) claim #{} at ({},{}) overlap={}t tension=+{} age={}t{} — resolve via ! raise_levy, ! renounce_claim({}), or diplomacy",
            d.id, own_claim, rname, rival, rival_claim, d.x, d.y, d.overlap_tiles, d.tension_bonus, age, esc, own_claim
        ));
        dispute_adv_count += 1;
        if dispute_adv_count >= 3 {
            break;
        }
    }

    // 2. Depleted or low local seams eligible for deep prospecting
    let mut low_seams: Vec<(u32, String, &'static str, u32, u8, Option<RegionId>)> = w
        .worldmap
        .seams
        .iter()
        .filter(|s| {
            s.richness_total <= 400
                && s.deep_prospects < 3
                && (s.claimed_by_actor == Some(aid)
                    || s.nearest_region.map(|r| own_set.contains(&r)).unwrap_or(false))
        })
        .map(|s| {
            (
                s.id,
                s.name.clone(),
                s.kind_name(),
                s.richness_total,
                s.deep_prospects,
                s.claimed_region.or(s.nearest_region),
            )
        })
        .collect();
    low_seams.sort_by_key(|x| (x.3, x.0));
    for (sid, sname, skind, rich, depth, rid_opt) in low_seams.into_iter().take(2) {
        let rtag = rid_opt
            .map(|r| format!(" in {r}"))
            .unwrap_or_default();
        let hint = rid_opt
            .map(|r| format!(" — run ! prospect({r})"))
            .unwrap_or_default();
        adv.push(format!(
            "LOW SEAM #{sid} ({sname}, {skind}{rtag}): richness={rich}, depth={depth}/3{hint}"
        ));
    }

    // 3. Stalled or striking workplaces in owned regions
    let mut stall_notes: Vec<String> = Vec::new();
    for &rid in &own_regions {
        let rname = region_name_of(w, rid);
        for wp in &w.workplaces {
            if wp.region_id == rid && wp.striking_until_tick > w.tick {
                stall_notes.push(format!(
                    "STRIKE in {rname} ({rid}): {} halted until t{}",
                    wp.name, wp.striking_until_tick
                ));
            }
        }
        if let Some(inv) = w.region_inventories.get(&rid) {
            for note in &inv.stalled_workplaces {
                if !note.contains("ON STRIKE") {
                    stall_notes.push(format!("STALL in {rname} ({rid}): {note}"));
                }
            }
        }
    }
    for note in stall_notes.into_iter().take(2) {
        adv.push(note);
    }

    // 4. Liquidity surplus vs cash-tight contacted partners OR low own cash with mintable metal
    if let Some(own_cur) = w.currencies.get(&aid) {
        if own_cur.treasury_coin >= 350.0 {
            let mut tight_rivals: Vec<(f64, ActorId)> = w
                .currencies
                .iter()
                .filter(|(other, oc)| {
                    let other = **other;
                    other != aid
                        && oc.treasury_coin < 250.0
                        && w.actor_knows_actor(aid, other)
                        && w.graph
                            .actors
                            .get(&other)
                            .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                            .unwrap_or(false)
                })
                .map(|(&other, oc)| (oc.treasury_coin, other))
                .collect();
            tight_rivals.sort_by(|a, b| {
                a.0.partial_cmp(&b.0)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.1.cmp(&b.1))
            });
            if let Some((rcoin, rival)) = tight_rivals.first().copied() {
                adv.push(format!(
                    "LIQUIDITY GAP: you hold {:.0}c while {} ({}) holds {:.0}c — consider ! extend_credit({}, 300, 0.06)",
                    own_cur.treasury_coin,
                    actor_name_of(w, rival),
                    rival,
                    rcoin,
                    rival
                ));
            }
        } else if own_cur.treasury_coin < 120.0 {
            const MINTABLES: [CommodityKind; 4] = [
                CommodityKind::SalvageAlloy,
                CommodityKind::CopperWire,
                CommodityKind::CopperOre,
                CommodityKind::IronIngot,
            ];
            'mint_scan: for &rid in &own_regions {
                if let Some(inv) = w.region_inventories.get(&rid) {
                    for &m in &MINTABLES {
                        let qty = inv.get(m);
                        if qty >= 4 {
                            adv.push(format!(
                                "LOW TREASURY ({:.0}c): {rid} has {} {} — run ! mint_coin({rid}, {}, 4)",
                                own_cur.treasury_coin,
                                qty,
                                m.code(),
                                m.code()
                            ));
                            break 'mint_scan;
                        }
                    }
                }
            }
        }
    }

    // 5. Unread diplomatic couriers
    let unread = w
        .ledgers
        .get(&aid)
        .map(|l| l.courier_inbox.iter().filter(|c| !c.read).count())
        .unwrap_or(0);
    if unread > 0 {
        adv.push(format!(
            "UNREAD COURIERS: {unread} diplomatic letter(s) awaiting reply (see Section 3)"
        ));
    }

    // 6. Uncontacted realm with no active scouts
    let contacted_rivals = w
        .graph
        .actors
        .values()
        .filter(|a| {
            a.id != aid
                && a.active
                && a.actor_kind == ActorKind::Sovereign
                && w.actor_knows_actor(aid, a.id)
        })
        .count();
    let active_scouts = w
        .scout_parties
        .iter()
        .filter(|s| s.actor_id == aid && s.status == "exploring")
        .count();
    if contacted_rivals == 0 && active_scouts == 0 {
        if let Some(&cap) = own_regions.first() {
            adv.push(format!(
                "ISOLATED REALM: 0 contacted rivals and 0 active scouts — dispatch ! scout({cap}, center)"
            ));
        }
    }

    // 7. Cliodynamics Political Stress Crisis (Turchin SDT)
    if let Some(clio) = w.cliodynamics.get(&aid) {
        if clio.secular_phase == SecularPhase::Crisis || clio.political_stress_index >= 60.0 {
            adv.push(format!(
                "POLITICAL STRESS CRISIS: PSI={:.1}/100 ({}, EOR={:.2}, counter_elites={}) — consider ! reform_institutions",
                clio.political_stress_index,
                clio.secular_phase.label(),
                clio.elite_overproduction_ratio,
                clio.counter_elites
            ));
        }
    }

    adv.truncate(10);
    adv
}

pub async fn get_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ActorStatusExtended>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let actor = w.graph.actors.get(&aid).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: "actor not found".into(),
            }),
        )
    })?;

    let controlled_regions = w.graph.actor_regions(aid);
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();
    let mut archive_entries_used = 0usize;
    let mut archive_slots_total = 0usize;
    for arc in w.graph.archives.values() {
        if own_sites.contains(&arc.site_id) {
            archive_entries_used += arc.entries.len();
            archive_slots_total += arc.capacity_slots as usize;
        }
    }

    let ledger = w.ledgers.get(&aid);
    let unread_couriers = ledger
        .map(|l| l.courier_inbox.iter().filter(|c| !c.read).count())
        .unwrap_or(0);
    let alerts = ledger
        .map(|l| l.pending_alerts.iter().rev().take(12).cloned().collect())
        .unwrap_or_default();
    let contradictions = ledger
        .map(|l| l.contradictions.iter().rev().take(10).cloned().collect())
        .unwrap_or_default();
    let recent_experiments = ledger
        .map(|l| l.experiment_log.iter().rev().take(8).cloned().collect())
        .unwrap_or_default();
    let recent_order_outcomes = ledger
        .map(|l| l.recent_order_outcomes.iter().rev().take(8).cloned().collect())
        .unwrap_or_default();

    let tracker = rt.wake_trackers.get(&aid);
    let decree_used = tracker.map(|t| t.decrees_used_season).unwrap_or(0);
    let decree_limit = rt.decree_limit_for_actor(aid);
    let cur = w.currencies.get(&aid);
    let treasury_coin = cur.map(|c| c.treasury_coin).unwrap_or(0.0);
    let fx_vs_salvage = cur.map(|c| c.fx_vs_salvage).unwrap_or(1.0);
    let advisories = compute_actor_advisories(w, aid);

    Ok(Json(ActorStatusExtended {
        base: ActorStatusResponse {
            world_id: w.world_id.clone(),
            tick: w.tick,
            season: w.season(),
            paused: rt.paused,
            actor_id: aid,
            actor_name: actor.name.clone(),
            actor_kind: actor.actor_kind,
            active: actor.active,
            controlled_regions,
            decree_used_this_season: decree_used,
            decree_limit_per_season: decree_limit,
            bureaucratic_load: w.policies.get(&aid).map(|v| v.len()).unwrap_or(0),
            bureaucratic_capacity: w.bureaucratic_capacity(aid),
            unread_couriers,
            archive_entries_used,
            archive_slots_total,
            alerts,
            contradictions,
            recent_experiments,
            agenda: w.actor_agendas.get(&aid).cloned(),
        },
        treasury_coin,
        fx_vs_salvage,
        recent_order_outcomes,
        advisories,
    }))
}

/// Section-budgeted Markdown/TSV strategic brief (~3,500–5,500 chars) for AI sovereigns.
/// Guarantees Realm/Treasury, Advisories/Order Outcomes, Unread Couriers/Contacts,
/// Regions/Ecology/Key Goods, and Frontier/Tech/War are ALWAYS visible and never truncated.
pub async fn get_brief(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<String, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let actor = w.graph.actors.get(&aid).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: "actor not found".into(),
            }),
        )
    })?;

    let ledger = w.ledgers.get(&aid);
    let own_regions = w.graph.actor_regions(aid);
    let own_set: BTreeSet<RegionId> = own_regions.iter().copied().collect();
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();
    let decree_used = rt
        .wake_trackers
        .get(&aid)
        .map(|t| t.decrees_used_season)
        .unwrap_or(0);
    let decree_limit = rt.decree_limit_for_actor(aid);
    let pol_load = w.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
    let pol_cap = w.bureaucratic_capacity(aid);

    // Archive summary (slots + newest 3 prose entries, excluding CodexChips)
    let mut arc_used = 0usize;
    let mut arc_cap = 0usize;
    let mut recent_arc: Vec<(u64, String, String)> = Vec::new();
    for arc in w.graph.archives.values() {
        if own_sites.contains(&arc.site_id) {
            arc_used += arc.entries.len();
            arc_cap += arc.capacity_slots as usize;
            for e in arc.entries.values() {
                if e.kind == EntryKind::CodexChip {
                    continue;
                }
                recent_arc.push((e.authored_tick, e.entry_id.clone(), e.title.clone()));
            }
        }
    }
    recent_arc.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let newest_arc: Vec<String> = recent_arc
        .into_iter()
        .take(3)
        .map(|(t, id, title)| format!("{id} (t{t}: {})", title.chars().take(28).collect::<String>()))
        .collect();

    let mut out = String::with_capacity(4800);

    // -----------------------------------------------------------------------
    // 1. REALM & TREASURY
    // -----------------------------------------------------------------------
    let reserve_str = match w.reserve_currency_actor {
        Some(r) if r == aid => "YOU (global reserve)".to_string(),
        Some(r) if w.actor_knows_actor(aid, r) => format!("{} ({r})", actor_name_of(w, r)),
        Some(_) => "uncontacted realm".to_string(),
        None => "none".to_string(),
    };
    let _ = writeln!(out, "## 1. REALM & TREASURY");
    let _ = writeln!(
        out,
        "Actor: {} ({aid}, {:?}) | Tick: {} | Season: {:?} | Decrees: {}/{} ({} left) | Policies: {}/{} | Reserve Currency: {}",
        actor.name,
        actor.actor_kind,
        w.tick,
        w.season(),
        decree_used,
        decree_limit,
        decree_limit.saturating_sub(decree_used),
        pol_load,
        pol_cap,
        reserve_str
    );
    if let Some(cur) = w.currencies.get(&aid) {
        let debt_total: f64 = clean_zero(
            w.debts
                .iter()
                .filter(|d| d.debtor_actor_id == aid && !d.defaulted)
                .map(|d| d.principal)
                .sum(),
        );
        let frozen_note = if cur.credit_frozen_until > w.tick {
            format!(" | CREDIT_FROZEN_UNTIL=t{}", cur.credit_frozen_until)
        } else {
            String::new()
        };
        let _ = writeln!(
            out,
            "Treasury ({}): coin={:.1} fx={:.2} inf={:.1}% purity={:.0}% salvage_reserves={:.1} debt={:.1}{}",
            cur.code,
            clean_zero(cur.treasury_coin),
            cur.fx_vs_salvage,
            clean_zero(cur.inflation_rate * 100.0),
            cur.purity * 100.0,
            clean_zero(cur.salvage_reserves),
            debt_total,
            frozen_note
        );
    }
    if let Some(clio) = w.cliodynamics.get(&aid) {
        let _ = writeln!(
            out,
            "Cliodynamics (SDT): phase={} | PSI={:.1}/100 | EOR={:.2} (aspirants={}, positions={}, counter_elites={}) | real_wage={:.2} | fiscal_stress={:.2}",
            clio.secular_phase.label(),
            clio.political_stress_index,
            clio.elite_overproduction_ratio,
            clio.elite_aspirants,
            clio.elite_positions,
            clio.counter_elites,
            clio.real_wage_index,
            clio.fiscal_stress
        );
    }
    let _ = writeln!(
        out,
        "Archives: {}/{} slots | newest: {}",
        arc_used,
        arc_cap,
        if newest_arc.is_empty() {
            "none".to_string()
        } else {
            newest_arc.join("; ")
        }
    );
    if let Some(ag) = w.actor_agendas.get(&aid) {
        let _ = writeln!(
            out,
            "Agenda (t{}): doing={} | why={} | next={}",
            ag.updated_tick, ag.doing, ag.why, ag.next
        );
    }
    let contacted_sovereigns: Vec<ActorId> = w
        .graph
        .actors
        .values()
        .filter(|a| {
            a.id != aid
                && a.active
                && matches!(a.actor_kind, ActorKind::Sovereign | ActorKind::Exile)
                && w.actor_knows_actor(aid, a.id)
        })
        .map(|a| a.id)
        .collect();
    if !contacted_sovereigns.is_empty() {
        let mut rival_cur_parts = Vec::new();
        for &rid_a in &contacted_sovereigns {
            if let Some(rc) = w.currencies.get(&rid_a) {
                let res_tag = if w.reserve_currency_actor == Some(rid_a) {
                    " [RESERVE]"
                } else {
                    ""
                };
                let exile_tag = if w
                    .graph
                    .actors
                    .get(&rid_a)
                    .map(|a| a.actor_kind == ActorKind::Exile)
                    .unwrap_or(false)
                {
                    " [EXILE]"
                } else {
                    ""
                };
                rival_cur_parts.push(format!(
                    "{} ({rid_a}){exile_tag}: coin={:.0} fx={:.2} inf={:.1}%{}",
                    actor_name_of(w, rid_a),
                    clean_zero(rc.treasury_coin),
                    rc.fx_vs_salvage,
                    clean_zero(rc.inflation_rate * 100.0),
                    res_tag
                ));
            }
        }
        if !rival_cur_parts.is_empty() {
            let _ = writeln!(out, "Contacted Rivals Treasury: {}", rival_cur_parts.join(" | "));
        }
    }

    // -----------------------------------------------------------------------
    // 2. URGENT ADVISORIES & RECENT ORDER OUTCOMES
    // -----------------------------------------------------------------------
    let _ = writeln!(out, "\n## 2. URGENT ADVISORIES & RECENT ORDER OUTCOMES");
    let advisories = compute_actor_advisories(w, aid);
    if advisories.is_empty() {
        let _ = writeln!(out, "- No urgent advisories.");
    } else {
        for line in &advisories {
            let _ = writeln!(out, "- {line}");
        }
    }
    if let Some(l) = ledger {
        let outcomes: Vec<&OrderOutcomeRecord> =
            l.recent_order_outcomes.iter().rev().take(5).collect();
        if !outcomes.is_empty() {
            let _ = writeln!(out, "Recent Order Outcomes:");
            for rec in outcomes {
                let st = if rec.accepted { "OK" } else { "REJECTED" };
                let reason_clean: String = rec
                    .reason
                    .replace(['\r', '\n'], " ")
                    .chars()
                    .take(140)
                    .collect();
                let _ = writeln!(out, "- t{} {} -> {}: {}", rec.tick, rec.verb, st, reason_clean);
            }
        }
        let recent_alerts: Vec<&WakeAlert> = l
            .pending_alerts
            .iter()
            .rev()
            .filter(|a| w.tick.saturating_sub(a.tick) <= 20 && a.tag != "order_rejected")
            .take(4)
            .collect();
        if !recent_alerts.is_empty() {
            let _ = writeln!(out, "Recent Alerts:");
            for a in recent_alerts {
                let det: String = a
                    .detail
                    .replace(['\r', '\n'], " ")
                    .chars()
                    .take(120)
                    .collect();
                let _ = writeln!(out, "- [t{} {:?} {}] {}", a.tick, a.severity, a.tag, det);
            }
        }
    }

    // -----------------------------------------------------------------------
    // 3. UNREAD DIPLOMATIC COURIERS & CONTACTS
    // -----------------------------------------------------------------------
    let _ = writeln!(out, "\n## 3. UNREAD DIPLOMATIC COURIERS & CONTACTS");
    let unread_letters: Vec<&DeliveredCourier> = ledger
        .map(|l| {
            l.courier_inbox
                .iter()
                .rev()
                .filter(|c| !c.read)
                .take(6)
                .collect()
        })
        .unwrap_or_default();
    if unread_letters.is_empty() {
        let _ = writeln!(out, "Unread Couriers: none");
    } else {
        for c in unread_letters {
            let sender = c.payload.claimed_sender;
            let subj: String = c
                .payload
                .subject
                .replace(['\r', '\n'], " ")
                .chars()
                .take(64)
                .collect();
            let body: String = c
                .payload
                .body
                .replace(['\r', '\n'], " ")
                .chars()
                .take(200)
                .collect();
            let _ = writeln!(
                out,
                "- {} from {} ({sender}) t{} [{:?}] \"{}\" :: {}",
                c.courier_id,
                actor_name_of(w, sender),
                c.delivered_tick,
                c.payload.seal_integrity,
                subj,
                body
            );
        }
    }
    if contacted_sovereigns.is_empty() {
        let _ = writeln!(
            out,
            "Contacts: none yet (send ! scout to discover rivals and enable diplomacy/trade)"
        );
    } else {
        for &other in &contacted_sovereigns {
            let other_known_regs: Vec<RegionId> = w
                .graph
                .actor_regions(other)
                .into_iter()
                .filter(|&r| w.actor_knows_region(aid, r))
                .collect();
            let has_corridor = own_regions.iter().any(|&a_r| {
                other_known_regs.iter().any(|&b_r| {
                    w.built_corridors.contains(&(a_r, b_r))
                        || w.built_corridors.contains(&(b_r, a_r))
                })
            });
            let reg_list: Vec<String> = other_known_regs
                .iter()
                .take(4)
                .map(|&r| format!("{r}:{}", region_name_of(w, r)))
                .collect();
            let exile_tag = if w
                .graph
                .actors
                .get(&other)
                .map(|a| a.actor_kind == ActorKind::Exile)
                .unwrap_or(false)
            {
                " [EXILE]"
            } else {
                ""
            };
            let _ = writeln!(
                out,
                "- Contact {} ({other}){exile_tag}: corridor={} | known_regions=[{}]",
                actor_name_of(w, other),
                if has_corridor { "BUILT" } else { "NONE (use ! build_corridor)" },
                reg_list.join(", ")
            );
        }
    }
    let mut own_dossiers: Vec<&RivalDossier> = w
        .rival_dossiers
        .values()
        .filter(|d| {
            d.owner_actor == aid && d.rival_actor != aid && w.actor_knows_actor(aid, d.rival_actor)
        })
        .collect();
    own_dossiers.sort_by_key(|d| d.rival_actor);
    if !own_dossiers.is_empty() {
        let _ = writeln!(out, "Rival ToM Dossiers (@tom):");
        for d in own_dossiers.into_iter().take(6) {
            let needs = if d.inferred_needs.is_empty() {
                "-".to_string()
            } else {
                d.inferred_needs
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(",")
            };
            let hyp: String = if d.strategic_hypothesis.is_empty() {
                "-".to_string()
            } else {
                d.strategic_hypothesis
                    .replace(['\r', '\n'], " ")
                    .chars()
                    .take(72)
                    .collect()
            };
            let _ = writeln!(
                out,
                "- {} ({}): trust={:+.2} kept={} broken={} lies={} needs=[{}] hyp=\"{}\"",
                actor_name_of(w, d.rival_actor),
                d.rival_actor,
                d.trust_score,
                d.promises_kept,
                d.promises_broken,
                d.suspected_lies,
                needs,
                hyp
            );
        }
    }
    let open_promises: Vec<&DiplomaticPromise> = w
        .diplomatic_promises
        .iter()
        .filter(|p| p.status == PromiseStatus::Open && (p.promisor == aid || p.promisee == aid))
        .take(5)
        .collect();
    if !open_promises.is_empty() {
        let parts: Vec<String> = open_promises
            .into_iter()
            .map(|p| {
                let dir = if p.promisor == aid {
                    format!("to {}", p.promisee)
                } else {
                    format!("from {}", p.promisor)
                };
                let sum: String = p
                    .summary
                    .replace(['\r', '\n'], " ")
                    .chars()
                    .take(48)
                    .collect();
                format!("#{} ({dir}, due t{}): \"{sum}\"", p.id, p.due_tick)
            })
            .collect();
        let _ = writeln!(out, "Open Diplomatic Promises: {}", parts.join(" | "));
    }

    // -----------------------------------------------------------------------
    // 4. REGIONS, ECOLOGY & KEY GOODS
    // -----------------------------------------------------------------------
    let _ = writeln!(out, "\n## 4. REGIONS, ECOLOGY & KEY GOODS");
    const KEY_GOODS: [CommodityKind; 11] = [
        CommodityKind::Grain,
        CommodityKind::Bread,
        CommodityKind::Timber,
        CommodityKind::Stone,
        CommodityKind::IronIngot,
        CommodityKind::CopperOre,
        CommodityKind::Coal,
        CommodityKind::CrudeOil,
        CommodityKind::RefinedFuel,
        CommodityKind::SalvageAlloy,
        CommodityKind::Tools,
    ];
    for &rid in &own_regions {
        let rname = region_name_of(w, rid);
        let bel = ledger.and_then(|l| l.entities.get(&rid));
        let food_d = bel
            .and_then(|b| b.fields.get("reported_food_days"))
            .and_then(|r| r.value.as_i64())
            .map(|v| v.to_string())
            .unwrap_or_else(|| "?".into());
        let unr = bel
            .and_then(|b| b.fields.get("unrest"))
            .and_then(|r| r.value.as_f64())
            .map(|v| format!("{v:.2}"))
            .unwrap_or_else(|| "?".into());
        let pop = bel
            .and_then(|b| b.fields.get("people.count"))
            .and_then(|r| r.value.as_i64())
            .or_else(|| w.truth.get_measured(rid, "people.count").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let sick = bel
            .and_then(|b| b.fields.get("people.sick"))
            .and_then(|r| r.value.as_i64())
            .or_else(|| w.truth.get_measured(rid, "people.sick").and_then(|v| v.as_i64()))
            .unwrap_or(0);
        let tenure = w.region_tenure.get(&rid).copied().unwrap_or_default().code();
        let river = w
            .region_river_metrics
            .get(&rid)
            .map(|rm| format!("flow={:.2}/eff={:.2}", rm.water_flow, rm.effluent))
            .unwrap_or_else(|| "no_river".into());
        let syms: Vec<String> = bel
            .map(|b| {
                b.symptoms
                    .keys()
                    .map(|s| s.strip_prefix("sym:").unwrap_or(s).to_string())
                    .collect()
            })
            .unwrap_or_default();
        let sym_str = if syms.is_empty() {
            String::new()
        } else {
            format!(" sym=[{}]", syms.join(","))
        };
        let mut notable_goods = Vec::new();
        if let Some(inv) = w.region_inventories.get(&rid) {
            for &g in &KEY_GOODS {
                let qty = inv.get(g);
                if qty < 10 {
                    notable_goods.push(format!("{}:{qty}(LOW)", g.code()));
                } else if qty >= 35 {
                    notable_goods.push(format!("{}:{qty}(+)", g.code()));
                }
            }
        }
        let goods_str = if notable_goods.is_empty() {
            "balanced".to_string()
        } else {
            notable_goods.into_iter().take(7).collect::<Vec<_>>().join(", ")
        };
        let mut status_flags = String::new();
        if let Some(&cticks) = w.settlement_collapse_ticks.get(&rid) {
            if cticks > 0 {
                let _ = write!(status_flags, " [COLLAPSE {cticks}/120t]");
            }
        }
        let has_water_grievance = w
            .region_ideologies
            .get(&rid)
            .map(|id| id.drift_summary.contains("water-rights"))
            .unwrap_or(false)
            || w.region_river_metrics
                .get(&rid)
                .map(|rm| rm.effluent >= 0.35 || rm.water_flow < 0.65)
                .unwrap_or(false);
        if has_water_grievance {
            status_flags.push_str(" [WATER-RIGHTS]");
        }
        let _ = writeln!(
            out,
            "- {rid} {rname}: pop={pop} sick={sick} food_d={food_d} unr={unr} tenure={tenure} {river}{sym_str}{status_flags} | goods: {goods_str}"
        );
    }
    let known_foreign_regs: Vec<String> = w
        .graph
        .regions
        .keys()
        .copied()
        .filter(|rid| !own_set.contains(rid) && w.actor_knows_region(aid, *rid))
        .take(8)
        .map(|rid| {
            let ctrl = w
                .graph
                .region_controller
                .get(&rid)
                .copied()
                .flatten()
                .map(|c| format!("{c}"))
                .unwrap_or_else(|| "unclaimed".into());
            format!("{rid}:{}({ctrl})", region_name_of(w, rid))
        })
        .collect();
    if !known_foreign_regs.is_empty() {
        let _ = writeln!(out, "Known Foreign/Frontier Regions: {}", known_foreign_regs.join(", "));
    }

    // -----------------------------------------------------------------------
    // 5. FRONTIER, TECH & WAR
    // -----------------------------------------------------------------------
    let _ = writeln!(out, "\n## 5. FRONTIER, TECH & WAR");

    // Claims & Disputes
    let own_claims: Vec<String> = w
        .land_claims
        .iter()
        .filter(|c| c.actor_id == aid)
        .take(6)
        .map(|c| {
            let ct = if c.is_contested { " [CONTESTED]" } else { "" };
            format!("#{} {} ({},{}) r={}{ct}", c.id, c.name, c.x, c.y, c.radius)
        })
        .collect();
    let own_disputes: Vec<String> = w
        .border_disputes
        .iter()
        .filter(|d| d.actor_a == aid || d.actor_b == aid)
        .take(6)
        .map(|d| {
            let rival = if d.actor_a == aid { d.actor_b } else { d.actor_a };
            format!(
                "#{} claims {}/{} vs {rival} overlap={} tension=+{} age={}t",
                d.id,
                d.claim_a_id,
                d.claim_b_id,
                d.overlap_tiles,
                d.tension_bonus,
                w.tick.saturating_sub(d.opened_tick)
            )
        })
        .collect();
    if !own_claims.is_empty() || !own_disputes.is_empty() {
        let _ = writeln!(
            out,
            "Land Claims: {} | Active Disputes: {}",
            if own_claims.is_empty() { "none".into() } else { own_claims.join("; ") },
            if own_disputes.is_empty() { "none".into() } else { own_disputes.join("; ") }
        );
    }

    // Local Craft Mastery Readiness (top 4 crafts per owned region)
    let mut mastery_parts = Vec::new();
    for &rid in own_regions.iter().take(4) {
        let mut by_skill: BTreeMap<u32, u8> = BTreeMap::new();
        for p in &w.people {
            if p.alive && p.region_id == rid {
                for &(sid, lvl) in &p.skills {
                    let e = by_skill.entry(sid).or_insert(0);
                    if lvl > *e {
                        *e = lvl;
                    }
                }
            }
        }
        let mut ranked: Vec<(u8, u32)> = by_skill
            .into_iter()
            .filter(|&(_, lvl)| lvl > 0)
            .map(|(sid, lvl)| (lvl, sid))
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let top4: Vec<String> = ranked
            .into_iter()
            .take(4)
            .map(|(lvl, sid)| {
                let code = w
                    .skill_registry
                    .get(sid)
                    .map(|s| s.code.as_str())
                    .unwrap_or("?");
                format!("{code}:{lvl}")
            })
            .collect();
        if !top4.is_empty() {
            mastery_parts.push(format!("{rid}=[{}]", top4.join(", ")));
        }
    }
    if !mastery_parts.is_empty() {
        let _ = writeln!(out, "Craft Mastery (max lvl): {}", mastery_parts.join(" | "));
    }

    // Active Sieges, Collapse Timers & Water-Rights Pressures
    let visible_sieges: Vec<String> = w
        .active_sieges
        .iter()
        .filter(|sg| {
            own_set.contains(&sg.region_id)
                || sg.attacker_actor_id == aid
                || sg.defender_actor_id == Some(aid)
                || w.actor_knows_region(aid, sg.region_id)
        })
        .map(|sg| {
            let def_str = sg
                .defender_actor_id
                .map(|d| format!(" vs {}({d})", actor_name_of(w, d)))
                .unwrap_or_default();
            format!(
                "{}({}): levy #{} {}({}){} {}/{}t",
                region_name_of(w, sg.region_id),
                sg.region_id,
                sg.levy_id,
                actor_name_of(w, sg.attacker_actor_id),
                sg.attacker_actor_id,
                def_str,
                sg.ticks,
                sg.required_ticks
            )
        })
        .collect();
    if !visible_sieges.is_empty() {
        let _ = writeln!(out, "Active Sieges: {}", visible_sieges.join("; "));
    }
    let collapse_notes: Vec<String> = own_regions
        .iter()
        .filter_map(|rid| {
            let t = w.settlement_collapse_ticks.get(rid).copied().unwrap_or(0);
            if t > 0 {
                Some(format!("{rid}:{} {t}/120t", region_name_of(w, *rid)))
            } else {
                None
            }
        })
        .collect();
    let water_notes: Vec<String> = own_regions
        .iter()
        .filter_map(|rid| {
            let ideo_hit = w
                .region_ideologies
                .get(rid)
                .map(|id| id.drift_summary.contains("water-rights"))
                .unwrap_or(false);
            let rm = w.region_river_metrics.get(rid);
            let river_hit = rm
                .map(|m| m.effluent >= 0.35 || m.water_flow < 0.65)
                .unwrap_or(false);
            if ideo_hit || river_hit {
                if let Some(m) = rm {
                    Some(format!(
                        "{rid}:{}({} flow={:.2}/eff={:.2})",
                        region_name_of(w, *rid),
                        m.river_name,
                        m.water_flow,
                        m.effluent
                    ))
                } else {
                    Some(format!("{rid}:{}", region_name_of(w, *rid)))
                }
            } else {
                None
            }
        })
        .collect();
    if !collapse_notes.is_empty() || !water_notes.is_empty() {
        let _ = writeln!(
            out,
            "Regional Risks: collapse=[{}] | water_grievances=[{}]",
            if collapse_notes.is_empty() { "none".into() } else { collapse_notes.join(", ") },
            if water_notes.is_empty() { "none".into() } else { water_notes.join(", ") }
        );
    }

    // Known Blueprints (sorted newest/highest-power first; includes readable stolen CodexChips) & Power Grids
    let mut matching_bps: Vec<&TechBlueprint> = w
        .tech_blueprints
        .iter()
        .filter(|bp| {
            bp.origin_actor_id == Some(aid)
                || bp.known_by_actors.contains(&aid)
                || own_set.contains(&bp.origin_region_id)
                || actor_has_readable_bp_codex(w, &own_sites, bp)
        })
        .collect();
    matching_bps.sort_by(|a, b| {
        b.discovered_tick
            .cmp(&a.discovered_tick)
            .then_with(|| b.power_watts.cmp(&a.power_watts))
            .then_with(|| b.id.cmp(&a.id))
    });
    let total_bps = matching_bps.len();
    let known_bps: Vec<String> = matching_bps
        .into_iter()
        .take(6)
        .map(|bp| {
            format!(
                "#{} {} ({}, {}W, adopted={})",
                bp.id,
                bp.name,
                bp.domain.code(),
                bp.power_watts,
                bp.adopted_workplaces
            )
        })
        .collect();
    let bps_summary = if known_bps.is_empty() {
        "none".to_string()
    } else if total_bps > 6 {
        format!("{} (+{} more; see @tech)", known_bps.join("; "), total_bps - 6)
    } else {
        known_bps.join("; ")
    };
    let own_grids: Vec<String> = own_regions
        .iter()
        .filter_map(|rid| w.power_grids.get(rid))
        .map(|g| {
            let brownout = if g.generated_watts.saturating_sub(g.line_loss_watts) < g.consumed_watts
            {
                " [BROWNOUT]"
            } else {
                ""
            };
            format!(
                "{}:{} {}/{}W loss={}W pow={}{brownout}",
                g.region_id,
                g.conductor_mat.code(),
                g.generated_watts,
                g.consumed_watts,
                g.line_loss_watts,
                g.powered_workplaces
            )
        })
        .collect();
    let _ = writeln!(
        out,
        "Tech Blueprints: {} | Power Grids: {}",
        bps_summary,
        if own_grids.is_empty() { "none".into() } else { own_grids.join("; ") }
    );

    // Convoys, Clearing, Credit
    let all_own_convoys: Vec<&TradeConvoy> = w
        .trade_convoys
        .iter()
        .filter(|c| !c.intercepted && (c.seller_actor_id == aid || c.buyer_actor_id == aid))
        .collect();
    let total_convoys = all_own_convoys.len();
    let mut own_convoys: Vec<String> = all_own_convoys
        .into_iter()
        .take(4)
        .map(|c| {
            format!(
                "#{} {} {} {}->{}",
                c.id,
                c.qty,
                c.commodity.code(),
                c.origin_region_id,
                c.dest_region_id
            )
        })
        .collect();
    if total_convoys > 4 {
        own_convoys.push(format!("(+{} more)", total_convoys - 4));
    }
    let clearing_str: Vec<String> = w
        .clearing_houses
        .values()
        .filter(|ch| ch.actor_a == aid || ch.actor_b == aid)
        .take(4)
        .map(|ch| {
            let (partner, net, fx) = if ch.actor_a == aid {
                (ch.actor_b, clean_zero(ch.net_balance_a), ch.fx_a_per_b)
            } else {
                let inv_fx = if ch.fx_a_per_b > 1e-6 {
                    1.0 / ch.fx_a_per_b
                } else {
                    1.0
                };
                (ch.actor_a, clean_zero(-ch.net_balance_a), inv_fx)
            };
            format!("vs {partner}: net={net:+.1} fx={fx:.2}")
        })
        .collect();
    let credit_str: Vec<String> = w
        .bilateral_credits
        .iter()
        .filter(|c| c.creditor_actor_id == aid || c.debtor_actor_id == aid)
        .take(4)
        .map(|c| {
            let fl = if c.defaulted {
                " [DEFAULT]"
            } else if c.frozen {
                " [FROZEN]"
            } else {
                ""
            };
            format!(
                "#{} {}->{} {:.0}/{:.0}c @{:.0}%{fl}",
                c.id,
                c.creditor_actor_id,
                c.debtor_actor_id,
                c.principal,
                c.credit_limit,
                c.interest_rate_per_season * 100.0
            )
        })
        .collect();
    if !own_convoys.is_empty() || !clearing_str.is_empty() || !credit_str.is_empty() {
        let _ = writeln!(
            out,
            "Trade/Finance: convoys=[{}] | clearing=[{}] | credit=[{}]",
            if own_convoys.is_empty() { "none".into() } else { own_convoys.join(", ") },
            if clearing_str.is_empty() { "none".into() } else { clearing_str.join(", ") },
            if credit_str.is_empty() { "none".into() } else { credit_str.join(", ") }
        );
    }

    // Levies, Scouts, Pioneers
    let levies_str: Vec<String> = w
        .levies
        .iter()
        .filter(|lv| {
            lv.status != LevyStatus::Demobilized
                && (lv.actor_id == aid || w.actor_knows_actor(aid, lv.actor_id))
        })
        .take(5)
        .map(|lv| {
            format!(
                "#{} {}({}) {} n={} sup={}",
                lv.id,
                lv.name,
                lv.actor_id,
                lv.status.code(),
                lv.member_person_ids.len(),
                lv.supply_rations
            )
        })
        .collect();
    let scouts_str: Vec<String> = w
        .scout_parties
        .iter()
        .filter(|s| s.actor_id == aid && s.status != "completed")
        .take(4)
        .map(|s| {
            format!(
                "#{} {} ({:.0},{:.0})->({},{}) disc={}",
                s.id,
                s.status,
                s.x,
                s.y,
                s.target_x,
                s.target_y,
                s.discoveries.len()
            )
        })
        .collect();
    let pioneers_str: Vec<String> = w
        .pioneer_convoys
        .iter()
        .filter(|p| p.actor_id == aid && !p.intercepted)
        .take(4)
        .map(|p| {
            format!(
                "#{} {} '{}' ({:.0},{:.0})->({},{}) pop={}",
                p.id,
                p.kind.code(),
                p.target_name,
                p.x,
                p.y,
                p.target_x,
                p.target_y,
                p.settler_person_ids.len()
            )
        })
        .collect();
    let _ = writeln!(
        out,
        "Field Units: levies=[{}] | scouts=[{}] | pioneers=[{}]",
        if levies_str.is_empty() { "none".into() } else { levies_str.join("; ") },
        if scouts_str.is_empty() { "none".into() } else { scouts_str.join("; ") },
        if pioneers_str.is_empty() { "none".into() } else { pioneers_str.join("; ") }
    );

    // Active Policies & FSMs
    let pols_str: Vec<String> = w
        .policies
        .get(&aid)
        .map(|v| {
            v.iter()
                .take(8)
                .map(|p| format!("{}(p{},cd{})", p.ast.name, p.ast.priority, p.ast.cooldown))
                .collect()
        })
        .unwrap_or_default();
    let fsms_str: Vec<String> = w
        .actor_fsms
        .get(&aid)
        .map(|v| {
            v.iter()
                .take(6)
                .map(|f| format!("{}(init={},fires={})", f.name, f.init_state, f.trigger_count))
                .collect()
        })
        .unwrap_or_default();
    let _ = writeln!(
        out,
        "Automation: policies=[{}] | fsms=[{}]",
        if pols_str.is_empty() { "none".into() } else { pols_str.join(", ") },
        if fsms_str.is_empty() { "none".into() } else { fsms_str.join(", ") }
    );

    // Phase 4: Chartered Exchange Houses, River Dams, Civic Edicts & Domestic Petitions
    let own_banks: Vec<String> = w
        .exchange_houses
        .values()
        .filter(|h| h.owner_actor == aid || own_set.contains(&h.region_id))
        .take(6)
        .map(|h| {
            let run_tag = if h.run_active { " [BANK RUN]" } else { "" };
            format!(
                "{}:{} res={:.1} dep={:.1} loans={:.1}{run_tag}",
                h.region_id,
                region_name_of(w, h.region_id),
                h.reserve_coin,
                h.deposits_coin,
                h.loans_outstanding
            )
        })
        .collect();
    let own_dams: Vec<String> = w
        .river_dams
        .values()
        .filter(|d| d.owner_actor == aid || own_set.contains(&d.region_id))
        .take(6)
        .map(|d| {
            format!(
                "{}:{} int={:.2} up=+{:.2}/down=-{:.2}",
                d.region_id,
                region_name_of(w, d.region_id),
                d.integrity,
                d.upstream_bonus,
                d.downstream_cut
            )
        })
        .collect();
    let own_edicts: Vec<String> = w
        .civic_edicts
        .iter()
        .filter(|e| e.actor_id == aid || own_set.contains(&e.region_id))
        .take(6)
        .map(|e| {
            let drift_tag = if e.drifted {
                format!(" [DRIFTED: {}]", e.drift_note.chars().take(48).collect::<String>())
            } else {
                String::new()
            };
            format!(
                "#{} '{}' ({} @{}, clr={:.2}){drift_tag}",
                e.id,
                e.name,
                e.kind.code(),
                e.region_id,
                e.clarity
            )
        })
        .collect();
    if !own_banks.is_empty() || !own_dams.is_empty() || !own_edicts.is_empty() {
        let _ = writeln!(
            out,
            "Civic Institutions (@banks/@edicts): banks=[{}] | dams=[{}] | edicts=[{}]",
            if own_banks.is_empty() { "none".into() } else { own_banks.join("; ") },
            if own_dams.is_empty() { "none".into() } else { own_dams.join("; ") },
            if own_edicts.is_empty() { "none".into() } else { own_edicts.join("; ") }
        );
    }

    let own_petitions: Vec<&DomesticPetition> = w
        .domestic_petitions
        .iter()
        .rev()
        .filter(|p| p.target_actor_id == aid)
        .take(5)
        .collect();
    if !own_petitions.is_empty() {
        let _ = writeln!(out, "Domestic Petitions (@petitions):");
        for p in own_petitions {
            let snippet: String = p
                .body
                .replace(['\r', '\n'], " ")
                .chars()
                .take(96)
                .collect();
            let ack = if p.acknowledged {
                if p.sovereign_response.is_empty() {
                    " [ack]".to_string()
                } else {
                    let rsnip: String = p.sovereign_response.chars().take(48).collect();
                    format!(" [replied t{}: \"{}\"]", p.response_tick, rsnip)
                }
            } else {
                String::new()
            };
            let _ = writeln!(
                out,
                "- #{} [t{}] {} '{}' @{} ({}){ack}: \"{}\" — {}",
                p.id,
                p.tick,
                p.faction_role,
                p.author_name,
                p.region_id,
                p.demand_kind,
                p.title,
                snippet
            );
        }
    }

    Ok(out)
}

pub async fn get_map(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MapResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let ledger = w.ledgers.get(&aid);

    let mut regions = Vec::new();
    for reg in w.graph.regions.values() {
        let belief = ledger.and_then(|l| l.entities.get(&reg.id));
        let ep_stamp = belief
            .and_then(|b| b.fields.get("stocks.food").or_else(|| b.fields.values().next()))
            .map(|r| r.ep_stamp(w.tick));
        let food_days = belief
            .and_then(|b| b.fields.get("reported_food_days"))
            .and_then(|r| r.value.as_i64());
        let symptoms = belief
            .map(|b| b.symptoms.keys().cloned().collect())
            .unwrap_or_default();

        regions.push(MapRegionSummary {
            id: reg.id,
            name: reg.name.clone(),
            basin_id: reg.basin_id,
            biome_tag: reg.biome_tag.clone(),
            coords: reg.coords,
            controller: w.graph.region_controller.get(&reg.id).copied().flatten(),
            ep_stamp,
            food_days,
            symptoms,
        });
    }

    let mut routes = Vec::new();
    for r in w.graph.routes.values() {
        let hazard = ledger
            .and_then(|l| l.get_field(r.id, "route_hazard"))
            .and_then(|rec| rec.value.as_f64());
        routes.push(MapRouteSummary {
            id: r.id,
            name: r.name.clone(),
            from_region: r.from_region,
            to_region: r.to_region,
            route_kind: r.route_kind,
            base_travel_ticks: r.base_travel_ticks,
            hazard,
        });
    }

    Ok(Json(MapResponse {
        tick: w.tick,
        regions,
        routes,
    }))
}

pub async fn get_inspect(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<Json<InspectResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let eid = parse_entity_id(&raw_id).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_entity_id".into(),
                message: format!("invalid entity id '{raw_id}' (use e.g. e1 or 1)"),
            }),
        )
    })?;
    let Some(kind) = w.graph.entity_kind(eid) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("unknown entity {eid}"),
            }),
        ));
    };

    let (name, mut summary) = match kind {
        EntityKind::Region => {
            let r = &w.graph.regions[&eid];
            let mut s = BTreeMap::new();
            s.insert("basin_id".into(), FieldValue::Int(r.basin_id as i64));
            s.insert("biome".into(), FieldValue::Text(r.biome_tag.clone()));
            if let Some(Some(owner)) = w.graph.region_controller.get(&eid) {
                s.insert("controller".into(), FieldValue::Entity(*owner));
            }
            if let Some(&gov) = w.graph.office_assignment.get(&(eid, OfficeKind::Governor)) {
                s.insert("governor".into(), FieldValue::Entity(gov));
            }
            (r.name.clone(), s)
        }
        EntityKind::Site => {
            let site = &w.graph.sites[&eid];
            let mut s = BTreeMap::new();
            s.insert("region_id".into(), FieldValue::Entity(site.region_id));
            s.insert("site_kind".into(), FieldValue::Text(format!("{:?}", site.site_kind)));
            s.insert("integrity".into(), FieldValue::Float(site.integrity));
            (site.name.clone(), s)
        }
        EntityKind::Character => {
            let ch = &w.graph.characters[&eid];
            let mut s = BTreeMap::new();
            s.insert("office".into(), FieldValue::Text(format!("{:?}", ch.office)));
            s.insert("region_id".into(), FieldValue::Entity(ch.location_region_id));
            s.insert("alive".into(), FieldValue::Bool(ch.alive));
            (ch.name.clone(), s)
        }
        EntityKind::Route => {
            let r = &w.graph.routes[&eid];
            let mut s = BTreeMap::new();
            s.insert("from_region".into(), FieldValue::Entity(r.from_region));
            s.insert("to_region".into(), FieldValue::Entity(r.to_region));
            s.insert("base_travel_ticks".into(), FieldValue::Int(r.base_travel_ticks as i64));
            (r.name.clone(), s)
        }
        EntityKind::Army => {
            let a = &w.graph.armies[&eid];
            let mut s = BTreeMap::new();
            s.insert("owner".into(), FieldValue::Entity(a.owner_actor_id));
            (a.name.clone(), s)
        }
        _ => (eid.to_string(), BTreeMap::new()),
    };

    // Pull strictly from the actor's EpistemicLedger and ALWAYS redact DeceptionTrace!
    let ledger = w.ledgers.get(&aid);
    let mut fields = BTreeMap::new();
    let mut symptoms = Vec::new();
    if let Some(bel) = ledger.and_then(|l| l.entities.get(&eid)) {
        for (k, rec) in &bel.fields {
            fields.insert(k.clone(), rec.redacted_for_agent());
        }
        symptoms = bel.symptoms.values().cloned().collect();
    } else {
        summary.insert("epistemic_note".into(), FieldValue::Text("unobserved (blind)".into()));
    }
    let contradictions = ledger
        .map(|l| {
            l.contradictions
                .iter()
                .filter(|c| c.entity_id == eid)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(InspectResponse {
        tick: w.tick,
        entity_id: eid,
        entity_kind: kind,
        name,
        summary,
        fields,
        symptoms,
        contradictions,
    }))
}

pub async fn get_ledger(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LedgerResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let ledger = w.ledgers.get(&aid);

    let mut stocks = Vec::new();
    for rid in w.graph.actor_regions(aid) {
        let rname = w.graph.regions[&rid].name.clone();
        let bel = ledger.and_then(|l| l.entities.get(&rid));
        let ep_stamp = bel
            .and_then(|b| b.fields.get("stocks.food"))
            .map(|r| r.ep_stamp(w.tick))
            .unwrap_or_else(|| "ep:blind".into());
        stocks.push(LedgerStockRow {
            region_id: rid,
            region_name: rname,
            ep_stamp,
            food: bel.and_then(|b| b.fields.get("stocks.food")).and_then(|r| r.value.as_i64()),
            water: bel.and_then(|b| b.fields.get("stocks.water")).and_then(|r| r.value.as_i64()),
            salvage: bel.and_then(|b| b.fields.get("stocks.salvage")).and_then(|r| r.value.as_i64()),
            spores: bel.and_then(|b| b.fields.get("stocks.spores")).and_then(|r| r.value.as_i64()),
            food_days: bel.and_then(|b| b.fields.get("reported_food_days")).and_then(|r| r.value.as_i64()),
        });
    }

    let caravans = w
        .graph
        .caravans
        .values()
        .filter(|c| c.active && c.owner_actor_id == aid)
        .map(|c| LedgerCaravanRow {
            id: c.id,
            owner_actor_id: c.owner_actor_id,
            location: format!("{:?}", c.location),
            dest_site_id: c.dest_site_id,
            // Agent sees DECLARED cargo manifest (not undeclared smuggled cargo!)
            declared_cargo: c.declared_cargo.clone(),
        })
        .collect();

    let armies = w
        .graph
        .armies
        .values()
        .filter(|a| a.active && a.owner_actor_id == aid)
        .map(|a| LedgerArmyRow {
            id: a.id,
            name: a.name.clone(),
            owner_actor_id: a.owner_actor_id,
            location: format!("{:?}", a.location),
            strength: a.strength,
            morale: a.morale,
            food_supply: a.food_supply,
        })
        .collect();

    Ok(Json(LedgerResponse {
        tick: w.tick,
        stocks,
        caravans,
        armies,
    }))
}

pub async fn get_court(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CourtResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();

    let estates = w
        .graph
        .estates
        .values()
        .filter(|e| own_regions.contains(&e.region_id))
        .map(|e| CourtEstateRow {
            id: e.id,
            region_id: e.region_id,
            estate_kind: e.estate_kind,
            influence: e.influence,
            loyalty: e.loyalty,
            wealth: e.wealth,
            unrest: e.unrest,
        })
        .collect();

    let characters = w
        .graph
        .characters
        .values()
        .filter(|c| c.home_actor_id == aid && c.alive)
        .map(|c| CourtCharacterRow {
            id: c.id,
            name: c.name.clone(),
            office: c.office,
            location_region_id: c.location_region_id,
            alive: c.alive,
            // Conspirators mask their true disloyalty slightly in court appearances
            perceived_loyalty: if c.plotting_coup { (c.loyalty + 0.25).min(0.85) } else { c.loyalty },
        })
        .collect();

    Ok(Json(CourtResponse {
        tick: w.tick,
        estates,
        characters,
    }))
}

#[derive(Deserialize)]
pub struct ArchiveQuery {
    pub tag: Option<String>,
}

pub async fn get_archives(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ArchiveQuery>,
) -> Result<Json<ArchiveListResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();

    let mut entries = Vec::new();
    for arc in w.graph.archives.values() {
        if !own_sites.contains(&arc.site_id) {
            continue;
        }
        for e in arc.entries.values() {
            if let Some(tag) = &q.tag {
                if !e.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    continue;
                }
            }
            entries.push(ArchiveIndexItem {
                archive_id: arc.id,
                site_id: arc.site_id,
                region_id: arc.region_id,
                entry_id: e.entry_id.clone(),
                kind: e.kind,
                clarity: e.clarity,
                tags: e.tags.clone(),
                title: e.title.clone(),
            });
        }
    }

    Ok(Json(ArchiveListResponse {
        tick: w.tick,
        entries,
    }))
}

pub async fn get_archive_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(entry_id): Path<String>,
) -> Result<Json<ArchiveReadResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();

    for arc in w.graph.archives.values() {
        if !own_sites.contains(&arc.site_id) {
            continue;
        }
        if let Some(entry) = arc.entries.get(&entry_id) {
            let rendered = entry.rendered_body();
            let mut redacted_entry = entry.clone();
            redacted_entry.body = rendered.clone();
            return Ok(Json(ArchiveReadResponse {
                archive_id: arc.id,
                site_id: arc.site_id,
                rendered_body: rendered,
                entry: redacted_entry,
            }));
        }
    }

    // Helpful hint if agent passed an archive_id or site_id instead of an entry_id
    let mut hint = String::new();
    if let Some(eid) = parse_entity_id(&entry_id) {
        if let Some(arc) = w.graph.archives.values().find(|a| a.id == eid || a.site_id == eid) {
            let keys: Vec<&str> = arc.entries.keys().map(|k| k.as_str()).collect();
            hint = format!(" (pass an entry_id like: {})", keys.join(", "));
        }
    }

    Err((
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".into(),
            message: format!("archive entry '{entry_id}' not found in controlled archives{hint}"),
        }),
    ))
}

pub async fn post_archive_write(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ArchiveWriteRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    // Archive writes are bounded by physical archive capacity_slots, not military/economic decree cap.
    let used = rt.wake_trackers.get(&aid).map(|t| t.decrees_used_season).unwrap_or(0);
    let limit = rt.decree_limit_for_actor(aid);
    let mut params = BTreeMap::new();
    params.insert("site".into(), FieldValue::Entity(req.site_id));
    params.insert("entry_id".into(), FieldValue::Text(req.entry_id));
    params.insert("title".into(), FieldValue::Text(req.title));
    params.insert("tags".into(), FieldValue::Text(req.tags.join(",")));
    params.insert("body".into(), FieldValue::Text(req.body));
    let oid = rt.engine.submit_order(aid, "archive_write", params);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

pub async fn get_policies(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PolicyListResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let policies = w
        .policies
        .get(&aid)
        .map(|list| {
            list.iter()
                .map(|p| PolicySummary {
                    name: p.ast.name.clone(),
                    priority: p.ast.priority,
                    cooldown: p.ast.cooldown,
                    source: p.source.clone(),
                    created_tick: p.created_tick,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(Json(PolicyListResponse {
        tick: w.tick,
        bureaucratic_load: policies.len(),
        bureaucratic_capacity: w.bureaucratic_capacity(aid),
        policies,
    }))
}

pub async fn post_policy_validate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PolicySourceRequest>,
) -> Result<Json<PolicyValidateResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
    let cap = rt.engine.world.bureaucratic_capacity(aid);
    match rt.engine.validate_policy(aid, &req.source) {
        Ok((rep, matches)) => Ok(Json(PolicyValidateResponse {
            valid: rep.valid,
            errors: rep.errors,
            warnings: rep.warnings,
            bureaucratic_load: load,
            bureaucratic_capacity: cap,
            would_match_now: matches,
        })),
        Err(parse_err) => Ok(Json(PolicyValidateResponse {
            valid: false,
            errors: vec![
                parse_err,
                "hint: syntax is `POLICY <name> PRIORITY 15 COOLDOWN 10 SCOPE own.regions WHERE <cond> DO <action>, alert(HIGH, \"tag\")`".into(),
            ],
            warnings: vec![],
            bureaucratic_load: load,
            bureaucratic_capacity: cap,
            would_match_now: vec![],
        })),
    }
}

pub async fn post_policy_set(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PolicySourceRequest>,
) -> Result<Json<PolicyValidateResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;

    // Validate before consuming decree budget
    let (rep, matches) = rt.engine.validate_policy(aid, &req.source).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "policy_syntax_error".into(),
                message: e,
            }),
        )
    })?;
    if !rep.valid {
        let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
        let cap = rt.engine.world.bureaucratic_capacity(aid);
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "policy_validation_error".into(),
                message: format!("{} (load {load}/{cap})", rep.errors.join("; ")),
            }),
        ));
    }

    rt.consume_decree_budget(aid).map_err(|(u, l)| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiErrorBody {
                code: "decree_budget_exceeded".into(),
                message: format!("decree bandwidth exhausted this season ({u}/{l})"),
            }),
        )
    })?;

    let _ = rt.engine.set_policy(aid, &req.source);
    let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
    let cap = rt.engine.world.bureaucratic_capacity(aid);

    Ok(Json(PolicyValidateResponse {
        valid: true,
        errors: vec![],
        warnings: rep.warnings,
        bureaucratic_load: load,
        bureaucratic_capacity: cap,
        would_match_now: matches,
    }))
}

pub async fn delete_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let removed = rt.engine.remove_policy(aid, &name);
    if !removed {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("policy '{name}' not found"),
            }),
        ));
    }
    Ok(Json(serde_json::json!({ "removed": name })))
}

pub async fn post_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<OrderSubmitRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let (used, limit) = rt.consume_decree_budget(aid).map_err(|(u, l)| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiErrorBody {
                code: "decree_budget_exceeded".into(),
                message: format!("decree bandwidth exhausted this season ({u}/{l})"),
            }),
        )
    })?;
    let oid = rt.engine.submit_order(aid, req.verb, req.params);
    rt.register_decree_order(aid, oid);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

#[derive(Deserialize)]
pub struct InboxQuery {
    pub unread: Option<bool>,
}

pub async fn get_couriers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<InboxQuery>,
) -> Result<Json<CourierInboxResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let only_unread = q.unread.unwrap_or(false);
    let couriers = rt
        .engine
        .world
        .ledgers
        .get(&aid)
        .map(|l| {
            l.courier_inbox
                .iter()
                .filter(|c| !only_unread || !c.read)
                .map(|c| {
                    // Redact true_sender / original_body so forged or altered letters remain mysterious!
                    let mut copy = c.clone();
                    copy.payload.true_sender = copy.payload.claimed_sender;
                    copy.payload.original_body = None;
                    copy.payload.tampered = false;
                    copy
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(CourierInboxResponse {
        tick: rt.engine.world.tick,
        couriers,
    }))
}

pub async fn get_courier_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<Json<DeliveredCourier>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let cid = parse_entity_id(&raw_id).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_id".into(),
                message: format!("invalid courier id '{raw_id}'"),
            }),
        )
    })?;
    let mut rt = state.inner.write().await;
    if let Some(ledger) = rt.engine.world.ledgers.get_mut(&aid) {
        if let Some(c) = ledger.courier_inbox.iter_mut().find(|c| c.courier_id == cid) {
            c.read = true;
            let mut copy = c.clone();
            copy.payload.true_sender = copy.payload.claimed_sender;
            copy.payload.original_body = None;
            copy.payload.tampered = false;
            return Ok(Json(copy));
        }
    }
    Err((
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".into(),
            message: format!("courier {cid} not in inbox"),
        }),
    ))
}

pub async fn post_courier_send(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CourierSendRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    if req.to_actor != aid && !rt.engine.world.actor_knows_actor(aid, req.to_actor) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "no_first_contact".into(),
                message: "No first contact established with that faction yet — send scouts (! scout) to discover them first.".into(),
            }),
        ));
    }
    // Diplomatic correspondence never gets blocked by the physical order decree cap.
    let used = rt.wake_trackers.get(&aid).map(|t| t.decrees_used_season).unwrap_or(0);
    let limit = rt.decree_limit_for_actor(aid);
    let mut params = BTreeMap::new();
    params.insert("to_actor".into(), FieldValue::Entity(req.to_actor));
    params.insert("subject".into(), FieldValue::Text(req.subject));
    params.insert("body".into(), FieldValue::Text(req.body));
    if let Some(entry_id) = req.attach_entry {
        params.insert("attach_entry".into(), FieldValue::Text(entry_id));
    }
    let oid = rt.engine.submit_order(aid, "send_courier", params);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

#[derive(Deserialize)]
pub struct ActivityPostBody {
    pub state: String,
    pub detail: Option<String>,
    pub step: Option<u32>,
    pub max_steps: Option<u32>,
    pub model: Option<String>,
    #[serde(default)]
    pub error_count: Option<u32>,
    #[serde(default)]
    pub reasoning: Option<String>,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub result_preview: Option<String>,
    #[serde(default)]
    pub tokens_per_sec: Option<f64>,
}

fn clamp_utf8(s: String, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s
    } else {
        s.chars().take(max_chars).collect()
    }
}

pub async fn post_activity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ActivityPostBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let tick = rt.engine.world.tick;
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev_err = rt.actor_activities.get(&aid).map(|a| a.error_count).unwrap_or(0);
    let error_count = req.error_count.unwrap_or_else(|| {
        if matches!(req.state.as_str(), "error" | "backoff") {
            prev_err.saturating_add(1)
        } else if matches!(req.state.as_str(), "sleeping" | "retired") {
            0
        } else {
            prev_err
        }
    });
    let act = crate::state::ActorActivity {
        actor_id: aid,
        state: req.state,
        detail: clamp_utf8(req.detail.unwrap_or_default(), 4096),
        step: req.step,
        max_steps: req.max_steps,
        model: req.model,
        tick,
        updated_at_epoch: now_epoch,
        error_count,
        reasoning: req.reasoning.map(|s| clamp_utf8(s, 4000)),
        command: req.command.map(|s| clamp_utf8(s, 400)),
        result_preview: req.result_preview.map(|s| clamp_utf8(s, 500)),
        tokens_per_sec: req.tokens_per_sec.filter(|v| v.is_finite() && *v >= 0.0),
    };
    let is_healthy = matches!(act.state.as_str(), "thinking" | "tool" | "sleeping" | "exiled");
    rt.actor_activities.insert(aid, act.clone());
    if is_healthy {
        rt.ignore_agent_health_pause = false;
        if rt.paused && rt.pause_reason.as_deref() == Some("all_agents_offline") {
            rt.paused = false;
            rt.pause_reason = None;
            let _ = rt.spectator_tx.send(
                serde_json::json!({
                    "type": "auto_resumed",
                    "reason": "agent_heartbeat_restored",
                    "actor_id": aid,
                    "tick": tick,
                })
                .to_string(),
            );
        }
    }
    let _ = rt.spectator_tx.send(
        serde_json::json!({ "type": "activity", "activity": act }).to_string(),
    );
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn post_thought(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ThoughtSubmitRequest>,
) -> Result<Json<ThoughtRecord>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let tick = rt.engine.world.tick;
    let _ = rt.store.record_thought(tick, aid, &req.body);
    let rec = ThoughtRecord {
        tick,
        actor_id: aid,
        body: req.body,
    };
    let _ = rt.spectator_tx.send(
        serde_json::json!({ "type": "thought", "thought": rec }).to_string(),
    );
    Ok(Json(rec))
}

pub async fn get_schema(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SchemaHelpResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let _aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let mut metrics = Vec::new();
    let mut symptoms = Vec::new();
    let mut order_verbs = Vec::new();
    for m in &rt.engine.modules {
        let s = m.schema();
        for met in s.metrics {
            if met.visibility != MetricVisibility::Hidden {
                metrics.push(met);
            }
        }
        symptoms.extend(s.symptoms);
        order_verbs.extend(s.order_verbs);
    }
    let policy_predicates = rt.engine.schema_registry.predicates.values().cloned().collect();
    let policy_actions = rt.engine.schema_registry.actions.values().cloned().collect();

    Ok(Json(SchemaHelpResponse {
        metrics,
        symptoms,
        order_verbs,
        policy_predicates,
        policy_actions,
    }))
}

#[derive(Deserialize)]
pub struct WaitQuery {
    pub timeout: Option<u64>,
}

pub async fn get_wait(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WaitQuery>,
) -> Result<Json<Option<WakeTicket>>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let timeout_secs = q.timeout.unwrap_or(30).clamp(1, 300);

    let mut rx = {
        let mut rt = state.inner.write().await;
        if let Some(tracker) = rt.wake_trackers.get_mut(&aid) {
            if let Some(ticket) = tracker.pending_ticket.take() {
                return Ok(Json(Some(ticket)));
            }
        }
        let Some(tx) = rt.wake_channels.get(&aid) else {
            return Ok(Json(None));
        };
        tx.subscribe()
    };

    match tokio::time::timeout(Duration::from_secs(timeout_secs), rx.recv()).await {
        Ok(Ok(ticket)) => {
            let mut rt = state.inner.write().await;
            if let Some(t) = rt.wake_trackers.get_mut(&aid) {
                t.pending_ticket = None;
            }
            Ok(Json(Some(ticket)))
        }
        _ => Ok(Json(None)),
    }
}

pub async fn ws_actor_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rx = {
        let rt = state.inner.read().await;
        rt.wake_channels.get(&aid).map(|tx| tx.subscribe())
    };
    Ok(ws.on_upgrade(move |socket| handle_actor_ws(socket, rx)))
}

async fn handle_actor_ws(
    mut socket: WebSocket,
    rx: Option<tokio::sync::broadcast::Receiver<WakeTicket>>,
) {
    let Some(mut rx) = rx else { return };
    while let Ok(ticket) = rx.recv().await {
        let msg = serde_json::to_string(&ticket).unwrap_or_default();
        if socket.send(Message::Text(msg.into())).await.is_err() {
            break;
        }
    }
}

pub fn parse_entity_id(raw: &str) -> Option<EntityId> {
    let trimmed = raw.trim();
    let num = trimmed.strip_prefix('e').unwrap_or(trimmed);
    num.parse::<u64>().ok().map(EntityId)
}
