use crate::ids::{ActorId, EntityId, FieldValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Low,
    Med,
    High,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WakeAlert {
    pub tick: u64,
    pub actor_id: ActorId,
    pub severity: AlertSeverity,
    pub tag: String,
    pub entity_id: Option<EntityId>,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeReason {
    PeriodicSeason,
    AlertHigh(String),
    CourierArrivedDiplomatic(EntityId),
    AuditDiscrepancyFound(EntityId),
    CoupOrRebellionWarning(EntityId),
    ExperimentCompleted(EntityId),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub order_id: u64,
    pub actor_id: ActorId,
    pub verb: String,
    pub params: BTreeMap<String, FieldValue>,
    pub submitted_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderOutcome {
    Accepted { note: String },
    Rejected { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChronicleTier {
    Silent,
    Minor,
    Notable,
    Historic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    // World / Legends / GM
    LegendsMilestone,
    GmInjection,
    // Environment & Discovery
    HarvestProduced,
    HarvestFailed,
    AquiferShifted,
    SporeCloudDrifted,
    StormFormed,
    InfrastructureWorn,
    InfrastructureFailed,
    ExperimentResolved,
    // Logistics & Military
    CaravanDispatched,
    CaravanArrived,
    CaravanRaided,
    ArmyMoved,
    ArmyForaged,
    BattleResolved,
    RegionCaptured,
    // Politics, Estates & Culture
    SkimCommitted,
    FailureHidden,
    TariffEvaded,
    UnrestSpike,
    HeresyEmerged,
    CoupLaunched,
    SovereignExiled,
    OfficialPurged,
    // Epistemic & Espionage
    DispatchSent,
    CourierIntercepted,
    CourierAltered,
    CourierDelivered,
    AuditDispatched,
    AuditDiscrepancyFound,
    AuditClean,
    ContradictionDetected,
    // Archives
    ArchiveEntryWritten,
    ArchiveEntryDecayed,
    ArchiveCaptured,
    ArchiveBurned,
    ArchiveStolen,
    // Wave 2A: POPs, Migration, Markets, Currency & Debt
    RefugeeWaveSpawned,
    RefugeeArrived,
    CreedSchism,
    PriceSpike,
    MerchantArbitrageDispatched,
    CurrencyDebased,
    DebtBorrowed,
    DebtRepaid,
    DebtDefaulted,
    // Wave 2D: Agent Failure Modes, Mutiny & Playable Exile
    ArmyMutinied,
    ExileRevoltIncited,
    ExileSanctuaryPetitioned,
    ActorAbdicated,
    // Slice 1 (D1): Closed Physical Conservation Loops
    StashSeized,
    ContagionSpread,
    GranaryLooted,
    // Slice 2 (D2): Character Episodic Memory, Kin/Vendetta Webs & Dynasties
    VendettaFormed,
    IntelLeaked,
    SuccessionAppointed,
    // Slice 3 (D3): Object & Site Provenance + Permanent World Scars
    WorldScarFormed,
    // Slice 4 (D4): Autonomous Non-State Actors
    CustomsSeized,
    MercenaryContracted,
    MercenaryDefected,
    CultProselytized,
    // Slice 5 (D5): Mutating Sects, Living Cities, FSM Mini-AIs & Codex-Chips
    SectFounded,
    BuildingStarted,
    BuildingCompleted,
    FsmTransitioned,
    CodexInscribed,
    CodexAdopted,
    // Atomic Living Valley: Cellular Biosphere & Individual Human Life
    PathogenEmerged,
    OutbreakDeclared,
    HealerTreatedOutbreak,
    TownFestivalHeld,
    CitizenMilestone,
    // Policies & Orders
    PolicyFired,
    OrderExecuted,
    OrderRejected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldEvent {
    pub seq: u64,
    pub tick: u64,
    pub source_module: String,
    pub kind: EventKind,
    pub primary_entity: EntityId,
    pub secondary_entities: Vec<EntityId>,
    pub payload: serde_json::Value,
    pub chronicle_tier: ChronicleTier,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caused_by: Vec<u64>,
}
