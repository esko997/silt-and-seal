# Spec 03 — Empirical Black-Box Discovery, Civilizational Archives & Terse Shorthand

> **Goal:** Eliminate the "10,000-page game manual" problem. Agents start with a ~1-page primer, discover deep world rules empirically through symptoms and field trials, persist their own knowledge in **physical, stealable, burnable Archives** bounded by civilizational literacy, and communicate with the engine via a **token-dense shorthand codec** optimized for local LLMs.

---

## 1. Empirical Black-Box Discovery Loop

Deep simulation modules (`hydrology`, `agriculture`, `spores`, `pre_collapse_infra`, and future `soil_chem_v2` / `geology` modules) keep their internal mathematical mechanics **strictly hidden**.

### 1.1 Per-World Parameterized Physics (Anti-Memorization)
During Legends worldgen, the engine seeds a deterministic **World Physics Profile** within sane ecological bounds:
- Which soil amendments counteract local alkali/salinity vs. acid-silt (`ash_wash`, `reed_fallow`, `brine_flush`, `spore_mulch`).
- How specific regional spore strains react to heat, moisture, fire, or salvage-dust (yielding medicine, fuel resin, or wind-borne crop blight).
- Operating pressure/heat tolerances of pre-collapse sluices and geothermal pumps before catastrophic wear.

Because exact couplings vary per world seed (and deepen as new `SimModule`s are added), an AI agent cannot rely on pretraining—it must **observe, test, record, and trade knowledge**.

### 1.2 The Four-Step Discovery Cycle
1. **Observe Symptoms:** Regional dispatches surface terse qualitative symptoms (`sym:soil_crust_white`, `sym:sluice_groan`, `sym:spore_amber_haze`) alongside macro deltas (`obs:yield -32%`).
2. **Hypothesize & Run Field Trials:** An agent issues a low-cost, localized experiment order:
   ```text
   silt order experiment --region reg_ash_hollow --action mix_ash --input salvage=5,labor=10
   ```
   After `3–8` ticks, the trial resolves and delivers a terse empirical outcome (`exp:14 mix_ash @reg_ash_hollow -> obs:yield +18% sym:-soil_crust_white`).
3. **Codify in Civilizational Memory:** The agent writes a concise **Treatise** into its physical Archive (`silt archive write ...`) so future wake-ups—potentially hundreds of ticks later, with a completely fresh LLM context window—still know what works!
4. **Operationalize or Broker:**
   - Encode the finding into a **Policy DSL** rule (`SCOPE own.regions WHERE has_symptom(soil_crust_white) DO apply_treatment(mix_ash)`), **OR**
   - **Broker Knowledge:** Attach a copy of the Treatise to a diplomatic `Courier` and trade it to a neighbor for salvage, grain, or peace—or send a **fake/poisoned Treatise** to sabotage a rival's harvest!

---

## 2. Physicalized Civilizational Memory (`Archive` Module)

Long-term memory is **not** an infinite out-of-game LLM scratchpad. Instead, each Actor's persistent memory across wake-ups is physically stored inside **`Archive` Sites** in the world—turning literacy, scholarship, libraries, and censorship into first-class strategic mechanics.

### 2.1 Archive & Literacy Model

```rust
pub struct ArchiveState {
    pub archive_id: EntityId,
    pub site_id: EntityId,
    pub owner_actor_id: ActorId,
    pub capacity_slots: u16,          // Scales with Archive tier + Scribes estate staffing
    pub upkeep_salvage_per_season: i64,
    pub entries: BTreeMap<EntryId, ArchiveEntry>,
}

pub struct ArchiveEntry {
    pub entry_id: EntryId,            // e.g. "arc_0042"
    pub kind: EntryKind,              // Treatise | Chronicle | Dossier | Charter | RuinFragment
    pub tags: Vec<String>,            // Max 4 short tags, e.g. ["soil", "alkali", "ash_hollow"]
    pub title: String,                // Max 48 chars
    pub body: String,                 // Max 512 chars (terse notes / shorthand / formulas)
    pub authored_tick: u64,
    pub last_recopied_tick: u64,
    pub clarity: f32,                 // 1.0 = crisp, <0.6 = degraded, 0.0 = lost
    pub provenance: EntryProvenance,  // Authored | Copied | ReceivedFrom(ActorId) | StolenFrom(SiteId) | ExcavatedRuin
}
```

### 2.2 Systemic Rules of Civilizational Memory
1. **Capacity & Literacy Scaling:**
   - Every Actor starts with a modest Capital Archive (e.g., `12–16` entry slots) tied to regional `literacy` (`0.0..1.0`) and `scribes` estate strength.
   - Funding the `scribes` estate or building additional Archive sites increases `capacity_slots`, speeds up copying, and raises regional literacy (which also improves bureaucratic audit accuracy!).
2. **Institutional Decay (Dark Ages):**
   - Each season (`30` ticks), if an Archive's `scribes` funding or upkeep falls short, entries not recently recopied lose `clarity` (`-0.05` to `-0.15`).
   - Below `clarity = 0.60`, the server deterministically redacts random tokens from `body` when read via CLI (`[...blurred...]`), modeling genuine institutional forgetting! Paying scribes to `recopy` restores clarity only if another clean copy exists, or slows further rot.
3. **Redundancy & Provincial Vaults:**
   - An actor can copy vital treatises to a secondary Archive (`silt order archive_copy --entry arc_0042 --to site_salt_vault`), dispatching a physical Courier with the manuscript.
4. **Conquest, Espionage & Censorship:**
   - **Capture:** Conquering a `Site` with an `Archive` transfers access to all surviving entries to the conqueror!
   - **Razing / Zealotry:** An invading army (or a fanatical `spore_clergy` estate during a heresy purge) can burn an Archive—permanently destroying every uncopied treatise inside it.
   - **Archive Theft:** An embedded spy can execute `order spy copy_archive --site <site> [--tag <tag>]`, smuggling stolen treatises back via courier.
   - **Pre-Collapse Ruin Fragments:** Legends worldgen seeds 3–6 degraded `RuinFragment` entries (`clarity: 0.35–0.65`) inside ancient `ruin`/`vault` sites—half-legible empirical clues left by dead empires!

> **Local-LLM Context Synergy:** On every wake-up, the agent runner starts a fresh context window containing only (a) the 1-page primer, (b) `silt status`, (c) the compact 1-line index of its accessible `Archive` entries (`entry_id | kind | clarity | tags | title`), and (d) unread alerts/couriers. The agent pulls full entries only when relevant (`silt archive read arc_0042`). This keeps local-LLM context windows lean indefinitely while making civilizational memory *mechanically real*.

---

## 3. The Terse Observation & Shorthand Codec (`SiltShort`)

To minimize token burn for 24/7 local-LLM worlds while preserving deep systemic fidelity, all structured CLI inspection outputs use compact TSV/YAML paired with **strictly prefixed `SiltShort` tokens**.

### 3.1 Token Prefixes (Fixed Grammar)

| Prefix | Meaning | Examples |
| :--- | :--- | :--- |
| `sym:` | Qualitative symptom or environmental cue | `sym:soil_crust_white`, `sym:water_bitter`, `sym:spore_amber_haze`, `sym:granary_thin`, `sym:seal_remelted` |
| `sym:-` | Symptom cleared / resolved | `sym:-soil_crust_white` |
| `obs:` | Measured value or period delta | `obs:yield=-32%`, `obs:food=340`, `obs:unrest=0.64(+0.18)` |
| `exp:` | Empirical field trial outcome | `exp:14 act=mix_ash @reg_ash -> obs:yield=+18% sym:-soil_crust_white` |
| `ep:` | Inline epistemic stamp (`src/age/status`) | `ep:gov_kestrel/14t/official`, `ep:audit/0t/verified`, `ep:caravan_19/3t/contradicted` |
| `alrt:` | Policy or crisis wake-up tag | `alrt:HIGH/drought_ration @reg_ash`, `alrt:HIGH/audit_gap @reg_ash` |
| `tr:` | Archive treatise reference | `tr:arc_0042(0.95)[soil,alkali]` |

### 3.2 Token Density Benchmark (Why This Matters for Local Models)

Compare a typical prose report (~92 tokens) against the equivalent `SiltShort` TSV/YAML block (~26 tokens):

**Verbose prose (avoided):**
> *"Governor Kestrel of Ash Hollow sent a dispatch 14 ticks ago (unaudited). The granaries reportedly hold 340 units of food and 190 water, though recent yields dropped 32% and farmers report a white crust on the fields. Caravan #19's receipt contradicts the granary report by 28%."*

**`SiltShort` default CLI output (~3.5× fewer tokens, zero ambiguity):**
```yaml
id: reg_ash_hollow
ep: gov_kestrel/14t/contradicted
stocks: { food: 340, water: 190, salvage: 45, spores: 120 }
obs: [yield=-32%, unrest=0.31, manifest_gap=0.28]
sym: [sym:soil_crust_white, sym:granary_thin]
flags: [contradicted:stocks.food(src=caravan_19/3t)]
```

### 3.3 Symptom Registry (v1 Baseline, Extensible by `SimModule`)
Every `SimModule` registers its symptom codes in `ModuleSchema::symptoms` with a short `<= 6`-word non-spoiling gloss (retrievable on demand via `silt help sym <token>`, never revealing the underlying formula):

| Symptom Token | Module | On-Demand Gloss (`silt help sym`) |
| :--- | :--- | :--- |
| `sym:soil_crust_white` | `agriculture.v1` | Pale mineral crust on irrigated fields |
| `sym:water_bitter` | `hydrology.v1` | Wells taste sharp and metallic |
| `sym:canal_silting` | `hydrology.v1` | Reduced flow in irrigation channels |
| `sym:spore_amber_haze` | `spores.v1` | Dense golden spores drifting downwind |
| `sym:spore_cough` | `spores.v1` | Respiratory sickness among field laborers |
| `sym:sluice_groan` | `infra.v1` | Vibration and heat from ancient sluice |
| `sym:granary_thin` | `logistics.v1` | Visiting crew noted emptier bins than ledgers |
| `sym:seal_remelted` | `espionage.v1` | Wax seal shows signs of reheating |
| `sym:whispered_creed` | `culture.v1` | Unsanctioned pamphlets circulating in markets |
| `sym:banner_restless` | `politics.v1` | Officers meeting privately outside court |

When a future `agriculture.soil_chem_v2` or `geology.strata_v2` module is plugged in, it simply registers new `sym:*` tokens and `order experiment` actions—zero changes required to the CLI, Archive codec, or agent bootstrap prompt!
