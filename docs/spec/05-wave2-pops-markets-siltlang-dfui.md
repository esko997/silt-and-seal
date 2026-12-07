# Spec 05 — Wave 2: POP Matrix, Monetary Markets, `SiltLang` & DF/Qud Monospace Cockpit

> **Goal:** Deepen *Silt & Seal*'s canonical simulation stack bottom-up with a Victoria-style **Multi-Creed × Multi-Profession POP Matrix**, **Local Clearing Markets + Minted Currencies + Sovereign Debt**, a unified **APL-inspired ASCII Vector Micro-Language (`SiltLang`)**, and a shared **96×40 Dwarf Fortress / Caves of Qud Monospace Grid + Dense Telemetry Matrix** powering both the Web Desk and `silt-tui`.

---

## 1. Wave 2A — Multi-Creed × Multi-Profession POP Matrix (`pops`)

### 1.1 Data Model
Every `Site` (starting with primary `Settlement`s) hosts a `BTreeMap<(Profession, CreedId), PopCohort>`:

| Profession | Linked Estate | Primary Labor Output | Needs Profile |
| :--- | :--- | :--- | :--- |
| `Farmers` | `Peasantry` | Works arable land → `food` | Survival (food, water), Everyday (salvage tools) |
| `WaterKeepers` | `WaterGuild` | Operates wells/canals/sluices → `water` | Survival, Everyday (salvage), Status (guild share) |
| `Salvagers` | `WaterGuild` | Extracts pre-collapse metal/parts → `salvage` | Survival, Everyday (spores medicine) |
| `SporeTenders` | `SporeClergy` | Harvests/cures bio-spores → `spores` | Survival, Everyday (water), Status (ritual) |
| `Scribes` | `Scribes` | Maintains Archives, literacy, audits | Survival, Everyday, Status (archive upkeep) |
| `Soldiers` | `IronLevy` | Garrisons & field armies | Survival, Everyday (salvage gear), Status (pay) |
| `Clergy` | `SporeClergy` | Preaches creed, stabilizes or radicalizes | Survival, Status (shrine/spores) |

```rust
pub struct PopCohort {
    pub profession: Profession,
    pub creed: String,          // e.g. "aquifer_stewardship", "spore_orthodoxy", "salt_ascetic"
    pub size: i64,              // Headcount
    pub wealth: f64,            // Liquid coin held by cohort
    pub literacy: f64,          // 0.0..1.0
    pub health: f64,            // 0.0..1.0 (impacted by spore cough, famine, bitter water)
    pub need_survival: f64,     // 0.0..1.0 (food + water fulfilled)
    pub need_everyday: f64,     // 0.0..1.0 (spores + salvage fulfilled)
    pub need_status: f64,       // 0.0..1.0 (ritual/archive/luxury fulfilled)
    pub militancy: f64,         // 0.0..1.0 (drives unrest, heresy, coup support)
}
```

### 1.2 Dovetailing Mechanics (Bottom-Up Emergence)
1. **Real Labor Production:** `ecology_v1` produces base regional land fertility/water yield, scaled by actual `Farmers` / `WaterKeepers` / `Salvagers` / `SporeTenders` headcount × `health` × `need_everyday`. Conscripting soldiers or losing workers to `sym:spore_cough` physically shrinks next season's harvest.
2. **Estate Power & Unrest Emerge From POPs:** Each regional `Estate`'s `wealth`, `influence`, and `unrest` are computed directly from the sum/weighted average of its constituent POP cohorts—plus **creed friction** when a region's minority creeds clash with the ruling sovereign's `doctrine_tags`!
3. **Physical Refugee Migration (`RefugeeWave` entity on `Route`s):**
   - When a cohort's `need_survival < 0.45` or `militancy > 0.78`, a slice (`5–15%`) detaches as a physical **`RefugeeWave`** entity walking across `Routes` toward an adjacent region with lower `$food` or higher safety.
   - Upon arrival, refugees merge into the destination Site's `(Profession, Creed)` matrix—**physically exporting foreign creeds, heresies, cheap labor, rumors, and granary strain across borders!**
4. **Religious Schisms & Assimilation:** High `Clergy` status-fulfillment slowly converts minority cohorts toward the dominant local creed; unmet needs + foreign refugees seed splinter creeds (`salt_ascetic`, `glass_penitent`).

---

## 2. Wave 2A — Local Markets, Minted Currencies & Sovereign Debt (`economy`)

### 2.1 Local Clearing Markets (Per Site)
Each Site maintains a `SiteMarket`:
- `prices: BTreeMap<ResourceKind, f64>` (expressed in local sovereign currency; base anchor ~`1.0` for food/water, `3.0` salvage, `2.5` spores).
- `supply_tick`, `demand_tick`, `inflation_ema`.
- Every tick (or 5-tick clearing cycle):
  1. Site producers sell harvest/extraction into the local market (after provincial tax-in-kind / ration holds) and pay wages to POP cohorts.
  2. POP cohorts spend `wealth` in strict priority: **Survival (`food`, `water`) → Everyday (`salvage`, `spores`) → Status**, updating `need_*` scores from actual quantities purchased!
  3. Prices adjust smoothly toward clearing (`price *= (demand / supply)^0.15`, clamped gently per tick to avoid numerical oscillation).

### 2.2 Faction-Minted Currencies & Debasement
Each Sovereign `Actor` maintains a `CurrencyState`:
- `code: String` (e.g. `OCH` Ochre Scrip, `SLT` Silt Mark)
- `salvage_reserves: f64` (physical metal/salvage backing the mint)
- `money_supply: f64`
- `purity: f64` (`1.0` pure → `0.3` heavily debased)
- `fx_vs_salvage: f64` (derived from `salvage_reserves / money_supply * purity`, adjusted by sovereign credit!)
- **Debasement Lever (`order debase` / `@cur[own] ! debase(.15)`):** Mints emergency treasury coin to pay armies, bribes, or relief grain—immediately lowering `purity`, pushing up street prices (`inflation`), and angering `WaterGuild` merchants!

### 2.3 Sovereign Credit & Debt (`DebtLedger`)
- Sovereigns can **borrow** from domestic or neighboring Merchant Guilds (`order borrow amount=500`), accruing seasonal interest (`rate` rises with inflation & prior defaults).
- **Default (`order default` or inability to pay):** Wipes debt principal, crashes `fx_vs_salvage`, drops `WaterGuild` loyalty sharply, and freezes credit lines for 120 ticks.

### 2.4 Autonomous Merchant Arbitrage & Epistemic Price Fog
- Every 10 ticks, NPC Merchant Guilds scan adjacent `Route` pairs: if `(dest_price * fx_ratio) - origin_price - tariff - hazard_premium > 0.35`, an **autonomous Merchant Caravan** spawns, buys surplus at the cheap site, hauls it across the route (paying or evading border tariffs!), and sells into the drought-hit market!
- **Official vs. Street Price Fog:** Distant/corrupt governors can continue reporting stale official ledger prices while actual street `$food` triples—giving agents a brand-new forensic clue when caravan receipts report booming street prices!

---

## 3. Wave 2B — `SiltLang` (Unified APL-Inspired ASCII Vector Micro-Language)

Exposed via `silt x "<expr; expr; ...>"` (and a single `run_silt_x` tool in `runners/local-agent/agent.py`), fitting in a **~20-line primer cheat-sheet** with zero Unicode tokenizer penalties.

### 3.1 Core Grammar (1-Token ASCII Sigils)

| Construct | Syntax | Meaning / Example |
| :--- | :--- | :--- |
| **Collection** | `@r` `@s` `@e` `@p` `@m` `@c` `@a` `@k` `@cur` | Regions, Sites, Routes, POPs, Markets, Caravans, Armies, Couriers, Currencies |
| **Filter** | `[pred & pred \| !pred]` | `@r[own & food_d<20 \| ?soil_crust_white]` |
| **Projection** | `{f1,f2,...}` | `@r[own]{id,pop,food_d,$food,unr,sym}` → ultra-compact TSV! |
| **APL Reduction** | `+/` `</` `>/` `avg/` `#/` | `+/ @r[own].food` (sum), `</ @r[own].food_d` (min), `#/ @p[own & unr>.6]` (count) |
| **Batch Action** | `! act(args)` | `@r[id=e5] ! audit; @r[id=e1] ! exp(silt_leach); @cur[own] ! debase(.10)` |
| **Standing Policy** | `p:<name> <sel> -> <acts>` | `p:drought @r[own & (food_d<20\|?soil_crust_white)] -> ration(.7), !H:drought` |
| **Symptom Test** | `?<sym>` | `?soil_crust_white`, `?granary_thin` |
| **Alert Shorthand** | `!L:tag` `!M:tag` `!H:tag` | Emits `WakeAlert` of Low/Med/High severity |
| **Royal Agenda** | `ag: doing=... \| next=...` | Compaction-safe 2-line Working Brief surfaced in `silt status` |

### 3.2 Empirical A/B Benchmark on `chungus2`
Before retiring verbose CLI commands (we keep them as fallback!), we will run a controlled benchmark on `chungus2` using both **`qwen3.8:27b-orcarouter`** and **`qwen4:35b-a3b-unsloth`** over identical world states:
- Measure **tokens/wake-up**, **LLM round-trips/wake-up**, **first-try syntax pass rate**, and **strategic quality** (SiltLang vs verbose `silt` CLI), and refine any operator that causes >5% syntax errors.

---

## 4. Wave 2C — Shared 96×40 DF/Qud Monospace Grid & Dense Telemetry Cockpit

### 4.1 Shared Rust `AsciiWorldRenderer` (`sim-core::ascii_map`)
Produces a deterministic `96×40` colored cell grid (`GET /v1/spectator/ascii-map?lens=...&actor=...&tick=...`), consumed identically by **both** the clickable Web Desk canvas/grid and `silt-tui`:

- **Organic Territory Patches:** Deterministic weighted-Voronoi assignment of each `(x, y)` cell to its nearest `Region`, with crisp single-line borders between factions (`─│┌┐└┘`) and hydrological basin shading.
- **Terrain & Condition Glyphs:**
  - `~` / `≈` aquifer/canal (color shifts cyan → ochre as water table drops)
  - `░` / `▒` / `▓` creeping alkali salt-crust proportional to regional `salinity`
  - `*` / `♣` spore blooms, `≡` pre-collapse sluice, `Ω` sunken ruin, `⌂` settlement, `▤` Archive library
  - Animated entities along actual pixel-rasterized route lines: `♦` Caravan, `⚔` Army, `✉` Courier, `☻` Refugee Wave, `⚡` Glass-Storm!
- **Lens Overlays:** `terrain`, `salinity`, `market` (price heat), `creed` (dominant POP creed), `belief` (pulsing red `Deceived`, amber `Stale`, dark `Blind` cells for selected faction!).

### 4.2 Dense Spectator Telemetry Upgrades (Web + TUI)
1. **All-Regions Bloomberg Sparkline Matrix:** Single-glance dense table (`ID | REG | POP | CREED | FD | $FD | INF | SAL | UNR | SYM | DIFF`) with inline Unicode sparklines (`▁▂▃▅▇`) over the last 30 ticks and inline red `truth→believed` deltas!
2. **Live "Who Is Thinking" Activity Stream:** `POST /v1/actor/activity` lightweight heartbeat from `agent.py` (`thinking`, `tool_call`, `sleeping`) pushed over `/v1/spectator/stream` so the Web Desk top strip shows in real time: `● Ochre League: THINKING (step 3/8 — silt x "@r[own]{id,$food}") | ○ Silt Compact: sleeping (next ~42s)`.
3. **SQLite Historical Timeline Scrubber:** `GET /v1/spectator/snapshots` + `GET /v1/spectator/world?tick=T` (loading periodic snapshots from SQLite!) paired with a timeline slider in the Web Desk to scrub back and inspect any historical famine, lie, or coup!
4. **Diplomacy & Conspiracy Matrix:** Compact live panel showing courier volume, active spy links, tariff flows, and officials currently plotting coups.

---

## 5. Wave 2 Phased Execution Plan
1. **Wave 2A:** `pops` + `economy` (Multi-Creed × Multi-Profession POPs, Refugee migration, Local Clearing Markets, Currencies/Debasement, Sovereign Debt, Autonomous Merchant Arbitrage, Official-vs-Street Price Fog) + 1,000-tick soak gate verification on `chungus2`.
2. **Wave 2B:** `SiltLang` parser/VM (`silt x`) + Royal Agenda (`ag:`) + Archive BM25 search + empirical A/B benchmark on `qwen3.8:27b-orcarouter` & `qwen4:35b-a3b-unsloth` on `chungus2`.
3. **Wave 2C:** Shared `96×40` `AsciiWorldRenderer` + Web Desk DF/Qud Monospace Grid, Bloomberg Sparkline Matrix, Live "Who Is Thinking" Ticker, and SQLite Timeline Scrubber + upgraded `silt-tui`.
