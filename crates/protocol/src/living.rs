use crate::economy::Profession;
use crate::ids::RegionId;
use crate::skills::Aptitudes;
use serde::{Deserialize, Serialize};

/// Conway-style cellular organism occupying a tile of a town's 32x32 BiosphereGrid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganismKind {
    None,
    GrainCrop,
    SaltReed,
    AlkaliLichen,
    AmberMycelia,
    SporeCap,
}

impl OrganismKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            OrganismKind::None => "none",
            OrganismKind::GrainCrop => "grain_crop",
            OrganismKind::SaltReed => "salt_reed",
            OrganismKind::AlkaliLichen => "alkali_lichen",
            OrganismKind::AmberMycelia => "amber_mycelia",
            OrganismKind::SporeCap => "spore_cap",
        }
    }
}

/// Living viral/microbial pathogen strain capable of blooming in water, infecting humans, and mutating.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathogenStrain {
    pub id: u16,
    pub name: String,
    pub parent_strain: Option<u16>,
    pub born_tick: u64,
    pub origin_region: RegionId,
    /// Transmission affinity in standing/canal water (0..100).
    pub waterborne: u8,
    /// Transmission affinity between adjacent humans (0..100).
    pub airborne: u8,
    /// Health drain & debilitation severity (1..100).
    pub severity: u8,
    pub incubation_ticks: u8,
    pub shedding_ticks: u8,
    pub salt_hardy: bool,
    pub total_cases: u32,
    pub active_cases: u32,
}

/// Single micro-tile inside a town's 32x32 Cellular Biosphere grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BioCell {
    pub water: u8,
    pub salt: u8,
    pub organic: u8,
    pub organism: OrganismKind,
    pub biomass: u8,
    pub pathogen_id: u16,
    pub pathogen_load: u8,
}

impl Default for BioCell {
    fn default() -> Self {
        Self {
            water: 90,
            salt: 40,
            organic: 80,
            organism: OrganismKind::None,
            biomass: 0,
            pathogen_id: 0,
            pathogen_load: 0,
        }
    }
}

/// 32x32 Conway-style cellular biosphere per town (maps 2x2 micro-cells per 16x16 DistrictGrid tile).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BiosphereGrid {
    pub region_id: RegionId,
    pub width: u8,
    pub height: u8,
    pub cells: Vec<BioCell>,
}

impl BiosphereGrid {
    pub fn new(region_id: RegionId) -> Self {
        let width = 32u8;
        let height = 32u8;
        Self {
            region_id,
            width,
            height,
            cells: vec![BioCell::default(); (width as usize) * (height as usize)],
        }
    }

    #[inline]
    pub fn idx(&self, x: u8, y: u8) -> usize {
        (y as usize) * (self.width as usize) + (x as usize)
    }

    #[inline]
    pub fn get(&self, x: u8, y: u8) -> &BioCell {
        &self.cells[self.idx(x, y)]
    }

    #[inline]
    pub fn get_mut(&mut self, x: u8, y: u8) -> &mut BioCell {
        let i = self.idx(x, y);
        &mut self.cells[i]
    }
}

/// Grounded everyday human vocation inside a settlement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanRole {
    Farmer,
    WaterBearer,
    Stonecutter,
    Builder,
    Baker,
    SporeForager,
    Scribe,
    Healer,
    Guard,
    Trader,
    Elder,
}

impl HumanRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            HumanRole::Farmer => "farmer",
            HumanRole::WaterBearer => "water_bearer",
            HumanRole::Stonecutter => "stonecutter",
            HumanRole::Builder => "builder",
            HumanRole::Baker => "baker",
            HumanRole::SporeForager => "spore_forager",
            HumanRole::Scribe => "scribe",
            HumanRole::Healer => "healer",
            HumanRole::Guard => "guard",
            HumanRole::Trader => "trader",
            HumanRole::Elder => "elder",
        }
    }

    pub fn profession(&self) -> Profession {
        match self {
            HumanRole::Farmer | HumanRole::Baker => Profession::Farmers,
            HumanRole::WaterBearer => Profession::WaterKeepers,
            HumanRole::Stonecutter | HumanRole::Builder | HumanRole::Trader => Profession::Salvagers,
            HumanRole::SporeForager => Profession::SporeTenders,
            HumanRole::Scribe => Profession::Scribes,
            HumanRole::Guard => Profession::Soldiers,
            HumanRole::Healer | HumanRole::Elder => Profession::Clergy,
        }
    }
}

/// Live classical Finite State Machine state for an individual simulated human being.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HumanFsmState {
    RestingHome,
    FetchingWater,
    Working,
    HaulingGoods,
    BuyingFood,
    BuildingTile,
    Socializing,
    HealingNeighbor,
    SickAtHome,
    Migrating,
}

impl HumanFsmState {
    pub fn as_str(&self) -> &'static str {
        match self {
            HumanFsmState::RestingHome => "resting_home",
            HumanFsmState::FetchingWater => "fetching_water",
            HumanFsmState::Working => "working",
            HumanFsmState::HaulingGoods => "hauling_goods",
            HumanFsmState::BuyingFood => "buying_food",
            HumanFsmState::BuildingTile => "building_tile",
            HumanFsmState::Socializing => "socializing",
            HumanFsmState::HealingNeighbor => "healing_neighbor",
            HumanFsmState::SickAtHome => "sick_at_home",
            HumanFsmState::Migrating => "migrating",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CarryKind {
    Grain,
    WaterJar,
    Stone,
    Bread,
    Spores,
    Herbs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InfectionStage {
    Healthy,
    Incubating,
    Symptomatic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TieKind {
    Family,
    Friend,
    Coworker,
    HealerSaved,
    Grudge,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SocialTie {
    pub other_id: u32,
    pub kind: TieKind,
    pub strength: u8,
}

fn default_person_coin_savings() -> f64 {
    12.0
}

/// An individual named human being simulated via a compact classical FSM on a town's 32x32 grid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Person {
    pub id: u32,
    pub name: String,
    pub age_seasons: u16,
    pub household_id: u32,
    pub region_id: RegionId,
    pub x: u8,
    pub y: u8,
    pub home_x: u8,
    pub home_y: u8,
    pub work_x: u8,
    pub work_y: u8,
    pub target_x: u8,
    pub target_y: u8,
    pub role: HumanRole,
    pub creed: String,
    pub fsm_state: HumanFsmState,
    pub hunger: u8,
    pub thirst: u8,
    pub energy: u8,
    pub health: u8,
    pub mood: i8,
    pub stress: u8,
    pub honesty: u8,
    pub diligence: u8,
    pub sociability: u8,
    pub skill: u8,
    pub coin: i32,
    #[serde(default = "default_person_coin_savings")]
    pub coin_savings: f64,
    #[serde(default)]
    pub carrying: Option<(CarryKind, u8)>,
    pub infection_strain: u16,
    pub infection_stage: InfectionStage,
    pub infection_timer: u8,
    #[serde(default)]
    pub immune_strains: Vec<u16>,
    #[serde(default)]
    pub ties: Vec<SocialTie>,
    #[serde(default)]
    pub journal: Vec<String>,
    pub alive: bool,
    #[serde(default)]
    pub aptitudes: Aptitudes,
    #[serde(default)]
    pub skills: Vec<(u32, u8)>,
    #[serde(default)]
    pub workplace_id: Option<u32>,
    #[serde(default)]
    pub world_x: f32,
    #[serde(default)]
    pub world_y: f32,
    #[serde(default)]
    pub home_wx: u16,
    #[serde(default)]
    pub home_wy: u16,
    #[serde(default)]
    pub emergent_title: String,
    #[serde(default)]
    pub activity_label: String,
}

impl Person {
    pub fn skill_level(&self, skill_id: u32) -> u8 {
        self.skills
            .iter()
            .find(|&&(sid, _)| sid == skill_id)
            .map(|&(_, lvl)| lvl)
            .unwrap_or(0)
    }

    pub fn set_skill_level(&mut self, skill_id: u32, level: u8) {
        let clamped = level.min(100);
        if let Some(entry) = self.skills.iter_mut().find(|(sid, _)| *sid == skill_id) {
            entry.1 = clamped;
        } else if clamped > 0 {
            self.skills.push((skill_id, clamped));
        }
        self.skills.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    }

    pub fn bump_skill(&mut self, skill_id: u32, delta: u8) -> u8 {
        let next = self.skill_level(skill_id).saturating_add(delta).min(100);
        self.set_skill_level(skill_id, next);
        next
    }

    pub fn top_skill(&self) -> Option<(u32, u8)> {
        self.skills
            .iter()
            .copied()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
    }
    pub fn log_event(&mut self, tick: u64, msg: impl AsRef<str>) {
        self.journal.push(format!("t{}: {}", tick, msg.as_ref()));
        if self.journal.len() > 8 {
            let excess = self.journal.len() - 8;
            self.journal.drain(0..excess);
        }
    }

    pub fn add_or_strengthen_tie(&mut self, other_id: u32, kind: TieKind, delta: u8) {
        if other_id == self.id {
            return;
        }
        if let Some(t) = self.ties.iter_mut().find(|t| t.other_id == other_id && t.kind == kind) {
            t.strength = t.strength.saturating_add(delta).min(100);
            return;
        }
        if self.ties.len() < 8 {
            self.ties.push(SocialTie {
                other_id,
                kind,
                strength: delta.clamp(10, 100),
            });
        } else if let Some((idx, _)) = self
            .ties
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind != TieKind::Family)
            .min_by_key(|(_, t)| t.strength)
        {
            self.ties[idx] = SocialTie {
                other_id,
                kind,
                strength: delta.clamp(10, 100),
            };
        }
    }
}
