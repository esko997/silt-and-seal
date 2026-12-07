use crate::world::WorldState;
use protocol::*;
use std::collections::VecDeque;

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
}

const SEAM_SPECS: &[SeamSpec] = &[
    // Highland iron, copper, coal, limestone (NW & NE ridges)
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Rediron Ridge", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 18 },
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Rustvein Crag", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 15 },
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Ferric Escarpment", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_IRON_ORE, name: "Slag-Iron Spur", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 13 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Verdigris Cut", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 15 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Malachite Ledge", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_COPPER_ORE, name: "Greenwire Vein", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 12 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Blackseam Hollow", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 20 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Anthracite Shelf", primary_biome: BIOME_HARDWOOD_FOREST, alt_biome: BIOME_HIGHLAND_STONE, target_tiles: 16 },
    SeamSpec { kind: DEPOSIT_COAL_SEAM, name: "Cinderbed Seam", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Chalkcliff Quarry", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 19 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Tufa Terrace", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_HIGHLAND_STONE, target_tiles: 16 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Whitekarst Shelf", primary_biome: BIOME_HIGHLAND_STONE, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_LIMESTONE, name: "Marlstone Ridge", primary_biome: BIOME_GRASSLAND_PASTURE, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 13 },
    // Alluvial & marsh clay
    SeamSpec { kind: DEPOSIT_CLAY, name: "Ochre Claybank", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 18 },
    SeamSpec { kind: DEPOSIT_CLAY, name: "Silt-Potter Flats", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_HARDWOOD_FOREST, target_tiles: 15 },
    SeamSpec { kind: DEPOSIT_CLAY, name: "Redmarl Bend", primary_biome: BIOME_ALLUVIAL_PLAIN, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_CLAY, name: "Kiln-Mud Reach", primary_biome: BIOME_COASTAL_MARSH, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 13 },
    // SE arid basin oil, salt, silica
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Pitchwell Basin", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 18 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Tar-Sump Flats", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 16 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Blackseep Sink", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_GRASSLAND_PASTURE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_CRUDE_OIL_SEEP, name: "Bitumen Arroyo", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 12 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Alkali Pan", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_COASTAL_MARSH, target_tiles: 17 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Saltcrust Sink", primary_biome: BIOME_COASTAL_MARSH, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 15 },
    SeamSpec { kind: DEPOSIT_BRINE_SALT, name: "Brine-Glass Flat", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 12 },
    SeamSpec { kind: DEPOSIT_SILICA_SAND, name: "Vitrified Dune", primary_biome: BIOME_ARID_OIL_BASIN, alt_biome: BIOME_ANCIENT_RUIN_FIELD, target_tiles: 16 },
    SeamSpec { kind: DEPOSIT_SILICA_SAND, name: "Quartz-Blow Reach", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 14 },
    // Ancient far-future salvage ruins
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Glass-Slag Vault", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ARID_OIL_BASIN, target_tiles: 16 },
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Rebar-Spire Field", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_HIGHLAND_STONE, target_tiles: 14 },
    SeamSpec { kind: DEPOSIT_ANCIENT_SALVAGE, name: "Precursor Conduit", primary_biome: BIOME_ANCIENT_RUIN_FIELD, alt_biome: BIOME_ALLUVIAL_PLAIN, target_tiles: 13 },
];

/// Generate the contiguous 256x256 (16x16 chunk) Far-Future Living Earth world map deterministically.
pub fn generate_contiguous_worldmap(world: &mut WorldState) {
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

            // NW & NE highland massifs
            let nw_high = if xi < 108 && yi < 96 {
                let dx = (108 - xi).min(90);
                let dy = (96 - yi).min(80);
                ((dx * dy) / 72).min(115)
            } else {
                0
            };
            let ne_high = if xi > 144 && yi < 100 {
                let dx = (xi - 144).min(96);
                let dy = (100 - yi).min(84);
                ((dx * dy) / 74).min(118)
            } else {
                0
            };
            let north_ridge = if yi < 32 { (32 - yi) * 2 } else { 0 };

            // Southern coastal slope
            let coast_line = 216 + ((elev_n - 128) / 11);
            let south_drop = if yi > 188 { (yi - 188) * 2 } else { 0 };

            // Base elevation 15..248
            let base_elev = (72 + (elev_n - 128) / 2 + nw_high + ne_high + north_ridge - south_drop)
                .clamp(14, 246);

            // SE arid far-future basin factor
            let se_arid_score = if xi > 134 && yi > 106 && yi < coast_line {
                let dx = (xi - 134).min(100);
                let dy = (yi - 106).min(96);
                (dx + dy) / 2 + (128 - moist_n) / 2
            } else {
                0
            };

            let biome = if yi >= coast_line {
                BIOME_COASTAL_MARSH
            } else if base_elev >= 155 {
                BIOME_HIGHLAND_STONE
            } else if se_arid_score > 72 {
                if ruin_n > 158 {
                    BIOME_ANCIENT_RUIN_FIELD
                } else {
                    BIOME_ARID_OIL_BASIN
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
        (52 + ((hash2d(seed, 1, 1, 0x5100) % 20) as i32), 14, 74, 0x5101),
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

    // 3. Stamp 30 clustered geological ResourceSeams matching biomes
    let mut seams: Vec<ResourceSeam> = Vec::with_capacity(SEAM_SPECS.len());
    for (idx, spec) in SEAM_SPECS.iter().enumerate() {
        let mut chosen: Option<(u16, u16)> = None;

        // Pass 1: primary biome, well-spaced from same deposit kind
        // Pass 2: alt biome
        // Pass 3: any non-water tile fallback
        for pass in 0..3u8 {
            for attempt in 0..90u64 {
                let h = splitmix64(
                    seed ^ ((idx as u64).wrapping_mul(0x9E37_79B9))
                        ^ ((pass as u64) << 40)
                        ^ attempt.wrapping_mul(0xBF58_476D),
                );
                let cx = 14 + ((h & 0xFFFF) as u16 % (MAP_W - 28));
                let cy = 14 + (((h >> 16) & 0xFFFF) as u16 % (MAP_H - 28));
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
                let min_dist_sq: i32 = if pass < 2 { 16 * 16 } else { 8 * 8 };
                let too_close = seams.iter().any(|prev| {
                    let dx = prev.x as i32 - cx as i32;
                    let dy = prev.y as i32 - cy as i32;
                    let d2 = dx * dx + dy * dy;
                    if prev.kind == spec.kind {
                        d2 < min_dist_sq
                    } else {
                        d2 < 7 * 7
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

        // Grow coherent multi-tile vein via deterministic walk
        let mut wx = sx as i32;
        let mut wy = sy as i32;
        let mut stamped_tiles: u16 = 0;
        let mut richness_total: u32 = 0;

        for step in 0..(spec.target_tiles as u64 * 4) {
            if stamped_tiles >= spec.target_tiles {
                break;
            }
            let tx = wx.clamp(4, MAP_W_I32 - 5) as u16;
            let ty = wy.clamp(4, MAP_H_I32 - 5) as u16;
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
            // Pull back to center occasionally so vein stays clustered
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
                richness_total,
                nearest_region: None,
            });
        }
    }

    // 4. Place each Region's SettlementAnchor at well-spaced dry coordinates (24..=232)
    let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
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

    let mut settlements: Vec<SettlementAnchor> = Vec::with_capacity(region_ids.len());
    for (r_idx, &rid) in region_ids.iter().enumerate() {
        let reg = &world.graph.regions[&rid];
        let pref_x = 34 + ((reg.coords.0 - min_rx) * 188) / span_x;
        let pref_y = 34 + ((reg.coords.1 - min_ry) * 182) / span_y;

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
                    let biome_bonus = settlement_biome_affinity(&reg.biome_tag, b);
                    let fert_bonus = (map.get_fertility(gx as u16, gy as u16) as i32) / 6;
                    let river_bonus = match river_dist[(gy as usize) * (MAP_W as usize) + (gx as usize)] {
                        3..=6 => 22,
                        7 => 10,
                        _ => 0,
                    };
                    let tie_break = ((hash2d(seed, gx, gy, 0x7000 ^ (r_idx as u64)) & 7) as i32) - 3;
                    let score = biome_bonus + fert_bonus + river_bonus - dist_pref * 2 + tie_break;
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
    for anchor in &settlements {
        stamp_settlement_footprint(&mut map, world, anchor);
    }

    // 7. Trace inter-city RoadCorridors for every Route (auto-placing Bridges over RiverWater!)
    let mut corridors: Vec<RoadCorridor> = Vec::with_capacity(world.graph.routes.len());
    for route in world.graph.routes.values() {
        let Some(a) = settlements.iter().find(|s| s.region_id == route.from_region) else {
            continue;
        };
        let Some(b) = settlements.iter().find(|s| s.region_id == route.to_region) else {
            continue;
        };

        // Compute gentle deterministic curved midpoint
        let mid_x = (a.x as i32 + b.x as i32) / 2;
        let mid_y = (a.y as i32 + b.y as i32) / 2;
        let dx = b.x as i32 - a.x as i32;
        let dy = b.y as i32 - a.y as i32;
        let h = splitmix64(seed ^ route.id.0.wrapping_mul(0xA11C_E001));
        let bend = ((h % 13) as i32) - 6; // -6..+6 tiles lateral curve
        let (px, py) = if dx.abs() >= dy.abs() {
            (mid_x, (mid_y + bend).clamp(10, MAP_H_I32 - 11))
        } else {
            ((mid_x + bend).clamp(10, MAP_W_I32 - 11), mid_y)
        };

        let mut full_path: Vec<(u16, u16)> = Vec::new();
        trace_4connected((a.x, a.y), (px as u16, py as u16), &mut full_path);
        trace_4connected((px as u16, py as u16), (b.x, b.y), &mut full_path);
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
                    let road_struct = match route.route_kind {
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

        corridors.push(RoadCorridor {
            from_region: route.from_region,
            to_region: route.to_region,
            tiles: waypoints,
            length: total_len.min(u16::MAX as usize) as u16,
        });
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
    )
}

fn stamp_settlement_footprint(
    map: &mut ContiguousWorldMap,
    world: &WorldState,
    anchor: &SettlementAnchor,
) {
    let sx = anchor.x as i32;
    let sy = anchor.y as i32;
    let owner_u16 = anchor.controller_actor.map(|a| a.0 as u16).unwrap_or(0);
    let reg_u16 = anchor.region_id.0 as u16;

    let set_town_tile = |map: &mut ContiguousWorldMap, dx: i32, dy: i32, st: u8, veg: Option<u8>| {
        let tx = sx + dx;
        let ty = sy + dy;
        if !(2..MAP_W_I32 - 2).contains(&tx) || !(2..MAP_H_I32 - 2).contains(&ty) {
            return;
        }
        let ux = tx as u16;
        let uy = ty as u16;
        if map.get_biome(ux, uy) == BIOME_RIVER_WATER {
            if st == STRUCT_PAVED_ROAD || st == STRUCT_DIRT_PATH {
                map.set_structure(ux, uy, STRUCT_BRIDGE);
            }
            return;
        }
        map.set_structure(ux, uy, st);
        map.set_controller_region(ux, uy, reg_u16);
        map.set_owner_actor(ux, uy, owner_u16);
        if let Some(v) = veg {
            map.set_vegetation(ux, uy, v);
        }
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

    // Core civic structures
    set_town_tile(map, 1, 1, STRUCT_BAZAAR, Some(VEG_NONE));
    set_town_tile(map, -1, -1, STRUCT_GRANARY, Some(VEG_NONE));
    set_town_tile(map, 1, -1, STRUCT_WELL_PUMP, Some(VEG_NONE));
    set_town_tile(map, -1, 1, STRUCT_WORKSHOP, Some(VEG_NONE));
    set_town_tile(map, 2, -1, STRUCT_KILN, Some(VEG_NONE));

    // Residential houses
    for &(dx, dy) in &[
        (-2, -1),
        (-2, 1),
        (2, 1),
        (-1, -2),
        (1, -2),
        (-2, -2),
        (2, 2),
        (-3, -1),
        (3, 1),
    ] {
        set_town_tile(map, dx, dy, STRUCT_HOUSE, Some(VEG_NONE));
    }

    // Surrounding farm plots & pasture pens
    for &(dx, dy) in &[
        (-3, 2),
        (-2, 2),
        (-1, 2),
        (1, 2),
        (-3, 4),
        (-2, 4),
        (2, 4),
        (3, 4),
    ] {
        set_town_tile(map, dx, dy, STRUCT_FARM_PLOT, Some(VEG_GRAIN_CROP));
        let ux = (sx + dx).clamp(2, MAP_W_I32 - 3) as u16;
        let uy = (sy + dy).clamp(2, MAP_H_I32 - 3) as u16;
        if map.get_biome(ux, uy) != BIOME_RIVER_WATER {
            map.set_fertility(ux, uy, map.get_fertility(ux, uy).max(165));
        }
    }
    for &(dx, dy) in &[(-4, -2), (-4, -3), (4, -2), (4, -3)] {
        set_town_tile(map, dx, dy, STRUCT_PASTURE_PEN, Some(VEG_WILD_GRASS));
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

    // Stamp up to 2 resource-matched extractors within radius 14
    let mut placed_extractor = false;
    let mut placed_sawmill = false;
    let r_scan = 14i32;
    'outer: for r in 4..=r_scan {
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
                if map.get_biome(ux, uy) == BIOME_RIVER_WATER || map.get_structure(ux, uy) != STRUCT_NONE {
                    continue;
                }
                if !placed_extractor {
                    let dk = map.get_deposit_kind(ux, uy);
                    let ext = match dk {
                        DEPOSIT_CRUDE_OIL_SEEP => Some(STRUCT_OIL_DERRICK),
                        DEPOSIT_IRON_ORE | DEPOSIT_COPPER_ORE | DEPOSIT_COAL_SEAM => {
                            Some(STRUCT_MINE_SHAFT)
                        }
                        DEPOSIT_LIMESTONE | DEPOSIT_CLAY => Some(STRUCT_QUARRY_PIT),
                        _ => None,
                    };
                    if let Some(st) = ext {
                        map.set_structure(ux, uy, st);
                        map.set_controller_region(ux, uy, reg_u16);
                        map.set_owner_actor(ux, uy, owner_u16);
                        placed_extractor = true;
                        if placed_sawmill {
                            break 'outer;
                        }
                        continue;
                    }
                }
                if !placed_sawmill && map.get_vegetation(ux, uy) == VEG_HARDWOOD_TIMBER {
                    map.set_structure(ux, uy, STRUCT_SAWMILL);
                    map.set_controller_region(ux, uy, reg_u16);
                    map.set_owner_actor(ux, uy, owner_u16);
                    placed_sawmill = true;
                }
                if placed_extractor && placed_sawmill {
                    break 'outer;
                }
            }
        }
    }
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
