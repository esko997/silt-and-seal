use policy_dsl::PolicyAction;
use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EconomyV1 {
    pub last_price_spike_tick: BTreeMap<SiteId, u64>,
}

fn profession_productivity(prof: Profession) -> f64 {
    match prof {
        Profession::Farmers => 0.90,
        Profession::WaterKeepers => 1.15,
        Profession::Salvagers => 1.35,
        Profession::SporeTenders => 1.05,
        Profession::Scribes => 1.25,
        Profession::Soldiers => 1.00,
        Profession::Clergy => 1.10,
    }
}

fn base_resource_price(res: ResourceKind) -> f64 {
    match res {
        ResourceKind::Food => 1.0,
        ResourceKind::Water => 1.0,
        ResourceKind::Salvage => 3.0,
        ResourceKind::Spores => 2.5,
    }
}

#[inline]
fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Strictly conserved coin distributor into alive local citizens' `coin_savings` (capped at 500.0).
/// Falls back to alive citizens across `owner`'s controlled regions if `rid` has none.
fn distribute_coin_to_local_citizens(
    world: &mut WorldState,
    rid: RegionId,
    owner: ActorId,
    pool: f64,
) -> f64 {
    let mut remaining_cents = (pool.max(0.0) * 100.0).round() as i64;
    if remaining_cents <= 0 {
        return 0.0;
    }

    let mut recipients: Vec<(u32, usize)> = world
        .people
        .iter()
        .enumerate()
        .filter(|(_, p)| p.alive && p.region_id == rid)
        .map(|(pi, p)| (p.id, pi))
        .collect();
    if recipients.is_empty() {
        let owned: BTreeSet<RegionId> = world.graph.actor_regions(owner).into_iter().collect();
        recipients = world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && owned.contains(&p.region_id))
            .map(|(pi, p)| (p.id, pi))
            .collect();
    }
    if recipients.is_empty() {
        return 0.0;
    }
    recipients.sort_by_key(|&(pid, _)| pid);
    let recipient_indices: Vec<usize> = recipients.into_iter().map(|(_, pi)| pi).collect();

    const CAP_CENTS: i64 = 50_000;
    let mut eligible_count: i64 = 0;
    for &pi in &recipient_indices {
        if let Some(p) = world.people.get(pi) {
            if p.alive {
                let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
                if cur_cents < CAP_CENTS {
                    eligible_count += 1;
                }
            }
        }
    }
    if eligible_count == 0 {
        return 0.0;
    }

    let equal_share = remaining_cents / eligible_count;
    let mut absorbed_cents: i64 = 0;

    if equal_share > 0 {
        for &pi in &recipient_indices {
            if remaining_cents <= 0 {
                break;
            }
            let Some(p) = world.people.get_mut(pi) else {
                continue;
            };
            if !p.alive {
                continue;
            }
            let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
            let room_cents = (CAP_CENTS - cur_cents).max(0);
            if room_cents == 0 {
                continue;
            }
            let pay = equal_share.min(remaining_cents).min(room_cents);
            if pay > 0 {
                p.coin_savings = round2(((cur_cents + pay) as f64) / 100.0);
                remaining_cents -= pay;
                absorbed_cents += pay;
            }
        }
    }

    if remaining_cents > 0 {
        for &pi in &recipient_indices {
            if remaining_cents <= 0 {
                break;
            }
            let Some(p) = world.people.get_mut(pi) else {
                continue;
            };
            if !p.alive {
                continue;
            }
            let cur_cents = (p.coin_savings.max(0.0) * 100.0).round() as i64;
            let room_cents = (CAP_CENTS - cur_cents).max(0);
            if room_cents == 0 {
                continue;
            }
            let pay = remaining_cents.min(room_cents);
            if pay > 0 {
                p.coin_savings = round2(((cur_cents + pay) as f64) / 100.0);
                remaining_cents -= pay;
                absorbed_cents += pay;
            }
        }
    }

    round2((absorbed_cents as f64) / 100.0)
}

fn compute_fx(curr: &CurrencyState) -> f64 {
    ((curr.salvage_reserves / (curr.money_supply / 20.0).max(1.0)) * curr.purity).clamp(0.10, 2.0)
}

fn ensure_currency(world: &mut WorldState, actor_id: ActorId) -> &mut CurrencyState {
    world
        .currencies
        .entry(actor_id)
        .or_insert_with(|| CurrencyState::new(actor_id, format!("C{}", actor_id.0)))
}

fn region_has_sect_tenet(
    world: &WorldState,
    rid: RegionId,
    tenet: SectTenet,
    min_pop: i64,
) -> bool {
    let Some(sid) = world.graph.region_primary_site(rid) else {
        return false;
    };
    let Some(cohorts) = world.pops.get(&sid) else {
        return false;
    };
    let adherents: i64 = cohorts
        .iter()
        .filter(|c| {
            world
                .sects
                .get(&c.creed)
                .map(|s| s.tenets.contains(&tenet))
                .unwrap_or(false)
        })
        .map(|c| c.size.max(0))
        .sum();
    adherents >= min_pop
}

fn execute_default(
    actor_id: ActorId,
    tick: u64,
    forced: bool,
    world: &mut WorldState,
    bus: &mut EventBus,
) -> Option<(f64, u64, f64, f64)> {
    let mut creditor_regions = BTreeSet::new();
    let mut defaulted_principal = 0.0;
    let mut any_active = false;

    for debt in &mut world.debts {
        if debt.debtor_actor_id == actor_id && !debt.defaulted && debt.principal > 0.0 {
            any_active = true;
            defaulted_principal += debt.principal;
            creditor_regions.insert(debt.creditor_region_id);
            debt.defaulted = true;
            debt.principal = 0.0;
        }
    }

    if !any_active {
        return None;
    }

    let frozen_until = tick + 120;
    let (new_fx, new_purity) = {
        let curr = ensure_currency(world, actor_id);
        curr.credit_frozen_until = frozen_until;
        curr.fx_vs_salvage = (curr.fx_vs_salvage * 0.55).max(0.10);
        curr.purity = (curr.purity * 0.80).max(0.25);
        (curr.fx_vs_salvage, curr.purity)
    };

    for est in world.graph.estates.values_mut() {
        if creditor_regions.contains(&est.region_id) {
            est.loyalty = (est.loyalty - 0.20).max(0.05);
        }
    }

    let secondary: Vec<EntityId> = creditor_regions.into_iter().collect();
    bus.emit(
        tick,
        "economy.v1",
        EventKind::DebtDefaulted,
        actor_id,
        secondary,
        serde_json::json!({
            "defaulted_principal": defaulted_principal,
            "credit_frozen_until": frozen_until,
            "fx_vs_salvage": new_fx,
            "purity": new_purity,
            "forced": forced,
        }),
        ChronicleTier::Historic,
    );

    Some((defaulted_principal, frozen_until, new_fx, new_purity))
}

impl SimModule for EconomyV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "economy.v1".to_string(),
            slot: Some("economy".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec![],
            metrics: vec![
                MetricDescriptor {
                    key: "market.food_price".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "market.water_price".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "market.salvage_price".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "market.spores_price".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "market.inflation".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "currency.fx".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "currency.purity".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "currency.inflation".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "currency.treasury".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "currency.debt_total".into(),
                    entity_kind: EntityKind::Actor,
                    visibility: MetricVisibility::Measured,
                    unit: "coin".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "debase".into(),
                    summary: "Debase sovereign currency (rate: 0.05..0.40) to mint coin at purity/FX cost".into(),
                },
                OrderVerbSpec {
                    verb: "borrow".into(),
                    summary: "Borrow coin from Merchant House / Water-Guild (amount, optional region)".into(),
                },
                OrderVerbSpec {
                    verb: "repay".into(),
                    summary: "Repay active sovereign debt from treasury coin (amount)".into(),
                },
                OrderVerbSpec {
                    verb: "default".into(),
                    summary: "Repudiate all active sovereign debts (freezes credit, slashes FX/purity)".into(),
                },
                OrderVerbSpec {
                    verb: "subsidize".into(),
                    summary: "Subsidize local clearing market price (region, resource, amount)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![ActionSpec {
                name: "subsidize".into(),
                arity: 2,
                summary: "Subsidize local market resource(resource, amount)".into(),
            }],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        let actor_ids: Vec<ActorId> = ctx.world.graph.actors.keys().copied().collect();
        for aid in actor_ids {
            ensure_currency(ctx.world, aid);
        }
        let region_ids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in region_ids {
            if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                ctx.world
                    .markets
                    .entry(sid)
                    .or_insert_with(|| SiteMarket::default_for(sid, rid));
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "debase" => {
                let rate = order
                    .params
                    .get("rate")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.15)
                    .clamp(0.05, 0.40);
                let (code, mint, purity, fx, debase_count) = {
                    let curr = ensure_currency(ctx.world, order.actor_id);
                    curr.purity = (curr.purity * (1.0 - rate)).clamp(0.25, 1.0);
                    let mint = (curr.money_supply * rate * 0.6).max(50.0);
                    curr.treasury_coin += mint;
                    curr.money_supply += mint;
                    curr.salvage_reserves =
                        round2((curr.salvage_reserves * (1.0 - rate * 0.35)).max(5.0));
                    curr.debase_count += 1;
                    curr.fx_vs_salvage = compute_fx(curr);
                    (
                        curr.code.clone(),
                        mint,
                        curr.purity,
                        curr.fx_vs_salvage,
                        curr.debase_count,
                    )
                };
                ctx.bus.emit(
                    ctx.tick,
                    "economy.v1",
                    EventKind::CurrencyDebased,
                    order.actor_id,
                    vec![],
                    serde_json::json!({
                        "code": code,
                        "rate": rate,
                        "mint": mint,
                        "purity": purity,
                        "fx_vs_salvage": fx,
                        "debase_count": debase_count,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "debased {code} by {:.0}%, minted {mint:.1} coin (purity={purity:.2}, fx={fx:.2})",
                        rate * 100.0
                    ),
                })
            }
            "borrow" => {
                let amount = order
                    .params
                    .get("amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(250.0)
                    .clamp(50.0, 1500.0);

                let (frozen_until, purity) = {
                    let curr = ensure_currency(ctx.world, order.actor_id);
                    (curr.credit_frozen_until, curr.purity)
                };
                if frozen_until > ctx.tick {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("credit frozen until tick {frozen_until}"),
                    });
                }

                let creditor_rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).first().copied())
                    .or_else(|| ctx.world.graph.regions.keys().next().copied());
                let Some(creditor_rid) = creditor_rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "no creditor region available".into(),
                    });
                };

                if ctx.world.next_debt_id == 0 {
                    ctx.world.next_debt_id = 1;
                }
                let debt_id = ctx.world.next_debt_id;
                ctx.world.next_debt_id += 1;
                let interest_rate = 0.06 + (1.0 - purity) * 0.12;

                ctx.world.debts.push(DebtRecord {
                    debt_id,
                    debtor_actor_id: order.actor_id,
                    creditor_region_id: creditor_rid,
                    principal: amount,
                    interest_rate_per_season: interest_rate,
                    issued_tick: ctx.tick,
                    defaulted: false,
                });
                ensure_currency(ctx.world, order.actor_id).treasury_coin += amount;

                ctx.bus.emit(
                    ctx.tick,
                    "economy.v1",
                    EventKind::DebtBorrowed,
                    order.actor_id,
                    vec![creditor_rid],
                    serde_json::json!({
                        "debt_id": debt_id,
                        "amount": amount,
                        "interest_rate_per_season": interest_rate,
                        "creditor_region": creditor_rid,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "borrowed {amount:.1} coin (debt #{debt_id}, rate {:.1}%/season)",
                        interest_rate * 100.0
                    ),
                })
            }
            "repay" => {
                let requested = order
                    .params
                    .get("amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                if requested <= 0.0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "repay amount must be positive".into(),
                    });
                }

                let avail_treasury = ensure_currency(ctx.world, order.actor_id).treasury_coin;
                let mut budget = avail_treasury.min(requested);
                if budget <= 0.0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "insufficient treasury coin".into(),
                    });
                }

                let mut paid_total = 0.0;
                for debt in &mut ctx.world.debts {
                    if debt.debtor_actor_id == order.actor_id
                        && !debt.defaulted
                        && debt.principal > 0.0
                        && budget > 0.0
                    {
                        let pay = budget.min(debt.principal);
                        debt.principal -= pay;
                        budget -= pay;
                        paid_total += pay;
                    }
                }
                if paid_total <= 0.0 {
                    return Some(OrderOutcome::Rejected {
                        reason: "no active non-defaulted debts to repay".into(),
                    });
                }

                ctx.world
                    .debts
                    .retain(|d| !(d.debtor_actor_id == order.actor_id && !d.defaulted && d.principal <= 0.01));
                let curr = ensure_currency(ctx.world, order.actor_id);
                curr.treasury_coin = (curr.treasury_coin - paid_total).max(0.0);
                let remaining: f64 = ctx
                    .world
                    .debts
                    .iter()
                    .filter(|d| d.debtor_actor_id == order.actor_id && !d.defaulted)
                    .map(|d| d.principal)
                    .sum();

                ctx.bus.emit(
                    ctx.tick,
                    "economy.v1",
                    EventKind::DebtRepaid,
                    order.actor_id,
                    vec![],
                    serde_json::json!({
                        "paid": paid_total,
                        "remaining_debt": remaining,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("repaid {paid_total:.1} coin (remaining debt {remaining:.1})"),
                })
            }
            "default" => {
                match execute_default(order.actor_id, ctx.tick, false, ctx.world, ctx.bus) {
                    Some((defaulted_principal, frozen_until, fx, purity)) => {
                        Some(OrderOutcome::Accepted {
                            note: format!(
                                "defaulted on {defaulted_principal:.1} coin; credit frozen until tick {frozen_until} (fx={fx:.2}, purity={purity:.2})"
                            ),
                        })
                    }
                    None => Some(OrderOutcome::Rejected {
                        reason: "no active debts to default on".into(),
                    }),
                }
            }
            "subsidize" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing region id".into(),
                    });
                };
                if ctx.world.graph.region_controller.get(&rid).copied().flatten() != Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control target region".into(),
                    });
                }
                let Some(res_s) = order.params.get("resource").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing resource".into(),
                    });
                };
                let Some(res) = ResourceKind::parse(res_s) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown resource '{res_s}'"),
                    });
                };
                let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "region has no primary site".into(),
                    });
                };
                let amount = order
                    .params
                    .get("amount")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(25.0)
                    .clamp(0.0, 150.0);
                if amount <= 0.0 {
                    ctx.world.site_subsidies.remove(&(sid, res));
                } else {
                    ctx.world.site_subsidies.insert((sid, res), amount);
                }
                Some(OrderOutcome::Accepted {
                    note: format!("set {} subsidy in {rid} to {amount:.1}", res.as_str()),
                })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        if action.action_name != "subsidize" {
            return false;
        }
        let Some(res_s) = action.arg_str(0, "resource") else {
            return false;
        };
        let Some(res) = ResourceKind::parse(res_s) else {
            return false;
        };
        let amount = action.arg_f64(1, "amount").unwrap_or(25.0).clamp(0.0, 150.0);
        let sid = if ctx.world.graph.sites.contains_key(&action.target_entity) {
            Some(action.target_entity)
        } else {
            ctx.world.graph.region_primary_site(action.target_entity)
        };
        let Some(sid) = sid else {
            return false;
        };
        if amount <= 0.0 {
            ctx.world.site_subsidies.remove(&(sid, res));
        } else {
            ctx.world.site_subsidies.insert((sid, res), amount);
        }
        true
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let active_actors: Vec<ActorId> = ctx
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active)
            .map(|a| a.id)
            .collect();
        for &aid in &active_actors {
            ensure_currency(ctx.world, aid);
        }

        // A. Local Clearing Market per Primary Settlement
        let closed_economy_v2 = !ctx.world.region_inventories.is_empty();
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        let mut actor_tax_income: BTreeMap<ActorId, f64> = BTreeMap::new();
        let mut actor_inflations: BTreeMap<ActorId, Vec<f64>> = BTreeMap::new();

        for &rid in &rids {
            let Some(sid) = ctx.world.graph.region_primary_site(rid) else {
                continue;
            };
            ctx.world
                .markets
                .entry(sid)
                .or_insert_with(|| SiteMarket::default_for(sid, rid));

            let food_stock = ctx
                .world
                .truth
                .get_measured(rid, "stocks.food")
                .and_then(|v| v.as_i64())
                .unwrap_or(200)
                .max(0);
            let water_stock = ctx
                .world
                .truth
                .get_measured(rid, "stocks.water")
                .and_then(|v| v.as_i64())
                .unwrap_or(200)
                .max(0);
            let salvage_stock = ctx
                .world
                .truth
                .get_measured(rid, "stocks.salvage")
                .and_then(|v| v.as_i64())
                .unwrap_or(60)
                .max(0);
            let spores_stock = ctx
                .world
                .truth
                .get_measured(rid, "stocks.spores")
                .and_then(|v| v.as_i64())
                .unwrap_or(40)
                .max(0);
            let yield_ratio = ctx
                .world
                .truth
                .get_measured(rid, "eco.yield_ratio")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);

            let controller = ctx.world.graph.region_controller.get(&rid).copied().flatten();
            let region_tax = ctx.world.region_taxes.get(&rid).copied().unwrap_or(0.20);
            let fx = controller
                .and_then(|aid| ctx.world.currencies.get(&aid))
                .map(|c| c.fx_vs_salvage)
                .unwrap_or(1.0);

            // Apply active site subsidies (deducting coin from controller treasury if available;
            // strictly recycled into local citizens' coin_savings in closed-loop v2 mode)
            let mut sub_discount: BTreeMap<ResourceKind, f64> = BTreeMap::new();
            for res in ResourceKind::ALL {
                let sub_amt = ctx.world.site_subsidies.get(&(sid, res)).copied().unwrap_or(0.0);
                if sub_amt > 0.0 {
                    let per_tick_cost = sub_amt * 0.10;
                    let paid = if let Some(aid) = controller {
                        let avail = ctx
                            .world
                            .currencies
                            .get(&aid)
                            .map(|c| c.treasury_coin.max(0.0))
                            .unwrap_or(0.0);
                        let spend = per_tick_cost.min(avail).max(0.0);
                        if spend > 0.0 {
                            if closed_economy_v2 {
                                let absorbed =
                                    distribute_coin_to_local_citizens(ctx.world, rid, aid, spend);
                                if absorbed > 0.0 {
                                    if let Some(curr) = ctx.world.currencies.get_mut(&aid) {
                                        curr.treasury_coin =
                                            round2((curr.treasury_coin - absorbed).max(0.0));
                                    }
                                }
                                absorbed
                            } else if let Some(curr) = ctx.world.currencies.get_mut(&aid) {
                                curr.treasury_coin -= spend;
                                spend
                            } else {
                                0.0
                            }
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    };
                    if paid > 0.0 {
                        sub_discount.insert(res, (paid / 15.0).clamp(0.0, 0.45));
                    }
                }
            }

            let cur_prices = ctx.world.markets[&sid].prices.clone();
            let eff_food_p = cur_prices.get(&ResourceKind::Food).copied().unwrap_or(1.0)
                * (1.0 - sub_discount.get(&ResourceKind::Food).copied().unwrap_or(0.0));
            let eff_water_p = cur_prices.get(&ResourceKind::Water).copied().unwrap_or(1.0)
                * (1.0 - sub_discount.get(&ResourceKind::Water).copied().unwrap_or(0.0));
            let eff_salvage_p = cur_prices.get(&ResourceKind::Salvage).copied().unwrap_or(3.0)
                * (1.0 - sub_discount.get(&ResourceKind::Salvage).copied().unwrap_or(0.0));
            let eff_spores_p = cur_prices.get(&ResourceKind::Spores).copied().unwrap_or(2.5)
                * (1.0 - sub_discount.get(&ResourceKind::Spores).copied().unwrap_or(0.0));

            let surv_cost = (0.65 * eff_food_p + 0.55 * eff_water_p).max(0.10);
            let ev_cost = (0.20 * eff_salvage_p + 0.25 * eff_water_p).max(0.10);
            let st_cost = (0.20 * eff_spores_p + 0.15 * eff_salvage_p).max(0.10);

            let physical_food_cap = (food_stock as f64 / 50.0).clamp(0.15, 1.0);
            let physical_water_cap = (water_stock as f64 / 45.0).clamp(0.15, 1.0);
            let physical_surv_cap = physical_food_cap.min(physical_water_cap);

            let mut demand_food = 0.0;
            let mut demand_water = 0.0;
            let mut demand_salvage = 0.0;
            let mut demand_spores = 0.0;
            let mut site_tax_coin = 0.0;

            let refuses_canal_tax =
                region_has_sect_tenet(ctx.world, rid, SectTenet::RefusesCanalTax, 30);
            let has_black_market_guild =
                region_has_sect_tenet(ctx.world, rid, SectTenet::BlackMarketGuild, 30);

            if closed_economy_v2 {
                // Closed-loop v2 bridge: do NOT pay legacy v1 cohort thin-air wages or collect
                // thin-air v1 taxes; project cohort wealth & need satisfaction from living v2
                // citizens (`world.people`) and real physical warehouse stocks.
                let mut alive_cnt = 0u32;
                let mut sum_savings = 0.0f64;
                let mut sum_hunger = 0.0f64;
                let mut sum_mood = 0.0f64;
                for p in &ctx.world.people {
                    if p.alive && p.region_id == rid {
                        alive_cnt += 1;
                        sum_savings += p.coin_savings.max(0.0);
                        sum_hunger += p.hunger as f64;
                        sum_mood += p.mood as f64;
                    }
                }
                let (avg_savings, satiety, mood_norm) = if alive_cnt > 0 {
                    let n = alive_cnt as f64;
                    (
                        (sum_savings / n).clamp(0.0, 250.0),
                        (1.0 - (sum_hunger / n) / 255.0).clamp(0.10, 1.0),
                        (((sum_mood / n) + 100.0) / 200.0).clamp(0.05, 1.0),
                    )
                } else {
                    (12.0, 0.75, 0.55)
                };
                let v2_food_units = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| {
                        inv.get(CommodityKind::Bread)
                            .saturating_add(inv.get(CommodityKind::Grain))
                            .saturating_add(inv.get(CommodityKind::Livestock))
                    })
                    .unwrap_or(0);
                let v2_food_cap = if v2_food_units > 0 {
                    ((v2_food_units as f64) / 24.0).clamp(0.25, 1.0)
                } else {
                    physical_food_cap
                };
                let raw_surv = (satiety * 0.65 + v2_food_cap * 0.35).clamp(0.05, 1.0);
                let raw_ev = ((avg_savings / 18.0).clamp(0.15, 1.0) * 0.60 + mood_norm * 0.40)
                    .clamp(0.05, 1.0);
                let raw_st = ((avg_savings / 35.0).clamp(0.10, 1.0) * 0.55 + mood_norm * 0.45)
                    .clamp(0.05, 1.0);

                if let Some(cohorts) = ctx.world.pops.get_mut(&sid) {
                    for cohort in cohorts.iter_mut() {
                        let headcount = (cohort.size.max(0) as f64) / 100.0;
                        if headcount <= 0.0 {
                            continue;
                        }
                        cohort.wealth =
                            (cohort.wealth * 0.70 + avg_savings * 0.30).clamp(0.0, 250.0);
                        cohort.need_survival =
                            (cohort.need_survival * 0.85 + raw_surv * 0.15).clamp(0.05, 1.0);
                        cohort.need_everyday =
                            (cohort.need_everyday * 0.85 + raw_ev * 0.15).clamp(0.05, 1.0);
                        cohort.need_status =
                            (cohort.need_status * 0.85 + raw_st * 0.15).clamp(0.05, 1.0);
                    }
                }
            } else {
                if let Some(cohorts) = ctx.world.pops.get_mut(&sid) {
                    for cohort in cohorts.iter_mut() {
                        let headcount = (cohort.size.max(0) as f64) / 100.0;
                        if headcount <= 0.0 {
                            continue;
                        }
                        let prod = profession_productivity(cohort.profession);
                        let gross_wage =
                            prod * 3.2 * yield_ratio.clamp(0.4, 1.3) / fx.max(0.35);
                        let net_wage = gross_wage * (1.0 - region_tax);
                        site_tax_coin += (gross_wage * region_tax) * headcount * 0.45;

                        cohort.wealth += net_wage;
                        if refuses_canal_tax
                            && ctx
                                .world
                                .sects
                                .get(&cohort.creed)
                                .map(|s| s.tenets.contains(&SectTenet::RefusesCanalTax))
                                .unwrap_or(false)
                        {
                            cohort.wealth += 0.4;
                        }
                        if has_black_market_guild {
                            cohort.wealth += 0.25;
                        }

                        // Priority spending: Survival -> Everyday -> Status
                        let spend_surv = cohort.wealth.min(surv_cost);
                        cohort.wealth -= spend_surv;
                        let raw_surv =
                            (spend_surv / surv_cost).clamp(0.05, 1.0) * physical_surv_cap;

                        let spend_ev = (cohort.wealth * 0.55).min(ev_cost);
                        cohort.wealth -= spend_ev;
                        let raw_ev = (spend_ev / ev_cost).clamp(0.05, 1.0);

                        let spend_st = (cohort.wealth * 0.35).min(st_cost);
                        cohort.wealth -= spend_st;
                        let raw_st = (spend_st / st_cost).clamp(0.05, 1.0);

                        cohort.wealth = cohort.wealth.clamp(0.0, 250.0);
                        cohort.need_survival =
                            (cohort.need_survival * 0.85 + raw_surv * 0.15).clamp(0.05, 1.0);
                        cohort.need_everyday =
                            (cohort.need_everyday * 0.85 + raw_ev * 0.15).clamp(0.05, 1.0);
                        cohort.need_status =
                            (cohort.need_status * 0.85 + raw_st * 0.15).clamp(0.05, 1.0);

                        // Aggregate resource demand scaled so equilibrium stock ~200 yields demand/supply ~ 1.0
                        demand_food += headcount * 0.40;
                        demand_water += headcount * 0.38;
                        demand_salvage += headcount * 0.26;
                        demand_spores += headcount * 0.18;
                    }
                }

                if let Some(aid) = controller {
                    let mut effective_tax = if ctx.world.seized_customs.contains_key(&rid) {
                        site_tax_coin * 0.60
                    } else {
                        site_tax_coin
                    };
                    if refuses_canal_tax {
                        effective_tax *= 0.80;
                    }
                    *actor_tax_income.entry(aid).or_insert(0.0) += effective_tax;
                }
            }

            let v2_quotes_opt = if closed_economy_v2 {
                ctx.world.commodity_markets.get(&rid).cloned()
            } else {
                None
            };

            let (new_food_price, inflation_ema) = if let Some(v2_quotes) = v2_quotes_opt {
                // Project single v2 commodity price truth into SiteMarket so PeopleV1, PopsV1,
                // and governor deception read the same market prices as trade_v2.
                let spot_rel = |c: CommodityKind| -> f64 {
                    v2_quotes
                        .get(&c)
                        .map(|q| q.spot_price / c.base_price())
                        .unwrap_or(1.0)
                };
                let water_scarcity = if water_stock < 60 {
                    1.0 + ((60.0 - water_stock as f64) / 60.0) * 0.55
                } else {
                    1.0
                };
                // Project SiteMarket food price from combined physical food stock
                // (Bread + Grain + Livestock) vs regional food need so healthy towns with
                // e.g. 19 Bread & 0 Grain never trigger false PriceSpike cascades.
                let (bread_stk, grain_stk, livestock_stk) = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| {
                        (
                            inv.get(CommodityKind::Bread),
                            inv.get(CommodityKind::Grain),
                            inv.get(CommodityKind::Livestock),
                        )
                    })
                    .unwrap_or((0, 0, 0));
                let combined_food = bread_stk
                    .saturating_add(grain_stk)
                    .saturating_add(livestock_stk);
                let alive_pop = ctx
                    .world
                    .people
                    .iter()
                    .filter(|p| p.alive && p.region_id == rid)
                    .count() as u32;
                let food_need = (alive_pop / 18).clamp(2, 32);
                let target_food_buf = ((food_need as f64) * 5.0).max(20.0);
                let combined_food_rel = (target_food_buf / (combined_food.max(1) as f64))
                    .powf(0.55)
                    .clamp(0.45, 6.50);
                let weighted_present_rel = if combined_food > 0 {
                    let w_sum = (bread_stk as f64) * spot_rel(CommodityKind::Bread)
                        + (grain_stk as f64) * spot_rel(CommodityKind::Grain)
                        + (livestock_stk as f64) * spot_rel(CommodityKind::Livestock);
                    (w_sum / (combined_food as f64)).clamp(0.45, 6.50)
                } else {
                    combined_food_rel
                };
                let food_target = base_resource_price(ResourceKind::Food)
                    * (combined_food_rel * 0.60 + weighted_present_rel * 0.40)
                    * (1.0 - sub_discount.get(&ResourceKind::Food).copied().unwrap_or(0.0));
                let water_target = base_resource_price(ResourceKind::Water)
                    * (spot_rel(CommodityKind::Timber) * 0.55
                        + spot_rel(CommodityKind::Stone) * 0.45)
                    * water_scarcity
                    * (1.0 - sub_discount.get(&ResourceKind::Water).copied().unwrap_or(0.0));
                let salvage_target = base_resource_price(ResourceKind::Salvage)
                    * spot_rel(CommodityKind::SalvageAlloy)
                    * (1.0 - sub_discount.get(&ResourceKind::Salvage).copied().unwrap_or(0.0));
                let spores_target = base_resource_price(ResourceKind::Spores)
                    * (spot_rel(CommodityKind::HerbalTonic) * 0.60
                        + spot_rel(CommodityKind::Salt) * 0.40)
                    * (1.0 - sub_discount.get(&ResourceKind::Spores).copied().unwrap_or(0.0));

                let projected = [
                    (
                        ResourceKind::Food,
                        food_target,
                        v2_quotes
                            .get(&CommodityKind::Bread)
                            .map(|q| q.supply_per_cycle as f64)
                            .unwrap_or(0.0)
                            + v2_quotes
                                .get(&CommodityKind::Grain)
                                .map(|q| q.supply_per_cycle as f64)
                                .unwrap_or(0.0)
                            + v2_quotes
                                .get(&CommodityKind::Livestock)
                                .map(|q| q.supply_per_cycle as f64)
                                .unwrap_or(0.0),
                        v2_quotes
                            .get(&CommodityKind::Bread)
                            .map(|q| q.demand_per_cycle as f64)
                            .unwrap_or(0.0)
                            + v2_quotes
                                .get(&CommodityKind::Grain)
                                .map(|q| q.demand_per_cycle as f64)
                                .unwrap_or(0.0),
                    ),
                    (
                        ResourceKind::Water,
                        water_target,
                        v2_quotes
                            .get(&CommodityKind::Timber)
                            .map(|q| q.supply_per_cycle as f64)
                            .unwrap_or(0.0),
                        v2_quotes
                            .get(&CommodityKind::Timber)
                            .map(|q| q.demand_per_cycle as f64)
                            .unwrap_or(0.0),
                    ),
                    (
                        ResourceKind::Salvage,
                        salvage_target,
                        v2_quotes
                            .get(&CommodityKind::SalvageAlloy)
                            .map(|q| q.supply_per_cycle as f64)
                            .unwrap_or(0.0),
                        v2_quotes
                            .get(&CommodityKind::SalvageAlloy)
                            .map(|q| q.demand_per_cycle as f64)
                            .unwrap_or(0.0),
                    ),
                    (
                        ResourceKind::Spores,
                        spores_target,
                        v2_quotes
                            .get(&CommodityKind::HerbalTonic)
                            .map(|q| q.supply_per_cycle as f64)
                            .unwrap_or(0.0),
                        v2_quotes
                            .get(&CommodityKind::HerbalTonic)
                            .map(|q| q.demand_per_cycle as f64)
                            .unwrap_or(0.0),
                    ),
                ];

                let mkt = ctx.world.markets.get_mut(&sid).unwrap();
                for (res, target, sup, dem) in projected {
                    let old_p = mkt
                        .prices
                        .get(&res)
                        .copied()
                        .unwrap_or_else(|| base_resource_price(res));
                    let new_p = (old_p * 0.70 + target * 0.30).clamp(0.30, 14.0);
                    mkt.prices.insert(res, new_p);
                    mkt.last_supply.insert(res, sup);
                    mkt.last_demand.insert(res, dem);
                }

                let fp = mkt.prices.get(&ResourceKind::Food).copied().unwrap_or(1.0);
                let wp = mkt.prices.get(&ResourceKind::Water).copied().unwrap_or(1.0);
                let basket_ratio = ((fp + wp) * 0.5) - 1.0;
                mkt.inflation_ema =
                    (mkt.inflation_ema * 0.85 + basket_ratio * 0.15).clamp(-0.6, 5.0);
                (fp, mkt.inflation_ema)
            } else {
                let stocks = [
                    (ResourceKind::Food, food_stock, 45.0, demand_food),
                    (ResourceKind::Water, water_stock, 45.0, demand_water),
                    (ResourceKind::Salvage, salvage_stock, 20.0, demand_salvage),
                    (ResourceKind::Spores, spores_stock, 20.0, demand_spores),
                ];
                let fx_pressure = (1.0 / fx.max(0.25)).powf(0.35);

                let mkt = ctx.world.markets.get_mut(&sid).unwrap();
                for (res, stock, denom, dem) in stocks {
                    let supply = (stock as f64 / denom).max(1.0);
                    let ratio = (dem / supply).clamp(0.55, 2.2);
                    // Acute physical scarcity premium when granaries/cisterns run nearly dry
                    let scarcity_mult = if matches!(res, ResourceKind::Food | ResourceKind::Water)
                        && stock < 60
                    {
                        1.0 + ((60.0 - stock as f64) / 60.0) * 0.65
                    } else {
                        1.0
                    };
                    let target = base_resource_price(res) * ratio * fx_pressure * scarcity_mult;
                    let old_p = mkt
                        .prices
                        .get(&res)
                        .copied()
                        .unwrap_or_else(|| base_resource_price(res));
                    let new_p = (old_p * 0.90 + target * 0.10).clamp(0.30, 12.0);
                    mkt.prices.insert(res, new_p);
                    mkt.last_supply.insert(res, supply);
                    mkt.last_demand.insert(res, dem);
                }

                let fp = mkt.prices.get(&ResourceKind::Food).copied().unwrap_or(1.0);
                let wp = mkt.prices.get(&ResourceKind::Water).copied().unwrap_or(1.0);
                let basket_ratio = ((fp + wp) * 0.5) - 1.0;
                mkt.inflation_ema =
                    (mkt.inflation_ema * 0.90 + basket_ratio * 0.10).clamp(-0.6, 5.0);
                (fp, mkt.inflation_ema)
            };

            if let Some(aid) = controller {
                actor_inflations.entry(aid).or_default().push(inflation_ema);
            }

            if new_food_price > 2.6 {
                let last_spike = self.last_price_spike_tick.get(&sid).copied().unwrap_or(0);
                if last_spike == 0 || ctx.tick.saturating_sub(last_spike) >= 45 {
                    self.last_price_spike_tick.insert(sid, ctx.tick);
                    ctx.bus.emit(
                        ctx.tick,
                        "economy.v1",
                        EventKind::PriceSpike,
                        rid,
                        vec![sid],
                        serde_json::json!({
                            "site": sid,
                            "food_price": new_food_price,
                            "inflation_ema": inflation_ema,
                        }),
                        ChronicleTier::Minor,
                    );
                }
            }

            // Official-vs-Street Price Fog (incentive-driven HideFailure DeceptionIntent)
            let is_capital = controller
                .and_then(|aid| ctx.world.graph.actor_capital_region(aid))
                == Some(rid);
            let mut falsified_food = false;
            if !is_capital && new_food_price > 2.0 {
                if let Some(owner) = controller {
                    if let Some(&gov_id) = ctx
                        .world
                        .graph
                        .office_assignment
                        .get(&(rid, OfficeKind::Governor))
                    {
                        let purges = ctx.world.actor_purge_count.get(&owner).copied().unwrap_or(0);
                        let gov_info = ctx
                            .world
                            .graph
                            .characters
                            .get(&gov_id)
                            .filter(|c| {
                                c.alive
                                    && c.home_actor_id == owner
                                    && (c.greed > 0.55 || purges >= 1 || c.audit_fear > 0.35)
                            })
                            .map(|c| c.name.clone());
                        if let Some(gov_name) = gov_info {
                            falsified_food = true;
                            let official_food = {
                                let mkt = ctx.world.markets.get_mut(&sid).unwrap();
                                let cur = mkt
                                    .official_prices
                                    .get(&ResourceKind::Food)
                                    .copied()
                                    .unwrap_or(1.0)
                                    .min(1.45);
                                mkt.official_prices.insert(ResourceKind::Food, cur);
                                cur
                            };
                            ctx.bus.push_deception(DeceptionIntent {
                                tick: ctx.tick,
                                target_actor_id: owner,
                                entity_id: rid,
                                field: "market.food_price".into(),
                                perpetrator: gov_id,
                                motive: DeceptionMotive::HideFailure,
                                delta_add: None,
                                override_value: Some(FieldValue::Float(official_food)),
                                summary: format!(
                                    "{gov_name} reported official food price {official_food:.2} while street price reached {new_food_price:.2}"
                                ),
                            });
                        }
                    }
                }
            }

            let mkt = ctx.world.markets.get_mut(&sid).unwrap();
            for res in ResourceKind::ALL {
                if falsified_food && res == ResourceKind::Food {
                    continue;
                }
                let actual = mkt
                    .prices
                    .get(&res)
                    .copied()
                    .unwrap_or_else(|| base_resource_price(res));
                let cur_off = mkt.official_prices.get(&res).copied().unwrap_or(actual);
                mkt.official_prices
                    .insert(res, cur_off * 0.75 + actual * 0.25);
            }
        }

        // B. Sovereign Currencies & Debt Service
        for &aid in &active_actors {
            let tax_inc = actor_tax_income.get(&aid).copied().unwrap_or(0.0);
            let cap_salvage = ctx
                .world
                .graph
                .actor_capital_region(aid)
                .and_then(|cr| ctx.world.truth.get_measured(cr, "stocks.salvage"))
                .and_then(|v| v.as_i64())
                .unwrap_or(60)
                .max(10) as f64;
            let avg_inf = actor_inflations
                .get(&aid)
                .filter(|v| !v.is_empty())
                .map(|v| v.iter().sum::<f64>() / v.len() as f64)
                .unwrap_or(0.0);

            let curr = ensure_currency(ctx.world, aid);
            if closed_economy_v2 {
                // Closed-loop v2 economy: household taxes are strictly conserved inside
                // workplaces_v2 (no thin-air v1 tax_inc faucet), and trade_v2 owns
                // fx_vs_salvage + CPI/monetary inflation_rate 100%.
                curr.salvage_reserves = curr.salvage_reserves.clamp(5.0, 25_000.0);
            } else {
                curr.treasury_coin = (curr.treasury_coin + tax_inc).min(50_000.0);
                let target_reserves = (cap_salvage * 1.8).clamp(30.0, 500.0);
                curr.salvage_reserves =
                    (curr.salvage_reserves * 0.96 + target_reserves * 0.04).clamp(15.0, 600.0);
                let computed_fx = compute_fx(curr);
                if curr.credit_frozen_until > ctx.tick {
                    // Keep FX depressed while sovereign credit remains frozen after a default
                    curr.fx_vs_salvage =
                        (curr.fx_vs_salvage * 0.92 + (computed_fx * 0.60) * 0.08).clamp(0.15, 2.0);
                } else {
                    curr.fx_vs_salvage = computed_fx;
                }
                curr.inflation_rate = avg_inf;
            }
        }

        if ctx.tick % 30 == 0 {
            let mut forced_defaulters = BTreeSet::new();
            for debt in &mut ctx.world.debts {
                if debt.defaulted || debt.principal <= 0.0 {
                    continue;
                }
                let interest = debt.principal * debt.interest_rate_per_season;
                let paid = if let Some(curr) = ctx.world.currencies.get_mut(&debt.debtor_actor_id) {
                    let p = interest.min(curr.treasury_coin).max(0.0);
                    curr.treasury_coin -= p;
                    p
                } else {
                    0.0
                };
                let unpaid = (interest - paid).max(0.0);
                if unpaid > 0.0 {
                    debt.principal += unpaid;
                }
                if debt.principal > 2500.0 {
                    forced_defaulters.insert(debt.debtor_actor_id);
                }
            }
            for aid in forced_defaulters {
                execute_default(aid, ctx.tick, true, ctx.world, ctx.bus);
            }
        }

        // B2. Army Upkeep & Bankruptcy Mutiny (every 15 ticks)
        if ctx.tick % 15 == 0 {
            let army_ids: Vec<ArmyId> = ctx
                .world
                .graph
                .armies
                .values()
                .filter(|a| a.active && a.strength > 0)
                .map(|a| a.id)
                .collect();
            for army_id in army_ids {
                let (owner, strength, morale, rid, army_name) = {
                    let Some(a) = ctx.world.graph.armies.get(&army_id) else {
                        continue;
                    };
                    if !a.active || a.strength <= 0 {
                        continue;
                    }
                    (
                        a.owner_actor_id,
                        a.strength,
                        a.morale,
                        a.location.current_region(),
                        a.name.clone(),
                    )
                };
                let upkeep = round2((strength as f64) * 0.12);
                let (paid, fx_vs_salvage) = if closed_economy_v2 {
                    let (treas_before, fx_cur) = {
                        let curr = ensure_currency(ctx.world, owner);
                        (curr.treasury_coin.max(0.0), curr.fx_vs_salvage)
                    };
                    let can_afford = treas_before >= upkeep;
                    let pay_target = if can_afford { upkeep } else { treas_before };
                    if pay_target > 0.0 {
                        let absorbed =
                            distribute_coin_to_local_citizens(ctx.world, rid, owner, pay_target);
                        if absorbed > 0.0 {
                            let curr = ensure_currency(ctx.world, owner);
                            curr.treasury_coin =
                                round2((curr.treasury_coin - absorbed).max(0.0));
                        }
                    }
                    (can_afford, fx_cur)
                } else {
                    let curr = ensure_currency(ctx.world, owner);
                    if curr.treasury_coin >= upkeep {
                        curr.treasury_coin -= upkeep;
                        (true, curr.fx_vs_salvage)
                    } else {
                        curr.treasury_coin = 0.0;
                        (false, curr.fx_vs_salvage)
                    }
                };
                if !paid && (fx_vs_salvage < 0.55 || morale < 0.55) {
                    let mut mutinied = false;
                    if let Some(a) = ctx.world.graph.armies.get_mut(&army_id) {
                        a.morale = (a.morale - 0.18).max(0.05);
                        a.strength = ((a.strength as f64) * 0.72).round() as i64;
                        if a.morale < 0.25 || a.strength < 25 {
                            a.active = false;
                            a.strength = 0;
                            mutinied = true;
                        }
                    }
                    if mutinied {
                        for est in ctx.world.graph.estates.values_mut() {
                            if est.region_id == rid {
                                est.unrest = (est.unrest + 0.22).min(1.0);
                            }
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "economy.v1",
                            EventKind::ArmyMutinied,
                            army_id,
                            vec![owner, rid],
                            serde_json::json!({
                                "army_name": army_name,
                                "owner": owner,
                                "region": rid,
                                "reason": "unpaid_bankruptcy",
                            }),
                            ChronicleTier::Historic,
                        );
                        if let Some(primary_sid) = ctx.world.graph.region_primary_site(rid) {
                            let loot = (strength / 2).clamp(35, 95);
                            ctx.world
                                .pending_stock_deltas
                                .push((primary_sid, ResourceKind::Food, -loot));
                            ctx.bus.emit(
                                ctx.tick,
                                "economy.v1",
                                EventKind::GranaryLooted,
                                rid,
                                vec![army_id, owner],
                                serde_json::json!({
                                    "army_name": army_name,
                                    "food_looted": loot,
                                }),
                                ChronicleTier::Notable,
                            );
                        }
                    }
                }
            }
        }

        // C. Autonomous NPC Merchant Arbitrage (legacy v1 only; disabled in closed-loop v2 where trade_v2 owns convoys)
        if !closed_economy_v2 && ctx.tick % 12 == 0 {
            let mut active_caravans = ctx
                .world
                .graph
                .caravans
                .values()
                .filter(|c| c.active)
                .count();
            let mut spawned = 0usize;
            let routes: Vec<Route> = ctx.world.graph.routes.values().cloned().collect();
            let fallback_owner = active_actors.first().copied();

            for route in routes {
                if active_caravans >= 14 || spawned >= 2 {
                    break;
                }
                let dirs = [
                    (route.from_region, route.to_region),
                    (route.to_region, route.from_region),
                ];
                let mut best: Option<(RegionId, RegionId, ResourceKind, f64)> = None;

                for (origin, dest) in dirs {
                    let (Some(orig_sid), Some(dest_sid)) = (
                        ctx.world.graph.region_primary_site(origin),
                        ctx.world.graph.region_primary_site(dest),
                    ) else {
                        continue;
                    };
                    let (Some(orig_mkt), Some(dest_mkt)) =
                        (ctx.world.markets.get(&orig_sid), ctx.world.markets.get(&dest_sid))
                    else {
                        continue;
                    };
                    let halted = ctx
                        .world
                        .halted_exports
                        .get(&origin)
                        .cloned()
                        .unwrap_or_default();
                    let dest_fx = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&dest)
                        .copied()
                        .flatten()
                        .and_then(|aid| ctx.world.currencies.get(&aid))
                        .map(|c| c.fx_vs_salvage)
                        .unwrap_or(1.0);

                    for res in [ResourceKind::Food, ResourceKind::Water, ResourceKind::Salvage] {
                        if halted.contains(&res) {
                            continue;
                        }
                        let (stock_key, min_surplus) = match res {
                            ResourceKind::Food => ("stocks.food", 140),
                            ResourceKind::Water => ("stocks.water", 140),
                            ResourceKind::Salvage => ("stocks.salvage", 60),
                            ResourceKind::Spores => ("stocks.spores", 60),
                        };
                        let stock = ctx
                            .world
                            .truth
                            .get_measured(origin, stock_key)
                            .and_then(|v| v.as_i64())
                            .unwrap_or(0);
                        if stock <= min_surplus {
                            continue;
                        }
                        let orig_p = orig_mkt
                            .prices
                            .get(&res)
                            .copied()
                            .unwrap_or_else(|| base_resource_price(res));
                        let dest_p = dest_mkt
                            .prices
                            .get(&res)
                            .copied()
                            .unwrap_or_else(|| base_resource_price(res));
                        let mut tariff = ctx
                            .world
                            .route_tariffs
                            .get(&(route.id, res))
                            .copied()
                            .unwrap_or(0.0);
                        if region_has_sect_tenet(ctx.world, origin, SectTenet::BlackMarketGuild, 30)
                            || region_has_sect_tenet(ctx.world, dest, SectTenet::BlackMarketGuild, 30)
                        {
                            tariff *= 0.50;
                        }
                        let spread = (dest_p * dest_fx) - orig_p - tariff;
                        if spread > 0.45 && best.map(|b| spread > b.3).unwrap_or(true) {
                            best = Some((origin, dest, res, spread));
                        }
                    }
                }

                if let Some((origin, dest, res, spread)) = best {
                    let owner = ctx
                        .world
                        .graph
                        .region_controller
                        .get(&origin)
                        .copied()
                        .flatten()
                        .or(fallback_owner);
                    let (Some(owner), Some(orig_sid), Some(dest_sid)) = (
                        owner,
                        ctx.world.graph.region_primary_site(origin),
                        ctx.world.graph.region_primary_site(dest),
                    ) else {
                        continue;
                    };
                    let amount = match res {
                        ResourceKind::Salvage => ctx.rng.gen_range(12i64..=25i64),
                        _ => ctx.rng.gen_range(25i64..=45i64),
                    };
                    let mut cargo = BTreeMap::new();
                    cargo.insert(res, amount);
                    ctx.world
                        .pending_stock_deltas
                        .push((orig_sid, res, -amount));
                    let cid = ctx.world.graph.alloc_id();
                    ctx.world.graph.caravans.insert(
                        cid,
                        Caravan {
                            id: cid,
                            owner_actor_id: owner,
                            master_char_id: None,
                            location: EntityLocation::AtSite {
                                site_id: orig_sid,
                                region_id: origin,
                            },
                            path: vec![dest],
                            dest_site_id: dest_sid,
                            declared_cargo: cargo.clone(),
                            cargo,
                            active: true,
                        },
                    );
                    let tier = if spread > 1.2 {
                        ChronicleTier::Minor
                    } else {
                        ChronicleTier::Silent
                    };
                    ctx.bus.emit(
                        ctx.tick,
                        "economy.v1",
                        EventKind::MerchantArbitrageDispatched,
                        cid,
                        vec![origin, dest],
                        serde_json::json!({
                            "owner": owner,
                            "origin": origin,
                            "dest": dest,
                            "resource": res.as_str(),
                            "amount": amount,
                            "spread": spread,
                        }),
                        tier,
                    );
                    active_caravans += 1;
                    spawned += 1;
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            if let Some(sid) = world.graph.region_primary_site(rid) {
                if let Some(mkt) = world.markets.get(&sid) {
                    let food_p = mkt.prices.get(&ResourceKind::Food).copied().unwrap_or(1.0);
                    let water_p = mkt.prices.get(&ResourceKind::Water).copied().unwrap_or(1.0);
                    let salvage_p = mkt.prices.get(&ResourceKind::Salvage).copied().unwrap_or(3.0);
                    let spores_p = mkt.prices.get(&ResourceKind::Spores).copied().unwrap_or(2.5);
                    let inf = mkt.inflation_ema;

                    world.truth.set_measured(rid, "market.food_price", FieldValue::Float(food_p));
                    world.truth.set_measured(rid, "market.water_price", FieldValue::Float(water_p));
                    world.truth.set_measured(rid, "market.salvage_price", FieldValue::Float(salvage_p));
                    world.truth.set_measured(rid, "market.spores_price", FieldValue::Float(spores_p));
                    world.truth.set_measured(rid, "market.inflation", FieldValue::Float(inf));
                }
            }
        }

        let aids: Vec<ActorId> = world.graph.actors.keys().copied().collect();
        let tick = world.tick;
        for aid in aids {
            let Some(curr) = world.currencies.get(&aid).cloned() else {
                continue;
            };
            let debt_total: f64 = world
                .debts
                .iter()
                .filter(|d| d.debtor_actor_id == aid && !d.defaulted)
                .map(|d| d.principal)
                .sum();

            world.truth.set_measured(aid, "currency.fx", FieldValue::Float(curr.fx_vs_salvage));
            world.truth.set_measured(aid, "currency.purity", FieldValue::Float(curr.purity));
            world.truth.set_measured(aid, "currency.inflation", FieldValue::Float(curr.inflation_rate));
            world.truth.set_measured(aid, "currency.treasury", FieldValue::Float(curr.treasury_coin));
            world.truth.set_measured(aid, "currency.debt_total", FieldValue::Float(debt_total));

            // Actors have direct, audited knowledge of their own treasury & currency state
            let ledger = world
                .ledgers
                .entry(aid)
                .or_insert_with(|| EpistemicLedger::new(aid));
            for (key, val) in [
                ("currency.fx", curr.fx_vs_salvage),
                ("currency.purity", curr.purity),
                ("currency.inflation", curr.inflation_rate),
                ("currency.treasury", curr.treasury_coin),
                ("currency.debt_total", debt_total),
            ] {
                ledger.upsert_field(
                    aid,
                    EntityKind::Actor,
                    key,
                    BeliefRecord {
                        value: FieldValue::Float(val),
                        observed_tick: tick,
                        received_tick: tick,
                        source: InfoSource::DirectCapital,
                        audit_status: AuditStatus::Audited,
                        deception_trace: None,
                    },
                );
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
