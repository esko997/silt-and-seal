use crate::ids::{ActorId, EntityId, RegionId, ResourceKind, SiteId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Profession {
    Farmers,
    WaterKeepers,
    Salvagers,
    SporeTenders,
    Scribes,
    Soldiers,
    Clergy,
}

impl Profession {
    pub const ALL: [Profession; 7] = [
        Profession::Farmers,
        Profession::WaterKeepers,
        Profession::Salvagers,
        Profession::SporeTenders,
        Profession::Scribes,
        Profession::Soldiers,
        Profession::Clergy,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Profession::Farmers => "farmers",
            Profession::WaterKeepers => "water_keepers",
            Profession::Salvagers => "salvagers",
            Profession::SporeTenders => "spore_tenders",
            Profession::Scribes => "scribes",
            Profession::Soldiers => "soldiers",
            Profession::Clergy => "clergy",
        }
    }

    pub fn estate_kind(&self) -> crate::ids::EstateKind {
        use crate::ids::EstateKind;
        match self {
            Profession::Farmers => EstateKind::Peasantry,
            Profession::WaterKeepers | Profession::Salvagers => EstateKind::WaterGuild,
            Profession::SporeTenders | Profession::Clergy => EstateKind::SporeClergy,
            Profession::Scribes => EstateKind::Scribes,
            Profession::Soldiers => EstateKind::IronLevy,
        }
    }
}

/// Multi-Creed x Multi-Profession population cohort living at a Site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PopCohort {
    pub site_id: SiteId,
    pub region_id: RegionId,
    pub profession: Profession,
    pub creed: String,
    pub size: i64,
    pub wealth: f64,
    pub literacy: f64,
    pub health: f64,
    pub need_survival: f64,
    pub need_everyday: f64,
    pub need_status: f64,
    pub militancy: f64,
}

/// Local price-discovery clearing market at a Site.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiteMarket {
    pub site_id: SiteId,
    pub region_id: RegionId,
    pub prices: BTreeMap<ResourceKind, f64>,
    pub official_prices: BTreeMap<ResourceKind, f64>,
    pub last_supply: BTreeMap<ResourceKind, f64>,
    pub last_demand: BTreeMap<ResourceKind, f64>,
    pub inflation_ema: f64,
}

impl SiteMarket {
    pub fn default_for(site_id: SiteId, region_id: RegionId) -> Self {
        let mut prices = BTreeMap::new();
        prices.insert(ResourceKind::Food, 1.0);
        prices.insert(ResourceKind::Water, 1.0);
        prices.insert(ResourceKind::Salvage, 3.0);
        prices.insert(ResourceKind::Spores, 2.5);
        Self {
            site_id,
            region_id,
            official_prices: prices.clone(),
            prices,
            last_supply: BTreeMap::new(),
            last_demand: BTreeMap::new(),
            inflation_ema: 0.0,
        }
    }
}

/// Faction-minted currency backed by salvage reserves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurrencyState {
    pub actor_id: ActorId,
    pub code: String,
    pub treasury_coin: f64,
    pub salvage_reserves: f64,
    pub money_supply: f64,
    pub purity: f64,          // 1.0 pure -> 0.25 heavily debased
    pub fx_vs_salvage: f64,   // 1.0 parity (0.10..=3.50); moves with backing, BoP, debasement, or default
    pub inflation_rate: f64,  // trailing CPI basket + circulating liquidity inflation ratio
    pub debase_count: u32,
    pub credit_frozen_until: u64,
}

impl CurrencyState {
    pub fn new(actor_id: ActorId, code: impl Into<String>) -> Self {
        Self {
            actor_id,
            code: code.into(),
            treasury_coin: 600.0,
            salvage_reserves: 120.0,
            money_supply: 2400.0,
            purity: 1.0,
            fx_vs_salvage: 1.0,
            inflation_rate: 0.0,
            debase_count: 0,
            credit_frozen_until: 0,
        }
    }
}

/// Sovereign credit/debt owed to a Merchant House / Water-Guild.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DebtRecord {
    pub debt_id: u64,
    pub debtor_actor_id: ActorId,
    pub creditor_region_id: RegionId,
    pub principal: f64,
    pub interest_rate_per_season: f64,
    pub issued_tick: u64,
    pub defaulted: bool,
}

/// Summary DTO for RefugeeWave entity references.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefugeeSummary {
    pub id: EntityId,
    pub origin_region: RegionId,
    pub dest_region: RegionId,
    pub profession: Profession,
    pub creed: String,
    pub size: i64,
}

/// Mechanical tenet carried by a mutating local sect or procedural institution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectTenet {
    RefusesCanalTax,
    HoardsSpores,
    ProtectsArchives,
    PacifistLevy,
    ZealousMilitia,
    BlackMarketGuild,
}

impl SectTenet {
    pub fn as_str(&self) -> &'static str {
        match self {
            SectTenet::RefusesCanalTax => "refuses_canal_tax",
            SectTenet::HoardsSpores => "hoards_spores",
            SectTenet::ProtectsArchives => "protects_archives",
            SectTenet::PacifistLevy => "pacifist_levy",
            SectTenet::ZealousMilitia => "zealous_militia",
            SectTenet::BlackMarketGuild => "black_market_guild",
        }
    }
}

/// Procedural local sect or religious/guild institution birthed from severe schisms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectDefinition {
    pub id: String,
    pub name: String,
    pub origin_region: RegionId,
    pub formed_tick: u64,
    pub tenets: Vec<SectTenet>,
    pub color_hex: String,
}
