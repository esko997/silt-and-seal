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
    subtitle: "Hidden Ecological Variable (0.00–1.00)",
    what: "Concentration of alkaline salts in topsoil. Hidden from sovereigns unless inferred from sym:soil_crust_white and declining crop yields.",
    counterplay: "Discover and apply this world's true alkali_remedy; avoid the alkali_aggravant trap.",
  },
  "Water Table": {
    title: "Water Table (eco.water_table)",
    subtitle: "Hidden Hydrological Variable (0.00–1.00)",
    what: "Depth and recharge of the underlying basin aquifer. Low levels trigger sym:water_bitter and starve irrigation canals.",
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
    subtitle: "Civic Instability (0.00–1.00)",
    what: "Aggregate agitation across regional estates. Above 0.50 triggers sym:banner_restless; above 0.75 risks open revolt and coup alignment.",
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
    subtitle: "Sustenance Runway (days)",
    what: "Estimated days of rations left in regional granaries at current consumption. Below 18d is Scarce; below 10d risks famine and revolt.",
    counterplay: "Dispatch food caravans, tighten ration policy cautiously, or boost yields by fixing salinity.",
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
  if (!regionOrWorld) return { region: null, world: null, diff: null, entityId: null };
  // Detect if passed a context envelope { region, world, diff, entityId }
  if ("region" in regionOrWorld || "world" in regionOrWorld || "entityId" in regionOrWorld) {
    return {
      region: regionOrWorld.region || null,
      world: regionOrWorld.world || null,
      diff: regionOrWorld.diff || null,
      entityId: regionOrWorld.entityId ?? null,
    };
  }
  // Detect if passed a world object directly
  if (Array.isArray(regionOrWorld.regions) && Array.isArray(regionOrWorld.actors)) {
    return { region: null, world: regionOrWorld, diff: null, entityId: null };
  }
  // Otherwise treat as a Region object
  return { region: regionOrWorld, world: null, diff: null, entityId: null };
}

/**
 * Returns a CK3/Qud explanation card:
 *   { title, subtitle, what, whyHere, counterplay }
 * dynamically enriched with live causal math when a region/world context is provided.
 */
export function explainContext(key, regionOrWorld) {
  const canonical = resolveKey(key);
  const base = canonical ? GLOSSARY[canonical] : null;
  const { region, world, diff, entityId } = unwrapContext(regionOrWorld);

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
      <div class="tt-title">${escHtml(card.title)}</div>
      ${card.subtitle ? `<div class="tt-sub">${escHtml(card.subtitle)}</div>` : ""}
    </div>
    ${card.what ? `<div class="tt-body">${escHtml(card.what)}</div>` : ""}
    ${card.whyHere ? `<div class="tt-live"><span class="tt-k">LIVE:</span> ${escHtml(card.whyHere)}</div>` : ""}
    ${card.counterplay ? `<div class="tt-tip"><span class="tt-k">COUNTERPLAY:</span> ${escHtml(card.counterplay)}</div>` : ""}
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
