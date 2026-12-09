use crate::conflict::SupplyMode;
use crate::ids::{ActorId, EntityId, RegionId};
use crate::tech::MaterialKind;
use crate::worldmap::{
    DEPOSIT_ANCIENT_SALVAGE, DEPOSIT_BRINE_SALT, DEPOSIT_CLAY, DEPOSIT_COAL_SEAM,
    DEPOSIT_COPPER_ORE, DEPOSIT_CRUDE_OIL_SEEP, DEPOSIT_IRON_ORE, DEPOSIT_LIMESTONE,
    DEPOSIT_SILICA_SAND,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Physical commodities conserved across extraction, multi-input processing, trade convoys,
/// sovereign minting, and real physical sinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommodityKind {
    Grain,
    Bread,
    Livestock,
    Timber,
    Stone,
    Clay,
    ClayBrick,
    Salt,
    HerbalTonic,
    IronOre,
    IronIngot,
    CopperOre,
    CopperWire,
    Coal,
    CrudeOil,
    RefinedFuel,
    SalvageAlloy,
    Tools,
}

const ALL_COMMODITIES: [CommodityKind; 18] = [
    CommodityKind::Grain,
    CommodityKind::Bread,
    CommodityKind::Livestock,
    CommodityKind::Timber,
    CommodityKind::Stone,
    CommodityKind::Clay,
    CommodityKind::ClayBrick,
    CommodityKind::Salt,
    CommodityKind::HerbalTonic,
    CommodityKind::IronOre,
    CommodityKind::IronIngot,
    CommodityKind::CopperOre,
    CommodityKind::CopperWire,
    CommodityKind::Coal,
    CommodityKind::CrudeOil,
    CommodityKind::RefinedFuel,
    CommodityKind::SalvageAlloy,
    CommodityKind::Tools,
];

impl CommodityKind {
    pub fn all() -> &'static [CommodityKind] {
        &ALL_COMMODITIES
    }

    pub fn code(self) -> &'static str {
        match self {
            CommodityKind::Grain => "grain",
            CommodityKind::Bread => "bread",
            CommodityKind::Livestock => "livestock",
            CommodityKind::Timber => "timber",
            CommodityKind::Stone => "stone",
            CommodityKind::Clay => "clay",
            CommodityKind::ClayBrick => "clay_brick",
            CommodityKind::Salt => "salt",
            CommodityKind::HerbalTonic => "herbal_tonic",
            CommodityKind::IronOre => "iron_ore",
            CommodityKind::IronIngot => "iron_ingot",
            CommodityKind::CopperOre => "copper_ore",
            CommodityKind::CopperWire => "copper_wire",
            CommodityKind::Coal => "coal",
            CommodityKind::CrudeOil => "crude_oil",
            CommodityKind::RefinedFuel => "refined_fuel",
            CommodityKind::SalvageAlloy => "salvage_alloy",
            CommodityKind::Tools => "tools",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CommodityKind::Grain => "Grain",
            CommodityKind::Bread => "Bread",
            CommodityKind::Livestock => "Livestock",
            CommodityKind::Timber => "Timber",
            CommodityKind::Stone => "Stone",
            CommodityKind::Clay => "Clay",
            CommodityKind::ClayBrick => "Clay Brick",
            CommodityKind::Salt => "Salt",
            CommodityKind::HerbalTonic => "Herbal Tonic",
            CommodityKind::IronOre => "Iron Ore",
            CommodityKind::IronIngot => "Iron Ingot",
            CommodityKind::CopperOre => "Copper Ore",
            CommodityKind::CopperWire => "Copper Wire",
            CommodityKind::Coal => "Coal",
            CommodityKind::CrudeOil => "Crude Oil",
            CommodityKind::RefinedFuel => "Refined Fuel",
            CommodityKind::SalvageAlloy => "Salvage Alloy",
            CommodityKind::Tools => "Tools",
        }
    }

    pub fn parse(s: &str) -> Option<CommodityKind> {
        let norm = s.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match norm.as_str() {
            "grain" | "wheat" | "crop" | "fiber" => Some(CommodityKind::Grain),
            "bread" | "food" | "rations" => Some(CommodityKind::Bread),
            "livestock" | "cattle" | "oxen" | "herd" | "leather" => Some(CommodityKind::Livestock),
            "timber" | "wood" | "lumber" | "hardwood" => Some(CommodityKind::Timber),
            "stone" | "limestone" | "rock" | "silica_sand" | "silica_glass" => {
                Some(CommodityKind::Stone)
            }
            "clay" => Some(CommodityKind::Clay),
            "clay_brick" | "brick" | "bricks" => Some(CommodityKind::ClayBrick),
            "salt" | "brine" | "brine_salt" => Some(CommodityKind::Salt),
            "herbal_tonic" | "tonic" | "tonics" | "herbs" | "medicine" => {
                Some(CommodityKind::HerbalTonic)
            }
            "iron_ore" | "ore" => Some(CommodityKind::IronOre),
            "iron_ingot" | "iron" | "ingot" | "steel" => Some(CommodityKind::IronIngot),
            "copper_ore" | "copper" => Some(CommodityKind::CopperOre),
            "copper_wire" | "wire" => Some(CommodityKind::CopperWire),
            "coal" | "coal_seam" | "coke" => Some(CommodityKind::Coal),
            "crude_oil" | "oil" | "crude_oil_seep" | "petroleum" => Some(CommodityKind::CrudeOil),
            "refined_fuel" | "fuel" | "diesel" | "kerosene" => Some(CommodityKind::RefinedFuel),
            "salvage_alloy" | "salvage" | "alloy" | "ancient_salvage" => {
                Some(CommodityKind::SalvageAlloy)
            }
            "tools" | "tool" | "hardware" => Some(CommodityKind::Tools),
            _ => None,
        }
    }

    pub fn base_price(self) -> f64 {
        match self {
            CommodityKind::Grain => 1.0,
            CommodityKind::Bread => 1.6,
            CommodityKind::Livestock => 2.8,
            CommodityKind::Timber => 1.4,
            CommodityKind::Stone => 1.2,
            CommodityKind::Clay => 0.9,
            CommodityKind::ClayBrick => 1.8,
            CommodityKind::Salt => 2.2,
            CommodityKind::HerbalTonic => 3.5,
            CommodityKind::IronOre => 2.6,
            CommodityKind::IronIngot => 4.8,
            CommodityKind::CopperOre => 3.4,
            CommodityKind::CopperWire => 6.2,
            CommodityKind::Coal => 3.0,
            CommodityKind::CrudeOil => 4.2,
            CommodityKind::RefinedFuel => 7.5,
            CommodityKind::SalvageAlloy => 9.0,
            CommodityKind::Tools => 5.4,
        }
    }

    pub fn is_raw(self) -> bool {
        matches!(
            self,
            CommodityKind::Grain
                | CommodityKind::Livestock
                | CommodityKind::Timber
                | CommodityKind::Stone
                | CommodityKind::Clay
                | CommodityKind::Salt
                | CommodityKind::IronOre
                | CommodityKind::CopperOre
                | CommodityKind::Coal
                | CommodityKind::CrudeOil
                | CommodityKind::SalvageAlloy
        )
    }

    pub fn is_metal(self) -> bool {
        matches!(
            self,
            CommodityKind::IronIngot
                | CommodityKind::CopperOre
                | CommodityKind::CopperWire
                | CommodityKind::SalvageAlloy
        )
    }

    pub fn is_fuel(self) -> bool {
        matches!(
            self,
            CommodityKind::Timber | CommodityKind::Coal | CommodityKind::RefinedFuel
        )
    }

    pub fn mint_coins_per_unit(self) -> Option<f64> {
        match self {
            CommodityKind::SalvageAlloy => Some(25.0),
            CommodityKind::CopperWire => Some(14.0),
            CommodityKind::CopperOre => Some(10.0),
            CommodityKind::IronIngot => Some(8.0),
            _ => None,
        }
    }

    /// Physical reserve backing added per minted coin, tiered by metal quality.
    /// High-grade alloy strengthens backing while base iron minting gently dilutes it.
    pub fn mint_reserve_ratio(self) -> Option<f64> {
        match self {
            CommodityKind::SalvageAlloy => Some(0.14),
            CommodityKind::CopperWire => Some(0.050),
            CommodityKind::CopperOre => Some(0.044),
            CommodityKind::IronIngot => Some(0.032),
            _ => None,
        }
    }

    pub fn from_deposit_kind(code: u8) -> Option<CommodityKind> {
        match code {
            DEPOSIT_LIMESTONE => Some(CommodityKind::Stone),
            DEPOSIT_CLAY => Some(CommodityKind::Clay),
            DEPOSIT_IRON_ORE => Some(CommodityKind::IronOre),
            DEPOSIT_COPPER_ORE => Some(CommodityKind::CopperOre),
            DEPOSIT_COAL_SEAM => Some(CommodityKind::Coal),
            DEPOSIT_CRUDE_OIL_SEEP => Some(CommodityKind::CrudeOil),
            DEPOSIT_BRINE_SALT => Some(CommodityKind::Salt),
            DEPOSIT_SILICA_SAND => Some(CommodityKind::Stone),
            DEPOSIT_ANCIENT_SALVAGE => Some(CommodityKind::SalvageAlloy),
            _ => None,
        }
    }

    pub fn from_material_kind(m: MaterialKind) -> CommodityKind {
        match m {
            MaterialKind::Wood => CommodityKind::Timber,
            MaterialKind::Stone => CommodityKind::Stone,
            MaterialKind::Clay => CommodityKind::Clay,
            MaterialKind::Fiber => CommodityKind::Grain,
            MaterialKind::Leather => CommodityKind::Livestock,
            MaterialKind::Salt => CommodityKind::Salt,
            MaterialKind::SilicaGlass => CommodityKind::Stone,
            MaterialKind::Copper => CommodityKind::CopperOre,
            MaterialKind::Iron => CommodityKind::IronIngot,
            MaterialKind::Coal => CommodityKind::Coal,
            MaterialKind::CrudeOil => CommodityKind::CrudeOil,
            MaterialKind::SalvageAlloy => CommodityKind::SalvageAlloy,
        }
    }
}

impl fmt::Display for CommodityKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Physical warehouse stock and cumulative conservation ledger for a single settlement/region.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionInventory {
    #[serde(default)]
    pub stocks: BTreeMap<CommodityKind, u32>,
    #[serde(default)]
    pub extracted_total: u64,
    #[serde(default)]
    pub processed_total: u64,
    #[serde(default)]
    pub consumed_total: u64,
    #[serde(default)]
    pub imported_total: u64,
    #[serde(default)]
    pub exported_total: u64,
    #[serde(default)]
    pub stalled_workplaces: Vec<String>,
}

impl RegionInventory {
    pub fn get(&self, c: CommodityKind) -> u32 {
        self.stocks.get(&c).copied().unwrap_or(0)
    }

    pub fn add(&mut self, c: CommodityKind, amt: u32) {
        if amt == 0 {
            return;
        }
        let entry = self.stocks.entry(c).or_insert(0);
        *entry = entry.saturating_add(amt);
    }

    pub fn try_take(&mut self, c: CommodityKind, amt: u32) -> bool {
        if amt == 0 {
            return true;
        }
        let cur = self.get(c);
        if cur < amt {
            return false;
        }
        let rem = cur - amt;
        if rem == 0 {
            self.stocks.remove(&c);
        } else {
            self.stocks.insert(c, rem);
        }
        true
    }

    pub fn take_up_to(&mut self, c: CommodityKind, amt: u32) -> u32 {
        if amt == 0 {
            return 0;
        }
        let cur = self.get(c);
        let taken = cur.min(amt);
        if taken > 0 {
            let rem = cur - taken;
            if rem == 0 {
                self.stocks.remove(&c);
            } else {
                self.stocks.insert(c, rem);
            }
        }
        taken
    }
}

/// Regional commodity spot, bid, and ask market quote derived from real stock & flows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommodityQuote {
    pub commodity: CommodityKind,
    pub stock: u32,
    pub spot_price: f64,
    pub bid_price: f64,
    pub ask_price: f64,
    pub supply_per_cycle: u32,
    pub demand_per_cycle: u32,
    pub price_trend_pct: f64,
}

/// Per-actor sovereign trade policies governing tariffs, embargoes, and strategic export floors.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TradePolicyState {
    #[serde(default)]
    pub tariffs: BTreeMap<CommodityKind, f64>,
    #[serde(default)]
    pub embargoes: BTreeMap<ActorId, BTreeSet<CommodityKind>>,
    #[serde(default)]
    pub embargo_all: BTreeSet<ActorId>,
    #[serde(default, with = "crate::vec_map")]
    pub export_floors: BTreeMap<(RegionId, CommodityKind), u32>,
}

impl TradePolicyState {
    pub fn is_embargoed(&self, other: ActorId, c: CommodityKind) -> bool {
        self.embargo_all.contains(&other)
            || self
                .embargoes
                .get(&other)
                .map(|set| set.contains(&c))
                .unwrap_or(false)
    }

    pub fn tariff_for(&self, c: CommodityKind) -> f64 {
        self.tariffs.get(&c).copied().unwrap_or(0.0).clamp(0.0, 1.0)
    }

    pub fn export_floor_for(&self, rid: RegionId, c: CommodityKind) -> u32 {
        self.export_floors.get(&(rid, c)).copied().unwrap_or(0)
    }
}

/// Physical trade convoy hauling conserved commodity cargo along a built road corridor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TradeConvoy {
    pub id: u32,
    pub origin_region_id: RegionId,
    pub dest_region_id: RegionId,
    pub seller_actor_id: ActorId,
    pub buyer_actor_id: ActorId,
    pub commodity: CommodityKind,
    pub qty: u32,
    pub unit_price: f64,
    pub tariff_paid: f64,
    pub mode: SupplyMode,
    pub x: f32,
    pub y: f32,
    pub route_tiles: Vec<(u16, u16)>,
    pub route_idx: usize,
    pub is_state_caravan: bool,
    pub intercepted: bool,
    #[serde(default)]
    pub is_bullion_settlement: bool,
}

/// Bilateral clearing house ledger recording gross trade flows, FX rates, and net settlement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClearingHouseRecord {
    pub pair_key: String,
    pub actor_a: ActorId,
    pub actor_b: ActorId,
    pub region_a: RegionId,
    pub region_b: RegionId,
    pub gross_a_to_b: f64,
    pub gross_b_to_a: f64,
    pub net_balance_a: f64,
    pub fx_a_per_b: f64,
    pub total_shipments: u32,
    pub total_tariffs: f64,
    pub last_settlement_tick: u64,
}

/// Commodity futures contract settled against regional spot price at maturity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FuturesContract {
    pub id: u32,
    pub actor_id: ActorId,
    pub region_id: RegionId,
    pub commodity: CommodityKind,
    pub is_long: bool,
    pub qty: u32,
    pub strike_price: f64,
    pub created_tick: u64,
    pub maturity_tick: u64,
    pub settled: bool,
    pub settlement_pnl: f64,
    pub is_speculative_npc: bool,
}

/// Audit entry recording physical metal consumed to mint sovereign coinage.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MintingLedgerEntry {
    pub tick: u64,
    pub actor_id: ActorId,
    pub region_id: RegionId,
    pub metal: CommodityKind,
    pub metal_consumed: u32,
    pub coins_minted: f64,
    pub purity_after: f64,
    pub fx_after: f64,
}

/// Global closed-loop physical conservation counters across the entire world.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConservationCounters {
    pub extracted: u64,
    pub processed_in: u64,
    pub processed_out: u64,
    pub sunk_consumed: u64,
    pub minted_metal: u64,
    pub in_transit: u64,
}

/// Sovereign bilateral credit line extended between two actors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BilateralCreditLine {
    pub id: u32,
    pub creditor_actor_id: ActorId,
    pub debtor_actor_id: ActorId,
    pub principal: f64,
    pub interest_rate_per_season: f64,
    pub credit_limit: f64,
    pub issued_tick: u64,
    pub due_tick: u64,
    pub frozen: bool,
    pub defaulted: bool,
}

/// Per-region household wage, bazaar spending, tax, savings, strike, and brain-drain summary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HouseholdEconomySummary {
    pub region_id: RegionId,
    pub avg_wage: f64,
    pub total_wages_paid: f64,
    pub bazaar_spending: f64,
    pub tax_collected: f64,
    pub avg_savings: f64,
    pub striking_workplaces: u32,
    pub brain_drain_out: u32,
    pub brain_drain_in: u32,
}

impl Default for HouseholdEconomySummary {
    fn default() -> Self {
        Self {
            region_id: EntityId(0),
            avg_wage: 0.0,
            total_wages_paid: 0.0,
            bazaar_spending: 0.0,
            tax_collected: 0.0,
            avg_savings: 0.0,
            striking_workplaces: 0,
            brain_drain_out: 0,
            brain_drain_in: 0,
        }
    }
}
