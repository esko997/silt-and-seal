use crate::archive::ArchiveEntry;
use crate::epistemic::{
    BeliefRecord, ContradictionFlag, DeliveredCourier, EpistemicDiffReport, SymptomBelief,
};
use crate::events::{OrderOutcome, WakeAlert, WakeReason, WorldEvent};
use crate::ids::*;
use crate::schema::{ActionSpec, MetricDescriptor, OrderVerbSpec, PredicateSpec, SymptomDescriptor};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiErrorBody {
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RoyalAgenda {
    pub doing: String,
    pub why: String,
    pub next: String,
    pub updated_tick: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RoyalAgendaUpdateRequest {
    #[serde(default)]
    pub clear: bool,
    #[serde(default)]
    pub doing: String,
    #[serde(default)]
    pub why: String,
    #[serde(default)]
    pub next: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RoyalAgendaResponse {
    pub tick: u64,
    pub agenda: Option<RoyalAgenda>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiltLangExecRequest {
    pub program: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiltLangStmtOutput {
    pub stmt: String,
    pub ok: bool,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiltLangExecResponse {
    pub tick: u64,
    pub results: Vec<SiltLangStmtOutput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveSearchHit {
    pub archive_id: ArchiveId,
    pub site_id: SiteId,
    pub entry_id: String,
    pub title: String,
    pub clarity: f64,
    pub score: f64,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveSearchResponse {
    pub tick: u64,
    pub query: String,
    pub hits: Vec<ArchiveSearchHit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChronicleDispatch {
    pub id: u64,
    pub from_tick: u64,
    pub to_tick: u64,
    pub model: String,
    pub headline: String,
    pub body: String,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub spotlight_region: Option<RegionId>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub created_at_epoch: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChronicleDispatchRequest {
    pub from_tick: u64,
    pub to_tick: u64,
    pub model: String,
    pub headline: String,
    pub body: String,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub spotlight_region: Option<RegionId>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorStatusResponse {
    pub world_id: String,
    pub tick: u64,
    pub season: Season,
    pub paused: bool,
    pub actor_id: ActorId,
    pub actor_name: String,
    pub actor_kind: ActorKind,
    #[serde(default = "default_true")]
    pub active: bool,
    pub controlled_regions: Vec<RegionId>,
    pub decree_used_this_season: u32,
    pub decree_limit_per_season: u32,
    pub bureaucratic_load: usize,
    pub bureaucratic_capacity: usize,
    pub unread_couriers: usize,
    pub archive_entries_used: usize,
    pub archive_slots_total: usize,
    pub alerts: Vec<WakeAlert>,
    pub contradictions: Vec<ContradictionFlag>,
    pub recent_experiments: Vec<String>,
    #[serde(default)]
    pub agenda: Option<RoyalAgenda>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapRegionSummary {
    pub id: RegionId,
    pub name: String,
    pub basin_id: u32,
    pub biome_tag: String,
    pub coords: (i32, i32),
    pub controller: Option<ActorId>,
    pub ep_stamp: Option<String>,
    pub food_days: Option<i64>,
    pub symptoms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapRouteSummary {
    pub id: RouteId,
    pub name: String,
    pub from_region: RegionId,
    pub to_region: RegionId,
    pub route_kind: RouteKind,
    pub base_travel_ticks: u32,
    pub hazard: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MapResponse {
    pub tick: u64,
    pub regions: Vec<MapRegionSummary>,
    pub routes: Vec<MapRouteSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectResponse {
    pub tick: u64,
    pub entity_id: EntityId,
    pub entity_kind: EntityKind,
    pub name: String,
    pub summary: BTreeMap<String, FieldValue>,
    /// Agent-redacted epistemic beliefs (DeceptionTrace ALWAYS stripped).
    pub fields: BTreeMap<String, BeliefRecord>,
    pub symptoms: Vec<SymptomBelief>,
    pub contradictions: Vec<ContradictionFlag>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerStockRow {
    pub region_id: RegionId,
    pub region_name: String,
    pub ep_stamp: String,
    pub food: Option<i64>,
    pub water: Option<i64>,
    pub salvage: Option<i64>,
    pub spores: Option<i64>,
    pub food_days: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerCaravanRow {
    pub id: CaravanId,
    pub owner_actor_id: ActorId,
    pub location: String,
    pub dest_site_id: SiteId,
    pub declared_cargo: BTreeMap<ResourceKind, i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerArmyRow {
    pub id: ArmyId,
    pub name: String,
    pub owner_actor_id: ActorId,
    pub location: String,
    pub strength: i64,
    pub morale: f64,
    pub food_supply: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LedgerResponse {
    pub tick: u64,
    pub stocks: Vec<LedgerStockRow>,
    pub caravans: Vec<LedgerCaravanRow>,
    pub armies: Vec<LedgerArmyRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourtEstateRow {
    pub id: EstateId,
    pub region_id: RegionId,
    pub estate_kind: EstateKind,
    pub influence: f64,
    pub loyalty: f64,
    pub wealth: i64,
    pub unrest: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourtCharacterRow {
    pub id: CharacterId,
    pub name: String,
    pub office: OfficeKind,
    pub location_region_id: RegionId,
    pub alive: bool,
    pub perceived_loyalty: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourtResponse {
    pub tick: u64,
    pub estates: Vec<CourtEstateRow>,
    pub characters: Vec<CourtCharacterRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveIndexItem {
    pub archive_id: ArchiveId,
    pub site_id: SiteId,
    pub region_id: RegionId,
    pub entry_id: String,
    pub kind: crate::archive::EntryKind,
    pub clarity: f64,
    pub tags: Vec<String>,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveListResponse {
    pub tick: u64,
    pub entries: Vec<ArchiveIndexItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveReadResponse {
    pub archive_id: ArchiveId,
    pub site_id: SiteId,
    pub entry: ArchiveEntry,
    pub rendered_body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchiveWriteRequest {
    pub site_id: SiteId,
    pub entry_id: String,
    pub tags: Vec<String>,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicySummary {
    pub name: String,
    pub priority: u32,
    pub cooldown: u64,
    pub source: String,
    pub created_tick: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyListResponse {
    pub tick: u64,
    pub bureaucratic_load: usize,
    pub bureaucratic_capacity: usize,
    pub policies: Vec<PolicySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicySourceRequest {
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PolicyValidateResponse {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
    pub bureaucratic_load: usize,
    pub bureaucratic_capacity: usize,
    pub would_match_now: Vec<EntityId>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderSubmitRequest {
    pub verb: String,
    pub params: BTreeMap<String, FieldValue>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderSubmitResponse {
    pub order_id: u64,
    pub queued_for_tick: u64,
    pub decree_used_this_season: u32,
    pub decree_limit_per_season: u32,
    pub immediate_outcome: Option<OrderOutcome>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourierSendRequest {
    pub to_actor: ActorId,
    pub subject: String,
    pub body: String,
    pub attach_entry: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CourierInboxResponse {
    pub tick: u64,
    pub couriers: Vec<DeliveredCourier>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThoughtSubmitRequest {
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThoughtRecord {
    pub tick: u64,
    pub actor_id: ActorId,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakeTicket {
    pub actor_id: ActorId,
    pub tick: u64,
    pub season: Season,
    pub reasons: Vec<WakeReason>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaHelpResponse {
    pub metrics: Vec<MetricDescriptor>,
    pub symptoms: Vec<SymptomDescriptor>,
    pub order_verbs: Vec<OrderVerbSpec>,
    pub policy_predicates: Vec<PredicateSpec>,
    pub policy_actions: Vec<ActionSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GmClockRequest {
    pub action: String, // "pause" | "resume" | "step" | "set_tick_ms"
    pub steps: Option<u64>,
    pub tick_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GmInjectRequest {
    pub kind: String, // "drought" | "blight" | "rumor" | "forged_courier" | "succession_crisis"
    pub region_id: Option<RegionId>,
    pub from_actor: Option<ActorId>,
    pub to_actor: Option<ActorId>,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectatorActorInfo {
    pub id: ActorId,
    pub name: String,
    pub actor_kind: ActorKind,
    pub active: bool,
    pub region_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectatorStateResponse {
    pub world_id: String,
    pub seed: u64,
    pub tick: u64,
    pub season: Season,
    pub paused: bool,
    pub tick_ms: u64,
    pub state_hash: String,
    pub actors: Vec<SpectatorActorInfo>,
    pub region_count: usize,
    pub active_caravans: usize,
    pub active_armies: usize,
    pub active_couriers: usize,
    pub recent_chronicle: Vec<WorldEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpectatorDiffWrap {
    pub report: EpistemicDiffReport,
}
