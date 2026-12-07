// Procedural Faction Heraldry & High-Contrast Palettes for Silt & Seal
// Deterministic 2-tone heraldic palettes + 8 crisp 16×16 pixel-art heraldic shield crests.

const CREST_SIZE = 16;
const HERALDRY_CACHE = new Map();
const CREST_URL_CACHE = new Map();
const REGISTERED_SOVEREIGN_SLOTS = new Map();
let _registeredSovereignSig = "";

// ---------------------------------------------------------------------------
// Curated High-Contrast 2-Tone Heraldic Palettes (never muddy or ambiguous)
// ---------------------------------------------------------------------------
export const SOVEREIGN_PALETTES = [
  { name: "Burnished Ochre",    primary: "#e09a3e", secondary: "#f6dfad", dark: "#4a2c0c" },
  { name: "Oxidized Verdigris", primary: "#48bfb0", secondary: "#c4f2eb", dark: "#123b36" },
  { name: "Crimson Cinnabar",   primary: "#e2584f", secondary: "#ffd884", dark: "#521614" },
  { name: "Spore Violet",       primary: "#b975eb", secondary: "#f0c451", dark: "#381852" },
  { name: "Cobalt Steel",       primary: "#639bff", secondary: "#dce9ff", dark: "#152b54" },
  { name: "Moss Olive",         primary: "#8ec06c", secondary: "#e8dec8", dark: "#243b17" },
  { name: "Terracotta Rose",    primary: "#e57d9a", secondary: "#ffe6d1", dark: "#4d1a2a" },
  { name: "Gilded Brass",       primary: "#eab843", secondary: "#94ede0", dark: "#45330a" },
];

export const FREE_POWER_PALETTES = {
  syndicate: { name: "Gilded Obsidian",       primary: "#f2c649", secondary: "#fff1b8", dark: "#241b09", crestIndex: 5 },
  mercenary: { name: "Iron Crimson",          primary: "#d94e45", secondary: "#cfd9e6", dark: "#381211", crestIndex: 6 },
  cult:      { name: "Bioluminescent Violet", primary: "#c17bf2", secondary: "#b8ff78", dark: "#2b133d", crestIndex: 7 },
  exile:     { name: "Ashen Ochre",           primary: "#b88a56", secondary: "#d8ccb8", dark: "#2e2419", crestIndex: 2 },
};

export const CREST_NAMES = [
  "Split Sluice",
  "Twin Chalice",
  "Salt Chevron",
  "Spore Crown",
  "Obsidian Eye",
  "Gilded Scales",
  "Ashen Spear",
  "Weeping Spore",
];

// ---------------------------------------------------------------------------
// Deterministic Hash & Color Utilities
// ---------------------------------------------------------------------------
function hashStr(str) {
  let h = 0x811c9dc5;
  const s = String(str ?? "");
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

function hexToRgb(hex) {
  const clean = String(hex || "#e09a3e").replace("#", "").trim();
  if (clean.length !== 6) return [224, 154, 62];
  return [
    parseInt(clean.slice(0, 2), 16),
    parseInt(clean.slice(2, 4), 16),
    parseInt(clean.slice(4, 6), 16),
  ];
}

function rgbToHex(r, g, b) {
  const c = (v) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    c(r).toString(16).padStart(2, "0") +
    c(g).toString(16).padStart(2, "0") +
    c(b).toString(16).padStart(2, "0")
  );
}

function shade(hex, factor) {
  const [r, g, b] = hexToRgb(hex);
  return rgbToHex(r * factor, g * factor, b * factor);
}

// ---------------------------------------------------------------------------
// 16×16 Pixel-Art Shield Mask & Primitives
// ---------------------------------------------------------------------------
// Row spans [x0, x1] inclusive for a crisp medieval heater shield inside 16×16
// (leaving 1px outer room for crisp dark outline)
const SHIELD_SPANS = [
  null,       // y=0 (outline)
  [2, 13],    // y=1
  [2, 13],    // y=2
  [2, 13],    // y=3
  [2, 13],    // y=4
  [2, 13],    // y=5
  [2, 13],    // y=6
  [2, 13],    // y=7
  [2, 13],    // y=8
  [3, 12],    // y=9
  [3, 12],    // y=10
  [4, 11],    // y=11
  [5, 10],    // y=12
  [6, 9],     // y=13
  [7, 8],     // y=14
  null,       // y=15 (outline)
];

function insideShield(x, y) {
  if (y < 0 || y >= CREST_SIZE) return false;
  const sp = SHIELD_SPANS[y];
  if (!sp) return false;
  return x >= sp[0] && x <= sp[1];
}

function px(ctx, x, y, col, clipShield = true) {
  const ix = x | 0;
  const iy = y | 0;
  if (ix < 0 || iy < 0 || ix >= CREST_SIZE || iy >= CREST_SIZE) return;
  if (clipShield && !insideShield(ix, iy)) return;
  ctx.fillStyle = col;
  ctx.fillRect(ix, iy, 1, 1);
}

function fillShieldField(ctx, fieldFn) {
  for (let y = 1; y <= 14; y++) {
    const sp = SHIELD_SPANS[y];
    if (!sp) continue;
    for (let x = sp[0]; x <= sp[1]; x++) {
      ctx.fillStyle = fieldFn(x, y);
      ctx.fillRect(x, y, 1, 1);
    }
  }
}

function drawShieldFrame(ctx, primary, secondary, dark) {
  const rimHi = secondary;
  const rimLo = shade(primary, 0.62);

  // Inner metallic bezel along shield perimeter
  for (let y = 1; y <= 14; y++) {
    const sp = SHIELD_SPANS[y];
    if (!sp) continue;
    const [x0, x1] = sp;
    if (y === 1) {
      for (let x = x0; x <= x1; x++) px(ctx, x, y, x < 10 ? rimHi : primary, false);
    } else if (y === 14) {
      for (let x = x0; x <= x1; x++) px(ctx, x, y, rimLo, false);
    } else {
      px(ctx, x0, y, y <= 8 ? rimHi : primary, false);
      px(ctx, x1, y, y <= 6 ? primary : rimLo, false);
    }
  }
  // Top-left specular corner pixel
  px(ctx, 2, 1, "#ffffff", false);

  // Crisp 1px obsidian outer outline around all opaque pixels
  const img = ctx.getImageData(0, 0, CREST_SIZE, CREST_SIZE);
  const d = img.data;
  const border = [];
  for (let y = 0; y < CREST_SIZE; y++) {
    for (let x = 0; x < CREST_SIZE; x++) {
      if (d[(y * CREST_SIZE + x) * 4 + 3] > 0) continue;
      const up = y > 0 && d[((y - 1) * CREST_SIZE + x) * 4 + 3] > 180;
      const dn = y + 1 < CREST_SIZE && d[((y + 1) * CREST_SIZE + x) * 4 + 3] > 180;
      const lf = x > 0 && d[(y * CREST_SIZE + (x - 1)) * 4 + 3] > 180;
      const rt = x + 1 < CREST_SIZE && d[(y * CREST_SIZE + (x + 1)) * 4 + 3] > 180;
      if (up || dn || lf || rt) border.push([x, y]);
    }
  }
  ctx.fillStyle = shade(dark, 0.35);
  for (const [x, y] of border) {
    ctx.fillRect(x, y, 1, 1);
  }
}

// ---------------------------------------------------------------------------
// 8 Procedural 16×16 Pixel Heraldic Crests
// ---------------------------------------------------------------------------
function drawCrestPixels(ctx, crestIndex, primary, secondary, dark) {
  const priHi = shade(primary, 1.22);
  const priLo = shade(primary, 0.68);
  const secLo = shade(secondary, 0.78);
  const ink = "#14100d";

  switch (crestIndex % 8) {
    case 0: {
      // 0: Split Sluice — quartered field + aqueduct gate arch & canal bar
      fillShieldField(ctx, (x, y) => {
        const quad = (x < 8) !== (y < 8);
        return quad ? primary : dark;
      });
      // Twin stone gate piers
      for (let y = 4; y <= 10; y++) {
        px(ctx, 5, y, secondary);
        px(ctx, 10, y, secondary);
      }
      // Top sluice lintel
      for (let x = 4; x <= 11; x++) px(ctx, x, 4, "#fff8e0");
      for (let x = 5; x <= 10; x++) px(ctx, x, 5, secLo);
      // Central iron portcullis bars
      px(ctx, 7, 6, ink);
      px(ctx, 8, 6, ink);
      px(ctx, 7, 7, secondary);
      px(ctx, 8, 7, secondary);
      // Flowing canal water cascade below arch
      for (let x = 6; x <= 9; x++) {
        px(ctx, x, 8, "#5ce6d6");
        px(ctx, x, 9, "#2d9c90");
        px(ctx, x, 10, x % 2 === 0 ? "#a3fff4" : "#3bb8aa");
      }
      px(ctx, 7, 11, "#5ce6d6");
      px(ctx, 8, 11, "#2d9c90");
      break;
    }

    case 1: {
      // 1: Twin Chalice — per-pale split field + twin ceremonial cistern chalices
      fillShieldField(ctx, (x, _y) => (x < 8 ? dark : priLo));
      // Center vertical divider line
      for (let y = 2; y <= 13; y++) px(ctx, 8, y, primary);
      const drawCup = (cx, col, hi) => {
        px(ctx, cx - 1, 4, hi);
        px(ctx, cx, 4, col);
        px(ctx, cx + 1, 4, col);
        px(ctx, cx - 1, 5, col);
        px(ctx, cx, 5, hi);
        px(ctx, cx + 1, 5, col);
        px(ctx, cx, 6, col);
        px(ctx, cx, 7, col);
        px(ctx, cx, 8, col);
        px(ctx, cx - 1, 9, col);
        px(ctx, cx, 9, hi);
        px(ctx, cx + 1, 9, col);
      };
      drawCup(5, secondary, "#ffffff");
      drawCup(10, secondary, "#ffffff");
      // Salt droplet beneath
      px(ctx, 7, 11, priHi);
      px(ctx, 8, 11, secondary);
      px(ctx, 7, 12, secondary);
      break;
    }

    case 2: {
      // 2: Salt Chevron — bold heraldic chevron + 3 salt-crystal diamonds
      fillShieldField(ctx, (x, y) => {
        const chev = Math.abs(x - 7.5) + (y - 5.5);
        if (chev >= 2.5 && chev <= 5.2 && y >= 5 && y <= 11) return secondary;
        return y < 8 ? primary : dark;
      });
      // Top-left & top-right salt diamonds
      for (const [sx, sy] of [[5, 4], [10, 4], [7, 10]]) {
        px(ctx, sx, sy - 1, "#ffffff");
        px(ctx, sx - 1, sy, secondary);
        px(ctx, sx, sy, "#ffffff");
        px(ctx, sx + 1, sy, secLo);
        px(ctx, sx, sy + 1, secLo);
      }
      break;
    }

    case 3: {
      // 3: Spore Crown — dark obsidian chief + 3-point fungal crown & glowing orbs
      fillShieldField(ctx, (_x, y) => (y <= 5 ? dark : primary));
      // Banded fess divider
      for (let x = 3; x <= 12; x++) px(ctx, x, 10, dark);
      // 3-point heraldic crown
      for (let x = 4; x <= 11; x++) {
        px(ctx, x, 8, secondary);
        px(ctx, x, 9, secLo);
      }
      // Crown tines
      px(ctx, 4, 6, secondary); px(ctx, 4, 7, secondary);
      px(ctx, 7, 5, "#ffffff"); px(ctx, 8, 5, secondary);
      px(ctx, 7, 6, secondary); px(ctx, 8, 6, secondary);
      px(ctx, 7, 7, secondary); px(ctx, 8, 7, secondary);
      px(ctx, 11, 6, secondary); px(ctx, 11, 7, secondary);
      // Floating spore orbs above tines
      px(ctx, 4, 4, "#f0c451");
      px(ctx, 7, 3, "#ffffff");
      px(ctx, 11, 4, "#f0c451");
      // Center jewel
      px(ctx, 7, 8, priHi);
      px(ctx, 8, 8, dark);
      break;
    }

    case 4: {
      // 4: Obsidian Eye — per-fess band + sharp diamond watcher eye
      fillShieldField(ctx, (_x, y) => (y >= 5 && y <= 9 ? dark : primary));
      // Eye outer sclera diamond
      for (let dx = -3; dx <= 3; dx++) {
        const span = Math.max(0, 2 - Math.floor(Math.abs(dx) * 0.7));
        for (let dy = -span; dy <= span; dy++) {
          px(ctx, 8 + dx, 7 + dy, secondary);
        }
      }
      // Slit obsidian pupil + bright glint
      px(ctx, 7, 6, ink); px(ctx, 8, 6, ink);
      px(ctx, 7, 7, priHi); px(ctx, 8, 7, ink);
      px(ctx, 7, 8, ink); px(ctx, 8, 8, ink);
      px(ctx, 7, 6, "#ffffff");
      // Lower chevron bar
      for (let x = 5; x <= 10; x++) px(ctx, x, 11, dark);
      px(ctx, 7, 12, secondary);
      px(ctx, 8, 12, secondary);
      break;
    }

    case 5: {
      // 5: Gilded Scales — Syndicate signature dark/gold quartered shield + balance scales
      fillShieldField(ctx, (x, y) => {
        const borderBand = x === 3 || x === 12 || y === 2;
        if (borderBand) return priLo;
        return ((x < 8) === (y < 8)) ? dark : shade(dark, 1.45);
      });
      // Pillar & base
      for (let y = 4; y <= 11; y++) {
        px(ctx, 7, y, primary);
        px(ctx, 8, y, priLo);
      }
      for (let x = 6; x <= 9; x++) px(ctx, x, 11, secondary);
      px(ctx, 7, 3, "#ffffff");
      // Balance beam
      for (let x = 4; x <= 11; x++) px(ctx, x, 5, secondary);
      // Chains & weighing pans
      px(ctx, 4, 6, primary); px(ctx, 4, 7, primary);
      px(ctx, 11, 6, primary); px(ctx, 11, 7, primary);
      px(ctx, 3, 8, secondary); px(ctx, 4, 8, "#ffffff"); px(ctx, 5, 8, secondary);
      px(ctx, 4, 9, primary);
      px(ctx, 10, 8, secondary); px(ctx, 11, 8, "#ffffff"); px(ctx, 12, 8, secondary);
      px(ctx, 11, 9, primary);
      break;
    }

    case 6: {
      // 6: Ashen Spear — Mercenary diagonal bend + upright iron spear & crimson pennon
      fillShieldField(ctx, (x, y) => ((x + y) % 5 < 2 ? dark : priLo));
      // Heavy iron spear shaft
      for (let y = 3; y <= 12; y++) {
        px(ctx, 7, y, secondary);
        px(ctx, 8, y, "#8a99a8");
      }
      // Razor spearhead
      px(ctx, 7, 2, "#ffffff");
      px(ctx, 6, 3, secondary); px(ctx, 8, 3, secondary);
      px(ctx, 6, 4, "#ffffff"); px(ctx, 8, 4, "#8a99a8");
      // Crossguard
      for (let x = 5; x <= 10; x++) px(ctx, x, 6, primary);
      // Fluttering war-pennon off right of shaft
      px(ctx, 9, 5, primary); px(ctx, 10, 5, priHi); px(ctx, 11, 5, primary);
      px(ctx, 9, 6, priHi); px(ctx, 10, 6, primary);
      px(ctx, 9, 7, primary); px(ctx, 10, 7, priLo); px(ctx, 11, 7, primary);
      break;
    }

    case 7:
    default: {
      // 7: Weeping Spore — Cult bioluminescent fungal dome & falling glowing spores
      fillShieldField(ctx, (_x, y) => (y <= 8 ? dark : priLo));
      // Glowing fungal cap dome
      for (let x = 5; x <= 10; x++) px(ctx, x, 4, primary);
      for (let x = 4; x <= 11; x++) px(ctx, x, 5, priHi);
      for (let x = 4; x <= 11; x++) px(ctx, x, 6, primary);
      // Bioluminescent spots on cap
      px(ctx, 6, 5, secondary);
      px(ctx, 9, 5, secondary);
      px(ctx, 7, 4, "#ffffff");
      // Stalk
      for (let y = 7; y <= 11; y++) {
        px(ctx, 7, y, "#e6dcf0");
        px(ctx, 8, y, "#b3a3c7");
      }
      // Falling glowing weeping spore teardrops
      px(ctx, 5, 8, secondary);
      px(ctx, 5, 10, "#ffffff");
      px(ctx, 10, 8, secondary);
      px(ctx, 10, 10, secondary);
      px(ctx, 7, 12, secondary);
      px(ctx, 8, 12, primary);
      break;
    }
  }
}

function renderCrestDataUrl(crestIndex, primary, secondary, dark) {
  const key = `${crestIndex}|${primary}|${secondary}|${dark}`;
  const cached = CREST_URL_CACHE.get(key);
  if (cached !== undefined) return cached;

  if (typeof document === "undefined") {
    CREST_URL_CACHE.set(key, "");
    return "";
  }

  const canvas = document.createElement("canvas");
  canvas.width = CREST_SIZE;
  canvas.height = CREST_SIZE;
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;

  drawCrestPixels(ctx, crestIndex, primary, secondary, dark);
  drawShieldFrame(ctx, primary, secondary, dark);

  const url = canvas.toDataURL("image/png");
  CREST_URL_CACHE.set(key, url);
  return url;
}

// ---------------------------------------------------------------------------
// World Actor Registration: Guaranteed Unique Sequential Sovereign Heraldry
// ---------------------------------------------------------------------------
export function registerWorldActors(actors) {
  if (!Array.isArray(actors)) return;
  const sovereigns = actors
    .filter((a) => {
      if (!a || (a.id == null && a.actor_id == null)) return false;
      const k = String(a.actor_kind ?? a.kind ?? "sovereign").toLowerCase();
      return !FREE_POWER_PALETTES[k];
    })
    .slice()
    .sort((a, b) => {
      const aid = a.id ?? a.actor_id;
      const bid = b.id ?? b.actor_id;
      const na = Number(aid);
      const nb = Number(bid);
      if (Number.isFinite(na) && Number.isFinite(nb) && na !== nb) return na - nb;
      return String(aid).localeCompare(String(bid));
    });

  const sig = sovereigns.map((a) => String(a.id ?? a.actor_id)).join(",");
  if (sig === _registeredSovereignSig && REGISTERED_SOVEREIGN_SLOTS.size === sovereigns.length) {
    return;
  }

  _registeredSovereignSig = sig;
  REGISTERED_SOVEREIGN_SLOTS.clear();
  HERALDRY_CACHE.clear();

  for (let i = 0; i < sovereigns.length; i++) {
    const sid = String(sovereigns[i].id ?? sovereigns[i].actor_id);
    REGISTERED_SOVEREIGN_SLOTS.set(sid, i);
  }
}

// ---------------------------------------------------------------------------
// Public API: getFactionHeraldry(actorOrId, actorKind, name)
// ---------------------------------------------------------------------------
export function getFactionHeraldry(actorOrId, actorKind, name) {
  let id = null;
  let kind = actorKind;
  let nm = name;

  if (actorOrId && typeof actorOrId === "object") {
    id = actorOrId.id ?? actorOrId.actor_id ?? null;
    kind = kind ?? actorOrId.actor_kind ?? actorOrId.kind;
    nm = nm ?? actorOrId.name ?? actorOrId.actor_name;
  } else {
    id = actorOrId;
  }

  if (id == null && !nm && !kind) {
    return {
      primary: "#6e6254",
      secondary: "#cfc3ad",
      dark: "#26201a",
      crestName: "Unclaimed",
      crestDataUrl: renderCrestDataUrl(2, "#6e6254", "#cfc3ad", "#26201a"),
    };
  }

  const normKind = String(kind || "sovereign").toLowerCase();
  const idStr = id != null ? String(id) : "";
  const nmStr = String(nm || "");
  const cacheKey = `${idStr}|${normKind}|${nmStr}`;
  const hit = HERALDRY_CACHE.get(cacheKey);
  if (hit) return hit;

  const h = hashStr(`${idStr}:${nmStr}:${normKind}`);
  const numId = Number(id);

  let primary;
  let secondary;
  let dark;
  let crestIndex;

  if (FREE_POWER_PALETTES[normKind]) {
    const fp = FREE_POWER_PALETTES[normKind];
    primary = fp.primary;
    secondary = fp.secondary;
    dark = fp.dark;
    crestIndex = fp.crestIndex;
  } else if (REGISTERED_SOVEREIGN_SLOTS.has(idStr)) {
    // Guaranteed unique sequential palette & crest index per Sovereign sorted by actor.id:
    // #0 Burnished Ochre + Split Sluice, #1 Oxidized Verdigris + Twin Chalice, #2+ Crimson, Violet, Cobalt, Moss...
    const slot = REGISTERED_SOVEREIGN_SLOTS.get(idStr);
    const pal = SOVEREIGN_PALETTES[slot % SOVEREIGN_PALETTES.length];
    primary = pal.primary;
    secondary = pal.secondary;
    dark = pal.dark;
    crestIndex = slot % CREST_NAMES.length;
  } else {
    // Fallback Knuth multiplicative hash (high bits so IDs separated by 8 never collide)
    const knuth = Number.isFinite(numId)
      ? (Math.imul(Math.trunc(numId), 2654435761) >>> 0)
      : h;
    const palIdx = (knuth >>> 24) % SOVEREIGN_PALETTES.length;
    const pal = SOVEREIGN_PALETTES[palIdx];
    primary = pal.primary;
    secondary = pal.secondary;
    dark = pal.dark;
    crestIndex = ((knuth >>> 16) ^ (knuth >>> 8)) % 5;
  }

  const crestName = CREST_NAMES[crestIndex % CREST_NAMES.length];
  const crestDataUrl = renderCrestDataUrl(crestIndex, primary, secondary, dark);

  const result = {
    primary,
    secondary,
    dark,
    crestName,
    crestDataUrl,
  };
  HERALDRY_CACHE.set(cacheKey, result);
  return result;
}
