// ===========================================================================
// SILT & SEAL — HD-2D Living World Dressing, Town Sprawls, Citizens & VFX
// Pure procedural crisp pixel-art 3D diorama props + diegetic action juice,
// driven 100% by real live simulation state (zero fake wallpaper).
// ===========================================================================

import * as THREE from "./vendor/three.module.min.js";

const WATER_LEVEL = 1.48;

function clamp(v, lo, hi) {
  return Math.max(lo, Math.min(hi, v));
}

function lerp(a, b, t) {
  return a + (b - a) * t;
}

// Deterministic fast hash for repeatable environmental placement
function hash2(x, y, salt = 0) {
  let h = (Math.imul(x | 0, 374761393) + Math.imul(y | 0, 668265263) + Math.imul(salt | 0, 1442695041)) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

function makePixelTexture(size, drawFn) {
  const c = document.createElement("canvas");
  c.width = size;
  c.height = size;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  ctx.clearRect(0, 0, size, size);
  drawFn(ctx, size);
  const tex = new THREE.CanvasTexture(c);
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.generateMipmaps = false;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  return tex;
}

// ---------------------------------------------------------------------------
// 1. Procedural HD-2D Environmental & Workplace Pixel Textures (Cached)
// ---------------------------------------------------------------------------
const propTexCache = new Map();

function getCachedTex(key, size, drawFn) {
  if (propTexCache.has(key)) return propTexCache.get(key);
  const tex = makePixelTexture(size, drawFn);
  propTexCache.set(key, tex);
  return tex;
}

function px(ctx, x, y, w, h, color) {
  ctx.fillStyle = color;
  ctx.fillRect(x, y, w, h);
}

function getPropTexture(kind) {
  return getCachedTex(`prop:${kind}`, 16, (ctx) => {
    if (kind === "pine") {
      // Dark conifer trunk + layered crisp pixel pine boughs with sunlit edge
      px(ctx, 7, 12, 2, 4, "#4b3222");
      px(ctx, 6, 13, 1, 2, "#352216");
      // Lower tier
      px(ctx, 3, 9, 10, 3, "#1b432c");
      px(ctx, 4, 8, 8, 2, "#245738");
      px(ctx, 4, 9, 3, 2, "#35754a");
      // Mid tier
      px(ctx, 4, 5, 8, 4, "#1e4b31");
      px(ctx, 5, 5, 4, 3, "#3b8052");
      // Crown
      px(ctx, 6, 2, 4, 3, "#2b6840");
      px(ctx, 7, 1, 2, 2, "#559c63");
    } else if (kind === "broadleaf") {
      px(ctx, 7, 10, 2, 6, "#5a3d28");
      px(ctx, 6, 12, 1, 3, "#3f2818");
      px(ctx, 3, 4, 10, 7, "#2d6437");
      px(ctx, 4, 3, 8, 6, "#428546");
      px(ctx, 5, 3, 4, 3, "#6eb05a");
      px(ctx, 9, 7, 3, 3, "#1f4a28");
    } else if (kind === "grain") {
      // Sunlit golden wheat stalks
      const cols = ["#c79232", "#e3b34c", "#f4d36e", "#b37c24"];
      for (let i = 0; i < 6; i++) {
        const bx = 2 + i * 2;
        const top = 5 + (i % 3);
        px(ctx, bx, top, 1, 16 - top, cols[i % cols.length]);
        px(ctx, bx - 1, top + 1, 2, 2, "#f7de84");
      }
      px(ctx, 2, 13, 12, 3, "#7a5b24");
    } else if (kind === "reed") {
      // Emerald salt-reeds with amber seed plumes
      for (let i = 0; i < 5; i++) {
        const bx = 3 + i * 2;
        const top = 4 + (i % 2) * 2;
        px(ctx, bx, top + 2, 1, 14 - top, i % 2 ? "#2d8a68" : "#3fa87e");
        px(ctx, bx, top, 2, 2, "#d8b46a");
      }
    } else if (kind === "crag") {
      // Angular granite alpine boulder
      px(ctx, 2, 10, 12, 6, "#4d545e");
      px(ctx, 3, 6, 9, 5, "#67707d");
      px(ctx, 5, 4, 5, 3, "#8a94a3");
      px(ctx, 4, 6, 3, 4, "#9ca6b5");
      px(ctx, 10, 9, 4, 6, "#373d46");
    } else if (kind === "alkali") {
      // Crystalline salt / alkali pillar
      px(ctx, 4, 11, 8, 5, "#9c8259");
      px(ctx, 5, 5, 6, 7, "#d6c49e");
      px(ctx, 6, 2, 3, 4, "#f4eedc");
      px(ctx, 9, 8, 3, 7, "#b59d74");
    } else if (kind === "ruin_pillar") {
      // Broken precursor monolith with glowing cyan glyph
      px(ctx, 5, 13, 6, 3, "#3d3b42");
      px(ctx, 6, 4, 4, 10, "#686670");
      px(ctx, 6, 3, 2, 2, "#8c8996");
      px(ctx, 7, 6, 2, 2, "#5eead4");
      px(ctx, 7, 10, 2, 1, "#5eead4");
    } else if (kind === "salt_crust") {
      // Pale creeping salt-crust patch
      px(ctx, 2, 11, 12, 4, "#d9dfd8");
      px(ctx, 4, 9, 8, 3, "#f1f5f0");
      px(ctx, 5, 13, 6, 2, "#b5bdb4");
    } else {
      // marsh cattails
      for (let i = 0; i < 4; i++) {
        const bx = 3 + i * 3;
        px(ctx, bx, 6, 1, 10, "#2f6b58");
        px(ctx, bx, 4, 2, 3, "#6b442b");
      }
    }
  });
}

function getWorkplaceTexture(kind, primaryHex = "#d99238", litWindows = false, animFrame = 0) {
  const k = String(kind || "cottage").toLowerCase();
  const winCol = litWindows ? "#ffe07d" : "#27303c";
  const isAnimKind =
    k.includes("foundry") ||
    k.includes("kiln") ||
    k.includes("smelt") ||
    k.includes("watermill") ||
    k.includes("pump") ||
    k.includes("sluice") ||
    k.includes("dynamo") ||
    k.includes("boiler") ||
    k.includes("power");
  const frame = isAnimKind && animFrame ? 1 : 0;
  const key = `wp:${k}:${primaryHex}:${litWindows ? 1 : 0}:${frame}`;
  return getCachedTex(key, 24, (ctx) => {
    // Ground contact shadow
    px(ctx, 2, 21, 20, 3, "rgba(0,0,0,0.42)");

    if (k.includes("bakery")) {
      // Terracotta roof + brick chimney + warm oven glow
      px(ctx, 16, 4, 3, 8, "#6e4034");
      px(ctx, 15, 3, 5, 2, "#4a2a22");
      px(ctx, 4, 11, 16, 10, "#d6c3a5");
      px(ctx, 3, 8, 18, 4, "#b85537");
      px(ctx, 5, 6, 14, 3, "#d46a48");
      px(ctx, 9, 15, 4, 6, "#5c341d");
      px(ctx, 6, 13, 3, 3, "#ff9e44");
      px(ctx, 15, 13, 3, 3, winCol);
    } else if (k.includes("foundry") || k.includes("kiln") || k.includes("smelt")) {
      // Heavy industrial brick furnace + tall smokestack + animated flickering molten hearth
      px(ctx, 15, 2, 4, 11, "#3d4048");
      px(ctx, 14, 2, 6, 2, "#25282e");
      if (frame === 1) {
        // Chimney mouth ember glint
        px(ctx, 16, 1, 2, 1, "#ff9b42");
      }
      px(ctx, 3, 10, 17, 11, "#5c5350");
      px(ctx, 4, 8, 14, 3, "#3c3736");
      px(ctx, 6, 14, 6, 6, "#2a1610");
      if (frame === 0) {
        px(ctx, 7, 15, 4, 4, "#ff6b1a");
        px(ctx, 8, 16, 2, 2, "#ffd166");
        px(ctx, 14, 14, 3, 3, "#ff9b42");
      } else {
        // Flickering leaping forge flame + white-hot core + glowing forge spark
        px(ctx, 7, 14, 4, 5, "#ff5514");
        px(ctx, 8, 15, 3, 4, "#ffbe3b");
        px(ctx, 8, 16, 2, 2, "#fff5b8");
        px(ctx, 10, 13, 1, 1, "#ffe066");
        px(ctx, 14, 14, 3, 3, "#ffbe55");
        px(ctx, 15, 15, 1, 1, "#fff2b2");
      }
    } else if (k.includes("mine") || k.includes("quarry")) {
      // Timber A-frame shaft headframe + dark tunnel + ore pile
      px(ctx, 4, 12, 16, 9, "#695d54");
      px(ctx, 8, 13, 8, 8, "#1b1d22");
      px(ctx, 7, 12, 10, 2, "#8a5a32");
      px(ctx, 7, 12, 2, 9, "#784c28");
      px(ctx, 15, 12, 2, 9, "#784c28");
      // Headframe tower
      px(ctx, 10, 4, 4, 8, "#6e4624");
      px(ctx, 9, 3, 6, 2, "#9a6b3e");
      px(ctx, 11, 5, 2, 2, "#b8c4d4");
      // Ore mound
      px(ctx, 3, 18, 4, 3, "#54b8c4");
    } else if (k.includes("farm") || k.includes("pasture") || k.includes("herb")) {
      // Golden crop rows + cozy barn
      px(ctx, 2, 16, 20, 5, "#6b5028");
      for (let x = 3; x <= 19; x += 3) {
        px(ctx, x, 15, 2, 4, k.includes("herb") ? "#47b57a" : "#e5b84b");
      }
      px(ctx, 7, 9, 10, 7, "#c9a87c");
      px(ctx, 6, 7, 12, 3, "#9c4832");
      px(ctx, 8, 5, 8, 2, "#ba5a40");
      px(ctx, 10, 12, 3, 4, "#4f2d18");
    } else if (k.includes("watermill") || k.includes("pump") || k.includes("sluice")) {
      // Timber millhouse + 2-frame spinning teal/wooden waterwheel
      px(ctx, 5, 9, 12, 12, "#bda98b");
      px(ctx, 4, 7, 14, 3, "#49697a");
      px(ctx, 6, 5, 10, 2, "#5f8599");
      // Waterwheel rim on right side
      px(ctx, 16, 11, 5, 8, "#6e4728");
      px(ctx, 17, 12, 3, 6, "#3c8ea3");
      if (frame === 0) {
        // Cardinal (+) paddles + upper spray
        px(ctx, 18, 11, 1, 8, "#8c5c34");
        px(ctx, 16, 14, 5, 2, "#8c5c34");
        px(ctx, 18, 14, 1, 2, "#c8f4ff");
        px(ctx, 16, 19, 4, 1, "#7dd3fc");
      } else {
        // Rotated (x) diagonal paddles + lower foam splash
        px(ctx, 16, 12, 2, 2, "#9c693e");
        px(ctx, 19, 12, 2, 2, "#9c693e");
        px(ctx, 16, 16, 2, 2, "#9c693e");
        px(ctx, 19, 16, 2, 2, "#9c693e");
        px(ctx, 18, 14, 1, 2, "#ffffff");
        px(ctx, 15, 19, 6, 2, "#52b6cf");
        px(ctx, 17, 19, 2, 1, "#e0fbff");
      }
      px(ctx, 8, 13, 3, 3, winCol);
    } else if (k.includes("dynamo") || k.includes("boiler") || k.includes("power")) {
      // Copper coil tower + 2-frame crackling cyan capacitor orb
      px(ctx, 4, 11, 16, 10, "#4b5563");
      px(ctx, 6, 8, 12, 4, "#b46a3c");
      px(ctx, 10, 3, 4, 7, "#d98245");
      if (frame === 0) {
        px(ctx, 10, 2, 4, 3, "#6cfaff");
        px(ctx, 11, 3, 2, 1, "#ffffff");
        px(ctx, 7, 14, 3, 3, "#6cfaff");
        px(ctx, 14, 14, 3, 3, "#4ad8e8");
      } else {
        // Crackling cyan electric corona + alternating surge windows
        px(ctx, 9, 1, 6, 4, "#6cfaff");
        px(ctx, 10, 2, 4, 2, "#ffffff");
        px(ctx, 8, 3, 1, 2, "#b8fbff");
        px(ctx, 15, 2, 1, 2, "#b8fbff");
        px(ctx, 7, 14, 3, 3, "#38bdf8");
        px(ctx, 14, 14, 3, 3, "#a5f3fc");
        px(ctx, 15, 15, 1, 1, "#ffffff");
      }
    } else if (k.includes("scribe") || k.includes("archive") || k.includes("apothecary")) {
      // Turquoise/slate domed scholar hall
      px(ctx, 5, 10, 14, 11, "#cfd4d8");
      px(ctx, 6, 6, 12, 5, k.includes("apoth") ? "#2d8a68" : "#2f748f");
      px(ctx, 8, 4, 8, 3, k.includes("apoth") ? "#47b589" : "#4ea5c4");
      px(ctx, 10, 15, 4, 6, "#283747");
      px(ctx, 7, 13, 2, 3, "#ffe48c");
      px(ctx, 15, 13, 2, 3, "#ffe48c");
    } else if (k.includes("barrack")) {
      // Fortified watchtower with faction banner
      px(ctx, 6, 8, 12, 13, "#787c84");
      px(ctx, 5, 6, 14, 3, "#585c64");
      px(ctx, 5, 5, 3, 2, "#8e949e");
      px(ctx, 10, 5, 4, 2, "#8e949e");
      px(ctx, 16, 5, 3, 2, "#8e949e");
      px(ctx, 11, 1, 1, 5, "#dcdcdc");
      px(ctx, 12, 1, 5, 3, primaryHex);
      px(ctx, 10, 15, 4, 6, "#2c2420");
    } else if (k.includes("workshop") || k.includes("cart") || k.includes("saw")) {
      // Timber artisan hall with sloped roof & crane beam
      px(ctx, 4, 10, 15, 11, "#b58c5a");
      px(ctx, 3, 7, 17, 4, "#6e4e2e");
      px(ctx, 5, 5, 13, 2, "#8a643d");
      px(ctx, 18, 6, 3, 2, "#d4b077");
      px(ctx, 9, 15, 5, 6, "#422b18");
      px(ctx, 6, 12, 2, 3, winCol);
    } else if (k.includes("market") || k.includes("stall")) {
      // Colorful striped bazaar market canopy + goods crates
      px(ctx, 4, 15, 16, 6, "#8c653e");
      px(ctx, 5, 11, 2, 10, "#5c3d22");
      px(ctx, 17, 11, 2, 10, "#5c3d22");
      px(ctx, 3, 8, 18, 4, primaryHex);
      px(ctx, 6, 8, 3, 4, "#f4ead2");
      px(ctx, 12, 8, 3, 4, "#f4ead2");
      px(ctx, 18, 8, 2, 4, "#f4ead2");
      px(ctx, 7, 15, 3, 3, "#f2c14e");
      px(ctx, 12, 15, 4, 3, "#4ade80");
    } else if (k === "cottage_thatch") {
      // Golden thatched farm cottage
      px(ctx, 5, 12, 14, 9, "#d6cab2");
      px(ctx, 4, 9, 16, 4, "#c99b44");
      px(ctx, 6, 7, 12, 2, "#e0b65c");
      px(ctx, 10, 15, 3, 6, "#543620");
      px(ctx, 7, 13, 2, 2, winCol);
      px(ctx, 15, 13, 2, 2, winCol);
    } else if (k === "cottage_terra") {
      // Warm terracotta roof cottage
      px(ctx, 5, 12, 14, 9, "#dfd3be");
      px(ctx, 4, 9, 16, 4, "#b85c3c");
      px(ctx, 6, 7, 12, 2, "#cf7250");
      px(ctx, 10, 15, 3, 6, "#4d2f1a");
      px(ctx, 7, 13, 2, 2, winCol);
      px(ctx, 15, 13, 2, 2, winCol);
    } else {
      // Cozy town cottage with faction-accented roof
      px(ctx, 5, 12, 14, 9, "#d8ccb8");
      px(ctx, 4, 9, 16, 4, primaryHex);
      px(ctx, 6, 7, 12, 2, primaryHex);
      px(ctx, 10, 15, 3, 6, "#543620");
      px(ctx, 7, 13, 2, 2, winCol);
      px(ctx, 15, 13, 2, 2, winCol);
    }
  });
}

function getCitizenDotTexture(colorHex, carryHex = null) {
  const key = `cit:${colorHex}:${carryHex || ""}`;
  return getCachedTex(key, 12, (ctx) => {
    // Crisp tiny HD-2D villager silhouette (dark outline + head + tunic + optional carried bundle)
    px(ctx, 4, 10, 4, 2, "rgba(0,0,0,0.45)");
    px(ctx, 4, 2, 4, 3, "#1b1d22");
    px(ctx, 5, 2, 2, 2, "#f2d2b6"); // head
    px(ctx, 3, 5, 6, 5, "#15181e");
    px(ctx, 4, 5, 4, 4, colorHex);  // tunic
    px(ctx, 4, 9, 1, 2, "#2c2623");
    px(ctx, 7, 9, 1, 2, "#2c2623");
    if (carryHex) {
      px(ctx, 8, 4, 3, 3, "#15181e");
      px(ctx, 9, 5, 2, 2, carryHex);
    }
  });
}

function getHerdAnimalTexture(isDomesticated) {
  const key = `beast:${isDomesticated ? 1 : 0}`;
  return getCachedTex(key, 14, (ctx) => {
    px(ctx, 2, 11, 10, 2, "rgba(0,0,0,0.38)");
    const body = isDomesticated ? "#e8dcc4" : "#b89b72";
    const dark = isDomesticated ? "#9c8768" : "#6e5638";
    px(ctx, 3, 6, 8, 4, body);
    px(ctx, 4, 5, 6, 1, body);
    px(ctx, 9, 4, 3, 3, dark); // head
    px(ctx, 10, 3, 2, 1, "#f2ead8"); // horns
    px(ctx, 4, 10, 1, 2, dark);
    px(ctx, 6, 10, 1, 2, dark);
    px(ctx, 9, 10, 1, 2, dark);
  });
}

function getSmokePuffTexture() {
  return getCachedTex("vfx:smoke", 16, (ctx) => {
    const grad = ctx.createRadialGradient(8, 8, 1, 8, 8, 7.5);
    grad.addColorStop(0, "rgba(232, 236, 240, 0.72)");
    grad.addColorStop(0.55, "rgba(195, 202, 212, 0.34)");
    grad.addColorStop(1, "rgba(180, 190, 200, 0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 16, 16);
  });
}

function getSporeWispTexture() {
  return getCachedTex("vfx:spore", 16, (ctx) => {
    const grad = ctx.createRadialGradient(8, 8, 1, 8, 8, 7.5);
    grad.addColorStop(0, "rgba(154, 245, 112, 0.78)");
    grad.addColorStop(0.5, "rgba(190, 175, 58, 0.36)");
    grad.addColorStop(1, "rgba(120, 140, 40, 0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 16, 16);
  });
}

function getEffluentWispTexture() {
  return getCachedTex("vfx:effluent", 16, (ctx) => {
    const grad = ctx.createRadialGradient(8, 8, 1, 8, 8, 7.5);
    grad.addColorStop(0, "rgba(186, 118, 48, 0.72)");
    grad.addColorStop(0.55, "rgba(122, 82, 42, 0.34)");
    grad.addColorStop(1, "rgba(80, 56, 30, 0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 16, 16);
  });
}

function getWarmGlowTexture(rgbStr = "255, 196, 92") {
  return getCachedTex(`vfx:glow:${rgbStr}`, 32, (ctx) => {
    const grad = ctx.createRadialGradient(16, 16, 1, 16, 16, 15.5);
    grad.addColorStop(0, `rgba(${rgbStr}, 0.85)`);
    grad.addColorStop(0.42, `rgba(${rgbStr}, 0.34)`);
    grad.addColorStop(1, `rgba(${rgbStr}, 0)`);
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 32, 32);
  });
}

function getSnowflakeTexture() {
  return getCachedTex("vfx:snowflake", 12, (ctx) => {
    // Crisp soft-edged pixel snowflake crystal
    px(ctx, 5, 1, 2, 10, "rgba(232, 246, 255, 0.85)");
    px(ctx, 1, 5, 10, 2, "rgba(232, 246, 255, 0.85)");
    px(ctx, 3, 3, 6, 6, "rgba(215, 240, 255, 0.45)");
    px(ctx, 5, 5, 2, 2, "#ffffff");
  });
}

function getSpillwayFoamTexture() {
  const key = "vfx:spillway_foam";
  if (propTexCache.has(key)) return propTexCache.get(key);
  const c = document.createElement("canvas");
  c.width = 32;
  c.height = 32;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  const grad = ctx.createLinearGradient(0, 0, 0, 32);
  grad.addColorStop(0, "rgba(108, 250, 255, 0.92)");
  grad.addColorStop(0.55, "rgba(186, 246, 255, 0.95)");
  grad.addColorStop(1, "rgba(244, 253, 255, 0.98)");
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 32, 32);
  // Crisp streaming whitewater foam ribs
  for (let x = 2; x < 30; x += 4) {
    px(ctx, x, 2 + (x % 6), 2, 14, "rgba(255, 255, 255, 0.86)");
    px(ctx, x + 1, 18 + (x % 4), 2, 10, "rgba(224, 252, 255, 0.92)");
  }
  px(ctx, 0, 26, 32, 6, "rgba(255, 255, 255, 0.92)");
  const tex = new THREE.CanvasTexture(c);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.magFilter = THREE.NearestFilter;
  tex.minFilter = THREE.NearestFilter;
  tex.generateMipmaps = false;
  tex.colorSpace = THREE.SRGBColorSpace;
  tex.needsUpdate = true;
  propTexCache.set(key, tex);
  return tex;
}

function getTownApronTexture() {
  return getCachedTex("ground:apron", 64, (ctx) => {
    // Radial warm sandstone plaza fading into terraced patchwork farmland
    const grad = ctx.createRadialGradient(32, 32, 4, 32, 32, 31);
    grad.addColorStop(0, "rgba(184, 152, 108, 0.62)");
    grad.addColorStop(0.38, "rgba(162, 134, 88, 0.44)");
    grad.addColorStop(0.72, "rgba(176, 148, 74, 0.24)");
    grad.addColorStop(1, "rgba(150, 130, 70, 0)");
    ctx.fillStyle = grad;
    ctx.fillRect(0, 0, 64, 64);

    // Subtle cobbled radial roads + farm plot lines
    ctx.strokeStyle = "rgba(220, 198, 152, 0.26)";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.moveTo(8, 32); ctx.lineTo(56, 32);
    ctx.moveTo(32, 8); ctx.lineTo(32, 56);
    ctx.stroke();

    ctx.fillStyle = "rgba(214, 178, 76, 0.22)";
    ctx.fillRect(10, 12, 14, 10);
    ctx.fillRect(40, 12, 14, 10);
    ctx.fillRect(12, 42, 12, 10);
    ctx.fillRect(40, 40, 14, 12);
  });
}

function getVocationColor(role) {
  const r = String(role || "").toLowerCase();
  if (r.includes("farm") || r.includes("herd") || r.includes("bak")) return "#f2c14e";
  if (r.includes("min") || r.includes("quar") || r.includes("salv")) return "#94a3b8";
  if (r.includes("smith") || r.includes("found") || r.includes("kiln") || r.includes("art")) return "#fb923c";
  if (r.includes("heal") || r.includes("apoth") || r.includes("water")) return "#34d399";
  if (r.includes("scrib") || r.includes("arch") || r.includes("scholar")) return "#38bdf8";
  if (r.includes("guard") || r.includes("levy") || r.includes("milit")) return "#f87171";
  if (r.includes("merch") || r.includes("haul") || r.includes("cart")) return "#fcd34d";
  return "#cbd5e1";
}

function getCarryColor(carry) {
  const c = String(carry || "").toLowerCase();
  if (!c || c === "none") return null;
  if (c.includes("grain") || c.includes("bread") || c.includes("food")) return "#fde047";
  if (c.includes("water")) return "#38bdf8";
  if (c.includes("iron") || c.includes("ore") || c.includes("tool")) return "#cbd5e1";
  if (c.includes("copper") || c.includes("salvage")) return "#fb923c";
  if (c.includes("wood") || c.includes("timber")) return "#a16207";
  if (c.includes("herb") || c.includes("reed")) return "#4ade80";
  return "#f8fafc";
}

// Build a crossed-quad BufferGeometry (2 perpendicular planes -> 3D volume from every orbit angle!)
function createCrossedQuadGeometry(width, height) {
  const g1 = new THREE.PlaneGeometry(width, height);
  g1.translate(0, height * 0.48, 0);
  const g2 = new THREE.PlaneGeometry(width, height);
  g2.rotateY(Math.PI / 2);
  g2.translate(0, height * 0.48, 0);

  const pos1 = g1.attributes.position.array;
  const pos2 = g2.attributes.position.array;
  const uv1 = g1.attributes.uv.array;
  const uv2 = g2.attributes.uv.array;
  const norm1 = g1.attributes.normal.array;
  const norm2 = g2.attributes.normal.array;
  const idx1 = g1.index.array;
  const idx2 = g2.index.array;

  const positions = new Float32Array(pos1.length + pos2.length);
  positions.set(pos1, 0);
  positions.set(pos2, pos1.length);

  const uvs = new Float32Array(uv1.length + uv2.length);
  uvs.set(uv1, 0);
  uvs.set(uv2, uv1.length);

  const normals = new Float32Array(norm1.length + norm2.length);
  normals.set(norm1, 0);
  normals.set(norm2, norm1.length);

  const vOffset = pos1.length / 3;
  const indices = new Uint16Array(idx1.length + idx2.length);
  indices.set(idx1, 0);
  for (let i = 0; i < idx2.length; i++) indices[idx1.length + i] = idx2[i] + vOffset;

  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geo.setAttribute("uv", new THREE.BufferAttribute(uvs, 2));
  geo.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  geo.setIndex(new THREE.BufferAttribute(indices, 1));
  g1.dispose();
  g2.dispose();
  return geo;
}

// ---------------------------------------------------------------------------
// 2. LivingWorldLayer — Instanced Props, Town Sprawls, Citizens, Herds, VFX
// ---------------------------------------------------------------------------
export class LivingWorldLayer {
  constructor(stage) {
    this.stage = stage;
    this.envGroup = new THREE.Group();
    this.townGroup = new THREE.Group();
    this.citizenGroup = new THREE.Group();
    this.herdGroup = new THREE.Group();
    this.vfxGroup = new THREE.Group();
    this.haloGroup = new THREE.Group();
    this.damGroup = new THREE.Group();

    stage.scene.add(
      this.envGroup,
      this.townGroup,
      this.citizenGroup,
      this.herdGroup,
      this.vfxGroup,
      this.haloGroup,
      this.damGroup
    );

    this.envBuiltSig = "";
    this.townBuiltSig = "";
    this.damBuiltSig = "";
    this.damSpillways = [];          // { spillway, foamApron, phase }

    // Animated particle & actor registries
    this.smokeEmitters = [];     // { wx, wy, wz, kind: 'smoke'|'ember'|'spore'|'effluent', rate, acc }
    this.particles = [];         // { sprite, vx, vy, vz, age, life, baseScale }
    this.citizenSprites = new Map(); // id -> { sprite, curPos, targetPos, phase, homePos, workPos }
    this.herdAnimals = new Map();    // key -> { sprite, anchorX, anchorZ, curX, curZ, targetX, targetZ, phase, timer }
    this.scoutRings = new Map();     // scoutId -> { ring, curX, curY, curZ }
    this.thinkingHalos = new Map();  // actorId -> { outerRing, innerRing, wx, wy, wz, active }
    this.stallBadges = [];           // { sprite, baseY, phase }
    this.glowSprites = [];           // { sprite, baseOpacity, baseScale, phase }
    this.animatedWorkplaces = [];    // { sprite, frames: [tex0, tex1], offset, lastFrame }
    this.swayingFoliage = [];        // { mesh, kind, items: [{ wx, wy, wz, sc, c, s, phase }] }
    this.dayGlowFactor = 0.25;       // 0.12 midday -> 0.85 twilight/dusk

    // World-space floating diegetic action popups (DOM projected)
    this.actionPopups = [];          // { id, tx, ty, wx, wy, wz, icon, label, tone, createdMs, durationMs, el }
    this.popupSeq = 1;
    this.prevWorkplaceProduced = new Map(); // wpId -> total_produced
    this.lastAmbientPopMs = 0;

    // Shared crossed-quad geometries
    this.propGeo = createCrossedQuadGeometry(1.5, 1.85);
    this.tallPropGeo = createCrossedQuadGeometry(1.8, 2.5);
    this.lowPropGeo = createCrossedQuadGeometry(1.4, 1.15);

    // Phase 3: Visible seasonal rain streaks (SporeRains) & drifting snowflakes (StaticCold) in vfxGroup
    this._setupSeasonWeatherDrama();
  }

  _setupSeasonWeatherDrama() {
    // 1. Slanted falling rain streaks for SporeRains (1 draw call, wrapped around camera target)
    const rainCount = 160;
    const rainPos = new Float32Array(rainCount * 6);
    this.rainData = [];
    for (let i = 0; i < rainCount; i++) {
      this.rainData.push({
        rx: (Math.random() - 0.5) * 86,
        ry: Math.random() * 28,
        rz: (Math.random() - 0.5) * 86,
        speed: 17 + Math.random() * 8,
        len: 0.95 + Math.random() * 0.65,
      });
    }
    const rainGeo = new THREE.BufferGeometry();
    rainGeo.setAttribute("position", new THREE.BufferAttribute(rainPos, 3));
    const rainMat = new THREE.LineBasicMaterial({
      color: 0xa6eee2,
      transparent: true,
      opacity: 0.44,
      depthWrite: false,
    });
    this.rainLines = new THREE.LineSegments(rainGeo, rainMat);
    this.rainLines.frustumCulled = false;
    this.rainLines.visible = false;
    this.vfxGroup.add(this.rainLines);

    // 2. Soft drifting snowflakes for StaticCold (1 draw call, wrapped around camera target)
    const snowCount = 160;
    const snowPos = new Float32Array(snowCount * 3);
    this.snowData = [];
    for (let i = 0; i < snowCount; i++) {
      this.snowData.push({
        rx: (Math.random() - 0.5) * 86,
        ry: Math.random() * 26,
        rz: (Math.random() - 0.5) * 86,
        speed: 2.2 + Math.random() * 1.8,
        phase: Math.random() * Math.PI * 2,
        drift: 1.1 + Math.random() * 1.2,
      });
    }
    const snowGeo = new THREE.BufferGeometry();
    snowGeo.setAttribute("position", new THREE.BufferAttribute(snowPos, 3));
    const snowMat = new THREE.PointsMaterial({
      color: 0xe6f5ff,
      map: getSnowflakeTexture(),
      size: 0.72,
      transparent: true,
      opacity: 0.76,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
    });
    this.snowPoints = new THREE.Points(snowGeo, snowMat);
    this.snowPoints.frustumCulled = false;
    this.snowPoints.visible = false;
    this.vfxGroup.add(this.snowPoints);
  }

  _clearGroup(group) {
    while (group.children.length > 0) {
      const child = group.children[group.children.length - 1];
      group.remove(child);
      if (child.children && child.children.length > 0) {
        this._clearGroup(child);
      }
      if (child.geometry && child.geometry !== this.propGeo && child.geometry !== this.tallPropGeo && child.geometry !== this.lowPropGeo) {
        child.geometry.dispose();
      }
      if (child.material) {
        if (Array.isArray(child.material)) child.material.forEach((m) => m.dispose());
        else child.material.dispose();
      }
    }
  }

  // -------------------------------------------------------------------------
  // A. Instanced HD-2D Biome Props (Forests, Grain, Reeds, Crags, Ruins)
  // -------------------------------------------------------------------------
  rebuildEnvironmentProps(ov) {
    if (!ov || !Array.isArray(ov.biome) || !ov.grid_w || !ov.grid_h) return;
    const sig = `${ov.grid_w}x${ov.grid_h}:${ov.biome[0]}:${ov.biome[ov.biome.length - 1]}:${(ov.settlements || []).length}`;
    if (sig === this.envBuiltSig) return;
    this.envBuiltSig = sig;

    this._clearGroup(this.envGroup);
    this.swayingFoliage = [];

    const settlements = ov.settlements || [];
    const seams = ov.seams || [];
    const gw = ov.grid_w;
    const gh = ov.grid_h;
    const ww = ov.width || 256;
    const wh = ov.height || 256;

    const buckets = {
      pine: [],
      broadleaf: [],
      grain: [],
      reed: [],
      crag: [],
      alkali: [],
      ruin_pillar: [],
      salt_crust: [],
      marsh: [],
    };

    const nearSettlement = (tx, ty) => {
      let minD = 9999;
      for (const s of settlements) {
        const d = Math.hypot(tx - s.x, ty - s.y);
        if (d < minD) minD = d;
      }
      return minD;
    };

    const nearSeam = (tx, ty) => {
      for (const sm of seams) {
        if (Math.hypot(tx - sm.x, ty - sm.y) < 4.5) return true;
      }
      return false;
    };

    // Sweep 64x64 overview grid, spawning clustered natural props on dry land
    for (let gy = 1; gy < gh - 1; gy++) {
      for (let gx = 1; gx < gw - 1; gx++) {
        const idx = gy * gw + gx;
        const b = ov.biome[idx];
        if (b === 0) continue; // Skip open rivers

        const txBase = ((gx + 0.5) / gw) * ww;
        const tyBase = ((gy + 0.5) / gh) * wh;
        const distSet = nearSettlement(txBase, tyBase);
        if (distSet < 4.2 || nearSeam(txBase, tyBase)) continue;

        const r0 = hash2(gx, gy, 11);
        const r1 = hash2(gx, gy, 29);
        const r2 = hash2(gx, gy, 53);
        const tx = txBase + (r1 - 0.5) * 3.4;
        const ty = tyBase + (r2 - 0.5) * 3.4;
        const elev = (ov.elevation?.[idx] ?? 96) / 255;

        // Check if adjacent to a river tile for lush riverside reeds
        const adjRiver =
          ov.biome[idx - 1] === 0 ||
          ov.biome[idx + 1] === 0 ||
          ov.biome[idx - gw] === 0 ||
          ov.biome[idx + gw] === 0;

        if (distSet >= 4.2 && distSet < 13.5 && (b === 1 || b === 3 || b === 2)) {
          // Terraced golden farmlands & reeds surrounding settlements!
          if (r0 < 0.62) buckets.grain.push([tx, ty, 0.85 + r1 * 0.45, r2 * Math.PI]);
          else if (r0 < 0.80) buckets.broadleaf.push([tx, ty, 0.78 + r1 * 0.4, r2 * Math.PI]);
          continue;
        }

        if (adjRiver && r0 < 0.55) {
          buckets.reed.push([tx, ty, 0.9 + r1 * 0.4, r2 * Math.PI]);
          continue;
        }

        if (b === 2) {
          // Hardwood & pine forests — lush double clusters
          if (r0 < 0.56) {
            buckets.pine.push([tx, ty, 0.95 + r1 * 0.55, r2 * Math.PI]);
            if (r1 < 0.48) {
              buckets.broadleaf.push([tx + (r2 - 0.5) * 2.2, ty + (r0 - 0.5) * 2.2, 0.8 + r0 * 0.45, r1 * Math.PI]);
            }
          }
        } else if (b === 1) {
          // Alluvial plains — scattered groves & golden grass/reeds
          if (r0 < 0.17) buckets.broadleaf.push([tx, ty, 0.85 + r1 * 0.4, r2 * Math.PI]);
          else if (r0 < 0.30) buckets.grain.push([tx, ty, 0.78 + r1 * 0.35, r2 * Math.PI]);
          else if (r0 < 0.36) buckets.reed.push([tx, ty, 0.82 + r1 * 0.3, r2 * Math.PI]);
        } else if (b === 3) {
          // Grassland pasture — warm tufts & occasional trees
          if (r0 < 0.14) buckets.grain.push([tx, ty, 0.72 + r1 * 0.35, r2 * Math.PI]);
          else if (r0 < 0.22) buckets.broadleaf.push([tx, ty, 0.82 + r1 * 0.38, r2 * Math.PI]);
        } else if (b === 4) {
          // Ironspine highlands — granite boulders & mountain pines on lower slopes
          if (elev < 0.68 && r0 < 0.22) {
            buckets.pine.push([tx, ty, 0.82 + r1 * 0.35, r2 * Math.PI]);
          } else if (r0 < 0.26) {
            buckets.crag.push([tx, ty, 0.85 + r1 * 0.65, r2 * Math.PI]);
          }
        } else if (b === 5) {
          // Arid salt/oil basin — alkali spires & salt crust patches
          if (r0 < 0.16) buckets.alkali.push([tx, ty, 0.82 + r1 * 0.5, r2 * Math.PI]);
          else if (r0 < 0.28) buckets.salt_crust.push([tx, ty, 0.95 + r1 * 0.45, r2 * Math.PI]);
        } else if (b === 6) {
          // Coastal marsh — cattails & reeds
          if (r0 < 0.34) buckets.marsh.push([tx, ty, 0.88 + r1 * 0.4, r2 * Math.PI]);
        } else if (b === 7) {
          // Ancient ruin field — broken precursor monoliths
          if (r0 < 0.28) buckets.ruin_pillar.push([tx, ty, 0.9 + r1 * 0.55, r2 * Math.PI]);
        }
      }
    }

    const caps = {
      pine: 340,
      broadleaf: 240,
      grain: 320,
      reed: 190,
      crag: 180,
      alkali: 120,
      ruin_pillar: 90,
      salt_crust: 110,
      marsh: 120,
    };

    const dummy = new THREE.Object3D();
    for (const [kind, items] of Object.entries(buckets)) {
      const list = items.slice(0, caps[kind] || 150);
      if (list.length === 0) continue;

      const tex = getPropTexture(kind);
      const mat = new THREE.MeshStandardMaterial({
        map: tex,
        alphaTest: 0.42,
        transparent: false,
        side: THREE.DoubleSide,
        roughness: 0.88,
        metalness: 0.04,
      });
      const geo =
        kind === "pine" || kind === "broadleaf" || kind === "ruin_pillar"
          ? this.tallPropGeo
          : kind === "grain" || kind === "salt_crust"
          ? this.lowPropGeo
          : this.propGeo;

      const mesh = new THREE.InstancedMesh(geo, mat, list.length);
      mesh.castShadow = kind === "pine" || kind === "broadleaf" || kind === "crag" || kind === "ruin_pillar";
      mesh.receiveShadow = true;

      const swayItems = kind === "grain" || kind === "reed" ? [] : null;
      for (let i = 0; i < list.length; i++) {
        const [tx, ty, sc, rotY] = list[i];
        const [wx, wz] = this.stage.tileToWorld(tx, ty);
        const wy = Math.max(WATER_LEVEL + 0.08, this.stage.sampleHeight(tx, ty)) - 0.08;
        dummy.position.set(wx, wy, wz);
        dummy.rotation.set(0, rotY, 0);
        dummy.scale.set(sc, sc, sc);
        dummy.updateMatrix();
        mesh.setMatrixAt(i, dummy.matrix);
        if (swayItems) {
          swayItems.push({
            wx,
            wy,
            wz,
            sc,
            c: Math.cos(rotY) * sc,
            s: Math.sin(rotY) * sc,
            phase: hash2(Math.round(tx * 10), Math.round(ty * 10), 73) * Math.PI * 2,
          });
        }
      }
      mesh.instanceMatrix.needsUpdate = true;
      this.envGroup.add(mesh);
      if (swayItems && swayItems.length > 0) {
        this.swayingFoliage.push({ mesh, kind, items: swayItems });
      }
    }
  }

  // -------------------------------------------------------------------------
  // B. Organic Multi-Building Town Sprawls + Smoke/Spore/Effluent Emitters
  // -------------------------------------------------------------------------
  rebuildTownSprawls(ov, townDetailsMap, economy, world, getHeraldryFn, normIdFn) {
    if (!ov) return;
    const seasonKey = this.stage.currentSeasonKey || "dry";
    const litWindows = seasonKey === "static_cold" || seasonKey === "alkali_wind";

    // Build signature so we only rebuild when workplaces/season/settlements change
    const wpTotal = Array.from(townDetailsMap.values()).reduce((acc, t) => acc + (t?.workplaces?.length || 0), 0);
    const sig = `${(ov.settlements || []).length}:${wpTotal}:${litWindows ? 1 : 0}:${(ov.water_grievances || []).length}`;
    if (sig === this.townBuiltSig) return;
    this.townBuiltSig = sig;

    this._clearGroup(this.townGroup);
    this.smokeEmitters = [];
    this.stallBadges = [];
    this.glowSprites = [];
    this.animatedWorkplaces = [];

    // Index stalled/striking workplaces from economy.workplaces_summary
    const wpStatusById = new Map();
    for (const wps of economy?.workplaces_summary || []) {
      wpStatusById.set(String(wps.id), wps);
    }

    const apronTex = getTownApronTexture();

    for (const s of ov.settlements || []) {
      const rid = normIdFn(s.region_id);
      const isAbandoned = Boolean(s.abandoned === true || (s.pop_total === 0 && !s.controller_actor));
      const her = getHeraldryFn(s.controller_actor, null, s.controller_name);
      const [cx, cz] = this.stage.tileToWorld(s.x, s.y);
      const cy = Math.max(WATER_LEVEL + 0.18, this.stage.sampleHeight(s.x, s.y));

      // 1. Ground cobbled plaza + farmland halo disc + warm twilight hearth glow
      if (!isAbandoned) {
        const apronRadius = clamp(3.6 + Math.sqrt(s.pop_total || 100) * 0.16, 4.2, 8.2);
        const discGeo = new THREE.PlaneGeometry(apronRadius * 2, apronRadius * 2, 1, 1);
        discGeo.rotateX(-Math.PI / 2);
        const discMat = new THREE.MeshBasicMaterial({
          map: apronTex,
          transparent: true,
          opacity: 0.78,
          depthWrite: false,
        });
        const disc = new THREE.Mesh(discGeo, discMat);
        disc.position.set(cx, cy + 0.08, cz);
        this.townGroup.add(disc);

        // Warm twilight lantern/hearth halo (blooms dramatically at Dusk & Twilight!)
        const glowMat = new THREE.SpriteMaterial({
          map: getWarmGlowTexture("255, 198, 96"),
          transparent: true,
          opacity: 0.22,
          blending: THREE.AdditiveBlending,
          depthWrite: false,
        });
        const glowSp = new THREE.Sprite(glowMat);
        const gScale = clamp(4.8 + Math.sqrt(s.pop_total || 100) * 0.22, 5.5, 9.5);
        glowSp.scale.set(gScale, gScale, 1);
        glowSp.position.set(cx, cy + 1.4, cz);
        this.townGroup.add(glowSp);
        this.glowSprites.push({ sprite: glowSp, baseOpacity: 0.62, baseScale: gScale, phase: hash2(s.x, s.y, 88) * Math.PI * 2 });
      }

      const town = townDetailsMap.get(rid);
      const usedSpots = [[s.x, s.y]];

      const findCleanSpot = (prefX, prefY, minDist = 1.8) => {
        let tx = prefX;
        let ty = prefY;
        const ok = (x, y) => {
          if (this.stage.sampleBiome(x, y) === 0) return false;
          for (const [ux, uy] of usedSpots) {
            if (Math.hypot(x - ux, y - uy) < minDist) return false;
          }
          return true;
        };
        if (ok(tx, ty)) {
          usedSpots.push([tx, ty]);
          return [tx, ty];
        }
        // Spiral outward slightly around settlement anchor
        for (let ring = 1; ring <= 8; ring++) {
          const steps = 6 + ring * 2;
          for (let k = 0; k < steps; k++) {
            const ang = (k / steps) * Math.PI * 2 + ring * 0.55;
            const rad = 2.6 + ring * 1.45;
            const cx2 = clamp(s.x + Math.cos(ang) * rad, 4, 251);
            const cy2 = clamp(s.y + Math.sin(ang) * rad, 4, 251);
            if (ok(cx2, cy2)) {
              usedSpots.push([cx2, cy2]);
              return [cx2, cy2];
            }
          }
        }
        usedSpots.push([tx, ty]);
        return [tx, ty];
      };

      // 2. Real Workplaces from /v1/spectator/town (clustered organically around settlement anchor!)
      const workplaces = (town?.workplaces || []).slice(0, 14);
      for (let wi = 0; wi < workplaces.length; wi++) {
        const wp = workplaces[wi];
        // Blend exact workplace coords softly around the settlement so buildings form a natural village cluster
        const rawDx = (wp.x ?? s.x) - s.x;
        const rawDy = (wp.y ?? s.y) - s.y;
        const rawDist = Math.hypot(rawDx, rawDy);
        const prefAng = rawDist > 0.5 ? Math.atan2(rawDy, rawDx) : (wi / Math.max(1, workplaces.length)) * Math.PI * 2 + 0.4;
        const prefRad = clamp(rawDist > 0.5 ? rawDist * 0.65 + 2.2 : 3.2 + (wi % 3) * 1.6, 2.5, 8.2);
        const [bx, by] = findCleanSpot(s.x + Math.cos(prefAng) * prefRad, s.y + Math.sin(prefAng) * prefRad, 1.85);
        const [wx, wz] = this.stage.tileToWorld(bx, by);
        const wy = Math.max(WATER_LEVEL + 0.2, this.stage.sampleHeight(bx, by));
        const kindStr = String(wp.kind || wp.kind_label || "workshop").toLowerCase();

        const isAnimWp =
          kindStr.includes("watermill") ||
          kindStr.includes("pump") ||
          kindStr.includes("sluice") ||
          kindStr.includes("foundry") ||
          kindStr.includes("kiln") ||
          kindStr.includes("smelt") ||
          kindStr.includes("dynamo") ||
          kindStr.includes("boiler") ||
          kindStr.includes("power");
        const tex = getWorkplaceTexture(kindStr, her.primary, litWindows, 0);
        const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
        const sp = new THREE.Sprite(mat);
        const sc = kindStr.includes("foundry") || kindStr.includes("dynamo") || kindStr.includes("scribe") ? 2.05 : 1.78;
        sp.scale.set(sc, sc, 1);
        sp.position.set(wx, wy + sc * 0.44, wz);
        this.townGroup.add(sp);

        if (isAnimWp) {
          const texAlt = getWorkplaceTexture(kindStr, her.primary, litWindows, 1);
          this.animatedWorkplaces.push({
            sprite: sp,
            frames: [tex, texAlt],
            offset: wi & 1,
            lastFrame: 0,
          });
        }

        // Chimney smoke emitters & twilight forge/dynamo glows!
        if (
          kindStr.includes("bakery") ||
          kindStr.includes("foundry") ||
          kindStr.includes("kiln") ||
          kindStr.includes("boiler")
        ) {
          this.smokeEmitters.push({
            wx: wx + sc * 0.16,
            wy: wy + sc * 0.86,
            wz,
            kind: "smoke",
            rate: kindStr.includes("foundry") ? 0.6 : 0.95,
            acc: Math.random(),
          });
        }
        if (kindStr.includes("foundry") || kindStr.includes("kiln") || kindStr.includes("dynamo")) {
          const isElec = kindStr.includes("dynamo");
          const gMat = new THREE.SpriteMaterial({
            map: getWarmGlowTexture(isElec ? "108, 250, 255" : "255, 132, 48"),
            transparent: true,
            opacity: 0.25,
            blending: THREE.AdditiveBlending,
            depthWrite: false,
          });
          const gSp = new THREE.Sprite(gMat);
          const gSc = isElec ? 3.2 : 2.8;
          gSp.scale.set(gSc, gSc, 1);
          gSp.position.set(wx, wy + sc * 0.52, wz);
          this.townGroup.add(gSp);
          this.glowSprites.push({ sprite: gSp, baseOpacity: isElec ? 0.8 : 0.72, baseScale: gSc, phase: Math.random() * Math.PI * 2 });
        }

        // Sleek subtle stall / strike indicator floating cleanly above roof (never covering facades!)
        const stInfo = wpStatusById.get(String(wp.id));
        if (stInfo && (stInfo.striking || stInfo.stall_reason)) {
          const warnTex = getCachedTex(stInfo.striking ? "badge:strike2" : "badge:stall2", 12, (ctx) => {
            px(ctx, 2, 2, 8, 8, stInfo.striking ? "#ef4444" : "#f59e0b");
            px(ctx, 3, 3, 6, 6, "#161b24");
            px(ctx, 5, 4, 2, 3, stInfo.striking ? "#fca5a5" : "#fde047");
            px(ctx, 5, 8, 2, 1, stInfo.striking ? "#fca5a5" : "#fde047");
          });
          const wMat = new THREE.SpriteMaterial({ map: warnTex, transparent: true, depthWrite: false });
          const wSp = new THREE.Sprite(wMat);
          wSp.scale.set(0.48, 0.48, 1);
          const baseY = wy + sc * 1.04;
          wSp.position.set(wx, baseY, wz);
          this.townGroup.add(wSp);
          this.stallBadges.push({ sprite: wSp, baseY, phase: Math.random() * Math.PI * 2 });
        }
      }

      // 3. Organic Residential Cottage & Market Stall Ring scaled to real pop_total
      if (!isAbandoned) {
        const cottageCount = clamp(Math.round((s.pop_total || 80) / 26), 5, 12);
        const variants = ["cottage", "cottage_terra", "cottage_thatch", "market"];
        for (let c = 0; c < cottageCount; c++) {
          const ang = (c / cottageCount) * Math.PI * 2 + hash2(s.x, s.y, c) * 0.75;
          const dist = 2.9 + (c % 3) * 1.75 + hash2(c, s.y, 19) * 0.9;
          const [bx, by] = findCleanSpot(s.x + Math.cos(ang) * dist, s.y + Math.sin(ang) * dist, 1.55);
          const [wx, wz] = this.stage.tileToWorld(bx, by);
          const wy = Math.max(WATER_LEVEL + 0.18, this.stage.sampleHeight(bx, by));

          const variant = c === 0 ? "market" : variants[c % 3];
          const tex = getWorkplaceTexture(variant, her.primary, litWindows);
          const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
          const sp = new THREE.Sprite(mat);
          const sc = (variant === "market" ? 1.52 : 1.32) + hash2(c, s.x, 7) * 0.28;
          sp.scale.set(sc, sc, 1);
          sp.position.set(wx, wy + sc * 0.44, wz);
          this.townGroup.add(sp);

          if (litWindows && c % 3 === 0 && variant !== "market") {
            this.smokeEmitters.push({
              wx: wx + 0.2,
              wy: wy + sc * 0.82,
              wz,
              kind: "smoke",
              rate: 1.5,
              acc: Math.random(),
            });
          }
        }
      }

      // 4. Active Contagion Spore Wisps over infected towns
      const sickCount = town?.summary?.sick_count || 0;
      if (sickCount > 0) {
        this.smokeEmitters.push({
          wx: cx,
          wy: cy + 1.2,
          wz: cz,
          kind: "spore",
          rate: clamp(1.2 - sickCount * 0.02, 0.35, 1.1),
          acc: 0,
        });
      }

      // 5. Downstream River Effluent Plume when industrial runoff is present
      const rivMet = ov.region_river_metrics?.[rid] || ov.region_river_metrics?.[`e${rid}`];
      if (rivMet && Number(rivMet.effluent || 0) > 0.04) {
        this.smokeEmitters.push({
          wx: cx,
          wy: WATER_LEVEL + 0.28,
          wz: cz,
          kind: "effluent",
          rate: 0.55,
          acc: 0,
        });
      }
    }
  }

  // -------------------------------------------------------------------------
  // B2. Phase 4: 3D River Sluice Dams with Foamy Cyan-White Spillways
  // -------------------------------------------------------------------------
  rebuildRiverDams(ov, world, normIdFn) {
    const dams = Array.isArray(world?.river_dams)
      ? world.river_dams
      : Array.isArray(ov?.river_dams)
      ? ov.river_dams
      : [];

    const sig = dams
      .map((d) => `${d?.region_id ?? ""}:${d?.x ?? ""},${d?.y ?? ""}:${d?.breached ? 1 : 0}:${d?.integrity ?? ""}:${d?.active === false ? 0 : 1}`)
      .join("|");
    if (sig === this.damBuiltSig) return;
    this.damBuiltSig = sig;

    this._clearGroup(this.damGroup);
    this.damSpillways = [];
    if (!ov || dams.length === 0) return;

    const settlements = ov.settlements || [];
    const gw = ov.grid_w || 64;
    const gh = ov.grid_h || 64;
    const ww = ov.width || 256;
    const wh = ov.height || 256;
    const biomeGrid = Array.isArray(ov.biome) ? ov.biome : [];

    // Locate the nearest river edge tile to a given tile coordinate
    const findRiverEdgeNear = (tx, ty) => {
      if (!biomeGrid.length) return { x: tx, y: ty, rotY: 0 };
      const sgx = clamp(Math.floor((tx / ww) * gw), 1, gw - 2);
      const sgy = clamp(Math.floor((ty / wh) * gh), 1, gh - 2);
      let bestGx = sgx;
      let bestGy = sgy;
      let bestDist2 = Infinity;
      const searchR = 10;
      for (let gy = Math.max(1, sgy - searchR); gy <= Math.min(gh - 2, sgy + searchR); gy++) {
        for (let gx = Math.max(1, sgx - searchR); gx <= Math.min(gw - 2, sgx + searchR); gx++) {
          if (biomeGrid[gy * gw + gx] !== 0) continue;
          const d2 = (gx - sgx) * (gx - sgx) + (gy - sgy) * (gy - sgy);
          if (d2 < bestDist2) {
            bestDist2 = d2;
            bestGx = gx;
            bestGy = gy;
          }
        }
      }
      if (!Number.isFinite(bestDist2)) {
        return { x: tx + 2.2, y: ty + 2.2, rotY: Math.PI * 0.25 };
      }
      // Estimate river axis from neighboring river tiles so the dam bar spans perpendicular
      let rx = 0;
      let ry = 0;
      const dirs = [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
        [1, 1],
        [-1, -1],
        [1, -1],
        [-1, 1],
      ];
      for (const [dx, dy] of dirs) {
        const nx = bestGx + dx;
        const ny = bestGy + dy;
        if (nx >= 0 && nx < gw && ny >= 0 && ny < gh && biomeGrid[ny * gw + nx] === 0) {
          rx += Math.abs(dx);
          ry += Math.abs(dy);
        }
      }
      const rotY = rx >= ry ? Math.PI * 0.5 : 0;
      return {
        x: ((bestGx + 0.5) / gw) * ww,
        y: ((bestGy + 0.5) / gh) * wh,
        rotY,
      };
    };

    const foamTex = getSpillwayFoamTexture();

    for (let i = 0; i < dams.length; i++) {
      const d = dams[i];
      if (!d) continue;
      const rid = normIdFn(d.region_id);
      const sett = settlements.find((s) => normIdFn(s.region_id) === rid);
      const baseTx = d.x != null ? Number(d.x) : sett ? Number(sett.x) : 128;
      const baseTy = d.y != null ? Number(d.y) : sett ? Number(sett.y) : 128;
      const loc = d.x != null && d.y != null
        ? { x: baseTx, y: baseTy, rotY: hash2(Math.round(baseTx), Math.round(baseTy), 41) * Math.PI }
        : findRiverEdgeNear(baseTx, baseTy);

      const [wx, wz] = this.stage.tileToWorld(loc.x, loc.y);
      const isBreached = Boolean(d.breached || (d.integrity != null && Number(d.integrity) <= 0.05));
      const isOpen = d.active === false;

      const damNode = new THREE.Group();
      damNode.position.set(wx, WATER_LEVEL, wz);
      damNode.rotation.y = loc.rotY;

      // 1. Stone masonry dam wall bar
      const stoneMat = new THREE.MeshStandardMaterial({
        color: isBreached ? 0x625e59 : 0x878e96,
        roughness: 0.9,
        metalness: 0.08,
      });
      const wallGeo = new THREE.BoxGeometry(isBreached ? 2.4 : 3.4, 0.85, 0.72);
      const wall = new THREE.Mesh(wallGeo, stoneMat);
      wall.position.set(0, 0.32, 0);
      wall.castShadow = true;
      wall.receiveShadow = true;
      damNode.add(wall);

      // 2. Flanking masonry abutment piers
      const pierGeo = new THREE.BoxGeometry(0.68, 1.08, 0.96);
      const pierL = new THREE.Mesh(pierGeo, stoneMat.clone());
      pierL.position.set(-1.55, 0.42, 0);
      pierL.castShadow = true;
      const pierR = new THREE.Mesh(pierGeo, stoneMat.clone());
      pierR.position.set(1.55, 0.42, 0);
      pierR.castShadow = true;
      damNode.add(pierL, pierR);

      // 3. Dark timber sluice gate crossbeam + central wooden winch housing
      const timberMat = new THREE.MeshStandardMaterial({
        color: 0x6b4423,
        roughness: 0.88,
        metalness: 0.05,
      });
      const beamGeo = new THREE.BoxGeometry(3.2, 0.22, 0.34);
      const beam = new THREE.Mesh(beamGeo, timberMat);
      beam.position.set(0, 0.84, 0);
      beam.castShadow = true;
      damNode.add(beam);

      const gateGeo = new THREE.BoxGeometry(0.95, 0.62, 0.24);
      const gate = new THREE.Mesh(gateGeo, timberMat.clone());
      gate.position.set(0, isOpen ? 0.62 : 0.42, 0.28);
      damNode.add(gate);

      // 4. Foamy cyan-white water spillway cascade + swirling plunge foam apron
      const spillMat = new THREE.MeshBasicMaterial({
        map: foamTex,
        color: isBreached ? 0xa5f3fc : 0xd8fdff,
        transparent: true,
        opacity: isBreached ? 0.75 : 0.92,
        side: THREE.DoubleSide,
        depthWrite: false,
      });
      const spillGeo = new THREE.PlaneGeometry(1.55, 1.05);
      const spillway = new THREE.Mesh(spillGeo, spillMat);
      spillway.position.set(0, 0.36, 0.56);
      spillway.rotation.x = -0.58;
      damNode.add(spillway);

      const apronMat = new THREE.MeshBasicMaterial({
        map: foamTex,
        color: 0xe0fbff,
        transparent: true,
        opacity: 0.78,
        depthWrite: false,
      });
      const apronGeo = new THREE.PlaneGeometry(2.15, 1.15);
      apronGeo.rotateX(-Math.PI / 2);
      const foamApron = new THREE.Mesh(apronGeo, apronMat);
      foamApron.position.set(0, 0.06, 1.18);
      damNode.add(foamApron);

      this.damGroup.add(damNode);
      this.damSpillways.push({ spillway, foamApron, phase: i * 1.37 });
    }
  }

  // -------------------------------------------------------------------------
  // C. Living Citizens, Multi-Animal Herds, Scout Rings, AI Thinking Halos
  // -------------------------------------------------------------------------
  syncLivingActors(ov, townDetailsMap, world, getHeraldryFn, normIdFn) {
    if (!ov) return;

    // 1. Live Walking Citizens from cached /v1/spectator/town details
    const activeCitKeys = new Set();
    for (const s of ov.settlements || []) {
      const rid = normIdFn(s.region_id);
      const town = townDetailsMap.get(rid);
      if (!town || !Array.isArray(town.people)) continue;

      // Sample up to 34 diverse active citizens per town so streets feel genuinely bustling
      const people = town.people;
      const stride = Math.max(1, Math.floor(people.length / 34));
      let added = 0;
      for (let i = 0; i < people.length && added < 34; i += stride) {
        const p = people[i];
        const key = `c:${rid}:${p.id}`;
        activeCitKeys.add(key);
        added++;

        const tx = clamp(Number(p.world_x ?? s.x), 2, 254);
        const ty = clamp(Number(p.world_y ?? s.y), 2, 254);
        const [wx, wz] = this.stage.tileToWorld(tx, ty);
        const wy = Math.max(WATER_LEVEL + 0.16, this.stage.sampleHeight(tx, ty)) + 0.42;

        // Compute patrol endpoints between real home_wx/home_wy and work_x/work_y so citizens visibly commute even between ticks!
        const hx = Number(p.home_wx ?? s.x);
        const hy = Number(p.home_wy ?? s.y);
        const wkx = Number(p.work_x ?? s.x + (hash2(p.id, 1) - 0.5) * 9);
        const wky = Number(p.work_y ?? s.y + (hash2(p.id, 2) - 0.5) * 9);
        const [hwx, hwz] = this.stage.tileToWorld(hx, hy);
        const [wwx, wwz] = this.stage.tileToWorld(wkx, wky);

        let entry = this.citizenSprites.get(key);
        if (!entry) {
          const col = getVocationColor(p.role || p.emergent_title);
          const carryCol = getCarryColor(p.carrying);
          const tex = getCitizenDotTexture(col, carryCol);
          const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
          const sprite = new THREE.Sprite(mat);
          sprite.scale.set(0.78, 0.78, 1);
          sprite.position.set(wx, wy, wz);
          this.citizenGroup.add(sprite);
          entry = {
            sprite,
            curPos: new THREE.Vector3(wx, wy, wz),
            targetPos: new THREE.Vector3(wx, wy, wz),
            homeXZ: [hwx, hwz],
            workXZ: [wwx, wwz],
            phase: hash2(p.id, 99) * Math.PI * 2,
            speed: 0.25 + hash2(p.id, 37) * 0.35,
            carryStr: String(p.carrying || "none"),
            roleStr: String(p.role || ""),
          };
          this.citizenSprites.set(key, entry);
        } else {
          entry.targetPos.set(wx, wy, wz);
          entry.homeXZ = [hwx, hwz];
          entry.workXZ = [wwx, wwz];
          const nextCarry = String(p.carrying || "none");
          if (nextCarry !== entry.carryStr) {
            entry.carryStr = nextCarry;
            const col = getVocationColor(p.role || p.emergent_title);
            entry.sprite.material.map = getCitizenDotTexture(col, getCarryColor(nextCarry));
            entry.sprite.material.needsUpdate = true;
          }
        }
      }
    }
    for (const [key, entry] of this.citizenSprites.entries()) {
      if (!activeCitKeys.has(key)) {
        this.citizenGroup.remove(entry.sprite);
        entry.sprite.material.dispose();
        this.citizenSprites.delete(key);
      }
    }

    // 2. Multi-Animal Grazing Herds (3-4 animated pixel critters per herd!)
    const activeHerdKeys = new Set();
    for (const h of (ov.herds || []).slice(0, 22)) {
      const members = clamp(Math.round((h.count || 12) / 8), 2, 4);
      const dom = h.domesticated_by != null;
      const [ax, az] = this.stage.tileToWorld(h.x, h.y);

      for (let m = 0; m < members; m++) {
        const key = `ha:${h.id}:${m}`;
        activeHerdKeys.add(key);
        let entry = this.herdAnimals.get(key);
        if (!entry) {
          const ang = (m / members) * Math.PI * 2 + hash2(h.id, m) * 1.4;
          const rad = 0.7 + hash2(m, h.id, 5) * 1.6;
          const ix = ax + Math.cos(ang) * rad;
          const iz = az + Math.sin(ang) * rad;
          const [itx, ity] = this.stage.worldToTile(ix, iz);
          const iy = Math.max(WATER_LEVEL + 0.16, this.stage.sampleHeight(itx, ity)) + 0.55;

          const tex = getHerdAnimalTexture(dom);
          const mat = new THREE.SpriteMaterial({ map: tex, transparent: true, depthWrite: false });
          const sprite = new THREE.Sprite(mat);
          sprite.scale.set(1.18, 1.18, 1);
          sprite.position.set(ix, iy, iz);
          this.herdGroup.add(sprite);

          entry = {
            sprite,
            anchorX: ax,
            anchorZ: az,
            curX: ix,
            curZ: iz,
            targetX: ix,
            targetZ: iz,
            phase: Math.random() * Math.PI * 2,
            timer: Math.random() * 4,
          };
          this.herdAnimals.set(key, entry);
        } else {
          entry.anchorX = ax;
          entry.anchorZ = az;
        }
      }
    }
    for (const [key, entry] of this.herdAnimals.entries()) {
      if (!activeHerdKeys.has(key)) {
        this.herdGroup.remove(entry.sprite);
        entry.sprite.material.dispose();
        this.herdAnimals.delete(key);
      }
    }

    // 3. Expanding Scout Lantern Discovery Rings around active Scout Parties
    const activeScouts = new Set();
    for (const sp of ov.scouts || []) {
      const key = String(sp.id);
      activeScouts.add(key);
      const [wx, wz] = this.stage.tileToWorld(sp.x, sp.y);
      const wy = Math.max(WATER_LEVEL + 0.25, this.stage.sampleHeight(sp.x, sp.y)) + 0.22;
      let sr = this.scoutRings.get(key);
      if (!sr) {
        const ringGeo = new THREE.RingGeometry(1.0, 1.32, 24);
        ringGeo.rotateX(-Math.PI / 2);
        const ringMat = new THREE.MeshBasicMaterial({
          color: 0xfde047,
          transparent: true,
          opacity: 0.72,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const ring = new THREE.Mesh(ringGeo, ringMat);
        ring.position.set(wx, wy, wz);
        this.haloGroup.add(ring);
        sr = { ring, targetX: wx, targetY: wy, targetZ: wz, phase: Math.random() * Math.PI * 2 };
        this.scoutRings.set(key, sr);
      } else {
        sr.targetX = wx;
        sr.targetY = wy;
        sr.targetZ = wz;
      }
    }
    for (const [key, sr] of this.scoutRings.entries()) {
      if (!activeScouts.has(key)) {
        this.haloGroup.remove(sr.ring);
        sr.ring.geometry.dispose();
        sr.ring.material.dispose();
        this.scoutRings.delete(key);
      }
    }

    // 4. AI Sovereign Thinking Halos over Capitals when LLM is actively deliberating!
    const activeHaloActors = new Set();
    for (const a of world?.actors || []) {
      const aid = normIdFn(a.id);
      const actState = String(a.activity?.state || "").toLowerCase();
      const isThinking = Boolean(a.active && (actState === "thinking" || actState === "tool"));
      if (!isThinking) continue;

      // Find actor capital settlement
      const cap = (ov.settlements || []).find((s) => normIdFn(s.controller_actor) === aid && !s.abandoned);
      if (!cap) continue;
      activeHaloActors.add(aid);

      const [wx, wz] = this.stage.tileToWorld(cap.x, cap.y);
      const wy = Math.max(WATER_LEVEL + 0.3, this.stage.sampleHeight(cap.x, cap.y)) + 0.28;
      const her = getHeraldryFn(a);

      let hObj = this.thinkingHalos.get(aid);
      if (!hObj) {
        const gOuter = new THREE.RingGeometry(2.6, 3.05, 32);
        gOuter.rotateX(-Math.PI / 2);
        const mOuter = new THREE.MeshBasicMaterial({
          color: new THREE.Color(her.secondary || "#ffd452"),
          transparent: true,
          opacity: 0.85,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const outerRing = new THREE.Mesh(gOuter, mOuter);

        const gInner = new THREE.RingGeometry(1.6, 1.9, 6); // Hexagonal sovereign seal!
        gInner.rotateX(-Math.PI / 2);
        const mInner = new THREE.MeshBasicMaterial({
          color: new THREE.Color(her.primary || "#e09a3e"),
          transparent: true,
          opacity: 0.9,
          side: THREE.DoubleSide,
          depthWrite: false,
        });
        const innerRing = new THREE.Mesh(gInner, mInner);

        outerRing.position.set(wx, wy, wz);
        innerRing.position.set(wx, wy + 0.08, wz);
        this.haloGroup.add(outerRing, innerRing);
        hObj = { outerRing, innerRing, wx, wy, wz };
        this.thinkingHalos.set(aid, hObj);
      } else {
        hObj.outerRing.position.set(wx, wy, wz);
        hObj.innerRing.position.set(wx, wy + 0.08, wz);
      }
    }
    for (const [aid, hObj] of this.thinkingHalos.entries()) {
      if (!activeHaloActors.has(aid)) {
        this.haloGroup.remove(hObj.outerRing, hObj.innerRing);
        hObj.outerRing.geometry.dispose();
        hObj.outerRing.material.dispose();
        hObj.innerRing.geometry.dispose();
        hObj.innerRing.material.dispose();
        this.thinkingHalos.delete(aid);
      }
    }

    // 5. Diff workplace production for real subtle "+Bread" / "+Iron" economy pops!
    const nowMs = performance.now();
    let popsThisCycle = 0;
    const isInitialSeed = this.prevWorkplaceProduced.size === 0;
    for (const s of ov.settlements || []) {
      const rid = normIdFn(s.region_id);
      const town = townDetailsMap.get(rid);
      let seededForTown = 0;
      for (const wp of town?.workplaces || []) {
        const key = String(wp.id);
        const curProd = Number(wp.total_produced || 0);
        const prevProd = this.prevWorkplaceProduced.get(key);
        this.prevWorkplaceProduced.set(key, curProd);
        if (prevProd != null && curProd > prevProd && popsThisCycle < 4 && nowMs - this.lastAmbientPopMs > 1600) {
          const delta = curProd - prevProd;
          const outName = String(wp.output_item || wp.kind_label || "Goods").replace(/_/g, " ");
          this.spawnActionPopup(wp.x ?? s.x, wp.y ?? s.y, "+", `${delta} ${outName}`, "prod", 3800);
          popsThisCycle++;
          this.lastAmbientPopMs = nowMs;
        } else if (isInitialSeed && curProd > 0 && seededForTown < 2 && Number(wp.worker_count || 0) > 0) {
          // On initial page load, gently pulse the top 2 active producers in each town so viewers see live industry right away!
          const outName = String(wp.output_item || wp.kind_label || "Goods").replace(/_/g, " ");
          this.spawnActionPopup(
            (wp.x ?? s.x) + (seededForTown === 0 ? -2.2 : 2.4),
            (wp.y ?? s.y) + (seededForTown === 0 ? 1.8 : -1.6),
            "⚒",
            `${wp.kind_label || outName} (${wp.worker_count})`,
            "prod",
            5200
          );
          seededForTown++;
        }
      }
    }
  }

  // -------------------------------------------------------------------------
  // D. Diegetic World-Space Floating Action Popups (Factorio/Civ Juice!)
  // -------------------------------------------------------------------------
  spawnActionPopup(tx, ty, icon, label, tone = "gold", durationMs = 4200) {
    const layer = document.getElementById("action-popups-layer") || document.getElementById("map-overlay-layer");
    if (!layer || tx == null || ty == null) return;
    if (this.actionPopups.length >= 14) {
      const oldest = this.actionPopups.shift();
      oldest?.el?.remove();
    }

    const [wx, wz] = this.stage.tileToWorld(tx, ty);
    const wy = Math.max(WATER_LEVEL + 0.3, this.stage.sampleHeight(tx, ty)) + 2.4;

    const el = document.createElement("div");
    el.className = `action-pop tone-${tone}`;
    el.innerHTML = `<span class="ap-ico">${icon}</span><span class="ap-lbl">${label}</span>`;
    layer.appendChild(el);

    this.actionPopups.push({
      id: this.popupSeq++,
      tx,
      ty,
      wx: wx + (Math.random() - 0.5) * 1.4,
      wy,
      wz: wz + (Math.random() - 0.5) * 1.4,
      createdMs: performance.now(),
      durationMs,
      el,
    });
  }

  setDayGlow(factor) {
    this.dayGlowFactor = clamp(Number(factor) || 0.15, 0.08, 1.0);
  }

  // -------------------------------------------------------------------------
  // E. 60fps Animation Tick (Smoke, Citizens, Herds, Scout Rings, AI Halos)
  // -------------------------------------------------------------------------
  update(dt, elapsed, nowMs) {
    const seasonKey = this.stage.currentSeasonKey || "dry";

    // 0a. Frame-animated HD-2D workplace sprites (~3.5 Hz: turning waterwheels, crackling forges & dynamos)
    if (this.animatedWorkplaces.length > 0) {
      const animTick = Math.floor(elapsed * 3.5);
      for (const aw of this.animatedWorkplaces) {
        const fIdx = (animTick + aw.offset) & 1;
        if (fIdx !== aw.lastFrame) {
          aw.lastFrame = fIdx;
          aw.sprite.material.map = aw.frames[fIdx];
          aw.sprite.material.needsUpdate = true;
        }
      }
    }

    // 0b. Wind-kissed foliage micro-sway for grain & reeds (root-anchored shear scaled by season)
    if (this.swayingFoliage.length > 0) {
      let speedMult = 1.0;
      let ampMult = 1.0;
      let windBias = 0.005;
      if (seasonKey === "alkali_wind") {
        speedMult = 1.9;
        ampMult = 2.4;
        windBias = 0.048;
      } else if (seasonKey === "spore_rains") {
        speedMult = 1.3;
        ampMult = 1.45;
        windBias = 0.018;
      } else if (seasonKey === "static_cold") {
        speedMult = 0.95;
        ampMult = 0.88;
        windBias = 0.01;
      }
      const wBase = elapsed * 2.2 * speedMult;
      const wCross = elapsed * 1.55 * speedMult;
      for (const grp of this.swayingFoliage) {
        const arr = grp.mesh.instanceMatrix.array;
        const items = grp.items;
        const reedBoost = grp.kind === "reed" ? 1.18 : 1.0;
        const amp = 0.035 * ampMult * reedBoost;
        for (let i = 0; i < items.length; i++) {
          const it = items[i];
          const sx = Math.sin(wBase + it.phase) * amp + windBias;
          const sz = Math.cos(wCross + it.phase * 1.3) * (amp * 0.45) + windBias * 0.35;
          const off = i * 16;
          arr[off + 0] = it.c;
          arr[off + 1] = 0;
          arr[off + 2] = -it.s;
          arr[off + 3] = 0;
          arr[off + 4] = sx * it.sc;
          arr[off + 5] = it.sc;
          arr[off + 6] = sz * it.sc;
          arr[off + 7] = 0;
          arr[off + 8] = it.s;
          arr[off + 9] = 0;
          arr[off + 10] = it.c;
          arr[off + 11] = 0;
          arr[off + 12] = it.wx;
          arr[off + 13] = it.wy;
          arr[off + 14] = it.wz;
          arr[off + 15] = 1;
        }
        grp.mesh.instanceMatrix.needsUpdate = true;
      }
    }

    // 0c. Visible Season Weather Drama: falling rain streaks (SporeRains) & drifting snowflakes (StaticCold)
    const camTarget = this.stage.cam?.target;
    const anchorX = camTarget ? camTarget.x : 0;
    const anchorZ = camTarget ? camTarget.z : 0;
    const isRain = seasonKey === "spore_rains";
    const isSnow = seasonKey === "static_cold";

    if (this.rainLines) {
      this.rainLines.visible = isRain;
      if (isRain) {
        const pos = this.rainLines.geometry.attributes.position.array;
        const list = this.rainData;
        for (let i = 0; i < list.length; i++) {
          const d = list[i];
          d.ry -= d.speed * dt;
          d.rx += d.speed * 0.18 * dt;
          d.rz += d.speed * 0.08 * dt;
          if (d.ry < 0) d.ry += 28;
          if (d.rx > 43) d.rx -= 86;
          if (d.rz > 43) d.rz -= 86;
          const x = anchorX + d.rx;
          const y = WATER_LEVEL + d.ry;
          const z = anchorZ + d.rz;
          const o = i * 6;
          pos[o + 0] = x;
          pos[o + 1] = y;
          pos[o + 2] = z;
          pos[o + 3] = x - d.len * 0.18;
          pos[o + 4] = y + d.len;
          pos[o + 5] = z - d.len * 0.08;
        }
        this.rainLines.geometry.attributes.position.needsUpdate = true;
      }
    }

    if (this.snowPoints) {
      this.snowPoints.visible = isSnow;
      if (isSnow) {
        const pos = this.snowPoints.geometry.attributes.position.array;
        const list = this.snowData;
        for (let i = 0; i < list.length; i++) {
          const d = list[i];
          d.ry -= d.speed * dt;
          d.rx += Math.sin(elapsed * 1.15 + d.phase) * d.drift * dt;
          d.rz += Math.cos(elapsed * 0.92 + d.phase) * d.drift * 0.7 * dt;
          if (d.ry < 0) d.ry += 26;
          if (d.rx > 43) d.rx -= 86;
          else if (d.rx < -43) d.rx += 86;
          if (d.rz > 43) d.rz -= 86;
          else if (d.rz < -43) d.rz += 86;
          const o = i * 3;
          pos[o + 0] = anchorX + d.rx;
          pos[o + 1] = WATER_LEVEL + 0.3 + d.ry;
          pos[o + 2] = anchorZ + d.rz;
        }
        this.snowPoints.geometry.attributes.position.needsUpdate = true;
      }
    }

    // 0. Pulse twilight hearth, forge & dynamo glow halos
    for (const g of this.glowSprites) {
      const flicker = 0.9 + Math.sin(elapsed * 4.5 + g.phase) * 0.1;
      g.sprite.material.opacity = clamp(g.baseOpacity * this.dayGlowFactor * flicker, 0.05, 0.92);
      const sc = g.baseScale * (0.96 + Math.sin(elapsed * 2.8 + g.phase) * 0.05);
      g.sprite.scale.set(sc, sc, 1);
    }
    // 1. Spawn & advance smoke, spore, and effluent particles
    for (const em of this.smokeEmitters) {
      em.acc += dt;
      if (em.acc >= em.rate && this.particles.length < 110) {
        em.acc = 0;
        const tex =
          em.kind === "spore"
            ? getSporeWispTexture()
            : em.kind === "effluent"
            ? getEffluentWispTexture()
            : getSmokePuffTexture();
        const mat = new THREE.SpriteMaterial({
          map: tex,
          transparent: true,
          opacity: em.kind === "smoke" ? 0.55 : 0.65,
          depthWrite: false,
        });
        const sprite = new THREE.Sprite(mat);
        const baseScale = em.kind === "smoke" ? 0.52 : em.kind === "spore" ? 0.85 : 0.95;
        sprite.scale.set(baseScale, baseScale, 1);
        sprite.position.set(
          em.wx + (Math.random() - 0.5) * 0.45,
          em.wy,
          em.wz + (Math.random() - 0.5) * 0.45
        );
        this.vfxGroup.add(sprite);

        const vx = em.kind === "effluent" ? (Math.random() - 0.5) * 0.9 : 0.35 + Math.random() * 0.3;
        const vy = em.kind === "effluent" ? 0.06 : em.kind === "spore" ? 0.45 + Math.random() * 0.25 : 0.95 + Math.random() * 0.4;
        const vz = em.kind === "effluent" ? 0.7 + Math.random() * 0.5 : 0.15 + (Math.random() - 0.5) * 0.3;
        this.particles.push({
          sprite,
          vx,
          vy,
          vz,
          age: 0,
          life: em.kind === "smoke" ? 2.8 : 3.4,
          baseScale,
          kind: em.kind,
        });
      }
    }

    for (let i = this.particles.length - 1; i >= 0; i--) {
      const pt = this.particles[i];
      pt.age += dt;
      const u = pt.age / pt.life;
      if (u >= 1) {
        this.vfxGroup.remove(pt.sprite);
        pt.sprite.material.dispose();
        this.particles.splice(i, 1);
      } else {
        pt.sprite.position.x += pt.vx * dt;
        pt.sprite.position.y += pt.vy * dt;
        pt.sprite.position.z += pt.vz * dt;
        const sc = pt.baseScale * (1 + u * 1.85);
        pt.sprite.scale.set(sc, sc, 1);
        pt.sprite.material.opacity = (1 - u) * (pt.kind === "smoke" ? 0.52 : 0.62);
      }
    }

    // 2. Smoothly commute walking citizens between home & workplace with gentle stride bob
    for (const c of this.citizenSprites.values()) {
      const cycle = Math.sin(elapsed * c.speed + c.phase) * 0.5 + 0.5;
      const gx = lerp(c.homeXZ[0], c.workXZ[0], cycle);
      const gz = lerp(c.homeXZ[1], c.workXZ[1], cycle);
      // Blend live server position with smooth micro-commute motion
      const desiredX = lerp(c.targetPos.x, gx, 0.55);
      const desiredZ = lerp(c.targetPos.z, gz, 0.55);
      const stepLerp = 1 - Math.exp(-dt * 2.4);
      c.curPos.x = lerp(c.curPos.x, desiredX, stepLerp);
      c.curPos.z = lerp(c.curPos.z, desiredZ, stepLerp);
      const [tx, ty] = this.stage.worldToTile(c.curPos.x, c.curPos.z);
      const groundY = Math.max(WATER_LEVEL + 0.16, this.stage.sampleHeight(tx, ty)) + 0.36;
      const bob = Math.abs(Math.sin(elapsed * 7.2 + c.phase)) * 0.09;
      c.sprite.position.set(c.curPos.x, groundY + bob, c.curPos.z);
    }

    // 3. Gentle grazing meander for multi-animal herds
    for (const a of this.herdAnimals.values()) {
      a.timer -= dt;
      if (a.timer <= 0) {
        a.timer = 2.4 + Math.random() * 3.8;
        const ang = Math.random() * Math.PI * 2;
        const rad = 0.5 + Math.random() * 2.1;
        a.targetX = a.anchorX + Math.cos(ang) * rad;
        a.targetZ = a.anchorZ + Math.sin(ang) * rad;
      }
      const mLerp = 1 - Math.exp(-dt * 1.1);
      a.curX = lerp(a.curX, a.targetX, mLerp);
      a.curZ = lerp(a.curZ, a.targetZ, mLerp);
      const [tx, ty] = this.stage.worldToTile(a.curX, a.curZ);
      const gy = Math.max(WATER_LEVEL + 0.16, this.stage.sampleHeight(tx, ty)) + 0.52;
      const hop = Math.abs(Math.sin(elapsed * 3.4 + a.phase)) * 0.05;
      a.sprite.position.set(a.curX, gy + hop, a.curZ);
    }

    // 4. Expanding Scout Lantern Discovery Rings
    for (const sr of this.scoutRings.values()) {
      const mLerp = 1 - Math.exp(-dt * 4.5);
      sr.ring.position.x = lerp(sr.ring.position.x, sr.targetX, mLerp);
      sr.ring.position.y = lerp(sr.ring.position.y, sr.targetY, mLerp);
      sr.ring.position.z = lerp(sr.ring.position.z, sr.targetZ, mLerp);
      const wave = (elapsed * 0.55 + sr.phase) % 1;
      const sc = 0.7 + wave * 2.4;
      sr.ring.scale.set(sc, sc, 1);
      sr.ring.material.opacity = (1 - wave) * 0.72;
    }

    // 5. Rotating AI Sovereign Thinking Halos
    for (const h of this.thinkingHalos.values()) {
      h.outerRing.rotation.z = elapsed * 0.85;
      h.innerRing.rotation.z = -elapsed * 1.35;
      const pulse = 1 + Math.sin(elapsed * 4.2) * 0.12;
      h.outerRing.scale.set(pulse, pulse, 1);
      h.outerRing.material.opacity = 0.55 + Math.sin(elapsed * 4.2) * 0.3;
    }

    // 6. Bobbing Stall / Strike badges
    for (const b of this.stallBadges) {
      b.sprite.position.y = b.baseY + Math.sin(elapsed * 5.0 + b.phase) * 0.14;
    }

    // 6b. Phase 4: Animated foaming water spillways on 3D River Sluice Dams
    if (this.damSpillways.length > 0) {
      const foamTex = propTexCache.get("vfx:spillway_foam");
      if (foamTex) {
        foamTex.offset.y = (elapsed * 1.45) % 1;
      }
      for (const ds of this.damSpillways) {
        const surge = 0.88 + Math.sin(elapsed * 5.4 + ds.phase) * 0.12;
        ds.spillway.material.opacity = clamp(0.84 * surge, 0.55, 0.98);
        ds.foamApron.scale.set(0.95 + Math.sin(elapsed * 3.8 + ds.phase) * 0.08, 1, 0.92 + Math.cos(elapsed * 4.2 + ds.phase) * 0.1);
      }
    }

    // 7. Project & float diegetic action popups
    for (let i = this.actionPopups.length - 1; i >= 0; i--) {
      const p = this.actionPopups[i];
      const age = nowMs - p.createdMs;
      if (age >= p.durationMs) {
        p.el.remove();
        this.actionPopups.splice(i, 1);
        continue;
      }
      const u = age / p.durationMs;
      const proj = this.stage.projectToScreen(p.wx, p.wy + u * 3.2, p.wz);
      if (!proj || proj.x < 10 || proj.x > window.innerWidth - 10 || proj.y < 10 || proj.y > window.innerHeight - 50) {
        p.el.style.display = "none";
        continue;
      }
      p.el.style.display = "inline-flex";
      p.el.style.left = `${proj.x.toFixed(1)}px`;
      p.el.style.top = `${proj.y.toFixed(1)}px`;
      const fade = u < 0.12 ? u / 0.12 : u > 0.72 ? (1 - u) / 0.28 : 1;
      p.el.style.opacity = clamp(fade, 0, 1).toFixed(2);
    }
  }
}
