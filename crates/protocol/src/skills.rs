use crate::ids::{ActorId, RegionId};
use crate::worldmap::{
    STRUCT_APOTHECARY, STRUCT_BAKERY, STRUCT_BAZAAR, STRUCT_FARM_PLOT, STRUCT_FOUNDRY,
    STRUCT_KILN, STRUCT_MINE_SHAFT, STRUCT_OIL_DERRICK, STRUCT_PASTURE_PEN, STRUCT_QUARRY_PIT,
    STRUCT_SAWMILL, STRUCT_SCRIBE_HALL, STRUCT_WELL_PUMP, STRUCT_WORKSHOP,
};
use serde::{Deserialize, Serialize};

pub const APT_STRENGTH: u8 = 0;
pub const APT_DEXTERITY: u8 = 1;
pub const APT_WIT: u8 = 2;
pub const APT_ATTUNEMENT: u8 = 3;
pub const APT_PRESENCE: u8 = 4;

pub fn aptitude_name(a: u8) -> &'static str {
    match a {
        APT_STRENGTH => "strength",
        APT_DEXTERITY => "dexterity",
        APT_WIT => "wit",
        APT_ATTUNEMENT => "attunement",
        APT_PRESENCE => "presence",
        _ => "wit",
    }
}

pub fn parse_aptitude(s: &str) -> u8 {
    match s.trim().to_ascii_lowercase().as_str() {
        "strength" | "str" => APT_STRENGTH,
        "dexterity" | "dex" => APT_DEXTERITY,
        "wit" | "intellect" | "mind" => APT_WIT,
        "attunement" | "att" | "intuition" => APT_ATTUNEMENT,
        "presence" | "pre" | "charisma" => APT_PRESENCE,
        _ => APT_WIT,
    }
}

pub fn emergent_rank_title(level: u8, title_noun: &str) -> String {
    let rank = if level >= 70 {
        "Master"
    } else if level >= 35 {
        "Journeyman"
    } else {
        "Novice"
    };
    format!("{rank} {title_noun}")
}

/// Five core innate citizen aptitudes (0..=100) driving emergent craft efficiency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Aptitudes {
    pub strength: u8,
    pub dexterity: u8,
    pub wit: u8,
    pub attunement: u8,
    pub presence: u8,
}

impl Aptitudes {
    pub fn get(&self, idx: u8) -> u8 {
        match idx {
            APT_STRENGTH => self.strength,
            APT_DEXTERITY => self.dexterity,
            APT_WIT => self.wit,
            APT_ATTUNEMENT => self.attunement,
            APT_PRESENCE => self.presence,
            _ => self.wit,
        }
    }
}

/// Provenance of an open-ended skill registered in `SkillRegistry`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SkillOrigin {
    BaseCraft,
    MaterialProcess { material: String },
    TechBlueprint { blueprint_id: u32 },
    GuildDoctrine { actor_id: ActorId, code: String },
}

/// Dynamic skill definition minted at worldgen or at runtime by techs, materials, or guilds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDef {
    pub id: u32,
    pub code: String,
    pub name: String,
    pub title_noun: String,
    pub primary_aptitude: u8,
    pub origin: SkillOrigin,
    pub practitioners: u32,
    pub created_tick: u64,
}

/// Open-ended registry of all skills currently known in a world.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SkillRegistry {
    pub next_id: u32,
    pub skills: Vec<SkillDef>,
}

impl SkillRegistry {
    pub fn register_or_get(
        &mut self,
        code: &str,
        name: &str,
        title_noun: &str,
        primary_aptitude: u8,
        origin: SkillOrigin,
        tick: u64,
    ) -> u32 {
        if let Some(existing) = self.skills.iter().find(|s| s.code == code) {
            return existing.id;
        }
        let id = if self.next_id == 0 { 1 } else { self.next_id };
        self.next_id = id.saturating_add(1);
        self.skills.push(SkillDef {
            id,
            code: code.to_string(),
            name: name.to_string(),
            title_noun: title_noun.to_string(),
            primary_aptitude,
            origin,
            practitioners: 0,
            created_tick: tick,
        });
        id
    }

    pub fn get(&self, id: u32) -> Option<&SkillDef> {
        self.skills.iter().find(|s| s.id == id)
    }

    pub fn find_by_code(&self, code: &str) -> Option<&SkillDef> {
        self.skills.iter().find(|s| s.code == code)
    }

    /// Seed the 14 base Material x Process crafts idempotently.
    pub fn seed_base_crafts(&mut self) {
        const BASE_CRAFTS: [(&str, &str, &str, u8); 14] = [
            ("grain_farming", "Grain Farming", "Farmer", APT_STRENGTH),
            ("animal_herding", "Animal Herding", "Herder", APT_ATTUNEMENT),
            ("stone_quarrying", "Stone Quarrying", "Quarryman", APT_STRENGTH),
            ("ore_mining", "Ore Mining", "Miner", APT_STRENGTH),
            ("timber_sawing", "Timber Sawing", "Sawyer", APT_STRENGTH),
            ("kiln_firing", "Kiln Firing", "Potter", APT_DEXTERITY),
            ("metal_smelting", "Metal Smelting", "Smelter", APT_STRENGTH),
            ("wood_carpentry", "Wood Carpentry", "Artisan", APT_DEXTERITY),
            ("baking_milling", "Baking & Milling", "Baker", APT_DEXTERITY),
            ("herbal_apothecary", "Herbal Apothecary", "Apothecary", APT_ATTUNEMENT),
            ("water_pumping", "Water Pumping", "Pumpwright", APT_DEXTERITY),
            ("oil_extraction", "Oil Extraction", "Roughneck", APT_STRENGTH),
            ("freight_hauling", "Freight & Trade", "Merchant", APT_PRESENCE),
            ("scribe_archiving", "Scribe Archiving", "Scribe", APT_WIT),
        ];

        for &(code, name, noun, apt) in &BASE_CRAFTS {
            self.register_or_get(code, name, noun, apt, SkillOrigin::BaseCraft, 0);
        }
    }
}

/// Productive building archetypes stamped onto the 256x256 contiguous worldmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkplaceKind {
    FarmPlot,
    PasturePen,
    MineShaft,
    QuarryPit,
    Sawmill,
    Kiln,
    Foundry,
    Workshop,
    Bakery,
    Apothecary,
    Bazaar,
    WellPump,
    ScribeHall,
    OilDerrick,
}

impl WorkplaceKind {
    pub fn label(self) -> &'static str {
        match self {
            WorkplaceKind::FarmPlot => "Farm Plot",
            WorkplaceKind::PasturePen => "Pasture Pen",
            WorkplaceKind::MineShaft => "Mine Shaft",
            WorkplaceKind::QuarryPit => "Quarry Pit",
            WorkplaceKind::Sawmill => "Sawmill",
            WorkplaceKind::Kiln => "Brick Kiln",
            WorkplaceKind::Foundry => "Iron Foundry",
            WorkplaceKind::Workshop => "Craft Workshop",
            WorkplaceKind::Bakery => "Town Bakery",
            WorkplaceKind::Apothecary => "Apothecary",
            WorkplaceKind::Bazaar => "Market Bazaar",
            WorkplaceKind::WellPump => "Well Pump",
            WorkplaceKind::ScribeHall => "Scribe Hall",
            WorkplaceKind::OilDerrick => "Oil Derrick",
        }
    }

    pub fn structure_code(self) -> u8 {
        match self {
            WorkplaceKind::FarmPlot => STRUCT_FARM_PLOT,
            WorkplaceKind::PasturePen => STRUCT_PASTURE_PEN,
            WorkplaceKind::MineShaft => STRUCT_MINE_SHAFT,
            WorkplaceKind::QuarryPit => STRUCT_QUARRY_PIT,
            WorkplaceKind::Sawmill => STRUCT_SAWMILL,
            WorkplaceKind::Kiln => STRUCT_KILN,
            WorkplaceKind::Foundry => STRUCT_FOUNDRY,
            WorkplaceKind::Workshop => STRUCT_WORKSHOP,
            WorkplaceKind::Bakery => STRUCT_BAKERY,
            WorkplaceKind::Apothecary => STRUCT_APOTHECARY,
            WorkplaceKind::Bazaar => STRUCT_BAZAAR,
            WorkplaceKind::WellPump => STRUCT_WELL_PUMP,
            WorkplaceKind::ScribeHall => STRUCT_SCRIBE_HALL,
            WorkplaceKind::OilDerrick => STRUCT_OIL_DERRICK,
        }
    }

    pub fn primary_skill_code(self) -> &'static str {
        match self {
            WorkplaceKind::FarmPlot => "grain_farming",
            WorkplaceKind::PasturePen => "animal_herding",
            WorkplaceKind::MineShaft => "ore_mining",
            WorkplaceKind::QuarryPit => "stone_quarrying",
            WorkplaceKind::Sawmill => "timber_sawing",
            WorkplaceKind::Kiln => "kiln_firing",
            WorkplaceKind::Foundry => "metal_smelting",
            WorkplaceKind::Workshop => "wood_carpentry",
            WorkplaceKind::Bakery => "baking_milling",
            WorkplaceKind::Apothecary => "herbal_apothecary",
            WorkplaceKind::Bazaar => "freight_hauling",
            WorkplaceKind::WellPump => "water_pumping",
            WorkplaceKind::ScribeHall => "scribe_archiving",
            WorkplaceKind::OilDerrick => "oil_extraction",
        }
    }

    pub fn io_recipe(self) -> (Option<&'static str>, &'static str) {
        match self {
            WorkplaceKind::Bakery => (Some("grain"), "bread"),
            WorkplaceKind::Foundry => (Some("iron_ore"), "iron_ingot"),
            WorkplaceKind::Apothecary => (Some("grain"), "herbal_tonic"),
            WorkplaceKind::MineShaft => (None, "iron_ore"),
            WorkplaceKind::Sawmill => (None, "timber"),
            WorkplaceKind::Workshop => (Some("iron_ingot"), "tools"),
            WorkplaceKind::Kiln => (Some("clay"), "clay_brick"),
            WorkplaceKind::ScribeHall => (None, "scrolls"),
            WorkplaceKind::OilDerrick => (None, "crude_oil"),
            WorkplaceKind::Bazaar => (None, "trade_goods"),
            WorkplaceKind::FarmPlot => (None, "grain"),
            WorkplaceKind::PasturePen => (None, "livestock"),
            WorkplaceKind::QuarryPit => (None, "stone"),
            WorkplaceKind::WellPump => (None, "clean_water"),
        }
    }

    pub fn work_verb(self) -> &'static str {
        match self {
            WorkplaceKind::FarmPlot => "Tending crops",
            WorkplaceKind::PasturePen => "Herding livestock",
            WorkplaceKind::MineShaft => "Mining ore",
            WorkplaceKind::QuarryPit => "Quarrying stone",
            WorkplaceKind::Sawmill => "Sawing timber",
            WorkplaceKind::Kiln => "Firing bricks",
            WorkplaceKind::Foundry => "Smelting ingots",
            WorkplaceKind::Workshop => "Crafting tools",
            WorkplaceKind::Bakery => "Baking bread",
            WorkplaceKind::Apothecary => "Brewing tonics",
            WorkplaceKind::Bazaar => "Trading goods",
            WorkplaceKind::WellPump => "Pumping water",
            WorkplaceKind::ScribeHall => "Drafting scrolls",
            WorkplaceKind::OilDerrick => "Pumping oil",
        }
    }
}

/// Live productive building placed on the 256x256 map with wages, roster, I/O stocks, and log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workplace {
    pub id: u32,
    pub name: String,
    pub kind: WorkplaceKind,
    pub region_id: RegionId,
    pub x: u16,
    pub y: u16,
    pub owner_actor: Option<ActorId>,
    pub primary_skill_id: u32,
    pub max_workers: u8,
    pub worker_ids: Vec<u32>,
    pub wage_offer: u16,
    pub input_item: Option<String>,
    pub input_stock: u32,
    pub output_item: String,
    pub output_stock: u32,
    pub output_per_shift: u32,
    pub total_produced: u64,
    pub active_tech_name: Option<String>,
    pub recent_log: Vec<String>,
    #[serde(default)]
    pub striking_until_tick: u64,
}
