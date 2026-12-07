# Silt & Seal — Next-Gen Architecture Discussion Reference (Paused for Voice/Design-Desk Side Quest)

**Date:** 2026-12-07  
**Baseline Commit:** `e27b449` (Option A complete & live on `chungus2`: 50/50 tests passing, 5/5 soak emergence pillars, `1.73 ms/tick` at 10,000 living citizens + 20,480 bio cells, gzip snapshots `-84.8%`).

---

## 1. Confirmed Foundation Decision
- **Migrate to One Contiguous Non-Abstract World Space first**, before layering in expanded buildings/professions, emergent tech, and warfare.
  - **Starting size:** `256×256` contiguous tile world (with chunked spatial storage, dirty-chunk simulation, LOD overview rendering, and viewport-scoped streaming designed from day one to scale **much larger** later — e.g. `512×512`, `1024×1024`+).
  - **Observer UX:** Smooth continuous zoom from **Valley / Continent Overview → Town Quarter → Individual Street & Workshop**, with no hard graph-to-pocket-grid scene cut.

---

## 2. Open Design Threads to Resume Live

### A. Visible Zoomed-In Living Towns & Expanded Professions
- Show **where people are actually working and what they are doing** in real time:
  - Citizens walking physically between home, workplace, canal/well, quarry, and market carrying tiny resource bundles/tools with crisp activity badges.
  - Expanded buildings & professions (e.g., Apothecary, Bakery, Kiln, Cartwright, Foundry/Smithy, Timber/Reed Mill, Cistern-Pump, Scribe-Hall, Barracks, Inn/Plaza, Market Stalls).
  - Click any building to open a **Building Card** showing live workers, recipe/tech used, input/output stocks, and production history.

### B. Composable Physical Technology Primitives ("Does the Wheel Emerge?")
- Model **Materials** (reed, timber, limestone/basalt, clay, brine-salt, silica-glass, salvage-iron) with scalar physical properties (`hardness`, `tensile`, `friction`, `water_seal`, `heat_resistance`, `load_bearing`).
- Model **Real Physical Bottlenecks** in the engine (hauling `mass × distance × terrain_friction`, cutting `material_hardness / tool_hardness`, canal seepage, aquifer lift, food spoilage, combat pierce/armor/range).
- **Open Question:** Structured deterministic physical combinatorics (`task × mechanical_form × materials[]`, letting citizens organically prototype inventions to solve local bottlenecks and AI stewards run targeted R&D) vs. LLM-judged freeform invention vs. hybrid.

### C. Warfare, Military & Grounded Conscription
- **No magic spawned armies:** Conscripting a levy pulls real named citizens out of households & workplaces, causing real harvest/workshop shortfalls, household grief diaries, and organic war weariness.
- Armies carry real supply trains (scaled by transport/preservation tech), equip gear crafted in workshops, contest physical terrain chokepoints/bridges/sluices on the contiguous map, and produce returning veterans with injuries, prestige, or political ambition.

### D. Ideologies & Civilizational Objectives
- Give polities and mutating sects concrete ideological charters (e.g., *Commons vs. Guild-Property*, *Ecological Asceticism vs. Industrial Extraction*, *Open Archive vs. Secret Guildcraft*, *Civic Autonomy vs. Imperial Unity*).
- Tie ideology mechanically to both **citizen legitimacy/unrest** and **multi-decade civilizational ambitions** so 3–4 AI factions with distinct charters and asymmetric resources organically diverge into trade leagues, cold wars, espionage, schisms, and real conflicts.

### E. Setting & Biome Scope
- **Open Question:** Stay strictly inside the Dying Earth / Qud desert-basin aesthetic (salt, aquifers, ruins, amber mycelia, salvage-iron) OR broaden into a multi-biome valley/continent (forests, rivers, highlands, deserts, coasts) so factions naturally control wildly different raw materials.
- **Open Question:** Target starting faction count (e.g., 3–4 sovereigns + non-state powers) and balance of cooperation vs. territorial/ideological conflict.
