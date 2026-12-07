// 100% Programmatic Layered 24×24 Dying-Earth Pixel Portraits
// Deterministic Qud / SC2K-advisor pixel-art portraits for Sovereigns, Governors, and Generals.

const SIZE = 24;
const PORTRAIT_CACHE = new Map();
const MAX_CACHE = 512;

// ---------------------------------------------------------------------------
// Deterministic Seeded Hash & PRNG
// ---------------------------------------------------------------------------
function hashString(str) {
  let h = 0x811c9dc5;
  const s = String(str ?? "");
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return h >>> 0;
}

function makeRng(seed) {
  let s = (seed >>> 0) || 0x9e3779b9;
  return () => {
    s = (s + 0x6d2b79f5) | 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function pick(rng, arr) {
  return arr[Math.floor(rng() * arr.length) % arr.length];
}

// ---------------------------------------------------------------------------
// Color Helpers
// ---------------------------------------------------------------------------
function hexToRgb(hex) {
  const clean = String(hex || "#e09a3e").replace("#", "").trim();
  if (clean.length === 3) {
    return [
      parseInt(clean[0] + clean[0], 16),
      parseInt(clean[1] + clean[1], 16),
      parseInt(clean[2] + clean[2], 16),
    ];
  }
  if (clean.length !== 6) return [224, 154, 62];
  const r = parseInt(clean.slice(0, 2), 16);
  const g = parseInt(clean.slice(2, 4), 16);
  const b = parseInt(clean.slice(4, 6), 16);
  if (Number.isNaN(r) || Number.isNaN(g) || Number.isNaN(b)) return [224, 154, 62];
  return [r, g, b];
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

function mixHex(hexA, hexB, t) {
  const [r1, g1, b1] = hexToRgb(hexA);
  const [r2, g2, b2] = hexToRgb(hexB);
  return rgbToHex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t);
}

// ---------------------------------------------------------------------------
// Arid Dying-Earth Palettes
// ---------------------------------------------------------------------------
const SKIN_PALETTES = [
  { base: "#c99564", hi: "#e2b586", lo: "#8c5d38", deep: "#593820" }, // Sun-baked Ochre
  { base: "#82553a", hi: "#a37051", lo: "#543321", deep: "#331c11" }, // Deep Umber
  { base: "#d6bfa1", hi: "#eedac0", lo: "#9e8569", deep: "#69553f" }, // Salt-Alabaster
  { base: "#b26f48", hi: "#cf8c63", lo: "#784528", deep: "#4a2714" }, // Terracotta Bronze
  { base: "#a99166", hi: "#c7af83", lo: "#705d3d", deep: "#453822" }, // Olive Silt
  { base: "#966c52", hi: "#b5896d", lo: "#61412e", deep: "#3b2519" }, // Ash-Tanned Dune
];

const HAIR_PALETTES = [
  { base: "#231d19", hi: "#3e342d", lo: "#120e0c" }, // Obsidian
  { base: "#4f3624", hi: "#735139", lo: "#2b1c11" }, // Burnt Umber
  { base: "#7d6d5a", hi: "#a89882", lo: "#4f4437" }, // Salt-Streaked Ash
  { base: "#b8a993", hi: "#ded1bc", lo: "#7a6f5e" }, // Alkali Silver
  { base: "#6e3425", hi: "#964b37", lo: "#421d14" }, // Cinnabar Henna
];

const EYE_IRIS = ["#52b2a5", "#e0c056", "#8ec06c", "#c99564", "#8bb8e8", "#d47d4e"];

const OUTLINE = "#120e0b";

// ---------------------------------------------------------------------------
// Pixel Primitives
// ---------------------------------------------------------------------------
function px(ctx, x, y, col) {
  if (x < 0 || y < 0 || x >= SIZE || y >= SIZE) return;
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, y | 0, 1, 1);
}

function rect(ctx, x, y, w, h, col) {
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, y | 0, w | 0, h | 0);
}

function hline(ctx, x0, x1, y, col) {
  const a = Math.max(0, Math.min(x0, x1) | 0);
  const b = Math.min(SIZE - 1, Math.max(x0, x1) | 0);
  if (y < 0 || y >= SIZE || a > b) return;
  ctx.fillStyle = col;
  ctx.fillRect(a, y | 0, b - a + 1, 1);
}

function vline(ctx, x, y0, y1, col) {
  const a = Math.max(0, Math.min(y0, y1) | 0);
  const b = Math.min(SIZE - 1, Math.max(y0, y1) | 0);
  if (x < 0 || x >= SIZE || a > b) return;
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, a, 1, b - a + 1);
}

function normalizeRole(role) {
  const r = String(role || "governor").toLowerCase();
  if (r === "sovereign" || r === "ruler" || r === "actor" || r === "exile") return "sovereign";
  if (r === "general" || r === "commander" || r === "army") return "general";
  return "governor";
}

// ---------------------------------------------------------------------------
// Layer 1: Dark Obsidian Frame & Heraldic Banner Backdrop
// ---------------------------------------------------------------------------
function drawBackdrop(ctx, rng, factionColor, danger) {
  const bgDark = mixHex("#14110d", factionColor, 0.14);
  const stripeA = mixHex("#1b1611", factionColor, 0.28);
  const stripeB = mixHex("#100d0a", factionColor, 0.08);
  const pattern = Math.floor(rng() * 3);

  rect(ctx, 2, 2, 20, 20, bgDark);

  for (let y = 2; y <= 21; y++) {
    for (let x = 2; x <= 21; x++) {
      let band = false;
      if (pattern === 0) {
        // Vertical heraldic banner pales
        band = ((x - 2) % 6) < 2;
      } else if (pattern === 1) {
        // Diagonal sash stripes
        band = ((x + y) % 6) < 2;
      } else {
        // Twin flanking banner bars + dark center field
        band = x <= 5 || x >= 18;
      }
      if (band) {
        px(ctx, x, y, stripeA);
      } else if (((x ^ y) & 3) === 0 && y > 13) {
        px(ctx, x, y, stripeB);
      }
    }
  }

  // Subtle corner shadow vignette
  for (const [cx, cy] of [
    [2, 2], [3, 2], [2, 3],
    [21, 2], [20, 2], [21, 3],
    [2, 21], [3, 21], [2, 20],
    [21, 21], [20, 21], [21, 20],
  ]) {
    px(ctx, cx, cy, "#0d0b08");
  }

  // Outer obsidian border & inner bronze/crimson bevel
  rect(ctx, 0, 0, 24, 1, "#080706");
  rect(ctx, 0, 23, 24, 1, "#080706");
  rect(ctx, 0, 0, 1, 24, "#080706");
  rect(ctx, 23, 0, 1, 24, "#080706");

  const bevelHi = danger ? "#7a2421" : mixHex("#3d3225", factionColor, 0.35);
  const bevelLo = danger ? "#421412" : mixHex("#201a13", factionColor, 0.18);
  hline(ctx, 1, 22, 1, bevelHi);
  vline(ctx, 1, 1, 22, bevelHi);
  hline(ctx, 1, 22, 22, bevelLo);
  vline(ctx, 22, 1, 22, bevelLo);
}

// ---------------------------------------------------------------------------
// Layer 2: Role-Specific Shoulders & Regalia
// ---------------------------------------------------------------------------
function drawRegalia(ctx, role, factionColor) {
  const fBase = factionColor;
  const fHi = shade(factionColor, 1.24);
  const fLo = shade(factionColor, 0.62);
  const fDeep = shade(factionColor, 0.38);

  if (role === "sovereign") {
    // Broad regal shoulders + high ochre-trimmed collar + twin seal clasps
    hline(ctx, 4, 19, 16, OUTLINE);
    rect(ctx, 3, 17, 18, 5, fLo);
    vline(ctx, 2, 18, 21, OUTLINE);
    vline(ctx, 21, 18, 21, OUTLINE);
    px(ctx, 3, 17, OUTLINE);
    px(ctx, 20, 17, OUTLINE);

    // Mantle shading & royal drape folds
    rect(ctx, 4, 17, 16, 5, fBase);
    rect(ctx, 4, 18, 3, 4, fLo);
    rect(ctx, 17, 18, 3, 4, fLo);
    vline(ctx, 6, 18, 21, fHi);
    vline(ctx, 17, 18, 21, fDeep);

    // High upturned ochre-trimmed sovereign collar framing the jaw
    vline(ctx, 5, 13, 17, OUTLINE);
    vline(ctx, 18, 13, 17, OUTLINE);
    rect(ctx, 6, 14, 2, 4, fDeep);
    rect(ctx, 16, 14, 2, 4, fDeep);
    // Ochre gold collar trim
    vline(ctx, 6, 13, 17, "#e09a3e");
    vline(ctx, 17, 13, 17, "#e09a3e");
    px(ctx, 6, 13, "#f7d572");
    px(ctx, 17, 13, "#f7d572");
    hline(ctx, 7, 16, 17, "#d99238");

    // Dark inner tunic V + twin wax-seal / brass clasps
    rect(ctx, 9, 17, 6, 5, "#1d1813");
    vline(ctx, 11, 18, 21, "#2e261e");
    // Left clasp
    rect(ctx, 7, 19, 2, 2, "#e09a3e");
    px(ctx, 7, 19, "#fff0b0");
    px(ctx, 8, 20, "#8f2c24");
    // Right clasp
    rect(ctx, 15, 19, 2, 2, "#e09a3e");
    px(ctx, 15, 19, "#fff0b0");
    px(ctx, 16, 20, "#8f2c24");
    // Clasp chain
    hline(ctx, 9, 14, 20, "#b88235");
  } else if (role === "general") {
    // Riveted iron-steel pauldrons + ribbed gorget + faction war-tabard
    const steel = "#64727d";
    const steelHi = "#9baab8";
    const steelLo = "#3b454d";
    const steelDeep = "#232a30";

    // Silhouette outline
    hline(ctx, 4, 19, 16, OUTLINE);
    vline(ctx, 2, 17, 21, OUTLINE);
    vline(ctx, 21, 17, 21, OUTLINE);

    // Breastplate core
    rect(ctx, 4, 17, 16, 5, steelLo);
    rect(ctx, 8, 18, 8, 4, steelDeep);
    // Faction war-tabard center stripe
    rect(ctx, 10, 19, 4, 3, fBase);
    vline(ctx, 10, 19, 21, fHi);
    vline(ctx, 13, 19, 21, fLo);

    // Heavy iron-steel pauldrons (left & right)
    rect(ctx, 3, 16, 5, 5, steel);
    hline(ctx, 4, 7, 16, steelHi);
    hline(ctx, 3, 7, 19, steelLo);
    hline(ctx, 3, 7, 21, steelDeep);
    vline(ctx, 7, 17, 21, OUTLINE);
    // Left pauldron rivets
    px(ctx, 4, 17, "#d6e2ec");
    px(ctx, 6, 17, "#d6e2ec");
    px(ctx, 4, 20, "#9baab8");

    rect(ctx, 16, 16, 5, 5, steel);
    hline(ctx, 16, 19, 16, steelHi);
    hline(ctx, 16, 20, 19, steelLo);
    hline(ctx, 16, 20, 21, steelDeep);
    vline(ctx, 16, 17, 21, OUTLINE);
    // Right pauldron rivets
    px(ctx, 17, 17, "#d6e2ec");
    px(ctx, 19, 17, "#d6e2ec");
    px(ctx, 19, 20, "#9baab8");

    // Ribbed steel gorget across throat
    rect(ctx, 8, 16, 8, 3, steel);
    hline(ctx, 8, 15, 16, steelHi);
    hline(ctx, 8, 15, 18, steelDeep);
    px(ctx, 11, 17, "#d6e2ec");
    px(ctx, 12, 17, "#d6e2ec");
  } else {
    // Governor / Official: layered sandstone desert robe + diagonal faction ledger sash
    const robe = "#8f7758";
    const robeHi = "#b89e7a";
    const robeLo = "#5e4c36";
    const robeDeep = "#3b2f21";

    hline(ctx, 5, 18, 16, OUTLINE);
    px(ctx, 4, 17, OUTLINE);
    px(ctx, 19, 17, OUTLINE);
    vline(ctx, 3, 18, 21, OUTLINE);
    vline(ctx, 20, 18, 21, OUTLINE);

    // Layered sandstone robe folds
    rect(ctx, 4, 17, 16, 5, robe);
    hline(ctx, 5, 18, 17, robeHi);
    rect(ctx, 4, 19, 3, 3, robeLo);
    rect(ctx, 17, 18, 3, 4, robeLo);
    vline(ctx, 8, 18, 21, robeDeep);
    vline(ctx, 15, 18, 21, robeHi);

    // Shawl collar folds
    hline(ctx, 7, 16, 16, robeLo);
    hline(ctx, 8, 15, 17, robeDeep);

    // Diagonal faction-colored ledger sash (left shoulder -> right hip)
    for (let i = 0; i < 5; i++) {
      const sx = 6 + i * 2;
      const sy = 17 + i;
      rect(ctx, sx, sy, 3, 1, fBase);
      px(ctx, sx, sy, fHi);
      px(ctx, sx + 2, sy, fLo);
    }
    // Brass wax-seal pin on sash
    px(ctx, 9, 18, "#f0c451");
    px(ctx, 10, 18, "#fff2b8");
  }
}

// ---------------------------------------------------------------------------
// Layer 3: Head, Face, Eyes & Deterministic Facial Details
// ---------------------------------------------------------------------------
function drawHeadAndFace(ctx, rng, skin, hair, { narrowJaw, facialMark, eyeIris, hostile }) {
  // Neck
  rect(ctx, 10, 15, 4, 2, skin.lo);
  vline(ctx, 9, 15, 16, OUTLINE);
  vline(ctx, 14, 15, 16, OUTLINE);
  hline(ctx, 10, 13, 15, skin.deep); // jaw cast shadow

  // Head silhouette outline
  hline(ctx, 8, 15, 5, OUTLINE);
  vline(ctx, 7, 6, 13, OUTLINE);
  vline(ctx, 16, 6, 13, OUTLINE);
  px(ctx, 8, 14, OUTLINE);
  px(ctx, 15, 14, OUTLINE);
  hline(ctx, 9, 14, 15, OUTLINE);

  // Ears
  px(ctx, 7, 10, skin.lo);
  px(ctx, 7, 11, skin.deep);
  px(ctx, 16, 10, skin.lo);
  px(ctx, 16, 11, skin.deep);

  // Face interior fill
  rect(ctx, 8, 6, 8, 8, skin.base);
  hline(ctx, 9, 14, 14, skin.base);
  if (narrowJaw) {
    px(ctx, 8, 13, OUTLINE);
    px(ctx, 15, 13, OUTLINE);
  }

  // Lighting: desert sun from top-left, cool shade on right & chin
  hline(ctx, 9, 13, 7, skin.hi);
  vline(ctx, 8, 7, 11, skin.hi);
  vline(ctx, 15, 7, 12, skin.lo);
  hline(ctx, 10, 14, 14, skin.lo);
  px(ctx, 14, 13, skin.lo);

  // Nose bridge & tip
  px(ctx, 11, 10, skin.hi);
  px(ctx, 11, 11, skin.hi);
  px(ctx, 12, 11, skin.lo);
  px(ctx, 11, 12, skin.lo);

  // Brows
  const browCol = hair.lo;
  hline(ctx, 9, 10, 9, browCol);
  hline(ctx, 13, 14, 9, browCol);
  if (hostile) {
    // Furrowed angry brow inward
    px(ctx, 10, 9, OUTLINE);
    px(ctx, 13, 9, OUTLINE);
    px(ctx, 11, 10, skin.deep);
  }

  // Expressive Eyes (y=10)
  if (hostile) {
    // Crimson eye-glint when plotting_coup or has_vendetta
    px(ctx, 9, 10, "#9c1916");
    px(ctx, 10, 10, "#ff4842");
    px(ctx, 13, 10, "#ff4842");
    px(ctx, 14, 10, "#9c1916");
    // Tiny specular ember under brow
    px(ctx, 10, 11, "#5c1210");
    px(ctx, 13, 11, "#5c1210");
  } else {
    px(ctx, 9, 10, "#e6dcc8");
    px(ctx, 10, 10, "#15110e");
    px(ctx, 13, 10, "#15110e");
    px(ctx, 14, 10, "#e6dcc8");
    // Subtle iris tint on outer pixel
    px(ctx, 9, 10, mixHex("#e6dcc8", eyeIris, 0.35));
    px(ctx, 14, 10, mixHex("#e6dcc8", eyeIris, 0.35));
  }

  // Mouth (y=13)
  hline(ctx, 10, 13, 13, skin.deep);
  if (!hostile && rng() < 0.45) {
    px(ctx, 11, 13, skin.lo);
  }

  // Deterministic Dying-Earth Facial Details
  if (facialMark === 1) {
    // Trimmed salt-beard / goatee
    hline(ctx, 9, 14, 14, hair.base);
    px(ctx, 9, 13, hair.lo);
    px(ctx, 14, 13, hair.lo);
    px(ctx, 11, 14, hair.hi);
  } else if (facialMark === 2) {
    // Full desert beard
    rect(ctx, 8, 12, 8, 2, hair.base);
    hline(ctx, 9, 14, 14, hair.lo);
    hline(ctx, 10, 13, 13, skin.deep);
    px(ctx, 9, 13, hair.hi);
    px(ctx, 14, 13, hair.hi);
  } else if (facialMark === 3) {
    // Cheek ash-warpaint / salt-clan tattoo
    px(ctx, 8, 11, "#d9c8a9");
    px(ctx, 9, 12, "#d9c8a9");
    px(ctx, 14, 12, "#d9c8a9");
    px(ctx, 15, 11, "#d9c8a9");
  } else if (facialMark === 4) {
    // Diagonal cheek scar
    px(ctx, 13, 11, "#7d3d35");
    px(ctx, 14, 12, "#7d3d35");
    px(ctx, 14, 13, "#a86157");
  } else if (facialMark === 5) {
    // Brass nose-bridge clip / monocle accent
    px(ctx, 11, 10, "#e09a3e");
    px(ctx, 12, 10, "#f5d77a");
  }
}

// ---------------------------------------------------------------------------
// Layer 4: Headgear (Cowl / Brass Salt-Goggles / Bone Diadem / Spore-Veil / Iron Helm)
// ---------------------------------------------------------------------------
function drawHeadgear(ctx, headgear, hair, factionColor, hostile) {
  const fBase = factionColor;
  const fHi = shade(factionColor, 1.25);
  const fLo = shade(factionColor, 0.58);
  const fDeep = shade(factionColor, 0.34);

  if (headgear === "cowl") {
    // Hooded Desert Cowl
    hline(ctx, 7, 16, 3, OUTLINE);
    px(ctx, 6, 4, OUTLINE);
    px(ctx, 17, 4, OUTLINE);
    vline(ctx, 5, 5, 14, OUTLINE);
    vline(ctx, 18, 5, 14, OUTLINE);

    rect(ctx, 6, 4, 12, 3, fBase);
    hline(ctx, 8, 15, 4, fHi);
    rect(ctx, 6, 7, 2, 8, fLo);
    rect(ctx, 16, 7, 2, 8, fDeep);
    vline(ctx, 6, 6, 13, fBase);
    // Cast hood shadow over brow
    hline(ctx, 8, 15, 6, fDeep);
    hline(ctx, 8, 15, 7, OUTLINE);
    // Ochre hem piping
    vline(ctx, 7, 7, 14, "#c99242");
    vline(ctx, 16, 7, 14, "#8a6228");
  } else if (headgear === "goggles") {
    // Desert headwrap + riveted brass salt-goggles on forehead/eyes
    hline(ctx, 8, 15, 4, OUTLINE);
    rect(ctx, 7, 5, 10, 3, hair.base);
    hline(ctx, 8, 14, 5, hair.hi);
    // Cloth headwrap band
    hline(ctx, 7, 16, 6, fLo);
    hline(ctx, 7, 16, 7, fBase);
    // Brass salt-goggle strap
    px(ctx, 7, 8, "#473422");
    px(ctx, 16, 8, "#473422");
    // Twin brass lenses perched across upper brow
    const glass = hostile ? "#ff4b45" : "#52b2a5";
    const glassHi = hostile ? "#ffb5b2" : "#a8f0e6";
    // Left lens
    rect(ctx, 8, 7, 3, 3, "#b87f2d");
    px(ctx, 9, 8, glass);
    px(ctx, 8, 7, "#f0c451");
    px(ctx, 9, 7, glassHi);
    // Bridge
    px(ctx, 11, 8, "#e09a3e");
    px(ctx, 12, 8, "#8c5c1c");
    // Right lens
    rect(ctx, 13, 7, 3, 3, "#b87f2d");
    px(ctx, 14, 8, glass);
    px(ctx, 13, 7, "#f0c451");
    px(ctx, 14, 7, glassHi);
  } else if (headgear === "diadem") {
    // Hair + Ivory Bone & Ochre Seal Diadem
    hline(ctx, 8, 15, 4, OUTLINE);
    rect(ctx, 7, 5, 10, 3, hair.base);
    hline(ctx, 8, 14, 5, hair.hi);
    px(ctx, 7, 8, hair.lo);
    px(ctx, 16, 8, hair.lo);
    px(ctx, 7, 9, hair.lo);
    px(ctx, 16, 9, hair.lo);

    // Bone diadem horns/crown points
    px(ctx, 8, 4, "#e8dec8");
    px(ctx, 11, 3, "#fff4d9");
    px(ctx, 12, 3, "#e8dec8");
    px(ctx, 15, 4, "#c9bda3");
    // Circlet band
    hline(ctx, 7, 16, 6, "#d9ccb2");
    hline(ctx, 8, 15, 5, "#e09a3e");
    // Central faction seal jewel
    px(ctx, 11, 5, fHi);
    px(ctx, 12, 5, fBase);
    px(ctx, 11, 6, "#f7d572");
    px(ctx, 12, 6, "#b87a24");
  } else if (headgear === "veil") {
    // Spore-Veil / Desert Turban & Lower Face Scarf
    hline(ctx, 7, 16, 3, OUTLINE);
    rect(ctx, 6, 4, 12, 4, fBase);
    hline(ctx, 8, 15, 4, fHi);
    hline(ctx, 7, 16, 6, fLo);
    // Forehead amber talisman
    px(ctx, 11, 6, "#f0c451");
    px(ctx, 12, 6, "#e09a3e");
    // Side drapery
    vline(ctx, 6, 7, 14, fLo);
    vline(ctx, 17, 7, 14, fDeep);
    // Lower spore-veil scarf wrapping mouth & chin (leaves eyes visible!)
    rect(ctx, 7, 12, 10, 3, fBase);
    hline(ctx, 8, 15, 12, fHi);
    hline(ctx, 8, 15, 14, fLo);
    px(ctx, 10, 13, fLo);
    px(ctx, 13, 13, fLo);
  } else {
    // Riveted Iron Helm (General-favored domed bascinet + nasal guard)
    const helm = "#6c7a86";
    const helmHi = "#a6b6c4";
    const helmLo = "#414b54";
    const helmDeep = "#242b30";

    hline(ctx, 8, 15, 3, OUTLINE);
    px(ctx, 7, 4, OUTLINE);
    px(ctx, 16, 4, OUTLINE);
    vline(ctx, 6, 5, 12, OUTLINE);
    vline(ctx, 17, 5, 12, OUTLINE);

    rect(ctx, 7, 4, 10, 4, helm);
    hline(ctx, 8, 14, 4, helmHi);
    hline(ctx, 7, 16, 7, helmLo);
    // Brow rim + rivets
    hline(ctx, 7, 16, 8, helmDeep);
    px(ctx, 8, 7, "#dce8f2");
    px(ctx, 15, 7, "#dce8f2");
    // Faction plume crest on top
    hline(ctx, 11, 12, 2, fHi);
    hline(ctx, 10, 13, 3, fBase);
    // Cheek guards
    rect(ctx, 7, 9, 1, 4, helmLo);
    rect(ctx, 16, 9, 1, 4, helmDeep);
    // Nasal bar between eyes
    vline(ctx, 11, 8, 11, helmHi);
    vline(ctx, 12, 8, 11, helmLo);
  }
}

// ---------------------------------------------------------------------------
// Layer 5: Dynamic Mood / Status Pips & Fallen/Dead Cracked Tint
// ---------------------------------------------------------------------------
function applyFallenTreatment(ctx) {
  const img = ctx.getImageData(0, 0, SIZE, SIZE);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    const lum = d[i] * 0.299 + d[i + 1] * 0.587 + d[i + 2] * 0.114;
    // Cold desaturated dying-earth ash tint
    d[i] = Math.round(lum * 0.54 + 6);
    d[i + 1] = Math.round(lum * 0.50 + 5);
    d[i + 2] = Math.round(lum * 0.45 + 4);
  }
  ctx.putImageData(img, 0, 0);

  // Diagonal fractured portrait crack across frame
  const crack = [
    [19, 2], [18, 3], [17, 4], [17, 5], [16, 6], [15, 7],
    [14, 8], [13, 8], [12, 9], [11, 10], [10, 11], [10, 12],
    [9, 13], [8, 14], [7, 15], [6, 16], [5, 17], [4, 18], [3, 19],
    // Secondary hairline fork
    [12, 10], [13, 11], [14, 12], [15, 12],
  ];
  for (const [x, y] of crack) {
    px(ctx, x + 1, y, "#4f473e");
  }
  for (const [x, y] of crack) {
    px(ctx, x, y, "#070605");
  }
}

function drawMoodPips(ctx, { plotting, vendetta, stashing, fearful }) {
  // 1. Crimson top-right warning pip when plotting_coup or has_vendetta
  if (plotting || vendetta) {
    rect(ctx, 18, 2, 4, 4, "#140908");
    rect(ctx, 19, 2, 3, 3, "#e6322e");
    px(ctx, 20, 3, "#ffd4d0");
    px(ctx, 19, 2, "#ff6b66");
  }

  // 2. Amber coin gleam (bottom-right) when secret_food_stash > 0
  if (stashing) {
    rect(ctx, 18, 18, 4, 4, "#141008");
    rect(ctx, 19, 19, 3, 3, "#d99b26");
    px(ctx, 20, 20, "#fff4b8");
    px(ctx, 19, 19, "#f5cc58");
    px(ctx, 21, 21, "#8f5c14");
  }

  // 3. Cyan sweat/fear drop (cheek & top-left pip) when audit_fear > 0.55
  if (fearful) {
    // Cheek sweat drop
    px(ctx, 16, 8, "#0e1c21");
    px(ctx, 16, 9, "#4ad5e0");
    px(ctx, 16, 10, "#b8fbff");
    // Top-left cyan pip
    rect(ctx, 2, 2, 3, 4, "#0b1417");
    px(ctx, 3, 2, "#5ce1e6");
    rect(ctx, 2, 3, 3, 2, "#3bb8c7");
    px(ctx, 3, 3, "#d4fdff");
  }
}

// ---------------------------------------------------------------------------
// Public Cached Renderer
// ---------------------------------------------------------------------------
export function getPortraitDataUrl({
  id = 0,
  name = "",
  role = "governor",
  factionColor = "#e09a3e",
  plotting = false,
  vendetta = false,
  stashing = false,
  fearful = false,
  fallen = false,
} = {}) {
  const normRole = normalizeRole(role);
  const fCol = String(factionColor || "#e09a3e");
  const key = `${id}|${name}|${normRole}|${fCol}|${plotting ? 1 : 0}|${vendetta ? 1 : 0}|${stashing ? 1 : 0}|${fearful ? 1 : 0}|${fallen ? 1 : 0}`;
  const cached = PORTRAIT_CACHE.get(key);
  if (cached) return cached;

  if (typeof document === "undefined") {
    return "";
  }

  const canvas = document.createElement("canvas");
  canvas.width = SIZE;
  canvas.height = SIZE;
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;

  const seed = hashString(`${id}:${name}:${normRole}`);
  const rng = makeRng(seed);

  const skin = pick(rng, SKIN_PALETTES);
  const hair = pick(rng, HAIR_PALETTES);
  const eyeIris = pick(rng, EYE_IRIS);
  const narrowJaw = rng() < 0.42;
  const facialMark = Math.floor(rng() * 6); // 0=clean, 1=goatee, 2=beard, 3=warpaint, 4=scar, 5=clip

  // Role-weighted headgear selection
  let headgearPool;
  if (normRole === "sovereign") {
    headgearPool = ["diadem", "diadem", "diadem", "cowl", "veil", "goggles"];
  } else if (normRole === "general") {
    headgearPool = ["helm", "helm", "helm", "goggles", "cowl"];
  } else {
    headgearPool = ["cowl", "goggles", "veil", "diadem", "cowl", "goggles", "helm"];
  }
  const headgear = pick(rng, headgearPool);
  const hostile = Boolean(!fallen && (plotting || vendetta));

  // Compose layers back-to-front
  drawBackdrop(ctx, rng, fCol, hostile);
  drawRegalia(ctx, normRole, fCol);
  drawHeadAndFace(ctx, rng, skin, hair, { narrowJaw, facialMark, eyeIris, hostile });
  drawHeadgear(ctx, headgear, hair, fCol, hostile);

  if (fallen) {
    applyFallenTreatment(ctx);
  } else {
    drawMoodPips(ctx, {
      plotting: Boolean(plotting),
      vendetta: Boolean(vendetta),
      stashing: Boolean(stashing),
      fearful: Boolean(fearful),
    });
  }

  const url = canvas.toDataURL("image/png");
  if (PORTRAIT_CACHE.size >= MAX_CACHE) {
    const firstKey = PORTRAIT_CACHE.keys().next().value;
    PORTRAIT_CACHE.delete(firstKey);
  }
  PORTRAIT_CACHE.set(key, url);
  return url;
}
