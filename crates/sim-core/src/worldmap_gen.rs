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

    // 1. Base multi-biome geography & sculpted far-future Earth heightfield
    for y in 0..MAP_H {
        let yi = y as i32;
        for x in 0..MAP_W {
            let xi = x as i32;
            let elev_n = fbm_2d(seed, xi, yi, 0x1001) as i32;
            let ridge_raw = fbm_2d(seed, xi * 2, yi * 2, 0x1441) as i32;
            let ridge_n = 128 - (ridge_raw - 128).abs(); // 0..=128 sharp mountain ridges
            let moist_n = fbm_2d(seed, xi, yi, 0x2002) as i32;
            let detail_n = hash2d(seed, xi, yi, 0x3003);
            let ruin_n = fbm_2d(seed, xi, yi, 0x4004) as i32;

            // Southern coastal slope (recedes slightly in SE arid basin so SE corner stays dry basin)
            let coast_base = if xi > 154 { 236 } else if xi < 96 { 228 } else { 216 };
            let coast_line = coast_base + ((elev_n - 128) / 14);

            // Base lowland/plain elevation (~38..100)
            let mut elev = 68 + ((elev_n - 128) * 3) / 10;

            // A. NE Ironspine Massif: twin dramatic mountain ridges (215..250) with carved highland basin around (212, 48)
            if xi > 142 && yi < 112 {
                let mx = ((xi - 142) * 100 / 18).clamp(0, 100);
                let my = ((112 - yi) * 100 / 18).clamp(0, 100);
                let ne_mask = (mx * my) / 100;

                // Twin crests: Northern Ironspine Crest & Southern Ironspine Spur
                let y_crest_n = 22 + (xi - 142) / 6;
                let y_crest_s = 84 - (xi - 142) / 10;
                let dn = (yi - y_crest_n).abs();
                let ds = (yi - y_crest_s).abs();
                let ridge_n_lift = if dn < 22 { ((22 - dn) * 112) / 22 } else { 0 };
                let ridge_s_lift = if ds < 20 { ((20 - ds) * 100) / 20 } else { 0 };
                let ne_lift = (ne_mask * (62 + ridge_n_lift.max(ridge_s_lift) + (ridge_n * 26) / 128)) / 100;
                elev += ne_lift;
            }
            if yi < 18 && xi > 128 {
                elev += (18 - yi) * 2;
            }

            // Carved defensible NE highland valley basin around (212, 48) (elev ~135..165)
            let ne_bdx = xi - 212;
            let ne_bdy = yi - 48;
            let ne_bd2 = ne_bdx * ne_bdx + ne_bdy * ne_bdy;
            if ne_bd2 < 22 * 22 {
                let basin_floor = (150 + (elev_n - 128) / 10).clamp(136, 164);
                let w = if ne_bd2 <= 10 * 10 {
                    256
                } else {
                    (((22 * 22 - ne_bd2) * 256) / (22 * 22 - 10 * 10)).clamp(0, 256)
                };
                elev = (elev * (256 - w) + basin_floor * w) / 256;
            }

            // B. Central Continental Escarpment & Mesas broken by 3 clean natural mountain passes (x ~ 66, 128, 188)
            let spine_y = 124 + (xi - 128) / 5;
            let spine_dist = (yi - spine_y).abs();
            let pass_dist = (xi - 66)
                .abs()
                .min((xi - 128).abs())
                .min((xi - 188).abs());
            if spine_dist < 22 && (10..=246).contains(&xi) {
                let crown = if spine_dist <= 8 {
                    100
                } else {
                    ((22 - spine_dist) * 100) / 14
                };
                let wall = if pass_dist <= 8 {
                    0
                } else if pass_dist < 16 {
                    ((pass_dist - 8) * 100) / 8
                } else {
                    100
                };
                if wall > 0 {
                    let mesa_target = (178 + (elev_n - 128) / 5 + (ridge_n - 64) / 3).clamp(155, 215);
                    let mw = (crown * wall * 256) / 10000;
                    let blended = (elev * (256 - mw) + mesa_target * mw) / 256;
                    elev = elev.max(blended);
                } else {
                    // Clean natural mountain pass floor (elev ~55..88)
                    let pass_floor = (70 + (elev_n - 128) / 10).clamp(55, 86);
                    let pw = (crown * 256) / 100;
                    elev = (elev * (256 - pw) + pass_floor * pw) / 256;
                }
            }

            // C. SW Timber Foothills: terraced rolling foothills (elev 75..140) sloping to river & coast
            if xi < 116 && yi > 144 && yi < coast_line {
                let sw_x = ((116 - xi) * 100 / 18).clamp(0, 100);
                let sw_y_top = ((yi - 144) * 100 / 14).clamp(0, 100);
                let sw_y_bot = ((coast_line - yi) * 100 / 20).clamp(0, 100);
                let sw_mask = (sw_x * sw_y_top.min(sw_y_bot)) / 100;
                let raw_fh = 106 + (elev_n - 128) / 5 + (ridge_n - 64) / 4;
                let terraced = ((raw_fh / 14) * 14 + (raw_fh % 14) / 3).clamp(76, 138);
                elev = (elev * (100 - sw_mask) + terraced * sw_mask) / 100;
            }

            // D. SE Sunken Oil & Salt Basin (elev 26..72) ringed on north/west perimeter by wind-carved rimrocks (135..178)
            let se_dx = xi - 208;
            let se_dy = yi - 198;
            let se_d2 = se_dx * se_dx + se_dy * se_dy;
            if xi > 158 && yi > 154 && yi < coast_line && se_d2 < 42 * 42 {
                let bw = if se_d2 <= 28 * 28 {
                    256
                } else {
                    (((42 * 42 - se_d2) * 256) / (42 * 42 - 28 * 28)).clamp(0, 256)
                };
                let sunken_floor = (46 + (elev_n - 128) / 7).clamp(26, 70);
                elev = (elev * (256 - bw) + sunken_floor * bw) / 256;
            }
            if se_d2 >= 38 * 38
                && se_d2 <= 56 * 56
                && xi <= 228
                && yi <= 218
                && (se_dx < 12 || se_dy < 12)
                && ((xi - 188).abs() > 8 || yi > 162)
            {
                let r_err = (se_d2 - 47 * 47).abs();
                if r_err < 760 {
                    let rw = ((760 - r_err) * 256) / 760;
                    let rim_target = (156 + (ridge_n - 64) / 3 + (elev_n - 128) / 10).clamp(136, 178);
                    let blended = (elev * (256 - rw) + rim_target * rw) / 256;
                    elev = elev.max(blended);
                }
            }

            // Coastal lowland drop
            if yi >= coast_line {
                elev = (18 + (elev_n % 14)).clamp(14, 34);
            } else if yi > 194 && xi <= 154 {
                elev -= ((yi - 194) * 3) / 2;
            }

            let base_elev = elev.clamp(14, 250);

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
            } else if base_elev >= 150 || (xi > 176 && yi < 84 && base_elev >= 132) {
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

    let river_specs: [(i32, i32, i32, i32, u64); 3] = [
        (56 + ((hash2d(seed, 1, 1, 0x5100) % 12) as i32), 14, 66, 62, 0x5101),
        (118 + ((hash2d(seed, 2, 2, 0x5200) % 20) as i32), 12, 128, 128, 0x5202),
        (184 + ((hash2d(seed, 3, 3, 0x5300) % 12) as i32), 16, 188, 180, 0x5303),
    ];

    for &(start_x, start_y, pass_x, target_south_x, rsalt) in &river_specs {
        let mut rx = start_x.clamp(16, MAP_W_I32 - 17);
        let mut ry = start_y.clamp(8, 32);

        while ry < MAP_H_I32 {
            // River width grows from 2 tiles near headwaters to 3 tiles in lower valleys
            let half_lo: i32 = -1;
            let half_hi: i32 = if ry > 84 { 1 } else { 0 };
            let channel_e = (42 - (ry * 26) / MAP_H_I32).clamp(16, 42) as u8;
            for dx in half_lo..=half_hi {
                let tx = (rx + dx).clamp(1, MAP_W_I32 - 2) as u16;
                let ty = ry as u16;
                let cur_e = map.get_elevation(tx, ty);
                map.set_biome(tx, ty, BIOME_RIVER_WATER);
                map.set_water(tx, ty, 245);
                map.set_elevation(tx, ty, cur_e.min(channel_e));
                map.set_salinity(tx, ty, map.get_salinity(tx, ty).min(18));
                map.set_vegetation(tx, ty, VEG_NONE);
                map.set_structure(tx, ty, STRUCT_NONE);

                let flat_i = (ty as usize) * (MAP_W as usize) + (tx as usize);
                if river_dist[flat_i] != 0 {
                    river_dist[flat_i] = 0;
                    bfs_queue.push_back((tx, ty));
                }
            }

            // Choose next lateral meander step using pass steering, downhill slope & gentle noise curve
            let n = value_noise_2d(seed, rx, ry, 24, rsalt) as i32; // 0..1024
            let (guide_x, guide_tol) = if (72..=152).contains(&ry) {
                (pass_x, 4)
            } else {
                (target_south_x, 16)
            };
            let drift_toward_mouth = if rx < guide_x - guide_tol {
                1
            } else if rx > guide_x + guide_tol {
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

            let step_x = if (88..=148).contains(&ry) && drift_toward_mouth != 0 {
                drift_toward_mouth
            } else if n < 340 {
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
            // Terrace a 4-6 tile canyon/valley apron sloping smoothly into the carved river channel
            if d <= 6 {
                let channel_ref = (42 - ((y as i32) * 26) / MAP_H_I32).clamp(16, 42);
                let cur_e = map.get_elevation(x, y) as i32;
                if cur_e > channel_ref {
                    let keep_pct: i32 = match d {
                        1 => 22,
                        2 => 38,
                        3 => 54,
                        4 => 70,
                        5 => 84,
                        _ => 93,
                    };
                    let terraced_e = channel_ref + ((cur_e - channel_ref) * keep_pct) / 100;
                    map.set_elevation(x, y, terraced_e.clamp(16, 250) as u8);
                }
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
    let span_x = max_rx.saturating_sub(min_rx).max(1);
    let span_y = max_ry.saturating_sub(min_ry).max(1);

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
                    if map.get_biome(gx as u16, gy as u16) == BIOME_RIVER_WATER
                        || map.get_elevation(gx as u16, gy as u16) > 220
                    {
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
            striking_until_tick: 0,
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

    // 12. Initialize per-region LandTenure by biome/corner and stamp initial home LandClaims.
    world.region_tenure.clear();
    world.land_claims.clear();
    world.border_disputes.clear();
    world.pioneer_convoys.clear();
    world.river_hydrology.clear();
    world.region_river_metrics.clear();
    world.transit_tolls_collected.clear();
    world.smuggling_incidents = 0;

    let mut next_claim_id = 1u32;
    for anchor in &world.worldmap.settlements {
        let tenure = default_tenure_for_location(anchor.biome, anchor.x, anchor.y);
        world.region_tenure.insert(anchor.region_id, tenure);
        if let Some(aid) = anchor.controller_actor {
            world.land_claims.push(LandClaim {
                id: next_claim_id,
                actor_id: aid,
                name: format!("{} Charter", anchor.name),
                x: anchor.x,
                y: anchor.y,
                radius: 18,
                claimed_tick: 0,
                is_contested: false,
                contested_by: None,
            });
            next_claim_id += 1;
        }
    }
}

fn default_tenure_for_location(biome: u8, x: u16, y: u16) -> LandTenure {
    match biome {
        BIOME_ALLUVIAL_PLAIN | BIOME_COASTAL_MARSH | BIOME_RIVER_WATER => LandTenure::Commons,
        BIOME_HIGHLAND_STONE => LandTenure::CrownLease,
        BIOME_HARDWOOD_FOREST => LandTenure::GuildCharter,
        BIOME_ARID_OIL_BASIN | BIOME_ANCIENT_RUIN_FIELD => LandTenure::Freehold,
        _ => match (x >= MAP_W / 2, y >= MAP_H / 2) {
            (false, false) => LandTenure::Commons,
            (true, false) => LandTenure::CrownLease,
            (false, true) => LandTenure::GuildCharter,
            (true, true) => LandTenure::Freehold,
        },
    }
}

/// Dynamically found a new frontier settlement (City, ForwardBase, or Boomtown) from a
/// physically arrived pioneer convoy with conserved materials and living settlers.
#[allow(clippy::too_many_arguments)]
pub fn found_dynamic_settlement(
    world: &mut WorldState,
    actor_id: ActorId,
    name: String,
    x: u16,
    y: u16,
    kind: PioneerKind,
    settler_ids: Vec<u32>,
    timber: u32,
    stone: u32,
    tools: u32,
    food: u32,
) -> RegionId {
    let map_initialized = world.worldmap.is_initialized();
    let map_w = if world.worldmap.width > 0 {
        world.worldmap.width
    } else {
        MAP_W
    };
    let map_h = if world.worldmap.height > 0 {
        world.worldmap.height
    } else {
        MAP_H
    };
    let max_x = map_w.saturating_sub(5).max(4);
    let max_y = map_h.saturating_sub(5).max(4);
    let mut sx = x.clamp(4, max_x);
    let mut sy = y.clamp(4, max_y);

    // Snap off river water onto the nearest dry tile if needed
    if map_initialized && world.worldmap.get_biome(sx, sy) == BIOME_RIVER_WATER {
        let mut snapped: Option<(u16, u16)> = None;
        'ring_search: for r in 1..=16i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs() != r && dy.abs() != r {
                        continue;
                    }
                    let nx = sx as i32 + dx;
                    let ny = sy as i32 + dy;
                    if nx < 4 || ny < 4 || nx > max_x as i32 || ny > max_y as i32 {
                        continue;
                    }
                    let ux = nx as u16;
                    let uy = ny as u16;
                    if world.worldmap.get_biome(ux, uy) != BIOME_RIVER_WATER {
                        snapped = Some((ux, uy));
                        break 'ring_search;
                    }
                }
            }
        }
        if let Some((fx, fy)) = snapped {
            sx = fx;
            sy = fy;
        }
    }

    let biome_u8 = if map_initialized {
        world.worldmap.get_biome(sx, sy)
    } else {
        BIOME_GRASSLAND_PASTURE
    };
    let tile_w = if map_initialized {
        world.worldmap.get_water(sx, sy)
    } else {
        110
    };
    let tile_f = if map_initialized {
        world.worldmap.get_fertility(sx, sy)
    } else {
        120
    };
    let tile_s = if map_initialized {
        world.worldmap.get_salinity(sx, sy)
    } else {
        35
    };
    let biome_tag = match biome_u8 {
        BIOME_ALLUVIAL_PLAIN => "sluice_valley",
        BIOME_COASTAL_MARSH => "spore_fen",
        BIOME_ARID_OIL_BASIN => "dried_sea",
        BIOME_ANCIENT_RUIN_FIELD => "glass_badlands",
        _ => "alkali_steppe",
    }
    .to_string();
    let basin_id = (((sx as u32 / 86) + (sy as u32 / 86)) % 3) + 1;

    let new_rid = world.graph.alloc_id();
    let site_id = world.graph.alloc_id();
    let archive_id = world.graph.alloc_id();
    let tick = world.tick;
    let settler_set: BTreeSet<u32> = settler_ids.into_iter().collect();

    let clean_name = if name.trim().is_empty() {
        format!("Frontier Hold {}", new_rid.0)
    } else {
        name.trim().to_string()
    };

    // 1. Register Region, Site, Archive, and administrative defaults in EntityGraph & WorldState
    world.graph.regions.insert(
        new_rid,
        crate::graph::Region {
            id: new_rid,
            name: clean_name.clone(),
            basin_id,
            biome_tag,
            coords: (sx as i32 * 2, sy as i32 * 2),
            site_ids: vec![site_id],
            scars: Vec::new(),
        },
    );
    world.graph.sites.insert(
        site_id,
        crate::graph::Site {
            id: site_id,
            region_id: new_rid,
            name: format!("{clean_name} Hold"),
            site_kind: SiteKind::Settlement,
            tier: 1,
            integrity: 0.90,
            biography: vec![ProvenanceEvent {
                tick,
                actor: Some(actor_id),
                action: "founded".into(),
                detail: format!("Founded as {} at ({sx},{sy})", kind.label()),
            }],
        },
    );
    let charter_key = format!("frontier_charter_{}", new_rid.0);
    let mut archive_entries = BTreeMap::new();
    archive_entries.insert(
        charter_key.clone(),
        ArchiveEntry {
            entry_id: charter_key,
            kind: EntryKind::Charter,
            tags: vec!["founding".into(), "frontier".into(), kind.code().into()],
            title: format!("Founding Charter of {clean_name}"),
            body: format!(
                "region={clean_name} kind={} coords=({sx},{sy}) founder={} settlers={}",
                kind.code(),
                actor_id,
                settler_set.len()
            ),
            authored_tick: tick,
            last_recopied_tick: tick,
            clarity: 1.0,
            provenance: EntryProvenance::Authored,
            biography: vec![ProvenanceEvent {
                tick,
                actor: Some(actor_id),
                action: "chartered".into(),
                detail: format!("Frontier charter inscribed at {clean_name}"),
            }],
        },
    );
    world.graph.archives.insert(
        archive_id,
        crate::graph::Archive {
            id: archive_id,
            site_id,
            region_id: new_rid,
            capacity_slots: 8,
            entries: archive_entries,
        },
    );
    world.graph.region_controller.insert(new_rid, Some(actor_id));
    world.graph.site_controller.insert(site_id, Some(actor_id));
    world.region_rations.insert(new_rid, 1.0);
    world.region_taxes.insert(new_rid, 0.20);
    world.region_literacy.insert(new_rid, 0.35);
    world.report_intervals.insert(new_rid, 12);

    let tenure = match kind {
        PioneerKind::ForwardBase => LandTenure::CrownLease,
        PioneerKind::Boomtown => LandTenure::Freehold,
        PioneerKind::City => world
            .graph
            .actor_capital_region(actor_id)
            .and_then(|cap_rid| world.region_tenure.get(&cap_rid).copied())
            .unwrap_or_else(|| default_tenure_for_location(biome_u8, sx, sy)),
    };
    world.region_tenure.insert(new_rid, tenure);
    world
        .markets
        .insert(site_id, SiteMarket::default_for(site_id, new_rid));

    // Seed the 5 regional Estates (matching LegendsGenerator::generate) so pops_v1, politics_v1,
    // and people_v1 operate normally on dynamically founded frontier settlements.
    for (e_idx, ek) in [
        EstateKind::WaterGuild,
        EstateKind::SporeClergy,
        EstateKind::IronLevy,
        EstateKind::Scribes,
        EstateKind::Peasantry,
    ]
    .into_iter()
    .enumerate()
    {
        let eid = world.graph.alloc_id();
        let eh = splitmix64(
            world.seed
                ^ new_rid.0.wrapping_mul(0x9E37_79B9)
                ^ ((e_idx as u64).wrapping_mul(0x517C_C1B7)),
        );
        let influence = 0.15 + ((eh & 0xFF) as f64 / 255.0) * 0.20;
        let loyalty = 0.55 + (((eh >> 8) & 0xFF) as f64 / 255.0) * 0.25;
        let wealth = 60 + (((eh >> 16) % 120) as i64);
        let unrest = 0.05 + (((eh >> 24) & 0xFF) as f64 / 255.0) * 0.17;
        world.graph.estates.insert(
            eid,
            crate::graph::Estate {
                id: eid,
                region_id: new_rid,
                estate_kind: ek,
                influence,
                loyalty,
                wealth,
                unrest,
            },
        );
    }

    // 2. Add SettlementAnchor, stamp frontier structures + radius-14 territory, and create LandClaim
    let anchor_radius: u8 = match kind {
        PioneerKind::City => 8,
        PioneerKind::ForwardBase | PioneerKind::Boomtown => 6,
    };
    world.worldmap.settlements.push(SettlementAnchor {
        region_id: new_rid,
        name: clean_name.clone(),
        x: sx,
        y: sy,
        radius: anchor_radius,
        biome: biome_u8,
        controller_actor: Some(actor_id),
    });

    let owner_u16 = actor_id.0 as u16;
    let reg_u16 = new_rid.0 as u16;
    let mut farm_pos = (sx, sy);
    let mut bazaar_pos = (sx, sy);
    let mut workshop_pos = (sx, sy);

    if map_initialized {
        // Claim initial radius-14 territory tiles (preserving rival towns outside core)
        for dy in -14..=14i32 {
            for dx in -14..=14i32 {
                let d2 = dx * dx + dy * dy;
                if d2 > 14 * 14 {
                    continue;
                }
                let tx = sx as i32 + dx;
                let ty = sy as i32 + dy;
                if tx < 0 || ty < 0 || tx >= map_w as i32 || ty >= map_h as i32 {
                    continue;
                }
                let ux = tx as u16;
                let uy = ty as u16;
                let cur_owner = world.worldmap.get_owner_actor(ux, uy);
                if cur_owner == 0 || cur_owner == owner_u16 || d2 <= 16 {
                    world.worldmap.set_owner_actor(ux, uy, owner_u16);
                    world.worldmap.set_controller_region(ux, uy, reg_u16);
                }
            }
        }

        let stamp_tile = |map: &mut ContiguousWorldMap,
                          dx: i32,
                          dy: i32,
                          st: u8,
                          veg: Option<u8>|
         -> Option<(u16, u16)> {
            let tx = sx as i32 + dx;
            let ty = sy as i32 + dy;
            if tx < 2 || ty < 2 || tx >= map_w as i32 - 2 || ty >= map_h as i32 - 2 {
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
            map.set_owner_actor(ux, uy, owner_u16);
            map.set_controller_region(ux, uy, reg_u16);
            if let Some(v) = veg {
                map.set_vegetation(ux, uy, v);
            }
            Some((ux, uy))
        };

        stamp_tile(&mut world.worldmap, 0, 0, STRUCT_SETTLEMENT_HALL, Some(VEG_NONE));
        for d in -2..=2i32 {
            if d != 0 {
                stamp_tile(&mut world.worldmap, d, 0, STRUCT_PAVED_ROAD, Some(VEG_NONE));
                stamp_tile(&mut world.worldmap, 0, d, STRUCT_PAVED_ROAD, Some(VEG_NONE));
            }
        }
        stamp_tile(&mut world.worldmap, -1, -1, STRUCT_GRANARY, Some(VEG_NONE));
        if let Some(pos) = stamp_tile(&mut world.worldmap, 1, 1, STRUCT_BAZAAR, Some(VEG_NONE)) {
            bazaar_pos = pos;
        }
        if let Some(pos) = stamp_tile(&mut world.worldmap, -1, 1, STRUCT_WORKSHOP, Some(VEG_NONE)) {
            workshop_pos = pos;
        }
        if kind == PioneerKind::ForwardBase {
            stamp_tile(&mut world.worldmap, 1, -1, STRUCT_BARRACKS, Some(VEG_NONE));
        } else {
            stamp_tile(&mut world.worldmap, 1, -1, STRUCT_HOUSE, Some(VEG_NONE));
        }
        stamp_tile(&mut world.worldmap, -2, -1, STRUCT_HOUSE, Some(VEG_NONE));
        stamp_tile(&mut world.worldmap, 2, -1, STRUCT_HOUSE, Some(VEG_NONE));

        let mut picked_farm = false;
        for &(fdx, fdy) in &[(-1, 2), (1, 2), (-2, 2), (2, 2)] {
            if let Some((fx, fy)) =
                stamp_tile(&mut world.worldmap, fdx, fdy, STRUCT_FARM_PLOT, Some(VEG_GRAIN_CROP))
            {
                let cur_f = world.worldmap.get_fertility(fx, fy);
                world.worldmap.set_fertility(fx, fy, cur_f.max(150));
                if !picked_farm {
                    farm_pos = (fx, fy);
                    picked_farm = true;
                }
            }
        }
    }

    let next_claim_id = world
        .land_claims
        .iter()
        .map(|c| c.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    world.land_claims.push(LandClaim {
        id: next_claim_id,
        actor_id,
        name: format!("{clean_name} Claim"),
        x: sx,
        y: sy,
        radius: 16,
        claimed_tick: tick,
        is_contested: false,
        contested_by: None,
    });

    // 3. Initialize 16x16 DistrictGrid and 32x32 BiosphereGrid for the new region
    let charter = match kind {
        PioneerKind::Boomtown => UrbanCharter::OrganicSprawl,
        PioneerKind::City | PioneerKind::ForwardBase => UrbanCharter::PlannedGrid,
    };
    let mut grid = DistrictGrid::new(new_rid, charter);
    grid.set_cell(DistrictCell::completed(
        7,
        7,
        DistrictTileKind::Hold,
        BuilderOrigin::SovereignDecree,
        None,
    ));
    for dx in 5..=9u8 {
        if dx != 7 {
            grid.set_cell(DistrictCell::completed(
                dx,
                7,
                DistrictTileKind::Road,
                BuilderOrigin::SovereignDecree,
                Some(Profession::Salvagers),
            ));
        }
    }
    for dy in 5..=9u8 {
        if dy != 7 {
            grid.set_cell(DistrictCell::completed(
                7,
                dy,
                DistrictTileKind::Road,
                BuilderOrigin::SovereignDecree,
                Some(Profession::Salvagers),
            ));
        }
    }
    grid.set_cell(DistrictCell::completed(
        6,
        6,
        DistrictTileKind::Granary,
        BuilderOrigin::SovereignDecree,
        Some(Profession::Farmers),
    ));
    grid.set_cell(DistrictCell::completed(
        8,
        8,
        DistrictTileKind::Bazaar,
        BuilderOrigin::CivilianEnterprise,
        Some(Profession::Salvagers),
    ));
    grid.set_cell(DistrictCell::completed(
        6,
        8,
        DistrictTileKind::Workshop,
        BuilderOrigin::CivilianEnterprise,
        Some(Profession::Salvagers),
    ));
    grid.set_cell(DistrictCell::completed(
        8,
        6,
        DistrictTileKind::Tenement,
        BuilderOrigin::CivilianEnterprise,
        Some(Profession::Farmers),
    ));
    grid.set_cell(DistrictCell::completed(
        6,
        9,
        DistrictTileKind::FarmTerrace,
        BuilderOrigin::CivilianEnterprise,
        Some(Profession::Farmers),
    ));
    grid.set_cell(DistrictCell::completed(
        8,
        9,
        DistrictTileKind::FarmTerrace,
        BuilderOrigin::CivilianEnterprise,
        Some(Profession::Farmers),
    ));
    world.districts.insert(new_rid, grid);

    let mut bio = BiosphereGrid::new(new_rid);
    for by in 0..32u8 {
        for bx in 0..32u8 {
            let is_canal_band = by == 20 || by == 21;
            let dist_canal = (by as i16 - 20).abs() as u8;
            let w = if is_canal_band {
                220
            } else {
                tile_w.max(90).saturating_sub(dist_canal.saturating_mul(5))
            };
            let s = tile_s.saturating_sub(if dist_canal <= 2 { 15 } else { 0 });
            let o = tile_f.clamp(55, 165);
            let (org, biomass) = if is_canal_band {
                (OrganismKind::None, 0)
            } else if (by == 18 || by == 19 || by == 22 || by == 23) && (10..=20).contains(&bx) {
                (OrganismKind::GrainCrop, 110)
            } else if dist_canal == 2 && (bx % 4 == 0) {
                (OrganismKind::SaltReed, 95)
            } else {
                (OrganismKind::None, 0)
            };
            let cell = bio.get_mut(bx, by);
            cell.water = w;
            cell.salt = s;
            cell.organic = o;
            cell.organism = org;
            cell.biomass = biomass;
        }
    }
    world.biospheres.insert(new_rid, bio);

    // 4. Initialize RegionInventory with STRICTLY ONLY physically delivered cargo (zero thin-air goods!)
    let mut inv = RegionInventory::default();
    let bread_delivered = food / 2;
    let grain_delivered = food.saturating_sub(bread_delivered);
    inv.add(CommodityKind::Bread, bread_delivered);
    inv.add(CommodityKind::Grain, grain_delivered);
    inv.add(CommodityKind::Timber, timber);
    inv.add(CommodityKind::Stone, stone);
    inv.add(CommodityKind::Tools, tools);
    world.region_inventories.insert(new_rid, inv);

    // 5. Initialize RegionIdeologyState
    let base_profile = world
        .graph
        .actor_capital_region(actor_id)
        .and_then(|cap_rid| world.region_ideologies.get(&cap_rid))
        .map(|st| st.profile)
        .unwrap_or_default();
    let dominant_ethos = base_profile.dominant_ethos();
    world.region_ideologies.insert(
        new_rid,
        RegionIdeologyState {
            region_id: new_rid,
            profile: base_profile,
            dominant_ethos,
            drift_summary: format!("Newly founded {} frontier", kind.label()),
            war_weariness: 0,
            tension_score: 8,
        },
    );

    // 6. Spawn starter Workplaces (strictly specialized to real nearby seams/forests)
    if world.skill_registry.skills.is_empty() {
        world.skill_registry.seed_base_crafts();
    }
    let mut has_iron = false;
    let mut has_coal = false;
    let mut has_copper = false;
    let mut has_oil = false;
    for seam in &world.worldmap.seams {
        let dx = seam.x as i32 - sx as i32;
        let dy = seam.y as i32 - sy as i32;
        if dx * dx + dy * dy <= 44 * 44 {
            match seam.kind {
                DEPOSIT_IRON_ORE => has_iron = true,
                DEPOSIT_COAL_SEAM => has_coal = true,
                DEPOSIT_COPPER_ORE => has_copper = true,
                DEPOSIT_CRUDE_OIL_SEEP => has_oil = true,
                _ => {}
            }
        }
    }

    let mut has_nearby_forest = false;
    if map_initialized {
        let fx0 = (sx as i32 - 24).clamp(0, map_w as i32 - 1);
        let fx1 = (sx as i32 + 24).clamp(0, map_w as i32 - 1);
        let fy0 = (sy as i32 - 24).clamp(0, map_h as i32 - 1);
        let fy1 = (sy as i32 + 24).clamp(0, map_h as i32 - 1);
        'frontier_forest: for fy in (fy0..=fy1).step_by(2) {
            for fx in (fx0..=fx1).step_by(2) {
                let ux = fx as u16;
                let uy = fy as u16;
                if world.worldmap.get_biome(ux, uy) == BIOME_HARDWOOD_FOREST
                    || world.worldmap.get_vegetation(ux, uy) == VEG_HARDWOOD_TIMBER
                {
                    has_nearby_forest = true;
                    break 'frontier_forest;
                }
            }
        }
    }

    let mut starter_specs: Vec<(WorkplaceKind, Option<String>, Option<String>, u16, u16)> = vec![
        (WorkplaceKind::FarmPlot, None, None, farm_pos.0, farm_pos.1),
        (WorkplaceKind::Bazaar, None, None, bazaar_pos.0, bazaar_pos.1),
        (
            WorkplaceKind::Workshop,
            None,
            None,
            workshop_pos.0,
            workshop_pos.1,
        ),
    ];

    if has_iron {
        let (mx, my) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                Some(DEPOSIT_IRON_ORE),
                false,
                STRUCT_MINE_SHAFT,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((
            WorkplaceKind::MineShaft,
            Some(format!("{clean_name} Iron Mine")),
            Some("iron_ore".to_string()),
            mx,
            my,
        ));
    }
    if has_coal {
        let (mx, my) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                Some(DEPOSIT_COAL_SEAM),
                false,
                STRUCT_MINE_SHAFT,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((
            WorkplaceKind::MineShaft,
            Some(format!("{clean_name} Coal Colliery")),
            Some("coal".to_string()),
            mx,
            my,
        ));
    }
    if has_copper {
        let (mx, my) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                Some(DEPOSIT_COPPER_ORE),
                false,
                STRUCT_MINE_SHAFT,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((
            WorkplaceKind::MineShaft,
            Some(format!("{clean_name} Copper Mine")),
            Some("copper_ore".to_string()),
            mx,
            my,
        ));
    }
    if has_oil {
        let (ox, oy) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                Some(DEPOSIT_CRUDE_OIL_SEEP),
                false,
                STRUCT_OIL_DERRICK,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((
            WorkplaceKind::OilDerrick,
            Some(format!("{clean_name} Oil Derrick")),
            Some("crude_oil".to_string()),
            ox,
            oy,
        ));
    }
    if has_nearby_forest {
        let (lx, ly) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                None,
                true,
                STRUCT_SAWMILL,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((WorkplaceKind::Sawmill, None, None, lx, ly));
    }
    if kind == PioneerKind::City && has_iron {
        let (fx, fy) = if map_initialized {
            place_extractor_tile(
                &mut world.worldmap,
                sx as i32,
                sy as i32,
                reg_u16,
                owner_u16,
                None,
                false,
                STRUCT_FOUNDRY,
            )
            .unwrap_or((sx, sy))
        } else {
            (sx, sy)
        };
        starter_specs.push((
            WorkplaceKind::Foundry,
            Some(format!("{clean_name} Iron Foundry")),
            Some("iron_ingot".to_string()),
            fx,
            fy,
        ));
    }

    let new_wp_start_idx = world.workplaces.len();
    let mut next_wp_id = world
        .workplaces
        .iter()
        .map(|w| w.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);

    for (wp_kind, custom_name, custom_output, wx, wy) in starter_specs {
        let primary_skill_id = world
            .skill_registry
            .find_by_code(wp_kind.primary_skill_code())
            .map(|s| s.id)
            .unwrap_or(1);
        let (input_opt, default_output_str) = wp_kind.io_recipe();
        let output_item = custom_output.unwrap_or_else(|| default_output_str.to_string());
        let wp_name = custom_name.unwrap_or_else(|| format!("{clean_name} {}", wp_kind.label()));
        let max_workers: u8 = match wp_kind {
            WorkplaceKind::FarmPlot => 7,
            WorkplaceKind::Foundry
            | WorkplaceKind::Workshop
            | WorkplaceKind::MineShaft
            | WorkplaceKind::Bazaar => 6,
            _ => 5,
        };
        let wage_offer: u16 = match wp_kind {
            WorkplaceKind::Foundry => 16,
            WorkplaceKind::Workshop | WorkplaceKind::MineShaft => 15,
            _ => 14,
        };
        let inv_ref = world.region_inventories.get(&new_rid);
        let init_input_stock = input_opt
            .and_then(CommodityKind::parse)
            .and_then(|c| inv_ref.map(|inv| inv.get(c).min(80)))
            .unwrap_or(0);
        let init_output_stock = CommodityKind::parse(&output_item)
            .and_then(|c| inv_ref.map(|inv| inv.get(c).min(200)))
            .unwrap_or(0);
        world.workplaces.push(Workplace {
            id: next_wp_id,
            name: wp_name,
            kind: wp_kind,
            region_id: new_rid,
            x: wx,
            y: wy,
            owner_actor: Some(actor_id),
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
            striking_until_tick: 0,
        });
        next_wp_id = next_wp_id.saturating_add(1);
    }

    // 7. Relocate living settlers from their old workplaces into the new frontier town
    for wp in &mut world.workplaces[..new_wp_start_idx] {
        wp.worker_ids.retain(|id| !settler_set.contains(id));
    }

    let mut relocated_count: i64 = 0;
    let mut cohort_counts: BTreeMap<(Profession, String), i64> = BTreeMap::new();

    for p in &mut world.people {
        if !p.alive || !settler_set.contains(&p.id) {
            continue;
        }
        let ph = splitmix64(
            world.seed
                ^ new_rid.0.wrapping_mul(0xA11C_E001)
                ^ (p.id as u64).wrapping_mul(0x94D0_49BB),
        );
        let home_x = 12u8 + (ph % 9) as u8;
        let home_y = 12u8 + ((ph >> 4) % 6) as u8;
        let (work_x, work_y) = match p.role {
            HumanRole::Farmer => (
                10u8 + ((ph >> 8) % 11) as u8,
                if (ph >> 16) % 2 == 0 { 18 } else { 22 },
            ),
            HumanRole::WaterBearer => (6u8 + ((ph >> 8) % 19) as u8, 20),
            HumanRole::Stonecutter => (22, 10),
            HumanRole::Builder => (10u8 + ((ph >> 8) % 13) as u8, 14),
            HumanRole::Baker | HumanRole::Trader => (16, 16),
            HumanRole::SporeForager => (
                4u8 + ((ph >> 8) % 23) as u8,
                24u8 + ((ph >> 16) % 5) as u8,
            ),
            HumanRole::Scribe => (12, 10),
            HumanRole::Healer | HumanRole::Elder => (18, 12),
            HumanRole::Guard => (14, 14),
        };
        p.region_id = new_rid;
        p.home_wx = sx;
        p.home_wy = sy;
        p.world_x = sx as f32;
        p.world_y = sy as f32;
        p.x = home_x;
        p.y = home_y;
        p.home_x = home_x;
        p.home_y = home_y;
        p.work_x = work_x;
        p.work_y = work_y;
        p.target_x = work_x;
        p.target_y = work_y;
        p.fsm_state = HumanFsmState::RestingHome;
        p.workplace_id = None;
        p.log_event(tick, format!("Settled {} {}", kind.label(), clean_name));

        // Assign across the new town's starter workplaces (role preference first, then least-filled)
        let new_wps = &mut world.workplaces[new_wp_start_idx..];
        let prefs = role_preferred_workplace_kinds(p.role);
        let mut chosen_rel_idx: Option<usize> = None;
        for &pref_kind in prefs {
            if let Some(pos) = new_wps
                .iter()
                .position(|wp| wp.kind == pref_kind && wp.worker_ids.len() < wp.max_workers as usize)
            {
                chosen_rel_idx = Some(pos);
                break;
            }
        }
        if chosen_rel_idx.is_none() {
            chosen_rel_idx = new_wps
                .iter()
                .enumerate()
                .filter(|(_, wp)| wp.worker_ids.len() < wp.max_workers as usize)
                .min_by_key(|(_, wp)| (wp.worker_ids.len(), wp.id))
                .map(|(i, _)| i);
        }
        if let Some(rel_idx) = chosen_rel_idx {
            let wp = &mut new_wps[rel_idx];
            if !wp.worker_ids.contains(&p.id) {
                wp.worker_ids.push(p.id);
            }
            p.workplace_id = Some(wp.id);
            p.activity_label = format!("{} at {}", wp.kind.work_verb(), wp.name);
        } else {
            p.activity_label = format!("Settling {clean_name}");
        }

        relocated_count += 1;
        *cohort_counts
            .entry((p.role.profession(), p.creed.clone()))
            .or_insert(0) += 1;
    }

    let cohorts: Vec<PopCohort> = cohort_counts
        .into_iter()
        .map(|((profession, creed), size)| PopCohort {
            site_id,
            region_id: new_rid,
            profession,
            creed,
            size,
            wealth: 18.0,
            literacy: 0.35,
            health: 0.85,
            need_survival: 0.80,
            need_everyday: 0.60,
            need_status: 0.40,
            militancy: 0.08,
        })
        .collect();
    world.pops.insert(site_id, cohorts);
    recompute_skill_practitioners(world);

    // 8. Register initial truth metrics and grant immediate discovery + ledger visibility to actor_id
    let salinity_f = (tile_s as f64 / 255.0).clamp(0.05, 0.90);
    let water_table_f = (tile_w as f64 / 255.0).clamp(0.25, 0.95);
    let yield_ratio = (tile_f as f64 / 160.0).clamp(0.45, 1.25);
    let garrison = if kind == PioneerKind::ForwardBase {
        40i64
    } else {
        15i64
    };

    // Seed LogisticsV1 physical stocks via pending_stock_deltas so the founded town
    // immediately has real food & water stocks on Tick + 1.
    let init_water_stock = (tile_w as i64).max(60);
    if food > 0 {
        world
            .pending_stock_deltas
            .push((site_id, ResourceKind::Food, food as i64));
    }
    world
        .pending_stock_deltas
        .push((site_id, ResourceKind::Water, init_water_stock));

    world
        .truth
        .set_measured(new_rid, "stocks.food", FieldValue::Int(food as i64));
    world.truth.set_measured(
        new_rid,
        "stocks.water",
        FieldValue::Int(init_water_stock),
    );
    world
        .truth
        .set_measured(new_rid, "stocks.salvage", FieldValue::Int(0));
    world
        .truth
        .set_measured(new_rid, "stocks.spores", FieldValue::Int(0));
    world.truth.set_measured(
        new_rid,
        "reported_food_days",
        FieldValue::Int((food as f64 / 6.0).floor() as i64),
    );
    world
        .truth
        .set_measured(new_rid, "garrison_strength", FieldValue::Int(garrison));
    world
        .truth
        .set_measured(new_rid, "unrest", FieldValue::Float(0.08));
    world
        .truth
        .set_measured(new_rid, "eco.salinity", FieldValue::Float(salinity_f));
    world
        .truth
        .set_hidden(new_rid, "eco.salinity", FieldValue::Float(salinity_f));
    world
        .truth
        .set_hidden(new_rid, "eco.water_table", FieldValue::Float(water_table_f));
    world
        .truth
        .set_measured(new_rid, "eco.yield_ratio", FieldValue::Float(yield_ratio));
    world
        .truth
        .set_measured(new_rid, "pop.total", FieldValue::Int(relocated_count));

    world.record_region_discovery(actor_id, new_rid);
    let ledger = world
        .ledgers
        .entry(actor_id)
        .or_insert_with(|| crate::truth::EpistemicLedger::new(actor_id));
    if let Some(tdata) = world.truth.entities.get(&new_rid) {
        for (k, v) in &tdata.measured {
            ledger.upsert_field(
                new_rid,
                EntityKind::Region,
                k.clone(),
                BeliefRecord {
                    value: v.clone(),
                    observed_tick: tick,
                    received_tick: tick,
                    source: InfoSource::DirectCapital,
                    audit_status: AuditStatus::Official,
                    deception_trace: None,
                },
            );
        }
    }

    // 9. Connect the new frontier town to the actor's nearest existing owned settlement
    let nearest_own: Option<(RegionId, String, u16, u16)> = world
        .worldmap
        .settlements
        .iter()
        .filter(|s| s.region_id != new_rid && s.controller_actor == Some(actor_id))
        .min_by_key(|s| {
            let dx = s.x as i32 - sx as i32;
            let dy = s.y as i32 - sy as i32;
            (dx * dx + dy * dy, s.region_id)
        })
        .map(|s| (s.region_id, s.name.clone(), s.x, s.y));

    if let Some((peer_rid, peer_name, px, py)) = nearest_own {
        if map_initialized {
            let bend_seed = world.seed ^ new_rid.0.wrapping_mul(0xA11C_E001) ^ peer_rid.0;
            stamp_road_corridor(
                &mut world.worldmap,
                bend_seed,
                peer_rid,
                new_rid,
                RouteKind::Road,
            );
        }
        world.built_corridors.insert((peer_rid, new_rid));
        world.built_corridors.insert((new_rid, peer_rid));

        if world.graph.route_between(peer_rid, new_rid).is_none() {
            let route_id = world.graph.alloc_id();
            let dist = (((px as i32 - sx as i32).abs() + (py as i32 - sy as i32).abs()) as u32)
                .max(1);
            let base_travel_ticks = (dist / 24).clamp(2, 6);
            world.graph.routes.insert(
                route_id,
                crate::graph::Route {
                    id: route_id,
                    name: format!("{peer_name}–{clean_name} Frontier Road"),
                    from_region: peer_rid,
                    to_region: new_rid,
                    route_kind: RouteKind::Road,
                    base_travel_ticks,
                },
            );
        }
    }

    new_rid
}

/// Trace and stamp a pass-seeking 4-connected road/canal corridor with river bridges directly onto `map`.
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

    let (px, py) = if map.is_initialized() {
        let mut best_pt = (
            mid_x.clamp(10, MAP_W_I32 - 11),
            mid_y.clamp(10, MAP_H_I32 - 11),
        );
        let mut best_cost = i32::MAX;
        let max_off: i32 = if dx.abs() + dy.abs() > 48 { 28 } else { 14 };
        let mut off = -max_off;
        while off <= max_off {
            let (cx, cy) = if dx.abs() >= dy.abs() {
                (mid_x.clamp(10, MAP_W_I32 - 11), (mid_y + off).clamp(10, MAP_H_I32 - 11))
            } else {
                ((mid_x + off).clamp(10, MAP_W_I32 - 11), mid_y.clamp(10, MAP_H_I32 - 11))
            };
            let elev = map.get_elevation(cx as u16, cy as u16) as i32;
            let summit_pen = if elev > 185 { 240 } else { 0 };
            let tie = ((h.wrapping_add(off as u64)) & 3) as i32;
            let cost = elev * 3 + off.abs() * 2 + summit_pen + tie;
            if cost < best_cost {
                best_cost = cost;
                best_pt = (cx, cy);
            }
            off += 4;
        }
        best_pt
    } else {
        let bend = ((h % 13) as i32) - 6; // -6..+6 tiles lateral curve
        if dx.abs() >= dy.abs() {
            (mid_x, (mid_y + bend).clamp(10, MAP_H_I32 - 11))
        } else {
            ((mid_x + bend).clamp(10, MAP_W_I32 - 11), mid_y)
        }
    };

    let mut full_path: Vec<(u16, u16)> = Vec::new();
    trace_4connected_pass_seeking(map, from_xy, (px as u16, py as u16), &mut full_path);
    trace_4connected_pass_seeking(map, (px as u16, py as u16), to_xy, &mut full_path);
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
        tier: 0,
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
            | STRUCT_BARRACKS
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

/// Trace a deterministic, bounded, loop-free 4-connected path from `start` to `goal` that gently
/// hugs valleys and mountain passes rather than climbing sheer `elev > 185` summits.
fn trace_4connected_pass_seeking(
    map: &ContiguousWorldMap,
    start: (u16, u16),
    goal: (u16, u16),
    out: &mut Vec<(u16, u16)>,
) {
    if !map.is_initialized() || start == goal {
        trace_4connected(start, goal, out);
        return;
    }

    let mut x = start.0 as i32;
    let mut y = start.1 as i32;
    let gx = goal.0 as i32;
    let gy = goal.1 as i32;
    let start_dx = gx - x;
    let start_dy = gy - y;
    let start_dist = start_dx.abs() + start_dy.abs();
    let line_denom = start_dist.max(1);
    let max_steps = ((start_dist * 3) / 2 + 40) as usize;
    let mut lateral_dodges: usize = 0;

    let mut visited: BTreeSet<(i32, i32)> = BTreeSet::new();
    visited.insert((x, y));
    if out.last().copied() != Some((x as u16, y as u16)) {
        out.push((x as u16, y as u16));
    }

    for _ in 0..max_steps {
        if x == gx && y == gy {
            return;
        }
        let cur_dist = (gx - x).abs() + (gy - y).abs();
        let cur_elev = map.get_elevation(x as u16, y as u16) as i32;

        // Evaluate orthogonal neighbors; always prefer progress toward goal, allowing bounded
        // ±1 lateral dodges only when every forward step climbs onto a steep peak (elev > 185).
        let dirs: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        let mut best_forward: Option<(i32, i32, i32, i32)> = None; // (cost, elev, nx, ny)
        for (ddx, ddy) in dirs {
            let nx = x + ddx;
            let ny = y + ddy;
            if !(0..MAP_W_I32).contains(&nx) || !(0..MAP_H_I32).contains(&ny) {
                continue;
            }
            if visited.contains(&(nx, ny)) {
                continue;
            }
            let ndist = (gx - nx).abs() + (gy - ny).abs();
            if ndist >= cur_dist {
                continue;
            }
            let nelev = map.get_elevation(nx as u16, ny as u16) as i32;
            let climb = (nelev - cur_elev).max(0);
            let summit_pen = if nelev > 185 { 220 } else { 0 };
            let cross = ((nx - start.0 as i32) * start_dy - (ny - start.1 as i32) * start_dx).abs()
                / line_denom;
            let cost = nelev * 2 + climb * 3 + summit_pen + cross * 4;
            if best_forward
                .map(|(bc, _, bx, by)| (cost, nx, ny) < (bc, bx, by))
                .unwrap_or(true)
            {
                best_forward = Some((cost, nelev, nx, ny));
            }
        }

        let mut chosen = best_forward.map(|(c, _, nx, ny)| (c, nx, ny, false));

        // If every forward step crosses an elev > 185 peak, consider a bounded ±1 lateral dodge
        let need_dodge = best_forward.map(|(_, e, _, _)| e > 185).unwrap_or(false);
        if need_dodge && lateral_dodges < 18 && cur_dist > 3 {
            for (ddx, ddy) in dirs {
                let nx = x + ddx;
                let ny = y + ddy;
                if !(1..(MAP_W_I32 - 1)).contains(&nx) || !(1..(MAP_H_I32 - 1)).contains(&ny) {
                    continue;
                }
                if visited.contains(&(nx, ny)) {
                    continue;
                }
                let ndist = (gx - nx).abs() + (gy - ny).abs();
                if ndist < cur_dist {
                    continue;
                }
                let nelev = map.get_elevation(nx as u16, ny as u16) as i32;
                let climb = (nelev - cur_elev).max(0);
                let summit_pen = if nelev > 185 { 220 } else { 0 };
                let cost = nelev * 2 + climb * 3 + summit_pen + 45;
                if chosen
                    .map(|(bc, bx, by, _)| (cost, nx, ny) < (bc, bx, by))
                    .unwrap_or(true)
                {
                    chosen = Some((cost, nx, ny, true));
                }
            }
        }

        if let Some((_, nx, ny, is_lateral)) = chosen {
            if is_lateral {
                lateral_dodges += 1;
            }
            x = nx;
            y = ny;
            visited.insert((x, y));
            out.push((x as u16, y as u16));
        } else {
            break;
        }
    }

    if x != gx || y != gy {
        trace_4connected((x as u16, y as u16), goal, out);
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
