use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntityId(pub u64);

impl fmt::Display for EntityId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "e{}", self.0)
    }
}

pub type RegionId = EntityId;
pub type RouteId = EntityId;
pub type SiteId = EntityId;
pub type ActorId = EntityId;
pub type EstateId = EntityId;
pub type CharacterId = EntityId;
pub type CaravanId = EntityId;
pub type ArmyId = EntityId;
pub type CourierId = EntityId;
pub type ArchiveId = EntityId;
pub type AnomalyId = EntityId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Region,
    Route,
    Site,
    Actor,
    Estate,
    Character,
    Caravan,
    Army,
    Courier,
    Archive,
    Anomaly,
    RefugeeWave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    Food,
    Water,
    Salvage,
    Spores,
}

impl ResourceKind {
    pub const ALL: [ResourceKind; 4] = [
        ResourceKind::Food,
        ResourceKind::Water,
        ResourceKind::Salvage,
        ResourceKind::Spores,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ResourceKind::Food => "food",
            ResourceKind::Water => "water",
            ResourceKind::Salvage => "salvage",
            ResourceKind::Spores => "spores",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "food" | "sustenance" | "grain" => Some(ResourceKind::Food),
            "water" => Some(ResourceKind::Water),
            "salvage" | "metal" => Some(ResourceKind::Salvage),
            "spores" | "spore" => Some(ResourceKind::Spores),
            _ => None,
        }
    }
}

impl fmt::Display for ResourceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteKind {
    Road,
    Pass,
    Canal,
    SaltFlat,
    SporeTrail,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SiteKind {
    Settlement,
    Granary,
    Sluice,
    Shrine,
    Archive,
    Ruin,
    Vault,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Sovereign,
    Exile,
    Syndicate,
    Mercenary,
    Cult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstateKind {
    WaterGuild,
    SporeClergy,
    FrontierClan,
    IronLevy,
    Scribes,
    Peasantry,
}

impl EstateKind {
    pub const ALL: [EstateKind; 6] = [
        EstateKind::WaterGuild,
        EstateKind::SporeClergy,
        EstateKind::FrontierClan,
        EstateKind::IronLevy,
        EstateKind::Scribes,
        EstateKind::Peasantry,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            EstateKind::WaterGuild => "water_guild",
            EstateKind::SporeClergy => "spore_clergy",
            EstateKind::FrontierClan => "frontier_clan",
            EstateKind::IronLevy => "iron_levy",
            EstateKind::Scribes => "scribes",
            EstateKind::Peasantry => "peasantry",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "water_guild" | "guild" => Some(EstateKind::WaterGuild),
            "spore_clergy" | "clergy" => Some(EstateKind::SporeClergy),
            "frontier_clan" | "clan" => Some(EstateKind::FrontierClan),
            "iron_levy" | "military" | "levy" => Some(EstateKind::IronLevy),
            "scribes" | "scholars" => Some(EstateKind::Scribes),
            "peasantry" | "peasants" => Some(EstateKind::Peasantry),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficeKind {
    Governor,
    General,
    Spymaster,
    HighPriest,
    Archivist,
    CaravanMaster,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Season {
    Dry,
    AlkaliWind,
    SporeRains,
    StaticCold,
}

impl Season {
    pub fn for_tick(tick: u64) -> Self {
        match (tick / 30) % 4 {
            0 => Season::Dry,
            1 => Season::AlkaliWind,
            2 => Season::SporeRains,
            _ => Season::StaticCold,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "val", rename_all = "snake_case")]
pub enum FieldValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(String),
    Entity(EntityId),
    List(Vec<String>),
    Map(BTreeMap<String, i64>),
}

impl FieldValue {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            FieldValue::Int(i) => Some(*i as f64),
            FieldValue::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            FieldValue::Int(i) => Some(*i),
            FieldValue::Float(f) => Some(f.round() as i64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            FieldValue::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            FieldValue::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_entity(&self) -> Option<EntityId> {
        match self {
            FieldValue::Entity(id) => Some(*id),
            FieldValue::Int(i) if *i >= 0 => Some(EntityId(*i as u64)),
            _ => None,
        }
    }

    /// Approximate equality for detecting meaningful truth-vs-belief drift.
    pub fn differs_materially(&self, other: &FieldValue) -> bool {
        match (self, other) {
            (FieldValue::Int(a), FieldValue::Int(b)) => a != b,
            (FieldValue::Float(a), FieldValue::Float(b)) => (a - b).abs() > 0.015,
            (FieldValue::Int(a), FieldValue::Float(b))
            | (FieldValue::Float(b), FieldValue::Int(a)) => ((*a as f64) - b).abs() > 0.5,
            _ => self != other,
        }
    }
}
