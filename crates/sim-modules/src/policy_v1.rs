use policy_dsl::{EconomicPolicyAction, PolicyAction};
use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::BTreeMap;

/// Wave C Economic & Frontier Policy / FSM bridge module.
/// Publishes measured economic, currency, clearing, frontier, hydrology, and household strike
/// metrics into `TruthRegistry` and region controllers' `EpistemicLedger`s, and executes
/// economic/frontier `PolicyAction`s emitted by standing `p:` policies and `fsm:` mini-AIs.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct PolicyV1 {}

fn compute_region_metrics(world: &WorldState, rid: RegionId) -> [(&'static str, FieldValue); 11] {
    let inv = world.region_inventories.get(&rid);
    let coal = inv.map(|i| i.get(CommodityKind::Coal) as i64).unwrap_or(0);
    let iron_ingot = inv
        .map(|i| i.get(CommodityKind::IronIngot) as i64)
        .unwrap_or(0);
    let copper_ore = inv
        .map(|i| i.get(CommodityKind::CopperOre) as i64)
        .unwrap_or(0);
    let crude_oil = inv
        .map(|i| i.get(CommodityKind::CrudeOil) as i64)
        .unwrap_or(0);
    let grain = inv.map(|i| i.get(CommodityKind::Grain) as i64).unwrap_or(0);
    let tools = inv.map(|i| i.get(CommodityKind::Tools) as i64).unwrap_or(0);

    let owner = world.graph.region_controller.get(&rid).copied().flatten();
    let fx = owner
        .and_then(|o| world.currencies.get(&o))
        .map(|c| c.fx_vs_salvage)
        .unwrap_or(1.0);

    let clearing_net: f64 = owner
        .map(|o| {
            world
                .clearing_houses
                .values()
                .map(|rec| {
                    if rec.actor_a == o {
                        rec.net_balance_a
                    } else if rec.actor_b == o {
                        -rec.net_balance_a
                    } else {
                        0.0
                    }
                })
                .sum()
        })
        .unwrap_or(0.0);

    let border_disputes: i64 = owner
        .map(|o| {
            world
                .border_disputes
                .iter()
                .filter(|d| d.actor_a == o || d.actor_b == o)
                .count() as i64
        })
        .unwrap_or(0);

    let effluent = world
        .region_river_metrics
        .get(&rid)
        .map(|m| m.effluent)
        .unwrap_or(0.0);

    let strikes = world
        .household_economies
        .get(&rid)
        .map(|h| h.striking_workplaces as i64)
        .unwrap_or(0);

    [
        ("stocks.coal", FieldValue::Int(coal)),
        ("stocks.iron_ingot", FieldValue::Int(iron_ingot)),
        ("stocks.copper_ore", FieldValue::Int(copper_ore)),
        ("stocks.crude_oil", FieldValue::Int(crude_oil)),
        ("stocks.grain", FieldValue::Int(grain)),
        ("stocks.tools", FieldValue::Int(tools)),
        ("currency.fx", FieldValue::Float(fx)),
        ("trade.clearing_net", FieldValue::Float(clearing_net)),
        ("frontier.border_disputes", FieldValue::Int(border_disputes)),
        ("river.effluent", FieldValue::Float(effluent)),
        ("house.strikes", FieldValue::Int(strikes)),
    ]
}

fn push_order(
    world: &mut WorldState,
    tick: u64,
    actor_id: ActorId,
    verb: &str,
    params: BTreeMap<String, FieldValue>,
) {
    let order_id = world.next_order_id;
    world.next_order_id = world.next_order_id.saturating_add(1);
    world.pending_orders.push(Order {
        order_id,
        actor_id,
        verb: verb.to_string(),
        params,
        submitted_tick: tick,
    });
}

fn resolve_target_region(world: &WorldState, aid: ActorId, target: EntityId) -> Option<RegionId> {
    if world.graph.regions.contains_key(&target) {
        Some(target)
    } else if let Some(site) = world.graph.sites.get(&target) {
        Some(site.region_id)
    } else {
        world
            .graph
            .actor_capital_region(aid)
            .or_else(|| world.graph.actor_regions(aid).into_iter().next())
    }
}

fn region_owned_by(world: &WorldState, aid: ActorId, rid: RegionId) -> bool {
    world.graph.region_controller.get(&rid).copied().flatten() == Some(aid)
}

impl SimModule for PolicyV1 {
    fn schema(&self) -> ModuleSchema {
        let metric = |key: &str, unit: &str| MetricDescriptor {
            key: key.to_string(),
            entity_kind: EntityKind::Region,
            visibility: MetricVisibility::Measured,
            unit: unit.to_string(),
            policy_readable: true,
        };
        ModuleSchema {
            id: "policy.v1".to_string(),
            slot: Some("policy".to_string()),
            phase: TickPhase::EpistemicAndComms,
            depends_on: vec!["epistemic.v1".into()],
            metrics: vec![
                metric("stocks.coal", "units"),
                metric("stocks.iron_ingot", "units"),
                metric("stocks.copper_ore", "units"),
                metric("stocks.crude_oil", "units"),
                metric("stocks.grain", "units"),
                metric("stocks.tools", "units"),
                metric("currency.fx", "rate"),
                metric("trade.clearing_net", "coin"),
                metric("frontier.border_disputes", "count"),
                metric("river.effluent", "index"),
                metric("house.strikes", "count"),
            ],
            symptoms: vec![],
            order_verbs: vec![],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec {
                    name: "prospect".into(),
                    arity: 0,
                    summary: "Enqueue deep geological prospecting order in target region".into(),
                },
                ActionSpec {
                    name: "mint_coin".into(),
                    arity: 0,
                    summary: "Mint metal-backed coin from highest-stock regional metal".into(),
                },
                ActionSpec {
                    name: "export_floor".into(),
                    arity: 2,
                    summary: "Set regional commodity export floor(commodity, min_stock)".into(),
                },
                ActionSpec {
                    name: "settle_clearing".into(),
                    arity: 0,
                    summary: "Settle largest negative bilateral clearing house balance".into(),
                },
                ActionSpec {
                    name: "raise_levy".into(),
                    arity: 0,
                    summary: "Raise citizen levy in target region if actor has fewer than 2 active levies"
                        .into(),
                },
            ],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn tick(&mut self, ctx: &mut TickCtx) {
        if ctx.tick != 1 && ctx.tick % 12 != 0 {
            return;
        }
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in rids {
            let metrics = compute_region_metrics(ctx.world, rid);
            for (k, v) in &metrics {
                ctx.world.truth.set_measured(rid, *k, v.clone());
            }
            if let Some(owner) = ctx.world.graph.region_controller.get(&rid).copied().flatten() {
                let ledger = ctx
                    .world
                    .ledgers
                    .entry(owner)
                    .or_insert_with(|| EpistemicLedger::new(owner));
                for (k, v) in metrics {
                    ledger.upsert_field(
                        rid,
                        EntityKind::Region,
                        k,
                        BeliefRecord {
                            value: v,
                            observed_tick: ctx.tick,
                            received_tick: ctx.tick,
                            source: InfoSource::DirectCapital,
                            audit_status: AuditStatus::Audited,
                            deception_trace: None,
                        },
                    );
                }
            }
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        let Some(econ_act) = action.as_economic_frontier() else {
            return false;
        };
        let aid = action.actor_id;

        match econ_act {
            EconomicPolicyAction::Prospect => {
                let Some(rid) = resolve_target_region(ctx.world, aid, action.target_entity) else {
                    return false;
                };
                if !region_owned_by(ctx.world, aid, rid) {
                    return false;
                }
                let already_queued = ctx.world.pending_orders.iter().any(|o| {
                    o.actor_id == aid
                        && o.verb == "prospect"
                        && o.params.get("region").and_then(|v| v.as_entity()) == Some(rid)
                });
                if !already_queued {
                    let mut params = BTreeMap::new();
                    params.insert("region".into(), FieldValue::Entity(rid));
                    push_order(ctx.world, ctx.tick, aid, "prospect", params);
                }
                true
            }

            EconomicPolicyAction::MintCoin => {
                let Some(rid) = resolve_target_region(ctx.world, aid, action.target_entity) else {
                    return false;
                };
                if !region_owned_by(ctx.world, aid, rid) {
                    return false;
                }
                let already_queued = ctx.world.pending_orders.iter().any(|o| {
                    o.actor_id == aid
                        && o.verb == "mint_coin"
                        && o.params.get("region").and_then(|v| v.as_entity()) == Some(rid)
                });
                if already_queued {
                    return true;
                }

                const MINTABLES: [CommodityKind; 4] = [
                    CommodityKind::SalvageAlloy,
                    CommodityKind::CopperWire,
                    CommodityKind::CopperOre,
                    CommodityKind::IronIngot,
                ];
                let Some(inv) = ctx.world.region_inventories.get(&rid) else {
                    return false;
                };
                let mut best: Option<(CommodityKind, u32)> = None;
                for &metal in &MINTABLES {
                    let qty = inv.get(metal);
                    if qty >= 4 && best.map(|(_, bq)| qty > bq).unwrap_or(true) {
                        best = Some((metal, qty));
                    }
                }
                let Some((metal, _)) = best else {
                    return false;
                };

                let mut params = BTreeMap::new();
                params.insert("region".into(), FieldValue::Entity(rid));
                params.insert("metal".into(), FieldValue::Text(metal.code().to_string()));
                params.insert("amount".into(), FieldValue::Int(4));
                push_order(ctx.world, ctx.tick, aid, "mint_coin", params);
                true
            }

            EconomicPolicyAction::SetExportFloor {
                commodity,
                min_stock,
            } => {
                let Some(rid) = resolve_target_region(ctx.world, aid, action.target_entity) else {
                    return false;
                };
                if !region_owned_by(ctx.world, aid, rid) {
                    return false;
                }
                let Some(kind) = CommodityKind::parse(&commodity) else {
                    return false;
                };
                let code = kind.code();
                let already_queued = ctx.world.pending_orders.iter().any(|o| {
                    o.actor_id == aid
                        && o.verb == "export_floor"
                        && o.params.get("region").and_then(|v| v.as_entity()) == Some(rid)
                        && o.params.get("commodity").and_then(|v| v.as_str()) == Some(code)
                });
                if !already_queued {
                    let mut params = BTreeMap::new();
                    params.insert("region".into(), FieldValue::Entity(rid));
                    params.insert("commodity".into(), FieldValue::Text(code.to_string()));
                    params.insert("min_stock".into(), FieldValue::Int(min_stock as i64));
                    push_order(ctx.world, ctx.tick, aid, "export_floor", params);
                }
                true
            }

            EconomicPolicyAction::SettleClearing => {
                let mut worst: Option<(ActorId, f64)> = None;
                for rec in ctx.world.clearing_houses.values() {
                    let (partner, bal) = if rec.actor_a == aid {
                        (rec.actor_b, rec.net_balance_a)
                    } else if rec.actor_b == aid {
                        (rec.actor_a, -rec.net_balance_a)
                    } else {
                        continue;
                    };
                    if bal < -0.01 {
                        let better = match worst {
                            None => true,
                            Some((wp, wb)) => {
                                bal < wb - 1e-6 || ((bal - wb).abs() <= 1e-6 && partner.0 < wp.0)
                            }
                        };
                        if better {
                            worst = Some((partner, bal));
                        }
                    }
                }
                let Some((partner, _)) = worst else {
                    return false;
                };
                let already_queued = ctx.world.pending_orders.iter().any(|o| {
                    o.actor_id == aid
                        && o.verb == "settle_clearing"
                        && o.params.get("partner").and_then(|v| v.as_entity()) == Some(partner)
                });
                if !already_queued {
                    let mut params = BTreeMap::new();
                    params.insert("partner".into(), FieldValue::Entity(partner));
                    push_order(ctx.world, ctx.tick, aid, "settle_clearing", params);
                }
                true
            }

            EconomicPolicyAction::RaiseLevy => {
                let Some(rid) = resolve_target_region(ctx.world, aid, action.target_entity) else {
                    return false;
                };
                if !region_owned_by(ctx.world, aid, rid) {
                    return false;
                }
                let already_queued_here = ctx.world.pending_orders.iter().any(|o| {
                    o.actor_id == aid
                        && o.verb == "raise_levy"
                        && o.params.get("region").and_then(|v| v.as_entity()) == Some(rid)
                });
                if already_queued_here {
                    return true;
                }
                let active_levies = ctx
                    .world
                    .levies
                    .iter()
                    .filter(|lv| lv.actor_id == aid && lv.status != LevyStatus::Demobilized)
                    .count();
                let pending_levies = ctx
                    .world
                    .pending_orders
                    .iter()
                    .filter(|o| o.actor_id == aid && o.verb == "raise_levy")
                    .count();
                if active_levies + pending_levies >= 2 {
                    return false;
                }
                let mut params = BTreeMap::new();
                params.insert("region".into(), FieldValue::Entity(rid));
                params.insert("count".into(), FieldValue::Int(6));
                push_order(ctx.world, ctx.tick, aid, "raise_levy", params);
                true
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            for (k, v) in compute_region_metrics(world, rid) {
                world.truth.set_measured(rid, k, v);
            }
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|_| serde_json::json!({}))
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        if value.is_null() || value.as_object().map(|o| o.is_empty()).unwrap_or(false) {
            return Ok(());
        }
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}
