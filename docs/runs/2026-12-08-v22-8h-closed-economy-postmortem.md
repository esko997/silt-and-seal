# Silt & Seal v2.2 — Overnight 8-Hour Closed-Economy Run Postmortem (`aquarium3`) & v2.3 Refinement Plan

**Date:** 2026-12-08 (`00:40 → 08:48 EST`, **8h 07m continuous**, `0` crashes/restarts across all 6 systemd units)  
**World:** `aquarium3` (`seed=2026120802`, `256×256` contiguous Earth, 8 regions, 4 pure AI sovereigns, 0 NPC Freeholds, 0 NPC Free Powers, `tick_ms=4000`)  
**Final Tick:** **Tick 7,269** (~Year 61 · `aquarium3-final.db` = `641 MB` gzipped SQLite · preserved cross-world `siltlang_library.sqlite` = `1.1 MB` across 2 worlds / `1,730` programs)

---

## 1. Run #1 (`aquarium1`, v2.0) vs Run #3 (`aquarium3`, v2.2) — What Changed

| Dimension | Run #1 (`aquarium1`, v2.0, 6h 08m) | Run #3 (`aquarium3`, v2.2, 8h 07m) |
|---|---:|---:|
| Final Tick / Sim Years | Tick 5,493 (~Year 46) | **Tick 7,269 (~Year 61)** |
| Systemd Restarts (all 6 units) | `0` | **`0`** |
| Surviving AI Sovereigns | 3/4 (1 exiled by NPC Freeholds; 111 Freehold actors) | **4/4 (0 exiles, 0 Freeholds, 0 Free Powers)** |
| Diplomatic Couriers Sent | ~42 | **`247` (~6× increase!)** |
| First Contacts & Inter-Faction Highways | Pre-connected at Tick 0 | **6/6 organic First Contacts (t29–t116), 6 highways + 46 river bridges blazed from physical Stone** |
| Tech Era Duration (17 Blueprints) | `t342` (~23 min saturation) | **`t2 → t4,680` (~5.2 hours organic arc!)** |
| Closed-Loop Mass Conservation | Thin-air workplace refills | **`181,025` extracted · `90,610 → 71,212` processed · `33,324` sunk · `356` minted · `308` in transit** |
| Bilateral Clearing Houses | None | **6/6 pairs active · `1,246` cross-faction shipments · `>230k` gross volume** |
| Physical Metal-Backed Minting | None | **`11` mintings (`356` Salvage Alloy → `+8,900` coin; real FX depreciation `2.50 → 0.88`)** |
| Living Citizens & Skills | ~1,440 / 21 skills | **`2,560` living (`3,549` total records) / `23` skills / `4` copper `I²R` grids** |
| Chronicler Dispatches (`gpt-6.2-sol`) | 264 (`0` err) | **`475` (`0` err)** |
| Levies Raised / Skirmishes Fought | `0` / `0` | `0` / `0` (still peaceful mercantilism) |

---

## 2. Sovereign-by-Sovereign Performance & Macroeconomic Divergence

| Sovereign | Corner & Endowment | Model & Backend | Final Treasury | Money Supply | Final FX | SiltLang Programs (Err %) | Behavior & Economic Arc |
|---|---|---|---:|---:|---:|---:|---|
| **Ochre League** | NW River Delta (grain, clay, water) | `qwen3.8:27b-orcarouter` (Ollama) | `36.05` | `2,400` | `2.00` | `394` (`29.7%`) | Ran `-48,037` trade deficit vs Silt Compact importing industrial goods; drained liquid coin; heaviest automation author (`29` standing policies + `1` FSM, `288` triggers); negotiated late-game famine livestock relief with Salt Wardens. |
| **Silt Compact** | NE Iron & Coal Highlands | `gpt-6-luna` (Codex thread) | `49,880.82` | `2,400` | `2.00` | `486` shared (`11.3%`) | Continental industrial export superpower (`+89,762` surplus vs Salt Wardens, `+48,037` vs Ochre, `+42,462` vs Cistern); hit `50k` treasury cap; operated steam convoys and `1,051 W` copper grid; held exports carefully once Peak Coal/Iron hit. |
| **Cistern Hegemony** | SW Hardwood Forests & Copper | `gpt-6-luna` (Codex thread) | `15,693.14` | `2,400` | `2.00` | *(with above; `0` policies/FSMs)* | Enacted **5% `crude_oil` import tariff** (`63.51` coin collected); blazed 337-tile / 18-bridge trans-continental highway (`Glass Wadi ↔ Cinder Pass`); pioneered `Wood Freight Carts`. |
| **Salt Wardens** | SE Oil, Salt & Salvage Basin | `gpt-6.2-sol` (Codex thread) | `1,583.19` | `11,300` | `0.885` | `323` (`9.3%`) | Cleanest strategic execution (`90.7%` pass rate, `1` FSM / `70` triggers); **minted `356` physical `Salvage Alloy` into `+8,900` coin** across 11 orders, causing textbook monetary + BoP FX depreciation (`2.50 → 0.885`, cross-rate `2.26–4.03`); audited bilateral waybills (`Seal 7541`) and offered 60 livestock famine relief. |

### Final Bilateral Clearing House Balances (Tick 7,260)
- **Silt Compact ↔ Salt Wardens:** `94,447 → 4,686` (`net +89,762`, `420` shipments, `FX 2.26`)
- **Ochre League ↔ Silt Compact:** `6,136 → 54,173` (`net -48,037`, `291` shipments, `FX 1.00`)
- **Silt Compact ↔ Cistern Hegemony:** `51,490 → 9,029` (`net +42,462`, `398` shipments, `51.68` tariffs, `FX 1.00`)
- **Ochre League ↔ Salt Wardens:** `11,433 → 3,121` (`net +8,312`, `121` shipments, `FX 2.26`)
- **Cistern Hegemony ↔ Salt Wardens:** `1,350 → 237` (`net +1,113`, `11` shipments, `11.83` tariffs, `FX 4.03`)
- **Ochre League ↔ Cistern Hegemony:** `962 → 58` (`net +904`, `5` shipments, `FX 1.00`)

---

## 3. Root-Cause Lessons Learned (Empirical Diagnostics from `aquarium3-final.db`)

1. **Monetary Non-Conservation on Insolvent Buyers (`trade_v2.rs` + `salvage_reserves` `500.0` Cap):**
   - When `Ochre League` drained to `0.0` coin, `buyer_curr.treasury_coin` clamped at `0.0` while `Silt Compact` still received the full `+net_seller` coin — leaking new coin into `Silt Compact` (`50k` cap) while leaving `Ochre League` starved of coin (`109` civic rejections for `commission_healers`, `sponsor_festival`, `plant_reeds`).
   - All 4 currencies also hit `economy_v1.rs`'s hardcoded `salvage_reserves = 500.0` cap, muting reserve backing growth after metal minting.
2. **Peak Seam Depletion Too Early + 5 Rich Central Wilderness Seams Unreachable:**
   - **27 of 32 geological seams depleted to `0`** before Year 60 (all corner iron, coal, clay, limestone, and salt seams dried up), leaving **5 untouched central wilderness seams (`3,063` iron, `2,861` copper, `3,142` coal, `2,811` oil, `3,042` salvage)** sitting idle outside every corner's 44-tile radius!
   - With no deep-shaft prospecting, no scrap-metal reclamation, and no mechanic to claim/contest central wilderness seams, late-game industry hit a permanent zero-iron/zero-coal wall and sovereigns had no concrete resource prize to contest with citizen levies.
3. **The "Zero Grain / 4,400 Bread" Warehouse Trap & Hardcoded `12` Copper Wire Cap:**
   - Every single region ended with **`grain: 0`** while stockpiling **`2,007–4,447` Bread** because `Bakery` baked 100% of raw grain unconditionally with zero grain reserve and zero bread cap. This tricked sovereigns into thinking they had "zero grain" and starved Apothecaries of grain.
   - Every single region also hit `Workshop`'s hardcoded `copper_wire < 12` ceiling, choking copper-wire exports.
4. **`archive_write` Control Bug Caused `70` Order Rejections (#1 Rejection Overall — 31%):**
   - `archive_write: actor does not control archive site` fired **70 times** when agents wrote to an archive using a region ID or omitted an explicit archive ID instead of resolving their own controlled archive.
5. **SiltLang Library Paper-Cuts & Codex `[MINDS]` Continuity:**
   - Trailing-comma errors dropped to **0** (fixed in v2.2!).
   - Remaining top SiltLang errors: `decree_budget_exceeded` (`48×`), `! ship_good` wrong arity/named args (`34×`), `help` (`23×`), `ration` instead of `set_ration` (`13×`), and `@caravan`/`@order` (`9×` each).
   - Codex sovereigns stopped calling `silt thought` explicitly after ~t2050 (even though they ran actively to t7269!), leaving `[MINDS]` quiet for those 3 models late-game.
   - Only `Salt Wardens` used `! mint_coin`, and only NPCs (plus 1 sovereign order) opened `! future` contracts.

---

## 4. Silt & Seal v2.3 Refinement Plan

1. **Strict Monetary Conservation & Bilateral Trade Credit (`trade_v2.rs`, `economy_v1.rs`):**
   - Convoys only transfer `actual_paid = gross.min(buyer_treasury)` to sellers/customs — zero thin-air seller coin! Unpaid balances accrue as explicit bilateral trade arrears (`ClearingHouseRecord`), and autonomous merchants stop exporting to deeply insolvent buyers (`treasury < 40` and high negative clearing balance) until they export, mint metal, or settle arrears.
   - Raise `salvage_reserves` ceiling (`500.0 → 5000.0`) so physical metal-backed minting scales FX cleanly.
2. **Sustainable Multi-Day Seams, Deep-Shaft Prospecting, Scrap Reclamation & Contested Wilderness Seams (`worldmap_gen.rs`, `workplaces_v2.rs`, `worldmap_v2.rs`, `conflict_v2.rs`):**
   - Scale geological seam richness **3×** (`~8,000–12,000` units) so corner reserves last across multi-day runs while still depleting genuinely.
   - Add **`! prospect(region)`**: consumes `Tools` + `Timber` + coin to sink deeper shafts into depleted/low local seams (yielding diminishing deep strata so late-game metallurgy never dead-ends permanently).
   - Add **Workshop scrap reclamation**: when `IronOre == 0 && IronIngot == 0` and `SalvageAlloy >= 2`, Workshops can smelt `SalvageAlloy` into `IronIngot` + `Tools`.
   - Add **`! claim_seam(seam_id)`**: lets a sovereign claim and extract from a scouted **central wilderness seam** (delivering ore to their nearest controlled region along with a real transport overhead) — AND an opposing `CitizenLevy` marching within 6 tiles of a claimed wilderness seam **seizes control** of it, giving AI sovereigns an organic, high-stakes territorial resource prize!
3. **Balanced Processor Buffers & Warehouse Caps (`workplaces_v2.rs`):**
   - `Bakery` preserves a **`>= 20 Grain` seed/apothecary/trade buffer** and pauses baking when `Bread >= 350`.
   - `Kiln` preserves **`>= 12 Clay`** and pauses firing when `ClayBrick >= 350`.
   - `Workshop` raises `CopperWire` production cap from `12 → 80` and caps `Tools` at `160`.
4. **Eliminate Top Rejections & SiltLang Paper-Cuts (`archive_v1.rs`, `policy-dsl`, `server`):**
   - Auto-resolve an actor's controlled archive in `archive_write` when the target is a controlled region ID or omitted (eliminating the `70×` rejection!).
   - Upgrade `! ship_good` to accept **4-arg** `(from, to, commodity, qty)`, **3-arg** `(to, commodity, qty)` (auto-selecting the owned region with most stock!), AND **keyword args** (`from=`, `to=`, `commodity=`, `qty=`).
   - Add `ration` alias for `set_ration`, `@convoy` / `@caravan` collection (active trade convoys & supply trains), and wire `! prospect` & `! claim_seam` into SiltLang + `PRIMER_SILTLANG.md` + `worldmap.js` claimed-seam overlays.
5. **Continuous Codex `[MINDS]` Telemetry & Economic Brief Hints (`runners/local-agent/agent.py`):**
   - Automatically post each Codex turn's concise summary via `silt thought` if the model didn't post a thought during the turn.
   - Surface compact actionable v2.3 hints in wake-up briefs (mintable metal when treasury is low, depleted seams for `! prospect`, scouted unclaimed central seams for `! claim_seam`, and active `@futures` seasonal spreads).
