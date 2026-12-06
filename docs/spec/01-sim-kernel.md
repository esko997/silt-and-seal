# Spec 01 — Modular Simulation Kernel & Event Bus (`sim-core`)

> **Goal:** Define a deterministic, event-sourced Rust simulation kernel whose core entity graph stays stable while domain subsystems can be **swapped or deepened over time** (e.g., upgrading a v1 salinity/yield model into full soil chemistry, geological strata, or double-entry markets) without rewriting the server, CLI, epistemic engine, or Policy DSL.

---

## 1. Architectural Principles

1. **Deterministic by Construction:** Given `(world_seed, module_manifest, event_log)`, replaying from tick `0` reproduces the exact same world state bit-for-bit. No wall-clock randomness, no unordered `HashMap` iteration (`BTreeMap` / `IndexMap` everywhere in simulation state), and per-module derived sub-PRNGs (`ChaCha8Rng::seed_from_u64(hash(world_seed, tick, module_id))`).
2. **Actor-First, Territory-Optional:** Ownership or control of a `Region` or `Site` is a mutable relation, never a prerequisite for being an `Actor`. Sovereign realms, deposed exiles, merchant syndicates, mercenary companies, and wandering cults all share the same `Actor` core.
3. **Black-Box Internal State vs. Public Surface:** Modules keep their deep math completely private (e.g., soil N-P-K/alkali/mycelial matrices) and expose only:
   - **Typed Domain Events** (for inter-module communication and the Chronicle),
   - **Named Metrics** tagged with visibility (`Hidden`, `Measured`, `SymptomOnly`), and
   - **Self-Registered Schemas** (order verbs, policy predicates/actions, symptom codes).
4. **Fast Headless Execution:** `sim-core` + `sim-modules` + `policy-dsl` have zero HTTP/LLM/UI dependencies. Phase 1 soak tests must be able to run 1,000+ ticks across a 20-region world in seconds.

---

## 2. Core Entity Graph

Every simulated object has a typed, monotonically allocated `EntityId(u64)` and an immutable `EntityKind`.

| EntityKind | Role | Structural Fields (Kernel-Owned) |
| :--- | :--- | :--- |
| `Region` | Macro province node on the world graph | `id`, `name`, `biome_tag`, `coords (x, y)` (for map layout), `site_ids` |
| `Route` | Directed/undirected edge between two `Region`s | `id`, `from_region`, `to_region`, `route_kind` (`road`, `pass`, `canal`, `salt_flat`, `spore_trail`), `base_travel_ticks` |
| `Site` | Named location inside a `Region` | `id`, `region_id`, `name`, `site_kind` (`settlement`, `granary`, `sluice`, `shrine`, `archive`, `ruin`, `vault`) |
| `Actor` | Playable or AI-controlled political/economic agent | `id`, `name`, `actor_kind` (`sovereign`, `exile`, `syndicate`, `mercenary`, `cult`), `active`, `capital_site_id: Option<EntityId>` |
| `Estate` | Socio-political bloc within a `Region` or `Actor` | `id`, `region_id`, `estate_kind` (`water_guild`, `spore_clergy`, `frontier_clan`, `iron_levy`, `scribes`, `peasantry`) |
| `Character` | Simulated named NPC holding an office or command | `id`, `name`, `home_actor_id`, `estate_id`, `office` (`governor`, `general`, `spymaster`, `high_priest`, `archivist`, `caravan_master`), `location_region_id`, `alive` |
| `Caravan` | Physical logistics convoy traversing routes | `id`, `owner_actor_id`, `master_char_id`, `location` (`AtSite` \| `OnRoute { route_id, progress }`), `cargo: BTreeMap<ResourceId, i64>` |
| `Army` | Physical military force traversing routes | `id`, `owner_actor_id`, `commander_char_id`, `location`, `strength`, `morale`, `supply_stocks` |
| `Courier` | Physical message / treatise carrier traversing routes | `id`, `sender_actor_id`, `recipient_actor_id`, `location`, `payload_id`, `stealth`, `intercepted_by: Option<EntityId>` |
| `Archive` | Physical repository of civilizational memory at a `Site` | `id`, `site_id`, `owner_actor_id`, `capacity_slots`, `entry_ids` |
| `Anomaly` | Dynamic ecological or pre-collapse hazard/phenomenon | `id`, `region_id`, `anomaly_kind`, `intensity`, `mobile` |

### Mutable Relations Table (Kernel-Owned)
Rather than embedding foreign keys inconsistently across structs, ownership and allegiance live in indexed relation maps:
- `region_controller: BTreeMap<RegionId, Option<ActorId>>`
- `site_controller: BTreeMap<SiteId, Option<ActorId>>`
- `office_assignment: BTreeMap<(EntityId, OfficeKind), CharacterId>` (e.g., `(region_id, Governor) -> char_id`)
- `actor_operatives: BTreeMap<ActorId, Vec<OperativeId>>` (spies/auditors embedded in regions or routes)

---

## 3. Extensible Component Storage & Metric Visibility

Each `SimModule` owns strongly typed Rust state structs inside the kernel's `ComponentStore` (serialized via `serde` into versioned CBOR/JSON blobs for snapshots):

```rust
pub struct ModuleId(pub &'static str); // e.g. "hydrology.v1", "soil.v1", "soil.chem_v2"

pub enum MetricVisibility {
    /// Never shown directly to agents (e.g., true soil pH, hidden pathogen virulence).
    /// Visible ONLY to the engine and the human Spectator God-Eye view.
    Hidden,
    /// Observable via physical presence, official reports, or audits (subject to epistemic fog).
    /// Example: `stocks.food`, `route.hazard`, `estate.unrest`.
    Measured,
    /// Exposed to agents only as coarse/qualitative symptom tokens unless researched/inferred.
    /// Example: `eco.salinity` emits `sym:soil_crust_white` above threshold 0.45.
    SymptomOnly,
}

pub struct MetricDescriptor {
    pub key: &'static str,          // e.g. "eco.water_table", "agri.yield_idx"
    pub entity_kind: EntityKind,
    pub visibility: MetricVisibility,
    pub unit: &'static str,
    pub policy_readable: bool,      // Can Policy DSL conditions reference this (via Epistemic Ledger)?
}
```

> **Why this matters:** When you later replace `soil.v1` with `soil.chem_v2` (adding nitrogen, phosphorus, alkali salts, and mycelial symbiosis), all internal chemistry variables are marked `Hidden` or `SymptomOnly`. The core engine, epistemic ledger, and CLI keep working unchanged—while the Web Spectator's God-Eye view can automatically inspect every `Hidden` metric in a debug drawer!

---

## 4. The `SimModule` Trait & Self-Registration

```rust
pub enum TickPhase {
    Intake = 1,
    Environment = 2,
    Logistics = 3,
    EconomyAndProduction = 4,
    SocietyAndPolitics = 5,
    EpistemicAndComms = 6,
    PolicyEvaluation = 7,
    CommitAndDispatch = 8,
}

pub struct ModuleSchema {
    pub id: ModuleId,
    pub slot: Option<&'static str>, // e.g. Some("agriculture") — enforces one active impl per slot
    pub phase: TickPhase,
    pub depends_on: Vec<&'static str>,
    pub metrics: Vec<MetricDescriptor>,
    pub symptoms: Vec<SymptomDescriptor>,
    pub order_verbs: Vec<OrderVerbSpec>,
    pub policy_predicates: Vec<PredicateSpec>,
    pub policy_actions: Vec<ActionSpec>,
}

pub trait SimModule: Send + Sync {
    fn schema(&self) -> ModuleSchema;

    /// Called during procedural Legends pre-history generation.
    fn init_legends(&mut self, ctx: &mut LegendsCtx);

    /// Called once per tick in deterministic topological order within `self.schema().phase`.
    fn tick(&mut self, ctx: &mut TickCtx);

    /// Handle explicit agent or GM orders routed to one of `self.schema().order_verbs`.
    fn handle_order(&mut self, order: &ValidatedOrder, ctx: &mut OrderCtx) -> OrderOutcome;

    /// Execute a deterministic action emitted by the Policy DSL VM.
    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx);

    /// Publish current tick's ground-truth measurements & symptom tokens for the Epistemic Engine.
    fn publish_truth(&self, world: &WorldRead, sink: &mut TruthPublishSink);

    /// Snapshot serialization for deterministic save/restore.
    fn save_state(&self) -> serde_json::Value;
    fn load_state(&mut self, value: serde_json::Value) -> Result<(), LoadError>;
}
```

### Example: Swappable Fidelity Tiers (`slot = "agriculture"`)

| Aspect | `agriculture.v1` (Phase 1) | `agriculture.soil_chem_v2` (Future Deepening) |
| :--- | :--- | :--- |
| **Hidden State** | `salinity: f32`, `fertility: f32`, `spore_blight: f32` | `n_ppm`, `p_ppm`, `alkali_meq`, `organic_carbon`, `mycelial_strain`, `soil_strata_porosity`, `crop_cultivar` |
| **Inputs Consumed** | Events `CanalIrrigated`, `WaterTableShifted`, `SporeDrift` | Same events + `AshAmendmentApplied`, `CropRotated`, `FallowSeason` |
| **Outputs Emitted** | `HarvestProduced { site_id, sustenance }` + symptom tokens (`sym:soil_crust_white`, `sym:stunted_stalks`) | Same `HarvestProduced` event + richer symptom tokens (`sym:leaf_chlorosis`, `sym:bitter_grain`, `sym:mycelial_bloom`) |
| **Agent Interaction** | `order experiment`, `set_ration`, irrigation policies | Same + new self-registered orders (`order amend_soil`, `order rotate_crop`) discovered organically through experiments! |

---

## 5. Deterministic 8-Phase Tick Pipeline

Every simulation tick `T` executes these 8 phases in strict order:

1. **`Intake`:** Dequeue accepted BYOA agent `Order`s (within decree cooldowns) and GM injections; route each to its owning `SimModule::handle_order`. Emit `OrderExecuted` / `OrderFailed` events.
2. **`Environment`:** Advance weather/seasons, hydrology/aquifers, soil/ecology, pre-collapse infrastructure wear, and anomaly movement. Emit environmental events (`StormFormed`, `AquiferDropped`, `SporeCloudDrifted`, `SluiceFailed`).
3. **`Logistics`:** Advance physical `Caravan`, `Army`, and `Courier` positions along `Route` edges (modulated by weather/route hazards). Consume army supplies; trigger foraging/pillaging if unsupplied; resolve route encounters (banditry, blockades, army clashes, border courier inspections).
4. **`EconomyAndProduction`:** Run harvests, salvage extraction, spore collection, spoilage, site upkeep, and caravan loading/unloading at destination sites.
5. **`SocietyAndPolitics`:** Update `Estate` wealth/influence/unrest; tick `Character` ambitions, loyalty drift, **skimming/embezzlement** (creating concrete deception incentives!), succession/deaths, coup plots, cultural/memetic diffusion across active routes, and `Archive` literacy/decay.
6. **`EpistemicAndComms`:** Generate provincial & entity dispatches (applying incentive-driven falsification rules from Spec 02), deliver arrived `Courier`s, resolve spy interceptions/forgeries and `Auditor` inspections, and commit updates to every actor's `EpistemicLedger`.
7. **`PolicyEvaluation`:** Run each active `Actor`'s Policy DSL rules against **their own `EpistemicLedger`**. Enqueue resulting domestic/defensive actions into `SimModule::apply_policy_action` and emit `WakeAlert` events.
8. **`CommitAndDispatch`:** Append all tick events to SQLite (`events` table), write periodic full snapshots (e.g., every 50 ticks), push structured diffs over WebSocket to Web/TUI spectators, and notify the Wake-Up Scheduler of pending interrupts/periodic wake-ups.

---

## 6. Event Bus & Typed Chronicle Events

Modules never mutate another module's private components directly. Instead, `TickCtx` provides a deterministic ordered `EventBus`:

```rust
pub struct WorldEvent {
    pub seq: u64,               // Monotonic within world
    pub tick: u64,
    pub source_module: ModuleId,
    pub kind: EventKind,        // Typed enum: HarvestFailed, SkimCommitted, CourierIntercepted, CoupLaunched, ...
    pub primary_entity: EntityId,
    pub secondary_entities: Vec<EntityId>,
    pub payload: serde_json::Value,
    pub chronicle_tier: ChronicleTier, // Silent | Minor | Notable | Historic
}
```

- **Intra-Tick Visibility:** Events emitted in Phase `N` are readable by modules in Phases `N+1..8` (and next tick's earlier phases).
- **Chronicle Filtering:** `Notable` and `Historic` events automatically feed the Web/TUI Chronicle timeline and Legends viewer without extra glue code.

---

## 7. Procedural "Legends" Pre-History Generator

Before Tick `0`, `LegendsGenerator::generate(seed, config)` constructs a lived-in world:

1. **Macro-Geography (`12–24` Regions in v1):** Planar-ish organic graph with 2–3 distinct hydrological basins (shared aquifers!), choke-point mountain passes, salt flats, and ancient canal corridors.
2. **Pre-Collapse Layer:** Places 3–6 decaying ancient infrastructure sites (sluice gates, geothermal pumps, relay spires) and dormant ecological niches.
3. **Coarse Pre-History (`200–400` accelerated years):** Runs a lightweight version of the `Environment` + `Society` modules with 2–3 precursor empires that rise, over-irrigate an aquifer, trigger an ecological collapse, and splinter—leaving behind:
   - Salinized borderlands, dried canals, and ruined archives with recoverable ancient fragments.
   - Pre-existing rival creeds/taboos and historical grievances baked into regional estates.
4. **Actor Seeding (Tick `0`):** Spawns 4–8 starting Sovereign `Actor`s in habitable basins with initial Estates, named Officials, modest Archives, and an initial (partially incomplete!) Epistemic Ledger of their own realm and immediate neighbors.

---

## 8. Persistence & Replay (SQLite)

All world state lives in a single WAL-mode SQLite file per run (`runs/<world_id>.db`):

| Table | Purpose |
| :--- | :--- |
| `world_meta` | `world_id`, `seed`, `module_manifest_json`, `tick_rate_ms`, `current_tick`, `paused` |
| `snapshots` | Periodic full `WorldStore` + all `SimModule` states + all `EpistemicLedger`s (for instant startup & timeline scrubbing) |
| `events` | Append-only `WorldEvent` log indexed by `(tick, seq)` and `chronicle_tier` |
| `couriers_archive` | Full history of original vs. spy-altered courier messages (for Web spectator diff view) |
| `agent_thoughts` | Optional private reasoning logs submitted via `silt thought` |
| `gm_actions` | Audit trail of every human Game Master intervention |

### Phase 1 Soak-Test Acceptance Gate
Before connecting any LLM or building the Web UI, a headless binary (`sim-soak`) must execute 1,000 ticks deterministically across 5 random seeds with heuristic policy bots and verify:
- Zero panics, deterministic hash parity on replay.
- Measurable emergence of at least 4 of the 5 pillars per run: ecological yield collapse, official skimming detected by audit, caravan supply disruption, heresy/estate unrest, and at least one coup or territorial fracture.
