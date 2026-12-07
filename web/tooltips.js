// CK3 / Caves of Qud glossary, live causal explainer, and viewport-safe floating tooltips.

function escHtml(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function numVal(v) {
  if (v == null) return null;
  if (typeof v === "object" && "val" in v) return typeof v.val === "number" ? v.val : null;
  return typeof v === "number" ? v : null;
}

function pct(v) {
  return `${Math.round(v * 100)}%`;
}

export const GLOSSARY = {
  // === MAP GLYPHS ===
  "⌂": {
    title: "⌂ Settlement Hold",
    subtitle: "Regional Capital & Granary Complex",
    what: "Primary fortified settlement, regional granary, and governor's seat. Stores regional food, water, salvage, and spore stocks.",
    counterplay: "Double-click on the DF map to zoom into its 72×28 local district schematic; inspect Truth vs. Belief to catch skimming.",
  },
  "≡": {
    title: "≡ Pre-Collapse Sluice",
    subtitle: "Hydrological Gate Infrastructure",
    what: "Ancient canal gate regulating basin water flow and irrigation pressure. Fails when Sluice Stress exceeds this world's tolerance threshold.",
    counterplay: "Keep sluice stress low and dispatch salvage repairs before integrity falls below 0.45, or downstream crops will collapse.",
  },
  "▤": {
    title: "▤ Physical Archive",
    subtitle: "Institutional Memory & Bureaucracy",
    what: "Brick-and-wax vault holding treatises, dossiers, chronicles, and ruin fragments. Drives regional literacy and bureaucratic policy capacity.",
    counterplay: "Recopy entries before Clarity drops below 0.60 (when prose begins to blur) and guard against enemy spies running copy_archive.",
  },
  "Ω": {
    title: "Ω Pre-Collapse Ruin / Vault",
    subtitle: "Excavatable Ancient Site",
    what: "Collapsed industrial or hydraulic relic containing salvageable metal and fragments describing this world's hidden ecological laws.",
    counterplay: "Excavate fragments into Archives to discover the true alkali remedy and spore stabilizer without blind trial-and-error.",
  },
  "†": {
    title: "† Basin Shrine",
    subtitle: "Spore Clergy & Devotional Hub",
    what: "Sanctuary anchoring local devotion and Spore Clergy influence. High heresy pressure turns shrines into vectors for schism.",
    counterplay: "Balance rations and Clergy loyalty; watch for sym:whispered_creed before unrest spills into open revolt.",
  },
  "░": {
    title: "░ Light Alkali Crust",
    subtitle: "Early Soil Salinization (0.42–0.50)",
    what: "Thin white salt efflorescence appearing on irrigated silt. Signals rising soil salinity that begins nibbling at crop yields.",
    counterplay: "Run field experiments to identify this seed's true alkali remedy before salinity crosses 0.50; avoid the trap aggravant!",
  },
  "▒": {
    title: "▒ Moderate Alkali Crust",
    subtitle: "Crusting Soil Salinity (0.50–0.62)",
    what: "Thickening alkali pan choking root zones and triggering sym:soil_crust_white. Substantially depresses regional harvest ratios.",
    counterplay: "Apply the verified alkali remedy via policy or experiment and reduce over-extraction of brackish groundwater.",
  },
  "▓": {
    title: "▓ Severe Alkali Scald",
    subtitle: "Critical Salinization (> 0.62)",
    what: "Hardened salt-glass crust devastating agriculture. Regions at this threshold rapidly burn through granary days unless supplied.",
    counterplay: "Route emergency food caravans immediately while applying the verified alkali remedy to reclaim the basin.",
  },
  "~": {
    title: "~ Irrigated Water / Seep",
    subtitle: "Healthy Aquifer Surface (> 0.52)",
    what: "Active irrigation ditches and shallow aquifer seeps supporting reliable harvests and low drought risk.",
    counterplay: "Monitor water_table across Dry and Alkali Wind seasons so canals do not draw down into bitter brine.",
  },
  "≈": {
    title: "≈ Basin Canal Route",
    subtitle: "Waterborne Logistics Corridor",
    what: "Engineered canal linking adjacent regions. Fast bulk transit for caravans and couriers, but vulnerable to sluice failures and storms.",
    counterplay: "Keep upstream sluices intact and post route inspections if enemy operatives or smugglers abuse canal traffic.",
  },
  "*": {
    title: "* Amber Spore Bloom",
    subtitle: "Elevated Spore Density (> 0.45)",
    what: "Airborne fungal filaments drifting across fields. Can be stabilized into valuable spore resin — or triggered into crop-killing blight.",
    counterplay: "Discover this world's true spore_stabilizer before intervening; applying the wrong treatment triggers blight.",
  },
  "♦": {
    title: "♦ Supply Caravan",
    subtitle: "Physical Resource Convoy",
    what: "Hauls real food, water, salvage, or spores across routes. Caravan masters may under-declare cargo (EvadeTariff) when tariffs bite.",
    counterplay: "Compare cargo vs. declared_cargo; calibrate route tariffs and inspections so trade keeps flowing without inviting smuggling.",
  },
  "⚔": {
    title: "⚔ Field Army / Garrison",
    subtitle: "Military Force",
    what: "Armed host with physical strength, morale, and carried food/water supplies. Garrisons deter rebellion and raids; armies project power.",
    counterplay: "Never march an army across glass storms or arid passes without supply margins — starving hosts lose morale rapidly.",
  },
  "✉": {
    title: "✉ Courier in Flight",
    subtitle: "Physical Information Carrier",
    what: "Amber couriers carry bureaucratic reports (which governors may falsify); crimson couriers carry diplomatic letters (which spies may forge).",
    counterplay: "Inspect seal integrity (sym:seal_remelted), cross-check reports with independent audits, and watch border inspection rates.",
  },
  "✦": {
    title: "✦ Active Coup Plot",
    subtitle: "Governor Conspiracy",
    what: "The regional governor's loyalty has collapsed and ambition has crossed the coup threshold. They are actively preparing to seize power.",
    counterplay: "Audit, replace, or reinforce the garrison swiftly — beware the Tyrant's Dilemma: excessive purges raise Audit Fear elsewhere.",
  },
  "⚡": {
    title: "⚡ Glass Storm",
    subtitle: "Severe Atmospheric Hazard",
    what: "Electrostatic silica gale scouring exposed basins. Spikes route_hazard, delays couriers and caravans, and stresses crops.",
    counterplay: "Hold fragile dispatches or add escort margins until the storm front clears; anticipate delayed bureaucratic reports.",
  },
  "^": {
    title: "^ Mountain Pass / Badlands",
    subtitle: "Highland Corridor / Glass Terrain",
    what: "Rugged pass or shattered-glass terrain. Slower travel and higher ambient hazard for caravans and armies.",
    counterplay: "Use canals or roads for bulk food relief when available; passes are choke points well suited to route watch.",
  },
  "─": {
    title: "─ Basin Road",
    subtitle: "Overland Route",
    what: "Compacted silt highway connecting settlements. Reliable overland conduit for caravans, bureaucratic couriers, and field forces.",
    counterplay: "Monitor route_hazard during Alkali Wind and Glass Storms; post border inspections to catch forged dispatches.",
  },
  "?": {
    title: "? Field Operative",
    subtitle: "Auditor or Covert Spy",
    what: "Auditors verify true ground stocks and expose governor skimming; Spies watch routes, embed in courts, or copy enemy archives.",
    counterplay: "Check the Plots tab to see operative targets and active spy modes (watch_route, embed, copy_archive).",
  },
  "☻": {
    title: "☻ Refugee Wave",
    subtitle: "Displaced POP Cohort in Transit",
    what: "Physical column of starving, militant, or persecuted POPs fleeing a distressed region along basin routes toward a safer settlement.",
    counterplay: "Stabilize food prices and survival needs at the origin, or prepare granaries and creed integration at the destination.",
  },

  // === SYMPTOMS ===
  "sym:soil_crust_white": {
    title: "sym:soil_crust_white",
    subtitle: "Ecological Symptom — Rising Salinity",
    what: "Pale alkaline salt crust visible across topsoil. Indicates hidden eco.salinity has crossed the agricultural stress threshold.",
    counterplay: "Run controlled field experiments to isolate this world's alkali_remedy, then roll it out via policy.",
  },
  "sym:water_bitter": {
    title: "sym:water_bitter",
    subtitle: "Ecological Symptom — Falling Aquifer",
    what: "Wells and cisterns taste mineral-bitter as hidden eco.water_table drops low and brackish strata intrude.",
    counterplay: "Ease irrigation draw, repair upstream sluices, and ship water caravans before cisterns run dry.",
  },
  "sym:spore_amber_haze": {
    title: "sym:spore_amber_haze",
    subtitle: "Ecological Symptom — Spore Surge",
    what: "Luminous amber mist hanging over low fields, signaling high hidden eco.spore_density.",
    counterplay: "Test treatments carefully to find the spore_stabilizer; hitting the spore_blight_trigger damages crops.",
  },
  "sym:sluice_groan": {
    title: "sym:sluice_groan",
    subtitle: "Infrastructure Symptom — Sluice Overload",
    what: "Audible iron-and-stone stress groaning from the regional sluice gate as hidden eco.sluice_stress approaches failure.",
    counterplay: "Dispatch salvage maintenance immediately and relieve canal pressure before integrity collapses below 0.45.",
  },
  "sym:glass_storm": {
    title: "sym:glass_storm",
    subtitle: "Weather Symptom — Silica Gale",
    what: "Active vitrified-dust storm hammering the region. Elevates route hazards, slows couriers, and stresses harvests.",
    counterplay: "Expect stale reports and delayed logistics while active; stage emergency rations in neighboring regions.",
  },
  "sym:granary_thin": {
    title: "sym:granary_thin",
    subtitle: "Epistemic / Logistics Symptom — Thin Stores",
    what: "Field observers notice hollowed granary bins that contradict optimistic official tallies — a classic tell of skimming or famine.",
    counterplay: "Send a Direct Audit operative immediately to reconcile real stocks against the governor's official ledger.",
  },
  "sym:seal_remelted": {
    title: "sym:seal_remelted",
    subtitle: "Epistemic Symptom — Tampered Wax Seal",
    what: "Wax impressions on arriving dispatches show re-heating bubbles or mismatched signet cuts, indicating courier tampering or forgery.",
    counterplay: "Treat attached claims as suspect, increase route inspection rates, and verify via alternate channels or audits.",
  },
  "sym:whispered_creed": {
    title: "sym:whispered_creed",
    subtitle: "Political Symptom — Rising Heresy",
    what: "Heterodox litanies circulating through shrines and markets as regional heresy_pressure climbs.",
    counterplay: "Placate Spore Clergy and Peasantry estates and keep food rations steady before unrest ignites.",
  },
  "sym:banner_restless": {
    title: "sym:banner_restless",
    subtitle: "Political Symptom — Brewing Unrest",
    what: "Estates and frontier levies are openly murmuring against central rule. High risk of tax refusal, riots, or backing a coup.",
    counterplay: "Lower taxes or raise rations, inspect governor loyalty, and bolster garrison presence.",
  },

  // === DECEPTION MOTIVES ===
  "CoverEmbezzlement": {
    title: "CoverEmbezzlement",
    subtitle: "Deception Motive — Governor Skimming",
    what: "A greedy governor has siphoned real granary stocks into private hands and inflated the official report sent to the capital to hide the theft.",
    counterplay: "Dispatch an Auditor to the region. Direct Audits overwrite falsified ledger rows and expose the gap.",
  },
  "HideFailure": {
    title: "HideFailure",
    subtitle: "Deception Motive — The Tyrant's Dilemma",
    what: "Driven by high Audit Fear (often after sovereign purges), a terrified governor doctors failing food or unrest numbers to avoid execution.",
    counterplay: "Audit rather than blindly purging every official; lowering terror pressure reduces systemic reporting lies.",
  },
  "EvadeTariff": {
    title: "EvadeTariff",
    subtitle: "Deception Motive — Caravan Smuggling",
    what: "Caravan masters under-declare hauled cargo on route receipts to dodge punitive route tariffs.",
    counterplay: "Raise route inspection rates or moderate tariffs so official declarations match physical cargo.",
  },
  "ExaggerateThreat": {
    title: "ExaggerateThreat",
    subtitle: "Deception Motive — Alarmist Inflation",
    what: "Border commanders or governors overstate nearby danger or shortages to extract extra subsidies, troops, or autonomy.",
    counterplay: "Cross-check threat claims against scout sightings and independent audits before redeploying armies.",
  },
  "ConcealPlot": {
    title: "ConcealPlot",
    subtitle: "Deception Motive — Coup Masking",
    what: "A disloyal governor actively plotting a coup suppresses unrest/heresy symptoms (sym:banner_restless, sym:whispered_creed) from routine reports.",
    counterplay: "Never trust self-reported calm from low-loyalty, high-ambition governors — audit or embed eyes locally.",
  },
  "ActiveEspionage": {
    title: "ActiveEspionage",
    subtitle: "Deception Motive — Hostile Disinformation",
    what: "An enemy spy or forged courier injected fabricated figures or letters into the sovereign's epistemic ledger.",
    counterplay: "Watch for sym:seal_remelted, inspect courier provenance, and verify foreign claims before acting on them.",
  },

  // === CORE METRICS ===
  "Salinity": {
    title: "Soil Salinity (eco.salinity)",
    subtitle: "LOW <0.30 · MOD 0.30–0.44 · HIGH 0.45–0.61 · CRITICAL 0.62+",
    what: "Concentration of alkaline salts in topsoil (0.00–1.00). Hidden from sovereigns unless inferred from sym:soil_crust_white and declining crop yields.",
    counterplay: "Discover and apply this world's true alkali_remedy; avoid the alkali_aggravant trap.",
  },
  "Water Table": {
    title: "Water Table (eco.water_table)",
    subtitle: "CRITICAL ≤0.25 · LOW 0.26–0.42 · STABLE 0.43–0.62 · RICH >0.62",
    what: "Depth and recharge of the underlying basin aquifer (0.00–1.00). Low levels trigger sym:water_bitter and starve irrigation canals.",
    counterplay: "Maintain upstream sluices and moderate water draw during Dry and Alkali Wind seasons.",
  },
  "Spore Density": {
    title: "Spore Density (eco.spore_density)",
    subtitle: "Hidden Biological Variable (0.00–1.00)",
    what: "Concentration of ambient fungal spores. High density manifests as sym:spore_amber_haze — either a harvest opportunity or blight hazard.",
    counterplay: "Identify the world's spore_stabilizer through field experiments before large-scale intervention.",
  },
  "Sluice Stress": {
    title: "Sluice Stress (eco.sluice_stress)",
    subtitle: "Hidden Infrastructure Load (0.00–1.00)",
    what: "Hydraulic and sediment strain on the region's Pre-Collapse Sluice. Crossing the world's threshold accelerates integrity loss.",
    counterplay: "Watch for sym:sluice_groan and invest salvage into preventive repairs before integrity falls below 0.45.",
  },
  "Audit Fear": {
    title: "Governor Audit Fear",
    subtitle: "Character Psychology (0.00–1.00)",
    what: "How terrified a governor is of sovereign punishment. Moderate fear deters skimming; extreme fear triggers HideFailure fabrications.",
    counterplay: "Balance routine audits with measured discipline so officials report bad news honestly instead of hiding it.",
  },
  "Clarity": {
    title: "Archive Clarity",
    subtitle: "Institutional Preservation (0.00–1.00)",
    what: "Legibility of physical archive manuscripts. Below 0.60, prose deterministically degrades into [...blurred...] gaps.",
    counterplay: "Schedule periodic recopy orders for vital treatises on world physics and treaties.",
  },
  "Unrest": {
    title: "Regional Unrest",
    subtitle: "CALM <0.25 · UNEASY 0.25–0.49 · RESTLESS 0.50–0.64 · VOLATILE 0.65+ · REVOLT 0.75+",
    what: "Aggregate agitation across regional estates (0.00–1.00). Above 0.50 triggers sym:banner_restless; above 0.65 flags UNR! on the map and risks open revolt or coup backing.",
    counterplay: "Keep food_days above 18, moderate taxes, and appease the most agitated estate.",
  },
  "Heresy": {
    title: "Heresy Pressure",
    subtitle: "Doctrinal Drift (0.00–1.00)",
    what: "Spread of heterodox basin creeds. High heresy triggers sym:whispered_creed and erodes Spore Clergy loyalty.",
    counterplay: "Address famine and shrine decay early before schism amplifies regional unrest.",
  },
  "Belief Diff": {
    title: "Truth vs. Belief Diff",
    subtitle: "Epistemic Discrepancy Engine",
    what: "Compares omniscient Ground Truth against one sovereign's EpistemicLedger: Deceived (deliberate lie), Stale (old courier), or Blind (unobserved).",
    counterplay: "Select a faction lens to see exactly where its ruler is acting on stale or falsified information.",
  },
  "Food Days": {
    title: "Granary Food Days",
    subtitle: "CRITICAL <10d · SCARCE 10–17d · TIGHT 18–34d · OK 35d+",
    what: "Estimated days of rations left in regional granaries at current consumption. Below 18d triggers scarcity alerts; below 10d risks famine, refugee flight, and revolt.",
    counterplay: "Dispatch food caravans, subsidize local food markets, or boost harvests by applying the true alkali remedy.",
  },
  "Loyalty": {
    title: "Loyalty",
    subtitle: "Fealty & Coup Resistance (0.00–1.00)",
    what: "Allegiance of a governor or estate to the reigning sovereign. Low loyalty combined with high ambition drives coup plots (✦).",
    counterplay: "Watch low-loyalty governors closely; avoid stacking punitive taxes with low rations.",
  },
  "Greed": {
    title: "Governor Greed",
    subtitle: "Embezzlement Propensity (0.00–1.00)",
    what: "Tendency of a governor to skim food or wealth and falsify official stock reports (CoverEmbezzlement).",
    counterplay: "Audit high-greed governors periodically or rotate them out of rich granary hubs.",
  },
  "Ambition": {
    title: "Governor Ambition",
    subtitle: "Power-Seeking Drive (0.00–1.00)",
    what: "Appetite for independent rule. High ambition accelerates coup plotting when loyalty erodes.",
    counterplay: "Keep ambitious governors loyal, watched, or out of strategic military hubs.",
  },

  // === WAVE 2A: POPs, MARKETS, MONETARY POLICY & REFUGEES ===
  "pops": {
    title: "POP Cohorts (Multi-Creed × Profession)",
    subtitle: "Living Regional Population Strata",
    what: "Physical population cohorts grouped by Profession (farmers, water-keepers, salvagers, scribes, soldiers, clergy) and Creed. They produce goods, buy from local markets, pay taxes, and radicalize if survival needs go unmet.",
    counterplay: "Watch survival need satisfaction and militancy; subsidize staples or route food caravans before cohorts strike or flee as refugees.",
  },
  "refugees": {
    title: "☻ Physical Refugee Waves",
    subtitle: "Forced Migration & Creed Mixing",
    what: "When survival collapses or unrest spikes, portions of a cohort abandon their settlement and walk physically across routes to calmer, cheaper neighbors — draining origin labor and introducing new creeds at the destination.",
    counterplay: "Relieve famine and price spikes early; receiving regions gain labor but may face rising minority_share and creed tension.",
  },
  "market_price": {
    title: "Local Street Market Price ($)",
    subtitle: "Clearing Supply-and-Demand Price",
    what: "Real street price for Food, Water, Salvage, and Spores clearing at a settlement's market. Scarcity, broken trade routes, or currency debasement drive street prices sharply above the $1.00 baseline.",
    counterplay: "Ship surplus caravans, subsidize distressed markets (`subsidize(region, food, amt)`), or defend currency FX.",
  },
  "inflation": {
    title: "Price Inflation",
    subtitle: "Trailing Seasonal Price Drift",
    what: "Rate at which local street prices and faction-wide coin prices are rising. Driven by chronic resource shortages and excessive money_supply expansion from coin debasement.",
    counterplay: "Avoid repeated debasement, restore physical supply chains, and keep salvage reserves backing your mint.",
  },
  "debasement": {
    title: "Currency Debasement (Purity)",
    subtitle: "Emergency Minting Trade-off",
    what: "Minting diluted coin (`! debase(rate)`) injects immediate treasury coin at the cost of lowering coin purity, expanding money supply, eroding FX vs salvage, and stoking street inflation.",
    counterplay: "Use debasement only as a last resort; restore salvage reserves or borrow responsibly from Merchant Houses instead.",
  },
  "fx_rate": {
    title: "FX Rate vs Salvage",
    subtitle: "Sovereign Currency Credibility",
    what: "Exchange strength of a faction's coin against hard Pre-Collapse Salvage (1.00 = parity). Drops when coin purity falls, inflation spikes, or the crown defaults on sovereign debt.",
    counterplay: "Defend FX above 0.65 by keeping purity high, servicing debts, and avoiding reckless debasement.",
  },
  "sovereign_debt": {
    title: "Sovereign Debt & Default",
    subtitle: "Merchant House / Water-Guild Credit",
    what: "Loans borrowed from regional creditors (`! borrow(amt)`) accrue seasonal interest. Repay with `! repay(amt)` — or declare `! default` to wipe principal at the cost of a severe FX crash and a multi-season credit freeze.",
    counterplay: "Borrow to bridge acute famine or war shocks, then repay before interest compounds into a solvency trap.",
  },
  "creed_schism": {
    title: "Creed Composition & Schism",
    subtitle: "Dominant Creed & Minority Share",
    what: "Regions host mixed Cistern Orthodox (C), Spore Mystic (S), and Salt Ascetic (A) cohorts. When minority_share exceeds 20% (*) alongside low survival or high heresy, doctrinal friction amplifies unrest and militancy.",
    counterplay: "Keep rations and survival high in multi-creed hubs, and track incoming refugee waves that shift local creed balance.",
  },
  "price_fog": {
    title: "Official vs. Street Price Fog",
    subtitle: "SYNCED ≤$0.35 gap · GOVERNOR LYING >$0.35 gap",
    what: "Governors report stale or artificially smoothed official market prices while actual street prices surge on black markets. Sovereign ledgers only see the true street gap after a Direct Audit or fresh courier.",
    counterplay: "Dispatch an Auditor whenever granaries thin or unrest climbs despite calm official `$food` reports.",
  },

  // === COMMAND DESK: CHRONICLER, REALM STATUS, EXILE, MUTINY, ABDICATION & AGENTS ===
  "chronicler": {
    title: "Chronicler Dispatch",
    subtitle: "LLM Basin Wire Synthesis",
    what: "Periodic plain-English narrative dispatches summarizing turning points, coups, famines, monetary crises, and diplomatic intrigue across a span of ticks.",
    counterplay: "Click [JUMP → Region] on a dispatch to jump straight to its spotlight region and inspect the underlying telemetry.",
  },
  "exile": {
    title: "Ruler Exiled (actor_exiled)",
    subtitle: "Ousted Sovereign in Diaspora",
    what: "A ruler has lost their last regional hold or been deposed by a palace coup. Exiled actors remain on the board with a dimmed dashed card and may still scheme or correspond from abroad.",
    counterplay: "Inspect the newly seized regions for coup governors, unstable garrisons, and refugee waves.",
  },
  "mutiny": {
    title: "Army Mutiny (army_mutiny)",
    subtitle: "Military Breakdown & Desertion",
    what: "A field army or regional garrison whose pay, rations, or morale collapsed has refused orders, fractured, or turned against its sovereign.",
    counterplay: "Keep military supply stocks funded, avoid defaulting while armies are mobilized, and reinforce loyal garrisons.",
  },
  "abdicate": {
    title: "Abdication / Retirement (actor_retired)",
    subtitle: "Sovereign Yielded the Seal",
    what: "An autonomous ruler voluntarily abdicated or was retired from active rule, handing off or vacating their realm's institutions.",
    counterplay: "Watch successor factions and neighboring rivals moving to absorb unclaimed or weakly held border regions.",
  },
  "agent_offline": {
    title: "Autonomous Mind Offline / Error",
    subtitle: "Agent Heartbeat Stale or Failing",
    what: "This faction's LLM agent harness has stopped sending heartbeats (`offline`), hit repeated inference/tool failures (`error`), or entered retry cooldown (`backoff`). The realm runs on standing policies until the mind returns.",
    counterplay: "Check the agent worker process or LLM backend; standing policies will continue executing deterministic orders while offline.",
  },
  "realm_status": {
    title: "Realm Status Classification",
    subtitle: "SOVEREIGN · DISTRESSED · BANKRUPT · EXILED · FALLEN",
    what: "Roll-up political and fiscal standing of a faction: SOVEREIGN (stable holds & credit), DISTRESSED (famine, high unrest, or acute fiscal strain), BANKRUPT (credit frozen / sovereign default), EXILED (no holds, active in diaspora), or FALLEN (inactive / extinct).",
    counterplay: "Click any faction card in the left rail to highlight its holdings on the map, or switch the top Lens dropdown to inspect its ruler's beliefs.",
  },

  // === SLICE 1: CLOSED CONSERVATION TELEMETRY & SC2K UNDERGROUND CUTAWAY ===
  "secret_stash": {
    title: "Secret Skimming Vault (HOARD)",
    subtitle: "God-Eye Conservation Telemetry · Hidden Embezzled Food",
    what: "Skimmed granary food never vanishes into thin air — corrupt officials divert physical rations into hidden subterranean vaults (secret_food_stash) while falsifying official reports. Totals of 30f+ trigger a God-Eye hidden_hoard crisis alert.",
    counterplay: "Toggle [U] Underground Cutaway to locate pulsing crimson hoard vaults beneath provinces, then dispatch an Auditor to raid the stash and return every seized ration back to the regional granary.",
  },
  "contagion": {
    title: "☣ Spore-Cough Contagion",
    subtitle: "Refugee-Borne Outbreak (contagion_ticks)",
    what: "Refugee columns fleeing spore-choked basins can carry airborne spore-cough (carries_spore_cough) across overland routes into healthy settlements, igniting a multi-tick regional outbreak that depresses POP survival and harvests.",
    counterplay: "Stabilize spore blooms at the origin before migration begins, track ☣-marked refugee waves in transit, and stage food/water relief in receiving hubs until contagion_ticks subside.",
  },
  "granary_looted": {
    title: "Granary Looted (Mutiny Plunder)",
    subtitle: "Closed Conservation · Military Breakdown",
    what: "When unpaid or starving armies mutiny, soldiers physically break into local regional granaries and carry off stored food rather than vanishing cleanly — leaving flickering amber/crimson loot embers across the province.",
    counterplay: "Keep field armies provisioned and avoid sovereign credit freezes while hosts are mobilized; after a mutiny, audit physical granary levels immediately and ship relief caravans.",
  },
  "underground_cutaway": {
    title: "◈ SC2K [U] Underground Cutaway",
    subtitle: "Subterranean X-Ray Layer · Basin Atlas & 16×16 District",
    what: "Peels back the dying-earth crust in both Basin World Atlas and 16×16 Local District modes to expose glowing verdigris aquifer depth (water_table), creeping crystalline white alkali veins (salinity), pre-collapse stone conduits linking Sluices to Granaries, and pulsing crimson Secret Skimming Vaults.",
    counterplay: "Press [U] or click [U: UNDERGROUND] at any zoom level to inspect subterranean hydrology and hidden embezzlement hoards directly; press [U] again to return to the surface.",
  },

  // === SLICE 2: EPISODIC MEMORY, VENDETTAS, KIN BONDS & INTEL LEAKS ===
  "blood_vendetta": {
    title: "⚔ Blood Vendetta (VendettaFormed)",
    subtitle: "Dynastic Feud · High-Risk Treason & Coup Driver",
    what: "When a sovereign purges an official, surviving kin and protégés remember the execution (LostKin) and swear an enduring Blood Vendetta against the crown. Vengeful officials bleed loyalty, leak ground-truth intelligence to rival courts, and accelerate coup plots.",
    counterplay: "Check an official's Kin & Protégé ties on the [PLOTS] Conspiracy Corkboard before purging them; prefer audits, transfers, or measured clemency over indiscriminate purges.",
  },
  "intel_leak": {
    title: "◈ Treasonous Intel Leak (IntelLeaked)",
    subtitle: "Espionage Fog Breach · Disgruntled Insider",
    what: "An official harboring a Blood Vendetta or collapsed loyalty has secretly passed ground-truth regional telemetry (real granary stocks, unrest, or ecology) straight into a rival sovereign's EpistemicLedger.",
    counterplay: "Identify officials with crimson eye-glints or Vendetta links in the [PLOTS] Conspiracy Corkboard, audit the compromised province, and anticipate rival military or diplomatic pressure.",
  },
  "kin_bond": {
    title: "◈ Kin & Protégé Web (RelationshipEdge)",
    subtitle: "House Patronage · Dynastic Dominoes",
    what: "Named governors and generals are woven into living patronage and kinship webs (Kin, Protege, BribedBy, Rival). Purging one house member ripples across every linked relative and protégé across the basin.",
    counterplay: "Inspect officials' relationship tags in [INSPECT] and trace cyan dotted threads on the [PLOTS] Corkboard to foresee who will retaliate if you strike a house.",
  },
  "character_memory": {
    title: "◈ Episodic Character Memory",
    subtitle: "Persistent Personal History (LostKin · WasAudited · WitnessedPurge)",
    what: "Every named official carries a rolling chronicle of lived shocks — surviving famines, enduring sovereign audits, receiving estate patronage, witnessing purges, or losing kin — that continuously shapes their loyalty, fear, and treason risk.",
    counterplay: "Read each official's Memory Timeline in [INSPECT] to understand *why* their loyalty or audit fear shifted before issuing appointments or purges.",
  },

  // === SLICE 3: PERMANENT WORLD SCARS & OBJECT/SITE PROVENANCE ===
  "world_scar": {
    title: "☈ Permanent World Scar",
    subtitle: "Irreversible Basin Catastrophe",
    what: "A lasting physical wound carved into a province by ecological collapse, glass storms, or burning vaults. Unlike transient symptoms, World Scars never fade and permanently alter hydrology, salinity, route hazards, or archive capacity.",
    counterplay: "Inspect scarred provinces in [INSPECT] or hover scar tiles on the Basin Atlas and 16×16 District Diorama to measure their permanent drag and adapt routes, sluices, and archives around them.",
  },
  "collapsed_aquifer": {
    title: "☈ Collapsed Aquifer (World Scar)",
    subtitle: "Permanent Hydrological Chasm · −Aquifer Ceiling",
    what: "Over-extraction or catastrophic sluice collapse caved in subsurface limestone strata, opening a cracked dry masonry chasm. Permanently lowers the province's maximum water_table recharge and irrigation ceiling.",
    counterplay: "Ease heavy irrigation draw, maintain remaining sluices above 0.55 integrity, and route supplemental water caravans during Dry and Alkali Wind seasons.",
  },
  "salt_sinkhole": {
    title: "☈ Salt Sinkhole (World Scar)",
    subtitle: "Permanent Alkali Subsidence Crater · +Baseline Salinity",
    what: "Subterranean brine dissolution beneath crusted fields opened a jagged white crystalline sinkhole. Permanently elevates baseline eco.salinity and imposes lasting drag on regional crop yields.",
    counterplay: "Apply this world's true alkali_remedy consistently and buffer granaries via external grain convoys before harvests falter.",
  },
  "vitrified_pass": {
    title: "☈ Vitrified Pass (World Scar)",
    subtitle: "Permanent Fused-Glass Hazard · +Route Danger",
    what: "An extreme silica gale fused ridge sand into razor-sharp black-violet obsidian glass spires. Permanently elevates route_hazard for caravans, couriers, and field armies traversing adjacent corridors.",
    counterplay: "Reroute high-value grain convoys along canals or safer roads when available, and pad supply margins for armies crossing vitrified passes.",
  },
  "scorched_scriptorium": {
    title: "☈ Scorched Scriptorium (World Scar)",
    subtitle: "Permanent Burned Vault Foundation · Reduced Slots",
    what: "Arson, siege fire, or ideological purge reduced archive wings to blackened smoking rubble. Permanently scars the regional Scriptorium bookshelf, cutting usable slot capacity and endangering institutional memory.",
    counterplay: "Mirror critical physics treatises into secondary regional archives and recopy surviving scrolls before clarity degrades below 0.60.",
  },
  "provenance": {
    title: "◈ Object & Site Provenance Biography",
    subtitle: "Dwarf Fortress-Style Persistent Lineage",
    what: "Every physical archive scroll, regional site, and field army accumulates a permanent chronological biography recording who authored, excavated, recopied, stole, repaired, or captured it across ticks.",
    counterplay: "Trace provenance timelines in the [ARCHIVES] Parchment Reader and [INSPECT] Site Biography to uncover stolen state secrets, historic sieges, and long-term infrastructure decay.",
  },

  // === SLICE 4: FREE POWERS, CUSTOMS SEIZURES, MINT & ERA TIMELINE ===
  "syndicate": {
    title: "⚖ Merchant Syndicate (Free Power)",
    subtitle: "Autonomous Non-State Trade & Credit Consortium",
    what: "Stateless caravan cartels and banking houses that span sovereign borders. Syndicates dispatch golden arbitrage convoys between price-gapped bazaars, underwrite sovereign credit, and seize port customs whenever a crown defaults.",
    counterplay: "Track syndicate treasuries and customs seizures in the [MINT] tab; keep sovereign debt serviced and coin purity above 0.85 so your ports are not foreclosed.",
  },
  "customs_seized": {
    title: "⚖ Port Customs Seized (CustomsSeized)",
    subtitle: "Creditor Foreclosure · Tariff Revenue Diverted",
    what: "When a sovereign defaults on Merchant House debt, a Syndicate seizes direct control of regional port tariffs — hanging golden balance-scale banners over the Hold and syphoning customs coin straight into its own vault.",
    counterplay: "Inspect active foreclosures in [MINT], stabilize currency FX and salvage reserves, and restore creditworthiness to reclaim port tariffs.",
  },
  "mercenary": {
    title: "⚔ Mercenary Company (Free Power)",
    subtitle: "Autonomous Sellsword Host · Seasonal Coin Contracts",
    what: "Independent field regiments that hire themselves out to sovereigns for a seasonal coin retainer (`coin_per_season` until `until_tick`). If wages lapse or their employer goes bankrupt, mercenaries defect, turn rogue, or sell their spears to a rival court.",
    counterplay: "Monitor active retainers and expiry ticks in [MINT] and the Free Powers rail; never hire sellswords you cannot pay through the next dry season.",
  },
  "wandering_cult": {
    title: "☽ Wandering Cult (Free Power)",
    subtitle: "Autonomous Heterodox Missionaries · Creed Drift",
    what: "Nomadic mystic orders drifting across stressed provinces, preaching in shrines and bazaars to convert distressed POP cohorts (`CultProselytized`), raise heresy pressure, and spark creed schisms.",
    counterplay: "Keep regional POP survival high and Spore Clergy loyal; watch minority_share spikes on the [Creed] map overlay when a cult enters your basin.",
  },
  "era_timeline": {
    title: "✦ Illustrated Era Timeline",
    subtitle: "Historic Turning Points · Instant Replay Scrub",
    what: "Plots up to 40 defining turning points across the basin's history directly over the timeline bar — Coups (✦), Exiles/Falls (☠), World Scars (☈), Defaults & Customs Seizures ($), Mutinies & Defections (⚔), and Creed Schisms (☽).",
    counterplay: "Hover any icon notch to read its narrated turning point, or click it to scrub the map straight back to that historic tick (or nearest snapshot).",
  },

  // === SLICE 5: LIVING CITIES, MUTATING SECTS, FSM AUTOMATONS & CODEX-CHIPS ===
  "codex_chip": {
    title: "⚡ Physical Codex-Chip Cartridge",
    subtitle: "Etched SiltLang Logic · Brass-and-Cyan Data Artifact",
    what: "A durable physical silicon-clay cartridge stored inside a regional Scriptorium containing executable SiltLang policy or FSM code. Unlike fragile parchment, Codex-Chips can be copied, captured, stolen, and directly adopted into active governance by any sovereign who holds the vault.",
    counterplay: "Guard Scriptorium vaults holding prized Codex-Chips against enemy spy raids; click any glowing brass-and-cyan chip on the [ARCHIVES] shelf to read its SiltLang logic and provenance lineage.",
  },
  "fsm_automaton": {
    title: "⚙ SiltLang FSM Automaton (Mini-AI)",
    subtitle: "Stateful Deterministic Governance Machine",
    what: "A multi-state finite state machine installed by a sovereign to automate provincial reactions (e.g. CALM → ALERT → LOCKDOWN) across every scoped region. Strictly evaluates against the ruler's EpistemicLedger — never ground truth.",
    counterplay: "Inspect live per-region state badges in [PLOTS] and [INSPECT]; remember that falsified governor reports or forged couriers can freeze an automaton in the wrong state.",
  },
  "blinded_by_lie": {
    title: "⚠ Rule Blinded by Lie (rule_blinded)",
    subtitle: "Epistemic Sabotage · Automaton / Policy Misfire",
    what: "God-Eye telemetry proves ground truth crossed the threshold for a sovereign's standing Policy or FSM Automaton, yet the rule FAILED to fire because falsified governor reports or forged dispatches masked the crisis inside the ruler's EpistemicLedger.",
    counterplay: "Watch for flashing crimson BLINDED BY LIE traces in [PLOTS] and [INSPECT]; only a Direct Audit or fresh verified intelligence can clear the lie and wake the blinded automaton.",
  },
  "urban_charter": {
    title: "⌂ Living City Urban Charter",
    subtitle: "ORGANIC SPRAWL vs. PLANNED GRID · 16×16 District",
    what: "Determines how a settlement's physical 16×16 isometric district grows. Under ORGANIC SPRAWL, wealthy POPs self-build tenements, workshops, quarries, and bazaars along roads; under PLANNED GRID, growth follows rigid orthogonal avenues and sovereign decrees.",
    counterplay: "Double-click any region to inspect its real 16×16 living layout, active scaffolding, and road network; compare civilian enterprise against sovereign decree projects.",
  },
  "civilian_sprawl": {
    title: "⚒ Civilian Enterprise Construction",
    subtitle: "Bottom-Up POP Self-Building · Animated Scaffolding",
    what: "Prosperous local cohorts (Salvagers, Farmers, Water-Keepers, Scribes) invest accumulated wealth to lay roads, tenements, workshops, quarries, and shrines organically without waiting for royal decrees. Scaffolding ticks up each turn until completion.",
    counterplay: "Hover any scaffolded tile in the 16×16 District Diorama to see completion percentage and whether Civilian Enterprise or Sovereign Decree initiated the build.",
  },
  "mutating_sect": {
    title: "☽ Mutating Local Sect (SectDefinition)",
    subtitle: "Procedural Institution · Mechanical Doctrinal Tenets",
    what: "Born from severe regional creed schisms and unmet survival needs, mutating sects forge procedural identities and enforce real mechanical tenets — such as Refuses Canal Tax, Hoards Spores, Protects Archives, Pacifist Levy, Zealous Militia, or Black Market Guild.",
    counterplay: "Check [INSPECT] for local sects and their active tenet pills; accommodate their doctrinal incentives or stabilize survival needs before sectarian tenets spread to neighboring hubs.",
  },

  // === WAVE A4: LIVING TOWN MICROSCOPE, CELLULAR BIOSPHERE, PATHOGENS & OBSERVATORY ===
  "biosphere_ca": {
    title: "🌿 32×32 Cellular Biosphere",
    subtitle: "Micro-Grid Ecological Automata · Press [B]",
    what: "Every settlement sits atop a live 32×32 cellular biosphere simulating water seepage, alkali salt creep, organic compost, and five competing organisms — GrainCrop (emerald), SaltReed (verdigris), AlkaliLichen (chalk), AmberMycelia (amber), and SporeCap (magenta) — alongside drifting waterborne Pathogen plumes.",
    counterplay: "Double-click any province to zoom in, then press [B] or click [B: BIO CELLS] to watch crops, salt reeds, fungi, and pathogen plumes spread across real street tiles.",
  },
  "pathogen_strain": {
    title: "☣ Mutating Pathogen Strain",
    subtitle: "Waterborne / Airborne Outbreak · Immunity & Severity",
    what: "Living illnesses that emerge in stressed or spore-choked micro-cells and spread from tile to citizen (waterborne via canals/wells, airborne in crowds, or salt-hardy on crusted flats). Infected citizens fall ill, stay home, or are tended by local Healers, gaining lasting strain immunity upon recovery.",
    counterplay: "Zoom into an afflicted town and toggle [B] Bio Cells to spot crimson pathogen plumes; click a sick citizen or Healer to inspect their strain, recovery, and immunity record.",
  },
  "human_fsm": {
    title: "👤 Living Citizen (Human FSM)",
    subtitle: "Individual Simulated Resident · Needs, Ties & Diary",
    what: "Every province is populated by individual walking humans with unique names, ages, roles (Farmer, WaterBearer, Builder, Baker, Healer, Scribe, Guard, Elder), households, needs (health, energy, hunger, thirst, mood), friendships, grudges, and a personal life journal.",
    counterplay: "Click any walking pixel figure on the zoomed 16×16 town map — or click [👤 Meet a Citizen] in [INSPECT] — to open their Life Card and follow their friends around town.",
  },
  "town_festival": {
    title: "🎉 Town Festival Held",
    subtitle: "Civic Relief · Mood Surge & Unrest Drop",
    what: "When a town celebrates a strong harvest, completed construction, or civic patronage, residents gather for a festival — lifting individual citizen mood, easing regional unrest, and strengthening neighborly ties.",
    counterplay: "Watch for golden floating FESTIVAL callouts over the Basin Atlas and read resident diary entries in the zoomed town to see who celebrated.",
  },
  "observatory_mode": {
    title: "👁 Public Read-Only Observatory",
    subtitle: "Zero-Token Live Spectator View",
    what: "Anyone with the link can freely pan the living basin, zoom into 16×16 towns, toggle [B] Cellular Biosphere and [U] Underground X-Ray, read citizen life diaries, and scrub history — without altering simulation state.",
    counterplay: "Click [🔑 GM] in the top-right bar and enter a GM Bearer Token at any time to unlock clock controls, the Click-on-Map GM Toolbelt, and crisis injectors.",
  },
  "valley_tale": {
    title: "📖 Valley Chronicle Storybook",
    subtitle: "Living History, Biographies, Pathogen Tree & Standalone HTML Export",
    what: "Opens the illustrated Valley Chronicle Storybook gathering Chronicler prose dispatches, notable living citizens (with 1-click town visits), the mutating Pathogen & Cellular Ecology lineage tree, permanent World Scars, Mutating Sects, and wax-sealed diplomatic letters.",
    counterplay: "Click [⬇ EXPORT STANDALONE HTML] inside the Storybook to download a 100% self-contained, offline-readable HTML chronicle of the valley at this exact tick.",
  },
};

const ALIASES = {
  // Symptoms without sym: prefix
  soil_crust_white: "sym:soil_crust_white",
  water_bitter: "sym:water_bitter",
  spore_amber_haze: "sym:spore_amber_haze",
  sluice_groan: "sym:sluice_groan",
  glass_storm: "sym:glass_storm",
  granary_thin: "sym:granary_thin",
  seal_remelted: "sym:seal_remelted",
  whispered_creed: "sym:whispered_creed",
  banner_restless: "sym:banner_restless",
  // Deception motives in snake_case (serde JSON format)
  cover_embezzlement: "CoverEmbezzlement",
  hide_failure: "HideFailure",
  evade_tariff: "EvadeTariff",
  exaggerate_threat: "ExaggerateThreat",
  conceal_plot: "ConcealPlot",
  active_espionage: "ActiveEspionage",
  // Metric keys
  "eco.salinity": "Salinity",
  salinity: "Salinity",
  "eco.water_table": "Water Table",
  water_table: "Water Table",
  h2o: "Water Table",
  "eco.spore_density": "Spore Density",
  spore_density: "Spore Density",
  "eco.sluice_stress": "Sluice Stress",
  sluice_stress: "Sluice Stress",
  audit_fear: "Audit Fear",
  clarity: "Clarity",
  unrest: "Unrest",
  heresy: "Heresy",
  heresy_pressure: "Heresy",
  belief_diff: "Belief Diff",
  reported_food_days: "Food Days",
  food_days: "Food Days",
  "stocks.food": "Food Days",
  loyalty: "Loyalty",
  greed: "Greed",
  ambition: "Ambition",
  // Wave 2A aliases
  pop: "pops",
  pop_total: "pops",
  cohorts: "pops",
  refugee: "refugees",
  refugee_wave: "refugees",
  refugee_flight: "refugees",
  "$fd": "market_price",
  "$food": "market_price",
  food_price: "market_price",
  "market.food_price": "market_price",
  price_spike: "market_price",
  inflation_ema: "inflation",
  inflation_rate: "inflation",
  "market.inflation": "inflation",
  purity: "debasement",
  debase: "debasement",
  fx: "fx_rate",
  fx_vs_salvage: "fx_rate",
  currency: "fx_rate",
  debt: "sovereign_debt",
  debt_total: "sovereign_debt",
  sovereign_default: "sovereign_debt",
  default: "sovereign_debt",
  creed: "creed_schism",
  dominant_creed: "creed_schism",
  minority_share: "creed_schism",
  official_price: "price_fog",
  street_price: "price_fog",
  // Command Desk aliases
  chronicler_dispatch: "chronicler",
  dispatch: "chronicler",
  actor_exiled: "exile",
  exiled: "exile",
  army_mutiny: "mutiny",
  actor_retired: "abdicate",
  retired: "abdicate",
  offline: "agent_offline",
  backoff: "agent_offline",
  error: "agent_offline",
  thinking: "agent_offline",
  tool: "agent_offline",
  stable: "realm_status",
  sovereign: "realm_status",
  distressed: "realm_status",
  bankrupt: "realm_status",
  fallen: "realm_status",
  // Slice 1: Closed Conservation & Underground Cutaway aliases
  hidden_hoard: "secret_stash",
  secret_food_stash: "secret_stash",
  secret_stash_food: "secret_stash",
  stash_seized: "secret_stash",
  hoard: "secret_stash",
  contagion_outbreak: "contagion",
  contagion_spread: "contagion",
  contagion_ticks: "contagion",
  "sym:spore_cough": "contagion",
  spore_cough: "contagion",
  carries_spore_cough: "contagion",
  "☣": "contagion",
  looting: "granary_looted",
  looted: "granary_looted",
  strata: "underground_cutaway",
  underground: "underground_cutaway",
  // Slice 2: Episodic Memory, Vendettas, Kin Webs & Intel Leaks
  vendetta: "blood_vendetta",
  vendetta_formed: "blood_vendetta",
  has_vendetta: "blood_vendetta",
  intel_leaked: "intel_leak",
  treason: "intel_leak",
  leak: "intel_leak",
  kin: "kin_bond",
  protege: "kin_bond",
  relationship: "kin_bond",
  dynasty: "kin_bond",
  bribed_by: "kin_bond",
  rival: "kin_bond",
  memories: "character_memory",
  memory: "character_memory",
  episodic_memory: "character_memory",
  lost_kin: "character_memory",
  witnessed_purge: "character_memory",
  was_audited: "character_memory",
  survived_famine: "character_memory",
  betrayed_by: "character_memory",
  received_patronage: "character_memory",
  led_coup: "character_memory",
  // Slice 3: World Scars & Object/Site Provenance
  world_scar_formed: "world_scar",
  scar: "world_scar",
  scars: "world_scar",
  "☈": "world_scar",
  biography: "provenance",
  site_biography: "provenance",
  object_provenance: "provenance",
  scroll: "provenance",
  // Slice 4: Free Powers, Customs Seizures, Mint & Era Timeline
  "⚖": "syndicate",
  merchant_syndicate: "syndicate",
  seized_customs: "customs_seized",
  customs_banner: "customs_seized",
  merc: "mercenary",
  merc_contract: "mercenary",
  merc_contracts: "mercenary",
  mercenary_contracted: "mercenary",
  mercenary_defected: "mercenary",
  cult: "wandering_cult",
  cult_proselytized: "wandering_cult",
  "☽": "wandering_cult",
  timeline_milestones: "era_timeline",
  milestones: "era_timeline",
  // Slice 5: Codex-Chips, FSM Automatons, Blinded by Lie, Urban Charter & Mutating Sects
  codex: "codex_chip",
  codex_inscribed: "codex_chip",
  codex_adopted: "codex_chip",
  chip: "codex_chip",
  fsm: "fsm_automaton",
  automaton: "fsm_automaton",
  fsm_transitioned: "fsm_automaton",
  rule_blinded: "blinded_by_lie",
  blinded: "blinded_by_lie",
  policy_trace: "blinded_by_lie",
  charter: "urban_charter",
  organic_sprawl: "urban_charter",
  planned_grid: "urban_charter",
  district: "urban_charter",
  scaffolding: "civilian_sprawl",
  civilian_enterprise: "civilian_sprawl",
  sovereign_decree: "urban_charter",
  building_started: "civilian_sprawl",
  building_completed: "civilian_sprawl",
  sect: "mutating_sect",
  sects: "mutating_sect",
  sect_founded: "mutating_sect",
  tenet: "mutating_sect",
  // Wave A4: Living Town Microscope, Biosphere, Pathogens & Observatory
  bio: "biosphere_ca",
  biosphere: "biosphere_ca",
  bio_cells: "biosphere_ca",
  grain_crop: "biosphere_ca",
  salt_reed: "biosphere_ca",
  alkali_lichen: "biosphere_ca",
  amber_mycelia: "biosphere_ca",
  spore_cap: "biosphere_ca",
  pathogen: "pathogen_strain",
  pathogen_emerged: "pathogen_strain",
  outbreak: "pathogen_strain",
  outbreak_declared: "pathogen_strain",
  citizen: "human_fsm",
  person: "human_fsm",
  living_person: "human_fsm",
  living_summary: "human_fsm",
  festival: "town_festival",
  town_festival_held: "town_festival",
  observatory: "observatory_mode",
  spectator: "observatory_mode",
  spectator_mode: "observatory_mode",
  tale: "valley_tale",
  storybook: "valley_tale",
  chronicle_export: "valley_tale",
  chronicle_storybook: "valley_tale",
  pathogen_lineage: "valley_tale",
};

function resolveKey(rawKey) {
  if (!rawKey) return null;
  const k = String(rawKey).trim();
  if (GLOSSARY[k]) return k;
  const lower = k.toLowerCase();
  if (ALIASES[lower]) return ALIASES[lower];
  if (ALIASES[k]) return ALIASES[k];
  return null;
}

function unwrapContext(regionOrWorld) {
  if (!regionOrWorld) return { region: null, world: null, diff: null, entityId: null, actorId: null };
  // Detect if passed a context envelope { region, world, diff, entityId, actorId }
  if (
    "region" in regionOrWorld ||
    "world" in regionOrWorld ||
    "entityId" in regionOrWorld ||
    "actorId" in regionOrWorld
  ) {
    return {
      region: regionOrWorld.region || null,
      world: regionOrWorld.world || null,
      diff: regionOrWorld.diff || null,
      entityId: regionOrWorld.entityId ?? null,
      actorId: regionOrWorld.actorId ?? null,
    };
  }
  // Detect if passed a world object directly
  if (Array.isArray(regionOrWorld.regions) && Array.isArray(regionOrWorld.actors)) {
    return { region: null, world: regionOrWorld, diff: null, entityId: null, actorId: null };
  }
  // Otherwise treat as a Region object
  return { region: regionOrWorld, world: null, diff: null, entityId: null, actorId: null };
}

/**
 * Returns a CK3/Qud explanation card:
 *   { title, subtitle, what, whyHere, counterplay }
 * dynamically enriched with live causal math when a region/world context is provided.
 */
export function explainContext(key, regionOrWorld) {
  const canonical = resolveKey(key);
  const base = canonical ? GLOSSARY[canonical] : null;
  const { region, world, diff, entityId, actorId } = unwrapContext(regionOrWorld);

  if (!base) {
    return {
      title: String(key || "Unknown"),
      subtitle: "World Element",
      what: "Click or inspect this element in the right-hand panel for full simulation telemetry.",
      whyHere: region ? `Located in ${region.name} (e${region.id}).` : "",
      counterplay: "",
    };
  }

  let whyHere = "";

  // Live causal breakdowns
  if (region) {
    const sal = numVal(region.hidden?.["eco.salinity"]);
    const wt = numVal(region.hidden?.["eco.water_table"]);
    const sp = numVal(region.hidden?.["eco.spore_density"]);
    const stress = numVal(region.hidden?.["eco.sluice_stress"]);
    const yld = numVal(region.measured?.["eco.yield_ratio"]);
    const unr = numVal(region.measured?.["unrest"]);
    const her = numVal(region.measured?.["heresy_pressure"]);
    const fd = numVal(region.measured?.["reported_food_days"]);
    const food = numVal(region.measured?.["stocks.food"]);
    const water = numVal(region.measured?.["stocks.water"]);
    const regDiffs = diff
      ? (diff.discrepancies || []).filter((d) => d.entity_id === region.id && d.category !== "blind")
      : [];
    const deceivedDiffs = regDiffs.filter((d) => d.category === "deceived");

    if (canonical === "Salinity" || canonical === "░" || canonical === "▒" || canonical === "▓" || canonical === "sym:soil_crust_white") {
      if (sal != null) {
        const pen = world?.physics?.salinity_yield_penalty ?? 0.8;
        const estLoss = Math.min(85, Math.round(sal * pen * 100));
        const stage = sal >= 0.62 ? "SCALDED" : sal >= 0.45 ? "CRUSTING" : sal >= 0.30 ? "BRINY" : "SWEET";
        const yldNote = yld != null ? ` Actual crop yield ratio is ${pct(yld)}.` : "";
        const remNote = world?.physics?.alkali_remedy
          ? ` God-Eye remedy: ${world.physics.alkali_remedy} (trap: ${world.physics.alkali_aggravant}).`
          : "";
        whyHere = `${region.name} salinity is ${sal.toFixed(2)} (${stage}), imposing ~${estLoss}% salinity yield drag.${yldNote}${remNote}`;
      }
    } else if (canonical === "Water Table" || canonical === "~" || canonical === "≈" || canonical === "sym:water_bitter") {
      if (wt != null) {
        const stage = wt <= 0.25 ? "PARCHED" : wt <= 0.42 ? "LOW" : wt <= 0.62 ? "STEADY" : "RICH";
        whyHere = `${region.name} aquifer sits at ${wt.toFixed(2)} (${stage}) with ${water ?? "?"} water in cisterns.`;
      }
    } else if (canonical === "Spore Density" || canonical === "*" || canonical === "sym:spore_amber_haze") {
      if (sp != null) {
        const stage = sp >= 0.60 ? "BLOOMING" : sp >= 0.40 ? "HAZY" : "LIGHT";
        const stab = world?.physics?.spore_stabilizer
          ? ` God-Eye stabilizer: ${world.physics.spore_stabilizer} (blight trigger: ${world.physics.spore_blight_trigger}).`
          : "";
        whyHere = `${region.name} spore density is ${sp.toFixed(2)} (${stage}).${stab}`;
      }
    } else if (canonical === "Sluice Stress" || canonical === "≡" || canonical === "sym:sluice_groan") {
      const sluice = (region.sites || []).find((s) => s.kind === "sluice");
      const thresh = world?.physics?.sluice_stress_threshold;
      if (sluice) {
        const thStr = thresh != null ? ` vs threshold ${thresh.toFixed(2)}` : "";
        whyHere = `${sluice.name} (e${sluice.id}) integrity is ${pct(sluice.integrity)} with stress ${stress != null ? stress.toFixed(2) : "?"}${thStr}.`;
      } else {
        whyHere = `${region.name} has no Pre-Collapse Sluice site.`;
      }
    } else if (canonical === "Unrest" || canonical === "sym:banner_restless") {
      if (unr != null) {
        const worstEst = (region.estates || []).slice().sort((a, b) => b.unrest - a.unrest)[0];
        const estStr = worstEst
          ? ` Most agitated estate: ${worstEst.kind} (unrest ${worstEst.unrest.toFixed(2)}, loyalty ${worstEst.loyalty.toFixed(2)}).`
          : "";
        whyHere = `${region.name} unrest is ${unr.toFixed(2)} with ${fd ?? "?"}d food reserve.${estStr}`;
      }
    } else if (canonical === "Heresy" || canonical === "†" || canonical === "sym:whispered_creed") {
      if (her != null) {
        const clergy = (region.estates || []).find((e) => e.kind === "spore_clergy");
        const cStr = clergy ? ` Spore Clergy loyalty ${clergy.loyalty.toFixed(2)}.` : "";
        whyHere = `${region.name} heresy pressure is ${her.toFixed(2)}.${cStr}`;
      }
    } else if (canonical === "Food Days" || canonical === "sym:granary_thin" || canonical === "⌂") {
      const stage = fd != null ? (fd < 10 ? "STARVING" : fd < 18 ? "SCARCE" : fd < 35 ? "TIGHT" : "AMPLE") : "";
      const lieNote = deceivedDiffs.length
        ? ` ⚠ ${deceivedDiffs.length} falsified field(s) active in sovereign ledger!`
        : "";
      whyHere = `${region.name} holds ${food ?? "?"} food (${fd ?? "?"}d ${stage}), unrest ${unr != null ? unr.toFixed(2) : "?"}.${lieNote}`;
    } else if (
      canonical === "✦" ||
      canonical === "Audit Fear" ||
      canonical === "Loyalty" ||
      canonical === "Greed" ||
      canonical === "Ambition" ||
      canonical === "ConcealPlot" ||
      canonical === "CoverEmbezzlement" ||
      canonical === "HideFailure"
    ) {
      const g = region.governor;
      if (g) {
        const coupTxt = g.plotting_coup ? " ✦ ACTIVELY PLOTTING COUP!" : " Currently serving.";
        whyHere = `Gov. ${g.name} in ${region.name}: loyalty ${g.loyalty.toFixed(2)}, greed ${g.greed.toFixed(2)}, ambition ${g.ambition.toFixed(2)}, audit fear ${g.audit_fear.toFixed(2)}.${coupTxt}`;
      } else {
        whyHere = `No governor is currently appointed in ${region.name}.`;
      }
    } else if (canonical === "Belief Diff" || canonical === "sym:seal_remelted" || canonical === "ActiveEspionage" || canonical === "EvadeTariff" || canonical === "ExaggerateThreat") {
      if (deceivedDiffs.length) {
        const top = deceivedDiffs[0];
        const tVal = numVal(top.truth) ?? top.truth?.val ?? "?";
        const bVal = numVal(top.believed) ?? top.believed?.val ?? "?";
        whyHere = `Active lie in ${region.name}: ${top.field} is truly ${tVal} but reported as ${bVal} (${top.deception?.motive || "deceived"}: ${top.deception?.summary || ""}).`;
      } else if (regDiffs.length) {
        whyHere = `${regDiffs.length} stale field(s) in ${region.name} awaiting a fresh courier.`;
      } else {
        whyHere = `No active truth-vs-belief drift detected in ${region.name} under the current lens.`;
      }
    } else if (canonical === "▤" || canonical === "Clarity") {
      const arch = world?.archives?.find((a) => a.region_id === region.id);
      if (arch) {
        const avgCl = arch.entries.length
          ? arch.entries.reduce((acc, e) => acc + e.clarity, 0) / arch.entries.length
          : 1.0;
        whyHere = `Archive e${arch.id} in ${region.name}: ${arch.entries.length}/${arch.capacity_slots} slots, avg clarity ${avgCl.toFixed(2)}.`;
      } else {
        whyHere = `${region.name} has no physical Archive.`;
      }
    } else if (canonical === "⚡" || canonical === "sym:glass_storm") {
      const active = (region.symptoms || []).includes("sym:glass_storm");
      whyHere = active
        ? `A glass storm is actively battering ${region.name} right now!`
        : `Skies over ${region.name} are currently clear of glass storms.`;
    } else if (canonical === "pops") {
      if (region.pop_total != null) {
        const cohorts = region.pop_cohorts || [];
        const dom = region.dominant_creed || "—";
        const minPct = region.minority_share != null ? pct(region.minority_share) : "0%";
        const surv = region.pop_survival != null ? pct(region.pop_survival) : "?";
        const mil = region.pop_militancy != null ? region.pop_militancy.toFixed(2) : "?";
        whyHere = `${region.name} holds ${region.pop_total} POPs across ${cohorts.length} cohort(s): dominant ${dom} (${minPct} minority), survival ${surv}, militancy ${mil}.`;
      }
    } else if (canonical === "creed_schism") {
      const dom = region.dominant_creed || "—";
      const minPct = region.minority_share != null ? pct(region.minority_share) : "0%";
      const warn = (region.minority_share || 0) > 0.2 ? " Significant minority tension (*)." : "";
      whyHere = `${region.name} is led by ${dom} with ${minPct} minority share.${warn}`;
    } else if (canonical === "market_price" || canonical === "price_fog") {
      const m = region.market;
      if (m) {
        const gap = (m.food_price ?? 1) - (m.official_food_price ?? m.food_price ?? 1);
        const fogNote = Math.abs(gap) > 0.35
          ? ` ⚠ PRICE FOG: street $${m.food_price.toFixed(2)} vs official $${m.official_food_price.toFixed(2)}!`
          : ` Street & official prices aligned ($${m.food_price.toFixed(2)}).`;
        whyHere = `${region.name} market: $Food ${m.food_price.toFixed(2)}, $Water ${m.water_price.toFixed(2)}, $Salv ${m.salvage_price.toFixed(2)}, $Spore ${m.spores_price.toFixed(2)}.${fogNote}`;
      }
    } else if (canonical === "inflation") {
      const m = region.market;
      const cur = (world?.currencies || []).find((c) => c.actor_id === region.controller);
      const mStr = m ? `Local market inflation ${(m.inflation_ema * 100).toFixed(1)}%` : "No local market data";
      const cStr = cur ? `; ${cur.code} currency inflation ${(cur.inflation_rate * 100).toFixed(1)}%.` : ".";
      whyHere = `${region.name}: ${mStr}${cStr}`;
    } else if (canonical === "secret_stash") {
      const stash = region.secret_stash_food || 0;
      const hoarders = (region.officials || []).filter((c) => (c.secret_food_stash || 0) > 0);
      if (stash > 0) {
        const whoStr = hoarders.length
          ? ` Held by ${hoarders.map((c) => `${c.name} (${c.secret_food_stash}f)`).join(", ")}.`
          : region.governor && (region.governor.secret_food_stash || 0) > 0
          ? ` Held by Gov. ${region.governor.name} (${region.governor.secret_food_stash}f).`
          : "";
        whyHere = `${region.name} hides ${stash} skimmed food in underground vaults.${whoStr}`;
      } else {
        whyHere = `No hidden skimmed food hoard detected beneath ${region.name}.`;
      }
    } else if (canonical === "contagion") {
      const ticks = region.contagion_ticks || 0;
      const infRefs = (world?.refugees || []).filter(
        (rw) => rw.carries_spore_cough && (rw.dest_region === region.id || rw.origin_region === region.id)
      );
      const refNote = infRefs.length
        ? ` ${infRefs.length} spore-cough refugee wave(s) currently linked to ${region.name}.`
        : "";
      whyHere = ticks > 0
        ? `Spore-cough contagion is active in ${region.name} (${ticks} ticks remaining).${refNote}`
        : `${region.name} currently has no active spore-cough outbreak.${refNote}`;
    } else if (canonical === "granary_looted") {
      const curTick = world?.tick ?? 0;
      const lootEv = (world?.recent_events || []).find((ev) => {
        const k = String(ev?.kind || "").toLowerCase();
        if (k !== "granary_looted" && k !== "granarylooted") return false;
        const p = ev.payload || {};
        return ev.primary_entity === region.id || p.region_id === region.id || p.region === region.id;
      });
      if (lootEv) {
        const age = Math.max(0, curTick - (lootEv.tick ?? curTick));
        whyHere = `${region.name} granaries were looted ${age}t ago: ${lootEv.narration || `at tick ${lootEv.tick}`}`;
      } else {
        whyHere = `No recent mutiny granary looting recorded in ${region.name}.`;
      }
    } else if (canonical === "underground_cutaway") {
      const wtPct = wt != null ? `${Math.round(wt * 100)}%` : "?";
      const salPct = sal != null ? `${Math.round(sal * 100)}%` : "?";
      const stash = region.secret_stash_food || 0;
      whyHere = `Under ${region.name}: aquifer ${wtPct}, alkali veins ${salPct}${stash > 0 ? `, crimson hoard vault ${stash}f` : ", no hidden hoard"}.`;
    } else if (canonical === "blood_vendetta") {
      const rels = (world?.relationships || []).filter(
        (e) => String(e.kind || "").toLowerCase() === "vendetta" && e.from_alive !== false
      );
      const local = rels.filter((e) => e.from_region === region.id);
      if (local.length) {
        whyHere = local
          .slice(0, 2)
          .map((e) => `${e.from_name} holds a blood vendetta against ${e.to_name} (intensity ${Number(e.intensity ?? 1).toFixed(2)}, since t${e.since_tick ?? "?"})`)
          .join("; ") + ".";
      } else if (rels.length) {
        whyHere = `${rels.length} active blood vendetta(s) across the basin; none currently stationed in ${region.name}.`;
      } else {
        whyHere = `No active blood vendettas in ${region.name}.`;
      }
    } else if (canonical === "intel_leak") {
      const leakEv = (world?.recent_events || []).find((ev) => {
        const k = String(ev?.kind || "").toLowerCase();
        if (k !== "intel_leaked" && k !== "intelleaked") return false;
        const p = ev.payload || {};
        return ev.primary_entity === region.id || p.region_id === region.id || p.region === region.id;
      });
      if (leakEv) {
        whyHere = `Recent leak in ${region.name} (t${leakEv.tick ?? "?"}): ${leakEv.narration || "ground-truth intel leaked to a rival court"}.`;
      } else {
        whyHere = `No recent treasonous intel leaks detected in ${region.name}.`;
      }
    } else if (canonical === "kin_bond") {
      const offIds = new Set([
        ...(region.governor ? [region.governor.id] : []),
        ...(region.officials || []).map((c) => c.id),
      ]);
      const links = (world?.relationships || []).filter(
        (e) => offIds.has(e.from) || offIds.has(e.to)
      );
      if (links.length) {
        whyHere = `${links.length} relationship tie(s) touch ${region.name}: ${links
          .slice(0, 3)
          .map((e) => `${e.from_name} [${String(e.kind || "").toUpperCase()}] ${e.to_name}`)
          .join("; ")}.`;
      } else {
        whyHere = `Officials in ${region.name} currently hold no recorded kin or patronage edges.`;
      }
    } else if (canonical === "character_memory") {
      const offs = [
        ...(region.governor ? [region.governor] : []),
        ...(region.officials || []).filter((c) => !region.governor || c.id !== region.governor.id),
      ];
      const withMem = offs.find((c) => Array.isArray(c.memories) && c.memories.length > 0);
      if (withMem) {
        const latest = withMem.memories[withMem.memories.length - 1];
        whyHere = `${withMem.name} remembers (t${latest.tick}): ${latest.summary || latest.kind}.`;
      } else {
        whyHere = `Officials in ${region.name} have no recorded traumatic or notable memories yet.`;
      }
    } else if (
      canonical === "world_scar" ||
      canonical === "collapsed_aquifer" ||
      canonical === "salt_sinkhole" ||
      canonical === "vitrified_pass" ||
      canonical === "scorched_scriptorium"
    ) {
      const scars = Array.isArray(region.scars) ? region.scars : [];
      const matching = canonical === "world_scar"
        ? scars
        : scars.filter((sc) => String(sc.kind || "").toLowerCase() === canonical);
      if (matching.length) {
        whyHere = matching
          .slice(0, 2)
          .map((sc) => `${String(sc.kind || "").replaceAll("_", " ")} (t${sc.formed_tick ?? "?"}): ${sc.summary || "permanent regional wound"}`)
          .join("; ") + ".";
      } else if (scars.length) {
        whyHere = `${region.name} bears ${scars.length} permanent scar(s): ${scars.map((sc) => String(sc.kind || "").replaceAll("_", " ")).join(", ")}.`;
      } else {
        whyHere = `${region.name} currently bears no permanent World Scars.`;
      }
    } else if (canonical === "provenance") {
      const sitesWithBio = (region.sites || []).filter((s) => Array.isArray(s.biography) && s.biography.length > 0);
      if (sitesWithBio.length) {
        const s0 = sitesWithBio[0];
        const ev = s0.biography[s0.biography.length - 1];
        whyHere = `${s0.name} chronicle (${s0.biography.length} events) — latest t${ev.tick ?? "?"} · ${ev.action}: ${ev.detail || ""}`;
      } else {
        whyHere = `Sites in ${region.name} have no recorded provenance events yet.`;
      }
    } else if (canonical === "customs_seized") {
      const seized = region.seized_by
        || (world?.seized_customs || []).find((sc) => sc.region_id === region.id);
      if (seized) {
        const sname = seized.actor_name || seized.syndicate_name || `Syndicate e${seized.actor_id ?? seized.syndicate_id}`;
        whyHere = `${sname} holds seized port customs in ${region.name}, diverting local tariff coin.`;
      } else {
        whyHere = `Port tariffs in ${region.name} remain under sovereign collection.`;
      }
    } else if (canonical === "urban_charter" || canonical === "civilian_sprawl") {
      const d = region.district;
      if (d) {
        const ch = String(d.charter || "organic_sprawl").replaceAll("_", " ").toUpperCase();
        whyHere = `${region.name} charter: ${ch} · ${d.road_count ?? 0} roads, ${d.building_count ?? 0} buildings, ${d.active_construction ?? 0} active construction site(s) on its ${d.width ?? 16}×${d.height ?? 16} grid.`;
      } else {
        whyHere = `${region.name} uses its default 16×16 settlement district layout.`;
      }
    } else if (canonical === "mutating_sect") {
      const sects = (world?.sects || []).filter((s) => s.origin_region === region.id);
      if (sects.length) {
        whyHere = sects
          .slice(0, 2)
          .map((s) => `${s.name} (t${s.formed_tick}): [${(s.tenets || []).map((t) => String(t).replaceAll("_", " ")).join(", ")}]`)
          .join("; ") + ".";
      } else if ((world?.sects || []).length) {
        whyHere = `${world.sects.length} procedural sect(s) active across the basin; none originated in ${region.name}.`;
      } else {
        whyHere = `No procedural mutating sects have emerged in ${region.name} yet.`;
      }
    } else if (canonical === "blinded_by_lie" || canonical === "fsm_automaton") {
      const traces = (world?.policy_traces || []).filter(
        (tr) => tr.entity_id === region.id || tr.actor_id === region.controller
      );
      const blinded = traces.filter((tr) => tr.outcome === "blinded_by_lie");
      if (blinded.length) {
        const top = blinded[0];
        whyHere = `⚠ T${top.tick}: ${top.actor_name}'s ${top.is_fsm ? "FSM" : "policy"} '${top.rule_name}' was BLINDED BY LIE on ${top.entity_name} — ${top.detail}`;
      } else if (canonical === "fsm_automaton") {
        const ctrl = (world?.actors || []).find((a) => a.id === region.controller);
        const fsms = ctrl?.fsms || [];
        whyHere = fsms.length
          ? `${ctrl.name} runs ${fsms.length} SiltLang FSM automaton(s): ${fsms.map((f) => `${f.name} (${f.trigger_count}x)`).join(", ")}.`
          : `No SiltLang FSM automatons installed by ${region.name}'s controller yet.`;
      } else {
        whyHere = `No rules or automatons currently blinded by falsified reports in ${region.name}.`;
      }
    } else if (canonical === "codex_chip") {
      const arch = (world?.archives || []).find((a) => a.region_id === region.id);
      const chips = (arch?.entries || []).filter((e) => String(e.kind || "").toLowerCase() === "codex_chip");
      whyHere = chips.length
        ? `${chips.length} physical Codex-Chip(s) stored in ${region.name}'s Scriptorium: ${chips.map((c) => c.title || c.entry_id).join(", ")}.`
        : `No Codex-Chip cartridges inscribed in ${region.name}'s Scriptorium yet.`;
    } else if (canonical === "human_fsm" || canonical === "biosphere_ca") {
      const ls = region.living_summary;
      if (ls) {
        const moodPct = ls.avg_mood != null ? `${Math.round(ls.avg_mood * 100)}%` : "?";
        const sickTxt = ls.sick_count > 0 ? `, ${ls.sick_count} sick` : ", all healthy";
        whyHere = `${region.name} hosts ${ls.population ?? 0} individual citizens (${ls.healers ?? 0} healers, ${ls.builders ?? 0} builders, avg mood ${moodPct}${sickTxt}).`;
      } else {
        whyHere = `Double-click ${region.name} to enter its 16×16 town and 32×32 cellular biosphere.`;
      }
    } else if (canonical === "pathogen_strain") {
      const ls = region.living_summary;
      const activeIds = ls?.active_strain_ids || [];
      const strains = world?.pathogen_strains || [];
      const matched = activeIds.map((id) => strains.find((s) => s.id === id)).filter(Boolean);
      if (matched.length) {
        whyHere = `${region.name} active strain(s): ${matched.map((s) => `${s.name} (${s.active_cases} active, sev ${Number(s.severity ?? 0).toFixed(2)})`).join("; ")}.`;
      } else if ((ls?.sick_count || 0) > 0) {
        whyHere = `${ls.sick_count} resident(s) currently symptomatic in ${region.name}.`;
      } else {
        whyHere = `No active pathogen outbreaks reported in ${region.name}.`;
      }
    } else if (canonical === "town_festival") {
      const festEv = (world?.recent_events || []).find((ev) => {
        const k = String(ev?.kind || "").toLowerCase();
        if (k !== "town_festival_held" && k !== "townfestivalheld") return false;
        const p = ev.payload || {};
        return ev.primary_entity === region.id || p.region_id === region.id || p.region === region.id;
      });
      whyHere = festEv
        ? `Festival celebrated in ${region.name} at T${festEv.tick ?? "?"}: ${festEv.narration || "spirits lifted across the square."}`
        : `No recent town festival recorded in ${region.name}.`;
    }
  }

  // Basin-wide fallback for Wave A4 Biosphere, Pathogens, Citizens, Observatory & Storybook
  if (
    !whyHere &&
    world &&
    (canonical === "biosphere_ca" ||
      canonical === "pathogen_strain" ||
      canonical === "human_fsm" ||
      canonical === "town_festival" ||
      canonical === "observatory_mode" ||
      canonical === "valley_tale")
  ) {
    if (canonical === "pathogen_strain") {
      const strains = world.pathogen_strains || [];
      const active = strains.filter((s) => (s.active_cases || 0) > 0);
      whyHere = active.length
        ? `${active.length} active strain(s): ${active.slice(0, 3).map((s) => `${s.name} (${s.active_cases} cases)`).join(", ")}.`
        : strains.length
        ? `${strains.length} historical strain(s) catalogued across the valley; no active cases right now.`
        : "No pathogen strains have emerged in the valley yet.";
    } else if (canonical === "human_fsm" || canonical === "biosphere_ca") {
      const totalPop = (world.regions || []).reduce((acc, r) => acc + (r.living_summary?.population ?? 0), 0);
      const totalSick = (world.regions || []).reduce((acc, r) => acc + (r.living_summary?.sick_count ?? 0), 0);
      whyHere = totalPop > 0
        ? `${totalPop.toLocaleString("en-US")} individual simulated humans living across ${(world.regions || []).length} provinces (${totalSick} currently sick).`
        : "Double-click any province to inspect its 16×16 living town and 32×32 cellular biosphere.";
    } else if (canonical === "observatory_mode") {
      whyHere = world.access_mode === "spectator"
        ? "Connected in Public Live Observatory mode (read-only). Click [🔑 GM] to authenticate with a GM token."
        : "Connected with full Game Master access.";
    } else if (canonical === "valley_tale") {
      const totalPop = (world.regions || []).reduce((acc, r) => acc + (r.living_summary?.population ?? 0), 0);
      const activeStrains = (world.pathogen_strains || []).filter((s) => (s.active_cases || 0) > 0).length;
      const scars = (world.regions || []).reduce((acc, r) => acc + ((r.scars || []).length), 0);
      const dispatches = (world.chronicle_dispatches || []).length;
      whyHere = `T${world.tick ?? 0}: ${dispatches} dispatch(es), ${totalPop.toLocaleString("en-US")} living citizens, ${activeStrains} active strain(s), and ${scars} permanent scar(s) ready to read or export.`;
    }
  }

  // Basin-wide fallback for Slice 5 Codex-Chips, FSMs, Blinded Rules, Charters & Mutating Sects
  if (
    !whyHere &&
    world &&
    (canonical === "codex_chip" ||
      canonical === "fsm_automaton" ||
      canonical === "blinded_by_lie" ||
      canonical === "urban_charter" ||
      canonical === "civilian_sprawl" ||
      canonical === "mutating_sect")
  ) {
    if (canonical === "blinded_by_lie") {
      const bl = (world.policy_traces || []).filter((tr) => tr.outcome === "blinded_by_lie");
      whyHere = bl.length
        ? `${bl.length} recent BLINDED BY LIE misfire(s) — latest T${bl[0].tick}: ${bl[0].actor_name}'s '${bl[0].rule_name}' on ${bl[0].entity_name}.`
        : "No standing policies or FSM automatons are currently blinded by falsified reports.";
    } else if (canonical === "fsm_automaton") {
      const allFsms = (world.actors || []).flatMap((a) => (a.fsms || []).map((f) => `${a.name}:${f.name}`));
      whyHere = allFsms.length
        ? `${allFsms.length} active SiltLang FSM automaton(s) across the basin: ${allFsms.slice(0, 3).join(", ")}.`
        : "No sovereigns have installed SiltLang FSM automatons yet.";
    } else if (canonical === "codex_chip") {
      const allChips = (world.archives || []).flatMap((a) =>
        (a.entries || []).filter((e) => String(e.kind || "").toLowerCase() === "codex_chip")
      );
      whyHere = allChips.length
        ? `${allChips.length} physical Codex-Chip cartridge(s) catalogued across basin Scriptoriums.`
        : "No Codex-Chip cartridges etched yet.";
    } else if (canonical === "mutating_sect") {
      const sects = world.sects || [];
      whyHere = sects.length
        ? `${sects.length} procedural sect(s) active across the basin: ${sects.slice(0, 3).map((s) => s.name).join(", ")}.`
        : "No mutating local sects have emerged yet.";
    } else {
      const totalBuild = (world.regions || []).reduce((acc, reg) => acc + (reg.district?.active_construction ?? 0), 0);
      whyHere = `${totalBuild} active construction site(s) currently under scaffolding across regional 16×16 districts.`;
    }
  }

  // Basin-wide fallback for Slice 4 Free Powers, Customs Seizures & Era Timeline
  if (
    !whyHere &&
    world &&
    (canonical === "syndicate" ||
      canonical === "customs_seized" ||
      canonical === "mercenary" ||
      canonical === "wandering_cult" ||
      canonical === "era_timeline")
  ) {
    if (canonical === "customs_seized") {
      const list = world.seized_customs || [];
      whyHere = list.length
        ? `${list.length} port(s) currently under Syndicate customs seizure: ${list.slice(0, 3).map((x) => `${x.region_name} (${x.syndicate_name})`).join(", ")}.`
        : "No regional port customs are currently seized across the basin.";
    } else if (canonical === "syndicate") {
      const synds = (world.actors || []).filter((a) => String(a.actor_kind || "").toLowerCase() === "syndicate");
      const ports = (world.seized_customs || []).length;
      whyHere = synds.length
        ? `${synds.length} active Merchant Syndicate(s): ${synds.map((a) => a.name).join(", ")} (${ports} seized port${ports === 1 ? "" : "s"}).`
        : "No autonomous Merchant Syndicates are active in this basin.";
    } else if (canonical === "mercenary") {
      const contracts = world.merc_contracts || [];
      const mercs = (world.actors || []).filter((a) => String(a.actor_kind || "").toLowerCase() === "mercenary");
      whyHere = contracts.length
        ? `${contracts.length} active mercenary contract(s): ${contracts.slice(0, 2).map((mc) => `${mc.merc_name} → ${mc.employer_name} (${Math.round(mc.coin_per_season)}/s until t${mc.until_tick})`).join("; ")}.`
        : mercs.length
        ? `${mercs.length} uncontracted mercenary company/companies seeking a patron: ${mercs.map((a) => a.name).join(", ")}.`
        : "No mercenary companies are active in this basin.";
    } else if (canonical === "wandering_cult") {
      const cults = (world.actors || []).filter((a) => String(a.actor_kind || "").toLowerCase() === "cult");
      whyHere = cults.length
        ? `${cults.length} wandering cult(s) proselytizing across the basin: ${cults.map((a) => a.name).join(", ")}.`
        : "No wandering cults are currently active in this basin.";
    } else if (canonical === "era_timeline") {
      const ms = world.timeline_milestones || [];
      whyHere = ms.length
        ? `${ms.length} historic turning point(s) plotted from t${ms[0].tick} to t${ms[ms.length - 1].tick}. Click any icon notch to jump.`
        : "No major era milestones recorded yet — advance the clock to populate turning points.";
    }
  }

  // Basin-wide fallback for Slice 3 World Scars & Provenance when hovered outside a region
  if (
    !whyHere &&
    world &&
    (canonical === "world_scar" ||
      canonical === "collapsed_aquifer" ||
      canonical === "salt_sinkhole" ||
      canonical === "vitrified_pass" ||
      canonical === "scorched_scriptorium" ||
      canonical === "provenance")
  ) {
    if (canonical === "provenance") {
      const totalScrolls = (world.archives || []).reduce((acc, a) => acc + (a.entries || []).length, 0);
      const withBio = (world.archives || []).reduce(
        (acc, a) => acc + (a.entries || []).filter((e) => (e.biography || []).length > 0).length,
        0
      );
      whyHere = `${totalScrolls} archived scroll(s) tracked across ${(world.archives || []).length} Scriptorium shelf(s) (${withBio} with recorded provenance history).`;
    } else {
      const allScars = [];
      for (const reg of world.regions || []) {
        for (const sc of reg.scars || []) {
          if (canonical === "world_scar" || String(sc.kind || "").toLowerCase() === canonical) {
            allScars.push({ regName: reg.name, sc });
          }
        }
      }
      whyHere = allScars.length
        ? `${allScars.length} permanent scar(s) across the basin: ${allScars.slice(0, 2).map((x) => `${x.regName} (${String(x.sc.kind || "").replaceAll("_", " ")}, t${x.sc.formed_tick ?? "?"})`).join("; ")}.`
        : "No matching permanent World Scars formed across the basin yet.";
    }
  }

  // Basin-wide fallback for Slice 2 glossary terms when hovered outside a region
  if (
    !whyHere &&
    world &&
    (canonical === "blood_vendetta" || canonical === "intel_leak" || canonical === "kin_bond" || canonical === "character_memory")
  ) {
    if (canonical === "blood_vendetta") {
      const vends = (world.relationships || []).filter(
        (e) => String(e.kind || "").toLowerCase() === "vendetta" && e.from_alive !== false
      );
      whyHere = vends.length
        ? `${vends.length} active blood vendetta(s): ${vends.slice(0, 2).map((e) => `${e.from_name} → ${e.to_name}`).join(", ")}.`
        : "No active blood vendettas across the basin.";
    } else if (canonical === "intel_leak") {
      const leaks = (world.recent_events || []).filter((ev) => {
        const k = String(ev?.kind || "").toLowerCase();
        return k === "intel_leaked" || k === "intelleaked";
      });
      whyHere = leaks.length
        ? `${leaks.length} recent intel leak(s) recorded — latest: ${leaks[0].narration || `t${leaks[0].tick}`}.`
        : "No recent treasonous intel leaks recorded across the basin.";
    } else if (canonical === "kin_bond") {
      const rels = world.relationships || [];
      const kinCount = rels.filter((e) => ["kin", "protege"].includes(String(e.kind || "").toLowerCase())).length;
      whyHere = `${rels.length} total relationship edge(s) tracked across the basin (${kinCount} Kin/Protégé ties).`;
    } else if (canonical === "character_memory") {
      const charsWithMem = (world.characters || []).filter((c) => (c.memories || []).length > 0);
      whyHere = `${charsWithMem.length} active official(s) hold episodic memories shaping their loyalty and fear.`;
    }
  }

  // Live realm status / agent activity breakdown
  if (
    !whyHere &&
    world &&
    (canonical === "realm_status" || canonical === "agent_offline" || canonical === "exile" || canonical === "abdicate")
  ) {
    const targetActor = actorId ?? region?.controller ?? null;
    const act = targetActor != null ? (world.actors || []).find((a) => a.id === targetActor) : null;
    if (act) {
      const liveAct =
        (world.activities || []).find((x) => x.actor_id === act.id) || act.activity || null;
      const rStatus = (act.realm_status || (act.actor_kind === "exile" ? "exiled" : act.active === false ? "fallen" : "stable")).toUpperCase();
      const mindStr = liveAct
        ? ` Mind: ${String(liveAct.state || "idle").toUpperCase()}${liveAct.model ? ` (${liveAct.model})` : ""}${liveAct.error_count ? `, errors=${liveAct.error_count}` : ""}${liveAct.stale_seconds ? `, stale ${Math.round(liveAct.stale_seconds)}s` : ""}${liveAct.detail ? ` — ${liveAct.detail}` : ""}.`
        : " No live mind heartbeat recorded.";
      whyHere = `${act.name} (e${act.id}): status ${rStatus}, ${act.region_count ?? 0} hold(s), ${(act.policies || []).length} active policies.${mindStr}`;
    }
  }

  // Live currency / sovereign debt breakdown (actorId or selected region's controller)
  if (
    !whyHere &&
    world &&
    (canonical === "fx_rate" || canonical === "debasement" || canonical === "sovereign_debt" || canonical === "inflation")
  ) {
    const targetActor = actorId ?? region?.controller ?? null;
    const cur = targetActor != null
      ? (world.currencies || []).find((c) => c.actor_id === targetActor)
      : (world.currencies || [])[0];
    if (cur) {
      const frozen = cur.credit_frozen_until > (world.tick ?? 0);
      const frzStr = frozen ? ` ⚠ CREDIT FROZEN until t${cur.credit_frozen_until}!` : "";
      whyHere = `${cur.actor_name} (${cur.code}): FX ${cur.fx_vs_salvage.toFixed(2)}, purity ${pct(cur.purity)}, treasury ${Math.round(cur.treasury_coin)}, reserves ${Math.round(cur.salvage_reserves)}, debt ${Math.round(cur.debt_total ?? 0)}, debased ${cur.debase_count}×.${frzStr}`;
    }
  }

  // Live moving entity breakdown if entityId + world are supplied
  if (entityId != null && world) {
    if (canonical === "♦") {
      const car = (world.caravans || []).find((c) => c.id === entityId);
      if (car) {
        const cargoTxt = Object.entries(car.cargo || {})
          .filter(([, v]) => v > 0)
          .map(([k, v]) => `${k}:${v}`)
          .join(", ");
        whyHere = `Caravan e${car.id} hauling ${cargoTxt || "empty"} toward site e${car.dest_site_id}.`;
      }
    } else if (canonical === "⚔") {
      const army = (world.armies || []).find((a) => a.id === entityId);
      if (army) {
        whyHere = `${army.name} (e${army.id}): strength ${army.strength}, morale ${army.morale.toFixed(2)}, food ${army.food_supply}, water ${army.water_supply}.`;
      }
    } else if (canonical === "✉") {
      const co = (world.couriers || []).find((c) => c.id === entityId);
      if (co) {
        const kind = co.payload?.tampered ? "FORGED/TAMPERED" : co.is_bureaucratic ? "Bureaucratic report" : "Diplomatic dispatch";
        whyHere = `Courier e${co.id} (${kind}): "${co.payload?.subject || ""}" — e${co.payload?.claimed_sender} → e${co.payload?.intended_recipient}.`;
      }
    } else if (canonical === "?") {
      const op = (world.operatives || []).find((o) => o.id === entityId);
      if (op) {
        whyHere = `${op.kind} e${op.id} targeting region e${op.target_region_id}${op.spy_mode ? ` [mode: ${op.spy_mode}]` : ""} (skill ${op.skill.toFixed(2)}).`;
      }
    } else if (canonical === "☻" || canonical === "refugees") {
      const rw = (world.refugees || []).find((x) => x.id === entityId);
      if (rw) {
        const bioTxt = rw.carries_spore_cough ? " ☣ CARRIES SPORE-COUGH CONTAGION!" : "";
        whyHere = `Refugee wave e${rw.id}: ${rw.size} ${rw.profession} (${rw.creed}) fleeing ${rw.origin_name || `e${rw.origin_region}`} → ${rw.dest_name || `e${rw.dest_region}`}.${bioTxt}`;
      }
    }
  }
  if (!whyHere && world && (canonical === "☻" || canonical === "refugees")) {
    const waves = world.refugees || [];
    if (waves.length) {
      const total = waves.reduce((acc, w) => acc + (w.size || 0), 0);
      const infectedCount = waves.filter((w) => w.carries_spore_cough).length;
      const bioNote = infectedCount > 0 ? ` (${infectedCount} carrying ☣ spore-cough!)` : "";
      whyHere = `${waves.length} active refugee wave(s) totaling ${total} POPs moving across the basin${bioNote}.`;
    } else {
      whyHere = "No active refugee waves on basin roads right now.";
    }
  }

  return {
    title: base.title,
    subtitle: base.subtitle,
    what: base.what,
    whyHere,
    counterplay: base.counterplay,
  };
}

let tooltipEl = null;

function ensureTooltipEl() {
  if (!tooltipEl) {
    tooltipEl = document.createElement("div");
    tooltipEl.id = "silt-tooltip";
    tooltipEl.className = "silt-tooltip";
    tooltipEl.setAttribute("role", "tooltip");
    tooltipEl.style.display = "none";
    document.body.appendChild(tooltipEl);
  }
  return tooltipEl;
}

export function showTooltipAt(x, y, card) {
  if (!card) {
    hideTooltip();
    return;
  }
  const el = ensureTooltipEl();
  el.innerHTML = `
    <div class="tt-head">
      <div class="tt-title">┌─ ${escHtml(card.title)} ─┐</div>
      ${card.subtitle ? `<div class="tt-sub">${escHtml(card.subtitle)}</div>` : ""}
    </div>
    ${card.what ? `<div class="tt-body">${escHtml(card.what)}</div>` : ""}
    ${card.whyHere ? `<div class="tt-live"><span class="tt-k">LIVE:</span> ${escHtml(card.whyHere)}</div>` : ""}
    ${card.counterplay ? `<div class="tt-tip"><span class="tt-k">PLAY:</span> ${escHtml(card.counterplay)}</div>` : ""}
  `;
  el.style.display = "block";
  el.style.visibility = "hidden";
  el.style.left = "0px";
  el.style.top = "0px";

  const rect = el.getBoundingClientRect();
  const pad = 12;
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  let left = x + 14;
  let top = y + 14;
  if (left + rect.width + pad > vw) {
    left = Math.max(pad, x - rect.width - 14);
  }
  if (top + rect.height + pad > vh) {
    top = Math.max(pad, y - rect.height - 14);
  }
  left = Math.min(Math.max(pad, left), Math.max(pad, vw - rect.width - pad));
  top = Math.min(Math.max(pad, top), Math.max(pad, vh - rect.height - pad));

  el.style.left = `${Math.round(left)}px`;
  el.style.top = `${Math.round(top)}px`;
  el.style.visibility = "visible";
}

export function hideTooltip() {
  if (tooltipEl) {
    tooltipEl.style.display = "none";
  }
}

/**
 * Delegated hover tooltip binder for any descendant with `data-tip="..."`.
 * `getContextFn(targetEl)` should return a region or `{ region, world, diff, entityId }`.
 */
export function bindTooltips(rootEl, getContextFn) {
  if (!rootEl) return;
  let activeTarget = null;

  rootEl.addEventListener("mouseover", (ev) => {
    const target = ev.target?.closest?.("[data-tip]");
    if (!target || !rootEl.contains(target)) return;
    activeTarget = target;
    const tipKey = target.getAttribute("data-tip");
    const customDetail = target.getAttribute("data-tip-detail");
    const ctx = typeof getContextFn === "function" ? getContextFn(target) : null;
    const card = explainContext(tipKey, ctx);
    if (customDetail) {
      card.whyHere = customDetail;
    }
    showTooltipAt(ev.clientX, ev.clientY, card);
  });

  rootEl.addEventListener("mousemove", (ev) => {
    if (!activeTarget) return;
    const target = ev.target?.closest?.("[data-tip]");
    if (target !== activeTarget) {
      if (!target) {
        activeTarget = null;
        hideTooltip();
      }
      return;
    }
    const tipKey = target.getAttribute("data-tip");
    const customDetail = target.getAttribute("data-tip-detail");
    const ctx = typeof getContextFn === "function" ? getContextFn(target) : null;
    const card = explainContext(tipKey, ctx);
    if (customDetail) {
      card.whyHere = customDetail;
    }
    showTooltipAt(ev.clientX, ev.clientY, card);
  });

  rootEl.addEventListener("mouseout", (ev) => {
    if (!activeTarget) return;
    const rel = ev.relatedTarget;
    if (!rel || !activeTarget.contains(rel)) {
      activeTarget = null;
      hideTooltip();
    }
  });
}
