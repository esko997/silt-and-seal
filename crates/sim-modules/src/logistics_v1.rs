use policy_dsl::PolicyAction;
use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct LogisticsV1 {
    pub site_stocks: BTreeMap<SiteId, BTreeMap<ResourceKind, i64>>,
    pub route_patrols: BTreeMap<RouteId, u32>,
    pub region_garrisons: BTreeMap<RegionId, i64>,
}

impl LogisticsV1 {
    pub fn site_food(&self, site_id: SiteId) -> i64 {
        self.site_stocks
            .get(&site_id)
            .and_then(|m| m.get(&ResourceKind::Food))
            .copied()
            .unwrap_or(0)
    }

    fn add_stock(&mut self, site_id: SiteId, res: ResourceKind, delta: i64) {
        let entry = self.site_stocks.entry(site_id).or_default().entry(res).or_insert(0);
        *entry = (*entry + delta).max(0);
    }
}

impl SimModule for LogisticsV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "logistics.v1".to_string(),
            slot: Some("logistics".to_string()),
            phase: TickPhase::Logistics,
            depends_on: vec!["ecology.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "stocks.food".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "units".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "stocks.water".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "units".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "stocks.salvage".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "units".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "stocks.spores".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "units".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "reported_food_days".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "days".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "garrison_strength".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "troops".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "caravan".into(),
                    summary: "Dispatch physical supply caravan(from_region, to_region, food, salvage)".into(),
                },
                OrderVerbSpec {
                    verb: "army_march".into(),
                    summary: "March army along shortest route(army, to_region)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec { name: "set_ration".into(), arity: 1, summary: "Set regional ration multiplier".into() },
                ActionSpec { name: "tariff".into(), arity: 2, summary: "Set route tariff(resource, rate)".into() },
                ActionSpec { name: "halt_export".into(), arity: 1, summary: "Halt regional exports of resource".into() },
                ActionSpec { name: "patrol_route".into(), arity: 0, summary: "Patrol route to reduce raid risk".into() },
                ActionSpec { name: "reinforce_garrison".into(), arity: 1, summary: "Raise defensive garrison toward target".into() },
                ActionSpec { name: "intercept_hostile".into(), arity: 0, summary: "Commit local garrison against raiders/hostiles".into() },
            ],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in rids {
            self.region_garrisons.insert(rid, ctx.rng.gen_range(50..95));
            if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                let mut m = BTreeMap::new();
                m.insert(ResourceKind::Food, ctx.rng.gen_range(180..320));
                m.insert(ResourceKind::Water, ctx.rng.gen_range(180..300));
                m.insert(ResourceKind::Salvage, ctx.rng.gen_range(40..100));
                m.insert(ResourceKind::Spores, ctx.rng.gen_range(25..80));
                self.site_stocks.insert(sid, m);
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "caravan" => {
                let Some(from_r) = order.params.get("from_region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing from_region".into() });
                };
                let Some(to_r) = order.params.get("to_region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing to_region".into() });
                };
                if ctx.world.graph.region_controller.get(&from_r).copied().flatten() != Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected { reason: "actor does not control origin region".into() });
                }
                let Some(from_s) = ctx.world.graph.region_primary_site(from_r) else {
                    return Some(OrderOutcome::Rejected { reason: "origin has no site".into() });
                };
                let Some(to_s) = ctx.world.graph.region_primary_site(to_r) else {
                    return Some(OrderOutcome::Rejected { reason: "dest has no site".into() });
                };
                let Some(path) = ctx.world.graph.shortest_path(from_r, to_r) else {
                    return Some(OrderOutcome::Rejected { reason: "no route path to destination".into() });
                };
                let mut cargo = BTreeMap::new();
                let halted = ctx.world.halted_exports.get(&from_r).cloned().unwrap_or_default();
                for res in ResourceKind::ALL {
                    let req = order.params.get(res.as_str()).and_then(|v| v.as_i64()).unwrap_or(0);
                    if req > 0 && !halted.contains(&res) {
                        let avail = self.site_stocks.get(&from_s).and_then(|m| m.get(&res)).copied().unwrap_or(0);
                        let take = req.min(avail);
                        if take > 0 {
                            self.add_stock(from_s, res, -take);
                            cargo.insert(res, take);
                        }
                    }
                }
                if cargo.is_empty() {
                    return Some(OrderOutcome::Rejected { reason: "no loadable cargo available".into() });
                }

                // Optional caravan master NPC with greed trait for realistic tariff evasion
                let master_id = ctx.world.graph.alloc_id();
                let greed = ctx.rng.gen_range(0.25..0.85);
                ctx.world.graph.characters.insert(
                    master_id,
                    Character {
                        id: master_id,
                        name: format!("Master #{}", master_id.0),
                        home_actor_id: order.actor_id,
                        estate_id: None,
                        office: OfficeKind::CaravanMaster,
                        location_region_id: from_r,
                        alive: true,
                        loyalty: 0.65,
                        greed,
                        ambition: 0.30,
                        self_preservation: 0.60,
                        honor: 1.0 - greed * 0.6,
                        audit_fear: 0.15,
                        plotting_coup: false,
                        secret_food_stash: 0,
                        secret_coin_stash: 0.0,
                        memories: Vec::new(),
                        person_id: None,
                    },
                );

                let cid = ctx.world.graph.alloc_id();
                let declared_cargo = cargo.clone();
                ctx.world.graph.caravans.insert(
                    cid,
                    Caravan {
                        id: cid,
                        owner_actor_id: order.actor_id,
                        master_char_id: Some(master_id),
                        location: EntityLocation::AtSite { site_id: from_s, region_id: from_r },
                        path,
                        dest_site_id: to_s,
                        cargo,
                        declared_cargo,
                        active: true,
                    },
                );
                ctx.bus.emit(
                    ctx.tick,
                    "logistics.v1",
                    EventKind::CaravanDispatched,
                    cid,
                    vec![from_r, to_r],
                    serde_json::json!({ "actor": order.actor_id, "from": from_r, "to": to_r }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted { note: format!("caravan {cid} dispatched") })
            }
            "army_march" => {
                let Some(army_id) = order.params.get("army").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing army id".into() });
                };
                let Some(to_r) = order.params.get("to_region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing to_region".into() });
                };
                let Some(army) = ctx.world.graph.armies.get(&army_id) else {
                    return Some(OrderOutcome::Rejected { reason: "unknown army".into() });
                };
                if army.owner_actor_id != order.actor_id || !army.active {
                    return Some(OrderOutcome::Rejected { reason: "army not controlled or inactive".into() });
                }
                let start_r = army.location.current_region();
                let Some(path) = ctx.world.graph.shortest_path(start_r, to_r) else {
                    return Some(OrderOutcome::Rejected { reason: "unreachable destination".into() });
                };
                ctx.world.graph.armies.get_mut(&army_id).unwrap().path = path;
                Some(OrderOutcome::Accepted { note: format!("army {army_id} marching to {to_r}") })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        match action.action_name.as_str() {
            "set_ration" => {
                if let Some(rate) = action.arg_f64(0, "rate") {
                    ctx.world.region_rations.insert(action.target_entity, rate.clamp(0.4, 1.2));
                    return true;
                }
                false
            }
            "tariff" => {
                if let (Some(res_s), Some(rate)) = (action.arg_str(0, "resource"), action.arg_f64(1, "rate")) {
                    if let Some(res) = ResourceKind::parse(res_s) {
                        ctx.world.route_tariffs.insert((action.target_entity, res), rate.clamp(0.0, 0.6));
                        return true;
                    }
                }
                false
            }
            "halt_export" => {
                if let Some(res_s) = action.arg_str(0, "resource") {
                    if let Some(res) = ResourceKind::parse(res_s) {
                        let list = ctx.world.halted_exports.entry(action.target_entity).or_default();
                        if !list.contains(&res) {
                            list.push(res);
                        }
                        return true;
                    }
                }
                false
            }
            "patrol_route" => {
                self.route_patrols.insert(action.target_entity, 15);
                true
            }
            "reinforce_garrison" => {
                let target = action.arg_i64(0, "min").unwrap_or(80);
                let cur = self.region_garrisons.get(&action.target_entity).copied().unwrap_or(50);
                if cur < target {
                    if let Some(sid) = ctx.world.graph.region_primary_site(action.target_entity) {
                        let food = self.site_food(sid);
                        if food >= 30 {
                            self.add_stock(sid, ResourceKind::Food, -20);
                            self.region_garrisons.insert(action.target_entity, (cur + 15).min(target));
                        }
                    }
                }
                true
            }
            "intercept_hostile" => {
                self.route_patrols.insert(action.target_entity, 20);
                true
            }
            _ => false,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        // 0a. Lazily initialize stocks & garrisons for any newly founded frontier site/region
        // so chartered/founded frontier towns never starve to 0 on Tick + 1.
        let all_rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for &rid in &all_rids {
            self.region_garrisons.entry(rid).or_insert(50);
        }
        let all_sites: Vec<(SiteId, RegionId)> = ctx
            .world
            .graph
            .sites
            .iter()
            .map(|(&sid, s)| (sid, s.region_id))
            .collect();
        for (sid, rid) in all_sites {
            self.site_stocks.entry(sid).or_insert_with(|| {
                let v2_food = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| {
                        (inv.get(CommodityKind::Bread) as i64)
                            + (inv.get(CommodityKind::Grain) as i64)
                    })
                    .unwrap_or(0);
                let mut m = BTreeMap::new();
                m.insert(ResourceKind::Food, v2_food.max(80));
                m.insert(ResourceKind::Water, 80);
                m.insert(ResourceKind::Salvage, 30);
                m.insert(ResourceKind::Spores, 20);
                m
            });
        }

        // 0b. Drain cross-module physical stock conservation deltas
        let mut negative_food_delta_sites: BTreeSet<SiteId> = BTreeSet::new();
        for (site_id, res, delta) in ctx.world.pending_stock_deltas.drain(..) {
            if res == ResourceKind::Food && delta < 0 {
                negative_food_delta_sites.insert(site_id);
            }
            self.add_stock(site_id, res, delta);
        }

        // 1. Apply HarvestProduced / HarvestFailed from Environment phase (coupled to Farmers & WaterKeepers)
        let harvests: Vec<(RegionId, i64, i64, i64, i64)> = ctx
            .bus
            .current_tick_events
            .iter()
            .filter(|e| matches!(e.kind, EventKind::HarvestProduced | EventKind::HarvestFailed))
            .map(|e| {
                (
                    e.primary_entity,
                    e.payload["food"].as_i64().unwrap_or(0),
                    e.payload["water"].as_i64().unwrap_or(0),
                    e.payload["spores"].as_i64().unwrap_or(0),
                    e.payload["salvage"].as_i64().unwrap_or(0),
                )
            })
            .collect();
        for (rid, food, water, spores, salvage) in harvests {
            if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                let (farmer_factor, water_factor) = if let Some(cohorts) = ctx.world.pops.get(&sid) {
                    let farmers: i64 = cohorts
                        .iter()
                        .filter(|c| c.profession == Profession::Farmers)
                        .map(|c| c.size.max(0))
                        .sum();
                    let water_keepers: i64 = cohorts
                        .iter()
                        .filter(|c| c.profession == Profession::WaterKeepers)
                        .map(|c| c.size.max(0))
                        .sum();
                    (
                        (farmers as f64 / 450.0).clamp(0.60, 1.40),
                        (water_keepers as f64 / 150.0).clamp(0.65, 1.35),
                    )
                } else {
                    (1.0, 1.0)
                };
                let adj_food = ((food as f64) * farmer_factor).round() as i64;
                let adj_water = ((water as f64) * water_factor).round() as i64;
                self.add_stock(sid, ResourceKind::Food, adj_food);
                self.add_stock(sid, ResourceKind::Water, adj_water);
                self.add_stock(sid, ResourceKind::Spores, spores);
                self.add_stock(sid, ResourceKind::Salvage, salvage);
            }
        }

        // 2. Daily consumption per region (scaled gently by actual living population so newly
        //    founded 6-settler FOBs don't burn 240-pop rations)
        let has_people = !ctx.world.people.is_empty();
        let mut alive_pop_by_region: BTreeMap<RegionId, i64> = BTreeMap::new();
        if has_people {
            for p in &ctx.world.people {
                if p.alive {
                    *alive_pop_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }
        }
        for &rid in &all_rids {
            let ration = ctx.world.region_rations.get(&rid).copied().unwrap_or(1.0);
            if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                let (food_use, water_use) = if has_people {
                    let alive_pop = alive_pop_by_region.get(&rid).copied().unwrap_or(0);
                    let pop_scale = (alive_pop / 40).clamp(1, 6);
                    (
                        ((pop_scale as f64) * ration).round().max(1.0) as i64,
                        pop_scale.min(5),
                    )
                } else {
                    ((6.0 * ration).round() as i64, 5i64)
                };
                self.add_stock(sid, ResourceKind::Food, -food_use);
                self.add_stock(sid, ResourceKind::Water, -water_use);
            }
        }

        // 2b. Closed-loop v2 sync: floor v1 granary Food at real v2 warehouse Bread + Grain + Livestock
        // so cities with healthy v2 food stock never trigger fake v1 starvation (skipping sites
        // that just suffered a direct negative stock delta like governor skim or famine drain).
        if !ctx.world.region_inventories.is_empty() {
            for &rid in &all_rids {
                if let Some(sid) = ctx.world.graph.region_primary_site(rid) {
                    if negative_food_delta_sites.contains(&sid) {
                        continue;
                    }
                    if let Some(inv) = ctx.world.region_inventories.get(&rid) {
                        let v2_food = (inv.get(CommodityKind::Bread) as i64)
                            + (inv.get(CommodityKind::Grain) as i64)
                            + (inv.get(CommodityKind::Livestock) as i64);
                        if v2_food > 0 {
                            let entry = self
                                .site_stocks
                                .entry(sid)
                                .or_default()
                                .entry(ResourceKind::Food)
                                .or_insert(0);
                            if *entry < v2_food {
                                *entry = v2_food;
                            }
                        }
                    }
                }
            }
        }

        // Decay patrol timers
        for v in self.route_patrols.values_mut() {
            *v = v.saturating_sub(1);
        }

        // 3. Advance Caravans
        let cids: Vec<CaravanId> = ctx.world.graph.caravans.keys().copied().collect();
        for cid in cids {
            let Some(car) = ctx.world.graph.caravans.get(&cid).cloned() else { continue };
            if !car.active {
                continue;
            }
            let (new_loc, new_path, arrived, crossed_route) =
                advance_entity_along_path(&car.location, &car.path, &ctx.world, ctx.rng, false);

            let car_mut = ctx.world.graph.caravans.get_mut(&cid).unwrap();
            car_mut.location = new_loc;
            car_mut.path = new_path;

            // Check raid risk & tariff evasion when crossing a route
            if let Some(route_id) = crossed_route {
                let patrolled = self.route_patrols.get(&route_id).copied().unwrap_or(0) > 0;
                let hazard = ctx
                    .world
                    .truth
                    .get_measured(route_id, "route_hazard")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.15);
                let raid_prob = if patrolled { hazard * 0.12 } else { hazard * 0.45 };
                if ctx.rng.gen_bool(raid_prob.clamp(0.0, 0.50)) {
                    for val in car_mut.cargo.values_mut() {
                        *val = (*val * 65) / 100;
                    }
                    ctx.bus.emit(
                        ctx.tick,
                        "logistics.v1",
                        EventKind::CaravanRaided,
                        cid,
                        vec![route_id],
                        serde_json::json!({ "route": route_id, "owner": car.owner_actor_id }),
                        ChronicleTier::Notable,
                    );
                }

                // Incentive-driven Tariff Evasion (only if tariff >= 0.15 and master is greedy!)
                let tariff = ctx
                    .world
                    .route_tariffs
                    .get(&(route_id, ResourceKind::Salvage))
                    .copied()
                    .unwrap_or(0.0);
                if tariff >= 0.15 {
                    if let Some(mid) = car.master_char_id {
                        let greedy = ctx
                            .world
                            .graph
                            .characters
                            .get(&mid)
                            .map(|c| c.greed > c.honor)
                            .unwrap_or(false);
                        if greedy {
                            let actual_salvage = car_mut.cargo.get(&ResourceKind::Salvage).copied().unwrap_or(0);
                            if actual_salvage > 5 {
                                let declared = actual_salvage / 2;
                                car_mut.declared_cargo.insert(ResourceKind::Salvage, declared);
                                ctx.bus.emit(
                                    ctx.tick,
                                    "logistics.v1",
                                    EventKind::TariffEvaded,
                                    cid,
                                    vec![route_id, mid],
                                    serde_json::json!({ "actual": actual_salvage, "declared": declared }),
                                    ChronicleTier::Minor,
                                );
                                ctx.bus.push_deception(DeceptionIntent {
                                    tick: ctx.tick,
                                    target_actor_id: car.owner_actor_id,
                                    entity_id: cid,
                                    field: "cargo.salvage".into(),
                                    perpetrator: mid,
                                    motive: DeceptionMotive::EvadeTariff,
                                    delta_add: None,
                                    override_value: Some(FieldValue::Int(declared)),
                                    summary: format!(
                                        "Caravan master under-declared salvage ({declared} vs {actual_salvage}) to dodge {:.0}% tariff",
                                        tariff * 100.0
                                    ),
                                });
                            }
                        }
                    }
                }
            }

            if arrived {
                let dest_s = car_mut.dest_site_id;
                let dest_r = ctx.world.graph.sites.get(&dest_s).map(|s| s.region_id).unwrap_or(car.location.current_region());
                let cargo = car_mut.cargo.clone();
                let delivered_food = cargo.get(&ResourceKind::Food).copied().unwrap_or(0);
                car_mut.active = false;
                car_mut.location = EntityLocation::AtSite { site_id: dest_s, region_id: dest_r };
                let pre_food = self.site_food(dest_s);
                for (res, amt) in cargo {
                    self.add_stock(dest_s, res, amt);
                }
                let post_food = self.site_food(dest_s);
                ctx.bus.emit(
                    ctx.tick,
                    "logistics.v1",
                    EventKind::CaravanArrived,
                    cid,
                    vec![dest_r, dest_s],
                    serde_json::json!({
                        "owner": car.owner_actor_id,
                        "dest_region": dest_r,
                        "delivered_food": delivered_food,
                        "pre_delivery_granary_food": pre_food,
                        "observed_granary_food": post_food,
                    }),
                    ChronicleTier::Minor,
                );
            }
        }

        // 4. Advance Armies, Supply, Foraging & Battles
        let aids: Vec<ArmyId> = ctx.world.graph.armies.keys().copied().collect();
        for aid in aids {
            let Some(army) = ctx.world.graph.armies.get(&aid).cloned() else { continue };
            if !army.active || army.strength <= 0 {
                continue;
            }
            let (new_loc, new_path, _arrived, _) =
                advance_entity_along_path(&army.location, &army.path, &ctx.world, ctx.rng, false);
            let cur_r = new_loc.current_region();
            let cur_primary_site = ctx.world.graph.region_primary_site(cur_r);
            let cur_controller = ctx.world.graph.region_controller.get(&cur_r).copied().flatten();
            let owner_kind = ctx
                .world
                .graph
                .actors
                .get(&army.owner_actor_id)
                .map(|a| a.actor_kind);
            let capture_owner: Option<ActorId> = match owner_kind {
                Some(ActorKind::Sovereign) => Some(army.owner_actor_id),
                Some(ActorKind::Mercenary) => ctx
                    .world
                    .merc_contracts
                    .get(&army.owner_actor_id)
                    .map(|c| c.employer_actor_id),
                _ => None,
            };
            let army_mut = ctx.world.graph.armies.get_mut(&aid).unwrap();
            army_mut.location = new_loc;
            army_mut.path = new_path;

            // Consume supply or forage locally (uncontracted mercenary camps self-sustain peacefully
            // instead of strip-foraging their neutral host town to zero food!)
            let is_idle_merc = owner_kind == Some(ActorKind::Mercenary) && capture_owner.is_none();
            let need = (army_mut.strength / 25).max(2);
            if is_idle_merc {
                if army_mut.food_supply < 60 {
                    army_mut.food_supply = 60;
                }
            } else if army_mut.food_supply >= need {
                army_mut.food_supply -= need;
            } else {
                army_mut.food_supply = 0;
                if let Some(sid) = cur_primary_site {
                    self.add_stock(sid, ResourceKind::Food, -need * 2);
                }
                army_mut.morale = (army_mut.morale - 0.03).max(0.20);
                ctx.bus.emit(
                    ctx.tick,
                    "logistics.v1",
                    EventKind::ArmyForaged,
                    cur_r,
                    vec![aid],
                    serde_json::json!({ "army": aid, "owner": army.owner_actor_id }),
                    ChronicleTier::Minor,
                );
            }

            // Resupply if at friendly site (or contracted employer's site for Mercenaries)
            let is_friendly = cur_controller == Some(army.owner_actor_id)
                || (capture_owner.is_some() && cur_controller == capture_owner);
            if is_friendly {
                if let Some(sid) = cur_primary_site {
                    if army_mut.food_supply < 120 && self.site_food(sid) > 80 {
                        self.add_stock(sid, ResourceKind::Food, -30);
                        army_mut.food_supply += 30;
                    }
                }
            } else if army_mut.path.is_empty() {
                if let Some(capturer) = capture_owner {
                    // Entered hostile/unclaimed region — resolve clash with local garrison!
                    let gar = self.region_garrisons.get(&cur_r).copied().unwrap_or(40);
                    let power_atk = (army_mut.strength as f64) * army_mut.morale;
                    let power_def = gar as f64;
                    if power_atk > power_def * 1.15 {
                        let atk_loss = ((gar as f64) * 0.35).round() as i64;
                        army_mut.strength = (army_mut.strength - atk_loss).max(10);
                        self.region_garrisons.insert(cur_r, 35);
                        let prev_owner = ctx.world.graph.region_controller.get(&cur_r).copied().flatten();
                        ctx.world.graph.region_controller.insert(cur_r, Some(capturer));
                        for &sid in &ctx.world.graph.regions[&cur_r].site_ids.clone() {
                            ctx.world.graph.site_controller.insert(sid, Some(capturer));
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "logistics.v1",
                            EventKind::RegionCaptured,
                            cur_r,
                            vec![aid],
                            serde_json::json!({
                                "new_owner": capturer,
                                "prev_owner": prev_owner,
                                "attacker_losses": atk_loss,
                            }),
                            ChronicleTier::Historic,
                        );
                    } else {
                        let atk_loss = ((army_mut.strength as f64) * 0.35).round() as i64;
                        army_mut.strength = (army_mut.strength - atk_loss).max(0);
                        army_mut.morale = (army_mut.morale - 0.15).max(0.15);
                        if army_mut.strength == 0 {
                            army_mut.active = false;
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "logistics.v1",
                            EventKind::BattleResolved,
                            cur_r,
                            vec![aid],
                            serde_json::json!({
                                "army": aid,
                                "owner": army.owner_actor_id,
                                "attacker_losses": atk_loss,
                                "repulsed": true,
                            }),
                            ChronicleTier::Notable,
                        );
                    }
                }
            }
        }

        // 5. Advance physical Couriers and Operatives along routes
        let courier_ids: Vec<CourierId> = ctx.world.graph.couriers.keys().copied().collect();
        for cid in courier_ids {
            let Some(c) = ctx.world.graph.couriers.get(&cid).cloned() else { continue };
            if !c.active {
                continue;
            }
            let (new_loc, new_path, _, _) =
                advance_entity_along_path(&c.location, &c.path, &ctx.world, ctx.rng, true);
            let cm = ctx.world.graph.couriers.get_mut(&cid).unwrap();
            cm.location = new_loc;
            cm.path = new_path;
        }

        let op_ids: Vec<EntityId> = ctx.world.graph.operatives.keys().copied().collect();
        for oid in op_ids {
            let Some(op) = ctx.world.graph.operatives.get(&oid).cloned() else { continue };
            if !op.active || op.path.is_empty() {
                continue;
            }
            let (new_loc, new_path, _, _) =
                advance_entity_along_path(&op.location, &op.path, &ctx.world, ctx.rng, true);
            let om = ctx.world.graph.operatives.get_mut(&oid).unwrap();
            om.location = new_loc;
            om.path = new_path;
        }

        // 6. Advance physical RefugeeWaves along routes (standard pace)
        let ref_ids: Vec<EntityId> = ctx.world.graph.refugees.keys().copied().collect();
        for wid in ref_ids {
            let Some(wave) = ctx.world.graph.refugees.get(&wid).cloned() else { continue };
            if !wave.active {
                continue;
            }
            if wave.path.is_empty() && !matches!(wave.location, EntityLocation::OnRoute { .. }) {
                continue;
            }
            let (new_loc, new_path, _, _) =
                advance_entity_along_path(&wave.location, &wave.path, &ctx.world, ctx.rng, false);
            let wm = ctx.world.graph.refugees.get_mut(&wid).unwrap();
            wm.location = new_loc;
            wm.path = new_path;
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let has_people = !world.people.is_empty();
        let mut alive_pop_by_region: BTreeMap<RegionId, i64> = BTreeMap::new();
        if has_people {
            for p in &world.people {
                if p.alive {
                    *alive_pop_by_region.entry(p.region_id).or_insert(0) += 1;
                }
            }
        }
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            let gar = self.region_garrisons.get(&rid).copied().unwrap_or(50);
            world.truth.set_measured(rid, "garrison_strength", FieldValue::Int(gar));
            if let Some(sid) = world.graph.region_primary_site(rid) {
                if let Some(stocks) = self.site_stocks.get(&sid) {
                    let food = stocks.get(&ResourceKind::Food).copied().unwrap_or(0);
                    let water = stocks.get(&ResourceKind::Water).copied().unwrap_or(0);
                    let salvage = stocks.get(&ResourceKind::Salvage).copied().unwrap_or(0);
                    let spores = stocks.get(&ResourceKind::Spores).copied().unwrap_or(0);
                    let ration = world.region_rations.get(&rid).copied().unwrap_or(1.0);
                    let base_daily = if has_people {
                        let alive_pop = alive_pop_by_region.get(&rid).copied().unwrap_or(0);
                        (alive_pop / 40).clamp(1, 6) as f64
                    } else {
                        6.0
                    };
                    let daily = (base_daily * ration).max(1.0);
                    let food_days = (food as f64 / daily).floor() as i64;

                    world.truth.set_measured(rid, "stocks.food", FieldValue::Int(food));
                    world.truth.set_measured(rid, "stocks.water", FieldValue::Int(water));
                    world.truth.set_measured(rid, "stocks.salvage", FieldValue::Int(salvage));
                    world.truth.set_measured(rid, "stocks.spores", FieldValue::Int(spores));
                    world.truth.set_measured(rid, "reported_food_days", FieldValue::Int(food_days));
                }
            }
        }

        // Entity-level Caravan & Army ground truth
        let caravans: Vec<(CaravanId, RegionId, i64, i64)> = world
            .graph
            .caravans
            .values()
            .filter(|c| c.active)
            .map(|c| {
                (
                    c.id,
                    c.location.current_region(),
                    c.cargo.get(&ResourceKind::Food).copied().unwrap_or(0),
                    c.cargo.get(&ResourceKind::Salvage).copied().unwrap_or(0),
                )
            })
            .collect();
        for (cid, rid, food, salvage) in caravans {
            world.truth.set_measured(cid, "location_region", FieldValue::Entity(rid));
            world.truth.set_measured(cid, "cargo.food", FieldValue::Int(food));
            world.truth.set_measured(cid, "cargo.salvage", FieldValue::Int(salvage));
        }

        let armies: Vec<(ArmyId, RegionId, i64, f64)> = world
            .graph
            .armies
            .values()
            .filter(|a| a.active)
            .map(|a| (a.id, a.location.current_region(), a.strength, a.morale))
            .collect();
        for (aid, rid, str_, mor) in armies {
            world.truth.set_measured(aid, "location_region", FieldValue::Entity(rid));
            world.truth.set_measured(aid, "army.strength", FieldValue::Int(str_));
            world.truth.set_measured(aid, "army.morale", FieldValue::Float(mor));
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

fn advance_entity_along_path(
    loc: &EntityLocation,
    path: &[RegionId],
    world: &WorldState,
    rng: &mut rand_chacha::ChaCha8Rng,
    fast_runner: bool,
) -> (EntityLocation, Vec<RegionId>, bool, Option<RouteId>) {
    match *loc {
        EntityLocation::OnRoute { route_id, from, to, progress, total } => {
            // Storms can stall movement for a tick
            let storm = world
                .truth
                .entities
                .get(&to)
                .map(|t| t.symptoms.contains("sym:glass_storm"))
                .unwrap_or(false);
            if storm && rng.gen_bool(0.55) {
                return (loc.clone(), path.to_vec(), false, None);
            }
            let step = if fast_runner { 2 } else { 1 };
            let next_prog = progress + step;
            if next_prog >= total {
                let arrived = path.is_empty();
                (EntityLocation::InRegion { region_id: to }, path.to_vec(), arrived, Some(route_id))
            } else {
                (
                    EntityLocation::OnRoute {
                        route_id,
                        from,
                        to,
                        progress: next_prog,
                        total,
                    },
                    path.to_vec(),
                    false,
                    None,
                )
            }
        }
        EntityLocation::AtSite { region_id, .. } | EntityLocation::InRegion { region_id } => {
            if path.is_empty() {
                return (loc.clone(), Vec::new(), true, None);
            }
            let next_r = path[0];
            let rest = path[1..].to_vec();
            if let Some(route) = world.graph.route_between(region_id, next_r) {
                (
                    EntityLocation::OnRoute {
                        route_id: route.id,
                        from: region_id,
                        to: next_r,
                        progress: 1,
                        total: route.base_travel_ticks.max(1),
                    },
                    rest,
                    false,
                    None,
                )
            } else {
                let arrived = rest.is_empty();
                (EntityLocation::InRegion { region_id: next_r }, rest, arrived, None)
            }
        }
    }
}
