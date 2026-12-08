// Smooth 3-Tier Zoom SimCity 2000 Contiguous 256×256 World Viewport for Silt & Seal v2
// Tier 1 (zoom < 0.50): Pre-rendered 64×64 Continent Diamond, Road Corridors, Seams, Settlement Banners
// Tier 2 (zoom >= 0.50): Chunk-Cached 16×16 Micro-Tile Dioramas (LRU 64), Auto-Tiled Roads/Canals/Bridges, Buildings, Herds, Smoke/Shimmer
// Tier 3 (zoom >= 1.15): Street-Scale Living Citizens with Role Colors, Carrying Pips, Hover Tooltips & Click-to-Inspect

import { getFactionHeraldry, registerWorldActors } from "./heraldry.js";

const WORLD_W = 256;
const WORLD_H = 256;
const CHUNK_SIZE = 16;
const CHUNKS_X = 16;
const CHUNKS_Y = 16;

// Base isometric tile dimensions (zoom = 0.18..0.24 fits the entire 256×256 diamond continent)
const TILE_W = 24;
const TILE_H = 12;
const HALF_W = TILE_W * 0.5; // 12
const HALF_H = TILE_H * 0.5; // 6
const ELEV_SCALE = 96;

const MIN_ZOOM = 0.18;
const MAX_ZOOM = 3.0;
const TIER2_ZOOM = 0.50;
const TIER3_ZOOM = 1.15;
const MAX_CHUNK_CACHE = 64;
const MAX_CHUNK_BOX = 6;

const CHUNK_CANVAS_W = CHUNK_SIZE * TILE_W + 24; // 408
const CHUNK_ORIGIN_Y = Math.ceil(ELEV_SCALE) + 34; // 130
const CHUNK_CANVAS_H = CHUNK_SIZE * TILE_H + Math.ceil(ELEV_SCALE) + 64; // 352
const CHUNK_ORIGIN_X = CHUNK_CANVAS_W * 0.5;     // 204

const BIOME_PALETTES = {
  river:    { name: "River",          top: [34, 134, 148], hi: [74, 194, 206], left: [22, 92, 104], right: [16, 70, 82] },
  alluvial: { name: "Alluvial Plain", top: [110, 140, 74], hi: [132, 164, 90], left: [84, 94, 54],  right: [64, 72, 42] },
  forest:   { name: "Hardwood Forest",top: [62, 94, 52],   hi: [78, 114, 64],  left: [48, 68, 40],  right: [36, 52, 30] },
  grassland:{ name: "Grassland",      top: [148, 156, 78], hi: [170, 178, 92], left: [110, 108, 56],right: [84, 82, 42] },
  highland: { name: "Highland Ridge", top: [126, 122, 114],hi: [152, 146, 136],left: [92, 88, 82],  right: [68, 64, 60] },
  arid:     { name: "Arid Oil Basin", top: [182, 142, 84], hi: [206, 166, 102],left: [138, 102, 58],right: [104, 76, 42] },
  marsh:    { name: "Coastal Marsh",  top: [74, 116, 102], hi: [92, 140, 124], left: [54, 84, 74],  right: [40, 64, 56] },
  ruin:     { name: "Ruin Field",     top: [104, 92, 112], hi: [128, 114, 138],left: [76, 66, 84],  right: [56, 48, 62] },
  salt:     { name: "Salt Flat",      top: [198, 186, 154],hi: [222, 212, 182],left: [146, 134, 108],right: [112, 102, 82] },
};

const DEFAULT_BIOME_CODES = [
  "river",      // 0: BIOME_RIVER_WATER
  "alluvial",   // 1: BIOME_ALLUVIAL_PLAIN
  "forest",     // 2: BIOME_HARDWOOD_FOREST
  "grassland",  // 3: BIOME_GRASSLAND_PASTURE
  "highland",   // 4: BIOME_HIGHLAND_STONE
  "arid",       // 5: BIOME_ARID_OIL_BASIN
  "marsh",      // 6: BIOME_COASTAL_MARSH
  "ruin",       // 7: BIOME_ANCIENT_RUIN_FIELD
  "salt",       // 8: fallback salt flat
];

const DEPOSIT_META = {
  limestone: { name: "Limestone",       color: "#c8c2b2", glow: "#f0ebdc", rgb: [200, 194, 178] },
  clay:      { name: "River Clay",      color: "#c47452", glow: "#eda17e", rgb: [196, 116, 82] },
  iron:      { name: "Iron Ore",        color: "#e86f3a", glow: "#ffad78", rgb: [232, 111, 58] },
  copper:    { name: "Copper Ore",      color: "#3ce0c2", glow: "#9effec", rgb: [60, 224, 194] },
  coal:      { name: "Coal Seam",       color: "#8f7e6a", glow: "#f09b46", rgb: [143, 126, 106] },
  oil:       { name: "Crude Oil Seep",  color: "#9d6bf0", glow: "#64e8dc", rgb: [157, 107, 240] },
  salt:      { name: "Brine Salt",      color: "#e6dec4", glow: "#ffffff", rgb: [230, 222, 196] },
  silica:    { name: "Silica Sand",     color: "#e0c97e", glow: "#fff0b5", rgb: [224, 201, 126] },
  salvage:   { name: "Ancient Salvage", color: "#f2c649", glow: "#fff0a8", rgb: [242, 198, 73] },
};

const DEFAULT_DEPOSIT_CODES = [
  "none",       // 0: DEPOSIT_NONE
  "limestone",  // 1: DEPOSIT_LIMESTONE
  "clay",       // 2: DEPOSIT_CLAY
  "iron",       // 3: DEPOSIT_IRON_ORE
  "copper",     // 4: DEPOSIT_COPPER_ORE
  "coal",       // 5: DEPOSIT_COAL_SEAM
  "oil",        // 6: DEPOSIT_CRUDE_OIL_SEEP
  "salt",       // 7: DEPOSIT_BRINE_SALT
  "silica",     // 8: DEPOSIT_SILICA_SAND
  "salvage",    // 9: DEPOSIT_ANCIENT_SALVAGE
];

const DEFAULT_STRUCTURE_CODES = [
  "none",
  "dirt_path",
  "paved_road",
  "canal",
  "bridge",
  "settlement_hall",
  "house",
  "granary",
  "farm_plot",
  "pasture_pen",
  "mine_shaft",
  "quarry_pit",
  "sawmill",
  "kiln",
  "workshop",
  "bazaar",
  "well_pump",
  "ruin_site",
  "oil_derrick",
  "power_pole",
  "bakery",
  "apothecary",
  "foundry",
  "scribe_hall",
  "cartwright",
  "boiler_house",
  "dynamo",
  "power_pole",
  "barracks",
];

const DEFAULT_VEGETATION_CODES = [
  "none",       // 0: VEG_NONE
  "wild_grass", // 1: VEG_WILD_GRASS
  "timber",     // 2: VEG_HARDWOOD_TIMBER
  "grain",      // 3: VEG_GRAIN_CROP
  "reed",       // 4: VEG_SALT_REED
  "mycelia",    // 5: VEG_AMBER_MYCELIA
  "hemp",       // 6: VEG_FIBER_HEMP
  "orchard",    // 7: VEG_ORCHARD
];

const DEFAULT_HERD_CODES = [
  "oxen",
  "goats",
  "waterfowl",
];

const PERSON_ROLE_COLORS = {
  farmer: "#a8b848",
  waterbearer: "#48d1e8",
  stonecutter: "#d47a44",
  builder: "#d47a44",
  miner: "#e88948",
  baker: "#f2e2bc",
  trader: "#f2e2bc",
  merchant: "#f2c649",
  healer: "#3ee888",
  scribe: "#b47cf0",
  guard: "#6fa4eb",
  soldier: "#6fa4eb",
  elder: "#f2c649",
  herder: "#c9b468",
  forester: "#64b868",
  artisan: "#e09a3e",
};

const PERSON_SKIN_TONES = [
  "#e2b586",
  "#c99564",
  "#d6bfa1",
  "#b26f48",
  "#a99166",
  "#966c52",
];

function clamp(v, lo, hi) {
  return v < lo ? lo : v > hi ? hi : v;
}

function rgbCss(r, g, b, a = 1) {
  const rr = clamp(Math.round(r), 0, 255);
  const gg = clamp(Math.round(g), 0, 255);
  const bb = clamp(Math.round(b), 0, 255);
  return a >= 0.999 ? `rgb(${rr},${gg},${bb})` : `rgba(${rr},${gg},${bb},${a.toFixed(3)})`;
}

function hexToRgb(hex) {
  const s = String(hex || "#e09a3e").replace("#", "").trim();
  if (s.length !== 6) return [224, 154, 62];
  return [
    parseInt(s.slice(0, 2), 16) || 0,
    parseInt(s.slice(2, 4), 16) || 0,
    parseInt(s.slice(4, 6), 16) || 0,
  ];
}

// Hypsometric elevation stops for [T: TOPO] topographic mode
const TOPO_STOPS = [
  [0.00, [24, 118, 114]],  // deep teal-emerald coastal/river valley
  [0.25, [72, 152, 112]],  // emerald-sage lowland transition
  [0.45, [156, 174, 108]], // warm sage plains
  [0.65, [206, 156, 84]],  // ochre foothills
  [0.82, [142, 138, 140]], // slate-stone highlands
  [1.00, [244, 240, 228]], // crisp pale ivory summits
];

function topoColorForElev(elev, isRiver = false) {
  if (isRiver) return [22, 108, 128];
  const e = clamp(elev, 0, 1);
  for (let i = 0; i < TOPO_STOPS.length - 1; i++) {
    const [e0, c0] = TOPO_STOPS[i];
    const [e1, c1] = TOPO_STOPS[i + 1];
    if (e <= e1) {
      const t = (e - e0) / Math.max(1e-6, e1 - e0);
      return [
        c0[0] + (c1[0] - c0[0]) * t,
        c0[1] + (c1[1] - c0[1]) * t,
        c0[2] + (c1[2] - c0[2]) * t,
      ];
    }
  }
  const last = TOPO_STOPS[TOPO_STOPS.length - 1][1];
  return [last[0], last[1], last[2]];
}

function computeFacetShade(dzdx, dzdy, grain = 0) {
  // NW directional sun in isometric (x -> SE, y -> SW, z -> UP):
  // Rising slopes facing NW (+x, +y) catch bright sunlight; SE lee faces drop into shadow.
  const gain = 5.4;
  const gx = dzdx * gain;
  const gy = dzdy * gain;
  const invLen = 1 / Math.sqrt(1 + gx * gx + gy * gy);
  const ndotl = (0.80 * gx + 0.28 * gy + 0.53) * invLen;
  return clamp(0.46 + (Math.max(0, ndotl) / 0.53) * 0.54 + grain, 0.50, 1.38);
}

function shadeFacetRgb(r, g, b, shade) {
  // Subtle warm sunlit kiss on NW faces, cool shadow depth on SE lee faces
  if (shade >= 1.0) {
    return [r * shade * 1.02, g * shade * 1.005, b * shade * 0.97];
  }
  return [r * shade * 0.96, g * shade * 0.985, b * shade * 1.045];
}

function emitTriContour(ctx, ax, ay, ah, bx, by, bh, cx, cy, ch, lv) {
  const lo = Math.min(ah, bh, ch);
  const hi = Math.max(ah, bh, ch);
  if (lv <= lo || lv > hi) return;
  let count = 0;
  let x0 = 0;
  let y0 = 0;
  let x1 = 0;
  let y1 = 0;
  const checkEdge = (px, py, ph, qx, qy, qh) => {
    if ((ph < lv && qh >= lv) || (qh < lv && ph >= lv)) {
      const denom = qh - ph;
      if (Math.abs(denom) < 1e-6) return;
      const t = (lv - ph) / denom;
      const ix = px + (qx - px) * t;
      const iy = py + (qy - py) * t;
      if (count === 0) {
        x0 = ix;
        y0 = iy;
      } else {
        x1 = ix;
        y1 = iy;
      }
      count++;
    }
  };
  checkEdge(ax, ay, ah, bx, by, bh);
  checkEdge(bx, by, bh, cx, cy, ch);
  checkEdge(cx, cy, ch, ax, ay, ah);
  if (count >= 2) {
    ctx.moveTo(x0, y0);
    ctx.lineTo(x1, y1);
  }
}

function drawGeologicalCutawayFace(ctx, x0, y0, x1, y1, base0, base1, isSE) {
  // 3-band SimCity 2000 geological cutaway: topsoil lip -> warm ochre sandstone -> dark basalt bedrock
  const h0 = Math.max(2, base0 - y0);
  const h1 = Math.max(2, base1 - y1);
  const lip0 = Math.min(3.6, h0 * 0.16);
  const lip1 = Math.min(3.6, h1 * 0.16);
  const sandEnd0 = y0 + lip0 + (h0 - lip0) * 0.44;
  const sandEnd1 = y1 + lip1 + (h1 - lip1) * 0.44;

  // Band 1: Topsoil lip
  ctx.fillStyle = isSE ? rgbCss(64, 50, 36) : rgbCss(92, 74, 52);
  ctx.beginPath();
  ctx.moveTo(x0, y0);
  ctx.lineTo(x1, y1);
  ctx.lineTo(x1, y1 + lip1);
  ctx.lineTo(x0, y0 + lip0);
  ctx.closePath();
  ctx.fill();

  // Band 2: Warm ochre sandstone
  ctx.fillStyle = isSE ? rgbCss(96, 70, 44) : rgbCss(136, 100, 64);
  ctx.beginPath();
  ctx.moveTo(x0, y0 + lip0);
  ctx.lineTo(x1, y1 + lip1);
  ctx.lineTo(x1, sandEnd1);
  ctx.lineTo(x0, sandEnd0);
  ctx.closePath();
  ctx.fill();

  // Band 3: Dark basalt bedrock
  ctx.fillStyle = isSE ? rgbCss(32, 28, 25) : rgbCss(48, 42, 37);
  ctx.beginPath();
  ctx.moveTo(x0, sandEnd0);
  ctx.lineTo(x1, sandEnd1);
  ctx.lineTo(x1, base1);
  ctx.lineTo(x0, base0);
  ctx.closePath();
  ctx.fill();

  // Subtle strata seam between sandstone and basalt + crisp base rim
  ctx.strokeStyle = isSE ? "rgba(22, 16, 12, 0.42)" : "rgba(38, 28, 18, 0.35)";
  ctx.lineWidth = 0.65;
  ctx.beginPath();
  ctx.moveTo(x0, sandEnd0);
  ctx.lineTo(x1, sandEnd1);
  ctx.stroke();

  ctx.strokeStyle = "rgba(12, 10, 8, 0.65)";
  ctx.lineWidth = 0.85;
  ctx.beginPath();
  ctx.moveTo(x0, base0);
  ctx.lineTo(x1, base1);
  ctx.stroke();
}

function tileHash(x, y) {
  let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function detectArrayScale(arr) {
  if (!arr || !arr.length) return 1 / 255;
  const step = Math.max(1, Math.floor(arr.length / 64));
  let maxV = 0;
  for (let i = 0; i < arr.length; i += step) {
    const v = Number(arr[i]);
    if (Number.isFinite(v) && v > maxV) maxV = v;
  }
  return maxV > 1.5 ? 1 / 255 : 1;
}

function normalizeBiomeName(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (!s) return "alluvial";
  if (s.includes("river") || s.includes("water") || s.includes("ocean") || s.includes("lake") || s.includes("sea") || s.includes("channel")) return "river";
  if (s.includes("forest") || s.includes("timber") || s.includes("wood") || s.includes("grove")) return "forest";
  if (s.includes("marsh") || s.includes("wetland") || s.includes("coastal") || s.includes("swamp") || s.includes("delta") || s.includes("bog") || s.includes("estuary")) return "marsh";
  if (s.includes("highland") || s.includes("ridge") || s.includes("mount") || s.includes("mesa") || s.includes("cliff") || s.includes("rock") || s.includes("crag")) return "highland";
  if (s.includes("ruin") || s.includes("glass") || s.includes("slag") || s.includes("relic") || s.includes("crater") || s.includes("ash")) return "ruin";
  if (s.includes("salt") || s.includes("alkali") || s.includes("pan")) return "salt";
  if (s.includes("arid") || s.includes("oil") || s.includes("desert") || s.includes("badland") || s.includes("dune") || s.includes("basin")) return "arid";
  if (s.includes("grass") || s.includes("pasture") || s.includes("steppe") || s.includes("meadow") || s.includes("savanna")) return "grassland";
  if (s.includes("alluv") || s.includes("plain") || s.includes("flood") || s.includes("valley") || s.includes("fertile")) return "alluvial";
  return "alluvial";
}

function normalizeDepositName(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (!s || s === "none" || s === "0") return "none";
  if (s.includes("limestone") || s.includes("stone")) return "limestone";
  if (s.includes("clay")) return "clay";
  if (s.includes("iron")) return "iron";
  if (s.includes("copper")) return "copper";
  if (s.includes("coal")) return "coal";
  if (s.includes("oil") || s.includes("crude") || s.includes("petrol") || s.includes("tar")) return "oil";
  if (s.includes("salt") || s.includes("brine")) return "salt";
  if (s.includes("silica") || s.includes("sand")) return "silica";
  if (s.includes("salvage") || s.includes("ancient") || s.includes("relic")) return "salvage";
  return "none";
}

function normalizeStructureName(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (!s || s === "none" || s === "0") return "none";
  if (s.includes("dirt") || s === "path" || s === "trail") return "dirt_path";
  if (s.includes("paved") || s === "road" || s.includes("highway")) return "paved_road";
  if (s.includes("canal") || s.includes("aqueduct") || s.includes("sluice")) return "canal";
  if (s.includes("bridge")) return "bridge";
  if (s.includes("bakery") || s.includes("bakehouse") || s.includes("oven")) return "bakery";
  if (s.includes("apothecary") || s.includes("clinic") || s.includes("herbal") || s.includes("infirmary")) return "apothecary";
  if (s.includes("foundry") || s.includes("ironworks") || s.includes("blastfurnace")) return "foundry";
  if (s.includes("scribehall") || s.includes("scriptorium") || s.includes("scribe") || s.includes("archivehall")) return "scribe_hall";
  if (s.includes("cartwright") || s.includes("wheelwright") || s.includes("wainwright")) return "cartwright";
  if (s.includes("boiler") || s.includes("steamhouse") || s.includes("steamengine")) return "boiler_house";
  if (s.includes("dynamo") || s.includes("generator") || s.includes("turbine")) return "dynamo";
  if (s.includes("barrack") || s.includes("muster") || s.includes("garrison") || s.includes("armory") || s.includes("fort")) return "barracks";
  if (s.includes("settlementhall") || s.includes("citadel") || s.includes("keep") || s === "hall") return "settlement_hall";
  if (s.includes("house") || s.includes("home") || s.includes("dwelling") || s.includes("hut")) return "house";
  if (s.includes("granary") || s.includes("silo") || s.includes("storehouse")) return "granary";
  if (s.includes("farm")) return "farm_plot";
  if (s.includes("pasture") || s.includes("pen") || s.includes("corral")) return "pasture_pen";
  if (s.includes("mine")) return "mine_shaft";
  if (s.includes("quarry")) return "quarry_pit";
  if (s.includes("sawmill") || s.includes("lumber")) return "sawmill";
  if (s.includes("kiln") || s.includes("smelter") || s.includes("furnace")) return "kiln";
  if (s.includes("workshop") || s.includes("smithy") || s.includes("forge")) return "workshop";
  if (s.includes("bazaar") || s.includes("market")) return "bazaar";
  if (s.includes("well") || s.includes("pump") || s.includes("cistern")) return "well_pump";
  if (s.includes("ruin")) return "ruin_site";
  if (s.includes("derrick") || s.includes("oil")) return "oil_derrick";
  if (s.includes("power") || s.includes("pole") || s.includes("pylon")) return "power_pole";
  return "none";
}

function normalizeVegetationName(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (!s || s === "none" || s === "0") return "none";
  if (s.includes("wildgrass") || s === "grass") return "wild_grass";
  if (s.includes("timber") || s.includes("hardwood") || s.includes("tree") || s.includes("forest")) return "timber";
  if (s.includes("grain") || s.includes("crop") || s.includes("wheat")) return "grain";
  if (s.includes("reed") || s.includes("marsh") || s.includes("rush")) return "reed";
  if (s.includes("mycel") || s.includes("spore")) return "mycelia";
  if (s.includes("hemp") || s.includes("fiber")) return "hemp";
  if (s.includes("orchard") || s.includes("fruit")) return "orchard";
  return "none";
}

function normalizeHerdSpecies(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (s.includes("ox") || s.includes("cattle") || s.includes("draft")) return "oxen";
  if (s.includes("goat") || s.includes("wool") || s.includes("sheep")) return "goats";
  if (s.includes("fowl") || s.includes("bird") || s.includes("duck") || s.includes("marsh")) return "waterfowl";
  return "oxen";
}

function personRoleColor(role) {
  const k = String(role || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (PERSON_ROLE_COLORS[k]) return PERSON_ROLE_COLORS[k];
  if (k.includes("water")) return "#48d1e8";
  if (k.includes("stone") || k.includes("build")) return "#d47a44";
  if (k.includes("mine")) return "#e88948";
  if (k.includes("bak") || k.includes("trad") || k.includes("merch")) return "#f2e2bc";
  if (k.includes("heal")) return "#3ee888";
  if (k.includes("scrib")) return "#b47cf0";
  if (k.includes("guard") || k.includes("sold")) return "#6fa4eb";
  if (k.includes("eld")) return "#f2c649";
  if (k.includes("herd") || k.includes("shep")) return "#c9b468";
  if (k.includes("farm")) return "#a8b848";
  return "#e09a3e";
}

function carryingBundleMeta(carrying) {
  if (!carrying) return null;
  const s = String(carrying).toLowerCase().trim();
  if (!s || s === "none" || s === "nothing") return null;
  if (s.includes("grain") || s.includes("wheat") || s.includes("crop")) return { fill: "#f7cf45", hi: "#fff2a8" };
  if (s.includes("bread") || s.includes("loaf") || s.includes("food") || s.includes("flour")) return { fill: "#e0a96d", hi: "#f7dcaf" };
  if (s.includes("timber") || s.includes("wood") || s.includes("log") || s.includes("lumber")) return { fill: "#a86434", hi: "#d4925e" };
  if (s.includes("iron") || s.includes("ingot") || s.includes("ore") || s.includes("copper")) return { fill: "#e87842", hi: "#b6bcc6" };
  if (s.includes("stone") || s.includes("clay") || s.includes("brick") || s.includes("limestone")) return { fill: "#8b96a3", hi: "#c8d0da" };
  if (s.includes("herbal") || s.includes("tonic") || s.includes("herb") || s.includes("medicine")) return { fill: "#38e388", hi: "#a8ffd2" };
  if (s.includes("tool")) return { fill: "#52d8e8", hi: "#b8f6ff" };
  if (s.includes("oil") || s.includes("coal") || s.includes("tar")) return { fill: "#864ce0", hi: "#caa8ff" };
  if (s.includes("scroll") || s.includes("parchment") || s.includes("codex") || s.includes("book")) return { fill: "#efe1b8", hi: "#fff9e2" };
  if (s.includes("water") || s.includes("jar") || s.includes("jug")) return { fill: "#54e8f5", hi: "#c4fbff" };
  if (s.includes("salvage") || s.includes("relic")) return { fill: "#f2c649", hi: "#fff0b2" };
  return { fill: "#f0c451", hi: "#fff0b2" };
}

function tradeCommodityMeta(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9_]+/g, "");
  if (s === "salvage_alloy" || s.includes("salvage")) {
    return { fill: "#5cf2e8", hi: "#ffe66d", accent: "#ffe66d", short: "Alloy", dual: true };
  }
  if (s === "copper_ore" || s === "copper_wire" || s.includes("copper")) {
    return { fill: "#3ce0c2", hi: "#e0874a", accent: "#7ffae2", short: s.includes("wire") ? "Cu Wire" : "Copper", dual: true };
  }
  if (s === "coal" || s.includes("coal")) {
    return { fill: "#464a52", hi: "#f09b46", accent: "#c79a6b", short: "Coal", dual: false };
  }
  if (s === "crude_oil" || s === "refined_fuel" || s.includes("oil") || s.includes("fuel")) {
    return { fill: "#2e2438", hi: "#f5a623", accent: "#ffbe4d", short: s.includes("fuel") ? "Fuel" : "Oil", dual: true };
  }
  if (s === "iron_ore" || s === "iron_ingot" || s.includes("iron") || s.includes("steel")) {
    return { fill: "#c9663c", hi: "#b8c6d8", accent: "#e88b5a", short: s.includes("ingot") ? "Iron" : "Fe Ore", dual: true };
  }
  if (s === "grain" || s === "bread" || s.includes("grain") || s.includes("bread") || s.includes("wheat") || s.includes("food")) {
    return { fill: "#f0c451", hi: "#fff2a8", accent: "#ffe382", short: s.includes("bread") ? "Bread" : "Grain", dual: false };
  }
  if (s === "timber" || s.includes("timber") || s.includes("wood") || s.includes("lumber")) {
    return { fill: "#a86434", hi: "#d9965c", accent: "#cc8349", short: "Timber", dual: false };
  }
  if (s.includes("tool")) {
    return { fill: "#52d8e8", hi: "#c8fbff", accent: "#7ef0ff", short: "Tools", dual: false };
  }
  if (s.includes("stone") || s.includes("lime") || s.includes("clay") || s.includes("brick")) {
    return { fill: "#aba394", hi: "#e6decb", accent: "#cfc7b8", short: "Stone", dual: false };
  }
  if (s.includes("salt")) {
    return { fill: "#e6dec4", hi: "#ffffff", accent: "#f2ecda", short: "Salt", dual: false };
  }
  if (s.includes("water")) {
    return { fill: "#48d1e8", hi: "#c4fbff", accent: "#78e6f7", short: "Water", dual: false };
  }
  if (s.includes("herb") || s.includes("med") || s.includes("tonic")) {
    return { fill: "#3ee888", hi: "#b0ffd4", accent: "#6df2a7", short: "Herbs", dual: false };
  }
  return { fill: "#e8b84c", hi: "#fff0b2", accent: "#f5d073", short: "Cargo", dual: false };
}

function personActivityGlyph(p) {
  if (!p) return null;
  const act = String(p.activity_label || "").toLowerCase();
  const fsm = String(p.fsm_state || "").toLowerCase();
  const title = String(p.emergent_title || p.role || "").toLowerCase();
  const carry = String(p.carrying || "").toLowerCase();

  // Quiet idle/sleeping citizens show no busy activity pip unless they have an active work label
  const isResting = !act && (fsm.includes("idle") || fsm.includes("sleep") || fsm.includes("rest"));
  if (isResting) return null;
  if (act && (act.includes("sleep") || act.includes("resting at home") || act.includes("idling"))) return null;

  const text = `${act} ${fsm} ${title} ${carry}`;
  if (/\b(bak|bread|oven|loaf|flour)/.test(text)) return "🍞";
  if (/\b(smelt|foundry|furnace|kiln|molten|forge|blast)/.test(text)) return "🔥";
  if (/\b(apothecar|heal|herb|tonic|clinic|remedy|brew|treat|medic)/.test(text)) return "🧪";
  if (/\b(scrib|scroll|writ|scriptorium|archiv|codex|ink|copi)/.test(text)) return "📜";
  if (/\b(farm|grain|crop|harvest|plow|sow|herd|pasture|orchard)/.test(text)) return "🌾";
  if (/\b(water|well|canal|sluice|pump|irrigat|cistern)/.test(text)) return "💧";
  if (/\b(market|bazaar|trade|shop|buy|sell|vend|merchant|barter|caravan)/.test(text)) return "🛒";
  if (/\b(work|craft|mine|quarry|saw|timber|wood|build|stone|tool|repair|haul|commut|smith|iron)/.test(text)) return "⚒";
  if (act || (fsm && !fsm.includes("idle") && !fsm.includes("rest"))) return "⚒";
  return null;
}

function fmtCompact(n) {
  const v = Number(n ?? 0);
  if (!Number.isFinite(v)) return "0";
  if (Math.abs(v) >= 1000) return `${(v / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  return String(Math.round(v));
}

function isRoadLike(st) {
  return st === "dirt_path" || st === "paved_road" || st === "bridge" || st === "settlement_hall" || st === "bazaar";
}

function isAnimatedBuilding(st) {
  return (
    st === "kiln" ||
    st === "workshop" ||
    st === "oil_derrick" ||
    st === "mine_shaft" ||
    st === "bakery" ||
    st === "foundry" ||
    st === "boiler_house" ||
    st === "dynamo"
  );
}

export class ContiguousWorldViewport {
  constructor(canvas, opts = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d", { alpha: false });
    this.opts = opts;

    this.getApiHeaders = opts.getApiHeaders || (() => ({}));
    this.getActorColor = opts.getActorColor || ((actorId) => getFactionHeraldry(actorId).primary);
    this.onSelectRegion = opts.onSelectRegion || (() => {});
    this.onSelectCitizen = opts.onSelectCitizen || (() => {});
    this.onSelectWorkplace = opts.onSelectWorkplace || (() => {});
    this.onSelectFeature = opts.onSelectFeature || (() => {});
    this.onHover = opts.onHover || (() => {});
    this.onCameraChange = opts.onCameraChange || (() => {});

    this.viewW = 900;
    this.viewH = 640;
    this.dpr = window.devicePixelRatio || 1;

    // Camera state in world-isometric pixels; center of 256×256 diamond is (0, 1536)
    this.cam = {
      camX: 0,
      camY: WORLD_W * HALF_H,
      zoom: 0.22,
      targetCamX: 0,
      targetCamY: WORLD_W * HALF_H,
      targetZoom: 0.22,
    };

    this.overview = null;
    this.worldState = null;
    this.overlay = "none"; // "none" | "geology" | "ecology" | "power" | "topo"
    this.bordersOverlay = true;
    this.riverOverlay = false;
    this.selectedRegionId = null;
    this.selectedPersonId = null;
    this.selectedWorkplaceId = null;
    this.selectedActorId = null;
    this.selectedFeature = null;

    // Dynamic enum tables learned from overview settlements/seams/herds
    this.biomeCodeMap = new Map(DEFAULT_BIOME_CODES.map((k, i) => [i, k]));
    this.depositCodeMap = new Map(DEFAULT_DEPOSIT_CODES.map((k, i) => [i, k]));
    this.herdCodeMap = new Map(DEFAULT_HERD_CODES.map((k, i) => [i, k]));

    // Pre-rendered Tier 1 Continent offscreen canvas & 4-corner sloped vertex heightfield
    this._continentCanvas = null;
    this._continentOriginX = 0;
    this._continentOriginY = 0;
    this._continentStep = 4;
    this._continentDirty = true;
    this._lastOverviewTick = -1;
    this._ovVertexElev = null;
    this._ovGridW = 64;
    this._ovGridH = 64;
    this._topoPeaks = [];

    // Tier 2 Chunk LRU cache (max 64 entries)
    this.chunkCache = new Map(); // "cx,cy" -> { cx, cy, tick, overlay, data, canvas, animatedTiles, riverTiles, lastUsed }
    this._lruSeq = 0;
    this._chunkFetchTimer = null;
    this._chunkInFlight = false;
    this._chunkPendingBox = null;
    this._chunkAbort = null;
    this._lastFetchedBoxKey = "";
    this._lastFetchedTick = -1;

    // Live Tier 2/3 dynamic entities
    this.visiblePeople = [];
    this.chunkHerds = [];
    this.chunkWorkplaces = [];
    this.powerLinks = [];
    this._overviewPowerLinks = [];
    this._chunkPowerLinks = [];
    this.cartRegions = new Set();
    this._overviewCartRegions = new Set();
    this._chunkCartRegions = new Set();
    this.worldLevies = [];
    this.worldSupplyTrains = [];
    this.worldSkirmishes = [];
    this._overviewLevies = [];
    this._overviewSupplyTrains = [];
    this._overviewSkirmishes = [];
    this._chunkLevies = [];
    this._chunkSupplyTrains = [];
    this._chunkSkirmishes = [];
    this._overviewConflictTick = -1;
    this._chunkConflictTick = -1;
    this.worldScouts = [];
    this.worldFirstContacts = [];
    this._overviewScouts = [];
    this._overviewFirstContacts = [];
    this._chunkScouts = [];
    this._chunkFirstContacts = [];
    this._overviewExploreTick = -1;
    this._chunkExploreTick = -1;
    this.worldTradeConvoys = [];
    this._overviewTradeConvoys = [];
    this._chunkTradeConvoys = [];
    this._overviewTradeTick = -1;
    this._chunkTradeTick = -1;
    this._personInterp = new Map(); // personId -> { x, y, dx, dy }

    // Fly-to golden reticle
    this._reticle = null;

    // Hover & screen-space hit targets populated each frame
    this.hoverWorld = { x: 128, y: 128, valid: false };
    this.hoverHit = null;
    this._hitPeople = [];
    this._hitWorkplaces = [];
    this._hitSettlements = [];
    this._hitSeams = [];
    this._hitHerds = [];
    this._hitLevies = [];
    this._hitSupplyTrains = [];
    this._hitTradeConvoys = [];
    this._hitSkirmishes = [];
    this._hitScouts = [];
    this._hitFirstContacts = [];
    this._hitBorderDisputes = [];
    this._hitPioneers = [];

    // Pointer / drag / touch pinch state
    this._dragging = false;
    this._dragStartX = 0;
    this._dragStartY = 0;
    this._dragLastX = 0;
    this._dragLastY = 0;
    this._dragDist = 0;
    this._activeTouches = new Map();
    this._pinchLastDist = 0;
    this._pinchLastCenter = null;

    // Animation loop state
    this._rafId = null;
    this._running = false;
    this._lastFrameMs = 0;
    this._lastHudEmitMs = 0;
    this._hasInitializedCamera = false;

    this._bindEvents();
    this.resize();
    if (typeof window !== "undefined") {
      window.WorldMapRenderer = this;
    }
  }

  // ---------------------------------------------------------------------------
  // Coordinate Projection
  // ---------------------------------------------------------------------------
  worldToIso(wx, wy, elevNorm = 0) {
    return {
      x: (wx - wy) * HALF_W,
      y: (wx + wy) * HALF_H - elevNorm * ELEV_SCALE,
    };
  }

  isoToWorld(ix, iy, elevNorm = 0) {
    const a = ix / HALF_W;
    const b = (iy + elevNorm * ELEV_SCALE) / HALF_H;
    return {
      x: (a + b) * 0.5,
      y: (b - a) * 0.5,
    };
  }

  worldToScreen(wx, wy, elevNorm = 0) {
    const iso = this.worldToIso(wx, wy, elevNorm);
    return {
      x: (iso.x - this.cam.camX) * this.cam.zoom + this.viewW * 0.5,
      y: (iso.y - this.cam.camY) * this.cam.zoom + this.viewH * 0.5,
    };
  }

  screenToWorld(sx, sy) {
    const ix = (sx - this.viewW * 0.5) / this.cam.zoom + this.cam.camX;
    const iy = (sy - this.viewH * 0.5) / this.cam.zoom + this.cam.camY;
    if (!this.overview) return this.isoToWorld(ix, iy, 0);

    // Front-to-back heightfield ray-march along constant (wx - wy) so elevated peaks hit-test cleanly
    const steps = 28;
    const hMax = 1.05;
    let prevH = hMax;
    let prevDiff = -1;
    for (let i = 0; i <= steps; i++) {
      const h = hMax * (1 - i / steps);
      const w = this.isoToWorld(ix, iy, h);
      if (w.x >= 0 && w.y >= 0 && w.x < WORLD_W && w.y < WORLD_H) {
        const surf = this._sampleElevation(w.x, w.y);
        const diff = surf - h;
        if (diff >= 0) {
          if (prevDiff >= 0) return w;
          let lo = h;
          let hi = prevH;
          for (let k = 0; k < 4; k++) {
            const mid = (lo + hi) * 0.5;
            const wm = this.isoToWorld(ix, iy, mid);
            const sm =
              wm.x >= 0 && wm.y >= 0 && wm.x < WORLD_W && wm.y < WORLD_H
                ? this._sampleElevation(wm.x, wm.y)
                : 0;
            if (sm >= mid) lo = mid;
            else hi = mid;
          }
          return this.isoToWorld(ix, iy, (lo + hi) * 0.5);
        }
        prevDiff = diff;
      }
      prevH = h;
    }
    return this.isoToWorld(ix, iy, 0);
  }

  computeFitZoom() {
    const diamondW = WORLD_W * TILE_W; // 6144
    const diamondH = WORLD_H * TILE_H + Math.ceil(ELEV_SCALE) + 120;
    const zW = (this.viewW * 0.94) / diamondW;
    const zH = (this.viewH * 0.90) / diamondH;
    return clamp(Math.min(zW, zH), MIN_ZOOM, 0.44);
  }

  getTier(z = this.cam.zoom) {
    if (z >= TIER3_ZOOM) return 3;
    if (z >= TIER2_ZOOM) return 2;
    return 1;
  }

  // ---------------------------------------------------------------------------
  // Public API
  // ---------------------------------------------------------------------------
  setOverview(overview, worldState = null) {
    if (worldState) {
      this.worldState = worldState;
      if (Array.isArray(worldState.actors)) {
        registerWorldActors(worldState.actors);
      }
    }
    if (!overview) return;

    const prevTick = this._lastOverviewTick;
    this.overview = overview;
    this._learnCodesFromOverview(overview);
    if (Array.isArray(overview.power_links)) {
      this._overviewPowerLinks = overview.power_links;
    }
    if (Array.isArray(overview.cart_regions)) {
      this._overviewCartRegions = new Set(
        overview.cart_regions.map((id) => Number(id)).filter((id) => Number.isFinite(id))
      );
    }
    this._syncTechWorldData();

    const newTick = Number(overview.tick ?? 0);
    let conflictUpdated = false;
    if (Array.isArray(overview.levies)) {
      this._overviewLevies = overview.levies;
      conflictUpdated = true;
    }
    if (Array.isArray(overview.supply_trains)) {
      this._overviewSupplyTrains = overview.supply_trains;
      conflictUpdated = true;
    }
    if (Array.isArray(overview.skirmishes)) {
      this._overviewSkirmishes = overview.skirmishes;
      conflictUpdated = true;
    }
    if (conflictUpdated) {
      this._overviewConflictTick = newTick;
      this._syncConflictWorldData();
    }

    let exploreUpdated = false;
    if (Array.isArray(overview.scouts)) {
      this._overviewScouts = overview.scouts;
      exploreUpdated = true;
    }
    if (Array.isArray(overview.first_contacts)) {
      this._overviewFirstContacts = overview.first_contacts;
      exploreUpdated = true;
    }
    if (exploreUpdated) {
      this._overviewExploreTick = newTick;
      this._syncExplorationWorldData();
    }

    if (Array.isArray(overview.trade_convoys)) {
      this._overviewTradeConvoys = overview.trade_convoys;
      this._overviewTradeTick = newTick;
      this._syncTradeConvoysData();
    }

    if (newTick !== prevTick || !this._continentCanvas) {
      this._lastOverviewTick = newTick;
      this._continentDirty = true;
      // Trigger gentle background refresh of visible chunks when simulation advances
      if (this.cam.zoom >= TIER2_ZOOM - 0.04) {
        this._scheduleChunkFetch(160, true);
      }
    }
    this._rebuildContinentCanvasIfNeeded();
  }

  setSelectedRegion(regionId) {
    this.selectedRegionId = regionId ?? null;
  }

  setSelectedPerson(personId) {
    this.selectedPersonId = personId ?? null;
  }

  setSelectedWorkplace(workplaceId) {
    this.selectedWorkplaceId = workplaceId ?? null;
  }

  setSelectedActor(actorId) {
    this.selectedActorId = actorId ?? null;
    this._continentDirty = true;
  }

  setOverlay(mode) {
    const next = mode === "geology" || mode === "ecology" || mode === "power" || mode === "topo" ? mode : "none";
    if (this.overlay === next) return this.overlay;
    this.overlay = next;
    this._continentDirty = true;
    // Mark cached chunk canvases dirty so they re-render locally without network refetch
    for (const entry of this.chunkCache.values()) {
      entry.canvas = null;
    }
    this._emitCameraChange(true);
    return this.overlay;
  }

  _normalizePowerLink(raw) {
    if (!raw) return null;
    if (Array.isArray(raw) && raw.length >= 4) {
      const x0 = Number(raw[0]);
      const y0 = Number(raw[1]);
      const x1 = Number(raw[2]);
      const y1 = Number(raw[3]);
      if (Number.isFinite(x0) && Number.isFinite(y0) && Number.isFinite(x1) && Number.isFinite(y1)) {
        return [x0, y0, x1, y1];
      }
      return null;
    }
    if (typeof raw === "object") {
      const x0 = Number(raw.x0 ?? raw.from_x);
      const y0 = Number(raw.y0 ?? raw.from_y);
      const x1 = Number(raw.x1 ?? raw.to_x);
      const y1 = Number(raw.y1 ?? raw.to_y);
      if (Number.isFinite(x0) && Number.isFinite(y0) && Number.isFinite(x1) && Number.isFinite(y1)) {
        return [x0, y0, x1, y1];
      }
    }
    return null;
  }

  _syncTechWorldData() {
    const mergedLinks = [];
    const seen = new Set();
    const pushLink = (raw) => {
      const lk = this._normalizePowerLink(raw);
      if (!lk) return;
      const keyA = `${lk[0]},${lk[1]}->${lk[2]},${lk[3]}`;
      const keyB = `${lk[2]},${lk[3]}->${lk[0]},${lk[1]}`;
      if (seen.has(keyA) || seen.has(keyB)) return;
      seen.add(keyA);
      mergedLinks.push(lk);
    };
    for (const raw of this._overviewPowerLinks || []) pushLink(raw);
    for (const raw of this._chunkPowerLinks || []) pushLink(raw);
    this.powerLinks = mergedLinks;

    const mergedCarts = new Set();
    for (const id of this._overviewCartRegions || []) mergedCarts.add(id);
    for (const id of this._chunkCartRegions || []) mergedCarts.add(id);
    this.cartRegions = mergedCarts;
  }

  setConflictData(conflict) {
    if (!conflict || typeof conflict !== "object") return;
    const tick = Number(conflict.tick ?? this._lastOverviewTick ?? 0);
    if (tick >= this._overviewConflictTick) {
      if (Array.isArray(conflict.levies)) this._overviewLevies = conflict.levies;
      if (Array.isArray(conflict.supply_trains)) this._overviewSupplyTrains = conflict.supply_trains;
      if (Array.isArray(conflict.skirmishes)) this._overviewSkirmishes = conflict.skirmishes;
      this._overviewConflictTick = tick;
      this._syncConflictWorldData();
    }
  }

  _syncConflictWorldData() {
    const mergeById = (ovList, chList) => {
      const map = new Map();
      for (const item of ovList || []) {
        if (!item) continue;
        const key = item.id != null ? String(item.id) : `${item.x},${item.y},${item.tick ?? ""}`;
        map.set(key, item);
      }
      if (this._chunkConflictTick >= this._overviewConflictTick || !map.size) {
        for (const item of chList || []) {
          if (!item) continue;
          const key = item.id != null ? String(item.id) : `${item.x},${item.y},${item.tick ?? ""}`;
          const prev = map.get(key);
          map.set(key, prev ? { ...prev, ...item } : item);
        }
      }
      return [...map.values()];
    };

    this.worldLevies = mergeById(this._overviewLevies, this._chunkLevies);
    this.worldSupplyTrains = mergeById(this._overviewSupplyTrains, this._chunkSupplyTrains);
    this.worldSkirmishes = mergeById(this._overviewSkirmishes, this._chunkSkirmishes);
  }

  _syncExplorationWorldData() {
    const mergeEntries = (ovList, chList, keyFn) => {
      const map = new Map();
      for (const item of ovList || []) {
        if (!item) continue;
        map.set(keyFn(item), item);
      }
      if (this._chunkExploreTick >= this._overviewExploreTick || !map.size) {
        for (const item of chList || []) {
          if (!item) continue;
          const key = keyFn(item);
          const prev = map.get(key);
          map.set(key, prev ? { ...prev, ...item } : item);
        }
      }
      return [...map.values()];
    };

    this.worldScouts = mergeEntries(
      this._overviewScouts,
      this._chunkScouts,
      (sc) => (sc.id != null ? String(sc.id) : `${sc.actor_id ?? ""},${sc.x},${sc.y}`)
    );
    this.worldFirstContacts = mergeEntries(
      this._overviewFirstContacts,
      this._chunkFirstContacts,
      (fc) => {
        const a = Math.min(Number(fc.actor_a ?? 0), Number(fc.actor_b ?? 0));
        const b = Math.max(Number(fc.actor_a ?? 0), Number(fc.actor_b ?? 0));
        return `${a}:${b}:${fc.tick ?? ""}:${fc.x ?? ""},${fc.y ?? ""}`;
      }
    );
  }

  setEconomyData(economy) {
    if (!economy || typeof economy !== "object") return;
    if (!Array.isArray(economy.convoys)) return;
    const tick = Number(economy.tick ?? this._lastOverviewTick ?? 0);
    if (tick >= this._overviewTradeTick) {
      this._overviewTradeConvoys = economy.convoys;
      this._overviewTradeTick = tick;
      this._syncTradeConvoysData();
    }
  }

  _syncTradeConvoysData() {
    const keyFn = (cv) =>
      cv.id != null
        ? String(cv.id)
        : `${cv.seller_actor_id ?? ""}:${cv.commodity ?? ""}:${cv.x ?? ""},${cv.y ?? ""}`;
    const map = new Map();
    for (const item of this._overviewTradeConvoys || []) {
      if (!item) continue;
      map.set(keyFn(item), item);
    }
    if (this._chunkTradeTick >= this._overviewTradeTick || !map.size) {
      for (const item of this._chunkTradeConvoys || []) {
        if (!item) continue;
        const key = keyFn(item);
        const prev = map.get(key);
        map.set(key, prev ? { ...prev, ...item } : item);
      }
    }
    this.worldTradeConvoys = [...map.values()];
  }

  toggleOverlay(mode) {
    if (mode === "borders") return this.toggleBordersOverlay();
    if (mode === "river" || mode === "rivers") return this.toggleRiverOverlay();
    return this.setOverlay(this.overlay === mode ? "none" : mode);
  }

  toggleBordersOverlay(force) {
    this.bordersOverlay = typeof force === "boolean" ? force : !this.bordersOverlay;
    this._emitCameraChange(true);
    return this.bordersOverlay;
  }

  toggleRiverOverlay(force) {
    this.riverOverlay = typeof force === "boolean" ? force : !this.riverOverlay;
    this._emitCameraChange(true);
    return this.riverOverlay;
  }

  flyTo(worldX, worldY, zoom = 1.35, highlightLabel = "") {
    const wx = clamp(Number(worldX) || 128, 0, WORLD_W - 1);
    const wy = clamp(Number(worldY) || 128, 0, WORLD_H - 1);
    const elev = this._sampleElevation(wx, wy);
    const iso = this.worldToIso(wx, wy, elev);

    this.cam.targetCamX = iso.x;
    this.cam.targetCamY = iso.y;
    this.cam.targetZoom = clamp(Number(zoom) || 1.35, MIN_ZOOM, MAX_ZOOM);

    this._reticle = {
      wx,
      wy,
      label: String(highlightLabel || "").trim(),
      startedAt: performance.now(),
      durationMs: 6500,
    };

    if (this.cam.targetZoom >= TIER2_ZOOM - 0.05) {
      this._fetchChunksAround(wx, wy, this.cam.targetZoom);
    }
    this._emitCameraChange(true);
  }

  zoomBy(factor, anchorX = this.viewW * 0.5, anchorY = this.viewH * 0.5) {
    const nextZoom = clamp(this.cam.targetZoom * factor, MIN_ZOOM, MAX_ZOOM);
    if (Math.abs(nextZoom - this.cam.targetZoom) < 1e-4) return;

    // Anchor zoom on screen coordinate using target camera state
    const ix = (anchorX - this.viewW * 0.5) / this.cam.targetZoom + this.cam.targetCamX;
    const iy = (anchorY - this.viewH * 0.5) / this.cam.targetZoom + this.cam.targetCamY;

    this.cam.targetZoom = nextZoom;
    this.cam.targetCamX = clamp(ix - (anchorX - this.viewW * 0.5) / nextZoom, -3400, 3400);
    this.cam.targetCamY = clamp(iy - (anchorY - this.viewH * 0.5) / nextZoom, -340, 3480);

    if (nextZoom >= TIER2_ZOOM - 0.05) {
      this._scheduleChunkFetch(95, false);
    }
    this._emitCameraChange(true);
  }

  resetCamera(animate = true) {
    const fitZ = this.computeFitZoom();
    const cx = 0;
    const cy = WORLD_W * HALF_H - ELEV_SCALE * 0.22;
    this.cam.targetCamX = cx;
    this.cam.targetCamY = cy;
    this.cam.targetZoom = fitZ;
    if (!animate) {
      this.cam.camX = cx;
      this.cam.camY = cy;
      this.cam.zoom = fitZ;
    }
    this._reticle = null;
    this._emitCameraChange(true);
  }

  resize() {
    if (!this.canvas) return;
    const rect = this.canvas.getBoundingClientRect();
    if (rect.width < 16 || rect.height < 16) return;
    this.dpr = window.devicePixelRatio || 1;
    this.viewW = Math.floor(rect.width);
    this.viewH = Math.floor(rect.height);
    const backingW = Math.floor(this.viewW * this.dpr);
    const backingH = Math.floor(this.viewH * this.dpr);
    if (this.canvas.width !== backingW || this.canvas.height !== backingH) {
      this.canvas.width = backingW;
      this.canvas.height = backingH;
    }
    if (!this._hasInitializedCamera) {
      this._hasInitializedCamera = true;
      this.resetCamera(false);
    }
  }

  start() {
    if (this._running) return;
    this._running = true;
    this._lastFrameMs = performance.now();
    const loop = (now) => {
      if (!this._running) return;
      this._tickAndDraw(now);
      this._rafId = requestAnimationFrame(loop);
    };
    this._rafId = requestAnimationFrame(loop);
  }

  stop() {
    this._running = false;
    if (this._rafId != null) {
      cancelAnimationFrame(this._rafId);
      this._rafId = null;
    }
  }

  destroy() {
    this.stop();
    if (this._chunkFetchTimer) {
      clearTimeout(this._chunkFetchTimer);
      this._chunkFetchTimer = null;
    }
    if (this._chunkAbort) {
      this._chunkAbort.abort();
      this._chunkAbort = null;
    }
    this._unbindEvents();
    if (typeof window !== "undefined" && window.WorldMapRenderer === this) {
      delete window.WorldMapRenderer;
    }
  }

  // ---------------------------------------------------------------------------
  // Enum Decoding & Elevation Sampling
  // ---------------------------------------------------------------------------
  _learnCodesFromOverview(ov) {
    if (Array.isArray(ov.settlements)) {
      for (const s of ov.settlements) {
        if (s && s.biome != null && s.biome_name && typeof s.biome === "number") {
          this.biomeCodeMap.set(s.biome, normalizeBiomeName(s.biome_name));
        }
      }
    }
    if (Array.isArray(ov.seams)) {
      for (const sm of ov.seams) {
        if (sm && sm.kind != null && sm.kind_name && typeof sm.kind === "number") {
          this.depositCodeMap.set(sm.kind, normalizeDepositName(sm.kind_name));
        }
      }
    }
    if (Array.isArray(ov.herds)) {
      for (const h of ov.herds) {
        if (h && h.species != null && h.species_name && typeof h.species === "number") {
          this.herdCodeMap.set(h.species, normalizeHerdSpecies(h.species_name));
        }
      }
    }
  }

  _decodeBiome(raw) {
    if (typeof raw === "number") {
      return this.biomeCodeMap.get(raw) || DEFAULT_BIOME_CODES[raw] || "alluvial";
    }
    return normalizeBiomeName(raw);
  }

  _decodeDeposit(raw) {
    if (typeof raw === "number") {
      return this.depositCodeMap.get(raw) || DEFAULT_DEPOSIT_CODES[raw] || "none";
    }
    return normalizeDepositName(raw);
  }

  _decodeStructure(raw) {
    if (typeof raw === "number") {
      return DEFAULT_STRUCTURE_CODES[raw] || "none";
    }
    return normalizeStructureName(raw);
  }

  _decodeVegetation(raw) {
    if (typeof raw === "number") {
      return DEFAULT_VEGETATION_CODES[raw] || "none";
    }
    return normalizeVegetationName(raw);
  }

  _decodeHerdSpecies(raw, speciesName) {
    if (speciesName) return normalizeHerdSpecies(speciesName);
    if (typeof raw === "number") {
      return this.herdCodeMap.get(raw) || DEFAULT_HERD_CODES[raw] || "oxen";
    }
    return normalizeHerdSpecies(raw);
  }

  _sampleOverviewSurfaceElev(wx, wy) {
    const ov = this.overview;
    if (!ov) return 0.25;
    const gw = this._ovGridW || ov.grid_w || 64;
    const gh = this._ovGridH || ov.grid_h || 64;
    const step = this._continentStep || ov.step || 4;
    const vGrid = this._ovVertexElev;
    if (vGrid && vGrid.length === (gw + 1) * (gh + 1)) {
      const gxF = clamp(wx / step, 0, gw - 1e-4);
      const gyF = clamp(wy / step, 0, gh - 1e-4);
      const gx = Math.floor(gxF);
      const gy = Math.floor(gyF);
      const fx = gxF - gx;
      const fy = gyF - gy;
      const stride = gw + 1;
      const hN = vGrid[gy * stride + gx];
      const hE = vGrid[gy * stride + gx + 1];
      const hS = vGrid[(gy + 1) * stride + gx + 1];
      const hW = vGrid[(gy + 1) * stride + gx];
      return fx >= fy
        ? hN + fx * (hE - hN) + fy * (hS - hE)
        : hN + fy * (hW - hN) + fx * (hS - hW);
    }
    if (Array.isArray(ov.elevation)) {
      const ix = clamp(Math.floor(wx), 0, WORLD_W - 1);
      const iy = clamp(Math.floor(wy), 0, WORLD_H - 1);
      const gx = clamp(Math.floor(ix / step), 0, gw - 1);
      const gy = clamp(Math.floor(iy / step), 0, gh - 1);
      const scale = this._ovElevScale ?? detectArrayScale(ov.elevation);
      const raw = clamp(Number(ov.elevation[gy * gw + gx] ?? 0) * scale, 0, 1);
      const isRiv = Array.isArray(ov.biome) && this._decodeBiome(ov.biome[gy * gw + gx]) === "river";
      return isRiv ? raw * 0.55 : raw;
    }
    return 0.25;
  }

  _sampleElevation(wx, wy) {
    const ix = clamp(Math.floor(wx), 0, WORLD_W - 1);
    const iy = clamp(Math.floor(wy), 0, WORLD_H - 1);
    if (this.cam.zoom >= TIER2_ZOOM) {
      const cx = Math.floor(ix / CHUNK_SIZE);
      const cy = Math.floor(iy / CHUNK_SIZE);
      const entry = this.chunkCache.get(`${cx},${cy}`);
      if (entry && entry.data && Array.isArray(entry.data.elevation)) {
        const lx = ix - cx * CHUNK_SIZE;
        const ly = iy - cy * CHUNK_SIZE;
        const idx = ly * CHUNK_SIZE + lx;
        const scale = entry.elevScale ?? detectArrayScale(entry.data.elevation);
        const raw = clamp(Number(entry.data.elevation[idx] ?? 0) * scale, 0, 1);
        const isRiv = this._decodeBiome(entry.data.biome?.[idx]) === "river";
        return isRiv ? raw * 0.55 : raw;
      }
    }
    return this._sampleOverviewSurfaceElev(wx, wy);
  }

  _inspectTileAt(wx, wy) {
    const ix = Math.floor(wx);
    const iy = Math.floor(wy);
    if (ix < 0 || iy < 0 || ix >= WORLD_W || iy >= WORLD_H) return null;

    const cx = Math.floor(ix / CHUNK_SIZE);
    const cy = Math.floor(iy / CHUNK_SIZE);
    const entry = this.chunkCache.get(`${cx},${cy}`);
    if (entry && entry.data) {
      const lx = ix - cx * CHUNK_SIZE;
      const ly = iy - cy * CHUNK_SIZE;
      const idx = ly * CHUNK_SIZE + lx;
      const d = entry.data;
      const waterNorm = Number(d.water?.[idx] ?? 0) * (entry.waterScale ?? 1 / 255);
      const biomeKey = this._decodeBiome(d.biome?.[idx]);
      const depKey = this._decodeDeposit(d.deposit_kind?.[idx]);
      const structKey = this._decodeStructure(d.structure?.[idx]);
      const vegKey = this._decodeVegetation(d.vegetation?.[idx]);
      const elev = Number(d.elevation?.[idx] ?? 0) * (entry.elevScale ?? 1 / 255);
      const fert = Number(d.fertility?.[idx] ?? 0) * (entry.fertScale ?? 1 / 255);
      const sal = Number(d.salinity?.[idx] ?? 0) * (entry.salScale ?? 1 / 255);
      const owner = d.owner_actor?.[idx] ?? null;
      return {
        x: ix,
        y: iy,
        biome: BIOME_PALETTES[biomeKey]?.name || biomeKey,
        deposit: depKey !== "none" ? (DEPOSIT_META[depKey]?.name || depKey) : null,
        structure: structKey !== "none" ? structKey.replaceAll("_", " ") : null,
        vegetation: vegKey !== "none" ? vegKey : null,
        elevation: elev,
        fertility: fert,
        salinity: sal,
        ownerActor: owner && owner > 0 ? owner : null,
      };
    }

    const ov = this.overview;
    if (ov && Array.isArray(ov.biome)) {
      const gw = ov.grid_w || 64;
      const gh = ov.grid_h || 64;
      const step = ov.step || 4;
      const gx = clamp(Math.floor(ix / step), 0, gw - 1);
      const gy = clamp(Math.floor(iy / step), 0, gh - 1);
      const idx = gy * gw + gx;
      const waterNorm = Number(ov.water?.[idx] ?? 0) * (this._ovWaterScale ?? 1 / 255);
      const biomeKey = this._decodeBiome(ov.biome[idx]);
      const depKey = this._decodeDeposit(ov.deposit_kind?.[idx]);
      const structKey = this._decodeStructure(ov.structure?.[idx]);
      const elev = Number(ov.elevation?.[idx] ?? 0) * (this._ovElevScale ?? 1 / 255);
      const owner = ov.owner_actor?.[idx] ?? null;
      return {
        x: ix,
        y: iy,
        biome: BIOME_PALETTES[biomeKey]?.name || biomeKey,
        deposit: depKey !== "none" ? (DEPOSIT_META[depKey]?.name || depKey) : null,
        structure: structKey !== "none" ? structKey.replaceAll("_", " ") : null,
        vegetation: null,
        elevation: elev,
        ownerActor: owner && owner > 0 ? owner : null,
      };
    }
    return { x: ix, y: iy, biome: "Uncharted Basin" };
  }

  // ---------------------------------------------------------------------------
  // Tier 1: Pre-Rendered 64×64 SC2K 4-Corner Sloped Isometric Continent Canvas
  // ---------------------------------------------------------------------------
  _computeTopoPeaks(gw, gh, step, elevArr, elevScale, biomeArr) {
    const getCellE = (gx, gy) => {
      if (gx < 0 || gy < 0 || gx >= gw || gy >= gh) return -1;
      return clamp(Number(elevArr[gy * gw + gx] ?? 0) * elevScale, 0, 1);
    };

    const findMaxima = (radius) => {
      const cands = [];
      for (let gy = radius; gy < gh - radius; gy++) {
        for (let gx = radius; gx < gw - radius; gx++) {
          const idx = gy * gw + gx;
          if (this._decodeBiome(biomeArr[idx]) === "river") continue;
          const e = getCellE(gx, gy);
          if (e < 0.25) continue;
          let isMax = true;
          let strictlyGreater = false;
          for (let dy = -radius; dy <= radius && isMax; dy++) {
            for (let dx = -radius; dx <= radius; dx++) {
              if (dx === 0 && dy === 0) continue;
              const ne = getCellE(gx + dx, gy + dy);
              if (ne > e) {
                isMax = false;
                break;
              }
              if (ne < e) strictlyGreater = true;
            }
          }
          if (isMax && strictlyGreater) {
            cands.push({ gx, gy, elev: e });
          }
        }
      }
      cands.sort((a, b) => b.elev - a.elev);
      return cands;
    };

    const picked = [];
    const tryAdd = (cands, minDistSq) => {
      for (const c of cands) {
        if (picked.length >= 6) break;
        let tooClose = false;
        for (const p of picked) {
          const dx = c.gx - p.gx;
          const dy = c.gy - p.gy;
          if (dx * dx + dy * dy < minDistSq) {
            tooClose = true;
            break;
          }
        }
        if (!tooClose) {
          picked.push({
            gx: c.gx,
            gy: c.gy,
            wx: (c.gx + 0.5) * step,
            wy: (c.gy + 0.5) * step,
            elev: c.elev,
            meters: Math.max(1, Math.round(c.elev * 255)),
          });
        }
      }
    };

    tryAdd(findMaxima(2), 64);
    if (picked.length < 4) {
      tryAdd(findMaxima(1), 49);
    }
    return picked;
  }

  _rebuildContinentCanvasIfNeeded() {
    if (!this._continentDirty || !this.overview) return;
    this._continentDirty = false;

    const ov = this.overview;
    const gw = ov.grid_w || 64;
    const gh = ov.grid_h || 64;
    const step = ov.step || Math.max(1, Math.round((ov.width || WORLD_W) / gw));
    this._continentStep = step;
    this._ovGridW = gw;
    this._ovGridH = gh;

    const elevArr = ov.elevation || [];
    const biomeArr = ov.biome || [];
    const waterArr = ov.water || [];
    const structArr = ov.structure || [];
    const depArr = ov.deposit_kind || [];
    const ownerArr = ov.owner_actor || [];

    const elevScale = detectArrayScale(elevArr);
    const waterScale = detectArrayScale(waterArr);
    this._ovElevScale = elevScale;
    this._ovWaterScale = waterScale;

    // Precompute cell elevations (with river valleys recessed to carve genuine gorges)
    const cellRawElev = new Float32Array(gw * gh);
    const cellEffElev = new Float32Array(gw * gh);
    const cellBiome = new Array(gw * gh);
    for (let i = 0; i < gw * gh; i++) {
      const bKey = this._decodeBiome(biomeArr[i]);
      cellBiome[i] = bKey;
      const e = clamp(Number(elevArr[i] ?? 0) * elevScale, 0, 1);
      cellRawElev[i] = e;
      cellEffElev[i] = bKey === "river" ? e * 0.55 : e;
    }

    // Precompute (gw + 1) × (gh + 1) vertex height grid by averaging 4 clamped neighbor cells
    const vStride = gw + 1;
    const vElevGrid = new Float32Array(vStride * (gh + 1));
    for (let vy = 0; vy <= gh; vy++) {
      const cy0 = clamp(vy - 1, 0, gh - 1);
      const cy1 = clamp(vy, 0, gh - 1);
      for (let vx = 0; vx <= gw; vx++) {
        const cx0 = clamp(vx - 1, 0, gw - 1);
        const cx1 = clamp(vx, 0, gw - 1);
        const avg =
          (cellEffElev[cy0 * gw + cx0] +
            cellEffElev[cy0 * gw + cx1] +
            cellEffElev[cy1 * gw + cx0] +
            cellEffElev[cy1 * gw + cx1]) *
          0.25;
        vElevGrid[vy * vStride + vx] = avg;
      }
    }
    this._ovVertexElev = vElevGrid;
    this._topoPeaks = this._computeTopoPeaks(gw, gh, step, elevArr, elevScale, biomeArr);

    const elevLift = ELEV_SCALE / step; // exact match with world-iso vertical elevation!
    const skirtBase = 22;
    const topPad = Math.ceil(elevLift) + 28;
    const cw = gw * TILE_W + 40;
    const ch = gh * TILE_H + topPad + skirtBase + 20;
    const originX = cw * 0.5;
    const originY = topPad;
    this._continentOriginX = originX;
    this._continentOriginY = originY;

    if (!this._continentCanvas) {
      this._continentCanvas = document.createElement("canvas");
    }
    this._continentCanvas.width = cw;
    this._continentCanvas.height = ch;

    const ctx = this._continentCanvas.getContext("2d");
    ctx.clearRect(0, 0, cw, ch);

    const NORMAL_CONTOURS = [0.35, 0.55, 0.75];
    const TOPO_MINOR_CONTOURS = [0.10, 0.20, 0.40, 0.60, 0.80];
    const TOPO_INDEX_CONTOURS = [0.30, 0.50, 0.70, 0.90];
    const isTopo = this.overlay === "topo";
    const isNormal = this.overlay === "none";

    const applyAlpineAndShade = (baseR, baseG, baseB, elev, dzdx, dzdy, isRiver, grain) => {
      let r = baseR;
      let g = baseG;
      let b = baseB;
      const triSlope = Math.hypot(dzdx, dzdy);
      if (!isRiver && isNormal) {
        if (elev > 0.72) {
          const rockT = clamp((elev - 0.72) / 0.18, 0, 0.78);
          r = r * (1 - rockT) + 146 * rockT;
          g = g * (1 - rockT) + 142 * rockT;
          b = b * (1 - rockT) + 134 * rockT;
        }
        if (triSlope > 0.10) {
          const cliffT = clamp((triSlope - 0.10) / 0.14, 0, 0.72);
          r = r * (1 - cliffT) + 118 * cliffT;
          g = g * (1 - cliffT) + 108 * cliffT;
          b = b * (1 - cliffT) + 96 * cliffT;
        }
        if (elev > 0.88) {
          const alpT = clamp((elev - 0.88) / 0.12, 0, 0.68);
          r = r * (1 - alpT) + 204 * alpT;
          g = g * (1 - alpT) + 202 * alpT;
          b = b * (1 - alpT) + 194 * alpT;
        }
      }
      const shade = isRiver
        ? clamp(1.0 + (dzdx * 1.1 + dzdy * 0.5) + grain * 0.4, 0.84, 1.16)
        : computeFacetShade(dzdx, dzdy, grain);
      return isRiver ? [r * shade, g * shade, b * shade] : shadeFacetRgb(r, g, b, shade);
    };

    // Painter's order: (gx + gy) ascending
    for (let sum = 0; sum <= (gw - 1) + (gh - 1); sum++) {
      const gxMin = Math.max(0, sum - (gh - 1));
      const gxMax = Math.min(gw - 1, sum);
      for (let gx = gxMin; gx <= gxMax; gx++) {
        const gy = sum - gx;
        const idx = gy * gw + gx;

        const elev = cellRawElev[idx];
        const water = clamp(Number(waterArr[idx] ?? 0) * waterScale, 0, 1);
        const biomeKey = cellBiome[idx];
        const isRiver = biomeKey === "river";
        const pal = BIOME_PALETTES[biomeKey] || BIOME_PALETTES.alluvial;
        const grain = (tileHash(gx, gy) - 0.5) * 0.06;

        let baseR = pal.top[0];
        let baseG = pal.top[1];
        let baseB = pal.top[2];

        // Water brightness modulation
        if (isRiver) {
          const depth = clamp((water - 0.35) / 0.65, 0, 1);
          baseR = 46 - depth * 22;
          baseG = 166 - depth * 48;
          baseB = 178 - depth * 36;
        }

        // Subtle faction territory wash (muted in topo mode so hypsometric relief stays crisp)
        const owner = ownerArr[idx];
        if (owner != null && owner > 0 && !isRiver && !isTopo) {
          const fRgb = hexToRgb(this.getActorColor(owner));
          const highlightSelected = this.selectedActorId != null && this.selectedActorId === owner;
          const blend = highlightSelected ? 0.42 : 0.20;
          baseR = baseR * (1 - blend) + fRgb[0] * blend;
          baseG = baseG * (1 - blend) + fRgb[1] * blend;
          baseB = baseB * (1 - blend) + fRgb[2] * blend;
        }

        // Overlay adjustments
        const depKey = this._decodeDeposit(depArr[idx]);
        if (isTopo) {
          const tc = topoColorForElev(elev, isRiver);
          baseR = tc[0];
          baseG = tc[1];
          baseB = tc[2];
        } else if (this.overlay === "geology") {
          baseR *= 0.48;
          baseG *= 0.48;
          baseB *= 0.54;
          if (depKey !== "none" && DEPOSIT_META[depKey]) {
            const dr = DEPOSIT_META[depKey].rgb;
            baseR = baseR * 0.25 + dr[0] * 0.75;
            baseG = baseG * 0.25 + dr[1] * 0.75;
            baseB = baseB * 0.25 + dr[2] * 0.75;
          }
        } else if (this.overlay === "ecology") {
          if (isRiver) {
            baseR = 38; baseG = 188; baseB = 214;
          } else if (biomeKey === "forest" || biomeKey === "alluvial" || biomeKey === "marsh") {
            baseR *= 0.78; baseG = Math.min(240, baseG * 1.32); baseB *= 0.88;
          } else if (biomeKey === "arid" || biomeKey === "salt" || biomeKey === "ruin") {
            baseR *= 0.75; baseG *= 0.68; baseB *= 0.62;
          }
        } else if (this.overlay === "power") {
          if (isRiver) {
            baseR = 18; baseG = 62; baseB = 82;
          } else {
            baseR *= 0.44;
            baseG *= 0.47;
            baseB *= 0.56;
          }
        }

        // 4 corner vertex elevations from shared (gw+1)×(gh+1) vertex height grid
        const hN = vElevGrid[gy * vStride + gx];
        const hE = vElevGrid[gy * vStride + gx + 1];
        const hS = vElevGrid[(gy + 1) * vStride + gx + 1];
        const hW = vElevGrid[(gy + 1) * vStride + gx];

        const ox = originX + (gx - gy) * HALF_W;
        const oyBase = originY + (gx + gy) * HALF_H;

        const pNx = ox;
        const pNy = oyBase - hN * elevLift;
        const pEx = ox + HALF_W;
        const pEy = oyBase + HALF_H - hE * elevLift;
        const pSx = ox;
        const pSy = oyBase + TILE_H - hS * elevLift;
        const pWx = ox - HALF_W;
        const pWy = oyBase + HALF_H - hW * elevLift;

        // Distinct 3D slopes for East-facing triangle (N-E-S) and West-facing triangle (N-S-W)
        const dzdxE = hE - hN;
        const dzdyE = hS - hE;
        const dzdxW = hS - hW;
        const dzdyW = hW - hN;

        const colE = applyAlpineAndShade(baseR, baseG, baseB, elev, dzdxE, dzdyE, isRiver, grain);
        const colW = applyAlpineAndShade(baseR, baseG, baseB, elev, dzdxW, dzdyW, isRiver, grain);

        // Underlay quad prevents any anti-aliased sub-pixel hairline along shared edges or N-S diagonal
        ctx.fillStyle = rgbCss((colE[0] + colW[0]) * 0.5, (colE[1] + colW[1]) * 0.5, (colE[2] + colW[2]) * 0.5);
        ctx.beginPath();
        ctx.moveTo(pNx, pNy - 0.3);
        ctx.lineTo(pEx + 0.35, pEy);
        ctx.lineTo(pSx, pSy + 0.35);
        ctx.lineTo(pWx - 0.35, pWy);
        ctx.closePath();
        ctx.fill();

        // East-facing facet (N -> E -> S)
        ctx.fillStyle = rgbCss(colE[0], colE[1], colE[2]);
        ctx.beginPath();
        ctx.moveTo(pNx, pNy);
        ctx.lineTo(pEx, pEy);
        ctx.lineTo(pSx, pSy);
        ctx.closePath();
        ctx.fill();

        // West-facing facet (N -> S -> W)
        ctx.fillStyle = rgbCss(colW[0], colW[1], colW[2]);
        ctx.beginPath();
        ctx.moveTo(pNx, pNy);
        ctx.lineTo(pSx, pSy);
        ctx.lineTo(pWx, pWy);
        ctx.closePath();
        ctx.fill();

        // Continuous Marching-Triangles contour lines (drawn per cell so foreground peaks occlude valleys behind)
        if (isNormal) {
          ctx.strokeStyle = "rgba(20, 16, 12, 0.14)";
          ctx.lineWidth = 0.7;
          ctx.beginPath();
          for (let ci = 0; ci < NORMAL_CONTOURS.length; ci++) {
            const lv = NORMAL_CONTOURS[ci];
            emitTriContour(ctx, pNx, pNy, hN, pEx, pEy, hE, pSx, pSy, hS, lv);
            emitTriContour(ctx, pNx, pNy, hN, pSx, pSy, hS, pWx, pWy, hW, lv);
          }
          ctx.stroke();
        } else if (isTopo) {
          ctx.strokeStyle = "rgba(18, 14, 10, 0.36)";
          ctx.lineWidth = 0.65;
          ctx.beginPath();
          for (let ci = 0; ci < TOPO_MINOR_CONTOURS.length; ci++) {
            const lv = TOPO_MINOR_CONTOURS[ci];
            emitTriContour(ctx, pNx, pNy, hN, pEx, pEy, hE, pSx, pSy, hS, lv);
            emitTriContour(ctx, pNx, pNy, hN, pSx, pSy, hS, pWx, pWy, hW, lv);
          }
          ctx.stroke();

          ctx.strokeStyle = "rgba(16, 11, 8, 0.76)";
          ctx.lineWidth = 1.25;
          ctx.beginPath();
          for (let ci = 0; ci < TOPO_INDEX_CONTOURS.length; ci++) {
            const lv = TOPO_INDEX_CONTOURS[ci];
            emitTriContour(ctx, pNx, pNy, hN, pEx, pEy, hE, pSx, pSy, hS, lv);
            emitTriContour(ctx, pNx, pNy, hN, pSx, pSy, hS, pWx, pWy, hW, lv);
          }
          ctx.stroke();
        }

        // Layered 3-band geological cutaway skirt on outer SW (gy === gh - 1) and SE (gx === gw - 1) edges
        if (gy === gh - 1) {
          drawGeologicalCutawayFace(
            ctx,
            pWx,
            pWy,
            pSx,
            pSy,
            oyBase + HALF_H + skirtBase,
            oyBase + TILE_H + skirtBase,
            false
          );
        }
        if (gx === gw - 1) {
          drawGeologicalCutawayFace(
            ctx,
            pSx,
            pSy,
            pEx,
            pEy,
            oyBase + TILE_H + skirtBase,
            oyBase + HALF_H + skirtBase,
            true
          );
        }

        // Crisp faction territory border strokes hugging the 3D sloped edges
        if (owner != null && owner > 0 && !isTopo) {
          const fCol = this.getActorColor(owner);
          const oN = gy > 0 ? ownerArr[(gy - 1) * gw + gx] : null;
          const oW = gx > 0 ? ownerArr[gy * gw + (gx - 1)] : null;
          if (oN !== owner || oW !== owner) {
            ctx.strokeStyle = fCol;
            ctx.lineWidth = 1.25;
            ctx.beginPath();
            if (oN !== owner) {
              ctx.moveTo(pNx, pNy);
              ctx.lineTo(pEx, pEy);
            }
            if (oW !== owner) {
              ctx.moveTo(pNx, pNy);
              ctx.lineTo(pWx, pWy);
            }
            ctx.stroke();
          }
        }

        // Tiny glowing city/infrastructure specks seated flush on the sloped surface center
        const structKey = this._decodeStructure(structArr[idx]);
        if (structKey !== "none" && !isRiver) {
          const cyMid = (pNy + pEy + pSy + pWy) * 0.25;
          if (structKey === "paved_road" || structKey === "dirt_path") {
            ctx.fillStyle = structKey === "paved_road" ? "#dfd6c4" : "#c79f68";
            ctx.fillRect(ox - 1.5, cyMid - 1, 3, 2);
          } else if (structKey === "dynamo" || structKey === "power_pole") {
            const pwr = this.overlay === "power";
            ctx.fillStyle = pwr ? "#6cfaff" : "#4ce8e0";
            ctx.fillRect(ox - (pwr ? 3.2 : 2.4), cyMid - (pwr ? 2.6 : 2), pwr ? 6.4 : 4.8, pwr ? 4.4 : 3.2);
            ctx.fillStyle = "#ffe678";
            ctx.fillRect(ox - 1.2, cyMid - 1.2, 2.4, 1.8);
          } else if (structKey === "boiler_house") {
            const pwr = this.overlay === "power";
            ctx.fillStyle = pwr ? "#ffb648" : "#e8843c";
            ctx.fillRect(ox - (pwr ? 3.2 : 2.5), cyMid - (pwr ? 2.5 : 2), pwr ? 6.4 : 5, pwr ? 4.2 : 3.5);
            ctx.fillStyle = "#fff2c2";
            ctx.fillRect(ox - 1.0, cyMid - 1.4, 2.0, 1.5);
          } else if (structKey === "barracks") {
            ctx.fillStyle = "#b8443a";
            ctx.fillRect(ox - 2.8, cyMid - 2.2, 5.6, 3.8);
            ctx.fillStyle = "#f2cf78";
            ctx.fillRect(ox - 1.0, cyMid - 1.4, 2.0, 1.6);
          } else {
            ctx.fillStyle = this.overlay === "power" ? "rgba(210, 184, 130, 0.55)" : "#ffe08a";
            ctx.fillRect(ox - 2.5, cyMid - 2, 5, 3.5);
            ctx.fillStyle = "#5c3b1a";
            ctx.fillRect(ox - 2.5, cyMid + 1.5, 5, 1);
          }
        }
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Tier 2: Visible Chunk Fetching & 64-Entry LRU Offscreen Rendering
  // ---------------------------------------------------------------------------
  _computeVisibleChunkBox(zoom = this.cam.zoom, camX = this.cam.camX, camY = this.cam.camY) {
    // Probe bottom corners at elev = 1.0 so tall southern peaks poking into viewport are always included
    const corners = [
      [0, 0, 0],
      [this.viewW, 0, 0],
      [0, this.viewH, 1],
      [this.viewW, this.viewH, 1],
    ];
    let minWx = WORLD_W;
    let maxWx = 0;
    let minWy = WORLD_H;
    let maxWy = 0;
    for (const [sx, sy, elevProbe] of corners) {
      const ix = (sx - this.viewW * 0.5) / zoom + camX;
      const iy = (sy - this.viewH * 0.5) / zoom + camY;
      const w = this.isoToWorld(ix, iy, elevProbe);
      if (w.x < minWx) minWx = w.x;
      if (w.x > maxWx) maxWx = w.x;
      if (w.y < minWy) minWy = w.y;
      if (w.y > maxWy) maxWy = w.y;
    }

    let cx0 = clamp(Math.floor(minWx / CHUNK_SIZE), 0, CHUNKS_X - 1);
    let cx1 = clamp(Math.floor(maxWx / CHUNK_SIZE), 0, CHUNKS_X - 1);
    let cy0 = clamp(Math.floor(minWy / CHUNK_SIZE), 0, CHUNKS_Y - 1);
    let cy1 = clamp(Math.floor(maxWy / CHUNK_SIZE), 0, CHUNKS_Y - 1);

    // Clamp box size to max 6×6 centered on camera world position
    const center = this.isoToWorld(camX, camY, 0.35);
    const midCx = clamp(Math.floor(center.x / CHUNK_SIZE), 0, CHUNKS_X - 1);
    const midCy = clamp(Math.floor(center.y / CHUNK_SIZE), 0, CHUNKS_Y - 1);

    if (cx1 - cx0 + 1 > MAX_CHUNK_BOX) {
      cx0 = clamp(midCx - 2, 0, CHUNKS_X - MAX_CHUNK_BOX);
      cx1 = Math.min(CHUNKS_X - 1, cx0 + MAX_CHUNK_BOX - 1);
    }
    if (cy1 - cy0 + 1 > MAX_CHUNK_BOX) {
      cy0 = clamp(midCy - 2, 0, CHUNKS_Y - MAX_CHUNK_BOX);
      cy1 = Math.min(CHUNKS_Y - 1, cy0 + MAX_CHUNK_BOX - 1);
    }

    return { cx0, cy0, cx1, cy1 };
  }

  _fetchChunksAround(wx, wy, zoom) {
    const iso = this.worldToIso(wx, wy, 0);
    const box = this._computeVisibleChunkBox(zoom, iso.x, iso.y);
    this._chunkPendingBox = box;
    this._scheduleChunkFetch(20, true);
  }

  _scheduleChunkFetch(delayMs = 90, force = false) {
    if (this._chunkFetchTimer) {
      clearTimeout(this._chunkFetchTimer);
    }
    this._chunkFetchTimer = setTimeout(() => {
      this._chunkFetchTimer = null;
      this._runChunkFetch(force);
    }, delayMs);
  }

  async _runChunkFetch(force = false) {
    const z = Math.max(this.cam.zoom, this.cam.targetZoom);
    if (z < TIER2_ZOOM - 0.05) return;

    const box = this._chunkPendingBox || this._computeVisibleChunkBox(this.cam.targetZoom, this.cam.targetCamX, this.cam.targetCamY);
    this._chunkPendingBox = null;

    const boxKey = `${box.cx0},${box.cy0},${box.cx1},${box.cy1}`;
    const targetTick = this._lastOverviewTick;

    // Check if every chunk in box is already cached at the current tick
    let needsFetch = force || boxKey !== this._lastFetchedBoxKey || targetTick > this._lastFetchedTick;
    if (!needsFetch) {
      for (let cy = box.cy0; cy <= box.cy1 && !needsFetch; cy++) {
        for (let cx = box.cx0; cx <= box.cx1; cx++) {
          const entry = this.chunkCache.get(`${cx},${cy}`);
          if (!entry || (targetTick >= 0 && entry.tick < targetTick)) {
            needsFetch = true;
            break;
          }
        }
      }
    }
    if (!needsFetch) return;

    if (this._chunkInFlight) {
      this._chunkPendingBox = box;
      return;
    }

    this._chunkInFlight = true;
    const ctrl = new AbortController();
    this._chunkAbort = ctrl;

    try {
      const url = `/v1/spectator/worldmap/chunks?cx0=${box.cx0}&cy0=${box.cy0}&cx1=${box.cx1}&cy1=${box.cy1}`;
      const res = await fetch(url, {
        headers: this.getApiHeaders(),
        signal: ctrl.signal,
      });
      if (!res.ok) return;
      const payload = await res.json();
      if (!payload || !Array.isArray(payload.chunks)) return;

      const respTick = Number(payload.tick ?? this._lastOverviewTick ?? 0);
      this._lastFetchedBoxKey = boxKey;
      this._lastFetchedTick = respTick;

      if (Array.isArray(payload.people)) {
        this.visiblePeople = payload.people;
      }
      if (Array.isArray(payload.herds)) {
        this.chunkHerds = payload.herds;
      }
      if (Array.isArray(payload.workplaces)) {
        this.chunkWorkplaces = payload.workplaces;
      }
      if (Array.isArray(payload.power_links)) {
        this._chunkPowerLinks = payload.power_links;
      }
      if (Array.isArray(payload.cart_regions)) {
        this._chunkCartRegions = new Set(
          payload.cart_regions.map((id) => Number(id)).filter((id) => Number.isFinite(id))
        );
      }
      this._syncTechWorldData();

      let chunkConflictUpdated = false;
      if (Array.isArray(payload.levies)) {
        this._chunkLevies = payload.levies;
        chunkConflictUpdated = true;
      }
      if (Array.isArray(payload.supply_trains)) {
        this._chunkSupplyTrains = payload.supply_trains;
        chunkConflictUpdated = true;
      }
      if (Array.isArray(payload.skirmishes)) {
        this._chunkSkirmishes = payload.skirmishes;
        chunkConflictUpdated = true;
      }
      if (chunkConflictUpdated) {
        this._chunkConflictTick = respTick;
        this._syncConflictWorldData();
      }

      let chunkExploreUpdated = false;
      if (Array.isArray(payload.scouts)) {
        this._chunkScouts = payload.scouts;
        chunkExploreUpdated = true;
      }
      if (Array.isArray(payload.first_contacts)) {
        this._chunkFirstContacts = payload.first_contacts;
        chunkExploreUpdated = true;
      }
      if (chunkExploreUpdated) {
        this._chunkExploreTick = respTick;
        this._syncExplorationWorldData();
      }

      if (Array.isArray(payload.trade_convoys)) {
        this._chunkTradeConvoys = payload.trade_convoys;
        this._chunkTradeTick = respTick;
        this._syncTradeConvoysData();
      }

      for (const ch of payload.chunks) {
        if (ch == null || ch.cx == null || ch.cy == null) continue;
        const key = `${ch.cx},${ch.cy}`;
        const prev = this.chunkCache.get(key);
        const unchanged = prev && prev.tick === respTick && prev.overlay === this.overlay && prev.canvas;
        this.chunkCache.set(key, {
          cx: ch.cx,
          cy: ch.cy,
          tick: respTick,
          overlay: this.overlay,
          data: ch,
          elevScale: detectArrayScale(ch.elevation),
          waterScale: detectArrayScale(ch.water),
          fertScale: detectArrayScale(ch.fertility),
          salScale: detectArrayScale(ch.salinity),
          richScale: detectArrayScale(ch.deposit_richness),
          canvas: unchanged ? prev.canvas : null,
          animatedTiles: unchanged ? prev.animatedTiles : [],
          riverTiles: unchanged ? prev.riverTiles : [],
          lastUsed: ++this._lruSeq,
        });
      }

      // Evict LRU entries beyond MAX_CHUNK_CACHE (64)
      if (this.chunkCache.size > MAX_CHUNK_CACHE) {
        const sorted = [...this.chunkCache.entries()].sort((a, b) => a[1].lastUsed - b[1].lastUsed);
        const dropCount = this.chunkCache.size - MAX_CHUNK_CACHE;
        for (let i = 0; i < dropCount; i++) {
          this.chunkCache.delete(sorted[i][0]);
        }
      }
    } catch {
      // Aborted or offline — keep displaying cached chunks & Tier 1 fallback
    } finally {
      this._chunkInFlight = false;
      if (this._chunkAbort === ctrl) this._chunkAbort = null;
      if (this._chunkPendingBox) {
        this._scheduleChunkFetch(40, false);
      }
    }
  }

  _getNeighborStruct(cx, cy, lx, ly) {
    let ncx = cx;
    let ncy = cy;
    let nlx = lx;
    let nly = ly;
    if (nlx < 0) { ncx--; nlx += CHUNK_SIZE; }
    else if (nlx >= CHUNK_SIZE) { ncx++; nlx -= CHUNK_SIZE; }
    if (nly < 0) { ncy--; nly += CHUNK_SIZE; }
    else if (nly >= CHUNK_SIZE) { ncy++; nly -= CHUNK_SIZE; }
    const entry = this.chunkCache.get(`${ncx},${ncy}`);
    if (!entry || !entry.data) return { struct: "none", water: 0, biome: "alluvial" };
    const idx = nly * CHUNK_SIZE + nlx;
    return {
      struct: this._decodeStructure(entry.data.structure?.[idx]),
      water: Number(entry.data.water?.[idx] ?? 0) * (entry.waterScale ?? 1 / 255),
      biome: this._decodeBiome(entry.data.biome?.[idx]),
    };
  }

  _getNeighborElev(cx, cy, lx, ly, fallbackElev) {
    let ncx = cx;
    let ncy = cy;
    let nlx = lx;
    let nly = ly;
    if (nlx < 0) { ncx--; nlx += CHUNK_SIZE; }
    else if (nlx >= CHUNK_SIZE) { ncx++; nlx -= CHUNK_SIZE; }
    if (nly < 0) { ncy--; nly += CHUNK_SIZE; }
    else if (nly >= CHUNK_SIZE) { ncy++; nly -= CHUNK_SIZE; }
    const wx = ncx * CHUNK_SIZE + nlx;
    const wy = ncy * CHUNK_SIZE + nly;
    if (wx < 0 || wy < 0 || wx >= WORLD_W || wy >= WORLD_H) return 0;
    const entry = this.chunkCache.get(`${ncx},${ncy}`);
    if (entry && entry.data && Array.isArray(entry.data.elevation)) {
      const idx = nly * CHUNK_SIZE + nlx;
      const raw = clamp(Number(entry.data.elevation[idx] ?? 0) * (entry.elevScale ?? 1 / 255), 0, 1);
      const isRiv = this._decodeBiome(entry.data.biome?.[idx]) === "river";
      return isRiv ? raw * 0.55 : raw;
    }
    return this.overview ? this._sampleOverviewSurfaceElev(wx + 0.5, wy + 0.5) : fallbackElev;
  }

  _renderChunkOffscreen(entry) {
    const ch = entry.data;
    const canvas = document.createElement("canvas");
    canvas.width = CHUNK_CANVAS_W;
    canvas.height = CHUNK_CANVAS_H;
    const ctx = canvas.getContext("2d");

    const elevArr = ch.elevation || [];
    const biomeArr = ch.biome || [];
    const waterArr = ch.water || [];
    const fertArr = ch.fertility || [];
    const salArr = ch.salinity || [];
    const vegArr = ch.vegetation || [];
    const depArr = ch.deposit_kind || [];
    const richArr = ch.deposit_richness || [];
    const structArr = ch.structure || [];
    const ownerArr = ch.owner_actor || [];

    const elevScale = entry.elevScale ?? 1 / 255;
    const waterScale = entry.waterScale ?? 1 / 255;
    const fertScale = entry.fertScale ?? 1 / 255;
    const salScale = entry.salScale ?? 1 / 255;
    const richScale = entry.richScale ?? 1 / 255;

    const animTiles = [];
    const riverTiles = [];
    const isTopo = this.overlay === "topo";

    const getLocalRawElev = (lx, ly) => {
      return clamp(Number(elevArr[ly * CHUNK_SIZE + lx] ?? 0) * elevScale, 0, 1);
    };
    const getLocalEffElev = (lx, ly, fallback) => {
      if (lx < 0 || ly < 0 || lx >= CHUNK_SIZE || ly >= CHUNK_SIZE) {
        return this._getNeighborElev(entry.cx, entry.cy, lx, ly, fallback);
      }
      const idx = ly * CHUNK_SIZE + lx;
      const raw = clamp(Number(elevArr[idx] ?? 0) * elevScale, 0, 1);
      return this._decodeBiome(biomeArr[idx]) === "river" ? raw * 0.55 : raw;
    };

    for (let sum = 0; sum <= (CHUNK_SIZE - 1) * 2; sum++) {
      const lxMin = Math.max(0, sum - (CHUNK_SIZE - 1));
      const lxMax = Math.min(CHUNK_SIZE - 1, sum);
      for (let lx = lxMin; lx <= lxMax; lx++) {
        const ly = sum - lx;
        const idx = ly * CHUNK_SIZE + lx;
        const wx = entry.cx * CHUNK_SIZE + lx;
        const wy = entry.cy * CHUNK_SIZE + ly;

        const elev = getLocalRawElev(lx, ly);
        const water = clamp(Number(waterArr[idx] ?? 0) * waterScale, 0, 1);
        const biomeKey = this._decodeBiome(biomeArr[idx]);
        const isWater = biomeKey === "river";
        const effElev = isWater ? elev * 0.55 : elev;
        const pal = BIOME_PALETTES[biomeKey] || BIOME_PALETTES.alluvial;
        const structKey = this._decodeStructure(structArr[idx]);
        const vegKey = this._decodeVegetation(vegArr[idx]);
        const depKey = this._decodeDeposit(depArr[idx]);
        const rich = clamp(Number(richArr[idx] ?? 0) * richScale, 0, 1);
        const fert = clamp(Number(fertArr[idx] ?? 0) * fertScale, 0, 1);
        const sal = clamp(Number(salArr[idx] ?? 0) * salScale, 0, 1);
        const owner = ownerArr[idx];

        const effW = getLocalEffElev(lx - 1, ly, effElev);
        const effN = getLocalEffElev(lx, ly - 1, effElev);
        const effE = getLocalEffElev(lx + 1, ly, effElev);
        const effS = getLocalEffElev(lx, ly + 1, effElev);

        const dzdx = (effElev - effW) * 0.65 + (effE - effElev) * 0.35;
        const dzdy = (effElev - effN) * 0.65 + (effS - effElev) * 0.35;
        const grain = (tileHash(wx, wy) - 0.5) * 0.09;
        const shade = isWater
          ? clamp(1.0 + (dzdx + dzdy) * 0.8 + grain * 0.4, 0.84, 1.16)
          : computeFacetShade(dzdx * 1.4, dzdy * 1.4, grain);

        let r = pal.top[0];
        let g = pal.top[1];
        let b = pal.top[2];

        if (isWater) {
          const depth = clamp((water - 0.35) / 0.65, 0, 1);
          r = 44 - depth * 22;
          g = 164 - depth * 46;
          b = 178 - depth * 36;
          if ((wx + wy) % 3 === 0) {
            riverTiles.push({ wx, wy, elev: effElev });
          }
        } else {
          // Alpine & rocky highland blending in natural view
          if (this.overlay === "none") {
            const slopeMag = Math.hypot(dzdx, dzdy);
            if (elev > 0.72) {
              const rockT = clamp((elev - 0.72) / 0.18, 0, 0.72);
              r = r * (1 - rockT) + 146 * rockT;
              g = g * (1 - rockT) + 142 * rockT;
              b = b * (1 - rockT) + 134 * rockT;
            }
            if (slopeMag > 0.07) {
              const cliffT = clamp((slopeMag - 0.07) / 0.12, 0, 0.65);
              r = r * (1 - cliffT) + 118 * cliffT;
              g = g * (1 - cliffT) + 108 * cliffT;
              b = b * (1 - cliffT) + 96 * cliffT;
            }
            if (elev > 0.88) {
              const alpT = clamp((elev - 0.88) / 0.12, 0, 0.62);
              r = r * (1 - alpT) + 204 * alpT;
              g = g * (1 - alpT) + 202 * alpT;
              b = b * (1 - alpT) + 194 * alpT;
            }
          }
          // Subtle fertility & salinity tinting on natural ground
          if (fert > 0.55 && this.overlay === "none") {
            g = Math.min(235, g + (fert - 0.55) * 32);
          }
          if (sal > 0.55 && this.overlay === "none") {
            const sf = (sal - 0.55) * 0.6;
            r = r * (1 - sf) + 218 * sf;
            g = g * (1 - sf) + 210 * sf;
            b = b * (1 - sf) + 186 * sf;
          }
          if (owner != null && owner > 0 && !isTopo) {
            const fRgb = hexToRgb(this.getActorColor(owner));
            const blend = this.selectedActorId === owner ? 0.28 : 0.10;
            r = r * (1 - blend) + fRgb[0] * blend;
            g = g * (1 - blend) + fRgb[1] * blend;
            b = b * (1 - blend) + fRgb[2] * blend;
          }
        }

        if (isTopo) {
          const tc = topoColorForElev(elev, isWater);
          r = tc[0];
          g = tc[1];
          b = tc[2];
        } else if (this.overlay === "geology") {
          r *= 0.48;
          g *= 0.48;
          b *= 0.55;
          if (depKey !== "none" && DEPOSIT_META[depKey]) {
            const dr = DEPOSIT_META[depKey].rgb;
            const rf = 0.45 + rich * 0.45;
            r = r * (1 - rf) + dr[0] * rf;
            g = g * (1 - rf) + dr[1] * rf;
            b = b * (1 - rf) + dr[2] * rf;
          }
        } else if (this.overlay === "ecology") {
          if (isWater) {
            r = 42; g = 196; b = 224;
          } else {
            r = r * 0.42 + sal * 215 * 0.58;
            g = g * 0.42 + fert * 208 * 0.58 + sal * 160 * 0.2;
            b = b * 0.42 + (1 - sal) * fert * 96 * 0.35;
          }
        } else if (this.overlay === "power") {
          if (isWater) {
            r = 18; g = 66; b = 86;
          } else {
            r *= 0.43;
            g *= 0.47;
            b *= 0.56;
          }
        }

        if (isWater) {
          r *= shade;
          g *= shade;
          b *= shade;
        } else {
          const shaded = shadeFacetRgb(r, g, b, shade);
          r = shaded[0];
          g = shaded[1];
          b = shaded[2];
        }

        const elevPx = effElev * ELEV_SCALE;
        const ox = CHUNK_ORIGIN_X + (lx - ly) * HALF_W;
        const oy = CHUNK_ORIGIN_Y + (lx + ly) * HALF_H - elevPx;

        // Tall SC2K terraced cliff faces scaled by ELEV_SCALE (recessed river banks & rocky highland cliffs)
        const isWorldSouthEdge = wy === WORLD_H - 1;
        const isWorldEastEdge = wx === WORLD_W - 1;
        const maxSkirt = Math.max(4, CHUNK_CANVAS_H - (oy + TILE_H) - 1);
        const dropS = isWorldSouthEdge
          ? Math.min(maxSkirt, elevPx + 18)
          : Math.min(maxSkirt, Math.max(4, (effElev - effS) * ELEV_SCALE + 3.5));
        const dropE = isWorldEastEdge
          ? Math.min(maxSkirt, elevPx + 18)
          : Math.min(maxSkirt, Math.max(4, (effElev - effE) * ELEV_SCALE + 3.5));

        if (isWorldSouthEdge) {
          drawGeologicalCutawayFace(
            ctx,
            ox - HALF_W,
            oy + HALF_H,
            ox,
            oy + TILE_H,
            oy + HALF_H + dropS,
            oy + TILE_H + dropS,
            false
          );
        } else {
          const cliffRockS = clamp((dropS - 6) / 16, 0, 0.68);
          const lR = pal.left[0] * 0.84 * (1 - cliffRockS) + 106 * cliffRockS;
          const lG = pal.left[1] * 0.84 * (1 - cliffRockS) + 94 * cliffRockS;
          const lB = pal.left[2] * 0.84 * (1 - cliffRockS) + 80 * cliffRockS;
          ctx.fillStyle = rgbCss(lR, lG, lB);
          ctx.beginPath();
          ctx.moveTo(ox - HALF_W, oy + HALF_H);
          ctx.lineTo(ox, oy + TILE_H);
          ctx.lineTo(ox, oy + TILE_H + dropS);
          ctx.lineTo(ox - HALF_W, oy + HALF_H + dropS);
          ctx.closePath();
          ctx.fill();
          if (dropS > 9) {
            // Subtle exposed rock strata band on steep highland cliffs
            ctx.fillStyle = "rgba(44, 36, 28, 0.28)";
            ctx.beginPath();
            ctx.moveTo(ox - HALF_W, oy + HALF_H + dropS * 0.55);
            ctx.lineTo(ox, oy + TILE_H + dropS * 0.55);
            ctx.lineTo(ox, oy + TILE_H + dropS);
            ctx.lineTo(ox - HALF_W, oy + HALF_H + dropS);
            ctx.closePath();
            ctx.fill();
          }
        }

        if (isWorldEastEdge) {
          drawGeologicalCutawayFace(
            ctx,
            ox,
            oy + TILE_H,
            ox + HALF_W,
            oy + HALF_H,
            oy + TILE_H + dropE,
            oy + HALF_H + dropE,
            true
          );
        } else {
          const cliffRockE = clamp((dropE - 6) / 16, 0, 0.68);
          const rR = pal.right[0] * 0.76 * (1 - cliffRockE) + 74 * cliffRockE;
          const rG = pal.right[1] * 0.76 * (1 - cliffRockE) + 65 * cliffRockE;
          const rB = pal.right[2] * 0.76 * (1 - cliffRockE) + 56 * cliffRockE;
          ctx.fillStyle = rgbCss(rR, rG, rB);
          ctx.beginPath();
          ctx.moveTo(ox, oy + TILE_H);
          ctx.lineTo(ox + HALF_W, oy + HALF_H);
          ctx.lineTo(ox + HALF_W, oy + HALF_H + dropE);
          ctx.lineTo(ox, oy + TILE_H + dropE);
          ctx.closePath();
          ctx.fill();
          if (dropE > 9) {
            ctx.fillStyle = "rgba(26, 20, 16, 0.32)";
            ctx.beginPath();
            ctx.moveTo(ox, oy + TILE_H + dropE * 0.55);
            ctx.lineTo(ox + HALF_W, oy + HALF_H + dropE * 0.55);
            ctx.lineTo(ox + HALF_W, oy + HALF_H + dropE);
            ctx.lineTo(ox, oy + TILE_H + dropE);
            ctx.closePath();
            ctx.fill();
          }
        }

        // Isometric tile diamond
        ctx.fillStyle = rgbCss(r, g, b);
        ctx.beginPath();
        ctx.moveTo(ox, oy);
        ctx.lineTo(ox + HALF_W + 0.35, oy + HALF_H);
        ctx.lineTo(ox, oy + TILE_H + 0.35);
        ctx.lineTo(ox - HALF_W - 0.35, oy + HALF_H);
        ctx.closePath();
        ctx.fill();

        // Crisp subtle SC2K grid bevel on land
        ctx.strokeStyle = isWater ? "rgba(130, 232, 240, 0.16)" : "rgba(18, 14, 10, 0.18)";
        ctx.lineWidth = 0.6;
        ctx.stroke();

        // Crisp topographic contour step edges in [T: TOPO] mode on Tier 2/3
        if (isTopo && !isWater) {
          const band = Math.floor(elev * 10);
          const bandN = Math.floor(effN * 10);
          const bandW = Math.floor(effW * 10);
          if (band !== bandN) {
            const hiBand = Math.max(band, bandN);
            const isIdx = hiBand === 3 || hiBand === 5 || hiBand === 7 || hiBand === 9;
            ctx.strokeStyle = isIdx ? "rgba(16, 11, 8, 0.82)" : "rgba(18, 14, 10, 0.42)";
            ctx.lineWidth = isIdx ? 1.5 : 0.85;
            ctx.beginPath();
            ctx.moveTo(ox, oy);
            ctx.lineTo(ox + HALF_W, oy + HALF_H);
            ctx.stroke();
          }
          if (band !== bandW) {
            const hiBand = Math.max(band, bandW);
            const isIdx = hiBand === 3 || hiBand === 5 || hiBand === 7 || hiBand === 9;
            ctx.strokeStyle = isIdx ? "rgba(16, 11, 8, 0.82)" : "rgba(18, 14, 10, 0.42)";
            ctx.lineWidth = isIdx ? 1.5 : 0.85;
            ctx.beginPath();
            ctx.moveTo(ox, oy);
            ctx.lineTo(ox - HALF_W, oy + HALF_H);
            ctx.stroke();
          }
        }

        // Auto-tiled roads, canals, and bridges
        if (structKey === "dirt_path" || structKey === "paved_road") {
          this._drawAutoRoad(ctx, ox, oy, structKey, entry.cx, entry.cy, lx, ly);
        } else if (structKey === "canal") {
          this._drawAutoCanal(ctx, ox, oy, entry.cx, entry.cy, lx, ly);
          riverTiles.push({ wx, wy, elev: elev * 0.85 });
        } else if (structKey === "bridge") {
          this._drawBridge(ctx, ox, oy, entry.cx, entry.cy, lx, ly);
        }

        // Mineral outcrops (always visible on unbuilt tiles, extra glowing in geology mode)
        if (depKey !== "none" && (structKey === "none" || this.overlay === "geology")) {
          this._drawMineralOutcrop(ctx, ox, oy, depKey, rich, this.overlay === "geology");
        }

        // Vegetation on unbuilt dry/marsh tiles
        if (vegKey !== "none" && structKey === "none" && !isWater) {
          this._drawVegetation(
            ctx,
            ox,
            oy,
            vegKey,
            wx,
            wy,
            this.overlay === "topo" ? 0.42 : this.overlay === "geology" ? 0.55 : this.overlay === "power" ? 0.46 : 1.0
          );
        }

        // Distinct SC2K Isometric Buildings
        if (
          structKey !== "none" &&
          structKey !== "dirt_path" &&
          structKey !== "paved_road" &&
          structKey !== "canal" &&
          structKey !== "bridge"
        ) {
          if (
            this.overlay === "power" &&
            (structKey === "dynamo" || structKey === "boiler_house" || structKey === "power_pole")
          ) {
            const isBoiler = structKey === "boiler_house";
            ctx.save();
            ctx.fillStyle = isBoiler ? "rgba(255, 174, 66, 0.34)" : "rgba(76, 245, 255, 0.32)";
            ctx.beginPath();
            ctx.moveTo(ox, oy);
            ctx.lineTo(ox + HALF_W, oy + HALF_H);
            ctx.lineTo(ox, oy + TILE_H);
            ctx.lineTo(ox - HALF_W, oy + HALF_H);
            ctx.closePath();
            ctx.fill();
            ctx.strokeStyle = isBoiler ? "#ffc45c" : "#6efaff";
            ctx.lineWidth = 1.4;
            ctx.stroke();
            ctx.restore();
          }
          const factionCol = owner != null && owner > 0 ? this.getActorColor(owner) : "#e09a3e";
          this._drawBuilding(ctx, ox, oy, structKey, factionCol, wx, wy);
          if (isAnimatedBuilding(structKey)) {
            animTiles.push({ wx, wy, elev, kind: structKey });
          }
        }
      }
    }

    entry.canvas = canvas;
    entry.overlay = this.overlay;
    entry.animatedTiles = animTiles;
    entry.riverTiles = riverTiles;
  }

  _drawAutoRoad(ctx, ox, oy, kind, cx, cy, lx, ly) {
    const nN = isRoadLike(this._getNeighborStruct(cx, cy, lx, ly - 1).struct);
    const nS = isRoadLike(this._getNeighborStruct(cx, cy, lx, ly + 1).struct);
    const nW = isRoadLike(this._getNeighborStruct(cx, cy, lx - 1, ly).struct);
    const nE = isRoadLike(this._getNeighborStruct(cx, cy, lx + 1, ly).struct);

    const cx0 = ox;
    const cy0 = oy + HALF_H;
    const isPaved = kind === "paved_road";
    const roadW = isPaved ? 5.2 : 3.8;

    ctx.lineCap = "round";
    // Curb / dusty edge
    ctx.strokeStyle = isPaved ? "#4b463f" : "#6b5030";
    ctx.lineWidth = roadW + 1.8;
    ctx.beginPath();
    if (nN) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox + HALF_W * 0.5, oy + HALF_H * 0.5); }
    if (nS) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox - HALF_W * 0.5, oy + HALF_H * 1.5); }
    if (nE) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox + HALF_W * 0.5, oy + HALF_H * 1.5); }
    if (nW) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox - HALF_W * 0.5, oy + HALF_H * 0.5); }
    if (!nN && !nS && !nE && !nW) {
      ctx.moveTo(cx0 - 2, cy0);
      ctx.lineTo(cx0 + 2, cy0);
    }
    ctx.stroke();

    // Inner road surface
    ctx.strokeStyle = isPaved ? "#c8c0b2" : "#bc925b";
    ctx.lineWidth = roadW;
    ctx.stroke();

    if (isPaved) {
      ctx.fillStyle = "#ece4d3";
      ctx.fillRect(cx0 - 1, cy0 - 0.8, 2, 1.6);
    }
  }

  _drawAutoCanal(ctx, ox, oy, cx, cy, lx, ly) {
    const isWet = (dx, dy) => {
      const nb = this._getNeighborStruct(cx, cy, lx + dx, ly + dy);
      return nb.struct === "canal" || nb.struct === "bridge" || nb.biome === "river";
    };
    const nN = isWet(0, -1);
    const nS = isWet(0, 1);
    const nW = isWet(-1, 0);
    const nE = isWet(1, 0);

    const cx0 = ox;
    const cy0 = oy + HALF_H;

    // Stone channel wall
    ctx.lineCap = "round";
    ctx.strokeStyle = "#8a8276";
    ctx.lineWidth = 7.4;
    ctx.beginPath();
    if (nN) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox + HALF_W * 0.5, oy + HALF_H * 0.5); }
    if (nS) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox - HALF_W * 0.5, oy + HALF_H * 1.5); }
    if (nE) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox + HALF_W * 0.5, oy + HALF_H * 1.5); }
    if (nW) { ctx.moveTo(cx0, cy0); ctx.lineTo(ox - HALF_W * 0.5, oy + HALF_H * 0.5); }
    if (!nN && !nS && !nE && !nW) {
      ctx.moveTo(cx0 - 3, cy0);
      ctx.lineTo(cx0 + 3, cy0);
    }
    ctx.stroke();

    // Flowing canal water
    ctx.strokeStyle = "#2ca4b5";
    ctx.lineWidth = 4.6;
    ctx.stroke();

    ctx.fillStyle = "#8af2fc";
    ctx.fillRect(cx0 - 1.5, cy0 - 0.6, 3, 1.2);
  }

  _drawBridge(ctx, ox, oy, cx, cy, lx, ly) {
    const nW = isRoadLike(this._getNeighborStruct(cx, cy, lx - 1, ly).struct);
    const nE = isRoadLike(this._getNeighborStruct(cx, cy, lx + 1, ly).struct);
    const ew = nW || nE;

    // Arch shadow over river water
    ctx.fillStyle = "rgba(8, 22, 28, 0.55)";
    ctx.beginPath();
    ctx.ellipse(ox, oy + HALF_H + 1.5, 6.5, 3, 0, 0, Math.PI * 2);
    ctx.fill();

    // Stone bridge span
    ctx.strokeStyle = "#5c5042";
    ctx.lineWidth = 7;
    ctx.lineCap = "butt";
    ctx.beginPath();
    if (ew) {
      ctx.moveTo(ox - HALF_W * 0.65, oy + HALF_H * 0.35 - 1.5);
      ctx.quadraticCurveTo(ox, oy + HALF_H - 4.5, ox + HALF_W * 0.65, oy + HALF_H * 1.65 - 1.5);
    } else {
      ctx.moveTo(ox + HALF_W * 0.65, oy + HALF_H * 0.35 - 1.5);
      ctx.quadraticCurveTo(ox, oy + HALF_H - 4.5, ox - HALF_W * 0.65, oy + HALF_H * 1.65 - 1.5);
    }
    ctx.stroke();

    ctx.strokeStyle = "#dfd4be";
    ctx.lineWidth = 4.4;
    ctx.stroke();

    // Parapet highlight dots
    ctx.fillStyle = "#fff4dc";
    ctx.fillRect(ox - 1.5, oy + HALF_H - 3.8, 3, 1.4);
  }

  _drawMineralOutcrop(ctx, ox, oy, depKey, rich, boosted) {
    const meta = DEPOSIT_META[depKey];
    if (!meta) return;
    const cy = oy + HALF_H;

    if (depKey === "oil") {
      // Iridescent dark tar seep pool
      ctx.fillStyle = "#1c1528";
      ctx.beginPath();
      ctx.ellipse(ox, cy, 5.5, 2.8, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = boosted ? meta.glow : meta.color;
      ctx.beginPath();
      ctx.ellipse(ox - 1, cy - 0.5, 3.2, 1.4, 0, 0, Math.PI * 2);
      ctx.fill();
      return;
    }

    // Rock base
    ctx.fillStyle = "#3a3530";
    ctx.beginPath();
    ctx.moveTo(ox - 4.5, cy + 1.5);
    ctx.lineTo(ox - 1.5, cy - 3.5);
    ctx.lineTo(ox + 3, cy - 2.5);
    ctx.lineTo(ox + 5, cy + 1.5);
    ctx.closePath();
    ctx.fill();

    // Glowing mineral crystal facets
    ctx.fillStyle = meta.color;
    ctx.beginPath();
    ctx.moveTo(ox - 2.5, cy);
    ctx.lineTo(ox - 0.5, cy - (boosted ? 6.5 : 4.8) - rich * 2);
    ctx.lineTo(ox + 1.5, cy);
    ctx.closePath();
    ctx.fill();

    ctx.fillStyle = meta.glow;
    ctx.fillRect(ox - 1, cy - (boosted ? 5.5 : 4), 1.6, 2.2);
    ctx.fillRect(ox + 1.8, cy - 2.2, 1.5, 1.5);
  }

  _drawVegetation(ctx, ox, oy, vegKey, wx, wy, alpha = 1) {
    ctx.save();
    ctx.globalAlpha = alpha;
    const cy = oy + HALF_H;
    const h = tileHash(wx, wy);

    if (vegKey === "timber") {
      // 2-3 layered pixel-crisp hardwood trees
      const trees = [
        { dx: -3.2 + h * 1.4, dy: -0.6, s: 1.0 },
        { dx: 2.8 - h * 1.1, dy: 0.6, s: 0.88 },
      ];
      for (const t of trees) {
        const tx = ox + t.dx;
        const ty = cy + t.dy;
        // Shadow
        ctx.fillStyle = "rgba(12, 16, 10, 0.35)";
        ctx.fillRect(tx - 2.5, ty, 5.5, 1.8);
        // Trunk
        ctx.fillStyle = "#5c3f26";
        ctx.fillRect(tx - 0.7, ty - 3.5 * t.s, 1.5, 4 * t.s);
        // Layered olive-emerald canopy
        ctx.fillStyle = "#2b4a24";
        ctx.beginPath();
        ctx.arc(tx, ty - 5.2 * t.s, 3.6 * t.s, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#4d7c3a";
        ctx.beginPath();
        ctx.arc(tx - 0.8, ty - 6.2 * t.s, 2.6 * t.s, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#76a852";
        ctx.fillRect(tx - 1.6, ty - 7.5 * t.s, 2.2, 1.5);
      }
    } else if (vegKey === "grain") {
      // Neat diagonal golden-green crop furrows
      ctx.strokeStyle = "#8eb844";
      ctx.lineWidth = 1.2;
      for (let i = -2; i <= 2; i++) {
        ctx.beginPath();
        ctx.moveTo(ox - 5 + i * 1.5, cy - 1 + i * 0.8);
        ctx.lineTo(ox + 1 + i * 1.5, cy - 4 + i * 0.8);
        ctx.stroke();
      }
      ctx.fillStyle = "#e6c456";
      ctx.fillRect(ox - 2.5, cy - 2.5, 1.4, 1.4);
      ctx.fillRect(ox + 1.2, cy - 1.2, 1.4, 1.4);
    } else if (vegKey === "reed") {
      // Slender teal-jade salt reeds
      ctx.strokeStyle = "#46b8a4";
      ctx.lineWidth = 1.1;
      for (const dx of [-3.5, -1.2, 1.4, 3.4]) {
        const rh = 4.5 + ((wx + wy + dx) % 2);
        ctx.beginPath();
        ctx.moveTo(ox + dx, cy + 1);
        ctx.lineTo(ox + dx + 0.5, cy - rh);
        ctx.stroke();
      }
    } else if (vegKey === "mycelia") {
      ctx.fillStyle = "#e8a840";
      ctx.beginPath();
      ctx.arc(ox - 1.5, cy - 1.5, 2.2, Math.PI, 0);
      ctx.fill();
      ctx.fillStyle = "#c974e8";
      ctx.beginPath();
      ctx.arc(ox + 2.2, cy - 0.5, 1.8, Math.PI, 0);
      ctx.fill();
    } else if (vegKey === "wild_grass") {
      ctx.strokeStyle = "#9db552";
      ctx.lineWidth = 0.9;
      ctx.beginPath();
      ctx.moveTo(ox - 2.5, cy + 0.5);
      ctx.lineTo(ox - 3.2, cy - 2.2);
      ctx.moveTo(ox + 1.5, cy + 1.0);
      ctx.lineTo(ox + 2.2, cy - 1.8);
      ctx.stroke();
    } else if (vegKey === "hemp") {
      ctx.strokeStyle = "#76a85c";
      ctx.lineWidth = 1.0;
      for (const dx of [-2.4, 0, 2.4]) {
        ctx.beginPath();
        ctx.moveTo(ox + dx, cy + 1);
        ctx.lineTo(ox + dx, cy - 3.6);
        ctx.stroke();
      }
    } else if (vegKey === "orchard") {
      for (const dx of [-3.2, 2.6]) {
        ctx.fillStyle = "#5c3f26";
        ctx.fillRect(ox + dx - 0.5, cy - 3, 1.2, 3.2);
        ctx.fillStyle = "#4d8a3a";
        ctx.beginPath();
        ctx.arc(ox + dx, cy - 4.8, 2.8, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#f2a449";
        ctx.fillRect(ox + dx - 1, cy - 5.4, 1.2, 1.2);
        ctx.fillRect(ox + dx + 0.8, cy - 4.2, 1.2, 1.2);
      }
    }
    ctx.restore();
  }

  _drawIsoBox(ctx, cx, baseY, hw, hh, h, topCol, leftCol, rightCol) {
    // Left face
    ctx.fillStyle = leftCol;
    ctx.beginPath();
    ctx.moveTo(cx - hw, baseY);
    ctx.lineTo(cx, baseY + hh);
    ctx.lineTo(cx, baseY + hh - h);
    ctx.lineTo(cx - hw, baseY - h);
    ctx.closePath();
    ctx.fill();

    // Right face
    ctx.fillStyle = rightCol;
    ctx.beginPath();
    ctx.moveTo(cx, baseY + hh);
    ctx.lineTo(cx + hw, baseY);
    ctx.lineTo(cx + hw, baseY - h);
    ctx.lineTo(cx, baseY + hh - h);
    ctx.closePath();
    ctx.fill();

    // Top face
    ctx.fillStyle = topCol;
    ctx.beginPath();
    ctx.moveTo(cx, baseY - hh - h);
    ctx.lineTo(cx + hw, baseY - h);
    ctx.lineTo(cx, baseY + hh - h);
    ctx.lineTo(cx - hw, baseY - h);
    ctx.closePath();
    ctx.fill();
  }

  _drawBuilding(ctx, ox, oy, kind, factionCol, wx, wy) {
    const cy = oy + HALF_H;

    // Ground cast shadow
    ctx.fillStyle = "rgba(10, 8, 6, 0.36)";
    ctx.beginPath();
    ctx.ellipse(ox + 1.5, cy + 1.2, 7.5, 3.6, 0, 0, Math.PI * 2);
    ctx.fill();

    switch (kind) {
      case "settlement_hall": {
        // Grand two-tier sandstone citadel + faction roof & pennant
        this._drawIsoBox(ctx, ox, cy + 1, 9, 4.5, 8, "#e6d2a8", "#bfa57a", "#8f7956");
        this._drawIsoBox(ctx, ox, cy - 6, 5.5, 2.8, 7, factionCol, "#a6895c", "#786240");
        // Flagpole & fluttering faction banner
        ctx.strokeStyle = "#f4e6c4";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(ox, cy - 15);
        ctx.lineTo(ox, cy - 23);
        ctx.stroke();
        ctx.fillStyle = factionCol;
        ctx.fillRect(ox + 0.5, cy - 23, 6, 3.5);
        // Warm arched gate
        ctx.fillStyle = "#ffe084";
        ctx.fillRect(ox - 1.5, cy - 2, 3, 3.5);
        break;
      }

      case "house": {
        this._drawIsoBox(ctx, ox, cy + 1, 6.2, 3.1, 6, "#d9b88a", "#b89568", "#876b48");
        // Pitched terracotta gable roof
        ctx.fillStyle = "#c96244";
        ctx.beginPath();
        ctx.moveTo(ox, cy - 10.5);
        ctx.lineTo(ox + 6.8, cy - 5);
        ctx.lineTo(ox, cy - 1.8);
        ctx.lineTo(ox - 6.8, cy - 5);
        ctx.closePath();
        ctx.fill();
        // Warm window
        ctx.fillStyle = "#ffd972";
        ctx.fillRect(ox + 1.5, cy - 2.5, 2, 2);
        break;
      }

      case "granary": {
        // Domed cylindrical grain silo
        ctx.fillStyle = "#c4a36a";
        ctx.fillRect(ox - 5, cy - 8, 10, 9);
        ctx.fillStyle = "#94794a";
        ctx.fillRect(ox, cy - 8, 5, 9);
        // Bronze hoop
        ctx.fillStyle = "#e8b44c";
        ctx.fillRect(ox - 5.2, cy - 4, 10.4, 1.5);
        // Domed top
        ctx.fillStyle = "#edd098";
        ctx.beginPath();
        ctx.arc(ox, cy - 8, 5, Math.PI, 0);
        ctx.fill();
        break;
      }

      case "farm_plot": {
        // Irrigated crop terrace + low fence
        ctx.fillStyle = "#5c4a2e";
        ctx.beginPath();
        ctx.moveTo(ox, oy + 1.5);
        ctx.lineTo(ox + 8.5, cy);
        ctx.lineTo(ox, oy + TILE_H - 1.5);
        ctx.lineTo(ox - 8.5, cy);
        ctx.closePath();
        ctx.fill();
        ctx.strokeStyle = "#88c94e";
        ctx.lineWidth = 1.4;
        for (let i = -2; i <= 2; i++) {
          ctx.beginPath();
          ctx.moveTo(ox - 4.5 + i * 1.4, cy + i * 0.7);
          ctx.lineTo(ox + 2.5 + i * 1.4, cy - 3 + i * 0.7);
          ctx.stroke();
        }
        // Tiny water ditch
        ctx.strokeStyle = "#48c9d8";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(ox - 5, cy + 1);
        ctx.lineTo(ox + 1, cy + 4);
        ctx.stroke();
        break;
      }

      case "pasture_pen": {
        // Split-rail fenced paddock + golden hay trough
        ctx.strokeStyle = "#a67c46";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(ox, oy + 1.5);
        ctx.lineTo(ox + 8, cy);
        ctx.lineTo(ox, oy + TILE_H - 1.5);
        ctx.lineTo(ox - 8, cy);
        ctx.closePath();
        ctx.stroke();
        // Hay bale
        ctx.fillStyle = "#e8c454";
        ctx.fillRect(ox - 2.5, cy - 2.5, 4.5, 2.8);
        ctx.fillStyle = "#b89432";
        ctx.fillRect(ox - 2.5, cy, 4.5, 1.2);
        break;
      }

      case "mine_shaft": {
        // Dark shaft pit + timber A-frame headframe + ore pile
        ctx.fillStyle = "#161310";
        ctx.beginPath();
        ctx.ellipse(ox, cy + 0.5, 5, 2.5, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = "#9c6d3e";
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(ox - 4.5, cy + 1);
        ctx.lineTo(ox, cy - 13);
        ctx.lineTo(ox + 4.5, cy + 1);
        ctx.moveTo(ox - 2.6, cy - 5);
        ctx.lineTo(ox + 2.6, cy - 5);
        ctx.stroke();
        // Pulley wheel
        ctx.strokeStyle = "#d4d0c8";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.arc(ox, cy - 11.5, 2.1, 0, Math.PI * 2);
        ctx.stroke();
        // Ore pile
        ctx.fillStyle = "#e87842";
        ctx.fillRect(ox + 3, cy - 1, 3.2, 2.2);
        break;
      }

      case "quarry_pit": {
        // Stepped recessed limestone excavation
        ctx.fillStyle = "#9c968a";
        ctx.beginPath();
        ctx.moveTo(ox, oy + 1);
        ctx.lineTo(ox + 8.5, cy);
        ctx.lineTo(ox, oy + TILE_H - 1);
        ctx.lineTo(ox - 8.5, cy);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#686258";
        ctx.beginPath();
        ctx.moveTo(ox, oy + 3);
        ctx.lineTo(ox + 5.5, cy);
        ctx.lineTo(ox, oy + TILE_H - 3);
        ctx.lineTo(ox - 5.5, cy);
        ctx.closePath();
        ctx.fill();
        // Wooden crane jib
        ctx.strokeStyle = "#c49454";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(ox - 4, cy);
        ctx.lineTo(ox - 4, cy - 8);
        ctx.lineTo(ox + 2.5, cy - 6);
        ctx.stroke();
        break;
      }

      case "sawmill": {
        this._drawIsoBox(ctx, ox - 1, cy, 5.5, 2.8, 5.5, "#b3844e", "#8f6538", "#694826");
        // Stacked logs beside shed
        ctx.fillStyle = "#7a522a";
        ctx.fillRect(ox + 2.5, cy - 1.5, 4.5, 1.5);
        ctx.fillRect(ox + 3, cy - 3.2, 4, 1.5);
        ctx.fillStyle = "#d9b07a";
        ctx.fillRect(ox + 2.5, cy - 1.5, 1.2, 1.5);
        ctx.fillRect(ox + 3, cy - 3.2, 1.2, 1.5);
        break;
      }

      case "kiln": {
        // Beehive brick kiln with glowing firebox
        ctx.fillStyle = "#b5523b";
        ctx.beginPath();
        ctx.arc(ox, cy - 2, 5.5, Math.PI, 0);
        ctx.lineTo(ox + 5.5, cy + 2);
        ctx.lineTo(ox - 5.5, cy + 2);
        ctx.closePath();
        ctx.fill();
        // Chimney flue
        ctx.fillStyle = "#753425";
        ctx.fillRect(ox - 1.5, cy - 10, 3, 3.5);
        // Glowing firebox mouth
        ctx.fillStyle = "#ffae38";
        ctx.beginPath();
        ctx.arc(ox, cy + 1.2, 2.1, Math.PI, 0);
        ctx.fill();
        break;
      }

      case "workshop": {
        this._drawIsoBox(ctx, ox, cy + 1, 7, 3.5, 6.5, "#8a8278", "#6e665c", "#524c44");
        // Copper awning
        ctx.fillStyle = "#48bfb0";
        ctx.fillRect(ox - 5.5, cy - 3.5, 5, 1.8);
        // Tall brick smokestack
        ctx.fillStyle = "#9e4d3a";
        ctx.fillRect(ox + 2.5, cy - 14.5, 2.8, 9);
        ctx.fillStyle = "#3a2e28";
        ctx.fillRect(ox + 2.5, cy - 15.2, 2.8, 1.2);
        break;
      }

      case "bazaar": {
        // Colorful striped awnings around market plaza
        ctx.fillStyle = "#b8a382";
        ctx.beginPath();
        ctx.moveTo(ox, oy + 1.5);
        ctx.lineTo(ox + 8.5, cy);
        ctx.lineTo(ox, oy + TILE_H - 1.5);
        ctx.lineTo(ox - 8.5, cy);
        ctx.closePath();
        ctx.fill();
        // Left ochre-cream tent
        ctx.fillStyle = "#e09a3e";
        ctx.fillRect(ox - 6.5, cy - 5.5, 5.5, 3.2);
        ctx.fillStyle = "#fff1c9";
        ctx.fillRect(ox - 4.5, cy - 5.5, 1.6, 3.2);
        // Right teal-crimson tent
        ctx.fillStyle = "#48bfb0";
        ctx.fillRect(ox + 1, cy - 4.8, 5.5, 3.2);
        ctx.fillStyle = "#e2584f";
        ctx.fillRect(ox + 3, cy - 4.8, 1.6, 3.2);
        break;
      }

      case "well_pump": {
        // Circular stone cistern + wooden pulley frame
        ctx.fillStyle = "#948e82";
        ctx.beginPath();
        ctx.ellipse(ox, cy, 4.8, 2.6, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#38c6d8";
        ctx.beginPath();
        ctx.ellipse(ox, cy - 0.6, 3.2, 1.5, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = "#8f6538";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(ox - 3.5, cy);
        ctx.lineTo(ox - 3.5, cy - 7.5);
        ctx.lineTo(ox + 3.5, cy - 7.5);
        ctx.lineTo(ox + 3.5, cy);
        ctx.stroke();
        break;
      }

      case "ruin_site": {
        // Ancient violet-slate monolith pillars & broken arch
        ctx.fillStyle = "#5c506b";
        ctx.fillRect(ox - 5, cy - 10, 2.6, 11);
        ctx.fillRect(ox + 2.2, cy - 7.5, 2.6, 8.5);
        ctx.fillStyle = "#8a789e";
        ctx.fillRect(ox - 5.5, cy - 11.2, 6, 1.8);
        // Faint golden salvage glint
        ctx.fillStyle = "#f2c649";
        ctx.fillRect(ox - 1, cy - 2, 1.8, 1.8);
        break;
      }

      case "oil_derrick": {
        // Tall dark-steel lattice derrick tower + tar sump
        ctx.fillStyle = "#1a1624";
        ctx.beginPath();
        ctx.ellipse(ox, cy + 1, 5.5, 2.6, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = "#5b626e";
        ctx.lineWidth = 1.3;
        ctx.beginPath();
        ctx.moveTo(ox - 4.2, cy + 1);
        ctx.lineTo(ox - 1.2, cy - 18);
        ctx.lineTo(ox + 1.2, cy - 18);
        ctx.lineTo(ox + 4.2, cy + 1);
        ctx.moveTo(ox - 3.2, cy - 5);
        ctx.lineTo(ox + 3.2, cy - 5);
        ctx.moveTo(ox - 2.2, cy - 11);
        ctx.lineTo(ox + 2.2, cy - 11);
        ctx.stroke();
        // Crown beacon
        ctx.fillStyle = "#e87838";
        ctx.fillRect(ox - 1, cy - 19.5, 2, 2);
        break;
      }

      case "power_pole": {
        // Slender timber & dark-iron pylon with horizontal crossarm + glowing cyan ceramic insulators
        const pwr = this.overlay === "power";
        // Base footing
        ctx.fillStyle = "#3a3228";
        ctx.fillRect(ox - 2.2, cy - 0.5, 4.4, 2.0);
        // Slender timber/iron mast
        ctx.strokeStyle = "#8f6b40";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(ox, cy + 1.0);
        ctx.lineTo(ox, cy - 16.5);
        ctx.stroke();
        // Dark iron diagonal struts
        ctx.strokeStyle = "#5c6670";
        ctx.lineWidth = 1.0;
        ctx.beginPath();
        ctx.moveTo(ox - 2.0, cy + 0.8);
        ctx.lineTo(ox, cy - 11.5);
        ctx.lineTo(ox + 2.0, cy + 0.8);
        ctx.moveTo(ox - 2.6, cy - 11.0);
        ctx.lineTo(ox, cy - 13.6);
        ctx.lineTo(ox + 2.6, cy - 11.0);
        ctx.stroke();
        // Horizontal crossarm
        ctx.strokeStyle = "#b88c52";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(ox - 6.0, cy - 13.6);
        ctx.lineTo(ox + 6.0, cy - 13.6);
        ctx.stroke();
        // Glowing cyan ceramic insulators
        if (pwr) {
          ctx.fillStyle = "rgba(84, 248, 255, 0.35)";
          ctx.beginPath();
          ctx.arc(ox - 5.2, cy - 14.2, 2.6, 0, Math.PI * 2);
          ctx.arc(ox + 5.2, cy - 14.2, 2.6, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.fillStyle = "#4cf5ff";
        ctx.fillRect(ox - 6.2, cy - 15.2, 2.0, 2.0);
        ctx.fillRect(ox - 1.0, cy - 15.6, 2.0, 1.8);
        ctx.fillRect(ox + 4.2, cy - 15.2, 2.0, 2.0);
        ctx.fillStyle = "#e6ffff";
        ctx.fillRect(ox - 5.6, cy - 14.8, 1.0, 1.0);
        ctx.fillRect(ox + 4.7, cy - 14.8, 1.0, 1.0);
        break;
      }

      case "cartwright": {
        // Open timber wheelwright shed with spoked wooden wheel propped outside + wood shavings
        // Packed earth / wood-shaving yard specks
        ctx.fillStyle = "#e6c373";
        ctx.fillRect(ox - 6.2, cy + 0.6, 2.0, 1.1);
        ctx.fillRect(ox - 3.4, cy + 2.0, 2.4, 1.0);
        ctx.fillRect(ox + 1.0, cy + 2.4, 2.2, 1.0);
        ctx.fillStyle = "#c9964c";
        ctx.fillRect(ox - 4.8, cy + 1.3, 1.5, 1.0);
        ctx.fillRect(ox + 3.2, cy + 1.4, 1.6, 1.0);
        // Back wall & timber workbench inside open shed
        this._drawIsoBox(ctx, ox - 1.4, cy - 0.5, 5.2, 2.6, 5.2, "#8c6135", "#694524", "#4d3118");
        // Open-front recessed dark interior & sawhorse bench
        ctx.fillStyle = "#26180d";
        ctx.fillRect(ox - 5.2, cy - 4.0, 5.6, 4.2);
        ctx.fillStyle = "#c99455";
        ctx.fillRect(ox - 4.4, cy - 1.8, 4.2, 1.2);
        // Timber corner posts
        ctx.fillStyle = "#a6753f";
        ctx.fillRect(ox - 5.8, cy - 6.4, 1.2, 6.8);
        ctx.fillRect(ox + 0.6, cy - 5.6, 1.2, 6.2);
        // Slanted plank roof overhanging open front
        ctx.fillStyle = "#b88246";
        ctx.beginPath();
        ctx.moveTo(ox - 1.6, cy - 10.2);
        ctx.lineTo(ox + 4.8, cy - 6.2);
        ctx.lineTo(ox - 1.2, cy - 3.2);
        ctx.lineTo(ox - 7.4, cy - 6.6);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#e0b06e";
        ctx.fillRect(ox - 4.8, cy - 7.6, 6.4, 1.1);
        // Large spoked wooden wagon wheel propped outside on the right
        const wx0 = ox + 4.8;
        const wy0 = cy - 2.6;
        ctx.strokeStyle = "#59381c";
        ctx.lineWidth = 2.0;
        ctx.beginPath();
        ctx.arc(wx0, wy0, 3.6, 0, Math.PI * 2);
        ctx.stroke();
        ctx.strokeStyle = "#d9a256";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.arc(wx0, wy0, 3.4, 0, Math.PI * 2);
        ctx.moveTo(wx0 - 3.2, wy0);
        ctx.lineTo(wx0 + 3.2, wy0);
        ctx.moveTo(wx0, wy0 - 3.2);
        ctx.lineTo(wx0, wy0 + 3.2);
        ctx.moveTo(wx0 - 2.2, wy0 - 2.2);
        ctx.lineTo(wx0 + 2.2, wy0 + 2.2);
        ctx.moveTo(wx0 + 2.2, wy0 - 2.2);
        ctx.lineTo(wx0 - 2.2, wy0 + 2.2);
        ctx.stroke();
        ctx.fillStyle = "#ffe099";
        ctx.fillRect(wx0 - 0.8, wy0 - 0.8, 1.6, 1.6);
        break;
      }

      case "boiler_house": {
        // Riveted dark-iron horizontal cylindrical boiler + red brick chimney + glowing orange firebox
        // Masonry stone foundation cradle
        this._drawIsoBox(ctx, ox, cy + 1.2, 7.6, 3.8, 3.0, "#756d63", "#575049", "#3d3833");
        // Red brick chimney stack at back-right (billowing white steam rises from here)
        ctx.fillStyle = "#a84432";
        ctx.fillRect(ox + 2.4, cy - 16.2, 3.4, 13.6);
        ctx.fillStyle = "#7a2f22";
        ctx.fillRect(ox + 4.4, cy - 16.2, 1.4, 13.6);
        // Chimney stone collar & soot rim
        ctx.fillStyle = "#d9cbb4";
        ctx.fillRect(ox + 2.0, cy - 16.6, 4.2, 1.3);
        ctx.fillStyle = "#2b2420";
        ctx.fillRect(ox + 2.4, cy - 17.2, 3.4, 0.9);
        // Riveted dark-iron horizontal cylindrical boiler barrel
        ctx.fillStyle = "#2d323a";
        ctx.fillRect(ox - 6.4, cy - 9.2, 10.6, 6.8);
        ctx.beginPath();
        ctx.arc(ox - 6.4, cy - 5.8, 3.4, Math.PI * 0.5, Math.PI * 1.5);
        ctx.arc(ox + 4.2, cy - 5.8, 3.4, -Math.PI * 0.5, Math.PI * 0.5);
        ctx.fill();
        // Metallic upper sheen along barrel
        ctx.fillStyle = "#5c6573";
        ctx.fillRect(ox - 6.0, cy - 8.4, 9.8, 1.8);
        // Iron boiler straps & bright rivet pips
        ctx.fillStyle = "#191c22";
        ctx.fillRect(ox - 3.6, cy - 9.3, 1.2, 7.0);
        ctx.fillRect(ox + 0.6, cy - 9.3, 1.2, 7.0);
        ctx.fillStyle = "#a9b4c2";
        ctx.fillRect(ox - 3.3, cy - 8.4, 0.8, 0.8);
        ctx.fillRect(ox - 3.3, cy - 5.8, 0.8, 0.8);
        ctx.fillRect(ox + 0.9, cy - 8.4, 0.8, 0.8);
        ctx.fillRect(ox + 0.9, cy - 5.8, 0.8, 0.8);
        // Brass steam dome & pressure pipe on top
        ctx.fillStyle = "#d9a23b";
        ctx.fillRect(ox - 2.2, cy - 11.8, 3.2, 2.6);
        ctx.fillStyle = "#ffe082";
        ctx.fillRect(ox - 1.8, cy - 11.6, 1.4, 1.2);
        ctx.strokeStyle = "#e0a848";
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(ox + 1.0, cy - 10.5);
        ctx.lineTo(ox + 2.8, cy - 10.5);
        ctx.stroke();
        // Glowing molten-orange arched firebox at boiler base
        ctx.fillStyle = "#240d06";
        ctx.beginPath();
        ctx.arc(ox - 2.6, cy - 1.2, 2.4, Math.PI, 0);
        ctx.lineTo(ox - 0.2, cy + 1.2);
        ctx.lineTo(ox - 5.0, cy + 1.2);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#ff6d1c";
        ctx.beginPath();
        ctx.arc(ox - 2.6, cy - 1.0, 1.8, Math.PI, 0);
        ctx.lineTo(ox - 0.8, cy + 0.9);
        ctx.lineTo(ox - 4.4, cy + 0.9);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#ffe570";
        ctx.fillRect(ox - 3.4, cy - 1.1, 1.6, 1.4);
        break;
      }

      case "dynamo": {
        // Brass/copper-coil turbine hall with tall insulator spires + electric cyan-gold core
        const pwr = this.overlay === "power";
        // Heavy slate-and-iron generator plinth
        this._drawIsoBox(ctx, ox, cy + 1.4, 8.2, 4.1, 5.4, "#4b5563", "#343b46", "#232830");
        // Copper-wound turbine coil drum across upper hall
        ctx.fillStyle = "#b85d2e";
        ctx.fillRect(ox - 5.6, cy - 9.8, 11.2, 5.6);
        // Wound copper coil striations
        ctx.fillStyle = "#e88a48";
        for (let i = -4.2; i <= 4.2; i += 2.1) {
          ctx.fillRect(ox + i, cy - 9.6, 1.1, 5.2);
        }
        // Polished brass end-caps & commutator rings
        ctx.fillStyle = "#e6b84c";
        ctx.fillRect(ox - 6.6, cy - 10.2, 1.8, 6.4);
        ctx.fillRect(ox + 4.8, cy - 10.2, 1.8, 6.4);
        ctx.fillStyle = "#fff0a8";
        ctx.fillRect(ox - 6.4, cy - 9.6, 1.0, 2.2);
        ctx.fillRect(ox + 5.0, cy - 9.6, 1.0, 2.2);
        // Glowing cyan-electric induction core window on facade
        ctx.fillStyle = "#082026";
        ctx.fillRect(ox - 3.4, cy - 3.2, 6.8, 2.6);
        ctx.fillStyle = pwr ? "#78ffff" : "#4cf2f0";
        ctx.fillRect(ox - 2.8, cy - 2.7, 5.6, 1.6);
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(ox - 1.4, cy - 2.4, 2.8, 0.9);
        // Tall twin brass-and-ceramic insulator spires
        for (const sx of [-4.0, 4.0]) {
          ctx.fillStyle = "#d4a442";
          ctx.fillRect(ox + sx - 0.8, cy - 17.6, 1.6, 7.6);
          // Ceramic insulator discs
          ctx.fillStyle = "#5cfaff";
          ctx.fillRect(ox + sx - 1.8, cy - 14.2, 3.6, 1.2);
          ctx.fillRect(ox + sx - 1.5, cy - 16.2, 3.0, 1.1);
          // Glowing spire tip
          ctx.fillStyle = pwr ? "#ffffff" : "#ffe678";
          ctx.fillRect(ox + sx - 1.0, cy - 18.6, 2.0, 1.6);
        }
        break;
      }

      case "bakery": {
        // Warm terracotta-brick bakehouse with pitched ochre roof, chimney & arched hearth glow
        this._drawIsoBox(ctx, ox, cy + 1, 7.2, 3.6, 6.2, "#de8a5a", "#c26a42", "#8f4a2c");
        // Pitched terracotta-ochre gable roof
        ctx.fillStyle = "#e09c52";
        ctx.beginPath();
        ctx.moveTo(ox, cy - 11.2);
        ctx.lineTo(ox + 7.6, cy - 5.2);
        ctx.lineTo(ox, cy - 1.8);
        ctx.lineTo(ox - 7.6, cy - 5.2);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#b86b35";
        ctx.beginPath();
        ctx.moveTo(ox, cy - 11.2);
        ctx.lineTo(ox + 7.6, cy - 5.2);
        ctx.lineTo(ox, cy - 1.8);
        ctx.closePath();
        ctx.fill();
        // Stubby brick oven chimney (soft white puff rises from here)
        ctx.fillStyle = "#9c4e32";
        ctx.fillRect(ox + 2.6, cy - 13.4, 2.6, 5.2);
        ctx.fillStyle = "#e8d8c0";
        ctx.fillRect(ox + 2.4, cy - 14.0, 3.0, 1.0);
        // Arched glowing hearth door on front-left facade
        ctx.fillStyle = "#4a2212";
        ctx.beginPath();
        ctx.arc(ox - 2.6, cy - 1.1, 2.3, Math.PI, 0);
        ctx.lineTo(ox - 0.3, cy + 1.2);
        ctx.lineTo(ox - 4.9, cy + 1.2);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#ffbe48";
        ctx.beginPath();
        ctx.arc(ox - 2.6, cy - 0.8, 1.6, Math.PI, 0);
        ctx.lineTo(ox - 1.0, cy + 1.0);
        ctx.lineTo(ox - 4.2, cy + 1.0);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#fff2ad";
        ctx.fillRect(ox - 3.3, cy - 0.8, 1.4, 1.2);
        // Warm loaf counter window
        ctx.fillStyle = "#f2d896";
        ctx.fillRect(ox + 1.8, cy - 2.2, 2.4, 1.6);
        break;
      }

      case "apothecary": {
        // Pale sandstone clinic with verdigris teal herbal dome & emerald cross/leaf sign
        this._drawIsoBox(ctx, ox, cy + 1, 7.0, 3.5, 6.2, "#ece2cb", "#cfc2a5", "#9f9277");
        // Verdigris teal herbal dome
        ctx.fillStyle = "#2b9488";
        ctx.beginPath();
        ctx.arc(ox, cy - 6.0, 4.9, Math.PI, 0);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#52d1c0";
        ctx.beginPath();
        ctx.arc(ox - 1.1, cy - 6.8, 3.0, Math.PI, 0);
        ctx.fill();
        // Brass herbal finial
        ctx.fillStyle = "#f0c451";
        ctx.fillRect(ox - 0.7, cy - 12.6, 1.4, 2.2);
        // Emerald apothecary cross/leaf emblem on facade
        ctx.fillStyle = "#0e291d";
        ctx.fillRect(ox - 4.4, cy - 3.9, 3.4, 3.4);
        ctx.fillStyle = "#3ee888";
        ctx.fillRect(ox - 3.1, cy - 3.5, 0.9, 2.6);
        ctx.fillRect(ox - 4.0, cy - 2.6, 2.7, 0.9);
        // Glowing herb jar window on right wall
        ctx.fillStyle = "#8ff7be";
        ctx.fillRect(ox + 2.0, cy - 2.4, 2.2, 1.8);
        break;
      }

      case "foundry": {
        // Dark iron-ribbed smelter with glowing molten-orange furnace slit & tall slag stack
        this._drawIsoBox(ctx, ox, cy + 1.2, 7.8, 3.9, 7.6, "#58555d", "#3c3941", "#26242b");
        // Heavy vertical iron ribs on walls
        ctx.fillStyle = "#76737d";
        ctx.fillRect(ox - 5.4, cy - 6.2, 1.0, 6.5);
        ctx.fillRect(ox - 2.2, cy - 4.8, 1.0, 6.8);
        ctx.fillRect(ox + 1.8, cy - 4.8, 1.0, 6.6);
        ctx.fillRect(ox + 5.0, cy - 6.2, 1.0, 6.2);
        // Tall dark-iron smokestack (ember smoke rises here)
        ctx.fillStyle = "#2b2830";
        ctx.fillRect(ox + 2.2, cy - 17.0, 3.2, 10.5);
        ctx.fillStyle = "#e87838";
        ctx.fillRect(ox + 2.2, cy - 17.5, 3.2, 1.2);
        // Glowing molten-orange furnace slit
        ctx.fillStyle = "#1a0b06";
        ctx.fillRect(ox - 5.2, cy - 2.2, 4.4, 2.4);
        ctx.fillStyle = "#ff681a";
        ctx.fillRect(ox - 4.8, cy - 1.8, 3.6, 1.7);
        ctx.fillStyle = "#ffe066";
        ctx.fillRect(ox - 4.1, cy - 1.4, 2.2, 0.9);
        // Slag vent glow on right facade
        ctx.fillStyle = "#ff8533";
        ctx.fillRect(ox + 1.4, cy - 1.5, 2.2, 1.1);
        break;
      }

      case "scribe_hall": {
        // Ochre-and-brass tiered scriptorium dome with slate roof & warm lantern glow
        this._drawIsoBox(ctx, ox, cy + 1.2, 7.6, 3.8, 6.4, "#dfc07d", "#ba9553", "#8a6c38");
        // Slate stepped roof tier
        this._drawIsoBox(ctx, ox, cy - 5.0, 5.2, 2.6, 3.6, "#66778a", "#4a5869", "#343f4d");
        // Brass scriptorium dome & spire
        ctx.fillStyle = "#d9a63c";
        ctx.beginPath();
        ctx.arc(ox, cy - 9.4, 3.6, Math.PI, 0);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#ffe68a";
        ctx.fillRect(ox - 0.7, cy - 15.0, 1.4, 2.6);
        ctx.fillRect(ox - 1.8, cy - 11.4, 1.4, 1.2);
        // Warm lantern glow archway & clerestory windows
        ctx.fillStyle = "#ffe078";
        ctx.fillRect(ox - 3.6, cy - 2.4, 2.2, 2.4);
        ctx.fillRect(ox + 1.6, cy - 2.4, 2.0, 1.8);
        ctx.fillStyle = "#fff5c4";
        ctx.fillRect(ox - 3.0, cy - 1.8, 1.0, 1.2);
        break;
      }

      case "barracks": {
        // Stout stone-and-timber muster hall with courtyard drill tiles, shield rack & peaked banner pole
        // Flagstone courtyard drill pad
        ctx.fillStyle = "#8a8376";
        ctx.beginPath();
        ctx.moveTo(ox, oy + 1.0);
        ctx.lineTo(ox + 9.4, cy);
        ctx.lineTo(ox, oy + TILE_H - 1.0);
        ctx.lineTo(ox - 9.4, cy);
        ctx.closePath();
        ctx.fill();
        // Drill yard paving grid lines
        ctx.strokeStyle = "rgba(44, 38, 30, 0.52)";
        ctx.lineWidth = 0.7;
        ctx.beginPath();
        ctx.moveTo(ox - 4.4, cy - 1.8);
        ctx.lineTo(ox + 4.4, cy + 2.2);
        ctx.moveTo(ox + 4.4, cy - 1.8);
        ctx.lineTo(ox - 4.4, cy + 2.2);
        ctx.stroke();

        // Stout fortified stone-and-timber muster hall block (set slightly back on the drill yard)
        this._drawIsoBox(ctx, ox - 0.6, cy - 0.2, 6.8, 3.4, 6.8, "#9c9488", "#756e64", "#544e46");
        // Timber cross-beams & corner pilasters
        ctx.fillStyle = "#5c3b20";
        ctx.fillRect(ox - 6.8, cy - 6.8, 1.2, 6.4);
        ctx.fillRect(ox - 1.2, cy - 3.8, 1.2, 6.8);
        ctx.fillRect(ox + 4.8, cy - 6.6, 1.2, 6.2);
        ctx.fillRect(ox - 6.8, cy - 4.4, 6.2, 1.0);
        // Dark timber-and-slate peaked roof with battlement ridge
        ctx.fillStyle = "#4d453f";
        ctx.beginPath();
        ctx.moveTo(ox - 0.6, cy - 12.2);
        ctx.lineTo(ox + 6.6, cy - 6.8);
        ctx.lineTo(ox - 0.6, cy - 3.4);
        ctx.lineTo(ox - 7.8, cy - 6.8);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#6e645b";
        ctx.beginPath();
        ctx.moveTo(ox - 0.6, cy - 12.2);
        ctx.lineTo(ox - 0.6, cy - 3.4);
        ctx.lineTo(ox - 7.8, cy - 6.8);
        ctx.closePath();
        ctx.fill();
        // Timber ridge beam
        ctx.fillStyle = "#a87642";
        ctx.fillRect(ox - 3.6, cy - 11.4, 6.0, 1.1);

        // Reinforced iron-bound muster gate
        ctx.fillStyle = "#2b1d12";
        ctx.fillRect(ox - 4.6, cy - 2.6, 2.4, 3.2);
        ctx.fillStyle = "#d9a24c";
        ctx.fillRect(ox - 4.2, cy - 1.2, 1.6, 0.7);

        // Shield rack in front-right drill courtyard (timber stand + 3 faction-colored shields)
        ctx.fillStyle = "#694524";
        ctx.fillRect(ox + 1.8, cy + 0.4, 5.2, 1.1);
        ctx.fillRect(ox + 2.2, cy + 1.2, 0.9, 1.4);
        ctx.fillRect(ox + 5.7, cy + 1.2, 0.9, 1.4);
        for (let i = 0; i < 3; i++) {
          const sx = ox + 2.1 + i * 1.6;
          ctx.fillStyle = "#cfd6df";
          ctx.fillRect(sx, cy - 1.4, 1.3, 1.8);
          ctx.fillStyle = factionCol;
          ctx.fillRect(sx + 0.2, cy - 1.1, 0.9, 1.2);
        }

        // Tall peaked banner pole with fluttering faction pennant
        ctx.strokeStyle = "#e6d8bc";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(ox - 0.6, cy - 11.8);
        ctx.lineTo(ox - 0.6, cy - 22.0);
        ctx.stroke();
        // Gold spear finial
        ctx.fillStyle = "#ffe078";
        ctx.fillRect(ox - 1.1, cy - 22.8, 1.1, 1.2);
        // Peaked faction swallowtail banner
        ctx.fillStyle = factionCol;
        ctx.beginPath();
        ctx.moveTo(ox - 0.1, cy - 21.8);
        ctx.lineTo(ox + 6.4, cy - 20.6);
        ctx.lineTo(ox + 4.8, cy - 19.2);
        ctx.lineTo(ox + 6.4, cy - 17.8);
        ctx.lineTo(ox - 0.1, cy - 17.8);
        ctx.closePath();
        ctx.fill();
        ctx.fillStyle = "#fff1c2";
        ctx.fillRect(ox + 0.8, cy - 20.4, 1.6, 1.2);
        break;
      }

      default: {
        // Generic fallback structure block
        this._drawIsoBox(ctx, ox, cy, 5.5, 2.8, 5, "#c4ab82", "#9c8560", "#736044");
        break;
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Main 60 FPS Frame Render Pipeline
  // ---------------------------------------------------------------------------
  _tickAndDraw(now) {
    const dt = Math.min(0.05, Math.max(0.001, (now - this._lastFrameMs) / 1000));
    this._lastFrameMs = now;

    // Smooth camera lerp
    const smooth = 1 - Math.exp(-dt * 12);
    const prevZ = this.cam.zoom;
    this.cam.camX += (this.cam.targetCamX - this.cam.camX) * smooth;
    this.cam.camY += (this.cam.targetCamY - this.cam.camY) * smooth;
    this.cam.zoom += (this.cam.targetZoom - this.cam.zoom) * smooth;

    if (Math.abs(this.cam.targetCamX - this.cam.camX) < 0.05) this.cam.camX = this.cam.targetCamX;
    if (Math.abs(this.cam.targetCamY - this.cam.camY) < 0.05) this.cam.camY = this.cam.targetCamY;
    if (Math.abs(this.cam.targetZoom - this.cam.zoom) < 0.0005) this.cam.zoom = this.cam.targetZoom;

    // Trigger chunk fetch when entering Tier 2+
    if (this.cam.zoom >= TIER2_ZOOM - 0.04 && prevZ < TIER2_ZOOM - 0.04) {
      this._scheduleChunkFetch(40, false);
    }

    this._rebuildContinentCanvasIfNeeded();

    const ctx = this.ctx;
    ctx.save();
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0);

    // Deep Dying-Earth obsidian backdrop with subtle radial warmth
    ctx.fillStyle = "#0b0a08";
    ctx.fillRect(0, 0, this.viewW, this.viewH);

    // Subtle atmospheric vignette behind the continent
    const grad = ctx.createRadialGradient(
      this.viewW * 0.5,
      this.viewH * 0.5,
      40,
      this.viewW * 0.5,
      this.viewH * 0.5,
      Math.max(this.viewW, this.viewH) * 0.65
    );
    grad.addColorStop(0, "rgba(44, 34, 22, 0.28)");
    grad.addColorStop(1, "rgba(8, 7, 6, 0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, this.viewW, this.viewH);

    // Reset per-frame hit registries
    this._hitPeople = [];
    this._hitWorkplaces = [];
    this._hitSettlements = [];
    this._hitSeams = [];
    this._hitHerds = [];
    this._hitLevies = [];
    this._hitSupplyTrains = [];
    this._hitTradeConvoys = [];
    this._hitSkirmishes = [];
    this._hitScouts = [];
    this._hitFirstContacts = [];
    this._hitBorderDisputes = [];
    this._hitPioneers = [];

    // Smoothly interpolate living citizen commute positions & track facing vector
    if (Array.isArray(this.visiblePeople) && this.visiblePeople.length) {
      const pSmooth = 1 - Math.exp(-dt * 6.5);
      const activeIds = new Set();
      for (const p of this.visiblePeople) {
        if (!p || p.id == null || p.x == null || p.y == null) continue;
        activeIds.add(p.id);
        const cur = this._personInterp.get(p.id);
        if (!cur || Math.hypot(p.x - cur.x, p.y - cur.y) > 24) {
          this._personInterp.set(p.id, { x: p.x, y: p.y, dx: 0.7, dy: -0.35 });
        } else {
          const prevX = cur.x;
          const prevY = cur.y;
          cur.x += (p.x - cur.x) * pSmooth;
          cur.y += (p.y - cur.y) * pSmooth;
          const mvX = cur.x - prevX;
          const mvY = cur.y - prevY;
          if (Math.hypot(mvX, mvY) > 0.002) {
            cur.dx = cur.dx * 0.75 + mvX * 0.25;
            cur.dy = cur.dy * 0.75 + mvY * 0.25;
          }
        }
      }
      if (this._personInterp.size > activeIds.size + 64) {
        for (const id of this._personInterp.keys()) {
          if (!activeIds.has(id)) this._personInterp.delete(id);
        }
      }
    }

    if (!this.overview) {
      this._drawLoadingPlaceholder(ctx, now);
      ctx.restore();
      return;
    }

    const z = this.cam.zoom;
    const tier = this.getTier(z);

    // 1) Always draw Tier 1 Continent offscreen diamond as the seamless base
    this._drawContinentLayer(ctx);

    // 2) Draw inter-city road corridors in Tier 1 (and gently faded in Tier 2)
    if (z < 1.1) {
      this._drawCorridors(ctx, z < TIER2_ZOOM ? 0.82 : clamp(1 - (z - TIER2_ZOOM) / 0.6, 0.15, 0.82));
    }

    // 3) Tier 2+: Blit cached 16×16 chunks in strict isometric painter's order + smoke/shimmer
    if (z >= TIER2_ZOOM) {
      this._drawChunkLayer(ctx, now);
      this._drawWorkplacesLayer(ctx, now, tier);
    }

    // 3b) v2.4 Political Borders: Sovereign Land Claims & Contested Border Disputes
    if (this.bordersOverlay) {
      this._drawLandClaimsAndDisputesLayer(ctx, now, tier);
    }

    // 4) Mineral Seam Gems (subtle always, vivid & labeled in geology overlay)
    this._drawSeamsLayer(ctx, now, tier);

    // 5) Livestock Herds (multi-sprite pixel clusters in Tier 2+, grazing dots in Tier 1)
    this._drawHerdsLayer(ctx, now, tier);

    // 6) Tier 2 & Tier 3: Living Citizens with Role Colors, Carried Bundles, Freight Carts & Hover
    if (z >= TIER2_ZOOM) {
      this._drawPeopleLayer(ctx, now, tier);
    }

    // 6b) Conductive Power Grid Lines & Electric Pulses (subtle normally, vivid in [P: POWER] overlay)
    this._drawPowerGridLayer(ctx, now, tier);

    // 7) X-Ray Home ↔ Workplace Commute Arcs (drawn ON TOP of buildings & citizens so never buried!)
    if (z >= TIER2_ZOOM) {
      this._drawCommuteArcs(ctx, now);
    }

    // 7b) Milestone 4 Conflict Layer: Marching Citizen Levies, Physical Supply Trains & Chokepoint Skirmishes (ALL 3 zoom tiers!)
    this._drawConflictLayer(ctx, now, tier);

    // 7c) v2.1 Exploration Layer: Active Scout Parties & First Contact Beacons (ALL 3 zoom tiers!)
    this._drawExplorationLayer(ctx, now, tier);

    // 7d) v2.2 Live Commodity Trade Convoys moving along blazed corridors (ALL 3 zoom tiers!)
    this._drawTradeConvoysLayer(ctx, now, tier);

    // 7e) v2.4 Frontier Pioneer Convoys (Settler Wagons & Expansion Trails)
    this._drawPioneerConvoysLayer(ctx, now, tier);

    // 8) Settlement Banners (crisp heraldry plates)
    this._drawSettlementBanners(ctx, now, tier);

    // 8-topo) [T: TOPO] Local Peak Altitude Callouts (`▲ 242m`)
    if (this.overlay === "topo") {
      this._drawTopoPeaksLayer(ctx, now, tier);
    }

    // 8a) v2.4 River Hydrology & Effluent Overlay
    if (this.riverOverlay) {
      this._drawRiverHydrologyOverlay(ctx, now, tier);
    }

    // 8b) Floating Hover Card for Mineral Seams (owner, richness/DEPLETED, deep-shaft depth)
    this._drawHoveredSeamTooltip(ctx);

    // 8c) Floating Hover Tooltip for Contested Border Disputes & Pioneer Convoys
    this._drawHoveredDisputeTooltip(ctx);

    // 9) Fly-To Golden Target Reticle
    if (this._reticle) {
      this._drawReticle(ctx, now);
    }

    ctx.restore();

    if (now - this._lastHudEmitMs > 120) {
      this._lastHudEmitMs = now;
      this._emitCameraChange(false);
    }
  }

  _drawLoadingPlaceholder(ctx, now) {
    const pulse = 0.55 + 0.45 * Math.sin(now / 360);
    ctx.fillStyle = `rgba(224, 154, 62, ${pulse.toFixed(2)})`;
    ctx.font = '700 13px "JetBrains Mono", ui-monospace, monospace';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("◈ SURVEYING 256×256 CONTIGUOUS WORLD…", this.viewW * 0.5, this.viewH * 0.5);
  }

  _drawContinentLayer(ctx) {
    if (!this._continentCanvas) return;
    const step = this._continentStep;
    const z = this.cam.zoom;
    const destX = (-this._continentOriginX * step - this.cam.camX) * z + this.viewW * 0.5;
    const destY = (-this._continentOriginY * step - this.cam.camY) * z + this.viewH * 0.5;
    const destW = this._continentCanvas.width * step * z;
    const destH = this._continentCanvas.height * step * z;

    ctx.imageSmoothingEnabled = z < 0.7;
    ctx.drawImage(this._continentCanvas, destX, destY, destW, destH);
    ctx.imageSmoothingEnabled = false;
  }

  _drawCorridors(ctx, alpha) {
    const corridors = this.overview?.corridors;
    if (!Array.isArray(corridors) || !corridors.length) return;

    ctx.save();
    ctx.globalAlpha = alpha;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    for (const cor of corridors) {
      const pts = cor?.points;
      if (!Array.isArray(pts) || pts.length < 2) continue;

      // Dark sandstone road bed
      ctx.beginPath();
      for (let i = 0; i < pts.length; i++) {
        const pt = pts[i];
        const wx = Array.isArray(pt) ? pt[0] : pt.x;
        const wy = Array.isArray(pt) ? pt[1] : pt.y;
        const s = this.worldToScreen(wx, wy, this._sampleElevation(wx, wy));
        if (i === 0) ctx.moveTo(s.x, s.y);
        else ctx.lineTo(s.x, s.y);
      }
      ctx.strokeStyle = "rgba(42, 28, 14, 0.8)";
      ctx.lineWidth = Math.max(2.6, 5.2 * this.cam.zoom);
      ctx.stroke();

      // Golden-sandstone trade track
      ctx.strokeStyle = "#e8c474";
      ctx.lineWidth = Math.max(1.2, 2.5 * this.cam.zoom);
      ctx.setLineDash([5, 3]);
      ctx.stroke();
      ctx.setLineDash([]);
    }
    ctx.restore();
  }

  _drawChunkLayer(ctx, now) {
    const box = this._computeVisibleChunkBox();
    let missingAny = false;
    let builtThisFrame = 0;
    const visibleAnimated = [];
    const visibleRivers = [];
    const z = this.cam.zoom;

    // Blit chunks in strict isometric painter's order: (cx + cy) ascending
    const minSum = box.cx0 + box.cy0;
    const maxSum = box.cx1 + box.cy1;
    for (let sum = minSum; sum <= maxSum; sum++) {
      const cxStart = Math.max(box.cx0, sum - box.cy1);
      const cxEnd = Math.min(box.cx1, sum - box.cy0);
      for (let cx = cxStart; cx <= cxEnd; cx++) {
        const cy = sum - cx;
        const entry = this.chunkCache.get(`${cx},${cy}`);
        if (!entry) {
          missingAny = true;
          continue;
        }
        entry.lastUsed = ++this._lruSeq;
        if (!entry.canvas || entry.overlay !== this.overlay) {
          if (builtThisFrame < 4) {
            this._renderChunkOffscreen(entry);
            builtThisFrame++;
          } else {
            continue;
          }
        }
        const chunkIso = this.worldToIso(cx * CHUNK_SIZE, cy * CHUNK_SIZE, 0);
        const dx = (chunkIso.x - CHUNK_ORIGIN_X - this.cam.camX) * z + this.viewW * 0.5;
        const dy = (chunkIso.y - CHUNK_ORIGIN_Y - this.cam.camY) * z + this.viewH * 0.5;
        const dw = CHUNK_CANVAS_W * z;
        const dh = CHUNK_CANVAS_H * z;

        ctx.imageSmoothingEnabled = false;
        ctx.drawImage(entry.canvas, dx, dy, dw, dh);

        if (entry.animatedTiles?.length) visibleAnimated.push(...entry.animatedTiles);
        if (entry.riverTiles?.length) visibleRivers.push(...entry.riverTiles);
      }
    }

    if (missingAny && !this._chunkFetchTimer && !this._chunkInFlight) {
      this._scheduleChunkFetch(50, false);
    }

    // River shimmer sparkles (60 FPS lightweight pass)
    if (visibleRivers.length) {
      const t = now * 0.003;
      ctx.fillStyle = "rgba(190, 252, 255, 0.65)";
      const stride = visibleRivers.length > 260 ? 2 : 1;
      for (let i = 0; i < visibleRivers.length; i += stride) {
        const rt = visibleRivers[i];
        const phase = Math.sin(t + rt.wx * 0.9 + rt.wy * 1.3);
        if (phase < 0.55) continue;
        const s = this.worldToScreen(rt.wx + 0.5, rt.wy + 0.5, rt.elev);
        if (s.x < -10 || s.y < -10 || s.x > this.viewW + 10 || s.y > this.viewH + 10) continue;
        const w = Math.max(2, 4.5 * z);
        ctx.fillRect(s.x - w * 0.5, s.y, w, Math.max(1, 1.3 * z));
      }
    }

    // Subtle rising kiln / workshop / derrick / bakery / foundry / boiler steam & dynamo spark animations
    if (visibleAnimated.length) {
      const t = now * 0.001;
      const pwrOverlay = this.overlay === "power";
      for (const a of visibleAnimated) {
        const s = this.worldToScreen(a.wx + 0.5, a.wy + 0.5, a.elev);
        if (s.x < -30 || s.y < -30 || s.x > this.viewW + 30 || s.y > this.viewH + 30) continue;

        if (a.kind === "dynamo") {
          // Animated crackling cyan-gold electric spark pips around twin insulator spires
          const spireY = s.y - 17.8 * z;
          const leftX = s.x - 4.0 * z;
          const rightX = s.x + 4.0 * z;
          const seed = tileHash(a.wx, a.wy) * 10;

          // Subtle electric cyan halo in power overlay
          if (pwrOverlay) {
            const glowPulse = 0.25 + 0.2 * Math.sin(t * 7 + seed);
            ctx.fillStyle = `rgba(76, 250, 255, ${glowPulse.toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(s.x, spireY + 3 * z, 9.5 * z, 0, Math.PI * 2);
            ctx.fill();
          }

          // Intermittent crackling micro-arc between the twin spires
          const arcBeat = Math.sin(t * 14 + seed * 3.1);
          if (arcBeat > 0.25) {
            const jagY = spireY + Math.sin(t * 41 + seed) * 2.4 * z;
            ctx.save();
            ctx.strokeStyle = arcBeat > 0.72 ? "#ffffff" : "#5cfaff";
            ctx.lineWidth = Math.max(1.0, (pwrOverlay ? 1.8 : 1.2) * z);
            ctx.beginPath();
            ctx.moveTo(leftX, spireY);
            ctx.lineTo(s.x - 1.2 * z, jagY - 1.2 * z);
            ctx.lineTo(s.x + 1.4 * z, jagY + 1.0 * z);
            ctx.lineTo(rightX, spireY);
            ctx.stroke();
            ctx.restore();
          }

          // Crackling cyan-gold spark pips bursting off spire tips
          for (let p = 0; p < 4; p++) {
            const spCycle = (t * 1.65 + p * 0.25 + seed) % 1;
            const ang = p * 1.7 + Math.floor(t * 5 + p) * 1.1 + seed;
            const anchorX = p % 2 === 0 ? leftX : rightX;
            const dist = (1.5 + spCycle * 7.2) * z;
            const sx = anchorX + Math.cos(ang) * dist;
            const sy = spireY + Math.sin(ang) * dist * 0.7 - spCycle * 4.5 * z;
            const alpha = (1 - spCycle) * (pwrOverlay ? 0.98 : 0.88);
            const sz = Math.max(1.3, (pwrOverlay ? 2.2 : 1.7) * z * (1 - spCycle * 0.35));
            ctx.fillStyle = p % 2 === 0
              ? `rgba(88, 252, 255, ${alpha.toFixed(3)})`
              : `rgba(255, 224, 96, ${alpha.toFixed(3)})`;
            ctx.fillRect(sx - sz * 0.5, sy - sz * 0.5, sz, sz);
          }
          continue;
        }

        if (a.kind === "boiler_house") {
          // Billowing pressurized white steam puffs rising from brick chimney + warm firebox pulse
          const baseOffX = 4.1 * z;
          const baseOffY = -17.2 * z;
          if (pwrOverlay) {
            const glowPulse = 0.22 + 0.16 * Math.sin(t * 5 + a.wx);
            ctx.fillStyle = `rgba(255, 178, 66, ${glowPulse.toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(s.x, s.y - 4 * z, 9.0 * z, 0, Math.PI * 2);
            ctx.fill();
          }
          for (let p = 0; p < 4; p++) {
            const cycle = (t * 0.78 + p * 0.25 + tileHash(a.wx, a.wy)) % 1;
            const px = s.x + baseOffX + Math.sin(cycle * 6 + a.wx + p) * 3.4 * z + cycle * 7.5 * z;
            const py = s.y + baseOffY - cycle * 26 * z;
            const rad = (2.3 + cycle * 4.6) * z;
            const alpha = (1 - cycle) * 0.62;
            ctx.fillStyle = `rgba(244, 250, 255, ${alpha.toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(px, py, rad, 0, Math.PI * 2);
            ctx.fill();
          }
          continue;
        }

        const baseOffY =
          a.kind === "oil_derrick" ? -19 * z :
          a.kind === "foundry" ? -17.5 * z :
          a.kind === "workshop" ? -16 * z :
          a.kind === "bakery" ? -14 * z :
          -11 * z;
        const baseOffX =
          a.kind === "workshop" || a.kind === "bakery" || a.kind === "foundry" ? 3.2 * z : 0;
        for (let p = 0; p < 3; p++) {
          const cycle = (t * (a.kind === "bakery" ? 0.42 : 0.55) + p * 0.33 + tileHash(a.wx, a.wy)) % 1;
          const px = s.x + baseOffX + Math.sin(cycle * 5 + a.wx) * 4 * z + cycle * 6 * z;
          const py = s.y + baseOffY - cycle * 22 * z;
          const rad = (2.1 + cycle * (a.kind === "bakery" ? 3.8 : 4.2)) * z;
          const alpha = (1 - cycle) * (a.kind === "bakery" ? 0.44 : 0.36);
          ctx.fillStyle =
            a.kind === "oil_derrick"
              ? `rgba(110, 102, 128, ${alpha.toFixed(3)})`
              : a.kind === "bakery"
              ? `rgba(250, 245, 236, ${alpha.toFixed(3)})`
              : a.kind === "foundry"
              ? `rgba(88, 74, 70, ${(alpha * 1.15).toFixed(3)})`
              : `rgba(225, 212, 190, ${alpha.toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(px, py, rad, 0, Math.PI * 2);
          ctx.fill();

          // Rising molten ember sparks for active foundries
          if (a.kind === "foundry") {
            const eCycle = (t * 0.9 + p * 0.37 + tileHash(a.wy, a.wx)) % 1;
            const ex = s.x + baseOffX + Math.sin(eCycle * 8 + p * 2.1) * 3.5 * z + eCycle * 3 * z;
            const ey = s.y + baseOffY - eCycle * 18 * z;
            const eAlpha = (1 - eCycle) * 0.92;
            const eSize = Math.max(1.2, 1.7 * z * (1 - eCycle * 0.4));
            ctx.fillStyle = p % 2 === 0
              ? `rgba(255, 128, 36, ${eAlpha.toFixed(3)})`
              : `rgba(255, 220, 88, ${eAlpha.toFixed(3)})`;
            ctx.fillRect(ex - eSize * 0.5, ey - eSize * 0.5, eSize, eSize);
          }
        }
      }
    }
  }

  _drawPowerGridLayer(ctx, now, tier) {
    if (!Array.isArray(this.powerLinks) || !this.powerLinks.length) return;

    const z = this.cam.zoom;
    const pwrMode = this.overlay === "power";
    const liftY = tier >= 2 ? 12.6 * z : 2.2;
    const t = now * 0.001;

    ctx.save();
    ctx.lineCap = "round";

    const nodeSet = pwrMode ? new Map() : null;

    for (let i = 0; i < this.powerLinks.length; i++) {
      const lk = this.powerLinks[i];
      if (!lk || lk.length < 4) continue;
      const [x0, y0, x1, y1] = lk;

      const s0 = this.worldToScreen(x0 + 0.5, y0 + 0.5, this._sampleElevation(x0, y0));
      const s1 = this.worldToScreen(x1 + 0.5, y1 + 0.5, this._sampleElevation(x1, y1));

      const p0x = s0.x;
      const p0y = s0.y - liftY;
      const p1x = s1.x;
      const p1y = s1.y - liftY;

      // Frustum cull offscreen spans
      const minX = Math.min(p0x, p1x);
      const maxX = Math.max(p0x, p1x);
      const minY = Math.min(p0y, p1y);
      const maxY = Math.max(p0y, p1y);
      if (maxX < -40 || minX > this.viewW + 40 || maxY < -40 || minY > this.viewH + 40) continue;

      const span = Math.hypot(p1x - p0x, p1y - p0y);
      const sag = tier >= 2 ? clamp(span * 0.085, 2.0, 18.0) : clamp(span * 0.05, 1.0, 6.0);
      const cx = (p0x + p1x) * 0.5;
      const cy = (p0y + p1y) * 0.5 + sag;

      if (pwrMode) {
        // Vivid electric cyan outer aura
        ctx.strokeStyle = "rgba(60, 240, 255, 0.28)";
        ctx.lineWidth = Math.max(4.0, 4.4 * z);
        ctx.beginPath();
        ctx.moveTo(p0x, p0y);
        ctx.quadraticCurveTo(cx, cy, p1x, p1y);
        ctx.stroke();

        // Crisp electric-cyan conductor wire
        ctx.strokeStyle = "#6cfaff";
        ctx.lineWidth = Math.max(1.6, 1.7 * z);
        ctx.beginPath();
        ctx.moveTo(p0x, p0y);
        ctx.quadraticCurveTo(cx, cy, p1x, p1y);
        ctx.stroke();

        nodeSet.set(`${x0},${y0}`, { x: p0x, y: p0y });
        nodeSet.set(`${x1},${y1}`, { x: p1x, y: p1y });
      } else {
        // Subtle dark copper-cable sheath + delicate conductive cyan glint
        ctx.strokeStyle = "rgba(18, 28, 34, 0.58)";
        ctx.lineWidth = Math.max(1.5, 1.8 * z);
        ctx.beginPath();
        ctx.moveTo(p0x, p0y);
        ctx.quadraticCurveTo(cx, cy, p1x, p1y);
        ctx.stroke();

        ctx.strokeStyle = tier >= 2 ? "rgba(92, 232, 228, 0.62)" : "rgba(92, 232, 228, 0.44)";
        ctx.lineWidth = Math.max(0.9, 1.05 * z);
        ctx.beginPath();
        ctx.moveTo(p0x, p0y);
        ctx.quadraticCurveTo(cx, cy, p1x, p1y);
        ctx.stroke();
      }

      // Animated electric-cyan current pulses traveling along the catenary wire
      const pulseCount = pwrMode ? 2 : 1;
      const speed = pwrMode ? 0.62 : 0.42;
      for (let k = 0; k < pulseCount; k++) {
        const u = (t * speed + i * 0.29 + k * 0.5) % 1;
        const inv = 1 - u;
        const qx = inv * inv * p0x + 2 * inv * u * cx + u * u * p1x;
        const qy = inv * inv * p0y + 2 * inv * u * cy + u * u * p1y;
        const pr = pwrMode ? Math.max(2.4, 2.3 * z) : Math.max(1.4, 1.45 * z);

        if (pwrMode) {
          ctx.fillStyle = "rgba(92, 250, 255, 0.36)";
          ctx.beginPath();
          ctx.arc(qx, qy, pr * 2.1, 0, Math.PI * 2);
          ctx.fill();
        }
        ctx.fillStyle = pwrMode ? (k === 0 ? "#ffffff" : "#ffe26a") : "#8cfcff";
        ctx.beginPath();
        ctx.arc(qx, qy, pr, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    // Glowing pole/dynamo junction pips in [P: POWER] overlay
    if (pwrMode && nodeSet && nodeSet.size) {
      const nPulse = 0.65 + 0.35 * Math.sin(t * 6.5);
      for (const pt of nodeSet.values()) {
        const nr = Math.max(2.8, 2.6 * z);
        ctx.fillStyle = `rgba(255, 212, 92, ${(0.35 + nPulse * 0.35).toFixed(3)})`;
        ctx.beginPath();
        ctx.arc(pt.x, pt.y, nr * 1.9, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#6cfaff";
        ctx.beginPath();
        ctx.arc(pt.x, pt.y, nr, 0, Math.PI * 2);
        ctx.fill();
      }
    }

    ctx.restore();
  }

  _extractTileXY(tile) {
    if (!tile) return null;
    if (Array.isArray(tile) && tile.length >= 2) {
      const x = Number(tile[0]);
      const y = Number(tile[1]);
      if (Number.isFinite(x) && Number.isFinite(y)) return { x, y };
      return null;
    }
    if (typeof tile === "object") {
      const x = Number(tile.x);
      const y = Number(tile.y);
      if (Number.isFinite(x) && Number.isFinite(y)) return { x, y };
    }
    return null;
  }

  _drawConflictLayer(ctx, now, tier) {
    const levies = Array.isArray(this.worldLevies) ? this.worldLevies : [];
    const trains = Array.isArray(this.worldSupplyTrains) ? this.worldSupplyTrains : [];
    const skirmishes = Array.isArray(this.worldSkirmishes) ? this.worldSkirmishes : [];
    if (!levies.length && !trains.length && !skirmishes.length) return;

    const z = this.cam.zoom;
    const t = now * 0.001;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.0065);
    const dashOff = -(now * 0.028) % 18;

    // Pass 1: Marching routes & Bridge Chokepoint diamonds (under unit tokens)
    const drawnChokepoints = new Set();
    for (const lv of levies) {
      if (!lv) continue;
      const factionCol = lv.actor_id != null ? this.getActorColor(lv.actor_id) : "#e2584f";

      // Dashed crimson/faction march route along route_tiles
      if (Array.isArray(lv.route_tiles) && lv.route_tiles.length >= 2) {
        ctx.save();
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.beginPath();
        let validCount = 0;
        let lastPt = null;
        for (const rawPt of lv.route_tiles) {
          const pt = this._extractTileXY(rawPt);
          if (!pt) continue;
          const s = this.worldToScreen(pt.x + 0.5, pt.y + 0.5, this._sampleElevation(pt.x, pt.y));
          if (validCount === 0) ctx.moveTo(s.x, s.y);
          else ctx.lineTo(s.x, s.y);
          lastPt = s;
          validCount++;
        }
        if (validCount >= 2) {
          // Dark obsidian backing track for legibility over bright terrain
          ctx.strokeStyle = "rgba(18, 8, 8, 0.72)";
          ctx.lineWidth = tier === 1 ? 3.4 : Math.max(3.2, 3.6 * z);
          ctx.stroke();

          // Crimson outer marching dash
          ctx.strokeStyle = "rgba(232, 74, 62, 0.88)";
          ctx.lineWidth = tier === 1 ? 2.1 : Math.max(2.0, 2.2 * z);
          ctx.setLineDash([7, 5]);
          ctx.lineDashOffset = dashOff;
          ctx.stroke();

          // Inner faction-color dash accent
          ctx.strokeStyle = factionCol;
          ctx.lineWidth = tier === 1 ? 1.1 : Math.max(1.1, 1.15 * z);
          ctx.setLineDash([3, 9]);
          ctx.lineDashOffset = dashOff;
          ctx.stroke();
          ctx.setLineDash([]);

          // Endpoint target pip
          if (lastPt && lastPt.x > -30 && lastPt.x < this.viewW + 30 && lastPt.y > -30 && lastPt.y < this.viewH + 30) {
            ctx.fillStyle = "#ff5b4d";
            ctx.beginPath();
            ctx.arc(lastPt.x, lastPt.y, tier === 1 ? 2.8 : Math.max(3.0, 2.6 * z), 0, Math.PI * 2);
            ctx.fill();
          }
        }
        ctx.restore();
      }

      // Pulsing amber/crimson diamond at chokepoint_tile (BRIDGE CHOKEPOINT)
      const choke = this._extractTileXY(lv.chokepoint_tile);
      if (choke) {
        const cKey = `${Math.round(choke.x)},${Math.round(choke.y)}`;
        if (!drawnChokepoints.has(cKey)) {
          drawnChokepoints.add(cKey);
          const cs = this.worldToScreen(choke.x + 0.5, choke.y + 0.5, this._sampleElevation(choke.x, choke.y));
          if (cs.x > -90 && cs.x < this.viewW + 90 && cs.y > -60 && cs.y < this.viewH + 60) {
            const rad = (tier === 1 ? 8.5 : Math.max(10, 9.5 * z)) + pulse * 3.8;
            ctx.save();
            // Outer pulsing amber-crimson diamond halo
            ctx.strokeStyle = `rgba(255, 168, 56, ${(0.55 + pulse * 0.42).toFixed(3)})`;
            ctx.fillStyle = `rgba(224, 62, 48, ${(0.14 + pulse * 0.14).toFixed(3)})`;
            ctx.lineWidth = 1.8;
            ctx.beginPath();
            ctx.moveTo(cs.x, cs.y - rad * 0.58);
            ctx.lineTo(cs.x + rad, cs.y);
            ctx.lineTo(cs.x, cs.y + rad * 0.58);
            ctx.lineTo(cs.x - rad, cs.y);
            ctx.closePath();
            ctx.fill();
            ctx.stroke();

            // Inner crisp crimson diamond
            const ir = rad * 0.52;
            ctx.strokeStyle = "#ff574a";
            ctx.lineWidth = 1.3;
            ctx.beginPath();
            ctx.moveTo(cs.x, cs.y - ir * 0.58);
            ctx.lineTo(cs.x + ir, cs.y);
            ctx.lineTo(cs.x, cs.y + ir * 0.58);
            ctx.lineTo(cs.x - ir, cs.y);
            ctx.closePath();
            ctx.stroke();

            // Compact BRIDGE CHOKEPOINT badge
            const lbl = "BRIDGE CHOKEPOINT";
            ctx.font = '800 8px "JetBrains Mono", ui-monospace, monospace';
            const tw = ctx.measureText(lbl).width;
            const bw = tw + 8;
            const bh = 12;
            const bx = Math.round(cs.x - bw * 0.5);
            const by = Math.round(cs.y + rad * 0.58 + 3);
            ctx.fillStyle = "rgba(28, 12, 10, 0.90)";
            ctx.fillRect(bx, by, bw, bh);
            ctx.strokeStyle = "#f29b38";
            ctx.lineWidth = 0.9;
            ctx.strokeRect(bx, by, bw, bh);
            ctx.fillStyle = "#ffd68a";
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            ctx.fillText(lbl, cs.x, by + bh * 0.5 + 0.5);
            ctx.restore();
          }
        }
      }
    }

    // Pass 2: Physical Supply Trains (pack_bearers, freight_carts, steam_convoy, combustion_truck)
    for (const tr of trains) {
      if (!tr || tr.x == null || tr.y == null) continue;
      const elev = this._sampleElevation(tr.x, tr.y);
      const s = this.worldToScreen(tr.x + 0.5, tr.y + 0.5, elev);
      if (s.x < -60 || s.y < -60 || s.x > this.viewW + 60 || s.y > this.viewH + 60) continue;

      const factionCol = tr.actor_id != null ? this.getActorColor(tr.actor_id) : "#e0a848";
      const mode = String(tr.mode || "pack_bearers").toLowerCase().replace(/[^a-z0-9]+/g, "_");
      const sc = tier === 1 ? 0.92 : clamp(z * 0.88, 0.92, 1.85);
      const bob = tr.intercepted ? 0 : Math.abs(Math.sin(t * 6.0 + Number(tr.id ?? 0) * 1.3)) * 1.4 * sc;
      const sx = s.x;
      const sy = s.y - bob;

      ctx.save();
      // Ground shadow
      ctx.fillStyle = "rgba(8, 6, 4, 0.52)";
      ctx.beginPath();
      ctx.ellipse(s.x, s.y + 1.8 * sc, 6.2 * sc, 2.5 * sc, 0, 0, Math.PI * 2);
      ctx.fill();

      // Intercepted pulsing crimson warning ring
      if (tr.intercepted) {
        ctx.strokeStyle = `rgba(255, 68, 68, ${(0.6 + pulse * 0.4).toFixed(3)})`;
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 0.8 * sc, (8.5 + pulse * 3) * sc, (4.4 + pulse * 1.5) * sc, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      if (mode.includes("combustion") || mode.includes("truck") || mode.includes("lorry")) {
        // Armored oil-rig combustion lorry
        // Chassis dark outline
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.8 * sc, sy - 6.4 * sc, 13.6 * sc, 6.8 * sc);
        // Armored steel cargo bed
        ctx.fillStyle = "#535b66";
        ctx.fillRect(sx - 6.2 * sc, sy - 5.8 * sc, 8.0 * sc, 4.6 * sc);
        ctx.fillStyle = "#7a8594";
        ctx.fillRect(sx - 5.8 * sc, sy - 5.5 * sc, 7.2 * sc, 1.3 * sc);
        // Faction stripe on armored bed
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 5.8 * sc, sy - 3.6 * sc, 7.2 * sc, 1.1 * sc);
        // Cab & glowing amber windshield
        ctx.fillStyle = "#3e454f";
        ctx.fillRect(sx + 1.8 * sc, sy - 6.0 * sc, 4.4 * sc, 4.8 * sc);
        ctx.fillStyle = "#ffe084";
        ctx.fillRect(sx + 3.4 * sc, sy - 5.2 * sc, 2.2 * sc, 1.7 * sc);
        // Twin chunky tires
        ctx.fillStyle = "#161414";
        ctx.beginPath();
        ctx.arc(sx - 3.6 * sc, sy + 0.4 * sc, 2.0 * sc, 0, Math.PI * 2);
        ctx.arc(sx + 3.4 * sc, sy + 0.4 * sc, 2.0 * sc, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#a8b0bc";
        ctx.fillRect(sx - 4.1 * sc, sy - 0.1 * sc, 1.0 * sc, 1.0 * sc);
        ctx.fillRect(sx + 2.9 * sc, sy - 0.1 * sc, 1.0 * sc, 1.0 * sc);
        // Subtle dark oil exhaust puff
        if (!tr.intercepted) {
          const exCycle = (t * 1.4 + Number(tr.id ?? 0) * 0.3) % 1;
          ctx.fillStyle = `rgba(116, 108, 128, ${((1 - exCycle) * 0.65).toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(sx - 6.4 * sc - exCycle * 4 * sc, sy - 6.5 * sc - exCycle * 6 * sc, (1.2 + exCycle * 1.8) * sc, 0, Math.PI * 2);
          ctx.fill();
        }
      } else if (mode.includes("steam")) {
        // Puffing iron steam traction engine
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.6 * sc, sy - 7.0 * sc, 13.2 * sc, 7.2 * sc);
        // Riveted dark-iron horizontal boiler barrel
        ctx.fillStyle = "#333942";
        ctx.fillRect(sx - 5.8 * sc, sy - 5.8 * sc, 8.8 * sc, 4.4 * sc);
        ctx.fillStyle = "#626d7d";
        ctx.fillRect(sx - 5.4 * sc, sy - 5.4 * sc, 8.0 * sc, 1.2 * sc);
        // Brass dome & faction cab trim
        ctx.fillStyle = "#e0ad42";
        ctx.fillRect(sx - 2.4 * sc, sy - 7.4 * sc, 2.4 * sc, 1.8 * sc);
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx + 2.4 * sc, sy - 6.4 * sc, 3.6 * sc, 5.0 * sc);
        // Tall smokestack
        ctx.fillStyle = "#1f2228";
        ctx.fillRect(sx - 5.2 * sc, sy - 9.4 * sc, 1.8 * sc, 3.8 * sc);
        // Heavy spoked traction wheels
        ctx.fillStyle = "#c98b38";
        ctx.beginPath();
        ctx.arc(sx - 3.4 * sc, sy + 0.2 * sc, 1.8 * sc, 0, Math.PI * 2);
        ctx.arc(sx + 3.2 * sc, sy + 0.0 * sc, 2.3 * sc, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#2b1d10";
        ctx.fillRect(sx + 2.6 * sc, sy - 0.6 * sc, 1.2 * sc, 1.2 * sc);
        // Animated billowing white steam puffs
        if (!tr.intercepted) {
          for (let p = 0; p < 2; p++) {
            const pCyc = (t * 1.15 + p * 0.5 + Number(tr.id ?? 0) * 0.23) % 1;
            ctx.fillStyle = `rgba(244, 250, 255, ${((1 - pCyc) * 0.72).toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(
              sx - 4.3 * sc - pCyc * 4.5 * sc,
              sy - 10.2 * sc - pCyc * 9.5 * sc,
              (1.3 + pCyc * 2.4) * sc,
              0,
              Math.PI * 2
            );
            ctx.fill();
          }
        }
      } else if (mode.includes("cart") || mode.includes("wagon") || mode.includes("freight")) {
        // Covered freight wagon with spoked wooden wheels
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.2 * sc, sy - 6.8 * sc, 12.4 * sc, 6.8 * sc);
        // Timber wagon box
        ctx.fillStyle = "#8c5b2e";
        ctx.fillRect(sx - 5.6 * sc, sy - 3.6 * sc, 11.2 * sc, 3.0 * sc);
        // Arched canvas hoop cover
        ctx.fillStyle = "#ebe0c6";
        ctx.beginPath();
        ctx.arc(sx, sy - 3.6 * sc, 5.2 * sc, Math.PI, 0);
        ctx.closePath();
        ctx.fill();
        // Faction heraldry stripe on wagon cover
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 4.8 * sc, sy - 5.2 * sc, 9.6 * sc, 1.3 * sc);
        // Spoked wooden wheels
        for (const wx0 of [-3.4 * sc, 3.4 * sc]) {
          ctx.fillStyle = "#120e0a";
          ctx.beginPath();
          ctx.arc(sx + wx0, sy + 0.2 * sc, 1.9 * sc, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = "#d9a256";
          ctx.lineWidth = Math.max(0.9, 1.0 * sc);
          ctx.beginPath();
          ctx.arc(sx + wx0, sy + 0.2 * sc, 1.5 * sc, 0, Math.PI * 2);
          ctx.stroke();
        }
      } else {
        // pack_bearers: sturdy pixel pack mule with strapped ration saddlebags
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 5.0 * sc, sy - 5.4 * sc, 10.0 * sc, 5.8 * sc);
        // Mule body & legs
        ctx.fillStyle = "#825b3b";
        ctx.fillRect(sx - 4.0 * sc, sy - 4.0 * sc, 6.6 * sc, 2.8 * sc);
        ctx.fillStyle = "#4d331f";
        ctx.fillRect(sx - 3.6 * sc, sy - 1.2 * sc, 1.1 * sc, 1.8 * sc);
        ctx.fillRect(sx + 1.0 * sc, sy - 1.2 * sc, 1.1 * sc, 1.8 * sc);
        // Head & perked mule ears
        ctx.fillStyle = "#6e4b2e";
        ctx.fillRect(sx + 2.4 * sc, sy - 5.2 * sc, 2.1 * sc, 2.4 * sc);
        ctx.fillStyle = "#a37b58";
        ctx.fillRect(sx + 2.6 * sc, sy - 6.6 * sc, 0.8 * sc, 1.6 * sc);
        ctx.fillRect(sx + 3.6 * sc, sy - 6.4 * sc, 0.8 * sc, 1.4 * sc);
        // Strapped saddlebag bundle
        ctx.fillStyle = "#d9a64c";
        ctx.fillRect(sx - 2.6 * sc, sy - 5.0 * sc, 3.8 * sc, 2.4 * sc);
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 2.4 * sc, sy - 4.0 * sc, 3.4 * sc, 0.9 * sc);
      }

      // Ration pips OR intercepted broken-crate crimson pip
      if (tr.intercepted) {
        // Crisp broken-crate crimson pip above convoy
        const cx0 = sx + 5.6 * sc;
        const cy0 = sy - 8.2 * sc;
        ctx.fillStyle = "#1c0808";
        ctx.fillRect(cx0 - 3.4, cy0 - 3.4, 6.8, 6.8);
        ctx.fillStyle = "#e83b3b";
        ctx.fillRect(cx0 - 2.6, cy0 - 2.6, 5.2, 5.2);
        // Crack / splinter slash
        ctx.strokeStyle = "#fff0c2";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(cx0 - 2.2, cy0 - 2.0);
        ctx.lineTo(cx0 + 2.2, cy0 + 2.0);
        ctx.moveTo(cx0 + 2.0, cy0 - 2.0);
        ctx.lineTo(cx0 - 2.0, cy0 + 2.0);
        ctx.stroke();
      } else {
        const rations = Math.max(0, Number(tr.cargo_rations ?? 0));
        const pipCount = rations > 0 ? clamp(Math.ceil(rations / 25), 1, 4) : 0;
        const startX = sx - ((pipCount - 1) * 3.6) * 0.5;
        const py0 = sy - (mode.includes("steam") ? 11.2 : 8.6) * sc;
        for (let i = 0; i < pipCount; i++) {
          const px0 = startX + i * 3.6;
          ctx.fillStyle = "#100d09";
          ctx.fillRect(px0 - 1.6, py0 - 1.6, 3.2, 3.2);
          ctx.fillStyle = tr.returning ? "#7db4eb" : "#5be391";
          ctx.fillRect(px0 - 1.1, py0 - 1.1, 2.2, 2.2);
        }
      }

      ctx.restore();

      this._hitSupplyTrains.push({
        kind: "supply_train",
        train: tr,
        sx: s.x,
        sy: s.y - 3 * sc,
        r: Math.max(11, 9.5 * sc),
      });
    }

    // Pass 3: Marching Citizen Levies (pennant, troop formation pips, compact header badge & supply micro-bar)
    for (const lv of levies) {
      if (!lv || lv.x == null || lv.y == null) continue;
      const elev = this._sampleElevation(lv.x, lv.y);
      const s = this.worldToScreen(lv.x + 0.5, lv.y + 0.5, elev);
      if (s.x < -120 || s.y < -80 || s.x > this.viewW + 120 || s.y > this.viewH + 80) continue;

      const factionCol = lv.actor_id != null ? this.getActorColor(lv.actor_id) : "#e2584f";
      const statusLow = String(lv.status || "").toLowerCase();
      const isEngaged = statusLow.includes("engag") || statusLow.includes("fight") || statusLow.includes("combat") || statusLow.includes("skirmish");
      const isHovered = this.hoverHit?.kind === "levy" && this.hoverHit.levy?.id === lv.id;
      const sc = tier === 1 ? 0.95 : clamp(z * 0.9, 0.95, 1.9);
      const members = Math.max(1, Number(lv.member_count ?? 1));
      const gearTier = Number(lv.gear_tier ?? 1);
      const rations = Math.max(0, Number(lv.supply_rations ?? 0));

      ctx.save();
      // Ground formation pad shadow
      ctx.fillStyle = "rgba(10, 6, 4, 0.52)";
      ctx.beginPath();
      ctx.ellipse(s.x, s.y + 1.5 * sc, 9.5 * sc, 4.4 * sc, 0, 0, Math.PI * 2);
      ctx.fill();

      // Engaged / hovered pulsing tactical ring
      if (isEngaged || isHovered) {
        const ringR = (10.5 + pulse * 3.5) * sc;
        ctx.strokeStyle = isEngaged ? "#ff4a42" : "#ffe078";
        ctx.lineWidth = isEngaged ? 2.0 : 1.5;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 0.5 * sc, ringR, ringR * 0.52, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Crisp troop formation pips (tight isometric muster cluster)
      const pipCount = clamp(Math.ceil(members / 2), 2, 6);
      const offsets = [
        [-4.8, 0.6], [0.0, 2.0], [4.8, 0.6],
        [-3.2, -2.0], [2.8, -2.0], [0.0, -3.6],
      ];
      for (let i = 0; i < pipCount; i++) {
        const [ox0, oy0] = offsets[i];
        const marchBob = statusLow.includes("hold")
          ? 0
          : Math.abs(Math.sin(t * 7.2 + i * 1.4 + Number(lv.id ?? 0))) * 1.3 * sc;
        const tx = s.x + ox0 * sc;
        const ty = s.y + oy0 * sc - marchBob;

        // Soldier silhouette outline + faction coat + metallic spear/gear glint
        ctx.fillStyle = "#120c08";
        ctx.fillRect(tx - 1.7 * sc, ty - 5.4 * sc, 3.4 * sc, 5.8 * sc);
        ctx.fillStyle = factionCol;
        ctx.fillRect(tx - 1.2 * sc, ty - 3.6 * sc, 2.4 * sc, 2.6 * sc);
        ctx.fillStyle = "#e6c39a";
        ctx.fillRect(tx - 1.0 * sc, ty - 5.0 * sc, 2.0 * sc, 1.4 * sc);
        // Pike / gear-tier glint
        ctx.strokeStyle = gearTier >= 3 ? "#7dfaff" : gearTier >= 2 ? "#ffe078" : "#cfd6df";
        ctx.lineWidth = Math.max(0.8, 0.85 * sc);
        ctx.beginPath();
        ctx.moveTo(tx + 1.4 * sc, ty - 1.0 * sc);
        ctx.lineTo(tx + 1.8 * sc, ty - 7.0 * sc);
        ctx.stroke();
      }

      // Tall crisp isometric faction pennant
      const poleX = s.x;
      const poleBotY = s.y - 2.0 * sc;
      const poleTopY = s.y - 18.5 * sc;
      ctx.strokeStyle = "#f4e6c4";
      ctx.lineWidth = Math.max(1.2, 1.25 * sc);
      ctx.beginPath();
      ctx.moveTo(poleX, poleBotY);
      ctx.lineTo(poleX, poleTopY);
      ctx.stroke();

      const wave = Math.sin(now * 0.008 + Number(lv.id ?? 0)) * 1.5 * sc;
      ctx.fillStyle = "#120c08";
      ctx.beginPath();
      ctx.moveTo(poleX, poleTopY - 0.5);
      ctx.lineTo(poleX + 10.6 * sc, poleTopY + 1.6 * sc + wave);
      ctx.lineTo(poleX + 7.8 * sc, poleTopY + 3.4 * sc + wave * 0.7);
      ctx.lineTo(poleX + 10.6 * sc, poleTopY + 5.2 * sc + wave);
      ctx.lineTo(poleX, poleTopY + 5.6 * sc);
      ctx.closePath();
      ctx.fill();

      ctx.fillStyle = factionCol;
      ctx.beginPath();
      ctx.moveTo(poleX + 0.6, poleTopY + 0.3);
      ctx.lineTo(poleX + 9.6 * sc, poleTopY + 1.8 * sc + wave);
      ctx.lineTo(poleX + 7.0 * sc, poleTopY + 3.4 * sc + wave * 0.7);
      ctx.lineTo(poleX + 9.6 * sc, poleTopY + 4.9 * sc + wave);
      ctx.lineTo(poleX + 0.6, poleTopY + 5.0 * sc);
      ctx.closePath();
      ctx.fill();

      // Compact header badge (`⚔ Levy Name · 8`) + tiny emerald/amber/crimson supply-ration micro-bar
      const rawName = String(lv.name || `Levy #${lv.id}`);
      const shortName = rawName.length > 20 ? `${rawName.slice(0, 19)}…` : rawName;
      const badgeText = `⚔ ${shortName} · ${members}`;
      ctx.font = '700 9.5px "JetBrains Mono", ui-monospace, monospace';
      const tw = ctx.measureText(badgeText).width;
      const boxW = Math.max(66, tw + 14);
      const boxH = 18;
      const bx = Math.round(s.x - boxW * 0.5);
      const by = Math.round(poleTopY - boxH - 4);

      ctx.fillStyle = isHovered ? "rgba(38, 16, 14, 0.96)" : "rgba(18, 11, 10, 0.92)";
      ctx.fillRect(bx, by, boxW, boxH);
      ctx.strokeStyle = isEngaged ? "#ff5247" : isHovered ? "#ffe078" : "#c75548";
      ctx.lineWidth = isEngaged || isHovered ? 1.3 : 1.0;
      ctx.strokeRect(bx, by, boxW, boxH);

      // Faction left bar
      ctx.fillStyle = factionCol;
      ctx.fillRect(bx + 1, by + 1, 3.5, boxH - 2);

      // Badge label
      ctx.fillStyle = "#fff1db";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(badgeText, bx + 7, by + 7.5);

      // Supply-ration micro-bar along bottom edge of badge
      const maxCap = Math.max(40, members * 12);
      const ratio = clamp(rations / maxCap, 0, 1);
      const barCol = ratio >= 0.5 ? "#4ce388" : ratio >= 0.2 ? "#f0b248" : "#ff4d45";
      const barX = bx + 6;
      const barY = by + boxH - 4;
      const barW = boxW - 10;
      ctx.fillStyle = "#0b0908";
      ctx.fillRect(barX, barY, barW, 2.5);
      ctx.fillStyle = barCol;
      ctx.fillRect(barX, barY, Math.max(ratio > 0 ? 2 : 0, barW * ratio), 2.5);

      ctx.restore();

      this._hitLevies.push({
        kind: "levy",
        levy: lv,
        bx,
        by,
        bw: boxW,
        bh: boxH,
        sx: s.x,
        sy: s.y - 6 * sc,
        r: Math.max(15, 13 * sc),
      });
    }

    // Pass 4: Chokepoint Skirmishes (pulsing crossed-swords beacons with hoverable/readable labels)
    for (const sk of skirmishes) {
      if (!sk || sk.x == null || sk.y == null) continue;
      const elev = this._sampleElevation(sk.x, sk.y);
      const s = this.worldToScreen(sk.x + 0.5, sk.y + 0.5, elev);
      if (s.x < -100 || s.y < -60 || s.x > this.viewW + 100 || s.y > this.viewH + 60) continue;

      const isHovered = this.hoverHit?.kind === "skirmish" && this.hoverHit.skirmish?.id === sk.id;
      const waveA = (t * 0.85 + Number(sk.id ?? 0) * 0.37) % 1;
      const rOuter = (10 + waveA * 18) * (tier === 1 ? 0.9 : clamp(z * 0.75, 0.9, 1.5));

      ctx.save();
      // Expanding crimson shockwave diamond
      ctx.strokeStyle = `rgba(255, 76, 62, ${((1 - waveA) * 0.72).toFixed(3)})`;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - rOuter * 0.56);
      ctx.lineTo(s.x + rOuter, s.y);
      ctx.lineTo(s.x, s.y + rOuter * 0.56);
      ctx.lineTo(s.x - rOuter, s.y);
      ctx.closePath();
      ctx.stroke();

      // Glowing crimson-and-gold beacon diamond
      const br = isHovered ? 11.5 : 9.5 + pulse * 1.4;
      ctx.fillStyle = "rgba(38, 10, 10, 0.94)";
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - br);
      ctx.lineTo(s.x + br, s.y);
      ctx.lineTo(s.x, s.y + br);
      ctx.lineTo(s.x - br, s.y);
      ctx.closePath();
      ctx.fill();
      ctx.strokeStyle = isHovered ? "#ffe27a" : "#ff5a4c";
      ctx.lineWidth = isHovered ? 1.8 : 1.4;
      ctx.stroke();

      // Crossed swords glyph inside diamond
      ctx.font = '700 11px "JetBrains Mono", ui-monospace, sans-serif';
      ctx.fillStyle = "#ffe596";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("⚔", s.x, s.y + 0.5);

      // Compact readable skirmish label below/above beacon
      const rawNote = String(sk.terrain_note || sk.summary || "Skirmish").trim();
      const shortNote = rawNote.length > 26 ? `${rawNote.slice(0, 25)}…` : rawNote;
      const lbl = `⚔ T${sk.tick ?? "?"} · ${shortNote}`;
      if (isHovered || tier >= 2 || skirmishes.length <= 6) {
        ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(lbl).width;
        const bw = tw + 10;
        const bh = 14;
        const bx = Math.round(s.x - bw * 0.5);
        const by = Math.round(s.y - br - bh - 4);
        ctx.fillStyle = isHovered ? "rgba(48, 14, 12, 0.96)" : "rgba(24, 10, 10, 0.90)";
        ctx.fillRect(bx, by, bw, bh);
        ctx.strokeStyle = isHovered ? "#ffe078" : "#e85448";
        ctx.lineWidth = 1.0;
        ctx.strokeRect(bx, by, bw, bh);
        ctx.fillStyle = "#ffd9c4";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(lbl, s.x, by + bh * 0.5 + 0.5);
      }
      ctx.restore();

      this._hitSkirmishes.push({
        kind: "skirmish",
        skirmish: sk,
        sx: s.x,
        sy: s.y,
        r: Math.max(13, br + 4),
      });
    }
  }

  _drawExplorationLayer(ctx, now, tier) {
    const scouts = Array.isArray(this.worldScouts) ? this.worldScouts : [];
    const contacts = Array.isArray(this.worldFirstContacts) ? this.worldFirstContacts : [];
    if (!scouts.length && !contacts.length) return;

    const z = this.cam.zoom;
    const t = now * 0.001;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.0055);
    const sc = tier === 1 ? 0.92 : clamp(z * 0.78, 0.95, 1.55);

    // Pass 1: Active Scout Parties (dashed amber/gold survey path, discovery halo at Tier 2+, ranger lantern marker)
    for (const scout of scouts) {
      if (!scout || scout.x == null || scout.y == null) continue;
      const status = String(scout.status || "").toLowerCase();
      if (status !== "exploring" && status !== "returning") continue;

      const elev = this._sampleElevation(scout.x, scout.y);
      const s = this.worldToScreen(scout.x + 0.5, scout.y + 0.5, elev);
      const hasTarget = scout.target_x != null && scout.target_y != null;
      const tElev = hasTarget ? this._sampleElevation(scout.target_x, scout.target_y) : elev;
      const dst = hasTarget ? this.worldToScreen(scout.target_x + 0.5, scout.target_y + 0.5, tElev) : null;

      const onScreen =
        (s.x >= -110 && s.y >= -80 && s.x <= this.viewW + 110 && s.y <= this.viewH + 80) ||
        (dst && dst.x >= -110 && dst.y >= -80 && dst.x <= this.viewW + 110 && dst.y <= this.viewH + 80);
      if (!onScreen) continue;

      const factionCol = scout.actor_id != null ? this.getActorColor(scout.actor_id) : "#f0c451";
      const [fr, fg, fb] = hexToRgb(factionCol);
      const isHovered = this.hoverHit?.kind === "scout" && this.hoverHit.scout?.id === scout.id;
      const isReturning = status === "returning";

      ctx.save();

      // Dashed amber/gold survey route from (x, y) to (target_x, target_y)
      if (dst && Math.hypot(dst.x - s.x, dst.y - s.y) > 4) {
        ctx.strokeStyle = isReturning
          ? "rgba(240, 196, 81, 0.58)"
          : isHovered
          ? "rgba(255, 224, 120, 0.94)"
          : "rgba(240, 178, 68, 0.78)";
        ctx.lineWidth = isHovered ? 2.1 : 1.5;
        ctx.setLineDash([5, 4]);
        ctx.lineDashOffset = -(now * 0.022);
        ctx.beginPath();
        ctx.moveTo(s.x, s.y);
        ctx.lineTo(dst.x, dst.y);
        ctx.stroke();
        ctx.setLineDash([]);

        // Tiny target compass diamond at survey destination
        const tr = isHovered ? 4.5 : 3.2;
        ctx.fillStyle = "rgba(240, 196, 81, 0.32)";
        ctx.strokeStyle = "rgba(255, 222, 122, 0.85)";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(dst.x, dst.y - tr);
        ctx.lineTo(dst.x + tr, dst.y);
        ctx.lineTo(dst.x, dst.y + tr);
        ctx.lineTo(dst.x - tr, dst.y);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
      }

      // Subtle pulsing discovery radius halo at Tier 2+
      if (tier >= 2) {
        const haloPulse = 0.88 + 0.12 * Math.sin(now * 0.004 + Number(scout.id ?? 0));
        const rx = clamp(44 * z * haloPulse, 18, 96);
        const ry = rx * 0.52;
        ctx.fillStyle = `rgba(240, 196, 81, ${(0.055 + pulse * 0.035).toFixed(3)})`;
        ctx.strokeStyle = `rgba(240, 196, 81, ${(0.28 + pulse * 0.18).toFixed(3)})`;
        ctx.lineWidth = 1.05;
        ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 1, rx, ry, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.setLineDash([]);
      }

      // Ground shadow under ranger marker
      ctx.fillStyle = "rgba(6, 5, 4, 0.65)";
      ctx.beginPath();
      ctx.ellipse(s.x, s.y + 2.2 * sc, 5.5 * sc, 2.8 * sc, 0, 0, Math.PI * 2);
      ctx.fill();

      // Warm lantern glow aura
      const lanternX = Math.round(s.x + 3.6 * sc);
      const lanternY = Math.round(s.y - 4.6 * sc);
      const lg = ctx.createRadialGradient(lanternX, lanternY, 0.5, lanternX, lanternY, 9.5 * sc);
      lg.addColorStop(0, `rgba(255, 232, 140, ${(0.72 + pulse * 0.22).toFixed(3)})`);
      lg.addColorStop(0.5, `rgba(240, 178, 62, ${(0.28 + pulse * 0.14).toFixed(3)})`);
      lg.addColorStop(1, "rgba(240, 178, 62, 0)");
      ctx.fillStyle = lg;
      ctx.beginPath();
      ctx.arc(lanternX, lanternY, 9.5 * sc, 0, Math.PI * 2);
      ctx.fill();

      // Crisp pixel ranger / lantern marker colored by faction heraldry
      const px = Math.max(1.5, Math.round(sc * 1.4));
      const rx0 = Math.round(s.x - px * 2);
      const ry0 = Math.round(s.y - px * 6);

      // Dark pixel outline / boots
      ctx.fillStyle = "#120d08";
      ctx.fillRect(rx0 - 1, ry0 - 1, px * 4 + 2, px * 6 + 2);
      // Cloak body in faction heraldry color
      ctx.fillStyle = factionCol;
      ctx.fillRect(rx0, ry0 + px * 2, px * 4, px * 3);
      // Hood & shoulders highlight
      ctx.fillStyle = rgbCss(Math.min(255, fr + 38), Math.min(255, fg + 38), Math.min(255, fb + 38), 1);
      ctx.fillRect(rx0 + px * 0.5, ry0, px * 3, px * 2);
      // Face / visor slit
      ctx.fillStyle = "#e6cfa8";
      ctx.fillRect(rx0 + px, ry0 + px, px * 2, px);
      // Boots
      ctx.fillStyle = "#3a2b1d";
      ctx.fillRect(rx0 + px * 0.5, ry0 + px * 5, px, px);
      ctx.fillRect(rx0 + px * 2.5, ry0 + px * 5, px, px);
      // Brass lantern staff + glowing core
      ctx.fillStyle = "#9c7532";
      ctx.fillRect(lanternX - 1, ry0 + px, 1.5, px * 5);
      ctx.fillStyle = "#fff4bd";
      ctx.fillRect(lanternX - 1.5, lanternY - 1.5, 3.2, 3.2);

      // Compact tag `🧭 SCOUT` (with discovery count when > 0)
      const disc = Number(scout.discoveries ?? 0);
      const tagText = disc > 0 ? `🧭 SCOUT · ${disc}` : isReturning ? "🧭 SCOUT ↩" : "🧭 SCOUT";
      ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
      const tw = ctx.measureText(tagText).width;
      const bw = tw + 11;
      const bh = 14;
      const bx = Math.round(s.x - bw * 0.5);
      const by = Math.round(ry0 - bh - 5);

      ctx.fillStyle = isHovered ? "rgba(38, 28, 12, 0.96)" : "rgba(18, 14, 10, 0.90)";
      ctx.fillRect(bx, by, bw, bh);
      ctx.strokeStyle = isHovered ? "#ffe27a" : "#d9a23b";
      ctx.lineWidth = isHovered ? 1.4 : 1.0;
      ctx.strokeRect(bx, by, bw, bh);
      ctx.fillStyle = factionCol;
      ctx.fillRect(bx + 1, by + 1, 3, bh - 2);
      ctx.fillStyle = "#ffefc2";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(tagText, bx + 6, by + bh * 0.5 + 0.5);

      ctx.restore();

      this._hitScouts.push({
        kind: "scout",
        scout,
        bx,
        by,
        bw,
        bh,
        sx: s.x,
        sy: s.y - 3 * sc,
        r: Math.max(13, 11 * sc),
      });
    }

    // Pass 2: First Contact Beacons (pulsing golden twin-star/handshake diamond + compact plate)
    for (let idx = 0; idx < contacts.length; idx++) {
      const fc = contacts[idx];
      if (!fc || fc.x == null || fc.y == null) continue;
      const elev = this._sampleElevation(fc.x, fc.y);
      const s = this.worldToScreen(fc.x + 0.5, fc.y + 0.5, elev);
      if (s.x < -120 || s.y < -70 || s.x > this.viewW + 120 || s.y > this.viewH + 70) continue;

      const isHovered =
        this.hoverHit?.kind === "first_contact" &&
        this.hoverHit.contact?.tick === fc.tick &&
        this.hoverHit.contact?.x === fc.x &&
        this.hoverHit.contact?.y === fc.y;

      const colA = fc.actor_a != null ? this.getActorColor(fc.actor_a) : "#f0c451";
      const colB = fc.actor_b != null ? this.getActorColor(fc.actor_b) : "#52b2a5";

      const wave = (t * 0.65 + idx * 0.31) % 1;
      const rOuter = (11 + wave * 19) * (tier === 1 ? 0.92 : clamp(z * 0.78, 0.92, 1.45));
      const br = isHovered ? 12 : 9.5 + pulse * 1.4;

      ctx.save();

      // Expanding golden twin-star beacon ripple
      ctx.strokeStyle = `rgba(248, 206, 92, ${((1 - wave) * 0.76).toFixed(3)})`;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - rOuter * 0.6);
      ctx.lineTo(s.x + rOuter, s.y);
      ctx.lineTo(s.x, s.y + rOuter * 0.6);
      ctx.lineTo(s.x - rOuter, s.y);
      ctx.closePath();
      ctx.stroke();

      // Glowing obsidian-and-gold beacon diamond
      ctx.fillStyle = isHovered ? "rgba(44, 32, 10, 0.96)" : "rgba(26, 20, 9, 0.93)";
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - br);
      ctx.lineTo(s.x + br, s.y);
      ctx.lineTo(s.x, s.y + br);
      ctx.lineTo(s.x - br, s.y);
      ctx.closePath();
      ctx.fill();
      ctx.strokeStyle = isHovered ? "#fff2a6" : "#f0c451";
      ctx.lineWidth = isHovered ? 2.0 : 1.5;
      ctx.stroke();

      // Twin faction heraldry dots on left/right points of the diamond
      ctx.fillStyle = colA;
      ctx.beginPath();
      ctx.arc(s.x - br * 0.56, s.y, 2.4, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = colB;
      ctx.beginPath();
      ctx.arc(s.x + br * 0.56, s.y, 2.4, 0, Math.PI * 2);
      ctx.fill();

      // Golden star core glyph
      ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, sans-serif';
      ctx.fillStyle = "#fff1a8";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText("★", s.x, s.y + 0.5);

      // Crisp compact plate `★ FIRST CONTACT · T{tick}` when hovered or at Tier 1/2
      let bx = Math.round(s.x - br);
      let by = Math.round(s.y - br);
      let bw = Math.round(br * 2);
      let bh = Math.round(br * 2);

      if (isHovered || tier === 1 || tier === 2) {
        const lbl = isHovered && fc.actor_a_name && fc.actor_b_name
          ? `★ FIRST CONTACT · T${fc.tick ?? "?"} · ${fc.actor_a_name} ↔ ${fc.actor_b_name}`
          : `★ FIRST CONTACT · T${fc.tick ?? "?"}`;
        ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(lbl).width;
        bw = tw + 12;
        bh = 15;
        bx = Math.round(s.x - bw * 0.5);
        by = Math.round(s.y - br - bh - 5);

        ctx.fillStyle = isHovered ? "rgba(42, 30, 10, 0.96)" : "rgba(22, 16, 8, 0.91)";
        ctx.fillRect(bx, by, bw, bh);
        ctx.strokeStyle = isHovered ? "#fff0a6" : "#e6b446";
        ctx.lineWidth = isHovered ? 1.4 : 1.05;
        ctx.strokeRect(bx, by, bw, bh);
        // Twin heraldry edge ticks
        ctx.fillStyle = colA;
        ctx.fillRect(bx + 1, by + 1, 2.5, bh - 2);
        ctx.fillStyle = colB;
        ctx.fillRect(bx + bw - 3.5, by + 1, 2.5, bh - 2);

        ctx.fillStyle = "#ffe89e";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(lbl, s.x, by + bh * 0.5 + 0.5);
      }

      ctx.restore();

      this._hitFirstContacts.push({
        kind: "first_contact",
        contact: fc,
        bx,
        by,
        bw,
        bh,
        sx: s.x,
        sy: s.y,
        r: Math.max(14, br + 4),
      });
    }
  }

  _drawTradeConvoysLayer(ctx, now, tier) {
    const convoys = Array.isArray(this.worldTradeConvoys) ? this.worldTradeConvoys : [];
    if (!convoys.length) return;

    const z = this.cam.zoom;
    const t = now * 0.001;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.006);
    const dashOff = -(now * 0.024) % 18;

    // Pass 1: Dashed emerald/amber trade routes along route_tiles (gleaming gold for bullion settlements)
    for (const cv of convoys) {
      if (!cv || !Array.isArray(cv.route_tiles) || cv.route_tiles.length < 2) continue;
      const isHovered = this.hoverHit?.kind === "trade_convoy" && this.hoverHit.convoy?.id === cv.id;
      const isBullion = Boolean(cv.is_bullion_settlement);
      ctx.save();
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.beginPath();
      let validCount = 0;
      let lastPt = null;
      for (const rawPt of cv.route_tiles) {
        const pt = this._extractTileXY(rawPt);
        if (!pt) continue;
        const s = this.worldToScreen(pt.x + 0.5, pt.y + 0.5, this._sampleElevation(pt.x, pt.y));
        if (validCount === 0) ctx.moveTo(s.x, s.y);
        else ctx.lineTo(s.x, s.y);
        lastPt = s;
        validCount++;
      }
      if (validCount >= 2) {
        // Subtle obsidian shadow backing
        ctx.strokeStyle = "rgba(10, 14, 10, 0.68)";
        ctx.lineWidth = tier === 1 ? (isBullion ? 3.8 : 3.2) : Math.max(3.0, (isBullion ? 3.8 : 3.2) * z);
        ctx.stroke();

        // Trade corridor dash (gleaming gold for bullion settlements, emerald for commodity convoys)
        ctx.strokeStyle = isBullion
          ? (isHovered ? "rgba(255, 232, 128, 0.98)" : "rgba(245, 208, 90, 0.90)")
          : (isHovered ? "rgba(92, 245, 168, 0.96)" : "rgba(62, 214, 142, 0.82)");
        ctx.lineWidth = tier === 1 ? (isBullion ? 2.4 : 2.0) : Math.max(1.9, (isBullion ? 2.4 : 2.0) * z);
        ctx.setLineDash([6, 5]);
        ctx.lineDashOffset = dashOff;
        ctx.stroke();

        // Interleaved warm accent dash
        ctx.strokeStyle = isBullion
          ? (isHovered ? "#ffffff" : "rgba(255, 244, 184, 0.92)")
          : (isHovered ? "#ffe985" : "rgba(240, 196, 81, 0.82)");
        ctx.lineWidth = tier === 1 ? 1.15 : Math.max(1.1, 1.15 * z);
        ctx.setLineDash([3, 8]);
        ctx.lineDashOffset = dashOff + 3;
        ctx.stroke();
        ctx.setLineDash([]);

        // Destination diamond pip
        if (lastPt && lastPt.x > -30 && lastPt.x < this.viewW + 30 && lastPt.y > -30 && lastPt.y < this.viewH + 30) {
          const dr = isHovered ? 4.5 : isBullion ? 3.8 : 3.0;
          ctx.fillStyle = isBullion ? "#f5d05a" : "#5be391";
          ctx.beginPath();
          ctx.moveTo(lastPt.x, lastPt.y - dr);
          ctx.lineTo(lastPt.x + dr, lastPt.y);
          ctx.lineTo(lastPt.x, lastPt.y + dr);
          ctx.lineTo(lastPt.x - dr, lastPt.y);
          ctx.closePath();
          ctx.fill();
        }
      }
      ctx.restore();
    }

    // Pass 2: Active Commodity Convoy Sprites, Cargo Color Pips & Compact Badges
    for (const cv of convoys) {
      if (!cv || cv.x == null || cv.y == null) continue;
      const elev = this._sampleElevation(cv.x, cv.y);
      const s = this.worldToScreen(cv.x + 0.5, cv.y + 0.5, elev);
      if (s.x < -100 || s.y < -70 || s.x > this.viewW + 100 || s.y > this.viewH + 70) continue;

      const sellerId = cv.seller_actor_id;
      const factionCol = sellerId != null ? this.getActorColor(sellerId) : "#52b2a5";
      const cargo = tradeCommodityMeta(cv.commodity || cv.commodity_label);
      const mode = String(cv.mode || "freight_carts").toLowerCase().replace(/[^a-z0-9]+/g, "_");
      const isBullion = Boolean(cv.is_bullion_settlement);
      const isHovered = this.hoverHit?.kind === "trade_convoy" && this.hoverHit.convoy?.id === cv.id;
      const sc = tier === 1 ? 0.94 : clamp(z * 0.88, 0.94, 1.85);
      const idSeed = Number(cv.id ?? 0) * 1.37;
      const bob = cv.intercepted ? 0 : Math.abs(Math.sin(t * 5.4 + idSeed)) * 1.3 * sc;
      const sx = s.x;
      const sy = s.y - bob;

      ctx.save();

      // Ground shadow
      ctx.fillStyle = "rgba(8, 6, 4, 0.54)";
      ctx.beginPath();
      ctx.ellipse(s.x, s.y + 1.8 * sc, 6.4 * sc, 2.6 * sc, 0, 0, Math.PI * 2);
      ctx.fill();

      // Hovered halo, bullion gold aura, or intercepted crimson warning ring
      if (cv.intercepted || isHovered || isBullion) {
        const ringCol = cv.intercepted
          ? `rgba(255, 68, 68, ${(0.6 + pulse * 0.4).toFixed(3)})`
          : isBullion
            ? `rgba(245, 208, 90, ${(0.62 + pulse * 0.36).toFixed(3)})`
            : `rgba(92, 245, 168, ${(0.65 + pulse * 0.35).toFixed(3)})`;
        ctx.strokeStyle = ringCol;
        ctx.lineWidth = isHovered ? 1.9 : isBullion ? 1.6 : 1.5;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 0.8 * sc, (8.6 + pulse * 2.6) * sc, (4.4 + pulse * 1.3) * sc, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      if (mode.includes("combustion") || mode.includes("truck") || mode.includes("lorry")) {
        // Combustion Cargo Truck
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.8 * sc, sy - 6.5 * sc, 13.6 * sc, 6.9 * sc);
        // Steel cargo bed filled with commodity cargo color
        ctx.fillStyle = "#48505a";
        ctx.fillRect(sx - 6.2 * sc, sy - 5.6 * sc, 8.2 * sc, 4.4 * sc);
        ctx.fillStyle = cargo.fill;
        ctx.fillRect(sx - 5.7 * sc, sy - 6.8 * sc, 7.2 * sc, 2.4 * sc);
        ctx.fillStyle = cargo.hi;
        ctx.fillRect(sx - 5.3 * sc, sy - 6.5 * sc, 3.6 * sc, 1.1 * sc);
        // Faction stripe
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 5.8 * sc, sy - 3.3 * sc, 7.2 * sc, 1.1 * sc);
        // Cab & amber windshield
        ctx.fillStyle = "#363e47";
        ctx.fillRect(sx + 1.9 * sc, sy - 6.0 * sc, 4.3 * sc, 4.8 * sc);
        ctx.fillStyle = "#ffe084";
        ctx.fillRect(sx + 3.4 * sc, sy - 5.2 * sc, 2.2 * sc, 1.7 * sc);
        // Heavy tires
        ctx.fillStyle = "#141212";
        ctx.beginPath();
        ctx.arc(sx - 3.6 * sc, sy + 0.4 * sc, 2.0 * sc, 0, Math.PI * 2);
        ctx.arc(sx + 3.4 * sc, sy + 0.4 * sc, 2.0 * sc, 0, Math.PI * 2);
        ctx.fill();
        ctx.fillStyle = "#b0b8c4";
        ctx.fillRect(sx - 4.1 * sc, sy - 0.1 * sc, 1.0 * sc, 1.0 * sc);
        ctx.fillRect(sx + 2.9 * sc, sy - 0.1 * sc, 1.0 * sc, 1.0 * sc);
        if (!cv.intercepted) {
          const exCycle = (t * 1.45 + idSeed * 0.25) % 1;
          ctx.fillStyle = `rgba(116, 108, 128, ${((1 - exCycle) * 0.62).toFixed(3)})`;
          ctx.beginPath();
          ctx.arc(sx - 6.6 * sc - exCycle * 4.2 * sc, sy - 6.6 * sc - exCycle * 6.0 * sc, (1.2 + exCycle * 1.8) * sc, 0, Math.PI * 2);
          ctx.fill();
        }
      } else if (mode.includes("steam")) {
        // Puffing Iron Steam Freight Convoy
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.8 * sc, sy - 7.0 * sc, 13.6 * sc, 7.2 * sc);
        // Iron boiler barrel + brass dome
        ctx.fillStyle = "#2f363f";
        ctx.fillRect(sx - 6.0 * sc, sy - 5.8 * sc, 7.4 * sc, 4.4 * sc);
        ctx.fillStyle = "#5c6878";
        ctx.fillRect(sx - 5.6 * sc, sy - 5.4 * sc, 6.6 * sc, 1.1 * sc);
        ctx.fillStyle = "#e0ad42";
        ctx.fillRect(sx - 2.6 * sc, sy - 7.3 * sc, 2.2 * sc, 1.7 * sc);
        // Commodity cargo hopper behind cab
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx + 1.4 * sc, sy - 5.4 * sc, 4.8 * sc, 4.0 * sc);
        ctx.fillStyle = cargo.fill;
        ctx.fillRect(sx + 1.8 * sc, sy - 7.2 * sc, 4.0 * sc, 2.2 * sc);
        ctx.fillStyle = cargo.hi;
        ctx.fillRect(sx + 2.0 * sc, sy - 6.9 * sc, 2.0 * sc, 1.0 * sc);
        // Smokestack
        ctx.fillStyle = "#1b1f24";
        ctx.fillRect(sx - 5.3 * sc, sy - 9.4 * sc, 1.8 * sc, 3.8 * sc);
        // Brass spoked traction wheels
        ctx.fillStyle = "#c98b38";
        ctx.beginPath();
        ctx.arc(sx - 3.5 * sc, sy + 0.2 * sc, 1.8 * sc, 0, Math.PI * 2);
        ctx.arc(sx + 3.2 * sc, sy + 0.0 * sc, 2.2 * sc, 0, Math.PI * 2);
        ctx.fill();
        // Billowing white steam puffs
        if (!cv.intercepted) {
          for (let p = 0; p < 2; p++) {
            const pCyc = (t * 1.18 + p * 0.5 + idSeed * 0.2) % 1;
            ctx.fillStyle = `rgba(244, 250, 255, ${((1 - pCyc) * 0.74).toFixed(3)})`;
            ctx.beginPath();
            ctx.arc(
              sx - 4.4 * sc - pCyc * 4.8 * sc,
              sy - 10.2 * sc - pCyc * 9.5 * sc,
              (1.3 + pCyc * 2.5) * sc,
              0,
              Math.PI * 2
            );
            ctx.fill();
          }
        }
      } else if (mode.includes("cart") || mode.includes("wagon") || mode.includes("freight")) {
        // Freight Cart loaded with visible color-coded commodity cargo
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 6.2 * sc, sy - 6.8 * sc, 12.4 * sc, 6.8 * sc);
        // Timber wagon box
        ctx.fillStyle = "#8c5b2e";
        ctx.fillRect(sx - 5.6 * sc, sy - 3.6 * sc, 11.2 * sc, 3.0 * sc);
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 5.2 * sc, sy - 2.6 * sc, 10.4 * sc, 1.1 * sc);
        // Heaped commodity cargo crates
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 5.0 * sc, sy - 6.8 * sc, 10.0 * sc, 3.6 * sc);
        ctx.fillStyle = cargo.fill;
        ctx.fillRect(sx - 4.4 * sc, sy - 6.2 * sc, 8.8 * sc, 2.8 * sc);
        ctx.fillStyle = cargo.hi;
        ctx.fillRect(sx - 4.0 * sc, sy - 5.9 * sc, 4.4 * sc, 1.2 * sc);
        // Spoked wooden wheels
        for (const wx0 of [-3.4 * sc, 3.4 * sc]) {
          ctx.fillStyle = "#120e0a";
          ctx.beginPath();
          ctx.arc(sx + wx0, sy + 0.2 * sc, 1.9 * sc, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = "#d9a256";
          ctx.lineWidth = Math.max(0.9, 1.0 * sc);
          ctx.beginPath();
          ctx.arc(sx + wx0, sy + 0.2 * sc, 1.5 * sc, 0, Math.PI * 2);
          ctx.stroke();
        }
      } else {
        // Pack Bearers: sturdy pixel pack mule with commodity-colored cargo saddlebags
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(sx - 5.0 * sc, sy - 5.4 * sc, 10.0 * sc, 5.8 * sc);
        ctx.fillStyle = "#825b3b";
        ctx.fillRect(sx - 4.0 * sc, sy - 4.0 * sc, 6.6 * sc, 2.8 * sc);
        ctx.fillStyle = "#4d331f";
        ctx.fillRect(sx - 3.6 * sc, sy - 1.2 * sc, 1.1 * sc, 1.8 * sc);
        ctx.fillRect(sx + 1.0 * sc, sy - 1.2 * sc, 1.1 * sc, 1.8 * sc);
        ctx.fillStyle = "#6e4b2e";
        ctx.fillRect(sx + 2.4 * sc, sy - 5.2 * sc, 2.1 * sc, 2.4 * sc);
        ctx.fillStyle = "#a37b58";
        ctx.fillRect(sx + 2.6 * sc, sy - 6.6 * sc, 0.8 * sc, 1.6 * sc);
        ctx.fillRect(sx + 3.6 * sc, sy - 6.4 * sc, 0.8 * sc, 1.4 * sc);
        // Commodity cargo bundle on back
        ctx.fillStyle = cargo.fill;
        ctx.fillRect(sx - 3.0 * sc, sy - 5.6 * sc, 4.4 * sc, 2.8 * sc);
        ctx.fillStyle = cargo.hi;
        ctx.fillRect(sx - 2.6 * sc, sy - 5.3 * sc, 2.2 * sc, 1.1 * sc);
        ctx.fillStyle = factionCol;
        ctx.fillRect(sx - 2.8 * sc, sy - 3.5 * sc, 4.0 * sc, 0.9 * sc);
      }

      // Distinct floating pixel cargo color pip above convoy (always crisp across all 3 tiers)
      const pipY = sy - (mode.includes("steam") ? 11.4 : 9.4) * sc;
      ctx.fillStyle = "#0e0b08";
      ctx.fillRect(sx - 3.6, pipY - 3.6, 7.2, 7.2);
      ctx.fillStyle = isBullion ? "#f5d05a" : cargo.fill;
      ctx.fillRect(sx - 2.6, pipY - 2.6, 5.2, 5.2);
      ctx.fillStyle = isBullion ? "#fff7c2" : cargo.hi;
      if (!isBullion && cargo.dual) {
        ctx.fillRect(sx, pipY - 2.6, 2.6, 5.2);
      } else {
        ctx.fillRect(sx - 2.2, pipY - 2.2, 2.4, 2.0);
      }

      // Gleaming gold crown / bullion settlement pip above interstate bullion convoys
      if (isBullion) {
        const crY = pipY - 6.8;
        ctx.fillStyle = "#120e08";
        ctx.beginPath();
        ctx.moveTo(sx - 5.2, crY + 2.6);
        ctx.lineTo(sx - 5.6, crY - 2.4);
        ctx.lineTo(sx - 2.2, crY + 0.2);
        ctx.lineTo(sx, crY - 3.6);
        ctx.lineTo(sx + 2.2, crY + 0.2);
        ctx.lineTo(sx + 5.6, crY - 2.4);
        ctx.lineTo(sx + 5.2, crY + 2.6);
        ctx.closePath();
        ctx.fill();

        ctx.fillStyle = "#f5d05a";
        ctx.beginPath();
        ctx.moveTo(sx - 4.2, crY + 1.8);
        ctx.lineTo(sx - 4.4, crY - 1.5);
        ctx.lineTo(sx - 2.0, crY + 0.6);
        ctx.lineTo(sx, crY - 2.5);
        ctx.lineTo(sx + 2.0, crY + 0.6);
        ctx.lineTo(sx + 4.4, crY - 1.5);
        ctx.lineTo(sx + 4.2, crY + 1.8);
        ctx.closePath();
        ctx.fill();

        // Specular gold glints on crown tips
        ctx.fillStyle = pulse > 0.5 ? "#ffffff" : "#fff4b8";
        ctx.fillRect(sx - 0.7, crY - 2.7, 1.4, 1.4);
        ctx.fillRect(sx - 4.4, crY - 1.7, 1.1, 1.1);
        ctx.fillRect(sx + 3.3, crY - 1.7, 1.1, 1.1);
      }

      if (cv.intercepted) {
        const cx0 = sx + 6.4 * sc;
        const cy0 = pipY;
        ctx.fillStyle = "#1c0808";
        ctx.fillRect(cx0 - 3.4, cy0 - 3.4, 6.8, 6.8);
        ctx.fillStyle = "#e83b3b";
        ctx.fillRect(cx0 - 2.6, cy0 - 2.6, 5.2, 5.2);
      }

      // Compact badge on hover OR Tier 2/3 (`📦 14 Copper` or `👑 BULLION · 12 Alloy`)
      let bx = Math.round(sx - 9 * sc);
      let by = Math.round(pipY - (isBullion ? 11 : 5));
      let bw = Math.round(18 * sc);
      let bh = Math.round(14 * sc);

      if (isHovered || tier >= 2 || isBullion) {
        const qtyStr = fmtCompact(cv.qty ?? 0);
        const commName = String(cv.commodity_label || cargo.short || cv.commodity || "Cargo").trim();
        const shortComm = commName.length > 14 ? `${commName.slice(0, 13)}…` : commName;
        const badgeText = isBullion
          ? (isHovered || tier >= 2 ? `👑 BULLION · ${qtyStr} ${shortComm}` : "👑 BULLION")
          : `📦 ${qtyStr} ${shortComm}`;
        ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(badgeText).width;
        bw = tw + 16;
        bh = 15;
        bx = Math.round(sx - bw * 0.5);
        by = Math.round(pipY - bh - (isBullion ? 12 : 5));

        ctx.fillStyle = isBullion
          ? (isHovered ? "rgba(46, 35, 10, 0.97)" : "rgba(30, 22, 7, 0.92)")
          : (isHovered ? "rgba(22, 34, 24, 0.96)" : "rgba(14, 16, 12, 0.90)");
        ctx.fillRect(bx, by, bw, bh);
        ctx.strokeStyle = cv.intercepted
          ? "#ff574a"
          : isBullion
            ? (isHovered ? "#fff2a6" : "#f5d05a")
            : (isHovered ? "#ffe078" : "#52c48c");
        ctx.lineWidth = isHovered ? 1.4 : isBullion ? 1.2 : 1.0;
        ctx.strokeRect(bx, by, bw, bh);

        // Seller faction tick on left edge + bullion gold / commodity swatch on right
        ctx.fillStyle = factionCol;
        ctx.fillRect(bx + 1, by + 1, 3, bh - 2);
        ctx.fillStyle = isBullion ? "#f5d05a" : cargo.fill;
        ctx.fillRect(bx + bw - 5, by + 3, 3, bh - 6);

        ctx.fillStyle = cv.intercepted ? "#ffcbc4" : isBullion ? "#fff3b8" : "#e8f7df";
        ctx.textAlign = "left";
        ctx.textBaseline = "middle";
        ctx.fillText(badgeText, bx + 6, by + bh * 0.5 + 0.5);
      }

      ctx.restore();

      this._hitTradeConvoys.push({
        kind: "trade_convoy",
        convoy: cv,
        isBullion,
        bullionLabel: isBullion ? "BULLION" : null,
        color: isBullion ? "#f5d05a" : (cargo.accent || cargo.fill),
        bx,
        by,
        bw,
        bh,
        sx: s.x,
        sy: s.y - 3 * sc,
        r: Math.max(13, 10.5 * sc),
      });
    }
  }

  _resolveActorDisplayName(actorId, explicitName = null) {
    if (explicitName && String(explicitName).trim()) return String(explicitName).trim();
    if (actorId == null) return "Unknown";
    const actors = this.worldState?.actors;
    if (Array.isArray(actors)) {
      const a = actors.find((x) => x && Number(x.id) === Number(actorId));
      if (a?.name) return String(a.name);
    }
    return `e${actorId}`;
  }

  _drawLandClaimsAndDisputesLayer(ctx, now, tier) {
    const claims = this.overview?.land_claims;
    const disputes = this.overview?.border_disputes;
    const z = this.cam.zoom;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.0065);

    // 1. Sovereign Land Claims: crisp isometric diamonds with subtle faction tint & dashed borders
    if (Array.isArray(claims) && claims.length) {
      for (const claim of claims) {
        if (!claim || claim.x == null || claim.y == null) continue;
        const cx = Number(claim.x);
        const cy = Number(claim.y);
        const rad = Math.max(2, Number(claim.radius ?? 10));
        if (!Number.isFinite(cx) || !Number.isFinite(cy) || !Number.isFinite(rad)) continue;

        const worldCorners = [
          [cx - rad, cy - rad],
          [cx + rad, cy - rad],
          [cx + rad, cy + rad],
          [cx - rad, cy + rad],
        ];
        // Sample surface elevation along each edge so territory borders drape flush over 3D mountains
        const polyPts = [];
        const segsPerSide = 4;
        let minX = Infinity;
        let maxX = -Infinity;
        let minY = Infinity;
        let maxY = -Infinity;
        for (let side = 0; side < 4; side++) {
          const [ax, ay] = worldCorners[side];
          const [bx, by] = worldCorners[(side + 1) % 4];
          for (let sIdx = 0; sIdx < segsPerSide; sIdx++) {
            const t = sIdx / segsPerSide;
            const px = clamp(ax + (bx - ax) * t, 0, WORLD_W - 1);
            const py = clamp(ay + (by - ay) * t, 0, WORLD_H - 1);
            const pt = this.worldToScreen(px, py, this._sampleElevation(px, py));
            polyPts.push(pt);
            if (pt.x < minX) minX = pt.x;
            if (pt.x > maxX) maxX = pt.x;
            if (pt.y < minY) minY = pt.y;
            if (pt.y > maxY) maxY = pt.y;
          }
        }
        if (maxX < -60 || minX > this.viewW + 60 || maxY < -60 || minY > this.viewH + 60) continue;

        const pTop = polyPts[0];
        const pRight = polyPts[segsPerSide];
        const pBot = polyPts[segsPerSide * 2];
        const pLeft = polyPts[segsPerSide * 3];

        const fCol = claim.actor_id != null ? this.getActorColor(claim.actor_id) : "#e09a3e";
        const fRgb = hexToRgb(fCol);
        const isContested = Boolean(claim.is_contested);

        ctx.save();
        ctx.beginPath();
        for (let i = 0; i < polyPts.length; i++) {
          if (i === 0) ctx.moveTo(polyPts[i].x, polyPts[i].y);
          else ctx.lineTo(polyPts[i].x, polyPts[i].y);
        }
        ctx.closePath();

        // Subtle 0.09 faction-tinted territory wash
        ctx.fillStyle = rgbCss(fRgb[0], fRgb[1], fRgb[2], 0.09);
        ctx.fill();

        // Crisp dashed border (brighter crimson dash when contested)
        ctx.lineJoin = "round";
        if (isContested) {
          ctx.strokeStyle = `rgba(255, 72, 88, ${(0.76 + pulse * 0.24).toFixed(3)})`;
          ctx.lineWidth = 1.6;
          ctx.setLineDash([5, 3]);
        } else {
          ctx.strokeStyle = fCol;
          ctx.lineWidth = 1.2;
          ctx.setLineDash([6, 4]);
        }
        ctx.stroke();
        ctx.setLineDash([]);

        // Tiny boundary corner stakes at Tier 2+ for crisp SC2K survey-marker feel
        if (tier >= 2) {
          ctx.fillStyle = isContested ? "#ff5a68" : fCol;
          for (const pt of [pTop, pRight, pBot, pLeft]) {
            ctx.fillRect(pt.x - 1.5, pt.y - 1.5, 3, 3);
          }
        }
        ctx.restore();
      }
    }

    // 2. Contested Border Disputes: pulsing crimson cross-hatch beacons (`⚔ DISPUTE`)
    if (Array.isArray(disputes) && disputes.length) {
      for (const dispute of disputes) {
        if (!dispute || dispute.x == null || dispute.y == null) continue;
        const dx = Number(dispute.x);
        const dy = Number(dispute.y);
        const elev = this._sampleElevation(dx, dy);
        const s = this.worldToScreen(dx + 0.5, dy + 0.5, elev);
        if (s.x < -90 || s.y < -60 || s.x > this.viewW + 90 || s.y > this.viewH + 60) continue;

        const isHovered =
          this.hoverHit?.kind === "border_dispute" && this.hoverHit.dispute?.id === dispute.id;
        const dPulse = 0.5 + 0.5 * Math.sin(now * 0.0075 + Number(dispute.id ?? 0) * 1.13);
        const dr = clamp(tier === 1 ? 12 : 12 * z + 4, 11, 24);
        const hr = dr * 0.56;

        ctx.save();

        // Cross-hatched pulsing crimson warning diamond
        ctx.beginPath();
        ctx.moveTo(s.x, s.y - hr);
        ctx.lineTo(s.x + dr, s.y);
        ctx.lineTo(s.x, s.y + hr);
        ctx.lineTo(s.x - dr, s.y);
        ctx.closePath();

        ctx.fillStyle = `rgba(220, 38, 38, ${(0.16 + dPulse * 0.16).toFixed(3)})`;
        ctx.fill();

        // Clipped diagonal cross-hatch lines inside the diamond
        ctx.save();
        ctx.clip();
        ctx.strokeStyle = `rgba(255, 92, 102, ${(0.55 + dPulse * 0.35).toFixed(3)})`;
        ctx.lineWidth = 1.0;
        const step = 4.5;
        ctx.beginPath();
        for (let off = -dr - hr; off <= dr + hr; off += step) {
          ctx.moveTo(s.x + off - hr, s.y - hr);
          ctx.lineTo(s.x + off + hr, s.y + hr);
          ctx.moveTo(s.x + off + hr, s.y - hr);
          ctx.lineTo(s.x + off - hr, s.y + hr);
        }
        ctx.stroke();
        ctx.restore();

        // Crisp pulsing crimson diamond border
        ctx.strokeStyle = isHovered
          ? "#ffb4ba"
          : `rgba(255, 75, 92, ${(0.72 + dPulse * 0.28).toFixed(3)})`;
        ctx.lineWidth = isHovered ? 2.0 : 1.45;
        ctx.stroke();

        // Expanding radar pulse ring
        const pRad = dr + 3 + dPulse * 6;
        ctx.strokeStyle = `rgba(255, 75, 92, ${((1 - dPulse) * 0.55).toFixed(3)})`;
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(s.x, s.y - pRad * 0.56);
        ctx.lineTo(s.x + pRad, s.y);
        ctx.lineTo(s.x, s.y + pRad * 0.56);
        ctx.lineTo(s.x - pRad, s.y);
        ctx.closePath();
        ctx.stroke();

        // Floating `⚔ DISPUTE` warning beacon tag
        const label = "⚔ DISPUTE";
        ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(label).width;
        const bw = Math.ceil(tw + 10);
        const bh = 15;
        const bx = Math.round(s.x - bw * 0.5);
        const by = Math.round(s.y - hr - bh - 5);

        ctx.fillStyle = isHovered ? "rgba(68, 14, 18, 0.97)" : "rgba(38, 10, 14, 0.93)";
        ctx.fillRect(bx, by, bw, bh);
        ctx.strokeStyle = isHovered ? "#ffb4ba" : "#ff4b5c";
        ctx.lineWidth = isHovered ? 1.5 : 1.1;
        ctx.strokeRect(bx, by, bw, bh);

        ctx.fillStyle = "#ffe0e3";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(label, s.x, by + bh * 0.5 + 0.5);

        ctx.restore();

        const nameA = this._resolveActorDisplayName(dispute.actor_a, dispute.actor_a_name);
        const nameB = this._resolveActorDisplayName(dispute.actor_b, dispute.actor_b_name);
        const overlap = Math.max(0, Math.round(Number(dispute.overlap_tiles ?? 0)));
        this._hitBorderDisputes.push({
          kind: "border_dispute",
          dispute,
          tooltip: `Border Dispute: ${nameA} vs ${nameB} · ${overlap} tiles`,
          bx,
          by,
          bw,
          bh,
          sx: s.x,
          sy: s.y,
          r: Math.max(15, dr + 4),
        });
      }
    }
  }

  _drawPioneerConvoysLayer(ctx, now, tier) {
    const pioneers = this.overview?.pioneer_convoys;
    if (!Array.isArray(pioneers) || !pioneers.length) return;

    const z = this.cam.zoom;
    const t = now * 0.001;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.006);
    const dashOff = -(now * 0.022) % 16;

    for (const pc of pioneers) {
      if (!pc || pc.x == null || pc.y == null) continue;
      const px0 = Number(pc.x);
      const py0 = Number(pc.y);
      const tx0 = Number(pc.target_x ?? px0);
      const ty0 = Number(pc.target_y ?? py0);
      const fCol = pc.actor_id != null ? this.getActorColor(pc.actor_id) : "#e8b44c";
      const isHovered = this.hoverHit?.kind === "pioneer_convoy" && this.hoverHit.pioneer?.id === pc.id;

      // 1. Dashed settler trail to (target_x, target_y)
      const sCur = this.worldToScreen(px0 + 0.5, py0 + 0.5, this._sampleElevation(px0, py0));
      const sDst = this.worldToScreen(tx0 + 0.5, ty0 + 0.5, this._sampleElevation(tx0, ty0));

      ctx.save();
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.beginPath();
      if (Array.isArray(pc.route_tiles) && pc.route_tiles.length >= 2) {
        const startIdx = clamp(Number(pc.route_idx ?? 0), 0, pc.route_tiles.length - 1);
        ctx.moveTo(sCur.x, sCur.y);
        for (let i = startIdx; i < pc.route_tiles.length; i++) {
          const pt = this._extractTileXY(pc.route_tiles[i]);
          if (!pt) continue;
          const sp = this.worldToScreen(pt.x + 0.5, pt.y + 0.5, this._sampleElevation(pt.x, pt.y));
          ctx.lineTo(sp.x, sp.y);
        }
        ctx.lineTo(sDst.x, sDst.y);
      } else {
        ctx.moveTo(sCur.x, sCur.y);
        ctx.lineTo(sDst.x, sDst.y);
      }

      // Dark backing + faction-tinted dashed settler trail
      ctx.strokeStyle = "rgba(12, 10, 8, 0.72)";
      ctx.lineWidth = tier === 1 ? 3.0 : Math.max(2.6, 3.0 * z);
      ctx.stroke();

      ctx.strokeStyle = isHovered ? "#fff0a8" : fCol;
      ctx.lineWidth = tier === 1 ? 1.8 : Math.max(1.6, 1.8 * z);
      ctx.setLineDash([5, 4]);
      ctx.lineDashOffset = dashOff;
      ctx.stroke();
      ctx.setLineDash([]);

      // Target settlement stake diamond at (target_x, target_y)
      if (sDst.x > -30 && sDst.x < this.viewW + 30 && sDst.y > -30 && sDst.y < this.viewH + 30) {
        const sr = isHovered ? 5.2 : 4.0;
        ctx.strokeStyle = fCol;
        ctx.fillStyle = "rgba(14, 12, 9, 0.88)";
        ctx.lineWidth = 1.3;
        ctx.beginPath();
        ctx.moveTo(sDst.x, sDst.y - sr * 0.65);
        ctx.lineTo(sDst.x + sr, sDst.y);
        ctx.lineTo(sDst.x, sDst.y + sr * 0.65);
        ctx.lineTo(sDst.x - sr, sDst.y);
        ctx.closePath();
        ctx.fill();
        ctx.stroke();
      }
      ctx.restore();

      if (sCur.x < -100 || sCur.y < -70 || sCur.x > this.viewW + 100 || sCur.y > this.viewH + 70) {
        continue;
      }

      // 2. Distinct pixel settler wagon + waving faction flag sprite
      const sc = tier === 1 ? 1.0 : clamp(z * 0.92, 0.98, 1.9);
      const idSeed = Number(pc.id ?? 0) * 1.73;
      const bob = Math.abs(Math.sin(t * 4.8 + idSeed)) * 1.2 * sc;
      const sx = sCur.x;
      const sy = sCur.y - bob;

      ctx.save();

      // Ground shadow
      ctx.fillStyle = "rgba(8, 6, 4, 0.55)";
      ctx.beginPath();
      ctx.ellipse(sCur.x, sCur.y + 1.8 * sc, 7.2 * sc, 2.8 * sc, 0, 0, Math.PI * 2);
      ctx.fill();

      // Subtle faction halo ring
      ctx.strokeStyle = isHovered
        ? `rgba(255, 224, 120, ${(0.75 + pulse * 0.25).toFixed(3)})`
        : fCol;
      ctx.globalAlpha = isHovered ? 0.95 : 0.62;
      ctx.lineWidth = isHovered ? 1.8 : 1.2;
      ctx.beginPath();
      ctx.ellipse(sCur.x, sCur.y + 0.9 * sc, (8.4 + pulse * 1.8) * sc, (4.2 + pulse * 0.9) * sc, 0, 0, Math.PI * 2);
      ctx.stroke();
      ctx.globalAlpha = 1;

      // Dark pixel outline for covered settler wagon
      ctx.fillStyle = "#120e0a";
      ctx.fillRect(sx - 6.8 * sc, sy - 8.2 * sc, 13.6 * sc, 8.2 * sc);

      // Arched canvas pioneer wagon hood (warm parchment with faction-tinted band)
      ctx.fillStyle = "#efe2c4";
      ctx.fillRect(sx - 5.8 * sc, sy - 7.5 * sc, 10.6 * sc, 4.4 * sc);
      ctx.fillStyle = "#d4c29a";
      ctx.fillRect(sx - 5.4 * sc, sy - 4.4 * sc, 9.8 * sc, 1.3 * sc);
      // Ribbing lines on canvas cover
      ctx.fillStyle = "rgba(84, 62, 36, 0.45)";
      ctx.fillRect(sx - 2.6 * sc, sy - 7.4 * sc, 0.9 * sc, 4.2 * sc);
      ctx.fillRect(sx + 1.0 * sc, sy - 7.4 * sc, 0.9 * sc, 4.2 * sc);

      // Timber wagon chassis + faction heraldry trim
      ctx.fillStyle = "#7c4e24";
      ctx.fillRect(sx - 6.0 * sc, sy - 3.2 * sc, 12.0 * sc, 2.8 * sc);
      ctx.fillStyle = fCol;
      ctx.fillRect(sx - 5.6 * sc, sy - 2.4 * sc, 11.2 * sc, 1.2 * sc);

      // Spoked wooden wagon wheels
      for (const wx0 of [-3.6 * sc, 3.4 * sc]) {
        ctx.fillStyle = "#120e0a";
        ctx.beginPath();
        ctx.arc(sx + wx0, sy + 0.3 * sc, 2.0 * sc, 0, Math.PI * 2);
        ctx.fill();
        ctx.strokeStyle = "#e0a958";
        ctx.lineWidth = Math.max(0.9, 1.0 * sc);
        ctx.beginPath();
        ctx.arc(sx + wx0, sy + 0.3 * sc, 1.5 * sc, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Tall faction pioneer flag mounted at front of wagon
      const poleX = sx + 5.0 * sc;
      const poleTop = sy - 14.2 * sc;
      ctx.fillStyle = "#e6d2a4";
      ctx.fillRect(poleX - 0.5 * sc, poleTop, 1.1 * sc, 11.4 * sc);
      const wave = Math.sin(t * 5.2 + idSeed) * 1.1 * sc;
      ctx.fillStyle = "#120e0a";
      ctx.beginPath();
      ctx.moveTo(poleX + 0.4 * sc, poleTop - 0.5 * sc);
      ctx.lineTo(poleX + 7.4 * sc, poleTop + 1.6 * sc + wave);
      ctx.lineTo(poleX + 0.4 * sc, poleTop + 4.8 * sc);
      ctx.closePath();
      ctx.fill();
      ctx.fillStyle = fCol;
      ctx.beginPath();
      ctx.moveTo(poleX + 0.8 * sc, poleTop + 0.3 * sc);
      ctx.lineTo(poleX + 6.4 * sc, poleTop + 1.8 * sc + wave);
      ctx.lineTo(poleX + 0.8 * sc, poleTop + 4.0 * sc);
      ctx.closePath();
      ctx.fill();

      // 3. Crisp tiny tag (`CITY`, `FOB`, or `BOOM` + `target_name`)
      const rawKind = String(pc.kind || "city").toLowerCase();
      const kindTag = rawKind.includes("fob") || rawKind.includes("base")
        ? "FOB"
        : rawKind.includes("boom")
          ? "BOOM"
          : "CITY";
      const rawName = String(pc.target_name || "").trim();
      const shortName = rawName.length > 14 ? `${rawName.slice(0, 13)}…` : rawName;
      const tagText = shortName ? `${kindTag} ${shortName}` : kindTag;

      ctx.font = '700 8.5px "JetBrains Mono", ui-monospace, monospace';
      const tw = ctx.measureText(tagText).width;
      const bw = Math.ceil(tw + 12);
      const bh = 14;
      const bx = Math.round(sx - bw * 0.5);
      const by = Math.round(poleTop - bh - 4);

      ctx.fillStyle = isHovered ? "rgba(32, 24, 12, 0.96)" : "rgba(15, 13, 10, 0.92)";
      ctx.fillRect(bx, by, bw, bh);
      ctx.strokeStyle = isHovered ? "#ffe078" : fCol;
      ctx.lineWidth = isHovered ? 1.4 : 1.0;
      ctx.strokeRect(bx, by, bw, bh);

      // Left faction color tick
      ctx.fillStyle = fCol;
      ctx.fillRect(bx + 1, by + 1, 3, bh - 2);

      ctx.fillStyle = "#f7ecd4";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(tagText, bx + 6, by + bh * 0.5 + 0.5);

      ctx.restore();

      this._hitPioneers.push({
        kind: "pioneer_convoy",
        pioneer: pc,
        kindTag,
        color: fCol,
        bx,
        by,
        bw,
        bh,
        sx: sCur.x,
        sy: sCur.y - 4 * sc,
        r: Math.max(14, 11 * sc),
      });
    }
  }

  _drawTopoPeaksLayer(ctx, now, tier) {
    if (!Array.isArray(this._topoPeaks) || !this._topoPeaks.length) return;
    ctx.save();
    ctx.font = '700 10px "JetBrains Mono", ui-monospace, monospace';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    for (const pk of this._topoPeaks) {
      const elev = this._sampleElevation(pk.wx, pk.wy);
      const s = this.worldToScreen(pk.wx, pk.wy, elev);
      if (s.x < -70 || s.y < -40 || s.x > this.viewW + 70 || s.y > this.viewH + 40) continue;

      // Crisp summit survey triangle anchored right on the 3D peak
      ctx.fillStyle = "#f4f0e4";
      ctx.strokeStyle = "#16110c";
      ctx.lineWidth = 1.25;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - 4.5);
      ctx.lineTo(s.x + 4, s.y + 2.5);
      ctx.lineTo(s.x - 4, s.y + 2.5);
      ctx.closePath();
      ctx.fill();
      ctx.stroke();

      // Vertical cartographic leader stem
      const pillY = s.y - (tier >= 2 ? 22 : 18);
      ctx.strokeStyle = "rgba(244, 240, 228, 0.65)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - 4.5);
      ctx.lineTo(s.x, pillY + 7.5);
      ctx.stroke();

      // Compact altitude callout pill (`▲ 242m`)
      const label = `▲ ${pk.meters}m`;
      const tw = ctx.measureText(label).width;
      const pw = Math.ceil(tw) + 10;
      const ph = 15;
      const bx = Math.round(s.x - pw * 0.5);
      const by = Math.round(pillY - ph * 0.5);

      ctx.fillStyle = "rgba(18, 16, 13, 0.90)";
      ctx.fillRect(bx, by, pw, ph);
      ctx.strokeStyle = pk.elev >= 0.82 ? "#f4f0e4" : "#d8be84";
      ctx.lineWidth = 1;
      ctx.strokeRect(bx + 0.5, by + 0.5, pw - 1, ph - 1);

      ctx.fillStyle = pk.elev >= 0.82 ? "#faf6ec" : "#f0dca8";
      ctx.fillText(label, s.x, by + ph * 0.5 + 0.5);
    }
    ctx.restore();
  }

  _drawRiverHydrologyOverlay(ctx, now, tier) {
    const metrics = this.overview?.region_river_metrics;
    const settlements = this.overview?.settlements;
    if (!Array.isArray(metrics) || !metrics.length || !Array.isArray(settlements)) return;

    const byRegion = new Map();
    for (const st of settlements) {
      if (st && st.region_id != null && st.x != null && st.y != null) {
        byRegion.set(Number(st.region_id), st);
      }
    }

    for (const rm of metrics) {
      if (!rm || rm.region_id == null) continue;
      const st = byRegion.get(Number(rm.region_id));
      if (!st) continue;

      const elev = this._sampleElevation(st.x, st.y);
      const s = this.worldToScreen(st.x, st.y, elev);
      if (s.x < -140 || s.y < -60 || s.x > this.viewW + 140 || s.y > this.viewH + 60) continue;

      const riverId = rm.river_id ?? 0;
      const flowNum = Number(rm.water_flow ?? 0);
      const flowStr = Number.isFinite(flowNum) ? flowNum.toFixed(2) : "0.00";
      const effNum = Number(rm.effluent ?? 0);
      const effVal = Number.isFinite(effNum) ? effNum : 0;
      const effPct = Math.round(effVal * 100);

      // Emerald when clean (< 0.15), amber when stressed (0.15..0.30), crimson when heavily polluted (>= 0.30)
      let toneColor = "#34d399";
      let bgColor = "rgba(8, 28, 22, 0.92)";
      let textColor = "#d1fae5";
      if (effVal >= 0.30) {
        toneColor = "#f87171";
        bgColor = "rgba(38, 12, 14, 0.93)";
        textColor = "#fee2e2";
      } else if (effVal >= 0.15) {
        toneColor = "#fbbf24";
        bgColor = "rgba(36, 26, 8, 0.93)";
        textColor = "#fef3c7";
      }

      const label = `R${riverId} FLOW ${flowStr} · EFF ${effPct}%`;

      ctx.save();
      ctx.font = '700 8.8px "JetBrains Mono", ui-monospace, monospace';
      const tw = ctx.measureText(label).width;
      const bw = Math.ceil(tw + 16);
      const bh = 16;
      // Place beside/just below settlement anchor so it never covers the settlement banner above
      const offsetY = tier === 1 ? 10 : tier === 2 ? 14 : 18;
      const bx = Math.round(s.x - bw * 0.5);
      const by = Math.round(s.y + offsetY);

      ctx.fillStyle = bgColor;
      ctx.fillRect(bx, by, bw, bh);
      ctx.strokeStyle = toneColor;
      ctx.lineWidth = 1.15;
      ctx.strokeRect(bx, by, bw, bh);

      // Left colored hydrology bar + tiny droplet dot
      ctx.fillStyle = toneColor;
      ctx.fillRect(bx + 1, by + 1, 3, bh - 2);
      ctx.beginPath();
      ctx.arc(bx + 8.5, by + bh * 0.5, 2.2, 0, Math.PI * 2);
      ctx.fill();

      ctx.fillStyle = textColor;
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(label, bx + 13, by + bh * 0.5 + 0.5);
      ctx.restore();
    }
  }

  _drawHoveredDisputeTooltip(ctx) {
    const hit = this.hoverHit;
    if (!hit) return;

    if (hit.kind === "border_dispute" && hit.dispute) {
      const bd = hit.dispute;
      const nameA = this._resolveActorDisplayName(bd.actor_a, bd.actor_a_name);
      const nameB = this._resolveActorDisplayName(bd.actor_b, bd.actor_b_name);
      const overlap = Math.max(0, Math.round(Number(bd.overlap_tiles ?? 0)));
      const line1 = `Border Dispute: ${nameA} vs ${nameB} · ${overlap} tiles`;
      const tension = Number(bd.tension_bonus ?? 0);
      const line2 = `(${Math.round(bd.x ?? 0)}, ${Math.round(bd.y ?? 0)})${tension ? ` · Tension +${tension}` : ""}${bd.opened_tick != null ? ` · Since T${bd.opened_tick}` : ""}`;

      const s = this.worldToScreen(Number(bd.x) + 0.5, Number(bd.y) + 0.5, this._sampleElevation(bd.x, bd.y));
      ctx.save();
      ctx.font = '700 10px "JetBrains Mono", ui-monospace, monospace';
      const w1 = ctx.measureText(line1).width;
      ctx.font = '600 9px "JetBrains Mono", ui-monospace, monospace';
      const w2 = ctx.measureText(line2).width;
      const boxW = Math.ceil(Math.max(w1, w2) + 22);
      const boxH = 38;
      const bx = Math.round(clamp(s.x + 14, 8, this.viewW - boxW - 8));
      const by = Math.round(clamp(s.y - boxH - 14, 8, this.viewH - boxH - 8));

      ctx.fillStyle = "rgba(28, 10, 12, 0.96)";
      ctx.fillRect(bx, by, boxW, boxH);
      ctx.strokeStyle = "#ff4b5c";
      ctx.lineWidth = 1.3;
      ctx.strokeRect(bx, by, boxW, boxH);
      ctx.fillStyle = "#ff4b5c";
      ctx.fillRect(bx + 1, by + 1, 3, boxH - 2);

      ctx.font = '700 10px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "#ffe2e5";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(line1, bx + 10, by + 13);

      ctx.font = '600 9px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "#d99ea5";
      ctx.fillText(line2, bx + 10, by + 28);
      ctx.restore();
      return;
    }

    if (hit.kind === "pioneer_convoy" && hit.pioneer) {
      const pc = hit.pioneer;
      const actorName = this._resolveActorDisplayName(pc.actor_id, pc.actor_name);
      const line1 = `${hit.kindTag || "CITY"} Pioneer: ${pc.target_name || "Frontier"} (${actorName})`;
      const line2 = `${pc.settlers ?? 0} settlers · Timber ${pc.timber ?? 0} · Stone ${pc.stone ?? 0} · Tools ${pc.tools ?? 0} · Food ${pc.food ?? 0}`;

      const s = this.worldToScreen(Number(pc.x) + 0.5, Number(pc.y) + 0.5, this._sampleElevation(pc.x, pc.y));
      ctx.save();
      ctx.font = '700 10px "JetBrains Mono", ui-monospace, monospace';
      const w1 = ctx.measureText(line1).width;
      ctx.font = '600 9px "JetBrains Mono", ui-monospace, monospace';
      const w2 = ctx.measureText(line2).width;
      const boxW = Math.ceil(Math.max(w1, w2) + 22);
      const boxH = 38;
      const bx = Math.round(clamp(s.x + 14, 8, this.viewW - boxW - 8));
      const by = Math.round(clamp(s.y - boxH - 14, 8, this.viewH - boxH - 8));

      ctx.fillStyle = "rgba(16, 13, 10, 0.96)";
      ctx.fillRect(bx, by, boxW, boxH);
      ctx.strokeStyle = hit.color || "#e09a3e";
      ctx.lineWidth = 1.25;
      ctx.strokeRect(bx, by, boxW, boxH);
      ctx.fillStyle = hit.color || "#e09a3e";
      ctx.fillRect(bx + 1, by + 1, 3, boxH - 2);

      ctx.font = '700 10px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "#f7ecd4";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(line1, bx + 10, by + 13);

      ctx.font = '600 9px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "#c9bfa8";
      ctx.fillText(line2, bx + 10, by + 28);
      ctx.restore();
    }
  }

  _drawWorkplacesLayer(ctx, now, tier) {
    if (!Array.isArray(this.chunkWorkplaces) || !this.chunkWorkplaces.length) return;

    const z = this.cam.zoom;
    const pulse = 0.55 + 0.45 * Math.sin(now * 0.006);

    for (const wp of this.chunkWorkplaces) {
      if (!wp || wp.x == null || wp.y == null) continue;
      const wx = Math.floor(wp.x);
      const wy = Math.floor(wp.y);
      const elev = this._sampleElevation(wx, wy);
      const s = this.worldToScreen(wx + 0.5, wy + 0.5, elev);
      if (s.x < -60 || s.y < -60 || s.x > this.viewW + 60 || s.y > this.viewH + 60) continue;

      const isSelected = this.selectedWorkplaceId != null && wp.id === this.selectedWorkplaceId;
      const isHovered = this.hoverHit?.kind === "workplace" && this.hoverHit.workplace?.id === wp.id;

      // Register hitbox for Tier 2 & Tier 3 clickable workplaces
      this._hitWorkplaces.push({
        kind: "workplace",
        workplace: wp,
        sx: s.x,
        sy: s.y - 3 * z,
        r: Math.max(13, 11.5 * z),
      });

      if (isSelected || isHovered) {
        // Crisp pulsing amber isometric tile footprint outline
        const pTop = this.worldToScreen(wx, wy, elev);
        const pRight = this.worldToScreen(wx + 1, wy, elev);
        const pBot = this.worldToScreen(wx + 1, wy + 1, elev);
        const pLeft = this.worldToScreen(wx, wy + 1, elev);

        ctx.save();
        ctx.beginPath();
        ctx.moveTo(pTop.x, pTop.y);
        ctx.lineTo(pRight.x, pRight.y);
        ctx.lineTo(pBot.x, pBot.y);
        ctx.lineTo(pLeft.x, pLeft.y);
        ctx.closePath();

        ctx.fillStyle = isSelected
          ? `rgba(240, 196, 81, ${(0.18 + pulse * 0.14).toFixed(3)})`
          : "rgba(240, 196, 81, 0.16)";
        ctx.fill();

        ctx.strokeStyle = isSelected
          ? `rgba(255, 224, 112, ${(0.75 + pulse * 0.25).toFixed(3)})`
          : "#f0c451";
        ctx.lineWidth = isSelected ? 2.2 : 1.6;
        ctx.stroke();

        // Floating workplace tag
        const staff = `${wp.worker_count ?? 0}/${wp.max_workers ?? 0}`;
        const label = `⚒ ${wp.name || wp.kind_label || "Workplace"} · ${staff}`;
        ctx.font = '700 9.5px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(label).width;
        const bx = Math.round(s.x - tw * 0.5 - 5);
        const by = Math.round(s.y - 20 * z - 15);
        ctx.fillStyle = isSelected ? "rgba(38, 27, 10, 0.95)" : "rgba(16, 13, 10, 0.90)";
        ctx.fillRect(bx, by, tw + 10, 15);
        ctx.strokeStyle = isSelected ? "#ffe078" : "#e09a3e";
        ctx.lineWidth = 1.1;
        ctx.strokeRect(bx, by, tw + 10, 15);
        ctx.fillStyle = "#fff2cc";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(label, s.x, by + 7.5);
        ctx.restore();
      } else if (tier >= 3 && z >= 1.55) {
        // Subtle tiny staff indicator pip at deep street zoom so buildings feel alive
        const count = Number(wp.worker_count ?? 0);
        if (count > 0) {
          ctx.save();
          const pip = `${count}`;
          ctx.font = '700 8.5px "JetBrains Mono", ui-monospace, monospace';
          const pw = ctx.measureText(pip).width + 6;
          const bx = Math.round(s.x - pw * 0.5);
          const by = Math.round(s.y + 4 * z);
          ctx.fillStyle = "rgba(20, 15, 9, 0.80)";
          ctx.fillRect(bx, by, pw, 11);
          ctx.strokeStyle = "rgba(224, 154, 62, 0.65)";
          ctx.lineWidth = 0.8;
          ctx.strokeRect(bx, by, pw, 11);
          ctx.fillStyle = "#f5d376";
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillText(pip, s.x, by + 5.5);
          ctx.restore();
        }
      }
    }
  }

  _drawPinTag(ctx, x, y, text, borderCol, textCol, bgCol = "rgba(14, 12, 9, 0.92)") {
    ctx.save();
    // Anchor diamond
    ctx.fillStyle = borderCol;
    ctx.beginPath();
    ctx.moveTo(x, y - 4);
    ctx.lineTo(x + 4, y);
    ctx.lineTo(x, y + 4);
    ctx.lineTo(x - 4, y);
    ctx.closePath();
    ctx.fill();

    // Label plate above anchor
    ctx.font = '700 8.5px "JetBrains Mono", ui-monospace, monospace';
    const tw = ctx.measureText(text).width;
    const bw = tw + 8;
    const bh = 13;
    const bx = Math.round(x - bw * 0.5);
    const by = Math.round(y - bh - 6);
    ctx.fillStyle = bgCol;
    ctx.fillRect(bx, by, bw, bh);
    ctx.strokeStyle = borderCol;
    ctx.lineWidth = 1;
    ctx.strokeRect(bx, by, bw, bh);
    ctx.fillStyle = textCol;
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, x, by + bh * 0.5 + 0.5);
    ctx.restore();
  }

  _drawCommuteArcs(ctx, now) {
    const dashOff = -(now * 0.025) % 14;

    const drawPersonCommute = (p, isPrimary) => {
      if (!p || p.x == null || p.y == null) return;
      const interp = this._personInterp.get(p.id);
      const px = interp ? interp.x : p.x;
      const py = interp ? interp.y : p.y;
      const pScreen = this.worldToScreen(px, py, this._sampleElevation(px, py));

      const hasHome = p.home_wx != null && p.home_wy != null;
      const wp = p.workplace_id != null
        ? this.chunkWorkplaces.find((w) => w && w.id === p.workplace_id)
        : null;

      if (!hasHome && !wp) return;

      ctx.save();
      ctx.lineCap = "round";
      ctx.setLineDash([5, 4]);
      ctx.lineDashOffset = dashOff;

      if (hasHome) {
        const hx = Number(p.home_wx) + 0.5;
        const hy = Number(p.home_wy) + 0.5;
        const hScreen = this.worldToScreen(hx, hy, this._sampleElevation(hx, hy));
        const mx = (hScreen.x + pScreen.x) * 0.5;
        const my = (hScreen.y + pScreen.y) * 0.5 - Math.min(28, Math.hypot(pScreen.x - hScreen.x, pScreen.y - hScreen.y) * 0.16);

        ctx.strokeStyle = isPrimary ? "rgba(245, 200, 92, 0.88)" : "rgba(245, 200, 92, 0.55)";
        ctx.lineWidth = isPrimary ? 2.0 : 1.4;
        ctx.beginPath();
        ctx.moveTo(hScreen.x, hScreen.y);
        ctx.quadraticCurveTo(mx, my, pScreen.x, pScreen.y);
        ctx.stroke();

        ctx.setLineDash([]);
        this._drawPinTag(ctx, hScreen.x, hScreen.y, "[HOME]", "#f0c451", "#fff2ba");
        ctx.setLineDash([5, 4]);
        ctx.lineDashOffset = dashOff;
      }

      if (wp && wp.x != null && wp.y != null) {
        const wx = Number(wp.x) + 0.5;
        const wy = Number(wp.y) + 0.5;
        const wScreen = this.worldToScreen(wx, wy, this._sampleElevation(wx, wy));
        const mx = (pScreen.x + wScreen.x) * 0.5;
        const my = (pScreen.y + wScreen.y) * 0.5 - Math.min(28, Math.hypot(wScreen.x - pScreen.x, wScreen.y - pScreen.y) * 0.16);

        ctx.strokeStyle = isPrimary ? "rgba(78, 228, 214, 0.90)" : "rgba(78, 228, 214, 0.58)";
        ctx.lineWidth = isPrimary ? 2.0 : 1.4;
        ctx.beginPath();
        ctx.moveTo(pScreen.x, pScreen.y);
        ctx.quadraticCurveTo(mx, my, wScreen.x, wScreen.y);
        ctx.stroke();

        ctx.setLineDash([]);
        this._drawPinTag(ctx, wScreen.x, wScreen.y, "[WORK]", "#52e0d2", "#c4fff8");
      }

      ctx.restore();
    };

    const drawWorkplaceThreads = (wp, isPrimary) => {
      if (!wp || wp.x == null || wp.y == null) return;
      const wx = Number(wp.x) + 0.5;
      const wy = Number(wp.y) + 0.5;
      const wScreen = this.worldToScreen(wx, wy, this._sampleElevation(wx, wy));
      const workers = (this.visiblePeople || []).filter(
        (p) => p && p.workplace_id === wp.id && p.x != null && p.y != null
      );
      if (!workers.length) return;

      ctx.save();
      ctx.lineCap = "round";
      ctx.setLineDash([5, 4]);
      ctx.lineDashOffset = dashOff;
      ctx.strokeStyle = isPrimary ? "rgba(78, 228, 214, 0.86)" : "rgba(78, 228, 214, 0.56)";
      ctx.lineWidth = isPrimary ? 1.8 : 1.3;

      for (const p of workers) {
        const interp = this._personInterp.get(p.id);
        const px = interp ? interp.x : p.x;
        const py = interp ? interp.y : p.y;
        const pScreen = this.worldToScreen(px, py, this._sampleElevation(px, py));
        const mx = (wScreen.x + pScreen.x) * 0.5;
        const my = (wScreen.y + pScreen.y) * 0.5 - Math.min(26, Math.hypot(pScreen.x - wScreen.x, pScreen.y - wScreen.y) * 0.14);

        ctx.beginPath();
        ctx.moveTo(wScreen.x, wScreen.y);
        ctx.quadraticCurveTo(mx, my, pScreen.x, pScreen.y);
        ctx.stroke();

        // Worker endpoint ring
        ctx.save();
        ctx.setLineDash([]);
        ctx.strokeStyle = "#78f5e8";
        ctx.lineWidth = 1.3;
        ctx.beginPath();
        ctx.arc(pScreen.x, pScreen.y, 4.2, 0, Math.PI * 2);
        ctx.stroke();
        ctx.restore();
      }

      ctx.setLineDash([]);
      this._drawPinTag(ctx, wScreen.x, wScreen.y, "[WORK]", "#52e0d2", "#c4fff8");
      ctx.restore();
    };

    // Draw selected citizen / workplace arcs first, then hovered on top
    const hoveredPerson = this.hoverHit?.kind === "person" ? this.hoverHit.person : null;
    const hoveredWp = this.hoverHit?.kind === "workplace" ? this.hoverHit.workplace : null;

    if (this.selectedPersonId != null && hoveredPerson?.id !== this.selectedPersonId) {
      const selP = (this.visiblePeople || []).find((p) => p && p.id === this.selectedPersonId);
      if (selP) drawPersonCommute(selP, !hoveredPerson && !hoveredWp);
    }
    if (this.selectedWorkplaceId != null && hoveredWp?.id !== this.selectedWorkplaceId) {
      const selW = (this.chunkWorkplaces || []).find((w) => w && w.id === this.selectedWorkplaceId);
      if (selW) drawWorkplaceThreads(selW, !hoveredPerson && !hoveredWp);
    }

    if (hoveredPerson) {
      drawPersonCommute(hoveredPerson, true);
    } else if (hoveredWp) {
      drawWorkplaceThreads(hoveredWp, true);
    }
  }

  _resolveSeamOwnerName(sm) {
    if (!sm || sm.claimed_by_actor == null) return null;
    if (sm.claimed_by_name) return String(sm.claimed_by_name);
    const actors = this.worldState?.actors;
    if (Array.isArray(actors)) {
      const a = actors.find((x) => x && Number(x.id) === Number(sm.claimed_by_actor));
      if (a?.name) return String(a.name);
    }
    return `Realm e${sm.claimed_by_actor}`;
  }

  _drawSeamsLayer(ctx, now, tier) {
    const seams = this.overview?.seams;
    if (!Array.isArray(seams) || !seams.length) return;

    const geoMode = this.overlay === "geology";
    const onlyClaimedTier1 = !geoMode && tier === 1 && seams.length > 48; // keep Tier 1 calm unless geology toggled, but always show claimed seams

    const pulse = 0.65 + 0.35 * Math.sin(now * 0.0055);
    const z = this.cam.zoom;

    for (const sm of seams) {
      if (sm == null || sm.x == null || sm.y == null) continue;
      const isClaimed = sm.claimed_by_actor != null;
      const isHovered = this.hoverHit?.kind === "seam" && (
        sm.id != null
          ? this.hoverHit.seam?.id === sm.id
          : (this.hoverHit.seam?.x === sm.x && this.hoverHit.seam?.y === sm.y)
      );
      const isSelected = this.selectedFeature?.kind === "seam" && (
        sm.id != null && this.selectedFeature.id != null
          ? this.selectedFeature.id === sm.id
          : (Math.round(this.selectedFeature.x) === Math.round(sm.x) && Math.round(this.selectedFeature.y) === Math.round(sm.y))
      );

      if (onlyClaimedTier1 && !isClaimed && !isHovered && !isSelected) continue;

      const depKey = this._decodeDeposit(sm.kind_name || sm.kind);
      const meta = DEPOSIT_META[depKey] || DEPOSIT_META.iron;
      const s = this.worldToScreen(sm.x, sm.y, this._sampleElevation(sm.x, sm.y));
      if (s.x < -60 || s.y < -40 || s.x > this.viewW + 60 || s.y > this.viewH + 40) continue;

      const rawRich = sm.richness_total ?? sm.richness;
      const richness = rawRich != null && Number.isFinite(Number(rawRich))
        ? Math.max(0, Math.round(Number(rawRich)))
        : null;
      const isDepleted = richness !== null && richness <= 0;
      const deepProspects = Math.max(0, Math.round(Number(sm.deep_prospects ?? 0) || 0));
      const ownerName = isClaimed ? this._resolveSeamOwnerName(sm) : null;
      const heraldry = isClaimed
        ? getFactionHeraldry(sm.claimed_by_actor, null, ownerName)
        : null;
      const ownerColor = isClaimed
        ? (this.getActorColor(sm.claimed_by_actor) || heraldry.primary)
        : null;

      const rad = geoMode ? (5.5 + pulse * 2.2) : (isClaimed ? 4.2 + pulse * 0.8 : 3.4 + pulse * 0.8);

      // Pulsing outer halo in geology mode
      if (geoMode) {
        ctx.strokeStyle = isDepleted ? "#8b8378" : meta.glow;
        ctx.globalAlpha = 0.35 + pulse * 0.35;
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.arc(s.x, s.y, rad + 4.5 * pulse, 0, Math.PI * 2);
        ctx.stroke();
        ctx.globalAlpha = 1;
      }

      // Faction-colored isometric ownership ring around claimed wilderness seams
      if (isClaimed && ownerColor) {
        const ringRx = rad + 5.2 + (isHovered || isSelected ? 1.8 : 0);
        const ringRy = ringRx * 0.56;
        ctx.strokeStyle = "rgba(12, 10, 8, 0.92)";
        ctx.lineWidth = 3.2;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 1.0, ringRx, ringRy, 0, 0, Math.PI * 2);
        ctx.stroke();

        ctx.strokeStyle = ownerColor;
        ctx.lineWidth = isHovered || isSelected ? 2.1 : 1.7;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 1.0, ringRx, ringRy, 0, 0, Math.PI * 2);
        ctx.stroke();
      } else if (isHovered || isSelected) {
        const ringRx = rad + 5.0;
        ctx.strokeStyle = "#ffe078";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 1.0, ringRx, ringRx * 0.56, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Faceted diamond mineral gem (muted slate if depleted)
      ctx.fillStyle = "#100d0a";
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - rad - 1.5);
      ctx.lineTo(s.x + rad + 1.5, s.y);
      ctx.lineTo(s.x, s.y + rad + 1.5);
      ctx.lineTo(s.x - rad - 1.5, s.y);
      ctx.closePath();
      ctx.fill();

      ctx.fillStyle = isDepleted ? "#5e5750" : meta.color;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - rad);
      ctx.lineTo(s.x + rad, s.y);
      ctx.lineTo(s.x, s.y + rad);
      ctx.lineTo(s.x - rad, s.y);
      ctx.closePath();
      ctx.fill();

      if (isDepleted) {
        ctx.strokeStyle = "#26201c";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.moveTo(s.x - rad * 0.48, s.y - rad * 0.48);
        ctx.lineTo(s.x + rad * 0.48, s.y + rad * 0.48);
        ctx.stroke();
      } else {
        ctx.fillStyle = meta.glow;
        ctx.fillRect(s.x - 1.2, s.y - rad * 0.45, 2.4, 2.4);
      }

      // Deep-shaft prospect depth pips (up to 3 tiny crisp amber/cyan chevrons under the diamond)
      if (deepProspects > 0) {
        const pips = Math.min(3, deepProspects);
        const pipGap = 3.6;
        const startX = s.x - ((pips - 1) * pipGap) * 0.5;
        const pipY = s.y + rad + 3.0;
        for (let i = 0; i < pips; i++) {
          const px = startX + i * pipGap;
          ctx.fillStyle = "#100d0a";
          ctx.fillRect(px - 1.6, pipY - 1.6, 3.2, 3.2);
          ctx.fillStyle = "#78f0e4";
          ctx.fillRect(px - 1.0, pipY - 1.0, 2.0, 2.0);
        }
      }

      // Tiny SC2K outpost pennant planted right above claimed seams
      if (isClaimed && ownerColor) {
        const pSc = tier === 1 ? 0.86 : clamp(z * 0.78, 0.86, 1.45);
        const poleX = s.x + rad * 0.35;
        const poleBotY = s.y - rad * 0.55;
        const poleTopY = poleBotY - 11.5 * pSc;
        const wave = Math.sin(now * 0.0075 + Number(sm.id ?? sm.x)) * 1.05 * pSc;

        // Pole dark contrast outline + brass/ivory mast
        ctx.strokeStyle = "#100d0a";
        ctx.lineWidth = Math.max(2.2, 2.4 * pSc);
        ctx.beginPath();
        ctx.moveTo(poleX, poleBotY + 0.5);
        ctx.lineTo(poleX, poleTopY - 0.5);
        ctx.stroke();

        ctx.strokeStyle = "#f4e6c4";
        ctx.lineWidth = Math.max(1.0, 1.15 * pSc);
        ctx.beginPath();
        ctx.moveTo(poleX, poleBotY);
        ctx.lineTo(poleX, poleTopY);
        ctx.stroke();

        // Fluttering outpost pennant (dark border + faction fill + bright top accent)
        ctx.fillStyle = "#100d0a";
        ctx.beginPath();
        ctx.moveTo(poleX, poleTopY - 0.6);
        ctx.lineTo(poleX + 9.4 * pSc, poleTopY + 1.5 * pSc + wave);
        ctx.lineTo(poleX + 6.8 * pSc, poleTopY + 3.0 * pSc + wave * 0.7);
        ctx.lineTo(poleX + 9.2 * pSc, poleTopY + 4.5 * pSc + wave);
        ctx.lineTo(poleX, poleTopY + 5.0 * pSc);
        ctx.closePath();
        ctx.fill();

        ctx.fillStyle = ownerColor;
        ctx.beginPath();
        ctx.moveTo(poleX + 0.6, poleTopY + 0.2);
        ctx.lineTo(poleX + 8.3 * pSc, poleTopY + 1.6 * pSc + wave);
        ctx.lineTo(poleX + 6.0 * pSc, poleTopY + 3.0 * pSc + wave * 0.7);
        ctx.lineTo(poleX + 8.1 * pSc, poleTopY + 4.2 * pSc + wave);
        ctx.lineTo(poleX + 0.6, poleTopY + 4.3 * pSc);
        ctx.closePath();
        ctx.fill();

        if (heraldry?.secondary) {
          ctx.strokeStyle = heraldry.secondary;
          ctx.lineWidth = Math.max(0.8, 0.85 * pSc);
          ctx.beginPath();
          ctx.moveTo(poleX + 0.8, poleTopY + 0.9 * pSc);
          ctx.lineTo(poleX + 6.6 * pSc, poleTopY + 1.8 * pSc + wave * 0.8);
          ctx.stroke();
        }

        // Tiny bright mast finial
        ctx.fillStyle = "#ffe694";
        ctx.fillRect(poleX - 0.9, poleTopY - 1.3, 1.8, 1.8);
      }

      if (geoMode && (z >= 0.25 || seams.length <= 24)) {
        const suffix = `${isDepleted ? " [DEPLETED]" : ""}${deepProspects > 0 ? ` +${deepProspects}` : ""}`;
        const lbl = `${sm.name || meta.name}${suffix}`;
        ctx.font = '700 9.5px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(lbl).width;
        const dotPad = isClaimed ? 8 : 0;
        const boxW = tw + 8 + dotPad;
        const boxY = s.y + rad + (deepProspects > 0 ? 7 : 3);
        ctx.fillStyle = "rgba(14, 11, 9, 0.88)";
        ctx.fillRect(s.x - boxW * 0.5, boxY, boxW, 13);
        ctx.strokeStyle = isClaimed && ownerColor ? ownerColor : (isDepleted ? "#7d6860" : meta.color);
        ctx.lineWidth = 0.95;
        ctx.strokeRect(s.x - boxW * 0.5, boxY, boxW, 13);
        if (isClaimed && ownerColor) {
          ctx.fillStyle = ownerColor;
          ctx.fillRect(s.x - boxW * 0.5 + 3, boxY + 4, 5, 5);
        }
        ctx.fillStyle = isDepleted ? "#c7a39b" : meta.glow;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(lbl, s.x + dotPad * 0.5, boxY + 6.5);
      }

      this._hitSeams.push({
        kind: "seam",
        seam: sm,
        depKey,
        meta,
        sx: s.x,
        sy: s.y,
        r: Math.max(12, rad + 6),
        claimedByActor: sm.claimed_by_actor ?? null,
        claimedByName: ownerName,
        claimedRegion: sm.claimed_region ?? null,
        deepProspects,
        isDepleted,
      });
    }
  }

  _drawHoveredSeamTooltip(ctx) {
    const hit = this.hoverHit;
    if (!hit || hit.kind !== "seam" || !hit.seam) return;
    const sm = hit.seam;
    const depKey = hit.depKey || this._decodeDeposit(sm.kind_name || sm.kind);
    const meta = hit.meta || DEPOSIT_META[depKey] || DEPOSIT_META.iron;
    const s = this.worldToScreen(sm.x, sm.y, this._sampleElevation(sm.x, sm.y));

    const isClaimed = sm.claimed_by_actor != null;
    const ownerName = this._resolveSeamOwnerName(sm);
    const ownerColor = isClaimed ? this.getActorColor(sm.claimed_by_actor) : "#9f9482";
    const rawRich = sm.richness_total ?? sm.richness;
    const richness = rawRich != null && Number.isFinite(Number(rawRich))
      ? Math.max(0, Math.round(Number(rawRich)))
      : 0;
    const isDepleted = richness <= 0;
    const deepProspects = Math.max(0, Math.round(Number(sm.deep_prospects ?? 0) || 0));

    const title = String(sm.name || meta.name);
    const kindTag = String(sm.kind_name || meta.name).toUpperCase();
    const ownerText = isClaimed ? `Claimed by ${ownerName}` : "Unclaimed wilderness";
    const richText = `Richness ${fmtCompact(richness)}${sm.tiles != null ? ` · ${sm.tiles}t` : ""}`;
    const locBits = [];
    if (sm.claimed_region != null) {
      locBits.push(`Outpost → e${sm.claimed_region}`);
    } else if (sm.nearest_region_name) {
      locBits.push(`Near ${sm.nearest_region_name}`);
    }
    locBits.push(`(${Math.round(sm.x)}, ${Math.round(sm.y)})`);
    const locText = locBits.join(" · ");

    ctx.save();
    ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, monospace';
    const titleW = ctx.measureText(title).width;
    ctx.font = '700 8.5px "JetBrains Mono", ui-monospace, monospace';
    const kindW = ctx.measureText(kindTag).width + 8;
    const depBadgeW = isDepleted ? ctx.measureText("DEPLETED").width + 10 : 0;
    const depthBadgeW = deepProspects > 0 ? ctx.measureText(`Depth +${deepProspects}`).width + 10 : 0;

    ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
    const ownerW = ctx.measureText(ownerText).width;
    const richW = ctx.measureText(richText).width;
    const locW = ctx.measureText(locText).width;

    const row1W = 14 + titleW + 6 + kindW + (depBadgeW ? 5 + depBadgeW : 0) + (depthBadgeW ? 5 + depthBadgeW : 0);
    const row2W = 11 + ownerW + 10 + richW;
    const boxW = Math.ceil(Math.max(row1W, row2W, locW) + 18);
    const boxH = 54;

    const bx = Math.round(clamp(s.x + 14, 8, this.viewW - boxW - 8));
    const by = Math.round(clamp(s.y - boxH - 12, 8, this.viewH - boxH - 8));

    // Card plate
    ctx.fillStyle = "rgba(14, 12, 9, 0.95)";
    ctx.fillRect(bx, by, boxW, boxH);
    ctx.strokeStyle = isClaimed ? ownerColor : (isDepleted ? "#c95a50" : meta.color);
    ctx.lineWidth = 1.25;
    ctx.strokeRect(bx, by, boxW, boxH);

    // Left heraldry / mineral accent stripe
    ctx.fillStyle = isClaimed ? ownerColor : meta.color;
    ctx.fillRect(bx + 1, by + 1, 3, boxH - 2);

    // Row 1: diamond swatch, title, kind tag, optional DEPLETED and Depth +N badges
    const r1Y = by + 13;
    let cx = bx + 11;
    ctx.fillStyle = isDepleted ? "#6e655c" : meta.color;
    ctx.beginPath();
    ctx.moveTo(cx, r1Y - 4);
    ctx.lineTo(cx + 4, r1Y);
    ctx.lineTo(cx, r1Y + 4);
    ctx.lineTo(cx - 4, r1Y);
    ctx.closePath();
    ctx.fill();
    cx += 8;

    ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, monospace';
    ctx.fillStyle = "#f7ecd4";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(title, cx, r1Y);
    cx += titleW + 6;

    // Kind pill
    ctx.fillStyle = "rgba(44, 36, 26, 0.92)";
    ctx.fillRect(cx, r1Y - 6.5, kindW, 13);
    ctx.font = '700 8.5px "JetBrains Mono", ui-monospace, monospace';
    ctx.fillStyle = meta.glow;
    ctx.fillText(kindTag, cx + 4, r1Y + 0.3);
    cx += kindW + 5;

    if (isDepleted) {
      ctx.fillStyle = "rgba(128, 30, 26, 0.92)";
      ctx.fillRect(cx, r1Y - 6.5, depBadgeW, 13);
      ctx.strokeStyle = "#ff6b60";
      ctx.lineWidth = 0.85;
      ctx.strokeRect(cx, r1Y - 6.5, depBadgeW, 13);
      ctx.fillStyle = "#ffd6d2";
      ctx.fillText("DEPLETED", cx + 5, r1Y + 0.3);
      cx += depBadgeW + 5;
    }

    if (deepProspects > 0) {
      const dLbl = `Depth +${deepProspects}`;
      ctx.fillStyle = "rgba(18, 56, 58, 0.94)";
      ctx.fillRect(cx, r1Y - 6.5, depthBadgeW, 13);
      ctx.strokeStyle = "#5ee6d8";
      ctx.lineWidth = 0.85;
      ctx.strokeRect(cx, r1Y - 6.5, depthBadgeW, 13);
      ctx.fillStyle = "#b8fff8";
      ctx.fillText(dLbl, cx + 5, r1Y + 0.3);
    }

    // Row 2: Ownership status + remaining richness
    const r2Y = by + 30;
    let r2x = bx + 11;
    ctx.fillStyle = ownerColor;
    ctx.beginPath();
    ctx.arc(r2x + 2, r2Y, 3, 0, Math.PI * 2);
    ctx.fill();
    r2x += 9;

    ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
    ctx.fillStyle = isClaimed ? "#f2e7cf" : "#a89d8a";
    ctx.fillText(ownerText, r2x, r2Y);
    r2x += ownerW + 10;

    ctx.fillStyle = isDepleted ? "#ff8c82" : "#e8c474";
    ctx.fillText(richText, r2x, r2Y);

    // Row 3: Location & linked region
    const r3Y = by + 44;
    ctx.font = '500 9px "JetBrains Mono", ui-monospace, monospace';
    ctx.fillStyle = "#9d927f";
    ctx.fillText(locText, bx + 11, r3Y);

    ctx.restore();
  }

  _drawHerdsLayer(ctx, now, tier) {
    const herds = (tier >= 2 && this.chunkHerds.length) ? this.chunkHerds : (this.overview?.herds || []);
    if (!Array.isArray(herds) || !herds.length) return;

    const ecoMode = this.overlay === "ecology";
    const t = now * 0.004;
    const z = this.cam.zoom;

    for (const h of herds) {
      if (h == null || h.x == null || h.y == null) continue;
      const sp = this._decodeHerdSpecies(h.species, h.species_name);
      const s = this.worldToScreen(h.x, h.y, this._sampleElevation(h.x, h.y));
      if (s.x < -40 || s.y < -40 || s.x > this.viewW + 40 || s.y > this.viewH + 40) continue;

      if (tier === 1) {
        // Compact pastoral herd pip in Tier 1 (highlighted in ecology mode)
        const r = ecoMode ? 4.4 : 2.6;
        ctx.fillStyle = sp === "oxen" ? "#c98b48" : sp === "goats" ? "#f2ebd8" : "#6be8e0";
        ctx.strokeStyle = "#16120e";
        ctx.lineWidth = 1.1;
        ctx.beginPath();
        ctx.arc(s.x, s.y, r, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        if (ecoMode) {
          ctx.font = '700 9px "JetBrains Mono", ui-monospace, monospace';
          ctx.fillStyle = "#d8f5d2";
          ctx.textAlign = "center";
          ctx.fillText(`${h.species_name || sp} ×${h.count ?? 1}`, s.x, s.y - 8);
        }
      } else {
        // Cute multi-sprite pixel clusters in Tier 2 & Tier 3!
        const spriteCount = clamp(Math.round(Math.sqrt(Number(h.count ?? 6))), 3, 6);
        const scale = clamp(z * 1.15, 0.85, 2.4);

        for (let i = 0; i < spriteCount; i++) {
          const ang = (i / spriteCount) * Math.PI * 2 + (h.id ?? 0) * 0.7;
          const dist = (i === 0 ? 0 : 7.5 + (i % 2) * 3.5) * scale;
          const bob = Math.abs(Math.sin(t + i * 1.7 + (h.id ?? 0))) * 1.4 * scale;
          const ax = s.x + Math.cos(ang) * dist;
          const ay = s.y + Math.sin(ang) * dist * 0.55 - bob;

          // Shadow
          ctx.fillStyle = "rgba(8, 6, 4, 0.42)";
          ctx.fillRect(ax - 3 * scale, ay + 1.8 * scale + bob, 6 * scale, 1.8 * scale);

          if (sp === "oxen") {
            // DraftOxen: sturdy brown-ochre body + horns
            ctx.fillStyle = "#7a4b26";
            ctx.fillRect(ax - 3.2 * scale, ay - 2.6 * scale, 6.4 * scale, 3.6 * scale);
            ctx.fillStyle = "#543218";
            ctx.fillRect(ax - 2.8 * scale, ay + 0.8 * scale, 1.2 * scale, 1.8 * scale);
            ctx.fillRect(ax + 1.6 * scale, ay + 0.8 * scale, 1.2 * scale, 1.8 * scale);
            // Head & pale curved horns
            ctx.fillStyle = "#663c1d";
            ctx.fillRect(ax + 2.4 * scale, ay - 3.2 * scale, 2.2 * scale, 2.4 * scale);
            ctx.fillStyle = "#f2e4c4";
            ctx.fillRect(ax + 3.2 * scale, ay - 4.4 * scale, 1.8 * scale, 1.0 * scale);
          } else if (sp === "goats") {
            // WoolGoats: fluffy cream wool body + dark hooves & horns
            ctx.fillStyle = "#efe6d0";
            ctx.fillRect(ax - 2.6 * scale, ay - 2.4 * scale, 5.2 * scale, 3.0 * scale);
            ctx.fillStyle = "#d9ccb0";
            ctx.fillRect(ax - 2.2 * scale, ay - 2.8 * scale, 4.4 * scale, 1.2 * scale);
            ctx.fillStyle = "#40362c";
            ctx.fillRect(ax - 2.0 * scale, ay + 0.6 * scale, 0.9 * scale, 1.6 * scale);
            ctx.fillRect(ax + 1.2 * scale, ay + 0.6 * scale, 0.9 * scale, 1.6 * scale);
            ctx.fillStyle = "#8a7a64";
            ctx.fillRect(ax + 2.2 * scale, ay - 3.6 * scale, 1.4 * scale, 1.6 * scale);
          } else {
            // MarshWaterfowl: sleek white/teal birds with fluttering wing
            const wing = Math.sin(t * 2.4 + i * 2) > 0 ? -1.4 : 0.4;
            ctx.fillStyle = "#e8f4f2";
            ctx.fillRect(ax - 2.2 * scale, ay - 1.6 * scale, 4.4 * scale, 2.2 * scale);
            ctx.fillStyle = "#48bfb0";
            ctx.fillRect(ax - 1.4 * scale, ay + (wing - 1.2) * scale, 2.6 * scale, 1.2 * scale);
            ctx.fillStyle = "#e8a838";
            ctx.fillRect(ax + 2.2 * scale, ay - 1.4 * scale, 1.4 * scale, 0.9 * scale);
          }
        }
      }

      this._hitHerds.push({
        kind: "herd",
        herd: h,
        speciesKey: sp,
        sx: s.x,
        sy: s.y,
        r: tier === 1 ? 10 : 18,
      });
    }
  }

  _drawPeopleLayer(ctx, now, tier = 3) {
    if (!Array.isArray(this.visiblePeople) || !this.visiblePeople.length) return;

    const t = now * 0.006;
    const z = this.cam.zoom;
    const scale = tier >= 3 ? clamp(z * 0.85, 1.0, 2.4) : clamp(z * 0.92, 0.58, 1.0);

    // Depth-sort people by (x + y) so foreground citizens overlap background cleanly
    const sorted = this.visiblePeople
      .filter((p) => p && p.x != null && p.y != null)
      .slice()
      .sort((a, b) => (a.x + a.y) - (b.x + b.y));

    for (const p of sorted) {
      const interp = this._personInterp.get(p.id);
      const wx = interp ? interp.x : p.x;
      const wy = interp ? interp.y : p.y;
      const elev = this._sampleElevation(wx, wy);
      const s = this.worldToScreen(wx, wy, elev);
      if (s.x < -28 || s.y < -28 || s.x > this.viewW + 28 || s.y > this.viewH + 28) continue;

      const fsmLow = String(p.fsm_state || "").toLowerCase();
      const moving = !fsmLow.includes("idle") && !fsmLow.includes("sleep") && !fsmLow.includes("rest");
      const bob = moving ? Math.abs(Math.sin(t + (p.id ?? 0) * 1.37)) * 2.0 * scale : 0;

      const isSelected = this.selectedPersonId != null && p.id === this.selectedPersonId;
      const isHovered = this.hoverHit?.kind === "person" && this.hoverHit.person?.id === p.id;
      const isInfected = Number(p.infection_strain ?? 0) > 0;

      // Ground shadow
      ctx.fillStyle = "rgba(8, 6, 4, 0.48)";
      ctx.beginPath();
      ctx.ellipse(s.x, s.y + 1.2 * scale, 3.2 * scale, 1.5 * scale, 0, 0, Math.PI * 2);
      ctx.fill();

      // Infected crimson/violet ring
      if (isInfected) {
        const pRad = (5.2 + Math.sin(t * 1.4 + p.id) * 1.4) * scale;
        ctx.strokeStyle = "#ff4b5c";
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 0.8 * scale, pRad, pRad * 0.52, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      // Selected / hovered golden reticle ring
      if (isSelected || isHovered) {
        ctx.strokeStyle = isSelected ? "#ffe074" : "#f0c451";
        ctx.lineWidth = isSelected ? 2.0 : 1.3;
        ctx.beginPath();
        ctx.ellipse(s.x, s.y + 0.6 * scale, 6.2 * scale, 3.1 * scale, 0, 0, Math.PI * 2);
        ctx.stroke();
      }

      const px = s.x;
      const py = s.y - bob;
      const tunicCol = personRoleColor(p.emergent_title || p.role);
      const skinCol = PERSON_SKIN_TONES[Math.abs(Number(p.id ?? 0)) % PERSON_SKIN_TONES.length];

      // Dark pixel outline behind body
      ctx.fillStyle = "#120e0a";
      ctx.fillRect(px - 2.3 * scale, py - 8.2 * scale, 4.6 * scale, 8.8 * scale);

      // Legs
      ctx.fillStyle = "#362c24";
      ctx.fillRect(px - 1.5 * scale, py - 2.2 * scale, 1.2 * scale, 2.4 * scale);
      ctx.fillRect(px + 0.3 * scale, py - 2.2 * scale, 1.2 * scale, 2.4 * scale);

      // Role-colored tunic
      ctx.fillStyle = tunicCol;
      ctx.fillRect(px - 1.8 * scale, py - 5.6 * scale, 3.6 * scale, 3.6 * scale);

      // Head
      ctx.fillStyle = skinCol;
      ctx.fillRect(px - 1.4 * scale, py - 7.8 * scale, 2.8 * scale, 2.2 * scale);

      // Crisp color-coded carried resource bundle / crate pixel — or 2-wheel pixel freight cart when region has wheel/cart tech!
      const bundle = carryingBundleMeta(p.carrying);
      const hasFreightCart = Boolean(
        bundle && p.region_id != null && this.cartRegions.has(Number(p.region_id))
      );
      if (hasFreightCart) {
        // Compute trailing offset behind the citizen's screen-space travel vector
        let sdx = 1.0;
        let sdy = -0.35;
        if (interp) {
          const isoDx = (interp.dx - interp.dy) * HALF_W;
          const isoDy = (interp.dx + interp.dy) * HALF_H;
          const len = Math.hypot(isoDx, isoDy);
          if (len > 0.001) {
            sdx = isoDx / len;
            sdy = isoDy / len;
          }
        }
        const trailDist = 7.4 * scale;
        const cx = px - sdx * trailDist;
        const cy = s.y - sdy * trailDist * 0.55;
        const cartBob = moving ? Math.abs(Math.sin(t * 1.15 + (p.id ?? 0))) * 0.8 * scale : 0;
        const cpy = cy - cartBob;

        // Cart ground shadow
        ctx.fillStyle = "rgba(8, 6, 4, 0.44)";
        ctx.beginPath();
        ctx.ellipse(cx, cy + 1.2 * scale, 4.4 * scale, 1.8 * scale, 0, 0, Math.PI * 2);
        ctx.fill();

        // Timber tow shafts connecting cart to citizen
        ctx.strokeStyle = "#8a5a2e";
        ctx.lineWidth = Math.max(1.0, 1.1 * scale);
        ctx.beginPath();
        ctx.moveTo(cx, cpy - 2.2 * scale);
        ctx.lineTo(px, py - 3.2 * scale);
        ctx.stroke();

        // Wooden freight cart body with dark pixel outline
        const cw = 6.6 * scale;
        const ch = 3.2 * scale;
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(cx - cw * 0.5 - 0.7, cpy - ch - 2.0 * scale - 0.7, cw + 1.4, ch + 1.4);
        ctx.fillStyle = "#8c5b2e";
        ctx.fillRect(cx - cw * 0.5, cpy - ch - 2.0 * scale, cw, ch);
        ctx.fillStyle = "#c78e4e";
        ctx.fillRect(cx - cw * 0.5, cpy - ch - 2.0 * scale, cw, Math.max(1.0, 0.9 * scale));

        // Heaped color-coded cargo inside the freight cart
        const heapW = 4.6 * scale;
        const heapH = 2.4 * scale;
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(cx - heapW * 0.5 - 0.5, cpy - ch - 3.4 * scale - 0.5, heapW + 1.0, heapH + 1.0);
        ctx.fillStyle = bundle.fill;
        ctx.fillRect(cx - heapW * 0.5, cpy - ch - 3.4 * scale, heapW, heapH);
        ctx.fillStyle = bundle.hi;
        ctx.fillRect(cx - heapW * 0.5, cpy - ch - 3.4 * scale, heapW * 0.55, heapH * 0.45);

        // Two crisp spoked pixel wheels (left & right axle ends)
        const wheelR = Math.max(1.6, 1.7 * scale);
        const wheelY = cpy - 1.3 * scale;
        const spokeAng = moving ? t * 2.8 + (p.id ?? 0) : 0.4;
        for (const wox of [-2.2 * scale, 2.2 * scale]) {
          const wx0 = cx + wox;
          ctx.fillStyle = "#120e0a";
          ctx.beginPath();
          ctx.arc(wx0, wheelY, wheelR + 0.6, 0, Math.PI * 2);
          ctx.fill();
          ctx.strokeStyle = "#d9a256";
          ctx.lineWidth = Math.max(0.9, 0.9 * scale);
          ctx.beginPath();
          ctx.arc(wx0, wheelY, wheelR * 0.85, 0, Math.PI * 2);
          ctx.stroke();
          // Rotating wheel spoke & hub
          ctx.beginPath();
          ctx.moveTo(wx0 - Math.cos(spokeAng) * wheelR * 0.75, wheelY - Math.sin(spokeAng) * wheelR * 0.75);
          ctx.lineTo(wx0 + Math.cos(spokeAng) * wheelR * 0.75, wheelY + Math.sin(spokeAng) * wheelR * 0.75);
          ctx.stroke();
          ctx.fillStyle = "#ffe6a3";
          ctx.fillRect(wx0 - 0.5 * scale, wheelY - 0.5 * scale, 1.0 * scale, 1.0 * scale);
        }
      } else if (bundle) {
        const bw = Math.max(2.6, 2.8 * scale);
        const bh = Math.max(2.6, 2.8 * scale);
        const bx = px + 1.8 * scale;
        const by = py - 5.4 * scale;
        ctx.fillStyle = "#120e0a";
        ctx.fillRect(bx - 0.6, by - 0.6, bw + 1.2, bh + 1.2);
        ctx.fillStyle = bundle.fill;
        ctx.fillRect(bx, by, bw, bh);
        ctx.fillStyle = bundle.hi;
        ctx.fillRect(bx, by, Math.max(1.1, bw * 0.55), Math.max(1.0, bh * 0.42));
      }

      // Tier 3 crisp activity badge: show for focused/hovered citizens, workers of the focused workplace,
      // or deep street zoom (>= 2.25) so dense towns stay clean and breathable instead of overlapping boxes.
      const focusWpId = this.hoverHit?.kind === "workplace"
        ? this.hoverHit.workplace?.id
        : this.selectedWorkplaceId;
      const isFocusedWorker = focusWpId != null && p.workplace_id === focusWpId;
      const showActivityBadge = isSelected || isHovered || isFocusedWorker || (z >= 2.25 && (p.id % 3 === 0));
      if (showActivityBadge) {
        const glyph = personActivityGlyph(p);
        if (glyph) {
          const badgeX = px + 4.4 * scale;
          const badgeY = py - 9.0 * scale;
          const bSize = Math.max(11, Math.min(14, 6.8 * scale));
          ctx.fillStyle = isSelected || isFocusedWorker ? "rgba(22, 18, 10, 0.94)" : "rgba(14, 11, 8, 0.86)";
          ctx.fillRect(badgeX - bSize * 0.5, badgeY - bSize * 0.5, bSize, bSize);
          ctx.strokeStyle = isSelected || isHovered ? "#ffe078" : (isFocusedWorker ? "#52e0d2" : "rgba(224, 154, 62, 0.72)");
          ctx.lineWidth = 0.9;
          ctx.strokeRect(badgeX - bSize * 0.5, badgeY - bSize * 0.5, bSize, bSize);
          ctx.font = `${Math.round(bSize * 0.70)}px sans-serif`;
          ctx.textAlign = "center";
          ctx.textBaseline = "middle";
          ctx.fillStyle = "#fff6db";
          ctx.fillText(glyph, badgeX, badgeY + 0.5);
        }
      }

      // Floating name tag on hover or selection only (keeps dense street views crisp and readable!)
      if (isSelected || isHovered) {
        const label = p.name || `Citizen #${p.id}`;
        ctx.font = '700 9.5px "JetBrains Mono", ui-monospace, monospace';
        const tw = ctx.measureText(label).width;
        const bx = px - tw * 0.5 - 4;
        const by = py - 10.5 * scale - 14;
        ctx.fillStyle = isSelected ? "rgba(42, 30, 12, 0.94)" : "rgba(14, 12, 9, 0.86)";
        ctx.fillRect(bx, by, tw + 8, 13);
        ctx.strokeStyle = isSelected ? "#f0c451" : tunicCol;
        ctx.lineWidth = 0.9;
        ctx.strokeRect(bx, by, tw + 8, 13);
        ctx.fillStyle = "#f7ecd4";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(label, px, by + 6.5);
      }

      this._hitPeople.push({
        kind: "person",
        person: p,
        sx: px,
        sy: py - 4 * scale,
        r: Math.max(tier >= 3 ? 12 : 9, 7.5 * scale),
      });
    }
  }

  _drawSettlementBanners(ctx, now, tier) {
    const settlements = this.overview?.settlements;
    if (!Array.isArray(settlements) || !settlements.length) return;

    const pulse = 0.5 + 0.5 * Math.sin(now * 0.005);

    for (const st of settlements) {
      if (st == null || st.x == null || st.y == null) continue;
      const elev = this._sampleElevation(st.x, st.y);
      const s = this.worldToScreen(st.x, st.y, elev);
      if (s.x < -120 || s.y < -50 || s.x > this.viewW + 120 || s.y > this.viewH + 50) continue;

      const isSelected = this.selectedRegionId != null && st.region_id === this.selectedRegionId;
      const isHovered = this.hoverHit?.kind === "settlement" && this.hoverHit.settlement?.region_id === st.region_id;
      const heraldry = st.controller_actor != null
        ? getFactionHeraldry(st.controller_actor, null, st.controller_name)
        : getFactionHeraldry(null);
      const pri = heraldry.primary;

      // Subtle anchor diamond at settlement heart
      if (tier <= 2) {
        ctx.strokeStyle = isSelected ? "#ffe484" : pri;
        ctx.lineWidth = isSelected ? 2 : 1.2;
        const dr = isSelected ? 10 + pulse * 3 : 6.5;
        ctx.beginPath();
        ctx.moveTo(s.x, s.y - dr * 0.5);
        ctx.lineTo(s.x + dr, s.y);
        ctx.lineTo(s.x, s.y + dr * 0.5);
        ctx.lineTo(s.x - dr, s.y);
        ctx.closePath();
        ctx.stroke();
      }

      // Banner plate above settlement (compact/translucent in Tier 3 so streets stay clean)
      const name = String(st.name || `Region e${st.region_id}`);
      const popStr = fmtCompact(st.pop_total ?? 0);

      ctx.save();
      ctx.globalAlpha = tier === 3 && !isHovered && !isSelected ? 0.62 : 0.96;

      ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, monospace';
      const nameW = ctx.measureText(name).width;
      ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
      const popW = ctx.measureText(popStr).width;

      const padL = 10;
      const padR = 7;
      const gap = 6;
      const boxW = padL + nameW + gap + popW + padR + 6;
      const boxH = 19;
      const liftY = tier === 1 ? 18 : tier === 2 ? 26 : 36;
      const bx = Math.round(s.x - boxW * 0.5);
      const by = Math.round(s.y - liftY - boxH);

      // Anchor stem
      ctx.strokeStyle = isSelected ? "#f0c451" : pri;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(s.x, s.y - 4);
      ctx.lineTo(s.x, by + boxH);
      ctx.stroke();

      // Plate body
      ctx.fillStyle = isSelected ? "#261c0f" : isHovered ? "#1f1912" : "rgba(15, 13, 10, 0.92)";
      ctx.fillRect(bx, by, boxW, boxH);

      // Outer border
      ctx.strokeStyle = isSelected ? "#ffe078" : isHovered ? "#e09a3e" : "#4d4132";
      ctx.lineWidth = isSelected ? 1.5 : 1;
      ctx.strokeRect(bx, by, boxW, boxH);

      // Faction heraldry left bar
      ctx.fillStyle = pri;
      ctx.fillRect(bx + 1, by + 1, 4, boxH - 2);

      // Settlement name
      ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = isSelected ? "#fff5d6" : "#efe5cf";
      ctx.textAlign = "left";
      ctx.textBaseline = "middle";
      ctx.fillText(name, bx + padL, by + boxH * 0.5 + 0.5);

      // Population pill
      const pillX = bx + padL + nameW + gap;
      ctx.fillStyle = "rgba(44, 36, 24, 0.9)";
      ctx.fillRect(pillX, by + 3, popW + 6, boxH - 6);
      ctx.font = '600 9.5px "JetBrains Mono", ui-monospace, monospace';
      ctx.fillStyle = "#e8c474";
      ctx.fillText(popStr, pillX + 3, by + boxH * 0.5 + 0.5);

      ctx.restore();

      this._hitSettlements.push({
        kind: "settlement",
        settlement: st,
        bx,
        by,
        bw: boxW,
        bh: boxH,
        sx: s.x,
        sy: s.y,
      });
    }
  }

  _drawReticle(ctx, now) {
    const r = this._reticle;
    if (!r) return;
    const elapsed = now - r.startedAt;
    if (elapsed > r.durationMs) {
      this._reticle = null;
      return;
    }

    const fade = elapsed > r.durationMs - 1000 ? (r.durationMs - elapsed) / 1000 : 1;
    const pulse = 0.5 + 0.5 * Math.sin(now * 0.009);
    const s = this.worldToScreen(r.wx, r.wy, this._sampleElevation(r.wx, r.wy));

    ctx.save();
    ctx.globalAlpha = clamp(fade, 0, 1);

    // Expanding golden diamond pulse
    const d1 = 16 + pulse * 10;
    ctx.strokeStyle = "#ffe066";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(s.x, s.y - d1 * 0.5);
    ctx.lineTo(s.x + d1, s.y);
    ctx.lineTo(s.x, s.y + d1 * 0.5);
    ctx.lineTo(s.x - d1, s.y);
    ctx.closePath();
    ctx.stroke();

    // Inner crisp target crosshair
    const c = 12;
    ctx.strokeStyle = "#fff4bd";
    ctx.lineWidth = 1.4;
    ctx.beginPath();
    ctx.moveTo(s.x - c - 5, s.y); ctx.lineTo(s.x - 5, s.y);
    ctx.moveTo(s.x + 5, s.y); ctx.lineTo(s.x + c + 5, s.y);
    ctx.moveTo(s.x, s.y - c * 0.7 - 4); ctx.lineTo(s.x, s.y - 4);
    ctx.moveTo(s.x, s.y + 4); ctx.lineTo(s.x, s.y + c * 0.7 + 4);
    ctx.stroke();

    if (r.label) {
      ctx.font = '700 10.5px "JetBrains Mono", ui-monospace, monospace';
      const txt = `⌖ ${r.label}`;
      const tw = ctx.measureText(txt).width;
      const bx = s.x - tw * 0.5 - 6;
      const by = s.y + d1 * 0.5 + 8;
      ctx.fillStyle = "rgba(32, 24, 10, 0.94)";
      ctx.fillRect(bx, by, tw + 12, 18);
      ctx.strokeStyle = "#f0c451";
      ctx.lineWidth = 1.2;
      ctx.strokeRect(bx, by, tw + 12, 18);
      ctx.fillStyle = "#fff2ba";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(txt, s.x, by + 9);
    }

    ctx.restore();
  }

  // ---------------------------------------------------------------------------
  // Hit Testing & Event Handlers
  // ---------------------------------------------------------------------------
  _hitTest(mx, my) {
    // 1. Priority: Tier 2 & Tier 3 Living Citizens (always takes priority over workplaces)
    if (this.cam.zoom >= TIER2_ZOOM) {
      let best = null;
      let bestD2 = Infinity;
      for (const h of this._hitPeople) {
        const dx = mx - h.sx;
        const dy = my - h.sy;
        const d2 = dx * dx + dy * dy;
        if (d2 <= h.r * h.r && d2 < bestD2) {
          bestD2 = d2;
          best = h;
        }
      }
      if (best) return best;
    }

    // 2. Settlement banner plates (elevated above buildings)
    for (let i = this._hitSettlements.length - 1; i >= 0; i--) {
      const h = this._hitSettlements[i];
      if (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) {
        return h;
      }
    }

    // 2b. Conflict layer: Citizen Levies (badge or formation), Chokepoint Skirmishes & Supply Trains
    for (let i = this._hitLevies.length - 1; i >= 0; i--) {
      const h = this._hitLevies[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }
    for (let i = this._hitSkirmishes.length - 1; i >= 0; i--) {
      const h = this._hitSkirmishes[i];
      const dx = mx - h.sx;
      const dy = my - h.sy;
      if (dx * dx + dy * dy <= h.r * h.r) return h;
    }
    for (let i = this._hitSupplyTrains.length - 1; i >= 0; i--) {
      const h = this._hitSupplyTrains[i];
      const dx = mx - h.sx;
      const dy = my - h.sy;
      if (dx * dx + dy * dy <= h.r * h.r) return h;
    }

    // 2b-ii. v2.2 Live Commodity Trade Convoys
    for (let i = this._hitTradeConvoys.length - 1; i >= 0; i--) {
      const h = this._hitTradeConvoys[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }

    // 2b-iii. v2.4 Frontier Pioneer Convoys
    for (let i = this._hitPioneers.length - 1; i >= 0; i--) {
      const h = this._hitPioneers[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }

    // 2b-iv. v2.4 Contested Border Disputes
    for (let i = this._hitBorderDisputes.length - 1; i >= 0; i--) {
      const h = this._hitBorderDisputes[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }

    // 2c. v2.1 Exploration layer: First Contact Beacons & Active Scout Parties
    for (let i = this._hitFirstContacts.length - 1; i >= 0; i--) {
      const h = this._hitFirstContacts[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }
    for (let i = this._hitScouts.length - 1; i >= 0; i--) {
      const h = this._hitScouts[i];
      if (
        (mx >= h.bx && mx <= h.bx + h.bw && my >= h.by && my <= h.by + h.bh) ||
        (mx - h.sx) * (mx - h.sx) + (my - h.sy) * (my - h.sy) <= h.r * h.r
      ) {
        return h;
      }
    }

    // 3. Clickable Workplaces (Tier 2 & Tier 3)
    if (this.cam.zoom >= TIER2_ZOOM && this._hitWorkplaces.length) {
      let bestWp = null;
      let bestWpD2 = Infinity;
      for (const h of this._hitWorkplaces) {
        const dx = mx - h.sx;
        const dy = my - h.sy;
        const d2 = dx * dx + dy * dy;
        if (d2 <= h.r * h.r && d2 < bestWpD2) {
          bestWpD2 = d2;
          bestWp = h;
        }
      }
      if (bestWp) return bestWp;
    }

    // 4. Settlement ground center anchor
    for (let i = this._hitSettlements.length - 1; i >= 0; i--) {
      const h = this._hitSettlements[i];
      const dx = mx - h.sx;
      const dy = my - h.sy;
      if (dx * dx + dy * dy <= 144) return h;
    }

    // 5. Mineral seams
    for (const h of this._hitSeams) {
      const dx = mx - h.sx;
      const dy = my - h.sy;
      if (dx * dx + dy * dy <= h.r * h.r) return h;
    }

    // 6. Livestock herds
    for (const h of this._hitHerds) {
      const dx = mx - h.sx;
      const dy = my - h.sy;
      if (dx * dx + dy * dy <= h.r * h.r) return h;
    }

    return null;
  }

  _emitCameraChange(immediate = false) {
    this.onCameraChange({
      tier: this.getTier(),
      zoom: this.cam.zoom,
      overlay: this.overlay,
      bordersOverlay: this.bordersOverlay,
      riverOverlay: this.riverOverlay,
      hoverX: this.hoverWorld.valid ? this.hoverWorld.x : Math.round(clamp(this.isoToWorld(this.cam.camX, this.cam.camY).x, 0, WORLD_W - 1)),
      hoverY: this.hoverWorld.valid ? this.hoverWorld.y : Math.round(clamp(this.isoToWorld(this.cam.camX, this.cam.camY).y, 0, WORLD_H - 1)),
      immediate,
    });
  }

  _bindEvents() {
    const c = this.canvas;
    if (!c) return;

    this._onWheel = (ev) => {
      ev.preventDefault();
      const rect = c.getBoundingClientRect();
      const mx = ev.clientX - rect.left;
      const my = ev.clientY - rect.top;
      const delta = clamp(ev.deltaY, -180, 180);
      const factor = Math.exp(-delta * 0.0022);
      this.zoomBy(factor, mx, my);
    };

    this._onMouseDown = (ev) => {
      if (ev.button !== 0) return;
      this._dragging = true;
      this._dragStartX = ev.clientX;
      this._dragStartY = ev.clientY;
      this._dragLastX = ev.clientX;
      this._dragLastY = ev.clientY;
      this._dragDist = 0;
      c.classList.add("grabbing");
    };

    this._onMouseMove = (ev) => {
      const rect = c.getBoundingClientRect();
      const mx = ev.clientX - rect.left;
      const my = ev.clientY - rect.top;

      if (this._dragging) {
        const dx = ev.clientX - this._dragLastX;
        const dy = ev.clientY - this._dragLastY;
        this._dragLastX = ev.clientX;
        this._dragLastY = ev.clientY;
        this._dragDist += Math.hypot(dx, dy);

        this.cam.targetCamX = clamp(this.cam.targetCamX - dx / this.cam.zoom, -3400, 3400);
        this.cam.targetCamY = clamp(this.cam.targetCamY - dy / this.cam.zoom, -340, 3480);
        this.cam.camX = this.cam.targetCamX;
        this.cam.camY = this.cam.targetCamY;

        if (this.cam.zoom >= TIER2_ZOOM - 0.04) {
          this._scheduleChunkFetch(95, false);
        }
        return;
      }

      const w = this.screenToWorld(mx, my);
      const wx = Math.floor(w.x);
      const wy = Math.floor(w.y);
      const valid = wx >= 0 && wy >= 0 && wx < WORLD_W && wy < WORLD_H;
      this.hoverWorld = { x: clamp(wx, 0, WORLD_W - 1), y: clamp(wy, 0, WORLD_H - 1), valid };

      const hit = this._hitTest(mx, my);
      this.hoverHit = hit;
      c.style.cursor = hit ? "pointer" : "grab";

      const tile = valid ? this._inspectTileAt(wx, wy) : null;
      this.onHover({
        hit,
        tile,
        x: this.hoverWorld.x,
        y: this.hoverWorld.y,
        valid,
        clientX: ev.clientX,
        clientY: ev.clientY,
      });
    };

    this._onMouseUp = (ev) => {
      if (!this._dragging) return;
      this._dragging = false;
      c.classList.remove("grabbing");

      if (this._dragDist < 5) {
        const rect = c.getBoundingClientRect();
        const mx = ev.clientX - rect.left;
        const my = ev.clientY - rect.top;
        this._handleClick(mx, my);
      } else if (this.cam.zoom >= TIER2_ZOOM - 0.04) {
        this._scheduleChunkFetch(40, false);
      }
    };

    this._onMouseLeave = () => {
      this._dragging = false;
      c.classList.remove("grabbing");
      this.hoverHit = null;
      this.hoverWorld.valid = false;
      this.onHover({ hit: null, tile: null, valid: false });
    };

    this._onDblClick = (ev) => {
      const rect = c.getBoundingClientRect();
      const mx = ev.clientX - rect.left;
      const my = ev.clientY - rect.top;
      const w = this.screenToWorld(mx, my);
      if (w.x >= 0 && w.y >= 0 && w.x < WORLD_W && w.y < WORLD_H) {
        const nextZ = this.cam.zoom < 0.65 ? 0.95 : this.cam.zoom < 1.5 ? 1.85 : 2.5;
        this.flyTo(w.x, w.y, nextZ, "");
      }
    };

    // Touch pan & 2-finger pinch zoom
    this._onTouchStart = (ev) => {
      ev.preventDefault();
      for (const t of ev.changedTouches) {
        this._activeTouches.set(t.identifier, { x: t.clientX, y: t.clientY });
      }
      if (this._activeTouches.size === 1) {
        const t = ev.touches[0];
        this._dragStartX = t.clientX;
        this._dragStartY = t.clientY;
        this._dragLastX = t.clientX;
        this._dragLastY = t.clientY;
        this._dragDist = 0;
      } else if (this._activeTouches.size >= 2) {
        const pts = [...this._activeTouches.values()];
        this._pinchLastDist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        this._pinchLastCenter = { x: (pts[0].x + pts[1].x) * 0.5, y: (pts[0].y + pts[1].y) * 0.5 };
      }
    };

    this._onTouchMove = (ev) => {
      ev.preventDefault();
      for (const t of ev.changedTouches) {
        this._activeTouches.set(t.identifier, { x: t.clientX, y: t.clientY });
      }
      if (this._activeTouches.size === 1) {
        const t = ev.touches[0];
        const dx = t.clientX - this._dragLastX;
        const dy = t.clientY - this._dragLastY;
        this._dragLastX = t.clientX;
        this._dragLastY = t.clientY;
        this._dragDist += Math.hypot(dx, dy);
        this.cam.targetCamX = clamp(this.cam.targetCamX - dx / this.cam.zoom, -3400, 3400);
        this.cam.targetCamY = clamp(this.cam.targetCamY - dy / this.cam.zoom, -340, 3480);
        this.cam.camX = this.cam.targetCamX;
        this.cam.camY = this.cam.targetCamY;
      } else if (this._activeTouches.size >= 2) {
        const pts = [...this._activeTouches.values()];
        const dist = Math.hypot(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
        const center = { x: (pts[0].x + pts[1].x) * 0.5, y: (pts[0].y + pts[1].y) * 0.5 };
        if (this._pinchLastDist > 8) {
          const rect = c.getBoundingClientRect();
          const factor = clamp(dist / this._pinchLastDist, 0.7, 1.4);
          this.zoomBy(factor, center.x - rect.left, center.y - rect.top);
        }
        if (this._pinchLastCenter) {
          const dx = center.x - this._pinchLastCenter.x;
          const dy = center.y - this._pinchLastCenter.y;
          this.cam.targetCamX = clamp(this.cam.targetCamX - dx / this.cam.zoom, -3400, 3400);
          this.cam.targetCamY = clamp(this.cam.targetCamY - dy / this.cam.zoom, -340, 3480);
        }
        this._pinchLastDist = dist;
        this._pinchLastCenter = center;
      }
    };

    this._onTouchEnd = (ev) => {
      for (const t of ev.changedTouches) {
        this._activeTouches.delete(t.identifier);
      }
      if (this._activeTouches.size === 0 && this._dragDist < 8 && ev.changedTouches.length === 1) {
        const t = ev.changedTouches[0];
        const rect = c.getBoundingClientRect();
        this._handleClick(t.clientX - rect.left, t.clientY - rect.top);
      }
      if (this._activeTouches.size < 2) {
        this._pinchLastDist = 0;
        this._pinchLastCenter = null;
      }
      if (this.cam.zoom >= TIER2_ZOOM - 0.04) {
        this._scheduleChunkFetch(50, false);
      }
    };

    c.addEventListener("wheel", this._onWheel, { passive: false });
    c.addEventListener("mousedown", this._onMouseDown);
    window.addEventListener("mousemove", this._onMouseMove);
    window.addEventListener("mouseup", this._onMouseUp);
    c.addEventListener("mouseleave", this._onMouseLeave);
    c.addEventListener("dblclick", this._onDblClick);
    c.addEventListener("touchstart", this._onTouchStart, { passive: false });
    c.addEventListener("touchmove", this._onTouchMove, { passive: false });
    c.addEventListener("touchend", this._onTouchEnd);
    c.addEventListener("touchcancel", this._onTouchEnd);
  }

  _unbindEvents() {
    const c = this.canvas;
    if (!c) return;
    c.removeEventListener("wheel", this._onWheel);
    c.removeEventListener("mousedown", this._onMouseDown);
    window.removeEventListener("mousemove", this._onMouseMove);
    window.removeEventListener("mouseup", this._onMouseUp);
    c.removeEventListener("mouseleave", this._onMouseLeave);
    c.removeEventListener("dblclick", this._onDblClick);
    c.removeEventListener("touchstart", this._onTouchStart);
    c.removeEventListener("touchmove", this._onTouchMove);
    c.removeEventListener("touchend", this._onTouchEnd);
    c.removeEventListener("touchcancel", this._onTouchEnd);
  }

  _handleClick(mx, my) {
    const hit = this._hitTest(mx, my);
    if (!hit) {
      this.selectedFeature = null;
      this.onSelectFeature(null);
      return;
    }

    if (hit.kind === "person" && hit.person) {
      this.selectedPersonId = hit.person.id;
      this.selectedWorkplaceId = null;
      this.selectedFeature = null;
      this.onSelectFeature(null);
      this.onSelectCitizen(hit.person.region_id, hit.person.id, hit.person);
      return;
    }

    if (hit.kind === "workplace" && hit.workplace) {
      this.selectedWorkplaceId = hit.workplace.id;
      this.selectedPersonId = null;
      this.selectedFeature = null;
      this.onSelectFeature(null);
      this.onSelectWorkplace(hit.workplace);
      return;
    }

    if (hit.kind === "settlement" && hit.settlement) {
      this.selectedRegionId = hit.settlement.region_id;
      this.selectedWorkplaceId = null;
      this.selectedFeature = null;
      this.onSelectFeature(null);
      this.onSelectRegion(hit.settlement.region_id, hit.settlement);
      return;
    }

    if (hit.kind === "seam" && hit.seam) {
      const sm = hit.seam;
      const ownerName = this._resolveSeamOwnerName(sm);
      const rawRich = sm.richness_total ?? sm.richness;
      const richness = rawRich != null && Number.isFinite(Number(rawRich))
        ? Math.max(0, Math.round(Number(rawRich)))
        : 0;
      const deepProspects = Math.max(0, Math.round(Number(sm.deep_prospects ?? 0) || 0));
      const subParts = [
        sm.kind_name || hit.meta.name,
        ownerName ? `Claimed by ${ownerName}` : "Unclaimed wilderness",
      ];
      if (richness <= 0) subParts.push("DEPLETED");
      if (deepProspects > 0) subParts.push(`Depth +${deepProspects}`);
      this.selectedFeature = {
        kind: "seam",
        id: sm.id ?? null,
        title: sm.name || hit.meta.name,
        subtitle: subParts.join(" · "),
        color: sm.claimed_by_actor != null ? this.getActorColor(sm.claimed_by_actor) : hit.meta.color,
        x: sm.x,
        y: sm.y,
        tiles: sm.tiles,
        richness: sm.richness_total,
        nearestRegion: sm.nearest_region,
        nearestRegionName: sm.nearest_region_name,
        claimedByActor: sm.claimed_by_actor ?? null,
        claimedByName: ownerName,
        claimedRegion: sm.claimed_region ?? null,
        deepProspects,
        depleted: richness <= 0,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "herd" && hit.herd) {
      this.selectedFeature = {
        kind: "herd",
        title: hit.herd.species_name || hit.speciesKey,
        subtitle: hit.herd.domesticated_by != null ? "Domesticated Livestock" : "Wild Basin Herd",
        color: hit.speciesKey === "oxen" ? "#c98b48" : hit.speciesKey === "goats" ? "#f2ebd8" : "#6be8e0",
        x: hit.herd.x,
        y: hit.herd.y,
        count: hit.herd.count,
        domesticatedBy: hit.herd.domesticated_by,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "levy" && hit.levy) {
      const lv = hit.levy;
      this.selectedFeature = {
        kind: "levy",
        levy: lv,
        title: lv.name || `Levy #${lv.id}`,
        color: lv.actor_id != null ? this.getActorColor(lv.actor_id) : "#e2584f",
        x: lv.x,
        y: lv.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "supply_train" && hit.train) {
      const tr = hit.train;
      this.selectedFeature = {
        kind: "supply_train",
        train: tr,
        title: `Supply Convoy #${tr.id ?? ""}`.trim(),
        color: tr.intercepted ? "#ff4d45" : tr.actor_id != null ? this.getActorColor(tr.actor_id) : "#e0a848",
        x: tr.x,
        y: tr.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "skirmish" && hit.skirmish) {
      const sk = hit.skirmish;
      this.selectedFeature = {
        kind: "skirmish",
        skirmish: sk,
        title: sk.terrain_note || `Skirmish T${sk.tick ?? "?"}`,
        color: "#ff5a4c",
        x: sk.x,
        y: sk.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "scout" && hit.scout) {
      const sc = hit.scout;
      this.selectedFeature = {
        kind: "scout",
        scout: sc,
        title: `Scout Party #${sc.id ?? ""}`.trim(),
        color: sc.actor_id != null ? this.getActorColor(sc.actor_id) : "#f0c451",
        x: sc.x,
        y: sc.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "first_contact" && hit.contact) {
      const fc = hit.contact;
      this.selectedFeature = {
        kind: "first_contact",
        contact: fc,
        title: `First Contact · T${fc.tick ?? "?"}`,
        color: "#f0c451",
        x: fc.x,
        y: fc.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "trade_convoy" && hit.convoy) {
      const cv = hit.convoy;
      const isBullion = Boolean(cv.is_bullion_settlement);
      this.selectedFeature = {
        kind: "trade_convoy",
        convoy: cv,
        isBullion,
        title: isBullion
          ? `👑 BULLION · ${cv.commodity_label || cv.commodity || "Settlement"} #${cv.id ?? ""}`.trim()
          : `${cv.commodity_label || cv.commodity || "Cargo"} Convoy #${cv.id ?? ""}`.trim(),
        subtitle: isBullion ? "Interstate Bullion Settlement Convoy" : undefined,
        color: cv.intercepted ? "#ff4d45" : isBullion ? "#f5d05a" : hit.color || "#52c48c",
        x: cv.x,
        y: cv.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "border_dispute" && hit.dispute) {
      const bd = hit.dispute;
      const nameA = this._resolveActorDisplayName(bd.actor_a, bd.actor_a_name);
      const nameB = this._resolveActorDisplayName(bd.actor_b, bd.actor_b_name);
      const overlap = Math.max(0, Math.round(Number(bd.overlap_tiles ?? 0)));
      this.selectedFeature = {
        kind: "border_dispute",
        dispute: bd,
        title: `⚔ Border Dispute: ${nameA} vs ${nameB}`,
        subtitle: `${overlap} overlap tiles${bd.tension_bonus ? ` · Tension +${bd.tension_bonus}` : ""}`,
        color: "#ff4b5c",
        x: bd.x,
        y: bd.y,
      };
      this.onSelectFeature(this.selectedFeature);
      return;
    }

    if (hit.kind === "pioneer_convoy" && hit.pioneer) {
      const pc = hit.pioneer;
      const actorName = this._resolveActorDisplayName(pc.actor_id, pc.actor_name);
      this.selectedFeature = {
        kind: "pioneer_convoy",
        pioneer: pc,
        title: `${hit.kindTag || "CITY"} Pioneer · ${pc.target_name || "Frontier"}`,
        subtitle: `${actorName} · ${pc.settlers ?? 0} settlers → (${Math.round(pc.target_x ?? pc.x)}, ${Math.round(pc.target_y ?? pc.y)})`,
        color: hit.color || "#e09a3e",
        x: pc.x,
        y: pc.y,
      };
      this.onSelectFeature(this.selectedFeature);
    }
  }
}
