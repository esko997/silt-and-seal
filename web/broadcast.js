// Silt & Seal — Path B: HD-2D Three.js 3D Tilt-Shift Twitch Broadcast View
// Adaptive AI Camera Director + Procedural Pixel Diorama + DMCA-Safe Web Audio

import * as THREE from "./vendor/three.module.min.js";
import { getFactionHeraldry, registerWorldActors } from "./iso/heraldry.js";
import { getPortraitDataUrl } from "./iso/portraits.js";
import { BroadcastAudio } from "./broadcast_audio.js";
import { LivingWorldLayer } from "./broadcast_life.js";

// ---------------------------------------------------------------------------
// URL Params & Query Flags (?obs=1, ?audio=1, ?twitch=1, ?token=...)
// ---------------------------------------------------------------------------
const URL_PARAMS = new URLSearchParams(window.location.search);
const OBS_MODE = URL_PARAMS.get("obs") === "1" || URL_PARAMS.get("obs") === "true";
const AUTO_AUDIO = URL_PARAMS.get("audio") === "1" || URL_PARAMS.get("audio") === "true";
const AUTO_TWITCH_POLL = URL_PARAMS.get("twitch") === "1" || URL_PARAMS.get("poll") === "1";
const AUTO_MINDS = URL_PARAMS.get("minds") === "1" || URL_PARAMS.get("minds") === "true";
const URL_LENS_RAW = (URL_PARAMS.get("lens") || "").trim();
const URL_TOKEN = URL_PARAMS.get("token") || "";

if (OBS_MODE) {
  document.body.classList.add("obs-mode");
}

// ---------------------------------------------------------------------------
// Constants & Biome / Season Palettes
// ---------------------------------------------------------------------------
const WORLD_SIZE = 128; // 3D world width/depth (centered at 0,0)
const TERRAIN_SEG = 128;
const ELEV_SCALE = 10.2;
const WATER_LEVEL = 1.48;
const SKIRT_BOTTOM = -6.2;

const BIOME_COLORS = {
  0: [0x26 / 255, 0x4c / 255, 0x5c / 255], // river_water riverbed
  1: [0x4c / 255, 0x8b / 255, 0x52 / 255], // alluvial_plain (emerald valley)
  2: [0x29 / 255, 0x59 / 255, 0x39 / 255], // hardwood_forest (deep pine)
  3: [0x7e / 255, 0xa3 / 255, 0x54 / 255], // grassland_pasture (warm meadow)
  4: [0x6e / 255, 0x76 / 255, 0x82 / 255], // highland_stone (Ironspine granite)
  5: [0xc4 / 255, 0x94 / 255, 0x56 / 255], // arid_oil_basin (ochre/salt basin)
  6: [0x3d / 255, 0x71 / 255, 0x67 / 255], // coastal_marsh
  7: [0x7e / 255, 0x6b / 255, 0x58 / 255], // ancient_ruin_field
};

const BIOME_PIP_HEX = {
  0: "#1f6f85",
  1: "#4d8a52",
  2: "#2a5a3a",
  3: "#7c9e54",
  4: "#7c8490",
  5: "#c19254",
  6: "#3f746a",
  7: "#7a6856",
};

const SEASON_PRESETS = {
  dry: {
    label: "DRY",
    sky: new THREE.Color("#131820"),
    fog: new THREE.Color("#1f1b17"),
    fogDensity: 0.0038,
    sunColor: new THREE.Color("#ffdfab"),
    sunIntensity: 2.05,
    sunPos: new THREE.Vector3(58, 72, 46),
    hemiSky: new THREE.Color("#ffe5be"),
    hemiGround: new THREE.Color("#3a2b1d"),
    hemiIntensity: 0.72,
    rimColor: new THREE.Color("#f0a14a"),
    rimIntensity: 0.55,
    waterColor: new THREE.Color("#218096"),
    particleColor: new THREE.Color("#f6cf8a"),
    particleOpacity: 0.28,
    particleDrift: [0.55, 0.06, 0.2],
  },
  spore_rains: {
    label: "SPORE RAINS",
    sky: new THREE.Color("#0e1919"),
    fog: new THREE.Color("#152a27"),
    fogDensity: 0.0056,
    sunColor: new THREE.Color("#9ce5cc"),
    sunIntensity: 1.48,
    sunPos: new THREE.Vector3(44, 68, 52),
    hemiSky: new THREE.Color("#7acbb5"),
    hemiGround: new THREE.Color("#1c2e28"),
    hemiIntensity: 0.85,
    rimColor: new THREE.Color("#f5b84b"),
    rimIntensity: 0.52,
    waterColor: new THREE.Color("#1e767b"),
    particleColor: new THREE.Color("#f7c954"), // glowing amber spore motes
    particleOpacity: 0.72,
    particleDrift: [0.35, -0.55, 0.45],
  },
  alkali_wind: {
    label: "ALKALI WIND",
    sky: new THREE.Color("#1c1712"),
    fog: new THREE.Color("#332719"),
    fogDensity: 0.0058,
    sunColor: new THREE.Color("#f7bc6c"),
    sunIntensity: 2.25,
    sunPos: new THREE.Vector3(68, 56, 38),
    hemiSky: new THREE.Color("#f0c688"),
    hemiGround: new THREE.Color("#4a331d"),
    hemiIntensity: 0.68,
    rimColor: new THREE.Color("#ff9944"),
    rimIntensity: 0.68,
    waterColor: new THREE.Color("#297a82"),
    particleColor: new THREE.Color("#e8b674"), // dusty ochre wind motes
    particleOpacity: 0.64,
    particleDrift: [3.2, -0.14, 1.3],
  },
  static_cold: {
    label: "STATIC COLD",
    sky: new THREE.Color("#0d1320"),
    fog: new THREE.Color("#142033"),
    fogDensity: 0.0046,
    sunColor: new THREE.Color("#cde8ff"),
    sunIntensity: 1.78,
    sunPos: new THREE.Vector3(50, 62, 58),
    hemiSky: new THREE.Color("#b8d9ff"),
    hemiGround: new THREE.Color("#202a42"),
    hemiIntensity: 0.78,
    rimColor: new THREE.Color("#78c5ff"),
    rimIntensity: 0.64,
    waterColor: new THREE.Color("#1c638c"),
    particleColor: new THREE.Color("#d8f1ff"), // snow / static motes
    particleOpacity: 0.75,
    particleDrift: [0.45, -1.25, 0.3],
  },
};

const COMMODITY_COLORS = {
  grain: "#e5c158",
  bread: "#f2c672",
  timber: "#8c6239",
  stone: "#9ca3af",
  iron_ore: "#94a3b8",
  iron: "#cbd5e1",
  steel: "#e2e8f0",
  copper_ore: "#52b2a5",
  copper: "#e08b56",
  coal: "#475569",
  crude_oil: "#334155",
  fuel: "#f59e0b",
  salt: "#f1f5f9",
  tools: "#6cfaff",
  cloth: "#d97892",
  pottery: "#c97b53",
  medicine: "#4dd49b",
  glass: "#a5f3fc",
  bullion: "#ffd84d",
};

const DIRECTOR_MODES = ["AUTO", "CRUISE", "SPLIT", "POV", "CITIZEN"];

// ---------------------------------------------------------------------------
// Utility Helpers
// ---------------------------------------------------------------------------
const $ = (id) => document.getElementById(id);

function esc(str) {
  return String(str ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function normId(val) {
  if (val == null) return null;
  return String(val).replace(/^e/i, "");
}

function normalizeSeason(raw) {
  const s = String(raw || "dry").toLowerCase().replace(/[\s_-]+/g, "");
  if (s.includes("spore") || s.includes("rain")) return "spore_rains";
  if (s.includes("alkali") || s.includes("wind")) return "alkali_wind";
  if (s.includes("static") || s.includes("cold")) return "static_cold";
  return "dry";
}

function clamp(v, lo, hi) {
  return Math.max(lo, Math.min(hi, v));
}

function lerp(a, b, t) {
  return a + (b - a) * t;
}

function hexToRgbArr(hex) {
  const clean = String(hex || "#e09a3e").replace("#", "").trim();
  if (clean.length !== 6) return [224, 154, 62];
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

function fmtCompact(n) {
  const num = Number(n);
  if (!Number.isFinite(num)) return "0";
  if (Math.abs(num) >= 10000) return `${(num / 1000).toFixed(1)}k`;
  if (Math.abs(num) >= 1000) return `${(num / 1000).toFixed(2)}k`;
  return Math.round(num).toString();
}

function shortText(s, max = 140) {
  const t = String(s || "").replace(/\s+/g, " ").trim();
  if (t.length <= max) return t;
  return t.slice(0, max - 1) + "…";
}

// ---------------------------------------------------------------------------
// Application State
// ---------------------------------------------------------------------------
const state = {
  token: URL_TOKEN || localStorage.getItem("silt_gm_token") || "",
  world: null,
  overview: null,
  economy: null,
  tech: null,
  conflict: null,
  thoughts: [],
  dispatches: [],
  townCache: new Map(), // regionIdStr -> { fetchedAtMs, data }

  actorMap: new Map(),      // idStr -> actor
  settlementMap: new Map(), // regionIdStr -> settlement
  regionMap: new Map(),     // regionIdStr -> region
  capitalByActor: new Map(),// actorIdStr -> settlement

  // Change detection for P0 breaking events & order arcs
  initializedEvents: false,
  prevControllers: new Map(),   // regionIdStr -> actorIdStr
  prevAbandoned: new Set(),     // regionIdStr
  seenBlueprintIds: new Set(),
  seenSkirmishIds: new Set(),
  seenFirstContactKeys: new Set(),
  seenEventSeqs: new Set(),
  seenCourierIds: new Set(),
  seenConvoyIds: new Set(),
  seenLevyIds: new Set(),
  seenPioneerIds: new Set(),
  seenOrderOutcomeKeys: new Set(),
  lastThoughtKey: "",
  lastMarketTapeSig: "",
  lastNewsTapeSig: "",

  // WebSocket & polling
  ws: null,
  wsConnected: false,
  refreshInFlight: false,
  lastFullFetchMs: 0,
  lastTickFetched: -1,

  // Active speech bubbles (max 4 visible)
  bubbles: [], // { id, wx, wy, wz, speaker, text, kind, expiresAt }

  // Event pings on PiP minimap
  pings: [], // { tx, ty, color, startedAt, duration }

  // Twitch / Viewer Poll state
  pollOpen: AUTO_TWITCH_POLL,
  pollVotes: [1, 1, 1, 1], // 0: Siege/War, 1: Trade/Tech, 2: Citizen, 3: Sovereign Minds
  pollTotalRealVotes: 0,

  // Glass-Box Live Mind Stream drawer state
  mindsOpen: AUTO_MINDS,
  mindsCompare: false,
  mindStreams: new Map(), // actorIdStr -> { state, model, step, maxSteps, tps, summary, reasoning, command, result, updatedMs }
  inspectedEntity: null,

  // Phase 2 (v2.9): 3D Epistemic Fog Lens & Causal Provenance DAG Modal
  epistemicLensActorId: URL_LENS_RAW ? normId(URL_LENS_RAW) : null,
  epistemicLensCache: new Map(), // actorIdStr -> { fetchedAtMs, data, fallback }
  epistemicLensData: null,
  causalModalOpen: false,
  causalChainData: null,

  // Phase 4 (v4.0): Broadcast Director 2.0 (Instant Replay, Adopted Citizen, Voice)
  replayActive: false,
  replayLoading: false,
  replayBuffer: [], // rolling last 20 live { tick, world, overview } frames
  replayFrames: [],
  replayIndex: 0,
  replayTimer: null,
  replayLiveBackup: null,

  adoptedCitizen: null, // persisted { id, name, region_id, role, region_name }
  adoptedLastPerson: null,
  adoptedDiary: [],     // recent tracked life events
  activeSpotlightCitizen: null, // { person, regionId, regionName }

  voiceEnabled: false,
  voiceQueueCount: 0,
  seenDispatchKeys: new Set(),
};

function parseActivityMind(act) {
  if (!act || typeof act !== "object") {
    return { summary: "", reasoning: "", command: "", result: "", tps: null };
  }
  const rawDetail = String(act.detail || "");
  let summary = rawDetail;
  let meta = null;
  const markerIdx = rawDetail.indexOf("\n<<MIND>>");
  if (markerIdx !== -1) {
    summary = rawDetail.slice(0, markerIdx).trim();
    try {
      meta = JSON.parse(rawDetail.slice(markerIdx + 9));
    } catch {
      meta = null;
    }
  }
  return {
    summary,
    reasoning: String(act.reasoning || (meta && meta.r) || "").trim(),
    command: String(act.command || (meta && meta.c) || "").trim(),
    result: String(act.result_preview || (meta && meta.o) || "").trim(),
    tps: act.tokens_per_sec != null ? Number(act.tokens_per_sec) : (meta && meta.tps != null ? Number(meta.tps) : null),
  };
}

function recordActorMindStream(actorIdStr, act) {
  if (!actorIdStr || !act) return;
  const parsed = parseActivityMind(act);
  const prev = state.mindStreams.get(actorIdStr) || {
    state: "sleeping",
    model: "",
    step: null,
    maxSteps: null,
    tps: null,
    summary: "",
    reasoning: "",
    command: "",
    result: "",
    updatedMs: 0,
  };
  const nextState = String(act.state || prev.state || "sleeping").toLowerCase();
  state.mindStreams.set(actorIdStr, {
    state: nextState,
    model: act.model || prev.model || "",
    step: act.step ?? prev.step,
    maxSteps: act.max_steps ?? prev.maxSteps,
    tps: parsed.tps != null ? parsed.tps : (nextState === "thinking" ? prev.tps : null),
    summary: parsed.summary || prev.summary,
    // Keep the most recent reasoning & command visible even after the turn finishes sleeping
    reasoning: parsed.reasoning || prev.reasoning,
    command: parsed.command || prev.command,
    result: parsed.result || (parsed.command && parsed.command !== prev.command ? "" : prev.result),
    updatedMs: performance.now(),
  });
}

function computeDaylightPhase(tick) {
  const phase = ((Number(tick) || 0) % 24) / 24;
  if (phase < 0.20) {
    return { key: "dawn", icon: "🌅", label: "DAWN", sunMult: 0.90, ambMult: 0.92, tint: new THREE.Color(0xffc99e), glow: 0.48, sunAzShift: -0.45 };
  }
  if (phase < 0.62) {
    return { key: "day", icon: "☀", label: "DAY", sunMult: 1.06, ambMult: 1.04, tint: new THREE.Color(0xffffff), glow: 0.16, sunAzShift: 0.0 };
  }
  if (phase < 0.79) {
    return { key: "dusk", icon: "🌇", label: "DUSK", sunMult: 0.86, ambMult: 0.88, tint: new THREE.Color(0xffad6e), glow: 0.68, sunAzShift: 0.55 };
  }
  return { key: "twilight", icon: "🌙", label: "TWILIGHT", sunMult: 0.62, ambMult: 0.76, tint: new THREE.Color(0x88a8e6), glow: 0.92, sunAzShift: 0.95 };
}

const audio = new BroadcastAudio();

// ---------------------------------------------------------------------------
// 1. Procedural Crisp Pixel-Art Sprite Generator (THREE.CanvasTexture)
// ---------------------------------------------------------------------------
const spriteTexCache = new Map();

function makePixelTexture(size, drawFn) {
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  drawFn(ctx, size);

  const tex = new THREE.CanvasTexture(c);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.generateMipmaps = false;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

function getCachedSpriteTex(key, size, drawFn) {
  let tex = spriteTexCache.get(key);
  if (!tex) {
    tex = makePixelTexture(size, drawFn);
    spriteTexCache.set(key, tex);
  }
  return tex;
}

function drawOutline(ctx, size, ink = "rgba(22, 18, 15, 0.72)") {
  const img = ctx.getImageData(0, 0, size, size);
  const d = img.data;
  const pts = [];
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (d[(y * size + x) * 4 + 3] > 20) continue;
      const n =
        (y > 0 && d[((y - 1) * size + x) * 4 + 3] > 180) ||
        (y + 1 < size && d[((y + 1) * size + x) * 4 + 3] > 180) ||
        (x > 0 && d[(y * size + (x - 1)) * 4 + 3] > 180) ||
        (x + 1 < size && d[(y * size + (x + 1)) * 4 + 3] > 180);
      if (n) pts.push([x, y]);
    }
  }
  ctx.fillStyle = ink;
  for (const [x, y] of pts) ctx.fillRect(x, y, 1, 1);
}

function getSettlementTexture(kind, primary, secondary, dark) {
  const key = `set:${kind}:${primary}:${secondary}`;
  return getCachedSpriteTex(key, 32, (ctx) => {
    const r = (x, y, w, h, c) => { ctx.fillStyle = c; ctx.fillRect(x, y, w, h); };

    if (kind === "ruin") {
      // Crumbling dimmed [RUIN] stones
      r(6, 20, 20, 9, "#4b525c");
      r(8, 15, 5, 14, "#626a75");
      r(9, 13, 3, 2, "#78818e");
      r(19, 17, 6, 12, "#58606b");
      r(13, 22, 6, 7, "#282c32"); // broken archway
      r(14, 21, 4, 2, "#353a42");
      r(11, 26, 2, 2, "#6c737d");
      r(22, 25, 2, 3, "#3b414a");
      drawOutline(ctx, 32, "#121417");
      return;
    }

    if (kind === "capital") {
      // Ground shadow base
      r(4, 27, 24, 3, "rgba(0,0,0,0.4)");
      // Outer citadel curtain walls
      r(5, 18, 22, 10, "#948877");
      r(5, 18, 22, 2, "#cfc2ad");
      r(5, 22, 22, 6, "#756a5b");
      // Battlements
      for (let x = 5; x <= 25; x += 3) r(x, 16, 2, 2, "#cfc2ad");
      // Flanking bastion towers
      r(4, 12, 5, 16, "#857a6b");
      r(4, 12, 2, 16, "#b5a894");
      r(4, 10, 5, 2, primary);
      r(23, 12, 5, 16, "#706557");
      r(23, 10, 5, 2, primary);
      // Central Citadel Spire
      r(11, 8, 10, 20, "#a69985");
      r(11, 8, 4, 20, "#cabda8");
      r(12, 5, 8, 3, primary);
      r(13, 3, 6, 2, secondary);
      r(15, 1, 2, 2, "#ffffff");
      // Faction Banner Flag fluttering from spire
      r(17, 2, 6, 3, primary);
      r(18, 3, 4, 1, secondary);
      // Grand arched gate
      r(14, 22, 4, 6, "#211a14");
      r(15, 21, 2, 1, "#33281e");
      // Warm glowing amber citadel windows!
      r(13, 11, 2, 2, "#ffd966");
      r(17, 11, 2, 2, "#ffbe3b");
      r(15, 15, 2, 3, "#ffe894");
      r(6, 15, 1, 2, "#ffd966");
      r(25, 15, 1, 2, "#ffbe3b");
      r(9, 21, 1, 2, "#ffd966");
      r(22, 21, 1, 2, "#ffd966");
      drawOutline(ctx, 32, "rgba(22, 18, 15, 0.72)");
      return;
    }

    if (kind === "fob") {
      // Fortified Timber & Iron FOB Watchtower
      r(7, 26, 18, 3, "rgba(0,0,0,0.38)");
      // Palisade wall
      r(7, 19, 18, 8, "#7d5c3e");
      for (let x = 7; x <= 23; x += 2) r(x, 18, 1, 9, "#9c7550");
      // Watchtower
      r(12, 10, 8, 17, "#6c645c");
      r(12, 10, 3, 17, "#8f857b");
      r(11, 8, 10, 2, primary);
      r(15, 3, 1, 6, "#cbd5e1");
      r(16, 3, 5, 3, primary);
      r(17, 4, 3, 1, secondary);
      // Torch/lantern window
      r(15, 12, 2, 2, "#ffd452");
      r(14, 22, 4, 5, "#231a12");
      drawOutline(ctx, 32, "#120e0b");
      return;
    }

    // Default: Frontier Town (clustered roofs + belltower + hearth glow)
    r(5, 26, 22, 3, "rgba(0,0,0,0.36)");
    // Left cottage
    r(6, 19, 7, 8, "#a6957e");
    r(5, 17, 9, 2, primary);
    r(7, 15, 5, 2, secondary);
    r(8, 22, 2, 2, "#ffd966");
    // Right cottage
    r(19, 20, 7, 7, "#91816c");
    r(18, 18, 9, 2, primary);
    r(20, 16, 5, 2, dark);
    r(22, 22, 2, 2, "#ffbe3b");
    // Center Town Hall
    r(12, 13, 8, 14, "#baa98f");
    r(12, 13, 3, 14, "#d4c3aa");
    r(11, 11, 10, 2, primary);
    r(13, 9, 6, 2, secondary);
    // Pennant pole
    r(15, 5, 1, 5, "#e2e8f0");
    r(16, 5, 4, 2, primary);
    r(16, 6, 3, 1, secondary);
    // Glowing hearth door & windows
    r(14, 16, 2, 2, "#ffe680");
    r(17, 16, 1, 2, "#ffd24d");
    r(15, 22, 2, 5, "#2b2016");
    drawOutline(ctx, 32, "#120e0b");
  });
}

function getSeamTexture(kindName, isDeep) {
  const key = `seam:${kindName}:${isDeep ? 1 : 0}`;
  return getCachedSpriteTex(key, 24, (ctx) => {
    const r = (x, y, w, h, c) => { ctx.fillStyle = c; ctx.fillRect(x, y, w, h); };
    const k = String(kindName || "").toLowerCase();

    let cMain = "#94a3b8";
    let cHi = "#e2e8f0";
    let cLo = "#475569";

    if (k.includes("copper")) { cMain = "#3db8a4"; cHi = "#a7fff0"; cLo = "#1f6157"; }
    else if (k.includes("iron")) { cMain = "#9ab0c4"; cHi = "#e8f4ff"; cLo = "#475969"; }
    else if (k.includes("coal")) { cMain = "#3b424d"; cHi = "#f59e0b"; cLo = "#181c22"; }
    else if (k.includes("oil")) { cMain = "#262d38"; cHi = "#6cfaff"; cLo = "#0e1218"; }
    else if (k.includes("salt") || k.includes("brine")) { cMain = "#dbe8f0"; cHi = "#ffffff"; cLo = "#8aa5b8"; }
    else if (k.includes("salvage")) { cMain = "#d99b38"; cHi = "#fff2a6"; cLo = "#6e4711"; }
    else if (k.includes("clay") || k.includes("lime")) { cMain = "#c79a6b"; cHi = "#f0d4b2"; cLo = "#735332"; }

    // Rock mound base
    r(5, 16, 14, 5, "#4c4640");
    r(7, 14, 10, 6, "#665e55");

    if (k.includes("oil")) {
      // Dark glistening derrick & pool
      r(6, 17, 12, 4, "#151a22");
      r(8, 18, 6, 1, cHi);
      r(10, 6, 4, 12, "#596370");
      r(11, 5, 2, 13, "#8b98a8");
      r(9, 10, 6, 1, "#cbd5e1");
    } else {
      // Faceted crystalline / ore cluster
      r(8, 10, 4, 8, cMain);
      r(9, 8, 2, 4, cHi);
      r(12, 7, 4, 11, cMain);
      r(13, 6, 2, 6, cHi);
      r(15, 11, 3, 7, cLo);
      r(7, 13, 2, 5, cLo);
      r(13, 7, 1, 2, "#ffffff");
    }

    // Gleaming Deep-Shaft Badge for Deep Veins
    if (isDeep) {
      r(15, 2, 7, 7, "#1a1408");
      r(16, 3, 5, 5, "#f5b82e");
      r(17, 4, 3, 3, "#fff6b8");
      r(18, 5, 1, 1, "#ffffff");
    }

    drawOutline(ctx, 24, "#0d0b0a");
  });
}

function getEntityTexture(type, primary, secondary, extra = "") {
  const key = `ent:${type}:${primary}:${secondary}:${extra}`;
  return getCachedSpriteTex(key, 24, (ctx) => {
    const r = (x, y, w, h, c) => { ctx.fillStyle = c; ctx.fillRect(x, y, w, h); };

    if (type === "convoy") {
      const cargoCol = COMMODITY_COLORS[extra] || secondary || "#ffd866";
      // Shadow
      r(5, 19, 14, 2, "rgba(0,0,0,0.4)");
      // Wheels
      r(6, 17, 3, 3, "#3b2c1e");
      r(15, 17, 3, 3, "#3b2c1e");
      r(7, 18, 1, 1, "#b89566");
      r(16, 18, 1, 1, "#b89566");
      // Cart bed
      r(5, 14, 14, 4, "#8a623c");
      r(5, 14, 14, 1, "#b88958");
      // Cargo pack in commodity color
      r(7, 9, 10, 5, cargoCol);
      r(8, 10, 4, 2, "#ffffff");
      // Faction pennant
      r(17, 6, 1, 8, "#e2e8f0");
      r(18, 6, 4, 3, primary);
      if (extra === "bullion") {
        r(10, 6, 4, 3, "#ffe45e");
        r(11, 6, 2, 1, "#ffffff");
      }
      drawOutline(ctx, 24, "#100d0b");
      return;
    }

    if (type === "levy") {
      // Citizen Levy / Militia banner + iron pikes + shield wall
      r(6, 19, 12, 2, "rgba(0,0,0,0.45)");
      // Pikes / spears
      r(7, 4, 1, 15, "#cbd5e1");
      r(16, 5, 1, 14, "#cbd5e1");
      r(7, 3, 1, 2, "#ffffff");
      r(16, 4, 1, 2, "#ffffff");
      // Central War Banner
      r(11, 3, 1, 16, "#e5e7eb");
      r(12, 3, 7, 5, primary);
      r(13, 4, 5, 2, secondary);
      // Armored shield wall soldiers
      r(7, 12, 4, 7, primary);
      r(8, 10, 2, 2, "#e2c4a0");
      r(8, 9, 2, 1, extra === "steel" ? "#e2e8f0" : "#94a3b8");
      r(13, 12, 4, 7, primary);
      r(14, 10, 2, 2, "#e2c4a0");
      r(14, 9, 2, 1, extra === "steel" ? "#e2e8f0" : "#94a3b8");
      // Shield rims
      r(7, 14, 4, 1, secondary);
      r(13, 14, 4, 1, secondary);
      drawOutline(ctx, 24, "#140909");
      return;
    }

    if (type === "supply") {
      // Military ration supply wagon
      r(6, 17, 3, 3, "#332519");
      r(15, 17, 3, 3, "#332519");
      r(6, 12, 12, 6, "#697358");
      r(7, 10, 10, 3, "#a8b392");
      r(10, 13, 4, 3, primary);
      drawOutline(ctx, 24, "#100d0b");
      return;
    }

    if (type === "scout") {
      // Wilderness Scout with glowing amber lantern
      r(9, 13, 6, 7, primary);
      r(10, 9, 4, 4, "#dcb892");
      r(9, 7, 6, 2, "#594838"); // explorer hat/hood
      r(10, 6, 4, 1, secondary);
      // Glowing lantern held out!
      r(16, 11, 3, 4, "#ffcf4a");
      r(17, 12, 1, 2, "#ffffff");
      r(15, 10, 4, 1, "#7c6548");
      drawOutline(ctx, 24, "#100d0b");
      return;
    }

    if (type === "pioneer") {
      // Covered White-Hooded Pioneer Wagon
      r(6, 17, 3, 3, "#473322");
      r(15, 17, 3, 3, "#473322");
      r(5, 14, 14, 4, "#8a623c");
      // White canvas wagon hood
      r(6, 8, 12, 6, "#ede6d6");
      r(7, 7, 10, 2, "#ffffff");
      r(6, 12, 12, 2, "#cfc4ae");
      // Faction stripe across canvas
      r(10, 8, 3, 6, primary);
      drawOutline(ctx, 24, "#100d0b");
      return;
    }

    if (type === "courier") {
      // Golden Wax-Seal Diplomatic Runner
      r(8, 11, 8, 6, "#f7e8c8");
      r(8, 11, 8, 1, "#ffffff");
      r(9, 12, 6, 4, "#e6d2a8");
      // Diagonal envelope fold
      r(9, 12, 1, 1, "#b89f72");
      r(14, 12, 1, 1, "#b89f72");
      r(10, 13, 4, 1, "#b89f72");
      // Glowing crimson/gold wax seal
      r(11, 13, 2, 2, "#e03e36");
      r(11, 13, 1, 1, "#ffd866");
      // Golden wings
      r(5, 10, 3, 2, "#f5c542");
      r(16, 10, 3, 2, "#f5c542");
      drawOutline(ctx, 24, "#1a1208");
      return;
    }

    // Livestock herd (subtle small dot sprite)
    r(8, 14, 4, 3, "#c4b69d");
    r(13, 15, 4, 3, "#b0a288");
    r(9, 13, 2, 1, "#ffffff");
    drawOutline(ctx, 24, "#171410");
  });
}

// ---------------------------------------------------------------------------
// 2. Three.js 3D Tilt-Shift Diorama Engine
// ---------------------------------------------------------------------------
class BroadcastStage3D {
  constructor(canvas) {
    this.canvas = canvas;
    this.renderer = new THREE.WebGLRenderer({
      canvas,
      antialias: true,
      powerPreference: "high-performance",
      alpha: false,
    });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.renderer.setSize(window.innerWidth, window.innerHeight);
    this.renderer.shadowMap.enabled = true;
    this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping;
    this.renderer.toneMappingExposure = 1.08;

    this.scene = new THREE.Scene();
    this.scene.background = SEASON_PRESETS.dry.sky.clone();
    this.scene.fog = new THREE.FogExp2(SEASON_PRESETS.dry.fog.getHex(), SEASON_PRESETS.dry.fogDensity);

    // Tilt-Shift Isometric Perspective Cameras (Main + Dual-Viewport Split-Screen)
    this.camera = new THREE.PerspectiveCamera(34, window.innerWidth / window.innerHeight, 0.5, 420);
    const halfAspect = Math.max(0.4, (window.innerWidth * 0.5) / Math.max(1, window.innerHeight));
    this.splitCamLeft = new THREE.PerspectiveCamera(34, halfAspect, 0.5, 420);
    this.splitCamRight = new THREE.PerspectiveCamera(34, halfAspect, 0.5, 420);
    this.splitView = {
      active: false,
      leftTarget: new THREE.Vector3(0, 2.2, 0),
      rightTarget: new THREE.Vector3(0, 2.2, 0),
      leftGoal: new THREE.Vector3(0, 2.2, 0),
      rightGoal: new THREE.Vector3(0, 2.2, 0),
      dist: 33,
      elev: 0.60,
    };

    // Camera spring-damped state (tighter tabletop miniature default framing!)
    this.cam = {
      target: new THREE.Vector3(0, 2.2, 0),
      goalTarget: new THREE.Vector3(0, 2.2, 0),
      distance: 30,
      goalDistance: 30,
      azimuth: Math.PI * 0.25, // classic 45° isometric angle
      goalAzimuth: Math.PI * 0.25,
      elevation: 0.58, // rich tabletop HD-2D tilt-shift angle
      goalElevation: 0.58,
      breathPhase: 0,
      userDragging: false,
    };

    // Overview grid metadata for bilinear height sampling
    this.gridW = 64;
    this.gridH = 64;
    this.worldW = 256;
    this.worldH = 256;
    this.elevGrid = null;
    this.biomeGrid = null;
    this.waterGrid = null;
    this.terrainBuiltSig = "";

    // Scene groups
    this.terrainGroup = new THREE.Group();
    this.roadGroup = new THREE.Group();
    this.borderGroup = new THREE.Group();
    this.powerGroup = new THREE.Group();
    this.staticSpriteGroup = new THREE.Group();
    this.dynamicSpriteGroup = new THREE.Group();
    this.fxGroup = new THREE.Group();

    this.scene.add(
      this.terrainGroup,
      this.roadGroup,
      this.borderGroup,
      this.powerGroup,
      this.staticSpriteGroup,
      this.dynamicSpriteGroup,
      this.fxGroup
    );

    // Dynamic tracked entity sprites for smooth 60fps lerping
    this.movingSprites = new Map(); // entityKey -> { sprite, curPos, targetPos, trailLine, trailPts, kind, meta }
    this.powerPulses = [];          // { mesh, p0, p1, midY, phase, speed, isBrownout }
    this.orderArcs = [];            // { line, head, curve, age, duration }
    this.siegeRings = [];           // { ring, x, z, progress }
    this.clashSparks = [];          // { points, origin, age }

    // Reusable lighting & atmosphere
    this.currentSeasonKey = "dry";
    this._setupLights();
    this._setupWaterAndClouds();
    this._setupEpistemicFog();
    this._setupWeatherParticles();
    this._setupMicroNoiseTexture();
    this._setupPointerControls();
    this._setupPostFX();

    // Raycaster for PiP frustum & click interactions
    this.raycaster = new THREE.Raycaster();
    this.groundPlane = new THREE.Plane(new THREE.Vector3(0, 1, 0), -WATER_LEVEL);

    window.addEventListener("resize", () => this.onResize());
  }

  _setupLights() {
    this.hemiLight = new THREE.HemisphereLight(0xffe5be, 0x3a2b1d, 0.72);
    this.scene.add(this.hemiLight);

    this.sunLight = new THREE.DirectionalLight(0xffdfab, 2.05);
    this.sunLight.position.copy(SEASON_PRESETS.dry.sunPos);
    this.sunLight.castShadow = true;
    this.sunLight.shadow.mapSize.set(2048, 2048);
    this.sunLight.shadow.camera.near = 10;
    this.sunLight.shadow.camera.far = 220;
    const d = 78;
    this.sunLight.shadow.camera.left = -d;
    this.sunLight.shadow.camera.right = d;
    this.sunLight.shadow.camera.top = d;
    this.sunLight.shadow.camera.bottom = -d;
    this.sunLight.shadow.bias = -0.0005;
    this.scene.add(this.sunLight);

    this.rimLight = new THREE.DirectionalLight(0xf0a14a, 0.55);
    this.rimLight.position.set(-60, 32, -52);
    this.scene.add(this.rimLight);
  }

  _setupMicroNoiseTexture() {
    // Painterly subtle tactile micro-grain texture for the 3D terrain mesh
    const c = document.createElement("canvas");
    c.width = 256;
    c.height = 256;
    const ctx = c.getContext("2d");
    const img = ctx.createImageData(256, 256);
    const d = img.data;
    let seed = 133791;
    const rnd = () => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed / 4294967296;
    };
    for (let i = 0; i < 256 * 256; i++) {
      const n = 232 + Math.floor((rnd() - 0.5) * 32);
      d[i * 4] = n;
      d[i * 4 + 1] = n;
      d[i * 4 + 2] = n;
      d[i * 4 + 3] = 255;
    }
    ctx.putImageData(img, 0, 0);

    this.terrainGrainTex = new THREE.CanvasTexture(c);
    this.terrainGrainTex.wrapS = THREE.RepeatWrapping;
    this.terrainGrainTex.wrapT = THREE.RepeatWrapping;
    this.terrainGrainTex.repeat.set(14, 14);
    this.terrainGrainTex.colorSpace = THREE.SRGBColorSpace;
  }

  _setupWaterAndClouds() {
    // Shimmering water ripple canvas texture
    const wc = document.createElement("canvas");
    wc.width = 256;
    wc.height = 256;
    const wctx = wc.getContext("2d");
    wctx.fillStyle = "#1c6f82";
    wctx.fillRect(0, 0, 256, 256);
    for (let y = 0; y < 256; y += 4) {
      for (let x = 0; x < 256; x += 8) {
        const wave = Math.sin(x * 0.14 + y * 0.08) * 0.5 + 0.5;
        wctx.fillStyle = wave > 0.65 ? "rgba(180,248,255,0.22)" : "rgba(10,36,48,0.16)";
        wctx.fillRect(x, y, 6, 2);
      }
    }
    this.waterTex = new THREE.CanvasTexture(wc);
    this.waterTex.wrapS = THREE.RepeatWrapping;
    this.waterTex.wrapT = THREE.RepeatWrapping;
    this.waterTex.repeat.set(16, 16);

    const waterGeo = new THREE.PlaneGeometry(WORLD_SIZE - 0.2, WORLD_SIZE - 0.2, 1, 1);
    waterGeo.rotateX(-Math.PI / 2);
    this.waterMat = new THREE.MeshStandardMaterial({
      color: 0x228299,
      map: this.waterTex,
      roughness: 0.2,
      metalness: 0.28,
      transparent: true,
      opacity: 0.82,
    });
    this.waterMesh = new THREE.Mesh(waterGeo, this.waterMat);
    this.waterMesh.position.y = WATER_LEVEL;
    this.waterMesh.receiveShadow = true;
    this.scene.add(this.waterMesh);

    // Drifting translucent cloud shadows above the terrain
    const cc = document.createElement("canvas");
    cc.width = 512;
    cc.height = 512;
    const cctx = cc.getContext("2d");
    cctx.clearRect(0, 0, 512, 512);
    const blobs = [
      [110, 120, 88], [160, 140, 72], [360, 95, 96], [405, 130, 68],
      [220, 320, 110], [285, 345, 76], [90, 410, 82], [415, 390, 92],
    ];
    for (const [bx, by, br] of blobs) {
      const grad = cctx.createRadialGradient(bx, by, br * 0.15, bx, by, br);
      grad.addColorStop(0, "rgba(7, 11, 16, 0.34)");
      grad.addColorStop(0.65, "rgba(7, 11, 16, 0.14)");
      grad.addColorStop(1, "rgba(7, 11, 16, 0)");
      cctx.fillStyle = grad;
      cctx.beginPath();
      cctx.arc(bx, by, br, 0, Math.PI * 2);
      cctx.fill();
    }
    this.cloudTex = new THREE.CanvasTexture(cc);
    this.cloudTex.wrapS = THREE.RepeatWrapping;
    this.cloudTex.wrapT = THREE.RepeatWrapping;
    this.cloudTex.repeat.set(2.2, 2.2);

    const cloudGeo = new THREE.PlaneGeometry(WORLD_SIZE * 1.12, WORLD_SIZE * 1.12);
    cloudGeo.rotateX(-Math.PI / 2);
    const cloudMat = new THREE.MeshBasicMaterial({
      map: this.cloudTex,
      transparent: true,
      opacity: 0.72,
      depthWrite: false,
    });
    this.cloudMesh = new THREE.Mesh(cloudGeo, cloudMat);
    this.cloudMesh.position.y = 14.5;
    this.scene.add(this.cloudMesh);
  }

  _setupEpistemicFog() {
    // 128x128 dynamic CanvasTexture Cartographic Sepia Parchment Fog Veil hovering at y = 11.2
    const c = document.createElement("canvas");
    c.width = 128;
    c.height = 128;
    this.epistemicFogCanvas = c;
    this.epistemicFogCtx = c.getContext("2d");

    this.epistemicFogTex = new THREE.CanvasTexture(c);
    this.epistemicFogTex.magFilter = THREE.LinearFilter;
    this.epistemicFogTex.minFilter = THREE.LinearFilter;
    this.epistemicFogTex.generateMipmaps = false;
    this.epistemicFogTex.colorSpace = THREE.SRGBColorSpace;

    const fogGeo = new THREE.PlaneGeometry(WORLD_SIZE * 1.005, WORLD_SIZE * 1.005, 1, 1);
    fogGeo.rotateX(-Math.PI / 2);
    const fogMat = new THREE.MeshBasicMaterial({
      map: this.epistemicFogTex,
      transparent: true,
      opacity: 0.93,
      depthWrite: false,
    });
    this.epistemicFogMesh = new THREE.Mesh(fogGeo, fogMat);
    this.epistemicFogMesh.position.y = 11.2;
    this.epistemicFogMesh.visible = false;
    this.epistemicFogMesh.renderOrder = 12;
    this.scene.add(this.epistemicFogMesh);
  }

  updateEpistemicFog(lensData) {
    if (!this.epistemicFogMesh || !this.epistemicFogCtx) return;
    if (!lensData) {
      this.epistemicFogMesh.visible = false;
      return;
    }

    const ctx = this.epistemicFogCtx;
    const S = 128;
    ctx.save();
    ctx.clearRect(0, 0, S, S);

    // 1. Rich dark sepia parchment base with subtle radial antique vignette
    const bgGrad = ctx.createRadialGradient(S * 0.5, S * 0.5, S * 0.12, S * 0.5, S * 0.5, S * 0.72);
    bgGrad.addColorStop(0, "rgba(38, 29, 19, 0.86)");
    bgGrad.addColorStop(0.68, "rgba(28, 21, 14, 0.92)");
    bgGrad.addColorStop(1, "rgba(18, 13, 9, 0.96)");
    ctx.fillStyle = bgGrad;
    ctx.fillRect(0, 0, S, S);

    // 2. Subtle sepia cartographic compass grid lines & rhumb rays
    ctx.strokeStyle = "rgba(206, 168, 108, 0.18)";
    ctx.lineWidth = 0.6;
    for (let g = 16; g < S; g += 16) {
      ctx.beginPath();
      ctx.moveTo(g + 0.5, 0);
      ctx.lineTo(g + 0.5, S);
      ctx.stroke();
      ctx.beginPath();
      ctx.moveTo(0, g + 0.5);
      ctx.lineTo(S, g + 0.5);
      ctx.stroke();
    }

    // Central cartographic compass rose & rhumb lines
    ctx.strokeStyle = "rgba(224, 178, 106, 0.22)";
    ctx.lineWidth = 0.55;
    for (let a = 0; a < 8; a++) {
      const ang = (a / 8) * Math.PI * 2;
      ctx.beginPath();
      ctx.moveTo(64, 64);
      ctx.lineTo(64 + Math.cos(ang) * 90, 64 + Math.sin(ang) * 90);
      ctx.stroke();
    }
    ctx.beginPath();
    ctx.arc(64, 64, 10, 0, Math.PI * 2);
    ctx.stroke();

    // 3. Hand-drawn ink waves & stippled flourishes across unexplored darkness
    ctx.strokeStyle = "rgba(176, 136, 82, 0.24)";
    ctx.lineWidth = 0.7;
    for (let wy = 10; wy < S; wy += 18) {
      for (let wx = 8; wx < S; wx += 24) {
        const shift = ((wy / 18) % 2) * 10;
        const x0 = (wx + shift) % (S - 12);
        ctx.beginPath();
        ctx.moveTo(x0, wy);
        ctx.quadraticCurveTo(x0 + 3, wy - 2.2, x0 + 6, wy);
        ctx.quadraticCurveTo(x0 + 9, wy + 2.2, x0 + 12, wy);
        ctx.stroke();
      }
    }

    // 4. Smooth alpha cutouts around every vision bubble
    const bubbles = Array.isArray(lensData.vision_bubbles) ? lensData.vision_bubbles : [];
    const scaleX = S / Math.max(1, this.worldW);
    const scaleY = S / Math.max(1, this.worldH);

    ctx.globalCompositeOperation = "destination-out";
    for (const b of bubbles) {
      const cx = clamp((Number(b.x) || 0) * scaleX, 0, S);
      const cy = clamp((Number(b.y) || 0) * scaleY, 0, S);
      const cr = clamp((Number(b.radius) || 28) * scaleX, 5, S * 0.75);
      const cutGrad = ctx.createRadialGradient(cx, cy, cr * 0.52, cx, cy, cr);
      cutGrad.addColorStop(0, "rgba(0, 0, 0, 1)");
      cutGrad.addColorStop(0.72, "rgba(0, 0, 0, 0.88)");
      cutGrad.addColorStop(1, "rgba(0, 0, 0, 0)");
      ctx.fillStyle = cutGrad;
      ctx.beginPath();
      ctx.arc(cx, cy, cr, 0, Math.PI * 2);
      ctx.fill();
    }

    // 5. Gilded sepia ink frontier rings along bubble perimeters
    ctx.globalCompositeOperation = "source-over";
    ctx.strokeStyle = "rgba(240, 198, 120, 0.45)";
    ctx.lineWidth = 0.8;
    ctx.setLineDash([2.5, 2]);
    for (const b of bubbles) {
      const cx = clamp((Number(b.x) || 0) * scaleX, 0, S);
      const cy = clamp((Number(b.y) || 0) * scaleY, 0, S);
      const cr = clamp((Number(b.radius) || 28) * scaleX, 5, S * 0.75);
      ctx.beginPath();
      ctx.arc(cx, cy, cr * 0.9, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.setLineDash([]);
    ctx.restore();

    this.epistemicFogTex.needsUpdate = true;
    this.epistemicFogMesh.visible = true;
  }

  _setupWeatherParticles() {
    const count = 340;
    const positions = new Float32Array(count * 3);
    for (let i = 0; i < count; i++) {
      positions[i * 3] = (Math.random() - 0.5) * WORLD_SIZE * 1.15;
      positions[i * 3 + 1] = 2 + Math.random() * 22;
      positions[i * 3 + 2] = (Math.random() - 0.5) * WORLD_SIZE * 1.15;
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));

    // Soft glowing circular mote sprite
    const pc = document.createElement("canvas");
    pc.width = 16;
    pc.height = 16;
    const pctx = pc.getContext("2d");
    const grad = pctx.createRadialGradient(8, 8, 1, 8, 8, 8);
    grad.addColorStop(0, "rgba(255,255,255,1)");
    grad.addColorStop(0.45, "rgba(255,255,255,0.6)");
    grad.addColorStop(1, "rgba(255,255,255,0)");
    pctx.fillStyle = grad;
    pctx.fillRect(0, 0, 16, 16);
    const ptex = new THREE.CanvasTexture(pc);

    this.weatherMat = new THREE.PointsMaterial({
      color: SEASON_PRESETS.dry.particleColor,
      map: ptex,
      size: 0.85,
      transparent: true,
      opacity: SEASON_PRESETS.dry.particleOpacity,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
    this.weatherPoints = new THREE.Points(geo, this.weatherMat);
    this.scene.add(this.weatherPoints);
  }

  _setupPointerControls() {
    let dragging = false;
    let mode = "pan"; // "pan" | "orbit"
    let downX = 0;
    let downY = 0;
    let downBtn = 0;
    let lastX = 0;
    let lastY = 0;

    this.canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    this.canvas.addEventListener("pointerdown", (e) => {
      dragging = true;
      this.cam.userDragging = true;
      mode = (e.button === 2 || e.shiftKey) ? "orbit" : "pan";
      downX = e.clientX;
      downY = e.clientY;
      downBtn = e.button;
      lastX = e.clientX;
      lastY = e.clientY;
      this.canvas.setPointerCapture(e.pointerId);
    });

    this.canvas.addEventListener("pointermove", (e) => {
      if (!dragging) return;
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      lastX = e.clientX;
      lastY = e.clientY;
      if (Math.hypot(e.clientX - downX, e.clientY - downY) > 5 && director.auto) {
        director.setAuto(false);
      }

      if (mode === "orbit") {
        this.cam.goalAzimuth -= dx * 0.0065;
        this.cam.goalElevation = clamp(this.cam.goalElevation + dy * 0.005, 0.34, 1.28);
      } else {
        const panScale = this.cam.goalDistance * 0.00145;
        const cosA = Math.cos(this.cam.azimuth);
        const sinA = Math.sin(this.cam.azimuth);
        // Screen right vector in XZ plane: (cosA, -sinA), forward: (-sinA, -cosA)
        this.cam.goalTarget.x -= (dx * cosA + dy * sinA) * panScale;
        this.cam.goalTarget.z -= (-dx * sinA + dy * cosA) * panScale;
        const lim = WORLD_SIZE * 0.5;
        this.cam.goalTarget.x = clamp(this.cam.goalTarget.x, -lim, lim);
        this.cam.goalTarget.z = clamp(this.cam.goalTarget.z, -lim, lim);
      }
    });

    const endDrag = (e) => {
      const moved = e ? Math.hypot(e.clientX - downX, e.clientY - downY) : 99;
      const wasLeftClick = dragging && downBtn === 0 && moved < 6 && e && e.type === "pointerup";
      dragging = false;
      this.cam.userDragging = false;
      if (wasLeftClick) {
        handleStageClickInspect(e.clientX, e.clientY);
      }
    };
    this.canvas.addEventListener("pointerup", endDrag);
    this.canvas.addEventListener("pointercancel", endDrag);

    this.canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      if (director.auto) director.setAuto(false);
      this.cam.goalDistance = clamp(this.cam.goalDistance * (1 + Math.sign(e.deltaY) * 0.09), 16, 138);
    }, { passive: false });
  }

  _setupPostFX() {
    this.postFXEnabled = true;
    this.postFXReady = false;
    this.postTarget = null;
    this.postScene = null;
    this.postCamera = null;
    this.postMaterial = null;

    try {
      const pr = this.renderer.getPixelRatio();
      const rtW = Math.max(1, Math.floor(window.innerWidth * pr));
      const rtH = Math.max(1, Math.floor(window.innerHeight * pr));
      const isWebGL2 = Boolean(this.renderer.capabilities?.isWebGL2);
      const hasHalfFloatRT = isWebGL2
        ? Boolean(
            this.renderer.extensions?.has("EXT_color_buffer_float") ||
            this.renderer.extensions?.has("EXT_color_buffer_half_float")
          )
        : Boolean(this.renderer.extensions?.has("EXT_color_buffer_half_float"));

      this.postTarget = new THREE.WebGLRenderTarget(rtW, rtH, {
        minFilter: THREE.LinearFilter,
        magFilter: THREE.LinearFilter,
        format: THREE.RGBAFormat,
        type: hasHalfFloatRT ? THREE.HalfFloatType : THREE.UnsignedByteType,
        depthBuffer: true,
        stencilBuffer: false,
      });

      this.postScene = new THREE.Scene();
      this.postCamera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);

      this.postMaterial = new THREE.ShaderMaterial({
        depthTest: false,
        depthWrite: false,
        toneMapped: true,
        uniforms: {
          tDiffuse: { value: this.postTarget.texture },
          uResolution: { value: new THREE.Vector2(rtW, rtH) },
          uFocusY: { value: 0.48 },
          uFocusBand: { value: 0.14 },
          uBlurMaxPx: { value: 4.0 },
          uBloomThreshold: { value: 0.78 },
          uBloomIntensity: { value: 0.28 },
          uSaturation: { value: 1.12 },
          uVignette: { value: 0.22 },
        },
        vertexShader: /* glsl */ `
          varying vec2 vUv;
          void main() {
            vUv = uv;
            gl_Position = vec4(position.xy, 0.0, 1.0);
          }
        `,
        fragmentShader: /* glsl */ `
          uniform sampler2D tDiffuse;
          uniform vec2 uResolution;
          uniform float uFocusY;
          uniform float uFocusBand;
          uniform float uBlurMaxPx;
          uniform float uBloomThreshold;
          uniform float uBloomIntensity;
          uniform float uSaturation;
          uniform float uVignette;
          varying vec2 vUv;

          float perceivedLuma(vec3 linCol) {
            vec3 s = sqrt(max(linCol, vec3(0.0)));
            return dot(s, vec3(0.2126, 0.7152, 0.0722));
          }

          vec3 extractBloom(vec3 col) {
            float luma = perceivedLuma(col);
            float mask = smoothstep(uBloomThreshold, uBloomThreshold + 0.24, luma);
            vec3 warmCol = mix(col, col * vec3(1.16, 0.99, 0.82), 0.52);
            return warmCol * mask;
          }

          void main() {
            vec2 texel = 1.0 / max(uResolution, vec2(1.0));
            float distY = abs(vUv.y - uFocusY);
            float blurAmt = smoothstep(uFocusBand, 0.50, distY);
            blurAmt = blurAmt * blurAmt;

            vec3 centerCol = texture2D(tDiffuse, vUv).rgb;
            vec3 col = centerCol;

            // 1. True Tilt-Shift Macro Focus Band (9-tap circular bokeh blur at top/bottom)
            if (blurAmt > 0.002) {
              float radiusPx = blurAmt * uBlurMaxPx * clamp(uResolution.y / 900.0, 0.75, 1.85);
              vec2 r = texel * radiusPx;
              vec2 rd = r * 0.48;
              vec3 acc = centerCol * 0.20;
              acc += texture2D(tDiffuse, clamp(vUv + vec2( r.x,  0.0), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2(-r.x,  0.0), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2( 0.0,  r.y), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2( 0.0, -r.y), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2( rd.x,  rd.y), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2(-rd.x,  rd.y), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2( rd.x, -rd.y), 0.001, 0.999)).rgb * 0.10;
              acc += texture2D(tDiffuse, clamp(vUv + vec2(-rd.x, -rd.y), 0.001, 0.999)).rgb * 0.10;
              col = acc;
            }

            // 2. Subtle Warm Highlight Bloom (hearths, forge fires, dynamo arcs, decree beams)
            float bloomPx = clamp(uResolution.y * 0.0052, 2.8, 7.5);
            vec2 b1 = texel * bloomPx;
            vec2 b2 = texel * (bloomPx * 0.56);
            vec3 bloom = extractBloom(centerCol) * 0.20;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2( b1.x,  0.0), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2(-b1.x,  0.0), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2( 0.0,  b1.y), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2( 0.0, -b1.y), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2( b2.x,  b2.y), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2(-b2.x,  b2.y), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2( b2.x, -b2.y), 0.001, 0.999)).rgb) * 0.10;
            bloom += extractBloom(texture2D(tDiffuse, clamp(vUv + vec2(-b2.x, -b2.y), 0.001, 0.999)).rgb) * 0.10;
            col += bloom * uBloomIntensity;

            gl_FragColor = vec4(col, 1.0);
            #include <tonemapping_fragment>
            #include <colorspace_fragment>

            // 3. Macro Diorama Saturation Boost & Subtle Filmic Vignette
            float outLuma = dot(gl_FragColor.rgb, vec3(0.2126, 0.7152, 0.0722));
            gl_FragColor.rgb = clamp(mix(vec3(outLuma), gl_FragColor.rgb, uSaturation), 0.0, 1.0);

            vec2 centered = (vUv - 0.5) * vec2(1.12, 1.05);
            float vig = 1.0 - smoothstep(0.46, 0.92, dot(centered, centered)) * uVignette;
            gl_FragColor.rgb *= vig;
          }
        `,
      });

      const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), this.postMaterial);
      quad.frustumCulled = false;
      this.postScene.add(quad);
      this.postFXReady = true;
    } catch (err) {
      console.warn("WebGL Tilt-Shift Post-FX unavailable; falling back to direct render:", err);
      this.postFXReady = false;
    }

    this.syncPostFXBodyClass();
  }

  isPostFXActive() {
    return Boolean(this.postFXEnabled && this.postFXReady && this.postTarget && this.postMaterial);
  }

  syncPostFXBodyClass() {
    document.body.classList.toggle("webgl-fx-on", this.isPostFXActive());
  }

  setPostFXEnabled(enabled) {
    this.postFXEnabled = Boolean(enabled);
    this.syncPostFXBodyClass();
  }

  onResize() {
    const W = window.innerWidth;
    const H = Math.max(1, window.innerHeight);
    this.camera.aspect = W / H;
    this.camera.updateProjectionMatrix();
    const halfAspect = Math.max(0.4, (W * 0.5) / H);
    this.splitCamLeft.aspect = halfAspect;
    this.splitCamLeft.updateProjectionMatrix();
    this.splitCamRight.aspect = halfAspect;
    this.splitCamRight.updateProjectionMatrix();
    this.renderer.setSize(W, H);
    if (this.postTarget) {
      const pr = this.renderer.getPixelRatio();
      const rtW = Math.max(1, Math.floor(W * pr));
      const rtH = Math.max(1, Math.floor(H * pr));
      this.postTarget.setSize(rtW, rtH);
      if (this.postMaterial) {
        this.postMaterial.uniforms.uResolution.value.set(rtW, rtH);
      }
    }
  }

  setSplitView(leftTarget, rightTarget) {
    if (!leftTarget || !rightTarget) {
      this.clearSplitView();
      return;
    }
    const [lx, lz] = this.tileToWorld(leftTarget.tx, leftTarget.ty);
    const ly = Math.max(WATER_LEVEL + 0.5, this.sampleHeight(leftTarget.tx, leftTarget.ty));
    const [rx, rz] = this.tileToWorld(rightTarget.tx, rightTarget.ty);
    const ry = Math.max(WATER_LEVEL + 0.5, this.sampleHeight(rightTarget.tx, rightTarget.ty));
    this.splitView.leftGoal.set(lx, ly, lz);
    this.splitView.rightGoal.set(rx, ry, rz);
    if (!this.splitView.active) {
      this.splitView.leftTarget.copy(this.splitView.leftGoal);
      this.splitView.rightTarget.copy(this.splitView.rightGoal);
    }
    this.splitView.active = true;
    document.body.classList.add("split-active");
    const chrome = $("split-viewport-chrome");
    if (chrome) chrome.classList.add("active");
    const lTag = $("split-cam-left-tag");
    const rTag = $("split-cam-right-tag");
    if (lTag) lTag.textContent = `CAM A · ${leftTarget.label || "LEFT"}`;
    if (rTag) rTag.textContent = `CAM B · ${rightTarget.label || "RIGHT"}`;
  }

  clearSplitView() {
    this.splitView.active = false;
    document.body.classList.remove("split-active");
    $("split-viewport-chrome")?.classList.remove("active");
  }

  // Convert tile coordinates (0..256) to 3D world XZ
  tileToWorld(tx, ty) {
    const wx = ((Number(tx) || 0) / this.worldW - 0.5) * WORLD_SIZE;
    const wz = ((Number(ty) || 0) / this.worldH - 0.5) * WORLD_SIZE;
    return [wx, wz];
  }

  worldToTile(wx, wz) {
    const tx = clamp((wx / WORLD_SIZE + 0.5) * this.worldW, 0, this.worldW);
    const ty = clamp((wz / WORLD_SIZE + 0.5) * this.worldH, 0, this.worldH);
    return [tx, ty];
  }

  // Smooth bilinear heightfield sampler directly from overview grid
  sampleHeight(tx, ty) {
    if (!this.elevGrid || !this.gridW || !this.gridH) return 2.2;
    const gx = clamp((tx / this.worldW) * (this.gridW - 1), 0, this.gridW - 1);
    const gy = clamp((ty / this.worldH) * (this.gridH - 1), 0, this.gridH - 1);
    const x0 = Math.floor(gx);
    const y0 = Math.floor(gy);
    const x1 = Math.min(this.gridW - 1, x0 + 1);
    const y1 = Math.min(this.gridH - 1, y0 + 1);
    const fx = gx - x0;
    const fy = gy - y0;

    const hAt = (ix, iy) => {
      const idx = iy * this.gridW + ix;
      const e = (this.elevGrid[idx] ?? 96) / 255;
      const b = this.biomeGrid ? this.biomeGrid[idx] : 1;
      const w = this.waterGrid ? this.waterGrid[idx] : 0;
      let h = e * ELEV_SCALE;
      if (b === 0) {
        // Carve gleaming river canyon below water level (only actual BIOME_RIVER_WATER, not soil moisture!)
        h = Math.min(h, WATER_LEVEL - 0.65 - (w / 255) * 0.45);
      } else if (b === 4) {
        // Lift Ironspine highland stone into dramatic alpine ridges
        h = h * 1.24 + Math.max(0, e - 0.55) * 5.2;
      } else if (b === 5) {
        // Slightly sunken alkali / ochre salt basin
        h = Math.max(WATER_LEVEL + 0.28, h * 0.86);
      } else {
        h = Math.max(WATER_LEVEL + 0.22, h);
      }
      return h;
    };

    const h00 = hAt(x0, y0);
    const h10 = hAt(x1, y0);
    const h01 = hAt(x0, y1);
    const h11 = hAt(x1, y1);
    return lerp(lerp(h00, h10, fx), lerp(h01, h11, fx), fy);
  }

  sampleBiome(tx, ty) {
    if (!this.biomeGrid) return 1;
    const ix = clamp(Math.floor((tx / this.worldW) * this.gridW), 0, this.gridW - 1);
    const iy = clamp(Math.floor((ty / this.worldH) * this.gridH), 0, this.gridH - 1);
    return this.biomeGrid[iy * this.gridW + ix] ?? 1;
  }

  sampleWater(tx, ty) {
    if (!this.waterGrid) return 0;
    const ix = clamp(Math.floor((tx / this.worldW) * this.gridW), 0, this.gridW - 1);
    const iy = clamp(Math.floor((ty / this.worldH) * this.gridH), 0, this.gridH - 1);
    return this.waterGrid[iy * this.gridW + ix] ?? 0;
  }

  // Build / rebuild the sculpted 3D terrain mesh + dark basalt geological cutaway skirt
  rebuildTerrain(ov) {
    if (!ov || !Array.isArray(ov.elevation) || !ov.grid_w || !ov.grid_h) return;
    this.gridW = ov.grid_w;
    this.gridH = ov.grid_h;
    this.worldW = ov.width || 256;
    this.worldH = ov.height || 256;
    this.elevGrid = ov.elevation;
    this.biomeGrid = ov.biome || [];
    this.waterGrid = ov.water || [];

    // Rebuild full terrain geometry only when world dims/owner hash change meaningfully
    const ownerSample = (ov.owner_actor || []).filter((_, i) => i % 17 === 0).join(",");
    const sig = `${this.gridW}x${this.gridH}:${ov.elevation[0]}:${ov.elevation[ov.elevation.length - 1]}:${ownerSample}`;
    if (sig === this.terrainBuiltSig) return;
    this.terrainBuiltSig = sig;

    this._clearGroup(this.terrainGroup);

    const geo = new THREE.PlaneGeometry(WORLD_SIZE, WORLD_SIZE, TERRAIN_SEG, TERRAIN_SEG);
    geo.rotateX(-Math.PI / 2);

    const pos = geo.attributes.position;
    const vertCount = pos.count;
    const colors = new Float32Array(vertCount * 3);
    const ownerGrid = ov.owner_actor || [];

    for (let i = 0; i < vertCount; i++) {
      const wx = pos.getX(i);
      const wz = pos.getZ(i);
      const [tx, ty] = this.worldToTile(wx, wz);
      const h = this.sampleHeight(tx, ty);
      pos.setY(i, h);

      // Compute smooth biome blend across 4 neighbor samples
      const gx = clamp((tx / this.worldW) * (this.gridW - 1), 0, this.gridW - 1);
      const gy = clamp((ty / this.worldH) * (this.gridH - 1), 0, this.gridH - 1);
      const x0 = Math.floor(gx);
      const y0 = Math.floor(gy);
      const x1 = Math.min(this.gridW - 1, x0 + 1);
      const y1 = Math.min(this.gridH - 1, y0 + 1);
      const fx = gx - x0;
      const fy = gy - y0;

      const c00 = BIOME_COLORS[this.biomeGrid[y0 * this.gridW + x0]] || BIOME_COLORS[1];
      const c10 = BIOME_COLORS[this.biomeGrid[y0 * this.gridW + x1]] || BIOME_COLORS[1];
      const c01 = BIOME_COLORS[this.biomeGrid[y1 * this.gridW + x0]] || BIOME_COLORS[1];
      const c11 = BIOME_COLORS[this.biomeGrid[y1 * this.gridW + x1]] || BIOME_COLORS[1];

      let r = lerp(lerp(c00[0], c10[0], fx), lerp(c01[0], c11[0], fx), fy);
      let g = lerp(lerp(c00[1], c10[1], fx), lerp(c01[1], c11[1], fx), fy);
      let b = lerp(lerp(c00[2], c10[2], fx), lerp(c01[2], c11[2], fx), fy);

      // Subtle elevation & snow-dusted alpine peaks!
      if (h > 8.6) {
        const snowT = clamp((h - 8.6) / 3.4, 0, 0.92);
        r = lerp(r, 0.93, snowT);
        g = lerp(g, 0.96, snowT);
        b = lerp(b, 0.99, snowT);
      } else if (h > 5.8) {
        const rockT = clamp((h - 5.8) / 3.0, 0, 0.35);
        r = lerp(r, 0.56, rockT);
        g = lerp(g, 0.58, rockT);
        b = lerp(b, 0.62, rockT);
      } else if (h < WATER_LEVEL + 0.45 && h >= WATER_LEVEL - 0.1) {
        // Warm sandy riverbanks
        r = lerp(r, 0.68, 0.25);
        g = lerp(g, 0.64, 0.22);
        b = lerp(b, 0.48, 0.22);
      }

      // Very subtle territory wash so faction control reads naturally on the diorama
      const ownerId = ownerGrid[y0 * this.gridW + x0];
      if (ownerId && ownerId > 0) {
        const actor = state.actorMap.get(normId(ownerId));
        const her = getFactionHeraldry(actor || ownerId);
        const [fr, fg, fb] = hexToRgbArr(her.primary);
        r = lerp(r, fr / 255, 0.14);
        g = lerp(g, fg / 255, 0.14);
        b = lerp(b, fb / 255, 0.14);
      }

      // Deterministic painterly micro-variation
      const vHash = Math.sin(wx * 0.47 + wz * 0.63) * 0.03;
      colors[i * 3] = clamp(r + vHash, 0, 1);
      colors[i * 3 + 1] = clamp(g + vHash, 0, 1);
      colors[i * 3 + 2] = clamp(b + vHash * 0.7, 0, 1);
    }

    geo.setAttribute("color", new THREE.BufferAttribute(colors, 3));
    geo.computeVertexNormals();

    const terrainMat = new THREE.MeshStandardMaterial({
      vertexColors: true,
      map: this.terrainGrainTex,
      roughness: 0.87,
      metalness: 0.04,
    });
    const terrainMesh = new THREE.Mesh(geo, terrainMat);
    terrainMesh.receiveShadow = true;
    terrainMesh.castShadow = true;
    this.terrainGroup.add(terrainMesh);

    // Dark Basalt Geological Cutaway Skirt Walls around all 4 edges!
    const skirtMesh = this._buildGeologicalSkirt(pos, TERRAIN_SEG + 1);
    this.terrainGroup.add(skirtMesh);

    // Subtle dark obsidian diorama pedestal base below skirt
    const baseGeo = new THREE.BoxGeometry(WORLD_SIZE + 0.4, 0.9, WORLD_SIZE + 0.4);
    const baseMat = new THREE.MeshStandardMaterial({ color: 0x0b0d12, roughness: 0.9, metalness: 0.15 });
    const baseMesh = new THREE.Mesh(baseGeo, baseMat);
    baseMesh.position.y = SKIRT_BOTTOM - 0.45;
    this.terrainGroup.add(baseMesh);
  }

  _buildGeologicalSkirt(terrainPos, stride) {
    const positions = [];
    const colors = [];

    const addEdgeStrip = (indices) => {
      for (let k = 0; k < indices.length - 1; k++) {
        const i0 = indices[k];
        const i1 = indices[k + 1];
        const x0 = terrainPos.getX(i0);
        const y0 = terrainPos.getY(i0);
        const z0 = terrainPos.getZ(i0);
        const x1 = terrainPos.getX(i1);
        const y1 = terrainPos.getY(i1);
        const z1 = terrainPos.getZ(i1);

        // Upper topsoil lip -> lower dark basalt bedrock
        const topCol = [0.22, 0.21, 0.20];
        const botCol = [0.06, 0.07, 0.09];

        // Two triangles forming quad
        positions.push(
          x0, y0, z0,
          x1, y1, z1,
          x0, SKIRT_BOTTOM, z0,
          x1, y1, z1,
          x1, SKIRT_BOTTOM, z1,
          x0, SKIRT_BOTTOM, z0
        );
        colors.push(
          ...topCol, ...topCol, ...botCol,
          ...topCol, ...botCol, ...botCol
        );
      }
    };

    const topEdge = [];
    const bottomEdge = [];
    const leftEdge = [];
    const rightEdge = [];
    for (let i = 0; i < stride; i++) {
      topEdge.push(i);
      bottomEdge.push((stride - 1) * stride + (stride - 1 - i));
      rightEdge.push(i * stride + (stride - 1));
      leftEdge.push((stride - 1 - i) * stride);
    }

    addEdgeStrip(topEdge);
    addEdgeStrip(rightEdge);
    addEdgeStrip(bottomEdge);
    addEdgeStrip(leftEdge);

    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
    geo.setAttribute("color", new THREE.Float32BufferAttribute(colors, 3));
    geo.computeVertexNormals();
    const mat = new THREE.MeshStandardMaterial({
      vertexColors: true,
      roughness: 0.94,
      metalness: 0.06,
      side: THREE.DoubleSide,
    });
    return new THREE.Mesh(geo, mat);
  }

  // Build 3D Draped Roads, Canals, Rails & Bridges from overview.corridors (Phase 4 Tiered Geometry 0..4)
  rebuildRoadsAndBridges(ov) {
    this._clearGroup(this.roadGroup);
    if (!ov || !Array.isArray(ov.corridors)) return;

    const parseTier = (cor) => {
      const raw = cor?.tier ?? cor?.transport_tier ?? 0;
      if (typeof raw === "number" && Number.isFinite(raw)) return clamp(Math.round(raw), 0, 4);
      const s = String(raw || "").toLowerCase();
      if (s.includes("electr")) return 4;
      if (s.includes("rail") || s.includes("steam")) return 3;
      if (s.includes("canal") || s.includes("barge")) return 2;
      if (s.includes("cobble") || s.includes("stone")) return 1;
      return 0;
    };

    const TIER_STYLES = {
      0: { main: 0xc99f68, opacity: 0.74, bridge: 0x8d6741, twin: false, glow: null, lift: 0.16 }, // Dirt Track: warm ochre
      1: { main: 0xb6c1cc, opacity: 0.86, bridge: 0x7d8794, twin: false, glow: 0x8b96a3, lift: 0.18 }, // Cobble Road: crisp slate-stone
      2: { main: 0x3b9ece, opacity: 0.90, bridge: 0x4580a3, twin: true, offset: 0.17, glow: 0x9be7ff, lift: 0.19 }, // Canal Barge: shimmering slate-blue
      3: { main: 0xd5dee8, opacity: 0.94, bridge: 0x525d6b, twin: true, offset: 0.18, glow: 0xe68b44, lift: 0.21 }, // Steam Rail: forged iron-steel twin rail glow
      4: { main: 0x6cfaff, opacity: 0.96, bridge: 0x38bdf8, twin: true, offset: 0.20, glow: 0xd8fdff, lift: 0.23 }, // Electric Freight: luminous electric-cyan
    };

    const bridgeGeo = new THREE.BoxGeometry(0.95, 0.24, 0.95);
    const nodeGeo = new THREE.SphereGeometry(0.16, 6, 6);

    const buildParallelOffsets = (pts, offsetAmt, yBias = 0) => {
      const leftPts = [];
      const rightPts = [];
      for (let i = 0; i < pts.length; i++) {
        const cur = pts[i];
        const prev = pts[Math.max(0, i - 1)];
        const next = pts[Math.min(pts.length - 1, i + 1)];
        let dx = next.x - prev.x;
        let dz = next.z - prev.z;
        const len = Math.hypot(dx, dz) || 1;
        // Perpendicular in XZ plane
        const nx = -dz / len;
        const nz = dx / len;
        leftPts.push(new THREE.Vector3(cur.x + nx * offsetAmt, cur.y + yBias, cur.z + nz * offsetAmt));
        rightPts.push(new THREE.Vector3(cur.x - nx * offsetAmt, cur.y + yBias, cur.z - nz * offsetAmt));
      }
      return [leftPts, rightPts];
    };

    for (const cor of ov.corridors) {
      const pts = cor.points;
      if (!Array.isArray(pts) || pts.length < 2) continue;
      const tier = parseTier(cor);
      const sty = TIER_STYLES[tier] || TIER_STYLES[0];
      const bridgeMat = new THREE.MeshStandardMaterial({
        color: sty.bridge,
        roughness: tier >= 3 ? 0.42 : 0.85,
        metalness: tier >= 3 ? 0.55 : 0.08,
      });

      const linePts = [];
      for (const [tx, ty] of pts) {
        const [wx, wz] = this.tileToWorld(tx, ty);
        const isRiver = this.sampleBiome(tx, ty) === 0;
        const wy = isRiver ? WATER_LEVEL + 0.34 : this.sampleHeight(tx, ty) + sty.lift;
        linePts.push(new THREE.Vector3(wx, wy, wz));

        if (isRiver) {
          const b = new THREE.Mesh(bridgeGeo, bridgeMat);
          b.position.set(wx, WATER_LEVEL + 0.22, wz);
          b.castShadow = true;
          this.roadGroup.add(b);
        }
      }

      const mainMat = new THREE.LineBasicMaterial({
        color: sty.main,
        transparent: true,
        opacity: sty.opacity,
      });

      if (sty.twin) {
        const [leftPts, rightPts] = buildParallelOffsets(linePts, sty.offset || 0.18, 0.02);
        this.roadGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(leftPts), mainMat));
        this.roadGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(rightPts), mainMat.clone()));
        if (sty.glow) {
          const glowMat = new THREE.LineBasicMaterial({
            color: sty.glow,
            transparent: true,
            opacity: tier === 4 ? 0.72 : 0.52,
          });
          this.roadGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(linePts), glowMat));
        }
        if (tier === 4) {
          // Luminous electric freight pylons/beacons at intervals along line
          const beaconMat = new THREE.MeshBasicMaterial({ color: 0x6cfaff, transparent: true, opacity: 0.88 });
          for (let i = 2; i < linePts.length - 1; i += 4) {
            const p = linePts[i];
            const beacon = new THREE.Mesh(nodeGeo, beaconMat);
            beacon.position.set(p.x, p.y + 0.22, p.z);
            this.roadGroup.add(beacon);
          }
        }
      } else {
        this.roadGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(linePts), mainMat));
        if (tier === 1 && sty.glow) {
          // Subtle parallel stone curb accent for Cobble Road
          const [leftPts] = buildParallelOffsets(linePts, 0.11, -0.01);
          const curbMat = new THREE.LineBasicMaterial({ color: sty.glow, transparent: true, opacity: 0.45 });
          this.roadGroup.add(new THREE.Line(new THREE.BufferGeometry().setFromPoints(leftPts), curbMat));
        }
      }
    }
  }

  // Synchronize entire 3D stage to a given world + overview snapshot (used by both Live and Instant Replay)
  sync(frameWorld, frameOverview = null, conflictData = null, techData = null) {
    const ov = frameOverview || state.overview;
    const w = frameWorld || state.world;
    if (!ov) return;
    this.rebuildTerrain(ov);
    this.rebuildRoadsAndBridges(ov);
    this.rebuildTerritoryBorders(ov);
    this.rebuildPowerGrids(ov, techData || state.tech);
    this.rebuildStaticSprites(ov, conflictData || state.conflict);
    this.syncMovingEntities(ov, w);
  }

  // Build crisp glowing Faction Territory Border Rings draped on the 3D terrain
  rebuildTerritoryBorders(ov) {
    this._clearGroup(this.borderGroup);
    if (!ov) return;

    const addDrapedRing = (tx, ty, radiusTiles, colorHex, opacity = 0.72, lift = 0.22) => {
      const segs = 36;
      const pts = [];
      for (let i = 0; i <= segs; i++) {
        const ang = (i / segs) * Math.PI * 2;
        const rx = clamp(tx + Math.cos(ang) * radiusTiles, 0, this.worldW);
        const ry = clamp(ty + Math.sin(ang) * radiusTiles, 0, this.worldH);
        const [wx, wz] = this.tileToWorld(rx, ry);
        const wy = Math.max(WATER_LEVEL + 0.14, this.sampleHeight(rx, ry) + lift);
        pts.push(new THREE.Vector3(wx, wy, wz));
      }
      const geo = new THREE.BufferGeometry().setFromPoints(pts);
      const mat = new THREE.LineBasicMaterial({
        color: new THREE.Color(colorHex),
        transparent: true,
        opacity,
      });
      this.borderGroup.add(new THREE.Line(geo, mat));
    };

    for (const s of ov.settlements || []) {
      if (s.abandoned) continue;
      if (s.controller_actor == null) continue;
      const actor = state.actorMap.get(normId(s.controller_actor));
      const her = getFactionHeraldry(actor || s.controller_actor, null, s.controller_name);
      const rTiles = Math.max(8, Number(s.radius) || 12);
      addDrapedRing(s.x, s.y, rTiles, her.primary, 0.72, 0.24);
    }

    for (const lc of ov.land_claims || []) {
      const actor = state.actorMap.get(normId(lc.actor_id));
      const her = getFactionHeraldry(actor || lc.actor_id, null, lc.actor_name);
      const col = lc.is_contested ? "#ef4444" : her.secondary;
      addDrapedRing(lc.x, lc.y, Math.max(5, Number(lc.radius) || 8), col, lc.is_contested ? 0.92 : 0.48, 0.28);
    }

    for (const bd of ov.border_disputes || []) {
      addDrapedRing(bd.x, bd.y, 7, "#ef4444", 0.9, 0.34);
    }
  }

  // Build glowing 3D catenary Power Grid lines + animated energy pulse particles
  rebuildPowerGrids(ov, tech) {
    this._clearGroup(this.powerGroup);
    this.powerPulses = [];

    const gridEntries = [];
    if (tech && Array.isArray(tech.power_grids) && tech.power_grids.length > 0) {
      for (const g of tech.power_grids) {
        const isBrownout = Boolean(
          g.brownout === true || (g.generated_watts > 0 && g.consumed_watts > g.generated_watts)
        );
        for (const link of g.links || []) {
          if (Array.isArray(link) && link.length >= 4) {
            gridEntries.push({ link, isBrownout });
          }
        }
      }
    } else if (ov && Array.isArray(ov.power_links)) {
      for (const link of ov.power_links) {
        if (Array.isArray(link) && link.length >= 4) {
          gridEntries.push({ link, isBrownout: false });
        }
      }
    }

    const pulseGeo = new THREE.SphereGeometry(0.24, 6, 6);

    for (const { link, isBrownout } of gridEntries) {
      const [x0, y0, x1, y1] = link;
      const [wx0, wz0] = this.tileToWorld(x0, y0);
      const [wx1, wz1] = this.tileToWorld(x1, y1);
      const wy0 = this.sampleHeight(x0, y0) + 1.5;
      const wy1 = this.sampleHeight(x1, y1) + 1.5;

      // Catenary arc points
      const pts = [];
      const steps = 12;
      for (let i = 0; i <= steps; i++) {
        const t = i / steps;
        const px = lerp(wx0, wx1, t);
        const pz = lerp(wz0, wz1, t);
        const sag = Math.sin(t * Math.PI) * 0.75;
        const py = lerp(wy0, wy1, t) + sag;
        pts.push(new THREE.Vector3(px, py, pz));
      }

      const colorHex = isBrownout ? 0xf59e0b : 0x6cfaff;
      const lineGeo = new THREE.BufferGeometry().setFromPoints(pts);
      const lineMat = new THREE.LineBasicMaterial({
        color: colorHex,
        transparent: true,
        opacity: isBrownout ? 0.8 : 0.88,
      });
      const line = new THREE.Line(lineGeo, lineMat);
      line.userData.isBrownout = isBrownout;
      this.powerGroup.add(line);

      // Animated traveling energy pulse orb along the power catenary
      const pMat = new THREE.MeshBasicMaterial({ color: colorHex });
      const pulse = new THREE.Mesh(pulseGeo, pMat);
      this.powerGroup.add(pulse);
      this.powerPulses.push({
        mesh: pulse,
        line,
        p0: new THREE.Vector3(wx0, wy0, wz0),
        p1: new THREE.Vector3(wx1, wy1, wz1),
        phase: Math.random(),
        speed: isBrownout ? 0.32 : 0.62,
        isBrownout,
      });
    }
  }

  // Rebuild static HD-2D billboarded sprites: Settlements, Resource Seams, Active Siege Rings
  rebuildStaticSprites(ov, conflict) {
    this._clearGroup(this.staticSpriteGroup);
    this.siegeRings = [];
    if (!ov) return;

    // 1. Settlements
    for (const s of ov.settlements || []) {
      const rid = normId(s.region_id);
      const aid = normId(s.controller_actor);
      const actor = aid ? state.actorMap.get(aid) : null;
      const her = getFactionHeraldry(actor || s.controller_actor, null, s.controller_name);
      const isAbandoned = Boolean(s.abandoned === true || (s.pop_total === 0 && !s.controller_actor));
      const cap = aid ? state.capitalByActor.get(aid) : null;
      const isCapital = !isAbandoned && Boolean(
        s.is_capital || (cap && normId(cap.region_id) === rid)
      );
      const isFob = !isAbandoned && !isCapital && Boolean(
        s.kind === "fob" || s.kind === "outpost" || /\b(fob|outpost|fort|watch)\b/i.test(s.name || "")
      );

      const kind = isAbandoned ? "ruin" : isCapital ? "capital" : isFob ? "fob" : "town";
      const tex = getSettlementTexture(kind, her.primary, her.secondary, her.dark);
      const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
      const sp = new THREE.Sprite(mat);
      const scale = kind === "capital" ? 3.8 : kind === "ruin" ? 2.6 : 3.0;
      sp.scale.set(scale, scale, 1);

      const [wx, wz] = this.tileToWorld(s.x, s.y);
      const wy = Math.max(WATER_LEVEL + 0.25, this.sampleHeight(s.x, s.y));
      sp.position.set(wx, wy + scale * 0.44, wz);
      this.staticSpriteGroup.add(sp);

      // Subtle glowing beacon pillar for Capitals
      if (kind === "capital") {
        const ringGeo = new THREE.RingGeometry(1.1, 1.55, 24);
        ringGeo.rotateX(-Math.PI / 2);
        const ringMat = new THREE.MeshBasicMaterial({
          color: new THREE.Color(her.secondary),
          transparent: true,
          opacity: 0.65,
          side: THREE.DoubleSide,
        });
        const ring = new THREE.Mesh(ringGeo, ringMat);
        ring.position.set(wx, wy + 0.16, wz);
        this.staticSpriteGroup.add(ring);
      }
    }

    // 2. Resource Seams
    for (const seam of ov.seams || []) {
      const isDeep = Boolean((seam.deep_prospects || 0) > 0 || /^deep\b/i.test(seam.name || ""));
      const tex = getSeamTexture(seam.kind_name || seam.name, isDeep);
      const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
      const sp = new THREE.Sprite(mat);
      const scale = isDeep ? 2.2 : 1.75;
      sp.scale.set(scale, scale, 1);
      const [wx, wz] = this.tileToWorld(seam.x, seam.y);
      const wy = Math.max(WATER_LEVEL + 0.2, this.sampleHeight(seam.x, seam.y));
      sp.position.set(wx, wy + scale * 0.42, wz);
      this.staticSpriteGroup.add(sp);
    }

    // 3. Pulsing 3D Siege Progress Rings around any besieged settlement
    const sieges = collectActiveSieges(ov, conflict);
    for (const sg of sieges) {
      const [wx, wz] = this.tileToWorld(sg.x, sg.y);
      const wy = Math.max(WATER_LEVEL + 0.3, this.sampleHeight(sg.x, sg.y)) + 0.35;
      const ringGeo = new THREE.RingGeometry(2.6, 3.35, 32);
      ringGeo.rotateX(-Math.PI / 2);
      const ringMat = new THREE.MeshBasicMaterial({
        color: 0xef4444,
        transparent: true,
        opacity: 0.85,
        side: THREE.DoubleSide,
      });
      const ring = new THREE.Mesh(ringGeo, ringMat);
      ring.position.set(wx, wy, wz);
      this.staticSpriteGroup.add(ring);
      this.siegeRings.push({ ring, wx, wy, wz, progress: sg.progressPct });
    }
  }

  // Sync smooth 60fps interpolated moving entities (convoys, levies, scouts, pioneers, couriers, herds)
  syncMovingEntities(ov, world) {
    if (!ov) return;
    const activeKeys = new Set();

    const upsert = (key, tx, ty, type, actorId, scale, extra = "", trailColor = null, dashed = false) => {
      activeKeys.add(key);
      const [wx, wz] = this.tileToWorld(tx, ty);
      const wy = Math.max(WATER_LEVEL + 0.25, this.sampleHeight(tx, ty)) + scale * 0.42;

      let entry = this.movingSprites.get(key);
      if (!entry) {
        const actor = actorId != null ? state.actorMap.get(normId(actorId)) : null;
        const her = getFactionHeraldry(actor || actorId);
        const tex = getEntityTexture(type, her.primary, her.secondary, extra);
        const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
        const sprite = new THREE.Sprite(mat);
        sprite.scale.set(scale, scale, 1);
        sprite.position.set(wx, wy, wz);
        this.dynamicSpriteGroup.add(sprite);

        let trailLine = null;
        const trailPts = [new THREE.Vector3(wx, wy - scale * 0.28, wz)];
        if (trailColor) {
          const tGeo = new THREE.BufferGeometry().setFromPoints(trailPts);
          const tMat = dashed
            ? new THREE.LineDashedMaterial({ color: trailColor, dashSize: 0.65, gapSize: 0.45, transparent: true, opacity: 0.82 })
            : new THREE.LineBasicMaterial({ color: trailColor, transparent: true, opacity: 0.52 });
          trailLine = new THREE.Line(tGeo, tMat);
          this.dynamicSpriteGroup.add(trailLine);
        }

        entry = {
          sprite,
          curPos: new THREE.Vector3(wx, wy, wz),
          targetPos: new THREE.Vector3(wx, wy, wz),
          trailLine,
          trailPts,
          dashed,
          type,
          bobPhase: Math.random() * Math.PI * 2,
        };
        this.movingSprites.set(key, entry);
      } else {
        entry.targetPos.set(wx, wy, wz);
      }
    };

    // Trade Convoys (sleeker scale so busy trade corridors look crisp instead of crowded!)
    for (const cv of ov.trade_convoys || []) {
      const extra = cv.is_bullion_settlement ? "bullion" : (cv.commodity || "");
      upsert(`convoy:${cv.id}`, cv.x, cv.y, "convoy", cv.seller_actor_id, 1.55, extra, 0xf2c649, false);
    }

    // Citizen Levies & Militias
    for (const lv of ov.levies || []) {
      upsert(`levy:${lv.id}`, lv.x, lv.y, "levy", lv.actor_id, 2.1, lv.gear_tier || "", 0xef4444, false);
      if (lv.status === "engaging" || lv.status === "sieging" || lv.status === "clashing") {
        const [wx, wz] = this.tileToWorld(lv.x, lv.y);
        const wy = Math.max(WATER_LEVEL + 0.3, this.sampleHeight(lv.x, lv.y)) + 1.0;
        this.spawnClashSpark(wx, wy, wz);
      }
    }

    // Supply Trains
    for (const st of ov.supply_trains || []) {
      upsert(`supply:${st.id}`, st.x, st.y, "supply", st.actor_id, 1.4, "", null, false);
    }

    // Wilderness Scouts
    for (const sp of ov.scouts || []) {
      upsert(`scout:${sp.id}`, sp.x, sp.y, "scout", sp.actor_id, 1.65, "", 0xf5d07a, true);
    }

    // Pioneer Convoys
    for (const pc of ov.pioneer_convoys || []) {
      upsert(`pioneer:${pc.id}`, pc.x, pc.y, "pioneer", pc.actor_id, 1.9, "", 0xa7f3d0, true);
    }

    // Overland Diplomatic Couriers (prefer overview.couriers if present, fallback to world.couriers)
    const couriers = collectOverlandCouriers(ov, world);
    for (const cr of couriers) {
      upsert(`courier:${cr.id}`, cr.x, cr.y, "courier", cr.senderActorId, 1.6, "", 0xffd56b, true);
    }

    // Multi-animal herds are rendered richly by livingLayer (skip legacy single dot)

    // Prune departed entities
    for (const [key, entry] of this.movingSprites.entries()) {
      if (!activeKeys.has(key)) {
        this.dynamicSpriteGroup.remove(entry.sprite);
        entry.sprite.material.dispose();
        if (entry.trailLine) {
          this.dynamicSpriteGroup.remove(entry.trailLine);
          entry.trailLine.geometry.dispose();
          entry.trailLine.material.dispose();
        }
        this.movingSprites.delete(key);
      }
    }
  }

  // Launch a brief luminous parabolic 3D Order Arc from a capital to a target tile
  launchOrderArc(fromTx, fromTy, toTx, toTy, colorHex = "#6cfaff") {
    const [x0, z0] = this.tileToWorld(fromTx, fromTy);
    const [x1, z1] = this.tileToWorld(toTx, toTy);
    const y0 = Math.max(WATER_LEVEL + 0.5, this.sampleHeight(fromTx, fromTy)) + 2.2;
    const y1 = Math.max(WATER_LEVEL + 0.5, this.sampleHeight(toTx, toTy)) + 1.8;
    const dist = Math.hypot(x1 - x0, z1 - z0);
    if (dist < 1.5) return;

    const mid = new THREE.Vector3((x0 + x1) * 0.5, Math.max(y0, y1) + Math.min(18, 4.5 + dist * 0.28), (z0 + z1) * 0.5);
    const curve = new THREE.QuadraticBezierCurve3(
      new THREE.Vector3(x0, y0, z0),
      mid,
      new THREE.Vector3(x1, y1, z1)
    );

    const pts = curve.getPoints(28);
    const lineGeo = new THREE.BufferGeometry().setFromPoints(pts);
    const lineMat = new THREE.LineBasicMaterial({
      color: new THREE.Color(colorHex),
      transparent: true,
      opacity: 0.9,
    });
    const line = new THREE.Line(lineGeo, lineMat);

    const headGeo = new THREE.SphereGeometry(0.42, 8, 8);
    const headMat = new THREE.MeshBasicMaterial({ color: new THREE.Color(colorHex), transparent: true, opacity: 1 });
    const head = new THREE.Mesh(headGeo, headMat);
    head.position.set(x0, y0, z0);

    this.fxGroup.add(line, head);
    this.orderArcs.push({ line, head, curve, age: 0, duration: 2.9 });
  }

  spawnClashSpark(wx, wy, wz) {
    if (this.clashSparks.length > 14) return;
    const count = 12;
    const positions = new Float32Array(count * 3);
    const velocities = [];
    for (let i = 0; i < count; i++) {
      positions[i * 3] = wx;
      positions[i * 3 + 1] = wy;
      positions[i * 3 + 2] = wz;
      const ang = Math.random() * Math.PI * 2;
      const spd = 1.2 + Math.random() * 2.4;
      velocities.push([Math.cos(ang) * spd, 1.5 + Math.random() * 2.5, Math.sin(ang) * spd]);
    }
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
    const mat = new THREE.PointsMaterial({
      color: 0xffa834,
      size: 0.65,
      transparent: true,
      opacity: 0.95,
      blending: THREE.AdditiveBlending,
      depthWrite: false,
    });
    const points = new THREE.Points(geo, mat);
    this.fxGroup.add(points);
    this.clashSparks.push({ points, velocities, age: 0, duration: 0.95 });
  }

  setSeason(rawSeason) {
    this.currentSeasonKey = normalizeSeason(rawSeason);
  }

  focusTile(tx, ty, distance = 36, elevation = 0.64, azimuthOffset = null) {
    const [wx, wz] = this.tileToWorld(tx, ty);
    const wy = Math.max(WATER_LEVEL + 0.5, this.sampleHeight(tx, ty));
    this.cam.goalTarget.set(wx, wy, wz);
    this.cam.goalDistance = clamp(distance, 18, 128);
    this.cam.goalElevation = clamp(elevation, 0.42, 1.15);
    if (azimuthOffset != null) {
      this.cam.goalAzimuth = azimuthOffset;
    }
  }

  projectToScreen(wx, wy, wz) {
    const W = window.innerWidth;
    const H = window.innerHeight;
    if (this.splitView.active) {
      const halfW = W * 0.5;
      const vL = new THREE.Vector3(wx, wy, wz);
      vL.project(this.splitCamLeft);
      const inLeft = vL.z <= 1 && vL.x >= -0.96 && vL.x <= 0.96 && vL.y >= -0.96 && vL.y <= 0.96;
      const vR = new THREE.Vector3(wx, wy, wz);
      vR.project(this.splitCamRight);
      const inRight = vR.z <= 1 && vR.x >= -0.96 && vR.x <= 0.96 && vR.y >= -0.96 && vR.y <= 0.96;
      if (inLeft && (!inRight || Math.abs(vL.x) <= Math.abs(vR.x))) {
        return { x: (vL.x * 0.5 + 0.5) * halfW, y: (-vL.y * 0.5 + 0.5) * H, ndcZ: vL.z };
      }
      if (inRight) {
        return { x: halfW + (vR.x * 0.5 + 0.5) * halfW, y: (-vR.y * 0.5 + 0.5) * H, ndcZ: vR.z };
      }
      return null;
    }
    const v = new THREE.Vector3(wx, wy, wz);
    v.project(this.camera);
    if (v.z > 1) return null;
    const sx = (v.x * 0.5 + 0.5) * W;
    const sy = (-v.y * 0.5 + 0.5) * H;
    return { x: sx, y: sy, ndcZ: v.z };
  }

  // Compute the 4 corners of the current 3D viewport intersected with the ground plane (in tile coords)
  getGroundFrustumCorners() {
    const ndcCorners = [
      new THREE.Vector2(-1, -1),
      new THREE.Vector2(1, -1),
      new THREE.Vector2(1, 1),
      new THREE.Vector2(-1, 1),
    ];
    const out = [];
    const hit = new THREE.Vector3();
    for (const ndc of ndcCorners) {
      this.raycaster.setFromCamera(ndc, this.camera);
      if (this.raycaster.ray.intersectPlane(this.groundPlane, hit)) {
        out.push(this.worldToTile(hit.x, hit.z));
      }
    }
    return out;
  }

  _clearGroup(group) {
    while (group.children.length > 0) {
      const child = group.children[group.children.length - 1];
      group.remove(child);
      if (child.geometry) child.geometry.dispose();
      if (child.material) {
        if (Array.isArray(child.material)) child.material.forEach((m) => m.dispose());
        else child.material.dispose();
      }
    }
  }

  update(dt, elapsed) {
    // 1. Smoothly lerp seasonal lighting & 24-tick Day / Golden-Hour / Twilight cycle!
    const preset = SEASON_PRESETS[this.currentSeasonKey] || SEASON_PRESETS.dry;
    const dl = computeDaylightPhase(state.world?.tick ?? state.overview?.tick ?? 6);
    const lightLerp = Math.min(1, dt * 1.4);
    const targetSky = preset.sky.clone().multiply(dl.tint).lerp(preset.sky, 0.35);
    const targetFog = preset.fog.clone().multiply(dl.tint).lerp(preset.fog, 0.4);
    const targetSunCol = preset.sunColor.clone().multiply(dl.tint).lerp(preset.sunColor, 0.25);

    this.scene.background.lerp(targetSky, lightLerp);
    this.scene.fog.color.lerp(targetFog, lightLerp);
    this.scene.fog.density = lerp(this.scene.fog.density, preset.fogDensity, lightLerp);
    this.sunLight.color.lerp(targetSunCol, lightLerp);
    this.sunLight.intensity = lerp(this.sunLight.intensity, preset.sunIntensity * dl.sunMult, lightLerp);
    const sunGoal = preset.sunPos.clone();
    sunGoal.x += dl.sunAzShift * 26;
    this.sunLight.position.lerp(sunGoal, lightLerp * 0.5);
    this.hemiLight.color.lerp(preset.hemiSky, lightLerp);
    this.hemiLight.groundColor.lerp(preset.hemiGround, lightLerp);
    this.hemiLight.intensity = lerp(this.hemiLight.intensity, preset.hemiIntensity * dl.ambMult, lightLerp);
    this.rimLight.color.lerp(preset.rimColor, lightLerp);
    this.rimLight.intensity = lerp(this.rimLight.intensity, preset.rimIntensity * (0.9 + dl.glow * 0.45), lightLerp);
    this.waterMat.color.lerp(preset.waterColor, lightLerp);
    livingLayer.setDayGlow(dl.glow);

    // 2. Animate water shimmer & drifting cloud shadows
    this.waterTex.offset.x = (elapsed * 0.018) % 1;
    this.waterTex.offset.y = (elapsed * 0.011) % 1;
    this.cloudTex.offset.x = (elapsed * 0.0085) % 1;
    this.cloudTex.offset.y = (elapsed * 0.0052) % 1;
    if (this.epistemicFogMesh && this.epistemicFogMesh.visible) {
      this.epistemicFogMesh.material.opacity = 0.91 + Math.sin(elapsed * 0.85) * 0.025;
    }

    // 3. Animate seasonal weather particles
    this.weatherMat.color.lerp(preset.particleColor, lightLerp);
    this.weatherMat.opacity = lerp(this.weatherMat.opacity, preset.particleOpacity, lightLerp);
    const wPos = this.weatherPoints.geometry.attributes.position;
    const [dx, dy, dz] = preset.particleDrift;
    const halfBound = WORLD_SIZE * 0.58;
    for (let i = 0; i < wPos.count; i++) {
      let px = wPos.getX(i) + dx * dt + Math.sin(elapsed * 0.7 + i) * 0.015;
      let py = wPos.getY(i) + dy * dt;
      let pz = wPos.getZ(i) + dz * dt;
      if (px > halfBound) px = -halfBound;
      if (px < -halfBound) px = halfBound;
      if (pz > halfBound) pz = -halfBound;
      if (pz < -halfBound) pz = halfBound;
      if (py < 1.2) py = 22;
      if (py > 24) py = 2.0;
      wPos.setXYZ(i, px, py, pz);
    }
    wPos.needsUpdate = true;

    // 4. Smooth 60fps interpolation of moving entities + trail update
    const moveLerp = 1 - Math.exp(-dt * 4.5);
    for (const entry of this.movingSprites.values()) {
      entry.curPos.lerp(entry.targetPos, moveLerp);
      const bob = Math.sin(elapsed * 4.2 + entry.bobPhase) * 0.08;
      entry.sprite.position.set(entry.curPos.x, entry.curPos.y + bob, entry.curPos.z);

      if (entry.trailLine) {
        const last = entry.trailPts[entry.trailPts.length - 1];
        if (!last || last.distanceToSquared(entry.curPos) > 0.35) {
          entry.trailPts.push(new THREE.Vector3(entry.curPos.x, entry.curPos.y - 0.5, entry.curPos.z));
          if (entry.trailPts.length > 14) entry.trailPts.shift();
          entry.trailLine.geometry.dispose();
          entry.trailLine.geometry = new THREE.BufferGeometry().setFromPoints(entry.trailPts);
          if (entry.dashed) entry.trailLine.computeLineDistances();
        }
      }
    }

    // 5. Animate Power Grid pulses & brownout flicker
    for (const pp of this.powerPulses) {
      pp.phase = (pp.phase + dt * pp.speed) % 1;
      const t = pp.phase;
      const px = lerp(pp.p0.x, pp.p1.x, t);
      const pz = lerp(pp.p0.z, pp.p1.z, t);
      const py = lerp(pp.p0.y, pp.p1.y, t) + Math.sin(t * Math.PI) * 0.75;
      pp.mesh.position.set(px, py, pz);

      if (pp.isBrownout) {
        const flick = Math.sin(elapsed * 26 + pp.phase * 10) > -0.25 ? 0.85 : 0.18;
        pp.line.material.opacity = flick;
        pp.mesh.visible = flick > 0.3;
      }
    }

    // 6. Animate Siege Rings pulsing
    for (const sr of this.siegeRings) {
      const pulse = 1 + Math.sin(elapsed * 4.8) * 0.14;
      sr.ring.scale.set(pulse, pulse, 1);
      sr.ring.material.opacity = 0.55 + Math.sin(elapsed * 4.8) * 0.32;
    }

    // 7. Animate 3D Order Arcs
    for (let i = this.orderArcs.length - 1; i >= 0; i--) {
      const arc = this.orderArcs[i];
      arc.age += dt;
      const u = clamp(arc.age / arc.duration, 0, 1);
      if (u >= 1) {
        this.fxGroup.remove(arc.line, arc.head);
        arc.line.geometry.dispose();
        arc.line.material.dispose();
        arc.head.geometry.dispose();
        arc.head.material.dispose();
        this.orderArcs.splice(i, 1);
      } else {
        const headT = Math.min(1, u * 1.45);
        arc.head.position.copy(arc.curve.getPoint(headT));
        const fade = u < 0.7 ? 1 : (1 - u) / 0.3;
        arc.line.material.opacity = 0.85 * fade;
        arc.head.material.opacity = fade;
      }
    }

    // 8. Animate Clash Sparks
    for (let i = this.clashSparks.length - 1; i >= 0; i--) {
      const cs = this.clashSparks[i];
      cs.age += dt;
      const u = cs.age / cs.duration;
      if (u >= 1) {
        this.fxGroup.remove(cs.points);
        cs.points.geometry.dispose();
        cs.points.material.dispose();
        this.clashSparks.splice(i, 1);
      } else {
        const arr = cs.points.geometry.attributes.position;
        for (let k = 0; k < arr.count; k++) {
          const v = cs.velocities[k];
          arr.setXYZ(
            k,
            arr.getX(k) + v[0] * dt,
            arr.getY(k) + (v[1] - 4.8 * cs.age) * dt,
            arr.getZ(k) + v[2] * dt
          );
        }
        arr.needsUpdate = true;
        cs.points.material.opacity = 1 - u;
      }
    }

    // 9. Spring-Damped 3D Camera + subtle orbital parallax breathing
    const damp = 1 - Math.exp(-dt * 3.1);
    this.cam.target.lerp(this.cam.goalTarget, damp);
    this.cam.distance = lerp(this.cam.distance, this.cam.goalDistance, damp);
    this.cam.azimuth = lerp(this.cam.azimuth, this.cam.goalAzimuth, damp * 0.85);
    this.cam.elevation = lerp(this.cam.elevation, this.cam.goalElevation, damp);

    this.cam.breathPhase += dt * 0.22;
    const breathAz = this.cam.userDragging ? 0 : Math.sin(this.cam.breathPhase) * 0.065;
    const az = this.cam.azimuth + breathAz;
    const el = this.cam.elevation;
    const dist = this.cam.distance;

    const horiz = Math.cos(el) * dist;
    const camX = this.cam.target.x + Math.sin(az) * horiz;
    const camY = this.cam.target.y + Math.sin(el) * dist;
    const camZ = this.cam.target.z + Math.cos(az) * horiz;

    this.camera.position.set(camX, camY, camZ);
    this.camera.lookAt(this.cam.target);

    const W = window.innerWidth;
    const H = window.innerHeight;
    if (this.splitView.active) {
      const sDamp = 1 - Math.exp(-dt * 3.2);
      this.splitView.leftTarget.lerp(this.splitView.leftGoal, sDamp);
      this.splitView.rightTarget.lerp(this.splitView.rightGoal, sDamp);
      const sDist = this.splitView.dist;
      const sEl = this.splitView.elev;
      const sHoriz = Math.cos(sEl) * sDist;
      const azL = Math.PI * 0.25 + Math.sin(this.cam.breathPhase) * 0.08;
      const azR = Math.PI * 0.25 - Math.sin(this.cam.breathPhase + 1.1) * 0.08;

      this.splitCamLeft.position.set(
        this.splitView.leftTarget.x + Math.sin(azL) * sHoriz,
        this.splitView.leftTarget.y + Math.sin(sEl) * sDist,
        this.splitView.leftTarget.z + Math.cos(azL) * sHoriz
      );
      this.splitCamLeft.lookAt(this.splitView.leftTarget);

      this.splitCamRight.position.set(
        this.splitView.rightTarget.x + Math.sin(azR) * sHoriz,
        this.splitView.rightTarget.y + Math.sin(sEl) * sDist,
        this.splitView.rightTarget.z + Math.cos(azR) * sHoriz
      );
      this.splitCamRight.lookAt(this.splitView.rightTarget);
    }

    if (this.isPostFXActive()) {
      try {
        const rtW = this.postTarget.width;
        const rtH = this.postTarget.height;
        if (this.splitView.active) {
          const halfRtW = Math.floor(rtW / 2);
          this.postTarget.scissorTest = true;
          this.postTarget.viewport.set(0, 0, halfRtW, rtH);
          this.postTarget.scissor.set(0, 0, halfRtW, rtH);
          this.renderer.setRenderTarget(this.postTarget);
          this.renderer.clear();
          this.renderer.render(this.scene, this.splitCamLeft);

          const prevAutoClear = this.renderer.autoClear;
          this.renderer.autoClear = false;
          this.postTarget.viewport.set(halfRtW, 0, rtW - halfRtW, rtH);
          this.postTarget.scissor.set(halfRtW, 0, rtW - halfRtW, rtH);
          this.renderer.setRenderTarget(this.postTarget);
          this.renderer.clearDepth();
          this.renderer.render(this.scene, this.splitCamRight);
          this.renderer.autoClear = prevAutoClear;
          this.postTarget.scissorTest = false;
        } else {
          this.postTarget.scissorTest = false;
          this.postTarget.viewport.set(0, 0, rtW, rtH);
          this.postTarget.scissor.set(0, 0, rtW, rtH);
          this.renderer.setRenderTarget(this.postTarget);
          this.renderer.clear();
          this.renderer.render(this.scene, this.camera);
        }

        this.renderer.setRenderTarget(null);
        this.renderer.setScissorTest(false);
        this.renderer.setViewport(0, 0, W, H);
        this.postMaterial.uniforms.tDiffuse.value = this.postTarget.texture;
        this.postMaterial.uniforms.uResolution.value.set(rtW, rtH);
        this.renderer.render(this.postScene, this.postCamera);
        return;
      } catch (err) {
        console.warn("WebGL Post-FX pass failed; disabling post-FX and falling back to direct render:", err);
        this.renderer.autoClear = true;
        this.renderer.setRenderTarget(null);
        this.postFXReady = false;
        this.syncPostFXBodyClass();
      }
    }

    if (this.splitView.active) {
      const halfW = Math.floor(W / 2);
      this.renderer.setScissorTest(true);

      this.renderer.setViewport(0, 0, halfW, H);
      this.renderer.setScissor(0, 0, halfW, H);
      this.renderer.render(this.scene, this.splitCamLeft);

      this.renderer.setViewport(halfW, 0, W - halfW, H);
      this.renderer.setScissor(halfW, 0, W - halfW, H);
      this.renderer.render(this.scene, this.splitCamRight);

      this.renderer.setScissorTest(false);
    } else {
      this.renderer.setScissorTest(false);
      this.renderer.setViewport(0, 0, W, H);
      this.renderer.render(this.scene, this.camera);
    }
  }
}

// ---------------------------------------------------------------------------
// 3. Domain Data Collectors (Sieges, Couriers, Splits, Citizens)
// ---------------------------------------------------------------------------
function collectActiveSieges(ov, conflict) {
  const out = [];
  const rawSieges = (ov && Array.isArray(ov.active_sieges) ? ov.active_sieges : null)
    || (conflict && Array.isArray(conflict.active_sieges) ? conflict.active_sieges : null)
    || (state.world && Array.isArray(state.world.active_sieges) ? state.world.active_sieges : null)
    || [];

  for (const sg of rawSieges) {
    const sett = sg.region_id != null ? state.settlementMap.get(normId(sg.region_id)) : null;
    const x = sg.x ?? sett?.x ?? 128;
    const y = sg.y ?? sett?.y ?? 128;
    const pctFromTicks = (sg.ticks != null && sg.required_ticks)
      ? Math.round((Number(sg.ticks) / Math.max(1, Number(sg.required_ticks))) * 100)
      : null;
    const levyMatch = (ov?.levies || []).find((l) => normId(l.id) === normId(sg.levy_id));
    out.push({
      regionId: normId(sg.region_id),
      name: sg.region_name || sg.settlement_name || sett?.name || "Frontier Hold",
      x,
      y,
      attackerActorId: normId(sg.attacker_actor_id ?? sg.attacker_id),
      attackerName: sg.attacker_name || null,
      defenderActorId: normId(sg.defender_actor_id ?? sg.defender_id ?? sett?.controller_actor),
      defenderName: sg.defender_name || null,
      progressPct: clamp(Number(pctFromTicks ?? sg.progress_pct ?? sg.progress ?? 42), 5, 100),
      ticks: sg.ticks ?? null,
      requiredTicks: sg.required_ticks ?? null,
      troopsAttacker: sg.attacker_troops ?? levyMatch?.member_count ?? sg.troops ?? 0,
      troopsDefender: sg.defender_troops ?? sett?.pop_total ?? 0,
      gearTier: sg.gear_tier || levyMatch?.gear_tier || "iron",
      levyName: levyMatch?.name || null,
    });
  }

  // Also synthesize live siege rings when active levies are sieging/engaging near an enemy city
  const levies = (conflict && conflict.levies) || (ov && ov.levies) || [];
  for (const lv of levies) {
    if (lv.status === "demobilized") continue;
    const st = String(lv.status || "").toLowerCase();
    const tgtSett = lv.target_region_id != null ? state.settlementMap.get(normId(lv.target_region_id)) : null;
    const nearTarget = tgtSett && Math.hypot((lv.x || 0) - tgtSett.x, (lv.y || 0) - tgtSett.y) < 18;
    if (st === "sieging" || st === "engaging" || nearTarget) {
      const targetRid = normId(lv.target_region_id);
      if (out.some((s) => s.regionId && s.regionId === targetRid)) continue;
      out.push({
        regionId: targetRid,
        name: lv.target_region_name || tgtSett?.name || "Contested Front",
        x: tgtSett ? tgtSett.x : lv.x,
        y: tgtSett ? tgtSett.y : lv.y,
        attackerActorId: normId(lv.actor_id),
        defenderActorId: normId(tgtSett?.controller_actor),
        progressPct: st === "sieging" ? 64 : 38,
        troopsAttacker: lv.member_count || 0,
        troopsDefender: tgtSett?.pop_total || 0,
        gearTier: lv.gear_label || lv.gear_tier || "militia",
        levyName: lv.name,
      });
    }
  }
  return out;
}

function collectOverlandCouriers(ov, world) {
  const out = [];
  if (ov && Array.isArray(ov.couriers) && ov.couriers.length > 0) {
    for (const c of ov.couriers) {
      const prog = clamp(Number(c.progress ?? 0.5), 0, 1);
      const hasEndpoints = c.from_x != null && c.from_y != null && c.to_x != null && c.to_y != null;
      const x = c.x ?? (hasEndpoints ? lerp(Number(c.from_x), Number(c.to_x), prog) : 128);
      const y = c.y ?? (hasEndpoints ? lerp(Number(c.from_y), Number(c.to_y), prog) : 128);
      out.push({
        id: normId(c.id),
        x,
        y,
        fromX: c.from_x ?? null,
        fromY: c.from_y ?? null,
        toX: c.to_x ?? null,
        toY: c.to_y ?? null,
        senderActorId: normId(c.sender_actor_id ?? c.true_sender),
        receiverActorId: normId(c.recipient_actor_id ?? c.receiver_actor_id ?? c.intended_recipient),
        senderName: c.sender_name || null,
        receiverName: c.recipient_name || null,
        subject: c.subject || "Sealed Dispatch",
        body: c.body || "",
      });
    }
    return out;
  }

  // Fallback: map world.couriers EntityLocation onto 256×256 settlement anchors
  for (const c of (world && world.couriers) || []) {
    if (c.active === false) continue;
    const loc = c.location || {};
    let x = 128;
    let y = 128;
    if (loc.kind === "on_route") {
      const a = state.settlementMap.get(normId(loc.from));
      const b = state.settlementMap.get(normId(loc.to));
      const frac = clamp((loc.progress || 0) / Math.max(1, loc.total || 1), 0, 1);
      if (a && b) {
        x = lerp(a.x, b.x, frac);
        y = lerp(a.y, b.y, frac);
      } else if (a) {
        x = a.x; y = a.y;
      }
    } else if (loc.region_id != null) {
      const s = state.settlementMap.get(normId(loc.region_id));
      if (s) { x = s.x; y = s.y; }
    }
    const payload = c.payload || {};
    out.push({
      id: normId(c.id),
      x,
      y,
      senderActorId: normId(payload.true_sender ?? payload.claimed_sender),
      receiverActorId: normId(payload.intended_recipient),
      subject: payload.subject || "Diplomatic Dispatch",
      body: payload.body || "",
    });
  }
  return out;
}

// ---------------------------------------------------------------------------
// 4. Adaptive AI Camera Director (Priority Queue + 5 Modes)
// ---------------------------------------------------------------------------
class CameraDirector {
  constructor() {
    this.auto = true;
    this.forcedMode = "AUTO"; // AUTO | CRUISE | SPLIT | POV | CITIZEN
    this.mode = "CRUISE";     // CRUISE | BREAKING | SOVEREIGN_POV | SPLIT_SCREEN | CITIZEN_SPOTLIGHT
    this.modeUntilMs = 0;
    this.cruiseCursor = 0;
    this.lastSplitMs = 0;
    this.lastCitizenMs = 0;
    this.lastPovMs = 0;
    this.p0Queue = []; // { priority, title, kicker, tone, tx, ty, sfx, bubble }
    this.currentCaption = "Sweeping the Silt & Seal basin…";
    this.activeActorId = null;
    this.activeCitizenData = null;
    this.activeSplitData = null;
    this.activeBreakingEvent = null;
  }

  setAuto(val) {
    this.auto = Boolean(val);
    const btn = $("btn-director");
    if (btn) {
      btn.textContent = this.auto ? "🎬 DIRECTOR: AUTO" : "🎬 DIRECTOR: MANUAL";
      btn.classList.toggle("active", this.auto);
    }
  }

  cycleForcedMode() {
    const idx = (DIRECTOR_MODES.indexOf(this.forcedMode) + 1) % DIRECTOR_MODES.length;
    this.forcedMode = DIRECTOR_MODES[idx];
    const btn = $("btn-mode");
    if (btn) {
      btn.textContent = `📐 MODE: ${this.forcedMode}`;
      btn.classList.toggle("active", this.forcedMode !== "AUTO");
    }
    this.modeUntilMs = 0;
    this.tick(performance.now(), true);
  }

  enqueueBreaking(item) {
    // Deduplicate identical headlines within queue
    if (this.p0Queue.some((q) => q.title === item.title)) return;
    this.p0Queue.push(item);
    if (this.p0Queue.length > 6) this.p0Queue.shift();
    if (item.tx != null && item.ty != null) {
      pushMinimapPing(item.tx, item.ty, item.tone === "tech" ? "#6cfaff" : "#ef4444");
    }
    // Interrupt cruise immediately on breaking P0 event
    if (this.auto && this.forcedMode === "AUTO" && this.mode === "CRUISE") {
      this.modeUntilMs = 0;
    }
  }

  triggerThinkingPov(actorId) {
    if (!this.auto || (this.forcedMode !== "AUTO" && this.forcedMode !== "POV")) return;
    const now = performance.now();
    if (this.mode === "BREAKING") return;
    if (now - this.lastPovMs < 18000 && this.mode !== "CRUISE") return;
    this._enterSovereignPov(normId(actorId), now);
  }

  tick(nowMs, forceImmediate = false) {
    if (!state.overview || !state.world) return;
    if (!this.auto && !forceImmediate) return;
    if (nowMs < this.modeUntilMs && !forceImmediate) return;

    // Handle explicit forced modes first
    if (this.forcedMode === "SPLIT") {
      this._enterSplitScreen(nowMs);
      return;
    }
    if (this.forcedMode === "POV") {
      const pick = this._pickSovereignForPov();
      if (pick) this._enterSovereignPov(pick, nowMs);
      else this._enterCruise(nowMs);
      return;
    }
    if (this.forcedMode === "CITIZEN") {
      this._enterCitizenSpotlight(nowMs);
      return;
    }
    if (this.forcedMode === "CRUISE") {
      this._enterCruise(nowMs);
      return;
    }

    // AUTO Mode Drama Priority Queue:
    // P0: BREAKING events
    if (this.p0Queue.length > 0) {
      const ev = this.p0Queue.shift();
      this._enterBreaking(ev, nowMs);
      return;
    }

    // Poll bias: find winning Twitch Poll category if real votes exist
    const pollWinner = getPollWinnerIndex();

    // P1: SOVEREIGN_POV when an AI sovereign is actively thinking
    const thinkingActor = this._findThinkingActor();
    const povCooldown = pollWinner === 3 ? 18000 : 28000;
    if (thinkingActor && nowMs - this.lastPovMs > povCooldown) {
      this._enterSovereignPov(normId(thinkingActor.id), nowMs);
      return;
    }

    // P2: SPLIT_SCREEN dramatic contrast every 42-55s
    const splitInterval = pollWinner === 0 ? 28000 : 44000;
    if (nowMs - this.lastSplitMs > splitInterval && this._canBuildSplit()) {
      this._enterSplitScreen(nowMs);
      return;
    }

    // P3: CITIZEN_SPOTLIGHT human-scale story every 38-52s
    const citInterval = pollWinner === 2 ? 22000 : 40000;
    if (nowMs - this.lastCitizenMs > citInterval && (state.overview.settlements || []).length > 0) {
      this._enterCitizenSpotlight(nowMs);
      return;
    }

    // Default: CRUISE scenic patrol
    this._enterCruise(nowMs, pollWinner);
  }

  _hideAllModeCards() {
    $("breaking-banner")?.classList.remove("visible");
    $("sovereign-pov")?.classList.remove("visible");
    $("split-screen")?.classList.remove("visible");
    $("citizen-spotlight")?.classList.remove("visible");
    stage.clearSplitView();
  }

  _setCaption(modeTag, tagClass, text) {
    const tagEl = $("dir-mode-tag");
    const txtEl = $("dir-caption-text");
    if (tagEl) {
      tagEl.textContent = modeTag;
      tagEl.className = `dir-mode-tag ${tagClass}`;
    }
    if (txtEl) txtEl.textContent = text;
    this.currentCaption = text;
  }

  _enterBreaking(ev, nowMs) {
    this._hideAllModeCards();
    this.mode = "BREAKING";
    this.modeUntilMs = nowMs + 10000;
    this.activeBreakingEvent = ev;

    const banner = $("breaking-banner");
    if (banner) {
      banner.className = `visible ${ev.tone ? `tone-${ev.tone}` : ""}`;
      $("breaking-tag").textContent = ev.tag || "BREAKING";
      $("breaking-kicker").textContent = ev.kicker || "BASIN FLASH BULLETIN";
      $("breaking-headline").textContent = ev.title;
    }
    this._setCaption("BREAKING", "breaking", ev.title);

    if (ev.tx != null && ev.ty != null) {
      stage.focusTile(ev.tx, ev.ty, 27, 0.58);
      if (ev.bubble) {
        addSpeechBubble(ev.tx, ev.ty, ev.bubble.speaker, ev.bubble.text, ev.bubble.kind || "siege", 9500);
      }
    }

    if (ev.sfx === "war") audio.playWarHorn();
    else if (ev.sfx === "tech") audio.playTechGong();
    else audio.playBreakingStinger();

    speakPlayByPlay(`${ev.tag || "Breaking"}: ${ev.title}`);
  }

  _findThinkingActor() {
    const actors = (state.world && state.world.actors) || [];
    return actors.find((a) => {
      const st = String(a.activity?.state || "").toLowerCase();
      return a.active && (st === "thinking" || st === "tool");
    });
  }

  _pickSovereignForPov() {
    const thinking = this._findThinkingActor();
    if (thinking) return normId(thinking.id);
    if (state.thoughts.length > 0) return normId(state.thoughts[0].actor_id);
    const active = ((state.world && state.world.actors) || []).find((a) => a.active);
    return active ? normId(active.id) : null;
  }

  _enterSovereignPov(actorIdStr, nowMs) {
    const actor = state.actorMap.get(actorIdStr);
    if (!actor) {
      this._enterCruise(nowMs);
      return;
    }
    this._hideAllModeCards();
    this.mode = "SOVEREIGN_POV";
    this.lastPovMs = nowMs;
    this.modeUntilMs = nowMs + 12500;
    this.activeActorId = actorIdStr;

    const cap = state.capitalByActor.get(actorIdStr);
    if (cap) {
      stage.focusTile(cap.x, cap.y, 33, 0.62);
    }

    renderSovereignPovCard(actor);
    $("sovereign-pov")?.classList.add("visible");
    this._setCaption("SOVEREIGN POV", "pov", `Inside the council of ${actor.name}`);
    audio.playFocusWhoosh();

    const latestThought = state.thoughts.find((t) => normId(t.actor_id) === actorIdStr);
    if (cap && latestThought) {
      addSpeechBubble(cap.x, cap.y, actor.name, shortText(latestThought.body, 88), "thought", 9000);
    }
  }

  _canBuildSplit() {
    return Boolean(buildSplitScreenScenario());
  }

  _enterSplitScreen(nowMs) {
    const scenario = buildSplitScreenScenario();
    if (!scenario) {
      this._enterCruise(nowMs);
      return;
    }
    this._hideAllModeCards();
    this.mode = "SPLIT_SCREEN";
    this.lastSplitMs = nowMs;
    this.modeUntilMs = nowMs + 14000;
    this.activeSplitData = scenario;

    renderSplitScreenCard(scenario);
    $("split-screen")?.classList.add("visible");
    this._setCaption("SPLIT-SCREEN", "split", scenario.caption);

    if (scenario.leftTarget && scenario.rightTarget) {
      stage.setSplitView(scenario.leftTarget, scenario.rightTarget);
    } else if (scenario.tx != null && scenario.ty != null) {
      stage.focusTile(scenario.tx, scenario.ty, 30, 0.6);
    }
    if (scenario.sfx === "war") audio.playWarHorn();
    else audio.playFocusWhoosh();
  }

  async _enterCitizenSpotlight(nowMs) {
    this._hideAllModeCards();
    this.mode = "CITIZEN_SPOTLIGHT";
    this.lastCitizenMs = nowMs;
    this.modeUntilMs = nowMs + 13500;

    // Pick a vibrant populated settlement
    const populated = (state.overview?.settlements || [])
      .filter((s) => !s.abandoned && (s.pop_total || 0) > 0)
      .sort((a, b) => (b.pop_total || 0) - (a.pop_total || 0));

    if (populated.length === 0) {
      this._enterCruise(nowMs);
      return;
    }
    const chosen = populated[Math.floor(Math.random() * Math.min(populated.length, 5))];
    stage.focusTile(chosen.x, chosen.y, 26, 0.56);
    this._setCaption("CITIZEN STORY", "citizen", `Human stories inside ${chosen.name}`);
    audio.playFocusWhoosh();

    const town = await fetchTownDetail(normId(chosen.region_id));
    if (this.mode !== "CITIZEN_SPOTLIGHT") return;
    if (!town || !Array.isArray(town.people) || town.people.length === 0) {
      this._enterCruise(nowMs);
      return;
    }

    // Select an interesting named citizen (prefer inventor, healer, high skill, or rich journal)
    const ranked = town.people.slice().sort((a, b) => {
      const score = (p) => {
        let sc = (p.journal?.length || 0) * 8 + (p.skill || 0) * 1.5;
        const t = `${p.emergent_title || ""} ${p.role || ""}`.toLowerCase();
        if (t.includes("master") || t.includes("inventor") || t.includes("sage") || t.includes("smith")) sc += 30;
        if (t.includes("healer") || t.includes("builder")) sc += 14;
        return sc;
      };
      return score(b) - score(a);
    });

    const person = ranked[Math.floor(Math.random() * Math.min(4, ranked.length))];
    state.activeSpotlightCitizen = {
      person,
      regionId: normId(chosen.region_id),
      regionName: town.region_name || chosen.name,
    };
    renderCitizenSpotlightCard(person, chosen, town);
    $("citizen-spotlight")?.classList.add("visible");

    const quote = extractCitizenQuote(person);
    addSpeechBubble(chosen.x, chosen.y, `${person.name} (${chosen.name})`, shortText(quote, 88), "citizen", 11000);
  }

  _enterCruise(nowMs, pollWinner = -1) {
    this._hideAllModeCards();
    this.mode = "CRUISE";
    this.modeUntilMs = nowMs + 11500;

    const pois = [];
    const ov = state.overview || {};

    // Active sieges & levies (boosted if pollWinner === 0)
    const sieges = collectActiveSieges(ov, state.conflict);
    for (const sg of sieges) {
      pois.push({
        tx: sg.x, ty: sg.y, dist: 24, elev: 0.56,
        caption: `Frontline watch: Siege at ${sg.name}`,
        weight: pollWinner === 0 ? 5 : 2,
        sfx: "war",
      });
    }
    for (const lv of (ov.levies || []).slice(0, 3)) {
      pois.push({
        tx: lv.x, ty: lv.y, dist: 26, elev: 0.58,
        caption: `Tracking ${lv.name} (${lv.member_count} militia · ${lv.status})`,
        weight: pollWinner === 0 ? 4 : 1,
      });
    }

    // Trade convoys & power grids (boosted if pollWinner === 1)
    for (const cv of (ov.trade_convoys || []).slice(0, 3)) {
      pois.push({
        tx: cv.x, ty: cv.y, dist: 24, elev: 0.56,
        caption: `Trade corridor: ${cv.qty} ${cv.commodity_label || cv.commodity} convoy`,
        weight: pollWinner === 1 ? 4 : 2,
        sfx: "trade",
      });
    }
    for (const sp of (ov.scouts || []).slice(0, 3)) {
      pois.push({
        tx: sp.x, ty: sp.y, dist: 25, elev: 0.58,
        caption: `Frontier scout expedition charting the basin (${sp.discoveries || 0} finds)`,
        weight: 2,
      });
    }
    for (const pg of (state.tech?.power_grids || []).slice(0, 2)) {
      const brown = Boolean(pg.brownout || (pg.generated_watts > 0 && pg.consumed_watts > pg.generated_watts));
      pois.push({
        tx: pg.x, ty: pg.y, dist: 24, elev: 0.56,
        caption: brown ? `⚠ Power brownout in ${pg.region_name}!` : `⚡ Electric grid humming across ${pg.region_name} (${pg.generated_watts}W)`,
        weight: pollWinner === 1 ? 4 : 2,
        sfx: brown ? "brownout" : "dynamo",
        bubble: brown ? { speaker: "GRID ALERT", text: `Brownout! ${pg.consumed_watts}W load vs ${pg.generated_watts}W gen`, kind: "brownout" } : null,
      });
    }

    // Active settlements / capitals — tight lush tabletop diorama framing!
    const liveSettlements = (ov.settlements || []).filter((x) => !x.abandoned);
    for (const s of liveSettlements.slice(0, 6)) {
      pois.push({
        tx: s.x, ty: s.y, dist: 25, elev: 0.56,
        caption: `${s.name} · ${s.controller_name || "Independent"} (${s.pop_total || 0} pop)`,
        weight: s.controller_actor ? 3 : 1,
      });
    }

    // Pioneer frontiers & deep seams
    for (const pc of (ov.pioneer_convoys || []).slice(0, 2)) {
      pois.push({
        tx: pc.x, ty: pc.y, dist: 25, elev: 0.56,
        caption: `Pioneer wagon bound for ${pc.target_name || "the frontier"} (${pc.settlers} settlers)`,
        weight: 2,
      });
    }

    // Only include a wide continental overview beat in denser multi-city worlds
    if (liveSettlements.length >= 6) {
      pois.push({
        tx: 128, ty: 128, dist: 62, elev: 0.68,
        caption: `Wide continental sweep · Season: ${SEASON_PRESETS[stage.currentSeasonKey]?.label || "DRY"}`,
        weight: 1,
      });
    }

    // On initial launch (cursor === 0), always land cleanly on a bustling capital city!
    let pick = null;
    if (this.cruiseCursor === 0) {
      const capFirst = liveSettlements.find((s) => s.controller_actor) || liveSettlements[0];
      if (capFirst) {
        pick = {
          tx: capFirst.x, ty: capFirst.y, dist: 27, elev: 0.58,
          caption: `${capFirst.name} · ${capFirst.controller_name || "Independent"} (${capFirst.pop_total || 0} pop)`,
        };
      }
    }
    if (!pick) {
      const weighted = [];
      for (const p of pois) {
        for (let k = 0; k < (p.weight || 1); k++) weighted.push(p);
      }
      pick = weighted[this.cruiseCursor % weighted.length];
    }
    this.cruiseCursor++;

    if (pick) {
      const nextAz = Math.PI * 0.25 + ((this.cruiseCursor % 4) - 1.5) * 0.16;
      stage.focusTile(pick.tx, pick.ty, pick.dist, pick.elev, nextAz);
      this._setCaption("CRUISE", "", pick.caption);
      if (pick.bubble) {
        addSpeechBubble(pick.tx, pick.ty, pick.bubble.speaker, pick.bubble.text, pick.bubble.kind, 8000);
      }
      if (pick.sfx === "dynamo") audio.playDynamoHum(false);
      else if (pick.sfx === "brownout") audio.playDynamoHum(true);
      else if (pick.sfx === "trade") audio.playTradeBell();
    }
  }
}

const stage = new BroadcastStage3D($("stage-canvas"));
const livingLayer = new LivingWorldLayer(stage);
const director = new CameraDirector();

// ---------------------------------------------------------------------------
// 5. Split-Screen, POV, Citizen, Leaderboard & Chyron UI Renderers
// ---------------------------------------------------------------------------
function renderSovereignPovCard(actor) {
  const aid = normId(actor.id);
  const her = getFactionHeraldry(actor);
  const portraitUrl = getPortraitDataUrl({
    id: actor.id,
    name: actor.name,
    role: "sovereign",
    actorId: actor.id,
    actorKind: actor.actor_kind,
    factionColor: her.primary,
    factionSecondary: her.secondary,
    fallen: !actor.active,
  });

  $("pov-portrait").src = portraitUrl;
  $("pov-crest").src = her.crestDataUrl;
  $("pov-name").textContent = actor.name;

  const act = actor.activity || {};
  const st = String(act.state || "watching").toUpperCase();
  const stepStr = act.step != null && act.max_steps != null ? ` · STEP ${act.step}/${act.max_steps}` : "";
  $("pov-eyebrow-text").textContent = `SOVEREIGN POV · ${st}${stepStr}`;

  const cur = actor.currency || {};
  const modelName = act.model || "autonomous";
  const badges = [
    `<span class="pov-chip model">⚡ ${esc(modelName)}</span>`,
    `<span class="pov-chip coin">🪙 ${fmtCompact(cur.treasury_coin ?? 0)} ${esc(cur.code || "COIN")}</span>`,
    `<span class="pov-chip">FX ${(cur.fx_vs_salvage ?? 1).toFixed(2)}</span>`,
    `<span class="pov-chip">🏛 ${actor.region_count ?? 0} cities</span>`,
  ];
  $("pov-badges").innerHTML = badges.join("");

  const latestThought = state.thoughts.find((t) => normId(t.actor_id) === aid);
  $("pov-thought").textContent = latestThought
    ? `“${shortText(latestThought.body, 280)}”`
    : act.detail
      ? `Current focus: ${act.detail}`
      : "Weighing frontier dispatches, reserves, and treaties in private council…";

  const latestPolicy = (actor.policies || [])[0];
  const latestTrace = (state.world?.policy_traces || []).find((tr) => normId(tr.actor_id) === aid);
  const pulseText = latestTrace
    ? `Active Order: ${latestTrace.rule_name} → ${latestTrace.entity_name} (${latestTrace.outcome})`
    : latestPolicy
      ? `Standing Policy: ${latestPolicy.name} (priority ${latestPolicy.priority})`
      : `Realm Status: ${String(actor.realm_status || "stable").toUpperCase()}`;
  $("pov-order-pulse").textContent = pulseText;
}

function buildSplitScreenScenario() {
  const ov = state.overview || {};
  const world = state.world || {};

  // 1. Conflict Split: Active Siege or Border Dispute
  const sieges = collectActiveSieges(ov, state.conflict);
  if (sieges.length > 0) {
    const sg = sieges[0];
    const att = state.actorMap.get(sg.attackerActorId);
    const def = state.actorMap.get(sg.defenderActorId);
    const attHer = getFactionHeraldry(att || sg.attackerActorId);
    const defHer = getFactionHeraldry(def || sg.defenderActorId);
    const defReg = state.regionMap.get(sg.regionId);
    const defIdeo = (state.conflict?.ideologies || []).find((i) => normId(i.region_id) === sg.regionId);

    const attCap = state.capitalByActor.get(sg.attackerActorId);
    return {
      headerLeft: "⚔ CONFLICT SPLIT · ACTIVE SIEGE",
      headerRight: sg.name.toUpperCase(),
      vsLabel: "VS",
      caption: `Split-Screen Siege: ${att?.name || "Attacker"} vs ${def?.name || "Defenders"} at ${sg.name}`,
      tx: sg.x,
      ty: sg.y,
      leftTarget: attCap ? { tx: attCap.x, ty: attCap.y, label: `${attCap.name} (${att?.name || "ATTACKER"})` } : { tx: sg.x, ty: sg.y, label: sg.name },
      rightTarget: { tx: sg.x, ty: sg.y, label: `${sg.name} (UNDER SIEGE)` },
      sfx: "war",
      left: {
        img: attHer.crestDataUrl,
        tag: "ATTACKER",
        tagClass: "attack",
        title: att?.name || "Besieging Force",
        body: sg.levyName
          ? `${sg.levyName} is pressing the assault on ${sg.name} with ${sg.gearTier} arms.`
          : `Assaulting ${sg.name} (${sg.progressPct}% siege progress).`,
        stats: [
          `⚔ ${sg.troopsAttacker || "?"} Troops`,
          `🛡 Gear: ${sg.gearTier}`,
          `🪙 ${fmtCompact(att?.currency?.treasury_coin ?? 0)}`,
        ],
      },
      right: {
        img: defHer.crestDataUrl,
        tag: "DEFENDER",
        tagClass: "defend",
        title: def?.name || sg.name,
        body: `Holding ${sg.name} behind elevated walls against the encirclement.`,
        stats: [
          `👥 ${sg.troopsDefender} Garrison/Pop`,
          `⛰ Elev Bonus: +${Math.round(stage.sampleHeight(sg.x, sg.y) * 4)}%`,
          `🔥 Tension: ${defIdeo ? Math.round(defIdeo.tension_score * 100) : Math.round((defReg?.pop_militancy || 0.2) * 100)}%`,
        ],
      },
    };
  }

  // 2. Border Dispute Conflict Split
  if ((ov.border_disputes || []).length > 0) {
    const bd = ov.border_disputes[0];
    const a = state.actorMap.get(normId(bd.actor_a));
    const b = state.actorMap.get(normId(bd.actor_b));
    const herA = getFactionHeraldry(a || bd.actor_a, null, bd.actor_a_name);
    const herB = getFactionHeraldry(b || bd.actor_b, null, bd.actor_b_name);
    const capA = state.capitalByActor.get(normId(bd.actor_a));
    const capB = state.capitalByActor.get(normId(bd.actor_b));
    return {
      headerLeft: "⚔ FRONTIER SPLIT · BORDER DISPUTE",
      headerRight: `${bd.overlap_tiles} OVERLAPPING TILES`,
      vsLabel: "CLASH",
      caption: `Border Dispute: ${bd.actor_a_name} vs ${bd.actor_b_name}`,
      tx: bd.x,
      ty: bd.y,
      leftTarget: capA ? { tx: capA.x, ty: capA.y, label: `${capA.name} (${bd.actor_a_name})` } : { tx: bd.x, ty: bd.y, label: bd.actor_a_name },
      rightTarget: capB ? { tx: capB.x, ty: capB.y, label: `${capB.name} (${bd.actor_b_name})` } : { tx: bd.x, ty: bd.y, label: bd.actor_b_name },
      sfx: "war",
      left: {
        img: herA.crestDataUrl,
        tag: "CLAIMANT A",
        tagClass: "attack",
        title: bd.actor_a_name,
        body: `Pressing sovereign land claim over contested frontier tiles since tick ${bd.opened_tick}.`,
        stats: [`🏛 ${a?.region_count ?? 1} Cities`, `🪙 ${fmtCompact(a?.currency?.treasury_coin ?? 0)}`],
      },
      right: {
        img: herB.crestDataUrl,
        tag: "CLAIMANT B",
        tagClass: "defend",
        title: bd.actor_b_name,
        body: `Refusing to yield overlapping border marches (+${Math.round((bd.tension_bonus || 0) * 100)}% tension).`,
        stats: [`🏛 ${b?.region_count ?? 1} Cities`, `🪙 ${fmtCompact(b?.currency?.treasury_coin ?? 0)}`],
      },
    };
  }

  // 3. Intrigue Split: Secret Sovereign Thought (PRIVATE) vs Public Courier / Policy (PUBLIC)
  if (state.thoughts.length > 0) {
    const th = state.thoughts[0];
    const aid = normId(th.actor_id);
    const actor = state.actorMap.get(aid);
    if (actor) {
      const her = getFactionHeraldry(actor);
      const portrait = getPortraitDataUrl({
        id: actor.id, name: actor.name, role: "sovereign",
        actorId: actor.id, factionColor: her.primary, factionSecondary: her.secondary,
      });
      const couriers = collectOverlandCouriers(ov, world);
      const relCourier = couriers.find((c) => c.senderActorId === aid) || couriers[0];
      const cap = state.capitalByActor.get(aid);

      const publicTitle = relCourier
        ? `Courier: ${relCourier.subject}`
        : (actor.policies?.[0]?.name ? `Public Decree: ${actor.policies[0].name}` : "Public State Posture");
      const publicBody = relCourier
        ? shortText(relCourier.body || `Sealed overland dispatch riding across the basin.`, 165)
        : `Maintaining ${actor.region_count} regions under ${String(actor.realm_status || "stable").toUpperCase()} governance.`;

      const otherCaps = Array.from(state.capitalByActor.entries()).filter(([k]) => k !== aid);
      const rivalCap = otherCaps.length > 0 ? otherCaps[0][1] : null;
      return {
        headerLeft: "🎭 INTRIGUE SPLIT · PRIVATE MIND vs PUBLIC DECREE",
        headerRight: actor.name.toUpperCase(),
        vsLabel: "MASK",
        caption: `Intrigue Split: ${actor.name}'s secret thought vs public diplomacy`,
        tx: cap?.x ?? 128,
        ty: cap?.y ?? 128,
        leftTarget: cap ? { tx: cap.x, ty: cap.y, label: `${cap.name} (${actor.name})` } : null,
        rightTarget: relCourier
          ? { tx: relCourier.x, ty: relCourier.y, label: `COURIER · ${shortText(relCourier.subject, 22)}` }
          : rivalCap
            ? { tx: rivalCap.x, ty: rivalCap.y, label: `${rivalCap.name} (${rivalCap.controller_name || "RIVAL"})` }
            : null,
        left: {
          img: portrait,
          tag: "PRIVATE THOUGHT",
          tagClass: "private",
          title: `${actor.name} (Inner Council)`,
          body: `“${shortText(th.body, 175)}”`,
          stats: [`Tick ${th.tick}`, `⚡ ${actor.activity?.model || "AI"}`],
        },
        right: {
          img: her.crestDataUrl,
          tag: "PUBLIC ACTION",
          tagClass: "public",
          title: publicTitle,
          body: publicBody,
          stats: [
            `🪙 ${fmtCompact(actor.currency?.treasury_coin ?? 0)}`,
            `FX ${(actor.currency?.fx_vs_salvage ?? 1).toFixed(2)}`,
          ],
        },
      };
    }
  }

  // 4. River / Trade Split: Upstream vs Downstream OR Clearing House Creditor vs Debtor
  const rMetrics = (ov.region_river_metrics || []).slice().sort((a, b) => a.river_pos_pct - b.river_pos_pct);
  if (rMetrics.length >= 2) {
    const up = rMetrics[0];
    const down = rMetrics[rMetrics.length - 1];
    const sUp = state.settlementMap.get(normId(up.region_id));
    const sDown = state.settlementMap.get(normId(down.region_id));
    return {
      headerLeft: "🌊 WATERSHED SPLIT · UPSTREAM vs DOWNSTREAM",
      headerRight: (up.river_name || "BASIN RIVER").toUpperCase(),
      vsLabel: "FLOW",
      caption: `Watershed Contrast: ${up.region_name} upstream vs ${down.region_name} downstream`,
      tx: sDown?.x ?? 128,
      ty: sDown?.y ?? 128,
      leftTarget: sUp ? { tx: sUp.x, ty: sUp.y, label: `${up.region_name} (UPSTREAM)` } : null,
      rightTarget: sDown ? { tx: sDown.x, ty: sDown.y, label: `${down.region_name} (DOWNSTREAM)` } : null,
      left: {
        img: getFactionHeraldry(sDown?.controller_actor).crestDataUrl,
        tag: "UPSTREAM",
        tagClass: "river",
        title: up.region_name,
        body: `Sitting at ${Math.round(up.river_pos_pct)}% downriver, drawing ${Math.round(up.upstream_draw || 0)} flow units.`,
        stats: [`💧 Flow ${Math.round(up.water_flow)}`, `🏭 Effluent ${(up.effluent || 0).toFixed(1)}`],
      },
      right: {
        img: getFactionHeraldry(up.region_id).crestDataUrl,
        tag: "DOWNSTREAM",
        tagClass: "public",
        title: down.region_name,
        body: `Downstream basin at ${Math.round(down.river_pos_pct)}% receiving accumulated silt and industrial runoff.`,
        stats: [`💧 Flow ${Math.round(down.water_flow)}`, `☣ Pathogens ${(down.pathogen_inflow || 0).toFixed(2)}`],
      },
    };
  }

  const chs = state.economy?.clearing_houses || [];
  if (chs.length > 0) {
    const ch = chs[0];
    const herA = getFactionHeraldry(ch.actor_a, null, ch.actor_a_name);
    const herB = getFactionHeraldry(ch.actor_b, null, ch.actor_b_name);
    const capA = state.capitalByActor.get(normId(ch.actor_a));
    const capB = state.capitalByActor.get(normId(ch.actor_b));
    return {
      headerLeft: "⚖ CLEARING HOUSE SPLIT · TRADE IMBALANCE",
      headerRight: `FX ${Number(ch.fx_a_per_b || 1).toFixed(2)}`,
      vsLabel: "FX",
      caption: `Trade Clearing: ${ch.actor_a_name} vs ${ch.actor_b_name}`,
      tx: 128,
      ty: 128,
      leftTarget: capA ? { tx: capA.x, ty: capA.y, label: `${capA.name} (${ch.actor_a_name})` } : null,
      rightTarget: capB ? { tx: capB.x, ty: capB.y, label: `${capB.name} (${ch.actor_b_name})` } : null,
      left: {
        img: herA.crestDataUrl,
        tag: ch.net_balance_a >= 0 ? "CREDITOR" : "DEBTOR",
        tagClass: ch.net_balance_a >= 0 ? "defend" : "attack",
        title: ch.actor_a_name,
        body: `Exported ${fmtCompact(ch.gross_a_to_b)} coin-value across ${ch.total_shipments} convoys.`,
        stats: [`Net ${ch.net_balance_a >= 0 ? "+" : ""}${fmtCompact(ch.net_balance_a)}`, `Tariffs ${fmtCompact(ch.total_tariffs)}`],
      },
      right: {
        img: herB.crestDataUrl,
        tag: ch.net_balance_a < 0 ? "CREDITOR" : "DEBTOR",
        tagClass: ch.net_balance_a < 0 ? "defend" : "attack",
        title: ch.actor_b_name,
        body: `Counter-shipments totaled ${fmtCompact(ch.gross_b_to_a)} through ${ch.region_b_name}.`,
        stats: [`Net ${ch.net_balance_a < 0 ? "+" : "-"}${fmtCompact(Math.abs(ch.net_balance_a))}`],
      },
    };
  }

  // 5. Fallback: Head-to-Head Sovereign Capitals Split (always renders dual live 3D capitals!)
  const activeSovs = (world.actors || []).filter((a) => a.active && state.capitalByActor.has(normId(a.id)));
  if (activeSovs.length >= 2) {
    const a = activeSovs[0];
    const b = activeSovs[1];
    const capA = state.capitalByActor.get(normId(a.id));
    const capB = state.capitalByActor.get(normId(b.id));
    const herA = getFactionHeraldry(a);
    const herB = getFactionHeraldry(b);
    return {
      headerLeft: "🏛 REALM MATCHUP · DUAL LIVE CAM",
      headerRight: `${capA.name.toUpperCase()} vs ${capB.name.toUpperCase()}`,
      vsLabel: "VS",
      caption: `Dual Live View: ${a.name} (${capA.name}) vs ${b.name} (${capB.name})`,
      tx: capA.x,
      ty: capA.y,
      leftTarget: { tx: capA.x, ty: capA.y, label: `${capA.name} (${a.name})` },
      rightTarget: { tx: capB.x, ty: capB.y, label: `${capB.name} (${b.name})` },
      left: {
        img: herA.crestDataUrl,
        tag: a.currency?.code || "REALM A",
        tagClass: "defend",
        title: `${a.name} · ${capA.name}`,
        body: `Pop ${capA.pop_total || 0} · Decrees ${a.decrees_used ?? 0}/${a.decrees_cap ?? 8} · ${a.activity?.model || "AI Sovereign"}`,
        stats: [`🪙 ${fmtCompact(a.currency?.treasury_coin ?? 0)}`, `FX ${(a.currency?.fx_vs_salvage ?? 1).toFixed(2)}`],
      },
      right: {
        img: herB.crestDataUrl,
        tag: b.currency?.code || "REALM B",
        tagClass: "public",
        title: `${b.name} · ${capB.name}`,
        body: `Pop ${capB.pop_total || 0} · Decrees ${b.decrees_used ?? 0}/${b.decrees_cap ?? 8} · ${b.activity?.model || "AI Sovereign"}`,
        stats: [`🪙 ${fmtCompact(b.currency?.treasury_coin ?? 0)}`, `FX ${(b.currency?.fx_vs_salvage ?? 1).toFixed(2)}`],
      },
    };
  }

  return null;
}

function renderSplitScreenCard(sc) {
  $("split-header-left").textContent = sc.headerLeft;
  $("split-header-right").textContent = sc.headerRight;
  $("split-vs-label").textContent = sc.vsLabel || "VS";

  const renderPane = (p) => `
    <div class="split-pane-head">
      <img src="${esc(p.img)}" alt="" />
      <div>
        <span class="split-tag ${esc(p.tagClass)}">${esc(p.tag)}</span>
        <div class="split-title">${esc(p.title)}</div>
      </div>
    </div>
    <div class="split-body">${esc(p.body)}</div>
    <div class="split-metrics">
      ${(p.stats || []).map((st) => `<span class="split-stat">${esc(st)}</span>`).join("")}
    </div>
  `;

  $("split-pane-left").innerHTML = renderPane(sc.left);
  $("split-pane-right").innerHTML = renderPane(sc.right);
}

function extractCitizenQuote(person) {
  if (Array.isArray(person.journal) && person.journal.length > 0) {
    const last = person.journal[person.journal.length - 1];
    if (typeof last === "string") return last;
    if (last && typeof last === "object") {
      return last.text || last.entry || last.summary || JSON.stringify(last);
    }
  }
  if (person.activity_label) {
    return `Currently ${person.activity_label}${person.workplace_name ? ` at ${person.workplace_name}` : ""}.`;
  }
  return `Tending daily duties in the settlement with mood ${person.mood ?? 0}.`;
}

function renderCitizenSpotlightCard(person, settlement, town) {
  const actor = settlement.controller_actor != null ? state.actorMap.get(normId(settlement.controller_actor)) : null;
  const her = getFactionHeraldry(actor || settlement.controller_actor, null, settlement.controller_name);
  const portraitUrl = getPortraitDataUrl({
    id: person.id,
    name: person.name,
    role: String(person.role || "").toLowerCase().includes("guard") ? "general" : "governor",
    actorId: settlement.controller_actor,
    factionColor: her.primary,
    factionSecondary: her.secondary,
  });

  $("cit-portrait").src = portraitUrl;
  $("cit-eyebrow").textContent = `CITIZEN SPOTLIGHT · ${(town.region_name || settlement.name).toUpperCase()}`;
  $("cit-name").textContent = person.name;
  const titleParts = [person.emergent_title || person.role, person.workplace_name].filter(Boolean);
  $("cit-role").textContent = titleParts.join(" · ") || "Townsfolk";
  $("cit-quote").textContent = `“${shortText(extractCitizenQuote(person), 185)}”`;

  const topSkill = (person.skills || [])[0];
  const stats = [
    topSkill ? `★ ${topSkill.name} Lv.${topSkill.level}` : `★ Skill ${person.skill ?? 1}`,
    `🪙 ${Math.round(person.coin ?? 0)} coin`,
    `♥ Health ${Math.round(person.health ?? 100)}`,
    `☺ Mood ${person.mood >= 0 ? "+" : ""}${Math.round(person.mood ?? 0)}`,
  ];
  $("cit-stats").innerHTML = stats.map((s) => `<span class="split-stat">${esc(s)}</span>`).join("");
}

function renderLeaderboard() {
  const el = $("leaderboard-list");
  if (!el || !state.world) return;

  const actors = (state.world.actors || []).slice();
  const popByActor = new Map();
  for (const s of state.overview?.settlements || []) {
    if (s.controller_actor != null && !s.abandoned) {
      const k = normId(s.controller_actor);
      popByActor.set(k, (popByActor.get(k) || 0) + (s.pop_total || 0));
    }
  }

  actors.sort((a, b) => {
    if (a.active !== b.active) return a.active ? -1 : 1;
    const popA = popByActor.get(normId(a.id)) || 0;
    const popB = popByActor.get(normId(b.id)) || 0;
    const scoreA = (a.region_count || 0) * 1000 + popA * 10 + (a.currency?.treasury_coin || 0) * 0.05;
    const scoreB = (b.region_count || 0) * 1000 + popB * 10 + (b.currency?.treasury_coin || 0) * 0.05;
    return scoreB - scoreA;
  });

  $("world-seed-tag").textContent = `SEED ${state.world.seed ?? "?"}`;

  // Index optional Phase 3 Cliodynamics telemetry by actor_id (graceful when absent)
  const clioByActor = new Map();
  if (Array.isArray(state.world.cliodynamics)) {
    for (const c of state.world.cliodynamics) {
      if (c && c.actor_id != null) clioByActor.set(normId(c.actor_id), c);
    }
  }

  el.innerHTML = actors.slice(0, 8).map((a, idx) => {
    const aid = normId(a.id);
    const her = getFactionHeraldry(a);
    const pop = popByActor.get(aid) || 0;
    const cur = a.currency || {};
    const rawState = String(a.activity?.state || "idle").toLowerCase();

    let statusCls = "watching";
    let statusLbl = "WATCHING";
    if (!a.active || a.realm_status === "fallen") {
      statusCls = "fallen"; statusLbl = "FALLEN";
    } else if (a.realm_status === "exiled" || rawState === "exiled") {
      statusCls = "exiled"; statusLbl = "EXILED";
    } else if (rawState === "thinking" || rawState === "tool") {
      statusCls = "thinking"; statusLbl = "THINKING";
    }

    const clio = clioByActor.get(aid);
    let clioHtml = "";
    if (clio) {
      const psiVal = Number(clio.political_stress_index);
      const psiNum = Number.isFinite(psiVal) ? Math.round(psiVal) : 0;
      const phaseRaw = String(clio.secular_phase || "expansion").toLowerCase();
      const phaseLabel = phaseRaw.replace(/_/g, " ").toUpperCase();
      let psiTone = "calm";
      if (phaseRaw.includes("crisis") || phaseRaw.includes("collapse") || psiNum >= 65) {
        psiTone = "crisis";
      } else if (phaseRaw.includes("stagflation") || psiNum >= 45) {
        psiTone = "stagflation";
      } else if (phaseRaw.includes("depress") || psiNum >= 25) {
        psiTone = "warn";
      }
      const eorStr = Number.isFinite(Number(clio.elite_overproduction_ratio))
        ? `${Number(clio.elite_overproduction_ratio).toFixed(2)}x`
        : "—";
      const ceStr = clio.counter_elites != null ? String(clio.counter_elites) : "0";
      clioHtml = `
          <div class="lb-clio-row">
            <span class="psi-badge psi-${psiTone}" title="Political Stress Index (Turchin SDT) · EOR ${esc(eorStr)} · Counter-Elites ${esc(ceStr)}">PSI ${psiNum} · ${esc(phaseLabel)}</span>
          </div>`;
    }

    return `
      <div class="lb-row ${statusCls === "thinking" ? "thinking" : ""} ${statusCls === "fallen" ? "fallen" : ""}"
           style="border-left-color:${esc(her.primary)}"
           data-actor-id="${esc(aid)}">
        <div class="lb-rank">${idx + 1}</div>
        <img class="lb-crest" src="${esc(her.crestDataUrl)}" alt="" />
        <div class="lb-main">
          <div class="lb-name-row">
            <span class="lb-name">${esc(a.name)}</span>
          </div>
          <div class="lb-sub">
            <span>🏛 ${a.region_count ?? 0}</span>
            <span>👥 ${pop}</span>
            <span>🪙 ${fmtCompact(cur.treasury_coin ?? 0)}</span>
          </div>${clioHtml}
        </div>
        <div class="lb-status-col">
          <span class="lb-fx">${esc(cur.code || "FX")} ${(cur.fx_vs_salvage ?? 1).toFixed(2)}</span>
          <span class="status-pill ${statusCls}">
            <span class="status-dot"></span>${statusLbl}
          </span>
        </div>
      </div>
    `;
  }).join("");

  // Click any faction row to glide camera to its capital
  el.querySelectorAll(".lb-row").forEach((row) => {
    row.addEventListener("click", () => {
      const aid = row.dataset.actorId;
      const cap = state.capitalByActor.get(aid);
      if (cap) {
        director.setAuto(false);
        stage.focusTile(cap.x, cap.y, 32, 0.6);
        const actor = state.actorMap.get(aid);
        if (actor) {
          renderSovereignPovCard(actor);
          $("sovereign-pov")?.classList.add("visible");
          $("citizen-spotlight")?.classList.remove("visible");
          $("split-screen")?.classList.remove("visible");
        }
      }
    });
  });
}

function renderWarScorebug() {
  const bug = $("war-scorebug");
  if (!bug) return;
  const sieges = collectActiveSieges(state.overview, state.conflict);
  const disputes = state.overview?.border_disputes || [];

  let focus = null;
  if (sieges.length > 0) {
    const sg = sieges[0];
    const att = state.actorMap.get(sg.attackerActorId);
    const def = state.actorMap.get(sg.defenderActorId);
    focus = {
      kindLabel: "⚔ ACTIVE SIEGE",
      locLabel: sg.name,
      attName: att?.name || "Assailant",
      attCrest: getFactionHeraldry(att || sg.attackerActorId).crestDataUrl,
      attMeta: `${sg.troopsAttacker || "?"} ${sg.gearTier}`,
      defName: def?.name || sg.name,
      defCrest: getFactionHeraldry(def || sg.defenderActorId).crestDataUrl,
      defMeta: `${sg.troopsDefender} garrison`,
      pct: sg.progressPct,
      footL: `Progress ${Math.round(sg.progressPct)}%`,
      footR: "CLICK TO FOCUS",
      x: sg.x,
      y: sg.y,
    };
  } else if (disputes.length > 0) {
    const bd = disputes[0];
    focus = {
      kindLabel: "⚠ BORDER CLASH",
      locLabel: `${bd.overlap_tiles} tiles`,
      attName: bd.actor_a_name,
      attCrest: getFactionHeraldry(bd.actor_a, null, bd.actor_a_name).crestDataUrl,
      attMeta: "Claimant",
      defName: bd.actor_b_name,
      defCrest: getFactionHeraldry(bd.actor_b, null, bd.actor_b_name).crestDataUrl,
      defMeta: "Contested",
      pct: clamp(Math.round((bd.tension_bonus || 0.35) * 100), 15, 100),
      footL: `Tension +${Math.round((bd.tension_bonus || 0) * 100)}%`,
      footR: `Opened T${bd.opened_tick}`,
      x: bd.x,
      y: bd.y,
    };
  }

  if (!focus) {
    bug.classList.add("hidden");
    return;
  }

  bug.classList.remove("hidden");
  $("war-kind-label").textContent = focus.kindLabel;
  $("war-loc-label").textContent = focus.locLabel;
  $("war-attacker").innerHTML = `
    <img src="${esc(focus.attCrest)}" alt="" />
    <div style="min-width:0">
      <div class="war-side-name">${esc(focus.attName)}</div>
      <div class="war-side-meta">${esc(focus.attMeta)}</div>
    </div>
  `;
  $("war-defender").innerHTML = `
    <img src="${esc(focus.defCrest)}" alt="" />
    <div style="min-width:0">
      <div class="war-side-name">${esc(focus.defName)}</div>
      <div class="war-side-meta">${esc(focus.defMeta)}</div>
    </div>
  `;
  $("war-progress-fill").style.width = `${clamp(focus.pct, 4, 100)}%`;
  $("war-foot-left").textContent = focus.footL;
  $("war-foot-right").textContent = focus.footR;
  bug.onclick = () => {
    director.setAuto(false);
    stage.focusTile(focus.x, focus.y, 26, 0.56);
    audio.playWarHorn();
  };
}

function renderChyron() {
  // 1. Top Market Tape: Aggregate commodity spot prices & currency FX
  const agg = new Map(); // code -> { label, sumPrice, sumTrend, count }
  for (const wh of state.economy?.warehouses || []) {
    for (const q of wh.quotes || []) {
      const prev = agg.get(q.code) || { label: q.label || q.code, sumPrice: 0, sumTrend: 0, count: 0 };
      prev.sumPrice += Number(q.spot_price || 0);
      prev.sumTrend += Number(q.trend_pct || 0);
      prev.count += 1;
      agg.set(q.code, prev);
    }
  }

  const tapeItems = [];
  for (const [code, info] of agg.entries()) {
    const avgP = info.sumPrice / Math.max(1, info.count);
    const avgT = info.sumTrend / Math.max(1, info.count);
    const arrow = avgT > 0.5 ? "▲" : avgT < -0.5 ? "▼" : "—";
    const cls = avgT > 0.5 ? "up" : avgT < -0.5 ? "down" : "flat";
    tapeItems.push(`<span class="tape-item">${esc(code.toUpperCase())} ${avgP.toFixed(1)} <span class="${cls}">${arrow}</span></span>`);
  }

  for (const cur of state.world?.currencies || []) {
    tapeItems.push(`<span class="tape-item"><span class="fx">${esc(cur.code || "FX")}</span> ${Number(cur.fx_vs_salvage ?? 1).toFixed(2)}</span>`);
  }

  if (tapeItems.length > 0) {
    const single = tapeItems.join(`<span class="tape-sep">│</span>`);
    if (single !== state.lastMarketTapeSig) {
      state.lastMarketTapeSig = single;
      // Duplicate content so CSS -50% loop is 100% seamless
      $("market-tape").innerHTML = `${single}<span class="tape-sep">│</span>${single}`;
    }
  }

  // 2. Bottom Chronicler Dispatches & Historic Milestones Tape
  const newsItems = [];
  for (const d of (state.dispatches || []).slice(0, 6)) {
    const headline = d.headline || d.body || "";
    if (!headline) continue;
    newsItems.push(`<span class="news-item"><span class="news-tick">T${d.to_tick ?? d.from_tick ?? ""}</span> ${esc(shortText(headline, 120))}</span>`);
  }
  for (const ms of (state.world?.timeline_milestones || []).slice(-6).reverse()) {
    newsItems.push(`<span class="news-item"><span class="news-tick">${esc(ms.icon || "✦")} T${ms.tick}</span> ${esc(shortText(ms.label, 110))}</span>`);
  }
  for (const ev of (state.world?.recent_events || []).slice(0, 8)) {
    if (ev.narration) {
      newsItems.push(`<span class="news-item"><span class="news-tick">T${ev.tick ?? ""}</span> ${esc(shortText(ev.narration, 110))}</span>`);
    }
  }

  if (newsItems.length > 0) {
    const single = newsItems.join(`<span class="tape-sep">◆</span>`);
    if (single !== state.lastNewsTapeSig) {
      state.lastNewsTapeSig = single;
      $("news-tape").innerHTML = `${single}<span class="tape-sep">◆</span>${single}`;
    }
  }
}

// ---------------------------------------------------------------------------
// 6. On-Map Projected Labels & Speech Bubbles (3D -> 2D)
// ---------------------------------------------------------------------------
function addSpeechBubble(tx, ty, speaker, text, kind = "citizen", durationMs = 8500) {
  const [wx, wz] = stage.tileToWorld(tx, ty);
  const wy = Math.max(WATER_LEVEL + 0.5, stage.sampleHeight(tx, ty)) + 4.4;
  const now = performance.now();
  // Deduplicate similar speaker
  state.bubbles = state.bubbles.filter((b) => b.speaker !== speaker && b.expiresAt > now);
  state.bubbles.push({
    id: `${now}-${Math.random()}`,
    wx, wy, wz,
    speaker,
    text,
    kind,
    expiresAt: now + durationMs,
  });
  // Keep max 4 visible speech bubbles to guarantee zero clutter
  while (state.bubbles.length > 4) state.bubbles.shift();
}

let lastOverlayFrameMs = 0;
function updateProjectedOverlays(nowMs) {
  // Update at ~30fps for crisp zero-jank DOM projection
  if (nowMs - lastOverlayFrameMs < 32) return;
  lastOverlayFrameMs = nowMs;

  const layer = $("map-overlay-layer");
  if (!layer || !state.overview) return;

  const sieges = collectActiveSieges(state.overview, state.conflict);
  const siegeRegions = new Set(sieges.map((s) => s.regionId));
  const brownoutRegions = new Set(
    ((state.overview?.power_grid_status && state.overview.power_grid_status.length > 0)
      ? state.overview.power_grid_status
      : (state.tech?.power_grids || []))
      .filter((g) => g.brownout === true || (g.generated_watts > 0 && g.consumed_watts > g.generated_watts))
      .map((g) => normId(g.region_id))
  );
  const exchangeHouses = Array.isArray(state.world?.exchange_houses)
    ? state.world.exchange_houses
    : Array.isArray(state.economy?.exchange_houses)
    ? state.economy.exchange_houses
    : [];
  const bankRunRegions = new Set(
    exchangeHouses
      .filter((h) => h && (h.run_active === true || h.bank_run === true || String(h.status || "").toLowerCase().includes("run")))
      .map((h) => normId(h.region_id))
      .filter(Boolean)
  );

  const html = [];
  const W = window.innerWidth;
  const H = window.innerHeight;

  // Epistemic Fog Lens lookup (when viewing through a Sovereign's eyes instead of GOD-EYE)
  const lensActive = state.epistemicLensActorId != null && state.epistemicLensData != null;
  const lensRegionMap = new Map();
  const lensKnownRegions = new Set();
  const lensBubbles = lensActive && Array.isArray(state.epistemicLensData.vision_bubbles)
    ? state.epistemicLensData.vision_bubbles
    : [];
  if (lensActive) {
    for (const kid of state.epistemicLensData.known_region_ids || []) {
      lensKnownRegions.add(normId(kid));
    }
    for (const lr of state.epistemicLensData.regions || []) {
      lensRegionMap.set(normId(lr.region_id), lr);
    }
  }
  const inVisionBubble = (tx, ty) => {
    if (!lensActive || lensBubbles.length === 0) return true;
    for (const b of lensBubbles) {
      const r = Number(b.radius) || 28;
      if (Math.hypot((Number(tx) || 0) - (Number(b.x) || 0), (Number(ty) || 0) - (Number(b.y) || 0)) <= r) {
        return true;
      }
    }
    return false;
  };

  // Project Settlement Labels (cull off-screen & prioritize capitals/sieges)
  const settlements = state.overview.settlements || [];
  for (const s of settlements) {
    const rid = normId(s.region_id);
    const aid = normId(s.controller_actor);
    const lensReg = lensActive ? lensRegionMap.get(rid) : null;
    if (lensActive) {
      const isVis = lensReg
        ? Boolean(lensReg.visible || lensReg.owned)
        : (aid === state.epistemicLensActorId || lensKnownRegions.has(rid) || inVisionBubble(s.x, s.y));
      if (!isVis) continue;
    }

    const isAbandoned = Boolean(s.abandoned === true || (s.pop_total === 0 && !s.controller_actor));
    const cap = aid ? state.capitalByActor.get(aid) : null;
    const isCap = !isAbandoned && Boolean(s.is_capital || (cap && normId(cap.region_id) === rid));
    const isSiege = siegeRegions.has(rid);
    const isBrown = brownoutRegions.has(rid);
    const isBankRun = bankRunRegions.has(rid);

    const [wx, wz] = stage.tileToWorld(s.x, s.y);
    const wy = Math.max(WATER_LEVEL + 0.3, stage.sampleHeight(s.x, s.y)) + (isCap ? 3.8 : 2.9);
    const scr = stage.projectToScreen(wx, wy, wz);
    if (!scr || scr.x < 40 || scr.x > W - 40 || scr.y < 52 || scr.y > H - 72) continue;

    const actor = aid ? state.actorMap.get(aid) : null;
    const her = getFactionHeraldry(actor || s.controller_actor, null, s.controller_name);
    const townDetail = state.townCache.get(rid)?.data;
    const avgMood = townDetail?.summary?.avg_mood;
    const sickCnt = townDetail?.summary?.sick_count || 0;
    const moodPct = avgMood != null ? clamp(Math.round(((avgMood + 40) / 120) * 100), 8, 100) : 72;
    const moodTone = sickCnt > 0 ? "warn" : moodPct >= 62 ? "good" : moodPct >= 38 ? "mid" : "bad";

    const cls = [
      "map-city-tag",
      isCap ? "capital" : "",
      isAbandoned ? "ruin" : "",
      isSiege ? "siege" : "",
      isBankRun ? "bank-run" : "",
    ].filter(Boolean).join(" ");

    const badge = isSiege
      ? `<span class="map-city-badge siege">SIEGE</span>`
      : isAbandoned
        ? `<span class="map-city-badge ruin">RUIN</span>`
        : isBrown
          ? `<span class="map-city-badge brownout">⚡LOW</span>`
          : sickCnt > 0
            ? `<span class="map-city-badge brownout">☣${sickCnt}</span>`
            : `<span class="map-city-pop">${s.pop_total || 0}</span>`;
    const bankRunPill = isBankRun ? `<span class="map-city-badge bank-run">⚠ BANK RUN</span>` : "";

    const vitalityBar = !isAbandoned
      ? `<span class="map-city-vitality"><span class="vfill ${moodTone}" style="width:${moodPct}%"></span></span>`
      : "";

    html.push(`
      <div class="${cls}" style="left:${scr.x.toFixed(1)}px;top:${scr.y.toFixed(1)}px;">
        <div class="map-city-row">
          ${!isAbandoned ? `<img class="map-city-crest" src="${esc(her.crestDataUrl)}" alt="" />` : ""}
          <span>${esc(s.name)}</span>
          ${badge}${bankRunPill}
        </div>
        ${vitalityBar}
      </div>
    `);

    // Truth-vs-Belief Crimson Ledger Lie Floating Hologram above deceived settlements!
    if (lensActive && lensReg && lensReg.deceived) {
      const decs = Array.isArray(lensReg.deceptions) ? lensReg.deceptions : [];
      const dec = decs[0] || {};
      const extraCnt = decs.length > 1 ? ` +${decs.length - 1}` : "";
      const fieldPrefix = dec.field ? `${esc(dec.field)}: ` : "";
      const hasVals = dec.believed_value != null && dec.truth_value != null && String(dec.believed_value) !== "" && String(dec.truth_value) !== "";
      const diffHtml = hasVals
        ? `${fieldPrefix}BELIEVED <span class="val-believed">${esc(dec.believed_value)}</span> vs TRUTH <span class="val-truth">${esc(dec.truth_value)}</span>`
        : esc(shortText(dec.summary || "Falsified ledger report detected!", 48));
      const subParts = [];
      if (dec.reason) subParts.push(String(dec.reason).replace(/([a-z])([A-Z])/g, "$1 $2"));
      const staleVal = dec.stale_ticks ?? lensReg.stale_ticks;
      if (staleVal != null && Number(staleVal) > 0) subParts.push(`${staleVal}t stale`);
      html.push(`
        <div class="map-deception-holo" style="left:${scr.x.toFixed(1)}px;top:${scr.y.toFixed(1)}px;">
          <div class="lie-holo-head">⚠ LEDGER LIE!${extraCnt}</div>
          <div class="lie-holo-diff">${diffHtml}</div>
          ${subParts.length ? `<div class="lie-holo-sub">${esc(subParts.join(" · "))}</div>` : ""}
        </div>
      `);
    }

    // Live AI Sovereign Thinking Pill directly above deliberating capitals!
    if (isCap && actor && actor.active && !(lensActive && lensReg && lensReg.deceived)) {
      const actSt = String(actor.activity?.state || "").toLowerCase();
      if (actSt === "thinking" || actSt === "tool") {
        const modelShort = String(actor.activity?.model || "AI").split(":")[0];
        const verb = actSt === "tool" ? "EXECUTING DECREE…" : "DELIBERATING…";
        html.push(`
          <div class="map-thinking-pill" style="left:${scr.x.toFixed(1)}px;top:${scr.y.toFixed(1)}px;">
            <span>🧠 ${esc(modelShort.toUpperCase())}</span>
            <span>${verb}</span>
          </div>
        `);
      }
    }
  }

  // Project Courier Envelope Subject Tags above physical overland couriers
  for (const cr of collectOverlandCouriers(state.overview, state.world).slice(0, 6)) {
    if (lensActive && !inVisionBubble(cr.x, cr.y)) continue;
    const [wx, wz] = stage.tileToWorld(cr.x, cr.y);
    const wy = Math.max(WATER_LEVEL + 0.3, stage.sampleHeight(cr.x, cr.y)) + 2.6;
    const scr = stage.projectToScreen(wx, wy, wz);
    if (!scr || scr.x < 50 || scr.x > W - 50 || scr.y < 60 || scr.y > H - 72) continue;
    html.push(`
      <div class="map-courier-tag" style="left:${scr.x.toFixed(1)}px;top:${scr.y.toFixed(1)}px;">
        <span>✉</span><span>${esc(shortText(cr.subject || "Dispatch", 28))}</span>
      </div>
    `);
  }

  // Project Lead Trade Convoy Commodity Micro-Tags (max 3 well-spaced so roads stay crisp!)
  const labeledConvoys = [];
  for (const cv of (state.overview.trade_convoys || []).slice(0, 12)) {
    if (labeledConvoys.length >= 3) break;
    if (lensActive && !inVisionBubble(cv.x, cv.y)) continue;
    const [wx, wz] = stage.tileToWorld(cv.x, cv.y);
    const wy = Math.max(WATER_LEVEL + 0.3, stage.sampleHeight(cv.x, cv.y)) + 1.9;
    const scr = stage.projectToScreen(wx, wy, wz);
    if (!scr || scr.x < 90 || scr.x > W - 90 || scr.y < 80 || scr.y > H - 96) continue;
    if (labeledConvoys.some((p) => Math.hypot(p.x - scr.x, p.y - scr.y) < 110)) continue;
    labeledConvoys.push(scr);
    const ico = cv.is_bullion_settlement ? "🪙" : "📦";
    html.push(`
      <div class="map-convoy-tag" style="left:${scr.x.toFixed(1)}px;top:${scr.y.toFixed(1)}px;">
        <span>${ico}</span><span>${cv.qty} ${esc(cv.commodity_label || cv.commodity || "Cargo")}</span>
      </div>
    `);
  }

  // Project Active Speech & Thought Bubbles (max 4)
  state.bubbles = state.bubbles.filter((b) => b.expiresAt > nowMs);
  for (const b of state.bubbles) {
    const scr = stage.projectToScreen(b.wx, b.wy, b.wz);
    if (!scr || scr.x < 80 || scr.x > W - 80 || scr.y < 76 || scr.y > H - 90) continue;
    html.push(`
      <div class="speech-bubble kind-${esc(b.kind)}" style="left:${scr.x.toFixed(1)}px;top:${(scr.y - 26).toFixed(1)}px;">
        <div class="speech-speaker">${esc(b.speaker)}</div>
        <div class="speech-text">${esc(b.text)}</div>
      </div>
    `);
  }

  layer.innerHTML = html.join("");
}

// ---------------------------------------------------------------------------
// 7. Interactive Corner PiP Continent Minimap
// ---------------------------------------------------------------------------
const pipCanvas = $("pip-canvas");
const pipCtx = pipCanvas.getContext("2d");
const pipBaseCanvas = document.createElement("canvas");
pipBaseCanvas.width = 64;
pipBaseCanvas.height = 64;
const pipBaseCtx = pipBaseCanvas.getContext("2d");
let pipTerrainSig = "";

function pushMinimapPing(tx, ty, color = "#ef4444") {
  state.pings.push({ tx, ty, color, startedAt: performance.now(), duration: 4200 });
  if (state.pings.length > 12) state.pings.shift();
}

function updatePipTerrainCache(ov) {
  if (!ov || !ov.grid_w || !ov.grid_h || !ov.biome) return;
  const sig = `${ov.grid_w}x${ov.grid_h}:${(ov.owner_actor || []).length}`;
  if (sig === pipTerrainSig) return;
  pipTerrainSig = sig;

  pipBaseCanvas.width = ov.grid_w;
  pipBaseCanvas.height = ov.grid_h;
  for (let gy = 0; gy < ov.grid_h; gy++) {
    for (let gx = 0; gx < ov.grid_w; gx++) {
      const idx = gy * ov.grid_w + gx;
      const b = ov.biome[idx] ?? 1;
      const w = ov.water ? ov.water[idx] : 0;
      pipBaseCtx.fillStyle = (b === 0 || w > 120) ? "#1b6b80" : (BIOME_PIP_HEX[b] || "#4d8a52");
      pipBaseCtx.fillRect(gx, gy, 1, 1);

      const oa = ov.owner_actor ? ov.owner_actor[idx] : 0;
      if (oa > 0) {
        const actor = state.actorMap.get(normId(oa));
        const her = getFactionHeraldry(actor || oa);
        pipBaseCtx.fillStyle = her.primary + "55";
        pipBaseCtx.fillRect(gx, gy, 1, 1);
      }
    }
  }
}

function renderPipMinimap(nowMs) {
  const W = pipCanvas.width;
  const H = pipCanvas.height;
  pipCtx.imageSmoothingEnabled = false;
  pipCtx.clearRect(0, 0, W, H);
  pipCtx.fillStyle = "#0a0e14";
  pipCtx.fillRect(0, 0, W, H);

  const ov = state.overview;
  if (!ov) return;

  pipCtx.drawImage(pipBaseCanvas, 0, 0, W, H);

  const sx = W / (ov.width || 256);
  const sy = H / (ov.height || 256);

  // Settlements
  for (const s of ov.settlements || []) {
    const aid = normId(s.controller_actor);
    const actor = aid ? state.actorMap.get(aid) : null;
    const her = getFactionHeraldry(actor || s.controller_actor, null, s.controller_name);
    const px = s.x * sx;
    const py = s.y * sy;
    pipCtx.fillStyle = s.abandoned ? "#9ca3af" : her.primary;
    pipCtx.fillRect(px - 2.5, py - 2.5, 5, 5);
    pipCtx.strokeStyle = "#0b0d11";
    pipCtx.lineWidth = 1;
    pipCtx.strokeRect(px - 2.5, py - 2.5, 5, 5);
  }

  // Live moving dots (convoys gold, levies crimson, scouts/couriers cyan)
  for (const cv of ov.trade_convoys || []) {
    pipCtx.fillStyle = "#facc15";
    pipCtx.fillRect(cv.x * sx - 1.5, cv.y * sy - 1.5, 3, 3);
  }
  for (const lv of ov.levies || []) {
    pipCtx.fillStyle = "#ef4444";
    pipCtx.fillRect(lv.x * sx - 2, lv.y * sy - 2, 4, 4);
  }
  for (const cr of collectOverlandCouriers(ov, state.world)) {
    pipCtx.fillStyle = "#6cfaff";
    pipCtx.fillRect(cr.x * sx - 1.5, cr.y * sy - 1.5, 3, 3);
  }

  // Pulsing Event Pings
  state.pings = state.pings.filter((p) => nowMs - p.startedAt < p.duration);
  for (const p of state.pings) {
    const u = (nowMs - p.startedAt) / p.duration;
    const rad = 3 + ((u * 3) % 1) * 16;
    pipCtx.strokeStyle = p.color;
    pipCtx.globalAlpha = 1 - u;
    pipCtx.lineWidth = 1.8;
    pipCtx.beginPath();
    pipCtx.arc(p.tx * sx, p.ty * sy, rad, 0, Math.PI * 2);
    pipCtx.stroke();
    pipCtx.globalAlpha = 1;
  }

  // Mirror sepia Epistemic Fog onto PiP Continent Radar when lens is active
  if (state.epistemicLensActorId != null && stage.epistemicFogMesh?.visible && stage.epistemicFogCanvas) {
    pipCtx.save();
    pipCtx.globalAlpha = 0.78;
    pipCtx.drawImage(stage.epistemicFogCanvas, 0, 0, W, H);
    pipCtx.restore();
  }

  // Glowing white 3D camera viewport footprint
  const corners = stage.getGroundFrustumCorners();
  if (corners.length === 4) {
    pipCtx.strokeStyle = "#ffffff";
    pipCtx.lineWidth = 1.5;
    pipCtx.beginPath();
    pipCtx.moveTo(corners[0][0] * sx, corners[0][1] * sy);
    for (let i = 1; i < 4; i++) {
      pipCtx.lineTo(corners[i][0] * sx, corners[i][1] * sy);
    }
    pipCtx.closePath();
    pipCtx.stroke();
  }

  // Center crosshair readout
  const [ctX, ctY] = stage.worldToTile(stage.cam.target.x, stage.cam.target.z);
  const coordEl = $("pip-coords");
  if (coordEl) coordEl.textContent = `${Math.round(ctX)}, ${Math.round(ctY)}`;
}

// Click or drag on PiP minimap to jump 3D camera directly!
let pipDragging = false;
function jumpFromPipEvent(e) {
  const rect = pipCanvas.getBoundingClientRect();
  const nx = clamp((e.clientX - rect.left) / rect.width, 0, 1);
  const ny = clamp((e.clientY - rect.top) / rect.height, 0, 1);
  const tx = nx * (state.overview?.width || 256);
  const ty = ny * (state.overview?.height || 256);
  director.setAuto(false);
  stage.focusTile(tx, ty, Math.min(stage.cam.goalDistance, 44), stage.cam.goalElevation);
}

pipCanvas.addEventListener("pointerdown", (e) => {
  pipDragging = true;
  pipCanvas.setPointerCapture(e.pointerId);
  jumpFromPipEvent(e);
});
pipCanvas.addEventListener("pointermove", (e) => {
  if (pipDragging) jumpFromPipEvent(e);
});
pipCanvas.addEventListener("pointerup", () => { pipDragging = false; });

// ---------------------------------------------------------------------------
// 8. Interactive Viewer / Twitch Poll Bar
// ---------------------------------------------------------------------------
const POLL_META = [
  { cmd: "!vote 1", label: "⚔ Siege & War" },
  { cmd: "!vote 2", label: "⚙ Trade & Tech" },
  { cmd: "!vote 3", label: "👤 Citizen Story" },
  { cmd: "!vote 4", label: "🧠 Sovereign Minds" },
];

function getPollWinnerIndex() {
  if (state.pollTotalRealVotes <= 0) return -1;
  let bestIdx = 0;
  for (let i = 1; i < state.pollVotes.length; i++) {
    if (state.pollVotes[i] > state.pollVotes[bestIdx]) bestIdx = i;
  }
  return bestIdx;
}

function renderPollBar() {
  const bar = $("poll-bar");
  const optsEl = $("poll-options");
  if (!bar || !optsEl) return;
  bar.classList.toggle("hidden", !state.pollOpen);
  const btn = $("btn-poll");
  if (btn) btn.classList.toggle("active", state.pollOpen);

  const total = state.pollVotes.reduce((a, b) => a + b, 0) || 1;
  const maxVal = Math.max(...state.pollVotes);
  $("poll-total-votes").textContent = `${state.pollTotalRealVotes} VOTES`;

  optsEl.innerHTML = POLL_META.map((opt, idx) => {
    const pct = Math.round((state.pollVotes[idx] / total) * 100);
    const leading = state.pollTotalRealVotes > 0 && state.pollVotes[idx] === maxVal;
    return `
      <button class="poll-opt ${leading ? "leading" : ""}" data-poll-idx="${idx}">
        <div class="poll-opt-fill" style="width:${pct}%"></div>
        <div class="poll-opt-inner">
          <div class="poll-cmd">${opt.cmd}</div>
          <div class="poll-label">${opt.label}</div>
          <div class="poll-pct">${pct}%</div>
        </div>
      </button>
    `;
  }).join("");

  optsEl.querySelectorAll(".poll-opt").forEach((el) => {
    el.addEventListener("click", () => {
      castPollVote(Number(el.dataset.pollIdx));
    });
  });
}

function castPollVote(optionOrCmd) {
  let idx = -1;
  if (typeof optionOrCmd === "number") {
    idx = optionOrCmd;
  } else {
    const m = String(optionOrCmd || "").match(/([1-4])/);
    if (m) idx = Number(m[1]) - 1;
  }
  if (idx < 0 || idx >= POLL_META.length) return false;
  state.pollVotes[idx] += 1;
  state.pollTotalRealVotes += 1;
  renderPollBar();

  // Gently nudge Director toward voted spotlight if AUTO is active
  if (director.auto && director.mode === "CRUISE") {
    if (idx === 2) director.lastCitizenMs = 0;
    if (idx === 3) director.lastPovMs = 0;
    if (idx === 0) director.lastSplitMs = 0;
    director.modeUntilMs = Math.min(director.modeUntilMs, performance.now() + 1800);
  }
  return true;
}

// Public bridge hook for Twitch chat bot / OBS browser scripts
window.SiltBroadcastPoll = {
  castVote: castPollVote,
  reset() {
    state.pollVotes = [1, 1, 1, 1];
    state.pollTotalRealVotes = 0;
    renderPollBar();
  },
  getState() {
    return { votes: [...state.pollVotes], total: state.pollTotalRealVotes, winner: getPollWinnerIndex() };
  },
};

window.addEventListener("silt-twitch-vote", (e) => {
  const detail = e.detail;
  if (detail != null) {
    castPollVote(typeof detail === "object" ? (detail.option ?? detail.command ?? detail.text) : detail);
  }
});

// ---------------------------------------------------------------------------
// 9. Data Fetching, WebSocket Stream & Dramatic Event Detection
// ---------------------------------------------------------------------------
function apiHeaders() {
  const h = {};
  if (state.token) h.Authorization = `Bearer ${state.token}`;
  return h;
}

async function apiGet(path) {
  const sep = path.includes("?") ? "&" : "?";
  const url = state.token ? `${path}${sep}token=${encodeURIComponent(state.token)}` : path;
  let res = await fetch(url, { headers: apiHeaders() });
  if ((res.status === 401 || res.status === 403) && state.token) {
    // Stale token from a previous world: clear cached token and fall back to public observatory mode
    state.token = "";
    localStorage.removeItem("silt_gm_token");
    res = await fetch(path, { headers: apiHeaders() });
  }
  if (res.status === 401 || res.status === 403) {
    $("auth-inline")?.classList.remove("hidden");
    throw new Error("auth_required");
  }
  if (!res.ok) throw new Error(`HTTP ${res.status}`);
  $("auth-inline")?.classList.add("hidden");
  return res.json();
}

async function fetchTownDetail(regionIdStr) {
  const cached = state.townCache.get(regionIdStr);
  const now = performance.now();
  if (cached && now - cached.fetchedAtMs < 15000) return cached.data;
  try {
    const data = await apiGet(`/v1/spectator/town?region=e${encodeURIComponent(regionIdStr)}`);
    state.townCache.set(regionIdStr, { fetchedAtMs: now, data });
    return data;
  } catch {
    return null;
  }
}

function indexWorldAndOverview() {
  state.actorMap.clear();
  state.regionMap.clear();
  state.settlementMap.clear();
  state.capitalByActor.clear();

  if (state.world) {
    registerWorldActors(state.world.actors || []);
    for (const a of state.world.actors || []) {
      state.actorMap.set(normId(a.id), a);
    }
    for (const r of state.world.regions || []) {
      state.regionMap.set(normId(r.id), r);
    }
  }

  if (state.overview) {
    for (const s of state.overview.settlements || []) {
      const rid = normId(s.region_id);
      state.settlementMap.set(rid, s);
      if (s.controller_actor != null && !s.abandoned) {
        const aid = normId(s.controller_actor);
        const cur = state.capitalByActor.get(aid);
        if (!cur || s.is_capital || (!cur.is_capital && (s.pop_total || 0) > (cur.pop_total || 0))) {
          state.capitalByActor.set(aid, s);
        }
      }
    }
  }
}

function detectDramaticChanges() {
  const ov = state.overview;
  const world = state.world;
  if (!ov || !world) return;

  const isFirst = !state.initializedEvents;
  const recentEvs = world.recent_events || [];
  const findRecentSeq = (entityId, keyword) => {
    const eid = entityId != null ? normId(entityId) : null;
    const kw = String(keyword || "").toLowerCase();
    for (let i = recentEvs.length - 1; i >= 0; i--) {
      const e = recentEvs[i];
      if (e.seq == null) continue;
      if (eid && e.primary_entity != null && normId(e.primary_entity) === eid) return e.seq;
      if (kw && (`${e.kind || ""} ${e.narration || ""}`.toLowerCase().includes(kw))) return e.seq;
    }
    return null;
  };

  // 1. Settlement Controller Flips (City Captures) & Newly Abandoned Ruins
  for (const s of ov.settlements || []) {
    const rid = normId(s.region_id);
    const aid = normId(s.controller_actor);
    const prevAid = state.prevControllers.get(rid);
    if (!isFirst && prevAid !== undefined && aid && prevAid !== aid) {
      const newOwner = state.actorMap.get(aid)?.name || s.controller_name || "A Sovereign";
      director.enqueueBreaking({
        tag: "CAPTURE",
        kicker: "TERRITORIAL SHIFT",
        title: `${newOwner} SEIZES ${s.name.toUpperCase()}!`,
        tone: "crimson",
        tx: s.x,
        ty: s.y,
        sfx: "war",
        seq: findRecentSeq(s.region_id, s.name),
        tick: world.tick ?? 0,
        kind: "settlement_captured",
        primary_entity: s.region_id,
        region_name: s.name,
        bubble: { speaker: s.name, text: `Banners raised for ${newOwner}!`, kind: "siege" },
      });
    }
    state.prevControllers.set(rid, aid);

    const isAband = Boolean(s.abandoned === true);
    if (!isFirst && isAband && !state.prevAbandoned.has(rid)) {
      director.enqueueBreaking({
        tag: "RUIN",
        kicker: "SETTLEMENT ABANDONED",
        title: `${s.name.toUpperCase()} FALLS INTO RUIN`,
        tone: "amber",
        tx: s.x,
        ty: s.y,
        sfx: "breaking",
        seq: findRecentSeq(s.region_id, s.name),
        tick: world.tick ?? 0,
        kind: "settlement_abandoned",
        primary_entity: s.region_id,
        region_name: s.name,
      });
    }
    if (isAband) state.prevAbandoned.add(rid);
  }

  // 2. Newly Discovered Tech Blueprints
  for (const bp of state.tech?.blueprints || []) {
    const id = normId(bp.id);
    if (!isFirst && !state.seenBlueprintIds.has(id)) {
      director.enqueueBreaking({
        tag: "TECH",
        kicker: `${bp.domain_label || "INVENTION"} BREAKTHROUGH`,
        title: `${bp.inventor_name || "An Artisan"} INVENTS ${bp.name.toUpperCase()} IN ${bp.origin_region_name}!`,
        tone: "tech",
        tx: bp.origin_x,
        ty: bp.origin_y,
        sfx: "tech",
        seq: findRecentSeq(bp.origin_region_id, bp.name),
        tick: bp.discovered_tick ?? world.tick ?? 0,
        kind: "tech_blueprint_discovered",
        primary_entity: bp.origin_region_id ?? null,
        region_name: bp.origin_region_name || null,
        bubble: { speaker: bp.inventor_name || "INVENTOR", text: `Breakthrough! Blueprint forged: ${bp.name}`, kind: "tech" },
      });
    }
    state.seenBlueprintIds.add(id);
  }

  // 3. New Skirmishes / Militia Clashes
  for (const sk of ov.skirmishes || []) {
    const id = normId(sk.id);
    if (!isFirst && !state.seenSkirmishIds.has(id)) {
      director.enqueueBreaking({
        tag: "CLASH",
        kicker: "FRONTIER SKIRMISH",
        title: shortText(sk.summary || `Militia clash erupts (${sk.terrain_note || "chokepoint"})!`, 92),
        tone: "crimson",
        tx: sk.x,
        ty: sk.y,
        sfx: "war",
        seq: findRecentSeq(sk.attacker_actor_id, "skirmish"),
        tick: sk.tick ?? world.tick ?? 0,
        kind: "chokepoint_skirmish",
        primary_entity: sk.attacker_actor_id ?? null,
        bubble: { speaker: "SKIRMISH", text: shortText(sk.summary || "Steel clashes on the pass!", 80), kind: "siege" },
      });
      const [wx, wz] = stage.tileToWorld(sk.x, sk.y);
      stage.spawnClashSpark(wx, stage.sampleHeight(sk.x, sk.y) + 1.2, wz);
    }
    state.seenSkirmishIds.add(id);
  }

  // 4. First Contacts
  for (const fc of ov.first_contacts || []) {
    const key = `${fc.actor_a}-${fc.actor_b}-${fc.tick}`;
    if (!isFirst && !state.seenFirstContactKeys.has(key)) {
      director.enqueueBreaking({
        tag: "CONTACT",
        kicker: "FIRST CONTACT",
        title: `${fc.actor_a_name} & ${fc.actor_b_name} MAKE FIRST CONTACT!`,
        tone: "amber",
        tx: fc.x,
        ty: fc.y,
        sfx: "breaking",
        seq: findRecentSeq(fc.actor_a, "contact"),
        tick: fc.tick ?? world.tick ?? 0,
        kind: "first_contact",
        primary_entity: fc.actor_a ?? null,
      });
    }
    state.seenFirstContactKeys.add(key);
  }

  // 5. Launch 3D Luminous Order Arcs on newly dispatched Couriers, Convoys, Levies, Pioneers!
  for (const cr of collectOverlandCouriers(ov, world)) {
    if (!isFirst && !state.seenCourierIds.has(cr.id)) {
      const cap = state.capitalByActor.get(cr.senderActorId);
      const tgt = state.capitalByActor.get(cr.receiverActorId);
      const fx = cr.fromX ?? cap?.x;
      const fy = cr.fromY ?? cap?.y;
      const tx = cr.toX ?? tgt?.x;
      const ty = cr.toY ?? tgt?.y;
      if (fx != null && fy != null && tx != null && ty != null) {
        stage.launchOrderArc(fx, fy, tx, ty, "#ffd866");
        audio.playQuillScratch();
      }
    }
    state.seenCourierIds.add(cr.id);
  }

  for (const lv of ov.levies || []) {
    const lid = normId(lv.id);
    if (!isFirst && !state.seenLevyIds.has(lid)) {
      const cap = state.capitalByActor.get(normId(lv.actor_id));
      const her = getFactionHeraldry(state.actorMap.get(normId(lv.actor_id)) || lv.actor_id);
      if (cap) stage.launchOrderArc(cap.x, cap.y, lv.x, lv.y, her.primary);
    }
    state.seenLevyIds.add(lid);
  }

  for (const pc of ov.pioneer_convoys || []) {
    const pid = normId(pc.id);
    if (!isFirst && !state.seenPioneerIds.has(pid)) {
      const cap = state.capitalByActor.get(normId(pc.actor_id));
      if (cap && pc.target_x != null) {
        stage.launchOrderArc(cap.x, cap.y, pc.target_x, pc.target_y, "#4dd49b");
      }
    }
    state.seenPioneerIds.add(pid);
  }

  // 6. Notable World Events (Coups, Scars, Outbreaks + Diegetic World-Space Action Popups!)
  for (const ev of world.recent_events || []) {
    const seq = ev.seq ?? `${ev.tick}:${ev.kind}:${ev.narration}`;
    if (!isFirst && !state.seenEventSeqs.has(seq)) {
      const k = String(ev.kind || "").toLowerCase();
      const s = state.settlementMap.get(normId(ev.primary_entity));
      const tx = s?.x ?? null;
      const ty = s?.y ?? null;

      if (tx != null && ty != null) {
        if (k.includes("festival")) {
          livingLayer.spawnActionPopup(tx, ty, "🎉", `Festival in ${s.name}!`, "gold", 4800);
        } else if (k.includes("mint") || k.includes("coin")) {
          livingLayer.spawnActionPopup(tx, ty, "🪙", shortText(ev.narration || "Coin Minted", 34), "gold", 4400);
        } else if (k.includes("blueprint") || k.includes("tech") || k.includes("invent")) {
          livingLayer.spawnActionPopup(tx, ty, "⚙", shortText(ev.narration || "New Tech!", 36), "tech", 5000);
        } else if (k.includes("contagion") || k.includes("outbreak") || k.includes("pathogen")) {
          livingLayer.spawnActionPopup(tx, ty, "☣", `Outbreak in ${s.name}`, "war", 4800);
        } else if (k.includes("strike")) {
          livingLayer.spawnActionPopup(tx, ty, "✊", `Workers Striking`, "war", 4500);
        } else if (k.includes("seam") || k.includes("prospect")) {
          livingLayer.spawnActionPopup(tx, ty, "⛏", shortText(ev.narration || "Seam Prospected", 34), "eco", 4400);
        } else if (k.includes("reed") || k.includes("harvest") || k.includes("trial")) {
          livingLayer.spawnActionPopup(tx, ty, "🌿", shortText(ev.narration || "Ecological Trial", 34), "eco", 4200);
        }
      }

      if (k.includes("coup") || k.includes("scar") || k.includes("exile") || k.includes("mutin")) {
        director.enqueueBreaking({
          tag: "CRISIS",
          kicker: String(ev.kind || "EVENT").replace(/_/g, " ").toUpperCase(),
          title: shortText(ev.narration || "Crisis strikes the basin!", 96),
          tone: "crimson",
          tx: s?.x ?? 128,
          ty: s?.y ?? 128,
          sfx: "war",
          seq: ev.seq ?? null,
          tick: ev.tick ?? state.world?.tick ?? 0,
          kind: ev.kind || "crisis",
          narration: ev.narration || "",
          primary_entity: ev.primary_entity ?? null,
          region_name: s?.name || null,
        });
      }
    }
    state.seenEventSeqs.add(seq);
  }

  // 7. AI Sovereign Order Outcomes -> Fire 3D Decree Beams + Floating Decree Popups!
  for (const a of world.actors || []) {
    const aid = normId(a.id);
    const cap = state.capitalByActor.get(aid);
    const her = getFactionHeraldry(a);
    for (const rec of a.recent_order_outcomes || []) {
      const oKey = `${aid}:${rec.tick}:${rec.order_id ?? rec.verb}:${rec.accepted}`;
      if (!isFirst && !state.seenOrderOutcomeKeys.has(oKey) && rec.accepted !== false) {
        const verb = String(rec.verb || rec.action || "decree").replace(/_/g, " ");
        const tgtSett = rec.target_region != null ? state.settlementMap.get(normId(rec.target_region)) : cap;
        const tx = tgtSett?.x ?? cap?.x;
        const ty = tgtSett?.y ?? cap?.y;
        if (tx != null && ty != null) {
          livingLayer.spawnActionPopup(tx, ty, "✦", `${a.name}: ${verb}`, "decree", 4600);
          if (cap && (cap.x !== tx || cap.y !== ty)) {
            stage.launchOrderArc(cap.x, cap.y, tx, ty, her.secondary || "#ffd452");
          }
        }
      }
      state.seenOrderOutcomeKeys.add(oKey);
    }
  }

  state.initializedEvents = true;
}

function updateLiveHeader() {
  if (!state.world) return;
  const tick = state.world.tick ?? state.overview?.tick ?? 0;
  const seasonKey = normalizeSeason(state.world.season ?? state.overview?.season);
  const seasonLabel = SEASON_PRESETS[seasonKey]?.label || "DRY";
  const dl = computeDaylightPhase(tick);
  const paused = Boolean(state.world.paused);

  const badge = $("live-badge");
  if (badge) badge.classList.toggle("paused", paused && !state.replayActive);
  const modePrefix = state.replayActive ? "REPLAY" : paused ? "PAUSED" : "LIVE";
  $("live-status-text").textContent = `${modePrefix} · T${tick} · ${seasonLabel} · ${dl.icon} ${dl.label}`;

  stage.setSeason(seasonKey);
  audio.setSeason(seasonKey);
}

async function refreshAll(force = false) {
  const now = performance.now();
  if (state.replayActive) return;
  if (state.refreshInFlight) return;
  if (!force && now - state.lastFullFetchMs < 900) return;

  state.refreshInFlight = true;
  try {
    const [world, overview, economy, tech, conflict, thoughts, chronicles] = await Promise.all([
      apiGet("/v1/spectator/world"),
      apiGet("/v1/spectator/worldmap/overview"),
      apiGet("/v1/spectator/economy").catch(() => null),
      apiGet("/v1/spectator/tech").catch(() => null),
      apiGet("/v1/spectator/conflict").catch(() => null),
      apiGet("/v1/spectator/thoughts?limit=40").catch(() => []),
      apiGet("/v1/spectator/chronicles?limit=16").catch(() => ({ dispatches: [] })),
    ]);

    // Guard again in case Instant Replay was started while fetches were in flight
    if (state.replayActive) return;

    state.world = world;
    state.overview = overview;
    recordReplayBufferFrame(world, overview);
    if (economy) state.economy = economy;
    if (tech) state.tech = tech;
    if (conflict) state.conflict = conflict;
    if (Array.isArray(thoughts)) {
      state.thoughts = thoughts.slice().sort((a, b) => (b.tick || 0) - (a.tick || 0) || (b.id || 0) - (a.id || 0));
    }
    if (chronicles && Array.isArray(chronicles.dispatches)) {
      const hadSeed = state.seenDispatchKeys.size > 0 || state.initializedEvents;
      for (const d of chronicles.dispatches) {
        const dKey = dispatchKeyOf(d);
        if (!state.seenDispatchKeys.has(dKey)) {
          state.seenDispatchKeys.add(dKey);
          if (hadSeed && d?.headline) {
            speakPlayByPlay(`Chronicler dispatch: ${d.headline}`);
          }
        }
      }
      state.dispatches = chronicles.dispatches;
    }

    state.lastFullFetchMs = performance.now();
    state.lastTickFetched = world.tick ?? -1;

    indexWorldAndOverview();
    updateLiveHeader();

    // Update 3D diorama
    stage.sync(world, overview, state.conflict, state.tech);

    // Prefetch town workplaces & living citizens for up to 6 active settlements + adopted citizen's town (cached 15s)
    const activeTowns = (overview.settlements || [])
      .filter((s) => !s.abandoned && (s.pop_total || 0) > 0)
      .sort((a, b) => (b.controller_actor ? 1 : 0) - (a.controller_actor ? 1 : 0) || (b.pop_total || 0) - (a.pop_total || 0))
      .slice(0, 6);
    const townIdsToFetch = new Set(activeTowns.map((s) => normId(s.region_id)));
    if (state.adoptedCitizen?.region_id != null) {
      townIdsToFetch.add(normId(state.adoptedCitizen.region_id));
    }
    await Promise.all(Array.from(townIdsToFetch).map((rid) => fetchTownDetail(rid)));
    if (state.replayActive) return;

    const townDetailMap = new Map();
    for (const [k, v] of state.townCache.entries()) {
      if (v && v.data) townDetailMap.set(k, v.data);
    }

    // Update Show-Don't-Tell Living World Layer (instanced biome foliage, multi-building town sprawls, 3D river dams, walking citizens, herds, AI halos)
    livingLayer.rebuildEnvironmentProps(overview);
    livingLayer.rebuildTownSprawls(
      overview,
      townDetailMap,
      state.economy,
      world,
      (actorOrId, fallback, name) => getFactionHeraldry(state.actorMap.get(normId(actorOrId)) || actorOrId, fallback, name),
      normId
    );
    livingLayer.rebuildRiverDams(overview, world, normId);
    livingLayer.syncLivingActors(
      overview,
      townDetailMap,
      world,
      (actorOrId, fallback, name) => getFactionHeraldry(state.actorMap.get(normId(actorOrId)) || actorOrId, fallback, name),
      normId
    );

    // Record per-actor live mind stream state from world snapshot
    for (const a of world.actors || []) {
      if (a.activity) recordActorMindStream(normId(a.id), a.activity);
    }

    // Update 2D PiP & HUD
    updatePipTerrainCache(overview);
    detectDramaticChanges();
    renderLeaderboard();
    renderWarScorebug();
    renderLiveEventFeed();
    renderChyron();
    renderLiveBeatsBar();
    refreshAdoptedCitizenState();
    if (state.mindsOpen) renderLiveMindsDrawer();
    if (state.inspectedEntity) renderEntityInspector(state.inspectedEntity);
    if (state.epistemicLensActorId != null) {
      fetchEpistemicLens(state.epistemicLensActorId, false);
    } else {
      updateEpistemicLensUi();
    }

    if (director.mode === "SOVEREIGN_POV" && director.activeActorId) {
      const activeActor = state.actorMap.get(director.activeActorId);
      if (activeActor) renderSovereignPovCard(activeActor);
    }
  } catch (err) {
    if (err.message !== "auth_required") {
      console.warn("[broadcast] refresh error:", err);
    }
  } finally {
    state.refreshInFlight = false;
  }
}

function linkifyMindEntities(rawText) {
  let out = esc(rawText || "");
  // Highlight clickable e<N> region references inside live AI thoughts
  out = out.replace(/\be(\d+)\b/g, (full, num) => {
    const s = state.settlementMap.get(String(num));
    if (!s) return full;
    return `<button type="button" class="mind-entity-link" data-jump-x="${s.x}" data-jump-y="${s.y}" data-jump-label="${esc(s.name)}">${full}·${esc(s.name)}</button>`;
  });
  return out;
}

function toggleLiveMindsDrawer(forceState = null) {
  state.mindsOpen = forceState != null ? Boolean(forceState) : !state.mindsOpen;
  const drawer = $("live-minds-drawer");
  if (drawer) drawer.classList.toggle("hidden", !state.mindsOpen);
  const btn = $("btn-minds");
  if (btn) btn.classList.toggle("active", state.mindsOpen);
  if (state.mindsOpen) renderLiveMindsDrawer();
}

function renderLiveMindsDrawer() {
  const drawer = $("live-minds-drawer");
  const grid = $("live-minds-grid");
  if (!drawer || !grid || !state.world) return;
  drawer.classList.toggle("compare-mode", state.mindsCompare);
  $("btn-minds-compare")?.classList.toggle("active", state.mindsCompare);

  const actors = (state.world.actors || []).filter((a) => a.active);
  const streamingCount = actors.filter((a) => {
    const st = String(state.mindStreams.get(normId(a.id))?.state || a.activity?.state || "").toLowerCase();
    return st === "thinking" || st === "tool";
  }).length;
  const subEl = $("minds-status-sub");
  if (subEl) {
    subEl.textContent = streamingCount > 0 ? `${streamingCount} STREAMING LIVE` : `${actors.length} SOVEREIGNS WATCHING`;
  }

  // Remember scroll position for each stream box so manual scroll isn't fought
  const prevScroll = new Map();
  for (const box of grid.querySelectorAll(".mind-stream-box[data-aid]")) {
    const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 28;
    prevScroll.set(box.dataset.aid, { top: box.scrollTop, nearBottom });
  }

  const crises = state.world.crises || [];
  const allDossiers = Array.isArray(state.world.rival_dossiers) ? state.world.rival_dossiers : [];
  const cardsHtml = [];

  for (const a of actors) {
    const aid = normId(a.id);
    const her = getFactionHeraldry(a);
    const ms = state.mindStreams.get(aid) || {};
    const parsedAct = parseActivityMind(a.activity);
    const st = String(ms.state || a.activity?.state || "sleeping").toLowerCase();
    const isLive = st === "thinking" || st === "tool";
    const model = String(ms.model || a.activity?.model || "AI").split(":")[0];
    const step = ms.step ?? a.activity?.step;
    const maxSteps = ms.maxSteps ?? a.activity?.max_steps;
    const tps = ms.tps ?? parsedAct.tps;

    const pillCls = st === "thinking" ? "thinking" : st === "tool" ? "tool" : "sleeping";
    const pillTxt =
      st === "thinking"
        ? `● THINKING${tps ? ` · ${tps.toFixed(1)} t/s` : ""}`
        : st === "tool"
          ? `⚙ EXECUTING${step ? ` ${step}/${maxSteps || 8}` : ""}`
          : "○ WATCHING";

    // Detect active epistemic deception blinding this sovereign!
    const deception = crises.find(
      (c) =>
        String(c.kind || "").toLowerCase().includes("deception") &&
        String(c.summary || "").toLowerCase().includes(String(a.name || "").toLowerCase())
    );

    const latestThought = state.thoughts.find((t) => normId(t.actor_id) === aid);
    const liveReasoning = ms.reasoning || parsedAct.reasoning || "";
    const displayReasoning = liveReasoning || (latestThought ? `[T${latestThought.tick}] ${latestThought.body}` : "Awaiting next wake-up deliberation…");
    const cmdTxt = ms.command || parsedAct.command || "";
    const resTxt = ms.result || parsedAct.result || "";
    const resErr = resTxt.startsWith("[ERR]") || resTxt.includes("rc=1");
    const cap = state.capitalByActor.get(aid);

    // Phase 3: CoALA Theory-of-Mind rival trust chips (omitted cleanly when absent)
    const actorDossiers = allDossiers.filter((d) => d && normId(d.owner_actor) === aid);
    let tomChipsHtml = "";
    if (actorDossiers.length > 0) {
      const chips = actorDossiers.slice(0, 4).map((d) => {
        const rivalActor = state.actorMap.get(normId(d.rival_actor));
        const rivalName = d.rival_name || rivalActor?.name || `Actor ${d.rival_actor ?? "?"}`;
        const trust = Number(d.trust_score ?? 0);
        const trustNum = Number.isFinite(trust) ? trust : 0;
        const trustStr = `${trustNum >= 0 ? "+" : ""}${trustNum.toFixed(2)}`;
        const kept = Number(d.promises_kept ?? 0);
        const broken = Number(d.promises_broken ?? 0);
        const lies = Number(d.suspected_lies ?? 0);
        const toneCls = trustNum >= 0.25 ? "tom-pos" : trustNum <= -0.25 ? "tom-neg" : "tom-mid";
        const needsStr = Array.isArray(d.inferred_needs) && d.inferred_needs.length
          ? `Needs: ${d.inferred_needs.join(", ")}`
          : "";
        const hypStr = d.strategic_hypothesis ? `Hypothesis: ${d.strategic_hypothesis}` : "";
        const tip = [hypStr, needsStr, lies > 0 ? `Suspected lies: ${lies}` : ""].filter(Boolean).join(" · ");
        return `<span class="mind-tom-chip ${toneCls}" title="${esc(tip || `ToM dossier vs ${rivalName}`)}">ToM vs ${esc(rivalName)}: ${esc(trustStr)} · Kept ${kept} / Broken ${broken}${lies > 0 ? ` · ⚠ ${lies}L` : ""}</span>`;
      });
      tomChipsHtml = `<div class="mind-tom-row">${chips.join("")}</div>`;
    }

    cardsHtml.push(`
      <article class="mind-card ${isLive ? "is-live" : ""}">
        <div class="mind-card-head">
          <div class="mind-actor-id">
            <img src="${esc(her.crestDataUrl)}" alt="" />
            <span class="mind-actor-name" style="color:${esc(her.secondary)}">${esc(a.name)}</span>
            <span class="mind-model-tag">${esc(model)}</span>
          </div>
          <span class="mind-state-pill ${pillCls}">${esc(pillTxt)}</span>
        </div>
        ${deception ? `<div class="mind-deception-alert">⚠ BLINDED BY LIE: ${esc(shortText(deception.summary, 120))}</div>` : ""}
        <div class="mind-stream-box" data-aid="${esc(aid)}">${linkifyMindEntities(displayReasoning)}${st === "thinking" ? '<span class="mind-cursor"></span>' : ""}</div>
        ${tomChipsHtml}
        ${
          cmdTxt
            ? `<div class="mind-cmd-strip">&gt; ${esc(shortText(cmdTxt, 150))}${
                resTxt ? `<div class="mind-res-strip ${resErr ? "is-err" : ""}">${esc(shortText(resTxt, 140))}</div>` : ""
              }</div>`
            : ""
        }
        <div class="mind-card-foot">
          <span>🪙 ${fmtCompact(a.currency?.treasury_coin ?? 0)} ${esc(a.currency?.code || "")} · FX ${(a.currency?.fx_vs_salvage ?? 1).toFixed(2)} · Dec ${a.decrees_used ?? 0}/${a.decrees_cap ?? 8}</span>
          ${cap ? `<button type="button" class="minds-ctrl-btn" data-jump-x="${cap.x}" data-jump-y="${cap.y}" data-jump-label="${esc(cap.name)}">📍 ${esc(cap.name)}</button>` : ""}
        </div>
      </article>
    `);
  }

  grid.innerHTML = cardsHtml.join("");

  // Restore scroll positions (auto-follow bottom while streaming)
  for (const box of grid.querySelectorAll(".mind-stream-box[data-aid]")) {
    const prev = prevScroll.get(box.dataset.aid);
    if (!prev || prev.nearBottom) box.scrollTop = box.scrollHeight;
    else box.scrollTop = prev.top;
  }

  // Wire clickable map jump chips inside Mind Stream cards
  for (const btn of grid.querySelectorAll("[data-jump-x]")) {
    btn.onclick = () => {
      const tx = Number(btn.dataset.jumpX);
      const ty = Number(btn.dataset.jumpY);
      const lbl = btn.dataset.jumpLabel || "Focus";
      director.setAuto(false);
      director._hideAllModeCards();
      stage.focusTile(tx, ty, 24, 0.56);
      director._setCaption("MIND FOCUS", "pov", `Inspecting ${lbl} from live AI reasoning`);
    };
  }
}

function handleStageClickInspect(clientX, clientY) {
  if (!state.overview) return;

  // Screen-space projection picking (pixel-exact across mountain peaks, tall sprites, and dual split-screen!)
  let best = null;
  let bestPx = 64;

  const testCand = (tx, ty, yOff, cand) => {
    const [wx, wz] = stage.tileToWorld(tx, ty);
    const wy = Math.max(WATER_LEVEL + 0.25, stage.sampleHeight(tx, ty)) + yOff;
    const scr = stage.projectToScreen(wx, wy, wz);
    if (!scr) return;
    const d = Math.hypot(scr.x - clientX, scr.y - clientY);
    if (d < bestPx) {
      bestPx = d;
      best = cand;
    }
  };

  for (const s of state.overview.settlements || []) {
    testCand(s.x, s.y, 1.8, { kind: "settlement", id: normId(s.region_id), data: s });
  }
  for (const sm of state.overview.seams || []) {
    testCand(sm.x, sm.y, 0.9, { kind: "seam", id: String(sm.id), data: sm });
  }
  for (const cv of state.overview.trade_convoys || []) {
    testCand(cv.x, cv.y, 0.8, { kind: "convoy", id: String(cv.id), data: cv });
  }
  for (const sp of state.overview.scouts || []) {
    testCand(sp.x, sp.y, 0.8, { kind: "scout", id: String(sp.id), data: sp });
  }
  for (const lv of state.overview.levies || []) {
    testCand(lv.x, lv.y, 1.0, { kind: "levy", id: String(lv.id), data: lv });
  }

  if (best) {
    state.inspectedEntity = best;
    renderEntityInspector(best);
  } else {
    state.inspectedEntity = null;
    $("entity-inspector")?.classList.add("hidden");
  }
}

function renderEntityInspector(item) {
  const panel = $("entity-inspector");
  if (!panel || !item) return;
  panel.classList.remove("hidden");

  const kindEl = $("ei-kind");
  const titleEl = $("ei-title");
  const bodyEl = $("ei-body");
  const actEl = $("ei-actions");

  if (item.kind === "settlement") {
    const s = state.settlementMap.get(item.id) || item.data;
    const town = state.townCache.get(item.id)?.data;
    const wh = (state.economy?.warehouses || []).find((w) => normId(w.region_id) === item.id);
    const quotes = wh?.quotes || [];
    const stockOf = (code) => quotes.find((q) => q.code === code)?.stock ?? "—";
    kindEl.textContent = s.abandoned ? "RUIN" : "CITY";
    titleEl.textContent = `${s.name} (${s.controller_name || "Independent"})`;

    // Notable living citizens mini-list with clickable [📌 Adopt] buttons
    const rawPeople = Array.isArray(town?.people)
      ? town.people
      : Array.isArray(town?.citizens)
      ? town.citizens
      : [];
    const notable = pickNotableCitizens(rawPeople, 3);
    let citizensHtml = "";
    if (!s.abandoned) {
      if (!town) {
        citizensHtml = `<div class="ei-citizens-wrap"><div class="ei-citizens-head">NOTABLE CITIZENS</div><div class="ei-citizen-sub">Loading town roster…</div></div>`;
        fetchTownDetail(item.id).then((loaded) => {
          if (loaded && state.inspectedEntity?.kind === "settlement" && state.inspectedEntity.id === item.id) {
            renderEntityInspector(state.inspectedEntity);
          }
        });
      } else if (notable.length > 0) {
        const adoptedId = state.adoptedCitizen ? String(state.adoptedCitizen.id) : null;
        citizensHtml = `
          <div class="ei-citizens-wrap">
            <div class="ei-citizens-head">NOTABLE CITIZENS · CLICK TO TRACK</div>
            ${notable
              .map((p, idx) => {
                const isPinned = adoptedId != null && String(p.id) === adoptedId;
                const roleStr = [p.emergent_title || p.role || "Citizen", p.workplace_name].filter(Boolean).join(" · ");
                return `
                  <div class="ei-citizen-row">
                    <div class="ei-citizen-info">
                      <div class="ei-citizen-name">${esc(p.name || `Citizen #${p.id}`)}</div>
                      <div class="ei-citizen-sub">${esc(roleStr)} · ☺${Math.round(p.mood ?? 0)}</div>
                    </div>
                    <button type="button" class="ei-adopt-btn ${isPinned ? "adopted" : ""}" data-adopt-idx="${idx}">${isPinned ? "✓ Adopted" : "📌 Adopt"}</button>
                  </div>
                `;
              })
              .join("")}
          </div>
        `;
      }
    }

    bodyEl.innerHTML = `
      <div class="ei-kv-grid">
        <div class="ei-kv">Pop: <strong>${s.pop_total || 0}</strong></div>
        <div class="ei-kv">Mood: <strong>${town?.summary?.avg_mood ?? "—"}</strong></div>
        <div class="ei-kv">Workplaces: <strong>${town?.workplaces?.length ?? "—"}</strong></div>
        <div class="ei-kv">Sick: <strong>${town?.summary?.sick_count ?? 0}</strong></div>
        <div class="ei-kv">Bread/Grain: <strong>${stockOf("bread")} / ${stockOf("grain")}</strong></div>
        <div class="ei-kv">Iron/Tools: <strong>${stockOf("iron_ingot")} / ${stockOf("tools")}</strong></div>
      </div>
      ${citizensHtml}
    `;
    bodyEl.querySelectorAll(".ei-adopt-btn[data-adopt-idx]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const p = notable[Number(btn.dataset.adoptIdx)];
        if (p) {
          adoptCitizen(p, item.id, town?.region_name || s.name);
          renderEntityInspector(item);
        }
      });
    });
    actEl.innerHTML = `
      <button type="button" class="minds-ctrl-btn" id="ei-btn-lock">📍 Focus Camera</button>
      ${s.controller_actor ? `<button type="button" class="minds-ctrl-btn" id="ei-btn-mind">🧠 View Live Mind</button>` : ""}
    `;
    $("ei-btn-lock")?.addEventListener("click", () => {
      director.setAuto(false);
      stage.focusTile(s.x, s.y, 23, 0.56);
    });
    $("ei-btn-mind")?.addEventListener("click", () => toggleLiveMindsDrawer(true));
  } else if (item.kind === "seam") {
    const sm = (state.overview?.seams || []).find((x) => String(x.id) === item.id) || item.data;
    kindEl.textContent = "SEAM";
    titleEl.textContent = sm.name || `${sm.kind_name} Vein`;
    bodyEl.innerHTML = `
      <div class="ei-kv-grid">
        <div class="ei-kv">Mineral: <strong>${esc(sm.kind_name)}</strong></div>
        <div class="ei-kv">Richness: <strong>${fmtCompact(sm.richness_total)}</strong></div>
        <div class="ei-kv">Deep Shafts: <strong>${sm.deep_prospects || 0}/3</strong></div>
        <div class="ei-kv">Claimed: <strong>${esc(sm.claimed_by_name || "Wilderness")}</strong></div>
      </div>
    `;
    actEl.innerHTML = `<button type="button" class="minds-ctrl-btn" id="ei-btn-lock">📍 Focus Seam</button>`;
    $("ei-btn-lock")?.addEventListener("click", () => { director.setAuto(false); stage.focusTile(sm.x, sm.y, 24, 0.56); });
  } else if (item.kind === "convoy") {
    const cv = (state.overview?.trade_convoys || []).find((x) => String(x.id) === item.id) || item.data;
    kindEl.textContent = cv.is_bullion_settlement ? "BULLION" : "CONVOY";
    titleEl.textContent = `${cv.qty} ${cv.commodity_label || cv.commodity}`;
    bodyEl.innerHTML = `
      <div class="ei-kv-grid">
        <div class="ei-kv">Mode: <strong>${esc(cv.mode || "wagon")}</strong></div>
        <div class="ei-kv">Pos: <strong>${Math.round(cv.x)}, ${Math.round(cv.y)}</strong></div>
      </div>
    `;
    actEl.innerHTML = `<button type="button" class="minds-ctrl-btn" id="ei-btn-lock">📍 Track Convoy</button>`;
    $("ei-btn-lock")?.addEventListener("click", () => { director.setAuto(false); stage.focusTile(cv.x, cv.y, 22, 0.55); });
  } else {
    const d = item.data;
    kindEl.textContent = item.kind.toUpperCase();
    titleEl.textContent = d.name || `${item.kind} #${item.id}`;
    bodyEl.innerHTML = `<div>Coordinates: <strong>${Math.round(d.x)}, ${Math.round(d.y)}</strong> · Status: <strong>${esc(d.status || "active")}</strong></div>`;
    actEl.innerHTML = `<button type="button" class="minds-ctrl-btn" id="ei-btn-lock">📍 Focus</button>`;
    $("ei-btn-lock")?.addEventListener("click", () => { director.setAuto(false); stage.focusTile(d.x, d.y, 23, 0.56); });
  }
}

function renderLiveEventFeed() {
  const list = $("live-feed-list");
  if (!list || !state.world || !state.overview) return;

  const items = [];
  const seenText = new Set();

  // Pull newest interesting real world events
  const evs = (state.world.recent_events || []).slice().sort((a, b) => (b.tick || 0) - (a.tick || 0) || (b.seq || 0) - (a.seq || 0));
  for (const ev of evs) {
    if (items.length >= 3) break;
    const raw = String(ev.narration || "").trim();
    if (!raw || raw.length < 8) continue;
    const k = String(ev.kind || "").toLowerCase();
    // Skip noisy low-signal decay/routine lines
    if (k.includes("decay") || k.includes("heartbeat")) continue;
    const short = shortText(raw, 68);
    if (seenText.has(short)) continue;
    seenText.add(short);

    let ico = "✦";
    let tone = "gold";
    if (k.includes("festival")) { ico = "🎉"; tone = "gold"; }
    else if (k.includes("blueprint") || k.includes("tech") || k.includes("invent") || k.includes("grid")) { ico = "⚙"; tone = "tech"; }
    else if (k.includes("skirmish") || k.includes("siege") || k.includes("levy") || k.includes("coup") || k.includes("outbreak")) { ico = "⚔"; tone = "war"; }
    else if (k.includes("mint") || k.includes("trade") || k.includes("convoy")) { ico = "🪙"; tone = "gold"; }
    else if (k.includes("reed") || k.includes("seam") || k.includes("harvest") || k.includes("trial") || k.includes("pioneer")) { ico = "🌿"; tone = "eco"; }

    const sett = state.settlementMap.get(normId(ev.primary_entity));
    items.push({
      seq: ev.seq ?? null,
      tick: ev.tick ?? state.world.tick ?? 0,
      kind: ev.kind || "event",
      narration: raw,
      primary_entity: ev.primary_entity ?? null,
      region_name: sett?.name || null,
      ico,
      tone,
      text: short,
      tx: sett?.x ?? null,
      ty: sett?.y ?? null,
    });
  }

  // Top up with latest Chronicler dispatches if fewer than 3
  for (const d of state.dispatches || []) {
    if (items.length >= 3) break;
    const hl = shortText(d.headline || "", 66);
    if (!hl || seenText.has(hl)) continue;
    seenText.add(hl);
    items.push({
      seq: null,
      tick: d.tick_to ?? d.to_tick ?? d.tick ?? state.world.tick ?? 0,
      kind: "chronicle_dispatch",
      narration: d.headline || d.body || hl,
      primary_entity: null,
      region_name: null,
      ico: "📜",
      tone: "gold",
      text: hl,
      tx: null,
      ty: null,
    });
  }

  list.innerHTML = "";
  if (items.length === 0) {
    list.innerHTML = `<div class="live-feed-item"><span class="live-feed-ico">◈</span><span class="live-feed-txt">Observing the basin…</span></div>`;
    return;
  }
  for (const it of items) {
    const row = document.createElement("div");
    row.className = `live-feed-item tone-${it.tone}`;

    const main = document.createElement("div");
    main.className = "live-feed-main";
    main.innerHTML = `<span class="live-feed-ico">${it.ico}</span><span class="live-feed-txt"><span class="live-feed-tick">T${it.tick}</span>${esc(it.text)}</span>`;
    main.onclick = () => {
      if (it.tx != null && it.ty != null) {
        director.setAuto(false);
        director._hideAllModeCards();
        stage.focusTile(it.tx, it.ty, 25, 0.56);
        director._setCaption("EVENT", "", it.text);
      }
    };

    const whyBtn = document.createElement("button");
    whyBtn.type = "button";
    whyBtn.className = "live-feed-why-btn obs-hide";
    whyBtn.title = "Trace causal provenance DAG for this event";
    whyBtn.textContent = "↗ Why?";
    whyBtn.onclick = (e) => {
      e.stopPropagation();
      openCausalModal(it);
    };

    row.appendChild(main);
    row.appendChild(whyBtn);
    list.appendChild(row);
  }
}

function renderLiveBeatsBar() {
  const bar = $("live-beats-bar");
  if (!bar || !state.overview || !state.world) return;
  const chips = [];

  // 1. Active Capitals / Towns
  const settlements = (state.overview.settlements || []).filter((s) => !s.abandoned);
  for (const s of settlements.slice(0, 4)) {
    const aid = normId(s.controller_actor);
    const actor = aid ? state.actorMap.get(aid) : null;
    const actSt = String(actor?.activity?.state || "").toLowerCase();
    const isThinking = actSt === "thinking" || actSt === "tool";
    chips.push({
      key: `town:${s.region_id}`,
      label: `${isThinking ? "🧠" : s.controller_actor ? "🏛" : "🏘"} ${s.name} (${s.pop_total || 0})`,
      cls: isThinking ? "thinking-beat" : "",
      onClick: () => {
        director.setAuto(false);
        director._hideAllModeCards();
        stage.focusTile(s.x, s.y, 24, 0.56);
        director._setCaption("FOCUS", "", `${s.name} · ${s.controller_name || "Independent"} (${s.pop_total || 0} pop)`);
      },
    });
  }

  // 2. Active Scout / Convoy / Levy
  const scout = (state.overview.scouts || [])[0];
  if (scout) {
    chips.push({
      key: `scout:${scout.id}`,
      label: `🔍 Scout #${scout.id}`,
      cls: "",
      onClick: () => {
        director.setAuto(false);
        director._hideAllModeCards();
        stage.focusTile(scout.x, scout.y, 24, 0.56);
        director._setCaption("SCOUT", "", `Tracking Scout Expedition #${scout.id}`);
      },
    });
  }

  // 3. One-click Dual-Viewport Split-Screen toggle
  if (buildSplitScreenScenario()) {
    chips.push({
      key: "split:vs",
      label: director.mode === "SPLIT_SCREEN" ? "⚡ EXIT SPLIT" : "⚡ SPLIT CAM",
      cls: director.mode === "SPLIT_SCREEN" ? "active-beat" : "",
      onClick: () => {
        if (director.mode === "SPLIT_SCREEN") {
          director.forcedMode = "AUTO";
          director._enterCruise(performance.now());
        } else {
          director.forcedMode = "SPLIT";
          director._enterSplitScreen(performance.now());
        }
        renderLiveBeatsBar();
      },
    });
  }

  bar.innerHTML = "";
  for (const ch of chips) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `beat-chip ${ch.cls}`;
    btn.textContent = ch.label;
    btn.onclick = ch.onClick;
    bar.appendChild(btn);
  }
}

let wsBackoffMs = 1000;
function connectWebSocket() {
  if (state.ws && (state.ws.readyState === WebSocket.OPEN || state.ws.readyState === WebSocket.CONNECTING)) {
    return;
  }
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const qs = state.token ? `?token=${encodeURIComponent(state.token)}` : "";
  const ws = new WebSocket(`${proto}://${location.host}/v1/spectator/stream${qs}`);
  state.ws = ws;

  ws.onopen = () => {
    state.wsConnected = true;
    wsBackoffMs = 1000;
  };

  ws.onmessage = (ev) => {
    try {
      const msg = JSON.parse(ev.data);
      if (msg.type === "tick") {
        refreshAll(false);
      } else if (msg.type === "activity" && msg.activity) {
        const aid = normId(msg.activity.actor_id);
        recordActorMindStream(aid, msg.activity);
        const actor = state.actorMap.get(aid);
        if (actor) {
          actor.activity = msg.activity;
          renderLeaderboard();
          renderLiveBeatsBar();
          if (state.mindsOpen) renderLiveMindsDrawer();
          const st = String(msg.activity.state || "").toLowerCase();
          if (st === "thinking" || st === "tool") {
            director.triggerThinkingPov(aid);
          }
          if (director.mode === "SOVEREIGN_POV" && director.activeActorId === aid) {
            renderSovereignPovCard(actor);
          }
        }
      } else if (msg.type === "thought" && msg.thought) {
        state.thoughts.unshift(msg.thought);
        if (state.thoughts.length > 50) state.thoughts.pop();
        if (state.mindsOpen) renderLiveMindsDrawer();
        const aid = normId(msg.thought.actor_id);
        const actor = state.actorMap.get(aid);
        if (actor && director.mode === "SOVEREIGN_POV" && director.activeActorId === aid) {
          renderSovereignPovCard(actor);
        }
        const cap = state.capitalByActor.get(aid);
        if (cap && actor) {
          addSpeechBubble(cap.x, cap.y, actor.name, shortText(msg.thought.body, 86), "thought", 9000);
        }
      } else if (msg.type === "chronicle_dispatch" && msg.dispatch) {
        state.dispatches.unshift(msg.dispatch);
        const dKey = dispatchKeyOf(msg.dispatch);
        if (!state.seenDispatchKeys.has(dKey)) {
          state.seenDispatchKeys.add(dKey);
          if (msg.dispatch.headline) {
            speakPlayByPlay(`Chronicler dispatch: ${msg.dispatch.headline}`);
          }
        }
        renderChyron();
      } else if (msg.type === "auto_paused" || msg.type === "auto_resumed") {
        refreshAll(true);
      }
    } catch {
      // Ignore malformed WS message
    }
  };

  ws.onclose = () => {
    state.wsConnected = false;
    setTimeout(connectWebSocket, wsBackoffMs);
    wsBackoffMs = Math.min(10000, wsBackoffMs * 1.6);
  };
}

// ---------------------------------------------------------------------------
// 9B. Phase 2 (v2.9): 3D Truth-vs-Belief Epistemic Fog Lens (B2)
// ---------------------------------------------------------------------------
function parseDeceptionValuesFromSummary(summary) {
  const txt = String(summary || "");
  // Match patterns like "believed 5293 vs truth 1023", "reported 5293 (actual 1023)", etc.
  const m1 = txt.match(/(?:believed|reported|ledger|claims?)\s*[:=]?\s*([0-9][0-9.,]*)\b[\s\S]{0,40}?\b(?:truth|actual|real|true|vs\.?)\s*[:=]?\s*([0-9][0-9.,]*)/i);
  if (m1) return { believed: m1[1], truth: m1[2] };
  const m2 = txt.match(/([0-9][0-9.,]*)\s*(?:vs\.?|instead of|actually)\s*([0-9][0-9.,]*)/i);
  if (m2) return { believed: m2[1], truth: m2[2] };
  return { believed: null, truth: null };
}

function synthesizeEpistemicLensFallback(actorIdStr) {
  const actor = state.actorMap.get(actorIdStr);
  const actorName = actor?.name || `Actor e${actorIdStr}`;
  const ov = state.overview || {};
  const world = state.world || {};

  const visionBubbles = [];
  const ownedRegionIds = new Set();
  const knownActorIds = new Set([Number(actorIdStr)]);

  // 1. Owned settlements (r=38)
  for (const s of ov.settlements || []) {
    if (!s.abandoned && normId(s.controller_actor) === actorIdStr) {
      ownedRegionIds.add(normId(s.region_id));
      visionBubbles.push({ x: Number(s.x) || 128, y: Number(s.y) || 128, radius: 38, kind: "settlement" });
    }
  }
  // 2. Land claims
  for (const lc of ov.land_claims || []) {
    if (normId(lc.actor_id) === actorIdStr) {
      visionBubbles.push({
        x: Number(lc.x) || 128,
        y: Number(lc.y) || 128,
        radius: Math.max(22, (Number(lc.radius) || 10) * 2.2),
        kind: "claim",
      });
    }
  }
  // 3. Active scouts (r=22)
  for (const sp of ov.scouts || []) {
    if (normId(sp.actor_id) === actorIdStr) {
      visionBubbles.push({ x: Number(sp.x) || 128, y: Number(sp.y) || 128, radius: 22, kind: "scout" });
    }
  }
  // 4. Active levies & pioneers belonging to this actor
  for (const lv of ov.levies || []) {
    if (normId(lv.actor_id) === actorIdStr && lv.status !== "demobilized") {
      visionBubbles.push({ x: Number(lv.x) || 128, y: Number(lv.y) || 128, radius: 20, kind: "levy" });
    }
  }
  for (const pc of ov.pioneer_convoys || []) {
    if (normId(pc.actor_id) === actorIdStr) {
      visionBubbles.push({ x: Number(pc.x) || 128, y: Number(pc.y) || 128, radius: 20, kind: "pioneer" });
    }
  }

  // Known actors from first contacts
  for (const fc of ov.first_contacts || []) {
    if (normId(fc.actor_a) === actorIdStr && fc.actor_b != null) knownActorIds.add(Number(normId(fc.actor_b)));
    if (normId(fc.actor_b) === actorIdStr && fc.actor_a != null) knownActorIds.add(Number(normId(fc.actor_a)));
  }

  // Extract active deceptions from state.world.crises matching actor name or owned regions
  const actorDeceptions = [];
  const nameLower = actorName.toLowerCase();
  for (const c of world.crises || []) {
    const kindStr = String(c.kind || "").toLowerCase();
    if (kindStr !== "active_deception" && !kindStr.includes("deception")) continue;
    const sumStr = String(c.summary || c.message || c.detail || "");
    const sumLower = sumStr.toLowerCase();
    const cActorId = c.actor_id != null ? normId(c.actor_id) : null;
    const cRegId = c.region_id != null ? normId(c.region_id) : null;
    const matchesActor =
      cActorId === actorIdStr ||
      (c.actor_name && String(c.actor_name).toLowerCase().includes(nameLower)) ||
      (nameLower.length > 2 && sumLower.includes(nameLower)) ||
      (cRegId != null && ownedRegionIds.has(cRegId));
    if (!matchesActor) continue;

    const parsedVals = parseDeceptionValuesFromSummary(sumStr);
    actorDeceptions.push({
      region_id: cRegId,
      region_name: c.region_name || null,
      field: c.field || "ledger",
      believed_value: c.believed_value ?? parsedVals.believed,
      truth_value: c.truth_value ?? parsedVals.truth,
      reason: c.reason || "FalsifiedReport",
      stale_ticks: c.stale_ticks ?? 0,
      summary: sumStr || "Active epistemic deception on regional ledger",
    });
  }

  const cap = state.capitalByActor.get(actorIdStr);
  const capRid = cap ? normId(cap.region_id) : null;
  const knownRegionIds = [];
  const regions = [];

  for (const s of ov.settlements || []) {
    const rid = normId(s.region_id);
    const owned = normId(s.controller_actor) === actorIdStr;
    const visible = owned || visionBubbles.some((b) => Math.hypot((s.x || 0) - b.x, (s.y || 0) - b.y) <= b.radius);
    if (visible) knownRegionIds.push(Number(rid));

    const sNameLower = String(s.name || "").toLowerCase();
    const matched = actorDeceptions.filter((d) => {
      if (d.region_id != null && d.region_id === rid) return true;
      if (d.region_name && String(d.region_name).toLowerCase() === sNameLower) return true;
      if (sNameLower.length > 2 && String(d.summary || "").toLowerCase().includes(sNameLower)) return true;
      if (d.region_id == null && !d.region_name && capRid && rid === capRid) return true;
      return false;
    });

    regions.push({
      region_id: Number(rid),
      name: s.name || `Region e${rid}`,
      x: Number(s.x) || 128,
      y: Number(s.y) || 128,
      owned,
      visible,
      stale_ticks: matched[0]?.stale_ticks ?? 0,
      deceived: matched.length > 0,
      deceptions: matched,
    });
  }

  return {
    actor_id: Number(actorIdStr),
    actor_name: actorName,
    known_actor_ids: Array.from(knownActorIds),
    known_region_ids: knownRegionIds,
    known_seam_ids: [],
    vision_bubbles: visionBubbles,
    regions,
    _fallback: true,
  };
}

async function fetchEpistemicLens(actorIdStr, force = false) {
  if (!actorIdStr) return null;
  const now = performance.now();
  const cached = state.epistemicLensCache.get(actorIdStr);
  if (!force && cached && now - cached.fetchedAtMs < 5000) {
    if (state.epistemicLensActorId === actorIdStr) {
      state.epistemicLensData = cached.data;
      stage.updateEpistemicFog(cached.data);
      updateEpistemicLensUi();
    }
    return cached.data;
  }

  let data = null;
  let usedFallback = false;
  try {
    data = await apiGet(`/v1/spectator/epistemic-lens?actor=e${encodeURIComponent(actorIdStr)}`);
  } catch {
    data = synthesizeEpistemicLensFallback(actorIdStr);
    usedFallback = true;
  }

  state.epistemicLensCache.set(actorIdStr, { fetchedAtMs: performance.now(), data, fallback: usedFallback });
  if (state.epistemicLensActorId === actorIdStr) {
    state.epistemicLensData = data;
    stage.updateEpistemicFog(data);
    updateEpistemicLensUi();
  }
  return data;
}

function updateEpistemicLensUi() {
  const btn = $("btn-epistemic-lens");
  const banner = $("epistemic-lens-banner");
  const bannerTxt = $("epistemic-lens-text");

  if (state.epistemicLensActorId == null) {
    if (btn) {
      btn.textContent = "👁 GOD-EYE";
      btn.classList.remove("lens-active");
    }
    if (banner) {
      banner.classList.add("hidden");
      banner.classList.remove("has-lies");
    }
    return;
  }

  const aid = state.epistemicLensActorId;
  const actor = state.actorMap.get(aid);
  const actorName = state.epistemicLensData?.actor_name || actor?.name || `Actor e${aid}`;
  const lieCount = (state.epistemicLensData?.regions || []).filter((r) => r.deceived).length;

  if (btn) {
    btn.textContent = `👁 ${shortText(actorName, 14).toUpperCase()}`;
    btn.classList.add("lens-active");
  }
  if (banner) {
    banner.classList.remove("hidden");
    banner.classList.toggle("has-lies", lieCount > 0);
  }
  if (bannerTxt) {
    const lieSuffix = lieCount > 0 ? ` · ⚠ ${lieCount} ACTIVE LIE${lieCount === 1 ? "" : "S"}` : "";
    bannerTxt.textContent = `👁 THROUGH ${actorName.toUpperCase()}'S EYES · FOG OF WAR & LEDGER LIES${lieSuffix}`;
  }
}

function setEpistemicLensActor(actorIdOrNull, focusCapital = false) {
  const nextId = actorIdOrNull != null ? normId(actorIdOrNull) : null;
  state.epistemicLensActorId = nextId;

  if (nextId == null) {
    state.epistemicLensData = null;
    stage.updateEpistemicFog(null);
    updateEpistemicLensUi();
    return;
  }

  // Apply immediate fallback/cached veil so transition feels instant, then refresh from backend
  const cached = state.epistemicLensCache.get(nextId);
  const immediate = cached ? cached.data : synthesizeEpistemicLensFallback(nextId);
  state.epistemicLensData = immediate;
  stage.updateEpistemicFog(immediate);
  updateEpistemicLensUi();

  if (focusCapital) {
    const cap = state.capitalByActor.get(nextId);
    if (cap) {
      director.setAuto(false);
      director._hideAllModeCards();
      stage.focusTile(cap.x, cap.y, 44, 0.68);
      const aName = state.actorMap.get(nextId)?.name || `Actor e${nextId}`;
      director._setCaption("EPISTEMIC LENS", "pov", `Viewing through ${aName}'s fog of war`);
    }
  }

  fetchEpistemicLens(nextId, true);
}

function cycleEpistemicLens() {
  const allActors = (state.world?.actors || []).slice();
  const active = allActors.filter((a) => a.active);
  const list = active.length > 0 ? active : allActors;
  if (list.length === 0) {
    setEpistemicLensActor(null, false);
    return;
  }
  const ids = list.map((a) => normId(a.id));
  if (state.epistemicLensActorId == null) {
    setEpistemicLensActor(ids[0], true);
    return;
  }
  const idx = ids.indexOf(state.epistemicLensActorId);
  if (idx === -1 || idx + 1 >= ids.length) {
    setEpistemicLensActor(null, false);
  } else {
    setEpistemicLensActor(ids[idx + 1], true);
  }
}

// ---------------------------------------------------------------------------
// 9C. Phase 2 (v2.9): Interactive "Trace Why ↗" Causal Provenance DAG Modal (B4)
// ---------------------------------------------------------------------------
function resolveEventCoords(node) {
  if (node && node.x != null && node.y != null && Number.isFinite(Number(node.x)) && Number.isFinite(Number(node.y))) {
    return { x: Number(node.x), y: Number(node.y), regionName: node.region_name || null };
  }
  const pe = node?.primary_entity != null ? normId(node.primary_entity) : null;
  if (pe) {
    const s = state.settlementMap.get(pe);
    if (s) return { x: Number(s.x), y: Number(s.y), regionName: node.region_name || s.name };
    const cap = state.capitalByActor.get(pe);
    if (cap) return { x: Number(cap.x), y: Number(cap.y), regionName: node.region_name || cap.name };
  }
  if (node?.region_name) {
    const target = String(node.region_name).toLowerCase();
    for (const s of state.settlementMap.values()) {
      if (String(s.name || "").toLowerCase() === target) {
        return { x: Number(s.x), y: Number(s.y), regionName: s.name };
      }
    }
  }
  return { x: null, y: null, regionName: node?.region_name || null };
}

function synthesizeCausalChainFallback(seed) {
  const recent = (state.world?.recent_events || []).slice().sort((a, b) => (a.tick || 0) - (b.tick || 0) || (a.seq || 0) - (b.seq || 0));
  const seedSeq = seed?.seq != null ? Number(seed.seq) : null;
  let focusEv = seedSeq != null ? recent.find((e) => Number(e.seq) === seedSeq) : null;

  if (!focusEv && seed?.narration) {
    const needle = String(seed.narration).slice(0, 36).toLowerCase();
    focusEv = recent.slice().reverse().find((e) => String(e.narration || "").toLowerCase().includes(needle));
  }
  if (!focusEv && seed?.primary_entity != null) {
    const pe = normId(seed.primary_entity);
    focusEv = recent.slice().reverse().find((e) => normId(e.primary_entity) === pe);
  }

  const focusNodeRaw = focusEv || {
    seq: seedSeq ?? ((recent[recent.length - 1]?.seq || 0) + 1),
    tick: seed?.tick ?? state.world?.tick ?? 0,
    kind: seed?.kind || "world_event",
    tier: seed?.tier || "notable",
    narration: seed?.narration || seed?.title || "Selected basin event",
    primary_entity: seed?.primary_entity ?? null,
    region_name: seed?.region_name || null,
    x: seed?.tx ?? seed?.x ?? null,
    y: seed?.ty ?? seed?.y ?? null,
  };

  const focusSeq = Number(focusNodeRaw.seq ?? 0);
  const focusTick = Number(focusNodeRaw.tick ?? 0);
  const focusPe = focusNodeRaw.primary_entity != null ? normId(focusNodeRaw.primary_entity) : null;
  const focusLoc = resolveEventCoords(focusNodeRaw);
  const regNeedle = String(focusLoc.regionName || "").toLowerCase();

  const matchesRelated = (e) => {
    if (Number(e.seq) === focusSeq) return false;
    if (focusPe && e.primary_entity != null && normId(e.primary_entity) === focusPe) return true;
    if (regNeedle.length > 2 && String(e.narration || "").toLowerCase().includes(regNeedle)) return true;
    return false;
  };

  let before = recent.filter((e) => matchesRelated(e) && ((e.tick || 0) < focusTick || ((e.tick || 0) === focusTick && (e.seq || 0) < focusSeq)));
  let after = recent.filter((e) => matchesRelated(e) && ((e.tick || 0) > focusTick || ((e.tick || 0) === focusTick && (e.seq || 0) > focusSeq)));

  // Pad with closest basin events if fewer than 2 matching predecessors exist
  if (before.length < 2) {
    const fallbackBefore = recent.filter(
      (e) =>
        Number(e.seq) !== focusSeq &&
        !before.some((b) => b.seq === e.seq) &&
        ((e.tick || 0) < focusTick || ((e.tick || 0) === focusTick && (e.seq || 0) < focusSeq)) &&
        !String(e.kind || "").toLowerCase().includes("decay")
    );
    before = [...fallbackBefore.slice(-(2 - before.length)), ...before];
  }

  const pickedBefore = before.slice(-3);
  const pickedAfter = after.slice(0, 1);

  const toNode = (e, role, depth) => {
    const loc = resolveEventCoords(e);
    return {
      seq: Number(e.seq ?? 0),
      tick: Number(e.tick ?? 0),
      kind: e.kind || "event",
      tier: String(e.chronicle_tier || e.tier || "notable").toLowerCase(),
      narration: e.narration || String(e.kind || "Event"),
      primary_entity: e.primary_entity ?? null,
      region_name: loc.regionName,
      x: loc.x,
      y: loc.y,
      role,
      depth,
      caused_by: [],
    };
  };

  const nodes = [];
  const edges = [];

  pickedBefore.forEach((e, idx) => {
    const isRoot = idx === 0;
    const role = isRoot ? "root_cause" : "ancestor";
    const depth = idx - pickedBefore.length;
    nodes.push(toNode(e, role, depth));
  });

  const focusNode = toNode(focusNodeRaw, "focus", 0);
  nodes.push(focusNode);

  pickedAfter.forEach((e, idx) => {
    nodes.push(toNode(e, "effect", idx + 1));
  });

  // Connect sequential chain cleanly
  for (let i = 0; i < nodes.length - 1; i++) {
    edges.push({ from: nodes[i].seq, to: nodes[i + 1].seq });
  }

  return {
    root_seq: focusNode.seq,
    nodes,
    edges,
    _fallback: true,
  };
}

function closeCausalModal() {
  state.causalModalOpen = false;
  $("causal-modal")?.classList.add("hidden");
}

function drawCausalSvgConnectors(chain) {
  const svg = $("causal-svg-layer");
  const canvas = $("causal-dag-canvas");
  if (!svg || !canvas || !chain) return;

  const cRect = canvas.getBoundingClientRect();
  const w = Math.max(canvas.scrollWidth, cRect.width, 1);
  const h = Math.max(canvas.scrollHeight, cRect.height, 1);
  svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
  svg.setAttribute("width", String(w));
  svg.setAttribute("height", String(h));

  const nodeEls = new Map();
  for (const el of canvas.querySelectorAll(".causal-node-card[data-seq]")) {
    nodeEls.set(String(el.dataset.seq), el);
  }
  const roleBySeq = new Map((chain.nodes || []).map((n) => [String(n.seq), n.role]));

  const defs = `
    <defs>
      <marker id="causal-arr-in" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 1.5 L 8 5 L 0 8.5 z" fill="#6cfaff" />
      </marker>
      <marker id="causal-arr-out" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 1.5 L 8 5 L 0 8.5 z" fill="#4dd49b" />
      </marker>
    </defs>
  `;

  const paths = [];
  for (const ed of chain.edges || []) {
    const fromEl = nodeEls.get(String(ed.from));
    const toEl = nodeEls.get(String(ed.to));
    if (!fromEl || !toEl) continue;

    const r1 = fromEl.getBoundingClientRect();
    const r2 = toEl.getBoundingClientRect();
    const isEffect = roleBySeq.get(String(ed.to)) === "effect";
    const stroke = isEffect ? "#4dd49b" : "#6cfaff";
    const marker = isEffect ? "url(#causal-arr-out)" : "url(#causal-arr-in)";
    let dAttr = "";
    if (r2.left > r1.right + 8) {
      const x1 = r1.right - cRect.left;
      const y1 = r1.top + r1.height * 0.5 - cRect.top;
      const x2 = r2.left - cRect.left;
      const y2 = r2.top + r2.height * 0.5 - cRect.top;
      const dx = Math.max(26, Math.abs(x2 - x1) * 0.48);
      dAttr = `M ${x1.toFixed(1)} ${y1.toFixed(1)} C ${(x1 + dx).toFixed(1)} ${y1.toFixed(1)}, ${(x2 - dx).toFixed(1)} ${y2.toFixed(1)}, ${x2.toFixed(1)} ${y2.toFixed(1)}`;
    } else {
      const x1 = r1.left + r1.width * 0.5 - cRect.left;
      const y1 = r1.bottom - cRect.top;
      const x2 = r2.left + r2.width * 0.5 - cRect.left;
      const y2 = r2.top - cRect.top;
      const dy = Math.max(18, Math.abs(y2 - y1) * 0.45);
      dAttr = `M ${x1.toFixed(1)} ${y1.toFixed(1)} C ${x1.toFixed(1)} ${(y1 + dy).toFixed(1)}, ${x2.toFixed(1)} ${(y2 - dy).toFixed(1)}, ${x2.toFixed(1)} ${y2.toFixed(1)}`;
    }
    paths.push(
      `<path d="${dAttr}" fill="none" stroke="${stroke}" stroke-width="2" stroke-opacity="0.78" marker-end="${marker}" />`
    );
  }

  svg.innerHTML = defs + paths.join("");
}

function renderCausalModal(chain) {
  const colsEl = $("causal-columns");
  const badgeEl = $("causal-meta-badge");
  const subEl = $("causal-subbar");
  if (!colsEl || !chain) return;

  const nodes = Array.isArray(chain.nodes) ? chain.nodes : [];
  const edges = Array.isArray(chain.edges) ? chain.edges : [];
  if (badgeEl) {
    badgeEl.textContent = chain._fallback
      ? `SEQ #${chain.root_seq ?? "—"} · CLIENT SYNTHESIS`
      : `SEQ #${chain.root_seq ?? "—"} · ${nodes.length} NODES`;
    badgeEl.classList.toggle("fallback", Boolean(chain._fallback));
  }
  if (subEl) {
    subEl.textContent = chain._fallback
      ? `Synthesized causal story (${nodes.length} linked events, ${edges.length} edges) from live basin history · Click [📍 Focus 3D] to swoop camera.`
      : `Provenance graph (${nodes.length} events, ${edges.length} causal links) · Click [📍 Focus 3D] on any node to swoop the 3D camera.`;
  }

  const buckets = {
    root_cause: [],
    ancestor: [],
    focus: [],
    effect: [],
  };

  for (const n of nodes) {
    const role = buckets[n.role] ? n.role : (Number(n.depth) < -1 ? "root_cause" : Number(n.depth) < 0 ? "ancestor" : Number(n.depth) > 0 ? "effect" : "focus");
    buckets[role].push(n);
  }
  for (const k of Object.keys(buckets)) {
    buckets[k].sort((a, b) => (a.tick || 0) - (b.tick || 0) || (a.seq || 0) - (b.seq || 0));
  }

  const laneSpecs = [
    { key: "root_cause", label: "ROOT CAUSES" },
    { key: "ancestor", label: "CHAIN" },
    { key: "focus", label: "FOCUS EVENT" },
    { key: "effect", label: "DOWNSTREAM EFFECTS" },
  ];

  colsEl.innerHTML = laneSpecs.map((lane) => {
    const list = buckets[lane.key];
    const cards = list.length > 0
      ? list.map((n) => {
          const loc = resolveEventCoords(n);
          const fx = loc.x != null ? loc.x : 128;
          const fy = loc.y != null ? loc.y : 128;
          const locLabel = loc.regionName ? `${loc.regionName}` : (loc.x != null ? `(${Math.round(fx)}, ${Math.round(fy)})` : "Basin");
          const tierStr = String(n.tier || "notable").toLowerCase();
          const kindPretty = String(n.kind || "event").replace(/_/g, " ");
          return `
            <article class="causal-node-card role-${lane.key}" data-seq="${esc(n.seq)}">
              <div class="causal-node-meta">
                <span class="causal-tick-pill">T${esc(n.tick ?? "?")}</span>
                <span class="causal-kind-pill" title="${esc(kindPretty)}">${esc(kindPretty)}</span>
                <span class="causal-tier-pill ${esc(tierStr)}">${esc(tierStr)}</span>
              </div>
              <div class="causal-node-narration">${esc(n.narration || "—")}</div>
              <div class="causal-node-foot">
                <span>${esc(locLabel)} · #${esc(n.seq)}</span>
                <span class="causal-node-actions">
                  <button type="button" class="causal-focus-btn" data-focus-x="${fx}" data-focus-y="${fy}" data-focus-label="${esc(shortText(n.narration || locLabel, 64))}">📍 Focus 3D</button>
                </span>
              </div>
            </article>
          `;
        }).join("")
      : `<div class="causal-col-empty">None recorded</div>`;

    return `
      <div class="causal-col">
        <div class="causal-col-head role-${lane.key}">
          <span>${lane.label}</span>
          <span>${list.length}</span>
        </div>
        ${cards}
      </div>
    `;
  }).join("");

  // Wire [📍 Focus 3D] buttons on every node
  for (const btn of colsEl.querySelectorAll(".causal-focus-btn")) {
    btn.onclick = () => {
      const tx = Number(btn.dataset.focusX);
      const ty = Number(btn.dataset.focusY);
      const lbl = btn.dataset.focusLabel || "Causal Event";
      closeCausalModal();
      director.setAuto(false);
      director._hideAllModeCards();
      stage.focusTile(tx, ty, 24, 0.56);
      director._setCaption("CAUSAL FOCUS", "pov", lbl);
      pushMinimapPing(tx, ty, "#6cfaff");
    };
  }

  requestAnimationFrame(() => drawCausalSvgConnectors(chain));
}

async function openCausalModal(seed) {
  const modal = $("causal-modal");
  if (!modal) return;
  state.causalModalOpen = true;
  modal.classList.remove("hidden");
  $("causal-meta-badge").textContent = seed?.seq != null ? `SEQ #${seed.seq}` : "TRACING…";
  $("causal-subbar").textContent = "Fetching causal provenance graph…";
  $("causal-columns").innerHTML = "";
  $("causal-svg-layer").innerHTML = "";

  let chain = null;
  if (seed?.seq != null && Number.isFinite(Number(seed.seq))) {
    try {
      const resp = await apiGet(`/v1/spectator/causal-chain?seq=${encodeURIComponent(seed.seq)}&depth=5`);
      if (resp && Array.isArray(resp.nodes) && resp.nodes.length > 0) {
        chain = resp;
      }
    } catch {
      chain = null;
    }
  }
  if (!chain) {
    chain = synthesizeCausalChainFallback(seed);
  }
  if (!state.causalModalOpen) return;
  state.causalChainData = chain;
  renderCausalModal(chain);
}

// ---------------------------------------------------------------------------
// 9D. Phase 4 (v4.0): Broadcast Director 2.0 (Instant Replay, Adopt Citizen, Voice)
// ---------------------------------------------------------------------------
const ADOPTED_STORAGE_KEY = "silt_adopted_citizen";

function dispatchKeyOf(d) {
  if (!d) return "";
  return `${d.id ?? ""}:${d.to_tick ?? d.tick_to ?? d.from_tick ?? ""}:${String(d.headline || "").slice(0, 48)}`;
}

// --- [🎙 VOICE] Optional Web Speech API Chronicler Play-by-Play ---
function updateVoiceButton() {
  const btn = $("btn-voice");
  if (!btn) return;
  btn.classList.toggle("voice-on", state.voiceEnabled);
  btn.classList.toggle("active", state.voiceEnabled);
  btn.textContent = state.voiceEnabled ? "🎙 VOICE: ON" : "🎙 VOICE";
}

function toggleVoice(forceVal = null) {
  const next = forceVal != null ? Boolean(forceVal) : !state.voiceEnabled;
  state.voiceEnabled = next;
  if (!next) {
    try {
      if (typeof window !== "undefined" && window.speechSynthesis && typeof window.speechSynthesis.cancel === "function") {
        window.speechSynthesis.cancel();
      }
    } catch {
      // Safe no-op in headless or restricted browsers
    }
    state.voiceQueueCount = 0;
  }
  updateVoiceButton();
  return state.voiceEnabled;
}

function speakPlayByPlay(rawText) {
  if (!state.voiceEnabled) return false;
  if (typeof window === "undefined" || !("speechSynthesis" in window) || typeof SpeechSynthesisUtterance === "undefined") {
    return false;
  }
  const clean = String(rawText || "")
    .replace(/[\u{1F300}-\u{1FAFF}\u2600-\u27BF]/gu, "")
    .replace(/\s+/g, " ")
    .trim();
  if (!clean) return false;

  try {
    const synth = window.speechSynthesis;
    if (!synth || typeof synth.speak !== "function") return false;
    if (state.voiceQueueCount > 2) {
      synth.cancel();
      state.voiceQueueCount = 0;
    }
    const utter = new SpeechSynthesisUtterance(shortText(clean, 175));
    utter.rate = 0.97;
    utter.pitch = 0.95;
    state.voiceQueueCount += 1;
    const dec = () => {
      state.voiceQueueCount = Math.max(0, state.voiceQueueCount - 1);
    };
    utter.onend = dec;
    utter.onerror = dec;
    synth.speak(utter);
    return true;
  } catch {
    return false;
  }
}

// --- [⏪ REPLAY] 60-Tick Instant Highlight Replay ---
function recordReplayBufferFrame(world, overview) {
  if (!world || !overview) return;
  const tick = Number(world.tick ?? overview.tick ?? 0);
  const last = state.replayBuffer[state.replayBuffer.length - 1];
  if (last && last.tick === tick) {
    last.world = world;
    last.overview = overview;
    return;
  }
  state.replayBuffer.push({ tick, world, overview });
  while (state.replayBuffer.length > 20) {
    state.replayBuffer.shift();
  }
}

function updateReplayUi(text = "") {
  const banner = $("replay-banner");
  const txtEl = $("replay-banner-text");
  const btn = $("btn-replay");
  document.body.classList.toggle("replay-active", state.replayActive);
  if (btn) {
    btn.classList.toggle("replay-on", state.replayActive);
    btn.classList.toggle("active", state.replayActive);
    btn.textContent = state.replayActive ? "⏹ REPLAY" : "⏪ REPLAY";
  }
  if (banner) {
    banner.classList.toggle("hidden", !state.replayActive);
  }
  if (txtEl && text) {
    txtEl.textContent = text;
  }
}

function selectReplayTicks(allTicks, currentTick) {
  const uniq = Array.from(
    new Set(
      (Array.isArray(allTicks) ? allTicks : [])
        .map((t) => Number(t))
        .filter((t) => Number.isFinite(t) && (currentTick == null || t <= currentTick))
    )
  ).sort((a, b) => a - b);
  if (uniq.length === 0) return [];

  // Prefer ticks within the last ~80 ticks; fall back to the most recent 12 available snapshots
  const anchor = currentTick != null ? Number(currentTick) : uniq[uniq.length - 1];
  const recentWindow = uniq.filter((t) => anchor - t <= 80);
  const pool = recentWindow.length >= 6 ? recentWindow : uniq.slice(-12);

  if (pool.length <= 10) return pool;
  const out = [];
  const targetCount = 10;
  for (let i = 0; i < targetCount; i++) {
    const idx = Math.round((i / (targetCount - 1)) * (pool.length - 1));
    const tk = pool[idx];
    if (!out.includes(tk)) out.push(tk);
  }
  return out;
}

function applyReplayFrame(frame, idx, total) {
  if (!frame || !frame.world) return;
  const frameWorld = frame.world;
  const frameOverview = frame.overview || state.replayLiveBackup?.overview || state.overview;
  state.world = frameWorld;
  if (frameOverview) state.overview = frameOverview;

  indexWorldAndOverview();
  updateLiveHeader();
  if (frameOverview) {
    stage.sync(frameWorld, frameOverview, state.conflict, state.tech);
    const townDetailMap = new Map();
    for (const [k, v] of state.townCache.entries()) {
      if (v && v.data) townDetailMap.set(k, v.data);
    }
    livingLayer.rebuildTownSprawls(
      frameOverview,
      townDetailMap,
      state.economy,
      frameWorld,
      (actorOrId, fallback, name) => getFactionHeraldry(state.actorMap.get(normId(actorOrId)) || actorOrId, fallback, name),
      normId
    );
    livingLayer.rebuildRiverDams(frameOverview, frameWorld, normId);
    livingLayer.syncLivingActors(
      frameOverview,
      townDetailMap,
      frameWorld,
      (actorOrId, fallback, name) => getFactionHeraldry(state.actorMap.get(normId(actorOrId)) || actorOrId, fallback, name),
      normId
    );
    updatePipTerrainCache(frameOverview);
  }
  renderLeaderboard();
  renderWarScorebug();
  renderLiveEventFeed();
  renderChyron();

  const tk = frameWorld.tick ?? frame.tick ?? 0;
  updateReplayUi(`⏪ INSTANT REPLAY · T${tk} (${idx + 1}/${total})`);
}

function stopInstantReplay(triggerLiveRefresh = true) {
  if (state.replayTimer) {
    clearTimeout(state.replayTimer);
    state.replayTimer = null;
  }
  const wasActive = state.replayActive;
  state.replayActive = false;
  state.replayLoading = false;
  state.replayFrames = [];
  state.replayIndex = 0;

  if (state.replayLiveBackup) {
    if (state.replayLiveBackup.world) state.world = state.replayLiveBackup.world;
    if (state.replayLiveBackup.overview) state.overview = state.replayLiveBackup.overview;
    state.replayLiveBackup = null;
  }

  updateReplayUi("");
  if (wasActive) {
    indexWorldAndOverview();
    updateLiveHeader();
    if (state.world && state.overview) {
      stage.sync(state.world, state.overview, state.conflict, state.tech);
      livingLayer.rebuildRiverDams(state.overview, state.world, normId);
      updatePipTerrainCache(state.overview);
    }
    renderLeaderboard();
    renderWarScorebug();
    renderLiveEventFeed();
    renderChyron();
    if (triggerLiveRefresh) {
      refreshAll(true);
    }
  }
}

async function startInstantReplay() {
  if (state.replayActive) {
    stopInstantReplay(true);
    return;
  }
  state.replayActive = true;
  state.replayLoading = true;
  state.replayLiveBackup = {
    world: state.world,
    overview: state.overview,
  };
  director._hideAllModeCards();
  updateReplayUi("⏪ INSTANT REPLAY · FETCHING SNAPSHOTS…");

  let frames = [];
  try {
    const snapResp = await apiGet("/v1/spectator/snapshots").catch(() => null);
    const chosenTicks = selectReplayTicks(snapResp?.ticks, snapResp?.current_tick ?? state.world?.tick);
    if (chosenTicks.length >= 2) {
      const fetched = await Promise.all(
        chosenTicks.map(async (tk) => {
          const [w, ov] = await Promise.all([
            apiGet(`/v1/spectator/world?tick=${encodeURIComponent(tk)}`).catch(() => null),
            apiGet(`/v1/spectator/worldmap/overview?tick=${encodeURIComponent(tk)}`).catch(() => null),
          ]);
          if (!w) return null;
          return { tick: w.tick ?? tk, world: w, overview: ov };
        })
      );
      frames = fetched.filter(Boolean);
    }
  } catch {
    frames = [];
  }

  // If user cancelled while loading, bail cleanly
  if (!state.replayActive) return;

  // Gracefully fall back to rolling in-memory buffer if fewer than 2 historical snapshots loaded
  if (frames.length < 2 && state.replayBuffer.length >= 1) {
    frames = state.replayBuffer.slice(-12);
  }
  if (frames.length === 0 && state.replayLiveBackup?.world) {
    frames = [
      {
        tick: state.replayLiveBackup.world.tick ?? 0,
        world: state.replayLiveBackup.world,
        overview: state.replayLiveBackup.overview,
      },
    ];
  }

  state.replayLoading = false;
  if (frames.length === 0) {
    stopInstantReplay(false);
    return;
  }

  state.replayFrames = frames;
  state.replayIndex = 0;

  const stepNext = () => {
    if (!state.replayActive) return;
    if (state.replayIndex >= state.replayFrames.length) {
      stopInstantReplay(true);
      return;
    }
    const idx = state.replayIndex;
    const frame = state.replayFrames[idx];
    state.replayIndex += 1;
    try {
      applyReplayFrame(frame, idx, state.replayFrames.length);
    } catch (err) {
      console.warn("[broadcast] replay frame error:", err);
    }
    state.replayTimer = setTimeout(stepNext, 1000);
  };

  stepNext();
}

// --- [📌 ADOPT CITIZEN] Persistent Villager Tracker ---
function pickNotableCitizens(peopleList, maxCount = 3) {
  if (!Array.isArray(peopleList) || peopleList.length === 0) return [];
  const living = peopleList.filter((p) => p && p.alive !== false);
  const pool = living.length > 0 ? living : peopleList;
  return pool
    .slice()
    .sort((a, b) => {
      const score = (p) => {
        let sc = (p.journal?.length || 0) * 8 + (p.skill || 0) * 1.5 + (p.skills?.length || 0) * 5;
        const t = `${p.emergent_title || ""} ${p.role || ""}`.toLowerCase();
        if (t.includes("master") || t.includes("inventor") || t.includes("sage") || t.includes("smith") || t.includes("guild")) sc += 28;
        if (t.includes("healer") || t.includes("builder") || t.includes("scribe") || t.includes("alchem")) sc += 14;
        return sc;
      };
      return score(b) - score(a);
    })
    .slice(0, maxCount);
}

function loadAdoptedCitizen() {
  try {
    const raw = localStorage.getItem(ADOPTED_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw);
    if (parsed && parsed.id != null && parsed.region_id != null) {
      state.adoptedCitizen = {
        id: parsed.id,
        name: String(parsed.name || `Citizen #${parsed.id}`),
        region_id: normId(parsed.region_id),
        role: String(parsed.role || "Townsfolk"),
        region_name: parsed.region_name ? String(parsed.region_name) : "",
      };
    }
  } catch {
    state.adoptedCitizen = null;
  }
}

function saveAdoptedCitizen() {
  try {
    if (!state.adoptedCitizen) {
      localStorage.removeItem(ADOPTED_STORAGE_KEY);
    } else {
      const { id, name, region_id, role, region_name } = state.adoptedCitizen;
      localStorage.setItem(ADOPTED_STORAGE_KEY, JSON.stringify({ id, name, region_id, role, region_name }));
    }
  } catch {
    // Ignore storage quota / privacy errors
  }
}

function adoptCitizen(person, regionId, regionName = "") {
  if (!person) return null;
  const rid = normId(regionId ?? person.region_id);
  if (!rid) return null;
  const sett = state.settlementMap.get(rid);
  const resolvedTownName = regionName || sett?.name || `e${rid}`;
  const roleStr = [person.emergent_title || person.role || "Townsfolk", person.workplace_name].filter(Boolean).join(" · ");

  state.adoptedCitizen = {
    id: person.id,
    name: person.name || `Citizen #${person.id}`,
    region_id: rid,
    role: roleStr,
    region_name: resolvedTownName,
  };
  state.adoptedLastPerson = null;
  state.adoptedDiary = [];
  saveAdoptedCitizen();
  refreshAdoptedCitizenState(person);
  if (sett) {
    livingLayer.spawnActionPopup(sett.x, sett.y, "📌", `Adopted ${state.adoptedCitizen.name}`, "gold", 4200);
  }
  return state.adoptedCitizen;
}

function unpinAdoptedCitizen() {
  state.adoptedCitizen = null;
  state.adoptedLastPerson = null;
  state.adoptedDiary = [];
  saveAdoptedCitizen();
  renderAdoptedCitizenCard(null);
  if (state.inspectedEntity?.kind === "settlement") {
    renderEntityInspector(state.inspectedEntity);
  }
}

function visitAdoptedCitizen() {
  if (!state.adoptedCitizen) return;
  const rid = normId(state.adoptedCitizen.region_id);
  const sett = state.settlementMap.get(rid);
  if (!sett) return;
  director.setAuto(false);
  director._hideAllModeCards();
  stage.focusTile(sett.x, sett.y, 23, 0.56);
  director._setCaption("ADOPTED", "citizen", `Visiting ${state.adoptedCitizen.name} in ${sett.name}`);
  pushMinimapPing(sett.x, sett.y, "#e09a3e");
}

function refreshAdoptedCitizenState(explicitPerson = null) {
  if (!state.adoptedCitizen) {
    renderAdoptedCitizenCard(null);
    return;
  }
  const rid = normId(state.adoptedCitizen.region_id);
  const town = state.townCache.get(rid)?.data;
  const people = Array.isArray(town?.people)
    ? town.people
    : Array.isArray(town?.citizens)
    ? town.citizens
    : [];

  let person = explicitPerson;
  if (!person && people.length > 0) {
    const targetId = String(state.adoptedCitizen.id);
    person =
      people.find((p) => p && String(p.id) === targetId) ||
      people.find((p) => p && p.name && p.name === state.adoptedCitizen.name) ||
      null;
  }

  if (person) {
    const tick = state.world?.tick ?? state.overview?.tick ?? 0;
    const prev = state.adoptedLastPerson;
    const curAct = person.activity_label || "";
    const curRole = [person.emergent_title || person.role || "Townsfolk", person.workplace_name].filter(Boolean).join(" · ");
    state.adoptedCitizen.role = curRole || state.adoptedCitizen.role;
    if (town?.region_name) state.adoptedCitizen.region_name = town.region_name;

    if (prev) {
      const moodDelta = Math.round((person.mood ?? 0) - (prev.mood ?? 0));
      if (Math.abs(moodDelta) >= 6) {
        state.adoptedDiary.unshift(`T${tick}: Mood ${moodDelta > 0 ? "lifted" : "dipped"} (${moodDelta > 0 ? "+" : ""}${moodDelta}).`);
      }
      if (curAct && curAct !== (prev.activity_label || "")) {
        state.adoptedDiary.unshift(`T${tick}: Now ${curAct}${person.workplace_name ? ` at ${person.workplace_name}` : ""}.`);
      }
      if (person.workplace_name && person.workplace_name !== prev.workplace_name) {
        state.adoptedDiary.unshift(`T${tick}: Started shift at ${person.workplace_name}.`);
      }
      if (person.sick && !prev.sick) {
        state.adoptedDiary.unshift(`T${tick}: Fell ill in ${state.adoptedCitizen.region_name || `e${rid}`}.`);
      } else if (!person.sick && prev.sick) {
        state.adoptedDiary.unshift(`T${tick}: Recovered from illness.`);
      }
      if (state.adoptedDiary.length > 6) state.adoptedDiary.length = 6;
    }
    state.adoptedLastPerson = {
      mood: person.mood ?? 0,
      hunger: person.hunger ?? 0,
      activity_label: curAct,
      workplace_name: person.workplace_name || "",
      sick: Boolean(person.sick),
    };
    saveAdoptedCitizen();
  }

  renderAdoptedCitizenCard(person, town);
}

function renderAdoptedCitizenCard(person, town = null) {
  const card = $("adopted-citizen-card");
  const topBtn = $("btn-adopt");
  const hasAdopted = Boolean(state.adoptedCitizen);

  document.body.classList.toggle("has-adopted-citizen", hasAdopted);
  if (topBtn) {
    topBtn.classList.toggle("adopt-on", hasAdopted);
    topBtn.classList.toggle("active", hasAdopted);
    topBtn.textContent = hasAdopted ? `📌 ${shortText(state.adoptedCitizen.name, 10)}` : "📌 ADOPT";
  }
  if (!card) return;
  if (!hasAdopted) {
    card.classList.add("hidden");
    return;
  }
  card.classList.remove("hidden");

  const ac = state.adoptedCitizen;
  const rid = normId(ac.region_id);
  const sett = state.settlementMap.get(rid);
  const townName = town?.region_name || sett?.name || ac.region_name || `Region e${rid}`;
  const actor = sett?.controller_actor != null ? state.actorMap.get(normId(sett.controller_actor)) : null;
  const her = getFactionHeraldry(actor || sett?.controller_actor, null, sett?.controller_name);

  const portraitUrl = getPortraitDataUrl({
    id: ac.id,
    name: ac.name,
    role: String(ac.role || "").toLowerCase().includes("guard") ? "general" : "governor",
    actorId: sett?.controller_actor,
    factionColor: her.primary,
    factionSecondary: her.secondary,
  });

  $("adopted-portrait").src = portraitUrl;
  $("adopted-town-tag").textContent = `e${rid} · ${shortText(townName, 14)}`;
  $("adopted-name").textContent = ac.name;
  $("adopted-role").textContent = ac.role || "Townsfolk";

  const badges = [];
  if (person) {
    const ageYrs = person.age_seasons != null ? Math.floor(Number(person.age_seasons) / 4) : null;
    if (ageYrs != null) badges.push(`<span class="adopted-chip">Age ${ageYrs}y</span>`);
    const topSk = Array.isArray(person.skills) && person.skills.length ? person.skills[0] : null;
    if (topSk) {
      badges.push(`<span class="adopted-chip skill">★ ${esc(topSk.name)} Lv.${topSk.level}</span>`);
    } else if (person.skill != null) {
      badges.push(`<span class="adopted-chip skill">★ Skill ${person.skill}</span>`);
    }
    if (person.coin != null) badges.push(`<span class="adopted-chip">🪙 ${Math.round(person.coin)}</span>`);
    if (person.sick) badges.push(`<span class="adopted-chip sick">☣ SICK</span>`);
  } else {
    badges.push(`<span class="adopted-chip">Syncing e${esc(rid)}…</span>`);
  }
  $("adopted-badges").innerHTML = badges.join("");

  // Mood bar (-40..+80 -> 0..100%)
  const moodRaw = person?.mood != null ? Number(person.mood) : null;
  const moodPct = moodRaw != null ? clamp(Math.round(((moodRaw + 40) / 120) * 100), 4, 100) : 50;
  const moodTone = moodRaw == null ? "tone-good" : moodRaw >= 15 ? "tone-good" : moodRaw >= -10 ? "tone-warn" : "tone-bad";
  const mFill = $("adopted-mood-fill");
  if (mFill) {
    mFill.style.width = `${moodPct}%`;
    mFill.className = `adopted-bar-fill ${moodTone}`;
  }
  $("adopted-mood-val").textContent = moodRaw != null ? `${moodRaw >= 0 ? "+" : ""}${Math.round(moodRaw)}` : "—";

  // Hunger bar (0..200 -> 0..100%; lower is healthier!)
  const hungerRaw = person?.hunger != null ? Number(person.hunger) : null;
  const hungerPct = hungerRaw != null ? clamp(Math.round((hungerRaw / 200) * 100), 4, 100) : 15;
  const hungerTone = hungerRaw == null ? "tone-good" : hungerRaw <= 75 ? "tone-good" : hungerRaw <= 140 ? "tone-warn" : "tone-bad";
  const hFill = $("adopted-hunger-fill");
  if (hFill) {
    hFill.style.width = `${hungerPct}%`;
    hFill.className = `adopted-bar-fill ${hungerTone}`;
  }
  $("adopted-hunger-val").textContent = hungerRaw != null ? `${Math.round(hungerRaw)}` : "—";

  // Live activity / recent diary line
  let diaryLine = "";
  if (state.adoptedDiary.length > 0) {
    diaryLine = state.adoptedDiary[0];
  } else if (person) {
    diaryLine = extractCitizenQuote(person);
  } else if (town && Array.isArray(town.people)) {
    diaryLine = `${ac.name} is no longer listed among ${townName}'s living citizens.`;
  } else {
    diaryLine = `Listening for ${ac.name} in ${townName}…`;
  }
  $("adopted-diary").textContent = shortText(diaryLine, 128);
}

async function adoptQuickCitizenFromFocusedTown() {
  if (state.adoptedCitizen) {
    visitAdoptedCitizen();
    return state.adoptedCitizen;
  }
  const settlements = (state.overview?.settlements || []).filter((s) => !s.abandoned && (s.pop_total || 0) > 0);
  if (settlements.length === 0) return null;

  // Prefer the settlement nearest to current 3D camera target
  const [camTx, camTy] = stage.worldToTile(stage.cam.target.x, stage.cam.target.z);
  const sorted = settlements.slice().sort((a, b) => {
    const da = Math.hypot((a.x || 128) - camTx, (a.y || 128) - camTy);
    const db = Math.hypot((b.x || 128) - camTx, (b.y || 128) - camTy);
    return da - db;
  });

  for (const s of sorted.slice(0, 4)) {
    const rid = normId(s.region_id);
    const town = await fetchTownDetail(rid);
    const people = Array.isArray(town?.people)
      ? town.people
      : Array.isArray(town?.citizens)
      ? town.citizens
      : [];
    const notable = pickNotableCitizens(people, 3);
    if (notable.length > 0) {
      const picked = notable[Math.floor(Math.random() * notable.length)];
      return adoptCitizen(picked, rid, town?.region_name || s.name);
    }
  }
  return null;
}

// Public bridge hooks for automation, OBS & tests
window.__siltBroadcast = {
  state,
  stage,
  director,
  startReplay: startInstantReplay,
  stopReplay: stopInstantReplay,
  adoptCitizen,
  adoptQuickCitizen: adoptQuickCitizenFromFocusedTown,
  unpinAdoptedCitizen,
  visitAdoptedCitizen,
  toggleVoice,
  speakPlayByPlay,
};

// ---------------------------------------------------------------------------
// 10. UI Button Wiring, Hotkeys & Main 60fps Loop
// ---------------------------------------------------------------------------
function updateAudioButton() {
  const btn = $("btn-audio");
  if (!btn) return;
  const on = audio.isEnabled();
  btn.textContent = on ? "🔊 AUDIO" : "🔇 AUDIO";
  btn.classList.toggle("audio-on", on);
}

function updatePostFXButton() {
  const btn = $("btn-post-fx");
  if (!btn) return;
  const active = stage.isPostFXActive();
  btn.classList.toggle("active", active);
  btn.textContent = active ? "📷 FX" : "📷 FX: OFF";
}

$("btn-post-fx")?.addEventListener("click", () => {
  stage.setPostFXEnabled(!stage.postFXEnabled);
  updatePostFXButton();
});

$("btn-replay")?.addEventListener("click", () => {
  startInstantReplay();
});

$("btn-replay-live")?.addEventListener("click", () => {
  stopInstantReplay(true);
});

$("btn-adopt")?.addEventListener("click", () => {
  adoptQuickCitizenFromFocusedTown();
});

$("btn-cit-adopt")?.addEventListener("click", () => {
  if (state.activeSpotlightCitizen?.person) {
    adoptCitizen(
      state.activeSpotlightCitizen.person,
      state.activeSpotlightCitizen.regionId,
      state.activeSpotlightCitizen.regionName
    );
  }
});

$("btn-adopted-visit")?.addEventListener("click", () => {
  visitAdoptedCitizen();
});

$("btn-adopted-unpin")?.addEventListener("click", () => {
  unpinAdoptedCitizen();
});

$("btn-voice")?.addEventListener("click", () => {
  toggleVoice();
});

$("btn-director")?.addEventListener("click", () => {
  director.setAuto(!director.auto);
  if (director.auto) {
    director.modeUntilMs = 0;
    director.tick(performance.now(), true);
  }
});

$("btn-mode")?.addEventListener("click", () => {
  director.setAuto(true);
  director.cycleForcedMode();
});

$("btn-epistemic-lens")?.addEventListener("click", () => {
  cycleEpistemicLens();
});

$("btn-epistemic-exit")?.addEventListener("click", () => {
  setEpistemicLensActor(null, false);
});

$("btn-breaking-why")?.addEventListener("click", (e) => {
  e.stopPropagation();
  const ev = director.activeBreakingEvent;
  openCausalModal(ev || { title: $("breaking-headline")?.textContent || "Breaking Event" });
});

$("btn-causal-close")?.addEventListener("click", () => {
  closeCausalModal();
});

$("causal-modal")?.addEventListener("mousedown", (e) => {
  if (e.target === $("causal-modal")) closeCausalModal();
});

window.addEventListener("resize", () => {
  if (state.causalModalOpen && state.causalChainData) {
    requestAnimationFrame(() => drawCausalSvgConnectors(state.causalChainData));
  }
});

$("btn-minds")?.addEventListener("click", () => {
  toggleLiveMindsDrawer();
});

$("btn-minds-compare")?.addEventListener("click", () => {
  state.mindsCompare = !state.mindsCompare;
  renderLiveMindsDrawer();
});

$("btn-minds-close")?.addEventListener("click", () => {
  toggleLiveMindsDrawer(false);
});

$("btn-ei-close")?.addEventListener("click", () => {
  state.inspectedEntity = null;
  $("entity-inspector")?.classList.add("hidden");
});

$("btn-audio")?.addEventListener("click", async () => {
  await audio.toggle();
  updateAudioButton();
});

$("btn-poll")?.addEventListener("click", () => {
  state.pollOpen = !state.pollOpen;
  renderPollBar();
});

$("btn-auth-submit")?.addEventListener("click", () => {
  const tok = ($("auth-token-input")?.value || "").trim();
  if (!tok) return;
  state.token = tok;
  localStorage.setItem("silt_gm_token", tok);
  refreshAll(true);
  connectWebSocket();
});

$("auth-token-input")?.addEventListener("keydown", (e) => {
  if (e.key === "Enter") $("btn-auth-submit")?.click();
});

window.addEventListener("keydown", async (e) => {
  if (e.target && (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA")) return;
  const k = e.key.toLowerCase();
  if (k === "d") {
    $("btn-director")?.click();
  } else if (k === "m") {
    $("btn-mode")?.click();
  } else if (k === "e") {
    cycleEpistemicLens();
  } else if (k === "f") {
    stage.setPostFXEnabled(!stage.postFXEnabled);
    updatePostFXButton();
  } else if (k === "r") {
    startInstantReplay();
  } else if (k === "c") {
    adoptQuickCitizenFromFocusedTown();
  } else if (k === "v") {
    toggleVoice();
  } else if (k === "t") {
    toggleLiveMindsDrawer();
  } else if (k === "escape") {
    if (state.causalModalOpen) {
      closeCausalModal();
    } else if (state.replayActive) {
      stopInstantReplay(true);
    } else {
      state.inspectedEntity = null;
      $("entity-inspector")?.classList.add("hidden");
    }
  } else if (k === "a") {
    await audio.toggle();
    updateAudioButton();
  } else if (k === "p") {
    state.pollOpen = !state.pollOpen;
    renderPollBar();
  } else if (k === " ") {
    e.preventDefault();
    director.setAuto(true);
    director.modeUntilMs = 0;
    director.tick(performance.now(), true);
  } else if (k >= "1" && k <= "4" && state.pollOpen) {
    castPollVote(Number(k) - 1);
  }
});

// Boot sequence
loadAdoptedCitizen();
updatePostFXButton();
updateVoiceButton();
renderAdoptedCitizenCard(null);
renderPollBar();
if (AUTO_MINDS) {
  toggleLiveMindsDrawer(true);
}
if (AUTO_AUDIO) {
  audio.armAutoEnableOnGesture();
  setTimeout(updateAudioButton, 300);
}

refreshAll(true).then(() => {
  director.tick(performance.now(), true);
  if (state.epistemicLensActorId != null) {
    setEpistemicLensActor(state.epistemicLensActorId, true);
  }
});
connectWebSocket();

// Fallback periodic sync if WebSocket is idle or disconnected
setInterval(() => {
  refreshAll(false);
}, 5000);

// 60fps Main Animation & Director Loop
let lastFrameMs = performance.now();
const startMs = lastFrameMs;

function animate(nowMs) {
  requestAnimationFrame(animate);
  const dt = Math.min(0.05, Math.max(0.001, (nowMs - lastFrameMs) / 1000));
  lastFrameMs = nowMs;
  const elapsed = (nowMs - startMs) / 1000;

  if (!state.replayActive) {
    director.tick(nowMs, false);
  }
  livingLayer.update(dt, elapsed, nowMs);
  stage.update(dt, elapsed);
  updateProjectedOverlays(nowMs);
  renderPipMinimap(nowMs);
}

requestAnimationFrame(animate);
