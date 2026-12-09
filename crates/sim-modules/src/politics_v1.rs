use policy_dsl::PolicyAction;
use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PoliticsV1 {
    pub region_heresy: BTreeMap<RegionId, f64>,
    pub coup_progress: BTreeMap<CharacterId, f64>,
    pub region_coup_cooldown: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub exile_since_tick: BTreeMap<ActorId, u64>,
    #[serde(default)]
    pub exile_action_cooldown: BTreeMap<ActorId, u64>,
    #[serde(default)]
    pub exile_backing: BTreeMap<ActorId, f64>,
    #[serde(default)]
    pub heresy_latched: BTreeSet<RegionId>,
    #[serde(default)]
    pub unrest_latched: BTreeSet<RegionId>,
    #[serde(default)]
    pub coup_crisis_until: BTreeMap<RegionId, (u64, CharacterId)>,
    #[serde(default)]
    pub coup_saved_tax: BTreeMap<RegionId, f64>,
}

impl SimModule for PoliticsV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "politics.v1".to_string(),
            slot: Some("politics".to_string()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec!["logistics.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "unrest".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "heresy_pressure".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![
                SymptomDescriptor {
                    token: "sym:whispered_creed".into(),
                    gloss: "Unsanctioned pamphlets circulating in markets".into(),
                },
                SymptomDescriptor {
                    token: "sym:banner_restless".into(),
                    gloss: "Officers meeting privately outside court".into(),
                },
            ],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "purge".into(),
                    summary: "Dismiss/execute an official (character) — deters skimming but breeds HideFailure".into(),
                },
                OrderVerbSpec {
                    verb: "incite_revolt".into(),
                    summary: "Exile guerrilla action: incite loyalist cell in region (region)".into(),
                },
                OrderVerbSpec {
                    verb: "petition_sanctuary".into(),
                    summary: "Exile diplomacy: petition sovereign for backing/sanctuary (to_actor)".into(),
                },
                OrderVerbSpec {
                    verb: "abdicate".into(),
                    summary: "Retire permanently from the world with an epitaph (epitaph?)".into(),
                },
                OrderVerbSpec {
                    verb: "settle_frontier".into(),
                    summary: "Peacefully charter an unclaimed route-adjacent frontier town (region; 100 coin)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec { name: "set_tax".into(), arity: 1, summary: "Set regional tax rate".into() },
                ActionSpec { name: "fund_estate".into(), arity: 2, summary: "Transfer stipend to regional estate".into() },
            ],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        for &rid in ctx.world.graph.regions.keys() {
            self.region_heresy.insert(rid, ctx.rng.gen_range(0.05..0.22));
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "purge" => {
                let Some(victim_id) = order.params.get("character").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing character id".into() });
                };
                let Some(ch) = ctx.world.graph.characters.get_mut(&victim_id) else {
                    return Some(OrderOutcome::Rejected { reason: "unknown character".into() });
                };
                if ch.home_actor_id != order.actor_id || !ch.alive {
                    return Some(OrderOutcome::Rejected { reason: "character not alive in actor court".into() });
                }
                let victim_name = ch.name.clone();
                let rid = ch.location_region_id;
                let office = ch.office;
                let estate_id = ch.estate_id;
                ch.alive = false;
                ch.plotting_coup = false;

                // Purging the rebellious conspirator stabilizes an active coup governance crisis early
                if self
                    .coup_crisis_until
                    .get(&rid)
                    .map(|&(_, cid)| cid == victim_id)
                    .unwrap_or(false)
                {
                    self.coup_crisis_until.remove(&rid);
                    if let Some(saved_tax) = self.coup_saved_tax.remove(&rid) {
                        if ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.0) <= 0.01 {
                            ctx.world.region_taxes.insert(rid, saved_tax);
                        }
                    }
                }

                let actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| order.actor_id.to_string());

                // Find alive Kin/Protege tied to the purged victim (deduplicated & deterministic)
                let mut grieving_kin = BTreeSet::new();
                for e in &ctx.world.graph.relationships {
                    if matches!(e.kind, RelationKind::Kin | RelationKind::Protege) {
                        if e.to == victim_id && e.from != victim_id {
                            if ctx.world.graph.characters.get(&e.from).map(|c| c.alive).unwrap_or(false) {
                                grieving_kin.insert(e.from);
                            }
                        } else if e.from == victim_id && e.to != victim_id {
                            if ctx.world.graph.characters.get(&e.to).map(|c| c.alive).unwrap_or(false) {
                                grieving_kin.insert(e.to);
                            }
                        }
                    }
                }

                // Tyrant's Dilemma: purging officials scares surviving officials into hiding failures!
                *ctx.world.actor_purge_count.entry(order.actor_id).or_insert(0) += 1;
                for other in ctx.world.graph.characters.values_mut() {
                    if other.home_actor_id == order.actor_id && other.alive {
                        other.self_preservation = (other.self_preservation + 0.10).min(0.98);
                        if !grieving_kin.contains(&other.id) {
                            other.audit_fear = (other.audit_fear + 0.12).min(0.98);
                            other.push_memory(
                                ctx.tick,
                                MemoryKind::WitnessedPurge,
                                Some(victim_id),
                                format!("Witnessed purge of {}", victim_name),
                            );
                        } else {
                            other.audit_fear = (other.audit_fear + 0.15).min(0.95);
                        }
                    }
                }

                // Appoint replacement official from actual living town citizens when available!
                let rep_id = ctx.world.graph.alloc_id();
                let pidx = ctx
                    .world
                    .people
                    .iter()
                    .position(|p| p.alive && p.region_id == rid && matches!(p.role, HumanRole::Elder | HumanRole::Scribe))
                    .or_else(|| ctx.world.people.iter().position(|p| p.alive && p.region_id == rid));
                let (rep_name, rep_person_id) = if let Some(idx) = pidx {
                    let person = &mut ctx.world.people[idx];
                    person.role = HumanRole::Elder;
                    person.log_event(ctx.tick, format!("Elevated to {:?} after purge of {}", office, victim_name));
                    (person.name.clone(), Some(person.id))
                } else {
                    (format!("Warden #{}", rep_id.0), None)
                };
                let tempted = ctx.rng.gen_bool(0.25);
                let (rep_loyalty, rep_greed, rep_ambition) = if tempted {
                    (
                        ctx.rng.gen_range(0.44f64..0.56f64),
                        ctx.rng.gen_range(0.54f64..0.70f64),
                        ctx.rng.gen_range(0.54f64..0.70f64),
                    )
                } else {
                    (
                        ctx.rng.gen_range(0.58f64..0.86f64),
                        ctx.rng.gen_range(0.14f64..0.42f64),
                        ctx.rng.gen_range(0.20f64..0.58f64),
                    )
                };
                let mut replacement = Character {
                    id: rep_id,
                    name: rep_name.clone(),
                    home_actor_id: order.actor_id,
                    estate_id,
                    office,
                    location_region_id: rid,
                    alive: true,
                    loyalty: rep_loyalty,
                    greed: rep_greed,
                    ambition: rep_ambition,
                    self_preservation: ctx.rng.gen_range(0.55..0.90),
                    honor: ctx.rng.gen_range(0.30..0.75),
                    audit_fear: 0.35,
                    plotting_coup: false,
                    secret_food_stash: 0,
                    secret_coin_stash: 0.0,
                    memories: Vec::new(),
                    person_id: rep_person_id,
                };
                replacement.push_memory(
                    ctx.tick,
                    MemoryKind::ReceivedPatronage,
                    estate_id,
                    format!("Appointed {:?} of {} by {}", office, rid, actor_name),
                );
                ctx.world.graph.characters.insert(rep_id, replacement);
                ctx.world.graph.office_assignment.insert((rid, office), rep_id);

                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::OfficialPurged,
                    victim_id,
                    vec![order.actor_id, rid],
                    serde_json::json!({ "replacement": rep_id }),
                    ChronicleTier::Notable,
                );

                // Grieving kin/proteges remember the purge, lose loyalty, and swear vendetta
                for cid in grieving_kin {
                    let ch_name = if let Some(kin) = ctx.world.graph.characters.get_mut(&cid) {
                        kin.push_memory(
                            ctx.tick,
                            MemoryKind::LostKin,
                            Some(victim_id),
                            format!("Lost kin/patron {} to purge by {}", victim_name, actor_name),
                        );
                        kin.loyalty = (kin.loyalty - 0.30).max(0.05);
                        kin.name.clone()
                    } else {
                        continue;
                    };
                    let already_vendetta = ctx.world.graph.relationships.iter().any(|e| {
                        e.from == cid && e.to == order.actor_id && e.kind == RelationKind::Vendetta
                    });
                    if !already_vendetta {
                        ctx.world.graph.relationships.push(RelationshipEdge {
                            from: cid,
                            to: order.actor_id,
                            kind: RelationKind::Vendetta,
                            intensity: 0.85,
                            since_tick: ctx.tick,
                        });
                    }
                    ctx.bus.emit(
                        ctx.tick,
                        "politics.v1",
                        EventKind::VendettaFormed,
                        cid,
                        vec![order.actor_id, victim_id],
                        serde_json::json!({
                            "avenger": ch_name,
                            "target_actor": order.actor_id,
                            "victim": victim_name,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::SuccessionAppointed,
                    rep_id,
                    vec![order.actor_id, rid],
                    serde_json::json!({
                        "name": rep_name,
                        "region": rid,
                        "estate": estate_id,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted { note: format!("purged {victim_id}, appointed {rep_id}") })
            }
            "incite_revolt" => {
                let Some(actor) = ctx.world.graph.actors.get(&order.actor_id) else {
                    return Some(OrderOutcome::Rejected { reason: "unknown actor".into() });
                };
                if !actor.active || actor.actor_kind != ActorKind::Exile {
                    return Some(OrderOutcome::Rejected {
                        reason: "incite_revolt requires an active Exile actor".into(),
                    });
                }
                if let Some(&cd_until) = self.exile_action_cooldown.get(&order.actor_id) {
                    if cd_until > ctx.tick {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("exile action on cooldown until tick {cd_until}"),
                        });
                    }
                }
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing region id".into() });
                };
                if !ctx.world.graph.regions.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected { reason: format!("unknown region {rid}") });
                }

                self.exile_action_cooldown.insert(order.actor_id, ctx.tick + 15);
                let backing = self.exile_backing.get(&order.actor_id).copied().unwrap_or(0.0);
                let unrest_boost = 0.25 + backing * 0.15;
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == rid {
                        est.unrest = (est.unrest + unrest_boost).min(1.0);
                        est.loyalty = (est.loyalty - 0.15).max(0.05);
                    }
                }
                self.exile_backing.insert(order.actor_id, backing * 0.5);

                let new_unrest = region_avg_unrest(&ctx.world.graph, rid);
                let mut reclaimed = false;
                if new_unrest >= 0.78 {
                    reclaimed = true;
                    let prev_owner = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&rid)
                        .copied()
                        .flatten();
                    let was_prev_capital = prev_owner
                        .map(|po| ctx.world.graph.actor_capital_region(po) == Some(rid))
                        .unwrap_or(false);

                    ctx.world.graph.region_controller.insert(rid, Some(order.actor_id));
                    let site_ids = ctx.world.graph.regions[&rid].site_ids.clone();
                    for sid in site_ids {
                        ctx.world.graph.site_controller.insert(sid, Some(order.actor_id));
                    }
                    let anchor_xy = ctx
                        .world
                        .worldmap
                        .settlements
                        .iter_mut()
                        .find(|s| s.region_id == rid)
                        .map(|sa| {
                            sa.controller_actor = Some(order.actor_id);
                            (sa.x, sa.y)
                        });
                    if let Some((sx, sy)) = anchor_xy {
                        if ctx.world.worldmap.is_initialized() {
                            ctx.world
                                .worldmap
                                .set_owner_actor(sx, sy, order.actor_id.0 as u16);
                        }
                    }
                    for wp in &mut ctx.world.workplaces {
                        if wp.region_id == rid
                            && (wp.owner_actor == prev_owner || wp.owner_actor.is_none())
                        {
                            wp.owner_actor = Some(order.actor_id);
                        }
                    }
                    ctx.world
                        .graph
                        .office_assignment
                        .remove(&(rid, OfficeKind::Governor));
                    if self.coup_crisis_until.remove(&rid).is_some() {
                        if let Some(saved_tax) = self.coup_saved_tax.remove(&rid) {
                            if ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.0) <= 0.01 {
                                ctx.world.region_taxes.insert(rid, saved_tax);
                            }
                        }
                    }

                    let cap_site = ctx.world.graph.region_primary_site(rid);
                    if let Some(act) = ctx.world.graph.actors.get_mut(&order.actor_id) {
                        act.actor_kind = ActorKind::Sovereign;
                        act.capital_site_id = cap_site;
                    }
                    self.exile_since_tick.remove(&order.actor_id);
                    for est in ctx.world.graph.estates.values_mut() {
                        if est.region_id == rid {
                            est.unrest = 0.25;
                        }
                    }
                    self.region_coup_cooldown.insert(rid, ctx.tick + 60);

                    // Transition previous owner to Playable Exile if that was their last city
                    if let Some(po) = prev_owner {
                        if po != order.actor_id {
                            let remaining = ctx.world.graph.actor_regions(po);
                            if remaining.is_empty() {
                                if let Some(prev_act) = ctx.world.graph.actors.get_mut(&po) {
                                    prev_act.actor_kind = ActorKind::Exile;
                                    prev_act.active = true;
                                    prev_act.capital_site_id = None;
                                }
                                self.exile_since_tick.insert(po, ctx.tick);
                                let po_name = ctx
                                    .world
                                    .graph
                                    .actors
                                    .get(&po)
                                    .map(|a| a.name.clone())
                                    .unwrap_or_else(|| po.to_string());
                                let rname = ctx
                                    .world
                                    .graph
                                    .regions
                                    .get(&rid)
                                    .map(|r| r.name.clone())
                                    .unwrap_or_else(|| rid.to_string());
                                ctx.bus.emit(
                                    ctx.tick,
                                    "politics.v1",
                                    EventKind::SovereignExiled,
                                    po,
                                    vec![rid, order.actor_id],
                                    serde_json::json!({
                                        "lost_region": rid,
                                        "conqueror": order.actor_id,
                                        "exile_since_tick": ctx.tick,
                                        "summary": format!(
                                            "{po_name} lost their last city {rname} to an exile revolt and entered playable exile"
                                        ),
                                    }),
                                    ChronicleTier::Historic,
                                );
                            } else if was_prev_capital {
                                let next_cap =
                                    ctx.world.graph.region_primary_site(remaining[0]);
                                if let Some(prev_act) = ctx.world.graph.actors.get_mut(&po) {
                                    prev_act.capital_site_id = next_cap;
                                }
                            }
                        }
                    }
                }

                let tier = if reclaimed {
                    ChronicleTier::Historic
                } else {
                    ChronicleTier::Notable
                };
                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::ExileRevoltIncited,
                    order.actor_id,
                    vec![rid],
                    serde_json::json!({
                        "region": rid,
                        "reclaimed": reclaimed,
                        "unrest": new_unrest,
                    }),
                    tier,
                );
                let note = if reclaimed {
                    format!("loyalist uprising in {rid} succeeded; reclaimed sovereignty (unrest={new_unrest:.2})")
                } else {
                    format!("incited loyalist revolt in {rid} (unrest={new_unrest:.2})")
                };
                Some(OrderOutcome::Accepted { note })
            }
            "petition_sanctuary" => {
                let Some(actor) = ctx.world.graph.actors.get(&order.actor_id) else {
                    return Some(OrderOutcome::Rejected { reason: "unknown actor".into() });
                };
                if !actor.active || actor.actor_kind != ActorKind::Exile {
                    return Some(OrderOutcome::Rejected {
                        reason: "petition_sanctuary requires an active Exile actor".into(),
                    });
                }
                if let Some(&cd_until) = self.exile_action_cooldown.get(&order.actor_id) {
                    if cd_until > ctx.tick {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("exile action on cooldown until tick {cd_until}"),
                        });
                    }
                }
                let Some(to_actor) = order.params.get("to_actor").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing to_actor id".into() });
                };
                if to_actor == order.actor_id {
                    return Some(OrderOutcome::Rejected {
                        reason: "cannot petition sanctuary from self".into(),
                    });
                }
                let valid_target = ctx
                    .world
                    .graph
                    .actors
                    .get(&to_actor)
                    .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                    .unwrap_or(false);
                if !valid_target {
                    return Some(OrderOutcome::Rejected {
                        reason: "target must be an active Sovereign".into(),
                    });
                }

                self.exile_action_cooldown.insert(order.actor_id, ctx.tick + 15);
                let new_backing = {
                    let b = self.exile_backing.entry(order.actor_id).or_insert(0.0);
                    *b = (*b + 0.35).min(1.0);
                    *b
                };
                let since = self.exile_since_tick.entry(order.actor_id).or_insert(ctx.tick);
                *since = (*since + 20).min(ctx.tick);

                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::ExileSanctuaryPetitioned,
                    order.actor_id,
                    vec![to_actor],
                    serde_json::json!({
                        "to_actor": to_actor,
                        "backing": new_backing,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("petitioned {to_actor} for sanctuary (backing={new_backing:.2})"),
                })
            }
            "abdicate" => {
                let is_active = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.active)
                    .unwrap_or(false);
                if !is_active {
                    return Some(OrderOutcome::Rejected { reason: "actor is not active".into() });
                }
                let epitaph = order
                    .params
                    .get("epitaph")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Stepped down from the fractured basins")
                    .to_string();

                if let Some(act) = ctx.world.graph.actors.get_mut(&order.actor_id) {
                    act.active = false;
                    act.actor_kind = ActorKind::Exile;
                    act.capital_site_id = None;
                }
                let owned_regions = ctx.world.graph.actor_regions(order.actor_id);
                for &rid in &owned_regions {
                    ctx.world.graph.region_controller.insert(rid, None);
                }
                for sid in ctx.world.graph.actor_sites(order.actor_id) {
                    ctx.world.graph.site_controller.insert(sid, None);
                }
                for army in ctx.world.graph.armies.values_mut() {
                    if army.owner_actor_id == order.actor_id {
                        army.active = false;
                    }
                }
                self.exile_since_tick.remove(&order.actor_id);

                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::ActorAbdicated,
                    order.actor_id,
                    owned_regions,
                    serde_json::json!({
                        "reason": "abdicated",
                        "epitaph": epitaph,
                    }),
                    ChronicleTier::Historic,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("abdicated: {epitaph}"),
                })
            }
            "settle_frontier" | "settle" | "charter_town" => {
                let Some(actor) = ctx.world.graph.actors.get(&order.actor_id) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "unknown actor".into(),
                    });
                };
                if !actor.active || actor.actor_kind != ActorKind::Sovereign {
                    return Some(OrderOutcome::Rejected {
                        reason: "settle_frontier requires an active Sovereign actor".into(),
                    });
                }
                let actor_name = actor.name.clone();
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region id".into(),
                    });
                };
                let Some(rname) = ctx.world.graph.regions.get(&rid).map(|r| r.name.clone()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid}"),
                    });
                };
                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    .is_some()
                {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("{rname} ({rid}) is already controlled by a sovereign"),
                    });
                }
                let has_adjacent_owned =
                    ctx.world.graph.neighbor_regions(rid).into_iter().any(|nb| {
                        ctx.world
                            .graph
                            .region_controller
                            .get(&nb)
                            .copied()
                            .flatten()
                            == Some(order.actor_id)
                    });
                if !has_adjacent_owned {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "actor must control at least one region route-adjacent to {rname} ({rid})"
                        ),
                    });
                }
                let hostile_army = ctx.world.graph.armies.values().any(|army| {
                    if !army.active || army.strength <= 0 || army.location.current_region() != rid {
                        return false;
                    }
                    if army.owner_actor_id == order.actor_id {
                        return false;
                    }
                    let owner_kind = ctx
                        .world
                        .graph
                        .actors
                        .get(&army.owner_actor_id)
                        .map(|a| a.actor_kind);
                    if owner_kind == Some(ActorKind::Mercenary) {
                        match ctx.world.merc_contracts.get(&army.owner_actor_id) {
                            None => false, // uncontracted mercenary camp is neutral
                            Some(contract) => contract.employer_actor_id != order.actor_id,
                        }
                    } else {
                        true
                    }
                });
                if hostile_army {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "cannot peacefully charter {rname} ({rid}) while a hostile army occupies the town"
                        ),
                    });
                }
                let cost = 100.0;
                let treasury = ctx
                    .world
                    .currencies
                    .get(&order.actor_id)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if treasury < cost {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "insufficient treasury coin to charter {rname} ({treasury:.1} < {cost:.1})"
                        ),
                    });
                }

                // Deduct 100 coin and transfer peaceful control of region & its sites
                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin = (curr.treasury_coin - cost).max(0.0);
                }
                ctx.world
                    .graph
                    .region_controller
                    .insert(rid, Some(order.actor_id));
                if ctx.world.worldmap.is_initialized() {
                    let anchor_xy = ctx
                        .world
                        .worldmap
                        .settlements
                        .iter_mut()
                        .find(|s| s.region_id == rid)
                        .map(|sa| {
                            sa.controller_actor = Some(order.actor_id);
                            (sa.x, sa.y)
                        });
                    if let Some((sx, sy)) = anchor_xy {
                        if ctx.world.worldmap.get_structure(sx, sy) == STRUCT_RUIN_SITE {
                            ctx.world
                                .worldmap
                                .set_structure(sx, sy, STRUCT_SETTLEMENT_HALL);
                        }
                        ctx.world
                            .worldmap
                            .set_owner_actor(sx, sy, order.actor_id.0 as u16);
                    }
                }
                for wp in &mut ctx.world.workplaces {
                    if wp.region_id == rid && wp.owner_actor.is_none() {
                        wp.owner_actor = Some(order.actor_id);
                    }
                }
                let site_ids = ctx.world.graph.regions[&rid].site_ids.clone();
                for sid in site_ids {
                    ctx.world
                        .graph
                        .site_controller
                        .insert(sid, Some(order.actor_id));
                    if let Some(site) = ctx.world.graph.sites.get_mut(&sid) {
                        site.biography.push(ProvenanceEvent {
                            tick: ctx.tick,
                            actor: Some(order.actor_id),
                            action: "chartered".into(),
                            detail: format!("Peacefully chartered into {actor_name}"),
                        });
                        if site.biography.len() > 12 {
                            let excess = site.biography.len() - 12;
                            site.biography.drain(0..excess);
                        }
                    }
                }
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == rid {
                        est.unrest = (est.unrest - 0.08).max(0.04);
                        est.loyalty = (est.loyalty + 0.08).min(0.92);
                    }
                }

                // Elevate a real living citizen of the frontier town to serve as Governor
                let gov_id = ctx.world.graph.alloc_id();
                let estate_id = ctx
                    .world
                    .graph
                    .estates
                    .values()
                    .find(|e| e.region_id == rid && e.estate_kind == EstateKind::WaterGuild)
                    .map(|e| e.id);
                let pidx = ctx
                    .world
                    .people
                    .iter()
                    .position(|p| {
                        p.alive
                            && p.region_id == rid
                            && matches!(p.role, HumanRole::Elder | HumanRole::Scribe)
                    })
                    .or_else(|| {
                        ctx.world
                            .people
                            .iter()
                            .position(|p| p.alive && p.region_id == rid)
                    });
                let (gov_name, gov_person_id) = if let Some(idx) = pidx {
                    let person = &mut ctx.world.people[idx];
                    person.role = HumanRole::Elder;
                    person.log_event(
                        ctx.tick,
                        format!("Elevated to Governor of {rname} under {actor_name}'s charter"),
                    );
                    (person.name.clone(), Some(person.id))
                } else {
                    (format!("Charter Warden #{}", gov_id.0), None)
                };

                let tempted = ctx.rng.gen_bool(0.25);
                let (loyalty, greed, ambition) = if tempted {
                    (
                        ctx.rng.gen_range(0.42f64..0.54f64),
                        ctx.rng.gen_range(0.54f64..0.70f64),
                        ctx.rng.gen_range(0.54f64..0.70f64),
                    )
                } else {
                    (
                        ctx.rng.gen_range(0.60f64..0.88f64),
                        ctx.rng.gen_range(0.14f64..0.42f64),
                        ctx.rng.gen_range(0.18f64..0.56f64),
                    )
                };
                let mut governor = Character {
                    id: gov_id,
                    name: gov_name.clone(),
                    home_actor_id: order.actor_id,
                    estate_id,
                    office: OfficeKind::Governor,
                    location_region_id: rid,
                    alive: true,
                    loyalty,
                    greed,
                    ambition,
                    self_preservation: ctx.rng.gen_range(0.25..0.72),
                    honor: ctx.rng.gen_range(0.40..0.85),
                    audit_fear: 0.10,
                    plotting_coup: false,
                    secret_food_stash: 0,
                    secret_coin_stash: 0.0,
                    memories: Vec::new(),
                    person_id: gov_person_id,
                };
                governor.push_memory(
                    ctx.tick,
                    MemoryKind::ReceivedPatronage,
                    estate_id,
                    format!("Chartered as Governor of {rname} by {actor_name}"),
                );
                ctx.world.graph.characters.insert(gov_id, governor);
                ctx.world
                    .graph
                    .office_assignment
                    .insert((rid, OfficeKind::Governor), gov_id);

                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::SuccessionAppointed,
                    gov_id,
                    vec![order.actor_id, rid],
                    serde_json::json!({
                        "name": gov_name,
                        "region": rid,
                        "estate": estate_id,
                    }),
                    ChronicleTier::Minor,
                );
                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id, gov_id],
                    serde_json::json!({
                        "region": rid,
                        "actor": order.actor_id,
                        "governor": gov_id,
                        "summary": format!(
                            "CHARTER: {actor_name} peacefully chartered frontier town {rname}; citizen {gov_name} elevated as Governor."
                        ),
                    }),
                    ChronicleTier::Historic,
                );

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "peacefully chartered frontier town {rname} ({rid}) for 100 coin; {gov_name} ({gov_id}) elevated as Governor"
                    ),
                })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        match action.action_name.as_str() {
            "set_tax" => {
                if self.coup_crisis_until.contains_key(&action.target_entity) {
                    return false;
                }
                if let Some(rate) = action.arg_f64(0, "rate") {
                    ctx.world.region_taxes.insert(action.target_entity, rate.clamp(0.05, 0.50));
                    return true;
                }
                false
            }
            "fund_estate" => {
                let kind_s = action.arg_str(0, "estate").unwrap_or("peasantry");
                let amt = action.arg_i64(1, "amount").unwrap_or(20);
                if let Some(ek) = EstateKind::parse(kind_s) {
                    for est in ctx.world.graph.estates.values_mut() {
                        if est.region_id == action.target_entity && est.estate_kind == ek {
                            est.wealth += amt;
                            est.loyalty = (est.loyalty + 0.08).min(1.0);
                            est.unrest = (est.unrest - 0.10).max(0.0);
                        }
                    }
                    if ek == EstateKind::SporeClergy {
                        if let Some(h) = self.region_heresy.get_mut(&action.target_entity) {
                            *h = (*h - 0.12).max(0.0);
                        }
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let harvest_failed_regions: Vec<RegionId> = ctx
            .bus
            .current_tick_events
            .iter()
            .filter(|e| e.kind == EventKind::HarvestFailed)
            .map(|e| e.primary_entity)
            .collect();
        let foraged_regions: Vec<RegionId> = ctx
            .bus
            .current_tick_events
            .iter()
            .filter(|e| e.kind == EventKind::ArmyForaged)
            .map(|e| e.primary_entity)
            .collect();

        let captured_regions: Vec<RegionId> = ctx
            .bus
            .events_of_kind(EventKind::RegionCaptured)
            .map(|e| e.primary_entity)
            .collect();
        for cap_rid in captured_regions {
            if self.coup_crisis_until.remove(&cap_rid).is_some() {
                if let Some(saved_tax) = self.coup_saved_tax.remove(&cap_rid) {
                    if ctx.world.region_taxes.get(&cap_rid).copied().unwrap_or(0.0) <= 0.01 {
                        ctx.world.region_taxes.insert(cap_rid, saved_tax);
                    }
                }
            }
        }

        // 1. Update regional Estates & Cultural Heresy Drift
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();

        for &rid in &rids {
            // Check / expire active 48-tick coup governance crisis
            let mut in_coup_crisis = false;
            if let Some(&(until_tick, conspirator_id)) = self.coup_crisis_until.get(&rid) {
                let conspirator_active_here = ctx
                    .world
                    .graph
                    .characters
                    .get(&conspirator_id)
                    .map(|c| {
                        c.alive
                            && ctx
                                .world
                                .graph
                                .region_controller
                                .get(&rid)
                                .copied()
                                .flatten()
                                == Some(c.home_actor_id)
                    })
                    .unwrap_or(false);
                if ctx.tick < until_tick && conspirator_active_here {
                    in_coup_crisis = true;
                } else {
                    self.coup_crisis_until.remove(&rid);
                    if let Some(saved_tax) = self.coup_saved_tax.remove(&rid) {
                        if ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.0) <= 0.01 {
                            ctx.world.region_taxes.insert(rid, saved_tax);
                        }
                    }
                }
            }

            let tax = ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.20);
            let ration = ctx.world.region_rations.get(&rid).copied().unwrap_or(1.0);
            let food_days = ctx
                .world
                .truth
                .get_measured(rid, "reported_food_days")
                .and_then(|v| v.as_i64())
                .unwrap_or(30);
            let failed_harvest = harvest_failed_regions.contains(&rid);
            let foraged = foraged_regions.contains(&rid);

            if failed_harvest && food_days < 12 && ctx.tick % 20 == 0 {
                let rname = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                for ch in ctx.world.graph.characters.values_mut() {
                    if ch.alive && ch.location_region_id == rid {
                        ch.push_memory(
                            ctx.tick,
                            MemoryKind::SurvivedFamine,
                            Some(rid),
                            format!("Survived famine in {}", rname),
                        );
                    }
                }
            }

            let mut stress = 0.0f64;
            if food_days < 15 {
                stress += 0.045;
            }
            if ration < 0.75 {
                stress += 0.025;
            }
            if tax > 0.25 {
                stress += (tax - 0.25) * 0.12;
            }
            if failed_harvest {
                stress += 0.08;
            }
            if foraged {
                stress += 0.07;
            }
            if in_coup_crisis {
                stress += 0.025;
            }

            // Wire region_ideologies (war_weariness & autonomy_vs_state) into unrest pressure
            let (war_weariness, autonomy_vs_state) = ctx
                .world
                .region_ideologies
                .get(&rid)
                .map(|st| (st.war_weariness, st.profile.autonomy_vs_state))
                .unwrap_or((0, 0));
            if war_weariness > 50 {
                stress += ((war_weariness - 50) as f64 / 50.0) * 0.025;
            }
            if autonomy_vs_state < -30 && tax > 0.15 {
                stress += ((-30 - autonomy_vs_state as i32) as f64 / 70.0) * 0.015;
            }

            let mut max_unrest = 0.0f64;
            let mut clergy_loyalty = 0.65f64;
            for est in ctx.world.graph.estates.values_mut() {
                if est.region_id != rid {
                    continue;
                }
                if stress > 0.0 {
                    est.unrest = (est.unrest + stress).min(1.0);
                    est.loyalty = (est.loyalty - stress * 0.5).max(0.05);
                } else {
                    est.unrest = (est.unrest - 0.012).max(0.02);
                    est.loyalty = (est.loyalty + 0.005).min(0.95);
                }
                if est.unrest > max_unrest {
                    max_unrest = est.unrest;
                }
                if est.estate_kind == EstateKind::SporeClergy {
                    clergy_loyalty = est.loyalty;
                }
            }

            // Hysteresis-latched UnrestSpike: fire once crossing > 0.68, re-arm below 0.45
            if max_unrest > 0.68 {
                if self.unrest_latched.insert(rid) {
                    ctx.bus.emit(
                        ctx.tick,
                        "politics.v1",
                        EventKind::UnrestSpike,
                        rid,
                        vec![],
                        serde_json::json!({ "unrest": max_unrest }),
                        ChronicleTier::Notable,
                    );
                }
            } else if max_unrest < 0.45 {
                self.unrest_latched.remove(&rid);
            }

            // Local heresy grows when clergy loyalty drops or unrest is high, decays when calm
            let h = self.region_heresy.entry(rid).or_insert(0.10);
            if clergy_loyalty < 0.55 || max_unrest > 0.50 {
                *h = (*h + 0.015).min(1.0);
            } else {
                *h = (*h - 0.004).max(0.02);
            }
        }

        // Bounded neighbor heresy diffusion every 4 ticks: max 0.010 / 4 ticks (0.0025/tick) < 0.004/tick calm decay
        if ctx.tick % 4 == 0 {
            let heresy_snap = self.region_heresy.clone();
            let mut heresy_spread: BTreeMap<RegionId, f64> = BTreeMap::new();
            for &src_rid in &rids {
                let src_h = heresy_snap.get(&src_rid).copied().unwrap_or(0.0);
                if src_h <= 0.60 {
                    continue;
                }
                for nb in ctx.world.graph.neighbor_regions(src_rid) {
                    let dst_h = heresy_snap.get(&nb).copied().unwrap_or(0.10);
                    if src_h > dst_h + 0.15 {
                        let delta = ((src_h - dst_h) * 0.006).min(0.010);
                        let entry = heresy_spread.entry(nb).or_insert(0.0);
                        *entry = (*entry + delta).min(0.010);
                    }
                }
            }
            for (nb, d) in heresy_spread {
                if let Some(h) = self.region_heresy.get_mut(&nb) {
                    *h = (*h + d).min(1.0);
                }
            }
        }

        // Hysteresis-latched HeresyEmerged: fire once crossing > 0.62, re-arm below 0.38
        for &rid in &rids {
            let h = self.region_heresy.get(&rid).copied().unwrap_or(0.10);
            if h > 0.62 {
                if self.heresy_latched.insert(rid) {
                    ctx.bus.emit(
                        ctx.tick,
                        "politics.v1",
                        EventKind::HeresyEmerged,
                        rid,
                        vec![],
                        serde_json::json!({ "heresy_pressure": h }),
                        ChronicleTier::Notable,
                    );
                }
            } else if h < 0.38 {
                self.heresy_latched.remove(&rid);
            }
        }

        // 2. Named Officials: Skimming, HideFailure, and Coup Plots
        let char_ids: Vec<CharacterId> = ctx.world.graph.characters.keys().copied().collect();
        let mut pending_coups: Vec<(CharacterId, ActorId, RegionId)> = Vec::new();

        for cid in char_ids {
            let Some(ch) = ctx.world.graph.characters.get(&cid).cloned() else { continue };
            if !ch.alive {
                continue;
            }
            // Audit fear slowly decays over time if no audits happen
            ctx.world.graph.characters.get_mut(&cid).unwrap().audit_fear = (ch.audit_fear - 0.004).max(0.05);

            let owner = ch.home_actor_id;
            let rid = ch.location_region_id;
            let is_capital = ctx.world.graph.actor_capital_region(owner) == Some(rid);

            // A) Incentive-driven Embezzlement (`CoverEmbezzlement`) — non-capital Governors only
            if ch.office == OfficeKind::Governor && !is_capital && ctx.tick % 15 == 0 {
                let owner_still_controls = ctx.world.graph.region_controller.get(&rid).copied().flatten() == Some(owner);
                if owner_still_controls && ch.greed > (ch.loyalty + ch.audit_fear + 0.04) {
                    let real_food = ctx
                        .world
                        .truth
                        .get_measured(rid, "stocks.food")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(0);
                    if real_food > 70 {
                        let skim = ((real_food as f64) * ctx.rng.gen_range(0.18..0.32)).round() as i64;
                        if skim > 10 {
                            if let Some(primary_sid) = ctx.world.graph.region_primary_site(rid) {
                                ctx.world
                                    .pending_stock_deltas
                                    .push((primary_sid, ResourceKind::Food, -skim));
                                if let Some(gov) = ctx.world.graph.characters.get_mut(&cid) {
                                    gov.secret_food_stash += skim;
                                }
                                ctx.bus.emit(
                                    ctx.tick,
                                    "politics.v1",
                                    EventKind::SkimCommitted,
                                    rid,
                                    vec![cid, owner],
                                    serde_json::json!({ "governor": cid, "amount": skim }),
                                    ChronicleTier::Minor,
                                );
                                ctx.bus.push_deception(DeceptionIntent {
                                    tick: ctx.tick,
                                    target_actor_id: owner,
                                    entity_id: rid,
                                    field: "stocks.food".into(),
                                    perpetrator: cid,
                                    motive: DeceptionMotive::CoverEmbezzlement,
                                    delta_add: Some(skim as f64),
                                    override_value: None,
                                    summary: format!("{} skimmed {} food; padded granary ledger", ch.name, skim),
                                });
                            }
                        }
                    }
                }
            }

            // B) Tyrant's Dilemma (`HideFailure`) — only when a real disaster happened AND fear > honor!
            if ch.office == OfficeKind::Governor && !is_capital {
                let purges = ctx.world.actor_purge_count.get(&owner).copied().unwrap_or(0) as f64;
                let fear_score = ch.self_preservation + purges * 0.12;
                let reg_unrest = region_avg_unrest(&ctx.world.graph, rid);
                if (harvest_failed_regions.contains(&rid) || reg_unrest > 0.55)
                    && fear_score > (ch.honor + ch.loyalty)
                {
                    let hidden_unrest = (reg_unrest * 0.50).max(0.10);
                    ctx.bus.emit(
                        ctx.tick,
                        "politics.v1",
                        EventKind::FailureHidden,
                        rid,
                        vec![cid, owner],
                        serde_json::json!({ "governor": cid, "true_unrest": reg_unrest, "reported_unrest": hidden_unrest }),
                        ChronicleTier::Minor,
                    );
                    ctx.bus.push_deception(DeceptionIntent {
                        tick: ctx.tick,
                        target_actor_id: owner,
                        entity_id: rid,
                        field: "unrest".into(),
                        perpetrator: cid,
                        motive: DeceptionMotive::HideFailure,
                        delta_add: None,
                        override_value: Some(FieldValue::Float(hidden_unrest)),
                        summary: format!("{} downplayed regional crisis to avoid sovereign wrath", ch.name),
                    });
                }
            }

            // C) Coup Plotting & Concealment (deliberate multi-season build-up with post-coup cooldown)
            if matches!(ch.office, OfficeKind::Governor | OfficeKind::General) {
                let reg_unrest = region_avg_unrest(&ctx.world.graph, rid);
                let estate_disloyal = ch
                    .estate_id
                    .and_then(|eid| ctx.world.graph.estates.get(&eid))
                    .map(|e| e.loyalty < 0.42)
                    .unwrap_or(false);
                let cooling_down = self
                    .region_coup_cooldown
                    .get(&rid)
                    .map(|&until| ctx.tick < until)
                    .unwrap_or(false);

                let (war_weariness, autonomy_vs_state) = ctx
                    .world
                    .region_ideologies
                    .get(&rid)
                    .map(|st| (st.war_weariness, st.profile.autonomy_vs_state))
                    .unwrap_or((0, 0));
                let ideo_coup_pressure = (war_weariness > 50 && reg_unrest > 0.50)
                    || (autonomy_vs_state < -30 && !is_capital && reg_unrest > 0.50);

                let should_plot = !cooling_down
                    && ((ch.loyalty < 0.30 && ch.ambition > 0.62)
                        || (reg_unrest > 0.74 && ch.ambition > 0.56)
                        || (estate_disloyal && reg_unrest > 0.70)
                        || (ideo_coup_pressure && ch.ambition > 0.45));

                if should_plot {
                    ctx.world.graph.characters.get_mut(&cid).unwrap().plotting_coup = true;
                    let wear_bonus = if war_weariness > 50 {
                        ((war_weariness - 50) as f64 / 50.0) * 0.006
                    } else {
                        0.0
                    };
                    let auto_bonus = if autonomy_vs_state < -30 {
                        ((-30 - autonomy_vs_state as i32) as f64 / 70.0) * 0.005
                    } else {
                        0.0
                    };
                    let prog = self.coup_progress.entry(cid).or_insert(0.0);
                    *prog += 0.005
                        + (reg_unrest - 0.55).max(0.0) * 0.015
                        + wear_bonus
                        + auto_bonus;

                    // Conspirators actively conceal heresy/unrest in their province
                    if !is_capital {
                        ctx.bus.push_deception(DeceptionIntent {
                            tick: ctx.tick,
                            target_actor_id: owner,
                            entity_id: rid,
                            field: "heresy_pressure".into(),
                            perpetrator: cid,
                            motive: DeceptionMotive::ConcealPlot,
                            delta_add: None,
                            override_value: Some(FieldValue::Float(0.12)),
                            summary: format!("{} concealed growing conspiracy in {}", ch.name, rid),
                        });
                    }

                    if *prog >= 1.0 {
                        *prog = 0.0;
                        pending_coups.push((cid, owner, rid));
                    }
                } else {
                    ctx.world.graph.characters.get_mut(&cid).unwrap().plotting_coup = false;
                    if let Some(p) = self.coup_progress.get_mut(&cid) {
                        *p = (*p - 0.02).max(0.0);
                    }
                }
            }
        }

        // 3. Resolve Domestic Palace Crises & Civic Revolts (no NPC Freehold faction spawning!)
        for (conspirator_id, old_owner, rid) in pending_coups {
            if self
                .region_coup_cooldown
                .get(&rid)
                .map(|&until| ctx.tick < until)
                .unwrap_or(false)
            {
                continue;
            }
            let owned_regions = ctx.world.graph.actor_regions(old_owner);
            if !owned_regions.contains(&rid) {
                continue;
            }
            let cname = ctx.world.graph.characters[&conspirator_id].name.clone();
            let rname = ctx
                .world
                .graph
                .regions
                .get(&rid)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| rid.to_string());
            let cap_site = ctx.world.graph.region_primary_site(rid);

            // Drain conspirator's secret food stash into local public/rebel hands, record LedCoup
            // memory, and drop loyalty to 0.15 (flagging them for `! purge` or reform).
            let mut stash = 0i64;
            if let Some(ch) = ctx.world.graph.characters.get_mut(&conspirator_id) {
                ch.loyalty = 0.15;
                ch.plotting_coup = false;
                ch.push_memory(
                    ctx.tick,
                    MemoryKind::LedCoup,
                    Some(rid),
                    format!("Instigated palace crisis and civic revolt in {}", rname),
                );
                if ch.secret_food_stash > 0 {
                    stash = ch.secret_food_stash;
                    ch.secret_food_stash = 0;
                }
            }
            if stash > 0 {
                if let Some(primary_sid) = cap_site {
                    ctx.world
                        .pending_stock_deltas
                        .push((primary_sid, ResourceKind::Food, stash));
                }
            }

            // Strictly conserved transfer of up to 45 coin from sovereign treasury into local citizens' coin_savings
            let avail_treasury = ctx
                .world
                .currencies
                .get(&old_owner)
                .map(|c| c.treasury_coin.max(0.0))
                .unwrap_or(0.0);
            let want_cents = ((avail_treasury.min(45.0)) * 100.0).round() as i64;
            let mut local_recipients: Vec<(u32, usize)> = ctx
                .world
                .people
                .iter()
                .enumerate()
                .filter(|(_, p)| p.alive && p.region_id == rid)
                .map(|(idx, p)| (p.id, idx))
                .collect();
            if local_recipients.is_empty() {
                local_recipients = ctx
                    .world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && owned_regions.contains(&p.region_id))
                    .map(|(idx, p)| (p.id, idx))
                    .collect();
            }
            local_recipients.sort_by_key(|&(pid, _)| pid);

            let mut transferred_cents: i64 = 0;
            if want_cents > 0 && !local_recipients.is_empty() {
                let n = local_recipients.len() as i64;
                let base = want_cents / n;
                let rem = want_cents % n;
                for (k, &(_, pi)) in local_recipients.iter().enumerate() {
                    let pay = base + if (k as i64) < rem { 1 } else { 0 };
                    if pay > 0 {
                        let p = &mut ctx.world.people[pi];
                        let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                        p.coin_savings = ((cur_cents + pay) as f64) / 100.0;
                        transferred_cents += pay;
                    }
                }
            }
            let transferred_coin = (transferred_cents as f64) / 100.0;
            if transferred_cents > 0 {
                if let Some(curr) = ctx.world.currencies.get_mut(&old_owner) {
                    let cur_cents = (curr.treasury_coin.max(0.0) * 100.0).round() as i64;
                    curr.treasury_coin = ((cur_cents - transferred_cents).max(0) as f64) / 100.0;
                }
            }

            // Impose a real 48-tick regional unrest & governance crisis: halt outgoing taxes until purged/stabilized
            let crisis_until = ctx.tick + 48;
            let prev_tax = ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.20);
            self.coup_saved_tax.entry(rid).or_insert(prev_tax);
            ctx.world.region_taxes.insert(rid, 0.0);
            self.coup_crisis_until
                .insert(rid, (crisis_until, conspirator_id));

            // Spike region unrest (+0.22, capped at 0.95) & shake estate loyalty sharply
            for est in ctx.world.graph.estates.values_mut() {
                if est.region_id == rid {
                    est.unrest = (est.unrest + 0.22).min(0.95);
                    est.loyalty = (est.loyalty - 0.18).max(0.08);
                }
            }

            // Damage local infrastructure slightly (sluice/site integrity -= 0.08)
            let site_ids = ctx.world.graph.regions[&rid].site_ids.clone();
            for sid in site_ids {
                if let Some(site) = ctx.world.graph.sites.get_mut(&sid) {
                    if matches!(site.site_kind, SiteKind::Sluice | SiteKind::Settlement) {
                        site.integrity = (site.integrity - 0.08).max(0.10);
                    }
                }
            }

            // Enforce post-crisis cooldown so a single governor doesn't fire every tick
            self.region_coup_cooldown.insert(rid, ctx.tick + 90);

            ctx.bus.emit(
                ctx.tick,
                "politics.v1",
                EventKind::CoupLaunched,
                rid,
                vec![conspirator_id, old_owner],
                serde_json::json!({
                    "kind": "palace_crisis",
                    "conspirator": cname,
                    "owner": old_owner,
                    "treasury_loss": transferred_coin,
                    "seized_to_citizens": transferred_coin,
                    "crisis_until_tick": crisis_until,
                    "stash_dispersed": stash,
                    "summary": format!(
                        "Palace crisis in {rname}: {cname} incited a 48-tick civic revolt ({transferred_coin:.0} coin seized into local hands, taxes halted, +0.22 unrest, sluice integrity -0.08)"
                    ),
                }),
                ChronicleTier::Historic,
            );
        }

        // 4. Playable Exile timeout: dissolve exile courts after 180 ticks without a hold
        let active_exiles: Vec<ActorId> = ctx
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Exile)
            .map(|a| a.id)
            .collect();
        for aid in active_exiles {
            let since = *self.exile_since_tick.entry(aid).or_insert(ctx.tick);
            if ctx.tick.saturating_sub(since) >= 180 {
                if let Some(act) = ctx.world.graph.actors.get_mut(&aid) {
                    act.active = false;
                    act.capital_site_id = None;
                }
                self.exile_since_tick.remove(&aid);
                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::ActorAbdicated,
                    aid,
                    vec![],
                    serde_json::json!({
                        "reason": "exile_support_exhausted",
                        "epitaph": "Exile court dissolved after six seasons without a hold",
                    }),
                    ChronicleTier::Historic,
                );
            }
        }

        // 5. Vendetta & Disloyal Official Intel Leaks (every 20 ticks)
        if ctx.tick % 20 == 0 {
            let active_sovereigns: Vec<ActorId> = ctx
                .world
                .graph
                .actors
                .values()
                .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                .map(|a| a.id)
                .collect();

            let leakers: Vec<(CharacterId, String, ActorId, RegionId)> = ctx
                .world
                .graph
                .characters
                .values()
                .filter(|ch| {
                    if !ch.alive {
                        return false;
                    }
                    let has_vendetta = ctx.world.graph.relationships.iter().any(|e| {
                        e.from == ch.id
                            && e.to == ch.home_actor_id
                            && e.kind == RelationKind::Vendetta
                    });
                    has_vendetta || (ch.loyalty < 0.25 && ch.greed > 0.62)
                })
                .map(|ch| (ch.id, ch.name.clone(), ch.home_actor_id, ch.location_region_id))
                .collect();

            for (leaker_id, leaker_name, from_actor, rid) in leakers {
                let Some(&rival_id) = active_sovereigns.iter().find(|&&aid| aid != from_actor) else {
                    continue;
                };
                let leaked_fields: Vec<(&'static str, FieldValue)> =
                    ["stocks.food", "unrest", "garrison_strength"]
                        .iter()
                        .filter_map(|&key| {
                            ctx.world
                                .truth
                                .get_measured(rid, key)
                                .cloned()
                                .map(|val| (key, val))
                        })
                        .collect();
                if leaked_fields.is_empty() {
                    continue;
                }
                let ledger = ctx
                    .world
                    .ledgers
                    .entry(rival_id)
                    .or_insert_with(|| EpistemicLedger::new(rival_id));
                for (key, val) in leaked_fields {
                    ledger.upsert_field(
                        rid,
                        EntityKind::Region,
                        key,
                        BeliefRecord {
                            value: val,
                            observed_tick: ctx.tick,
                            received_tick: ctx.tick,
                            source: InfoSource::SpyReport(leaker_id),
                            audit_status: AuditStatus::Unverified,
                            deception_trace: None,
                        },
                    );
                }
                ctx.bus.emit(
                    ctx.tick,
                    "politics.v1",
                    EventKind::IntelLeaked,
                    leaker_id,
                    vec![rid, rival_id, from_actor],
                    serde_json::json!({
                        "leaker": leaker_name,
                        "region": rid,
                        "to_actor": rival_id,
                        "from_actor": from_actor,
                    }),
                    ChronicleTier::Notable,
                );
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            let unrest = region_avg_unrest(&world.graph, rid);
            let heresy = self.region_heresy.get(&rid).copied().unwrap_or(0.0);
            world.truth.set_measured(rid, "unrest", FieldValue::Float(unrest));
            world.truth.set_measured(rid, "heresy_pressure", FieldValue::Float(heresy));

            if heresy > 0.45 {
                world.truth.add_symptom(rid, "sym:whispered_creed");
            }
            let any_plot = world
                .graph
                .characters
                .values()
                .any(|c| c.alive && c.location_region_id == rid && c.plotting_coup);
            if any_plot {
                world.truth.add_symptom(rid, "sym:banner_restless");
            }
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap()
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn region_avg_unrest(graph: &EntityGraph, rid: RegionId) -> f64 {
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for e in graph.estates.values() {
        if e.region_id == rid {
            sum += e.unrest;
            cnt += 1;
        }
    }
    if cnt == 0 { 0.0 } else { sum / cnt as f64 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    #[test]
    fn heresy_diffusion_bounded_and_hysteresis_latched() {
        let cfg = LegendsConfig::default();
        let (mut world, mut bus) = LegendsGenerator::generate("p3b_heresy_latch", 93001, &cfg);
        let mut pol = PoliticsV1::default();
        let mut rng = ChaCha8Rng::seed_from_u64(93001);

        let src_rid = world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| !world.graph.neighbor_regions(rid).is_empty())
            .expect("expected a region with at least one neighbor");
        let nb_rid = world.graph.neighbor_regions(src_rid)[0];

        let all_rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for &rid in &all_rids {
            world.region_taxes.insert(rid, 0.15);
            world.region_rations.insert(rid, 1.0);
            world
                .truth
                .set_measured(rid, "reported_food_days", FieldValue::Int(30));
            pol.region_heresy
                .insert(rid, if rid == src_rid { 0.55 } else { 0.15 });
        }

        // Phase 1: keep src_rid stressed for 120 ticks while all other regions stay calm
        for t in 1..=120u64 {
            for est in world.graph.estates.values_mut() {
                if est.region_id == src_rid {
                    est.loyalty = 0.25;
                    est.unrest = 0.72;
                } else {
                    est.loyalty = 0.85;
                    est.unrest = 0.05;
                }
            }
            bus.current_tick_events.clear();
            let mut ctx = TickCtx {
                tick: t,
                rng: &mut rng,
                world: &mut world,
                bus: &mut bus,
            };
            pol.tick(&mut ctx);
        }

        let src_heresies = bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::HeresyEmerged && e.primary_entity == src_rid)
            .count();
        assert_eq!(
            src_heresies, 1,
            "expected hysteresis latch to emit HeresyEmerged exactly once on src_rid, got {src_heresies}"
        );
        let nb_heresy = pol.region_heresy.get(&nb_rid).copied().unwrap_or(0.0);
        assert!(
            nb_heresy < 0.25,
            "expected calm neighbor heresy to stay bounded below 0.25 despite adjacent 1.0 source, got {nb_heresy}"
        );

        // Phase 2: calm src_rid down until heresy drops below 0.38 and clears latch
        for t in 121..=310u64 {
            for est in world.graph.estates.values_mut() {
                est.loyalty = 0.85;
                est.unrest = 0.05;
            }
            bus.current_tick_events.clear();
            let mut ctx = TickCtx {
                tick: t,
                rng: &mut rng,
                world: &mut world,
                bus: &mut bus,
            };
            pol.tick(&mut ctx);
        }
        assert!(
            !pol.heresy_latched.contains(&src_rid),
            "expected heresy_latched to reset after heresy fell below 0.38 (now {:?})",
            pol.region_heresy.get(&src_rid)
        );

        // Phase 3: stress src_rid again -> should fire a 2nd HeresyEmerged once crossing > 0.62
        for t in 311..=360u64 {
            for est in world.graph.estates.values_mut() {
                if est.region_id == src_rid {
                    est.loyalty = 0.25;
                    est.unrest = 0.72;
                } else {
                    est.loyalty = 0.85;
                    est.unrest = 0.05;
                }
            }
            bus.current_tick_events.clear();
            let mut ctx = TickCtx {
                tick: t,
                rng: &mut rng,
                world: &mut world,
                bus: &mut bus,
            };
            pol.tick(&mut ctx);
        }
        let src_heresies_after = bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::HeresyEmerged && e.primary_entity == src_rid)
            .count();
        assert_eq!(
            src_heresies_after, 2,
            "expected HeresyEmerged to re-arm after recovery and fire a 2nd time, got {src_heresies_after}"
        );
    }

    #[test]
    fn coup_conserves_coin_and_imposes_48_tick_tax_crisis() {
        let cfg = LegendsConfig::default();
        let (mut world, mut bus) = LegendsGenerator::generate("p3b_coup_coin", 93002, &cfg);
        let mut pol = PoliticsV1::default();
        let mut rng = ChaCha8Rng::seed_from_u64(93002);

        let (gov_id, owner_id, rid) = world
            .graph
            .office_assignment
            .iter()
            .find_map(|(&(rid, office), &cid)| {
                if office != OfficeKind::Governor {
                    return None;
                }
                let owner = world.graph.region_controller.get(&rid).copied().flatten()?;
                if world.graph.actor_capital_region(owner) == Some(rid) {
                    return None;
                }
                let ch = world.graph.characters.get(&cid)?;
                if ch.alive && ch.home_actor_id == owner {
                    Some((cid, owner, rid))
                } else {
                    None
                }
            })
            .expect("expected non-capital alive governor");

        world.region_taxes.insert(rid, 0.22);
        if let Some(curr) = world.currencies.get_mut(&owner_id) {
            curr.treasury_coin = 200.0;
        }
        if let Some(ch) = world.graph.characters.get_mut(&gov_id) {
            ch.loyalty = 0.10;
            ch.ambition = 0.90;
        }
        for est in world.graph.estates.values_mut() {
            if est.region_id == rid {
                est.unrest = 0.85;
                est.loyalty = 0.25;
            }
        }
        pol.coup_progress.insert(gov_id, 0.995);

        let total_coin = |w: &WorldState| -> f64 {
            let t: f64 = w.currencies.values().map(|c| c.treasury_coin).sum();
            let p: f64 = w.people.iter().map(|p| p.coin_savings).sum();
            let b: f64 = w.exchange_houses.values().map(|h| h.reserve_coin).sum();
            t + p + b
        };
        let coin_before = total_coin(&world);
        let treasury_before = world.currencies[&owner_id].treasury_coin;

        // Tick 1 launches the coup
        {
            let mut ctx = TickCtx {
                tick: 1,
                rng: &mut rng,
                world: &mut world,
                bus: &mut bus,
            };
            pol.tick(&mut ctx);
        }

        let coin_after = total_coin(&world);
        assert!(
            (coin_before - coin_after).abs() < 1e-6,
            "expected strict coin conservation on coup ({coin_before:.2} vs {coin_after:.2})"
        );
        assert!(
            (world.currencies[&owner_id].treasury_coin - (treasury_before - 45.0)).abs() < 1e-6,
            "expected 45.0 coin deducted from sovereign treasury"
        );
        assert_eq!(
            world.region_taxes.get(&rid).copied(),
            Some(0.0),
            "expected outgoing regional taxes halted during 48-tick palace crisis"
        );
        assert!(
            pol.coup_crisis_until.contains_key(&rid),
            "expected active 48-tick governance crisis tracked on region"
        );

        // Advance past the 48-tick crisis window -> tax rate should restore cleanly
        for t in 2..=50u64 {
            bus.current_tick_events.clear();
            let mut ctx = TickCtx {
                tick: t,
                rng: &mut rng,
                world: &mut world,
                bus: &mut bus,
            };
            pol.tick(&mut ctx);
        }
        assert!(
            !pol.coup_crisis_until.contains_key(&rid),
            "expected palace crisis to expire after 48 ticks"
        );
        assert!(
            (world.region_taxes.get(&rid).copied().unwrap_or(0.0) - 0.22).abs() < 1e-6,
            "expected saved regional tax rate (0.22) restored after crisis"
        );
    }
}
