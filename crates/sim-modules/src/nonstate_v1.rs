use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::BTreeSet;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct NonStateV1 {
    #[serde(default)]
    pub processed_default_seqs: BTreeSet<u64>,
}

fn ensure_currency(world: &mut WorldState, actor_id: ActorId) -> &mut CurrencyState {
    world
        .currencies
        .entry(actor_id)
        .or_insert_with(|| CurrencyState::new(actor_id, format!("C{}", actor_id.0)))
}

fn route_merc_armies(
    world: &mut WorldState,
    merc_id: ActorId,
    dest_r: RegionId,
    only_if_idle: bool,
) {
    let planned: Vec<(ArmyId, Vec<RegionId>)> = world
        .graph
        .armies
        .values()
        .filter(|a| {
            a.active
                && a.strength > 0
                && a.owner_actor_id == merc_id
                && (!only_if_idle
                    || (a.path.is_empty() && !matches!(a.location, EntityLocation::OnRoute { .. })))
        })
        .filter_map(|a| {
            let start_r = a.location.current_region();
            if start_r == dest_r {
                return None;
            }
            world
                .graph
                .shortest_path(start_r, dest_r)
                .map(|path| (a.id, path))
        })
        .collect();

    for (aid, path) in planned {
        if let Some(army) = world.graph.armies.get_mut(&aid) {
            army.path = path;
        }
    }
}

fn region_avg_unrest(world: &WorldState, rid: RegionId) -> f64 {
    let mut sum = 0.0;
    let mut cnt = 0usize;
    for est in world.graph.estates.values() {
        if est.region_id == rid {
            sum += est.unrest;
            cnt += 1;
        }
    }
    if cnt == 0 {
        0.0
    } else {
        sum / cnt as f64
    }
}

fn region_avg_survival(world: &WorldState, rid: RegionId) -> f64 {
    let Some(sid) = world.graph.region_primary_site(rid) else {
        return 1.0;
    };
    let Some(cohorts) = world.pops.get(&sid) else {
        return 1.0;
    };
    let mut total = 0i64;
    let mut wsum = 0.0;
    for c in cohorts {
        let sz = c.size.max(0);
        total += sz;
        wsum += (sz as f64) * c.need_survival;
    }
    if total == 0 {
        1.0
    } else {
        wsum / total as f64
    }
}

impl SimModule for NonStateV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "nonstate.v1".to_string(),
            slot: Some("nonstate".to_string()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec!["pops.v1".into()],
            metrics: vec![],
            symptoms: vec![],
            order_verbs: vec![OrderVerbSpec {
                verb: "hire_mercs".into(),
                summary: "Hire or outbid a Mercenary Free-Company (merc_actor, payment, region?)"
                    .into(),
            }],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "hire_mercs" => {
                let Some(employer) = ctx.world.graph.actors.get(&order.actor_id) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "unknown actor".into(),
                    });
                };
                if !employer.active
                    || !matches!(
                        employer.actor_kind,
                        ActorKind::Sovereign | ActorKind::Exile
                    )
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "hire_mercs requires an active Sovereign or Exile actor".into(),
                    });
                }
                let employer_kind = employer.actor_kind;

                let merc_id = if let Some(raw_merc) = order.params.get("merc_actor") {
                    let Some(mid) = raw_merc.as_entity() else {
                        return Some(OrderOutcome::Rejected {
                            reason: "invalid merc_actor id".into(),
                        });
                    };
                    let valid = ctx
                        .world
                        .graph
                        .actors
                        .get(&mid)
                        .map(|a| a.active && a.actor_kind == ActorKind::Mercenary)
                        .unwrap_or(false);
                    if !valid {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("{mid} is not an active Mercenary Free-Company"),
                        });
                    }
                    mid
                } else {
                    let Some(mid) = ctx
                        .world
                        .graph
                        .actors
                        .values()
                        .find(|a| a.active && a.actor_kind == ActorKind::Mercenary)
                        .map(|a| a.id)
                    else {
                        return Some(OrderOutcome::Rejected {
                            reason: "no active Mercenary Free-Company available".into(),
                        });
                    };
                    mid
                };

                let merc_name = ctx.world.graph.actors[&merc_id].name.clone();

                let requested_payment = order
                    .params
                    .get("payment")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(200.0)
                    .clamp(80.0, 1500.0);

                let target_region = if let Some(raw_reg) = order.params.get("region") {
                    let Some(rid) = raw_reg.as_entity() else {
                        return Some(OrderOutcome::Rejected {
                            reason: "invalid target region id".into(),
                        });
                    };
                    if !ctx.world.graph.regions.contains_key(&rid) {
                        return Some(OrderOutcome::Rejected {
                            reason: format!("unknown target region {rid}"),
                        });
                    }
                    Some(rid)
                } else {
                    None
                };

                let (payment, deduct_from_employer) = if employer_kind == ActorKind::Sovereign {
                    let avail = ctx
                        .world
                        .currencies
                        .get(&order.actor_id)
                        .map(|c| c.treasury_coin)
                        .unwrap_or(0.0);
                    if avail < requested_payment {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "insufficient treasury coin ({avail:.1} < {requested_payment:.1})"
                            ),
                        });
                    }
                    (requested_payment, true)
                } else {
                    let avail = ctx
                        .world
                        .currencies
                        .get(&order.actor_id)
                        .map(|c| c.treasury_coin)
                        .unwrap_or(0.0);
                    if avail >= requested_payment {
                        (requested_payment, true)
                    } else {
                        // Exiles without sufficient coin may sign a 120.0 credit-pledge contract
                        (requested_payment.min(120.0), false)
                    }
                };

                let prev_contract = ctx.world.merc_contracts.get(&merc_id).cloned();
                let mut outbid_prev: Option<ActorId> = None;
                if let Some(prev) = &prev_contract {
                    if prev.employer_actor_id != order.actor_id {
                        let min_outbid = prev.coin_per_season * 1.25;
                        if payment + 1e-9 < min_outbid {
                            return Some(OrderOutcome::Rejected {
                                reason: format!(
                                    "must offer at least {min_outbid:.1} coin (1.25x current {:.1}) to outbid {}",
                                    prev.coin_per_season, prev.employer_actor_id
                                ),
                            });
                        }
                        outbid_prev = Some(prev.employer_actor_id);
                    }
                }

                if deduct_from_employer {
                    let emp_curr = ensure_currency(ctx.world, order.actor_id);
                    emp_curr.treasury_coin = (emp_curr.treasury_coin - payment).max(0.0);
                    let merc_curr = ensure_currency(ctx.world, merc_id);
                    merc_curr.treasury_coin += payment;
                }

                if let Some(prev_employer) = outbid_prev {
                    ctx.bus.emit(
                        ctx.tick,
                        "nonstate.v1",
                        EventKind::MercenaryDefected,
                        merc_id,
                        vec![prev_employer, order.actor_id],
                        serde_json::json!({
                            "merc_name": merc_name,
                            "prev_employer": prev_employer,
                            "new_employer": order.actor_id,
                            "reason": "outbid",
                        }),
                        ChronicleTier::Historic,
                    );
                }

                ctx.world.merc_contracts.insert(
                    merc_id,
                    MercenaryContract {
                        merc_actor_id: merc_id,
                        employer_actor_id: order.actor_id,
                        coin_per_season: payment,
                        until_tick: ctx.tick + 60,
                        target_region,
                    },
                );

                if let Some(dest_r) = target_region {
                    route_merc_armies(ctx.world, merc_id, dest_r, false);
                }

                ctx.bus.emit(
                    ctx.tick,
                    "nonstate.v1",
                    EventKind::MercenaryContracted,
                    merc_id,
                    vec![order.actor_id],
                    serde_json::json!({
                        "merc_name": merc_name,
                        "employer": order.actor_id,
                        "payment": payment,
                        "target_region": target_region,
                    }),
                    ChronicleTier::Notable,
                );

                let note = match target_region {
                    Some(rid) => format!(
                        "contracted {merc_name} ({merc_id}) for {payment:.1} coin/season targeting {rid}"
                    ),
                    None => format!(
                        "contracted {merc_name} ({merc_id}) for {payment:.1} coin/season"
                    ),
                };
                Some(OrderOutcome::Accepted { note })
            }
            _ => None,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        // A. Merchant Syndicate Customs Seizure & Revenue
        let defaults: Vec<(u64, ActorId)> = ctx
            .bus
            .events_of_kind(EventKind::DebtDefaulted)
            .map(|e| (e.seq, e.primary_entity))
            .collect();

        for (seq, defaulter_id) in defaults {
            if !self.processed_default_seqs.insert(seq) {
                continue;
            }
            let is_sovereign = ctx
                .world
                .graph
                .actors
                .get(&defaulter_id)
                .map(|a| a.actor_kind == ActorKind::Sovereign)
                .unwrap_or(false);
            if !is_sovereign {
                continue;
            }
            let Some(synd_id) = ctx
                .world
                .graph
                .actors
                .values()
                .find(|a| a.active && a.actor_kind == ActorKind::Syndicate)
                .map(|a| a.id)
            else {
                continue;
            };

            let cap_rid = ctx.world.graph.actor_capital_region(defaulter_id);
            let unseized: Vec<RegionId> = ctx
                .world
                .graph
                .actor_regions(defaulter_id)
                .into_iter()
                .filter(|rid| !ctx.world.seized_customs.contains_key(rid))
                .collect();
            let chosen_rid = unseized
                .iter()
                .copied()
                .find(|&rid| Some(rid) != cap_rid)
                .or_else(|| unseized.first().copied());

            if let Some(rid) = chosen_rid {
                ctx.world.seized_customs.insert(rid, synd_id);
                ctx.bus.emit(
                    ctx.tick,
                    "nonstate.v1",
                    EventKind::CustomsSeized,
                    rid,
                    vec![synd_id, defaulter_id],
                    serde_json::json!({
                        "syndicate": synd_id,
                        "defaulter": defaulter_id,
                        "region": rid,
                    }),
                    ChronicleTier::Historic,
                );
            }
        }

        if ctx.tick % 15 == 0 {
            let seized: Vec<(RegionId, ActorId)> = ctx
                .world
                .seized_customs
                .iter()
                .map(|(&rid, &synd_id)| (rid, synd_id))
                .collect();
            for (rid, synd_id) in seized {
                let ctrl_opt = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten();
                if let Some(ctrl_id) = ctrl_opt {
                    let debtor_treasury = ctx
                        .world
                        .currencies
                        .get(&ctrl_id)
                        .map(|c| c.treasury_coin.max(0.0))
                        .unwrap_or(0.0);
                    let pay = ((18.0_f64.min(debtor_treasury)) * 100.0).round() / 100.0;
                    if pay > 0.0 {
                        if let Some(dc) = ctx.world.currencies.get_mut(&ctrl_id) {
                            dc.treasury_coin =
                                (((dc.treasury_coin - pay).max(0.0)) * 100.0).round() / 100.0;
                        }
                        let sc = ensure_currency(ctx.world, synd_id);
                        sc.treasury_coin = ((sc.treasury_coin + pay) * 100.0).round() / 100.0;
                    }
                }

                let release = ctrl_opt
                    .and_then(|ctrl_id| ctx.world.currencies.get(&ctrl_id))
                    .map(|c| c.credit_frozen_until <= ctx.tick && c.fx_vs_salvage >= 0.85)
                    .unwrap_or(false);
                if release {
                    ctx.world.seized_customs.remove(&rid);
                }
            }
        }

        // B. Mercenary Upkeep & Defection (every 30 ticks)
        if ctx.tick % 30 == 0 {
            let contracts: Vec<(ActorId, MercenaryContract)> = ctx
                .world
                .merc_contracts
                .iter()
                .map(|(&merc_id, c)| (merc_id, c.clone()))
                .collect();

            for (merc_id, contract) in contracts {
                if ctx.tick >= contract.until_tick {
                    ctx.world.merc_contracts.remove(&merc_id);
                    continue;
                }

                let employer_kind = ctx
                    .world
                    .graph
                    .actors
                    .get(&contract.employer_actor_id)
                    .filter(|a| a.active)
                    .map(|a| a.actor_kind);
                let Some(employer_kind) = employer_kind else {
                    ctx.world.merc_contracts.remove(&merc_id);
                    continue;
                };

                if employer_kind == ActorKind::Sovereign {
                    let avail = ensure_currency(ctx.world, contract.employer_actor_id).treasury_coin;
                    if avail < contract.coin_per_season * 0.5 {
                        ctx.world.merc_contracts.remove(&merc_id);
                        let merc_name = ctx
                            .world
                            .graph
                            .actors
                            .get(&merc_id)
                            .map(|a| a.name.clone())
                            .unwrap_or_else(|| merc_id.to_string());
                        ctx.bus.emit(
                            ctx.tick,
                            "nonstate.v1",
                            EventKind::MercenaryDefected,
                            merc_id,
                            vec![contract.employer_actor_id],
                            serde_json::json!({
                                "merc_name": merc_name,
                                "prev_employer": contract.employer_actor_id,
                                "reason": "unpaid_contract",
                            }),
                            ChronicleTier::Notable,
                        );
                        continue;
                    }
                    let paid = avail.min(contract.coin_per_season);
                    ensure_currency(ctx.world, contract.employer_actor_id).treasury_coin =
                        (avail - paid).max(0.0);
                    ensure_currency(ctx.world, merc_id).treasury_coin += paid;
                } else if let Some(emp_curr) =
                    ctx.world.currencies.get_mut(&contract.employer_actor_id)
                {
                    let paid = emp_curr.treasury_coin.min(contract.coin_per_season).max(0.0);
                    emp_curr.treasury_coin -= paid;
                    if paid > 0.0 {
                        ensure_currency(ctx.world, merc_id).treasury_coin += paid;
                    }
                }

                if let Some(dest_r) = contract.target_region {
                    route_merc_armies(ctx.world, merc_id, dest_r, true);
                }
            }
        }

        // C. Wandering Cult Proselytizing (every 30 ticks)
        if ctx.tick % 30 == 0 {
            let cults: Vec<(ActorId, String)> = ctx
                .world
                .graph
                .actors
                .values()
                .filter(|a| a.active && a.actor_kind == ActorKind::Cult)
                .map(|a| (a.id, a.name.clone()))
                .collect();

            for (cult_id, cult_name) in cults {
                let mut best: Option<(RegionId, SiteId, f64)> = None;
                let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
                for rid in rids {
                    let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                        continue;
                    };
                    let has_convertible = ctx
                        .world
                        .pops
                        .get(&sid)
                        .map(|cs| cs.iter().any(|c| c.creed != "spore_mystic" && c.size >= 20))
                        .unwrap_or(false);
                    if !has_convertible {
                        continue;
                    }
                    let unrest = region_avg_unrest(ctx.world, rid);
                    let survival = region_avg_survival(ctx.world, rid);
                    if unrest > 0.45 || survival < 0.62 {
                        let distress = unrest + (1.0 - survival);
                        let better = match best {
                            None => true,
                            Some((best_rid, _, best_score)) => {
                                (distress - best_score) > 1e-9
                                    || ((distress - best_score).abs() <= 1e-9 && rid < best_rid)
                            }
                        };
                        if better {
                            best = Some((rid, sid, distress));
                        }
                    }
                }

                let Some((rid, sid, _)) = best else {
                    continue;
                };

                let mut converted = 0i64;
                if let Some(cohorts) = ctx.world.pops.get_mut(&sid) {
                    let src_info = cohorts
                        .iter()
                        .enumerate()
                        .filter(|(_, c)| c.creed != "spore_mystic" && c.size >= 20)
                        .max_by(|(ia, a), (ib, b)| a.size.cmp(&b.size).then_with(|| ib.cmp(ia)))
                        .map(|(idx, c)| (idx, c.clone()));

                    if let Some((src_idx, src)) = src_info {
                        let frac = ctx.rng.gen_range(0.08..=0.14);
                        let raw_conv = ((src.size as f64) * frac).round().max(1.0) as i64;
                        let conv = raw_conv.min(src.size - 10).max(0);
                        if conv > 0 {
                            cohorts[src_idx].size -= conv;
                            if let Some(dest) = cohorts.iter_mut().find(|c| {
                                c.profession == src.profession && c.creed == "spore_mystic"
                            }) {
                                dest.size += conv;
                            } else {
                                cohorts.push(PopCohort {
                                    site_id: sid,
                                    region_id: rid,
                                    profession: src.profession,
                                    creed: "spore_mystic".to_string(),
                                    size: conv,
                                    wealth: src.wealth,
                                    literacy: src.literacy,
                                    health: src.health,
                                    need_survival: src.need_survival,
                                    need_everyday: src.need_everyday,
                                    need_status: src.need_status,
                                    militancy: (src.militancy + 0.05).min(1.0),
                                });
                                cohorts.sort_by(|a, b| {
                                    a.profession
                                        .cmp(&b.profession)
                                        .then_with(|| a.creed.cmp(&b.creed))
                                });
                            }
                            converted = conv;
                        }
                    }
                }

                if converted > 0 {
                    ctx.bus.emit(
                        ctx.tick,
                        "nonstate.v1",
                        EventKind::CultProselytized,
                        rid,
                        vec![cult_id],
                        serde_json::json!({
                            "cult": cult_id,
                            "cult_name": cult_name,
                            "converted": converted,
                            "creed": "spore_mystic",
                        }),
                        ChronicleTier::Notable,
                    );
                }
            }
        }
    }

    fn publish_truth(&self, _world: &mut WorldState) {}

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap()
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}
