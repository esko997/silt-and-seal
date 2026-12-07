// Two-Scale SimCity 2000 Isometric Canvas Engine for Silt & Seal
// Scale 1: Basin World Atlas (5×5 stepped plots per region, routes, moving sprites, 7 overlays)
// Scale 2: 16×16 Isometric Local District Diorama + [U] SC2K Underground Strata Cutaway

import {
  getSpriteAtlas,
  TILE_W,
  TILE_H,
  SKIRT_H,
  ELEV_STEP,
} from "./sprites.js";

const FACTION_PALETTE = [
  "#e09a3e",
  "#52b2a5",
  "#8ec06c",
  "#d97892",
  "#7ca4eb",
  "#e0c056",
  "#d47d4e",
  "#a28ede",
];

const CREED_COLORS = {
  spore: "#d182e8",
  salt: "#e8bc54",
  cistern: "#62c7e6",
  other: "#a69c8a",
};

function numVal(fv) {
  if (fv == null) return null;
  if (typeof fv === "object" && "val" in fv) {
    return typeof fv.val === "number" ? fv.val : null;
  }
  return typeof fv === "number" ? fv : null;
}

function clamp(v, lo, hi) {
  return Math.max(lo, Math.min(hi, v));
}

function creedColor(creed) {
  const s = String(creed || "").toLowerCase();
  if (s.includes("spore") || s.includes("mystic")) return CREED_COLORS.spore;
  if (s.includes("salt") || s.includes("ascetic")) return CREED_COLORS.salt;
  if (s.includes("cistern") || s.includes("orthodox")) return CREED_COLORS.cistern;
  return CREED_COLORS.other;
}

function hashInt(n) {
  let h = (n * 2654435761) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0);
}

function tileToWorld(tx, ty, elev = 0) {
  return {
    x: (tx - ty) * (TILE_W / 2),
    y: (tx + ty) * (TILE_H / 2) - elev * ELEV_STEP,
  };
}

function hexToRgba(hex, alpha) {
  const s = String(hex || "#e09a3e").replace("#", "");
  if (s.length !== 6) return `rgba(224,154,62,${alpha})`;
  const r = parseInt(s.slice(0, 2), 16);
  const g = parseInt(s.slice(2, 4), 16);
  const b = parseInt(s.slice(4, 6), 16);
  return `rgba(${r},${g},${b},${alpha})`;
}

// Parse serde externally-tagged EntityLocation
function parseLocation(loc) {
  if (!loc || typeof loc !== "object") return null;
  if (loc.OnRoute) {
    const o = loc.OnRoute;
    return {
      kind: "on_route",
      routeId: o.route_id,
      from: o.from,
      to: o.to,
      progress: o.progress ?? 0,
      total: Math.max(1, o.total ?? 1),
    };
  }
  if (loc.AtSite) {
    return {
      kind: "at_site",
      siteId: loc.AtSite.site_id,
      regionId: loc.AtSite.region_id,
    };
  }
  if (loc.InRegion) {
    return {
      kind: "in_region",
      regionId: loc.InRegion.region_id,
    };
  }
  return null;
}

function biomeElevBonus(biomeTag) {
  switch (biomeTag) {
    case "glass_badlands": return 1;
    case "alkali_steppe": return 1;
    case "dried_sea": return 0;
    case "sluice_valley": return 0;
    case "spore_fen": return 0;
    default: return 0;
  }
}

export class IsoViewport {
  constructor(canvas, callbacks = {}) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.atlas = getSpriteAtlas();
    this.cb = callbacks;

    this.mode = "world"; // "world" | "district"
    this.underground = false;
    this.districtRegionId = null;

    this.world = null;
    this.diff = null;
    this.overlay = "terrain";
    this.lens = "god";
    this.selectedRegionId = null;
    this.selectedActorId = null;
    this.highlightedGlyphs = null;

    // Camera state (world coordinates centered on screen)
    this.cam = { x: 0, y: 120, zoom: 1.0 };
    this.targetCam = null; // smooth lerp target when centering
    this.hasAutoFitWorld = false;
    this.lastWorldKey = "";

    // Computed layout caches
    this.plots = []; // [{ region, mx, my, tx0, ty0, elev, cx, cy, ... }]
    this.plotById = new Map();
    this.entityHitboxes = []; // [{ kind, id, x, y, w, h, glyph, label, detail, regionId, raw }]
    this.districtHitTiles = []; // [{ gx, gy, wx, wy, elev, kind, glyph, label, detail }]
    this.hoveredHit = null;

    // Interaction state
    this.dragging = false;
    this.dragMoved = false;
    this.dragStartX = 0;
    this.dragStartY = 0;
    this.dragCamStartX = 0;
    this.dragCamStartY = 0;
    this.lastMouseX = 0;
    this.lastMouseY = 0;

    // Animation loop (~12 fps)
    this.rafId = null;
    this.lastDrawTs = 0;
    this.animTick = 0;
    this.dirty = true;
    this.destroyed = false;

    this._bindEvents();
    this._startLoop();
  }

  // -------------------------------------------------------------------------
  // Public API
  // -------------------------------------------------------------------------
  setState(next = {}) {
    const prevWorld = this.world;
    if ("world" in next) this.world = next.world;
    if ("diff" in next) this.diff = next.diff;
    if ("overlay" in next) this.overlay = next.overlay || "terrain";
    if ("lens" in next) this.lens = next.lens || "god";
    if ("selectedRegionId" in next) this.selectedRegionId = next.selectedRegionId;
    if ("selectedActorId" in next) this.selectedActorId = next.selectedActorId;
    if ("highlightedGlyphs" in next) this.highlightedGlyphs = next.highlightedGlyphs;

    if (this.world !== prevWorld) {
      this._rebuildWorldLayout();
      const key = `${this.world?.world_id ?? ""}:${(this.world?.regions || []).length}`;
      if (!this.hasAutoFitWorld || key !== this.lastWorldKey) {
        this.lastWorldKey = key;
        if (this.mode === "world" && this.plots.length) {
          this.resetCamera(false);
          this.hasAutoFitWorld = true;
        }
      }
    }

    this.dirty = true;
  }

  setMode(mode, regionId = null) {
    const nextMode = mode === "district" ? "district" : "world";
    const changed = this.mode !== nextMode || this.districtRegionId !== regionId;
    this.mode = nextMode;
    this.districtRegionId = nextMode === "district" ? regionId : null;
    this.hoveredHit = null;
    if (changed) {
      this.resetCamera(false);
      this.cb.onModeChange?.(this.mode, this.districtRegionId, this.underground);
    }
    this.dirty = true;
  }

  toggleUnderground(force) {
    const next = typeof force === "boolean" ? force : !this.underground;
    this.underground = next;
    this.hoveredHit = null;
    this.cb.onModeChange?.(this.mode, this.districtRegionId, this.underground);
    this.dirty = true;
    return this.underground;
  }

  resetCamera(smooth = true) {
    const rect = this.canvas.getBoundingClientRect();
    const viewW = Math.max(320, rect.width || 800);
    const viewH = Math.max(240, rect.height || 520);

    let cx = 0;
    let cy = 120;
    let zoom = 1.0;

    if (this.mode === "district") {
      // Center of 16x16 grid: (7.5, 7.5)
      const p = tileToWorld(7.5, 7.5, 1);
      cx = p.x;
      cy = p.y - 6;
      const spanW = 16.5 * TILE_W;
      const spanH = 16.5 * TILE_H + 80;
      zoom = clamp(Math.min((viewW * 0.92) / spanW, (viewH * 0.88) / spanH), 0.65, 2.2);
    } else if (this.plots.length) {
      let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
      for (const pl of this.plots) {
        minX = Math.min(minX, pl.cx - TILE_W * 3.0);
        maxX = Math.max(maxX, pl.cx + TILE_W * 3.0);
        minY = Math.min(minY, pl.cy - TILE_H * 3.5);
        maxY = Math.max(maxY, pl.cy + TILE_H * 3.5 + 24);
      }
      cx = (minX + maxX) / 2;
      cy = (minY + maxY) / 2;
      const spanW = Math.max(240, maxX - minX);
      const spanH = Math.max(180, maxY - minY);
      zoom = clamp(Math.min((viewW * 0.92) / spanW, (viewH * 0.90) / spanH), 0.6, 1.85);
    }

    if (smooth) {
      this.targetCam = { x: cx, y: cy, zoom };
    } else {
      this.cam = { x: cx, y: cy, zoom };
      this.targetCam = null;
    }
    this.dirty = true;
  }

  centerOnRegion(regionId) {
    if (this.mode !== "world") return;
    const pl = this.plotById.get(regionId);
    if (!pl) return;
    this.targetCam = {
      x: pl.cx,
      y: pl.cy,
      zoom: clamp(Math.max(this.cam.zoom, 1.05), 0.85, 1.8),
    };
    this.dirty = true;
  }

  resize() {
    this.dirty = true;
    this._renderFrame(performance.now());
  }

  destroy() {
    this.destroyed = true;
    if (this.rafId != null) cancelAnimationFrame(this.rafId);
    this._unbindEvents();
  }

  // -------------------------------------------------------------------------
  // Helpers
  // -------------------------------------------------------------------------
  _actorColor(actorId) {
    if (this.cb.getActorColor) return this.cb.getActorColor(actorId);
    if (!this.world || actorId == null) return "#544a3f";
    const idx = (this.world.actors || []).findIndex((a) => a.id === actorId);
    return idx >= 0 ? FACTION_PALETTE[idx % FACTION_PALETTE.length] : "#8d8170";
  }

  _regionById(id) {
    if (!this.world || id == null) return null;
    return (this.world.regions || []).find((r) => r.id === id) || null;
  }

  _diffMapForRegions() {
    const m = new Map();
    if (!this.diff) return m;
    for (const d of this.diff.discrepancies || []) {
      if (d.entity_kind !== "region") continue;
      if (!m.has(d.entity_id)) m.set(d.entity_id, []);
      m.get(d.entity_id).push(d);
    }
    return m;
  }

  _isSkimmingOrDeceived(region, regDiffs) {
    const hasDec = (regDiffs || []).some(
      (d) => d.category === "deceived" || d.deception?.motive === "CoverEmbezzlement"
    );
    const mkt = region.market;
    const priceFog = mkt && Math.abs((mkt.food_price ?? 1) - (mkt.official_food_price ?? mkt.food_price ?? 1)) > 0.35;
    const thinSym = (region.symptoms || []).includes("sym:granary_thin");
    const hasStash = (region.secret_stash_food || 0) > 0;
    return {
      deceived: hasDec,
      priceFog: Boolean(priceFog),
      skimming: Boolean(hasStash || hasDec || (thinSym && (region.governor?.greed ?? 0) >= 0.45) || (priceFog && (region.governor?.greed ?? 0) >= 0.45)),
    };
  }

  _recentlyLootedRegions() {
    const map = new Map();
    const w = this.world;
    if (!w) return map;
    const curTick = w.tick ?? 0;
    for (const ev of w.recent_events || []) {
      const k = String(ev?.kind || "").toLowerCase();
      if (k !== "granary_looted" && k !== "granarylooted") continue;
      const evTick = ev.tick ?? 0;
      if (evTick > curTick || curTick - evTick > 10) continue;
      const p = ev.payload && typeof ev.payload === "object" ? ev.payload : {};
      const candidates = [
        p.region_id,
        p.region,
        ev.primary_entity,
        ...(Array.isArray(ev.secondary_entities) ? ev.secondary_entities : []),
      ];
      for (const cid of candidates) {
        const num = typeof cid === "number" ? cid : Number(String(cid || "").replace(/^e/i, ""));
        if (Number.isFinite(num) && this.plotById.has(num)) {
          const prev = map.get(num);
          if (!prev || evTick >= prev.tick) {
            map.set(num, {
              tick: evTick,
              amount: p.food_looted ?? p.amount ?? p.food ?? p.looted_food ?? 0,
            });
          }
          break;
        }
      }
    }
    return map;
  }

  // -------------------------------------------------------------------------
  // World Layout: deterministic non-overlapping 5×5 plots from region (x, y)
  // -------------------------------------------------------------------------
  _rebuildWorldLayout() {
    this.plots = [];
    this.plotById.clear();
    const regions = this.world?.regions || [];
    if (!regions.length) return;

    let minX = Infinity, minY = Infinity;
    for (const r of regions) {
      const [rx, ry] = r.coords || [0, 0];
      if (rx < minX) minX = rx;
      if (ry < minY) minY = ry;
    }

    const occupied = new Set();
    const sorted = regions.slice().sort((a, b) => {
      const ay = a.coords?.[1] ?? 0, by = b.coords?.[1] ?? 0;
      if (Math.abs(ay - by) > 35) return ay - by;
      return (a.coords?.[0] ?? 0) - (b.coords?.[0] ?? 0);
    });

    for (const r of sorted) {
      const [rx, ry] = r.coords || [0, 0];
      let mx = Math.round((rx - minX) / 96);
      let my = Math.round((ry - minY) / 96);
      // Collision-free spiral placement
      if (occupied.has(`${mx},${my}`)) {
        let found = false;
        for (let rad = 1; rad <= 8 && !found; rad++) {
          for (let dy = -rad; dy <= rad && !found; dy++) {
            for (let dx = -rad; dx <= rad && !found; dx++) {
              const cand = `${mx + dx},${my + dy}`;
              if (!occupied.has(cand)) {
                mx += dx;
                my += dy;
                found = true;
              }
            }
          }
        }
      }
      occupied.add(`${mx},${my}`);

      const tx0 = mx * 6;
      const ty0 = my * 6;
      const basinElev = ((r.basin_id ?? 1) - 1) % 3;
      const elev = basinElev + biomeElevBonus(r.biome_tag);
      const center = tileToWorld(tx0 + 2, ty0 + 2, elev);

      const plot = {
        region: r,
        id: r.id,
        mx,
        my,
        tx0,
        ty0,
        elev,
        cx: center.x,
        cy: center.y,
      };
      this.plots.push(plot);
      this.plotById.set(r.id, plot);
    }
  }

  // -------------------------------------------------------------------------
  // Coordinate Transforms
  // -------------------------------------------------------------------------
  _worldToScreen(wx, wy, viewW, viewH) {
    return {
      x: (wx - this.cam.x) * this.cam.zoom + viewW / 2,
      y: (wy - this.cam.y) * this.cam.zoom + viewH / 2,
    };
  }

  _screenToWorld(sx, sy, viewW, viewH) {
    return {
      x: (sx - viewW / 2) / this.cam.zoom + this.cam.x,
      y: (sy - viewH / 2) / this.cam.zoom + this.cam.y,
    };
  }

  // -------------------------------------------------------------------------
  // Animation Loop (~12 fps)
  // -------------------------------------------------------------------------
  _startLoop() {
    const step = (ts) => {
      if (this.destroyed) return;
      this.rafId = requestAnimationFrame(step);

      // Smooth camera interpolation if active
      if (this.targetCam) {
        const k = 0.22;
        this.cam.x += (this.targetCam.x - this.cam.x) * k;
        this.cam.y += (this.targetCam.y - this.cam.y) * k;
        this.cam.zoom += (this.targetCam.zoom - this.cam.zoom) * k;
        if (
          Math.abs(this.targetCam.x - this.cam.x) < 0.5 &&
          Math.abs(this.targetCam.y - this.cam.y) < 0.5 &&
          Math.abs(this.targetCam.zoom - this.cam.zoom) < 0.004
        ) {
          this.cam = { ...this.targetCam };
          this.targetCam = null;
        }
        this.dirty = true;
      }

      // Skip draw if canvas is hidden (e.g. user is on ASCII/Matrix/SVG)
      const rect = this.canvas.getBoundingClientRect();
      if (rect.width < 10 || rect.height < 10) return;

      const elapsed = ts - this.lastDrawTs;
      if (this.dirty || elapsed >= 83) {
        if (elapsed >= 83) {
          this.animTick = (this.animTick + 1) | 0;
          this.lastDrawTs = ts;
        }
        this.dirty = false;
        this._renderFrame(ts);
      }
    };
    this.rafId = requestAnimationFrame(step);
  }

  // -------------------------------------------------------------------------
  // Main Render Frame
  // -------------------------------------------------------------------------
  _renderFrame(ts) {
    const rect = this.canvas.getBoundingClientRect();
    if (rect.width < 10 || rect.height < 10) return;

    const dpr = window.devicePixelRatio || 1;
    const cw = Math.floor(rect.width * dpr);
    const ch = Math.floor(rect.height * dpr);
    if (this.canvas.width !== cw || this.canvas.height !== ch) {
      this.canvas.width = cw;
      this.canvas.height = ch;
    }

    const ctx = this.ctx;
    ctx.save();
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.imageSmoothingEnabled = false;

    // Deep dying-earth parchment/basalt void backdrop
    if (this.underground) {
      ctx.fillStyle = "#08090f";
    } else {
      ctx.fillStyle = "#0c0a08";
    }
    ctx.fillRect(0, 0, rect.width, rect.height);

    // Subtle vintage drafting grid in background
    this._drawBackdropGrid(ctx, rect.width, rect.height);

    if (!this.world || !(this.world.regions || []).length) {
      ctx.fillStyle = "#9a8e79";
      ctx.font = '12px "JetBrains Mono", monospace';
      ctx.textAlign = "center";
      ctx.fillText("Connect with your GM token to render the Basin Isometric Atlas.", rect.width / 2, rect.height / 2);
      ctx.restore();
      return;
    }

    ctx.save();
    ctx.translate(rect.width / 2, rect.height / 2);
    ctx.scale(this.cam.zoom, this.cam.zoom);
    ctx.translate(-this.cam.x, -this.cam.y);
    ctx.imageSmoothingEnabled = false;

    if (this.mode === "district") {
      this._renderDistrict(ctx, ts);
    } else {
      this._renderWorld(ctx, ts);
    }

    ctx.restore();

    // Screen-space HUD overlay for Underground Cutaway (World & District modes)
    if (this.underground) {
      this._drawUndergroundHud(ctx, rect.width, rect.height);
    }

    ctx.restore();
  }

  _drawBackdropGrid(ctx, w, h) {
    ctx.strokeStyle = this.underground ? "rgba(56, 130, 155, 0.08)" : "rgba(110, 92, 68, 0.07)";
    ctx.lineWidth = 1;
    const step = 48;
    ctx.beginPath();
    for (let x = 0; x < w; x += step) {
      ctx.moveTo(x + 0.5, 0);
      ctx.lineTo(x + 0.5, h);
    }
    for (let y = 0; y < h; y += step) {
      ctx.moveTo(0, y + 0.5);
      ctx.lineTo(w, y + 0.5);
    }
    ctx.stroke();
  }

  // =========================================================================
  // SCALE 1: BASIN WORLD ATLAS (5×5 stepped isometric plots)
  // =========================================================================
  _renderWorld(ctx, ts) {
    if (this.underground) {
      this._renderWorldUnderground(ctx, ts);
      return;
    }

    const atlas = this.atlas;
    const frame2 = (this.animTick >> 2) & 1; // ~3 Hz crisp pixel animation
    const pulse = 0.5 + 0.5 * Math.sin(ts / 240);
    const diffByReg = this._diffMapForRegions();
    const lootedMap = this._recentlyLootedRegions();
    const hl = this.highlightedGlyphs;

    // 1. Collect all tile draw ops (border trenches + 5x5 region plots) for true painter's order
    const tiles = [];
    const plotTileMap = new Map();
    const macroCoords = new Set(this.plots.map((p) => `${p.mx},${p.my}`));

    // Add 1-tile sunken border channels around every plot
    const channelKeys = new Set();
    for (const pl of this.plots) {
      for (let i = -1; i <= 5; i++) {
        const edgeCoords = [
          [pl.tx0 + i, pl.ty0 - 1],
          [pl.tx0 + i, pl.ty0 + 5],
          [pl.tx0 - 1, pl.ty0 + i],
          [pl.tx0 + 5, pl.ty0 + i],
        ];
        for (const [tx, ty] of edgeCoords) {
          const k = `${tx},${ty}`;
          if (channelKeys.has(k)) continue;
          channelKeys.add(k);
          tiles.push({ kind: "channel", tx, ty, sum: tx + ty, elev: -1 });
        }
      }
    }

    // Add all 5x5 region tiles + assign regional buildings cleanly per plot
    const plotStructures = new Map();
    for (const pl of this.plots) {
      const r = pl.region;
      const sal = numVal(r.hidden?.["eco.salinity"]) ?? 0;
      const wt = numVal(r.hidden?.["eco.water_table"]) ?? 0.5;
      const fd = numVal(r.measured?.["reported_food_days"]);
      const farmHealthy = sal < 0.54 && wt > 0.30 && (fd == null || fd >= 12);

      const siteMap = new Map();
      // Center Hold
      siteMap.set("2,2", { kind: "hold", glyph: "⌂" });
      // Agricultural terraces flanking the Hold
      siteMap.set("1,2", { kind: farmHealthy ? "farm_healthy" : "farm_withered", decalOnly: true });
      siteMap.set("2,1", { kind: farmHealthy ? "farm_healthy" : "farm_withered", decalOnly: true });

      // Regional sites placed on deterministic flanking slots
      const flankSlots = [
        [1, 1],
        [3, 1],
        [1, 3],
        [3, 3],
        [3, 2],
        [2, 3],
      ];
      let slotIdx = 0;
      let hasSluice = false;
      for (const s of r.sites || []) {
        const sk = String(s.kind || "").toLowerCase();
        if (sk === "settlement") continue;
        if (slotIdx >= flankSlots.length) break;
        const [sx, sy] = flankSlots[slotIdx++];
        if (sk === "sluice") {
          hasSluice = true;
          siteMap.set(`${sx},${sy}`, {
            kind: (s.integrity ?? 1) < 0.55 ? "sluice_damaged" : "sluice_ok",
            glyph: "≡",
            site: s,
          });
        } else if (sk === "archive") {
          siteMap.set(`${sx},${sy}`, { kind: "archive", glyph: "▤", site: s });
        } else if (sk === "ruin" || sk === "vault") {
          siteMap.set(`${sx},${sy}`, { kind: "ruin", glyph: "Ω", site: s });
        } else if (sk === "shrine") {
          siteMap.set(`${sx},${sy}`, { kind: "shrine", glyph: "†", site: s });
        } else if (sk === "granary") {
          siteMap.set(`${sx},${sy}`, { kind: "granary", glyph: "⌂", site: s, foodDays: fd });
        }
      }
      plotStructures.set(pl.id, { siteMap, hasSluice });

      for (let ly = 0; ly < 5; ly++) {
        for (let lx = 0; lx < 5; lx++) {
          const tx = pl.tx0 + lx;
          const ty = pl.ty0 + ly;
          const key = `${tx},${ty}`;
          plotTileMap.set(key, true);
          tiles.push({
            kind: "region",
            plot: pl,
            lx,
            ly,
            tx,
            ty,
            sum: tx + ty,
            elev: pl.elev,
          });
        }
      }
    }

    // Filter out any channel tile that happens to overlap a region tile
    const filteredTiles = tiles.filter((t) => t.kind === "region" || !plotTileMap.has(`${t.tx},${t.ty}`));
    filteredTiles.sort((a, b) => a.sum - b.sum || a.tx - b.tx);

    // 2. Draw all terrain tiles & structures in painter's order!
    const hoveredRid = this.hoveredHit?.kind === "region" ? this.hoveredHit.regionId : null;

    for (const t of filteredTiles) {
      const wp = tileToWorld(t.tx, t.ty, t.elev);
      const drawX = Math.round(wp.x - TILE_W / 2);
      const drawY = Math.round(wp.y - TILE_H / 2);

      if (t.kind === "channel") {
        const chSprite = atlas.getBiomeTile("sunken_channel", (t.tx + t.ty) % 3);
        ctx.drawImage(chSprite, drawX, drawY);
        continue;
      }

      const pl = t.plot;
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      const variant = hashInt(r.id * 31 + t.lx * 7 + t.ly * 13) % 3;
      const baseTile = atlas.getBiomeTile(r.biome_tag, variant);

      if (dimmed) ctx.globalAlpha = 0.36;
      ctx.drawImage(baseTile, drawX, drawY);

      const sal = numVal(r.hidden?.["eco.salinity"]) ?? 0;
      const wt = numVal(r.hidden?.["eco.water_table"]) ?? 0.5;
      const unr = numVal(r.measured?.["unrest"]) ?? 0;
      const regDiffs = diffByReg.get(r.id) || [];
      const structInfo = plotStructures.get(pl.id);
      const cellStruct = structInfo.siteMap.get(`${t.lx},${t.ly}`);

      // Natural canal ribbon for sluice_valley or sluice regions on edge tiles
      if ((r.biome_tag === "sluice_valley" || structInfo.hasSluice) && t.ly === 4 && (t.lx >= 1 && t.lx <= 3)) {
        ctx.drawImage(atlas.decals.water_canal[frame2], drawX, drawY);
      }

      // Farm decals (drawn before salt crust so salt visibly encroaches on crops!)
      if (cellStruct && cellStruct.decalOnly) {
        ctx.drawImage(atlas.decals[cellStruct.kind], drawX, drawY);
      }

      // Salt crust decal when salinity is elevated (especially prominent on terrain & salinity overlays)
      if (sal >= 0.42 && (this.overlay === "terrain" || this.overlay === "salinity")) {
        const tier = sal >= 0.62 ? "salt_3" : sal >= 0.50 ? "salt_2" : "salt_1";
        if (this.overlay === "salinity" || ((t.lx + t.ly + r.id) % 2 === 0) || sal >= 0.56) {
          ctx.drawImage(atlas.decals[tier], drawX, drawY);
        }
      }

      // Apply Active Overlay Diamond Tints
      this._drawWorldOverlayTint(ctx, wp.x, wp.y, r, { sal, wt, unr, regDiffs, lx: t.lx, ly: t.ly, pulse });

      // Sickly violet-green spore contagion ground wash when contagion_ticks > 0
      if ((r.contagion_ticks || 0) > 0) {
        const cAlpha = (0.14 + 0.10 * pulse).toFixed(2);
        this._drawDiamondFill(
          ctx,
          wp.x,
          wp.y,
          ((t.lx + t.ly) & 1) === 0
            ? `rgba(124, 214, 68, ${cAlpha})`
            : `rgba(166, 78, 224, ${cAlpha})`
        );
      }

      // Crisp Faction-Colored Territory Border along outer perimeter of 5×5 plot
      const fCol = this._actorColor(r.controller);
      this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, fCol, 1.8);

      // Golden SC2K Hover Highlight / White-Gold Selected Region Outline
      if (hoveredRid === r.id) {
        this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, "#ffe478", 2.4);
      } else if (this.selectedRegionId === r.id) {
        this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, "#fff3d6", 2.2);
      }

      // Stamp Regional Architectural Buildings (back-to-front right on top of their tile!)
      if (cellStruct && !cellStruct.decalOnly) {
        let bSprite = null;
        if (cellStruct.kind === "hold") {
          bSprite = atlas.getHoldSprite(fCol, frame2);
        } else if (cellStruct.kind === "granary") {
          bSprite = atlas.getGranarySprite(cellStruct.foodDays, false);
        } else {
          bSprite = atlas.buildings[cellStruct.kind];
        }
        if (bSprite) {
          ctx.drawImage(bSprite, Math.round(wp.x - 24), Math.round(wp.y - 33));
          // Interactive Legend glyph pulse!
          if (hl && cellStruct.glyph && hl.has(cellStruct.glyph)) {
            this._drawPulseRing(ctx, wp.x, wp.y - 4, 18, `rgba(240, 196, 81, ${(0.5 + 0.5 * pulse).toFixed(2)})`);
          }
        }
      }

      ctx.globalAlpha = 1;
    }

    // 3. Draw Isometric Causeways & Canals connecting linked world.routes
    this._drawWorldRoutes(ctx, frame2);

    // 4. Stamp Animated Moving Entity Sprites (caravan, army, courier, refugee, operative)
    this._drawWorldEntities(ctx, frame2, pulse, hl);

    // 5. Weather Particles, Epistemic Wax Fog Stamps, & Pulsing Crisis Rings
    for (const pl of this.plots) {
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      if (dimmed) continue;
      const sp = numVal(r.hidden?.["eco.spore_density"]) ?? 0;
      const syms = r.symptoms || [];
      const regDiffs = diffByReg.get(r.id) || [];
      const flags = this._isSkimmingOrDeceived(r, regDiffs);

      // Drifting luminous amber/violet spore motes
      if (sp >= 0.42) {
        this._drawSporeMotes(ctx, pl.cx, pl.cy, r.id, sp, ts);
      }
      // Sickly violet-green pulsing spore contagion haze!
      if ((r.contagion_ticks || 0) > 0) {
        this._drawContagionHaze(ctx, pl.cx, pl.cy, r.id, r.contagion_ticks, ts, 1.0);
      }
      // Flickering amber/crimson loot embers when GranaryLooted occurred in last 10 ticks!
      if (lootedMap.has(r.id)) {
        this._drawLootEmbers(ctx, pl.cx, pl.cy - 6, r.id, ts, 1.0);
      }
      // Diagonal silica lightning & dust streaks for Glass Storms
      if (syms.includes("sym:glass_storm")) {
        this._drawGlassStorm(ctx, pl.cx, pl.cy, r.id, ts);
        if (hl && hl.has("⚡")) {
          this._drawPulseRing(ctx, pl.cx, pl.cy - 6, 36, `rgba(255, 224, 102, ${(0.55 + 0.45 * pulse).toFixed(2)})`);
        }
      }
      // Pulsing crimson alert ring on active coups or mutinies
      const hasMutiny = (this.world.crises || []).some(
        (c) => c.region_id === r.id && (c.kind === "army_mutiny" || c.kind === "coup_plot")
      );
      if (r.governor?.plotting_coup || hasMutiny) {
        this._drawPulseRing(ctx, pl.cx, pl.cy - 4, 24 + pulse * 6, `rgba(242, 72, 64, ${(0.55 + 0.45 * pulse).toFixed(2)})`);
      }

      // Cracked crimson wax seal stamp on falsified / deceived / price_fog provinces!
      if (flags.deceived || (this.overlay === "belief" && flags.priceFog) || (this.overlay === "market" && flags.priceFog)) {
        ctx.drawImage(atlas.decals.wax_fog_stamp, Math.round(pl.cx + 16), Math.round(pl.cy - 34));
      }
    }

    // 6. Crisp Pixel-Framed Floating Region Nameplates (clean, below each Hold)
    for (const pl of this.plots) {
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      this._drawRegionNameplate(ctx, pl, diffByReg.get(r.id) || [], dimmed);
    }
  }

  // -------------------------------------------------------------------------
  // SCALE 1 UNDERGROUND: BASIN-WIDE SC2K [U] SUBTERRANEAN STRATA CUTAWAY
  // -------------------------------------------------------------------------
  _renderWorldUnderground(ctx, ts) {
    const atlas = this.atlas;
    const frame2 = (this.animTick >> 2) & 1;
    const pulse = 0.5 + 0.5 * Math.sin(ts / 250);
    const diffByReg = this._diffMapForRegions();
    this.entityHitboxes = [];

    // 1. Collect sunken border trenches + 5x5 plot strata tiles in painter's order
    const tiles = [];
    const plotTileMap = new Map();
    const channelKeys = new Set();
    const plotStructures = new Map();

    for (const pl of this.plots) {
      for (let i = -1; i <= 5; i++) {
        const edgeCoords = [
          [pl.tx0 + i, pl.ty0 - 1],
          [pl.tx0 + i, pl.ty0 + 5],
          [pl.tx0 - 1, pl.ty0 + i],
          [pl.tx0 + 5, pl.ty0 + i],
        ];
        for (const [tx, ty] of edgeCoords) {
          const k = `${tx},${ty}`;
          if (channelKeys.has(k)) continue;
          channelKeys.add(k);
          tiles.push({ kind: "channel", tx, ty, sum: tx + ty, elev: -1 });
        }
      }

      const r = pl.region;
      const flankSlots = [[1, 1], [3, 1], [1, 3], [3, 3], [3, 2], [2, 3]];
      let slotIdx = 0;
      let sluiceCoord = [1, 4];
      const granaryCoords = [];
      for (const s of r.sites || []) {
        const sk = String(s.kind || "").toLowerCase();
        if (sk === "settlement") continue;
        if (slotIdx >= flankSlots.length) break;
        const coord = flankSlots[slotIdx++];
        if (sk === "sluice") sluiceCoord = coord;
        else if (sk === "granary") granaryCoords.push(coord);
      }
      if (!granaryCoords.length) granaryCoords.push([2, 2]);
      plotStructures.set(pl.id, { sluiceCoord, granaryCoords });

      for (let ly = 0; ly < 5; ly++) {
        for (let lx = 0; lx < 5; lx++) {
          const tx = pl.tx0 + lx;
          const ty = pl.ty0 + ly;
          plotTileMap.set(`${tx},${ty}`, true);
          tiles.push({
            kind: "region",
            plot: pl,
            lx,
            ly,
            tx,
            ty,
            sum: tx + ty,
            elev: pl.elev,
          });
        }
      }
    }

    const filteredTiles = tiles.filter((t) => t.kind === "region" || !plotTileMap.has(`${t.tx},${t.ty}`));
    filteredTiles.sort((a, b) => a.sum - b.sum || a.tx - b.tx);
    const hoveredRid = this.hoveredHit?.kind === "region" ? this.hoveredHit.regionId : null;

    // 2. Render dark subterranean slate strata + verdigris aquifer + crystalline alkali veins
    for (const t of filteredTiles) {
      const wp = tileToWorld(t.tx, t.ty, t.elev);
      const drawX = Math.round(wp.x - TILE_W / 2);
      const drawY = Math.round(wp.y - TILE_H / 2);

      if (t.kind === "channel") {
        ctx.save();
        ctx.globalAlpha = 0.55;
        ctx.drawImage(atlas.getBiomeTile("strata_dark", (t.tx + t.ty) % 3), drawX, drawY);
        ctx.restore();
        continue;
      }

      const pl = t.plot;
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      const wt = clamp(numVal(r.hidden?.["eco.water_table"]) ?? 0.5, 0, 1);
      const sal = clamp(numVal(r.hidden?.["eco.salinity"]) ?? 0, 0, 1);
      const sp = clamp(numVal(r.hidden?.["eco.spore_density"]) ?? 0, 0, 1);

      if (dimmed) ctx.globalAlpha = 0.34;
      ctx.drawImage(atlas.getBiomeTile("strata_dark", (t.lx + t.ly + r.id) % 3), drawX, drawY);

      // Glowing verdigris aquifer depth scaled by water_table
      const hWater = (hashInt(r.id * 31 + t.lx * 19 + t.ly * 43) % 100) / 100;
      const distCenter = Math.hypot(t.lx - 2, t.ly - 2) / 2.8;
      if ((t.ly === 3 && wt > 0.10) || (distCenter < wt * 1.15 && hWater < wt * 0.96)) {
        const wAlpha = clamp(0.24 + wt * 0.54 + pulse * 0.08, 0.2, 0.88);
        this._drawDiamondFill(ctx, wp.x, wp.y, `rgba(42, 198, 178, ${wAlpha.toFixed(2)})`);
        // Subterranean aquifer ripple highlight
        ctx.fillStyle = `rgba(148, 255, 240, ${(0.35 + 0.35 * pulse).toFixed(2)})`;
        ctx.fillRect(Math.round(wp.x - 5 + frame2 * 3), Math.round(wp.y), 6, 1);
      }

      // Creeping crystalline white alkali veins scaled by salinity
      const hSalt = (hashInt(r.id * 73 + t.lx * 37 + t.ly * 11) % 100) / 100;
      if (sal > 0.14 && hSalt < sal * 0.92) {
        ctx.strokeStyle = sal >= 0.52 ? "rgba(255, 252, 242, 0.90)" : "rgba(224, 214, 190, 0.62)";
        ctx.lineWidth = sal >= 0.52 ? 1.8 : 1.1;
        ctx.beginPath();
        ctx.moveTo(wp.x - 10, wp.y - 2);
        ctx.lineTo(wp.x - 1, wp.y + 3);
        ctx.lineTo(wp.x + 10, wp.y - 3);
        ctx.stroke();
        if (sal >= 0.45) {
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(Math.round(wp.x - 1), Math.round(wp.y + 2), 2, 2);
        }
      }

      // Underground mycelia / contagion roots
      if ((sp >= 0.38 || (r.contagion_ticks || 0) > 0) && ((t.lx * 3 + t.ly * 5) % 4 === 0)) {
        ctx.fillStyle = (r.contagion_ticks || 0) > 0
          ? `rgba(146, 232, 74, ${(0.55 + 0.3 * pulse).toFixed(2)})`
          : `rgba(182, 114, 240, ${(0.45 + 0.3 * pulse).toFixed(2)})`;
        ctx.fillRect(Math.round(wp.x - 2), Math.round(wp.y - 1), 3, 2);
      }

      // Subtle faction perimeter & hover/selection outlines
      const fCol = this._actorColor(r.controller);
      this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, hexToRgba(fCol, 0.6), 1.4);
      if (hoveredRid === r.id) {
        this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, "#7be8f5", 2.4);
      } else if (this.selectedRegionId === r.id) {
        this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, "#fff3d6", 2.2);
      }

      ctx.globalAlpha = 1;
    }

    // 3. Inter-regional subterranean canal aqueduct pipes along world canal routes
    for (const rt of this.world?.routes || []) {
      if (String(rt.route_kind || "").toLowerCase() !== "canal") continue;
      const a = this.plotById.get(rt.from_region);
      const b = this.plotById.get(rt.to_region);
      if (!a || !b) continue;
      this._drawStoneConduitPipe(ctx, [{ x: a.cx, y: a.cy + 4 }, { x: b.cx, y: b.cy + 4 }], frame2, true);
    }

    // 4. Per-region stone conduit pipes (Sluice -> Granary/Hold), ghosted silhouettes, & Secret Hoard Vaults!
    for (const pl of this.plots) {
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      const wt = clamp(numVal(r.hidden?.["eco.water_table"]) ?? 0.5, 0, 1);
      const struct = plotStructures.get(pl.id);
      const [slx, sly] = struct.sluiceCoord;
      const sluiceWp = tileToWorld(pl.tx0 + slx, pl.ty0 + sly, pl.elev);
      const holdWp = tileToWorld(pl.tx0 + 2, pl.ty0 + 2, pl.elev);

      ctx.save();
      if (dimmed) ctx.globalAlpha = 0.34;

      // Pre-collapse stone conduit pipe linking Sluice -> Granary -> Hold
      for (const [gx, gy] of struct.granaryCoords) {
        const granWp = tileToWorld(pl.tx0 + gx, pl.ty0 + gy, pl.elev);
        const elbowWp = tileToWorld(pl.tx0 + gx, pl.ty0 + sly, pl.elev);
        this._drawStoneConduitPipe(ctx, [sluiceWp, elbowWp, granWp], frame2, wt > 0.14);
        if (gx !== 2 || gy !== 2) {
          this._drawStoneConduitPipe(ctx, [granWp, holdWp], frame2, wt > 0.14);
        }
      }

      // Ghosted X-ray surface silhouettes (Hold + Sluice) for crisp orientation
      ctx.save();
      ctx.globalAlpha = dimmed ? 0.10 : 0.22;
      ctx.drawImage(atlas.getHoldSprite(this._actorColor(r.controller), 0), Math.round(holdWp.x - 24), Math.round(holdWp.y - 33));
      ctx.drawImage(atlas.buildings.sluice_ok, Math.round(sluiceWp.x - 24), Math.round(sluiceWp.y - 33));
      ctx.restore();

      // Pulsing Crimson Secret Skimming Vault chests/crates sized by region.secret_stash_food!
      const stash = r.secret_stash_food || 0;
      const regDiffs = diffByReg.get(r.id) || [];
      const flags = this._isSkimmingOrDeceived(r, regDiffs);
      if (stash > 0 || flags.skimming || flags.deceived) {
        const vaultWp = tileToWorld(pl.tx0 + 3, pl.ty0 + 2, pl.elev);
        this._drawHoardVault(
          ctx,
          vaultWp.x,
          vaultWp.y,
          stash,
          frame2,
          pulse,
          true,
          "! SKIM VAULT"
        );
        this.entityHitboxes.push({
          kind: "hoard_vault",
          id: r.id,
          x: Math.round(vaultWp.x - 18),
          y: Math.round(vaultWp.y - 28),
          w: 36,
          h: 34,
          glyph: "secret_stash",
          label: stash > 0 ? `Secret Vault (HOARD: ${stash}f)` : "Suspected Skimming Vault",
          detail: stash > 0
            ? `${r.name} officials hide ${stash} skimmed food underground — dispatch Auditor to seize`
            : `${r.name} ledger discrepancy — suspected skimming vault`,
          regionId: r.id,
          raw: r,
        });
      }

      ctx.restore();
    }

    // 5. Floating region nameplates
    for (const pl of this.plots) {
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      this._drawRegionNameplate(ctx, pl, diffByReg.get(r.id) || [], dimmed);
    }
  }

  _drawDiamondFill(ctx, cx, cy, fillStyle) {
    ctx.fillStyle = fillStyle;
    ctx.beginPath();
    ctx.moveTo(cx, cy - TILE_H / 2);
    ctx.lineTo(cx + TILE_W / 2, cy);
    ctx.lineTo(cx, cy + TILE_H / 2);
    ctx.lineTo(cx - TILE_W / 2, cy);
    ctx.closePath();
    ctx.fill();
  }

  _drawPlotPerimeterEdges(ctx, cx, cy, lx, ly, strokeStyle, lineWidth) {
    ctx.strokeStyle = strokeStyle;
    ctx.lineWidth = lineWidth;
    ctx.beginPath();
    // NW edge (ly === 0)
    if (ly === 0) {
      ctx.moveTo(cx - TILE_W / 2, cy);
      ctx.lineTo(cx, cy - TILE_H / 2);
    }
    // NE edge (lx === 4)
    if (lx === 4) {
      ctx.moveTo(cx, cy - TILE_H / 2);
      ctx.lineTo(cx + TILE_W / 2, cy);
    }
    // SE edge (ly === 4)
    if (ly === 4) {
      ctx.moveTo(cx + TILE_W / 2, cy);
      ctx.lineTo(cx, cy + TILE_H / 2);
    }
    // SW edge (lx === 0)
    if (lx === 0) {
      ctx.moveTo(cx, cy + TILE_H / 2);
      ctx.lineTo(cx - TILE_W / 2, cy);
    }
    ctx.stroke();
  }

  _drawWorldOverlayTint(ctx, cx, cy, r, info) {
    const ov = this.overlay;
    if (ov === "terrain") return;

    if (ov === "salinity") {
      const s = clamp(info.sal, 0, 1);
      const col = s >= 0.62
        ? `rgba(226, 72, 64, ${(0.28 + s * 0.28).toFixed(2)})`
        : s >= 0.45
        ? `rgba(235, 178, 80, ${(0.22 + s * 0.2).toFixed(2)})`
        : `rgba(110, 165, 110, 0.14)`;
      this._drawDiamondFill(ctx, cx, cy, col);
      return;
    }

    if (ov === "water") {
      const w = clamp(info.wt, 0, 1);
      const col = w <= 0.25
        ? "rgba(186, 82, 52, 0.36)"
        : w <= 0.42
        ? "rgba(196, 152, 74, 0.26)"
        : `rgba(46, 176, 188, ${(0.22 + w * 0.36).toFixed(2)})`;
      this._drawDiamondFill(ctx, cx, cy, col);
      return;
    }

    if (ov === "unrest") {
      const u = clamp(info.unr, 0, 1);
      const col = u >= 0.65
        ? `rgba(235, 68, 60, ${(0.34 + 0.16 * info.pulse).toFixed(2)})`
        : u >= 0.40
        ? "rgba(232, 158, 52, 0.30)"
        : "rgba(92, 148, 86, 0.14)";
      this._drawDiamondFill(ctx, cx, cy, col);
      return;
    }

    if (ov === "market") {
      const fp = r.market?.food_price ?? numVal(r.measured?.["market.food_price"]) ?? 1.0;
      const col = fp > 2.2
        ? "rgba(230, 68, 62, 0.38)"
        : fp >= 1.3
        ? "rgba(236, 180, 58, 0.30)"
        : "rgba(104, 176, 90, 0.22)";
      this._drawDiamondFill(ctx, cx, cy, col);
      return;
    }

    if (ov === "creed") {
      const cCol = creedColor(r.dominant_creed);
      const isMinorityCorner = (r.minority_share || 0) > 0.2 && info.lx === 4 && info.ly === 0;
      this._drawDiamondFill(ctx, cx, cy, hexToRgba(isMinorityCorner ? "#fff0c2" : cCol, isMinorityCorner ? 0.48 : 0.34));
      return;
    }

    if (ov === "belief") {
      const hasDec = info.regDiffs.some((d) => d.category === "deceived");
      const hasStale = info.regDiffs.some((d) => d.category === "stale");
      const hasBlind = info.regDiffs.some((d) => d.category === "blind");
      const mkt = r.market;
      const priceFog = mkt && Math.abs((mkt.food_price ?? 1) - (mkt.official_food_price ?? mkt.food_price ?? 1)) > 0.35;
      if (hasDec || (this.lens === "god" && priceFog)) {
        this._drawDiamondFill(ctx, cx, cy, `rgba(198, 54, 118, ${(0.30 + 0.12 * info.pulse).toFixed(2)})`);
      } else if (hasStale) {
        // Sepia aging parchment wash on stale provinces
        this._drawDiamondFill(ctx, cx, cy, "rgba(196, 152, 78, 0.34)");
      } else if (hasBlind) {
        this._drawDiamondFill(ctx, cx, cy, "rgba(18, 18, 26, 0.56)");
      } else if (this.lens !== "god") {
        this._drawDiamondFill(ctx, cx, cy, "rgba(68, 176, 162, 0.18)");
      }
    }
  }

  _drawWorldRoutes(ctx, frame2) {
    const routes = this.world?.routes || [];
    for (const rt of routes) {
      const a = this.plotById.get(rt.from_region);
      const b = this.plotById.get(rt.to_region);
      if (!a || !b) continue;

      const kind = String(rt.route_kind || "road").toLowerCase();
      const haz = rt.hazard ?? 0;

      // Connect plot centers cleanly with subtle dark casing + surface ribbon
      ctx.save();
      ctx.lineCap = "round";

      // Under-shadow casing
      ctx.strokeStyle = "rgba(14, 11, 8, 0.8)";
      ctx.lineWidth = kind === "canal" ? 6 : 4.5;
      ctx.beginPath();
      ctx.moveTo(a.cx, a.cy + 4);
      ctx.lineTo(b.cx, b.cy + 4);
      ctx.stroke();

      if (kind === "canal") {
        ctx.strokeStyle = "#359489";
        ctx.lineWidth = 3.5;
        ctx.beginPath();
        ctx.moveTo(a.cx, a.cy + 4);
        ctx.lineTo(b.cx, b.cy + 4);
        ctx.stroke();
        // Shimmering dashed water glints
        ctx.strokeStyle = "#7fe6d8";
        ctx.lineWidth = 1.4;
        ctx.setLineDash([4, 8]);
        ctx.lineDashOffset = -frame2 * 6;
        ctx.beginPath();
        ctx.moveTo(a.cx, a.cy + 4);
        ctx.lineTo(b.cx, b.cy + 4);
        ctx.stroke();
      } else if (kind === "road") {
        ctx.strokeStyle = haz > 0.45 ? "#c96244" : "#b89361";
        ctx.lineWidth = 2.6;
        ctx.beginPath();
        ctx.moveTo(a.cx, a.cy + 4);
        ctx.lineTo(b.cx, b.cy + 4);
        ctx.stroke();
      } else {
        // pass, salt_flat, spore_trail
        ctx.strokeStyle =
          haz > 0.45 ? "#d95b4e" :
          kind === "spore_trail" ? "#9c70c2" :
          kind === "salt_flat" ? "#cfc3a9" : "#80776c";
        ctx.lineWidth = 2;
        ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.moveTo(a.cx, a.cy + 4);
        ctx.lineTo(b.cx, b.cy + 4);
        ctx.stroke();
      }
      ctx.restore();
    }
  }

  _resolveEntityPos(loc, slotIdx, slotBuckets) {
    if (!loc) return null;
    if (loc.kind === "on_route") {
      const a = this.plotById.get(loc.from);
      const b = this.plotById.get(loc.to);
      if (a && b) {
        const t = clamp((loc.progress + 0.5) / Math.max(1, loc.total), 0.15, 0.85);
        const key = `r:${Math.min(loc.from, loc.to)}:${Math.max(loc.from, loc.to)}`;
        const count = slotBuckets.get(key) || 0;
        slotBuckets.set(key, count + 1);
        const perpX = -(b.cy - a.cy);
        const perpY = b.cx - a.cx;
        const len = Math.hypot(perpX, perpY) || 1;
        const jitter = (count === 0 ? 0 : (count % 2 === 1 ? 1 : -1) * Math.ceil(count / 2) * 11);
        return {
          x: a.cx + (b.cx - a.cx) * t + (perpX / len) * jitter,
          y: a.cy + (b.cy - a.cy) * t + (perpY / len) * jitter,
          regionId: t >= 0.5 ? loc.to : loc.from,
        };
      }
    }
    const rid = loc.regionId ?? loc.from ?? loc.to;
    const pl = this.plotById.get(rid);
    if (!pl) return null;
    const key = `p:${rid}`;
    const idx = slotBuckets.get(key) || 0;
    slotBuckets.set(key, idx + 1);
    const offsets = [
      [26, 8],
      [-26, 8],
      [18, 22],
      [-18, 22],
      [34, -4],
      [-34, -4],
    ];
    const [ox, oy] = offsets[idx % offsets.length];
    return { x: pl.cx + ox, y: pl.cy + oy, regionId: rid };
  }

  _drawWorldEntities(ctx, frame2, pulse, hl) {
    this.entityHitboxes = [];
    const atlas = this.atlas;
    const w = this.world;
    const slots = new Map();

    const stamp = (sprite, pos, meta) => {
      if (!sprite || !pos) return;
      const sx = Math.round(pos.x - 12);
      const sy = Math.round(pos.y - 18);
      // Soft ground shadow ellipse
      ctx.fillStyle = "rgba(8, 6, 4, 0.45)";
      ctx.beginPath();
      ctx.ellipse(pos.x, pos.y + 2, 7, 3.5, 0, 0, Math.PI * 2);
      ctx.fill();

      ctx.drawImage(sprite, sx, sy);

      if (hl && meta.glyph && hl.has(meta.glyph)) {
        this._drawPulseRing(ctx, pos.x, pos.y - 6, 14, `rgba(240, 196, 81, ${(0.55 + 0.45 * pulse).toFixed(2)})`);
      }

      this.entityHitboxes.push({
        ...meta,
        x: sx - 2,
        y: sy - 2,
        w: 28,
        h: 26,
        regionId: pos.regionId,
      });
    };

    // Caravans
    for (const c of w.caravans || []) {
      const pos = this._resolveEntityPos(parseLocation(c.location), 0, slots);
      stamp(atlas.entities.caravan[frame2], pos, {
        kind: "caravan",
        id: c.id,
        glyph: "♦",
        label: `Caravan e${c.id}`,
        detail: `Supply convoy owned by actor e${c.owner_actor_id}`,
        raw: c,
      });
    }

    // Armies
    for (const a of w.armies || []) {
      const pos = this._resolveEntityPos(parseLocation(a.location), 0, slots);
      const col = this._actorColor(a.owner_actor_id);
      stamp(atlas.getArmySprite(col, frame2), pos, {
        kind: "army",
        id: a.id,
        glyph: "⚔",
        label: a.name || `Army e${a.id}`,
        detail: `Strength ${a.strength} · morale ${Math.round((a.morale ?? 1) * 100)}%`,
        raw: a,
      });
    }

    // Refugees
    for (const rw of w.refugees || []) {
      const pos = this._resolveEntityPos(parseLocation(rw.location), 0, slots);
      const infected = Boolean(rw.carries_spore_cough);
      const spr = infected ? atlas.entities.refugee_infected[frame2] : atlas.entities.refugee[frame2];
      stamp(spr, pos, {
        kind: "refugee",
        id: rw.id,
        glyph: "☻",
        label: infected
          ? `☣ Infected Refugees (${rw.size} ${rw.profession})`
          : `Refugees (${rw.size} ${rw.profession})`,
        detail: `${rw.origin_name || `e${rw.origin_region}`} → ${rw.dest_name || `e${rw.dest_region}`}${infected ? " · ☣ CARRIES SPORE-COUGH" : ""}`,
        raw: rw,
      });
      if (infected && pos) {
        this._drawInfectedRefugeeAura(ctx, pos.x, pos.y - 6, pulse);
      }
    }

    // Operatives
    for (const o of w.operatives || []) {
      const pos = this._resolveEntityPos(parseLocation(o.location), 0, slots);
      stamp(atlas.entities.operative[frame2], pos, {
        kind: "operative",
        id: o.id,
        glyph: "?",
        label: `${o.kind} e${o.id}`,
        detail: o.spy_mode ? `Mode: ${o.spy_mode}` : "Field audit / recon",
        raw: o,
      });
    }

    // Couriers (drawn last so clickable on top!)
    for (const co of w.couriers || []) {
      const pos = this._resolveEntityPos(parseLocation(co.location), 0, slots);
      const dip = !co.is_bureaucratic;
      const sprite = dip ? atlas.entities.courier_dip[frame2] : atlas.entities.courier_bur[frame2];
      stamp(sprite, pos, {
        kind: "courier",
        id: co.id,
        glyph: "✉",
        label: dip ? `Diplomatic Courier e${co.id}` : `Bureaucratic Courier e${co.id}`,
        detail: co.payload?.subject || "Sealed dispatch in flight",
        raw: co,
      });
    }
  }

  _drawSporeMotes(ctx, cx, cy, seedId, density, ts) {
    const count = Math.min(10, Math.max(3, Math.round(density * 11)));
    for (let i = 0; i < count; i++) {
      const h = hashInt(seedId * 97 + i * 37);
      const phase = ((ts / 1400) + (h % 100) / 100) % 1;
      const ox = ((h % 96) - 48) + Math.sin(ts / 600 + i) * 5;
      const oy = 16 - phase * 42 + (((h >> 8) % 24) - 12);
      const alpha = Math.sin(phase * Math.PI) * 0.85;
      ctx.fillStyle = i % 3 === 0
        ? `rgba(196, 134, 240, ${alpha.toFixed(2)})`
        : `rgba(242, 198, 86, ${alpha.toFixed(2)})`;
      ctx.fillRect(Math.round(cx + ox), Math.round(cy + oy), 2, 2);
    }
  }

  _drawGlassStorm(ctx, cx, cy, seedId, ts) {
    ctx.save();
    const phase = Math.floor(ts / 110);
    for (let i = 0; i < 6; i++) {
      const h = hashInt(seedId * 53 + i * 19 + phase);
      const sx = cx - 44 + (h % 88);
      const sy = cy - 36 + ((h >> 7) % 44);
      ctx.strokeStyle = i === 0 ? "rgba(255, 244, 156, 0.85)" : "rgba(218, 206, 184, 0.45)";
      ctx.lineWidth = i === 0 ? 1.5 : 1;
      ctx.beginPath();
      ctx.moveTo(sx, sy);
      ctx.lineTo(sx - 12, sy + 14);
      ctx.stroke();
    }
    ctx.restore();
  }

  _drawPulseRing(ctx, cx, cy, r, color) {
    ctx.save();
    ctx.strokeStyle = color;
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.ellipse(cx, cy, r, r * 0.5, 0, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
  }

  _drawStoneConduitPipe(ctx, points, frame2, activeWater = true) {
    if (!points || points.length < 2) return;
    ctx.save();
    ctx.lineCap = "round";
    ctx.lineJoin = "round";

    const trace = () => {
      ctx.beginPath();
      ctx.moveTo(points[0].x, points[0].y);
      for (let i = 1; i < points.length; i++) {
        ctx.lineTo(points[i].x, points[i].y);
      }
    };

    // Deep trench casing
    ctx.strokeStyle = "rgba(8, 10, 15, 0.92)";
    ctx.lineWidth = 8.5;
    trace();
    ctx.stroke();

    // Dressed pre-collapse masonry conduit walls
    ctx.strokeStyle = "#6e685c";
    ctx.lineWidth = 6;
    trace();
    ctx.stroke();

    // Cut-stone masonry joint ticks
    ctx.strokeStyle = "#9e9684";
    ctx.lineWidth = 4.6;
    ctx.setLineDash([5, 5]);
    trace();
    ctx.stroke();
    ctx.setLineDash([]);

    // Inner glowing verdigris water core
    ctx.strokeStyle = activeWater ? "#269e8f" : "#3a352e";
    ctx.lineWidth = 2.6;
    trace();
    ctx.stroke();

    if (activeWater) {
      ctx.strokeStyle = "#88fff2";
      ctx.lineWidth = 1.4;
      ctx.setLineDash([4, 7]);
      ctx.lineDashOffset = -frame2 * 5;
      trace();
      ctx.stroke();
    }

    // Stone junction collars at each node
    for (const pt of points) {
      ctx.fillStyle = "#8f8778";
      ctx.fillRect(Math.round(pt.x - 3), Math.round(pt.y - 3), 6, 6);
      ctx.fillStyle = activeWater ? "#7ef5e7" : "#4a433a";
      ctx.fillRect(Math.round(pt.x - 1), Math.round(pt.y - 1), 2, 2);
    }

    ctx.restore();
  }

  _drawHoardVault(ctx, wx, wy, stashFood, frame2, pulse, showLabel = true, fallbackLabel = "! HIDDEN VAULT") {
    const stash = Math.max(0, Math.round(stashFood || 0));
    const glowAlpha = (0.45 + 0.35 * pulse).toFixed(2);
    this._drawDiamondFill(ctx, wx, wy, `rgba(230, 48, 44, ${glowAlpha})`);
    const ringR = stash >= 100 ? 22 : stash >= 30 ? 18 : 14;
    this._drawPulseRing(ctx, wx, wy, ringR + pulse * 6, `rgba(255, 96, 90, ${(0.55 + 0.45 * pulse).toFixed(2)})`);

    const vaultSprite = this.atlas.getHoardVaultSprite(Math.max(stash, 10), frame2);
    ctx.drawImage(vaultSprite, Math.round(wx - 16), Math.round(wy - 24));

    if (showLabel) {
      const msg = stash > 0 ? `HOARD: ${stash}f` : fallbackLabel;
      ctx.save();
      ctx.font = '700 9.5px "JetBrains Mono", monospace';
      const tw = ctx.measureText(msg).width + 10;
      const bx = Math.round(wx - tw / 2);
      const by = Math.round(wy - 39);
      ctx.fillStyle = "rgba(68, 12, 14, 0.94)";
      ctx.fillRect(bx, by, tw, 15);
      ctx.strokeStyle = "#ff5c57";
      ctx.lineWidth = 1;
      ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 14);
      ctx.fillStyle = "#ffd6d4";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(msg, bx + tw / 2, by + 8);
      ctx.restore();
    }
  }

  _drawContagionHaze(ctx, cx, cy, seedId, ticks, ts, scale = 1) {
    const pulse = 0.5 + 0.5 * Math.sin(ts / 260 + seedId);
    ctx.save();
    // Pulsing sickly green-violet mist ellipse over the province
    const rx = 54 * scale;
    const ry = 27 * scale;
    const grad = ctx.createRadialGradient(cx, cy - 4, 4, cx, cy - 4, rx);
    grad.addColorStop(0, `rgba(128, 224, 68, ${(0.22 + 0.12 * pulse).toFixed(2)})`);
    grad.addColorStop(0.55, `rgba(164, 72, 224, ${(0.18 + 0.10 * pulse).toFixed(2)})`);
    grad.addColorStop(1, "rgba(120, 48, 168, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.ellipse(cx, cy - 4, rx, ry, 0, 0, Math.PI * 2);
    ctx.fill();

    // Rising toxic green & violet spore-cough clouds
    const count = Math.round(10 * scale);
    for (let i = 0; i < count; i++) {
      const h = hashInt(seedId * 131 + i * 47);
      const phase = ((ts / 1300) + (h % 100) / 100) % 1;
      const spreadX = 82 * scale;
      const ox = ((h % spreadX) - spreadX / 2) + Math.sin(ts / 500 + i) * 5;
      const oy = 14 * scale - phase * 42 * scale + (((h >> 8) % 20) - 10);
      const alpha = Math.sin(phase * Math.PI) * 0.9;
      ctx.fillStyle = i % 2 === 0
        ? `rgba(156, 245, 86, ${alpha.toFixed(2)})`
        : `rgba(198, 112, 255, ${alpha.toFixed(2)})`;
      ctx.fillRect(Math.round(cx + ox), Math.round(cy + oy), 3, 2);
    }

    // Crisp pulsing ☣ contagion pill overhead
    const tag = `☣ ${ticks}t`;
    ctx.font = '700 9.5px "JetBrains Mono", monospace';
    const tw = ctx.measureText(tag).width + 8;
    const bx = Math.round(cx - tw / 2);
    const by = Math.round(cy - 44 * Math.min(scale, 1.35));
    ctx.fillStyle = "rgba(24, 34, 18, 0.92)";
    ctx.fillRect(bx, by, tw, 14);
    ctx.strokeStyle = pulse > 0.5 ? "#9cf558" : "#c778ff";
    ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 13);
    ctx.fillStyle = "#b8ff78";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(tag, bx + tw / 2, by + 7.5);
    ctx.restore();
  }

  _drawInfectedRefugeeAura(ctx, x, y, pulse) {
    ctx.save();
    // Pulsing green-violet biohazard aura around refugee sprite
    ctx.strokeStyle = `rgba(148, 242, 78, ${(0.55 + 0.4 * pulse).toFixed(2)})`;
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.ellipse(x, y + 3, 12 + pulse * 3, 6 + pulse * 1.5, 0, 0, Math.PI * 2);
    ctx.stroke();

    ctx.strokeStyle = `rgba(186, 98, 245, ${(0.45 + 0.35 * (1 - pulse)).toFixed(2)})`;
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    ctx.ellipse(x, y + 3, 15 + (1 - pulse) * 2, 7.5 + (1 - pulse), 0, 0, Math.PI * 2);
    ctx.stroke();

    // Floating ☣ biohazard icon above refugee sprite
    ctx.font = '700 10px "JetBrains Mono", monospace';
    ctx.fillStyle = "#182412";
    ctx.fillRect(Math.round(x - 6), Math.round(y - 24), 12, 12);
    ctx.strokeStyle = "#a8ff62";
    ctx.lineWidth = 1;
    ctx.strokeRect(Math.round(x - 6) + 0.5, Math.round(y - 24) + 0.5, 11, 11);
    ctx.fillStyle = "#b8ff78";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText("☣", x, y - 17.5);
    ctx.restore();
  }

  _drawLootEmbers(ctx, cx, cy, seedId, ts, scale = 1) {
    const flicker = 0.5 + 0.5 * Math.sin(ts / 95 + seedId * 3);
    ctx.save();
    // Warm amber/crimson loot glow near granaries
    const grad = ctx.createRadialGradient(cx, cy, 2, cx, cy, 34 * scale);
    grad.addColorStop(0, `rgba(255, 108, 42, ${(0.30 + 0.16 * flicker).toFixed(2)})`);
    grad.addColorStop(0.6, `rgba(220, 38, 38, ${(0.14 + 0.10 * flicker).toFixed(2)})`);
    grad.addColorStop(1, "rgba(220, 38, 38, 0)");
    ctx.fillStyle = grad;
    ctx.beginPath();
    ctx.ellipse(cx, cy, 34 * scale, 18 * scale, 0, 0, Math.PI * 2);
    ctx.fill();

    // Flickering rising amber & crimson embers
    const count = Math.round(12 * scale);
    for (let i = 0; i < count; i++) {
      const h = hashInt(seedId * 193 + i * 59);
      const phase = ((ts / 780) + (h % 100) / 100) % 1;
      const spread = 46 * scale;
      const ox = ((h % spread) - spread / 2) + Math.sin(ts / 190 + i * 2.1) * 4;
      const oy = 8 * scale - phase * 44 * scale;
      const alpha = (1 - phase) * (0.65 + 0.35 * (((Math.floor(ts / 85) + i) & 1)));
      ctx.fillStyle = i % 3 === 0
        ? `rgba(255, 62, 48, ${alpha.toFixed(2)})`
        : i % 3 === 1
        ? `rgba(255, 166, 46, ${alpha.toFixed(2)})`
        : `rgba(255, 228, 120, ${alpha.toFixed(2)})`;
      ctx.fillRect(Math.round(cx + ox), Math.round(cy + oy), 2, 2);
    }
    ctx.restore();
  }

  _drawRegionNameplate(ctx, pl, regDiffs, dimmed) {
    const r = pl.region;
    const fd = numVal(r.measured?.["reported_food_days"]);
    const unr = numVal(r.measured?.["unrest"]) ?? 0;
    const fp = r.market?.food_price ?? null;
    const flags = this._isSkimmingOrDeceived(r, regDiffs);

    // Choose 1 crisp, high-signal status pill
    let badgeText = fd != null ? `${fd}d` : "";
    let badgeBg = "#1b2618";
    let badgeFg = "#9ed67e";

    if (this.underground) {
      const stash = r.secret_stash_food || 0;
      const wt = clamp(numVal(r.hidden?.["eco.water_table"]) ?? 0.5, 0, 1);
      if (stash > 0) {
        badgeText = `HOARD:${stash}f`;
        badgeBg = "#6b1518";
        badgeFg = "#ffd1cf";
      } else {
        badgeText = `H2O ${Math.round(wt * 100)}%`;
        badgeBg = wt <= 0.25 ? "#4d1a16" : "#0f3338";
        badgeFg = wt <= 0.25 ? "#ff9c94" : "#80f5e8";
      }
    } else if (r.governor?.plotting_coup) {
      badgeText = "COUP!";
      badgeBg = "#7a1c19";
      badgeFg = "#fff0ee";
    } else if ((r.contagion_ticks || 0) > 0) {
      badgeText = `☣ ${r.contagion_ticks}t`;
      badgeBg = "#243618";
      badgeFg = "#b4ff70";
    } else if (flags.deceived || flags.priceFog) {
      badgeText = "FOG!";
      badgeBg = "#521a3b";
      badgeFg = "#ffb5de";
    } else if (this.overlay === "market" && fp != null) {
      badgeText = `$${fp.toFixed(1)}`;
      badgeBg = fp > 2.2 ? "#591918" : fp >= 1.3 ? "#473512" : "#1b2618";
      badgeFg = fp > 2.2 ? "#ff9892" : fp >= 1.3 ? "#ffd66b" : "#9ed67e";
    } else if (unr >= 0.65 || this.overlay === "unrest") {
      badgeText = unr >= 0.65 ? "UNR!" : `${Math.round(unr * 100)}%`;
      badgeBg = unr >= 0.65 ? "#5c1918" : unr >= 0.40 ? "#473512" : "#1b2618";
      badgeFg = unr >= 0.65 ? "#ff948f" : unr >= 0.40 ? "#ffd66b" : "#9ed67e";
    } else if (fd != null && fd < 10) {
      badgeText = `${fd}d!`;
      badgeBg = "#5c1918";
      badgeFg = "#ff948f";
    } else if (fd != null && fd < 18) {
      badgeText = `${fd}d`;
      badgeBg = "#473512";
      badgeFg = "#ffd66b";
    }

    ctx.save();
    if (dimmed) ctx.globalAlpha = 0.38;
    ctx.font = '700 10px "JetBrains Mono", monospace';
    const nameW = ctx.measureText(r.name).width;
    const badgeW = badgeText ? ctx.measureText(badgeText).width + 8 : 0;
    const totalW = Math.ceil(nameW + (badgeW ? badgeW + 6 : 0) + 12);
    const boxH = 16;
    const bx = Math.round(pl.cx - totalW / 2);
    const by = Math.round(pl.cy + 42);

    const fCol = this._actorColor(r.controller);
    const isSel = this.selectedRegionId === r.id;

    // Pixel-framed parchment/terminal plate
    ctx.fillStyle = "rgba(13, 11, 9, 0.90)";
    ctx.fillRect(bx, by, totalW, boxH);
    ctx.strokeStyle = isSel ? "#ffe58f" : fCol;
    ctx.lineWidth = isSel ? 1.5 : 1;
    ctx.strokeRect(bx + 0.5, by + 0.5, totalW - 1, boxH - 1);

    // Left faction color bar
    ctx.fillStyle = fCol;
    ctx.fillRect(bx + 1, by + 1, 3, boxH - 2);

    // Region name
    ctx.fillStyle = "#efe5cf";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(r.name, bx + 7, by + boxH / 2 + 0.5);

    // Crisp status badge
    if (badgeText) {
      const px0 = bx + Math.ceil(nameW) + 11;
      ctx.fillStyle = badgeBg;
      ctx.fillRect(px0, by + 2, badgeW, boxH - 4);
      ctx.fillStyle = badgeFg;
      ctx.textAlign = "center";
      ctx.fillText(badgeText, px0 + badgeW / 2, by + boxH / 2 + 0.5);
    }
    ctx.restore();
  }

  // =========================================================================
  // SCALE 2: 16×16 ISOMETRIC LOCAL DISTRICT DIORAMA + [U] UNDERGROUND CUTAWAY
  // =========================================================================
  _renderDistrict(ctx, ts) {
    const r = this._regionById(this.districtRegionId);
    if (!r) return;
    if (this.underground) {
      this._renderDistrictUnderground(ctx, r, ts);
    } else {
      this._renderDistrictSurface(ctx, r, ts);
    }
  }

  _districtElevation(gx, gy) {
    // Elevated Citadel Ridge at (4..10, 3..7), middle terrace, lower irrigated canal valley (gy >= 10)
    if (gx >= 5 && gx <= 9 && gy >= 4 && gy <= 7) return 2;
    if (gx >= 4 && gx <= 10 && gy >= 3 && gy <= 8) return 1;
    if (gy === 10) return 0; // canal trough
    return 0;
  }

  _renderDistrictSurface(ctx, r, ts) {
    const atlas = this.atlas;
    const frame2 = (this.animTick >> 2) & 1;
    const pulse = 0.5 + 0.5 * Math.sin(ts / 240);
    const fCol = this._actorColor(r.controller);
    const sal = numVal(r.hidden?.["eco.salinity"]) ?? 0;
    const wt = numVal(r.hidden?.["eco.water_table"]) ?? 0.5;
    const sp = numVal(r.hidden?.["eco.spore_density"]) ?? 0;
    const fd = numVal(r.measured?.["reported_food_days"]);
    const farmHealthy = sal < 0.54 && wt > 0.30 && (fd == null || fd >= 12);

    const diffByReg = this._diffMapForRegions();
    const lootedMap = this._recentlyLootedRegions();
    const regDiffs = diffByReg.get(r.id) || [];
    const flags = this._isSkimmingOrDeceived(r, regDiffs);

    // Map regional site types
    const siteList = r.sites || [];
    const sluiceSite = siteList.find((s) => String(s.kind).toLowerCase() === "sluice");
    const archiveSite = siteList.find((s) => String(s.kind).toLowerCase() === "archive");
    const shrineSite = siteList.find((s) => String(s.kind).toLowerCase() === "shrine");
    const ruinSite = siteList.find((s) => ["ruin", "vault"].includes(String(s.kind).toLowerCase()));

    // Pre-assign district buildings by (gx, gy)
    const buildings = new Map();
    buildings.set("7,5", { kind: "hold", glyph: "⌂", label: `${r.name} Hold`, detail: "Regional citadel & governor's seat" });
    buildings.set("5,5", { kind: "granary", glyph: "⌂", label: "West Granary Silos", detail: `True food reserves: ${fd ?? "—"} days`, foodDays: fd });
    buildings.set("6,4", { kind: "granary", glyph: "⌂", label: "North Granary Silos", detail: flags.skimming ? "Discrepancy detected vs reported ledger!" : `Food reserves: ${fd ?? "—"} days`, foodDays: fd, ghost: flags.skimming });
    if (archiveSite || (r.pop_cohorts || []).some((c) => (c.literacy ?? 0) > 0.35)) {
      buildings.set("9,5", { kind: "archive", glyph: "▤", label: archiveSite?.name || "District Scriptorium", detail: "Regional archive & ledger records" });
    }
    buildings.set("3,10", {
      kind: (sluiceSite && (sluiceSite.integrity ?? 1) < 0.55) ? "sluice_damaged" : "sluice_ok",
      glyph: "≡",
      label: sluiceSite?.name || "District Canal Sluice",
      detail: sluiceSite ? `Integrity ${Math.round((sluiceSite.integrity ?? 1) * 100)}%` : "Irrigation intake gate",
    });
    if (shrineSite) {
      buildings.set("12,5", { kind: "shrine", glyph: "†", label: shrineSite.name, detail: "Spore Clergy devotional hub" });
    }
    if (ruinSite) {
      buildings.set("13,12", { kind: "ruin", glyph: "Ω", label: ruinSite.name, detail: "Pre-collapse obsidian ruin / vault" });
    }
    buildings.set("10,8", { kind: "bazaar", glyph: "market_price", label: "District Bazaar", detail: r.market ? `Street food $${r.market.food_price.toFixed(2)}` : "Local trade stalls" });
    buildings.set("11,8", { kind: "bazaar", glyph: "market_price", label: "South Market Stall", detail: flags.priceFog ? "Official price contradicts street price!" : "Regional grain & salvage exchange" });

    // Build hit-test tiles & draw 16×16 in exact painter's order (gx + gy)
    this.districtHitTiles = [];
    const hoveredTileKey = this.hoveredHit?.kind === "district_tile" ? `${this.hoveredHit.gx},${this.hoveredHit.gy}` : null;

    for (let sum = 0; sum <= 30; sum++) {
      for (let gx = 0; gx < 16; gx++) {
        const gy = sum - gx;
        if (gy < 0 || gy >= 16) continue;

        const elev = this._districtElevation(gx, gy);
        const wp = tileToWorld(gx, gy, elev);
        const drawX = Math.round(wp.x - TILE_W / 2);
        const drawY = Math.round(wp.y - TILE_H / 2);
        const key = `${gx},${gy}`;

        const variant = hashInt(r.id * 41 + gx * 13 + gy * 29) % 3;
        const tileBiome = gy === 10 ? "sluice_valley" : r.biome_tag;
        ctx.drawImage(atlas.getBiomeTile(tileBiome, variant), drawX, drawY);

        let tileMeta = {
          gx,
          gy,
          wx: wp.x,
          wy: wp.y,
          elev,
          kind: "terrain",
          glyph: null,
          label: `${r.name} [${gx},${gy}]`,
          detail: `${r.biome_tag.replaceAll("_", " ")} terrain`,
        };

        // Central animated water canal cutting across gy === 10
        if (gy === 10) {
          ctx.drawImage(atlas.decals.water_canal[frame2], drawX, drawY);
          tileMeta.kind = "canal";
          tileMeta.glyph = "~";
          tileMeta.label = "District Irrigation Canal";
          tileMeta.detail = `Aquifer level ${Math.round(wt * 100)}%`;
        }

        // Irrigated terraced farm plots bordering the canal (gy 11..14, gx 1..9)
        const isFarm = gy >= 11 && gy <= 14 && gx >= 1 && gx <= 9 && gx !== 5;
        if (isFarm) {
          ctx.drawImage(atlas.decals[farmHealthy ? "farm_healthy" : "farm_withered"], drawX, drawY);
          tileMeta.kind = "farm";
          tileMeta.glyph = "Food Days";
          tileMeta.label = farmHealthy ? "Irrigated Crop Terraces" : "Parched / Salt-Stressed Crops";
          tileMeta.detail = `Food ${fd ?? "—"}d · Salinity ${sal.toFixed(2)}`;
        }

        // Creeping salt crust proportional to real eco.salinity
        const saltSeed = (hashInt(r.id * 17 + gx * 53 + gy * 71) % 100) / 100;
        if (sal >= 0.35 && gy !== 10 && saltSeed < (sal - 0.28) * 1.15) {
          const tier = sal >= 0.62 ? "salt_3" : sal >= 0.48 ? "salt_2" : "salt_1";
          ctx.drawImage(atlas.decals[tier], drawX, drawY);
        }

        // Outer district faction perimeter border
        if (gx === 0 || gx === 15 || gy === 0 || gy === 15) {
          ctx.strokeStyle = hexToRgba(fCol, 0.55);
          ctx.lineWidth = 1.4;
          ctx.beginPath();
          if (gy === 0) { ctx.moveTo(wp.x - TILE_W / 2, wp.y); ctx.lineTo(wp.x, wp.y - TILE_H / 2); }
          if (gx === 15) { ctx.moveTo(wp.x, wp.y - TILE_H / 2); ctx.lineTo(wp.x + TILE_W / 2, wp.y); }
          if (gy === 15) { ctx.moveTo(wp.x + TILE_W / 2, wp.y); ctx.lineTo(wp.x, wp.y + TILE_H / 2); }
          if (gx === 0) { ctx.moveTo(wp.x, wp.y + TILE_H / 2); ctx.lineTo(wp.x - TILE_W / 2, wp.y); }
          ctx.stroke();
        }

        // Hover highlight on district tile
        if (hoveredTileKey === key) {
          this._drawDiamondFill(ctx, wp.x, wp.y, "rgba(255, 226, 122, 0.24)");
        }

        // Sickly violet-green spore contagion haze wash on afflicted district tiles
        if ((r.contagion_ticks || 0) > 0) {
          const cAlpha = (0.12 + 0.08 * pulse).toFixed(2);
          this._drawDiamondFill(
            ctx,
            wp.x,
            wp.y,
            ((gx + gy) & 1) === 0
              ? `rgba(124, 214, 68, ${cAlpha})`
              : `rgba(166, 78, 224, ${cAlpha})`
          );
        }

        // Stamp District Building
        const b = buildings.get(key);
        if (b) {
          let spr = null;
          if (b.kind === "hold") spr = atlas.getHoldSprite(fCol, frame2);
          else if (b.kind === "granary") spr = atlas.getGranarySprite(b.foodDays, false);
          else spr = atlas.buildings[b.kind];

          if (spr) {
            ctx.drawImage(spr, Math.round(wp.x - 24), Math.round(wp.y - 33));
          }
          // Ghosted "reported" silo silhouette + wax seal if Governor is skimming!
          if (b.ghost) {
            ctx.drawImage(atlas.getGranarySprite(60, true), Math.round(wp.x - 17), Math.round(wp.y - 38));
            ctx.drawImage(atlas.decals.wax_fog_stamp, Math.round(wp.x + 6), Math.round(wp.y - 42));
          }
          tileMeta.kind = b.kind;
          tileMeta.glyph = b.glyph;
          tileMeta.label = b.label;
          tileMeta.detail = b.detail;
        }

        this.districtHitTiles.push(tileMeta);
      }
    }

    // Town Square Crowd of animated pixel figures colored by actual pop_cohorts!
    this._drawDistrictCrowd(ctx, r, ts);

    // Bazaar Floating Price Placard
    const bazPos = tileToWorld(10.5, 8, 1);
    if (r.market) {
      const fp = r.market.food_price;
      const txt = `$${fp.toFixed(2)}${flags.priceFog ? " FOG!" : ""}`;
      ctx.save();
      ctx.font = '700 10px "JetBrains Mono", monospace';
      const tw = ctx.measureText(txt).width + 10;
      const px0 = Math.round(bazPos.x - tw / 2);
      const py0 = Math.round(bazPos.y - 44);
      ctx.fillStyle = flags.priceFog ? "#4a1414" : "rgba(18, 14, 10, 0.9)";
      ctx.fillRect(px0, py0, tw, 15);
      ctx.strokeStyle = flags.priceFog ? "#ff6b66" : "#e09a3e";
      ctx.strokeRect(px0 + 0.5, py0 + 0.5, tw - 1, 14);
      ctx.fillStyle = flags.priceFog ? "#ffb3b0" : "#ffd66b";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(txt, px0 + tw / 2, py0 + 8);
      ctx.restore();
    }

    // Perimeter Gates: arriving / departing Caravans, Refugees, Armies, Couriers
    this._drawDistrictGateEntities(ctx, r, frame2, pulse);

    // Weather, Contagion & Looting atmosphere in District Zoom too!
    const centerWp = tileToWorld(7.5, 7.5, 1);
    if (sp >= 0.42) this._drawSporeMotes(ctx, centerWp.x, centerWp.y, r.id, sp * 1.4, ts);
    if ((r.contagion_ticks || 0) > 0) {
      this._drawContagionHaze(ctx, centerWp.x, centerWp.y, r.id, r.contagion_ticks, ts, 1.7);
    }
    if (lootedMap.has(r.id)) {
      const granWp = tileToWorld(5.5, 4.5, 2);
      this._drawLootEmbers(ctx, granWp.x, granWp.y - 10, r.id, ts, 1.5);
    }
    if ((r.symptoms || []).includes("sym:glass_storm")) this._drawGlassStorm(ctx, centerWp.x, centerWp.y, r.id, ts);
    if (r.governor?.plotting_coup) {
      const holdWp = tileToWorld(7, 5, 2);
      this._drawPulseRing(ctx, holdWp.x, holdWp.y - 6, 26 + pulse * 6, `rgba(242, 72, 64, ${(0.55 + 0.45 * pulse).toFixed(2)})`);
    }
  }

  _drawDistrictCrowd(ctx, r, ts) {
    const cohorts = r.pop_cohorts || [];
    const total = Math.max(1, cohorts.reduce((acc, c) => acc + (c.size || 0), 0));
    const figList = [];
    if (cohorts.length) {
      for (const c of cohorts) {
        const share = Math.max(1, Math.round(((c.size || 0) / total) * 18));
        for (let i = 0; i < share && figList.length < 22; i++) {
          figList.push({
            color: creedColor(c.creed),
            militant: (c.militancy ?? 0) >= 0.55,
            starving: (c.need_survival ?? 1) < 0.45,
          });
        }
      }
    } else {
      for (let i = 0; i < 8; i++) {
        figList.push({ color: creedColor(r.dominant_creed), militant: false, starving: false });
      }
    }

    // Place tiny 5×9 crisp pixel citizens across Town Square (gx 6..8, gy 8..9)
    const sqOrigin = tileToWorld(7.2, 8.5, 1);
    for (let i = 0; i < figList.length; i++) {
      const f = figList[i];
      const h = hashInt(r.id * 61 + i * 23);
      const bob = ((this.animTick + i) >> 2) & 1;
      const drift = Math.sin(ts / 900 + i * 1.7) * 3;
      const fx = Math.round(sqOrigin.x + ((h % 72) - 36) + drift);
      const fy = Math.round(sqOrigin.y + (((h >> 7) % 28) - 14) - bob);

      // Shadow
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(fx, fy + 6, 4, 2);
      // Cloak colored by cohort creed
      ctx.fillStyle = "#16120e";
      ctx.fillRect(fx - 1, fy - 1, 5, 8);
      ctx.fillStyle = f.color;
      ctx.fillRect(fx, fy + 2, 3, 4);
      // Head
      ctx.fillStyle = f.starving ? "#b09a82" : "#e8cfb0";
      ctx.fillRect(fx + 1, fy, 2, 2);
      // Tiny red agitation pixel if militant!
      if (f.militant && ((this.animTick + i) & 2)) {
        ctx.fillStyle = "#ff4c45";
        ctx.fillRect(fx + 1, fy - 3, 2, 2);
      }
    }
  }

  _drawDistrictGateEntities(ctx, r, frame2, pulse = 0.5) {
    const atlas = this.atlas;
    const w = this.world;
    const westGate = tileToWorld(0.6, 7.5, 0);
    const eastGate = tileToWorld(14.6, 7.5, 0);

    const localCaravans = (w.caravans || []).filter((c) => {
      const l = parseLocation(c.location);
      return l && (l.regionId === r.id || l.from === r.id || l.to === r.id);
    });
    const localRefs = (w.refugees || []).filter((rw) => rw.origin_region === r.id || rw.dest_region === r.id);
    const localArmies = (w.armies || []).filter((a) => {
      const l = parseLocation(a.location);
      return l && (l.regionId === r.id || l.from === r.id || l.to === r.id);
    });
    const localCouriers = (w.couriers || []).filter((co) => {
      const l = parseLocation(co.location);
      return l && (l.regionId === r.id || l.from === r.id || l.to === r.id);
    });

    // Stamp arriving/departing sprites neatly at West & East perimeter gates
    let wSlot = 0;
    let eSlot = 0;
    const drawAtGate = (spr, isWest) => {
      const base = isWest ? westGate : eastGate;
      const idx = isWest ? wSlot++ : eSlot++;
      const gx = Math.round(base.x - 12 + (idx % 2) * 14);
      const gy = Math.round(base.y - 18 + Math.floor(idx / 2) * 14);
      ctx.drawImage(spr, gx, gy);
      return { gx, gy };
    };

    for (const _c of localCaravans.slice(0, 3)) drawAtGate(atlas.entities.caravan[frame2], true);
    for (const rw of localRefs.slice(0, 3)) {
      const infected = Boolean(rw.carries_spore_cough);
      const spr = infected ? atlas.entities.refugee_infected[frame2] : atlas.entities.refugee[frame2];
      const pos = drawAtGate(spr, rw.dest_region === r.id);
      if (infected) {
        this._drawInfectedRefugeeAura(ctx, pos.gx + 12, pos.gy + 12, pulse);
      }
    }
    for (const a of localArmies.slice(0, 2)) drawAtGate(atlas.getArmySprite(this._actorColor(a.owner_actor_id), frame2), false);
    for (const co of localCouriers.slice(0, 2)) {
      drawAtGate(co.is_bureaucratic ? atlas.entities.courier_bur[frame2] : atlas.entities.courier_dip[frame2], true);
    }
  }

  // -------------------------------------------------------------------------
  // SC2K [U] UNDERGROUND CUTAWAY X-RAY VIEW (16×16 DISTRICT)
  // -------------------------------------------------------------------------
  _renderDistrictUnderground(ctx, r, ts) {
    const atlas = this.atlas;
    const frame2 = (this.animTick >> 2) & 1;
    const pulse = 0.5 + 0.5 * Math.sin(ts / 260);
    const wt = clamp(numVal(r.hidden?.["eco.water_table"]) ?? 0.5, 0, 1);
    const sal = clamp(numVal(r.hidden?.["eco.salinity"]) ?? 0, 0, 1);
    const sp = clamp(numVal(r.hidden?.["eco.spore_density"]) ?? 0, 0, 1);
    const stash = r.secret_stash_food || 0;
    const diffByReg = this._diffMapForRegions();
    const flags = this._isSkimmingOrDeceived(r, diffByReg.get(r.id) || []);
    const showVault = stash > 0 || flags.skimming || flags.deceived;

    this.districtHitTiles = [];

    // 1. Subterranean dark slate strata blocks + glowing verdigris aquifer + crystalline alkali veins
    for (let sum = 0; sum <= 30; sum++) {
      for (let gx = 0; gx < 16; gx++) {
        const gy = sum - gx;
        if (gy < 0 || gy >= 16) continue;

        const elev = this._districtElevation(gx, gy);
        const wp = tileToWorld(gx, gy, elev);
        const drawX = Math.round(wp.x - TILE_W / 2);
        const drawY = Math.round(wp.y - TILE_H / 2);

        const variant = (gx + gy) % 3;
        ctx.drawImage(atlas.getBiomeTile("strata_dark", variant), drawX, drawY);

        // Glowing Verdigris Aquifer Water Layer scaled directly to real eco.water_table!
        const distFromAquifer = Math.abs(gy - 10) / 8;
        const h = (hashInt(r.id * 31 + gx * 19 + gy * 43) % 100) / 100;
        const hasWater = (gy === 10 && wt > 0.08) || (distFromAquifer < wt * 0.95 && h < wt * 0.92);
        if (hasWater) {
          const alpha = clamp(0.28 + wt * 0.54 + pulse * 0.08, 0.2, 0.88);
          this._drawDiamondFill(ctx, wp.x, wp.y, `rgba(42, 198, 178, ${alpha.toFixed(2)})`);
          // Verdigris water depth shimmer
          if (gy === 10) {
            ctx.strokeStyle = "#8bfef0";
            ctx.lineWidth = 2;
            ctx.beginPath();
            ctx.moveTo(wp.x - 14, wp.y - 6);
            ctx.lineTo(wp.x + 14, wp.y + 6);
            ctx.stroke();
          } else {
            ctx.fillStyle = `rgba(148, 255, 240, ${(0.3 + 0.35 * pulse).toFixed(2)})`;
            ctx.fillRect(Math.round(wp.x - 4 + frame2 * 2), Math.round(wp.y), 6, 1);
          }
        }

        // Creeping Crystalline White Alkali Salt Veins scaled directly to real eco.salinity!
        const saltProb = (hashInt(r.id * 73 + gx * 37 + gy * 11) % 100) / 100;
        if (sal > 0.12 && saltProb < sal * 0.88) {
          ctx.strokeStyle = sal >= 0.55 ? "rgba(255, 252, 244, 0.92)" : "rgba(232, 224, 204, 0.68)";
          ctx.lineWidth = sal >= 0.55 ? 2 : 1.25;
          ctx.beginPath();
          ctx.moveTo(wp.x - 11, wp.y - 2);
          ctx.lineTo(wp.x - 1, wp.y + 3);
          ctx.lineTo(wp.x + 11, wp.y - 3);
          ctx.stroke();
          // Crystalline white mineral glint
          ctx.fillStyle = "#ffffff";
          ctx.fillRect(Math.round(wp.x - 1), Math.round(wp.y + 2), 2, 2);
        }

        // Underground Violet / Contagion Spore Mycelia Filaments
        if ((sp >= 0.35 || (r.contagion_ticks || 0) > 0) && ((gx * 7 + gy * 13) % 5 === 0)) {
          ctx.fillStyle = (r.contagion_ticks || 0) > 0
            ? `rgba(146, 232, 74, ${(0.55 + 0.3 * pulse).toFixed(2)})`
            : `rgba(182, 114, 240, ${(0.45 + 0.3 * pulse).toFixed(2)})`;
          ctx.fillRect(Math.round(wp.x - 2), Math.round(wp.y - 1), 4, 3);
        }

        const isVaultTile = showVault && gx === 6 && gy === 5;
        this.districtHitTiles.push({
          gx,
          gy,
          wx: wp.x,
          wy: wp.y,
          elev,
          kind: isVaultTile ? "hoard_vault" : "strata",
          glyph: isVaultTile ? "secret_stash" : hasWater ? "Water Table" : "Salinity",
          label: isVaultTile
            ? (stash > 0 ? `Secret Skimming Vault (HOARD: ${stash}f)` : "Suspected Skimming Vault")
            : `Subterranean Strata [${gx},${gy}]`,
          detail: isVaultTile
            ? (stash > 0 ? `${stash} hidden skimmed food — dispatch Auditor to seize` : "Ledger discrepancy detected beneath granaries")
            : `Aquifer ${Math.round(wt * 100)}% · Salinity ${Math.round(sal * 100)}% · Spores ${Math.round(sp * 100)}%`,
        });
      }
    }

    // 2. Pre-Collapse Stone Conduit Pipes linking Sluice -> West & North Granaries -> Hold!
    const sluiceWp = tileToWorld(3, 10, 0);
    const canalElbowWp = tileToWorld(5, 10, 0);
    const terraceRiseWp = tileToWorld(5, 8, 1);
    const westGranWp = tileToWorld(5, 5, 2);
    const northGranWp = tileToWorld(6, 4, 2);
    const holdWp = tileToWorld(7, 5, 2);
    const eastCanalWp = tileToWorld(12, 10, 0);

    const conduitActive = wt > 0.14;
    this._drawStoneConduitPipe(ctx, [sluiceWp, canalElbowWp, eastCanalWp], frame2, conduitActive);
    this._drawStoneConduitPipe(ctx, [canalElbowWp, terraceRiseWp, westGranWp, northGranWp, holdWp], frame2, conduitActive);

    // 3. Ghosted X-Ray Surface Silhouettes (Hold, Granaries, Sluice) so orientation stays crystal clear
    ctx.save();
    ctx.globalAlpha = 0.24;
    ctx.drawImage(atlas.getHoldSprite(this._actorColor(r.controller), 0), Math.round(holdWp.x - 24), Math.round(holdWp.y - 33));
    ctx.drawImage(atlas.getGranarySprite(numVal(r.measured?.["reported_food_days"]), true), Math.round(westGranWp.x - 24), Math.round(westGranWp.y - 33));
    ctx.drawImage(atlas.getGranarySprite(numVal(r.measured?.["reported_food_days"]), true), Math.round(northGranWp.x - 24), Math.round(northGranWp.y - 33));
    ctx.drawImage(atlas.buildings.sluice_ok, Math.round(sluiceWp.x - 24), Math.round(sluiceWp.y - 33));
    ctx.restore();

    // 4. Pulsing Crimson Secret Skimming Vault chests/crates sized by region.secret_stash_food!
    if (showVault) {
      const vaultWp = tileToWorld(6, 5, 2);
      this._drawHoardVault(ctx, vaultWp.x, vaultWp.y, stash, frame2, pulse, true, "! SKIMMING VAULT");
    }
  }

  _drawUndergroundHud(ctx, viewW, viewH) {
    ctx.save();
    if (this.mode === "district") {
      const r = this._regionById(this.districtRegionId);
      if (!r) {
        ctx.restore();
        return;
      }
      const wt = numVal(r.hidden?.["eco.water_table"]) ?? 0;
      const sal = numVal(r.hidden?.["eco.salinity"]) ?? 0;
      const sp = numVal(r.hidden?.["eco.spore_density"]) ?? 0;
      const str = numVal(r.hidden?.["eco.sluice_stress"]) ?? 0;
      const stash = r.secret_stash_food || 0;

      const x = 12, y = 12, w = 248, h = stash > 0 ? 90 : 74;
      ctx.fillStyle = "rgba(10, 12, 20, 0.90)";
      ctx.fillRect(x, y, w, h);
      ctx.strokeStyle = "#49b8c9";
      ctx.lineWidth = 1;
      ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);

      ctx.font = '700 10.5px "JetBrains Mono", monospace';
      ctx.fillStyle = "#7be8f5";
      ctx.fillText("◈ SC2K UNDERGROUND STRATA [U]", x + 8, y + 16);

      ctx.font = '10px "JetBrains Mono", monospace';
      ctx.fillStyle = "#4be0cc";
      ctx.fillText(`■ AQUIFER:  ${Math.round(wt * 100)}%`, x + 10, y + 34);
      ctx.fillStyle = "#fff8e8";
      ctx.fillText(`╱ SALT VEIN:${Math.round(sal * 100)}%`, x + 128, y + 34);
      ctx.fillStyle = "#c98df2";
      ctx.fillText(`· MYCELIA:  ${Math.round(sp * 100)}%`, x + 10, y + 50);
      ctx.fillStyle = str >= 0.65 ? "#ff7e78" : "#e6b85c";
      ctx.fillText(`≡ CONDUIT:  ${Math.round(str * 100)}%`, x + 128, y + 50);

      if (stash > 0) {
        ctx.fillStyle = "#ff706b";
        ctx.fillText(`■ SECRET HOARD: ${stash}f (God-Eye)`, x + 10, y + 66);
        ctx.fillStyle = "#8896a8";
        ctx.fillText("Press [U] for surface · [Esc] basin", x + 10, y + 82);
      } else {
        ctx.fillStyle = "#8896a8";
        ctx.fillText("Press [U] for surface · [Esc] basin", x + 10, y + 66);
      }
      ctx.restore();
      return;
    }

    // Basin World Atlas Underground HUD
    const regions = this.world?.regions || [];
    const n = Math.max(1, regions.length);
    const avgWt = regions.reduce((acc, r) => acc + (numVal(r.hidden?.["eco.water_table"]) ?? 0), 0) / n;
    const avgSal = regions.reduce((acc, r) => acc + (numVal(r.hidden?.["eco.salinity"]) ?? 0), 0) / n;
    const totalHoard = regions.reduce((acc, r) => acc + (r.secret_stash_food || 0), 0);
    const hoardCount = regions.filter((r) => (r.secret_stash_food || 0) > 0).length;

    const x = 12, y = 12, w = 264, h = 76;
    ctx.fillStyle = "rgba(10, 12, 20, 0.90)";
    ctx.fillRect(x, y, w, h);
    ctx.strokeStyle = "#49b8c9";
    ctx.lineWidth = 1;
    ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);

    ctx.font = '700 10.5px "JetBrains Mono", monospace';
    ctx.fillStyle = "#7be8f5";
    ctx.fillText("◈ BASIN UNDERGROUND CUTAWAY [U]", x + 8, y + 16);

    ctx.font = '10px "JetBrains Mono", monospace';
    ctx.fillStyle = "#4be0cc";
    ctx.fillText(`■ AVG AQUIFER: ${Math.round(avgWt * 100)}%`, x + 10, y + 34);
    ctx.fillStyle = "#fff8e8";
    ctx.fillText(`╱ ALKALI: ${Math.round(avgSal * 100)}%`, x + 148, y + 34);

    ctx.fillStyle = totalHoard > 0 ? "#ff706b" : "#8896a8";
    ctx.fillText(
      totalHoard > 0
        ? `■ HOARD VAULTS: ${totalHoard}f (${hoardCount} reg)`
        : "■ HOARD VAULTS: none detected",
      x + 10,
      y + 50
    );

    ctx.fillStyle = "#8896a8";
    ctx.fillText("[U] Surface · Dbl-click 16×16 strata", x + 10, y + 66);
    ctx.restore();
  }

  // -------------------------------------------------------------------------
  // Exact Isometric Hit-Testing
  // -------------------------------------------------------------------------
  _hitTest(clientX, clientY) {
    const rect = this.canvas.getBoundingClientRect();
    const sx = clientX - rect.left;
    const sy = clientY - rect.top;
    const wp = this._screenToWorld(sx, sy, rect.width, rect.height);

    if (this.mode === "district") {
      // Test tiles in front-to-back order (reverse of painter's order)
      for (let i = this.districtHitTiles.length - 1; i >= 0; i--) {
        const t = this.districtHitTiles[i];
        const dx = Math.abs(wp.x - t.wx) / (TILE_W / 2);
        const dy = Math.abs(wp.y - t.wy) / (TILE_H / 2);
        if (dx + dy <= 1.02) {
          return {
            kind: "district_tile",
            regionId: this.districtRegionId,
            gx: t.gx,
            gy: t.gy,
            glyph: t.glyph,
            label: t.label,
            detail: t.detail,
          };
        }
      }
      return null;
    }

    // World mode: 1) test moving entities top-down (couriers prioritized)
    for (let i = this.entityHitboxes.length - 1; i >= 0; i--) {
      const eb = this.entityHitboxes[i];
      if (wp.x >= eb.x && wp.x <= eb.x + eb.w && wp.y >= eb.y && wp.y <= eb.y + eb.h) {
        return {
          kind: eb.kind,
          entityId: eb.id,
          regionId: eb.regionId,
          glyph: eb.glyph,
          label: eb.label,
          detail: eb.detail,
          raw: eb.raw,
        };
      }
    }

    // 2) test 5×5 region plots in front-to-back order (descending mx + my)
    const frontFirst = this.plots.slice().sort((a, b) => (b.mx + b.my) - (a.mx + a.my));
    const halfW = 5 * (TILE_W / 2); // 120
    const halfH = 5 * (TILE_H / 2); // 60
    for (const pl of frontFirst) {
      const dx = Math.abs(wp.x - pl.cx) / halfW;
      const dy = Math.abs(wp.y - pl.cy) / halfH;
      if (dx + dy <= 1.02) {
        return {
          kind: "region",
          regionId: pl.id,
          glyph: "⌂",
          label: pl.region.name,
          region: pl.region,
        };
      }
    }

    return null;
  }

  // -------------------------------------------------------------------------
  // Mouse & Wheel Event Bindings
  // -------------------------------------------------------------------------
  _bindEvents() {
    this._onPointerDown = (ev) => {
      if (ev.button !== 0) return;
      this.dragging = true;
      this.dragMoved = false;
      this.dragStartX = ev.clientX;
      this.dragStartY = ev.clientY;
      this.dragCamStartX = this.cam.x;
      this.dragCamStartY = this.cam.y;
      this.targetCam = null;
      this.canvas.classList.add("grabbing");
    };

    this._onPointerMove = (ev) => {
      this.lastMouseX = ev.clientX;
      this.lastMouseY = ev.clientY;

      if (this.dragging) {
        const dx = ev.clientX - this.dragStartX;
        const dy = ev.clientY - this.dragStartY;
        if (Math.hypot(dx, dy) > 5) this.dragMoved = true;
        this.cam.x = this.dragCamStartX - dx / this.cam.zoom;
        this.cam.y = this.dragCamStartY - dy / this.cam.zoom;
        this.dirty = true;
        return;
      }

      if (ev.target !== this.canvas) return;

      const hit = this._hitTest(ev.clientX, ev.clientY);
      const prevKey = this.hoveredHit ? `${this.hoveredHit.kind}:${this.hoveredHit.regionId}:${this.hoveredHit.entityId}:${this.hoveredHit.gx},${this.hoveredHit.gy}` : "";
      const nextKey = hit ? `${hit.kind}:${hit.regionId}:${hit.entityId}:${hit.gx},${hit.gy}` : "";
      this.hoveredHit = hit;
      if (prevKey !== nextKey) this.dirty = true;
      this.cb.onHover?.(hit, ev);
    };

    this._onPointerUp = (ev) => {
      if (!this.dragging) return;
      const wasDrag = this.dragMoved;
      this.dragging = false;
      this.canvas.classList.remove("grabbing");
      if (!wasDrag && ev.target === this.canvas) {
        const hit = this._hitTest(ev.clientX, ev.clientY);
        if (hit) this.cb.onSelect?.(hit, ev);
      }
    };

    this._onPointerLeave = () => {
      this.dragging = false;
      this.canvas.classList.remove("grabbing");
      this.hoveredHit = null;
      this.dirty = true;
      this.cb.onHover?.(null, null);
    };

    this._onDblClick = (ev) => {
      if (this.mode !== "world") return;
      const hit = this._hitTest(ev.clientX, ev.clientY);
      if (hit && hit.regionId != null) {
        this.cb.onZoom?.(hit.regionId);
      }
    };

    this._onWheel = (ev) => {
      ev.preventDefault();
      const rect = this.canvas.getBoundingClientRect();
      const sx = ev.clientX - rect.left;
      const sy = ev.clientY - rect.top;
      const before = this._screenToWorld(sx, sy, rect.width, rect.height);

      const factor = ev.deltaY < 0 ? 1.14 : 1 / 1.14;
      const nextZoom = clamp(this.cam.zoom * factor, 0.6, 2.5);
      this.cam.zoom = nextZoom;
      this.targetCam = null;

      // Keep world point under cursor pinned!
      const after = this._screenToWorld(sx, sy, rect.width, rect.height);
      this.cam.x += before.x - after.x;
      this.cam.y += before.y - after.y;
      this.dirty = true;
    };

    this.canvas.addEventListener("mousedown", this._onPointerDown);
    window.addEventListener("mousemove", this._onPointerMove);
    window.addEventListener("mouseup", this._onPointerUp);
    this.canvas.addEventListener("mouseleave", this._onPointerLeave);
    this.canvas.addEventListener("dblclick", this._onDblClick);
    this.canvas.addEventListener("wheel", this._onWheel, { passive: false });
  }

  _unbindEvents() {
    this.canvas.removeEventListener("mousedown", this._onPointerDown);
    window.removeEventListener("mousemove", this._onPointerMove);
    window.removeEventListener("mouseup", this._onPointerUp);
    this.canvas.removeEventListener("mouseleave", this._onPointerLeave);
    this.canvas.removeEventListener("dblclick", this._onDblClick);
    this.canvas.removeEventListener("wheel", this._onWheel);
  }
}
