# Silt & Seal — Dual Roadmap: SC2K Isometric Pixel-Art Client & DF-Level Emergent Depth

> **Status:** Proposed Blueprint (2026-12-06)  
> **Architecture:** Web Canvas/WebGL Pixel-Art Client served by `silt-server` (zero install, LAN/Tailscale friendly; preserves `[ASCII]` / `[Matrix]` views & `silt-tui`) + Interleaved Vertical Slices pairing each DF-level emergent simulation milestone with its dedicated Isometric Pixel-Art interface.

---

## 0. Immediate Prerequisite — Safety & Auto-Pause (Slice 0)

Before starting Slice 1, harden continuous-world operations in `crates/server`:
- **Auto-Pause on All Runners Failed/Offline:** Once at least one agent runner has connected to the world, if *every* active actor's runner exceeds the 120s heartbeat TTL (`offline`) or is stuck in `error`/`backoff`, `spawn_clock_loop()` automatically pauses the simulation (`pause_reason = "all_agents_offline"`) and broadcasts a high-visibility WebSocket alert so an Ollama/API outage never burns unplayed ticks.
- **Auto-Pause on Era Ended:** If every player-backed actor becomes `active == false` (exiled & faded or abdicated), auto-pause with `pause_reason = "era_ended"` and trigger a final Chronicler epitaph.
- **GM Override:** Clicking `Resume` or `+N` in the Desk explicitly sets `ignore_agent_health_pause = true` (until next explicit pause) so intentional headless ecological runs remain effortless.

---

## 1. Roadmap A — SimCity 2000 Isometric Pixel-Art Observation Client

### Core Visual Direction
- **Perspective:** Crisp `2:1` pixel-art dimetric/isometric projection (classic *SimCity 2000* / *Transport Tycoon* / *Dwarf Fortress* clarity), integer-scaled (`image-rendering: pixelated`), zero blurry anti-aliasing.
- **Palette ("Dying Earth Basin"):** Palette-locked warm sandstone/ochre/terracotta, oxidized verdigris canal water, alkali salt-white crusts, bruised spore-violet/amber clouds, obsidian slate UI chrome, and crisp faction heraldry tints.
- **Signature SC2K Cutaway Mode (`[U] Underground & Truth X-Ray`):** Just like SimCity 2000's iconic *Underground Pipe View*, toggling **Cutaway** peels away the surface terrain to reveal subterranean aquifer height, salinity plumes, pre-collapse conduits, and (in God-Eye mode) **hidden governor skimming hoards & secret coup caches**!
- **Coherent Multi-Mode Desk:** Preserves the 3-column Command Desk structure (Left Realms/Crises rail, Center Interactive Isometric Canvas with pan/zoom/cutaway, Right Drama Spotlight + Story/Inspector/Conspiracy/Scriptorium/Mint panels), with instant `[ISO]` / `[ASCII]` / `[MATRIX]` mode switches.

### Explicit Mapping: All 10 Modeled Areas of Concern → Coherent Interfaces

| # | Area of Concern | Modeled Mechanics | Isometric & Panel Visual Expression |
|---|---|---|---|
| **1** | **Geography, Ecology & Hidden Strata** | Basins, 5 biomes, 4 seasons, hidden water/salinity/fertility/spores, visible `sym:*`, ancient `Sluice`/`Ruin`/`Shrine`, permanent world scars | Terraced isometric tiles with real elevation steps; animated seasonal canal water levels; creeping white salt-crust decals; drifting amber spore particles; glass-storm sweeps; SC2K **Underground Aquifer Cutaway** |
| **2** | **Epistemic Fog, Lies & Audits** | Ground Truth vs. per-actor `EpistemicLedger`, staleness (`report_age`), contradictions, 6 deception motives, Auditors & Spies | **Lens Switcher + Truth/Belief X-Ray**: Actor Lens renders fogged/sepia parchment tiles with age stamps; God-Eye mode stamps **cracked wax seals** over falsified holds and shows ghosted "fake full granaries" beside real half-empty bins |
| **3** | **Physical Logistics & Moving Entities** | 5 route types, hazards, tariffs, inspections, Caravans (actual vs. declared cargo), Armies, Couriers, Operatives, Refugee Waves | Animated isometric sprites marching along causeways/canals (pack-beasts, bannered squads, hooded runners, refugee columns) with world-space pips (`✉`, `⚠ RAID`, `SMUGGLED`) and clickable route flow inspector |
| **4** | **Multi-Creed POPs & Migration** | 7 professions × creeds & mutating local sects, 3-tier needs, health, literacy, militancy, `CreedSchism`, physical `RefugeeWave`s | **Living Town-Square Crowd** in local isometric zoom (profession silhouettes robed by creed; visibly protesting/starving outside the Hold) + compact visual Needs-Tier & Creed breakdown bars |
| **5** | **Markets, Currencies & Sovereign Debt** | Local clearing prices, official-vs-street price fog, inflation, faction coins (purity/FX/reserves/debasement), debt records, credit freezes, merchant arbitrage | **Mint & Bazaar Drawer**: pixel coin icons that visibly clip/tarnish as purity drops, glowing animated arbitrage trade-flow arcs on the map, stall price-sparklines, and FX scale indicator |
| **6** | **Court, Characters, Estates & Plots** | Named Governors/Generals, episodic memories, kin/vendetta webs, 5 Estates, skimming hoards, purges, coups, Playable Exile, mutiny | **Layered Pixel Portraits** (office regalia, faction banner, live mood/memory badges) + visual **Conspiracy Web / Corkboard** drawing colored string links between vendettas, bribes, cover-ups, and coup plots |
| **7** | **Empirical Science & Physical Archives** | Hidden per-seed physics laws, field trials, finite-slot physical `Archive` buildings, clarity decay (`[...blurred...]`), stealing, burning, ruin tablets, object provenance | **Pixel Scriptorium Shelf**: scrolls/tablets on wooden shelves that glow when crisp, yellow/crumble with decay, show scorch/theft gaps, and open a tactile parchment reader with full provenance biography |
| **8** | **Pure-Prose Diplomacy & Spycraft** | Unenforced prose letters, attached treatises, wax seals (`Intact/Forged/Broken`), interception & alteration | **Wax-Sealed Dispatch Desk**: parchment letters with pixel wax-seal icons (remelted wax on forgeries) and God-Eye side-by-side **Original vs. Altered** diff |
| **9** | **AI Minds, Policies & Failure Health** | LLM wake-ups, `SiltLang`, Royal Agenda, private thoughts, blind Policy DSL rules, bureaucratic load, heartbeat watchdog, auto-pause | **Ruler Sanctum Cards**: Sovereign portrait + live thought snippet, wax-tablet Royal Agenda, **Policy Trigger Visualizer** (flashing `BLINDED BY LIE!` when falsified data blocks a rule), and hard runner health lights |
| **10** | **Time, History, Chronicler & GM** | Continuous clock, SQLite replay scrubber, Legends pre-history, 54+ narrated events, Qwen/LLM Chronicler, GM toolbelt | **Illustrated Era Timeline** (notched with pixel skulls/coins/flames for key turning points), **Chronicle Book** for LLM dispatches, and click-on-map **GM Disaster & Providence Palette** |

---

## 2. Roadmap B — DF-Level Emergent Depth (Beyond Raw System Complexity)

True *Dwarf Fortress* depth comes not from adding disconnected numeric sliders, but from **closed physical causality, persistent individual memory, named material provenance, and third-party friction**:

1. **Pillar D1 — Closed Physical Conservation Loops (`sim-modules`):**
   - **Real Skimming Hoards:** Skimmed food/coin isn't deleted — it accumulates in the Governor's real hidden `secret_stash` inside their province. Auditing seizes it back; if unchecked, the Governor spends that exact stash to arm their coup `Freehold`!
   - **Real Looting & Contagion Vectors:** Unpaid mutinying armies physically loot local granaries (starving Farmers → spawning `RefugeeWave`s). Refugees fleeing spore-blighted regions carry `sym:spore_cough` down physical routes into destination holds!
   - **Real Arbitrage & Production Coupling:** Merchant arbitrage physically buys and deducts real origin stocks and settles coin; POP farmer/water-keeper headcount directly drives physical harvest and cistern output.
2. **Pillar D2 — Character Episodic Memory, Kin/Vendetta Webs & Dynasties (`sim-core` + `politics_v1`):**
   - Add `CharacterMemory` (capped ring of concrete dated events: `WitnessedPurge`, `WasAudited`, `ReceivedBribe`, `SurvivedFamine`, `LostKin`, `BetrayedBy`) and `RelationshipEdge` (`Kin`, `Vendetta`, `Protege`, `BribedBy`, `Rival`, `LoyalSworn`).
   - Purging a corrupt Governor creates a personal `Vendetta` in their kin/protege (e.g., a border General), who actively leaks intelligence, refuses march orders, or sends secret offers to rival sovereigns!
   - New named successors spawn with actual patronage ties to regional Estates rather than blank random rolls.
3. **Pillar D3 — Object & Place Provenance Biographies + Permanent World Scars (`sim-core` + `archives_v1` + `ecology_v1`):**
   - Give `ArchiveEntry`, `Site` (`Sluice`/`Ruin`/`Shrine`), `Army` banners, and excavated `Relic`s a `provenance_log: Vec<ProvenanceEvent>` (*excavated, copied, stolen, scorched, defended, repaired*).
   - Add **Irreversible World Scars** when systems are pushed past breaking points: over-pressurized ancient sluices burst into a permanent `CollapsedAquifer` scar; repeated alkali-aggravant blunders create a `SaltSinkhole`; glass-storm + siege fires leave a `VitrifiedPass` permanently altering route travel/hazard!
4. **Pillar D4 — Autonomous Non-State Actors (`sim-core` + `nonstate_v1`):**
   - Introduce first-class non-state `ActorKind`s (`MerchantHouse`, `MercenaryCompany`, `WanderingCult`) running on the exact same `EntityGraph` + `SiltLang` protocol (playable by either autonomous deterministic AI or an LLM runner!).
   - **Merchant Houses** physically hold sovereign `DebtRecord`s, run real arbitrage caravans, and **seize regional tariff/customs rights** if a sovereign defaults!
   - **Mercenary Banners** accept coin contracts, switch sides if outbid or unpaid, and can be hired by Exiled rulers!
   - **Wandering Cults** spread across borders carrying relics and converting distressed POPs.
5. **Pillar D5 — Mutating Local Sects & Procedural Institutions (`pops_v1` + `politics_v1`):**
   - Instead of only 3 static creeds, severe `CreedSchism`s mint **named procedural sects** (e.g., *Order of the Dry Cistern*, *Ash-Veiled Tithers*) with 1–2 concrete mechanical taboos/tenets (e.g., `refuses_canal_tax`, `hoards_spores`, `protects_archives`, `pacifist_levy`, `zealous_militia`).
   - High-literacy/wealthy sites can charter **Local Guilds / Black-Market Syndicates** that resist central edicts or run smuggling networks across tariffed borders.

---

## 3. Interleaved Vertical Slice Execution Plan (Autonomous Implementation)

Each vertical slice delivers **both** a complete simulation capability (unit-tested + 5-seed × 1,000-tick soak-verified on `chungus2`) **and** its cohesive SC2K Isometric Pixel-Art GUI home, keeping the live `aquarium1` desk continuously playable and observable after every slice:

| Slice | Depth Milestone (Backend / Sim / SiltLang) | Isometric Pixel-Art GUI Milestone (Frontend / Assets) | Verification Gate |
|---|---|---|---|
| **Slice 0** | **Auto-Pause Safety** (`all_agents_offline` + `era_ended` + GM override) & `silt-server` `/v1/spectator/iso-scene` spatial layout DTO | **SC2K Isometric Engine Foundation**: DPI-crisp `2:1` isometric renderer (`web/iso/`), pan/zoom camera, hit-testing, terraced basin map, biome tiles, elevation skirts, animated water/storms, `[ISO]` default toggle alongside `[ASCII]` & `[MATRIX]` | `cargo test`, soak, headless browser render check |
| **Slice 1** | **D1: Closed Physical Conservation Loops** (Governor secret skimming hoards, looting armies, refugee spore-cough contagion, real arbitrage stock deduction) | **SC2K Moving Sprites + Underground Cutaway (`[U]`)**: animated isometric Caravans/Armies/Couriers/Refugees along curved routes + iconic SC2K **Underground View** showing aquifer strata, salinity plumes, and hidden Governor hoards | Conservation invariants unit tests + 1,000t soak + live desk visual check |
| **Slice 2** | **D2: Character Memory, Kin/Vendetta Webs & Dynasties** (`CharacterMemory`, `RelationshipEdge`, vendetta leaks & succession; `@c` SiltLang memory/kin queries) | **Pixel Portraits & Visual Conspiracy Corkboard**: layered pixel portraits for every Sovereign/Governor/General + interactive visual **Conspiracy Web** linking vendettas, skimming cover-ups, and coup plots | Vendetta cascade & succession unit tests + soak |
| **Slice 3** | **D3: Object/Site Provenance & Permanent World Scars** (scroll/sluice/banner biographies, `CollapsedAquifer`, `SaltSinkhole`, `VitrifiedPass`) | **Pixel Scriptorium Shelf + Isometric Local District Diorama**: tactile pixel bookshelf for Archives (glowing/crumbling/scorched scrolls with provenance viewer) + `16×16` isometric **Local Region Zoom** (canal gates, farm terraces, granaries, bazaar, town-square POP crowd, permanent scar tiles) | Provenance & scar persistence tests + soak |
| **Slice 4** | **D4: Autonomous Non-State Actors** (`MerchantHouse` debt-holding & port-seizure on default, `MercenaryCompany` contracts/side-switching, `WanderingCult` pilgrims — full `SiltLang` BYOA support) | **Mint & Bazaar Panel + Trade/Debt Visuals + Illustrated Era Timeline**: tarnishing pixel coins, animated arbitrage arcs, customs-seizure banners, and icon-notched replay timeline + GM map-paint toolbelt | Non-state actor E2E + soak + optional live Merchant/Cult agent smoke |
| **Slice 5** | **D5: Mutating Local Sects & Procedural Institutions** (emergent sect names + concrete mechanical tenets/taboos, smuggling syndicates) | **Policy Trigger Visualizer (`BLINDED BY LIE!`) + Wax-Sealed Diplomacy Diff + Polish Pass**: full visual coherence audit across all 10 domains, dynamic creed-robe colors for new sects, side-by-side forged letter diff | Full 5-seed soak + live multi-faction arena smoke |

---

## 4. Autonomous Execution Protocol
- **Per-Slice Workflow:**
  1. Parent coordinator adds shared `protocol` / `sim-core` types & contracts.
  2. Dispatch 2–3 strictly disjoint source-only workers in parallel (Sim/SiltLang worker, Pixel-Art/Asset worker, Isometric Frontend/UI worker).
  3. Parent coordinator builds, runs `cargo test --workspace`, runs the 5-seed × 1,000-tick `sim-soak` determinism & emergence gate on `chungus2` (via Switchyard lease), and runs a headless Playwright/DOM render check on the Isometric client.
  4. Commit cleanly to `main`, update `SilverBulletAiMemory/Projects/silt-and-seal.md`, and refresh live `aquarium1` on `chungus2` so the owner can inspect every completed slice live.
- **Stop-and-Check Triggers:** Pause for owner input only if a slice hits an unresolvable artistic tradeoff, a soak balance anomaly that changes game feel, or a new architectural fork.
