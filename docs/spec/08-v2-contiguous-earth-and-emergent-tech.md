# Silt & Seal v2 — Contiguous Far-Future Earth, Open-Ended Skills & Physical Tech Substrate

**Date:** 2026-12-07  
**Branch:** `v2` in `/home/swatson/Repos/silt-and-seal` (reusing `SiltLang`, `server`, `cli`, `chronicler`, `agent.py`, gzip SQLite persistence, Epistemic Fog, Archives/Codex-Chips, and SC2K pixel-art visual architecture while replacing the 2-tier abstract world kernel).

---

## 1. Contiguous Far-Future Living Earth (`256×256` Chunked World, Built to Scale to `512×512+`)
- **Spatial Model:** One continuous tile plane partitioned into `16×16` chunks (`16×16` = 256 chunks for `256×256` = 65,536 tiles; designed with chunk sleeping and viewport-scoped streaming so larger worlds scale cleanly without O(N) idle updates or browser overload).
- **Setting:** Far-future living Earth (*Caves of Qud* tone without total ruin) featuring asymmetric multi-biome geography:
  - **Fertile River Valleys & Alluvial Plains** (arable soil, fresh water, hydro head, reed marshes)
  - **Hardwood Forests & Grasslands** (timber, fiber/hemp, pastureland for livestock & draft animals)
  - **Highland Ridges** (limestone/basalt, iron ore, copper ore, coal seams)
  - **Arid Salt & Oil Basins** (brine-salt, crude oil seeps, silica sand, pre-collapse salvage ruins)
  - **Subsurface & Ecological Layers:** Continuous groundwater/aquifer depth, soil salinity & fertility, mineral/coal/oil deposit seams, cellular plant/mycelia/pathogen ecology, and grazing livestock herds.
- **LLM Abstraction (`SiltLang`):** Never dumps 65,536 raw tiles to the LLM. The kernel continuously clusters contiguous settlements, outposts, mines, corridors, and power nets into compact semantic tables (`@town`, `@seam`, `@corridor`, `@tech`, `@grid`, `@levy`, `@guild`) while all simulation physics executes tile-by-tile on the contiguous grid.

---

## 2. Open-Ended Emergent Skills & Roles (Zero Fixed Profession Ceiling)
- **No Hardcoded `Vocation` Enum:**
  - Every individual human (`3,000–5,000` initial live citizens, scaling toward `10,000+`) has:
    1. **5 Universal Base Aptitudes:** `strength`, `dexterity`, `wit`, `attunement`, `presence`.
    2. **Sparse Open-Ended Skill Vector:** `skills: Vec<(SkillId, u8)>` (typically 4–12 practiced skills per person).
  - **Dynamic `SkillRegistry` (`WorldState.skill_registry`):**
    1. **Base Physical Crafts** emerge from `(Process, Material)` pairs (e.g., *Stonecutting*, *Iron-Smelting*, *Herding*, *Grain-Farming*, *Carpentry*, *Oil-Refining*, *Herbal-Healing*).
    2. **Technology-Minted Skills:** Every newly discovered physical Tech Blueprint automatically mints its own `SkillId` (e.g., *Cartwrighting*, *Boiler-Fitting*, *Dynamo-Winding*, *Combustion-Tuning*). First operators start at skill `0` (slow, higher wear/failure risk), learn by doing, and transfer apprenticeship bonuses to coworkers and household youths—organically birthing new trade classes!
    3. **Institutional / `SiltLang` Guild Skills:** AI Stewards and Sects can define custom guild disciplines via `SiltLang` (`guild:<name>`) tied to real tasks (e.g., *Canal-Surveying*, *Pike-Drill*, *Signal-Relay*, *Ledger-Auditing*).
  - **Utility Task Selection + Job Inertia:** Citizens choose nearby work weighted by `local_wage_or_need × aptitude_and_skill_efficiency`, with a gentle workplace inertia bonus so towns exhibit recognizable daily commutes (`Home → Workplace → Market → Home`) without chaotic per-tick thrashing. Display titles (*"Master Boiler-Wright"*, *"Iron-Smelter"*, *"Cart-Hauler"*) are computed purely from top practiced skills and recent work.

---

## 3. Composable Physical Technology Substrate (Zero Hardcoded Tech Tree)
- **6 Physical Domains with Real Conservation & Cost:**
  1. **Mass & Ground Friction (Hauling):** `work_cost = mass × distance × terrain_friction / rolling_factor`
  2. **Thermal Energy (Combustion / Heat):** `heat_output = fuel.energy_density × burn_rate`, bounded by vessel `melt_temp` and `pressure_seal`
  3. **Fluid Head & Pressure:** river head, aquifer pumping lift, pressurized steam/gas expansion
  4. **Mechanical Work (Watts / Torque):** human (~75W), draft animal (~500W), waterwheel, windmill, steam piston, combustion chamber
  5. **Electrical Power (Watts over Conductive Grids):** `line_loss = I²R` over copper/salvage wire tiles—enabling remote factories, pumps, and lights far from coal or hydro sources
  6. **~12 Physical Materials with Scalar Properties:** `wood, stone, clay, fiber, leather, salt, silica_glass, copper, iron, coal, crude_oil, salvage_alloy` → `{density, hardness, tensile, melt_temp, pressure_seal, conductivity, energy_density, workability}`
- **~10 Composable Coupler Primitives:**
  - `RollingContact(mat)` · `EdgeTool(mat)` · `HeatVessel(fuel, vessel_mat)` · `PressureToTorque(fluid, chamber_mat)` · `TorqueToCurrent(coil_mat, core_mat)` · `CurrentToTorque(coil_mat)` · `KilnSmelt(fuel, ore)` · `PipeConduit(mat)` · `DistillRefine(fuel, input)` · `Preservation(agent)`
- **Emergent Invention Pathways (Zero Hardcoded Tech Arrows):**
  - A **Tech Blueprint** is a small directed graph of 2–5 physical couplers evaluated deterministically by the physics engine (`efficiency`, `power_watts`, `reliability`, `build_materials`, `required_skill`).
  - **Two Discovery Engines:**
    1. **Bottom-Up Citizen Tinkering:** Skilled citizens facing a real local bottleneck (long haul distances, flooded mines, fuel-hungry kilns, power-starved workshops) prototype coupler combinations using locally available materials. A river-rich copper society can organically invent **Hydro-Electricity** *before* ever touching coal; a timber-and-road town invents **Carts**; a coal-and-iron mining hub invents **Steam Pumps & Engines**; an oil-basin society invents **Internal Combustion**.
    2. **AI Steward R&D & Espionage:** Agents inspect local bottlenecks + material inventories via `SiltLang`, commission targeted physical prototypes (`! prototype(...)`), codify proven mechanisms onto stealable **Blueprint Codex-Chips**, and diffuse or guard them across borders.

---

## 4. Downstream Ideologies, Real Conscription & Contiguous Warfare
- **Ideology Emerges From Material Reality:** Citizens' workplace experience, ecological stress, inequality, and trade exposure drive local ideological drift along concrete axes (*Commons vs. Guild-Property*, *Ecological Stewardship vs. Industrial Extraction*, *Open Knowledge vs. Trade Secrecy*, *Local Autonomy vs. Centralized State*).
- **Conflict Downstream of Real Constraints:** Starting with 3–4 asymmetric factions across distinct biomes (e.g., fertile river valley, iron/coal highlands, forest/copper foothills, oil/salvage basin), polities trade first—and face real conflict when resource shortages, tariffs, embargoes, currency crises, or ideological rifts collide.
- **Grounded Conscription & Supply Lines:** Calling a levy drafts **real named citizens** out of households and workplaces (visibly slowing those exact farms, mines, and workshops), equips them with gear actually fabricated in workshops, and supplies them via real pack-bearers, carts, or engine-driven convoys traversing the contiguous map's roads, bridges, and chokepoints.

---

## 5. SC2K Isometric Observatory, Visual Readability & Finder Tools
- **Keep SC2K Isometric Pixel Art:** Chunk-cached offscreen isometric tiles + 3-tier smooth zoom:
  - **Tier 1 (Continent / Valley Zoom):** Clean biome elevation, rivers, faction territory tints, road highways, power lines, smoke plumes, moving trade convoys & armies.
  - **Tier 2 (Town Quarter Zoom):** Distinct SC2K architectural silhouettes (Farms, Pastures, Mines, Kilns, Foundries, Cartwrights, Boiler-Houses, Dynamos, Apothecaries, Bakeries, Scribe-Halls, Barracks, Bazaars), auto-tiled roads/canals/bridges/power-poles.
  - **Tier 3 (Street & Workplace Zoom):** Walking pixel citizens carrying resource bundles/tools with crisp activity badges, live worker rosters & production I/O on clicking any building, and home↔work commute arcs.
- **Finder & X-Ray Tools (`Ctrl+K`):** Instant search & jump to any named citizen, building, mineral/oil seam, discovered Tech Blueprint, power grid, skill guild, or marching levy—pairing SC2K's iconic atmosphere with effortless observability.
- **Art Asset Pipeline:** Programmatic pixel sprites for seamless auto-tiled terrain/infrastructure + Retro Diffusion / PixelLab MCP for hero building/portrait/landmark sprite upgrades (with `bc250-1` `sd-server` available as local fallback if ever needed).

---

## 6. Playable Milestone Sequence (Branch `v2`)
1. **Milestone 1 — Contiguous `256×256` Far-Future World & Smooth 3-Tier SC2K Zoom:** Chunked `256×256` multi-biome worldgen (rivers, forests, highlands, oil/salt basins, mineral/coal/oil/salvage seams, cellular ecology & livestock), viewport-scoped `/v1/spectator/chunk` streaming, and chunk-cached smooth-zoom SC2K Isometric Observatory + `Ctrl+K` Finder.
2. **Milestone 2 — Open-Ended Skill Citizens, Visible Workplaces & Building I/O Cards:** Base aptitudes + dynamic `SkillRegistry`, emergent utility-based task selection with inertia, visible citizen commutes carrying goods/tools, expanded buildings, and clickable Building I/O & Worker Roster cards.
3. **Milestone 3 — Composable Physical Tech Substrate:** 6-domain Energy/Material physics engine + ~10 couplers, bottom-up citizen tinkering + AI Steward `! prototype` R&D, technology-minted skills, Blueprint Codex-Chips, and visible carts, steam engines, power poles/grids, and combustion machinery on the map.
4. **Milestone 4 — Downstream Ideologies, Real Conscription & Contiguous Warfare:** Lived-work ideological drift, 3–4 asymmetric AI factions, real citizen conscription pulling workers from buildings, crafted weapons/armor, physical supply trains, and chokepoint conflict on the contiguous map.
