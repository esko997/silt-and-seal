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
            order_verbs: vec![],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn tick(&mut self, ctx: &mut TickCtx) {
        let tick = ctx.tick;
        let world = &mut *ctx.world;
        let rids: Vec<RegionId> = world.graph.regions.keys().copied().collect();

        // Precompute O(1) per-region lookups
        let mut primary_site_by_region: BTreeMap<RegionId, SiteId> = BTreeMap::new();
        let mut food_cost_by_region: BTreeMap<RegionId, i32> = BTreeMap::new();
        let mut food_price_by_region: BTreeMap<RegionId, f64> = BTreeMap::new();
        let mut under_construction_by_region: BTreeMap<RegionId, (u8, u8)> = BTreeMap::new();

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
            if tick % 30 == 0 {
                p.age_seasons = p.age_seasons.saturating_add(1);
            }

            if p.hunger > 180 || p.thirst > 180 {
                p.mood = p.mood.saturating_sub(3).max(-100);
                p.stress = p.stress.saturating_add(3).min(100);
            } else if p.hunger < 90 && p.thirst < 90 && p.health > 180 {
                p.mood = p.mood.saturating_add(1).min(100);
                p.stress = p.stress.saturating_sub(1);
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

            // Desperate Migration (Rare, Organic)
            if p.hunger > 225 && p.mood < -50 && tick % 20 == 0 {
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

            if p.infection_stage == InfectionStage::Symptomatic && p.health < 165 {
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
                        p.mood = p.mood.saturating_add(6).min(100);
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
                        p.mood = p.mood.saturating_add(3).min(100);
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
                                p.mood = p.mood.saturating_add(2).min(100);
                                if p.role == HumanRole::Scribe && tick % 20 == 0 {
                                    let lit = world.region_literacy.entry(rid).or_insert(0.30);
                                    *lit = (*lit + 0.0005).min(0.95);
                                }
                            }
                            HumanRole::Healer => {
                                p.coin += 3;
                                p.mood = p.mood.saturating_add(2).min(100);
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
        for (_bucket, indices) in social_buckets {
            if indices.len() < 2 {
                continue;
            }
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
                world.people[a].mood = world.people[a].mood.saturating_add(5).min(100);
                world.people[b].add_or_strengthen_tie(id_a, TieKind::Friend, 8);
                world.people[b].mood = world.people[b].mood.saturating_add(5).min(100);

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
                                let prob = (airborne as f64 / 360.0).clamp(0.04, 0.22);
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

                // Town Festival Held (grounded community joy calms unrest!)
                let fest_ready = self
                    .last_festival_tick
                    .get(&rid)
                    .map(|&last| tick.saturating_sub(last) >= 60)
                    .unwrap_or(true);
                if avg_mood >= 20 && sick_pct < 8 && tick >= 20 && fest_ready {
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
