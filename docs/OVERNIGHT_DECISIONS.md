# Silt & Seal — Autonomous Implementation & Design Decisions Log (Slices 0–5)

**Date:** 2026-12-07  
**Scope:** Complete end-to-end execution of the Dual Roadmap ([06-dual-roadmap-iso-gui-and-df-depth.md](./spec/06-dual-roadmap-iso-gui-and-df-depth.md)), plus all overnight additions: Auto-Pause Safety, SimCity 2000 Isometric Pixel-Art Web Desk, DF-Level Emergent Depth (D1–D5), Procedural Faction Heraldry & Character Portraits, Living `16×16` Civilian/Sovereign City Building, SiltLang Classical Finite State Machine Mini-AIs (`fsm:`), and Diegetic Stealable `CodexChip` Espionage.

---

## Verification Summary
- **Workspace Tests:** **35/35 passing**, **0 compiler warnings** across all 8 Rust crates (`protocol`, `policy-dsl`, `sim-core`, `sim-modules`, `server`, `cli`, `tui`, `sim-soak`).
- **5-Seed × 1,000-Tick Soak & Determinism Gate:** **ALL 5 SEEDS PASSING** (`~450 ms` per 1,000 ticks, bit-for-bit SHA-256 determinism parity, 5/5 emergence pillars, healthy POP growth `19.7k–25.5k`, balanced food prices `0.89–1.37`, zero runaway extinction or hyperinflation).
- **Frontend Static & Module Audits:** `node --check` passing on all 8 ES modules (`web/iso/{heraldry,portraits,sprites,renderer}.js`, `web/{app,tooltips}.js`), 76/76 DOM ID references audited with 0 missing.
- **Live Desk on `chungus2`:** Refreshed with Slice 5 release binaries, 2 `qwen3.8:27b-orcarouter` SiltLang sovereign agents, and the Every-15-Tick World Chronicler at `http://192.168.1.104:7840`.

---

## Autonomous Design Decisions Made & Rationale

### 1. Auto-Pause & Auto-Resume Safety (Slice 0)
- **Decision:** Auto-pause triggers on two distinct conditions:
  1. `all_agents_offline`: once at least one agent has connected, if *every* active tracked agent exceeds the 120s heartbeat TTL or sits in `error`/`backoff`, the clock pauses automatically — AND **automatically resumes** if a healthy heartbeat returns (so brief Ollama restarts self-heal cleanly!).
  2. `era_ended`: checks playable actors (`Sovereign | Exile`) specifically, so autonomous non-state actors (`Syndicate`, `Mercenary`, `Cult`) never prevent an ended era from pausing.
- **GM Override:** Clicking `Resume` sets `ignore_agent_health_pause = true` until the next manual pause or healthy agent reconnect, keeping intentional headless runs frictionless.

### 2. TokenBundle Separation for Non-State Actors (Slice 4)
- **Decision:** All 3 non-state actors (`Gilded Cistern Syndicate`, `Ashen Spear Free-Company`, `Order of the Weeping Spore`) receive valid BYOA bearer tokens and wake channels in `ServerRuntime` so you can plug an LLM into any of them later — while `TokenBundle` separates `actors` (starting Sovereigns) from `nonstate_actors` so existing 2-agent scripts never accidentally attach a Sovereign persona to the Mercenary Company.
- **Mercenary Capture Guard:** Idle camped Mercenary armies do not capture unclaimed frontier territory; contracted Mercenary armies capture territory *on behalf of their employer* and can be outbid mid-contract (`>= 1.25×` current rate) triggering `MercenaryDefected`.

### 3. Closed Physical Conservation via Kernel Delta Queue (Slice 1)
- **Decision:** Rather than breaking `SimModule` encapsulation to expose `LogisticsV1::site_stocks` mutably across modules, added `WorldState.pending_stock_deltas: Vec<(SiteId, ResourceKind, i64)>`, drained once at the top of `LogisticsV1::tick`.
- **Why:** Guarantees single-deduction conservation across `PoliticsV1` (governor skimming hoards & coup warchests), `EpistemicV1` (auditor stash seizure), `EconomyV1` (real arbitrage stock drawdown & mutiny granary looting), `CityV1` (quarry salvage & farm terrace yields), and `PopsV1` (sect spore hoarding) while preserving bit-for-bit determinism.

### 4. Living `16×16` City Building — Organic Sprawl vs. Planned Grid (Slice 5)
- **Decision:** Represented each region's `16×16` settlement as a sparse sorted `Vec<DistrictCell>` inside `WorldState.districts` (`DistrictGrid`), seeded deterministically in `LegendsGenerator` (alternating `OrganicSprawl` and `PlannedGrid` charters across provinces).
- **Civilian Enterprise Model:** Every 15 ticks, wealthy `Salvagers` lay connecting `Road`s and open `Quarry` pits (yielding real `+Salvage`); `WaterKeepers` extend `Canal` spurs; `Farmers` add `FarmTerrace` plots along water/roads (yielding real `+Food`); growing POPs organically sprout `Tenement`, `Workshop` (`+Coin`), and `Bazaar` clusters along roads. Under `PlannedGrid`, civilian sprawl runs at half cadence and snaps along Sovereign boulevards while rulers can explicitly `! charter(...)`, `! build(kind, region)`, or `! zone(region, kind, x, y)`.
- **Visual Tie-In:** Incomplete cells (`progress < total_work`) render with animated timber `scaffolding`, moving pixel builders, and `%` progress bars directly inside the `16×16` SC2K Isometric District Diorama.

### 5. Classical `SiltLang` Finite State Machines (`fsm:`) & Diegetic `CodexChip`s (Slice 5)
- **Syntax Decision:** Used `::` (or newlines) as transition clause separators (`fsm:guard @r[own] init=CALM :: CALM: food_d<22 | ?crust -> ration(.75), !M:low => ALERT :: ALERT: food_d>=28 -> ration(1.0) => CALM`) so `|` remains completely unambiguous as logical OR inside conditions and `;` continues to separate batched statements cleanly.
- **Diegetic Espionage:** Installing any `p:` policy or `fsm:` automaton automatically inscribes a physical `EntryKind::CodexChip` inside the actor's Capital Archive (rendered as glowing brass-and-cyan Silicon/Clay Data-Chip cartridges on the Pixel Scriptorium Shelf). Spies (`copy_archive`) literally steal rival agents' best FSMs and policies; if clarity decays below `0.60`, `! adopt_codex` rejects the blurred chip until recopied!
- **Spectator `BLINDED BY LIE!` Detection:** In Phase 7, `SimEngine` evaluates a spectator-only `WorldTruthEvalCtx` purely for `WorldState.policy_traces` (never leaked to actor ledgers). Whenever a policy or FSM fails to fire on the actor's ledger while ground truth satisfies it AND the entity carries an active `DeceptionTrace`, the Desk flashes `⚠ BLINDED BY LIE!` in real time.

### 6. Procedural SC2K Pixel Art, Heraldry & Portraits (Slices 0–5)
- **Decision:** Built four modular, zero-dependency programmatic pixel-art ES modules under `web/iso/`:
  - `heraldry.js`: 8 curated high-contrast 2-tone Sovereign palettes + Free Power palettes + 8 cached `16×16` pixel shield crests (`Split Sluice`, `Twin Chalice`, `Salt Chevron`, `Spore Crown`, `Obsidian Eye`, `Gilded Scales`, `Ashen Spear`, `Weeping Spore`).
  - `portraits.js`: `24×24` layered dying-earth character portraits integrating faction heraldry cloaks, 8 role-weighted headgears (archon crowns, iron helms, brass salt-goggles, scribe hoods), and dynamic mood pips (crimson plot/vendetta eyes, amber stash gleam, cyan fear drop).
  - `sprites.js`: Palette-locked `48×24` SC2K isometric biome tiles with stepped earth skirts, 14 architectural/city/scar sprites, animated water/scaffolding/smoke, tarnishing pixel coins (`getCoinDataUrl`), and animated route sprites.
  - `renderer.js`: Two-scale `IsoViewport` (Basin World Atlas `5×5` plots + `16×16` Living District Diorama + iconic SC2K `[U]` Underground Cutaway showing aquifer depth, salinity plumes, stone conduits, and pulsing crimson hidden Governor hoards) with pan/zoom, hover hitboxes, arbitrage trade arcs, and click-on-map GM painting.
- **Default View:** Set `[ISO]` as the default center view while keeping `[ASCII]` (including `72×28` ASCII Zoom), `[MATRIX]`, `[SVG]`, and `silt-tui` 100% functional one click away.

---

## Optional Next Tuning Ideas (When You Inspect Live)
1. **Chronicler on Your Qwen Subscription:** Drop your DashScope/Qwen key into `~/.config/silt-and-seal/chronicler.env` (`chmod 600`) on `chungus2` per `runners/chronicler/README.md` and `systemctl --user restart silt-chronicler.service` (currently running smoothly on local `qwen3.8:27b-orcarouter`).
2. **Playable Non-State LLM Runner:** Attach a 3rd `agent.py` runner to `Gilded Cistern Syndicate` or `Ashen Spear Free-Company` using their token from `aquarium1.tokens.json` (`nonstate_actors`) to watch an AI Merchant House play debt-collector against the two Sovereigns!
3. **Hero Sprite Overrides:** Because `web/iso/sprites.js` caches every tile/building by key, any individual sprite can later be swapped to a hand-drawn or PixelLab/Retro Diffusion PNG without touching `renderer.js`.

---

## Overnight Pass #2 — Atomic Living Valley & Shareable Observatory (2026-12-07)

### 7. Atomic Ground Floor: Cellular Biosphere CA + Individual Human FSMs
- **Smallest Simulated Units:**
  1. **Conway-Style `32×32` Cellular Biosphere (`biosphere_ca_v1.rs`):** Every town sits atop 1,024 micro-cells (`2×2` sub-cells per `16×16` city tile) running synchronous double-buffered rules for groundwater diffusion, seasonal evaporation, dry salt crystallization, wet leaching, and living cellular organisms (`GrainCrop`, `SaltReed` active desalinator, `AlkaliLichen` pioneer soil-builder, `AmberMycelia` fruiting into `SporeCap`) plus waterborne/airborne `PathogenStrain`s capable of blooming in warm canals and mutating daughter strains (`PathogenEmerged`).
  2. **Individual Named Human Beings (`people_v1.rs`):** Every town houses ~240 named citizens (`~1,440` living individuals across the 6-town Living Valley; ~110/town in 16-region soak tests) grouped into real 2–5 person households with `TieKind::Family` links, 11 grounded vocations (`Farmer`, `WaterBearer`, `Stonecutter`, `Builder`, `Baker`, `SporeForager`, `Scribe`, `Healer`, `Guard`, `Trader`, `Elder`), bounded Dunbar social slots (max 8), personal life diaries, immunology, and a live classical FSM (`RestingHome`, `FetchingWater`, `Working`, `HaulingGoods`, `BuyingFood`, `BuildingTile`, `Socializing`, `HealingNeighbor`, `SickAtHome`, `Migrating`).
- **Performance Measured in 1,000-Tick Release Soak:** **~880 ms per 1,000 ticks (< 0.9 ms/tick)** across 1,760 live individuals + 16,384 cellular biosphere tiles — leaving >10× headroom to scale toward 10,000–25,000 individuals.

### 8. Grounded Human-First Tone Calibration
- **Decision:** Dialed back automatic palace intrigue so ordinary life, community festivals (`TownFestivalHeld`), healer interventions (`HealerTreatedOutbreak`), and civilian road/quarry/terrace construction lead the narrative:
  - 85% of citizens start with high honesty (`65..96`); ~75% of outer governors start honest (`greed 0.14..0.46`).
  - Softened Dry/AlkaliWind salinization so well-watered valleys stay fertile oases while arid basins dry out organically (`eco_fail` dropped ~50% in soak, coups dropped to 10–23 per 1,000 ticks).
  - Updated live `aquarium1` agent personas from ruthless schemers to thoughtful basin stewards focused on ecological discovery, public health, living cities, and prudent diplomacy.

### 9. Shareable Read-Only Observatory & Interactive Onboarding
- **Zero-Token Shareability (`--public-spectator` + `spectator_token`):** Friends on LAN/Tailscale open `http://192.168.1.104:7840/` directly with zero token pasting and automatically land in clean **Read-Only Observatory Mode** (all `/v1/gm/*` endpoints remain strictly HTTP 401/403 protected behind `?token=<gm_token>`).
- **Onboarding & Legibility (`web/tour.js`, `web/iso/renderer.js`):**
  - 5-step interactive Spotlight Tour auto-runs once on first visit (re-openable via `[? TOUR]`), walking visitors live through Zooming into a Town, `[B: BIO CELLS]`, `[U: UNDERGROUND]`, clicking an individual citizen (`Citizen Life Card`), and `[🎬 FOLLOW]` Cinema Mode.
  - Illustrated Pixel Field Guide (`[? GUIDE]`) displays real rendered pixel sprites alongside 1-sentence plain-English captions.
  - `/v1/spectator/town?region=eN` streams live individual humans & the `32×32` biosphere only for the currently zoomed town to keep WebSocket/HTTP bandwidth light.

---

## Overnight Pass #3 — Deep Craft Consolidation & Polish Pass (Pillars 1–5, 2026-12-07)

### 10. Real Headless Chrome Visual Audit & SC2K `16×16` Auto-Tiling (Pillar 1, `869411c`)
- **Methodology:** Captured 11 real `1600×960` headless Chrome screenshots (`snaps_before/`), visually inspected every PNG, fixed all 8 concrete UX/visual bugs discovered, and re-verified with 13 AFTER screenshots (`snaps_after/`):
  1. **Citizen Life Card `u8` Scaling Fix:** Corrected `health`/`energy`/`hunger`/`thirst` (`0..255`), `mood` (`-100..+100`), and `skill`/`honesty`/`diligence`/`tie.strength` (`0..100`) scaling + added emerald `✓ Healthy` badge.
  2. **Faction Heraldry Palette Collision Fix:** Replaced `id % 8` hash (`e57 % 8 == e65 % 8 == 1`) with deterministic sequential Sovereign palette/crest assignment (`registerWorldActors`) so `Ochre League` (warm amber/gold) and `Silt Compact` (verdigris teal) are visually unmistakable across map plots, borders, portraits, and mints.
  3. **SC2K 16-Mask Isometric Auto-Tiling & Bridges (`web/iso/sprites.js`, `web/iso/renderer.js`):** Added full 4-neighbor bitmask auto-tiled sandstone roads (`getRoadTile(mask)`), animated verdigris canals (`getCanalTile(mask, frame)`), automatic arched stone bridges where roads cross canals (`getBridgeTile(axis, frame)`), workshop/bazaar chimney smoke, seasonal atmospheric lighting/weather, and toned-down `AlkaliLichen` alpha (`<= 0.32`) so crops, reeds, buildings, and walking citizens stay razor-sharp.
  4. **Layout & Polish Fixes:** Anchored Spotlight Tour bottom-center clear of `DRAMA SPOTLIGHT`, compacted left-rail stats onto single non-wrapping lines, added pinned `★ LATEST DISPATCHES` strip in `[STORY]`, and rendered negative inflation cleanly as teal `deflation X.X%`.

### 11. True Atomic Unification & Grounded Steward Civic Orders (Pillar 2, `869411c`)
- **Real Generational Citizens (`people_v1.rs`):** Every 45 ticks, citizens age, peaceful elders pass away with diary/event attribution, and healthy households welcome new young residents inheriting surnames, creeds, and `TieKind::Family` ties (plus unique first-name selection within households).
- **Unified Governors (`graph.rs`, `legends.rs`, `politics_v1.rs`):** Starting and replacement Governors link directly to real living `Person`s (`Character.person_id`) and can be jumped straight to via `[👤 Resident]` in `[INSPECT]`.
- **Uncontracted Mercenary Balance Fix (`logistics_v1.rs`):** Idle uncontracted Mercenary camps now self-sustain instead of strip-foraging their host town (fixing Brine Crag's false `0d` starvation spiral; Brine Crag now holds `34d`+ healthy reserves).
- **4 Grounded Steward Civic Orders + `@bio` Collection (`siltlang.rs`, `handlers_siltlang.rs`, `people_v1.rs`):** Added `@bio[own]{id,name,crops,reeds,mycelia,pathogens,pop,sick,mood}` plus `! plant_reeds(eN)`, `! healers(eN)`, `! quarantine(eN)`, and `! festival(eN)`.

### 12. Human-Scale Chronicler & Steward `@bio` Live Observation (Pillar 3, `0bfda76`)
- **Live Agent Result (`qwen3.8:27b-orcarouter`, 0 errors):** On the very first turns after deploying `0bfda76`, both AI Stewards organically read `@bio[own]`, installed classical `fsm:steward` automata, planted Salt-Reeds (`! plant_reeds`) along alkali canals, ran `silt_leach` empirical field trials, sponsored town festivals (`! festival`), and zoned new sluices!
- **Human-Scale Chronicler (`runners/chronicler/chronicler.py`):** Now inspects `/v1/spectator/town?region=eN` (citizen diaries, vocations, households, outbreaks) alongside world events and prior headlines, eliminating repetitive grain-failure prose and weaving named residents (e.g., *Nira Kilnstone*, *Sora Sluicewright*, *Bex Tally*) directly into vivid valley chronicles.

### 13. Valley Chronicle Storybook (`[📖 TALE]`) & Standalone HTML Export (Pillar 4, `0bfda76`)
- Added `GET /v1/spectator/chronicle-export` and `web/tale.js` powering the **`[📖 TALE]` Illustrated Valley Chronicle Storybook** (Chronicler Dispatches, Living Biographies with `[📍 Visit]` citizen jump, Pathogen & Cellular Ecology Lineage Tree, World Scars & Sects, and Wax-Sealed Letters) plus **1-click `[⬇ EXPORT STANDALONE HTML]`** generating a self-contained, zero-network offline chronicle file to share with friends.

### 14. Gzip SQLite Snapshots & 10,000-Citizen Stress Benchmark (Pillar 5, `0bfda76`)
- **SQLite Gzip Snapshots (`crates/sim-core/src/persistence.rs`, `flate2` pure-Rust `miniz_oxide`):** Transparent gzip BLOB compression with 100% backwards-compatible fallback for legacy uncompressed `TEXT` snapshots.
- **Measured `--bench-10k` Release Benchmark (`chungus2` Podman, 4 CPUs):**
  - **20 regions × 10,000 individual human FSMs + 20,480 cellular biosphere tiles:** **100 ticks in `161.25 ms` = `1.61 ms/tick` (`620.17 ticks/sec`)**!
  - **Snapshot Compression:** **`11,023.17 KB` raw → `1,673.18 KB` gzipped (`15.18%` of raw, `-84.8%` reduction)**.
- **Full Verification:** **0 compiler warnings**, **44/44 workspace tests passing**, 5-seed × 1,000-tick soak passing (~900 ms/1,000 ticks, deterministic SHA-256 `2700019c06561b9d`), full HTTP/Observatory/Chronicle-Export smoke passing, and live 6-town Living Valley running smoothly on `chungus2` (`http://192.168.1.104:7840/`).


