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
            order_verbs: vec![],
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
