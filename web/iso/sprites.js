// Programmatic SimCity 2000 Dying-Earth Isometric Pixel-Art Sprite & Tile Cache
// 100% Canvas pixel-art — integer coordinates, imageSmoothingEnabled = false, deterministic dithering.

export const TILE_W = 48;
export const TILE_H = 24;
export const SKIRT_H = 14;
export const ELEV_STEP = 10;

// ---------------------------------------------------------------------------
// Deterministic Hash / PRNG for flicker-free pixel dithering
// ---------------------------------------------------------------------------
function hash2d(x, y, seed = 1337) {
  let h = (x * 374761393 + y * 668265263 + seed * 1442695041) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

// ---------------------------------------------------------------------------
// Pixel-Art Offscreen Canvas Primitives
// ---------------------------------------------------------------------------
function makeCanvas(w, h) {
  const c = document.createElement("canvas");
  c.width = w;
  c.height = h;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  return { canvas: c, ctx };
}

function px(ctx, x, y, col) {
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, y | 0, 1, 1);
}

function rect(ctx, x, y, w, h, col) {
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, y | 0, w | 0, h | 0);
}

function hline(ctx, x0, x1, y, col) {
  const a = Math.min(x0, x1) | 0;
  const b = Math.max(x0, x1) | 0;
  ctx.fillStyle = col;
  ctx.fillRect(a, y | 0, b - a + 1, 1);
}

function vline(ctx, x, y0, y1, col) {
  const a = Math.min(y0, y1) | 0;
  const b = Math.max(y0, y1) | 0;
  ctx.fillStyle = col;
  ctx.fillRect(x | 0, a, 1, b - a + 1);
}

// Parse hex "#rrggbb" -> [r, g, b]
function hexToRgb(hex) {
  const s = String(hex || "#e09a3e").replace("#", "");
  if (s.length !== 6) return [224, 154, 62];
  return [
    parseInt(s.slice(0, 2), 16),
    parseInt(s.slice(2, 4), 16),
    parseInt(s.slice(4, 6), 16),
  ];
}

function rgbToHex(r, g, b) {
  const clamp = (v) => Math.max(0, Math.min(255, Math.round(v)));
  return (
    "#" +
    clamp(r).toString(16).padStart(2, "0") +
    clamp(g).toString(16).padStart(2, "0") +
    clamp(b).toString(16).padStart(2, "0")
  );
}

function shadeColor(hex, factor) {
  const [r, g, b] = hexToRgb(hex);
  return rgbToHex(r * factor, g * factor, b * factor);
}

// Exact integer 2:1 isometric diamond row span for TILE_W=48, TILE_H=24
// Row y in 0..23 -> [x0, x1] inclusive inside 0..47
function diamondRowSpan(y) {
  if (y < 0 || y >= TILE_H) return null;
  if (y < 12) {
    const half = y * 2 + 2; // y=0 -> 2px wide (22..25? let's center cleanly on 23..24)
    return [24 - half, 23 + half];
  } else {
    const dy = 23 - y;
    const half = dy * 2 + 2;
    return [24 - half, 23 + half];
  }
}

// Draw a 1px dark outline around all opaque pixels of an offscreen sprite canvas
function addPixelOutline(canvas, outlineColor = "#1a140f") {
  const w = canvas.width;
  const h = canvas.height;
  const ctx = canvas.getContext("2d");
  const img = ctx.getImageData(0, 0, w, h);
  const d = img.data;
  const toOutline = [];

  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const a = d[(y * w + x) * 4 + 3];
      if (a > 0) continue;
      // Check 4-neighbors
      const up = y > 0 && d[((y - 1) * w + x) * 4 + 3] > 200;
      const dn = y + 1 < h && d[((y + 1) * w + x) * 4 + 3] > 200;
      const lf = x > 0 && d[(y * w + (x - 1)) * 4 + 3] > 200;
      const rt = x + 1 < w && d[(y * w + (x + 1)) * 4 + 3] > 200;
      if (up || dn || lf || rt) {
        toOutline.push([x, y]);
      }
    }
  }
  ctx.fillStyle = outlineColor;
  for (const [x, y] of toOutline) {
    ctx.fillRect(x, y, 1, 1);
  }
  return canvas;
}

// Draw an isometric pixel-art rectangular block (box) anchored at bottom-front corner (cx, by)
// rx = half-width in pixels along X (even integer), ry = half-depth in pixels (usually rx/2), h = wall height
function drawIsoBox(ctx, cx, by, rx, ry, h, colors) {
  const { top, topHi, left, leftShade, right, rightShade, edge } = colors;
  const topBy = by - h;

  // Left (SW) face: from x = cx - rx .. cx - 1
  for (let dx = 0; dx < rx; dx++) {
    const x = cx - rx + dx;
    const t = dx / Math.max(1, rx);
    const yBot = Math.round(by - ry + t * ry);
    const yTop = yBot - h;
    vline(ctx, x, yTop, yBot, dx % 3 === 0 && leftShade ? leftShade : left);
    if (edge && dx === 0) vline(ctx, x, yTop, yBot, edge);
  }

  // Right (SE) face: from x = cx .. cx + rx - 1
  for (let dx = 0; dx < rx; dx++) {
    const x = cx + dx;
    const t = dx / Math.max(1, rx);
    const yBot = Math.round(by - t * ry);
    const yTop = yBot - h;
    vline(ctx, x, yTop, yBot, dx % 3 === 1 && rightShade ? rightShade : right);
    if (edge && dx === rx - 1) vline(ctx, x, yTop, yBot, edge);
  }

  // Center corner vertical highlight/seam
  vline(ctx, cx - 1, topBy, by, topHi || left);
  vline(ctx, cx, topBy, by, rightShade || right);

  // Top diamond centered at (cx, topBy - ry)
  for (let dy = -ry; dy <= ry; dy++) {
    const y = topBy - ry + dy;
    const frac = 1 - Math.abs(dy) / Math.max(1, ry);
    const half = Math.max(1, Math.round(frac * rx));
    hline(ctx, cx - half, cx + half - 1, y, top);
    if (topHi && dy <= 0) {
      px(ctx, cx - half, y, topHi);
      if (dy < 0) px(ctx, cx + half - 1, y, topHi);
    }
  }
}

// ---------------------------------------------------------------------------
// 1. BIOME TERRAIN TILES (48 × 38: 48×24 diamond + 14px SC2K earth strata skirt)
// ---------------------------------------------------------------------------
const BIOME_SPECS = {
  alkali_steppe: {
    base: "#b68952",
    mid: "#9f723f",
    hi: "#d2a86e",
    lo: "#855c30",
    rimHi: "#e2be88",
    rimLo: "#754f27",
    skirtL: ["#7c552e", "#6b4825", "#8a6035", "#5c3d1e"],
    skirtR: ["#593c1e", "#4a3017", "#664523", "#3d2712"],
    speckA: "#c99c63",
    speckB: "#7d552c",
  },
  dried_sea: {
    base: "#b8ab8e",
    mid: "#9f9276",
    hi: "#d4cab0",
    lo: "#82765d",
    rimHi: "#e3dac2",
    rimLo: "#6f644d",
    skirtL: ["#847961", "#706651", "#91856c", "#5e5543"],
    skirtR: ["#605744", "#504838", "#6d634d", "#413a2d"],
    speckA: "#cfc5aa",
    speckB: "#6e634c",
    cracks: true,
  },
  spore_fen: {
    base: "#4e6a46",
    mid: "#3c5236",
    hi: "#65855a",
    lo: "#2d4029",
    rimHi: "#7aa06d",
    rimLo: "#253421",
    skirtL: ["#3c4a35", "#313c2b", "#45543c", "#273023"],
    skirtR: ["#293324", "#21291d", "#303c2a", "#192016"],
    speckA: "#9a6bb8",
    speckB: "#d9a441",
    spores: true,
  },
  sluice_valley: {
    base: "#56724c",
    mid: "#465f3d",
    hi: "#709062",
    lo: "#364b2f",
    rimHi: "#86a876",
    rimLo: "#2c3d26",
    skirtL: ["#4e583b", "#414830", "#5a6445", "#353b27"],
    skirtR: ["#373e29", "#2c3220", "#404830", "#222719"],
    speckA: "#3a8d82",
    speckB: "#68b6aa",
    wet: true,
  },
  glass_badlands: {
    base: "#4a464f",
    mid: "#3b3740",
    hi: "#6b6572",
    lo: "#2c2930",
    rimHi: "#8a8394",
    rimLo: "#221f26",
    skirtL: ["#37343d", "#2c2931", "#44404a", "#232028"],
    skirtR: ["#26232a", "#1e1b22", "#302d36", "#16141a"],
    speckA: "#9c94aa",
    speckB: "#68d8cb",
    glass: true,
  },
  sunken_channel: {
    base: "#332c24",
    mid: "#29231c",
    hi: "#42392f",
    lo: "#201b16",
    rimHi: "#4d4337",
    rimLo: "#181410",
    skirtL: ["#231e18", "#1d1914", "#29231c", "#17130f"],
    skirtR: ["#191511", "#14110d", "#1e1a15", "#100d0a"],
    speckA: "#4a3f34",
    speckB: "#221d17",
  },
  strata_dark: {
    base: "#1f1e26",
    mid: "#18171e",
    hi: "#2c2b36",
    lo: "#121117",
    rimHi: "#3c3b4a",
    rimLo: "#0f0e14",
    skirtL: ["#16151c", "#121117", "#1b1a22", "#0e0d12"],
    skirtR: ["#100f15", "#0c0b10", "#14131a", "#09080c"],
    speckA: "#302f3d",
    speckB: "#15141b",
  },
};

function buildBiomeTile(biomeKey, variant = 0) {
  const spec = BIOME_SPECS[biomeKey] || BIOME_SPECS.alkali_steppe;
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H + SKIRT_H);
  const seed = biomeKey.length * 911 + variant * 173 + 41;

  // 1. Draw Earth-Strata Skirt underneath the bottom V of the diamond
  // Left skirt: x = 0..23, starts at y = 12 + floor(x/2) down for SKIRT_H pixels
  for (let x = 0; x < 24; x++) {
    const yStart = 12 + Math.floor(x / 2);
    for (let s = 0; s < SKIRT_H; s++) {
      const band = Math.floor((s + ((x >> 2) & 1)) / 3) % spec.skirtL.length;
      const n = hash2d(x, s, seed + 7);
      let col = spec.skirtL[band];
      if (s === 0) col = spec.rimLo;
      else if (n < 0.14) col = spec.skirtL[(band + 1) % spec.skirtL.length];
      px(ctx, x, yStart + s, col);
    }
  }
  // Right skirt: x = 24..47, starts at y = 23 - floor((x-24)/2) down for SKIRT_H pixels
  for (let x = 24; x < 48; x++) {
    const yStart = 23 - Math.floor((x - 24) / 2);
    for (let s = 0; s < SKIRT_H; s++) {
      const band = Math.floor((s + ((x >> 2) & 1)) / 3) % spec.skirtR.length;
      const n = hash2d(x, s, seed + 19);
      let col = spec.skirtR[band];
      if (s === 0) col = spec.skirtR[spec.skirtR.length - 1];
      else if (n < 0.14) col = spec.skirtR[(band + 1) % spec.skirtR.length];
      px(ctx, x, yStart + s, col);
    }
  }
  // Crisp center-ridge dark seam on skirt
  vline(ctx, 23, 24, 23 + SKIRT_H, spec.skirtL[3]);
  vline(ctx, 24, 24, 23 + SKIRT_H, spec.skirtR[3]);

  // 2. Draw Top Isometric Diamond (48×24) with SC2K pixel dithering & bevel rims
  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const isTopRim = y < 12 && (x <= x0 + 1 || x >= x1 - 1);
      const isBotRim = y >= 12 && (x <= x0 + 1 || x >= x1 - 1);

      let col = spec.base;
      if (isTopRim) {
        col = x < 24 ? spec.rimHi : spec.hi;
      } else if (isBotRim) {
        col = x < 24 ? spec.mid : spec.rimLo;
      } else {
        // Ordered checkerboard + seeded micro-dither
        const n = hash2d(x, y, seed);
        const checker = (x + y) & 1;
        if (n < 0.18) col = spec.mid;
        else if (n > 0.85) col = spec.hi;
        else if (checker === 0 && n < 0.36) col = spec.mid;
        else if (n > 0.94) col = spec.lo;

        // Biome signature micro-details
        if (spec.cracks) {
          // Sun-baked mud fissure lines
          if ((Math.abs((x - 18) - (y - 6) * 2) <= 0 && y > 5 && y < 16) ||
              (Math.abs((x - 30) + (y - 10) * 2) <= 0 && y > 8 && y < 18)) {
            col = spec.speckB;
          }
        } else if (spec.spores) {
          if (n > 0.965) col = spec.speckA; // violet mycelia dot
          else if (n < 0.025) col = spec.speckB; // amber spore fleck
        } else if (spec.wet) {
          // Subtle verdigris irrigation seep shimmer along center line
          if (Math.abs(y - 11 - Math.floor((x - 24) / 6)) <= 1 && n > 0.55) {
            col = n > 0.8 ? spec.speckB : spec.speckA;
          }
        } else if (spec.glass) {
          // Specular obsidian shard glints
          if (n > 0.955) col = spec.speckA;
          else if (n < 0.018 && x > 14 && x < 34) col = spec.speckB;
        }
      }
      px(ctx, x, y, col);
    }
  }

  return canvas;
}

// ---------------------------------------------------------------------------
// 2. OVERLAY & DECAL SPRITES (48×24 diamonds + wax seal)
// ---------------------------------------------------------------------------
function buildSaltCrust(tier = 2) {
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H);
  const seed = 701 + tier * 53;
  const edgeWidth = tier === 1 ? 3 : tier === 2 ? 6 : 10;
  const interiorProb = tier === 1 ? 0.06 : tier === 2 ? 0.22 : 0.45;

  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const distEdge = Math.min(x - x0, x1 - x);
      const n = hash2d(x, y, seed);
      const onRim = distEdge < edgeWidth && n < (0.78 - distEdge * 0.06);
      const inner = n < interiorProb && ((x + y) & 1) === 0;
      if (onRim || inner) {
        const col = n < 0.22 ? "#fffcf4" : n < 0.55 ? "#ebe2cf" : "#cfc2a8";
        px(ctx, x, y, col);
      }
    }
  }
  return canvas;
}

function buildFarmDecal(healthy = true) {
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H);
  const furrowDark = healthy ? "#3c4f28" : "#4a3822";
  const cropMain = healthy ? "#95b846" : "#8f7044";
  const cropHi = healthy ? "#d9ba4c" : "#b08e5a";
  const seed = healthy ? 311 : 419;

  for (let y = 3; y < TILE_H - 3; y++) {
    const [x0, x1] = diamondRowSpan(y);
    const ix0 = x0 + 5;
    const ix1 = x1 - 5;
    if (ix1 <= ix0) continue;
    for (let x = ix0; x <= ix1; x++) {
      // Isometric furrows parallel to NE-SW axis: (x + 2*y) mod 5
      const lane = (x + y * 2) % 6;
      const n = hash2d(x, y, seed);
      if (lane === 0 || lane === 1) {
        px(ctx, x, y, furrowDark);
      } else if (lane === 2 || lane === 3) {
        px(ctx, x, y, n > 0.62 ? cropHi : cropMain);
      } else {
        if (n > 0.45) px(ctx, x, y, cropMain);
      }
    }
  }
  return canvas;
}

function buildWaterCanal(frame = 0) {
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H);
  // Diagonal isometric canal trough running NW -> SE across the tile (center band)
  for (let y = 1; y < TILE_H - 1; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0 + 1; x <= x1 - 1; x++) {
      // Measure perpendicular distance to NW-SE diagonal: (x - 24) - 2*(y - 12)
      // Wait: NW->SE goes from (12, 6) to (36, 18) -> dy/dx = +0.5 -> (x - 2*y) ~ 0
      const d = Math.abs(x - y * 2);
      if (d <= 4) {
        // Shimmering verdigris canal water
        const wave = ((x + y * 3 + frame * 3) % 7 === 0);
        const glint = ((x - y * 2 + frame * 4 + 24) % 9 === 0);
        let col = "#2e8076";
        if (glint) col = "#93ebe0";
        else if (wave) col = "#4db8aa";
        else if (d >= 3) col = "#205e57";
        px(ctx, x, y, col);
      } else if (d === 5 || d === 6) {
        // Cut stone aqueduct curb
        px(ctx, x, y, d === 5 ? "#8b7f6c" : "#5a5042");
      }
    }
  }
  return canvas;
}

function buildWaxFogStamp() {
  const { canvas, ctx } = makeCanvas(20, 20);
  const cx = 10, cy = 10;
  for (let y = 2; y < 18; y++) {
    for (let x = 2; x < 18; x++) {
      const dx = x - cx, dy = y - cy;
      const dist = Math.sqrt(dx * dx + dy * dy);
      const wobble = Math.sin(Math.atan2(dy, dx) * 5) * 0.7;
      if (dist <= 6.8 + wobble) {
        let col = "#b52622";
        if (dist > 5.4) col = "#751715";
        else if (dx + dy < -2 && dist < 4.8) col = "#e64e45";
        else if (dist < 4.3 && dist > 3.1) col = "#8f1d1a";
        px(ctx, x, y, col);
      }
    }
  }
  // Inner seal crest dot
  rect(ctx, 9, 9, 2, 2, "#ff928a");
  // Cracked fissure running diagonally through the wax seal
  const crackPts = [[5, 4], [6, 5], [7, 6], [8, 7], [9, 8], [9, 9], [10, 10], [11, 11], [11, 12], [12, 13], [13, 14], [14, 15]];
  for (const [x, y] of crackPts) {
    px(ctx, x, y, "#1b0b0b");
    px(ctx, x + 1, y, "#421111");
  }
  return addPixelOutline(canvas, "#1c0b0b");
}

function buildCustomsBanner() {
  const { canvas, ctx } = makeCanvas(24, 24);
  // Crimson-and-gold syndicate customs heraldic pennant backdrop
  rect(ctx, 4, 2, 16, 15, "#591817");
  rect(ctx, 5, 3, 14, 13, "#7a211e");
  // Swallowtail banner bottom notch
  rect(ctx, 4, 17, 6, 2, "#591817");
  rect(ctx, 14, 17, 6, 2, "#591817");
  rect(ctx, 5, 19, 3, 2, "#421110");
  rect(ctx, 16, 19, 3, 2, "#421110");
  // Gold banner top rod + finials
  hline(ctx, 3, 20, 2, "#f0c451");
  hline(ctx, 4, 19, 1, "#fff2ad");
  px(ctx, 2, 2, "#ffd966");
  px(ctx, 21, 2, "#ffd966");
  // Subtle gold inner border trim
  hline(ctx, 5, 18, 3, "#c99634");
  vline(ctx, 5, 3, 15, "#9c6d22");
  vline(ctx, 18, 3, 15, "#9c6d22");

  // Golden Merchant Balance Scale emblem centered in pennant
  // Central balance pillar & pedestal
  vline(ctx, 11, 5, 14, "#ffd84d");
  vline(ctx, 12, 5, 14, "#c98f22");
  hline(ctx, 9, 14, 14, "#f0b835");
  hline(ctx, 10, 13, 13, "#fff0a6");
  // Top balance finial
  rect(ctx, 11, 4, 2, 2, "#fff5ba");
  // Horizontal balance beam
  hline(ctx, 6, 17, 6, "#ffe47a");
  hline(ctx, 7, 16, 7, "#c98f22");
  // Left & right hanging chains
  px(ctx, 7, 8, "#e6b84c");
  px(ctx, 6, 9, "#e6b84c");
  px(ctx, 8, 9, "#c98f22");
  px(ctx, 16, 8, "#e6b84c");
  px(ctx, 15, 9, "#c98f22");
  px(ctx, 17, 9, "#e6b84c");
  // Left weighing pan
  hline(ctx, 5, 9, 10, "#fff0a6");
  hline(ctx, 6, 8, 11, "#e09f2b");
  // Right weighing pan
  hline(ctx, 14, 18, 10, "#fff0a6");
  hline(ctx, 15, 17, 11, "#e09f2b");

  return addPixelOutline(canvas, "#170c0a");
}

// ---------------------------------------------------------------------------
// 2B. PROGRAMMATIC TARNISHING PIXEL COIN SPRITE GENERATOR (20×20 Data URL)
// ---------------------------------------------------------------------------
const _coinUrlCache = new Map();

export function getCoinDataUrl(purity = 1.0, frozen = false) {
  const p = Number.isFinite(Number(purity)) ? Number(purity) : 1.0;
  const tier = p >= 0.85 ? "gold" : p >= 0.60 ? "brass" : "lead";
  const isFrozen = Boolean(frozen);
  const key = `${tier}|${isFrozen ? 1 : 0}`;
  if (_coinUrlCache.has(key)) return _coinUrlCache.get(key);

  const { canvas, ctx } = makeCanvas(20, 20);
  const cx = 9.5;
  const cy = 9.5;

  const pal = tier === "gold"
    ? {
        rimHi: "#fff7c2",
        rimLo: "#9c6410",
        faceHi: "#ffe266",
        face: "#f0b429",
        faceSh: "#c98618",
        sealHi: "#fff9d6",
        sealLo: "#9e6611",
        outline: "#241608",
      }
    : tier === "brass"
    ? {
        rimHi: "#d4ba78",
        rimLo: "#5c4620",
        faceHi: "#b8964f",
        face: "#947438",
        faceSh: "#6e5426",
        sealHi: "#c7ab69",
        sealLo: "#57421e",
        patina: "#4f806e",
        outline: "#1f180c",
      }
    : {
        rimHi: "#8a8f99",
        rimLo: "#2a2c33",
        faceHi: "#6d717a",
        face: "#52555e",
        faceSh: "#383b42",
        sealHi: "#7a7e87",
        sealLo: "#282a30",
        crack: "#1c1d21",
        outline: "#121317",
      };

  // Helper: clipped notches / ragged bites out of the coin disk
  const isChipped = (x, y) => {
    if (tier === "brass") {
      // 1 clean clipped notch on upper-right edge
      if (x >= 14 && y <= 6 && x + (6 - y) >= 16) return true;
    } else if (tier === "lead") {
      // Ragged multi-bite clipped edges on lead/tin coin
      if (x >= 13 && y <= 6 && x + (6 - y) >= 15) return true;
      if (x <= 5 && y >= 13 && (5 - x) + y >= 15) return true;
      if (x >= 14 && y >= 13 && x + y >= 28) return true;
      if (x <= 4 && y <= 5 && x + y <= 7) return true;
      if ((x === 9 || x === 10) && y <= 2) return true;
    }
    return false;
  };

  for (let y = 1; y < 19; y++) {
    for (let x = 1; x < 19; x++) {
      if (isChipped(x, y)) continue;
      const dx = x - cx;
      const dy = y - cy;
      const dist = Math.sqrt(dx * dx + dy * dy);
      const maxR = tier === "lead"
        ? 7.8 + (hash2d(x, y, 509) - 0.5) * 0.9
        : 8.1;
      if (dist > maxR) continue;

      let col = pal.face;
      if (dist >= 6.4) {
        // Outer minted rim
        col = dx + dy < 0 ? pal.rimHi : pal.rimLo;
      } else if (dist >= 5.3) {
        // Inner recessed ring groove
        col = dx + dy < 0 ? pal.faceSh : pal.faceHi;
      } else {
        // Coin face lighting
        const n = hash2d(x, y, tier === "gold" ? 101 : tier === "brass" ? 211 : 307);
        if (dx + dy < -2.2) col = pal.faceHi;
        else if (dx + dy > 2.5) col = pal.faceSh;
        else if (n > 0.82) col = pal.faceHi;
        else if (n < 0.16) col = pal.faceSh;

        // Oxidized patina flecks on brass
        if (tier === "brass" && n > 0.87 && (x + y) % 3 === 0) {
          col = pal.patina;
        }
      }
      px(ctx, x, y, col);
    }
  }

  // Embossed central seal emblem (sharp & gleaming on gold, worn on brass, cracked on lead)
  if (tier === "gold") {
    // Embossed imperial diamond-and-crown seal + gleam
    hline(ctx, 8, 11, 6, pal.sealHi);
    px(ctx, 7, 7, pal.sealHi);
    px(ctx, 12, 7, pal.sealLo);
    rect(ctx, 8, 7, 4, 6, pal.face);
    hline(ctx, 9, 10, 7, pal.sealHi);
    hline(ctx, 8, 11, 9, pal.sealHi);
    hline(ctx, 8, 11, 10, pal.sealLo);
    hline(ctx, 9, 10, 12, pal.sealLo);
    px(ctx, 7, 12, pal.sealLo);
    px(ctx, 12, 12, pal.sealLo);
    // Gleaming specular pixel sparkle at top-left rim
    px(ctx, 5, 5, "#ffffff");
    px(ctx, 6, 4, "#fffbe0");
    px(ctx, 4, 6, "#fffbe0");
  } else if (tier === "brass") {
    // Worn dulled seal motif
    hline(ctx, 8, 11, 8, pal.sealHi);
    hline(ctx, 8, 11, 11, pal.sealLo);
    vline(ctx, 9, 7, 12, pal.sealHi);
    vline(ctx, 10, 7, 12, pal.sealLo);
    // Exposed darker edge along clipped notch
    px(ctx, 13, 5, pal.rimLo);
    px(ctx, 14, 6, pal.rimLo);
  } else {
    // Faint worn stamp + dark crack line across chipped lead coin
    rect(ctx, 8, 8, 3, 3, pal.sealLo);
    px(ctx, 8, 8, pal.sealHi);
    const crack = [[6, 5], [7, 6], [8, 7], [9, 8], [10, 9], [11, 10], [12, 11], [12, 12], [13, 13]];
    for (const [kx, ky] of crack) {
      px(ctx, kx, ky, pal.crack);
    }
  }

  addPixelOutline(canvas, pal.outline);

  // Crimson X stamp across coin face if sovereign credit is frozen!
  if (isFrozen) {
    for (let i = 3; i <= 16; i++) {
      // Dark under-shadow for crisp contrast
      px(ctx, i, i + 1, "#520b09");
      px(ctx, 19 - i, i + 1, "#520b09");
      // Bold crimson X strokes (2px thick)
      px(ctx, i, i, "#ff3b35");
      if (i < 16) px(ctx, i + 1, i, "#e02420");
      px(ctx, 19 - i, i, "#ff3b35");
      if (19 - i > 3) px(ctx, 18 - i, i, "#e02420");
    }
    // Bright highlight at X center
    rect(ctx, 9, 9, 2, 2, "#ff9994");
  }

  const url = canvas.toDataURL("image/png");
  _coinUrlCache.set(key, url);
  return url;
}

// ---------------------------------------------------------------------------
// 3. ISOMETRIC ARCHITECTURAL BUILDING SPRITES (48×48, bottom-center anchor at (24, 38))
// ---------------------------------------------------------------------------
function buildHoldSprite(factionColor = "#e09a3e", frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);
  const flagHi = shadeColor(factionColor, 1.25);
  const flagLo = shadeColor(factionColor, 0.72);

  // Outer stepped mudbrick bastion base
  drawIsoBox(ctx, 24, 41, 16, 8, 8, {
    top: "#c79e6b",
    topHi: "#e2be8a",
    left: "#b58b57",
    leftShade: "#a17948",
    right: "#785835",
    rightShade: "#634729",
  });

  // Recessed dark arched main gate on SW (left) face
  rect(ctx, 13, 33, 4, 5, "#241912");
  rect(ctx, 14, 32, 2, 1, "#241912");
  // Gate arch highlight
  px(ctx, 13, 32, "#e0bc87");
  px(ctx, 16, 32, "#8f693e");
  // Warm amber torch pixels flanking gate
  px(ctx, 12, 34, "#f5b841");
  px(ctx, 17, 35, "#f5b841");

  // Shadowed SE wall buttresses & slit windows
  px(ctx, 29, 34, "#382617");
  px(ctx, 33, 32, "#382617");
  px(ctx, 30, 35, "#f0b94a"); // tiny lit window

  // Inner raised Citadel Keep
  drawIsoBox(ctx, 24, 32, 10, 5, 11, {
    top: "#d6b07c",
    topHi: "#efd0a0",
    left: "#c49b66",
    leftShade: "#ad8452",
    right: "#82613c",
    rightShade: "#6b4e2e",
  });

  // Crenellations around Keep parapet
  for (let dx = -9; dx <= 8; dx += 3) {
    const cx = 24 + dx;
    const cy = 16 + Math.floor(Math.abs(dx) * 0.45);
    rect(ctx, cx, cy, 2, 2, dx < 0 ? "#ebd09f" : "#9c784d");
  }

  // Lit citadel windows
  rect(ctx, 18, 23, 2, 2, "#ffd166");
  rect(ctx, 21, 25, 1, 2, "#f0a93a");
  rect(ctx, 28, 24, 2, 2, "#d98d32");

  // Corner watchtower rising higher on NW side
  drawIsoBox(ctx, 22, 21, 5, 3, 9, {
    top: "#e2be8a",
    topHi: "#f5dcaf",
    left: "#cfa772",
    leftShade: "#b88f5c",
    right: "#8a6740",
    rightShade: "#735432",
  });
  // Copper-verdigris cupola cap on watchtower
  rect(ctx, 20, 9, 4, 2, "#52b2a5");
  rect(ctx, 21, 8, 2, 1, "#82ded1");

  // Dynamic faction-colored waving pennant banner on pole!
  vline(ctx, 22, 2, 9, "#dcd2be");
  const wave = frame % 2 === 0 ? 0 : 1;
  rect(ctx, 23, 2, 3, 3, factionColor);
  rect(ctx, 26, 2 + wave, 3, 3, flagHi);
  rect(ctx, 29, 3 + wave, 2, 2, flagLo);
  px(ctx, 23, 2, flagHi);

  return addPixelOutline(canvas, "#1a140f");
}

function buildSluiceSprite(damaged = false) {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Twin monumental stone gate piers flanking central spillway
  drawIsoBox(ctx, 16, 37, 6, 3, 14, {
    top: "#a39a8a",
    topHi: "#c2baa8",
    left: "#8e8575",
    leftShade: "#797163",
    right: "#5e574c",
    rightShade: "#4d473e",
  });
  drawIsoBox(ctx, 32, 37, 6, 3, 14, {
    top: "#a39a8a",
    topHi: "#c2baa8",
    left: "#8e8575",
    leftShade: "#797163",
    right: "#5e574c",
    rightShade: "#4d473e",
  });

  // Connecting monumental lintel bridge across top
  drawIsoBox(ctx, 24, 26, 13, 4, 5, {
    top: "#b5ac9a",
    topHi: "#d4ccb8",
    left: "#99907e",
    leftShade: "#827a6a",
    right: "#665f53",
    rightShade: "#524c42",
  });

  // Iron sluice gate bars & wheel mechanism
  for (let x = 20; x <= 28; x += 2) {
    vline(ctx, x, 24, 33, damaged ? "#6b4331" : "#3a4046");
  }
  hline(ctx, 19, 29, 27, "#525860");
  // Top control winch housing
  rect(ctx, 22, 16, 4, 4, "#4e565e");
  rect(ctx, 23, 17, 2, 2, damaged ? "#c45a3a" : "#52b2a5");

  if (!damaged) {
    // Verdigris spillway cascade & foam!
    rect(ctx, 20, 29, 8, 10, "#2f8c82");
    vline(ctx, 22, 29, 39, "#52c4b6");
    vline(ctx, 25, 30, 39, "#48b0a3");
    // Splash foam pixels at bottom basin
    hline(ctx, 18, 29, 39, "#8ef0e3");
    hline(ctx, 19, 28, 40, "#43a89c");
    px(ctx, 21, 38, "#ffffff");
    px(ctx, 26, 38, "#d4fff9");
  } else {
    // Cracked dry spillway with rust & broken stone
    rect(ctx, 20, 30, 8, 9, "#4d4336");
    px(ctx, 22, 33, "#2b221a");
    px(ctx, 24, 35, "#2b221a");
    px(ctx, 26, 32, "#a84a2a");
    // Jagged fracture across lintel
    px(ctx, 23, 21, "#1e1813");
    px(ctx, 24, 22, "#1e1813");
    px(ctx, 25, 23, "#1e1813");
    px(ctx, 24, 24, "#c95244");
  }

  return addPixelOutline(canvas, "#171411");
}

function buildRuinSprite() {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Half-buried sandstone/basalt plinth
  drawIsoBox(ctx, 24, 41, 14, 7, 5, {
    top: "#5a5563",
    topHi: "#756e80",
    left: "#4c4754",
    leftShade: "#3d3945",
    right: "#312d38",
    rightShade: "#26232c",
  });

  // Sunken fractured arch on left
  drawIsoBox(ctx, 16, 35, 4, 2, 11, {
    top: "#6b6575",
    topHi: "#857e91",
    left: "#554f5e",
    right: "#383440",
  });
  // Broken lintel slab tilted
  rect(ctx, 14, 22, 8, 3, "#6e6878");
  rect(ctx, 15, 21, 5, 1, "#8c8599");

  // Towering broken obsidian obelisk rising from right-center
  drawIsoBox(ctx, 28, 36, 5, 3, 22, {
    top: "#4d465c",
    topHi: "#7a7091",
    left: "#3a3547",
    leftShade: "#2d2938",
    right: "#211e29",
    rightShade: "#18151f",
  });
  // Jagged broken spire top
  rect(ctx, 25, 10, 4, 4, "#3d374a");
  rect(ctx, 26, 8, 2, 3, "#544c66");
  px(ctx, 26, 7, "#827899");

  // Glowing ancient rune glyphs carved into the obsidian obelisk
  px(ctx, 25, 18, "#64e6d8");
  px(ctx, 26, 19, "#b788ff");
  px(ctx, 25, 22, "#b788ff");
  px(ctx, 26, 23, "#64e6d8");
  px(ctx, 25, 26, "#64e6d8");
  px(ctx, 30, 21, "#9063d9");
  px(ctx, 30, 25, "#46b8ac");

  // Fallen rubble chunks
  rect(ctx, 17, 38, 4, 2, "#615b6b");
  rect(ctx, 33, 37, 3, 2, "#464152");

  return addPixelOutline(canvas, "#121017");
}

function buildShrineSprite() {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Mossy terraced sanctuary plinth
  drawIsoBox(ctx, 24, 41, 13, 6, 5, {
    top: "#7c7562",
    topHi: "#9c947c",
    left: "#696352",
    leftShade: "#595344",
    right: "#4a4538",
    rightShade: "#3d392e",
  });

  // Lower fungal-stone stalk & devotional colonnade
  drawIsoBox(ctx, 24, 34, 7, 4, 9, {
    top: "#b3a48b",
    topHi: "#cfc0a5",
    left: "#998b74",
    right: "#6b604e",
  });

  // Glowing amber sanctuary doorway
  rect(ctx, 20, 29, 3, 5, "#422712");
  rect(ctx, 21, 30, 1, 3, "#ffcf5c");

  // Bulbous terraced fungal dome cap (violet-ochre bioluminescent)
  const layers = [
    { y: 23, rx: 12, col: "#6b4785", hi: "#9163b0", sh: "#4b3061" },
    { y: 21, rx: 13, col: "#7c5399", hi: "#a876cc", sh: "#56386e" },
    { y: 19, rx: 12, col: "#8b5eab", hi: "#b885db", sh: "#623f7d" },
    { y: 17, rx: 10, col: "#9969ba", hi: "#c796eb", sh: "#6c478a" },
    { y: 15, rx: 7, col: "#ab78cc", hi: "#d8a8fa", sh: "#7a5199" },
    { y: 13, rx: 4, col: "#c28ee3", hi: "#e6beff", sh: "#8f61b0" },
    { y: 11, rx: 2, col: "#f0c451", hi: "#fff2a6", sh: "#c4942d" },
  ];
  for (const L of layers) {
    hline(ctx, 24 - L.rx, 24 + L.rx - 1, L.y, L.col);
    hline(ctx, 24 - L.rx, 24 + L.rx - 1, L.y + 1, L.col);
    hline(ctx, 24 - L.rx, 24 - Math.floor(L.rx * 0.2), L.y, L.hi);
    hline(ctx, 24 + Math.floor(L.rx * 0.3), 24 + L.rx - 1, L.y + 1, L.sh);
  }

  // Hanging amber/violet shrine lanterns under the eaves
  px(ctx, 14, 25, "#ffd059");
  px(ctx, 14, 26, "#ff9f2e");
  px(ctx, 33, 25, "#ffd059");
  px(ctx, 33, 26, "#ff9f2e");
  // Bioluminescent cap spots
  px(ctx, 19, 18, "#ffe382");
  px(ctx, 27, 17, "#ffe382");
  px(ctx, 23, 20, "#f5be4f");

  return addPixelOutline(canvas, "#1a131f");
}

function buildArchiveSprite() {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Wide stepped ziggurat base
  drawIsoBox(ctx, 24, 41, 16, 8, 7, {
    top: "#c4b293",
    topHi: "#dfd0b4",
    left: "#b09e7f",
    leftShade: "#9c8b6e",
    right: "#756750",
    rightShade: "#615541",
  });

  // Colonnade pillars along SW face
  for (let i = 0; i < 4; i++) {
    const px0 = 12 + i * 3;
    const py0 = 33 + Math.floor(i * 1.4);
    vline(ctx, px0, py0, py0 + 4, "#e6d8be");
    vline(ctx, px0 + 1, py0 + 1, py0 + 4, "#362b1f");
  }

  // Second ziggurat scriptorium tier
  drawIsoBox(ctx, 24, 32, 12, 6, 8, {
    top: "#d1c1a3",
    topHi: "#ebdec2",
    left: "#bba98a",
    leftShade: "#a69577",
    right: "#7d6f57",
    rightShade: "#695d48",
  });
  // Warm reading-room scroll windows
  rect(ctx, 17, 25, 2, 2, "#ffd97d");
  rect(ctx, 21, 27, 2, 2, "#ffd97d");
  rect(ctx, 28, 26, 2, 2, "#d9a243");

  // Copper-teal verdigris domed roof
  const dome = [
    { y: 19, rx: 9, c: "#3a8f84", hi: "#5dc4b7", sh: "#246159" },
    { y: 17, rx: 8, c: "#439e92", hi: "#6ed4c7", sh: "#2b6e65" },
    { y: 15, rx: 6, c: "#4db0a3", hi: "#82e3d6", sh: "#327d73" },
    { y: 13, rx: 4, c: "#5ec2b5", hi: "#9ef2e6", sh: "#3d8c82" },
    { y: 11, rx: 2, c: "#e0b34c", hi: "#ffe68f", sh: "#ab8029" },
  ];
  for (const d of dome) {
    hline(ctx, 24 - d.rx, 24 + d.rx - 1, d.y, d.c);
    hline(ctx, 24 - d.rx, 24 + d.rx - 1, d.y + 1, d.c);
    hline(ctx, 24 - d.rx, 24 - 1, d.y, d.hi);
    hline(ctx, 24 + Math.floor(d.rx * 0.35), 24 + d.rx - 1, d.y + 1, d.sh);
  }
  vline(ctx, 24, 8, 11, "#f0c451");

  return addPixelOutline(canvas, "#1a1612");
}

function buildGranarySprite(fillBucket = "mid", ghost = false) {
  const { canvas, ctx } = makeCanvas(48, 48);

  if (ghost) {
    ctx.globalAlpha = 0.55;
  }

  // Clay platform
  drawIsoBox(ctx, 24, 41, 13, 6, 4, {
    top: ghost ? "#69d4c6" : "#b8996c",
    topHi: ghost ? "#9ef5ea" : "#d4b587",
    left: ghost ? "#3b8f84" : "#9c7e54",
    right: ghost ? "#246159" : "#6e5637",
  });

  // Helper to draw a domed clay grain silo
  const drawSilo = (cx, by, fillFrac) => {
    const r = 6;
    const h = 14;
    for (let dy = 0; dy < h; dy++) {
      const y = by - dy;
      hline(ctx, cx - r, cx + r - 1, y, ghost ? "#46a69a" : "#bf9863");
      hline(ctx, cx - r, cx - 2, y, ghost ? "#7be3d6" : "#d9b47e");
      hline(ctx, cx + 2, cx + r - 1, y, ghost ? "#2b6e65" : "#87663e");
    }
    // Domed clay roof
    for (let dy = 0; dy < 5; dy++) {
      const rr = Math.max(1, r - dy - 1);
      const y = by - h - dy;
      hline(ctx, cx - rr, cx + rr - 1, y, ghost ? "#85ede0" : "#e3c18d");
      hline(ctx, cx + 1, cx + rr - 1, y, ghost ? "#3b8f84" : "#9e7a4c");
    }
    // Front vertical fill-level meter strip!
    rect(ctx, cx - 1, by - h + 2, 3, h - 4, "#241b13");
    const meterH = h - 6;
    const fillPx = Math.round(meterH * fillFrac);
    if (fillPx > 0) {
      const fillCol = ghost
        ? "#8ef5e8"
        : fillFrac >= 0.7 ? "#f5cb4c" : fillFrac >= 0.35 ? "#e09a3e" : "#e2584f";
      rect(ctx, cx, by - 2 - fillPx, 1, fillPx, fillCol);
    }
  };

  const fillFrac =
    fillBucket === "full" ? 1.0 :
    fillBucket === "mid" ? 0.62 :
    fillBucket === "low" ? 0.25 : 0.0;

  // Back-left silo + front-right twin silo
  drawSilo(19, 34, fillFrac);
  drawSilo(29, 37, fillFrac);

  // Overflowing golden grain pile at feet if full!
  if (fillBucket === "full" && !ghost) {
    hline(ctx, 21, 27, 39, "#f5cc4c");
    hline(ctx, 22, 26, 38, "#ffe682");
    px(ctx, 24, 37, "#fff4ba");
  }

  return addPixelOutline(canvas, ghost ? "#1f5750" : "#1a140f");
}

function buildHoardVaultSprite(tier = "med", frame = 0) {
  const { canvas, ctx } = makeCanvas(32, 32);
  const glow = frame % 2 === 0 ? "#ff4c45" : "#ff9b8f";
  const sealHi = frame % 2 === 0 ? "#ffd19c" : "#ffffff";

  const crateColors = {
    top: "#9c2a2a",
    topHi: "#cf4642",
    left: "#7d2022",
    leftShade: "#63181a",
    right: "#4f1215",
    rightShade: "#3d0d10",
    edge: "#2a090b",
  };
  const grainColors = {
    top: "#d49a3a",
    topHi: "#f5cc62",
    left: "#a87128",
    leftShade: "#8f5e20",
    right: "#6e4618",
    rightShade: "#573612",
  };

  if (tier === "small") {
    // Single iron-bound skimming crate with crimson wax seal
    drawIsoBox(ctx, 16, 26, 6, 3, 6, crateColors);
    // Iron clasp & glowing crimson seal
    hline(ctx, 11, 20, 21, "#3b3538");
    rect(ctx, 15, 21, 2, 2, glow);
    px(ctx, 15, 20, sealHi);
  } else if (tier === "med") {
    // Rear grain crate + front locked crimson hoard chest
    drawIsoBox(ctx, 12, 24, 6, 3, 7, grainColors);
    drawIsoBox(ctx, 19, 27, 7, 4, 7, crateColors);
    // Iron bands + pulsing lockplate
    hline(ctx, 13, 25, 21, "#353036");
    rect(ctx, 18, 21, 2, 3, glow);
    px(ctx, 18, 21, sealHi);
    // Spilled grain pixels
    px(ctx, 10, 26, "#f5cc4c");
    px(ctx, 12, 27, "#e0a538");
  } else {
    // Large subterranean hoard: stacked vault chests + overflowing stolen grain sacks
    drawIsoBox(ctx, 11, 24, 6, 3, 8, crateColors);
    drawIsoBox(ctx, 21, 24, 6, 3, 8, grainColors);
    drawIsoBox(ctx, 16, 28, 8, 4, 8, crateColors);
    // Upper stacked strongbox
    drawIsoBox(ctx, 16, 17, 5, 3, 5, crateColors);
    // Iron straps & pulsing crimson vault seals
    hline(ctx, 9, 23, 21, "#2f2a30");
    rect(ctx, 15, 21, 2, 3, glow);
    px(ctx, 15, 21, sealHi);
    rect(ctx, 15, 13, 2, 2, glow);
    px(ctx, 16, 12, sealHi);
    // Overflowing stolen grain mound at base
    hline(ctx, 12, 19, 29, "#f0bf46");
    hline(ctx, 14, 18, 28, "#ffe47a");
    px(ctx, 23, 27, "#f0bf46");
  }

  return addPixelOutline(canvas, "#1c0909");
}

function buildBazaarSprite(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Flagstone market courtyard base
  drawIsoBox(ctx, 24, 41, 15, 7, 3, {
    top: "#a8987e",
    topHi: "#c7b89d",
    left: "#8a7b64",
    right: "#615645",
  });

  // Helper: striped awning stall
  const drawStall = (cx, by, stripeA, stripeB) => {
    // Wooden legs
    vline(ctx, cx - 5, by - 6, by, "#573b22");
    vline(ctx, cx + 4, by - 6, by, "#422b17");
    // Goods crates underneath
    rect(ctx, cx - 3, by - 3, 3, 3, "#9c6d38");
    rect(ctx, cx + 1, by - 2, 3, 2, "#7d5428");
    px(ctx, cx - 2, by - 3, "#e8c456"); // spice/grain basket
    // Sloped striped awning canopy
    for (let dx = -6; dx <= 5; dx++) {
      const col = ((dx + 12) % 4 < 2) ? stripeA : stripeB;
      const yOff = Math.floor(Math.abs(dx) * 0.25);
      vline(ctx, cx + dx, by - 9 + yOff, by - 6 + yOff, col);
    }
  };

  drawStall(18, 33, "#d98b32", "#f2e5c9");
  drawStall(30, 35, "#c43f37", "#f2e5c9");
  drawStall(23, 38, "#4b9e92", "#e8c35a");

  // Courtyard spice-cooker clay brazier with glowing ember & subtle animated rising smoke wisp
  const f = frame & 1;
  rect(ctx, 22, 27, 4, 3, "#6b503b");
  hline(ctx, 22, 25, 27, "#8f6d52");
  px(ctx, 23, 27, f === 0 ? "#ff9d3b" : "#ffd257");
  px(ctx, 24, 27, f === 0 ? "#ffd257" : "#ff7036");

  // Subtle animated rising pixel chimney/brazier smoke wisps
  const wisp = [
    [23 + f, 23, "#b8b0a4"],
    [24 - f, 20, "#a39c90"],
    [23 + f, 17, "#8c867c"],
    [25 - f, 14, "#7a756d"],
  ];
  for (const [sx, sy, col] of wisp) {
    px(ctx, sx, sy, col);
    px(ctx, sx + 1, sy, col);
  }

  return addPixelOutline(canvas, "#1a140f");
}

// ---------------------------------------------------------------------------
// 3A. SC2K 16-MASK ISOMETRIC AUTO-TILING: ROADS, CANALS & ARCHED BRIDGES
// Bitmask: N (y-1) = 1 | E (x+1) = 2 | S (y+1) = 4 | W (x-1) = 8
// ---------------------------------------------------------------------------
function pixelToIsoUV(x, y) {
  const dx = x - 23.5;
  const dy = y - 11.5;
  return {
    u: (dx + 2 * dy) / 24, // -1 = W (NW edge), +1 = E (SE edge)
    v: (2 * dy - dx) / 24, // -1 = N (NE edge), +1 = S (SW edge)
  };
}

function inAutoTileMask(u, v, mask, halfW) {
  if (Math.abs(u) <= halfW && Math.abs(v) <= halfW) return true;
  if ((mask & 1) && v <= 0 && Math.abs(u) <= halfW) return true; // N
  if ((mask & 2) && u >= 0 && Math.abs(v) <= halfW) return true; // E
  if ((mask & 4) && v >= 0 && Math.abs(u) <= halfW) return true; // S
  if ((mask & 8) && u <= 0 && Math.abs(v) <= halfW) return true; // W
  return false;
}

function buildRoadTile(mask = 0) {
  const m = mask & 15;
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H);
  const wRoad = m === 0 ? 0.42 : 0.34;
  const wCurb = m === 0 ? 0.54 : 0.46;

  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const { u, v } = pixelToIsoUV(x, y);
      const onRoad = inAutoTileMask(u, v, m, wRoad);
      const onCurb = !onRoad && inAutoTileMask(u, v, m, wCurb);
      if (!onRoad && !onCurb) continue;

      const n = hash2d(x, y, 613 + m * 31);

      if (onCurb) {
        // Sun-lit NW/NE outer sandstone curb vs shaded SE/SW curb lip
        const nw = pixelToIsoUV(x - 1, y - 1);
        const se = pixelToIsoUV(x + 1, y + 1);
        const nwOut = !inAutoTileMask(nw.u, nw.v, m, wCurb);
        const seOut = !inAutoTileMask(se.u, se.v, m, wCurb);
        let col = "#b5a07d";
        if (nwOut) col = "#e6d7b8";
        else if (seOut) col = "#635540";
        else if (n > 0.72) col = "#c9b592";
        else if (n < 0.25) col = "#8f7d60";
        px(ctx, x, y, col);
      } else {
        // Paved warm-sandstone SC2K causeway with interlocking cobble flagstones
        const gu = (u + 2) * 5.2;
        const gv = (v + 2) * 5.2;
        const rowShift = (Math.floor(gv) & 1) * 0.5;
        const fu = (gu + rowShift) - Math.floor(gu + rowShift);
        const fv = gv - Math.floor(gv);
        const isSeam = fu < 0.14 || fv < 0.16;

        // Subtle sunlit center paving stones along active axes
        const onCenterNS = ((m & 5) !== 0) && Math.abs(u) < 0.08 && (Math.floor((v + 2) * 4) & 1) === 0;
        const onCenterEW = ((m & 10) !== 0) && Math.abs(v) < 0.08 && (Math.floor((u + 2) * 4) & 1) === 0;
        const isMedallion = m === 0 && Math.abs(u) < 0.16 && Math.abs(v) < 0.16;

        let col = "#bfa984";
        if (isMedallion) {
          col = (Math.abs(u) < 0.08 && Math.abs(v) < 0.08) ? "#e8d8b5" : "#8f7a5a";
        } else if (isSeam) {
          col = "#877558";
        } else if (onCenterNS || onCenterEW) {
          col = "#dfd1b4";
        } else if (n > 0.76) {
          col = "#d6c5a3";
        } else if (n < 0.20) {
          col = "#a6906d";
        }
        px(ctx, x, y, col);
      }
    }
  }
  return canvas;
}

function buildCanalTile(mask = 0, frame = 0) {
  const m = mask & 15;
  const f = frame & 1;
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H);
  const wWater = m === 0 ? 0.34 : 0.30;
  const wLip = m === 0 ? 0.42 : 0.38;
  const wWall = m === 0 ? 0.54 : 0.49;

  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const { u, v } = pixelToIsoUV(x, y);
      const inWater = inAutoTileMask(u, v, m, wWater);
      const inLip = !inWater && inAutoTileMask(u, v, m, wLip);
      const inWall = !inWater && !inLip && inAutoTileMask(u, v, m, wWall);
      if (!inWater && !inLip && !inWall) continue;

      const n = hash2d(x, y, 719 + m * 23);

      if (inWater) {
        // Shadow cast by upper-left stone aqueduct coping onto water bank
        const nw = pixelToIsoUV(x - 1, y - 1);
        const bankShadow = !inAutoTileMask(nw.u, nw.v, m, wWater);
        const deepRim = !inAutoTileMask(u, v, m, wWater - 0.07);

        // Animated shimmering verdigris ripples flowing along canal axis
        const flowCoord = (m & 5) && !(m & 10)
          ? Math.round((v + 2) * 14 + (u + 2) * 3)
          : Math.round((u + 2) * 14 + (v + 2) * 3);
        const wave = ((flowCoord + f * 3) % 6) === 0;
        const glint = (((x + y * 2 + f * 4) % 11) === 0) && !bankShadow;

        let col = "#2a847a";
        if (bankShadow) col = "#184f49";
        else if (glint) col = "#a8fff4";
        else if (wave) col = "#54c9bc";
        else if (deepRim) col = "#206961";
        else if (n > 0.78) col = "#3ba397";
        px(ctx, x, y, col);
      } else if (inLip) {
        // Inner cut-stone aqueduct coping rim
        const se = pixelToIsoUV(x + 1, y + 1);
        const litCoping = inAutoTileMask(se.u, se.v, m, wWater);
        px(ctx, x, y, litCoping ? "#d1c5ad" : "#9c907b");
      } else {
        // Dressed-stone outer embankment masonry blocks
        const se = pixelToIsoUV(x + 1, y + 1);
        const outerDrop = !inAutoTileMask(se.u, se.v, m, wWall);
        const joint = (Math.floor((u + v + 4) * 5) + Math.floor((u - v + 4) * 5)) & 1;
        let col = joint ? "#857a67" : "#756b5a";
        if (outerDrop) col = "#4d4539";
        else if (n > 0.80) col = "#a69a84";
        px(ctx, x, y, col);
      }
    }
  }
  return canvas;
}

// 48×32 SC2K Arched Sandstone Bridge spanning across an animated canal (draw at drawX, drawY - 8)
function buildBridgeTile(axis = "ns", frame = 0) {
  const isNS = axis === "ns";
  const f = frame & 1;
  const { canvas, ctx } = makeCanvas(TILE_W, TILE_H + 8);
  const Y_OFF = 8;

  // 1. Base perpendicular animated canal flowing smoothly underneath the bridge
  const canalMask = isNS ? (2 | 8) : (1 | 4);
  const baseCanal = buildCanalTile(canalMask, f);
  ctx.drawImage(baseCanal, 0, Y_OFF);

  // 2. Dark vaulted water shadow underneath the bridge arch
  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const { u, v } = pixelToIsoUV(x, y);
      const along = isNS ? v : u;
      const across = isNS ? u : v;
      if (Math.abs(across) <= 0.44 && Math.abs(along) <= 0.42) {
        px(ctx, x, y + Y_OFF, Math.abs(along) < 0.25 ? "#123834" : "#1a4d47");
      }
    }
  }

  // 3. Draw arched sandstone bridge masonry walls, vaulted arch side & cobble roadway deck
  // Iterate top-to-bottom in diamond space so front parapets cleanly overlap rear masonry
  for (let y = 0; y < TILE_H; y++) {
    const [x0, x1] = diamondRowSpan(y);
    for (let x = x0; x <= x1; x++) {
      const { u, v } = pixelToIsoUV(x, y);
      const along = isNS ? v : u;
      const across = isNS ? u : v;
      const absAcross = Math.abs(across);
      if (absAcross > 0.48) continue;

      const archCurve = Math.cos(Math.min(1, Math.abs(along)) * Math.PI * 0.5);
      const lift = Math.round(archCurve * 4);
      const deckY = y + Y_OFF - lift;
      const groundY = y + Y_OFF;
      const n = hash2d(x, y, 829 + (isNS ? 17 : 43));

      // Masonry arch side-wall / abutment below deck (visible on front-facing bridge flank)
      const isFrontFlank = isNS ? (across >= 0.30) : (across >= 0.30);
      if (isFrontFlank && lift > 0) {
        for (let sy = deckY + 1; sy <= groundY; sy++) {
          // Carve open vaulted arch over the canal center (|along| < 0.32)
          const archOpening = Math.abs(along) < 0.30 && (sy > deckY + 1);
          if (archOpening) continue;
          const isArchVoussoir = Math.abs(along) < 0.38 && sy === deckY + 1;
          const wallCol = isArchVoussoir
            ? "#9c8868"
            : sy === groundY
            ? "#594b38"
            : "#78664d";
          px(ctx, x, sy, wallCol);
        }
      }

      // Bridge roadway cobbles vs raised sandstone parapet walls
      if (absAcross <= 0.33) {
        const seam = ((Math.floor((along + 2) * 6) + Math.floor((across + 2) * 4)) & 1) === 0 && n < 0.32;
        const centerKeystone = Math.abs(across) < 0.08 && (Math.floor((along + 2) * 4) & 1) === 0;
        let col = "#c9b38c";
        if (centerKeystone) col = "#e8dac0";
        else if (seam) col = "#8f7b5c";
        else if (n > 0.72) col = "#dccba9";
        else if (n < 0.22) col = "#ad9772";
        px(ctx, x, deckY, col);
      } else {
        // Raised dressed-stone parapet wall (+2px above deck) with bright keystone coping
        const isSunParapet = across < 0;
        const wallCol = isSunParapet ? "#c7b493" : "#877559";
        const capCol = isSunParapet ? "#f2e5c9" : "#d4c3a1";
        const isPost = Math.abs(along) < 0.14 || Math.abs(Math.abs(along) - 0.78) < 0.10;
        px(ctx, x, deckY, "#695a44");
        px(ctx, x, deckY - 1, wallCol);
        px(ctx, x, deckY - 2, isPost ? "#fff4d9" : capCol);
        if (isPost) {
          px(ctx, x, deckY - 3, isSunParapet ? "#fff8e6" : "#d9c8a6");
        }
      }
    }
  }

  return canvas;
}

// ---------------------------------------------------------------------------
// 3B. SLICE 5C LIVING CITY TILE SPRITES
// (road, quarry, tenement, workshop [2f], vault, scaffolding [2f])
// ---------------------------------------------------------------------------
function buildRoadSprite() {
  return buildRoadTile(15);
}

function buildQuarrySprite() {
  const { canvas, ctx } = makeCanvas(48, 48);
  const cy = 33;

  // Stepped stone excavation pit carved inside isometric diamond
  for (let dy = -9; dy <= 9; dy++) {
    const y = cy + dy;
    const span = diamondRowSpan(dy + 12);
    if (!span) continue;
    const [x0, x1] = span;
    for (let x = x0 + 3; x <= x1 - 3; x++) {
      const nx = (x - 24) / 16;
      const ny = dy / 7.5;
      const d = Math.abs(nx) + Math.abs(ny);
      const n = hash2d(x, y, 739);
      if (d > 1.0) continue;
      if (d < 0.34) {
        // Deepest quarried bedrock floor
        px(ctx, x, y, n > 0.7 ? "#4d453b" : "#332d26");
      } else if (d < 0.62) {
        // Mid terraced limestone bench
        px(ctx, x, y, dy < 0 ? (n > 0.5 ? "#877c69" : "#706656") : (n > 0.5 ? "#574e41" : "#453e33"));
      } else {
        // Upper cut stone rim
        px(ctx, x, y, dy < 0 ? "#b8ab92" : "#7d715e");
      }
    }
  }

  // Stacked cut limestone ashlar blocks at south-east rim
  drawIsoBox(ctx, 32, 36, 4, 2, 4, {
    top: "#d6cab2",
    topHi: "#ede3cc",
    left: "#b5a88f",
    right: "#7d725e",
  });
  drawIsoBox(ctx, 14, 36, 3, 2, 3, {
    top: "#c7ba9f",
    topHi: "#e0d4ba",
    left: "#a3967e",
    right: "#6e6452",
  });

  // Wooden A-frame quarry derrick crane rising from NW pit rim
  for (let i = 0; i < 16; i++) {
    const lx = Math.round(14 + i * 0.45);
    const rx = Math.round(23 - i * 0.15);
    const y = 31 - i;
    px(ctx, lx, y, "#8f6235");
    px(ctx, lx + 1, y, "#593b1d");
    px(ctx, rx, y, "#754f28");
  }
  // Angled crane boom arm reaching over excavation pit
  for (let i = 0; i < 12; i++) {
    const bx = 20 + i;
    const by = 15 - Math.floor(i * 0.35);
    px(ctx, bx, by, "#b58246");
    px(ctx, bx, by + 1, "#6b4722");
  }
  // Iron pulley & hanging rope hoisting a cut stone block!
  rect(ctx, 30, 12, 2, 2, "#4a525a");
  vline(ctx, 30, 14, 25, "#d4c39a");
  drawIsoBox(ctx, 30, 29, 3, 2, 3, {
    top: "#e0d4bc",
    topHi: "#f5ebd6",
    left: "#bfb298",
    right: "#857a65",
  });

  return addPixelOutline(canvas, "#1a140f");
}

function buildTenementSprite() {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Warm compacted mudbrick courtyard base
  drawIsoBox(ctx, 24, 41, 15, 7, 3, {
    top: "#b5966a",
    topHi: "#cfaF80",
    left: "#997c54",
    right: "#6b5538",
  });

  // Rear tall adobe dwelling block (NW)
  drawIsoBox(ctx, 18, 34, 7, 4, 12, {
    top: "#cfa876",
    topHi: "#e8c592",
    left: "#bd9562",
    leftShade: "#a88252",
    right: "#82623c",
    rightShade: "#6b4f2f",
  });
  // Second mid-height courtyard house (NE)
  drawIsoBox(ctx, 30, 35, 6, 3, 9, {
    top: "#d9b482",
    topHi: "#f0cea0",
    left: "#c49d6a",
    leftShade: "#ad8858",
    right: "#876741",
    rightShade: "#705333",
  });
  // Lower front mudbrick hovel (S)
  drawIsoBox(ctx, 23, 39, 6, 3, 6, {
    top: "#c79e6b",
    topHi: "#e0ba87",
    left: "#b08857",
    right: "#755736",
  });

  // Colorful woven cloth rooftop shade awnings
  hline(ctx, 14, 21, 19, "#c95244");
  hline(ctx, 15, 20, 20, "#f0d49c");
  hline(ctx, 27, 32, 23, "#49a69a");
  hline(ctx, 28, 31, 24, "#e6c36e");

  // Warm lit evening hearth windows & doorways
  rect(ctx, 15, 27, 2, 2, "#ffd166");
  rect(ctx, 19, 29, 1, 2, "#f0a93a");
  rect(ctx, 27, 30, 2, 2, "#ffd166");
  rect(ctx, 20, 35, 2, 3, "#2b1d12"); // courtyard doorway
  px(ctx, 26, 35, "#f5be4f");

  // Wooden rooftop ladder
  vline(ctx, 23, 21, 28, "#6e4b28");
  vline(ctx, 25, 21, 28, "#52361b");
  px(ctx, 24, 23, "#9c7040");
  px(ctx, 24, 26, "#9c7040");

  return addPixelOutline(canvas, "#1a140f");
}

function buildWorkshopSprite(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Sooty stone craftyard plinth
  drawIsoBox(ctx, 24, 41, 15, 7, 3, {
    top: "#8a7e6e",
    topHi: "#a89b88",
    left: "#73685a",
    right: "#52493f",
  });

  // Main brick workshop hall (left-center)
  drawIsoBox(ctx, 20, 37, 9, 5, 10, {
    top: "#a36e4b",
    topHi: "#c28861",
    left: "#8f5c3d",
    leftShade: "#7a4c31",
    right: "#5c3823",
    rightShade: "#4a2c1b",
  });

  // Glowing open forge / kiln mouth on SW face!
  const fireHot = frame % 2 === 0 ? "#ff8c2e" : "#ffd24d";
  const fireCore = frame % 2 === 0 ? "#fff0a6" : "#ff6836";
  rect(ctx, 14, 30, 4, 5, "#24130c");
  rect(ctx, 15, 31, 2, 3, fireHot);
  px(ctx, 15, 32, fireCore);
  px(ctx, 16, 33, "#ff4d36");

  // Domed brick kiln chimney rising on right-back
  drawIsoBox(ctx, 30, 35, 5, 3, 15, {
    top: "#6b5f58",
    topHi: "#8a7c73",
    left: "#7d543c",
    leftShade: "#66432f",
    right: "#4f3324",
    rightShade: "#3d261a",
  });
  // Chimney rim
  rect(ctx, 27, 17, 6, 2, "#3b3532");
  rect(ctx, 28, 17, 4, 1, "#1e1a18");

  // Tiny anvil & salvage ingot pile in yard
  rect(ctx, 27, 36, 4, 2, "#59646e");
  hline(ctx, 27, 30, 36, "#9aa8b5");
  rect(ctx, 21, 38, 3, 2, "#d9a441");

  // Animated 2-frame rising pixel smoke wisp from kiln chimney!
  const drift = frame % 2 === 0 ? 0 : 1;
  const smoke = [
    [29, 14, "#6e6a6e"],
    [28 + drift, 12, "#8c878c"],
    [30 - drift, 9, "#a39da3"],
    [29 + drift, 7, "#7d777d"],
    [31, 5, "#b5afb5"],
  ];
  for (const [sx, sy, col] of smoke) {
    rect(ctx, sx, sy, 2, 2, col);
  }

  return addPixelOutline(canvas, "#17120e");
}

function buildVaultSprite() {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Heavy stepped basalt treasury foundation
  drawIsoBox(ctx, 24, 41, 15, 7, 5, {
    top: "#5c6069",
    topHi: "#7e848f",
    left: "#4a4e57",
    leftShade: "#3d4047",
    right: "#2e3138",
    rightShade: "#23252b",
  });

  // Armored ironclad treasury bunker body
  drawIsoBox(ctx, 24, 35, 11, 6, 11, {
    top: "#4e5561",
    topHi: "#757f8f",
    left: "#414854",
    leftShade: "#353b45",
    right: "#282c36",
    rightShade: "#1e2229",
  });

  // Horizontal brass armor banding straps around vault walls
  for (let dx = 0; dx < 11; dx++) {
    const xL = 13 + dx;
    const yL = Math.round(28 + (dx / 11) * 6);
    px(ctx, xL, yL, "#e0a93e");
    px(ctx, xL, yL + 1, "#9c6d1c");
    const xR = 24 + dx;
    const yR = Math.round(34 - (dx / 11) * 6);
    px(ctx, xR, yR, "#b58228");
    px(ctx, xR, yR + 1, "#6e4c14");
  }

  // Brass corner pilasters & rivets
  vline(ctx, 13, 21, 30, "#f0c451");
  vline(ctx, 23, 24, 34, "#ffe082");
  vline(ctx, 34, 21, 30, "#a87a24");

  // Circular riveted vault lock-door on SW face
  rect(ctx, 16, 26, 5, 6, "#242830");
  rect(ctx, 17, 27, 3, 4, "#e0a93e");
  px(ctx, 18, 28, "#fff2b3");
  px(ctx, 18, 29, "#8a5c14");

  // Gilded roof dome seal & skylight bars
  drawIsoBox(ctx, 24, 21, 5, 3, 4, {
    top: "#f0c451",
    topHi: "#fff2a6",
    left: "#c9942c",
    right: "#875f18",
  });

  return addPixelOutline(canvas, "#121318");
}

function buildScaffoldingSprite(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);
  const timber = "#b88246";
  const timberHi = "#deb06f";
  const timberLo = "#754d24";
  const plank = "#cfa063";

  // 4 vertical corner timber scaffolding poles rising around tile perimeter
  const poles = [
    [11, 20, 36],
    [23, 25, 42],
    [36, 20, 36],
    [24, 15, 29],
  ];
  for (const [px0, y0, y1] of poles) {
    vline(ctx, px0, y0, y1, timber);
    vline(ctx, px0 + 1, y0, y1, timberLo);
    px(ctx, px0, y0, timberHi);
  }

  // Horizontal wooden catwalk planks (2 tiers)
  // Lower deck
  for (let i = 0; i <= 12; i++) {
    px(ctx, 11 + i, 31 + Math.floor(i * 0.45), plank);
    px(ctx, 11 + i, 32 + Math.floor(i * 0.45), timberLo);
    px(ctx, 24 + i, 36 - Math.floor(i * 0.45), plank);
    px(ctx, 24 + i, 37 - Math.floor(i * 0.45), timberLo);
  }
  // Upper deck
  for (let i = 0; i <= 12; i++) {
    px(ctx, 11 + i, 23 + Math.floor(i * 0.45), timberHi);
    px(ctx, 11 + i, 24 + Math.floor(i * 0.45), timber);
    px(ctx, 24 + i, 28 - Math.floor(i * 0.45), timberHi);
    px(ctx, 24 + i, 29 - Math.floor(i * 0.45), timber);
  }

  // Diagonal X cross-bracing timbers
  for (let i = 0; i < 10; i++) {
    px(ctx, 12 + i, 25 + i, timberLo);
    px(ctx, 35 - i, 25 + i, timberLo);
  }

  // Top crane jib & rope
  hline(ctx, 20, 31, 15, timberHi);
  hline(ctx, 20, 31, 16, timberLo);
  vline(ctx, 30, 16, 22 + (frame & 1) * 2, "#e8dec8");
  rect(ctx, 29, 22 + (frame & 1) * 2, 3, 2, "#a39a8a"); // hoisted stone block

  // Two tiny animated pixel builders working on the planks!
  const b1x = frame === 0 ? 15 : 17;
  const b1y = 21 + Math.floor((b1x - 11) * 0.45);
  // Builder 1 (amber tunic + swinging hammer)
  rect(ctx, b1x, b1y - 4, 2, 2, "#f0cfa8"); // head
  rect(ctx, b1x, b1y - 2, 2, 3, "#e09a3e"); // tunic
  px(ctx, b1x + 2, frame === 0 ? b1y - 4 : b1y - 2, "#dce6f0"); // hammer head
  px(ctx, b1x + 1, b1y - 3, "#754d24");

  const b2x = frame === 0 ? 29 : 27;
  const b2y = 33 - Math.floor((b2x - 24) * 0.45);
  // Builder 2 (teal worker tunic carrying mortar stone)
  rect(ctx, b2x, b2y - 4, 2, 2, "#d9b58e"); // head
  rect(ctx, b2x, b2y - 2, 2, 3, "#52b2a5"); // tunic
  rect(ctx, b2x - 2, b2y - 2 - (frame & 1), 2, 2, "#c7ba9f"); // carried block

  return addPixelOutline(canvas, "#1a130c");
}

// ---------------------------------------------------------------------------
// 3B. SC2K PERMANENT WORLD SCAR SPRITES (48×48, diamond centered at (24, 33))
// ---------------------------------------------------------------------------
function buildScarCollapsedAquifer(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);
  const cy = 33;
  const seed = 881 + frame * 17;

  // Fractured dry stone rim & stepped chasm inside the isometric diamond
  for (let dy = -10; dy <= 10; dy++) {
    const y = cy + dy;
    const span = diamondRowSpan(dy + 12);
    if (!span) continue;
    const [x0, x1] = span;
    for (let x = x0 + 2; x <= x1 - 2; x++) {
      const nx = (x - 24) / 18;
      const ny = dy / 8.5;
      const r2 = nx * nx + ny * ny;
      const n = hash2d(x, y, seed);
      if (r2 > 0.96) continue;

      if (r2 < 0.24) {
        // Deep abyssal dry pit void
        px(ctx, x, y, n > 0.85 ? "#17141a" : "#0b090d");
      } else if (r2 < 0.46) {
        // Sunken shadow strata wall (north rim brighter, south rim dark)
        const col = dy < 0
          ? (n > 0.65 ? "#4a3d31" : "#332921")
          : (n > 0.65 ? "#241c17" : "#16110e");
        px(ctx, x, y, col);
      } else if (r2 < 0.72) {
        // Crumbled dry masonry blocks lining the collapsed wellhead
        const block = ((x >> 2) + (y >> 1)) & 1;
        const col = block
          ? (n > 0.5 ? "#7a6f5d" : "#63594a")
          : (n > 0.5 ? "#574d40" : "#8c806c");
        px(ctx, x, y, col);
      } else if (n < 0.72) {
        // Jagged outer rubble & fractured paving slabs
        px(ctx, x, y, n < 0.22 ? "#a89b84" : n < 0.55 ? "#695d4c" : "#3d3328");
      }
    }
  }

  // Broken masonry arch corner chunks on NW and NE rim
  drawIsoBox(ctx, 15, 29, 4, 2, 5, {
    top: "#9c8f7a",
    topHi: "#bdb099",
    left: "#786d5c",
    right: "#524a3e",
  });
  drawIsoBox(ctx, 33, 30, 4, 2, 4, {
    top: "#8a7e6b",
    topHi: "#aba08b",
    left: "#6b6152",
    right: "#474036",
  });

  // Severed dry pre-collapse stone conduit pipe jutting over chasm
  rect(ctx, 18, 28, 5, 3, "#6b6358");
  hline(ctx, 18, 22, 28, "#9c9384");
  rect(ctx, 22, 29, 2, 2, "#1c120d"); // dry hollow bore
  px(ctx, 23, 31 + (frame & 1), "#8a5a3a"); // falling dry dust speck

  // Radiating dark tectonic fissure cracks across the tile
  const cracks = [
    [10, 32], [11, 32], [12, 33], [13, 33],
    [35, 34], [36, 35], [37, 35], [38, 36],
    [22, 40], [23, 41], [24, 42],
    [25, 23], [26, 24],
  ];
  for (const [cx0, cy0] of cracks) {
    px(ctx, cx0, cy0, "#120d0a");
    px(ctx, cx0, cy0 + 1, "#4d3f32");
  }

  return addPixelOutline(canvas, "#14100d");
}

function buildScarSaltSinkhole(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);
  const cy = 33;
  const seed = 919;

  // Concentric crystalline white-rimmed subsidence crater
  for (let dy = -10; dy <= 10; dy++) {
    const y = cy + dy;
    const span = diamondRowSpan(dy + 12);
    if (!span) continue;
    const [x0, x1] = span;
    for (let x = x0 + 1; x <= x1 - 1; x++) {
      const nx = (x - 24) / 19;
      const ny = dy / 8.8;
      const r2 = nx * nx + ny * ny;
      const n = hash2d(x, y, seed);
      if (r2 > 0.98) continue;

      if (r2 < 0.19) {
        // Sunken dark brine-crust throat
        px(ctx, x, y, n > 0.8 ? "#2b2621" : "#181512");
      } else if (r2 < 0.38) {
        // Inner stepped salt-mud basin
        px(ctx, x, y, dy < 0 ? "#857a67" : "#544c3f");
      } else if (r2 < 0.56) {
        // Pale crystalline inner shelf
        px(ctx, x, y, n > 0.45 ? "#dbd0ba" : "#bfb298");
      } else if (r2 < 0.84) {
        // Brilliant white crystalline salt rim
        px(ctx, x, y, n > 0.55 ? "#fffef9" : n > 0.2 ? "#f0e7d4" : "#d9ceb8");
      } else if (n < 0.65) {
        // Outer radiating alkali frost skirt
        px(ctx, x, y, n < 0.3 ? "#f7f0e1" : "#cfc2a8");
      }
    }
  }

  // Jagged raised crystalline salt teeth around the crater rim
  const teeth = [
    [13, 28, 3], [18, 25, 4], [26, 24, 3], [32, 27, 4],
    [11, 34, 3], [35, 34, 3], [20, 39, 3], [28, 39, 2],
  ];
  for (let i = 0; i < teeth.length; i++) {
    const [tx, ty, th] = teeth[i];
    vline(ctx, tx, ty - th, ty, "#fffdf7");
    vline(ctx, tx + 1, ty - th + 1, ty, "#d8ccb4");
    if ((i + frame) % 2 === 0) {
      px(ctx, tx, ty - th - 1, "#ffffff");
    } else {
      px(ctx, tx, ty - th, "#ccf5ff");
    }
  }

  // Shimmering crystal glints
  px(ctx, 16 + (frame & 1) * 2, 27, "#ffffff");
  px(ctx, 31 - (frame & 1) * 2, 31, "#d9f7ff");

  return addPixelOutline(canvas, "#26201a");
}

function buildScarVitrifiedPass(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);
  const cy = 33;
  const seed = 977;

  // Fused black-violet slag bed covering the diamond
  for (let dy = -10; dy <= 10; dy++) {
    const y = cy + dy;
    const span = diamondRowSpan(dy + 12);
    if (!span) continue;
    const [x0, x1] = span;
    for (let x = x0 + 2; x <= x1 - 2; x++) {
      const n = hash2d(x, y, seed);
      if (n < 0.86) {
        const col = n < 0.25 ? "#171221" : n < 0.65 ? "#261c36" : "#3a2954";
        px(ctx, x, y, col);
      }
    }
  }

  // Helper to draw a jagged faceted obsidian-violet fused glass spike
  const drawGlassSpike = (bx, by, halfW, height, lean = 0) => {
    for (let dy = 0; dy <= height; dy++) {
      const frac = 1 - dy / Math.max(1, height);
      const w = Math.max(0, Math.round(halfW * frac));
      const cx = Math.round(bx + (lean * dy) / Math.max(1, height));
      const y = by - dy;
      if (w === 0) {
        px(ctx, cx, y, "#e8c4ff");
      } else {
        hline(ctx, cx - w, cx + w, y, "#1d142b");
        hline(ctx, cx - w, cx, y, "#4f2c78"); // lit left amethyst facet
        px(ctx, cx - w, y, "#a664f0"); // razor violet edge highlight
        if (w >= 2) px(ctx, cx + w, y, "#120c1c"); // deep obsidian right shadow
      }
    }
  };

  // Back & flanking jagged glass spires
  drawGlassSpike(16, 33, 4, 15, -3);
  drawGlassSpike(32, 34, 4, 17, 3);
  // Towering central vitrified spire
  drawGlassSpike(24, 34, 5, 25, 1);
  // Foreground razor shards
  drawGlassSpike(19, 38, 3, 10, -2);
  drawGlassSpike(29, 38, 3, 11, 2);

  // Shimmering electric-violet & cyan glass glints toggling on frame
  const glints = frame % 2 === 0
    ? [[24, 10, "#ffffff"], [14, 22, "#c896ff"], [33, 21, "#8ff7ff"], [22, 26, "#e8c4ff"]]
    : [[25, 13, "#8ff7ff"], [15, 20, "#ffffff"], [32, 24, "#e8c4ff"], [28, 31, "#c896ff"]];
  for (const [gx, gy, col] of glints) {
    px(ctx, gx, gy, col);
  }

  return addPixelOutline(canvas, "#0c0814");
}

function buildScarScorchedScriptorium(frame = 0) {
  const { canvas, ctx } = makeCanvas(48, 48);

  // Blackened scorched stone ruin foundation plinth
  drawIsoBox(ctx, 24, 40, 15, 7, 5, {
    top: "#292320",
    topHi: "#403732",
    left: "#211c1a",
    leftShade: "#171412",
    right: "#141110",
    rightShade: "#0d0b0a",
  });

  // Charred interior floor rubble & broken charred wall corners
  drawIsoBox(ctx, 15, 32, 4, 2, 7, {
    top: "#3b3430",
    topHi: "#544b45",
    left: "#2b2522",
    right: "#1a1614",
  });
  drawIsoBox(ctx, 32, 31, 4, 2, 5, {
    top: "#362f2b",
    topHi: "#4a423d",
    left: "#241f1c",
    right: "#171311",
  });

  // Fallen charred roof beams crisscrossing the ruined vault
  for (let i = 0; i < 10; i++) {
    px(ctx, 18 + i, 29 + Math.floor(i / 2), "#14100e");
    px(ctx, 19 + i, 29 + Math.floor(i / 2), "#302823");
  }
  for (let i = 0; i < 8; i++) {
    px(ctx, 29 - i, 29 + Math.floor(i / 2), "#1a1412");
  }

  // Torn ash-white parchment flecks scattered on the blackened steps
  px(ctx, 17, 36, "#c2b6a0");
  px(ctx, 18, 36, "#8a8070");
  px(ctx, 28, 37, "#b5a994");
  px(ctx, 22, 38, "#6e6559");

  // Smoldering ember coals pulsing inside the blackened ruin
  const eHot = frame % 2 === 0 ? "#ff6836" : "#ffa83d";
  const eDeep = frame % 2 === 0 ? "#c92b24" : "#ff5233";
  rect(ctx, 22, 31, 2, 2, eHot);
  px(ctx, 23, 31, "#ffe082");
  rect(ctx, 26, 33, 2, 1, eDeep);
  px(ctx, 19, 32, eDeep);

  // Rising wisps of charcoal/ash smoke curling upward!
  const drift = frame % 2 === 0 ? 0 : 1;
  const smokePts = [
    [23, 27, "#595354"], [22 + drift, 24, "#6e6769"], [24 - drift, 21, "#5c5658"],
    [23 + drift, 18, "#7d7578"], [25, 15, "#666063"], [24 + drift, 12, "#8c8487"],
    [26 - drift, 9, "#706a6e"],
    [27, 26, "#4d484a"], [28 - drift, 23, "#615b5e"], [27 + drift, 19, "#736c70"],
  ];
  for (const [sx, sy, scol] of smokePts) {
    rect(ctx, sx, sy, 2, 2, scol);
  }

  return addPixelOutline(canvas, "#0f0c0a");
}

// ---------------------------------------------------------------------------
// 4. ANIMATED MOVING ENTITY SPRITES (24×24, 2-frame bob/march)
// ---------------------------------------------------------------------------
function buildCaravanSprite(frame = 0) {
  const { canvas, ctx } = makeCanvas(24, 24);
  const bob = frame % 2;

  // Rear pack beast
  rect(ctx, 5, 11 + bob, 6, 4, "#a67d4e");
  rect(ctx, 4, 10 + bob, 2, 2, "#8c663b"); // head
  // Saddlepack + ochre awning
  rect(ctx, 6, 8 + bob, 5, 3, "#e09a3e");
  hline(ctx, 6, 10, 8 + bob, "#f7d47c");
  // Legs alternating
  vline(ctx, 6, 15 + bob, 17, "#634627");
  vline(ctx, 9 + (1 - bob), 15 + bob, 17, "#634627");

  // Front pack beast
  rect(ctx, 13, 13 - bob, 6, 4, "#bd915d");
  rect(ctx, 19, 12 - bob, 2, 2, "#9e7546"); // head
  rect(ctx, 14, 10 - bob, 5, 3, "#d46a35");
  hline(ctx, 14, 18, 10 - bob, "#ffd066");
  vline(ctx, 14 + bob, 17 - bob, 19, "#634627");
  vline(ctx, 18 - bob, 17 - bob, 19, "#634627");

  return addPixelOutline(canvas, "#1a130d");
}

function buildArmySprite(factionColor = "#7ca4eb", frame = 0) {
  const { canvas, ctx } = makeCanvas(24, 24);
  const bob = frame % 2;
  const hi = shadeColor(factionColor, 1.25);

  // Tall faction banner pole + fluttering flag
  vline(ctx, 11, 2, 18, "#d9ccb4");
  rect(ctx, 12, 2, 4, 4, factionColor);
  rect(ctx, 16, 2 + bob, 3, 3, hi);

  // Two armored spear-soldiers marching
  const drawSoldier = (x, y, step) => {
    rect(ctx, x, y, 3, 2, "#c7ccd4"); // steel helm
    rect(ctx, x, y + 2, 3, 4, factionColor); // tunic/shield
    px(ctx, x + 2, y + 3, hi);
    px(ctx, x + step, y + 6, "#4d463e"); // leg
    px(ctx, x + 2 - step, y + 6, "#4d463e");
    // Spear shaft + gleaming tip
    vline(ctx, x + 3, y - 3, y + 5, "#9c7c54");
    px(ctx, x + 3, y - 4, "#eef7ff");
  };

  drawSoldier(6, 11 + bob, bob);
  drawSoldier(14, 12 - bob, 1 - bob);

  return addPixelOutline(canvas, "#121318");
}

function buildCourierSprite(diplomatic = true, frame = 0) {
  const { canvas, ctx } = makeCanvas(24, 24);
  const bob = frame % 2;
  const cloak = diplomatic ? "#7d2926" : "#87632d";
  const cloakHi = diplomatic ? "#bd403a" : "#c79444";
  const sealCol = diplomatic ? "#ff4c45" : "#ffd04d";

  // Hooded desert runner
  rect(ctx, 9, 6 + bob, 5, 4, cloak);
  px(ctx, 10, 7 + bob, cloakHi);
  px(ctx, 12, 8 + bob, "#f0d4b0"); // face under hood
  rect(ctx, 8, 10 + bob, 6, 5, cloak);
  vline(ctx, 9, 10 + bob, 14 + bob, cloakHi);

  // Striding legs
  vline(ctx, 9 - bob, 15 + bob, 18, "#45382c");
  vline(ctx, 13 + bob, 15 + bob, 18, "#45382c");

  // Glowing wax-sealed scroll held forward!
  rect(ctx, 14, 9 + bob, 5, 4, "#f5e8cc");
  px(ctx, 16, 11 + bob, sealCol);
  px(ctx, 17, 11 + bob, "#fff2c2");

  return addPixelOutline(canvas, "#1a0f0e");
}

function buildRefugeeSprite(frame = 0, infected = false) {
  const { canvas, ctx } = makeCanvas(24, 24);
  const bob = frame % 2;

  // Tattered cloaked family column (2 adults + child)
  // Infected spore-cough columns carry sickly violet-green cloaks & drifting bio-motes
  const headCol = infected ? "#b8c79b" : "#d9b991";
  const c1 = infected ? "#73a642" : "#d48535";
  const c2 = infected ? "#9b64c7" : "#e6a34c";
  const c3 = infected ? "#548238" : "#b86b2a";

  const drawFig = (x, y, h, col) => {
    rect(ctx, x, y, 2, 2, headCol); // head
    rect(ctx, x - 1, y + 2, 4, h, col); // cloak
    px(ctx, x, y + 2 + h, "#4a3c2e");
    px(ctx, x + 1, y + 2 + h, "#4a3c2e");
  };

  drawFig(6, 10 + bob, 5, c1);
  rect(ctx, 4, 11 + bob, 2, 3, infected ? "#5c4a6b" : "#8a6d48"); // pack bundle
  drawFig(12, 12 - bob, 3, c2); // child
  drawFig(16, 10 + bob, 5, c3);

  if (infected) {
    // Floating toxic green & violet spore-cough motes
    const sporeA = frame % 2 === 0 ? "#a9ff5c" : "#d67aff";
    const sporeB = frame % 2 === 0 ? "#d67aff" : "#a9ff5c";
    px(ctx, 5, 6 + bob, sporeA);
    px(ctx, 12, 5 - bob, sporeB);
    px(ctx, 18, 7 + bob, sporeA);
    px(ctx, 9, 8 - bob, sporeB);
  }

  return addPixelOutline(canvas, infected ? "#16101c" : "#1a120b");
}

function buildOperativeSprite(frame = 0) {
  const { canvas, ctx } = makeCanvas(24, 24);
  const bob = frame % 2;
  const eyeCol = frame % 2 === 0 ? "#66f0e0" : "#ffd257";

  // Dark hooded spy/auditor cloak
  rect(ctx, 9, 6 + bob, 6, 4, "#2a2736");
  rect(ctx, 8, 10 + bob, 8, 7, "#201d29");
  vline(ctx, 9, 10 + bob, 16 + bob, "#3d384f");
  // Glowing lantern eye beneath hood
  px(ctx, 11, 8 + bob, eyeCol);
  px(ctx, 13, 8 + bob, eyeCol);
  // Carried brass lantern / spyglass
  rect(ctx, 16, 11 + bob, 2, 3, "#e6b84c");
  px(ctx, 16, 12 + bob, "#fff8c4");

  return addPixelOutline(canvas, "#0b0a10");
}

// ---------------------------------------------------------------------------
// Lazy Singleton Sprite Atlas + Dynamic Color Caches
// ---------------------------------------------------------------------------
let _atlas = null;

export function getSpriteAtlas() {
  if (_atlas) return _atlas;

  const biomes = {};
  for (const key of Object.keys(BIOME_SPECS)) {
    biomes[key] = [
      buildBiomeTile(key, 0),
      buildBiomeTile(key, 1),
      buildBiomeTile(key, 2),
    ];
  }

  const holdCache = new Map();
  const armyCache = new Map();
  const roadTileCache = new Map();
  const canalTileCache = new Map();
  const bridgeTileCache = new Map();
  const bazaarAnim = [buildBazaarSprite(0), buildBazaarSprite(1)];

  const atlas = {
    TILE_W,
    TILE_H,
    SKIRT_H,
    ELEV_STEP,
    biomes,
    decals: {
      salt_1: buildSaltCrust(1),
      salt_2: buildSaltCrust(2),
      salt_3: buildSaltCrust(3),
      salt_crust: buildSaltCrust(2),
      farm_healthy: buildFarmDecal(true),
      farm_withered: buildFarmDecal(false),
      water_canal: [buildWaterCanal(0), buildWaterCanal(1)],
      road: buildRoadSprite(),
      wax_fog_stamp: buildWaxFogStamp(),
      customs_banner: buildCustomsBanner(),
    },
    buildings: {
      sluice_ok: buildSluiceSprite(false),
      sluice_damaged: buildSluiceSprite(true),
      ruin: buildRuinSprite(),
      shrine: buildShrineSprite(),
      archive: buildArchiveSprite(),
      bazaar: bazaarAnim[0],
      bazaar_anim: bazaarAnim,
      quarry: buildQuarrySprite(),
      tenement: buildTenementSprite(),
      workshop: [buildWorkshopSprite(0), buildWorkshopSprite(1)],
      vault: buildVaultSprite(),
      scaffolding: [buildScaffoldingSprite(0), buildScaffoldingSprite(1)],
      granary: {
        empty: buildGranarySprite("empty", false),
        low: buildGranarySprite("low", false),
        mid: buildGranarySprite("mid", false),
        full: buildGranarySprite("full", false),
        ghost: buildGranarySprite("full", true),
      },
      hoard_vault: {
        small: [buildHoardVaultSprite("small", 0), buildHoardVaultSprite("small", 1)],
        med: [buildHoardVaultSprite("med", 0), buildHoardVaultSprite("med", 1)],
        large: [buildHoardVaultSprite("large", 0), buildHoardVaultSprite("large", 1)],
      },
    },
    scars: {
      collapsed_aquifer: [buildScarCollapsedAquifer(0), buildScarCollapsedAquifer(1)],
      salt_sinkhole: [buildScarSaltSinkhole(0), buildScarSaltSinkhole(1)],
      vitrified_pass: [buildScarVitrifiedPass(0), buildScarVitrifiedPass(1)],
      scorched_scriptorium: [buildScarScorchedScriptorium(0), buildScarScorchedScriptorium(1)],
    },
    entities: {
      caravan: [buildCaravanSprite(0), buildCaravanSprite(1)],
      courier_dip: [buildCourierSprite(true, 0), buildCourierSprite(true, 1)],
      courier_bur: [buildCourierSprite(false, 0), buildCourierSprite(false, 1)],
      refugee: [buildRefugeeSprite(0, false), buildRefugeeSprite(1, false)],
      refugee_infected: [buildRefugeeSprite(0, true), buildRefugeeSprite(1, true)],
      operative: [buildOperativeSprite(0), buildOperativeSprite(1)],
    },

    getBiomeTile(biomeTag, variant = 0) {
      const list = biomes[biomeTag] || biomes.alkali_steppe;
      return list[Math.abs(variant | 0) % list.length];
    },

    getRoadTile(mask = 0) {
      const m = mask & 15;
      if (!roadTileCache.has(m)) {
        roadTileCache.set(m, buildRoadTile(m));
      }
      return roadTileCache.get(m);
    },

    getCanalTile(mask = 0, frame = 0) {
      const m = mask & 15;
      const f = frame & 1;
      const k = (m << 1) | f;
      if (!canalTileCache.has(k)) {
        canalTileCache.set(k, buildCanalTile(m, f));
      }
      return canalTileCache.get(k);
    },

    getBridgeTile(axis = "ns", frame = 0) {
      const a = axis === "ew" ? "ew" : "ns";
      const f = frame & 1;
      const k = `${a}|${f}`;
      if (!bridgeTileCache.has(k)) {
        bridgeTileCache.set(k, buildBridgeTile(a, f));
      }
      return bridgeTileCache.get(k);
    },

    getHoldSprite(factionColor = "#e09a3e", frame = 0) {
      const k = `${factionColor}|${frame & 1}`;
      if (!holdCache.has(k)) {
        holdCache.set(k, buildHoldSprite(factionColor, frame & 1));
      }
      return holdCache.get(k);
    },

    getArmySprite(factionColor = "#7ca4eb", frame = 0) {
      const k = `${factionColor}|${frame & 1}`;
      if (!armyCache.has(k)) {
        armyCache.set(k, buildArmySprite(factionColor, frame & 1));
      }
      return armyCache.get(k);
    },

    getGranarySprite(foodDays, ghost = false) {
      if (ghost) return atlas.buildings.granary.ghost;
      if (foodDays == null) return atlas.buildings.granary.mid;
      if (foodDays < 8) return atlas.buildings.granary.empty;
      if (foodDays < 18) return atlas.buildings.granary.low;
      if (foodDays < 38) return atlas.buildings.granary.mid;
      return atlas.buildings.granary.full;
    },

    getHoardVaultSprite(stashFood = 0, frame = 0) {
      const f = frame & 1;
      if (stashFood >= 100) return atlas.buildings.hoard_vault.large[f];
      if (stashFood >= 30) return atlas.buildings.hoard_vault.med[f];
      return atlas.buildings.hoard_vault.small[f];
    },

    getScarSprite(kind, frame = 0) {
      const k = String(kind || "").toLowerCase();
      const pair = atlas.scars[k] || atlas.scars.collapsed_aquifer;
      return pair[frame & 1];
    },
  };

  _atlas = atlas;
  return _atlas;
}

export function getRoadTile(mask = 0) {
  return getSpriteAtlas().getRoadTile(mask);
}

export function getCanalTile(mask = 0, frame = 0) {
  return getSpriteAtlas().getCanalTile(mask, frame);
}

export function getBridgeTile(axis = "ns", frame = 0) {
  return getSpriteAtlas().getBridgeTile(axis, frame);
}
