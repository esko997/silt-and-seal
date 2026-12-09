use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

const MUTATION_PREFIXES: &[&str] = &["Amber", "Glass", "Brine", "Ash", "Chalk", "Wadi"];
const MUTATION_SUFFIXES: &[&str] = &["-Cough", "-Ague", "-Fever", "-Rot"];

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct BiosphereCaV1 {}

impl SimModule for BiosphereCaV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "biosphere_ca.v1".to_string(),
            slot: Some("biosphere".to_string()),
            phase: TickPhase::Environment,
            depends_on: vec!["ecology.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "bio.crops_ripe".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "cells".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "bio.reed_cells".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "cells".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "bio.mycelia_cells".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "cells".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "bio.pathogen_cells".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "cells".into(),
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
        let season = ctx.world.season();
        let season_water_delta: i16 = match season {
            Season::Dry => -2,
            Season::AlkaliWind => -1,
            Season::SporeRains => 3,
            Season::StaticCold => 0,
        };

        let rids: Vec<RegionId> = ctx.world.biospheres.keys().copied().collect();
        let mut next_buf: Vec<BioCell> = Vec::with_capacity(32 * 32);

        for &rid in &rids {
            let water_table = ctx
                .world
                .truth
                .get_hidden(rid, "eco.water_table")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.55)
                .clamp(0.10, 0.95);
            let canal_target = (170.0 + water_table * 80.0).clamp(150.0, 250.0) as u8;

            // Precompute O(1) 16x16 masks from DistrictGrid (avoids linear scans inside 32x32 loop)
            let mut is_canal_district = [false; 256];
            let mut is_farm_district = [false; 256];
            if let Some(dgrid) = ctx.world.districts.get(&rid) {
                for cell in &dgrid.cells {
                    if cell.x < 16 && cell.y < 16 {
                        let di = (cell.y as usize) * 16 + (cell.x as usize);
                        match cell.kind {
                            DistrictTileKind::Canal => is_canal_district[di] = true,
                            DistrictTileKind::FarmTerrace if cell.is_complete() => {
                                is_farm_district[di] = true;
                            }
                            _ => {}
                        }
                    }
                }
            }

            let strains = &ctx.world.pathogen_strains;
            let Some(bio) = ctx.world.biospheres.get_mut(&rid) else {
                continue;
            };
            let w = bio.width as usize;
            let h = bio.height as usize;
            if w == 0 || h == 0 || bio.cells.len() != w * h {
                continue;
            }

            next_buf.clear();
            next_buf.resize(w * h, BioCell::default());
            let cells = &bio.cells;

            for y in 0..h {
                let row_off = y * w;
                let dy_row = (y / 2).min(15) * 16;
                let canal_band = y == 20 || y == 21;

                for x in 0..w {
                    let idx = row_off + x;
                    let cur = cells[idx];
                    let di = dy_row + (x / 2).min(15);
                    let cell_is_canal = canal_band || is_canal_district[di];
                    let cell_is_farm = is_farm_district[di];

                    // Collect up to 4 orthogonal neighbor indices
                    let mut nbs = [0usize; 4];
                    let mut nb_cnt = 0usize;
                    if y > 0 {
                        nbs[nb_cnt] = idx - w;
                        nb_cnt += 1;
                    }
                    if y + 1 < h {
                        nbs[nb_cnt] = idx + w;
                        nb_cnt += 1;
                    }
                    if x > 0 {
                        nbs[nb_cnt] = idx - 1;
                        nb_cnt += 1;
                    }
                    if x + 1 < w {
                        nbs[nb_cnt] = idx + 1;
                        nb_cnt += 1;
                    }

                    // 1. Water & Salt Diffusion
                    let mut nb_water_sum: u16 = 0;
                    let mut nb_has_reed = false;
                    let mut seed_reed = false;
                    let mut seed_lichen = false;
                    let mut seed_mycelia = false;
                    let mut incoming_pid: u16 = 0;
                    let mut incoming_pload: u8 = 0;

                    for &ni in &nbs[..nb_cnt] {
                        let nb = cells[ni];
                        nb_water_sum += nb.water as u16;
                        match nb.organism {
                            OrganismKind::SaltReed => {
                                if nb.biomass >= 30 {
                                    nb_has_reed = true;
                                }
                                if nb.biomass >= 180 {
                                    seed_reed = true;
                                }
                            }
                            OrganismKind::AlkaliLichen if nb.biomass >= 175 => {
                                seed_lichen = true;
                            }
                            OrganismKind::AmberMycelia | OrganismKind::SporeCap
                                if nb.biomass >= 165 =>
                            {
                                seed_mycelia = true;
                            }
                            _ => {}
                        }
                        if cell_is_canal && nb.pathogen_id != 0 && nb.pathogen_load >= 4 && nb.water >= 135 {
                            let wb = strains
                                .get(&nb.pathogen_id)
                                .map(|s| s.waterborne)
                                .unwrap_or(0);
                            if wb >= 40 {
                                let diff = nb.pathogen_load / 4;
                                if diff > incoming_pload {
                                    incoming_pload = diff;
                                    incoming_pid = nb.pathogen_id;
                                }
                            }
                        }
                    }

                    let new_w: u8 = if cell_is_canal {
                        if cur.water < canal_target {
                            cur.water.saturating_add(((canal_target - cur.water) / 2).max(1))
                        } else if cur.water > canal_target {
                            cur.water.saturating_sub(((cur.water - canal_target) / 4).max(1))
                        } else {
                            cur.water
                        }
                    } else {
                        let avg_nb = if nb_cnt > 0 {
                            (nb_water_sum / nb_cnt as u16) as i16
                        } else {
                            cur.water as i16
                        };
                        let diffused = (3 * (cur.water as i16) + avg_nb) / 4;
                        (diffused + season_water_delta).clamp(5, 250) as u8
                    };

                    let mut new_salt = cur.salt;
                    if new_w < 60 {
                        new_salt = new_salt.saturating_add(1).min(220);
                    } else if new_w > 135 {
                        new_salt = new_salt.saturating_sub(1);
                    }
                    if nb_has_reed {
                        new_salt = new_salt.saturating_sub(1);
                    }

                    // 2. Organism Conway Rules
                    let mut new_org = cur.organism;
                    let mut new_bio = cur.biomass;
                    let mut new_organic = cur.organic;

                    match cur.organism {
                        OrganismKind::SaltReed => {
                            if new_w >= 100 {
                                new_bio = new_bio.saturating_add(4);
                                new_salt = new_salt.saturating_sub(3);
                            } else if new_w < 55 {
                                new_bio = new_bio.saturating_sub(12);
                                if new_bio == 0 {
                                    new_org = OrganismKind::None;
                                }
                            }
                        }
                        OrganismKind::AlkaliLichen => {
                            if new_salt >= 85 && new_w < 95 {
                                new_bio = new_bio.saturating_add(3);
                                new_salt = new_salt.saturating_sub(1);
                                new_organic = new_organic.saturating_add(1);
                            } else if new_w >= 145 {
                                new_bio = new_bio.saturating_sub(6);
                                if new_bio == 0 {
                                    new_org = OrganismKind::None;
                                }
                            }
                        }
                        OrganismKind::AmberMycelia => {
                            if new_w >= 80 && new_organic >= 65 {
                                new_bio = new_bio.saturating_add(4);
                                if new_bio >= 205 {
                                    new_org = OrganismKind::SporeCap;
                                }
                            } else if new_w < 45 {
                                new_bio = new_bio.saturating_sub(8);
                                if new_bio == 0 {
                                    new_org = OrganismKind::None;
                                }
                            }
                        }
                        OrganismKind::SporeCap => {
                            if new_w < 45 {
                                new_bio = new_bio.saturating_sub(8);
                                if new_bio == 0 {
                                    new_org = OrganismKind::None;
                                }
                            } else {
                                new_bio = new_bio.saturating_add(1);
                            }
                        }
                        OrganismKind::GrainCrop => {
                            if new_w < 40 || new_salt > 150 {
                                new_bio = new_bio.saturating_sub(10);
                                if new_bio == 0 {
                                    new_org = OrganismKind::None;
                                }
                            } else if new_w >= 70 && new_salt < 110 {
                                let grow = if new_salt > 85 { 2 } else { 5 };
                                new_bio = new_bio.saturating_add(grow);
                            }
                        }
                        OrganismKind::None => {
                            if !cell_is_canal {
                                if cell_is_farm && new_w >= 75 && new_salt < 105 {
                                    new_org = OrganismKind::GrainCrop;
                                    new_bio = 45;
                                } else if seed_reed && new_w >= 115 {
                                    new_org = OrganismKind::SaltReed;
                                    new_bio = 60;
                                } else if seed_lichen && new_salt >= 85 && new_w < 95 {
                                    new_org = OrganismKind::AlkaliLichen;
                                    new_bio = 50;
                                } else if seed_mycelia && new_w >= 80 && new_organic >= 65 {
                                    new_org = OrganismKind::AmberMycelia;
                                    new_bio = 50;
                                } else if season == Season::SporeRains
                                    && new_w >= 100
                                    && new_salt <= 85
                                {
                                    // Low-rate deterministic germination during SporeRains so AmberMycelia never goes permanently extinct
                                    let h = ctx
                                        .tick
                                        .wrapping_mul(2654435761)
                                        .wrapping_add(rid.0.wrapping_mul(40503))
                                        .wrapping_add((x as u64).wrapping_mul(73856093))
                                        .wrapping_add((y as u64).wrapping_mul(19349663));
                                    if h % 4096 == 0 {
                                        new_org = OrganismKind::AmberMycelia;
                                        new_bio = 55;
                                        new_organic = new_organic.max(70);
                                    }
                                }
                            }
                        }
                    }

                    // 3. Living Pathogen CA (bloom in wet cells, diffuse along canals, decay in dry tiles)
                    let mut new_pid = cur.pathogen_id;
                    let mut new_pload = cur.pathogen_load;
                    if new_pload > 0 && new_pid != 0 {
                        let (wb, salt_hardy) = strains
                            .get(&new_pid)
                            .map(|s| (s.waterborne, s.salt_hardy))
                            .unwrap_or((0, false));
                        if new_w >= 135 && wb >= 40 {
                            new_pload = new_pload.saturating_add(2).min(95);
                        } else if new_w < 90 {
                            let decay = if salt_hardy && new_salt >= 80 { 2 } else { 4 };
                            new_pload = new_pload.saturating_sub(decay);
                        } else if ctx.tick % 2 == 0 {
                            new_pload = new_pload.saturating_sub(1);
                        }
                        if new_pload == 0 {
                            new_pid = 0;
                        }
                    }

                    if cell_is_canal && new_w >= 135 && incoming_pload > 0 {
                        if new_pid == 0 {
                            new_pid = incoming_pid;
                            new_pload = incoming_pload.min(95);
                        } else if new_pid == incoming_pid {
                            new_pload = new_pload.max(incoming_pload).min(95);
                        }
                    }

                    next_buf[idx] = BioCell {
                        water: new_w,
                        salt: new_salt,
                        organic: new_organic,
                        organism: new_org,
                        biomass: new_bio,
                        pathogen_id: new_pid,
                        pathogen_load: new_pload,
                    };
                }
            }

            std::mem::swap(&mut bio.cells, &mut next_buf);
        }

        // 4. Rare Strain Mutation & Endemic Re-Bloom (every 60 ticks; prune extinct strains instead of freezing evolution)
        if ctx.tick > 0 && ctx.tick % 60 == 0 {
            // Prune extinct strains (0 living infected citizens & 0 active pathogen cells, after 120-tick grace period)
            if !ctx.world.pathogen_strains.is_empty() {
                let mut living_strains: BTreeSet<u16> = BTreeSet::new();
                for p in &ctx.world.people {
                    if p.alive
                        && p.infection_strain != 0
                        && p.infection_stage != InfectionStage::Healthy
                    {
                        living_strains.insert(p.infection_strain);
                    }
                }
                for bio in ctx.world.biospheres.values() {
                    for c in &bio.cells {
                        if c.pathogen_id != 0 && c.pathogen_load > 0 {
                            living_strains.insert(c.pathogen_id);
                        }
                    }
                }
                let tick_now = ctx.tick;
                ctx.world.pathogen_strains.retain(|sid, strain| {
                    living_strains.contains(sid)
                        || tick_now.saturating_sub(strain.born_tick) < 120
                });
            }

            const MAX_CONCURRENT_STRAINS: usize = 24;
            let active_parent = if ctx.world.pathogen_strains.len() < MAX_CONCURRENT_STRAINS {
                ctx.world
                    .pathogen_strains
                    .values()
                    .find(|s| s.active_cases >= 8)
                    .cloned()
            } else {
                None
            };

            let total_active_cases: u32 = ctx
                .world
                .pathogen_strains
                .values()
                .map(|s| s.active_cases)
                .sum();

            // Determine either an active-outbreak mutation OR a rare SporeRains endemic re-bloom when valley-wide infections are 0
            let emergence: Option<(Option<PathogenStrain>, RegionId)> = if let Some(p) = active_parent
            {
                let origin = p.origin_region;
                Some((Some(p), origin))
            } else if total_active_cases == 0
                && season == Season::SporeRains
                && ctx.tick >= 180
                && ctx.tick % 120 == 60
                && ctx.rng.gen_bool(0.35)
            {
                let mut alive_by_region: BTreeMap<RegionId, usize> = BTreeMap::new();
                for p in &ctx.world.people {
                    if p.alive {
                        *alive_by_region.entry(p.region_id).or_insert(0) += 1;
                    }
                }
                let dense_humid: Vec<RegionId> = rids
                    .iter()
                    .copied()
                    .filter(|rid| {
                        alive_by_region.get(rid).copied().unwrap_or(0) >= 80
                            && ctx
                                .world
                                .biospheres
                                .get(rid)
                                .map(|b| b.cells.iter().any(|c| c.water >= 135))
                                .unwrap_or(false)
                    })
                    .collect();
                if !dense_humid.is_empty() {
                    let target_rid = dense_humid[ctx.rng.gen_range(0..dense_humid.len())];
                    let latest_parent = ctx.world.pathogen_strains.values().next_back().cloned();
                    Some((latest_parent, target_rid))
                } else {
                    None
                }
            } else {
                None
            };

            if let Some((parent_opt, origin_region)) = emergence {
                if ctx.world.pathogen_strains.len() < MAX_CONCURRENT_STRAINS {
                    let existing_names: Vec<String> = ctx
                        .world
                        .pathogen_strains
                        .values()
                        .map(|s| s.name.clone())
                        .collect();
                    let parent_id_seed = parent_opt.as_ref().map(|p| p.id as usize).unwrap_or(1);
                    let mut h = (ctx.tick as usize)
                        .wrapping_add(parent_id_seed * 7)
                        .wrapping_add(ctx.world.pathogen_strains.len() * 13);
                    let mut name = String::new();
                    for _ in 0..(MUTATION_PREFIXES.len() * MUTATION_SUFFIXES.len()) {
                        let pre = MUTATION_PREFIXES[h % MUTATION_PREFIXES.len()];
                        let suf = MUTATION_SUFFIXES
                            [(h / MUTATION_PREFIXES.len()) % MUTATION_SUFFIXES.len()];
                        let cand = format!("{pre}{suf}");
                        if !existing_names.contains(&cand) {
                            name = cand;
                            break;
                        }
                        h = h.wrapping_add(1);
                    }
                    if name.is_empty() {
                        name = format!(
                            "{}{}-{}",
                            MUTATION_PREFIXES[h % MUTATION_PREFIXES.len()],
                            MUTATION_SUFFIXES[h % MUTATION_SUFFIXES.len()],
                            ctx.world.next_strain_id
                        );
                    }

                    let new_id = if ctx.world.next_strain_id == 0 {
                        ctx.world.next_strain_id = 2;
                        1
                    } else {
                        let id = ctx.world.next_strain_id;
                        ctx.world.next_strain_id = ctx.world.next_strain_id.saturating_add(1);
                        id
                    };

                    let (base_wb, base_ab, base_sev, base_inc, base_shed, base_salt, parent_id) =
                        match &parent_opt {
                            Some(p) => (
                                p.waterborne,
                                p.airborne,
                                p.severity,
                                p.incubation_ticks,
                                p.shedding_ticks,
                                p.salt_hardy,
                                Some(p.id),
                            ),
                            None => (50, 24, 24, 4, 10, false, None),
                        };
                    let waterborne =
                        (base_wb as i16 + ctx.rng.gen_range(-10i16..=12i16)).clamp(42, 85) as u8;
                    let airborne =
                        (base_ab as i16 + ctx.rng.gen_range(-8i16..=12i16)).clamp(20, 70) as u8;
                    let severity =
                        (base_sev as i16 + ctx.rng.gen_range(-6i16..=8i16)).clamp(15, 55) as u8;
                    let salt_hardy = base_salt || ctx.rng.gen_bool(0.35);

                    let daughter = PathogenStrain {
                        id: new_id,
                        name: name.clone(),
                        parent_strain: parent_id,
                        born_tick: ctx.tick,
                        origin_region,
                        waterborne,
                        airborne,
                        severity,
                        incubation_ticks: base_inc.clamp(3, 6),
                        shedding_ticks: base_shed.clamp(8, 14),
                        salt_hardy,
                        total_cases: 0,
                        active_cases: 0,
                    };
                    ctx.world.pathogen_strains.insert(new_id, daughter);

                    // Seed daughter strain onto wet cells in its origin region
                    if let Some(bio) = ctx.world.biospheres.get_mut(&origin_region) {
                        let mut seeded = 0usize;
                        let w = bio.width;
                        let h = bio.height;
                        for &(sx, sy) in &[(10u8, 20u8), (11u8, 20u8), (12u8, 20u8)] {
                            if sx < w && sy < h {
                                let c = bio.get_mut(sx, sy);
                                if c.water >= 135 {
                                    c.pathogen_id = new_id;
                                    c.pathogen_load = 55;
                                    seeded += 1;
                                }
                            }
                        }
                        if seeded < 2 {
                            for cell in &mut bio.cells {
                                if cell.water >= 135 && cell.pathogen_id != new_id {
                                    cell.pathogen_id = new_id;
                                    cell.pathogen_load = 55;
                                    seeded += 1;
                                    if seeded >= 2 {
                                        break;
                                    }
                                }
                            }
                        }
                    }

                    ctx.bus.emit(
                        ctx.tick,
                        "biosphere_ca.v1",
                        EventKind::PathogenEmerged,
                        origin_region,
                        vec![],
                        serde_json::json!({
                            "strain_id": new_id,
                            "name": name,
                            "parent_strain": parent_id,
                            "waterborne": waterborne,
                            "airborne": airborne,
                            "severity": severity,
                        }),
                        ChronicleTier::Notable,
                    );
                } else if let Some(reseed) = parent_opt {
                    // Already at 12-strain cap: re-seed the latest endemic strain onto wet canal cells
                    if let Some(bio) = ctx.world.biospheres.get_mut(&origin_region) {
                        let w = bio.width;
                        let h = bio.height;
                        for &(sx, sy) in &[(10u8, 20u8), (11u8, 20u8), (12u8, 20u8)] {
                            if sx < w && sy < h {
                                let c = bio.get_mut(sx, sy);
                                if c.water >= 135 {
                                    c.pathogen_id = reseed.id;
                                    c.pathogen_load = 55;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        let stats: Vec<(RegionId, i64, i64, i64, i64)> = world
            .biospheres
            .iter()
            .map(|(&rid, bio)| {
                let mut crops_ripe = 0i64;
                let mut reed_cells = 0i64;
                let mut mycelia_cells = 0i64;
                let mut pathogen_cells = 0i64;
                for c in &bio.cells {
                    match c.organism {
                        OrganismKind::GrainCrop if c.biomass >= 140 => crops_ripe += 1,
                        OrganismKind::SaltReed => reed_cells += 1,
                        OrganismKind::AmberMycelia | OrganismKind::SporeCap => mycelia_cells += 1,
                        _ => {}
                    }
                    if c.pathogen_load > 0 {
                        pathogen_cells += 1;
                    }
                }
                (rid, crops_ripe, reed_cells, mycelia_cells, pathogen_cells)
            })
            .collect();

        for (rid, crops_ripe, reed_cells, mycelia_cells, pathogen_cells) in stats {
            world
                .truth
                .set_measured(rid, "bio.crops_ripe", FieldValue::Int(crops_ripe));
            world
                .truth
                .set_measured(rid, "bio.reed_cells", FieldValue::Int(reed_cells));
            world
                .truth
                .set_measured(rid, "bio.mycelia_cells", FieldValue::Int(mycelia_cells));
            world
                .truth
                .set_measured(rid, "bio.pathogen_cells", FieldValue::Int(pathogen_cells));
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
