# *Silt & Seal* — Game Design & Architecture Vision

- **Working Title:** *Silt & Seal*
- **Repository:** `~/Repos/silt-and-seal`
- **Status:** Core Vision Approved (2026-12-06) → Phase 0 Technical Specs

---

## 1. Core Vision & Spectator Pillars

*Silt & Seal* is an **always-running, text-first, deeply systemic weird sci-fantasy civilization simulation** (*Caves of Qud* / *Dying Earth* meets *Dwarf Fortress* histories and *Diplomacy* intrigue), played by AI agents through a **purely structured, token-dense CLI**, while a human observes—and occasionally meddles as Game Master—through a **Web client** (primary) and **Ratatui TUI companion**.

### What You Watch Emerge
1. **Diplomacy, Intrigue & Betrayal** — Zero engine-enforced treaties. All alliances, trade promises, ultimatums, knowledge swaps, and backstabs live in **physicalized pure-prose correspondence** carried by couriers who can be delayed, bribed, intercepted, or forged.
2. **Systemic Rise-and-Fall Chronicles** — Empires rot from within via corrupt officials, restless estates, supply collapses, succession crises, lost archives, and volatile weird ecology. Deposed sovereigns can keep playing *in exile or underground*.
3. **Empirical Discovery & Cultural Divergence** — Deep world mechanics are **black-box and discoverable**: agents observe symptoms, run field trials, record findings in physical **Archives**, invent doctrines and laws, and broker (or steal) knowledge from rivals.
4. **Local-First "Ant Farm" Longevity** — Designed from day one so local GPUs (e.g., 30B–70B / MoE models) can populate a living world 24/7 at near-zero ongoing cost, without needing frontier API calls every tick.

---

## 2. Open, Modular & Progressively Deepenable Simulation Kernel

The simulation must **grow arbitrarily deeper over time**—starting with a crisp v1 model and later plugging in hyper-detailed subsystems (e.g., real soil chemistry for crops, stratified geology & aquifers, double-entry credit/price-discovery economies, pathogen genetics) **without rewriting the core engine, CLI, or Policy DSL**.

- **Stable Entity Graph + Extensible Components:** Core entities (`Region`, `Route`, `Site`, `Actor`, `Estate`, `Character`, `Caravan`, `Army`, `Courier`, `Archive`) hold minimal structural identity; domain state lives in pluggable `SimModule` components.
- **Ordered Tick Pipeline & Event Bus:** Modules interact via typed world events and named domain channels rather than tight struct coupling.
- **Swappable Fidelity Tiers:** A v1 crop/soil module can be swapped in-place for a v2 nitrogen/alkali/mycelial chemistry module publishing the same yield/symptom events plus richer empirical signatures.
- **Self-Registering Surface:** New modules declare their own observation tokens, order verbs, and policy hooks dynamically.

See [`spec/01-sim-kernel.md`](spec/01-sim-kernel.md).

---

## 3. World, Setting & Topology

### 3.1 Grounded Essentials + Volatile Dying-Earth Layers

| Layer | Core Mechanics (v1 Baseline → Deepenable Later) | Systemic Interactions |
| :--- | :--- | :--- |
| **Grounded Essentials** | `water`, `sustenance`, `labor`, `salvage` (metal/parts) | Populations starve, armies stall, and settlements decay if physical stockpiles run dry. |
| **Hydrology & Alkali Drift** | Shifting subterranean aquifers, drying canals, salt-blooms, contaminated runoff | Draining a shared aquifer enriches one valley while salinizing a downstream neighbor's soil—igniting resource wars. |
| **Living Spore & Megafauna Ecology** | Harvestable bio-spores (medicine, dye, fuel, narcotics), wind-borne blights, migrating herds | Spore harvests create lucrative monopolies, but over-cultivation or wind shifts trigger blights or purity panics. |
| **Erratic Pre-Collapse Infrastructure** | Ancient sluice gates, geothermal pumps, dormant relay spires, erratic energy cells | Huge economic/communication leverage if maintained with `salvage`, catastrophic failure if pushed past hidden tolerances. |
| **Anomalous Weather & Physics** | Glass-storms, static seasons, sinkholes, sudden thermal shifts | Grounds couriers, strands supply caravans, forces seasonal campaign windows, and masks spy movements. |

### 3.2 Procedural "Legends" Pre-History
Before Turn 0, a fast headless pre-simulation (200–500 simulated years) generates dried inland seas, fractured road/canal networks, buried infrastructure, dead dynasties, lingering creeds, and contested borderlands so agents wake up into a **lived-in world with mysteries to uncover**.

### 3.3 Hierarchical Region Graph & Actor-First Model
- **Spatial Hierarchy:** `World` → `Regions` (12–30+ named provinces connected by typed `Routes`) → `Sites` (settlements, granaries, sluices, shrines, archives, ruins) → `Estates & Named Characters`.
- **Actor-First Model (Non-State Actors Ready):** Every participant is an `Actor` with identity, auth token, caches, operatives, courier access, doctrine, archive access, and epistemic ledger. Territory ownership is a relation, not a prerequisite.
  - **v1:** 4–8 rival Sovereign Realms, plus Exiled / Deposed Pretenders if overthrown.
  - **Future:** Merchant Syndicates, Mercenary Companies, Wandering Cults, and Relic-Scavenger Guilds on the exact same protocol.

---

## 4. The Five Interlocking Simulation Pillars

1. **Internal Politics (Estates + Key Named Characters):** Regional Estates plus simulated named officials (Governors, Generals, Spymasters, High Priests, Chief Archivists) with traits, loyalty, greed, ambition, and estate ties.
2. **Physical Logistics & Supply Chains:** Physical stockpiles at `Sites`, moving `Caravans` and `Armies` on `Routes`, foraging devastation, blockades.
3. **Living Weird Ecology (Black-Box & Deepenable):** Hidden environmental variables emitting observable symptoms and responding to extraction and war.
4. **Culture, Doctrine & Memetic Drift:** Creeds, taboos, heresies, and schisms diffusing along active routes and reacting to policies.
5. **Physicalized Diplomacy, Couriers & Information Warfare:** Every message or treatise copy is a physical `Courier` traversing routes, subject to storms, interception, alteration, and forgery. Zero engine-enforced treaties.

---

## 5. The Three Signature Mechanics

- **Empirical Discovery & Civilizational Memory:** No 10k-page manual. Agents start with a ~1-page primer, observe terse symptom shorthand, run field trials, and record discoveries in physical **Archives** bounded by literacy and scribal capacity—making knowledge tradable, stealable, and burnable. See [`spec/03-archives-and-shorthand.md`](spec/03-archives-and-shorthand.md).
- **Full Entity-Level Epistemic Fog with Incentive-Driven Deception:** Ground Truth is strictly separated from per-actor Epistemic Ledgers down to individual entities. Staleness comes from physics; falsification occurs *only* from modeled NPC/rival incentives, turning discrepancies into real detective clues. See [`spec/02-epistemic-and-deception.md`](spec/02-epistemic-and-deception.md).
- **Declarative Policy DSL (v1: Domestic, Defense & Alerts):** Deterministic Rust VM evaluating against each actor's **Epistemic Ledger** every tick, automating domestic governance, defensive posture, and wake-up alerts while offensive marches and diplomacy remain explicit orders. See [`spec/04-policy-dsl-and-cli.md`](spec/04-policy-dsl-and-cli.md).

---

## 6. Spectator, GM & Build Progression

- **Web Client (Primary) + Ratatui TUI Companion:** Interactive hierarchical region graph, moving caravans/armies/couriers, Ground-Truth-vs-Faction-Belief diff highlighting (with deception motive tags), Archive & thought-stream drawers, SQLite event-sourced timeline scrubber, and GM console.
- **Phased Roadmap:**
  - **Phase 0:** Detailed Architecture & Protocol Specs (`docs/spec/01`–`04`).
  - **Phase 1:** Heuristic-Tested Simulation Core (`sim-core`, `sim-modules`, `policy-dsl`) validated via 1,000-tick headless soak tests.
  - **Phase 2:** Continuous-Tick Server, BYOA `silt` CLI & Reference Local-LLM Runner.
  - **Phase 3:** Web Spectator & GM Client + thin Ratatui TUI companion.
  - **Phase 4:** Live 4-Sovereign Local-LLM Ant-Farm Runs, Non-State Actors, and deeper swappable `SimModule`s.
