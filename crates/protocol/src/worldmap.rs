use crate::ids::{ActorId, RegionId};
use serde::{Deserialize, Serialize};

pub const WORLD_CHUNK_SIZE: u16 = 16;
pub const DEFAULT_WORLD_CHUNKS_X: u16 = 16;
pub const DEFAULT_WORLD_CHUNKS_Y: u16 = 16;
pub const CHUNK_TILE_COUNT: usize = 256;

// Biome codes (u8)
pub const BIOME_RIVER_WATER: u8 = 0;
pub const BIOME_ALLUVIAL_PLAIN: u8 = 1;
pub const BIOME_HARDWOOD_FOREST: u8 = 2;
pub const BIOME_GRASSLAND_PASTURE: u8 = 3;
pub const BIOME_HIGHLAND_STONE: u8 = 4;
pub const BIOME_ARID_OIL_BASIN: u8 = 5;
pub const BIOME_COASTAL_MARSH: u8 = 6;
pub const BIOME_ANCIENT_RUIN_FIELD: u8 = 7;

// Vegetation codes (u8)
pub const VEG_NONE: u8 = 0;
pub const VEG_WILD_GRASS: u8 = 1;
pub const VEG_HARDWOOD_TIMBER: u8 = 2;
pub const VEG_GRAIN_CROP: u8 = 3;
pub const VEG_SALT_REED: u8 = 4;
pub const VEG_AMBER_MYCELIA: u8 = 5;
pub const VEG_FIBER_HEMP: u8 = 6;
pub const VEG_ORCHARD: u8 = 7;

// Resource deposit codes (u8)
pub const DEPOSIT_NONE: u8 = 0;
pub const DEPOSIT_LIMESTONE: u8 = 1;
pub const DEPOSIT_CLAY: u8 = 2;
pub const DEPOSIT_IRON_ORE: u8 = 3;
pub const DEPOSIT_COPPER_ORE: u8 = 4;
pub const DEPOSIT_COAL_SEAM: u8 = 5;
pub const DEPOSIT_CRUDE_OIL_SEEP: u8 = 6;
pub const DEPOSIT_BRINE_SALT: u8 = 7;
pub const DEPOSIT_SILICA_SAND: u8 = 8;
pub const DEPOSIT_ANCIENT_SALVAGE: u8 = 9;

// Surface structure codes (u8)
pub const STRUCT_NONE: u8 = 0;
pub const STRUCT_DIRT_PATH: u8 = 1;
pub const STRUCT_PAVED_ROAD: u8 = 2;
pub const STRUCT_CANAL: u8 = 3;
pub const STRUCT_BRIDGE: u8 = 4;
pub const STRUCT_SETTLEMENT_HALL: u8 = 5;
pub const STRUCT_HOUSE: u8 = 6;
pub const STRUCT_GRANARY: u8 = 7;
pub const STRUCT_FARM_PLOT: u8 = 8;
pub const STRUCT_PASTURE_PEN: u8 = 9;
pub const STRUCT_MINE_SHAFT: u8 = 10;
pub const STRUCT_QUARRY_PIT: u8 = 11;
pub const STRUCT_SAWMILL: u8 = 12;
pub const STRUCT_KILN: u8 = 13;
pub const STRUCT_WORKSHOP: u8 = 14;
pub const STRUCT_BAZAAR: u8 = 15;
pub const STRUCT_WELL_PUMP: u8 = 16;
pub const STRUCT_RUIN_SITE: u8 = 17;
pub const STRUCT_OIL_DERRICK: u8 = 18;
pub const STRUCT_POWER_POLE: u8 = 19;
pub const STRUCT_BAKERY: u8 = 20;
pub const STRUCT_APOTHECARY: u8 = 21;
pub const STRUCT_FOUNDRY: u8 = 22;
pub const STRUCT_SCRIBE_HALL: u8 = 23;
pub const STRUCT_CARTWRIGHT: u8 = 24;
pub const STRUCT_BOILER_HOUSE: u8 = 25;
pub const STRUCT_DYNAMO: u8 = 26;
pub const STRUCT_BARRACKS: u8 = 28;

// Livestock herd species codes (u8)
pub const HERD_DRAFT_OXEN: u8 = 0;
pub const HERD_WOOL_GOATS: u8 = 1;
pub const HERD_MARSH_WATERFOWL: u8 = 2;

pub fn biome_name(b: u8) -> &'static str {
    match b {
        BIOME_RIVER_WATER => "river_water",
        BIOME_ALLUVIAL_PLAIN => "alluvial_plain",
        BIOME_HARDWOOD_FOREST => "hardwood_forest",
        BIOME_GRASSLAND_PASTURE => "grassland_pasture",
        BIOME_HIGHLAND_STONE => "highland_stone",
        BIOME_ARID_OIL_BASIN => "arid_oil_basin",
        BIOME_COASTAL_MARSH => "coastal_marsh",
        BIOME_ANCIENT_RUIN_FIELD => "ancient_ruin_field",
        _ => "unknown",
    }
}

pub fn vegetation_name(v: u8) -> &'static str {
    match v {
        VEG_NONE => "none",
        VEG_WILD_GRASS => "wild_grass",
        VEG_HARDWOOD_TIMBER => "hardwood_timber",
        VEG_GRAIN_CROP => "grain_crop",
        VEG_SALT_REED => "salt_reed",
        VEG_AMBER_MYCELIA => "amber_mycelia",
        VEG_FIBER_HEMP => "fiber_hemp",
        VEG_ORCHARD => "orchard",
        _ => "unknown",
    }
}

pub fn deposit_name(d: u8) -> &'static str {
    match d {
        DEPOSIT_NONE => "none",
        DEPOSIT_LIMESTONE => "limestone",
        DEPOSIT_CLAY => "clay",
        DEPOSIT_IRON_ORE => "iron_ore",
        DEPOSIT_COPPER_ORE => "copper_ore",
        DEPOSIT_COAL_SEAM => "coal_seam",
        DEPOSIT_CRUDE_OIL_SEEP => "crude_oil_seep",
        DEPOSIT_BRINE_SALT => "brine_salt",
        DEPOSIT_SILICA_SAND => "silica_sand",
        DEPOSIT_ANCIENT_SALVAGE => "ancient_salvage",
        _ => "unknown",
    }
}

pub fn structure_name(s: u8) -> &'static str {
    match s {
        STRUCT_NONE => "none",
        STRUCT_DIRT_PATH => "dirt_path",
        STRUCT_PAVED_ROAD => "paved_road",
        STRUCT_CANAL => "canal",
        STRUCT_BRIDGE => "bridge",
        STRUCT_SETTLEMENT_HALL => "settlement_hall",
        STRUCT_HOUSE => "house",
        STRUCT_GRANARY => "granary",
        STRUCT_FARM_PLOT => "farm_plot",
        STRUCT_PASTURE_PEN => "pasture_pen",
        STRUCT_MINE_SHAFT => "mine_shaft",
        STRUCT_QUARRY_PIT => "quarry_pit",
        STRUCT_SAWMILL => "sawmill",
        STRUCT_KILN => "kiln",
        STRUCT_WORKSHOP => "workshop",
        STRUCT_BAZAAR => "bazaar",
        STRUCT_WELL_PUMP => "well_pump",
        STRUCT_RUIN_SITE => "ruin_site",
        STRUCT_OIL_DERRICK => "oil_derrick",
        STRUCT_POWER_POLE => "power_pole",
        STRUCT_BAKERY => "bakery",
        STRUCT_APOTHECARY => "apothecary",
        STRUCT_FOUNDRY => "foundry",
        STRUCT_SCRIBE_HALL => "scribe_hall",
        STRUCT_CARTWRIGHT => "cartwright",
        STRUCT_BOILER_HOUSE => "boiler_house",
        STRUCT_DYNAMO => "dynamo",
        STRUCT_BARRACKS => "barracks",
        _ => "unknown",
    }
}

pub fn herd_species_name(s: u8) -> &'static str {
    match s {
        HERD_DRAFT_OXEN => "draft_oxen",
        HERD_WOOL_GOATS => "wool_goats",
        HERD_MARSH_WATERFOWL => "marsh_waterfowl",
        _ => "unknown",
    }
}

fn structure_overview_priority(s: u8) -> u8 {
    match s {
        STRUCT_SETTLEMENT_HALL => 100,
        STRUCT_BAZAAR => 90,
        STRUCT_BRIDGE => 86,
        STRUCT_DYNAMO => 84,
        STRUCT_OIL_DERRICK => 82,
        STRUCT_MINE_SHAFT => 80,
        STRUCT_BOILER_HOUSE => 78,
        STRUCT_BARRACKS => 77,
        STRUCT_RUIN_SITE => 76,
        STRUCT_POWER_POLE => 72,
        STRUCT_CARTWRIGHT => 68,
        STRUCT_GRANARY
        | STRUCT_WORKSHOP
        | STRUCT_KILN
        | STRUCT_SAWMILL
        | STRUCT_QUARRY_PIT
        | STRUCT_BAKERY
        | STRUCT_APOTHECARY
        | STRUCT_FOUNDRY
        | STRUCT_SCRIBE_HALL => 66,
        STRUCT_WELL_PUMP => 60,
        STRUCT_PAVED_ROAD => 56,
        STRUCT_CANAL => 50,
        STRUCT_HOUSE => 44,
        STRUCT_FARM_PLOT | STRUCT_PASTURE_PEN => 34,
        STRUCT_DIRT_PATH => 24,
        _ => 0,
    }
}

/// 16x16 tile chunk of the contiguous Far-Future Earth world map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldChunk {
    pub cx: u16,
    pub cy: u16,
    pub dirty: bool,
    pub active: bool,
    pub elevation: Vec<u8>,
    pub biome: Vec<u8>,
    pub water: Vec<u8>,
    pub fertility: Vec<u8>,
    pub salinity: Vec<u8>,
    pub vegetation: Vec<u8>,
    pub deposit_kind: Vec<u8>,
    pub deposit_richness: Vec<u8>,
    pub structure: Vec<u8>,
    pub owner_actor: Vec<u16>,
    pub controller_region: Vec<u16>,
}

impl WorldChunk {
    pub fn new_empty(cx: u16, cy: u16) -> Self {
        Self {
            cx,
            cy,
            dirty: false,
            active: true,
            elevation: vec![0; CHUNK_TILE_COUNT],
            biome: vec![BIOME_ALLUVIAL_PLAIN; CHUNK_TILE_COUNT],
            water: vec![0; CHUNK_TILE_COUNT],
            fertility: vec![0; CHUNK_TILE_COUNT],
            salinity: vec![0; CHUNK_TILE_COUNT],
            vegetation: vec![VEG_NONE; CHUNK_TILE_COUNT],
            deposit_kind: vec![DEPOSIT_NONE; CHUNK_TILE_COUNT],
            deposit_richness: vec![0; CHUNK_TILE_COUNT],
            structure: vec![STRUCT_NONE; CHUNK_TILE_COUNT],
            owner_actor: vec![0; CHUNK_TILE_COUNT],
            controller_region: vec![0; CHUNK_TILE_COUNT],
        }
    }
}

/// Physical anchor placing a Region's living town onto the contiguous 256x256 world.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettlementAnchor {
    pub region_id: RegionId,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub radius: u8,
    pub biome: u8,
    pub controller_actor: Option<ActorId>,
}

/// Named multi-tile geological resource seam stamped into the world terrain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResourceSeam {
    pub id: u32,
    pub name: String,
    pub kind: u8,
    pub x: u16,
    pub y: u16,
    pub tiles: u16,
    pub richness_total: u32,
    pub nearest_region: Option<RegionId>,
    #[serde(default)]
    pub claimed_by_actor: Option<ActorId>,
    #[serde(default)]
    pub claimed_region: Option<RegionId>,
    #[serde(default)]
    pub deep_prospects: u8,
}

impl ResourceSeam {
    pub fn kind_name(&self) -> &'static str {
        deposit_name(self.kind)
    }
}

/// Roaming or domesticated livestock herd moving smoothly across the contiguous map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LivestockHerd {
    pub id: u32,
    pub species: u8,
    pub x: f32,
    pub y: f32,
    pub count: u16,
    pub home_x: u16,
    pub home_y: u16,
    pub domesticated_by: Option<ActorId>,
}

impl LivestockHerd {
    pub fn species_name(&self) -> &'static str {
        herd_species_name(self.species)
    }
}

/// Inter-city road or canal corridor traced across the contiguous 256x256 terrain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadCorridor {
    pub from_region: RegionId,
    pub to_region: RegionId,
    pub tiles: Vec<(u16, u16)>,
    pub length: u16,
    /// Transport infrastructure tier: 0=dirt_track, 1=cobble_road, 2=canal_barge, 3=steam_rail, 4=electric_rail.
    #[serde(default)]
    pub tier: u8,
}

pub fn corridor_tier_name(tier: u8) -> &'static str {
    match tier {
        0 => "dirt_track",
        1 => "cobble_road",
        2 => "canal_barge",
        3 => "steam_rail",
        _ => "electric_rail",
    }
}

pub fn corridor_tier_speed_mult(tier: u8) -> f64 {
    match tier {
        0 => 1.0,
        1 => 1.25,
        2 => 1.5,
        3 => 1.9,
        _ => 2.35,
    }
}

/// Ranging scout party exploring the contiguous 256x256 world map to uncover settlements, seams, and realms.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScoutParty {
    pub id: u32,
    pub actor_id: ActorId,
    pub origin_region_id: RegionId,
    pub x: f32,
    pub y: f32,
    pub target_x: u16,
    pub target_y: u16,
    pub status: String, // "exploring", "returning", "completed"
    pub ticks_active: u32,
    #[serde(default)]
    pub discoveries: Vec<String>,
}

/// Historic first-contact record logged when two isolated realms discover one another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirstContactRecord {
    pub actor_a: ActorId,
    pub actor_b: ActorId,
    pub tick: u64,
    pub x: u16,
    pub y: u16,
    pub discovered_region_id: RegionId,
    pub summary: String,
}

/// Downsampled continent-zoom overview snapshot of the contiguous world map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldmapOverview {
    pub width: u16,
    pub height: u16,
    pub chunk_size: u16,
    pub chunks_x: u16,
    pub chunks_y: u16,
    pub grid_w: u16,
    pub grid_h: u16,
    pub step: u16,
    pub biome: Vec<u8>,
    pub elevation: Vec<u8>,
    pub water: Vec<u8>,
    pub structure: Vec<u8>,
    pub deposit_kind: Vec<u8>,
    pub owner_actor: Vec<u16>,
}

/// Contiguous 256x256 (16x16 chunk) Far-Future Living Earth world map.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ContiguousWorldMap {
    pub width: u16,
    pub height: u16,
    pub chunk_size: u16,
    pub chunks_x: u16,
    pub chunks_y: u16,
    pub chunks: Vec<WorldChunk>,
    pub settlements: Vec<SettlementAnchor>,
    pub seams: Vec<ResourceSeam>,
    pub herds: Vec<LivestockHerd>,
    pub corridors: Vec<RoadCorridor>,
}

impl ContiguousWorldMap {
    pub fn new_empty(chunks_x: u16, chunks_y: u16) -> Self {
        let chunk_size = WORLD_CHUNK_SIZE;
        let width = chunks_x.saturating_mul(chunk_size);
        let height = chunks_y.saturating_mul(chunk_size);
        let total = (chunks_x as usize) * (chunks_y as usize);
        let mut chunks = Vec::with_capacity(total);
        for cy in 0..chunks_y {
            for cx in 0..chunks_x {
                chunks.push(WorldChunk::new_empty(cx, cy));
            }
        }
        Self {
            width,
            height,
            chunk_size,
            chunks_x,
            chunks_y,
            chunks,
            settlements: Vec::new(),
            seams: Vec::new(),
            herds: Vec::new(),
            corridors: Vec::new(),
        }
    }

    pub fn is_initialized(&self) -> bool {
        !self.chunks.is_empty() && self.width > 0 && self.height > 0
    }

    pub fn chunk(&self, cx: u16, cy: u16) -> Option<&WorldChunk> {
        if cx >= self.chunks_x || cy >= self.chunks_y {
            return None;
        }
        let idx = (cy as usize) * (self.chunks_x as usize) + (cx as usize);
        self.chunks.get(idx)
    }

    pub fn chunk_mut(&mut self, cx: u16, cy: u16) -> Option<&mut WorldChunk> {
        if cx >= self.chunks_x || cy >= self.chunks_y {
            return None;
        }
        let idx = (cy as usize) * (self.chunks_x as usize) + (cx as usize);
        self.chunks.get_mut(idx)
    }

    #[inline]
    pub fn tile_index(x: u16, y: u16, chunks_x: u16) -> (usize, usize) {
        let cx = (x / WORLD_CHUNK_SIZE) as usize;
        let cy = (y / WORLD_CHUNK_SIZE) as usize;
        let lx = (x % WORLD_CHUNK_SIZE) as usize;
        let ly = (y % WORLD_CHUNK_SIZE) as usize;
        let chunk_idx = cy * (chunks_x as usize) + cx;
        let local_idx = ly * (WORLD_CHUNK_SIZE as usize) + lx;
        (chunk_idx, local_idx)
    }

    #[inline]
    fn locate(&self, x: u16, y: u16) -> Option<(usize, usize)> {
        if x >= self.width || y >= self.height || self.chunks_x == 0 {
            return None;
        }
        let (ci, li) = Self::tile_index(x, y, self.chunks_x);
        if ci < self.chunks.len() && li < CHUNK_TILE_COUNT {
            Some((ci, li))
        } else {
            None
        }
    }

    pub fn get_biome(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].biome[li])
            .unwrap_or(BIOME_ALLUVIAL_PLAIN)
    }

    pub fn set_biome(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].biome[li] != val {
                self.chunks[ci].biome[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_elevation(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].elevation[li])
            .unwrap_or(0)
    }

    pub fn set_elevation(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].elevation[li] != val {
                self.chunks[ci].elevation[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_water(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].water[li])
            .unwrap_or(0)
    }

    pub fn set_water(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].water[li] != val {
                self.chunks[ci].water[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_fertility(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].fertility[li])
            .unwrap_or(0)
    }

    pub fn set_fertility(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].fertility[li] != val {
                self.chunks[ci].fertility[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_salinity(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].salinity[li])
            .unwrap_or(0)
    }

    pub fn set_salinity(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].salinity[li] != val {
                self.chunks[ci].salinity[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_vegetation(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].vegetation[li])
            .unwrap_or(VEG_NONE)
    }

    pub fn set_vegetation(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].vegetation[li] != val {
                self.chunks[ci].vegetation[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_deposit_kind(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].deposit_kind[li])
            .unwrap_or(DEPOSIT_NONE)
    }

    pub fn set_deposit_kind(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].deposit_kind[li] != val {
                self.chunks[ci].deposit_kind[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_deposit_richness(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].deposit_richness[li])
            .unwrap_or(0)
    }

    pub fn set_deposit_richness(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].deposit_richness[li] != val {
                self.chunks[ci].deposit_richness[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_structure(&self, x: u16, y: u16) -> u8 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].structure[li])
            .unwrap_or(STRUCT_NONE)
    }

    pub fn set_structure(&mut self, x: u16, y: u16, val: u8) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].structure[li] != val {
                self.chunks[ci].structure[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_owner_actor(&self, x: u16, y: u16) -> u16 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].owner_actor[li])
            .unwrap_or(0)
    }

    pub fn set_owner_actor(&mut self, x: u16, y: u16, val: u16) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].owner_actor[li] != val {
                self.chunks[ci].owner_actor[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn get_controller_region(&self, x: u16, y: u16) -> u16 {
        self.locate(x, y)
            .map(|(ci, li)| self.chunks[ci].controller_region[li])
            .unwrap_or(0)
    }

    pub fn set_controller_region(&mut self, x: u16, y: u16, val: u16) {
        if let Some((ci, li)) = self.locate(x, y) {
            if self.chunks[ci].controller_region[li] != val {
                self.chunks[ci].controller_region[li] = val;
                self.chunks[ci].dirty = true;
            }
        }
    }

    pub fn settlement_anchor(&self, region_id: RegionId) -> Option<&SettlementAnchor> {
        self.settlements.iter().find(|s| s.region_id == region_id)
    }

    /// Maps local biosphere/citizen coordinates `(0..32, 0..32)` onto contiguous world coordinates
    /// centered directly on the settlement's `(anchor.x, anchor.y)` plaza (`anchor ± 8` tiles).
    pub fn person_world_pos(&self, region_id: RegionId, local_x: u8, local_y: u8) -> (f32, f32) {
        let max_x = self.width.saturating_sub(1) as f32;
        let max_y = self.height.saturating_sub(1) as f32;
        if let Some(anchor) = self.settlement_anchor(region_id) {
            let wx = (anchor.x as f32 - 8.0 + (local_x as f32) * 0.5).clamp(0.0, max_x);
            let wy = (anchor.y as f32 - 8.0 + (local_y as f32) * 0.5).clamp(0.0, max_y);
            (wx, wy)
        } else {
            (
                ((local_x as f32) * 0.5).clamp(0.0, max_x),
                ((local_y as f32) * 0.5).clamp(0.0, max_y),
            )
        }
    }

    /// Downsample the contiguous world map by `step x step` blocks for Continent zoom.
    /// Prioritizes landmark structures, bridges, paved roads, rivers, deposits, and majority borders.
    pub fn overview_downsampled(&self, step: u16) -> WorldmapOverview {
        let step = step.max(1);
        let grid_w = if self.width == 0 {
            0
        } else {
            self.width.div_ceil(step)
        };
        let grid_h = if self.height == 0 {
            0
        } else {
            self.height.div_ceil(step)
        };
        let total = (grid_w as usize) * (grid_h as usize);

        let mut biome_out = Vec::with_capacity(total);
        let mut elev_out = Vec::with_capacity(total);
        let mut water_out = Vec::with_capacity(total);
        let mut struct_out = Vec::with_capacity(total);
        let mut deposit_out = Vec::with_capacity(total);
        let mut owner_out = Vec::with_capacity(total);

        for gy in 0..grid_h {
            let y0 = gy.saturating_mul(step);
            let y1 = y0.saturating_add(step).min(self.height);
            for gx in 0..grid_w {
                let x0 = gx.saturating_mul(step);
                let x1 = x0.saturating_add(step).min(self.width);

                let mut elev_sum: u32 = 0;
                let mut water_sum: u32 = 0;
                let mut count: u32 = 0;
                let mut biome_counts = [0u16; 8];
                let mut best_struct: u8 = STRUCT_NONE;
                let mut best_struct_prio: u8 = 0;
                let mut best_deposit: u8 = DEPOSIT_NONE;
                let mut best_deposit_rich: u8 = 0;

                // Small stack tally for up to 8 distinct actor IDs in a block
                let mut owner_keys = [0u16; 8];
                let mut owner_counts = [0u16; 8];
                let mut owner_len: usize = 0;

                for ty in y0..y1 {
                    for tx in x0..x1 {
                        let Some((ci, li)) = self.locate(tx, ty) else {
                            continue;
                        };
                        let ch = &self.chunks[ci];
                        count += 1;
                        elev_sum += ch.elevation[li] as u32;
                        water_sum += ch.water[li] as u32;

                        let b = ch.biome[li];
                        if (b as usize) < biome_counts.len() {
                            biome_counts[b as usize] += 1;
                        }

                        let st = ch.structure[li];
                        if st != STRUCT_NONE {
                            let prio = structure_overview_priority(st);
                            if prio > best_struct_prio {
                                best_struct_prio = prio;
                                best_struct = st;
                            }
                        }

                        let dk = ch.deposit_kind[li];
                        if dk != DEPOSIT_NONE {
                            let dr = ch.deposit_richness[li].max(1);
                            if dr > best_deposit_rich {
                                best_deposit_rich = dr;
                                best_deposit = dk;
                            }
                        }

                        let oa = ch.owner_actor[li];
                        let mut found = false;
                        for k in 0..owner_len {
                            if owner_keys[k] == oa {
                                owner_counts[k] += 1;
                                found = true;
                                break;
                            }
                        }
                        if !found && owner_len < owner_keys.len() {
                            owner_keys[owner_len] = oa;
                            owner_counts[owner_len] = 1;
                            owner_len += 1;
                        }
                    }
                }

                let denom = count.max(1);
                let avg_elev = (elev_sum / denom) as u8;
                let avg_water = (water_sum / denom) as u8;

                // Keep rivers visually unbroken at continent zoom
                let river_cnt = biome_counts[BIOME_RIVER_WATER as usize] as u32;
                let rep_biome = if best_struct == STRUCT_BRIDGE
                    || river_cnt >= 2
                    || (river_cnt > 0 && river_cnt * 4 >= denom)
                {
                    BIOME_RIVER_WATER
                } else {
                    let mut top_b = BIOME_ALLUVIAL_PLAIN;
                    let mut top_c = 0u16;
                    for (idx, &c) in biome_counts.iter().enumerate() {
                        if c > top_c {
                            top_c = c;
                            top_b = idx as u8;
                        }
                    }
                    top_b
                };

                // Majority owner_actor across the block
                let mut maj_owner: u16 = 0;
                let mut maj_owner_cnt: u16 = 0;
                for k in 0..owner_len {
                    if owner_counts[k] > maj_owner_cnt
                        || (owner_counts[k] == maj_owner_cnt && owner_keys[k] > maj_owner)
                    {
                        maj_owner_cnt = owner_counts[k];
                        maj_owner = owner_keys[k];
                    }
                }

                biome_out.push(rep_biome);
                elev_out.push(avg_elev);
                water_out.push(avg_water);
                struct_out.push(best_struct);
                deposit_out.push(best_deposit);
                owner_out.push(maj_owner);
            }
        }

        WorldmapOverview {
            width: self.width,
            height: self.height,
            chunk_size: self.chunk_size,
            chunks_x: self.chunks_x,
            chunks_y: self.chunks_y,
            grid_w,
            grid_h,
            step,
            biome: biome_out,
            elevation: elev_out,
            water: water_out,
            structure: struct_out,
            deposit_kind: deposit_out,
            owner_actor: owner_out,
        }
    }

    /// Fast deterministic FNV-1a checksum over settlements, seams, herds, and active chunks.
    pub fn compact_checksum(&self) -> u64 {
        const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;
        #[inline]
        fn mix_u64(mut h: u64, v: u64) -> u64 {
            h ^= v;
            h.wrapping_mul(FNV_PRIME)
        }

        let mut h = FNV_OFFSET;
        h = mix_u64(h, self.width as u64);
        h = mix_u64(h, self.height as u64);
        h = mix_u64(h, self.settlements.len() as u64);
        for s in &self.settlements {
            h = mix_u64(h, s.region_id.0);
            h = mix_u64(h, ((s.x as u64) << 16) | (s.y as u64));
            h = mix_u64(h, s.controller_actor.map(|a| a.0).unwrap_or(0));
        }
        h = mix_u64(h, self.seams.len() as u64);
        for sm in &self.seams {
            h = mix_u64(h, sm.id as u64);
            h = mix_u64(h, ((sm.kind as u64) << 32) | (sm.richness_total as u64));
            h = mix_u64(
                h,
                sm.claimed_by_actor.map(|a| a.0).unwrap_or(0)
                    ^ ((sm.deep_prospects as u64) << 48),
            );
        }
        h = mix_u64(h, self.herds.len() as u64);
        for hd in &self.herds {
            let qx = (hd.x * 16.0).round() as i64 as u64;
            let qy = (hd.y * 16.0).round() as i64 as u64;
            h = mix_u64(h, hd.id as u64);
            h = mix_u64(h, qx ^ (qy.rotate_left(17)));
            h = mix_u64(
                h,
                ((hd.count as u64) << 8)
                    | (hd.species as u64)
                    | (hd.domesticated_by.map(|a| a.0 << 24).unwrap_or(0)),
            );
        }
        h = mix_u64(h, self.corridors.len() as u64);
        for c in &self.corridors {
            h = mix_u64(
                h,
                c.from_region.0
                    ^ c.to_region.0.rotate_left(19)
                    ^ ((c.tier as u64) << 48)
                    ^ ((c.length as u64) << 32),
            );
        }
        for ch in &self.chunks {
            if !ch.active {
                continue;
            }
            h = mix_u64(h, ((ch.cx as u64) << 16) | (ch.cy as u64));
            let mut acc: u64 = 0;
            for i in 0..ch.biome.len().min(CHUNK_TILE_COUNT) {
                let word = (ch.biome[i] as u64)
                    | ((ch.elevation[i] as u64) << 8)
                    | ((ch.water[i] as u64) << 16)
                    | ((ch.fertility[i] as u64) << 24)
                    | ((ch.salinity[i] as u64) << 32)
                    | ((ch.vegetation[i] as u64) << 40)
                    | ((ch.deposit_kind[i] as u64) << 48)
                    | ((ch.structure[i] as u64) << 56);
                let owner_word =
                    (ch.owner_actor[i] as u64) | ((ch.controller_region[i] as u64) << 16);
                acc = acc.wrapping_mul(31).wrapping_add(word ^ owner_word.rotate_left(7));
            }
            h = mix_u64(h, acc);
        }
        h
    }
}
