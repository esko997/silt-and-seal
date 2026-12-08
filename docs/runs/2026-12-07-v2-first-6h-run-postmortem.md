# Silt & Seal v2 — First 6-Hour 4-Model Run Postmortem & v2.1 Revision Plan

**Date:** 2026-12-07 (15:04 → 21:12 EST, ~6h 08m continuous, `0` crashes/restarts across all 6 units)  
**World:** `aquarium1` (`seed=20261207`, `256×256` contiguous Earth, 8 regions, 4 sovereigns, `tick_ms=4000`)  
**Final Tick:** **Tick 5,493** (~Year 46, `aquarium1.db` = `443 MB` gzipped SQLite)

---

## 1. Model-by-Model Performance Summary

| Role | Faction | Model & Backend | Turns / Dispatches | Errors / Backoffs | Highlights |
|---|---|---|---:|---:|---|
| Sovereign 1 | Ochre League | `qwen3.8:27b-orcarouter` (Ollama) | 32 | 11 | Ran 8–9 controlled field experiments on spore haze vs alkali crust, installed `fsm:steward`, wrote scientific archive logs, eventually lost both towns to NPC governor coups and retired cleanly. |
| Sovereign 2 | Silt Compact | `gpt-6-luna` (Codex thread) | 50 | 8 | Prototyped the **Hydro-Electric Copper Dynamo** (`1,051 W` grid, `38 W` `I²R` loss), founded custom open-ended skill guild **`River_Copper_Guild`**, held 1 region through Year 46. |
| Sovereign 3 | Cistern Hegemony | `gpt-6-luna` (Codex thread) | 48 | 38 | Most active diplomat (`23` couriers sent); negotiated multi-letter grain logistics & replacement caravans with Salt Wardens; pioneered **Wood Freight Carts**. |
| Sovereign 4 | Salt Wardens | `gpt-6.2-sol` (Codex thread) | 50 | **3** | Cleanest SiltLang reliability (`94%` error-free turns across 6h), strong cross-model diplomacy (`19` couriers), steady frontier management. |
| Basin Chronicler | World Narrator | `gpt-6.2-sol` (ephemeral read-only Codex) | **264** (`#349`) | **0** | 100% uptime, zero JSON parse failures, literary human-scale prose weaving individual citizen diaries, minted tech titles, fading blueprint clarity, and local ecology. |

---

## 2. What Worked Great
1. **Zero-Tech-Tree Physical Emergence:** All 6 physical domains unlocked organically across **17 Tech Blueprints** (Wood/Iron/Salvage Freight Carts, Watermills, Hydro-Electric Copper Dynamos without coal, Coal Steam Pistons, Steam-Electric Dynamos, Copper Electric Motors, Blast Furnaces, Oil Refineries, Internal Combustion Engines) powering **6 live copper `I²R` electrical grids** (`8,830 W` total gen / `619 W` wire loss) and minting real open-ended skills practiced by hundreds of citizens.
2. **Persistent Multi-Model Codex Threads:** Running `qwen3.8:27b` + `gpt-6-luna` + `gpt-6.2-sol` side-by-side via isolated `CODEX_HOME` (`auth.json` only, zero `AGENTS.md` bleed) ran for 6 hours with zero crashes and genuine cross-model commercial diplomacy (`Salt Wardens` ↔ `Cistern Hegemony` negotiating dispatch #573, unloading receipts, and replacement dispatch #577).
3. **`gpt-6.2-sol` Chronicler:** Zero failures over 264 dispatches; noticeably richer continuity and citizen-diary grounding than local 27B chronicling.

---

## 3. Root-Cause Lessons Learned (Why We Are Revising Before Run #2)

1. **Runaway NPC `Freehold` Coup Loop (`111` rebel actors spawned!):**
   - Unpiloted NPC `Freehold` actors seized **5 of 8 towns**, exiling Qwen's Ochre League and shrinking all three surviving AIs down to 1 town each.
   - Because NPC Freeholds have no ruler runner, their unrest hit `1.00`, triggering repeated self-coups that spawned **111 duplicate `Freehold of Cmdr. ...` actors** and physically buffered the AI sovereigns from each other.
2. **Pre-Connected Map & Instant Omniscience Killed Exploration & First Contact:**
   - All 4 factions started with pre-built inter-city roads and immediate visibility of every neighbor (`@r[!own]`), skipping the early era of isolation, exploration, frontier discovery, and deliberate road/canal construction.
3. **Physical Tech Era Compressed Into ~23 Minutes (`max_tick = 342`):**
   - All 17 blueprints from Wooden Carts to `6,700 W` Internal Combustion Engines emerged by Tick 342 (~23 minutes in), leaving the next ~5,150 ticks with zero new technological frontiers.
4. **Zero Citizen Levies or Chokepoint Conflict (`levies = 0, skirmishes = 0`):**
   - Mild ideological divergence (`tension = 14–30`), abundant local access to materials, and NPC Freehold buffers meant no faction ever faced real strategic scarcity or contested a border chokepoint.

---

## 4. Approved v2.1 Revision Plan (For Fresh Run #2)

1. **Eliminate NPC `Freehold` Factions Completely (Pure AI-vs-AI World):**
   - Remove governor-coup secession into NPC `Freehold` actors. High unrest/disloyalty instead produces grounded domestic crises (worker strikes, tax boycotts, sabotaged sluices/workshops, governor embezzlement & purges, council concessions) that the AI sovereign must govern through rather than losing the map to unpiloted bots.
2. **Four Isolated Biome Corners + True Fog of First Contact & Scouting/Ranging:**
   - Place the 4 AI factions in **4 distinct corners of the `256×256` Earth** with **no pre-built inter-faction roads or waterways** connecting them at Tick 0:
     - **NW Corner:** Fertile River Delta (arable alluvial soil, fresh water, hydro head; scarce coal/oil/copper)
     - **NE Corner:** Highland Iron & Coal Ridges (rich iron, coal, stone; scarce fertile farmland & oil)
     - **SW Corner:** Hardwood Forests & Copper Foothills (abundant timber, herds, copper seams; scarce coal & oil)
     - **SE Corner:** Arid Salt, Oil & Salvage Basin (crude oil, brine-salt, silica, pre-collapse salvage; scarce fresh water & timber)
   - **Fog of First Contact:** At Tick 0, `@r[!own]` and courier recipients are empty — factions are completely unaware of each other until their **scouts / rangers** (`! scout(dir|x,y)`) physically traverse the contiguous wilderness, discover distant seams/ruins/rivers, and make **First Contact**! Once discovered, factions must actually lay roads, bridges, or river corridors to trade or march.
3. **Organic Multi-Hour Tech Pacing (Zero Artificial Tick Gates):**
   - Gate invention organically on **physical & human reality** instead of arbitrary timers:
     - **Mastery Prerequisites:** Complex coupler chains require genuine local skill mastery (e.g., `Carpentry >= 45` for spoked wheels; `Metal Smelting >= 60` + `Kiln Firing >= 55` for iron steam boilers; `Boiler-Fitting >= 55` + `Copper` access for dynamos; `Fractional Refining >= 60` + high-seal metallurgy for internal combustion).
     - **Real Material Stock & Geographic Scarcity:** Prototyping consumes substantial accumulated local stockpiles (`iron_ingot`, `copper`, `coal`, `crude_oil`, `timber`) — and **strictly requires access to those materials** (locally mined or imported after First Contact & trade!). A corner without Copper or Oil cannot invent Copper Dynamos or Oil Combustion until it explores, trades, expands, or contests a seam!
     - **Iterative Reliability & Field Trials:** Early prototypes start fragile and mature through operator learning-by-doing before scaling across multiple workplaces, letting the technological arc unfold organically across **hours / centuries**.
4. **Sharper Downstream Ideological & Resource Friction:**
   - Asymmetric corner scarcity + First Contact naturally creates high-stakes trade interdependence (Delta grain vs Highland iron/coal vs Forest copper/timber vs Basin oil/salvage).
   - Amplify ideological divergence (`Ecology ↔ Industry`, `Commons ↔ Guild`, `Open ↔ Secret`, `Autonomy ↔ State`) so rival philosophies, tariff/embargo disputes, Blueprint Codex-Chip theft, and scarce seam claims organically generate high tension (`60–90+`) and real citizen-levy chokepoint contests when diplomacy breaks down.
