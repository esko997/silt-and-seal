use crate::ids::{ActorId, RegionId};
use crate::tech::Tick;
use serde::{Deserialize, Serialize};

/// Downstream regional ideological profile across four lived-experience axes (`-100..=100`).
/// Negative values lean toward the left pole; positive values lean toward the right pole.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdeologyProfile {
    pub commons_vs_guild: i8,
    pub ecology_vs_industry: i8,
    pub open_vs_secret: i8,
    pub autonomy_vs_state: i8,
}

impl IdeologyProfile {
    /// Returns a concise emergent civic ethos label summarizing the dominant axes.
    pub fn dominant_ethos(&self) -> String {
        let c = self.commons_vs_guild as i32;
        let e = self.ecology_vs_industry as i32;
        let o = self.open_vs_secret as i32;
        let a = self.autonomy_vs_state as i32;

        let max_mag = c.abs().max(e.abs()).max(o.abs()).max(a.abs());
        if max_mag < 12 {
            return "Balanced Civic".to_string();
        }
        if e >= 18 && a >= 18 {
            return "Centralized Extraction".to_string();
        }
        if e >= 15 && c >= 12 {
            return "Industrial Guildism".to_string();
        }
        if c <= -15 && e <= -12 {
            return "Commons Stewardship".to_string();
        }
        if a <= -15 && c <= -8 {
            return "Autonomous Mutualism".to_string();
        }
        if o <= -15 && c >= 8 {
            return "Open Syndicate".to_string();
        }
        if o >= 18 && c >= 10 {
            return "Closed Guildcraft".to_string();
        }

        if e.abs() >= c.abs() && e.abs() >= a.abs() && e.abs() >= o.abs() {
            if e >= 0 {
                "Industrial Guildism".to_string()
            } else {
                "Commons Stewardship".to_string()
            }
        } else if c.abs() >= a.abs() && c.abs() >= o.abs() {
            if c >= 0 {
                "Industrial Guildism".to_string()
            } else {
                "Commons Stewardship".to_string()
            }
        } else if a.abs() >= o.abs() {
            if a >= 0 {
                "Centralized Extraction".to_string()
            } else {
                "Autonomous Mutualism".to_string()
            }
        } else if o >= 0 {
            "Closed Guildcraft".to_string()
        } else {
            "Open Syndicate".to_string()
        }
    }

    /// Normalized Manhattan distance (`0..=100`) across the four `-100..=100` axes.
    pub fn tension_with(&self, other: &IdeologyProfile) -> u8 {
        let d1 = (self.commons_vs_guild as i32 - other.commons_vs_guild as i32).abs();
        let d2 = (self.ecology_vs_industry as i32 - other.ecology_vs_industry as i32).abs();
        let d3 = (self.open_vs_secret as i32 - other.open_vs_secret as i32).abs();
        let d4 = (self.autonomy_vs_state as i32 - other.autonomy_vs_state as i32).abs();
        let sum = (d1 + d2 + d3 + d4) as u32;
        ((sum * 100 + 400) / 800).min(100) as u8
    }
}

/// Per-region downstream ideological state, ethos summary, war weariness, and tension score.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionIdeologyState {
    pub region_id: RegionId,
    pub profile: IdeologyProfile,
    pub dominant_ethos: String,
    pub drift_summary: String,
    pub war_weariness: u8,
    pub tension_score: u8,
}

/// Crafted arms & equipment tier supplied from local workshops, foundries, and tech blueprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GearTier {
    Improvised,
    IronPikes,
    PoweredKit,
    MotorizedEngine,
}

impl GearTier {
    pub fn code(self) -> &'static str {
        match self {
            GearTier::Improvised => "improvised",
            GearTier::IronPikes => "iron_pikes",
            GearTier::PoweredKit => "powered_kit",
            GearTier::MotorizedEngine => "motorized_engine",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            GearTier::Improvised => "Improvised Staves & Slings",
            GearTier::IronPikes => "Iron Pikes & Forged Mail",
            GearTier::PoweredKit => "Steam-Forged Repeater Kit",
            GearTier::MotorizedEngine => "Motorized Engine Dragoons",
        }
    }

    pub fn power_bonus_pct(self) -> u32 {
        match self {
            GearTier::Improvised => 100,
            GearTier::IronPikes => 135,
            GearTier::PoweredKit => 165,
            GearTier::MotorizedEngine => 200,
        }
    }
}

/// Physical supply train transport mode driven by regional hauling/engine tech blueprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SupplyMode {
    PackBearers,
    FreightCarts,
    SteamConvoy,
    CombustionTruck,
}

impl SupplyMode {
    pub fn code(self) -> &'static str {
        match self {
            SupplyMode::PackBearers => "pack_bearers",
            SupplyMode::FreightCarts => "freight_carts",
            SupplyMode::SteamConvoy => "steam_convoy",
            SupplyMode::CombustionTruck => "combustion_truck",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SupplyMode::PackBearers => "Pack Bearers",
            SupplyMode::FreightCarts => "Freight Carts",
            SupplyMode::SteamConvoy => "Steam Convoy",
            SupplyMode::CombustionTruck => "Combustion Truck",
        }
    }

    pub fn tiles_per_tick(self) -> usize {
        match self {
            SupplyMode::PackBearers => 1,
            SupplyMode::FreightCarts => 2,
            SupplyMode::SteamConvoy => 3,
            SupplyMode::CombustionTruck => 4,
        }
    }

    pub fn ration_capacity(self) -> u16 {
        match self {
            SupplyMode::PackBearers => 35,
            SupplyMode::FreightCarts => 60,
            SupplyMode::SteamConvoy => 85,
            SupplyMode::CombustionTruck => 100,
        }
    }
}

/// Operational lifecycle state of a conscripted citizen levy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevyStatus {
    Mustering,
    Marching,
    HoldingChokepoint,
    Engaged,
    Returning,
    Demobilized,
}

impl LevyStatus {
    pub fn code(self) -> &'static str {
        match self {
            LevyStatus::Mustering => "mustering",
            LevyStatus::Marching => "marching",
            LevyStatus::HoldingChokepoint => "holding_chokepoint",
            LevyStatus::Engaged => "engaged",
            LevyStatus::Returning => "returning",
            LevyStatus::Demobilized => "demobilized",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LevyStatus::Mustering => "Mustering",
            LevyStatus::Marching => "Marching",
            LevyStatus::HoldingChokepoint => "Holding Chokepoint",
            LevyStatus::Engaged => "Engaged",
            LevyStatus::Returning => "Returning",
            LevyStatus::Demobilized => "Demobilized",
        }
    }
}

/// Conscripted levy composed of real named living citizens pulled from local workplaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitizenLevy {
    pub id: u32,
    pub name: String,
    pub actor_id: ActorId,
    pub home_region_id: RegionId,
    pub target_region_id: RegionId,
    pub x: f32,
    pub y: f32,
    pub route_tiles: Vec<(u16, u16)>,
    pub route_idx: usize,
    pub member_person_ids: Vec<u32>,
    pub former_workplaces: Vec<(u32, u32)>,
    pub gear_tier: GearTier,
    pub gear_label: String,
    pub gear_units_crafted: u32,
    pub supply_rations: u16,
    pub morale: u8,
    pub strength_score: u32,
    pub status: LevyStatus,
    pub chokepoint_tile: Option<(u16, u16)>,
    pub created_tick: Tick,
}

/// Physical supply train transporting rations from home stores to a deployed citizen levy.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SupplyTrain {
    pub id: u32,
    pub levy_id: u32,
    pub actor_id: ActorId,
    pub origin_region_id: RegionId,
    pub x: f32,
    pub y: f32,
    pub route_tiles: Vec<(u16, u16)>,
    pub route_idx: usize,
    pub returning: bool,
    pub mode: SupplyMode,
    pub cargo_rations: u16,
    pub intercepted: bool,
}

/// Recorded contiguous-terrain chokepoint skirmish between two rival citizen levies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChokepointSkirmish {
    pub id: u32,
    pub tick: Tick,
    pub x: u16,
    pub y: u16,
    pub terrain_note: String,
    pub attacker_levy_id: u32,
    pub attacker_actor_id: ActorId,
    pub defender_levy_id: u32,
    pub defender_actor_id: ActorId,
    pub winner_actor_id: ActorId,
    pub casualties_attacker: u32,
    pub casualties_defender: u32,
    pub summary: String,
}
