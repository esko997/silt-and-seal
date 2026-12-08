use crate::ids::{ActorId, RegionId};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Regional land-tenure regime governing property rights, extraction, and civic ethos.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum LandTenure {
    #[default]
    Commons,
    Freehold,
    GuildCharter,
    CrownLease,
}

impl LandTenure {
    pub fn code(&self) -> &'static str {
        match self {
            LandTenure::Commons => "commons",
            LandTenure::Freehold => "freehold",
            LandTenure::GuildCharter => "guild_charter",
            LandTenure::CrownLease => "crown_lease",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            LandTenure::Commons => "Commons",
            LandTenure::Freehold => "Freehold",
            LandTenure::GuildCharter => "Guild Charter",
            LandTenure::CrownLease => "Crown Lease",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let norm = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match norm.as_str() {
            "commons" | "common" => Some(LandTenure::Commons),
            "freehold" | "free" => Some(LandTenure::Freehold),
            "guild_charter" | "guild" | "charter" => Some(LandTenure::GuildCharter),
            "crown_lease" | "crown" | "state" | "lease" => Some(LandTenure::CrownLease),
            _ => None,
        }
    }
}

impl fmt::Display for LandTenure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Sovereign territorial land claim anchored on the 256x256 contiguous world map.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LandClaim {
    pub id: u32,
    pub actor_id: ActorId,
    pub name: String,
    pub x: u16,
    pub y: u16,
    pub radius: u8,
    pub claimed_tick: u64,
    pub is_contested: bool,
    pub contested_by: Option<ActorId>,
}

/// Active border dispute arising from overlapping rival sovereign land claims.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BorderDispute {
    pub id: u32,
    pub claim_a_id: u32,
    pub claim_b_id: u32,
    pub actor_a: ActorId,
    pub actor_b: ActorId,
    pub x: u16,
    pub y: u16,
    pub overlap_tiles: u32,
    pub opened_tick: u64,
    pub tension_bonus: i16,
}

/// Settlement archetype founded by a physical pioneer expedition on the frontier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PioneerKind {
    #[default]
    City,
    ForwardBase,
    Boomtown,
}

impl PioneerKind {
    pub fn code(&self) -> &'static str {
        match self {
            PioneerKind::City => "city",
            PioneerKind::ForwardBase => "fob",
            PioneerKind::Boomtown => "boomtown",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            PioneerKind::City => "Frontier City",
            PioneerKind::ForwardBase => "Forward Operating Base",
            PioneerKind::Boomtown => "Frontier Boomtown",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let norm = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match norm.as_str() {
            "city" | "frontier_city" | "town" | "settlement" => Some(PioneerKind::City),
            "fob" | "forward_base" | "forward_operating_base" | "base" | "outpost" | "fort" => {
                Some(PioneerKind::ForwardBase)
            }
            "boomtown" | "frontier_boomtown" | "mining_camp" | "camp" => {
                Some(PioneerKind::Boomtown)
            }
            _ => None,
        }
    }
}

impl fmt::Display for PioneerKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Physical pioneer convoy carrying real settlers and conserved materials to found a settlement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PioneerConvoy {
    pub id: u32,
    pub actor_id: ActorId,
    pub origin_region_id: RegionId,
    pub kind: PioneerKind,
    pub target_name: String,
    pub target_x: u16,
    pub target_y: u16,
    pub x: f32,
    pub y: f32,
    pub settler_person_ids: Vec<u32>,
    pub timber: u32,
    pub stone: u32,
    pub tools: u32,
    pub food: u32,
    pub route_tiles: Vec<(u16, u16)>,
    pub route_idx: usize,
    pub intercepted: bool,
}

/// Basin-level hydrology summary for one of the contiguous world map's major rivers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RiverHydrologyState {
    pub river_id: u8,
    pub name: String,
    pub length_tiles: u16,
    pub headwater_flow: f64,
    pub avg_effluent: f64,
    pub avg_salinity: f64,
    pub affected_regions: Vec<RegionId>,
}

/// Per-region hydrological metrics along its local river corridor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegionRiverMetrics {
    pub region_id: RegionId,
    pub river_id: u8,
    pub river_name: String,
    pub river_pos_pct: u8,
    pub water_flow: f64,
    pub effluent: f64,
    pub upstream_draw: f64,
    pub pathogen_inflow: f64,
}
