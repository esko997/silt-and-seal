# Spec 02 — Entity-Level Epistemic Ledger & Incentive-Driven Deception

> **Goal:** Specify how *Silt & Seal* models deep, full-entity-level epistemic fog (Regions, Offices, Sites, Caravans, Armies, Couriers) where **no one lies without a concrete simulated incentive**, turning intelligence discrepancies into genuine detective work for AI agents and dramatic "Truth vs. Belief" reveals for the human spectator.

---

## 1. The Two-Layer World Model

Every measurable fact in the simulation exists in two strictly separated stores:

1. **`TruthRegistry` (Engine + Spectator God-Eye Only):** Exact, live values published by every `SimModule::publish_truth` at the end of Phase 5. Agents and the Policy DSL can **never** read `TruthRegistry` directly.
2. **`EpistemicLedger` (One per `ActorId`):** The actor's entire known picture of the world. Both the `silt` CLI and the Policy DSL VM read **exclusively** from the actor's `EpistemicLedger`.

### Core Data Model

```rust
pub struct EpistemicLedger {
    pub actor_id: ActorId,
    pub entities: BTreeMap<EntityId, EntityBelief>,
    pub courier_inbox: Vec<DeliveredCourier>,
    pub contradictions: Vec<ContradictionFlag>,
}

pub struct EntityBelief {
    pub entity_id: EntityId,
    pub entity_kind: EntityKind,
    pub fields: BTreeMap<String, BeliefRecord>, // key e.g. "stocks.food", "location", "army.strength"
    pub symptoms: BTreeMap<String, SymptomBelief>,
}

pub struct BeliefRecord {
    pub value: FieldValue,
    pub observed_tick: u64,          // When the observation occurred in-world
    pub received_tick: u64,          // When the report reached this actor
    pub source: InfoSource,
    pub audit_status: AuditStatus,   // Audited | Official | FieldSighting | Unverified | Contradicted
    /// Spectator-only metadata (stripped from all agent CLI/API responses).
    pub deception_trace: Option<DeceptionTrace>,
}

pub enum InfoSource {
    DirectCapital,                   // Actor's own capital site (age 0, unmediated)
    DirectAudit(EntityId),           // Completed physical Auditor mission
    OfficialReport(CharacterId),     // Periodic dispatch from Governor / General / Warden
    CaravanReceipt(EntityId),        // Delivery/customs manifest from a Caravan
    ScoutSighting(EntityId),         // Friendly army, garrison, or border watchpost
    SpyReport(EntityId),             // Actor's own covert operative
    ForeignCourier(ActorId),         // Claim inside a diplomatic letter
    ArchiveExcerpt(EntityId),        // Pulled from a physical Archive treatise
}

pub struct DeceptionTrace {
    pub perpetrator: EntityId,       // CharacterId or ActorId
    pub motive: DeceptionMotive,
    pub true_value_at_obs: FieldValue,
    pub reported_value: FieldValue,
    pub tick_committed: u64,
}
```

---

## 2. The Core Principle: Physics Causes Fog, Incentives Cause Lies

Epistemic inaccuracy is never random static. It arises from exactly two grounded mechanisms:

### 2.1 Physical Staleness & Blindness (Zero Malice)
- **Own Capital:** Observed live (`age_ticks = 0`).
- **Own Provinces & Sites:** Governors dispatch periodic **Bureaucratic Couriers** (default every `12` ticks, configurable by policy) carrying regional stock, tax, estate, and symptom summaries. Until a new courier arrives, the actor sees the previous report with incrementing `age_ticks = current_tick - observed_tick`.
- **Moving Entities (`Caravan`, `Army`, `Courier`):** Updated only when departing a friendly site, crossing a friendly watchpost/garrison, arriving at a destination, or spotted by a scout/spy. Between sightings, `location` reflects `last_known_region` + `age_ticks`.
- **Foreign Territory:** Unobserved (`Blind`) unless covered by a trade caravan passing through, a border watchpost, a spy ring, or claims made in a foreign courier letter (marked `Unverified`).

### 2.2 Incentive-Driven Deception (Modeled Motives Only)
**If an official or caravan master has no concrete simulated motive to lie, they report exact ground truth** (delayed only by physical courier travel).

Falsification occurs *only* when an NPC's simulated actions/traits or an explicit rival espionage order produce a specific `DeceptionMotive`:

| `DeceptionMotive` | Who | Trigger Condition (Deterministic) | What Gets Falsified (Targeted Delta) |
| :--- | :--- | :--- | :--- |
| `CoverEmbezzlement` | Governor, Granary Warden | Actually skimmed `Δ` units of `food`/`salvage`/`spores` during `SocietyAndPolitics` (occurs when `greed > loyalty + audit_fear`). | Inflates `stocks.<res>` and/or pads `spoilage` by `Δ` so totals appear balanced on paper. |
| `HideFailure` | General, Governor, Sluice Warden | Real disaster occurred under their watch (e.g., army lost `>25%` strength, sluice failed, region hit riot unrest) AND `self_preservation > honor + loyalty` (amplified if the sovereign previously purged/executed officials!). | Under-reports army casualties by `30–60%`, downplays `estate.unrest` by one tier, or blames weather/bandits. |
| `EvadeTariff` | Caravan Master | Crossing a route with `tariff_rate >= 0.15` AND `greed > lawfulness`. | Under-declares `cargo.salvage` or `cargo.spores` on the customs manifest while the physical `Caravan` carries the full load. |
| `ExaggerateThreat` | Ambitious General, Frontier Warlord | `ambition > 0.65` AND their backing estate (`iron_levy`) seeks larger budgets/levies. | Inflates reported neighboring foreign garrison/army strength by `25–50%` to justify bigger levies. |
| `ConcealPlot` | Coup Conspirator, Secret Heretic | Character is actively plotting a coup or belongs to a banned underground sect. | Suppresses `heresy_pressure` and `coup_risk` symptoms in their region's dispatch. |
| `ActiveEspionage` | Rival `Actor` Spy / GM | Explicit `order spy forge` / `order spy alter_courier` / `gm inject_rumor`. | Alters intercepted courier text, swaps attached treatises, or injects targeted false scout reports. |

> **Emergent Tyrant's Dilemma:** Notice how `HideFailure` creates a classic historical trap! If a Sovereign AI ruthlessly executes every Governor or General who delivers bad news, surviving officials' `self_preservation` fear spikes—causing them to start hiding famines, crop blights, and military defeats until the entire empire collapses overnight!

---

## 3. Cross-Source Reconciliation & Detective Clues

Because deception is localized to the lying official's own dispatches, **independent physical flows expose lies automatically**:

1. **Manifest vs. Granary Gap (`manifest_gap`):**
   - Caravan #14 delivers `150 food` to `ash_hollow` and returns to the capital with an honest `CaravanReceipt`.
   - Governor Kestrel's next report claims `ash_hollow` only holds `340` when expected post-delivery minus consumption should be `430` (or vice versa—claims `430` while Caravan #14's crew notes `sym:granary_half_empty`).
   - The Epistemic Engine computes `manifest_gap` and tags the field `audit_status: Contradicted`, appending a `ContradictionFlag` visible in `silt status` and queryable by Policy DSL (`manifest_gap > 0.15`).
2. **Scout vs. General Clash:** A border watchpost sees a rival garrison of `~120`, while an ambitious General reports `~220`. Both records are retained in the field's discrepancy history so an observant agent (or an audit) can spot the inflation.
3. **Courier Seal Anomalies:** A clumsily altered courier arrives with `sym:wax_seal_remelted` or `age_ticks` far exceeding normal route travel time despite clear weather—tipping off the recipient that a spy intercepted it!

---

## 4. Physical Audits & Counter-Intelligence

Agents resolve suspicion through concrete, costly physical actions:

- **`order audit <region_id>` (or Policy action `dispatch_auditor`):**
  - Spawns a physical `Auditor` operative traveling from `capital -> target_region` along routes (subject to weather delays—and if a desperate corrupt governor discovers the auditor coming, high-ambition/high-greed governors can even attempt bribery or ambush!).
  - **On Honest Completion:**
    - Overwrites the actor's `EpistemicLedger` for that region, its sites, and its local office with `source: DirectAudit`, `audit_status: Audited`, revealing exact `Measured` metrics (`stocks`, `strength`, `unrest`, `tax_collected`).
    - Automatically compares against the last `OfficialReport`; any `DeceptionTrace` discovered emits `AuditDiscrepancyFound` (a high-priority wake-up interrupt naming the official and exact delta!).
    - Raises `audit_fear` in that region and adjacent regions for `40` ticks (suppressing skimming).
  - **Systemic Tradeoff:** Auditing costs `salvage`/`sustenance` stipend AND reduces local Estate loyalty (`-0.08` to `-0.15` for the audited official's estate). Constant paranoid auditing of honest provinces provokes aristocratic rebellion!
- **Internal Counter-Spies (`order spy embed <region_id>`):** Slower and subtler than open audits; periodically sends covert `SpyReport`s without angering estates, capable of catching `ConcealPlot` conspirators before a coup fires.

---

## 5. Physicalized Couriers & Information Warfare

Every diplomatic message, treatise transfer, and bureaucratic report is a physical `Courier` entity:

```rust
pub struct CourierPayload {
    pub payload_id: EntityId,
    pub true_sender: ActorId,
    pub claimed_sender: ActorId,          // Differs from true_sender if forged
    pub intended_recipient: ActorId,
    pub subject: String,
    pub body: String,                     // Pure prose (for diplomacy) or structured report
    pub attached_treatise: Option<TreatiseCopy>,
    pub tampered: bool,                   // Spectator flag + drives seal_integrity check
    pub seal_integrity: SealState,        // Intact | Suspicious | Broken
}
```

### Interception Mechanics (Route & Border Checkpoints)
When a `Courier` traverses a `Route` or `Region` where another Actor has an active spy (`order spy watch_route <route_id>`) or a border `inspect_couriers(rate)` policy:
1. **Detection Roll:** Deterministic roll against `courier.stealth` vs. `spy.skill` / `inspection_rate` (modified by weather: glass-storms hide couriers).
2. **Interception Modes (chosen by the intercepting actor's standing order/spy directive):**
   - `copy` — Silently duplicates payload into interceptor's inbox; courier continues with minimal delay (`+1` tick) and intact seal (unless spy fails stealth check).
   - `detain` — Captures and destroys the courier; sender receives no confirmation (must infer loss from silence).
   - `hold_for_alter` — Wakes up the intercepting actor (interrupt!) or applies a standing spy rule to edit `body` or swap `attached_treatise`, then releases the courier (`+2–4` ticks delay; risk of `SealState::Suspicious`).
3. **Forgery (`order spy forge_courier`):** An actor with a spy in or near Actor B's territory dispatches a brand-new Courier toward Actor C with `claimed_sender = Actor B` and custom prose body—riding from a plausible direction!

---

## 6. Spectator "Truth vs. Belief" Diff API

To power the Web Client's killer spectator feature, the server exposes `GET /api/worlds/:id/epistemic-diff?actor=<actor_id>&tick=<t>`:

```json
{
  "tick": 430,
  "actor_id": "actor_ochre_league",
  "discrepancies": [
    {
      "entity_id": "reg_ash_hollow",
      "field": "stocks.food",
      "category": "Deceived",
      "truth": 245,
      "believed": 340,
      "age_ticks": 14,
      "deception": {
        "perpetrator": "char_gov_kestrel",
        "motive": "CoverEmbezzlement",
        "summary": "Skimmed 95 food into salt_guild caches; padded granary ledger."
      }
    },
    {
      "entity_id": "army_silt_2nd",
      "field": "location",
      "category": "Stale",
      "truth": "reg_glass_pass",
      "believed": "reg_salt_basin",
      "age_ticks": 9,
      "deception": null
    }
  ]
}
```

- **Yellow (`Stale`):** Natural courier/scout delay.
- **Gray (`Blind`):** Entity unknown to this actor.
- **Red (`Deceived`):** Active incentive-driven falsification or spy forgery, with full perpetrator and motive trace on hover/click.
