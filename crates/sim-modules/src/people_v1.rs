use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::BTreeMap;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PeopleV1 {
    #[serde(default)]
    pub last_outbreak_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub last_festival_tick: BTreeMap<RegionId, u64>,
    #[serde(default)]
    pub active_outbreak: BTreeMap<RegionId, bool>,
    #[serde(default)]
    pub quarantined_until: BTreeMap<RegionId, u64>,
}

const YOUNG_FIRST_NAMES: &[&str] = &[
    "Maren", "Bram", "Tala", "Orrin", "Ilsa", "Pell", "Yara", "Daro", "Sable", "Kestrel",
    "Vane", "Nox", "Riven", "Harrow", "Cora", "Linden", "Sora", "Fenn", "Orla", "Bex",
    "Jora", "Thane", "Vela", "Garr", "Nira", "Dax", "Milo", "Asha", "Torin", "Edda",
];

const APPRENTICE_ROLES: &[HumanRole] = &[
    HumanRole::Farmer,
    HumanRole::Farmer,
    HumanRole::WaterBearer,
    HumanRole::Builder,
    HumanRole::Stonecutter,
    HumanRole::Baker,
    HumanRole::SporeForager,
    HumanRole::Scribe,
    HumanRole::Healer,
];

fn charge_civic_coin(world: &mut WorldState, actor_id: ActorId, cost: f64) -> Result<(), String> {
    if let Some(curr) = world.currencies.get_mut(&actor_id) {
        if curr.treasury_coin < cost {
            return Err(format!(
                "insufficient treasury coin ({:.1} < {cost:.1})",
                curr.treasury_coin
            ));
        }
        curr.treasury_coin = (curr.treasury_coin - cost).max(0.0);
    }
    Ok(())
}

fn step_toward(x: &mut u8, y: &mut u8, tx: u8, ty: u8, steps: u8) {
    for _ in 0..steps {
        if *x < tx {
            *x += 1;
        } else if *x > tx {
            *x -= 1;
        } else if *y < ty {
            *y += 1;
        } else if *y > ty {
            *y -= 1;
        } else {
            break;
        }
    }
}

impl SimModule for PeopleV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "people.v1".to_string(),
            slot: Some("people".to_string()),
            phase: TickPhase::EconomyAndProduction,
            depends_on: vec!["city.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "people.count".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.sick".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.avg_mood".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "score".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "people.building".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "citizens".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "plant_reeds".into(),
                    summary: "Seed SaltReed clusters along canal banks in region to naturally desalinate soil (region)".into(),
                },
                OrderVerbSpec {
                    verb: "commission_healers".into(),
                    summary: "Train 3 local healers & sanitize canal water in region (region)".into(),
                },
                OrderVerbSpec {
                    verb: "quarantine".into(),
                    summary: "Order 20-tick home quarantine for sick citizens in region to halt airborne spread (region)".into(),
                },
                OrderVerbSpec {
                    verb: "sponsor_festival".into(),
                    summary: "Sponsor a civic harvest festival (45 coin) to lift citizen mood & calm unrest (region)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        if !matches!(
            order.verb.as_str(),
            "plant_reeds" | "commission_healers" | "quarantine" | "sponsor_festival"
        ) {
            return None;
        }

        let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
            return Some(OrderOutcome::Rejected {
                reason: "missing region id".into(),
            });
        };
        if ctx
            .world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
            != Some(order.actor_id)
        {
            return Some(OrderOutcome::Rejected {
                reason: "actor does not control target region".into(),
            });
        }
        let rname = ctx
            .world
            .graph
            .regions
            .get(&rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rid.to_string());

        match order.verb.as_str() {
            "plant_reeds" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, 15.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut planted = 0usize;
                if let Some(bio) = ctx.world.biospheres.get_mut(&rid) {
                    let w = bio.width;
                    let h = bio.height;
                    for &prefer_non_crop in &[true, false] {
                        if planted >= 16 {
                            break;
                        }
                        for &y in &[19u8, 22u8] {
                            if y >= h || planted >= 16 {
                                break;
                            }
                            for x in 0..w {
                                if planted >= 16 {
                                    break;
                                }
                                let cell = bio.get_mut(x, y);
                                if cell.organism == OrganismKind::SaltReed {
                                    continue;
                                }
                                if prefer_non_crop && cell.organism == OrganismKind::GrainCrop {
                                    continue;
                                }
                                cell.organism = OrganismKind::SaltReed;
                                cell.biomass = 110;
                                cell.salt = cell.salt.saturating_sub(15);
                                planted += 1;
                            }
                        }
                    }
                }
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "summary": format!(
                            "Water-bearers planted Salt-Reeds along {rname}'s canals to leach alkali crust."
                        ),
                        "planted": planted,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("planted {planted} Salt-Reed clusters along {rname}'s canals"),
                })
            }
            "commission_healers" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, 35.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut candidates: Vec<(usize, u8, u32)> = ctx
                    .world
                    .people
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.alive && p.region_id == rid && p.role != HumanRole::Healer)
                    .map(|(idx, p)| (idx, p.diligence, p.id))
                    .collect();
                candidates.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2)));
                let mut promoted = 0usize;
                for (idx, _, _) in candidates.into_iter().take(3) {
                    let p = &mut ctx.world.people[idx];
                    p.role = HumanRole::Healer;
                    p.skill = p.skill.saturating_add(15).min(100);
                    p.work_x = 18;
                    p.work_y = 12;
                    p.log_event(ctx.tick, "Commissioned as town healer");
                    promoted += 1;
                }

                let mut is_canal_district = [false; 256];
                if let Some(dgrid) = ctx.world.districts.get(&rid) {
                    for cell in &dgrid.cells {
                        if cell.x < 16 && cell.y < 16 && cell.kind == DistrictTileKind::Canal {
                            is_canal_district[(cell.y as usize) * 16 + (cell.x as usize)] = true;
                        }
                    }
                }
                let mut sanitized_cells = 0usize;
                if let Some(bio) = ctx.world.biospheres.get_mut(&rid) {
                    let w = bio.width as usize;
                    let h = bio.height as usize;
                    for y in 0..h {
                        let canal_band = y == 20 || y == 21;
                        let dy_row = (y / 2).min(15) * 16;
                        for x in 0..w {
                            let di = dy_row + (x / 2).min(15);
                            if canal_band || is_canal_district[di] {
                                let cell = &mut bio.cells[y * w + x];
                                if cell.pathogen_load > 0 {
                                    cell.pathogen_load /= 2;
                                    if cell.pathogen_load == 0 {
                                        cell.pathogen_id = 0;
                                    }
                                    sanitized_cells += 1;
                                }
                            }
                        }
                    }
                }

                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::HealerTreatedOutbreak,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "commissioned_healers": promoted,
                        "sanitized_cells": sanitized_cells,
                        "summary": format!(
                            "Commissioned {promoted} local healers and sanitized canal water in {rname}."
                        ),
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!(
                        "commissioned {promoted} healers and sanitized {sanitized_cells} canal cells in {rname}"
                    ),
                })
            }
            "quarantine" => {
                let actor_name = ctx
                    .world
                    .graph
                    .actors
                    .get(&order.actor_id)
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| order.actor_id.to_string());
                let until_tick = ctx.tick + 20;
                self.quarantined_until.insert(rid, until_tick);
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "summary": format!(
                            "{actor_name} enacted a 20-tick public health quarantine in {rname}."
                        ),
                        "until_tick": until_tick,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("enacted public health quarantine in {rname} until t{until_tick}"),
                })
            }
            "sponsor_festival" => {
                if let Err(reason) = charge_civic_coin(ctx.world, order.actor_id, 45.0) {
                    return Some(OrderOutcome::Rejected { reason });
                }
                let mut boosted = 0usize;
                let mut mood_sum: i64 = 0;
                for p in &mut ctx.world.people {
                    if p.alive && p.region_id == rid {
                        p.mood = p.mood.saturating_add(18).min(100);
                        p.stress = p.stress.saturating_sub(10);
                        boosted += 1;
                        mood_sum += p.mood as i64;
                    }
                }
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == rid {
                        est.unrest = (est.unrest - 0.14).max(0.02);
                    }
                }
                self.last_festival_tick.insert(rid, ctx.tick);
                let avg_mood = if boosted > 0 {
                    mood_sum / (boosted as i64)
                } else {
                    0
                };
                ctx.bus.emit(
                    ctx.tick,
                    "people.v1",
                    EventKind::TownFestivalHeld,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "sponsored_by": order.actor_id,
                        "avg_mood": avg_mood,
                        "alive": boosted,
                        "summary": format!("Civic harvest festival sponsored in {rname}."),
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted {
                    note: format!("sponsored harvest festival in {rname} ({boosted} citizens celebrated)"),
                })
            }
            _ => None,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        let world = &mut *ctx.world;
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();

        // Precompute O(1) per-region lookups
        let mut primary_site_by_region: BTreeMap<RegionId, SiteId> = BTreeMap::new();
        let mut food_cost_by_region: BTreeMap<RegionId, i32> = BTreeMap::new();
        let mut food_price_by_region: BTreeMap<RegionId, f64> = BTreeMap::new();
        let mut under_construction_by_region: BTreeMap<RegionId, (u8, u8)> = BTreeMap::new();
        let mut unrest_acc: BTreeMap<RegionId, (f64, usize)> = BTreeMap::new();
        for est in world.graph.estates.values() {
            let e = unrest_acc.entry(est.region_id).or_insert((0.0, 0));
            e.0 += est.unrest;
            e.1 += 1;
        }
        let mut target_mood_by_region: BTreeMap<RegionId, i8> = BTreeMap::new();

        for &rid in &rids {
            if let Some(sid) = world.graph.region_primary_site(rid) {
                primary_site_by_region.insert(rid, sid);
                let fprice = world
                    .markets
                    .get(&sid)
                    .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
                    .unwrap_or(1.0);
                food_price_by_region.insert(rid, fprice);
                food_cost_by_region.insert(rid, (fprice * 4.0).round().clamp(2.0, 24.0) as i32);
            } else {
                food_price_by_region.insert(rid, 1.0);
                food_cost_by_region.insert(rid, 4);
            }
            if let Some(grid) = world.districts.get(&rid) {
                if let Some(cell) = grid.cells.iter().find(|c| !c.is_complete()) {
                    under_construction_by_region.insert(rid, (cell.x, cell.y));
                }
            }
            let fprice = food_price_by_region.get(&rid).copied().unwrap_or(1.0);
            let avg_unrest = unrest_acc
                .get(&rid)
                .map(|&(s, c)| if c > 0 { s / (c as f64) } else { 0.15 })
                .unwrap_or(0.15);
            let active_ob = self.active_outbreak.get(&rid).copied().unwrap_or(false);
            let has_storm = world
                .truth
                .entities
                .get(&rid)
                .map(|t| t.symptoms.contains("sym:glass_storm"))
                .unwrap_or(false);
            let mut base_target: i32 = 58;
            if fprice <= 1.25 {
                base_target += 6;
            } else if fprice >= 2.2 {
                base_target -= 14;
            } else if fprice >= 1.6 {
                base_target -= 7;
            }
            base_target -= (avg_unrest * 18.0).round() as i32;
            if active_ob {
                base_target -= 12;
            }
            if has_storm {
                base_target -= 8;
            }
            target_mood_by_region.insert(rid, base_target.clamp(25, 65) as i8);
        }

        // Snapshot symptomatic citizens per region: (person_idx, home_x, home_y)
        let mut sick_by_region: BTreeMap<RegionId, Vec<(usize, u8, u8)>> = BTreeMap::new();
        for (idx, p) in world.people.iter().enumerate() {
            if p.alive && p.infection_stage == InfectionStage::Symptomatic {
                sick_by_region
                    .entry(p.region_id)
                    .or_default()
                    .push((idx, p.home_x, p.home_y));
            }
        }

        let mut strain_new_cases: BTreeMap<u16, u32> = BTreeMap::new();
        let mut healer_actions: Vec<(usize, usize)> = Vec::new();
        let mut completed_buildings: Vec<(RegionId, DistrictTileKind, u8, u8, String)> = Vec::new();
        let mut hauled_units: BTreeMap<(SiteId, ResourceKind), i64> = BTreeMap::new();
        let mut social_buckets: BTreeMap<(RegionId, u8, u8), Vec<usize>> = BTreeMap::new();

        let people_len = world.people.len();
        for i in 0..people_len {
            let p = &mut world.people[i];
            if !p.alive {
                continue;
            }

            // 1. Biological Needs & Immunology
            p.hunger = p.hunger.saturating_add(4);
            p.thirst = p.thirst.saturating_add(5);
            p.energy = p.energy.saturating_sub(3);

            let eq_base = target_mood_by_region
                .get(&p.region_id)
                .copied()
                .unwrap_or(52) as i32;
            let health_adj = if p.health > 200 {
                4
            } else if p.health < 140 {
                -10
            } else {
                0
            };
            let stress_adj = -((p.stress as i32) / 6);
            let trait_spread = ((p.id % 11) as i32) - 5;
            let personal_target =
                (eq_base + health_adj + stress_adj + trait_spread).clamp(15, 78) as i8;

            if p.hunger > 180 || p.thirst > 180 {
                p.mood = p.mood.saturating_sub(3).max(-100);
                p.stress = p.stress.saturating_add(3).min(100);
            } else if p.hunger < 90 && p.thirst < 90 && p.health > 180 {
                if p.mood < personal_target.saturating_add(8).min(85)
                    && (tick + p.id as u64) % 3 == 0
                {
                    p.mood = p.mood.saturating_add(1).min(100);
                }
                p.stress = p.stress.saturating_sub(1);
            }

            // Gentle natural mood regression every 15 ticks toward living equilibrium target (~25..65 base)
            if tick > 0 && tick % 15 == 0 {
                if p.mood > personal_target.saturating_add(15) {
                    p.mood = p.mood.saturating_sub(4).max(personal_target);
                } else if p.mood > personal_target {
                    p.mood = p.mood.saturating_sub(2).max(personal_target);
                } else if p.mood < personal_target.saturating_sub(15) {
                    p.mood = p.mood.saturating_add(3).min(personal_target);
                } else if p.mood < personal_target {
                    p.mood = p.mood.saturating_add(1).min(personal_target);
                }
            }

            match p.infection_stage {
                InfectionStage::Healthy => {}
                InfectionStage::Incubating => {
                    p.infection_timer = p.infection_timer.saturating_sub(1);
                    if p.infection_timer == 0 {
                        p.infection_stage = InfectionStage::Symptomatic;
                        let shed = world
                            .pathogen_strains
                            .get(&p.infection_strain)
                            .map(|s| s.shedding_ticks)
                            .unwrap_or(10);
                        p.infection_timer = shed.max(4);
                        *strain_new_cases.entry(p.infection_strain).or_insert(0) += 1;
                    }
                }
                InfectionStage::Symptomatic => {
                    let (sev, sname) = world
                        .pathogen_strains
                        .get(&p.infection_strain)
                        .map(|s| (s.severity, s.name.as_str()))
                        .unwrap_or((24, "fever"));
                    let drain = (sev / 12).max(1);
                    p.health = p.health.saturating_sub(drain);
                    p.infection_timer = p.infection_timer.saturating_sub(1);
                    if p.infection_timer == 0 {
                        let recovered_strain = p.infection_strain;
                        let recovered_name = sname.to_string();
                        p.infection_stage = InfectionStage::Healthy;
                        p.infection_strain = 0;
                        if recovered_strain != 0 && !p.immune_strains.contains(&recovered_strain) {
                            if p.immune_strains.len() >= 4 {
                                p.immune_strains.remove(0);
                            }
                            p.immune_strains.push(recovered_strain);
                        }
                        p.mood = p.mood.saturating_add(8).min(100);
                        p.log_event(tick, format!("Recovered from {recovered_name}"));
                    }
                }
            }

            if p.health == 0 && p.hunger >= 245 {
                p.alive = false;
                p.log_event(tick, "Succumbed to starvation and illness");
                continue;
            }

            let rid = p.region_id;
            let in_quarantine = self
                .quarantined_until
                .get(&rid)
                .copied()
                .unwrap_or(0)
                > tick;

            // Desperate Migration (Rare, Organic)
            if p.hunger > 225
                && p.mood < -50
                && tick % 20 == 0
                && !(in_quarantine && p.infection_stage == InfectionStage::Symptomatic)
            {
                let nbs = world.graph.neighbor_regions(rid);
                let cur_price = food_price_by_region.get(&rid).copied().unwrap_or(1.0);
                let best_dest = nbs
                    .into_iter()
                    .filter_map(|nb| {
                        let np = food_price_by_region.get(&nb).copied().unwrap_or(1.0);
                        if np < cur_price {
                            Some((nb, np))
                        } else {
                            None
                        }
                    })
                    .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
                    .map(|(nb, _)| nb);

                if let Some(dest_rid) = best_dest {
                    p.fsm_state = HumanFsmState::Migrating;
                    p.region_id = dest_rid;
                    p.x = 14;
                    p.y = 14;
                    p.target_x = p.home_x;
                    p.target_y = p.home_y;
                    p.hunger = p.hunger.saturating_sub(30);
                    let dest_name = world
                        .graph
                        .regions
                        .get(&dest_rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| dest_rid.to_string());
                    p.log_event(tick, format!("Migrated to {dest_name} seeking bread"));
                    continue;
                }
            }

            // 2 & 3. Classical Human FSM Priority Selection, Movement (up to 2 Manhattan tiles), & Work
            let mut chosen_patient: Option<usize> = None;
            let mut chosen_build_cell: Option<(u8, u8)> = None;

            if p.infection_stage == InfectionStage::Symptomatic && (in_quarantine || p.health < 165) {
                // Priority 1: SickAtHome
                p.fsm_state = HumanFsmState::SickAtHome;
                p.target_x = p.home_x;
                p.target_y = p.home_y;
            } else if p.thirst >= 145 {
                // Priority 2: FetchingWater
                if p.fsm_state != HumanFsmState::FetchingWater || p.target_y != 20 {
                    p.target_x = p.x.clamp(4, 26);
                    p.target_y = 20;
                }
                p.fsm_state = HumanFsmState::FetchingWater;
            } else if p.hunger >= 150 {
                // Priority 3: BuyingFood
                p.fsm_state = HumanFsmState::BuyingFood;
                p.target_x = 16;
                p.target_y = 16;
            } else if p.energy <= 55 {
                // Priority 4: RestingHome
                p.fsm_state = HumanFsmState::RestingHome;
                p.target_x = p.home_x;
                p.target_y = p.home_y;
            } else if p.role == HumanRole::Healer
                && sick_by_region
                    .get(&rid)
                    .map(|list| list.iter().any(|&(sidx, _, _)| sidx != i))
                    .unwrap_or(false)
            {
                // Priority 5: HealingNeighbor
                let list = &sick_by_region[&rid];
                let start = (p.id as usize) % list.len();
                let mut picked = None;
                for offset in 0..list.len() {
                    let cand = list[(start + offset) % list.len()];
                    if cand.0 != i {
                        picked = Some(cand);
                        break;
                    }
                }
                if let Some((pat_idx, px, py)) = picked {
                    p.fsm_state = HumanFsmState::HealingNeighbor;
                    p.target_x = px;
                    p.target_y = py;
                    chosen_patient = Some(pat_idx);
                }
            } else if matches!(p.role, HumanRole::Builder | HumanRole::Stonecutter)
                && under_construction_by_region.contains_key(&rid)
            {
                // Priority 6: BuildingTile
                let (cx, cy) = under_construction_by_region[&rid];
                p.fsm_state = HumanFsmState::BuildingTile;
                p.target_x = cx.saturating_mul(2).min(31);
                p.target_y = cy.saturating_mul(2).min(31);
                chosen_build_cell = Some((cx, cy));
            } else if p.carrying.is_some() {
                // Priority 7: HaulingGoods
                p.fsm_state = HumanFsmState::HaulingGoods;
                p.target_x = 14;
                p.target_y = 13;
            } else {
                // Priority 8: Normal day work (and occasional socializing for town professions)
                let can_socialize = matches!(
                    p.role,
                    HumanRole::Baker
                        | HumanRole::Trader
                        | HumanRole::Scribe
                        | HumanRole::Guard
                        | HumanRole::Elder
                ) && p.energy > 120
                    && p.hunger < 100
                    && ((tick + p.id as u64) % 5 == 0
                        || p.fsm_state == HumanFsmState::Socializing);

                if can_socialize {
                    p.fsm_state = HumanFsmState::Socializing;
                    if p.id % 2 == 0 {
                        p.target_x = 16;
                        p.target_y = 16;
                    } else {
                        p.target_x = 18;
                        p.target_y = 12;
                    }
                } else {
                    p.fsm_state = HumanFsmState::Working;
                    p.target_x = p.work_x;
                    p.target_y = p.work_y;
                }
            }

            // Move up to 2 Manhattan tiles toward target
            step_toward(&mut p.x, &mut p.y, p.target_x, p.target_y, 2);
            let arrived = p.x == p.target_x && p.y == p.target_y;

            // Execute arrival / active state behavior
            match p.fsm_state {
                HumanFsmState::SickAtHome => {
                    if arrived {
                        p.energy = p.energy.saturating_add(12).min(240);
                        p.health = p.health.saturating_add(3);
                    }
                    if in_quarantine {
                        if p.hunger > 90 {
                            p.hunger = 35;
                        }
                        if p.thirst > 90 {
                            p.thirst = 35;
                        }
                    }
                    if p.infection_strain != 0 {
                        if let Some(bio) = world.biospheres.get_mut(&rid) {
                            let bx = p.x.min(bio.width.saturating_sub(1));
                            let by = p.y.min(bio.height.saturating_sub(1));
                            let cell = bio.get_mut(bx, by);
                            if cell.pathogen_id == 0 || cell.pathogen_id == p.infection_strain {
                                cell.pathogen_id = p.infection_strain;
                                cell.pathogen_load = cell.pathogen_load.saturating_add(12).min(95);
                            }
                        }
                    }
                }
                HumanFsmState::FetchingWater => {
                    if arrived {
                        p.thirst = 12;
                        p.health = p.health.saturating_add(2);
                        if p.infection_stage == InfectionStage::Healthy {
                            if let Some(bio) = world.biospheres.get(&rid) {
                                let bx = p.x.min(bio.width.saturating_sub(1));
                                let by = p.y.min(bio.height.saturating_sub(1));
                                let cell = bio.get(bx, by);
                                if cell.pathogen_load > 28
                                    && cell.pathogen_id != 0
                                    && !p.immune_strains.contains(&cell.pathogen_id)
                                {
                                    let inc = world
                                        .pathogen_strains
                                        .get(&cell.pathogen_id)
                                        .map(|s| s.incubation_ticks)
                                        .unwrap_or(4);
                                    p.infection_strain = cell.pathogen_id;
                                    p.infection_stage = InfectionStage::Incubating;
                                    p.infection_timer = inc.max(1);
                                    p.log_event(tick, "Fell ill after drinking at the canal");
                                }
                            }
                        }
                    }
                }
                HumanFsmState::BuyingFood => {
                    if arrived {
                        let food_cost = food_cost_by_region.get(&rid).copied().unwrap_or(4);
                        if p.coin >= food_cost {
                            p.coin -= food_cost;
                        }
                        p.hunger = 12;
                        p.mood = p.mood.saturating_add(3).min(95);
                    }
                    social_buckets
                        .entry((rid, p.x / 2, p.y / 2))
                        .or_default()
                        .push(i);
                }
                HumanFsmState::RestingHome => {
                    if arrived {
                        p.energy = p.energy.saturating_add(38).min(240);
                        p.health = p.health.saturating_add(4);
                    }
                }
                HumanFsmState::HealingNeighbor => {
                    if arrived {
                        if let Some(pat_idx) = chosen_patient {
                            healer_actions.push((i, pat_idx));
                        }
                    }
                }
                HumanFsmState::BuildingTile => {
                    if arrived {
                        if let Some((cx, cy)) = chosen_build_cell {
                            if let Some(grid) = world.districts.get_mut(&rid) {
                                let mut finished_kind: Option<DistrictTileKind> = None;
                                if let Some(cell) =
                                    grid.cells.iter_mut().find(|c| c.x == cx && c.y == cy)
                                {
                                    if !cell.is_complete() {
                                        cell.progress =
                                            cell.progress.saturating_add(1).min(cell.total_work);
                                        p.coin += 4;
                                        p.skill = p.skill.saturating_add(1).min(100);
                                        if cell.is_complete() {
                                            finished_kind = Some(cell.kind);
                                        }
                                    }
                                }
                                if let Some(kind) = finished_kind {
                                    p.log_event(
                                        tick,
                                        format!("Built {} at ({},{})", kind.as_str(), cx, cy),
                                    );
                                    completed_buildings.push((rid, kind, cx, cy, p.name.clone()));
                                    if let Some(next_cell) =
                                        grid.cells.iter().find(|c| !c.is_complete())
                                    {
                                        under_construction_by_region
                                            .insert(rid, (next_cell.x, next_cell.y));
                                    } else {
                                        under_construction_by_region.remove(&rid);
                                    }
                                }
                            }
                        }
                    }
                }
                HumanFsmState::HaulingGoods => {
                    if arrived {
                        if let Some((kind, qty)) = p.carrying.take() {
                            let res = match kind {
                                CarryKind::Grain | CarryKind::Bread => ResourceKind::Food,
                                CarryKind::WaterJar => ResourceKind::Water,
                                CarryKind::Stone => ResourceKind::Salvage,
                                CarryKind::Spores | CarryKind::Herbs => ResourceKind::Spores,
                            };
                            if let Some(&sid) = primary_site_by_region.get(&rid) {
                                *hauled_units.entry((sid, res)).or_insert(0) += qty as i64;
                            }
                            p.coin += 5;
                        }
                    }
                }
                HumanFsmState::Socializing => {
                    if arrived {
                        p.mood = p.mood.saturating_add(2).min(95);
                        p.stress = p.stress.saturating_sub(4);
                    }
                    social_buckets
                        .entry((rid, p.x / 2, p.y / 2))
                        .or_default()
                        .push(i);
                }
                HumanFsmState::Working => {
                    if arrived {
                        match p.role {
                            HumanRole::Farmer => {
                                if let Some(bio) = world.biospheres.get_mut(&rid) {
                                    let bx = p.x.min(bio.width.saturating_sub(1));
                                    let by = p.y.min(bio.height.saturating_sub(1));
                                    let cell = bio.get_mut(bx, by);
                                    if cell.organism == OrganismKind::GrainCrop
                                        && cell.biomass >= 140
                                    {
                                        cell.biomass = 45;
                                        p.carrying = Some((CarryKind::Grain, 6));
                                    } else {
                                        if cell.organism == OrganismKind::None && cell.salt < 120 {
                                            cell.organism = OrganismKind::GrainCrop;
                                            cell.biomass = 45;
                                        } else if cell.organism == OrganismKind::GrainCrop {
                                            cell.biomass = cell.biomass.saturating_add(18);
                                        }
                                        cell.water = cell.water.saturating_add(6).min(240);
                                    }
                                }
                            }
                            HumanRole::WaterBearer => {
                                p.carrying = Some((CarryKind::WaterJar, 6));
                            }
                            HumanRole::Stonecutter => {
                                p.carrying = Some((CarryKind::Stone, 3));
                            }
                            HumanRole::Builder => {
                                p.coin += 3;
                            }
                            HumanRole::SporeForager => {
                                if let Some(bio) = world.biospheres.get_mut(&rid) {
                                    let bx = p.x.min(bio.width.saturating_sub(1));
                                    let by = p.y.min(bio.height.saturating_sub(1));
                                    let cell = bio.get_mut(bx, by);
                                    if matches!(
                                        cell.organism,
                                        OrganismKind::SporeCap | OrganismKind::AmberMycelia
                                    ) && cell.biomass >= 80
                                    {
                                        cell.biomass = cell.biomass.saturating_sub(60);
                                        p.carrying = Some((CarryKind::Spores, 3));
                                    } else {
                                        cell.organic = cell.organic.saturating_add(3);
                                        if (tick + p.id as u64) % 2 == 0 {
                                            p.carrying = Some((CarryKind::Spores, 3));
                                        }
                                    }
                                }
                            }
                            HumanRole::Baker
                            | HumanRole::Trader
                            | HumanRole::Scribe
                            | HumanRole::Guard
                            | HumanRole::Elder => {
                                p.coin += 4;
                                if p.mood < personal_target.saturating_add(12).min(90) {
                                    p.mood = p.mood.saturating_add(1).min(95);
                                }
                                if p.role == HumanRole::Scribe && tick % 20 == 0 {
                                    let lit = world.region_literacy.entry(rid).or_insert(0.30);
                                    *lit = (*lit + 0.0005).min(0.95);
                                }
                            }
                            HumanRole::Healer => {
                                p.coin += 3;
                                if p.mood < personal_target.saturating_add(12).min(90) {
                                    p.mood = p.mood.saturating_add(1).min(95);
                                }
                            }
                        }
                    }
                }
                HumanFsmState::Migrating => {}
            }
        }

        // Apply strain total case counts
        for (strain_id, delta) in strain_new_cases {
            if let Some(strain) = world.pathogen_strains.get_mut(&strain_id) {
                strain.total_cases = strain.total_cases.saturating_add(delta);
            }
        }

        // Apply Healer treatments & HealerSaved social bonds
        for (healer_idx, patient_idx) in healer_actions {
            if healer_idx == patient_idx
                || healer_idx >= world.people.len()
                || patient_idx >= world.people.len()
            {
                continue;
            }
            if !world.people[healer_idx].alive || !world.people[patient_idx].alive {
                continue;
            }
            let healer_id = world.people[healer_idx].id;
            let healer_name = world.people[healer_idx].name.clone();
            let patient_id = world.people[patient_idx].id;
            let patient_name = world.people[patient_idx].name.clone();

            {
                let patient = &mut world.people[patient_idx];
                patient.health = patient.health.saturating_add(32);
                patient.infection_timer = patient.infection_timer.saturating_sub(3);
                patient.mood = patient.mood.saturating_add(6).min(100);
                patient.add_or_strengthen_tie(healer_id, TieKind::HealerSaved, 45);
                patient.log_event(tick, format!("Treated by Healer {healer_name}"));
            }
            {
                let healer = &mut world.people[healer_idx];
                healer.coin += 5;
                healer.skill = healer.skill.saturating_add(1).min(100);
                healer.add_or_strengthen_tie(patient_id, TieKind::HealerSaved, 35);
                healer.log_event(tick, format!("Treated {patient_name}"));
            }
        }

        // Emit BuildingCompleted for any tile finished directly by human builders
        for (rid, kind, x, y, builder_name) in completed_buildings {
            let tier = match kind {
                DistrictTileKind::Road
                | DistrictTileKind::Tenement
                | DistrictTileKind::FarmTerrace => ChronicleTier::Minor,
                DistrictTileKind::Quarry
                | DistrictTileKind::Bazaar
                | DistrictTileKind::Granary
                | DistrictTileKind::Archive
                | DistrictTileKind::Sluice
                | DistrictTileKind::Shrine
                | DistrictTileKind::Vault => ChronicleTier::Notable,
                _ => ChronicleTier::Minor,
            };
            ctx.bus.emit(
                tick,
                "people.v1",
                EventKind::BuildingCompleted,
                rid,
                vec![],
                serde_json::json!({
                    "kind": kind.as_str(),
                    "x": x,
                    "y": y,
                    "builder": builder_name,
                }),
                tier,
            );
            if kind == DistrictTileKind::Archive {
                if let Some(arc) = world
                    .graph
                    .archives
                    .values_mut()
                    .find(|a| a.region_id == rid)
                {
                    arc.capacity_slots = arc.capacity_slots.saturating_add(4);
                }
            }
        }

        // Push aggregated physical stock deltas from individual citizen hauling
        for ((sid, res), units) in hauled_units {
            if units <= 0 {
                continue;
            }
            let scaled = match res {
                ResourceKind::Food | ResourceKind::Water => (units / 12).clamp(1, 3),
                ResourceKind::Salvage | ResourceKind::Spores => (units / 6).clamp(1, 2),
            };
            world.pending_stock_deltas.push((sid, res, scaled));
        }

        // Socializing friend ties & bounded airborne pathogen spread
        for ((bucket_rid, _, _), indices) in social_buckets {
            if indices.len() < 2 {
                continue;
            }
            let bucket_quarantined = self
                .quarantined_until
                .get(&bucket_rid)
                .copied()
                .unwrap_or(0)
                > tick;
            let limit = indices.len().min(6);
            for k in 0..(limit - 1) {
                let a = indices[k];
                let b = indices[k + 1];
                let (id_a, stage_a, strain_a) = (
                    world.people[a].id,
                    world.people[a].infection_stage,
                    world.people[a].infection_strain,
                );
                let (id_b, stage_b, strain_b) = (
                    world.people[b].id,
                    world.people[b].infection_stage,
                    world.people[b].infection_strain,
                );

                world.people[a].add_or_strengthen_tie(id_b, TieKind::Friend, 8);
                world.people[a].mood = world.people[a].mood.saturating_add(2).min(95);
                world.people[b].add_or_strengthen_tie(id_a, TieKind::Friend, 8);
                world.people[b].mood = world.people[b].mood.saturating_add(2).min(95);

                // Airborne spread a -> b or b -> a
                let pairs = [(stage_a, strain_a, b), (stage_b, strain_b, a)];
                for (src_stage, src_strain, dst_idx) in pairs {
                    if src_stage == InfectionStage::Symptomatic
                        && src_strain != 0
                        && world.people[dst_idx].infection_stage == InfectionStage::Healthy
                        && !world.people[dst_idx].immune_strains.contains(&src_strain)
                    {
                        let strain_info = world
                            .pathogen_strains
                            .get(&src_strain)
                            .map(|s| (s.airborne, s.incubation_ticks, s.name.clone()));
                        if let Some((airborne, inc, sname)) = strain_info {
                            if airborne >= 20 {
                                let mut prob = (airborne as f64 / 360.0).clamp(0.04, 0.22);
                                if bucket_quarantined {
                                    prob *= 0.15;
                                }
                                if ctx.rng.gen_bool(prob) {
                                    let dst = &mut world.people[dst_idx];
                                    dst.infection_strain = src_strain;
                                    dst.infection_stage = InfectionStage::Incubating;
                                    dst.infection_timer = inc.max(1);
                                    dst.log_event(tick, format!("Caught {sname} in the crowd"));
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Grounded Community Events & Macro Cohort Alignment (every 20 ticks)
        if tick > 0 && tick % 20 == 0 {
            let mut active_by_strain: BTreeMap<u16, u32> = BTreeMap::new();
            let mut reg_stats: BTreeMap<RegionId, (usize, usize, i64, u64)> = BTreeMap::new();

            for p in &world.people {
                if !p.alive {
                    continue;
                }
                if p.infection_strain != 0
                    && matches!(
                        p.infection_stage,
                        InfectionStage::Incubating | InfectionStage::Symptomatic
                    )
                {
                    *active_by_strain.entry(p.infection_strain).or_insert(0) += 1;
                }
                let entry = reg_stats.entry(p.region_id).or_insert((0, 0, 0, 0));
                entry.0 += 1;
                if p.infection_stage == InfectionStage::Symptomatic {
                    entry.1 += 1;
                }
                entry.2 += p.mood as i64;
                entry.3 += p.health as u64;
            }

            for (sid, strain) in world.pathogen_strains.iter_mut() {
                strain.active_cases = active_by_strain.get(sid).copied().unwrap_or(0);
            }

            let mut festival_regions: Vec<RegionId> = Vec::new();
            for &rid in &rids {
                let Some(&(alive_cnt, sick_cnt, mood_sum, health_sum)) = reg_stats.get(&rid) else {
                    continue;
                };
                if alive_cnt == 0 {
                    continue;
                }
                let sick_pct = (sick_cnt * 100) / alive_cnt;
                let avg_mood = mood_sum / (alive_cnt as i64);
                let avg_health = (health_sum as f64) / ((alive_cnt as f64) * 255.0);

                // Outbreak declaration / recovery
                let ob_ready = self
                    .last_outbreak_tick
                    .get(&rid)
                    .map(|&last| tick.saturating_sub(last) >= 50)
                    .unwrap_or(true);
                if sick_pct >= 12 && ob_ready {
                    self.last_outbreak_tick.insert(rid, tick);
                    self.active_outbreak.insert(rid, true);
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::OutbreakDeclared,
                        rid,
                        vec![],
                        serde_json::json!({
                            "sick": sick_cnt,
                            "alive": alive_cnt,
                            "sick_pct": sick_pct,
                        }),
                        ChronicleTier::Notable,
                    );
                } else if self.active_outbreak.get(&rid).copied().unwrap_or(false) && sick_pct <= 4
                {
                    self.active_outbreak.insert(rid, false);
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::HealerTreatedOutbreak,
                        rid,
                        vec![],
                        serde_json::json!({
                            "sick": sick_cnt,
                            "alive": alive_cnt,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                // Town Festival Held (grounded post-harvest celebration with >= 120-tick cooldown & mood < 80 cap)
                let fest_ready = self
                    .last_festival_tick
                    .get(&rid)
                    .map(|&last| tick.saturating_sub(last) >= 120)
                    .unwrap_or(true);
                let post_harvest_window =
                    matches!(world.season(), Season::SporeRains | Season::StaticCold)
                        || food_price_by_region.get(&rid).copied().unwrap_or(1.5) <= 1.25;
                if avg_mood >= 25
                    && avg_mood < 80
                    && sick_pct < 8
                    && tick >= 60
                    && fest_ready
                    && post_harvest_window
                    && ((tick / 20) + rid.0) % 3 == 0
                {
                    self.last_festival_tick.insert(rid, tick);
                    festival_regions.push(rid);
                    for est in world.graph.estates.values_mut() {
                        if est.region_id == rid {
                            est.unrest = (est.unrest - 0.10).max(0.02);
                        }
                    }
                    ctx.bus.emit(
                        tick,
                        "people.v1",
                        EventKind::TownFestivalHeld,
                        rid,
                        vec![],
                        serde_json::json!({
                            "avg_mood": avg_mood,
                            "alive": alive_cnt,
                        }),
                        ChronicleTier::Notable,
                    );
                }

                // Gently blend PopCohort health/militancy toward living citizens
                let target_militancy = ((40.0 - avg_mood as f64) / 140.0).clamp(0.04, 0.75);
                if let Some(&sid) = primary_site_by_region.get(&rid) {
                    if let Some(cohorts) = world.pops.get_mut(&sid) {
                        for c in cohorts.iter_mut() {
                            c.health = (c.health * 0.90 + avg_health * 0.10).clamp(0.15, 0.98);
                            c.militancy =
                                (c.militancy * 0.94 + target_militancy * 0.06).clamp(0.02, 0.95);
                        }
                    }
                }
            }

            if !festival_regions.is_empty() {
                for p in &mut world.people {
                    if p.alive && festival_regions.contains(&p.region_id) {
                        p.mood = p.mood.saturating_add(10).min(100);
                    }
                }
            }
        }

        // 5. Real Generational Lifecycle (every 45 ticks)
        if tick > 0 && tick % 45 == 0 {
            let mut id_to_idx: BTreeMap<u32, usize> = BTreeMap::new();
            let mut deceased_kin: Vec<(String, Vec<u32>)> = Vec::new();

            for (idx, p) in world.people.iter_mut().enumerate() {
                if !p.alive {
                    continue;
                }
                id_to_idx.insert(p.id, idx);
                p.age_seasons = p.age_seasons.saturating_add(1);
                if p.age_seasons >= 260 {
                    let wear: u8 = if p.age_seasons >= 320 { 10 } else { 4 };
                    p.health = p.health.saturating_sub(wear);
                }
                let pass_prob: f64 = if p.age_seasons >= 400 {
                    1.0
                } else if p.age_seasons >= 360 {
                    0.45
                } else if p.age_seasons >= 320 {
                    if p.health < 120 { 0.24 } else { 0.14 }
                } else if p.age_seasons >= 260 {
                    if p.health < 100 { 0.09 } else { 0.035 }
                } else {
                    0.0
                };
                if pass_prob > 0.0 && (pass_prob >= 1.0 || ctx.rng.gen_bool(pass_prob)) {
                    p.alive = false;
                    p.log_event(tick, "Passed away peacefully surrounded by kin");
                    let family_ids: Vec<u32> = p
                        .ties
                        .iter()
                        .filter(|t| t.kind == TieKind::Family)
                        .map(|t| t.other_id)
                        .collect();
                    if !family_ids.is_empty() {
                        deceased_kin.push((p.name.clone(), family_ids));
                    }
                }
            }

            for (deceased_name, family_ids) in deceased_kin {
                for fid in family_ids {
                    if let Some(&fidx) = id_to_idx.get(&fid) {
                        let kin = &mut world.people[fidx];
                        if kin.alive {
                            kin.log_event(tick, format!("Remembered {deceased_name} fondly"));
                        }
                    }
                }
            }

            let mut alive_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
            let mut households_by_region: BTreeMap<RegionId, BTreeMap<u32, Vec<usize>>> =
                BTreeMap::new();
            for (idx, p) in world.people.iter().enumerate() {
                if !p.alive {
                    continue;
                }
                *alive_by_region.entry(p.region_id).or_insert(0) += 1;
                households_by_region
                    .entry(p.region_id)
                    .or_default()
                    .entry(p.household_id)
                    .or_default()
                    .push(idx);
            }

            for &rid in &rids {
                let mut alive_cnt = alive_by_region.get(&rid).copied().unwrap_or(0);
                if alive_cnt >= 320 {
                    continue;
                }
                let Some(hh_map) = households_by_region.get(&rid) else {
                    continue;
                };
                let rname = world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());

                let mut happy_hhs: Vec<(usize, u32, Vec<usize>)> = Vec::new();
                for (&hh_id, members) in hh_map {
                    if members.is_empty() {
                        continue;
                    }
                    let count = members.len() as i32;
                    let avg_mood = members
                        .iter()
                        .map(|&idx| world.people[idx].mood as i32)
                        .sum::<i32>()
                        / count;
                    let avg_hunger = members
                        .iter()
                        .map(|&idx| world.people[idx].hunger as i32)
                        .sum::<i32>()
                        / count;
                    if avg_mood >= 10 && avg_hunger < 130 {
                        happy_hhs.push((members.len(), hh_id, members.clone()));
                    }
                }
                happy_hhs.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

                for (_, hh_id, members) in happy_hhs.into_iter().take(4) {
                    if alive_cnt >= 320 {
                        break;
                    }
                    let parent = &world.people[members[0]];
                    let surname = parent
                        .name
                        .split_whitespace()
                        .last()
                        .unwrap_or("Siltborn")
                        .to_string();
                    let home_x = parent.home_x;
                    let home_y = parent.home_y;
                    let creed = parent.creed.clone();
                    let member_ids: Vec<u32> = members.iter().map(|&idx| world.people[idx].id).collect();
                    let existing_firsts: Vec<String> = members
                        .iter()
                        .filter_map(|&idx| world.people[idx].name.split_whitespace().next())
                        .map(|s| s.to_string())
                        .collect();

                    if world.next_person_id == 0 {
                        world.next_person_id = (world.people.len() as u32) + 1;
                    }
                    let new_id = world.next_person_id;
                    world.next_person_id = world.next_person_id.saturating_add(1);

                    let mut fidx = (new_id as usize + ctx.rng.gen_range(0..YOUNG_FIRST_NAMES.len()))
                        % YOUNG_FIRST_NAMES.len();
                    for _ in 0..YOUNG_FIRST_NAMES.len() {
                        if !existing_firsts.iter().any(|s| s == YOUNG_FIRST_NAMES[fidx]) {
                            break;
                        }
                        fidx = (fidx + 1) % YOUNG_FIRST_NAMES.len();
                    }
                    let fname = YOUNG_FIRST_NAMES[fidx];

                    let role = APPRENTICE_ROLES[ctx.rng.gen_range(0..APPRENTICE_ROLES.len())];
                    let (work_x, work_y) = match role {
                        HumanRole::Farmer => (
                            ctx.rng.gen_range(8u8..=21u8),
                            if ctx.rng.gen_bool(0.5) { 18 } else { 22 },
                        ),
                        HumanRole::WaterBearer => (ctx.rng.gen_range(6u8..=24u8), 20),
                        HumanRole::Stonecutter => (22, 10),
                        HumanRole::Builder => (ctx.rng.gen_range(10u8..=22u8), 14),
                        HumanRole::Baker | HumanRole::Trader => (16, 16),
                        HumanRole::SporeForager => (
                            ctx.rng.gen_range(4u8..=26u8),
                            ctx.rng.gen_range(24u8..=28u8),
                        ),
                        HumanRole::Scribe => (12, 10),
                        HumanRole::Healer | HumanRole::Elder => (18, 12),
                        HumanRole::Guard => (14, 14),
                    };

                    let mut apprentice = Person {
                        id: new_id,
                        name: format!("{fname} {surname}"),
                        age_seasons: ctx.rng.gen_range(56u16..=72u16),
                        household_id: hh_id,
                        region_id: rid,
                        x: home_x,
                        y: home_y,
                        home_x,
                        home_y,
                        work_x,
                        work_y,
                        target_x: work_x,
                        target_y: work_y,
                        role,
                        creed,
                        fsm_state: HumanFsmState::RestingHome,
                        hunger: 25,
                        thirst: 25,
                        energy: 210,
                        health: 235,
                        mood: 30,
                        stress: 10,
                        honesty: ctx.rng.gen_range(60..=95),
                        diligence: ctx.rng.gen_range(50..=92),
                        sociability: ctx.rng.gen_range(40..=90),
                        skill: ctx.rng.gen_range(15..=40),
                        coin: 18,
                        coin_savings: 12.0,
                        carrying: None,
                        infection_strain: 0,
                        infection_stage: InfectionStage::Healthy,
                        infection_timer: 0,
                        immune_strains: Vec::new(),
                        ties: Vec::new(),
                        journal: Vec::new(),
                        alive: true,
                        aptitudes: Aptitudes::default(),
                        skills: Vec::new(),
                        workplace_id: None,
                        world_x: 0.0,
                        world_y: 0.0,
                        home_wx: 0,
                        home_wy: 0,
                        emergent_title: String::new(),
                        activity_label: String::new(),
                    };
                    apprentice.log_event(tick, format!("Came of age in {rname}"));
                    for &mid in &member_ids {
                        apprentice.add_or_strengthen_tie(mid, TieKind::Family, 85);
                    }
                    for &m_idx in &members {
                        world.people[m_idx].add_or_strengthen_tie(new_id, TieKind::Family, 85);
                    }
                    world.people.push(apprentice);
                    alive_cnt += 1;
                }
            }
        }

        // 6. Waning Immunity across Decades (every 450 ticks)
        if tick > 0 && tick % 450 == 0 {
            for p in &mut world.people {
                if p.alive && !p.immune_strains.is_empty() && ctx.rng.gen_bool(0.35) {
                    p.immune_strains.remove(0);
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let mut stats: BTreeMap<RegionId, (i64, i64, i64, i64)> = BTreeMap::new();
        for p in &world.people {
            if !p.alive {
                continue;
            }
            let e = stats.entry(p.region_id).or_insert((0, 0, 0, 0));
            e.0 += 1;
            if p.infection_stage == InfectionStage::Symptomatic {
                e.1 += 1;
            }
            e.2 += p.mood as i64;
            if p.fsm_state == HumanFsmState::BuildingTile {
                e.3 += 1;
            }
        }

        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        for rid in rids {
            let (count, sick, mood_sum, building) = stats.get(&rid).copied().unwrap_or((0, 0, 0, 0));
            let avg_mood = if count > 0 { mood_sum / count } else { 0 };
            world
                .truth
                .set_measured(rid, "people.count", FieldValue::Int(count));
            world
                .truth
                .set_measured(rid, "people.sick", FieldValue::Int(sick));
            world
                .truth
                .set_measured(rid, "people.avg_mood", FieldValue::Int(avg_mood));
            world
                .truth
                .set_measured(rid, "people.building", FieldValue::Int(building));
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
