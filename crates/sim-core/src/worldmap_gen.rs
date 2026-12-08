use crate::world::WorldState;
use protocol::*;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

const MAP_W: u16 = DEFAULT_WORLD_CHUNKS_X * WORLD_CHUNK_SIZE;
const MAP_H: u16 = DEFAULT_WORLD_CHUNKS_Y * WORLD_CHUNK_SIZE;
const MAP_W_I32: i32 = MAP_W as i32;
const MAP_H_I32: i32 = MAP_H as i32;

#[inline]
fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[inline]
fn hash2d(seed: u64, x: i32, y: i32, salt: u64) -> u64 {
    let coord = ((x as u32 as u64) << 32) ^ (y as u32 as u64);
    splitmix64(seed ^ coord.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt)
}

/// Deterministic integer bilinear value noise returning `0..=1024`.
fn value_noise_2d(seed: u64, x: i32, y: i32, period: i32, salt: u64) -> u32 {
    let gx = x.div_euclid(period);
    let gy = y.div_euclid(period);
    let fx = x.rem_euclid(period);
    let fy = y.rem_euclid(period);

    let tx = ((fx as u64) * 256) / (period as u64);
    let ty = ((fy as u64) * 256) / (period as u64);
    // Integer smoothstep: t^2 * (3 - 2t) scaled to 0..=256
    let u = (tx * tx * (768 - 2 * tx)) >> 16;
    let v = (ty * ty * (768 - 2 * ty)) >> 16;

    let v00 = hash2d(seed, gx, gy, salt) & 0x3FF;
    let v10 = hash2d(seed, gx + 1, gy, salt) & 0x3FF;
    let v01 = hash2d(seed, gx, gy + 1, salt) & 0x3FF;
    let v11 = hash2d(seed, gx + 1, gy + 1, salt) & 0x3FF;

    let top = (v00 * (256 - u) + v10 * u) >> 8;
    let bot = (v01 * (256 - u) + v11 * u) >> 8;
    ((top * (256 - v) + bot * v) >> 8) as u32
}

/// 3-octave integer fractal value noise returning `0..=255`.
fn fbm_2d(seed: u64, x: i32, y: i32, salt: u64) -> u8 {
    let n1 = value_noise_2d(seed, x, y, 64, salt);
    let n2 = value_noise_2d(seed, x, y, 32, salt ^ 0xA5A5_1111);
    let n3 = value_noise_2d(seed, x, y, 16, salt ^ 0x5A5A_2222);
    let combined = (n1 * 5 + n2 * 3 + n3 * 2) / 10; // 0..=1024
    ((combined * 255) / 1024).min(255) as u8
}

fn clamp_u8_i32(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

struct SeamSpec {
    kind: u8,
    name: &'static str,
    primary_biome: u8,
    alt_biome: u8,
    target_tiles: u16,
    x0: u16,
    y0: u16,
    x1: u16,
    y1: u16,
}

const SEAM_SPECS: &[SeamSpec] = &[
    // NW Corner (Fertile River Delta: rich clay, salt, limestone — NO iron/coal/copper/oil)
    SeamSpec { kind: DEPOSIT_CLAY, name: "Ochre Claybank", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 18, x0: 22, y0: 22, x1: 74, y1: 74 },
    SeamSpec { kind: DEPOSIT_CLAY, name: "Silt-Potter Flats", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 15, x0: 22, y0: 22, x1: 74, y1: 74 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Delta Salt-Pan", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 16, x0: 22, y0: 22, x1: 74, y1: 74 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Brine-Reed Marsh", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 14, x0: 22, y0: 22, x1: 74, y1: 74 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Tufa Terrace", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 15, x0: 22, y0: 22, x1: 74, y1: 74 },
    // NE Corner (Iron/Coal Highlands: rich iron_ore + coal + limestone — NO copper/oil)
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Rediron Ridge", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 18, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Rustvein Crag", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 16, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Ferric Escarpment", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Blackseam Hollow", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 20, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Anthracite Shelf", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 16, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Cinderbed Seam", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 14, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Chalkcliff Quarry", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 18, x0: 182, y0: 22, x1: 234, y1: 74 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Whitekarst Shelf", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 14, x0: 182, y0: 22, x1: 234, y1: 74 },
    // SW Corner (Forest/Copper Foothills: rich copper_ore + timber + limestone + clay — NO coal/oil/iron)
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Verdigris Cut", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 17, x0: 22, y0: 182, x1: 74, y1: 234 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Malachite Ledge", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 15, x0: 22, y0: 182, x1: 74, y1: 234 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Cuprite Hollow", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 14, x0: 22, y0: 182, x1: 74, y1: 234 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Marlstone Ridge", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 15, x0: 22, y0: 182, x1: 74, y1: 234 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Mosskarst Bench", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 13, x0: 22, y0: 182, x1: 74, y1: 234 },
    SeamSpec { kind: DEPOSIT_CLAY, name: "Kiln-Mud Reach", primary_biome: BIOME_COASTAL_MARSH, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 14, x0: 22, y0: 182, x1: 74, y1: 234 },
    // SE Corner (Oil/Salt/Salvage Basin: rich crude_oil + salvage_alloy + silica_sand + salt — NO iron/coal/copper)
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Pitchwell Basin", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 18, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Tar-Sump Flats", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 16, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Bitumen Arroyo", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 14, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Glass-Slag Vault", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 16, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Rebar-Spire Field", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 14, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_SILICA_SAND, name: "Vitrified Dune", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 16, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_SILICA_SAND, name: "Quartz-Blow Reach", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 14, x0: 182, y0: 182, x1: 234, y1: 234 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Alkali Pan", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 16, x0: 182, y0: 182, x1: 234, y1: 234 },
    // Central Wilderness (contested high-value seams rewarding scouting & expansion!)
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Slag-Iron Spur", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_HIGHLAND_STONE, target_tiles: 16, x0: 102, y0: 102, x1: 154, y1: 154 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Heartland Coalbed", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 16, x0: 102, y0: 102, x1: 154, y1: 154 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Greenwire Vein", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 15, x0: 102, y0: 102, x1: 154, y1: 154 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Blackseep Sink", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 15, x0: 102, y0: 102, x1: 154, y1: 154 },
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Precursor Conduit", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 15, x0: 102, y0: 102, x1: 154, y1: 154 },
];

/// Generate the contiguous 256x256 (16x16 chunk) Far-Future Living Earth world map deterministically.
pub fn generate_contiguous_worldmap(world: &mut WorldState) {
    world.skill_registry.seed_base_crafts();
    world.workplaces.clear();

    let seed = world.seed ^ 0xFA4F_0704_EA47_0002;
    let mut map = ContiguousWorldMap::new_empty(DEFAULT_WORLD_CHUNKS_X, DEFAULT_WORLD_CHUNKS_Y);

    // 1. Base multi-biome geography & elevation
    for y in 0..MAP_H {
        let yi = y as i32;
        for x in 0..MAP_W {
            let xi = x as i32;
            let elev_n = fbm_2d(seed, xi, yi, 0x1001) as i32;
            let moist_n = fbm_2d(seed, xi, yi, 0x2002) as i32;
            let detail_n = hash2d(seed, xi, yi, 0x3003);
            let ruin_n = fbm_2d(seed, xi, yi, 0x4004) as i32;

            // NE Iron/Coal highland massif (keep NW as fertile alluvial river delta!)
            let ne_high = if xi > 136 && yi < 108 {
                let dx = (xi - 136).min(104);
                let dy = (108 - yi).min(92);
                ((dx * dy) / 62).min(126)
            } else {
                0
            };
            let north_ridge = if yi < 22 && xi > 118 { (22 - yi) * 2 } else { 0 };

            // Southern coastal slope (recedes slightly in SE arid basin so SE corner stays dry basin)
            let coast_base = if xi > 154 { 236 } else if xi < 96 { 228 } else { 216 };
            let coast_line = coast_base + ((elev_n - 128) / 14);
            let south_drop = if yi > 192 && xi <= 154 { (yi - 192) * 2 } else { 0 };

            // Base elevation 15..248
            let base_elev = (72 + (elev_n - 128) / 2 + ne_high + north_ridge - south_drop)
                .clamp(14, 246);

            // SE arid far-future oil/salvage basin factor
            let se_arid_score = if xi > 136 && yi > 122 && yi < coast_line {
                let dx = (xi - 136).min(104);
                let dy = (yi - 122).min(104);
                (dx + dy) / 2 + (140 - moist_n) / 2
            } else {
                0
            };

            let nw_delta = xi < 104 && yi < 104;
            let sw_forest = xi < 108 && yi > 144 && yi < coast_line;

            let biome = if yi >= coast_line {
                BIOME_COASTAL_MARSH
            } else if base_elev >= 150 {
                BIOME_HIGHLAND_STONE
            } else if se_arid_score > 64 {
                if ruin_n > 152 {
                    BIOME_ANCIENT_RUIN_FIELD
                } else {
                    BIOME_ARID_OIL_BASIN
                }
            } else if sw_forest && moist_n > 72 {
                BIOME_HARDWOOD_FOREST
            } else if nw_delta && base_elev < 126 {
                if moist_n > 96 {
                    BIOME_ALLUVIAL_PLAIN
                } else {
                    BIOME_GRASSLAND_PASTURE
                }
            } else if ruin_n > 202 && xi > 100 && yi > 80 && yi < 205 {
                BIOME_ANCIENT_RUIN_FIELD
            } else if moist_n > 150 && base_elev < 118 {
                BIOME_ALLUVIAL_PLAIN
            } else if moist_n > 118 {
                BIOME_HARDWOOD_FOREST
            } else {
                BIOME_GRASSLAND_PASTURE
            };

            let jitter = (detail_n & 0x1F) as i32;
            let (water, fertility, salinity, veg) = match biome {
                BIOME_ALLUVIAL_PLAIN => {
                    let v = match detail_n % 20 {
                        0..=12 => VEG_WILD_GRASS,
                        13..=16 => VEG_FIBER_HEMP,
                        17 => VEG_ORCHARD,
                        _ => VEG_NONE,
                    };
                    (
                        clamp_u8_i32(122 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(168 + (moist_n / 5) + jitter / 2),
                        clamp_u8_i32(18 + (jitter / 2)),
                        v,
                    )
                }
                BIOME_HARDWOOD_FOREST => {
                    let v = if detail_n % 10 < 8 {
                        VEG_HARDWOOD_TIMBER
                    } else {
                        VEG_WILD_GRASS
                    };
                    (
                        clamp_u8_i32(108 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(142 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(14 + (jitter / 3)),
                        v,
                    )
                }
                BIOME_GRASSLAND_PASTURE => {
                    let v = match detail_n % 12 {
                        0..=8 => VEG_WILD_GRASS,
                        9 => VEG_FIBER_HEMP,
                        _ => VEG_NONE,
                    };
                    (
                        clamp_u8_i32(82 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(122 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(22 + (jitter / 2)),
                        v,
                    )
                }
                BIOME_HIGHLAND_STONE => {
                    let v = if base_elev < 175 && detail_n % 5 == 0 {
                        VEG_WILD_GRASS
                    } else {
                        VEG_NONE
                    };
                    (
                        clamp_u8_i32(48 + (moist_n / 8) + jitter / 3),
                        clamp_u8_i32(44 + jitter),
                        clamp_u8_i32(16 + (jitter / 2)),
                        v,
                    )
                }
                BIOME_ARID_OIL_BASIN => {
                    let v = if detail_n % 14 == 0 && moist_n > 110 {
                        VEG_SALT_REED
                    } else {
                        VEG_NONE
                    };
                    (
                        clamp_u8_i32(22 + (moist_n / 9) + jitter / 3),
                        clamp_u8_i32(30 + jitter),
                        clamp_u8_i32(82 + (255 - moist_n) / 4 + jitter / 2),
                        v,
                    )
                }
                BIOME_COASTAL_MARSH => {
                    let v = match detail_n % 10 {
                        0..=5 => VEG_SALT_REED,
                        6..=7 => VEG_AMBER_MYCELIA,
                        _ => VEG_NONE,
                    };
                    (
                        clamp_u8_i32(174 + (moist_n / 7) + jitter / 2),
                        clamp_u8_i32(128 + (moist_n / 6) + jitter / 2),
                        clamp_u8_i32(58 + jitter),
                        v,
                    )
                }
                BIOME_ANCIENT_RUIN_FIELD => {
                    let v = if detail_n % 6 == 0 {
                        VEG_AMBER_MYCELIA
                    } else {
                        VEG_NONE
                    };
                    (
                        clamp_u8_i32(38 + (moist_n / 8) + jitter / 3),
                        clamp_u8_i32(48 + jitter),
                        clamp_u8_i32(54 + jitter),
                        v,
                    )
                }
                _ => (100, 100, 30, VEG_NONE),
            };

            map.set_elevation(x, y, base_elev as u8);
            map.set_biome(x, y, biome);
            map.set_water(x, y, water);
            map.set_fertility(x, y, fertility);
            map.set_salinity(x, y, salinity);
            map.set_vegetation(x, y, veg);

            // Scatter minor ancient ruin landmarks inside AncientRuinField
            if biome == BIOME_ANCIENT_RUIN_FIELD && (detail_n % 173) == 0 {
                map.set_structure(x, y, STRUCT_RUIN_SITE);
            }
        }
    }

    // 2. Carve 3 meandering rivers downhill from northern highland springs to southern coast
    let mut river_dist = vec![255u8; (MAP_W as usize) * (MAP_H as usize)];
    let mut bfs_queue: VecDeque<(u16, u16)> = VecDeque::new();

    let river_specs: [(i32, i32, i32, u64); 3] = [
        (46 + ((hash2d(seed, 1, 1, 0x5100) % 14) as i32), 14, 62, 0x5101),
        (118 + ((hash2d(seed, 2, 2, 0x5200) % 24) as i32), 12, 128, 0x5202),
        (192 + ((hash2d(seed, 3, 3, 0x5300) % 22) as i32), 16, 178, 0x5303),
    ];

    for &(start_x, start_y, target_south_x, rsalt) in &river_specs {
        let mut rx = start_x.clamp(16, MAP_W_I32 - 17);
        let mut ry = start_y.clamp(8, 32);

        while ry < MAP_H_I32 {
            // River width grows from 2 tiles near headwaters to 3 tiles in lower valleys
            let half_lo: i32 = -1;
            let half_hi: i32 = if ry > 84 { 1 } else { 0 };
            for dx in half_lo..=half_hi {
                let tx = (rx + dx).clamp(1, MAP_W_I32 - 2) as u16;
                let ty = ry as u16;
                let cur_e = map.get_elevation(tx, ty);
                map.set_biome(tx, ty, BIOME_RIVER_WATER);
                map.set_water(tx, ty, 245);
                map.set_elevation(tx, ty, cur_e.min(48));
                map.set_salinity(tx, ty, map.get_salinity(tx, ty).min(18));
                map.set_vegetation(tx, ty, VEG_NONE);
                map.set_structure(tx, ty, STRUCT_NONE);

                let flat_i = (ty as usize) * (MAP_W as usize) + (tx as usize);
                if river_dist[flat_i] != 0 {
                    river_dist[flat_i] = 0;
                    bfs_queue.push_back((tx, ty));
                }
            }

            // Choose next lateral meander step using downhill slope + gentle noise curve
            let n = value_noise_2d(seed, rx, ry, 24, rsalt) as i32; // 0..1024
            let drift_toward_mouth = if rx < target_south_x - 16 {
                1
            } else if rx > target_south_x + 16 {
                -1
            } else {
                0
            };
            let elev_left = map.get_elevation((rx - 2).clamp(2, MAP_W_I32 - 3) as u16, (ry + 1).min(MAP_H_I32 - 1) as u16) as i32;
            let elev_right = map.get_elevation((rx + 2).clamp(2, MAP_W_I32 - 3) as u16, (ry + 1).min(MAP_H_I32 - 1) as u16) as i32;
            let slope_bias = if elev_left + 8 < elev_right {
                -1
            } else if elev_right + 8 < elev_left {
                1
            } else {
                0
            };

            let step_x = if n < 340 {
                -1
            } else if n > 684 {
                1
            } else {
                drift_toward_mouth + slope_bias
            }
            .clamp(-1, 1);

            rx = (rx + step_x).clamp(12, MAP_W_I32 - 13);
            ry += 1;
        }
    }

    // Multi-source BFS up to distance 7 from river tiles to enrich riverbanks
    while let Some((x, y)) = bfs_queue.pop_front() {
        let d = river_dist[(y as usize) * (MAP_W as usize) + (x as usize)];
        if d >= 7 {
            continue;
        }
        let nd = d + 1;
        let neighbors = [
            (x.wrapping_sub(1), y, x > 0),
            (x + 1, y, x + 1 < MAP_W),
            (x, y.wrapping_sub(1), y > 0),
            (x, y + 1, y + 1 < MAP_H),
        ];
        for (nx, ny, ok) in neighbors {
            if !ok {
                continue;
            }
            let ni = (ny as usize) * (MAP_W as usize) + (nx as usize);
            if nd < river_dist[ni] {
                river_dist[ni] = nd;
                bfs_queue.push_back((nx, ny));
            }
        }
    }

    for y in 0..MAP_H {
        for x in 0..MAP_W {
            let d = river_dist[(y as usize) * (MAP_W as usize) + (x as usize)];
            if d == 0 || d > 7 {
                continue;
            }
            let b = map.get_biome(x, y);
            if b == BIOME_RIVER_WATER {
                continue;
            }
            let boost_w = (8 - d).saturating_mul(13);
            let boost_f = (8 - d).saturating_mul(11);
            let drop_s = (8 - d).saturating_mul(5);
            let w = map.get_water(x, y).saturating_add(boost_w).min(228);
            let f = map.get_fertility(x, y).saturating_add(boost_f).min(242);
            let s = map.get_salinity(x, y).saturating_sub(drop_s).max(8);
            map.set_water(x, y, w);
            map.set_fertility(x, y, f);
            map.set_salinity(x, y, s);

            if d <= 3 && y < 214 && (b == BIOME_GRASSLAND_PASTURE || b == BIOME_ARID_OIL_BASIN) {
                map.set_biome(x, y, BIOME_ALLUVIAL_PLAIN);
                if map.get_vegetation(x, y) == VEG_NONE {
                    map.set_vegetation(x, y, if d == 1 { VEG_SALT_REED } else { VEG_WILD_GRASS });
                }
            } else if d == 1 && map.get_vegetation(x, y) == VEG_NONE {
                map.set_vegetation(x, y, VEG_SALT_REED);
            }
        }
    }

    // 3. Stamp 32 asymmetric quadrant & central-wilderness geological ResourceSeams
    let mut seams: Vec<ResourceSeam> = Vec::with_capacity(SEAM_SPECS.len());
    for (idx, spec) in SEAM_SPECS.iter().enumerate() {
        let mut chosen: Option<(u16, u16)> = None;
        let box_w = spec.x1.saturating_sub(spec.x0).max(1);
        let box_h = spec.y1.saturating_sub(spec.y0).max(1);

        // Pass 1: primary biome inside quadrant box, well-spaced from same deposit kind
        // Pass 2: alt biome inside quadrant box
        // Pass 3: any non-water tile inside quadrant box
        for pass in 0..3u8 {
            for attempt in 0..120u64 {
                let h = splitmix64(
                    seed ^ ((idx as u64).wrapping_mul(0x9E37_79B9))
                        ^ ((pass as u64) << 40)
                        ^ attempt.wrapping_mul(0xBF58_476D),
                );
                let cx = spec.x0 + ((h & 0xFFFF) as u16 % box_w);
                let cy = spec.y0 + (((h >> 16) & 0xFFFF) as u16 % box_h);
                let b = map.get_biome(cx, cy);
                if b == BIOME_RIVER_WATER {
                    continue;
                }
                let biome_ok = match pass {
                    0 => b == spec.primary_biome,
                    1 => b == spec.primary_biome || b == spec.alt_biome,
                    _ => true,
                };
                if !biome_ok {
                    continue;
                }
                let min_dist_sq: i32 = match pass {
                    0 => 12 * 12,
                    1 => 8 * 8,
                    _ => 4 * 4,
                };
                let other_min_sq: i32 = if pass < 2 { 6 * 6 } else { 3 * 3 };
                let too_close = seams.iter().any(|prev| {
                    let dx = prev.x as i32 - cx as i32;
                    let dy = prev.y as i32 - cy as i32;
                    let d2 = dx * dx + dy * dy;
                    if prev.kind == spec.kind {
                        d2 < min_dist_sq
                    } else {
                        d2 < other_min_sq
                    }
                });
                if too_close {
                    continue;
                }
                chosen = Some((cx, cy));
                break;
            }
            if chosen.is_some() {
                break;
            }
        }

        let Some((sx, sy)) = chosen else {
            continue;
        };

        // Grow coherent multi-tile vein via deterministic walk clamped within its quadrant box
        let mut wx = sx as i32;
        let mut wy = sy as i32;
        let mut stamped_tiles: u16 = 0;
        let mut richness_total: u32 = 0;

        for step in 0..(spec.target_tiles as u64 * 4) {
            if stamped_tiles >= spec.target_tiles {
                break;
            }
            let tx = wx.clamp(spec.x0 as i32, spec.x1 as i32) as u16;
            let ty = wy.clamp(spec.y0 as i32, spec.y1 as i32) as u16;
            if map.get_biome(tx, ty) != BIOME_RIVER_WATER
                && map.get_deposit_kind(tx, ty) == DEPOSIT_NONE
            {
                let dist = ((tx as i32 - sx as i32).abs() + (ty as i32 - sy as i32).abs()).min(8);
                let h = splitmix64(seed ^ (idx as u64) ^ step.wrapping_mul(0x517C_C1B7));
                let rich = clamp_u8_i32(238 - dist * 13 - ((h & 0x1F) as i32));
                map.set_deposit_kind(tx, ty, spec.kind);
                map.set_deposit_richness(tx, ty, rich.max(105));
                stamped_tiles += 1;
                richness_total += rich.max(105) as u32;
            }
            let dir_h = splitmix64(seed ^ ((idx as u64) << 16) ^ step.wrapping_mul(0x94D0_49BB));
            if step % 5 == 4 {
                wx = sx as i32 + ((dir_h % 3) as i32 - 1);
                wy = sy as i32 + (((dir_h >> 4) % 3) as i32 - 1);
            } else {
                match dir_h & 3 {
                    0 => wx += 1,
                    1 => wx -= 1,
                    2 => wy += 1,
                    _ => wy -= 1,
                }
            }
        }

        if stamped_tiles > 0 {
            if spec.kind == DEPOSIT_ANCIENT_SALVAGE && map.get_biome(sx, sy) != BIOME_RIVER_WATER {
                map.set_structure(sx, sy, STRUCT_RUIN_SITE);
            }
            seams.push(ResourceSeam {
                id: (idx + 1) as u32,
                name: spec.name.to_string(),
                kind: spec.kind,
                x: sx,
                y: sy,
                tiles: stamped_tiles,
                richness_total: richness_total.saturating_mul(3),
                nearest_region: None,
                claimed_by_actor: None,
                claimed_region: None,
                deep_prospects: 0,
            });
        }
    }

    // 4. Place each Region's SettlementAnchor at isolated 4-corner anchors (with central frontier wilds)
    let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
    let mut sovereign_set: BTreeSet<ActorId> = BTreeSet::new();
    for a in world.graph.actors.values() {
        if a.active && a.actor_kind == ActorKind::Sovereign {
            sovereign_set.insert(a.id);
        }
    }
    for &owner in world.graph.region_controller.values() {
        if let Some(aid) = owner {
            sovereign_set.insert(aid);
        }
    }
    let sovereign_actors: Vec<ActorId> = sovereign_set.into_iter().collect();

    let (mut min_rx, mut max_rx) = (i32::MAX, i32::MIN);
    let (mut min_ry, mut max_ry) = (i32::MAX, i32::MIN);
    for &rid in &region_ids {
        let (rx, ry) = world.graph.regions[&rid].coords;
        min_rx = min_rx.min(rx);
        max_rx = max_rx.max(rx);
        min_ry = min_ry.min(ry);
        max_ry = max_ry.max(ry);
    }
    let span_x = (max_rx - min_rx).max(1);
    let span_y = (max_ry - min_ry).max(1);

    // Precompute deterministic preferred coordinates:
    // - When >= 2 sovereigns exist, isolate each sovereign in its own corner quadrant:
    //   Actor 0 -> NW (44, 44), Actor 1 -> NE (212, 44), Actor 2 -> SW (44, 212), Actor 3 -> SE (212, 212),
    //   extra sovereigns around perimeter; unclaimed frontier regions cluster in central wilds around (128, 128).
    let mut pref_by_region: BTreeMap<RegionId, (i32, i32)> = BTreeMap::new();
    if sovereign_actors.len() >= 2 {
        const CORNER_ANCHORS: [(i32, i32); 8] = [
            (44, 44),
            (212, 44),
            (44, 212),
            (212, 212),
            (128, 36),
            (128, 220),
            (36, 128),
            (220, 128),
        ];
        for (a_idx, &aid) in sovereign_actors.iter().enumerate() {
            let (ax, ay) = CORNER_ANCHORS[a_idx % CORNER_ANCHORS.len()];
            let sx_dir: i32 = if ax < 128 { 1 } else { -1 };
            let sy_dir: i32 = if ay < 128 { 1 } else { -1 };
            let offsets: [(i32, i32); 6] = [
                (0, 0),
                (sx_dir * 36, -sy_dir * 6),
                (-sx_dir * 6, sy_dir * 36),
                (sx_dir * 36, sy_dir * 36),
                (sx_dir * 68, 0),
                (0, sy_dir * 68),
            ];
            let cap_rid = world.graph.actor_capital_region(aid);
            let mut owned = world.graph.actor_regions(aid);
            owned.sort_by_key(|&rid| (if Some(rid) == cap_rid { 0u8 } else { 1u8 }, rid));
            for (t_idx, rid) in owned.into_iter().enumerate() {
                let (ox, oy) = offsets[t_idx % offsets.len()];
                pref_by_region.insert(
                    rid,
                    ((ax + ox).clamp(28, 228), (ay + oy).clamp(28, 228)),
                );
            }
        }
        const FRONTIER_SPOTS: [(i32, i32); 8] = [
            (108, 108),
            (148, 108),
            (108, 148),
            (148, 148),
            (128, 84),
            (128, 172),
            (84, 128),
            (172, 128),
        ];
        let mut f_idx = 0usize;
        for &rid in &region_ids {
            if !pref_by_region.contains_key(&rid) {
                let (fx, fy) = FRONTIER_SPOTS[f_idx % FRONTIER_SPOTS.len()];
                pref_by_region.insert(rid, (fx, fy));
                f_idx += 1;
            }
        }
    } else {
        for &rid in &region_ids {
            let reg = &world.graph.regions[&rid];
            let pref_x = 34 + ((reg.coords.0 - min_rx) * 188) / span_x;
            let pref_y = 34 + ((reg.coords.1 - min_ry) * 182) / span_y;
            pref_by_region.insert(rid, (pref_x, pref_y));
        }
    }

    let mut settlements: Vec<SettlementAnchor> = Vec::with_capacity(region_ids.len());
    for (r_idx, &rid) in region_ids.iter().enumerate() {
        let reg = &world.graph.regions[&rid];
        let (pref_x, pref_y) = pref_by_region.get(&rid).copied().unwrap_or((128, 128));

        let mut best_pos: Option<(u16, u16)> = None;
        let mut best_score = i32::MIN;

        // First try strict >= 32 tile spacing, then relax gracefully only for very dense maps (>20 regions)
        for min_spacing in [32i32, 26i32, 18i32] {
            let min_sp_sq = min_spacing * min_spacing;
            for gy in (24..=232).step_by(4) {
                for gx in (24..=232).step_by(4) {
                    if map.get_biome(gx as u16, gy as u16) == BIOME_RIVER_WATER {
                        continue;
                    }
                    // Keep 3x3 town core dry
                    let mut pad_dry = true;
                    for dy in -1..=1i32 {
                        for dx in -1..=1i32 {
                            if map.get_biome((gx + dx) as u16, (gy + dy) as u16) == BIOME_RIVER_WATER {
                                pad_dry = false;
                                break;
                            }
                        }
                        if !pad_dry {
                            break;
                        }
                    }
                    if !pad_dry {
                        continue;
                    }

                    let too_close = settlements.iter().any(|s| {
                        let dx = s.x as i32 - gx;
                        let dy = s.y as i32 - gy;
                        dx * dx + dy * dy < min_sp_sq
                    });
                    if too_close {
                        continue;
                    }

                    let b = map.get_biome(gx as u16, gy as u16);
                    let dist_pref = (gx - pref_x).abs() + (gy - pref_y).abs();
                    let biome_bonus = settlement_biome_affinity(&reg.biome_tag, b) / 2;
                    let fert_bonus = (map.get_fertility(gx as u16, gy as u16) as i32) / 10;
                    let river_bonus = match river_dist[(gy as usize) * (MAP_W as usize) + (gx as usize)] {
                        3..=6 => 16,
                        7 => 8,
                        _ => 0,
                    };
                    let tie_break = ((hash2d(seed, gx, gy, 0x7000 ^ (r_idx as u64)) & 7) as i32) - 3;
                    let score = biome_bonus + fert_bonus + river_bonus - dist_pref * 4 + tie_break;
                    if score > best_score {
                        best_score = score;
                        best_pos = Some((gx as u16, gy as u16));
                    }
                }
            }
            if best_pos.is_some() {
                break;
            }
        }

        let (sx, sy) = best_pos.unwrap_or((
            pref_x.clamp(24, 232) as u16,
            pref_y.clamp(24, 232) as u16,
        ));
        let biome = map.get_biome(sx, sy);
        let controller_actor = world.graph.region_controller.get(&rid).copied().flatten();
        settlements.push(SettlementAnchor {
            region_id: rid,
            name: reg.name.clone(),
            x: sx,
            y: sy,
            radius: 14,
            biome,
            controller_actor,
        });
    }

    // Link each ResourceSeam to its nearest settlement
    for seam in &mut seams {
        seam.nearest_region = settlements
            .iter()
            .min_by_key(|s| {
                let dx = s.x as i32 - seam.x as i32;
                let dy = s.y as i32 - seam.y as i32;
                dx * dx + dy * dy
            })
            .map(|s| s.region_id);
    }

    // 5. Paint organic Voronoi territory zones (`controller_region` + `owner_actor`)
    if !settlements.is_empty() {
        for y in 0..MAP_H {
            for x in 0..MAP_W {
                let wobble = ((value_noise_2d(seed, x as i32, y as i32, 16, 0x8100) as i32) - 512) / 128; // -4..+4
                let mut best_idx = 0usize;
                let mut best_d2 = i32::MAX;
                for (idx, s) in settlements.iter().enumerate() {
                    let dx = x as i32 - s.x as i32;
                    let dy = y as i32 - s.y as i32;
                    let d2 = dx * dx + dy * dy;
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best_idx = idx;
                    }
                }
                let max_r = (32 + wobble).max(20);
                if best_d2 <= max_r * max_r {
                    let anchor = &settlements[best_idx];
                    map.set_controller_region(x, y, anchor.region_id.0 as u16);
                    let owner = anchor.controller_actor.map(|a| a.0 as u16).unwrap_or(0);
                    map.set_owner_actor(x, y, owner);
                }
            }
        }
    }

    // 6. Stamp each settlement's living town footprint directly onto the 256x256 map
    //    and collect productive workplaces (strictly specialized to real seams within 44 tiles).
    let mut stamped_workplaces: Vec<(
        RegionId,
        String,
        Option<ActorId>,
        WorkplaceKind,
        Option<String>,
        Option<String>,
        u16,
        u16,
    )> = Vec::new();
    for anchor in &settlements {
        let town_wps = stamp_settlement_footprint(&mut map, world, anchor, &seams);
        for (kind, custom_name, custom_output, wx, wy) in town_wps {
            stamped_workplaces.push((
                anchor.region_id,
                anchor.name.clone(),
                anchor.controller_actor,
                kind,
                custom_name,
                custom_output,
                wx,
                wy,
            ));
        }
    }

    // 7. Trace ONLY intra-faction home-corner RoadCorridors at Tick 0 (no pre-built inter-faction roads!).
    world.built_corridors.clear();
    let mut corridors: Vec<RoadCorridor> = Vec::new();
    for route in world.graph.routes.values() {
        let Some(a) = settlements.iter().find(|s| s.region_id == route.from_region) else {
            continue;
        };
        let Some(b) = settlements.iter().find(|s| s.region_id == route.to_region) else {
            continue;
        };
        if a.controller_actor.is_none() || a.controller_actor != b.controller_actor {
            continue;
        }
        let corr = stamp_road_corridor_between(
            &mut map,
            seed ^ route.id.0.wrapping_mul(0xA11C_E001),
            route.from_region,
            (a.x, a.y),
            route.to_region,
            (b.x, b.y),
            route.route_kind,
        );
        corridors.push(corr);
        world.built_corridors.insert((route.from_region, route.to_region));
        world.built_corridors.insert((route.to_region, route.from_region));
    }
    // Guarantee every multi-town faction has its home-corner towns connected at Tick 0
    for &aid in &sovereign_actors {
        let owned_anchors: Vec<(RegionId, u16, u16)> = settlements
            .iter()
            .filter(|s| s.controller_actor == Some(aid))
            .map(|s| (s.region_id, s.x, s.y))
            .collect();
        if owned_anchors.len() >= 2 {
            let (home_rid, hx, hy) = owned_anchors[0];
            for &(other_rid, ox, oy) in &owned_anchors[1..] {
                if !world.built_corridors.contains(&(home_rid, other_rid)) {
                    let corr = stamp_road_corridor_between(
                        &mut map,
                        seed ^ home_rid.0.wrapping_mul(0xA11C_E001) ^ other_rid.0,
                        home_rid,
                        (hx, hy),
                        other_rid,
                        (ox, oy),
                        RouteKind::Road,
                    );
                    corridors.push(corr);
                    world.built_corridors.insert((home_rid, other_rid));
                    world.built_corridors.insert((other_rid, home_rid));
                }
            }
        }
    }

    // 8. Place 28 living LivestockHerds (12 DraftOxen, 10 WoolGoats, 6 MarshWaterfowl)
    let mut herds: Vec<LivestockHerd> = Vec::with_capacity(28);
    let herd_plan: [(u8, usize); 3] = [
        (HERD_DRAFT_OXEN, 12),
        (HERD_WOOL_GOATS, 10),
        (HERD_MARSH_WATERFOWL, 6),
    ];
    let mut next_herd_id = 1u32;

    for &(species, count_target) in &herd_plan {
        for slot in 0..count_target {
            let mut placed: Option<(u16, u16)> = None;
            for pass in 0..2u8 {
                for attempt in 0..80u64 {
                    let h = splitmix64(
                        seed ^ 0xBEEF_0000
                            ^ ((species as u64) << 24)
                            ^ ((slot as u64) << 12)
                            ^ ((pass as u64) << 40)
                            ^ attempt.wrapping_mul(0x94D0_49BB),
                    );
                    let hx = 10 + ((h & 0xFFFF) as u16 % (MAP_W - 20));
                    let hy = 10 + (((h >> 16) & 0xFFFF) as u16 % (MAP_H - 20));
                    let b = map.get_biome(hx, hy);
                    let st = map.get_structure(hx, hy);
                    if st != STRUCT_NONE && st != STRUCT_PASTURE_PEN {
                        continue;
                    }
                    let biome_ok = match (species, pass) {
                        (HERD_DRAFT_OXEN, 0) => {
                            b == BIOME_ALLUVIAL_PLAIN || b == BIOME_GRASSLAND_PASTURE
                        }
                        (HERD_WOOL_GOATS, 0) => {
                            b == BIOME_GRASSLAND_PASTURE || b == BIOME_HIGHLAND_STONE
                        }
                        (HERD_MARSH_WATERFOWL, 0) => {
                            b == BIOME_COASTAL_MARSH
                                || (b != BIOME_RIVER_WATER
                                    && river_dist[(hy as usize) * (MAP_W as usize) + (hx as usize)] <= 2)
                        }
                        _ => b != BIOME_RIVER_WATER,
                    };
                    if !biome_ok {
                        continue;
                    }
                    let crowded = herds.iter().any(|prev| {
                        let dx = prev.home_x as i32 - hx as i32;
                        let dy = prev.home_y as i32 - hy as i32;
                        dx * dx + dy * dy < 10 * 10
                    });
                    if crowded && pass == 0 {
                        continue;
                    }
                    placed = Some((hx, hy));
                    break;
                }
                if placed.is_some() {
                    break;
                }
            }

            let Some((hx, hy)) = placed else {
                continue;
            };
            let h_cnt = splitmix64(seed ^ (next_herd_id as u64).wrapping_mul(0xC001_D00D));
            let count = 12 + ((h_cnt % 27) as u16); // 12..=38

            let owner_u16 = map.get_owner_actor(hx, hy);
            let domesticated_by = if owner_u16 != 0 {
                Some(EntityId(owner_u16 as u64))
            } else {
                settlements
                    .iter()
                    .find(|s| {
                        let dx = s.x as i32 - hx as i32;
                        let dy = s.y as i32 - hy as i32;
                        dx * dx + dy * dy <= 22 * 22 && s.controller_actor.is_some()
                    })
                    .and_then(|s| s.controller_actor)
            };

            herds.push(LivestockHerd {
                id: next_herd_id,
                species,
                x: hx as f32,
                y: hy as f32,
                count,
                home_x: hx,
                home_y: hy,
                domesticated_by,
            });
            next_herd_id += 1;
        }
    }

    map.settlements = settlements;
    map.seams = seams;
    map.herds = herds;
    map.corridors = corridors;

    // Clear initial dirty flags after generation so runtime changes are tracked cleanly
    for ch in &mut map.chunks {
        ch.dirty = false;
    }

    world.worldmap = map;

    // 8b. Seed strictly asymmetric local RegionInventories from actual nearby seams/biomes/herds
    //     (zero thin-air foreign strategic materials!).
    world.region_inventories.clear();
    world.commodity_markets.clear();
    world.trade_convoys.clear();
    world.clearing_houses.clear();
    world.futures_contracts.clear();
    world.minting_ledger.clear();
    world.global_conservation = ConservationCounters::default();

    for anchor in &world.worldmap.settlements {
        let ax = anchor.x as i32;
        let ay = anchor.y as i32;
        let mut has_iron = false;
        let mut has_coal = false;
        let mut has_copper = false;
        let mut has_oil = false;
        let mut has_salvage = false;
        let mut has_clay = false;
        let mut has_stone = false;
        let mut has_salt = false;

        for seam in &world.worldmap.seams {
            let dx = seam.x as i32 - ax;
            let dy = seam.y as i32 - ay;
            if dx * dx + dy * dy <= 44 * 44 {
                match seam.kind {
                    DEPOSIT_IRON_ORE => has_iron = true,
                    DEPOSIT_COAL_SEAM => has_coal = true,
                    DEPOSIT_COPPER_ORE => has_copper = true,
                    DEPOSIT_CRUDE_OIL_SEEP => has_oil = true,
                    DEPOSIT_ANCIENT_SALVAGE => has_salvage = true,
                    DEPOSIT_CLAY => has_clay = true,
                    DEPOSIT_LIMESTONE | DEPOSIT_SILICA_SAND => has_stone = true,
                    DEPOSIT_BRINE_SALT => has_salt = true,
                    _ => {}
                }
            }
        }

        let mut has_timber = false;
        let x0 = (ax - 24).clamp(0, MAP_W_I32 - 1);
        let x1 = (ax + 24).clamp(0, MAP_W_I32 - 1);
        let y0 = (ay - 24).clamp(0, MAP_H_I32 - 1);
        let y1 = (ay + 24).clamp(0, MAP_H_I32 - 1);
        let mut ty = y0;
        while ty <= y1 {
            let mut tx = x0;
            while tx <= x1 {
                let ux = tx as u16;
                let uy = ty as u16;
                let b = world.worldmap.get_biome(ux, uy);
                let v = world.worldmap.get_vegetation(ux, uy);
                if b == BIOME_HARDWOOD_FOREST
                    || b == BIOME_ALLUVIAL_PLAIN
                    || v == VEG_HARDWOOD_TIMBER
                {
                    has_timber = true;
                }
                if b == BIOME_HIGHLAND_STONE {
                    has_stone = true;
                }
                tx += 2;
            }
            ty += 2;
        }

        let has_herds = world.worldmap.herds.iter().any(|h| {
            let dx = h.x as i32 - ax;
            let dy = h.y as i32 - ay;
            dx * dx + dy * dy <= 36 * 36
        });

        let mut inv = RegionInventory::default();
        inv.add(CommodityKind::Grain, 24);
        inv.add(CommodityKind::Bread, 12);
        inv.add(CommodityKind::Tools, 10);
        inv.add(CommodityKind::Salt, if has_salt { 14 } else { 10 });
        if has_timber {
            inv.add(CommodityKind::Timber, 18);
        }
        if has_herds {
            inv.add(CommodityKind::Livestock, 8);
        }
        if has_iron {
            inv.add(CommodityKind::IronOre, 14);
        }
        if has_coal {
            inv.add(CommodityKind::Coal, 14);
        }
        if has_copper {
            inv.add(CommodityKind::CopperOre, 14);
        }
        if has_oil {
            inv.add(CommodityKind::CrudeOil, 14);
        }
        if has_salvage {
            inv.add(CommodityKind::SalvageAlloy, 8);
        }
        if has_clay {
            inv.add(CommodityKind::Clay, 12);
        }
        if has_stone {
            inv.add(CommodityKind::Stone, 14);
        }
        world.region_inventories.insert(anchor.region_id, inv);
    }

    // 9. Populate world.workplaces from stamped settlement buildings
    let mut next_wp_id = 1u32;
    for (region_id, town_name, owner_actor, kind, custom_name, custom_output, wx, wy) in
        stamped_workplaces
    {
        let primary_skill_id = world
            .skill_registry
            .find_by_code(kind.primary_skill_code())
            .map(|s| s.id)
            .unwrap_or(1);
        let (input_opt, default_output_str) = kind.io_recipe();
        let output_item = custom_output.unwrap_or_else(|| default_output_str.to_string());
        let wp_name = custom_name.unwrap_or_else(|| format!("{town_name} {}", kind.label()));
        let max_workers: u8 = match kind {
            WorkplaceKind::FarmPlot => 7,
            WorkplaceKind::Bakery
            | WorkplaceKind::Foundry
            | WorkplaceKind::Workshop
            | WorkplaceKind::Apothecary
            | WorkplaceKind::MineShaft
            | WorkplaceKind::Bazaar => 6,
            _ => 5,
        };
        let wage_offer: u16 = match kind {
            WorkplaceKind::Foundry | WorkplaceKind::Apothecary | WorkplaceKind::ScribeHall => 16,
            WorkplaceKind::Bakery | WorkplaceKind::Workshop | WorkplaceKind::MineShaft => 15,
            _ => 14,
        };
        let inv_ref = world.region_inventories.get(&region_id);
        let init_input_stock = input_opt
            .and_then(CommodityKind::parse)
            .and_then(|c| inv_ref.map(|inv| inv.get(c).min(80)))
            .unwrap_or(0);
        let init_output_stock = CommodityKind::parse(&output_item)
            .and_then(|c| inv_ref.map(|inv| inv.get(c).min(200)))
            .unwrap_or(if input_opt.is_none() { 8 } else { 0 });
        world.workplaces.push(Workplace {
            id: next_wp_id,
            name: wp_name,
            kind,
            region_id,
            x: wx,
            y: wy,
            owner_actor,
            primary_skill_id,
            max_workers,
            worker_ids: Vec::new(),
            wage_offer,
            input_item: input_opt.map(|s| s.to_string()),
            input_stock: init_input_stock,
            output_item,
            output_stock: init_output_stock,
            output_per_shift: 0,
            total_produced: 0,
            active_tech_name: None,
            recent_log: Vec::new(),
        });
        next_wp_id += 1;
    }

    // 10. Seed citizen aptitudes, home world coords, initial workplaces, practiced skills & titles
    seed_uninitialized_citizens(world);

    // 11. Initialize Fog of First Contact: each sovereign starts knowing ONLY its own regions & itself.
    world.known_regions_by_actor.clear();
    world.known_actors_by_actor.clear();
    world.scout_parties.clear();
    world.first_contacts.clear();
    for &aid in &sovereign_actors {
        let own_regs: BTreeSet<RegionId> = world.graph.actor_regions(aid).into_iter().collect();
        world.known_regions_by_actor.insert(aid, own_regs);
        let mut self_set = BTreeSet::new();
        self_set.insert(aid);
        world.known_actors_by_actor.insert(aid, self_set);
    }
}

/// Trace and stamp a 4-connected road/canal corridor with river bridges directly onto `map`.
pub fn stamp_road_corridor_between(
    map: &mut ContiguousWorldMap,
    bend_seed: u64,
    from_region: RegionId,
    from_xy: (u16, u16),
    to_region: RegionId,
    to_xy: (u16, u16),
    route_kind: RouteKind,
) -> RoadCorridor {
    let mid_x = (from_xy.0 as i32 + to_xy.0 as i32) / 2;
    let mid_y = (from_xy.1 as i32 + to_xy.1 as i32) / 2;
    let dx = to_xy.0 as i32 - from_xy.0 as i32;
    let dy = to_xy.1 as i32 - from_xy.1 as i32;
    let h = splitmix64(bend_seed);
    let bend = ((h % 13) as i32) - 6; // -6..+6 tiles lateral curve
    let (px, py) = if dx.abs() >= dy.abs() {
        (mid_x, (mid_y + bend).clamp(10, MAP_H_I32 - 11))
    } else {
        ((mid_x + bend).clamp(10, MAP_W_I32 - 11), mid_y)
    };

    let mut full_path: Vec<(u16, u16)> = Vec::new();
    trace_4connected(from_xy, (px as u16, py as u16), &mut full_path);
    trace_4connected((px as u16, py as u16), to_xy, &mut full_path);
    full_path.dedup();

    let mut waypoints: Vec<(u16, u16)> = Vec::new();
    let total_len = full_path.len();
    for (i, &(tx, ty)) in full_path.iter().enumerate() {
        let cur_s = map.get_structure(tx, ty);
        let cur_b = map.get_biome(tx, ty);
        let is_bridge = if cur_b == BIOME_RIVER_WATER {
            map.set_structure(tx, ty, STRUCT_BRIDGE);
            true
        } else {
            if !is_protected_civic_building(cur_s) {
                let near_town = i < 8 || i + 8 >= total_len;
                let road_struct = match route_kind {
                    RouteKind::Canal if cur_s != STRUCT_PAVED_ROAD && cur_s != STRUCT_BRIDGE => {
                        STRUCT_CANAL
                    }
                    RouteKind::Road => STRUCT_PAVED_ROAD,
                    _ if near_town => STRUCT_PAVED_ROAD,
                    _ => STRUCT_DIRT_PATH,
                };
                if cur_s == STRUCT_NONE || cur_s == STRUCT_DIRT_PATH {
                    map.set_structure(tx, ty, road_struct);
                }
            }
            false
        };

        if i == 0 || i + 1 == total_len || i % 6 == 0 || is_bridge {
            if waypoints.last().copied() != Some((tx, ty)) {
                waypoints.push((tx, ty));
            }
        }
    }

    RoadCorridor {
        from_region,
        to_region,
        tiles: waypoints,
        length: total_len.min(u16::MAX as usize) as u16,
    }
}

/// Stamp a new `RoadCorridor` between two settlements on `map` and record it in `map.corridors`.
pub fn stamp_road_corridor(
    map: &mut ContiguousWorldMap,
    bend_seed: u64,
    from_region: RegionId,
    to_region: RegionId,
    route_kind: RouteKind,
) -> Option<RoadCorridor> {
    let from_xy = map.settlement_anchor(from_region).map(|s| (s.x, s.y))?;
    let to_xy = map.settlement_anchor(to_region).map(|s| (s.x, s.y))?;
    let corr = stamp_road_corridor_between(
        map,
        bend_seed,
        from_region,
        from_xy,
        to_region,
        to_xy,
        route_kind,
    );
    map.corridors.push(corr.clone());
    Some(corr)
}

fn settlement_biome_affinity(biome_tag: &str, tile_biome: u8) -> i32 {
    match biome_tag {
        "sluice_valley" => match tile_biome {
            BIOME_ALLUVIAL_PLAIN => 42,
            BIOME_HARDWOOD_FOREST => 26,
            BIOME_GRASSLAND_PASTURE => 16,
            _ => 0,
        },
        "spore_fen" => match tile_biome {
            BIOME_COASTAL_MARSH => 38,
            BIOME_HARDWOOD_FOREST => 28,
            BIOME_ALLUVIAL_PLAIN => 20,
            _ => 0,
        },
        "alkali_steppe" => match tile_biome {
            BIOME_GRASSLAND_PASTURE => 40,
            BIOME_HIGHLAND_STONE => 26,
            BIOME_ALLUVIAL_PLAIN => 16,
            _ => 0,
        },
        "dried_sea" | "glass_badlands" => match tile_biome {
            BIOME_ARID_OIL_BASIN => 40,
            BIOME_ANCIENT_RUIN_FIELD => 34,
            BIOME_GRASSLAND_PASTURE => 14,
            _ => 0,
        },
        _ => 10,
    }
}

fn is_protected_civic_building(s: u8) -> bool {
    matches!(
        s,
        STRUCT_SETTLEMENT_HALL
            | STRUCT_BAZAAR
            | STRUCT_GRANARY
            | STRUCT_WORKSHOP
            | STRUCT_KILN
            | STRUCT_WELL_PUMP
            | STRUCT_HOUSE
            | STRUCT_MINE_SHAFT
            | STRUCT_QUARRY_PIT
            | STRUCT_SAWMILL
            | STRUCT_OIL_DERRICK
            | STRUCT_RUIN_SITE
            | STRUCT_BAKERY
            | STRUCT_APOTHECARY
            | STRUCT_FOUNDRY
            | STRUCT_SCRIBE_HALL
    )
}

#[allow(clippy::too_many_arguments)]
fn place_extractor_tile(
    map: &mut ContiguousWorldMap,
    sx: i32,
    sy: i32,
    reg_u16: u16,
    owner_u16: u16,
    prefer_deposit: Option<u8>,
    prefer_forest: bool,
    struct_code: u8,
) -> Option<(u16, u16)> {
    // Pass 0: prefer matching deposit or forest tile within radius 14
    // Pass 1: fallback to any clear dry outskirts tile within radius 14
    let passes = if prefer_deposit.is_some() || prefer_forest {
        2u8
    } else {
        1u8
    };
    for pass in 0..passes {
        for r in 4..=14i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let tx = sx + dx;
                    let ty = sy + dy;
                    if !(4..MAP_W_I32 - 4).contains(&tx) || !(4..MAP_H_I32 - 4).contains(&ty) {
                        continue;
                    }
                    let ux = tx as u16;
                    let uy = ty as u16;
                    if map.get_biome(ux, uy) == BIOME_RIVER_WATER
                        || map.get_structure(ux, uy) != STRUCT_NONE
                    {
                        continue;
                    }
                    if pass == 0 {
                        if let Some(dk) = prefer_deposit {
                            if map.get_deposit_kind(ux, uy) != dk {
                                continue;
                            }
                        } else if prefer_forest
                            && map.get_vegetation(ux, uy) != VEG_HARDWOOD_TIMBER
                            && map.get_biome(ux, uy) != BIOME_HARDWOOD_FOREST
                        {
                            continue;
                        }
                    }
                    map.set_structure(ux, uy, struct_code);
                    map.set_controller_region(ux, uy, reg_u16);
                    map.set_owner_actor(ux, uy, owner_u16);
                    return Some((ux, uy));
                }
            }
        }
    }
    None
}

fn stamp_settlement_footprint(
    map: &mut ContiguousWorldMap,
    world: &WorldState,
    anchor: &SettlementAnchor,
    seams: &[ResourceSeam],
) -> Vec<(WorkplaceKind, Option<String>, Option<String>, u16, u16)> {
    let sx = anchor.x as i32;
    let sy = anchor.y as i32;
    let owner_u16 = anchor.controller_actor.map(|a| a.0 as u16).unwrap_or(0);
    let reg_u16 = anchor.region_id.0 as u16;
    let mut workplaces: Vec<(WorkplaceKind, Option<String>, Option<String>, u16, u16)> =
        Vec::with_capacity(16);

    let set_town_tile = |map: &mut ContiguousWorldMap,
                         dx: i32,
                         dy: i32,
                         st: u8,
                         veg: Option<u8>|
     -> Option<(u16, u16)> {
        let tx = sx + dx;
        let ty = sy + dy;
        if !(2..MAP_W_I32 - 2).contains(&tx) || !(2..MAP_H_I32 - 2).contains(&ty) {
            return None;
        }
        let ux = tx as u16;
        let uy = ty as u16;
        if map.get_biome(ux, uy) == BIOME_RIVER_WATER {
            if st == STRUCT_PAVED_ROAD || st == STRUCT_DIRT_PATH {
                map.set_structure(ux, uy, STRUCT_BRIDGE);
            }
            return None;
        }
        map.set_structure(ux, uy, st);
        map.set_controller_region(ux, uy, reg_u16);
        map.set_owner_actor(ux, uy, owner_u16);
        if let Some(v) = veg {
            map.set_vegetation(ux, uy, v);
        }
        Some((ux, uy))
    };

    // Center Hall
    set_town_tile(map, 0, 0, STRUCT_SETTLEMENT_HALL, Some(VEG_NONE));

    // Paved cross-streets
    for d in -5..=5i32 {
        if d != 0 {
            set_town_tile(map, d, 0, STRUCT_PAVED_ROAD, Some(VEG_NONE));
            set_town_tile(map, 0, d, STRUCT_PAVED_ROAD, Some(VEG_NONE));
        }
    }

    // Irrigation canal spur
    for dx in -4..=4i32 {
        if dx != 0 {
            set_town_tile(map, dx, 3, STRUCT_CANAL, Some(VEG_NONE));
            let ux = (sx + dx).clamp(2, MAP_W_I32 - 3) as u16;
            let uy = (sy + 3).clamp(2, MAP_H_I32 - 3) as u16;
            map.set_water(ux, uy, map.get_water(ux, uy).max(210));
        }
    }

    // Core civic & productive buildings
    set_town_tile(map, -1, -1, STRUCT_GRANARY, Some(VEG_NONE));
    for &(dx, dy, kind) in &[
        (1, 1, WorkplaceKind::Bazaar),
        (1, -1, WorkplaceKind::WellPump),
        (-1, 1, WorkplaceKind::Workshop),
        (2, -1, WorkplaceKind::Kiln),
        (-2, 1, WorkplaceKind::Bakery),
        (2, 1, WorkplaceKind::Apothecary),
        (3, -1, WorkplaceKind::Foundry),
        (-1, -2, WorkplaceKind::ScribeHall),
    ] {
        if let Some((ux, uy)) = set_town_tile(map, dx, dy, kind.structure_code(), Some(VEG_NONE)) {
            workplaces.push((kind, None, None, ux, uy));
        }
    }

    // Residential houses
    for &(dx, dy) in &[
        (-2, -1),
        (1, -2),
        (-2, -2),
        (2, 2),
        (-3, -1),
        (3, 1),
        (-3, 1),
        (3, 2),
        (-1, -3),
        (1, -3),
    ] {
        set_town_tile(map, dx, dy, STRUCT_HOUSE, Some(VEG_NONE));
    }

    // Surrounding farm plots & pasture pens
    let mut farm_wp: Option<(u16, u16)> = None;
    for &(dx, dy) in &[
        (-2, 2),
        (-3, 2),
        (-1, 2),
        (1, 2),
        (-3, 4),
        (-2, 4),
        (2, 4),
        (3, 4),
    ] {
        if let Some((ux, uy)) = set_town_tile(map, dx, dy, STRUCT_FARM_PLOT, Some(VEG_GRAIN_CROP)) {
            if farm_wp.is_none() {
                farm_wp = Some((ux, uy));
            }
            map.set_fertility(ux, uy, map.get_fertility(ux, uy).max(165));
        }
    }
    if let Some((ux, uy)) = farm_wp {
        workplaces.push((WorkplaceKind::FarmPlot, None, None, ux, uy));
    }

    let mut pasture_wp: Option<(u16, u16)> = None;
    for &(dx, dy) in &[(-4, -2), (-4, -3), (4, -2), (4, -3)] {
        if let Some((ux, uy)) = set_town_tile(map, dx, dy, STRUCT_PASTURE_PEN, Some(VEG_WILD_GRASS))
        {
            if pasture_wp.is_none() {
                pasture_wp = Some((ux, uy));
            }
        }
    }
    if let Some((ux, uy)) = pasture_wp {
        workplaces.push((WorkplaceKind::PasturePen, None, None, ux, uy));
    }

    // Ruin site if region has a pre-collapse Ruin in EntityGraph
    if let Some(reg) = world.graph.regions.get(&anchor.region_id) {
        let has_ruin = reg.site_ids.iter().any(|sid| {
            world
                .graph
                .sites
                .get(sid)
                .map(|s| s.site_kind == SiteKind::Ruin)
                .unwrap_or(false)
        });
        if has_ruin {
            set_town_tile(map, 5, -4, STRUCT_RUIN_SITE, Some(VEG_NONE));
        }
    }

    // Specialize resource extractors strictly to ACTUAL geological seams within 44 tiles!
    // Never stamp an Iron Mine in a corner lacking an iron seam.
    let mut has_iron = false;
    let mut has_coal = false;
    let mut has_copper = false;
    let mut has_oil = false;
    let mut has_salvage = false;
    let mut has_clay = false;
    let mut has_limestone = false;
    let mut has_silica = false;
    let mut has_salt = false;

    for seam in seams {
        let dx = seam.x as i32 - sx;
        let dy = seam.y as i32 - sy;
        if dx * dx + dy * dy <= 44 * 44 {
            match seam.kind {
                DEPOSIT_IRON_ORE => has_iron = true,
                DEPOSIT_COAL_SEAM => has_coal = true,
                DEPOSIT_COPPER_ORE => has_copper = true,
                DEPOSIT_CRUDE_OIL_SEEP => has_oil = true,
                DEPOSIT_ANCIENT_SALVAGE => has_salvage = true,
                DEPOSIT_CLAY => has_clay = true,
                DEPOSIT_LIMESTONE => has_limestone = true,
                DEPOSIT_SILICA_SAND => has_silica = true,
                DEPOSIT_BRINE_SALT => has_salt = true,
                _ => {}
            }
        }
    }

    let town = &anchor.name;
    if has_iron {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_IRON_ORE),
            false,
            STRUCT_MINE_SHAFT,
        ) {
            workplaces.push((
                WorkplaceKind::MineShaft,
                Some(format!("{town} Iron Mine")),
                Some("iron_ore".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_coal {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_COAL_SEAM),
            false,
            STRUCT_MINE_SHAFT,
        ) {
            workplaces.push((
                WorkplaceKind::MineShaft,
                Some(format!("{town} Coal Colliery")),
                Some("coal".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_copper {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_COPPER_ORE),
            false,
            STRUCT_MINE_SHAFT,
        ) {
            workplaces.push((
                WorkplaceKind::MineShaft,
                Some(format!("{town} Copper Mine")),
                Some("copper_ore".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_oil {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_CRUDE_OIL_SEEP),
            false,
            STRUCT_OIL_DERRICK,
        ) {
            workplaces.push((
                WorkplaceKind::OilDerrick,
                Some(format!("{town} Oil Derrick")),
                Some("crude_oil".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_salvage {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_ANCIENT_SALVAGE),
            false,
            STRUCT_QUARRY_PIT,
        ) {
            workplaces.push((
                WorkplaceKind::QuarryPit,
                Some(format!("{town} Salvage Yard")),
                Some("salvage_alloy".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_clay {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_CLAY),
            false,
            STRUCT_QUARRY_PIT,
        ) {
            workplaces.push((
                WorkplaceKind::QuarryPit,
                Some(format!("{town} Clay Pit")),
                Some("clay".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_limestone || has_silica {
        let pref = if has_limestone {
            Some(DEPOSIT_LIMESTONE)
        } else {
            Some(DEPOSIT_SILICA_SAND)
        };
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            pref,
            false,
            STRUCT_QUARRY_PIT,
        ) {
            workplaces.push((
                WorkplaceKind::QuarryPit,
                Some(format!("{town} Stone Quarry")),
                Some("stone".to_string()),
                ux,
                uy,
            ));
        }
    }
    if has_salt {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            Some(DEPOSIT_BRINE_SALT),
            false,
            STRUCT_QUARRY_PIT,
        ) {
            workplaces.push((
                WorkplaceKind::QuarryPit,
                Some(format!("{town} Salt Pan")),
                Some("salt".to_string()),
                ux,
                uy,
            ));
        }
    }

    // Stamp a Sawmill ONLY if hardwood forest tiles exist within 24 tiles
    let mut has_nearby_forest = false;
    let fx0 = (sx - 24).clamp(0, MAP_W_I32 - 1);
    let fx1 = (sx + 24).clamp(0, MAP_W_I32 - 1);
    let fy0 = (sy - 24).clamp(0, MAP_H_I32 - 1);
    let fy1 = (sy + 24).clamp(0, MAP_H_I32 - 1);
    'forest_scan: for fy in (fy0..=fy1).step_by(2) {
        for fx in (fx0..=fx1).step_by(2) {
            let ux = fx as u16;
            let uy = fy as u16;
            if map.get_biome(ux, uy) == BIOME_HARDWOOD_FOREST
                || map.get_vegetation(ux, uy) == VEG_HARDWOOD_TIMBER
            {
                has_nearby_forest = true;
                break 'forest_scan;
            }
        }
    }
    if has_nearby_forest {
        if let Some((ux, uy)) = place_extractor_tile(
            map,
            sx,
            sy,
            reg_u16,
            owner_u16,
            None,
            true,
            STRUCT_SAWMILL,
        ) {
            workplaces.push((WorkplaceKind::Sawmill, None, None, ux, uy));
        }
    }

    workplaces
}

fn role_preferred_workplace_kinds(role: HumanRole) -> &'static [WorkplaceKind] {
    match role {
        HumanRole::Farmer => &[WorkplaceKind::FarmPlot, WorkplaceKind::PasturePen],
        HumanRole::Baker => &[WorkplaceKind::Bakery, WorkplaceKind::FarmPlot],
        HumanRole::WaterBearer => &[WorkplaceKind::WellPump, WorkplaceKind::FarmPlot],
        HumanRole::Stonecutter => &[
            WorkplaceKind::MineShaft,
            WorkplaceKind::QuarryPit,
            WorkplaceKind::Foundry,
        ],
        HumanRole::Builder => &[
            WorkplaceKind::Workshop,
            WorkplaceKind::Kiln,
            WorkplaceKind::Sawmill,
            WorkplaceKind::Foundry,
        ],
        HumanRole::SporeForager => &[
            WorkplaceKind::Apothecary,
            WorkplaceKind::PasturePen,
            WorkplaceKind::Sawmill,
        ],
        HumanRole::Scribe => &[WorkplaceKind::ScribeHall, WorkplaceKind::Bazaar],
        HumanRole::Healer => &[WorkplaceKind::Apothecary, WorkplaceKind::WellPump],
        HumanRole::Trader => &[WorkplaceKind::Bazaar, WorkplaceKind::Bakery],
        HumanRole::Guard => &[
            WorkplaceKind::Foundry,
            WorkplaceKind::MineShaft,
            WorkplaceKind::OilDerrick,
        ],
        HumanRole::Elder => &[WorkplaceKind::ScribeHall, WorkplaceKind::Bazaar],
    }
}

/// Recompute `practitioners` counts in `world.skill_registry` across all living citizens.
pub fn recompute_skill_practitioners(world: &mut WorldState) {
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    for p in &world.people {
        if !p.alive {
            continue;
        }
        for &(sid, lvl) in &p.skills {
            if lvl > 0 {
                *counts.entry(sid).or_insert(0) += 1;
            }
        }
    }
    for s in &mut world.skill_registry.skills {
        s.practitioners = counts.get(&s.id).copied().unwrap_or(0);
    }
}

/// Deterministically seed aptitudes, worldmap home coordinates, workplaces, practiced skills,
/// and emergent titles for any living citizen not yet placed on the 256x256 worldmap.
pub fn seed_uninitialized_citizens(world: &mut WorldState) {
    if !world.worldmap.is_initialized() {
        return;
    }
    if world.skill_registry.skills.is_empty() {
        world.skill_registry.seed_base_crafts();
    }

    // Collect house coordinates around each settlement anchor
    let mut houses_by_region: BTreeMap<RegionId, Vec<(u16, u16)>> = BTreeMap::new();
    let mut anchor_by_region: BTreeMap<RegionId, (u16, u16)> = BTreeMap::new();
    for anchor in &world.worldmap.settlements {
        anchor_by_region.insert(anchor.region_id, (anchor.x, anchor.y));
        let mut tiles: Vec<(u16, u16)> = Vec::new();
        for dy in -4..=4i32 {
            for dx in -4..=4i32 {
                let tx = anchor.x as i32 + dx;
                let ty = anchor.y as i32 + dy;
                if !(0..MAP_W_I32).contains(&tx) || !(0..MAP_H_I32).contains(&ty) {
                    continue;
                }
                let ux = tx as u16;
                let uy = ty as u16;
                if world.worldmap.get_structure(ux, uy) == STRUCT_HOUSE {
                    tiles.push((ux, uy));
                }
            }
        }
        if tiles.is_empty() {
            tiles.push((anchor.x, anchor.y));
        }
        houses_by_region.insert(anchor.region_id, tiles);
    }

    // Index workplaces per region
    let mut wps_by_region: BTreeMap<RegionId, Vec<usize>> = BTreeMap::new();
    for (idx, wp) in world.workplaces.iter().enumerate() {
        wps_by_region.entry(wp.region_id).or_default().push(idx);
    }

    let skill_ids: Vec<u32> = world.skill_registry.skills.iter().map(|s| s.id).collect();
    let seed = world.seed;

    for p in &mut world.people {
        if !p.alive {
            continue;
        }
        if p.home_wx != 0 || p.home_wy != 0 {
            continue;
        }

        let h = splitmix64(
            seed ^ (p.id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xA971_70DE,
        );
        p.aptitudes = Aptitudes {
            strength: 30 + ((h & 0xFF) as u8 % 59),
            dexterity: 30 + (((h >> 8) & 0xFF) as u8 % 59),
            wit: 30 + (((h >> 16) & 0xFF) as u8 % 59),
            attunement: 30 + (((h >> 24) & 0xFF) as u8 % 59),
            presence: 30 + (((h >> 32) & 0xFF) as u8 % 59),
        };

        let (hx, hy) = houses_by_region
            .get(&p.region_id)
            .and_then(|list| list.get((p.household_id as usize) % list.len()).copied())
            .or_else(|| anchor_by_region.get(&p.region_id).copied())
            .unwrap_or((128, 128));
        p.home_wx = hx;
        p.home_wy = hy;
        p.world_x = hx as f32;
        p.world_y = hy as f32;

        // Assign an initial workplace in this settlement (matching role preference first, then best aptitude fit)
        let mut assigned_wp_idx: Option<usize> = None;
        if let Some(region_wps) = wps_by_region.get(&p.region_id) {
            let prefs = role_preferred_workplace_kinds(p.role);
            for &pref_kind in prefs {
                if let Some(&widx) = region_wps.iter().find(|&&wi| {
                    let wp = &world.workplaces[wi];
                    wp.kind == pref_kind && wp.worker_ids.len() < wp.max_workers as usize
                }) {
                    assigned_wp_idx = Some(widx);
                    break;
                }
            }
            if assigned_wp_idx.is_none() {
                let mut best_widx: Option<usize> = None;
                let mut best_score: u32 = 0;
                for &wi in region_wps {
                    let wp = &world.workplaces[wi];
                    if wp.worker_ids.len() >= wp.max_workers as usize {
                        continue;
                    }
                    let apt_idx = world
                        .skill_registry
                        .get(wp.primary_skill_id)
                        .map(|s| s.primary_aptitude)
                        .unwrap_or(APT_WIT);
                    let apt = p.aptitudes.get(apt_idx) as u32;
                    let open_bonus = (wp.max_workers as u32).saturating_sub(wp.worker_ids.len() as u32) * 8;
                    let sc = apt + open_bonus;
                    if sc > best_score {
                        best_score = sc;
                        best_widx = Some(wi);
                    }
                }
                assigned_wp_idx = best_widx;
            }
        }

        let primary_skill_id = if let Some(widx) = assigned_wp_idx {
            let wp = &mut world.workplaces[widx];
            if !wp.worker_ids.contains(&p.id) {
                wp.worker_ids.push(p.id);
            }
            p.workplace_id = Some(wp.id);
            p.activity_label = format!("{} at {}", wp.kind.work_verb(), wp.name);
            wp.primary_skill_id
        } else {
            p.workplace_id = None;
            p.activity_label = "Resting at household".to_string();
            let fallback_code = role_preferred_workplace_kinds(p.role)[0].primary_skill_code();
            world
                .skill_registry
                .find_by_code(fallback_code)
                .map(|s| s.id)
                .unwrap_or_else(|| skill_ids.first().copied().unwrap_or(1))
        };

        // Seed 1-3 practiced skills
        let primary_apt = world
            .skill_registry
            .get(primary_skill_id)
            .map(|s| s.primary_aptitude)
            .unwrap_or(APT_WIT);
        let base_lvl = (((p.skill as u16) + (p.aptitudes.get(primary_apt) as u16)) / 2)
            .clamp(18, 38) as u8;
        p.set_skill_level(primary_skill_id, base_lvl);

        if !skill_ids.is_empty() {
            let extra_count = 1 + ((h >> 40) % 2) as usize; // 1 or 2 extra skills (total 2-3)
            for k in 0..extra_count {
                let sidx = ((h >> (44 + k * 6)) as usize) % skill_ids.len();
                let sid = skill_ids[sidx];
                if sid != primary_skill_id && p.skill_level(sid) == 0 {
                    let lvl = 10 + (((h >> (48 + k * 4)) as u8) % 22);
                    p.set_skill_level(sid, lvl);
                }
            }
        }

        if let Some(def) = world.skill_registry.get(primary_skill_id) {
            p.emergent_title = emergent_rank_title(p.skill_level(primary_skill_id), &def.title_noun);
        } else if let Some((top_sid, top_lvl)) = p.top_skill() {
            if let Some(def) = world.skill_registry.get(top_sid) {
                p.emergent_title = emergent_rank_title(top_lvl, &def.title_noun);
            }
        }
    }

    recompute_skill_practitioners(world);
}

/// Trace a 4-connected path from `start` to `goal`, appending each visited tile to `out`.
fn trace_4connected(start: (u16, u16), goal: (u16, u16), out: &mut Vec<(u16, u16)>) {
    let mut x = start.0 as i32;
    let mut y = start.1 as i32;
    let gx = goal.0 as i32;
    let gy = goal.1 as i32;
    let dx = (gx - x).abs();
    let dy = (gy - y).abs();
    let sx = if x < gx { 1 } else { -1 };
    let sy = if y < gy { 1 } else { -1 };
    let mut err = dx - dy;

    out.push((x as u16, y as u16));
    let max_steps = (dx + dy + 4) as usize;
    for _ in 0..max_steps {
        if x == gx && y == gy {
            break;
        }
        let e2 = err * 2;
        // Step one axis at a time so the road is strictly 4-connected (no diagonal gaps over rivers)
        if y == gy || (e2 > -dy && x != gx) {
            err -= dy;
            x += sx;
        } else {
            err += dx;
            y += sy;
        }
        out.push((x.clamp(0, MAP_W_I32 - 1) as u16, y.clamp(0, MAP_H_I32 - 1) as u16));
    }
}
