use crate::graph::EntityGraph;
use crate::truth::{EpistemicLedger, TruthRegistry};
use policy_dsl::{CompiledFsm, CompiledPolicy, PolicyCooldowns, PolicyTraceEntry};
use protocol::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Per-seed randomized black-box ecology & weird-physics couplings.
/// Hidden from agents so they must discover causal laws empirically.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldPhysicsProfile {
    /// Which field treatment tag neutralizes alkali soil crust in this world.
    pub alkali_remedy: String,
    /// Which field treatment tag worsens alkali crust (trap!).
    pub alkali_aggravant: String,
    /// Which treatment turns spore haze into harvestable resin vs. triggering blight.
    pub spore_stabilizer: String,
    pub spore_blight_trigger: String,
    /// Sluice pressure tolerance threshold before wear/failure accelerates.
    pub sluice_stress_threshold: f64,
    /// Sensitivity of crops to soil salinity in this world.
    pub salinity_yield_penalty: f64,
}

impl WorldPhysicsProfile {
    pub fn from_seed(seed: u64) -> Self {
        let remedies = ["mix_ash", "reed_fallow", "silt_leach", "gypsum_dust"];
        let r_idx = (seed as usize) % remedies.len();
        let a_idx = (r_idx + 1 + ((seed >> 8) as usize % (remedies.len() - 1))) % remedies.len();

        let spore_acts = ["brine_mist", "smoke_cure", "chalk_ring", "cool_shade"];
        let s_idx = ((seed >> 16) as usize) % spore_acts.len();
        let b_idx = (s_idx + 1) % spore_acts.len();

        Self {
            alkali_remedy: remedies[r_idx].to_string(),
            alkali_aggravant: remedies[a_idx].to_string(),
            spore_stabilizer: spore_acts[s_idx].to_string(),
            spore_blight_trigger: spore_acts[b_idx].to_string(),
            sluice_stress_threshold: 0.65 + ((seed >> 24) % 20) as f64 * 0.01,
            salinity_yield_penalty: 0.70 + ((seed >> 32) % 25) as f64 * 0.01,
        }
    }
}

/// Concrete incentive-driven deception intent emitted by a simulation module.
/// Epistemic dispatch NEVER fabricates a lie unless a matching `DeceptionIntent` exists.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeceptionIntent {
    pub tick: u64,
    pub target_actor_id: ActorId,
    pub entity_id: EntityId,
    pub field: String,
    pub perpetrator: EntityId,
    pub motive: DeceptionMotive,
    pub delta_add: Option<f64>,
    pub override_value: Option<FieldValue>,
    pub summary: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EventBus {
    pub next_seq: u64,
    pub current_tick_events: Vec<WorldEvent>,
    pub previous_tick_events: Vec<WorldEvent>,
    pub history: Vec<WorldEvent>,
    pub deception_intents: Vec<DeceptionIntent>,
}

impl EventBus {
    pub fn begin_tick(&mut self) {
        self.previous_tick_events = std::mem::take(&mut self.current_tick_events);
        self.deception_intents.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit_with_causes(
        &mut self,
        tick: u64,
        source_module: impl Into<String>,
        kind: EventKind,
        primary_entity: EntityId,
        secondary_entities: Vec<EntityId>,
        payload: serde_json::Value,
        chronicle_tier: ChronicleTier,
        caused_by: Vec<u64>,
    ) -> u64 {
        self.next_seq += 1;
        let ev = WorldEvent {
            seq: self.next_seq,
            tick,
            source_module: source_module.into(),
            kind,
            primary_entity,
            secondary_entities,
            payload,
            chronicle_tier,
            caused_by,
        };
        self.current_tick_events.push(ev.clone());
        self.history.push(ev);
        self.next_seq
    }

    #[allow(clippy::too_many_arguments)]
    pub fn emit(
        &mut self,
        tick: u64,
        source_module: impl Into<String>,
        kind: EventKind,
        primary_entity: EntityId,
        secondary_entities: Vec<EntityId>,
        payload: serde_json::Value,
        chronicle_tier: ChronicleTier,
    ) -> u64 {
        let caused_by =
            self.inferred_causal_parents(tick, kind, primary_entity, &secondary_entities);
        self.emit_with_causes(
            tick,
            source_module,
            kind,
            primary_entity,
            secondary_entities,
            payload,
            chronicle_tier,
            caused_by,
        )
    }

    fn inferred_causal_parents(
        &self,
        tick: u64,
        kind: EventKind,
        primary_entity: EntityId,
        secondary_entities: &[EntityId],
    ) -> Vec<u64> {
        let mut causes = Vec::with_capacity(2);
        let mut seen_kinds: [Option<EventKind>; 2] = [None, None];

        for cand in self.history.iter().rev().take(120) {
            if tick.saturating_sub(cand.tick) > 200 {
                break;
            }
            if !Self::events_share_entity(
                primary_entity,
                secondary_entities,
                cand.primary_entity,
                &cand.secondary_entities,
            ) {
                continue;
            }
            if !Self::is_causal_parent_kind(kind, cand.kind) {
                continue;
            }
            if seen_kinds.iter().any(|k| *k == Some(cand.kind)) {
                continue;
            }
            seen_kinds[causes.len()] = Some(cand.kind);
            causes.push(cand.seq);
            if causes.len() >= 2 {
                break;
            }
        }
        causes
    }

    fn events_share_entity(
        a_primary: EntityId,
        a_secondary: &[EntityId],
        b_primary: EntityId,
        b_secondary: &[EntityId],
    ) -> bool {
        if a_primary == b_primary {
            return true;
        }
        if b_secondary.contains(&a_primary) || a_secondary.contains(&b_primary) {
            return true;
        }
        a_secondary.iter().any(|e| b_secondary.contains(e))
    }

    fn is_causal_parent_kind(effect: EventKind, cause: EventKind) -> bool {
        match effect {
            EventKind::ArmyMutinied
            | EventKind::CoupLaunched
            | EventKind::SovereignExiled
            | EventKind::ActorAbdicated
            | EventKind::ExileRevoltIncited
            | EventKind::MercenaryDefected => matches!(
                cause,
                EventKind::ContradictionDetected
                    | EventKind::AuditDiscrepancyFound
                    | EventKind::SkimCommitted
                    | EventKind::FailureHidden
                    | EventKind::PriceSpike
                    | EventKind::CurrencyDebased
                    | EventKind::DebtDefaulted
                    | EventKind::UnrestSpike
                    | EventKind::OfficialPurged
                    | EventKind::VendettaFormed
                    | EventKind::BattleResolved
                    | EventKind::RegionCaptured
                    | EventKind::HarvestFailed
                    | EventKind::GranaryLooted
            ),
            EventKind::UnrestSpike
            | EventKind::HeresyEmerged
            | EventKind::CreedSchism
            | EventKind::SectFounded => matches!(
                cause,
                EventKind::HarvestFailed
                    | EventKind::PriceSpike
                    | EventKind::CurrencyDebased
                    | EventKind::DebtDefaulted
                    | EventKind::OutbreakDeclared
                    | EventKind::ContagionSpread
                    | EventKind::OfficialPurged
                    | EventKind::SkimCommitted
                    | EventKind::GranaryLooted
                    | EventKind::RefugeeArrived
                    | EventKind::CultProselytized
                    | EventKind::WorldScarFormed
            ),
            EventKind::OfficialPurged | EventKind::VendettaFormed => matches!(
                cause,
                EventKind::AuditDiscrepancyFound
                    | EventKind::ContradictionDetected
                    | EventKind::SkimCommitted
                    | EventKind::FailureHidden
                    | EventKind::CoupLaunched
                    | EventKind::OfficialPurged
                    | EventKind::StashSeized
                    | EventKind::IntelLeaked
            ),
            EventKind::OutbreakDeclared
            | EventKind::ContagionSpread
            | EventKind::PathogenEmerged => matches!(
                cause,
                EventKind::RefugeeArrived
                    | EventKind::RefugeeWaveSpawned
                    | EventKind::ContagionSpread
                    | EventKind::PathogenEmerged
                    | EventKind::OutbreakDeclared
                    | EventKind::SporeCloudDrifted
                    | EventKind::AquiferShifted
                    | EventKind::StormFormed
                    | EventKind::HarvestFailed
            ),
            EventKind::HealerTreatedOutbreak => matches!(
                cause,
                EventKind::OutbreakDeclared
                    | EventKind::ContagionSpread
                    | EventKind::PathogenEmerged
            ),
            EventKind::BattleResolved
            | EventKind::RegionCaptured
            | EventKind::ArmyMoved
            | EventKind::CaravanRaided
            | EventKind::GranaryLooted => matches!(
                cause,
                EventKind::ArmyMoved
                    | EventKind::ArmyForaged
                    | EventKind::BattleResolved
                    | EventKind::RegionCaptured
                    | EventKind::CoupLaunched
                    | EventKind::ExileRevoltIncited
                    | EventKind::MercenaryContracted
                    | EventKind::UnrestSpike
                    | EventKind::PriceSpike
                    | EventKind::HarvestFailed
                    | EventKind::OrderExecuted
                    | EventKind::PolicyFired
                    | EventKind::CitizenMilestone
            ),
            EventKind::ArchiveCaptured | EventKind::ArchiveBurned | EventKind::ArchiveStolen => {
                matches!(
                    cause,
                    EventKind::RegionCaptured
                        | EventKind::BattleResolved
                        | EventKind::CoupLaunched
                        | EventKind::UnrestSpike
                        | EventKind::CourierIntercepted
                )
            }
            EventKind::PriceSpike
            | EventKind::DebtDefaulted
            | EventKind::CurrencyDebased
            | EventKind::CustomsSeized => matches!(
                cause,
                EventKind::CurrencyDebased
                    | EventKind::DebtBorrowed
                    | EventKind::DebtDefaulted
                    | EventKind::HarvestFailed
                    | EventKind::CaravanRaided
                    | EventKind::OutbreakDeclared
                    | EventKind::ContagionSpread
                    | EventKind::RegionCaptured
                    | EventKind::BattleResolved
                    | EventKind::InfrastructureFailed
                    | EventKind::StormFormed
                    | EventKind::TariffEvaded
                    | EventKind::OrderExecuted
            ),
            EventKind::MerchantArbitrageDispatched | EventKind::DebtBorrowed => matches!(
                cause,
                EventKind::PriceSpike
                    | EventKind::HarvestFailed
                    | EventKind::CurrencyDebased
                    | EventKind::CaravanRaided
            ),
            EventKind::RefugeeWaveSpawned | EventKind::RefugeeArrived => matches!(
                cause,
                EventKind::RefugeeWaveSpawned
                    | EventKind::PriceSpike
                    | EventKind::HarvestFailed
                    | EventKind::OutbreakDeclared
                    | EventKind::ContagionSpread
                    | EventKind::RegionCaptured
                    | EventKind::BattleResolved
                    | EventKind::StormFormed
                    | EventKind::WorldScarFormed
                    | EventKind::UnrestSpike
                    | EventKind::AquiferShifted
            ),
            EventKind::HarvestFailed
            | EventKind::InfrastructureFailed
            | EventKind::WorldScarFormed => matches!(
                cause,
                EventKind::StormFormed
                    | EventKind::AquiferShifted
                    | EventKind::SporeCloudDrifted
                    | EventKind::InfrastructureWorn
                    | EventKind::InfrastructureFailed
                    | EventKind::BattleResolved
                    | EventKind::CoupLaunched
                    | EventKind::ExperimentResolved
                    | EventKind::ArchiveBurned
            ),
            EventKind::BuildingCompleted
            | EventKind::CodexAdopted
            | EventKind::ExperimentResolved => matches!(
                cause,
                EventKind::BuildingStarted
                    | EventKind::CodexInscribed
                    | EventKind::CitizenMilestone
                    | EventKind::OrderExecuted
                    | EventKind::PolicyFired
                    | EventKind::HarvestProduced
            ),
            EventKind::TownFestivalHeld => matches!(
                cause,
                EventKind::CitizenMilestone
                    | EventKind::HarvestProduced
                    | EventKind::BuildingCompleted
                    | EventKind::HealerTreatedOutbreak
                    | EventKind::LegendsMilestone
            ),
            EventKind::CitizenMilestone => matches!(
                cause,
                EventKind::CitizenMilestone
                    | EventKind::OrderExecuted
                    | EventKind::PolicyFired
                    | EventKind::HarvestProduced
                    | EventKind::BattleResolved
                    | EventKind::RegionCaptured
                    | EventKind::BuildingCompleted
                    | EventKind::OutbreakDeclared
                    | EventKind::PriceSpike
            ),
            EventKind::AuditDiscrepancyFound
            | EventKind::ContradictionDetected
            | EventKind::StashSeized => matches!(
                cause,
                EventKind::SkimCommitted
                    | EventKind::FailureHidden
                    | EventKind::TariffEvaded
                    | EventKind::CourierAltered
                    | EventKind::CourierIntercepted
                    | EventKind::AuditDispatched
                    | EventKind::OrderRejected
                    | EventKind::IntelLeaked
            ),
            EventKind::CourierAltered | EventKind::CourierDelivered => matches!(
                cause,
                EventKind::DispatchSent | EventKind::CourierIntercepted | EventKind::CourierAltered
            ),
            _ => false,
        }
    }

    pub fn push_deception(&mut self, intent: DeceptionIntent) {
        self.deception_intents.push(intent);
    }

    pub fn events_of_kind(&self, kind: EventKind) -> impl Iterator<Item = &WorldEvent> {
        self.current_tick_events
            .iter()
            .chain(self.previous_tick_events.iter())
            .filter(move |e| e.kind == kind)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MercenaryContract {
    pub merc_actor_id: ActorId,
    pub employer_actor_id: ActorId,
    pub coin_per_season: f64,
    pub until_tick: u64,
    pub target_region: Option<RegionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSiegeInfo {
    pub region_id: RegionId,
    pub levy_id: u32,
    pub attacker_actor_id: ActorId,
    pub defender_actor_id: Option<ActorId>,
    pub ticks: u16,
    pub required_ticks: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldState {
    pub world_id: String,
    pub seed: u64,
    pub tick: u64,
    pub physics: WorldPhysicsProfile,
    pub graph: EntityGraph,
    pub truth: TruthRegistry,
    pub ledgers: BTreeMap<ActorId, EpistemicLedger>,
    pub policies: BTreeMap<ActorId, Vec<CompiledPolicy>>,
    pub policy_cooldowns: PolicyCooldowns,
    pub pending_orders: Vec<Order>,
    pub next_order_id: u64,
    /// Per-actor report dispatch interval (ticks), configurable by Policy DSL.
    pub report_intervals: BTreeMap<RegionId, u64>,
    /// Per-region ration multiplier (0.4..1.2), set by Policy DSL.
    pub region_rations: BTreeMap<RegionId, f64>,
    /// Per-region tax rate (0.05..0.50), set by Policy DSL.
    pub region_taxes: BTreeMap<RegionId, f64>,
    /// Per-route tariff rate by resource.
    #[serde(with = "protocol::vec_map")]
    pub route_tariffs: BTreeMap<(RouteId, ResourceKind), f64>,
    /// Per-route border courier inspection probability (0.0..1.0).
    pub route_inspections: BTreeMap<RouteId, f64>,
    /// Per-region literacy (0.0..1.0), tied to archives & bureaucratic capacity.
    pub region_literacy: BTreeMap<RegionId, f64>,
    /// Number of officials purged/executed by each actor (drives Tyrant's Dilemma `HideFailure`!).
    pub actor_purge_count: BTreeMap<ActorId, u32>,
    /// Active treatments applied by policy/experiments in regions.
    pub region_treatments: BTreeMap<RegionId, Vec<String>>,
    /// Regions with halted exports for specific resources.
    pub halted_exports: BTreeMap<RegionId, Vec<ResourceKind>>,
    /// Per-actor compaction-safe Royal Agenda ("working brief"), persisted in snapshots.
    #[serde(default)]
    pub actor_agendas: BTreeMap<ActorId, RoyalAgenda>,
    /// Multi-Creed x Multi-Profession POP cohorts living at each primary Site.
    #[serde(default)]
    pub pops: BTreeMap<SiteId, Vec<PopCohort>>,
    /// Local clearing market prices & supply/demand at each Site.
    #[serde(default)]
    pub markets: BTreeMap<SiteId, SiteMarket>,
    /// Sovereign faction currencies (salvage-backed mint, purity, FX, inflation).
    #[serde(default)]
    pub currencies: BTreeMap<ActorId, CurrencyState>,
    /// Sovereign debts owed to regional Merchant Houses / Water-Guilds.
    #[serde(default)]
    pub debts: Vec<DebtRecord>,
    #[serde(default)]
    pub next_debt_id: u64,
    /// Per-site resource subsidy amounts set by standing Policy DSL or orders.
    #[serde(default, with = "protocol::vec_map")]
    pub site_subsidies: BTreeMap<(SiteId, ResourceKind), f64>,
    /// Cross-module physical stock conservation deltas applied & drained by LogisticsV1 each tick.
    #[serde(default)]
    pub pending_stock_deltas: Vec<(SiteId, ResourceKind, i64)>,
    /// Active refugee-borne spore-cough contagion countdown ticks per region.
    #[serde(default)]
    pub region_contagion_ticks: BTreeMap<RegionId, u32>,
    /// Regions whose customs/tariff revenue has been seized by a Merchant Syndicate after sovereign debt default.
    #[serde(default)]
    pub seized_customs: BTreeMap<RegionId, ActorId>,
    /// Active mercenary company contracts keyed by mercenary ActorId.
    #[serde(default)]
    pub merc_contracts: BTreeMap<ActorId, MercenaryContract>,
    /// Persistent 16x16 SimCity-style local settlement grids per Region.
    #[serde(default)]
    pub districts: BTreeMap<RegionId, DistrictGrid>,
    /// Procedural mutating local sects birthed by severe schisms.
    #[serde(default)]
    pub sects: BTreeMap<String, SectDefinition>,
    /// Classical SiltLang Finite State Machine mini-AIs installed per Actor.
    #[serde(default)]
    pub actor_fsms: BTreeMap<ActorId, Vec<CompiledFsm>>,
    /// Rolling spectator-only trace of Policy & FSM firings and `BLINDED BY LIE!` detections.
    #[serde(default)]
    pub policy_traces: Vec<PolicyTraceEntry>,
    /// 32x32 Conway-style cellular biosphere grids (water, salt, organisms, pathogens) per Region.
    #[serde(default)]
    pub biospheres: BTreeMap<RegionId, BiosphereGrid>,
    /// Living viral/microbial pathogen strains evolving across the world.
    #[serde(default)]
    pub pathogen_strains: BTreeMap<u16, PathogenStrain>,
    #[serde(default)]
    pub next_strain_id: u16,
    /// Individual named human beings simulated via compact classical FSMs.
    #[serde(default)]
    pub people: Vec<Person>,
    #[serde(default)]
    pub next_person_id: u32,
    /// Contiguous 256x256 (16x16 chunk) Far-Future Living Earth world map.
    #[serde(default)]
    pub worldmap: ContiguousWorldMap,
    /// Open-ended registry of base crafts, material processes, tech blueprints, and guild doctrines.
    #[serde(default)]
    pub skill_registry: SkillRegistry,
    /// Productive workplaces stamped on the 256x256 worldmap with rosters, wages, and I/O stocks.
    #[serde(default)]
    pub workplaces: Vec<Workplace>,
    /// Emergent physical technology blueprints discovered via composable couplers.
    #[serde(default)]
    pub tech_blueprints: Vec<TechBlueprint>,
    /// Regional electrical power grids with conductive I^2R losses and pole links.
    #[serde(default)]
    pub power_grids: BTreeMap<RegionId, PowerGridState>,
    /// Downstream per-region ideological drift, ethos, war weariness, and tension scores.
    #[serde(default)]
    pub region_ideologies: BTreeMap<RegionId, RegionIdeologyState>,
    /// Active and historical citizen levies conscripted from real living workplaces.
    #[serde(default)]
    pub levies: Vec<CitizenLevy>,
    /// Physical supply trains moving rations from home regions to deployed levies.
    #[serde(default)]
    pub supply_trains: Vec<SupplyTrain>,
    /// Rolling log of contiguous chokepoint skirmishes.
    #[serde(default)]
    pub skirmishes: Vec<ChokepointSkirmish>,
    /// Per-actor discovered/known regions (Fog of First Contact).
    #[serde(default)]
    pub known_regions_by_actor: BTreeMap<ActorId, BTreeSet<RegionId>>,
    /// Per-actor discovered/contacted actors (Fog of First Contact).
    #[serde(default)]
    pub known_actors_by_actor: BTreeMap<ActorId, BTreeSet<ActorId>>,
    /// Active and recent scouting/ranging parties exploring the 256x256 world.
    #[serde(default)]
    pub scout_parties: Vec<ScoutParty>,
    /// Historic first-contact records between isolated realms.
    #[serde(default)]
    pub first_contacts: Vec<FirstContactRecord>,
    /// Bidirectional set of region pairs connected by a physically built road corridor.
    #[serde(default)]
    pub built_corridors: BTreeSet<(RegionId, RegionId)>,
    /// Closed-loop physical commodity inventories per Region.
    #[serde(default)]
    pub region_inventories: BTreeMap<RegionId, RegionInventory>,
    /// Regional commodity spot/bid/ask market quotes.
    #[serde(default)]
    pub commodity_markets: BTreeMap<RegionId, BTreeMap<CommodityKind, CommodityQuote>>,
    /// Per-actor sovereign trade policies (tariffs, embargoes, export floors).
    #[serde(default)]
    pub trade_policies: BTreeMap<ActorId, TradePolicyState>,
    /// Active physical trade convoys transporting commodities across built corridors.
    #[serde(default)]
    pub trade_convoys: Vec<TradeConvoy>,
    /// Bilateral trade clearing house records keyed by canonical pair key.
    #[serde(default)]
    pub clearing_houses: BTreeMap<String, ClearingHouseRecord>,
    /// Active and settled commodity futures contracts.
    #[serde(default)]
    pub futures_contracts: Vec<FuturesContract>,
    /// Historical audit ledger of physical metal-backed coin minting events.
    #[serde(default)]
    pub minting_ledger: Vec<MintingLedgerEntry>,
    /// Global closed-loop physical conservation counters.
    #[serde(default)]
    pub global_conservation: ConservationCounters,
    /// Sovereign territorial land claims stamped on the contiguous 256x256 world map.
    #[serde(default)]
    pub land_claims: Vec<LandClaim>,
    /// Active border disputes where rival sovereign land claims overlap.
    #[serde(default)]
    pub border_disputes: Vec<BorderDispute>,
    /// Regional land tenure governance mode per Region.
    #[serde(default)]
    pub region_tenure: BTreeMap<RegionId, LandTenure>,
    /// Active pioneer convoys marching to found new frontier settlements.
    #[serde(default)]
    pub pioneer_convoys: Vec<PioneerConvoy>,
    /// Per-river watershed hydrology summaries.
    #[serde(default)]
    pub river_hydrology: Vec<RiverHydrologyState>,
    /// Per-region hydrological metrics along local river corridors.
    #[serde(default)]
    pub region_river_metrics: BTreeMap<RegionId, RegionRiverMetrics>,
    /// Cumulative transit tolls collected per sovereign actor.
    #[serde(default)]
    pub transit_tolls_collected: BTreeMap<ActorId, f64>,
    /// Cumulative border/embargo smuggling incidents recorded across the world.
    #[serde(default)]
    pub smuggling_incidents: u64,
    /// Active and settled sovereign bilateral credit lines between actors.
    #[serde(default)]
    pub bilateral_credits: Vec<BilateralCreditLine>,
    /// Sovereign actor whose currency currently serves as global reserve currency, if any.
    #[serde(default)]
    pub reserve_currency_actor: Option<ActorId>,
    /// Per-region household wage, spending, tax, savings, strike, and brain-drain summaries.
    #[serde(default)]
    pub household_economies: BTreeMap<RegionId, HouseholdEconomySummary>,
    /// Cumulative bullion-backed international settlement convoys completed.
    #[serde(default)]
    pub bullion_settlements_total: u64,
    /// Cumulative workplace strike events triggered across the world.
    #[serde(default)]
    pub strikes_total: u64,
    /// Cumulative skilled-worker brain-drain migrations across regions.
    #[serde(default)]
    pub brain_drain_total: u64,
    /// Per-actor durably remembered discovered resource seam IDs (survives scout party pruning).
    #[serde(default)]
    pub known_seams_by_actor: BTreeMap<ActorId, BTreeSet<u32>>,
    /// Consecutive ticks a non-capital settlement has been in demographic collapse.
    #[serde(default)]
    pub settlement_collapse_ticks: BTreeMap<RegionId, u32>,
    /// Active settlement sieges in progress (populated each tick by ConflictV2).
    #[serde(default)]
    pub active_sieges: Vec<ActiveSiegeInfo>,
    /// Conserved coin currently locked in commodity futures margin escrow.
    #[serde(default)]
    pub futures_escrow_coin: f64,
    /// CoALA + CICERO rival Theory-of-Mind dossiers keyed by canonical `"{owner}:{rival}"`.
    #[serde(default)]
    pub rival_dossiers: BTreeMap<String, RivalDossier>,
    /// Explicit tracked diplomatic promises between sovereign actors.
    #[serde(default)]
    pub diplomatic_promises: Vec<DiplomaticPromise>,
    /// Per-sovereign Turchin Cliodynamics / Structural-Demographic state.
    #[serde(default)]
    pub cliodynamics: BTreeMap<ActorId, CliodynamicsState>,
    /// Phase 4 (A4): Chartered Houses of Exchange holding conserved citizen deposits & working capital.
    #[serde(default)]
    pub exchange_houses: BTreeMap<RegionId, ExchangeHouse>,
    /// Phase 4 (A5): Physical River Sluice Dams controlling upstream retention and downstream flow.
    #[serde(default)]
    pub river_dams: BTreeMap<RegionId, RiverDam>,
    /// Phase 4 (A5): Mutable regional Civic Edicts whose wording drifts if archive upkeep lapses.
    #[serde(default)]
    pub civic_edicts: Vec<CivicEdict>,
    /// Phase 4 (A2): Domestic institutional petitions delivered to sovereigns from internal factions.
    #[serde(default)]
    pub domestic_petitions: Vec<DomesticPetition>,
}

impl WorldState {
    pub fn new(world_id: impl Into<String>, seed: u64) -> Self {
        Self {
            world_id: world_id.into(),
            seed,
            tick: 0,
            physics: WorldPhysicsProfile::from_seed(seed),
            graph: EntityGraph::default(),
            truth: TruthRegistry::default(),
            ledgers: BTreeMap::new(),
            policies: BTreeMap::new(),
            policy_cooldowns: PolicyCooldowns::default(),
            pending_orders: Vec::new(),
            next_order_id: 1,
            report_intervals: BTreeMap::new(),
            region_rations: BTreeMap::new(),
            region_taxes: BTreeMap::new(),
            route_tariffs: BTreeMap::new(),
            route_inspections: BTreeMap::new(),
            region_literacy: BTreeMap::new(),
            actor_purge_count: BTreeMap::new(),
            region_treatments: BTreeMap::new(),
            halted_exports: BTreeMap::new(),
            actor_agendas: BTreeMap::new(),
            pops: BTreeMap::new(),
            markets: BTreeMap::new(),
            currencies: BTreeMap::new(),
            debts: Vec::new(),
            next_debt_id: 1,
            site_subsidies: BTreeMap::new(),
            pending_stock_deltas: Vec::new(),
            region_contagion_ticks: BTreeMap::new(),
            seized_customs: BTreeMap::new(),
            merc_contracts: BTreeMap::new(),
            districts: BTreeMap::new(),
            sects: BTreeMap::new(),
            actor_fsms: BTreeMap::new(),
            policy_traces: Vec::new(),
            biospheres: BTreeMap::new(),
            pathogen_strains: BTreeMap::new(),
            next_strain_id: 1,
            people: Vec::new(),
            next_person_id: 1,
            worldmap: ContiguousWorldMap::default(),
            skill_registry: SkillRegistry::default(),
            workplaces: Vec::new(),
            tech_blueprints: Vec::new(),
            power_grids: BTreeMap::new(),
            region_ideologies: BTreeMap::new(),
            levies: Vec::new(),
            supply_trains: Vec::new(),
            skirmishes: Vec::new(),
            known_regions_by_actor: BTreeMap::new(),
            known_actors_by_actor: BTreeMap::new(),
            scout_parties: Vec::new(),
            first_contacts: Vec::new(),
            built_corridors: BTreeSet::new(),
            region_inventories: BTreeMap::new(),
            commodity_markets: BTreeMap::new(),
            trade_policies: BTreeMap::new(),
            trade_convoys: Vec::new(),
            clearing_houses: BTreeMap::new(),
            futures_contracts: Vec::new(),
            minting_ledger: Vec::new(),
            global_conservation: ConservationCounters::default(),
            land_claims: Vec::new(),
            border_disputes: Vec::new(),
            region_tenure: BTreeMap::new(),
            pioneer_convoys: Vec::new(),
            river_hydrology: Vec::new(),
            region_river_metrics: BTreeMap::new(),
            transit_tolls_collected: BTreeMap::new(),
            smuggling_incidents: 0,
            bilateral_credits: Vec::new(),
            reserve_currency_actor: None,
            household_economies: BTreeMap::new(),
            bullion_settlements_total: 0,
            strikes_total: 0,
            brain_drain_total: 0,
            known_seams_by_actor: BTreeMap::new(),
            settlement_collapse_ticks: BTreeMap::new(),
            active_sieges: Vec::new(),
            futures_escrow_coin: 0.0,
            rival_dossiers: BTreeMap::new(),
            diplomatic_promises: Vec::new(),
            cliodynamics: BTreeMap::new(),
            exchange_houses: BTreeMap::new(),
            river_dams: BTreeMap::new(),
            civic_edicts: Vec::new(),
            domestic_petitions: Vec::new(),
        }
    }

    /// Strict closed-loop coin supply across sovereign treasuries, living citizen savings,
    /// chartered exchange house reserves, and futures margin escrow.
    pub fn total_world_coin(&self) -> f64 {
        let treasuries: f64 = self.currencies.values().map(|c| c.treasury_coin).sum();
        let citizen_savings: f64 = self
            .people
            .iter()
            .filter(|p| p.alive)
            .map(|p| p.coin_savings)
            .sum();
        let exchange_reserves: f64 = self
            .exchange_houses
            .values()
            .map(|h| h.reserve_coin)
            .sum();
        let sum = treasuries + citizen_savings + exchange_reserves + self.futures_escrow_coin;
        (sum * 100.0).round() / 100.0
    }

    pub fn season(&self) -> Season {
        Season::for_tick(self.tick)
    }

    pub fn actor_avg_literacy(&self, actor_id: ActorId) -> f64 {
        let regs = self.graph.actor_regions(actor_id);
        if regs.is_empty() {
            return 0.25;
        }
        let sum: f64 = regs
            .iter()
            .map(|rid| self.region_literacy.get(rid).copied().unwrap_or(0.30))
            .sum();
        (sum / regs.len() as f64).clamp(0.0, 1.0)
    }

    pub fn bureaucratic_capacity(&self, actor_id: ActorId) -> usize {
        6 + (self.actor_avg_literacy(actor_id) * 8.0).floor() as usize
    }

    pub fn actor_knows_region(&self, aid: ActorId, rid: RegionId) -> bool {
        if self.known_regions_by_actor.is_empty() {
            return true;
        }
        if self.graph.region_controller.get(&rid).copied().flatten() == Some(aid) {
            return true;
        }
        self.known_regions_by_actor
            .get(&aid)
            .map(|s| s.contains(&rid))
            .unwrap_or(false)
    }

    pub fn actor_knows_actor(&self, aid: ActorId, other: ActorId) -> bool {
        if aid == other || self.known_actors_by_actor.is_empty() {
            return true;
        }
        self.known_actors_by_actor
            .get(&aid)
            .map(|s| s.contains(&other))
            .unwrap_or(false)
    }

    pub fn record_region_discovery(&mut self, aid: ActorId, rid: RegionId) -> bool {
        self.known_regions_by_actor
            .entry(aid)
            .or_default()
            .insert(rid)
    }

    pub fn record_seam_discovery(&mut self, aid: ActorId, seam_id: u32) -> bool {
        self.known_seams_by_actor
            .entry(aid)
            .or_default()
            .insert(seam_id)
    }

    pub fn actor_knows_seam(&self, aid: ActorId, seam_id: u32) -> bool {
        self.known_seams_by_actor
            .get(&aid)
            .map(|s| s.contains(&seam_id))
            .unwrap_or(false)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn record_first_contact(
        &mut self,
        a: ActorId,
        b: ActorId,
        tick: u64,
        x: u16,
        y: u16,
        rid: RegionId,
        summary: String,
    ) -> bool {
        if a == b {
            return false;
        }
        let already_contacted = self
            .first_contacts
            .iter()
            .any(|fc| (fc.actor_a == a && fc.actor_b == b) || (fc.actor_a == b && fc.actor_b == a))
            || (self
                .known_actors_by_actor
                .get(&a)
                .map(|s| s.contains(&b))
                .unwrap_or(false)
                && self
                    .known_actors_by_actor
                    .get(&b)
                    .map(|s| s.contains(&a))
                    .unwrap_or(false));

        self.known_actors_by_actor.entry(a).or_default().insert(b);
        self.known_actors_by_actor.entry(b).or_default().insert(a);
        self.known_actors_by_actor.entry(a).or_default().insert(a);
        self.known_actors_by_actor.entry(b).or_default().insert(b);

        self.record_region_discovery(a, rid);
        self.record_region_discovery(b, rid);

        // Reveal each actor's nearby controlled settlements around the contact zone (within 64 tiles)
        let nearby_a: Vec<RegionId> = self
            .worldmap
            .settlements
            .iter()
            .filter(|s| {
                s.controller_actor == Some(a)
                    && (s.x as i32 - x as i32).pow(2) + (s.y as i32 - y as i32).pow(2) <= 64 * 64
            })
            .map(|s| s.region_id)
            .collect();
        let nearby_b: Vec<RegionId> = self
            .worldmap
            .settlements
            .iter()
            .filter(|s| {
                s.controller_actor == Some(b)
                    && (s.x as i32 - x as i32).pow(2) + (s.y as i32 - y as i32).pow(2) <= 64 * 64
            })
            .map(|s| s.region_id)
            .collect();
        for ra in nearby_a {
            self.record_region_discovery(b, ra);
        }
        for rb in nearby_b {
            self.record_region_discovery(a, rb);
        }

        if already_contacted {
            return false;
        }
        self.first_contacts.push(FirstContactRecord {
            actor_a: a,
            actor_b: b,
            tick,
            x,
            y,
            discovered_region_id: rid,
            summary,
        });
        true
    }

    /// Deterministic SHA-256 hash of canonical JSON state (for replay parity tests).
    pub fn canonical_hash(&self, module_states: &BTreeMap<String, serde_json::Value>) -> String {
        let mut hasher = Sha256::new();
        let wbytes = serde_json::to_vec(self).expect("WorldState must serialize");
        let mbytes = serde_json::to_vec(module_states).expect("module_states must serialize");
        hasher.update(&wbytes);
        hasher.update(&mbytes);
        // Compact contiguous worldmap, skills & workplaces summary for rock-solid parity
        hasher.update((self.worldmap.settlements.len() as u64).to_le_bytes());
        hasher.update((self.worldmap.seams.len() as u64).to_le_bytes());
        hasher.update((self.worldmap.herds.len() as u64).to_le_bytes());
        hasher.update(self.worldmap.compact_checksum().to_le_bytes());
        hasher.update((self.skill_registry.skills.len() as u64).to_le_bytes());
        hasher.update((self.workplaces.len() as u64).to_le_bytes());
        hasher.update((self.tech_blueprints.len() as u64).to_le_bytes());
        let total_bp_watts: u64 = self
            .tech_blueprints
            .iter()
            .map(|b| b.power_watts as u64 + b.grid_watts as u64)
            .sum();
        hasher.update(total_bp_watts.to_le_bytes());
        hasher.update((self.power_grids.len() as u64).to_le_bytes());
        let total_grid_watts: u64 = self
            .power_grids
            .values()
            .map(|g| g.generated_watts as u64)
            .sum();
        hasher.update(total_grid_watts.to_le_bytes());
        hasher.update((self.region_ideologies.len() as u64).to_le_bytes());
        hasher.update((self.levies.len() as u64).to_le_bytes());
        for lv in &self.levies {
            let qx = (lv.x * 16.0).round() as i64;
            let qy = (lv.y * 16.0).round() as i64;
            hasher.update((lv.id as u64).to_le_bytes());
            hasher.update(qx.to_le_bytes());
            hasher.update(qy.to_le_bytes());
            hasher.update((lv.supply_rations as u64).to_le_bytes());
            hasher.update((lv.member_person_ids.len() as u64).to_le_bytes());
        }
        hasher.update((self.supply_trains.len() as u64).to_le_bytes());
        for st in &self.supply_trains {
            let qx = (st.x * 16.0).round() as i64;
            let qy = (st.y * 16.0).round() as i64;
            hasher.update((st.id as u64).to_le_bytes());
            hasher.update(qx.to_le_bytes());
            hasher.update(qy.to_le_bytes());
            hasher.update((st.cargo_rations as u64).to_le_bytes());
        }
        hasher.update((self.skirmishes.len() as u64).to_le_bytes());
        hasher.update((self.scout_parties.len() as u64).to_le_bytes());
        for sp in &self.scout_parties {
            let qx = (sp.x * 16.0).round() as i64;
            let qy = (sp.y * 16.0).round() as i64;
            hasher.update((sp.id as u64).to_le_bytes());
            hasher.update(qx.to_le_bytes());
            hasher.update(qy.to_le_bytes());
        }
        hasher.update((self.first_contacts.len() as u64).to_le_bytes());
        hasher.update((self.built_corridors.len() as u64).to_le_bytes());
        hasher.update((self.region_inventories.len() as u64).to_le_bytes());
        let total_inventory_stocks: u64 = self
            .region_inventories
            .values()
            .flat_map(|inv| inv.stocks.values())
            .map(|&v| v as u64)
            .sum();
        hasher.update(total_inventory_stocks.to_le_bytes());
        hasher.update((self.trade_convoys.len() as u64).to_le_bytes());
        hasher.update((self.clearing_houses.len() as u64).to_le_bytes());
        hasher.update((self.futures_contracts.len() as u64).to_le_bytes());
        hasher.update((self.minting_ledger.len() as u64).to_le_bytes());
        hasher.update(self.global_conservation.extracted.to_le_bytes());
        hasher.update(self.global_conservation.processed_in.to_le_bytes());
        hasher.update(self.global_conservation.processed_out.to_le_bytes());
        hasher.update(self.global_conservation.sunk_consumed.to_le_bytes());
        hasher.update(self.global_conservation.minted_metal.to_le_bytes());
        hasher.update(self.global_conservation.in_transit.to_le_bytes());
        hasher.update((self.land_claims.len() as u64).to_le_bytes());
        for lc in &self.land_claims {
            hasher.update((lc.id as u64).to_le_bytes());
            hasher.update(lc.actor_id.0.to_le_bytes());
            hasher.update((lc.x as u64).to_le_bytes());
            hasher.update((lc.y as u64).to_le_bytes());
            hasher.update([lc.radius, lc.is_contested as u8]);
            hasher.update(lc.contested_by.map(|a| a.0).unwrap_or(0).to_le_bytes());
        }
        hasher.update((self.border_disputes.len() as u64).to_le_bytes());
        for bd in &self.border_disputes {
            hasher.update((bd.id as u64).to_le_bytes());
            hasher.update((bd.overlap_tiles as u64).to_le_bytes());
            hasher.update((bd.tension_bonus as i64).to_le_bytes());
        }
        hasher.update((self.region_tenure.len() as u64).to_le_bytes());
        for (&rid, tenure) in &self.region_tenure {
            hasher.update(rid.0.to_le_bytes());
            hasher.update(tenure.code().as_bytes());
        }
        hasher.update((self.pioneer_convoys.len() as u64).to_le_bytes());
        for pc in &self.pioneer_convoys {
            let qx = (pc.x * 16.0).round() as i64;
            let qy = (pc.y * 16.0).round() as i64;
            hasher.update((pc.id as u64).to_le_bytes());
            hasher.update(qx.to_le_bytes());
            hasher.update(qy.to_le_bytes());
            hasher.update((pc.settler_person_ids.len() as u64).to_le_bytes());
            hasher.update((pc.timber as u64).to_le_bytes());
            hasher.update((pc.stone as u64).to_le_bytes());
            hasher.update((pc.tools as u64).to_le_bytes());
            hasher.update((pc.food as u64).to_le_bytes());
        }
        hasher.update((self.river_hydrology.len() as u64).to_le_bytes());
        for rh in &self.river_hydrology {
            hasher.update([rh.river_id]);
            hasher.update((rh.length_tiles as u64).to_le_bytes());
            hasher.update(((rh.headwater_flow * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((rh.avg_effluent * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((rh.avg_salinity * 1000.0).round() as i64).to_le_bytes());
        }
        hasher.update((self.region_river_metrics.len() as u64).to_le_bytes());
        for (&rid, rm) in &self.region_river_metrics {
            hasher.update(rid.0.to_le_bytes());
            hasher.update([rm.river_id, rm.river_pos_pct]);
            hasher.update(((rm.water_flow * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((rm.effluent * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((rm.upstream_draw * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((rm.pathogen_inflow * 1000.0).round() as i64).to_le_bytes());
        }
        hasher.update((self.transit_tolls_collected.len() as u64).to_le_bytes());
        for (&aid, &tolls) in &self.transit_tolls_collected {
            hasher.update(aid.0.to_le_bytes());
            hasher.update(((tolls * 1000.0).round() as i64).to_le_bytes());
        }
        hasher.update(self.smuggling_incidents.to_le_bytes());
        hasher.update((self.bilateral_credits.len() as u64).to_le_bytes());
        for bc in &self.bilateral_credits {
            hasher.update((bc.id as u64).to_le_bytes());
            hasher.update(bc.creditor_actor_id.0.to_le_bytes());
            hasher.update(bc.debtor_actor_id.0.to_le_bytes());
            hasher.update(((bc.principal * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((bc.interest_rate_per_season * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((bc.credit_limit * 1000.0).round() as i64).to_le_bytes());
            hasher.update(bc.issued_tick.to_le_bytes());
            hasher.update(bc.due_tick.to_le_bytes());
            hasher.update([bc.frozen as u8, bc.defaulted as u8]);
        }
        hasher.update([self.reserve_currency_actor.is_some() as u8]);
        hasher.update(
            self.reserve_currency_actor
                .map(|a| a.0)
                .unwrap_or(0)
                .to_le_bytes(),
        );
        hasher.update(self.bullion_settlements_total.to_le_bytes());
        hasher.update(self.strikes_total.to_le_bytes());
        hasher.update(self.brain_drain_total.to_le_bytes());
        hasher.update((self.known_seams_by_actor.len() as u64).to_le_bytes());
        for (&aid, seams) in &self.known_seams_by_actor {
            hasher.update(aid.0.to_le_bytes());
            hasher.update((seams.len() as u64).to_le_bytes());
            for &sid in seams {
                hasher.update(sid.to_le_bytes());
            }
        }
        hasher.update((self.settlement_collapse_ticks.len() as u64).to_le_bytes());
        for (&rid, &ticks) in &self.settlement_collapse_ticks {
            hasher.update(rid.0.to_le_bytes());
            hasher.update(ticks.to_le_bytes());
        }
        hasher.update((self.active_sieges.len() as u64).to_le_bytes());
        for sg in &self.active_sieges {
            hasher.update(sg.region_id.0.to_le_bytes());
            hasher.update((sg.levy_id as u64).to_le_bytes());
            hasher.update(sg.attacker_actor_id.0.to_le_bytes());
            hasher.update(sg.defender_actor_id.map(|a| a.0).unwrap_or(0).to_le_bytes());
            hasher.update(sg.ticks.to_le_bytes());
            hasher.update(sg.required_ticks.to_le_bytes());
        }
        hasher.update(((self.futures_escrow_coin * 1000.0).round() as i64).to_le_bytes());
        hasher.update((self.rival_dossiers.len() as u64).to_le_bytes());
        for (key, d) in &self.rival_dossiers {
            hasher.update(key.as_bytes());
            hasher.update(d.owner_actor.0.to_le_bytes());
            hasher.update(d.rival_actor.0.to_le_bytes());
            hasher.update(((d.trust_score * 1000.0).round() as i64).to_le_bytes());
            hasher.update(d.promises_kept.to_le_bytes());
            hasher.update(d.promises_broken.to_le_bytes());
            hasher.update(d.suspected_lies.to_le_bytes());
            hasher.update(d.updated_tick.to_le_bytes());
        }
        hasher.update((self.diplomatic_promises.len() as u64).to_le_bytes());
        for p in &self.diplomatic_promises {
            hasher.update(p.id.to_le_bytes());
            hasher.update(p.promisor.0.to_le_bytes());
            hasher.update(p.promisee.0.to_le_bytes());
            hasher.update(p.due_tick.to_le_bytes());
            hasher.update(p.status.code().as_bytes());
        }
        hasher.update((self.cliodynamics.len() as u64).to_le_bytes());
        for (&aid, c) in &self.cliodynamics {
            hasher.update(aid.0.to_le_bytes());
            hasher.update(c.elite_aspirants.to_le_bytes());
            hasher.update(c.elite_positions.to_le_bytes());
            hasher.update(((c.elite_overproduction_ratio * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((c.real_wage_index * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((c.fiscal_stress * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((c.political_stress_index * 1000.0).round() as i64).to_le_bytes());
            hasher.update(c.counter_elites.to_le_bytes());
            hasher.update(c.secular_phase.code().as_bytes());
            hasher.update(c.last_reform_tick.to_le_bytes());
        }
        hasher.update((self.exchange_houses.len() as u64).to_le_bytes());
        for (&rid, h) in &self.exchange_houses {
            hasher.update(rid.0.to_le_bytes());
            hasher.update(h.owner_actor.0.to_le_bytes());
            hasher.update(h.founded_tick.to_le_bytes());
            hasher.update(((h.reserve_coin * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((h.deposits_coin * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((h.loans_outstanding * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((h.interest_rate * 1000.0).round() as i64).to_le_bytes());
            hasher.update([h.run_active as u8]);
            hasher.update(h.last_run_tick.to_le_bytes());
        }
        hasher.update((self.river_dams.len() as u64).to_le_bytes());
        for (&rid, d) in &self.river_dams {
            hasher.update(rid.0.to_le_bytes());
            hasher.update(d.owner_actor.0.to_le_bytes());
            hasher.update(d.built_tick.to_le_bytes());
            hasher.update(((d.integrity * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((d.upstream_bonus * 1000.0).round() as i64).to_le_bytes());
            hasher.update(((d.downstream_cut * 1000.0).round() as i64).to_le_bytes());
        }
        hasher.update((self.civic_edicts.len() as u64).to_le_bytes());
        for e in &self.civic_edicts {
            hasher.update(e.id.to_le_bytes());
            hasher.update(e.region_id.0.to_le_bytes());
            hasher.update(e.actor_id.0.to_le_bytes());
            hasher.update(e.kind.code().as_bytes());
            hasher.update(e.enacted_tick.to_le_bytes());
            hasher.update(((e.clarity * 1000.0).round() as i64).to_le_bytes());
            hasher.update([e.drifted as u8]);
            hasher.update(e.name.as_bytes());
            hasher.update(e.drift_note.as_bytes());
        }
        hasher.update((self.domestic_petitions.len() as u64).to_le_bytes());
        for p in &self.domestic_petitions {
            hasher.update(p.id.to_le_bytes());
            hasher.update(p.tick.to_le_bytes());
            hasher.update(p.region_id.0.to_le_bytes());
            hasher.update(p.target_actor_id.0.to_le_bytes());
            hasher.update(p.faction_role.as_bytes());
            hasher.update(p.demand_kind.as_bytes());
            hasher.update(p.title.as_bytes());
            hasher.update([p.acknowledged as u8]);
        }
        hex::encode(hasher.finalize())
    }
}
