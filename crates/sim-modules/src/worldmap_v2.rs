use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

fn is_dense_building(s: u8) -> bool {
    matches!(
        s,
        STRUCT_SETTLEMENT_HALL
            | STRUCT_HOUSE
            | STRUCT_GRANARY
            | STRUCT_WORKSHOP
            | STRUCT_KILN
            | STRUCT_BAZAAR
            | STRUCT_WELL_PUMP
            | STRUCT_MINE_SHAFT
            | STRUCT_QUARRY_PIT
            | STRUCT_SAWMILL
            | STRUCT_OIL_DERRICK
    )
}

fn biome_water_bounds(biome: u8) -> (u8, u8, u8) {
    // (min_water, equilibrium, max_water)
    match biome {
        BIOME_ALLUVIAL_PLAIN => (85, 145, 225),
        BIOME_HARDWOOD_FOREST => (75, 130, 210),
        BIOME_GRASSLAND_PASTURE => (55, 105, 190),
        BIOME_HIGHLAND_STONE => (30, 65, 135),
        BIOME_ARID_OIL_BASIN => (12, 34, 105),
        BIOME_COASTAL_MARSH => (145, 195, 238),
        BIOME_ANCIENT_RUIN_FIELD => (20, 52, 135),
        _ => (40, 100, 200),
    }
}

/// Contiguous 256x256 Far-Future Earth living world simulation module.
/// Runs strided chunk ecology/hydrology, livestock herd movement, controller sync,
/// and organic settlement expansion onto the contiguous tile grid.
#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize)]
pub struct WorldmapV2Module;

impl SimModule for WorldmapV2Module {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "worldmap_v2".to_string(),
            slot: Some("worldmap".to_string()),
            phase: TickPhase::Environment,
            depends_on: vec!["biosphere_ca.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "worldmap.herds".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "herds".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "worldmap.structures".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "tiles".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "scout".into(),
                    summary: "Dispatch a ranging scout party across the 256x256 world (region?, dir?|target_x,target_y)".into(),
                },
                OrderVerbSpec {
                    verb: "build_corridor".into(),
                    summary: "Blaze a 4-connected road and river-bridge corridor to a known region (from, to)".into(),
                },
                OrderVerbSpec {
                    verb: "prospect".into(),
                    summary: "Sink a deep-prospecting shaft on a nearby seam to unlock deeper strata (region?)".into(),
                },
                OrderVerbSpec {
                    verb: "claim_seam".into(),
                    summary: "Establish an extraction outpost on a discovered wilderness resource seam (seam_id)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![],
        }
    }

    fn init_legends(&mut self, ctx: &mut LegendsCtx) {
        if !ctx.world.worldmap.is_initialized() {
            sim_core::generate_contiguous_worldmap(ctx.world);
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        if !ctx.world.worldmap.is_initialized() {
            return;
        }

        let tick = ctx.tick;
        let seed = ctx.world.seed;
        let season = ctx.world.season();

        // 1. Sync settlement controllers with world.graph.region_controller
        let mut controller_changes: Vec<(RegionId, Option<ActorId>)> = Vec::new();
        for s in &ctx.world.worldmap.settlements {
            let graph_owner = ctx
                .world
                .graph
                .region_controller
                .get(&s.region_id)
                .copied()
                .flatten();
            if s.controller_actor != graph_owner {
                controller_changes.push((s.region_id, graph_owner));
            }
        }
        if !controller_changes.is_empty() {
            let wm = &mut ctx.world.worldmap;
            for &(rid, new_owner) in &controller_changes {
                if let Some(s) = wm.settlements.iter_mut().find(|s| s.region_id == rid) {
                    s.controller_actor = new_owner;
                }
                let reg_u16 = rid.0 as u16;
                let owner_u16 = new_owner.map(|a| a.0 as u16).unwrap_or(0);
                for ch in &mut wm.chunks {
                    let mut touched = false;
                    for i in 0..ch.controller_region.len().min(CHUNK_TILE_COUNT) {
                        if ch.controller_region[i] == reg_u16 && ch.owner_actor[i] != owner_u16 {
                            ch.owner_actor[i] = owner_u16;
                            touched = true;
                        }
                    }
                    if touched {
                        ch.dirty = true;
                    }
                }
                let chunks_x = wm.chunks_x;
                let chunks = &wm.chunks;
                for herd in &mut wm.herds {
                    let (ci, li) =
                        ContiguousWorldMap::tile_index(herd.home_x, herd.home_y, chunks_x);
                    if let Some(ch) = chunks.get(ci) {
                        if li < ch.controller_region.len() && ch.controller_region[li] == reg_u16 {
                            herd.domesticated_by = new_owner;
                        }
                    }
                }
            }
        }

        // 2. Strided chunk ecology & hydrology refresh (16 chunks/tick => full 256-chunk sweep every 16 ticks)
        let total_chunks = ctx.world.worldmap.chunks.len();
        if total_chunks > 0 {
            let chunks_per_tick = 16usize.min(total_chunks);
            let start_chunk = ((tick as usize) * chunks_per_tick) % total_chunks;
            let row_stride = WORLD_CHUNK_SIZE as usize;

            for offset in 0..chunks_per_tick {
                let ci = (start_chunk + offset) % total_chunks;
                let ch = &mut ctx.world.worldmap.chunks[ci];
                if !ch.active {
                    continue;
                }

                let biome = &ch.biome;
                let structure = &ch.structure;
                let water = &mut ch.water;
                let fertility = &mut ch.fertility;
                let salinity = &mut ch.salinity;
                let vegetation = &mut ch.vegetation;

                let tile_len = biome
                    .len()
                    .min(structure.len())
                    .min(water.len())
                    .min(fertility.len())
                    .min(salinity.len())
                    .min(vegetation.len())
                    .min(CHUNK_TILE_COUNT);

                let mut chunk_changed = false;

                for li in 0..tile_len {
                    let b = biome[li];
                    if b == BIOME_RIVER_WATER {
                        if water[li] != 245 {
                            water[li] = 245;
                            chunk_changed = true;
                        }
                        if salinity[li] > 18 {
                            salinity[li] = 18;
                            chunk_changed = true;
                        }
                        continue;
                    }

                    let lx = li % row_stride;
                    let ly = li / row_stride;
                    let mut near_water = false;
                    if lx > 0 {
                        let n = li - 1;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && lx + 1 < row_stride && li + 1 < tile_len {
                        let n = li + 1;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && ly > 0 {
                        let n = li - row_stride;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }
                    if !near_water && li + row_stride < tile_len {
                        let n = li + row_stride;
                        if biome[n] == BIOME_RIVER_WATER || structure[n] == STRUCT_CANAL {
                            near_water = true;
                        }
                    }

                    let old_w = water[li];
                    let old_f = fertility[li];
                    let old_s = salinity[li];
                    let old_v = vegetation[li];

                    let (w_min, w_eq, w_max) = biome_water_bounds(b);
                    let mut w = old_w;
                    let mut f = old_f;
                    let mut s = old_s;
                    let mut v = old_v;
                    let st = structure[li];

                    // Seasonal moisture cycle
                    match season {
                        Season::SporeRains => {
                            w = w.saturating_add(3).min(w_max);
                            if s < 80 {
                                f = f.saturating_add(1).min(242);
                            }
                        }
                        Season::Dry => {
                            w = w.saturating_sub(2).max(w_min);
                        }
                        Season::AlkaliWind => {
                            w = w.saturating_sub(1).max(w_min);
                            if w < 55 && !near_water {
                                s = s.saturating_add(1).min(175);
                            }
                        }
                        Season::StaticCold => {
                            if w < w_eq {
                                w = w.saturating_add(1).min(w_eq);
                            }
                        }
                    }

                    // Canal / well pump / riverside hydrology recharge
                    if st == STRUCT_CANAL || st == STRUCT_WELL_PUMP {
                        w = w.saturating_add(6).min(220);
                        s = s.saturating_sub(2).max(8);
                    } else if near_water {
                        w = w.saturating_add(4).min(225);
                        s = s.saturating_sub(2).max(8);
                        f = f.saturating_add(1).min(240);
                    }

                    // Gentle salinity leaching by SaltReed
                    if v == VEG_SALT_REED && s > 14 {
                        s = s.saturating_sub(2).max(12);
                        f = f.saturating_add(1).min(230);
                    }

                    // Natural vegetation regrowth & damp-soil AmberMycelia sprouting
                    let h = splitmix64(
                        seed ^ tick.wrapping_mul(0x9E37_79B9_7F4A_7C15)
                            ^ ((ci as u64) << 16)
                            ^ (li as u64),
                    );
                    if st == STRUCT_NONE && v == VEG_NONE {
                        if b == BIOME_HARDWOOD_FOREST && w >= 80 && s < 65 && (h % 20) == 0 {
                            v = VEG_HARDWOOD_TIMBER;
                        } else if (b == BIOME_ALLUVIAL_PLAIN || b == BIOME_GRASSLAND_PASTURE)
                            && w >= 68
                            && f >= 75
                            && (h % 14) == 0
                        {
                            v = VEG_WILD_GRASS;
                        } else if b == BIOME_COASTAL_MARSH && w >= 125 && (h % 16) == 0 {
                            v = VEG_SALT_REED;
                        } else if w >= 115
                            && f >= 85
                            && matches!(
                                b,
                                BIOME_COASTAL_MARSH
                                    | BIOME_HARDWOOD_FOREST
                                    | BIOME_ANCIENT_RUIN_FIELD
                            )
                            && ((season == Season::SporeRains && (h % 18) == 0) || (h % 48) == 0)
                        {
                            v = VEG_AMBER_MYCELIA;
                        }
                    } else if st == STRUCT_FARM_PLOT && w >= 60 && s < 95 {
                        v = VEG_GRAIN_CROP;
                    }

                    if w != old_w || f != old_f || s != old_s || v != old_v {
                        water[li] = w;
                        fertility[li] = f;
                        salinity[li] = s;
                        vegetation[li] = v;
                        chunk_changed = true;
                    }
                }

                if chunk_changed {
                    ch.dirty = true;
                }
            }
        }

        // 3. Move LivestockHerds smoothly around their home range every tick
        {
            let wm = &mut ctx.world.worldmap;
            let width = wm.width;
            let height = wm.height;
            let chunks_x = wm.chunks_x;
            let chunks = &wm.chunks;
            let max_x = width.saturating_sub(3).max(2) as f32;
            let max_y = height.saturating_sub(3).max(2) as f32;

            const CANDIDATE_STEPS: [(f32, f32); 5] = [
                (0.0, 0.0),
                (0.5, 0.0),
                (-0.5, 0.0),
                (0.0, 0.5),
                (0.0, -0.5),
            ];

            for herd in &mut wm.herds {
                let home_range: i32 = if herd.domesticated_by.is_some() { 9 } else { 13 };
                let home_range_q = home_range * 4;
                let home_qx = (herd.home_x as i32) * 4;
                let home_qy = (herd.home_y as i32) * 4;

                let mut best_x = herd.x.clamp(2.0, max_x);
                let mut best_y = herd.y.clamp(2.0, max_y);
                let mut best_score = i32::MIN;

                for (step_idx, &(dx, dy)) in CANDIDATE_STEPS.iter().enumerate() {
                    let nx = (herd.x + dx).clamp(2.0, max_x);
                    let ny = (herd.y + dy).clamp(2.0, max_y);
                    let tx = nx as u16;
                    let ty = ny as u16;
                    let (ci, li) = ContiguousWorldMap::tile_index(tx, ty, chunks_x);
                    let Some(ch) = chunks.get(ci) else {
                        continue;
                    };
                    if li >= CHUNK_TILE_COUNT {
                        continue;
                    }
                    let b = ch.biome[li];
                    let st = ch.structure[li];
                    let veg = ch.vegetation[li];

                    if b == BIOME_RIVER_WATER && herd.species != HERD_MARSH_WATERFOWL {
                        continue;
                    }
                    if is_dense_building(st) {
                        continue;
                    }

                    let mut score: i32 = match herd.species {
                        HERD_DRAFT_OXEN => {
                            let mut sc = match b {
                                BIOME_ALLUVIAL_PLAIN => 24,
                                BIOME_GRASSLAND_PASTURE => 22,
                                BIOME_HARDWOOD_FOREST => 8,
                                _ => -10,
                            };
                            if st == STRUCT_PASTURE_PEN {
                                sc += 20;
                            }
                            if veg == VEG_WILD_GRASS {
                                sc += 12;
                            }
                            sc
                        }
                        HERD_WOOL_GOATS => {
                            let mut sc = match b {
                                BIOME_GRASSLAND_PASTURE => 22,
                                BIOME_HIGHLAND_STONE => 20,
                                BIOME_ALLUVIAL_PLAIN => 12,
                                _ => -8,
                            };
                            if st == STRUCT_PASTURE_PEN {
                                sc += 16;
                            }
                            if veg == VEG_WILD_GRASS {
                                sc += 10;
                            }
                            sc
                        }
                        _ => {
                            let mut sc = match b {
                                BIOME_COASTAL_MARSH => 26,
                                BIOME_RIVER_WATER => 18,
                                BIOME_ALLUVIAL_PLAIN => 12,
                                _ => -12,
                            };
                            if veg == VEG_SALT_REED {
                                sc += 14;
                            }
                            sc
                        }
                    };

                    // Soft tether to home range (pure integer quarter-tile distance)
                    let qx = (nx * 4.0).round() as i32;
                    let qy = (ny * 4.0).round() as i32;
                    let dhx = (qx - home_qx).abs();
                    let dhy = (qy - home_qy).abs();
                    let manhattan_q = dhx + dhy;
                    if manhattan_q > home_range_q {
                        score -= (manhattan_q - home_range_q) * 4;
                    }

                    // Slight preference for actual motion so herds visibly roam
                    if step_idx > 0 {
                        score += 4;
                    }

                    let jitter = splitmix64(
                        seed ^ tick.wrapping_mul(0xBF58_476D)
                            ^ ((herd.id as u64) << 16)
                            ^ (step_idx as u64),
                    ) % 27;
                    score += jitter as i32;

                    if score > best_score {
                        best_score = score;
                        best_x = nx;
                        best_y = ny;
                    }
                }

                // Quantize to exact 0.25 increments for bit-exact determinism
                let qx = (best_x * 4.0).round() / 4.0;
                let qy = (best_y * 4.0).round() / 4.0;
                herd.x = if qx == 0.0 { 0.0 } else { qx };
                herd.y = if qy == 0.0 { 0.0 } else { qy };

                // Gentle seasonal herd population growth/attrition
                if tick % 15 == (herd.id as u64) % 15 {
                    let tx = (herd.x as u16).min(width.saturating_sub(1));
                    let ty = (herd.y as u16).min(height.saturating_sub(1));
                    let (ci, li) = ContiguousWorldMap::tile_index(tx, ty, chunks_x);
                    if let Some(ch) = chunks.get(ci) {
                        let fert = ch.fertility[li];
                        let w = ch.water[li];
                        if matches!(season, Season::SporeRains | Season::Dry) && fert >= 110 && w >= 65 {
                            herd.count = herd.count.saturating_add(1).min(60);
                        } else if season == Season::AlkaliWind && w < 35 {
                            herd.count = herd.count.saturating_sub(1).max(6);
                        }
                    }
                }
            }
        }

        // 4. Every 30 ticks: organic settlement expansion onto contiguous 256x256 tiles
        if tick > 0 && tick % 30 == 0 {
            let settlements_snapshot: Vec<(RegionId, u16, u16, u8, Option<ActorId>, i64)> = ctx
                .world
                .worldmap
                .settlements
                .iter()
                .map(|s| {
                    let pop_total: i64 = ctx
                        .world
                        .graph
                        .region_primary_site(s.region_id)
                        .and_then(|sid| ctx.world.pops.get(&sid))
                        .map(|cohorts| cohorts.iter().map(|c| c.size).sum())
                        .unwrap_or(100);
                    (
                        s.region_id,
                        s.x,
                        s.y,
                        s.radius,
                        s.controller_actor,
                        pop_total,
                    )
                })
                .collect();

            let map_w = ctx.world.worldmap.width as i32;
            let map_h = ctx.world.worldmap.height as i32;

            for (rid, ax, ay, radius, controller_actor, pop_total) in settlements_snapshot {
                if pop_total < 40 {
                    continue;
                }
                let reg_u16 = rid.0 as u16;
                let owner_u16 = controller_actor.map(|a| a.0 as u16).unwrap_or(0);
                let h_base = splitmix64(
                    seed ^ tick.wrapping_mul(0x517C_C1B7) ^ rid.0.wrapping_mul(0x94D0_49BB),
                );

                // First: check for an untapped deposit or nearby forest timber within 14 tiles
                let mut built = false;
                let mut timber_candidate: Option<(u16, u16)> = None;
                let scan_r = 14i32;

                'extract_scan: for r in 4..=scan_r {
                    for dy in -r..=r {
                        for dx in -r..=r {
                            if dx.abs() != r && dy.abs() != r {
                                continue;
                            }
                            let tx = ax as i32 + dx;
                            let ty = ay as i32 + dy;
                            if !(3..map_w - 3).contains(&tx) || !(3..map_h - 3).contains(&ty) {
                                continue;
                            }
                            let ux = tx as u16;
                            let uy = ty as u16;
                            let b = ctx.world.worldmap.get_biome(ux, uy);
                            if b == BIOME_RIVER_WATER
                                || ctx.world.worldmap.get_structure(ux, uy) != STRUCT_NONE
                            {
                                continue;
                            }
                            let dk = ctx.world.worldmap.get_deposit_kind(ux, uy);
                            let extractor = match dk {
                                DEPOSIT_CRUDE_OIL_SEEP => Some(STRUCT_OIL_DERRICK),
                                DEPOSIT_IRON_ORE | DEPOSIT_COPPER_ORE | DEPOSIT_COAL_SEAM => {
                                    Some(STRUCT_MINE_SHAFT)
                                }
                                DEPOSIT_LIMESTONE | DEPOSIT_CLAY => Some(STRUCT_QUARRY_PIT),
                                _ => None,
                            };
                            if let Some(st) = extractor {
                                ctx.world.worldmap.set_structure(ux, uy, st);
                                ctx.world.worldmap.set_controller_region(ux, uy, reg_u16);
                                ctx.world.worldmap.set_owner_actor(ux, uy, owner_u16);
                                built = true;
                                break 'extract_scan;
                            }
                            if timber_candidate.is_none()
                                && b == BIOME_HARDWOOD_FOREST
                                && ctx.world.worldmap.get_vegetation(ux, uy) == VEG_HARDWOOD_TIMBER
                            {
                                timber_candidate = Some((ux, uy));
                            }
                        }
                    }
                }

                if !built && (h_base % 4) == 0 {
                    if let Some((ux, uy)) = timber_candidate {
                        ctx.world.worldmap.set_structure(ux, uy, STRUCT_SAWMILL);
                        ctx.world.worldmap.set_controller_region(ux, uy, reg_u16);
                        ctx.world.worldmap.set_owner_actor(ux, uy, owner_u16);
                        built = true;
                    }
                }

                // Second: organic town sprawl adjacent to existing settlement structures
                if !built {
                    let max_r = (radius as i32).clamp(6, 16);
                    let mut frontier: Vec<(u16, u16)> = Vec::new();
                    'sprawl_scan: for r in 2..=max_r {
                        for dy in -r..=r {
                            for dx in -r..=r {
                                if dx.abs() != r && dy.abs() != r {
                                    continue;
                                }
                                let tx = ax as i32 + dx;
                                let ty = ay as i32 + dy;
                                if !(3..map_w - 3).contains(&tx) || !(3..map_h - 3).contains(&ty) {
                                    continue;
                                }
                                let ux = tx as u16;
                                let uy = ty as u16;
                                if ctx.world.worldmap.get_biome(ux, uy) == BIOME_RIVER_WATER
                                    || ctx.world.worldmap.get_structure(ux, uy) != STRUCT_NONE
                                {
                                    continue;
                                }
                                let has_adj_struct =
                                    ctx.world.worldmap.get_structure(ux - 1, uy) != STRUCT_NONE
                                        || ctx.world.worldmap.get_structure(ux + 1, uy)
                                            != STRUCT_NONE
                                        || ctx.world.worldmap.get_structure(ux, uy - 1)
                                            != STRUCT_NONE
                                        || ctx.world.worldmap.get_structure(ux, uy + 1)
                                            != STRUCT_NONE;
                                if has_adj_struct {
                                    frontier.push((ux, uy));
                                    if frontier.len() >= 16 {
                                        break 'sprawl_scan;
                                    }
                                }
                            }
                        }
                    }

                    if !frontier.is_empty() {
                        let pick = (h_base as usize) % frontier.len();
                        let (ux, uy) = frontier[pick];
                        let b = ctx.world.worldmap.get_biome(ux, uy);
                        let fert = ctx.world.worldmap.get_fertility(ux, uy);
                        let wat = ctx.world.worldmap.get_water(ux, uy);

                        let (new_st, new_veg) = if fert >= 135 && wat >= 85 && (h_base % 3) == 0 {
                            (STRUCT_FARM_PLOT, Some(VEG_GRAIN_CROP))
                        } else if b == BIOME_GRASSLAND_PASTURE && (h_base % 4) == 0 {
                            (STRUCT_PASTURE_PEN, Some(VEG_WILD_GRASS))
                        } else if (h_base % 5) == 0 {
                            (STRUCT_DIRT_PATH, Some(VEG_NONE))
                        } else {
                            (STRUCT_HOUSE, Some(VEG_NONE))
                        };

                        ctx.world.worldmap.set_structure(ux, uy, new_st);
                        ctx.world.worldmap.set_controller_region(ux, uy, reg_u16);
                        ctx.world.worldmap.set_owner_actor(ux, uy, owner_u16);
                        if let Some(v) = new_veg {
                            ctx.world.worldmap.set_vegetation(ux, uy, v);
                        }
                    }
                }

                // Gently grow settlement radius up to 16 for thriving towns
                if pop_total >= 800 && radius < 16 {
                    if let Some(s) = ctx
                        .world
                        .worldmap
                        .settlements
                        .iter_mut()
                        .find(|s| s.region_id == rid)
                    {
                        s.radius = s.radius.saturating_add(1).min(16);
                    }
                }
            }
        }

        // 5. Step active ScoutParties (2.5 tiles/tick, quantized to 1/16 tile) & resolve First Contact
        if !ctx.world.scout_parties.is_empty() {
            let max_x = ctx.world.worldmap.width.saturating_sub(2).max(1) as f32;
            let max_y = ctx.world.worldmap.height.saturating_sub(2).max(1) as f32;
            let scout_count = ctx.world.scout_parties.len();

            for idx in 0..scout_count {
                let status = ctx.world.scout_parties[idx].status.clone();
                if status != "exploring" && status != "returning" {
                    continue;
                }

                let actor_id = ctx.world.scout_parties[idx].actor_id;
                let origin_rid = ctx.world.scout_parties[idx].origin_region_id;
                let home_xy = ctx
                    .world
                    .worldmap
                    .settlement_anchor(origin_rid)
                    .map(|s| (s.x as f32, s.y as f32))
                    .unwrap_or((128.0, 128.0));

                let (goal_x, goal_y) = if status == "exploring" {
                    (
                        ctx.world.scout_parties[idx].target_x as f32,
                        ctx.world.scout_parties[idx].target_y as f32,
                    )
                } else {
                    home_xy
                };

                let cur_x = ctx.world.scout_parties[idx].x;
                let cur_y = ctx.world.scout_parties[idx].y;
                let dx = goal_x - cur_x;
                let dy = goal_y - cur_y;
                let dist = (dx * dx + dy * dy).sqrt();
                let step_len = 2.5f32;
                let arrived = dist <= step_len;

                let (new_x, new_y) = if arrived {
                    (goal_x.clamp(1.0, max_x), goal_y.clamp(1.0, max_y))
                } else {
                    let nx = cur_x + (dx / dist) * step_len;
                    let ny = cur_y + (dy / dist) * step_len;
                    let qx = ((nx * 16.0).round() / 16.0).clamp(1.0, max_x);
                    let qy = ((ny * 16.0).round() / 16.0).clamp(1.0, max_y);
                    (if qx == 0.0 { 0.0 } else { qx }, if qy == 0.0 { 0.0 } else { qy })
                };

                ctx.world.scout_parties[idx].x = new_x;
                ctx.world.scout_parties[idx].y = new_y;
                ctx.world.scout_parties[idx].ticks_active =
                    ctx.world.scout_parties[idx].ticks_active.saturating_add(1);

                // Discover settlements within 28 tiles
                let seen_settlements: Vec<(RegionId, String, u16, u16, Option<ActorId>)> = ctx
                    .world
                    .worldmap
                    .settlements
                    .iter()
                    .filter(|s| {
                        let sdx = s.x as f32 - new_x;
                        let sdy = s.y as f32 - new_y;
                        sdx * sdx + sdy * sdy <= 28.0 * 28.0
                    })
                    .map(|s| (s.region_id, s.name.clone(), s.x, s.y, s.controller_actor))
                    .collect();

                for (s_rid, s_name, sx, sy, s_owner) in seen_settlements {
                    if !ctx.world.actor_knows_region(actor_id, s_rid) {
                        ctx.world.record_region_discovery(actor_id, s_rid);
                        let note = format!("Discovered settlement {s_name} at ({sx},{sy})");
                        if !ctx.world.scout_parties[idx].discoveries.contains(&note) {
                            ctx.world.scout_parties[idx].discoveries.push(note);
                        }
                    }
                    if let Some(other_aid) = s_owner {
                        if other_aid != actor_id && !ctx.world.actor_knows_actor(actor_id, other_aid)
                        {
                            let my_name = ctx
                                .world
                                .graph
                                .actors
                                .get(&actor_id)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| actor_id.to_string());
                            let other_name = ctx
                                .world
                                .graph
                                .actors
                                .get(&other_aid)
                                .map(|a| a.name.clone())
                                .unwrap_or_else(|| other_aid.to_string());
                            let summary = format!(
                                "First Contact! Scouts of {my_name} reached {s_name} ({other_name}) at ({sx},{sy})"
                            );
                            let recorded = ctx.world.record_first_contact(
                                actor_id,
                                other_aid,
                                tick,
                                sx,
                                sy,
                                s_rid,
                                summary.clone(),
                            );
                            // Mutually reveal the scout's home border so diplomatic couriers can immediately reply
                            ctx.world.record_region_discovery(other_aid, origin_rid);
                            if recorded {
                                let fc_note = format!(
                                    "First Contact with {other_name} at {s_name} ({sx},{sy})"
                                );
                                if !ctx.world.scout_parties[idx].discoveries.contains(&fc_note) {
                                    ctx.world.scout_parties[idx].discoveries.push(fc_note);
                                }
                                ctx.bus.emit(
                                    tick,
                                    "worldmap_v2",
                                    EventKind::CitizenMilestone,
                                    s_rid,
                                    vec![actor_id, other_aid],
                                    serde_json::json!({
                                        "kind": "first_contact",
                                        "actor_a": actor_id,
                                        "actor_b": other_aid,
                                        "discovered_region_id": s_rid,
                                        "x": sx,
                                        "y": sy,
                                        "summary": summary,
                                    }),
                                    ChronicleTier::Historic,
                                );
                            }
                        }
                    }
                }

                // Discover geological ResourceSeams within 20 tiles
                let seen_seams: Vec<String> = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .filter(|sm| {
                        let sdx = sm.x as f32 - new_x;
                        let sdy = sm.y as f32 - new_y;
                        sdx * sdx + sdy * sdy <= 20.0 * 20.0
                    })
                    .map(|sm| format!("Found {} ({}) at ({},{})", sm.name, sm.kind_name(), sm.x, sm.y))
                    .collect();

                for note in seen_seams {
                    if !ctx.world.scout_parties[idx].discoveries.contains(&note) {
                        ctx.world.scout_parties[idx].discoveries.push(note);
                    }
                }

                if arrived {
                    if status == "exploring" {
                        ctx.world.scout_parties[idx].status = "returning".to_string();
                    } else {
                        ctx.world.scout_parties[idx].status = "completed".to_string();
                    }
                }
            }

            // Retain at most 20 scout parties (pruning oldest completed entries first)
            while ctx.world.scout_parties.len() > 20 {
                if let Some(pos) = ctx
                    .world
                    .scout_parties
                    .iter()
                    .position(|s| s.status == "completed")
                {
                    ctx.world.scout_parties.remove(pos);
                } else {
                    break;
                }
            }
        }
    }

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "scout" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let origin_rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|rid| ctx.world.graph.regions.contains_key(rid))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());

                let Some(origin_rid) = origin_rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "scout requires a controlled origin region".into(),
                    });
                };

                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&origin_rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("actor does not control origin region {origin_rid}"),
                    });
                }

                let active_scouts = ctx
                    .world
                    .scout_parties
                    .iter()
                    .filter(|s| {
                        s.actor_id == order.actor_id
                            && (s.status == "exploring" || s.status == "returning")
                    })
                    .count();
                if active_scouts >= 3 {
                    return Some(OrderOutcome::Rejected {
                        reason: "maximum 3 active scout parties per realm (wait for a scout to return)".into(),
                    });
                }

                let (sx, sy) = ctx
                    .world
                    .worldmap
                    .settlement_anchor(origin_rid)
                    .map(|a| (a.x, a.y))
                    .unwrap_or((128, 128));

                let (tx, ty) = if let (Some(px), Some(py)) = (
                    order.params.get("target_x").and_then(|v| v.as_i64()),
                    order.params.get("target_y").and_then(|v| v.as_i64()),
                ) {
                    (px.clamp(12, 244) as u16, py.clamp(12, 244) as u16)
                } else if let Some(dir_raw) = order.params.get("dir").and_then(|v| v.as_str()) {
                    let dir = dir_raw.trim().to_ascii_lowercase();
                    match dir.as_str() {
                        "center" | "centre" | "c" | "mid" | "middle" => (128, 128),
                        "nw" | "northwest" => (48, 48),
                        "ne" | "northeast" => (208, 48),
                        "sw" | "southwest" => (48, 208),
                        "se" | "southeast" => (208, 208),
                        "n" | "north" => (sx, (sy as i32 - 165).clamp(24, 232) as u16),
                        "s" | "south" => (sx, (sy as i32 + 165).clamp(24, 232) as u16),
                        "e" | "east" => ((sx as i32 + 165).clamp(24, 232) as u16, sy),
                        "w" | "west" => ((sx as i32 - 165).clamp(24, 232) as u16, sy),
                        _ => {
                            return Some(OrderOutcome::Rejected {
                                reason: format!(
                                    "unknown scout direction '{dir_raw}' (use n|s|e|w|ne|nw|se|sw|center or target_x,target_y)"
                                ),
                            });
                        }
                    }
                } else {
                    (128, 128)
                };

                let scout_id = ctx
                    .world
                    .scout_parties
                    .iter()
                    .map(|s| s.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);

                ctx.world.scout_parties.push(ScoutParty {
                    id: scout_id,
                    actor_id: order.actor_id,
                    origin_region_id: origin_rid,
                    x: sx as f32,
                    y: sy as f32,
                    target_x: tx,
                    target_y: ty,
                    status: "exploring".to_string(),
                    ticks_active: 0,
                    discoveries: Vec::new(),
                });

                let origin_name = ctx
                    .world
                    .graph
                    .regions
                    .get(&origin_rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| origin_rid.to_string());

                Some(OrderOutcome::Accepted {
                    note: format!(
                        "Dispatched scout party #{scout_id} from {origin_name} ({sx},{sy}) toward ({tx},{ty})"
                    ),
                })
            }
            "build_corridor" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let from_rid = order
                    .params
                    .get("from")
                    .or_else(|| order.params.get("from_region"))
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id));
                let to_rid = order
                    .params
                    .get("to")
                    .or_else(|| order.params.get("to_region"))
                    .and_then(|v| v.as_entity());

                let (Some(from_rid), Some(to_rid)) = (from_rid, to_rid) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor requires valid 'from' and 'to' region ids".into(),
                    });
                };
                if from_rid == to_rid {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor requires two distinct regions".into(),
                    });
                }
                if !ctx.world.graph.regions.contains_key(&from_rid)
                    || !ctx.world.graph.regions.contains_key(&to_rid)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "build_corridor references an unknown region".into(),
                    });
                }

                let from_owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&from_rid)
                    .copied()
                    .flatten();
                let to_owner = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&to_rid)
                    .copied()
                    .flatten();
                if from_owner != Some(order.actor_id) && to_owner != Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor must control either 'from' or 'to' region to build a corridor".into(),
                    });
                }

                if !ctx.world.actor_knows_region(order.actor_id, from_rid)
                    || !ctx.world.actor_knows_region(order.actor_id, to_rid)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "destination region is still unexplored — dispatch a '! scout' party first".into(),
                    });
                }

                let from_name = ctx.world.graph.regions[&from_rid].name.clone();
                let to_name = ctx.world.graph.regions[&to_rid].name.clone();
                if ctx.world.built_corridors.contains(&(from_rid, to_rid)) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("corridor between {from_name} and {to_name} is already built"),
                    });
                }

                let bend_seed = ctx.world.seed
                    ^ ctx.tick.wrapping_mul(0x517C_C1B7)
                    ^ from_rid.0.wrapping_mul(0xA11C_E001)
                    ^ to_rid.0;
                let Some(corr) = sim_core::stamp_road_corridor(
                    &mut ctx.world.worldmap,
                    bend_seed,
                    from_rid,
                    to_rid,
                    RouteKind::Road,
                ) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "missing settlement anchor on worldmap for corridor endpoints".into(),
                    });
                };

                ctx.world.built_corridors.insert((from_rid, to_rid));
                ctx.world.built_corridors.insert((to_rid, from_rid));

                // Consume up to 4 units of physical road-building materials (Stone, then Timber)
                let builder_rid = if from_owner == Some(order.actor_id) {
                    from_rid
                } else {
                    to_rid
                };
                let (stone_used, timber_used) = if let Some(inv) =
                    ctx.world.region_inventories.get_mut(&builder_rid)
                {
                    let s = inv.take_up_to(CommodityKind::Stone, 4);
                    let t = inv.take_up_to(CommodityKind::Timber, 4u32.saturating_sub(s));
                    let total = s + t;
                    if total > 0 {
                        inv.consumed_total = inv.consumed_total.saturating_add(total as u64);
                        ctx.world.global_conservation.sunk_consumed = ctx
                            .world
                            .global_conservation
                            .sunk_consumed
                            .saturating_add(total as u64);
                    }
                    (s, t)
                } else {
                    (0, 0)
                };

                if ctx.world.graph.route_between(from_rid, to_rid).is_none() {
                    let route_id = ctx.world.graph.alloc_id();
                    ctx.world.graph.routes.insert(
                        route_id,
                        Route {
                            id: route_id,
                            name: format!("{from_name}–{to_name} Road"),
                            from_region: from_rid,
                            to_region: to_rid,
                            route_kind: RouteKind::Road,
                            base_travel_ticks: 3,
                        },
                    );
                }

                let bridges = corr
                    .tiles
                    .iter()
                    .filter(|&&(x, y)| ctx.world.worldmap.get_structure(x, y) == STRUCT_BRIDGE)
                    .count();
                let mat_note = if stone_used + timber_used > 0 {
                    format!(" [materials: {stone_used} stone, {timber_used} timber]")
                } else {
                    String::new()
                };
                let summary = format!(
                    "Blazed {}-tile road corridor linking {from_name} and {to_name} ({bridges} river bridges){mat_note}",
                    corr.length
                );

                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    from_rid,
                    vec![order.actor_id, to_rid],
                    serde_json::json!({
                        "kind": "corridor_built",
                        "from_region": from_rid,
                        "to_region": to_rid,
                        "length": corr.length,
                        "bridges": bridges,
                        "stone_used": stone_used,
                        "timber_used": timber_used,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );

                Some(OrderOutcome::Accepted { note: summary })
            }
            "prospect" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let rid = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .filter(|r| ctx.world.graph.regions.contains_key(r))
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).into_iter().next());
                let Some(rid) = rid else {
                    return Some(OrderOutcome::Rejected {
                        reason: "prospect requires a controlled 'region'".into(),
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
                        reason: format!("actor does not control region {rid} for prospect"),
                    });
                }
                let Some((ax, ay)) = ctx
                    .world
                    .worldmap
                    .settlement_anchor(rid)
                    .map(|a| (a.x, a.y))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("missing settlement anchor for {rid}"),
                    });
                };

                let seam_idx = ctx
                    .world
                    .worldmap
                    .seams
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| {
                        let dx = s.x as i32 - ax as i32;
                        let dy = s.y as i32 - ay as i32;
                        dx * dx + dy * dy <= 44 * 44 && s.deep_prospects < 3
                    })
                    .min_by_key(|(_, s)| (s.richness_total, s.deep_prospects, s.id))
                    .map(|(idx, _)| idx);

                let Some(seam_idx) = seam_idx else {
                    return Some(OrderOutcome::Rejected {
                        reason: "no prospectable seam within 44 tiles (max 3 deep shafts per seam)"
                            .into(),
                    });
                };

                let (avail_tools, avail_timber) = ctx
                    .world
                    .region_inventories
                    .get(&rid)
                    .map(|inv| (inv.get(CommodityKind::Tools), inv.get(CommodityKind::Timber)))
                    .unwrap_or((0, 0));
                if avail_tools < 1 || avail_timber < 2 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "prospect requires at least 1 Tools and 2 Timber in {rid} (have {avail_tools} Tools, {avail_timber} Timber)"
                        ),
                    });
                }
                if let Some(curr) = ctx.world.currencies.get(&order.actor_id) {
                    if curr.treasury_coin < 40.0 {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "prospect requires 40.0 treasury coin (have {:.2})",
                                curr.treasury_coin
                            ),
                        });
                    }
                }

                let (tools_used, timber_used) = {
                    let inv = ctx.world.region_inventories.entry(rid).or_default();
                    let t = inv.take_up_to(CommodityKind::Tools, 2);
                    let w = inv.take_up_to(CommodityKind::Timber, 4);
                    let total = (t + w) as u64;
                    inv.consumed_total = inv.consumed_total.saturating_add(total);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(total);
                    (t, w)
                };
                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin =
                        ((curr.treasury_coin - 40.0).max(0.0) * 100.0).round() / 100.0;
                }

                let (seam_id, seam_name, seam_kind, depth, added, new_richness) = {
                    let seam = &mut ctx.world.worldmap.seams[seam_idx];
                    seam.deep_prospects = seam.deep_prospects.saturating_add(1);
                    let added: u32 = match seam.deep_prospects {
                        1 => 1800,
                        2 => 1200,
                        _ => 800,
                    };
                    seam.richness_total = seam.richness_total.saturating_add(added);
                    (
                        seam.id,
                        seam.name.clone(),
                        seam.kind_name(),
                        seam.deep_prospects,
                        added,
                        seam.richness_total,
                    )
                };

                let summary = format!(
                    "Deep-prospected {seam_name} ({seam_kind}) shaft #{depth}/3 near {rid}: +{added} richness (total {new_richness})"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "deep_strata_found",
                        "seam_id": seam_id,
                        "seam_name": seam_name,
                        "seam_kind": seam_kind,
                        "added_richness": added,
                        "richness_total": new_richness,
                        "depth": depth,
                        "tools_used": tools_used,
                        "timber_used": timber_used,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            "claim_seam" => {
                if !ctx.world.worldmap.is_initialized() {
                    return Some(OrderOutcome::Rejected {
                        reason: "worldmap is not initialized".into(),
                    });
                }
                let seam_id_raw = order
                    .params
                    .get("seam_id")
                    .or_else(|| order.params.get("seam"))
                    .and_then(|v| v.as_i64())
                    .or_else(|| {
                        order
                            .params
                            .get("seam_id")
                            .or_else(|| order.params.get("seam"))
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.trim().trim_start_matches('#').parse::<i64>().ok())
                    });
                let Some(seam_id_i64) = seam_id_raw.filter(|&id| id > 0) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "claim_seam requires a positive integer 'seam_id'".into(),
                    });
                };
                let seam_id = seam_id_i64 as u32;

                let Some(seam_idx) = ctx.world.worldmap.seams.iter().position(|s| s.id == seam_id)
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown resource seam #{seam_id}"),
                    });
                };

                let (sx, sy, s_kind, s_richness, s_claimed_by, s_nearest, s_name) = {
                    let sm = &ctx.world.worldmap.seams[seam_idx];
                    (
                        sm.x,
                        sm.y,
                        sm.kind,
                        sm.richness_total,
                        sm.claimed_by_actor,
                        sm.nearest_region,
                        sm.name.clone(),
                    )
                };
                if s_richness == 0 {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("resource seam #{seam_id} ({s_name}) is depleted"),
                    });
                }
                if s_claimed_by == Some(order.actor_id) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "resource seam #{seam_id} ({s_name}) is already claimed by actor"
                        ),
                    });
                }

                let owned_regions = ctx.world.graph.actor_regions(order.actor_id);
                if owned_regions.is_empty() {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor controls no regions to receive seam output".into(),
                    });
                }
                let mut nearest_rid = owned_regions[0];
                let mut nearest_d2 = i32::MAX;
                for &rid in &owned_regions {
                    if let Some(anc) = ctx.world.worldmap.settlement_anchor(rid) {
                        let dx = anc.x as i32 - sx as i32;
                        let dy = anc.y as i32 - sy as i32;
                        let d2 = dx * dx + dy * dy;
                        if d2 < nearest_d2 || (d2 == nearest_d2 && rid < nearest_rid) {
                            nearest_d2 = d2;
                            nearest_rid = rid;
                        }
                    }
                }

                let has_levy_within = |radius: f32| -> bool {
                    let r2 = radius * radius;
                    ctx.world.levies.iter().any(|lv| {
                        lv.actor_id == order.actor_id
                            && lv.status != LevyStatus::Demobilized
                            && !lv.member_person_ids.is_empty()
                            && {
                                let dx = lv.x - sx as f32;
                                let dy = lv.y - sy as f32;
                                dx * dx + dy * dy <= r2
                            }
                    })
                };

                if let Some(rival) = s_claimed_by {
                    if rival != order.actor_id && !has_levy_within(10.0) {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "seam #{seam_id} ({s_name}) is claimed by rival {rival} — march a CitizenLevy within 10 tiles to seize it"
                            ),
                        });
                    }
                }

                let scout_reached = ctx.world.scout_parties.iter().any(|sp| {
                    if sp.actor_id != order.actor_id {
                        return false;
                    }
                    let dx = sp.x - sx as f32;
                    let dy = sp.y - sy as f32;
                    let near_now = dx * dx + dy * dy <= 32.0 * 32.0;
                    let discovered_before = sp.discoveries.iter().any(|d| d.contains(&s_name));
                    near_now || discovered_before
                });
                let knows_nearest = s_nearest
                    .map(|nr| ctx.world.actor_knows_region(order.actor_id, nr))
                    .unwrap_or(false);
                let reachable =
                    nearest_d2 <= 64 * 64 || has_levy_within(32.0) || scout_reached || knows_nearest;
                if !reachable {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "seam #{seam_id} ({s_name}) is undiscovered/out of reach — send a '! scout' or levy near ({sx},{sy}) first"
                        ),
                    });
                }

                if let Some(curr) = ctx.world.currencies.get(&order.actor_id) {
                    if curr.treasury_coin < 30.0 {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "claim_seam requires 30.0 treasury coin (have {:.2})",
                                curr.treasury_coin
                            ),
                        });
                    }
                }

                let (use_timber, use_tools) = {
                    let inv = ctx.world.region_inventories.get(&nearest_rid);
                    let t = inv.map(|i| i.get(CommodityKind::Timber)).unwrap_or(0);
                    let tl = inv.map(|i| i.get(CommodityKind::Tools)).unwrap_or(0);
                    if t >= 4 {
                        (4u32, 0u32)
                    } else if tl >= 2 {
                        (0u32, 2u32)
                    } else {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "claim_seam requires 4 Timber or 2 Tools in nearest region {nearest_rid}"
                            ),
                        });
                    }
                };

                if let Some(curr) = ctx.world.currencies.get_mut(&order.actor_id) {
                    curr.treasury_coin =
                        ((curr.treasury_coin - 30.0).max(0.0) * 100.0).round() / 100.0;
                }
                {
                    let inv = ctx.world.region_inventories.entry(nearest_rid).or_default();
                    let taken = if use_timber > 0 {
                        inv.take_up_to(CommodityKind::Timber, use_timber)
                    } else {
                        inv.take_up_to(CommodityKind::Tools, use_tools)
                    };
                    inv.consumed_total = inv.consumed_total.saturating_add(taken as u64);
                    ctx.world.global_conservation.sunk_consumed = ctx
                        .world
                        .global_conservation
                        .sunk_consumed
                        .saturating_add(taken as u64);
                }

                ctx.world.worldmap.seams[seam_idx].claimed_by_actor = Some(order.actor_id);
                ctx.world.worldmap.seams[seam_idx].claimed_region = Some(nearest_rid);
                let outpost_struct = if s_kind == DEPOSIT_CRUDE_OIL_SEEP {
                    STRUCT_OIL_DERRICK
                } else {
                    STRUCT_MINE_SHAFT
                };
                ctx.world.worldmap.set_structure(sx, sy, outpost_struct);
                ctx.world.worldmap.set_owner_actor(sx, sy, order.actor_id.0 as u16);
                ctx.world
                    .worldmap
                    .set_controller_region(sx, sy, nearest_rid.0 as u16);

                let seam_kind_name = deposit_name(s_kind);
                let summary = format!(
                    "Claimed wilderness seam #{seam_id} {s_name} ({seam_kind_name}) at ({sx},{sy}) supplying {nearest_rid}"
                );
                ctx.bus.emit(
                    ctx.tick,
                    "worldmap_v2",
                    EventKind::CitizenMilestone,
                    nearest_rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "seam_claimed",
                        "seam_id": seam_id,
                        "seam_name": s_name,
                        "seam_kind": seam_kind_name,
                        "x": sx,
                        "y": sy,
                        "region_id": nearest_rid,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            _ => None,
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        if !world.worldmap.is_initialized() {
            return;
        }
        let stats: Vec<(RegionId, i64, i64)> = world
            .worldmap
            .settlements
            .iter()
            .map(|s| {
                let nearby_herds = world
                    .worldmap
                    .herds
                    .iter()
                    .filter(|h| {
                        let dx = h.x - (s.x as f32);
                        let dy = h.y - (s.y as f32);
                        dx * dx + dy * dy <= 26.0 * 26.0
                    })
                    .count() as i64;
                let core_structs = world
                    .worldmap
                    .chunk(s.x / WORLD_CHUNK_SIZE, s.y / WORLD_CHUNK_SIZE)
                    .map(|ch| ch.structure.iter().filter(|&&st| st != STRUCT_NONE).count() as i64)
                    .unwrap_or(0);
                (s.region_id, nearby_herds, core_structs)
            })
            .collect();

        for (rid, nearby_herds, core_structs) in stats {
            world
                .truth
                .set_measured(rid, "worldmap.herds", FieldValue::Int(nearby_herds));
            world
                .truth
                .set_measured(rid, "worldmap.structures", FieldValue::Int(core_structs));
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::json!({})
    }

    fn load_state(&mut self, _value: serde_json::Value) -> Result<(), String> {
        Ok(())
    }
}
