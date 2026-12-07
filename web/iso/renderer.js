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
import { getFactionHeraldry, registerWorldActors } from "./heraldry.js";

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

const PERSON_ROLE_COLORS = {
  farmer: "#a8b848",
  waterbearer: "#48d1e8",
  water_bearer: "#48d1e8",
  stonecutter: "#d47a44",
  builder: "#d47a44",
  baker: "#f2e2bc",
  trader: "#f2e2bc",
  healer: "#3ee888",
  scribe: "#b47cf0",
  guard: "#6fa4eb",
  elder: "#f2c649",
};

const PERSON_SKIN_TONES = [
  "#e2b586",
  "#c99564",
  "#d6bfa1",
  "#b26f48",
  "#a99166",
  "#966c52",
];

const BIO_ORGANISMS = {
  1: { name: "GrainCrop", color: "#76d160", rgb: [118, 209, 96] },
  2: { name: "SaltReed", color: "#4ad1bc", rgb: [74, 209, 188] },
  3: { name: "AlkaliLichen", color: "#e0dac8", rgb: [224, 218, 200] },
  4: { name: "AmberMycelia", color: "#f0b341", rgb: [240, 179, 65] },
  5: { name: "SporeCap", color: "#d96be8", rgb: [217, 107, 232] },
};

function personRoleColor(role, creed) {
  const k = String(role || "").toLowerCase().replace(/[^a-z0-9]+/g, "");
  if (PERSON_ROLE_COLORS[k]) return PERSON_ROLE_COLORS[k];
  if (k.includes("water")) return "#48d1e8";
  if (k.includes("stone") || k.includes("build")) return "#d47a44";
  if (k.includes("bak") || k.includes("trad")) return "#f2e2bc";
  if (k.includes("heal")) return "#3ee888";
  if (k.includes("scrib")) return "#b47cf0";
  if (k.includes("guard") || k.includes("sold")) return "#6fa4eb";
  if (k.includes("eld")) return "#f2c649";
  if (k.includes("farm")) return "#a8b848";
  return creedColor(creed);
}

function carryingPipColor(carrying) {
  if (!carrying) return null;
  const s = String(carrying).toLowerCase().trim();
  if (!s || s === "none" || s === "nothing") return null;
  if (s.includes("grain") || s.includes("food") || s.includes("bread") || s.includes("wheat")) return "#ffd84d";
  if (s.includes("water") || s.includes("jar") || s.includes("jug")) return "#5ceeff";
  if (s.includes("stone") || s.includes("salvage") || s.includes("brick") || s.includes("timber")) return "#b8b2a6";
  if (s.includes("spore") || s.includes("herb") || s.includes("med") || s.includes("amber")) return "#f0a43c";
  return "#f5d362";
}

function formatPersonStateLabel(fsmState) {
  return String(fsmState || "idle").replaceAll("_", " ").toUpperCase();
}

const SCAR_INFO = {
  collapsed_aquifer: {
    label: "Collapsed Aquifer",
    shortEffect: "−Aquifer ceiling & dry chasm",
    effect: "Permanent −0.25 aquifer ceiling & dry masonry chasm depressing regional water recharge.",
  },
  salt_sinkhole: {
    label: "Salt Sinkhole",
    shortEffect: "+Baseline salinity crater",
    effect: "Permanent crystalline subsidence crater raising baseline eco.salinity and dragging down harvests.",
  },
  vitrified_pass: {
    label: "Vitrified Pass",
    shortEffect: "+Route hazard glass spires",
    effect: "Permanent fused obsidian-violet glass spikes elevating route_hazard along adjacent passes.",
  },
  scorched_scriptorium: {
    label: "Scorched Scriptorium",
    shortEffect: "−Archive slots & burned vault",
    effect: "Permanent blackened ruin foundation reducing regional archive slot capacity.",
  },
};

function getScarMeta(kind) {
  const k = String(kind || "").toLowerCase();
  return SCAR_INFO[k] || {
    label: k.replaceAll("_", " ") || "World Scar",
    shortEffect: "Permanent regional scar",
    effect: "Permanent physical wound altering regional simulation rules.",
  };
}

function formatSiteBioBrief(site) {
  const bio = Array.isArray(site?.biography) ? site.biography : [];
  if (!bio.length) return "";
  const latest = bio[bio.length - 1];
  const act = String(latest.action || "").replaceAll("_", " ");
  const det = latest.detail ? `: ${latest.detail}` : "";
  const txt = `t${latest.tick ?? "?"} ${act}${det}`;
  return txt.length > 74 ? `${txt.slice(0, 73)}…` : txt;
}

function formatSiteBioTooltip(site) {
  const bio = Array.isArray(site?.biography) ? site.biography : [];
  if (!bio.length) return "";
  const recent = bio.slice(-2).reverse().map((ev) => {
    const act = String(ev.action || "").replaceAll("_", " ");
    return `t${ev.tick ?? "?"} ${act}${ev.detail ? ` (${ev.detail})` : ""}`;
  });
  return ` Site chronicle (${bio.length}): ${recent.join(" · ")}.`;
}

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
    this.bioOverlay = false;
    this.districtRegionId = null;

    this.world = null;
    this.diff = null;
    this.townDetail = null;
    this.overlay = "terrain";
    this.lens = "god";
    this.selectedRegionId = null;
    this.selectedActorId = null;
    this.selectedPersonId = null;
    this.highlightedGlyphs = null;
    this.gmTool = null; // null | "glass_storm" | "unrest_spike" | "forged_rumor"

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
    this.districtHotspots = []; // [{ kind, hotspotKind, regionId, gx, gy, x, y, w, h, glyph, label, detail, ... }]
    this.personHitboxes = []; // [{ kind: "person", entityId, personId, x, y, w, h, person, ... }]
    this.callouts = []; // [{ id, regionId, text, color, createdAt, duration, stackIdx }]
    this._personInterp = new Map(); // personId -> { fromX, fromY, toX, toY, curX, curY, startedAt, duration }
    this._calloutSeq = 0;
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
      registerWorldActors(this.world?.actors || []);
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
    if (nextMode !== "district") {
      this.bioOverlay = false;
      this.personHitboxes = [];
    }
    this.hoveredHit = null;
    if (changed) {
      this.resetCamera(false);
      this.cb.onModeChange?.(this.mode, this.districtRegionId, this.underground, this.bioOverlay);
    }
    this.dirty = true;
  }

  toggleUnderground(force) {
    const next = typeof force === "boolean" ? force : !this.underground;
    this.underground = next;
    if (this.underground && this.bioOverlay) {
      this.bioOverlay = false;
    }
    this.hoveredHit = null;
    this.cb.onModeChange?.(this.mode, this.districtRegionId, this.underground, this.bioOverlay);
    this.dirty = true;
    return this.underground;
  }

  setBioOverlay(enabled) {
    const next = Boolean(enabled);
    if (next && this.underground) {
      this.underground = false;
    }
    this.bioOverlay = next;
    this.hoveredHit = null;
    this.cb.onModeChange?.(this.mode, this.districtRegionId, this.underground, this.bioOverlay);
    this.dirty = true;
    return this.bioOverlay;
  }

  toggleBioOverlay(force) {
    const next = typeof force === "boolean" ? force : !this.bioOverlay;
    return this.setBioOverlay(next);
  }

  setTownDetail(data) {
    const now = performance.now();
    if (!data) {
      this.townDetail = null;
      this._personInterp.clear();
      this.personHitboxes = [];
      this.dirty = true;
      return;
    }
    if (this.townDetail && this.townDetail.region_id !== data.region_id) {
      this._personInterp.clear();
    }
    const nextIds = new Set();
    for (const p of data.people || []) {
      if (p?.id == null) continue;
      nextIds.add(p.id);
      const nx = Number(p.x ?? 16);
      const ny = Number(p.y ?? 16);
      const prev = this._personInterp.get(p.id);
      if (prev) {
        const dist = Math.hypot(nx - prev.curX, ny - prev.curY);
        if (dist > 0.01 && dist < 14) {
          this._personInterp.set(p.id, {
            fromX: prev.curX,
            fromY: prev.curY,
            toX: nx,
            toY: ny,
            curX: prev.curX,
            curY: prev.curY,
            startedAt: now,
            duration: 950,
          });
        } else {
          this._personInterp.set(p.id, {
            fromX: nx,
            fromY: ny,
            toX: nx,
            toY: ny,
            curX: nx,
            curY: ny,
            startedAt: now,
            duration: 1,
          });
        }
      } else {
        this._personInterp.set(p.id, {
          fromX: nx,
          fromY: ny,
          toX: nx,
          toY: ny,
          curX: nx,
          curY: ny,
          startedAt: now,
          duration: 1,
        });
      }
    }
    for (const oldId of this._personInterp.keys()) {
      if (!nextIds.has(oldId)) this._personInterp.delete(oldId);
    }
    this.townDetail = data;
    this.dirty = true;
  }

  setSelectedPerson(personId) {
    this.selectedPersonId = personId ?? null;
    this.dirty = true;
  }

  pushCallout(regionId, text, color = "#ffd66b") {
    if (regionId == null || !text) return;
    const now = performance.now();
    // Prune expired before computing stack index
    this.callouts = this.callouts.filter((c) => now - c.createdAt < c.duration);
    const sameRegCount = this.callouts.filter((c) => c.regionId === regionId).length;
    this.callouts.push({
      id: ++this._calloutSeq,
      regionId,
      text: String(text),
      color: color || "#ffd66b",
      createdAt: now,
      duration: 4500,
      stackIdx: sameRegCount % 3,
    });
    if (this.callouts.length > 18) {
      this.callouts = this.callouts.slice(-18);
    }
    this.dirty = true;
  }

  setGmTool(toolKind) {
    this.gmTool = toolKind || null;
    this.canvas.classList.toggle("gm-armed", Boolean(this.gmTool));
    if (!this.gmTool) {
      this.canvas.style.cursor = "";
    }
    this.dirty = true;
  }

  _gmToolMeta(toolKind = this.gmTool) {
    switch (toolKind) {
      case "glass_storm":
        return { icon: "⚡", short: "GLASS STORM", verb: "DROP GLASS STORM ON", color: "#ffd84d" };
      case "unrest_spike":
        return { icon: "🔥", short: "UNREST SPIKE", verb: "SPIKE UNREST IN", color: "#ff5c52" };
      case "forged_rumor":
        return { icon: "✉", short: "FORGED RUMOR", verb: "PLANT FORGED RUMOR IN", color: "#f0b44c" };
      default:
        return null;
    }
  }

  _seizedCustomsMap() {
    const map = new Map();
    const w = this.world;
    if (!w) return map;
    for (const sc of w.seized_customs || []) {
      if (sc?.region_id != null) {
        map.set(sc.region_id, {
          syndicate_id: sc.syndicate_id,
          syndicate_name: sc.syndicate_name || `Syndicate e${sc.syndicate_id}`,
        });
      }
    }
    for (const r of w.regions || []) {
      if (r.seized_by && !map.has(r.id)) {
        map.set(r.id, {
          syndicate_id: r.seized_by.actor_id,
          syndicate_name: r.seized_by.actor_name || `Syndicate e${r.seized_by.actor_id}`,
        });
      }
    }
    return map;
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
  _actorHeraldry(actorId) {
    if (actorId == null) return getFactionHeraldry(null);
    const actor = (this.world?.actors || []).find((a) => a.id === actorId);
    if (actor) return getFactionHeraldry(actor);
    return getFactionHeraldry(actorId);
  }

  _actorColor(actorId) {
    if (this.cb.getActorColor) return this.cb.getActorColor(actorId);
    if (actorId == null) return "#544a3f";
    return this._actorHeraldry(actorId).primary;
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

    // Subtle seasonal atmospheric lighting & weather on both World Atlas & Living Town
    if (!this.underground) {
      this._drawSeasonalAtmosphere(ctx, rect.width, rect.height, ts);
    }

    // Screen-space HUD overlay for Underground Cutaway (World & District modes)
    if (this.underground) {
      this._drawUndergroundHud(ctx, rect.width, rect.height);
    } else if (this.mode === "district" && this.bioOverlay) {
      this._drawBioOverlayHud(ctx, rect.width, rect.height);
    }
    // Screen-space armed GM Toolbelt HUD strip
    if (this.gmTool) {
      this._drawGmArmedHud(ctx, rect.width, rect.height);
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

  _drawSeasonalAtmosphere(ctx, viewW, viewH, ts) {
    const season = String(this.world?.season || "dry").toLowerCase();
    ctx.save();

    if (season === "spore_rains") {
      // Gentle cool teal-amber rain mist wash
      const mist = ctx.createLinearGradient(0, 0, 0, viewH);
      mist.addColorStop(0, "rgba(42, 136, 128, 0.07)");
      mist.addColorStop(0.6, "rgba(38, 96, 92, 0.03)");
      mist.addColorStop(1, "rgba(186, 136, 56, 0.06)");
      ctx.fillStyle = mist;
      ctx.fillRect(0, 0, viewW, viewH);

      // Fine diagonal teal-amber pixel raindrop streaks
      const dropCount = Math.min(54, Math.max(22, Math.floor((viewW * viewH) / 15000)));
      const speedY = 0.24;
      const speedX = -0.10;
      for (let i = 0; i < dropCount; i++) {
        const h = hashInt(i * 977 + 131);
        const phaseX = (h % 1000) / 1000;
        const phaseY = ((h >>> 10) % 1000) / 1000;
        const x = (((phaseX * viewW + ts * speedX) % viewW) + viewW) % viewW;
        const y = (((phaseY * viewH + ts * speedY) % viewH) + viewH) % viewH;
        const isAmber = (i % 4) === 0;
        ctx.fillStyle = isAmber ? "rgba(238, 188, 92, 0.34)" : "rgba(116, 232, 218, 0.36)";
        const rx = Math.round(x);
        const ry = Math.round(y);
        ctx.fillRect(rx, ry, 1, 2);
        ctx.fillRect(rx - 1, ry + 2, 1, 2);
      }
    } else if (season === "static_cold") {
      // Crisp pale ice-blue atmospheric frost rim along viewport edges
      const cx = viewW * 0.5;
      const cy = viewH * 0.5;
      const rInner = Math.min(viewW, viewH) * 0.36;
      const rOuter = Math.hypot(cx, cy);
      const frost = ctx.createRadialGradient(cx, cy, rInner, cx, cy, rOuter);
      frost.addColorStop(0, "rgba(155, 215, 255, 0)");
      frost.addColorStop(0.75, "rgba(148, 212, 255, 0.05)");
      frost.addColorStop(1, "rgba(168, 224, 255, 0.14)");
      ctx.fillStyle = frost;
      ctx.fillRect(0, 0, viewW, viewH);

      // Subtle slow twinkling ice-crystal motes near periphery
      const moteCount = 24;
      for (let i = 0; i < moteCount; i++) {
        const h = hashInt(i * 613 + 73);
        const px0 = ((h % 997) / 997) * viewW;
        const py0 = (((h >>> 10) % 991) / 991) * viewH;
        const twinkle = 0.5 + 0.5 * Math.sin(ts / 550 + i * 2.1);
        if (twinkle < 0.45) continue;
        ctx.fillStyle = `rgba(204, 238, 255, ${(0.14 + twinkle * 0.24).toFixed(2)})`;
        ctx.fillRect(Math.round(px0), Math.round(py0), 2, 2);
      }
    } else if (season === "alkali_wind") {
      // Subtle pale desert alkali haze
      const haze = ctx.createLinearGradient(0, 0, viewW, viewH);
      haze.addColorStop(0, "rgba(235, 214, 165, 0.07)");
      haze.addColorStop(0.5, "rgba(218, 198, 152, 0.03)");
      haze.addColorStop(1, "rgba(240, 226, 188, 0.07)");
      ctx.fillStyle = haze;
      ctx.fillRect(0, 0, viewW, viewH);

      // Drifting golden-white alkali dust motes sweeping across canvas
      const dustCount = Math.min(44, Math.max(18, Math.floor((viewW * viewH) / 18000)));
      for (let i = 0; i < dustCount; i++) {
        const h = hashInt(i * 541 + 29);
        const baseX = ((h % 1000) / 1000) * viewW;
        const baseY = (((h >>> 10) % 1000) / 1000) * viewH;
        const speed = 0.045 + ((h >>> 20) % 5) * 0.012;
        const x = (baseX + ts * speed) % viewW;
        const y = baseY + Math.sin(ts / 700 + i * 1.4) * 5;
        ctx.fillStyle = (i & 1) === 0 ? "rgba(255, 244, 212, 0.34)" : "rgba(232, 200, 128, 0.30)";
        ctx.fillRect(Math.round(x), Math.round(y), (i % 3) === 0 ? 2 : 1, 1);
      }
    } else {
      // "dry" (default): subtle warm ochre desert sun glow from upper-left
      const sunR = Math.max(viewW, viewH) * 0.72;
      const sun = ctx.createRadialGradient(viewW * 0.14, viewH * 0.08, 12, viewW * 0.14, viewH * 0.08, sunR);
      sun.addColorStop(0, "rgba(242, 182, 86, 0.09)");
      sun.addColorStop(0.45, "rgba(224, 154, 62, 0.03)");
      sun.addColorStop(1, "rgba(224, 154, 62, 0)");
      ctx.fillStyle = sun;
      ctx.fillRect(0, 0, viewW, viewH);
    }

    ctx.restore();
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

      // Permanent World Scars on dedicated visible perimeter/flank slots
      const scarMap = new Map();
      const scarSlots = [
        [0, 3],
        [3, 0],
        [4, 2],
        [2, 4],
        [0, 1],
        [4, 0],
      ];
      const regScars = Array.isArray(r.scars) ? r.scars : [];
      for (let si = 0; si < regScars.length && si < scarSlots.length; si++) {
        const sc = regScars[si];
        const [scx, scy] = scarSlots[si];
        scarMap.set(`${scx},${scy}`, {
          scar: sc,
          scarKind: String(sc.kind || "collapsed_aquifer").toLowerCase(),
          idx: si,
        });
      }

      plotStructures.set(pl.id, { siteMap, scarMap, hasSluice });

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
    const scarHitboxes = [];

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
      const fHeraldry = this._actorHeraldry(r.controller);
      const fCol = fHeraldry.primary;
      this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, fCol, 2.0);
      if (this.selectedActorId === r.controller) {
        this._drawPlotPerimeterEdges(ctx, wp.x, wp.y, t.lx, t.ly, fHeraldry.secondary, 1.0);
      }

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

      // Stamp Permanent World Scar tile sprite (visible on Basin World Atlas!)
      const scarStruct = structInfo.scarMap.get(`${t.lx},${t.ly}`);
      if (scarStruct) {
        this._drawDiamondFill(ctx, wp.x, wp.y, `rgba(226, 72, 58, ${(0.18 + 0.08 * pulse).toFixed(2)})`);
        const scSpr = atlas.getScarSprite(scarStruct.scarKind, frame2);
        ctx.drawImage(scSpr, Math.round(wp.x - 24), Math.round(wp.y - 33));
        const scMeta = getScarMeta(scarStruct.scarKind);
        const sc = scarStruct.scar;
        const isHovScar =
          this.hoveredHit?.kind === "scar" &&
          this.hoveredHit.regionId === r.id &&
          this.hoveredHit.scarKind === scarStruct.scarKind;
        if (isHovScar) {
          this._drawPulseRing(ctx, wp.x, wp.y - 2, 20, "#ffe478");
        }
        scarHitboxes.push({
          kind: "scar",
          id: `${r.id}:${scarStruct.scarKind}:${scarStruct.idx}`,
          regionId: r.id,
          scarKind: scarStruct.scarKind,
          x: Math.round(wp.x - 20),
          y: Math.round(wp.y - 24),
          w: 40,
          h: 34,
          glyph: scarStruct.scarKind,
          label: `☈ ${scMeta.label} (${r.name})`,
          detail: `Formed t${sc.formed_tick ?? "?"} · ${scMeta.shortEffect}${sc.summary ? ` · ${sc.summary}` : ""}`,
          tooltipTitle: `☈ ${scMeta.label} — ${r.name}`,
          tooltipLive: `Formed at t${sc.formed_tick ?? "?"}: ${sc.summary || scMeta.shortEffect}. ${scMeta.effect}`,
          raw: sc,
        });
      }

      ctx.globalAlpha = 1;
    }

    // 3. Draw Isometric Causeways & Canals connecting linked world.routes
    this._drawWorldRoutes(ctx, frame2);

    // 3b. Glowing Animated Arbitrage Trade-Flow Arcs for active Caravans in transit!
    this._drawArbitrageTradeArcs(ctx, ts);

    // 4. Stamp Animated Moving Entity Sprites (caravan, army, courier, refugee, operative)
    this._drawWorldEntities(ctx, frame2, pulse, hl, scarHitboxes);

    // 5. Weather Particles, Epistemic Wax Fog Stamps, Customs Banners & Pulsing Crisis Rings
    const seizedMap = this._seizedCustomsMap();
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

      // Golden Merchant Balance Scale Customs Seizure Banner above any seized region!
      const seizedInfo = seizedMap.get(r.id);
      if (seizedInfo && atlas.decals.customs_banner) {
        const bobY = Math.round(Math.sin(ts / 340 + pl.id) * 1.5);
        const bx = Math.round(pl.cx - 12);
        const by = Math.round(pl.cy - 56 + bobY);
        this._drawPulseRing(ctx, pl.cx, pl.cy - 30, 17 + pulse * 3, `rgba(240, 196, 81, ${(0.45 + 0.35 * pulse).toFixed(2)})`);
        ctx.drawImage(atlas.decals.customs_banner, bx, by);
        this.entityHitboxes.push({
          kind: "customs_banner",
          id: `customs:${r.id}`,
          x: bx - 3,
          y: by - 3,
          w: 30,
          h: 30,
          glyph: "customs_seized",
          label: `⚖ Customs Seized (${r.name})`,
          detail: `${seizedInfo.syndicate_name} collects port tariffs in ${r.name}`,
          tooltipTitle: `⚖ Port Customs Seized — ${r.name}`,
          tooltipLive: `${seizedInfo.syndicate_name} seized port tariffs in ${r.name} following sovereign default.`,
          regionId: r.id,
          raw: seizedInfo,
        });
      }
    }

    // 6. Crisp Pixel-Framed Floating Region Nameplates (clean, below each Hold)
    for (const pl of this.plots) {
      const r = pl.region;
      const dimmed = this.selectedActorId != null && r.controller !== this.selectedActorId;
      this._drawRegionNameplate(ctx, pl, diffByReg.get(r.id) || [], dimmed);
    }

    // 7. Click-on-Map GM Toolbelt Target Reticle over hovered region!
    if (this.gmTool && this.hoveredHit?.regionId != null) {
      const targetPl = this.plotById.get(this.hoveredHit.regionId);
      if (targetPl) {
        this._drawGmTargetReticle(ctx, targetPl, ts);
      }
    }

    // 8. Auto-fading Floating Pixel Event Callouts over World Atlas regions!
    this._drawWorldCallouts(ctx, ts);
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

    this._drawWorldCallouts(ctx, ts);
  }

  _drawWorldCallouts(ctx, ts) {
    if (!this.callouts.length) return;
    const now = performance.now();
    this.callouts = this.callouts.filter((c) => now - c.createdAt < c.duration);
    if (!this.callouts.length) return;

    ctx.save();
    ctx.font = '700 9.5px "JetBrains Mono", monospace';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";

    for (const c of this.callouts) {
      const pl = this.plotById.get(c.regionId);
      if (!pl) continue;
      const p = clamp((now - c.createdAt) / c.duration, 0, 1);
      const fadeIn = clamp(p / 0.12, 0, 1);
      const fadeOut = p > 0.72 ? clamp((1 - p) / 0.28, 0, 1) : 1;
      const alpha = fadeIn * fadeOut;
      if (alpha <= 0.02) continue;

      const driftY = Math.round(p * 34 + c.stackIdx * 17);
      const cx = Math.round(pl.cx);
      const cy = Math.round(pl.cy - 44 - driftY);
      const tw = ctx.measureText(c.text).width + 12;
      const bx = Math.round(cx - tw / 2);
      const by = cy - 8;

      ctx.globalAlpha = alpha;
      ctx.fillStyle = "rgba(14, 11, 8, 0.94)";
      ctx.fillRect(bx, by, tw, 16);
      ctx.strokeStyle = c.color || "#ffd66b";
      ctx.lineWidth = 1.25;
      ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 15);
      ctx.fillStyle = c.color || "#ffe7a3";
      ctx.fillText(c.text, cx, cy + 0.5);
    }
    ctx.restore();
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

  _drawArbitrageTradeArcs(ctx, ts) {
    const w = this.world;
    const caravans = w?.caravans || [];
    if (!caravans.length) return;

    // Map site_id -> region_id for destination lookup
    const siteToReg = new Map();
    for (const r of w.regions || []) {
      for (const s of r.sites || []) {
        siteToReg.set(s.id, r.id);
      }
    }
    const actorKindById = new Map();
    for (const a of w.actors || []) {
      actorKindById.set(a.id, String(a.actor_kind || "").toLowerCase());
    }

    const pairCount = new Map();
    for (let idx = 0; idx < caravans.length; idx++) {
      const c = caravans[idx];
      const loc = parseLocation(c.location);
      if (!loc) continue;
      const origRid = loc.from ?? loc.regionId;
      const destRid =
        siteToReg.get(c.dest_site_id) ??
        (Array.isArray(c.path) && c.path.length ? c.path[c.path.length - 1] : null) ??
        loc.to;
      if (origRid == null || destRid == null || origRid === destRid) continue;

      const plA = this.plotById.get(origRid);
      const plB = this.plotById.get(destRid);
      if (!plA || !plB) continue;

      const pairKey = `${Math.min(origRid, destRid)}:${Math.max(origRid, destRid)}`;
      const fanIdx = pairCount.get(pairKey) || 0;
      pairCount.set(pairKey, fanIdx + 1);

      const x0 = plA.cx;
      const y0 = plA.cy - 10;
      const x2 = plB.cx;
      const y2 = plB.cy - 10;
      const dist = Math.hypot(x2 - x0, y2 - y0);
      const lift = clamp(dist * 0.28, 28, 82) + fanIdx * 12;
      const mx = (x0 + x2) / 2;
      const my = (y0 + y2) / 2 - lift;

      const ownerKind = actorKindById.get(c.owner_actor_id) || "";
      const isSyndicate = ownerKind === "syndicate" || c.owner_actor_id === 0;
      const glowCol = isSyndicate ? "rgba(255, 210, 77, 0.22)" : "rgba(82, 224, 207, 0.20)";
      const arcCol = isSyndicate ? "#ffd452" : "#5be6d5";
      const sparkCore = isSyndicate ? "#fff7bf" : "#d6fff9";
      const sparkHalo = isSyndicate ? "#ffbe3b" : "#42d4c3";

      ctx.save();
      ctx.lineCap = "round";

      // Soft outer glowing ribbon
      ctx.strokeStyle = glowCol;
      ctx.lineWidth = 4.5;
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.quadraticCurveTo(mx, my, x2, y2);
      ctx.stroke();

      // Animated dotted golden/teal trade arc
      ctx.strokeStyle = arcCol;
      ctx.lineWidth = 1.6;
      ctx.setLineDash([3, 6]);
      ctx.lineDashOffset = -(ts / 36 + idx * 5);
      ctx.beginPath();
      ctx.moveTo(x0, y0);
      ctx.quadraticCurveTo(mx, my, x2, y2);
      ctx.stroke();
      ctx.setLineDash([]);

      // Traveling luminous trade sparkles along the quadratic Bezier curve
      const sparkleCount = 3;
      for (let s = 0; s < sparkleCount; s++) {
        const t = ((ts / 1900) + (s / sparkleCount) + (idx * 0.17)) % 1;
        const omt = 1 - t;
        const sx = omt * omt * x0 + 2 * omt * t * mx + t * t * x2;
        const sy = omt * omt * y0 + 2 * omt * t * my + t * t * y2;
        const fade = Math.sin(t * Math.PI);
        ctx.globalAlpha = clamp(0.35 + fade * 0.65, 0.2, 1.0);
        // Cross-star pixel sparkle
        ctx.fillStyle = sparkHalo;
        ctx.fillRect(Math.round(sx - 2), Math.round(sy), 5, 1);
        ctx.fillRect(Math.round(sx), Math.round(sy - 2), 1, 5);
        ctx.fillStyle = sparkCore;
        ctx.fillRect(Math.round(sx - 1), Math.round(sy - 1), 3, 3);
      }

      ctx.restore();
    }
  }

  _drawGmTargetReticle(ctx, pl, ts) {
    const meta = this._gmToolMeta();
    if (!meta || !pl) return;
    const pulse = 0.5 + 0.5 * Math.sin(ts / 150);
    const r = pl.region;

    // 5×5 isometric plot outer diamond vertices
    const halfW = 5 * (TILE_W / 2);
    const halfH = 5 * (TILE_H / 2);
    const cx = pl.cx;
    const cy = pl.cy;

    ctx.save();
    // Subtle crimson/gold target tint over plot diamond
    ctx.fillStyle = `rgba(226, 62, 54, ${(0.12 + 0.08 * pulse).toFixed(2)})`;
    ctx.beginPath();
    ctx.moveTo(cx, cy - halfH);
    ctx.lineTo(cx + halfW, cy);
    ctx.lineTo(cx, cy + halfH);
    ctx.lineTo(cx - halfW, cy);
    ctx.closePath();
    ctx.fill();

    // Bold dashed crimson outer reticle + animated gold inner dash
    ctx.lineWidth = 3.2;
    ctx.strokeStyle = "#ff4540";
    ctx.setLineDash([8, 6]);
    ctx.lineDashOffset = -(ts / 35);
    ctx.stroke();

    ctx.lineWidth = 1.8;
    ctx.strokeStyle = "#ffe066";
    ctx.setLineDash([4, 10]);
    ctx.lineDashOffset = (ts / 35);
    ctx.stroke();
    ctx.setLineDash([]);

    // Center crosshair brackets
    const chR = 16 + pulse * 3;
    ctx.strokeStyle = "#ffe066";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - chR - 6, cy - 6); ctx.lineTo(cx - chR + 2, cy - 6);
    ctx.moveTo(cx + chR - 2, cy - 6); ctx.lineTo(cx + chR + 6, cy - 6);
    ctx.moveTo(cx, cy - 6 - chR * 0.65); ctx.lineTo(cx, cy - 6 - chR * 0.25);
    ctx.moveTo(cx, cy - 6 + chR * 0.25); ctx.lineTo(cx, cy - 6 + chR * 0.65);
    ctx.stroke();

    // Bold GM action target placard
    const text = `[GM: ${meta.verb} ${r.name}]`;
    ctx.font = '700 10.5px "JetBrains Mono", monospace';
    const tw = ctx.measureText(text).width + 14;
    const bx = Math.round(cx - tw / 2);
    const by = Math.round(cy - 68);
    ctx.fillStyle = "rgba(48, 10, 10, 0.95)";
    ctx.fillRect(bx, by, tw, 18);
    ctx.strokeStyle = pulse > 0.5 ? "#ffe066" : "#ff4c45";
    ctx.lineWidth = 1.5;
    ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 17);
    ctx.fillStyle = "#fff1b8";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, bx + tw / 2, by + 9.5);
    ctx.restore();
  }

  _drawGmArmedHud(ctx, viewW, _viewH) {
    const meta = this._gmToolMeta();
    if (!meta) return;
    const text = `${meta.icon} GM PAINT ARMED: ${meta.short} · Click any region to inject · [Esc] Disarm`;
    ctx.save();
    ctx.font = '700 10.5px "JetBrains Mono", monospace';
    const tw = Math.min(viewW - 24, ctx.measureText(text).width + 18);
    const bx = Math.round((viewW - tw) / 2);
    const by = 10;
    ctx.fillStyle = "rgba(56, 12, 12, 0.94)";
    ctx.fillRect(bx, by, tw, 22);
    ctx.strokeStyle = "#ff5c52";
    ctx.lineWidth = 1.2;
    ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 21);
    ctx.fillStyle = "#ffe58f";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(text, bx + tw / 2, by + 11.5);
    ctx.restore();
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

  _drawWorldEntities(ctx, frame2, pulse, hl, baseHitboxes = []) {
    this.entityHitboxes = Array.isArray(baseHitboxes) ? baseHitboxes.slice() : [];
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
    const scarCount = (r.scars || []).length;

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
    } else if (scarCount > 0) {
      badgeText = scarCount > 1 ? `☈${scarCount}` : "☈SCAR";
      badgeBg = "#4d1a14";
      badgeFg = "#ffae78";
    }

    ctx.save();
    if (dimmed) ctx.globalAlpha = 0.38;
    ctx.font = '700 10px "JetBrains Mono", monospace';
    const displayName = scarCount > 0 ? `☈ ${r.name}` : r.name;
    const nameW = ctx.measureText(displayName).width;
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
    ctx.strokeStyle = isSel ? "#ffe58f" : scarCount > 0 ? "#d96b45" : fCol;
    ctx.lineWidth = isSel ? 1.5 : 1;
    ctx.strokeRect(bx + 0.5, by + 0.5, totalW - 1, boxH - 1);

    // Left faction color bar
    ctx.fillStyle = fCol;
    ctx.fillRect(bx + 1, by + 1, 3, boxH - 2);

    // Region name
    ctx.fillStyle = "#efe5cf";
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    ctx.fillText(displayName, bx + 7, by + boxH / 2 + 0.5);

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

  _formatBuilderOrigin(cell) {
    const b = String(cell?.builder || "").toLowerCase();
    const prof = cell?.owner_profession
      ? String(cell.owner_profession)
          .split("_")
          .map((w) => w ? w[0].toUpperCase() + w.slice(1) : "")
          .join(" ")
      : "";
    if (b === "civilian_enterprise") {
      return prof ? `Civilian ${prof}` : "Civilian Enterprise";
    }
    if (b === "sovereign_decree") return "Sovereign Decree";
    if (b === "legends_ancient") return "Ancient Legends";
    return prof ? `Civilian ${prof}` : "Local Builders";
  }

  _formatTileKindLabel(kind) {
    const map = {
      road: "Stone Causeway",
      canal: "Irrigation Canal",
      hold: "Settlement Hold",
      granary: "Granary Silos",
      farm_terrace: "Crop Terrace",
      quarry: "Stone Quarry",
      bazaar: "District Bazaar",
      tenement: "Mudbrick Tenements",
      workshop: "Craft Workshop & Kiln",
      archive: "District Scriptorium",
      sluice: "Canal Sluice Gate",
      shrine: "Basin Shrine",
      ruin: "Pre-Collapse Ruin",
      vault: "Armored Treasury Vault",
    };
    const k = String(kind || "").toLowerCase();
    return map[k] || k.replaceAll("_", " ");
  }

  _drawConstructionProgressBar(ctx, wx, wy, pct, isSovereign) {
    const bw = 26;
    const bh = 4;
    const bx = Math.round(wx - bw / 2);
    const by = Math.round(wy - 42);
    const fillW = Math.max(2, Math.round((bw - 2) * clamp(pct / 100, 0, 1)));
    const accent = isSovereign ? "#63d2ff" : "#f0c451";

    ctx.save();
    // Percentage text pill above bar
    const txt = `${pct}%`;
    ctx.font = '700 8.5px "JetBrains Mono", monospace';
    const tw = ctx.measureText(txt).width + 6;
    const tx = Math.round(wx - tw / 2);
    const ty = by - 12;
    ctx.fillStyle = "rgba(14, 11, 8, 0.90)";
    ctx.fillRect(tx, ty, tw, 11);
    ctx.strokeStyle = accent;
    ctx.lineWidth = 0.8;
    ctx.strokeRect(tx + 0.5, ty + 0.5, tw - 1, 10);
    ctx.fillStyle = isSovereign ? "#d6f5ff" : "#fff1b8";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillText(txt, tx + tw / 2, ty + 6);

    // Miniature progress bar frame
    ctx.fillStyle = "#120e0a";
    ctx.fillRect(bx, by, bw, bh);
    ctx.strokeStyle = "#4d3e2c";
    ctx.lineWidth = 0.8;
    ctx.strokeRect(bx + 0.5, by + 0.5, bw - 1, bh - 1);
    ctx.fillStyle = accent;
    ctx.fillRect(bx + 1, by + 1, fillW, bh - 2);
    ctx.restore();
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
    const settlementSite = siteList.find((s) => String(s.kind).toLowerCase() === "settlement");
    const granarySite = siteList.find((s) => String(s.kind).toLowerCase() === "granary");
    const sluiceSite = siteList.find((s) => String(s.kind).toLowerCase() === "sluice");
    const archiveSite = siteList.find((s) => String(s.kind).toLowerCase() === "archive");
    const shrineSite = siteList.find((s) => String(s.kind).toLowerCase() === "shrine");
    const ruinSite = siteList.find((s) => ["ruin", "vault"].includes(String(s.kind).toLowerCase()));
    const regionArchive = (this.world?.archives || []).find((a) => a.region_id === r.id) || null;
    const regScars = Array.isArray(r.scars) ? r.scars : [];
    const hasScorched = regScars.some((sc) => String(sc.kind || "").toLowerCase() === "scorched_scriptorium");
    const foodStock = numVal(r.measured?.["stocks.food"]);
    const waterStock = numVal(r.measured?.["stocks.water"]);
    const salvageStock = numVal(r.measured?.["stocks.salvage"]);
    const unr = numVal(r.measured?.["unrest"]) ?? 0;
    const her = numVal(r.measured?.["heresy_pressure"]) ?? 0;
    const stress = numVal(r.hidden?.["eco.sluice_stress"]);
    const stash = r.secret_stash_food || 0;

    // Detect real simulated 16×16 DistrictGrid from Slice 5
    const simDistrict = r.district && Array.isArray(r.district.cells) && r.district.cells.length > 0
      ? r.district
      : null;

    // Pre-assign district buildings & surface decals by (gx, gy)
    const buildings = new Map();
    const simDecals = new Map(); // for road, canal, farm_terrace when simDistrict is active
    let holdCoord = [7, 5];
    let bazaarCoord = [10.5, 8];
    let granaryCoord = [5.5, 4.5];
    let hasFirstBazaar = false;
    let hasFirstGranary = false;
    let hasGhostAssigned = false;

    const holdGovStr = r.governor
      ? `Gov. ${r.governor.name} (L:${r.governor.loyalty.toFixed(2)}${r.governor.plotting_coup ? " ✦ COUP!" : ""})`
      : "No governor";
    const holdInteg = settlementSite ? `Integ ${Math.round((settlementSite.integrity ?? 1) * 100)}%` : "";
    const holdBioBrief = formatSiteBioBrief(settlementSite);
    const granBioBrief = formatSiteBioBrief(granarySite || settlementSite);
    const granHoardStr = this.lens === "god" && stash > 0 ? ` · HOARD ${stash}f underground!` : "";
    const granInteg = granarySite ? ` · Integ ${Math.round((granarySite.integrity ?? 1) * 100)}%` : "";
    const sluiceBioBrief = formatSiteBioBrief(sluiceSite);
    const sluiceIntegPct = sluiceSite ? Math.round((sluiceSite.integrity ?? 1) * 100) : null;
    const mkt = r.market;
    const bazDetail = mkt
      ? `Street $Food ${mkt.food_price.toFixed(2)} (Off $${(mkt.official_food_price ?? mkt.food_price).toFixed(2)}) · Inf ${(mkt.inflation_ema * 100).toFixed(1)}%${flags.priceFog ? " · PRICE FOG!" : ""}`
      : "Local trade stalls";
    const bazTooltip = mkt
      ? `Street $Food ${mkt.food_price.toFixed(2)} vs Official $${(mkt.official_food_price ?? mkt.food_price).toFixed(2)}; $Water ${mkt.water_price.toFixed(2)}, $Salv ${mkt.salvage_price.toFixed(2)}, $Spore ${mkt.spores_price.toFixed(2)} (inf ${(mkt.inflation_ema * 100).toFixed(1)}%).${flags.priceFog ? " ⚠ Governor reporting artificially low official price!" : ""}`
      : "Regional grain & salvage exchange.";

    if (simDistrict) {
      for (const cell of simDistrict.cells) {
        const cx = cell.x;
        const cy = cell.y;
        const ck = `${cx},${cy}`;
        const rawKind = String(cell.kind || "road").toLowerCase();
        const totalWork = Math.max(1, Number(cell.total_work ?? 1));
        const progress = Number(cell.progress ?? totalWork);
        const underConstruction = progress < totalWork;
        const pct = Math.max(0, Math.min(99, Math.round((progress / totalWork) * 100)));
        const builderLabel = this._formatBuilderOrigin(cell);
        const isSovereign = String(cell.builder || "").toLowerCase() === "sovereign_decree";
        const kindTitle = this._formatTileKindLabel(rawKind);

        if (rawKind === "hold") holdCoord = [cx, cy];
        if (rawKind === "bazaar" && !hasFirstBazaar) {
          bazaarCoord = [cx, cy];
          hasFirstBazaar = true;
        }
        if (rawKind === "granary" && !hasFirstGranary) {
          granaryCoord = [cx, cy];
          hasFirstGranary = true;
        }

        // Flat terrain decals (road, canal, farm_terrace) when complete
        if (!underConstruction && (rawKind === "road" || rawKind === "canal" || rawKind === "farm_terrace")) {
          simDecals.set(ck, {
            kind: rawKind,
            cell,
            builderLabel,
            label: kindTitle,
            detail: rawKind === "farm_terrace"
              ? `Food ${fd ?? "—"}d · Salinity ${sal.toFixed(2)} · ${builderLabel}`
              : rawKind === "canal"
              ? `Aquifer ${Math.round(wt * 100)}% · ${builderLabel}`
              : `Paved causeway · ${builderLabel}`,
            glyph: rawKind === "farm_terrace" ? "Food Days" : rawKind === "canal" ? "~" : "urban_charter",
          });
          continue;
        }

        // Build rich metadata per structure kind (including under-construction sites!)
        let bEntry = {
          kind: rawKind,
          hotspotKind: rawKind,
          glyph: isSovereign ? "urban_charter" : "civilian_sprawl",
          site: null,
          label: kindTitle,
          detail: `Tier ${cell.tier ?? 1} · ${builderLabel}`,
          bioBrief: "",
          tooltipTitle: `◈ ${kindTitle} [${cx},${cy}]`,
          tooltipLive: `Tier ${cell.tier ?? 1} ${kindTitle} built by ${builderLabel}.`,
          underConstruction,
          pct,
          progress,
          totalWork,
          builderLabel,
          isSovereign,
          cell,
        };

        if (rawKind === "hold") {
          bEntry = {
            ...bEntry,
            kind: "hold",
            hotspotKind: "hold",
            glyph: "⌂",
            site: settlementSite,
            label: settlementSite?.name || `${r.name} Hold`,
            detail: `${holdGovStr}${holdInteg ? ` · ${holdInteg}` : ""} · Unrest ${unr.toFixed(2)}`,
            bioBrief: holdBioBrief,
            tooltipTitle: `⌂ ${settlementSite?.name || `${r.name} Hold`}`,
            tooltipLive: `${holdGovStr}. Stocks F:${foodStock ?? "?"} / W:${waterStock ?? "?"} / S:${salvageStock ?? "?"}, unrest ${unr.toFixed(2)}${holdInteg ? `, ${holdInteg}` : ""}.${formatSiteBioTooltip(settlementSite)}`,
          };
        } else if (rawKind === "granary") {
          const ghostHere = !underConstruction && flags.skimming && !hasGhostAssigned;
          if (ghostHere) hasGhostAssigned = true;
          bEntry = {
            ...bEntry,
            kind: "granary",
            hotspotKind: "granary",
            glyph: ghostHere ? "secret_stash" : "Food Days",
            site: granarySite || settlementSite,
            label: granarySite?.name || "District Granary Silos",
            detail: ghostHere
              ? `Ledger discrepancy! True ${fd ?? "—"}d${granHoardStr}`
              : `${foodStock ?? "—"} food (${fd ?? "—"}d)${granInteg}${granHoardStr}`,
            bioBrief: granBioBrief,
            tooltipTitle: `⌂ ${granarySite?.name || "District Granary Silos"}${ghostHere ? " (SKIMMING ALERT)" : ""}`,
            tooltipLive: `${ghostHere ? "Falsified ledger / skimming detected vs reported silo stock! " : ""}True reserves: ${foodStock ?? "?"} food (${fd ?? "?"}d)${granInteg}${granHoardStr}.${formatSiteBioTooltip(granarySite || settlementSite)}`,
            foodDays: fd,
            ghost: ghostHere,
          };
        } else if (rawKind === "archive") {
          const archEntries = regionArchive?.entries || [];
          const archCap = regionArchive?.capacity_slots ?? 0;
          const avgCl = archEntries.length
            ? archEntries.reduce((acc, e) => acc + (e.clarity ?? 1), 0) / archEntries.length
            : null;
          const archStat = regionArchive
            ? `${archEntries.length}/${archCap} scrolls${avgCl != null ? ` · avg cl ${Math.round(avgCl * 100)}%` : ""}${hasScorched ? " · SCORCHED!" : ""}`
            : "Regional records & Codex-Chips";
          bEntry = {
            ...bEntry,
            kind: "archive",
            hotspotKind: "scriptorium",
            glyph: hasScorched ? "scorched_scriptorium" : "▤",
            site: archiveSite,
            archiveId: regionArchive?.id ?? null,
            label: archiveSite?.name || "District Scriptorium",
            detail: `${archStat}${archiveSite ? ` · Integ ${Math.round((archiveSite.integrity ?? 1) * 100)}%` : ""}`,
            bioBrief: formatSiteBioBrief(archiveSite),
            tooltipTitle: `▤ ${archiveSite?.name || "District Scriptorium"}`,
            tooltipLive: `${archStat}${archiveSite ? ` (integrity ${Math.round((archiveSite.integrity ?? 1) * 100)}%)` : ""}. Click to inspect & open the Scriptorium Bookshelf.${formatSiteBioTooltip(archiveSite)}`,
          };
        } else if (rawKind === "sluice") {
          bEntry = {
            ...bEntry,
            kind: (sluiceSite && (sluiceSite.integrity ?? 1) < 0.55) ? "sluice_damaged" : "sluice_ok",
            hotspotKind: "sluice",
            glyph: "≡",
            site: sluiceSite,
            label: sluiceSite?.name || "District Canal Sluice",
            detail: `${sluiceIntegPct != null ? `Integ ${sluiceIntegPct}%` : "Intake gate"} · Stress ${stress != null ? stress.toFixed(2) : "—"} · Aquifer ${Math.round(wt * 100)}%`,
            bioBrief: sluiceBioBrief,
            tooltipTitle: `≡ ${sluiceSite?.name || "District Canal Sluice"}`,
            tooltipLive: `${sluiceIntegPct != null ? `Integrity ${sluiceIntegPct}%` : "Irrigation intake"}, sluice stress ${stress != null ? stress.toFixed(2) : "?"}, aquifer ${Math.round(wt * 100)}%.${formatSiteBioTooltip(sluiceSite)}`,
          };
        } else if (rawKind === "shrine") {
          bEntry = {
            ...bEntry,
            kind: "shrine",
            hotspotKind: "shrine",
            glyph: "†",
            site: shrineSite,
            label: shrineSite?.name || "District Shrine",
            detail: `${shrineSite ? `Integ ${Math.round((shrineSite.integrity ?? 1) * 100)}% · ` : ""}Heresy ${her.toFixed(2)}`,
            bioBrief: formatSiteBioBrief(shrineSite),
            tooltipTitle: `† ${shrineSite?.name || "District Shrine"}`,
            tooltipLive: `Heresy pressure ${her.toFixed(2)}, dominant creed ${r.dominant_creed || "—"}.${formatSiteBioTooltip(shrineSite)}`,
          };
        } else if (rawKind === "ruin") {
          bEntry = {
            ...bEntry,
            kind: "ruin",
            hotspotKind: "ruin",
            glyph: "Ω",
            site: ruinSite,
            label: ruinSite?.name || "Pre-Collapse Ruin",
            detail: `Pre-collapse relic · ${builderLabel}`,
            bioBrief: formatSiteBioBrief(ruinSite),
            tooltipTitle: `Ω ${ruinSite?.name || "Pre-Collapse Ruin"}`,
            tooltipLive: `Excavatable pre-collapse ruin holding ancient salvage & fragments.${formatSiteBioTooltip(ruinSite)}`,
          };
        } else if (rawKind === "bazaar") {
          bEntry = {
            ...bEntry,
            kind: "bazaar",
            hotspotKind: "bazaar",
            glyph: flags.priceFog ? "price_fog" : "market_price",
            label: "District Bazaar",
            detail: bazDetail,
            tooltipTitle: "◈ District Bazaar",
            tooltipLive: bazTooltip,
          };
        }

        if (underConstruction) {
          bEntry.glyph = isSovereign ? "urban_charter" : "civilian_sprawl";
          bEntry.label = `${kindTitle} (${pct}%)`;
          bEntry.detail = `Under Construction (${progress}/${totalWork}) · ${builderLabel}`;
          bEntry.tooltipTitle = `⚒ ${kindTitle} — Under Construction (${pct}%)`;
          bEntry.tooltipLive = `Under Construction · ${builderLabel} (${progress}/${totalWork} work done at [${cx},${cy}]).`;
        }

        buildings.set(ck, bEntry);
      }
    } else {
      // Static fallback diorama when no simulated DistrictGrid is present
      buildings.set("7,5", {
        kind: "hold",
        hotspotKind: "hold",
        glyph: "⌂",
        site: settlementSite,
        label: settlementSite?.name || `${r.name} Hold`,
        detail: `${holdGovStr}${holdInteg ? ` · ${holdInteg}` : ""} · Unrest ${unr.toFixed(2)}`,
        bioBrief: holdBioBrief,
        tooltipTitle: `⌂ ${settlementSite?.name || `${r.name} Hold`}`,
        tooltipLive: `${holdGovStr}. Stocks F:${foodStock ?? "?"} / W:${waterStock ?? "?"} / S:${salvageStock ?? "?"}, unrest ${unr.toFixed(2)}${holdInteg ? `, ${holdInteg}` : ""}.${formatSiteBioTooltip(settlementSite)}`,
      });

      buildings.set("5,5", {
        kind: "granary",
        hotspotKind: "granary",
        glyph: "Food Days",
        site: granarySite || settlementSite,
        label: granarySite?.name || "West Granary Silos",
        detail: `${foodStock ?? "—"} food (${fd ?? "—"}d)${granInteg}${granHoardStr}`,
        bioBrief: granBioBrief,
        tooltipTitle: `⌂ ${granarySite?.name || "West Granary Silos"}`,
        tooltipLive: `True granary reserves: ${foodStock ?? "?"} food (${fd ?? "?"}d)${granInteg}${granHoardStr}.${formatSiteBioTooltip(granarySite || settlementSite)}`,
        foodDays: fd,
      });
      buildings.set("6,4", {
        kind: "granary",
        hotspotKind: "granary",
        glyph: flags.skimming ? "secret_stash" : "Food Days",
        site: granarySite || settlementSite,
        label: "North Granary Silos",
        detail: flags.skimming
          ? `Ledger discrepancy! True ${fd ?? "—"}d${granHoardStr}`
          : `${foodStock ?? "—"} food (${fd ?? "—"}d)`,
        bioBrief: granBioBrief,
        tooltipTitle: `⌂ North Granary Silos${flags.skimming ? " (SKIMMING ALERT)" : ""}`,
        tooltipLive: `${flags.skimming ? "Falsified ledger / skimming detected vs reported silo stock! " : ""}True stores: ${foodStock ?? "?"} food (${fd ?? "?"}d)${granHoardStr}.${formatSiteBioTooltip(granarySite || settlementSite)}`,
        foodDays: fd,
        ghost: flags.skimming,
      });

      if (archiveSite || regionArchive || (r.pop_cohorts || []).some((c) => (c.literacy ?? 0) > 0.35)) {
        const archEntries = regionArchive?.entries || [];
        const archCap = regionArchive?.capacity_slots ?? 0;
        const avgCl = archEntries.length
          ? archEntries.reduce((acc, e) => acc + (e.clarity ?? 1), 0) / archEntries.length
          : null;
        const archBioBrief = formatSiteBioBrief(archiveSite);
        const archStat = regionArchive
          ? `${archEntries.length}/${archCap} scrolls${avgCl != null ? ` · avg cl ${Math.round(avgCl * 100)}%` : ""}${hasScorched ? " · SCORCHED!" : ""}`
          : "Regional records & ledger scripts";
        buildings.set("9,5", {
          kind: "archive",
          hotspotKind: "scriptorium",
          glyph: hasScorched ? "scorched_scriptorium" : "▤",
          site: archiveSite,
          archiveId: regionArchive?.id ?? null,
          label: archiveSite?.name || "District Scriptorium",
          detail: `${archStat}${archiveSite ? ` · Integ ${Math.round((archiveSite.integrity ?? 1) * 100)}%` : ""}`,
          bioBrief: archBioBrief,
          tooltipTitle: `▤ ${archiveSite?.name || "District Scriptorium"}`,
          tooltipLive: `${archStat}${archiveSite ? ` (integrity ${Math.round((archiveSite.integrity ?? 1) * 100)}%)` : ""}. Click to inspect & open the Scriptorium Bookshelf.${formatSiteBioTooltip(archiveSite)}`,
        });
      }

      buildings.set("3,10", {
        kind: (sluiceSite && (sluiceSite.integrity ?? 1) < 0.55) ? "sluice_damaged" : "sluice_ok",
        hotspotKind: "sluice",
        glyph: "≡",
        site: sluiceSite,
        label: sluiceSite?.name || "District Canal Sluice",
        detail: `${sluiceIntegPct != null ? `Integ ${sluiceIntegPct}%` : "Intake gate"} · Stress ${stress != null ? stress.toFixed(2) : "—"} · Aquifer ${Math.round(wt * 100)}%`,
        bioBrief: sluiceBioBrief,
        tooltipTitle: `≡ ${sluiceSite?.name || "District Canal Sluice"}`,
        tooltipLive: `${sluiceIntegPct != null ? `Integrity ${sluiceIntegPct}%` : "Irrigation intake"}, sluice stress ${stress != null ? stress.toFixed(2) : "?"}, aquifer ${Math.round(wt * 100)}%.${formatSiteBioTooltip(sluiceSite)}`,
      });

      if (shrineSite) {
        const shrineBioBrief = formatSiteBioBrief(shrineSite);
        buildings.set("12,5", {
          kind: "shrine",
          hotspotKind: "shrine",
          glyph: "†",
          site: shrineSite,
          label: shrineSite.name,
          detail: `Integ ${Math.round((shrineSite.integrity ?? 1) * 100)}% · Heresy ${her.toFixed(2)}`,
          bioBrief: shrineBioBrief,
          tooltipTitle: `† ${shrineSite.name}`,
          tooltipLive: `Integrity ${Math.round((shrineSite.integrity ?? 1) * 100)}%, regional heresy pressure ${her.toFixed(2)}, dominant creed ${r.dominant_creed || "—"}.${formatSiteBioTooltip(shrineSite)}`,
        });
      }

      if (ruinSite) {
        const ruinBioBrief = formatSiteBioBrief(ruinSite);
        buildings.set("13,12", {
          kind: "ruin",
          hotspotKind: "ruin",
          glyph: "Ω",
          site: ruinSite,
          label: ruinSite.name,
          detail: `Pre-collapse ${ruinSite.kind} · Integ ${Math.round((ruinSite.integrity ?? 1) * 100)}%`,
          bioBrief: ruinBioBrief,
          tooltipTitle: `Ω ${ruinSite.name}`,
          tooltipLive: `Pre-collapse ${ruinSite.kind} (integrity ${Math.round((ruinSite.integrity ?? 1) * 100)}%) holding excavatable salvage and ancient ecological fragments.${formatSiteBioTooltip(ruinSite)}`,
        });
      }

      buildings.set("10,8", {
        kind: "bazaar",
        hotspotKind: "bazaar",
        glyph: flags.priceFog ? "price_fog" : "market_price",
        label: "District Bazaar",
        detail: bazDetail,
        bioBrief: "",
        tooltipTitle: "◈ District Bazaar",
        tooltipLive: bazTooltip,
      });
      buildings.set("11,8", {
        kind: "bazaar",
        hotspotKind: "bazaar",
        glyph: flags.priceFog ? "price_fog" : "market_price",
        label: "South Market Stall",
        detail: flags.priceFog ? `PRICE FOG: street $${mkt?.food_price?.toFixed(2)} vs off $${mkt?.official_food_price?.toFixed(2)}` : bazDetail,
        bioBrief: "",
        tooltipTitle: "◈ South Market Stall",
        tooltipLive: bazTooltip,
      });
    }

    // Place Permanent World Scars on thematic 16×16 district tiles (avoiding collisions)
    const districtScars = new Map();
    const preferredScarCoord = {
      collapsed_aquifer: [6, 10],
      salt_sinkhole: [3, 12],
      vitrified_pass: [13, 6],
      scorched_scriptorium: [9, 6],
    };
    const fallbackScarCoords = [[4, 12], [12, 9], [2, 6], [11, 13], [8, 12], [14, 10], [1, 13], [14, 2]];
    let fbIdx = 0;
    for (const sc of regScars) {
      const k = String(sc.kind || "collapsed_aquifer").toLowerCase();
      let coord = preferredScarCoord[k] || null;
      if (!coord || districtScars.has(`${coord[0]},${coord[1]}`) || buildings.has(`${coord[0]},${coord[1]}`)) {
        coord = null;
        while (fbIdx < fallbackScarCoords.length) {
          const cand = fallbackScarCoords[fbIdx++];
          const ck = `${cand[0]},${cand[1]}`;
          if (!districtScars.has(ck) && !buildings.has(ck)) {
            coord = cand;
            break;
          }
        }
      }
      if (!coord) continue;
      const scMeta = getScarMeta(k);
      districtScars.set(`${coord[0]},${coord[1]}`, {
        scar: sc,
        scarKind: k,
        label: `☈ ${scMeta.label}`,
        detail: `Formed t${sc.formed_tick ?? "?"} · ${scMeta.shortEffect}${sc.summary ? ` · ${sc.summary}` : ""}`,
        tooltipTitle: `☈ ${scMeta.label} (${r.name})`,
        tooltipLive: `Formed t${sc.formed_tick ?? "?"}: ${sc.summary || scMeta.shortEffect}. ${scMeta.effect}`,
      });
    }

    // Town Square Crowd summary for clickable/hoverable hotspot
    const cohorts = r.pop_cohorts || [];
    const topCohortsStr = cohorts.slice(0, 3).map((c) => `${c.size} ${c.profession}`).join(", ");
    const crowdDetail = `${r.pop_total ?? 0} POP · ${r.dominant_creed || "mixed"} (${Math.round((r.minority_share || 0) * 100)}% min) · Surv ${Math.round((r.pop_survival ?? 1) * 100)}% · Mil ${(r.pop_militancy ?? 0).toFixed(2)}`;
    const crowdTooltip = `${r.pop_total ?? 0} citizens in ${r.name}: ${topCohortsStr || "local strata"}. Survival ${Math.round((r.pop_survival ?? 1) * 100)}%, militancy ${(r.pop_militancy ?? 0).toFixed(2)}, dominant creed ${r.dominant_creed || "—"} (${Math.round((r.minority_share || 0) * 100)}% minority).${(r.contagion_ticks || 0) > 0 ? ` ☣ Active spore-cough contagion (${r.contagion_ticks}t)!` : ""}`;

    // Build hit-test tiles & draw 16×16 in exact painter's order (gx + gy)
    this.districtHitTiles = [];
    this.districtHotspots = [];
    this.personHitboxes = [];
    const hoveredTileKey =
      (this.hoveredHit?.kind === "district_tile" || this.hoveredHit?.kind === "district_hotspot") &&
      this.hoveredHit.gx != null &&
      this.hoveredHit.gy != null
        ? `${this.hoveredHit.gx},${this.hoveredHit.gy}`
        : null;
    const hoveredCrowd = this.hoveredHit?.hotspotKind === "crowd";
    let hoveredOverlayTag = null;
    const pendingProgressBars = [];
    const smokeEmitters = [];

    // Precompute SC2K 16-mask road/canal neighbor graphs & automatic canal bridges
    const roadSet = new Set();
    const canalSet = new Set();
    const sluiceSet = new Set();
    const bridgeAxisMap = new Map(); // "gx,gy" -> "ns" | "ew"
    if (simDistrict) {
      for (const [k, dec] of simDecals.entries()) {
        if (dec.kind === "road") roadSet.add(k);
        else if (dec.kind === "canal") canalSet.add(k);
      }
      for (const [k, b] of buildings.entries()) {
        if (b.hotspotKind === "sluice" || b.kind === "sluice_ok" || b.kind === "sluice_damaged") {
          sluiceSet.add(k);
        }
      }
      for (const k of canalSet) {
        const [cxStr, cyStr] = k.split(",");
        const gx0 = Number(cxStr);
        const gy0 = Number(cyStr);
        const roadN = roadSet.has(`${gx0},${gy0 - 1}`);
        const roadS = roadSet.has(`${gx0},${gy0 + 1}`);
        const roadE = roadSet.has(`${gx0 + 1},${gy0}`);
        const roadW = roadSet.has(`${gx0 - 1},${gy0}`);
        const canalN = canalSet.has(`${gx0},${gy0 - 1}`);
        const canalS = canalSet.has(`${gx0},${gy0 + 1}`);
        const canalE = canalSet.has(`${gx0 + 1},${gy0}`);
        const canalW = canalSet.has(`${gx0 - 1},${gy0}`);
        if (
          (roadN && roadS) ||
          (roadN && canalS && roadSet.has(`${gx0},${gy0 + 2}`)) ||
          (roadS && canalN && roadSet.has(`${gx0},${gy0 - 2}`))
        ) {
          bridgeAxisMap.set(k, "ns");
        } else if (
          (roadE && roadW) ||
          (roadE && canalW && roadSet.has(`${gx0 - 2},${gy0}`)) ||
          (roadW && canalE && roadSet.has(`${gx0 + 2},${gy0}`))
        ) {
          bridgeAxisMap.set(k, "ew");
        }
      }
    }

    const computeRoadMask = (gx0, gy0) => {
      let m = 0;
      if (roadSet.has(`${gx0},${gy0 - 1}`) || bridgeAxisMap.get(`${gx0},${gy0 - 1}`) === "ns") m |= 1; // N
      if (roadSet.has(`${gx0 + 1},${gy0}`) || bridgeAxisMap.get(`${gx0 + 1},${gy0}`) === "ew") m |= 2; // E
      if (roadSet.has(`${gx0},${gy0 + 1}`) || bridgeAxisMap.get(`${gx0},${gy0 + 1}`) === "ns") m |= 4; // S
      if (roadSet.has(`${gx0 - 1},${gy0}`) || bridgeAxisMap.get(`${gx0 - 1},${gy0}`) === "ew") m |= 8; // W
      return m;
    };

    const computeCanalMask = (gx0, gy0) => {
      let m = 0;
      const isWater = (x, y) => canalSet.has(`${x},${y}`) || sluiceSet.has(`${x},${y}`);
      if (isWater(gx0, gy0 - 1)) m |= 1; // N
      if (isWater(gx0 + 1, gy0)) m |= 2; // E
      if (isWater(gx0, gy0 + 1)) m |= 4; // S
      if (isWater(gx0 - 1, gy0)) m |= 8; // W
      return m;
    };

    for (let sum = 0; sum <= 30; sum++) {
      for (let gx = 0; gx < 16; gx++) {
        const gy = sum - gx;
        if (gy < 0 || gy >= 16) continue;

        const elev = this._districtElevation(gx, gy);
        const wp = tileToWorld(gx, gy, elev);
        const drawX = Math.round(wp.x - TILE_W / 2);
        const drawY = Math.round(wp.y - TILE_H / 2);
        const key = `${gx},${gy}`;

        const simDecal = simDecals.get(key);
        const isCanalTile = simDistrict ? (simDecal?.kind === "canal") : (gy === 10);

        const variant = hashInt(r.id * 41 + gx * 13 + gy * 29) % 3;
        const tileBiome = isCanalTile ? "sluice_valley" : r.biome_tag;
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

        if (simDistrict) {
          if (simDecal) {
            if (simDecal.kind === "road") {
              const rMask = computeRoadMask(gx, gy);
              ctx.drawImage(atlas.getRoadTile(rMask), drawX, drawY);
              tileMeta.kind = "road";
              tileMeta.glyph = "urban_charter";
              tileMeta.label = simDecal.label;
              tileMeta.detail = simDecal.detail;
            } else if (simDecal.kind === "canal") {
              const bAxis = bridgeAxisMap.get(key);
              if (bAxis) {
                ctx.drawImage(atlas.getBridgeTile(bAxis, frame2), drawX, drawY - 8);
                tileMeta.kind = "bridge";
                tileMeta.glyph = "urban_charter";
                tileMeta.label = "Stone Canal Bridge";
                tileMeta.detail = `Arched sandstone crossing · ${simDecal.detail}`;
              } else {
                const cMask = computeCanalMask(gx, gy);
                ctx.drawImage(atlas.getCanalTile(cMask, frame2), drawX, drawY);
                tileMeta.kind = "canal";
                tileMeta.glyph = "~";
                tileMeta.label = simDecal.label;
                tileMeta.detail = simDecal.detail;
              }
            } else if (simDecal.kind === "farm_terrace") {
              ctx.drawImage(atlas.decals[farmHealthy ? "farm_healthy" : "farm_withered"], drawX, drawY);
              tileMeta.kind = "farm";
              tileMeta.glyph = "Food Days";
              tileMeta.label = farmHealthy ? "Irrigated Crop Terrace" : "Salt-Stressed Crop Terrace";
              tileMeta.detail = simDecal.detail;
            }
          }
        } else {
          // Static fallback canal & farms (with auto-tiled canal + central sandstone bridge at gx=5)
          if (gy === 10) {
            if (gx === 5) {
              ctx.drawImage(atlas.getBridgeTile("ns", frame2), drawX, drawY - 8);
              tileMeta.kind = "bridge";
              tileMeta.glyph = "urban_charter";
              tileMeta.label = "Stone Canal Bridge";
              tileMeta.detail = `Arched sandstone crossing · Aquifer ${Math.round(wt * 100)}%`;
            } else {
              const fallbackCanalMask = (gx > 0 ? 8 : 0) | (gx < 15 ? 2 : 0);
              ctx.drawImage(atlas.getCanalTile(fallbackCanalMask, frame2), drawX, drawY);
              tileMeta.kind = "canal";
              tileMeta.glyph = "~";
              tileMeta.label = "District Irrigation Canal";
              tileMeta.detail = `Aquifer level ${Math.round(wt * 100)}%`;
            }
          }
          const isFarm = gy >= 11 && gy <= 14 && gx >= 1 && gx <= 9 && gx !== 5;
          if (isFarm) {
            ctx.drawImage(atlas.decals[farmHealthy ? "farm_healthy" : "farm_withered"], drawX, drawY);
            tileMeta.kind = "farm";
            tileMeta.glyph = "Food Days";
            tileMeta.label = farmHealthy ? "Irrigated Crop Terraces" : "Parched / Salt-Stressed Crops";
            tileMeta.detail = `Food ${fd ?? "—"}d · Salinity ${sal.toFixed(2)}`;
          }
        }

        // Town Square Plaza tiles (gx 6..8, gy 8..9 when static, or unoccupied plaza near Hold)
        const isTownSquare = !buildings.has(key) && !simDecal && gx >= 6 && gx <= 8 && gy >= 8 && gy <= 9;
        if (isTownSquare) {
          this._drawDiamondFill(
            ctx,
            wp.x,
            wp.y,
            hoveredCrowd ? "rgba(255, 226, 122, 0.24)" : "rgba(180, 162, 132, 0.14)"
          );
          tileMeta.kind = "crowd";
          tileMeta.hotspotKind = "crowd";
          tileMeta.glyph = "pops";
          tileMeta.label = `${r.name} Town Square Crowd`;
          tileMeta.detail = crowdDetail;
          tileMeta.tooltipTitle = `☻ ${r.name} Town Square Crowd`;
          tileMeta.tooltipLive = crowdTooltip;
        }

        // Creeping salt crust proportional to real eco.salinity
        const saltSeed = (hashInt(r.id * 17 + gx * 53 + gy * 71) % 100) / 100;
        if (sal >= 0.35 && !isCanalTile && saltSeed < (sal - 0.28) * 1.15) {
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
          this._drawDiamondFill(ctx, wp.x, wp.y, "rgba(255, 226, 122, 0.28)");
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

        // Wave A4: 32×32 Cellular Biosphere micro-cell sub-diamonds (2×2 per macro-tile)
        if (this.bioOverlay && this.townDetail?.biosphere && this.townDetail.region_id === r.id) {
          this._drawBioTileSubcells(ctx, this.townDetail.biosphere, gx, gy, wp.x, wp.y, pulse, frame2);
        }

        // Stamp District Building (including Living City tiles & animated construction scaffolding!)
        const b = buildings.get(key);
        if (b) {
          let spr = null;
          if (b.kind === "hold") spr = atlas.getHoldSprite(fCol, frame2);
          else if (b.kind === "granary") spr = atlas.getGranarySprite(b.foodDays, false);
          else if (b.kind === "workshop") spr = atlas.buildings.workshop[frame2];
          else if (b.kind === "bazaar") spr = atlas.buildings.bazaar_anim ? atlas.buildings.bazaar_anim[frame2] : atlas.buildings.bazaar;
          else if (b.kind === "road") spr = null;
          else if (b.kind === "canal") spr = null;
          else if (b.kind === "farm_terrace") spr = null;
          else spr = atlas.buildings[b.kind] || null;

          if (!b.underConstruction && (b.kind === "workshop" || b.kind === "bazaar")) {
            smokeEmitters.push({
              x: wp.x + (b.kind === "workshop" ? 6 : 0),
              y: wp.y - (b.kind === "workshop" ? 20 : 12),
              seed: gx * 31 + gy * 17 + (b.kind === "workshop" ? 3 : 11),
              warm: b.kind === "bazaar",
            });
          }

          if (hoveredTileKey === key) {
            this._drawPulseRing(ctx, wp.x, wp.y - 2, 22, "#ffe478");
            hoveredOverlayTag = { x: wp.x, y: wp.y - 39, text: b.label };
          }

          if (b.underConstruction) {
            // Subtle construction site foundation pad + ghosted target silhouette + animated scaffolding!
            this._drawDiamondFill(
              ctx,
              wp.x,
              wp.y,
              b.isSovereign ? "rgba(99, 210, 255, 0.22)" : "rgba(240, 196, 81, 0.20)"
            );
            if (spr) {
              ctx.save();
              ctx.globalAlpha = 0.42;
              ctx.drawImage(spr, Math.round(wp.x - 24), Math.round(wp.y - 33));
              ctx.restore();
            }
            ctx.drawImage(atlas.buildings.scaffolding[frame2], Math.round(wp.x - 24), Math.round(wp.y - 33));
            pendingProgressBars.push({ wx: wp.x, wy: wp.y, pct: b.pct, isSovereign: b.isSovereign });
          } else {
            if (spr) {
              ctx.drawImage(spr, Math.round(wp.x - 24), Math.round(wp.y - 33));
            }
            // Ghosted "reported" silo silhouette + wax seal if Governor is skimming!
            if (b.ghost) {
              ctx.drawImage(atlas.getGranarySprite(60, true), Math.round(wp.x - 17), Math.round(wp.y - 38));
              ctx.drawImage(atlas.decals.wax_fog_stamp, Math.round(wp.x + 6), Math.round(wp.y - 42));
            }
          }

          tileMeta.kind = b.kind;
          tileMeta.hotspotKind = b.hotspotKind;
          tileMeta.glyph = b.glyph;
          tileMeta.label = b.label;
          tileMeta.detail = b.detail;
          tileMeta.bioBrief = b.bioBrief;
          tileMeta.siteId = b.site?.id ?? null;
          tileMeta.archiveId = b.archiveId ?? null;
          tileMeta.tooltipTitle = b.tooltipTitle;
          tileMeta.tooltipLive = b.tooltipLive;

          this.districtHotspots.push({
            kind: "district_hotspot",
            hotspotKind: b.hotspotKind,
            regionId: r.id,
            gx,
            gy,
            x: Math.round(wp.x - 22),
            y: Math.round(wp.y - 34),
            w: 44,
            h: 44,
            glyph: b.glyph,
            label: b.label,
            detail: b.detail,
            bioBrief: b.bioBrief,
            siteId: b.site?.id ?? null,
            archiveId: b.archiveId ?? null,
            tooltipTitle: b.tooltipTitle,
            tooltipLive: b.tooltipLive,
          });
        }

        // Stamp Permanent World Scar in 16×16 District Diorama!
        const dScar = districtScars.get(key);
        if (dScar) {
          this._drawDiamondFill(ctx, wp.x, wp.y, `rgba(226, 72, 58, ${(0.20 + 0.08 * pulse).toFixed(2)})`);
          const scSpr = atlas.getScarSprite(dScar.scarKind, frame2);
          ctx.drawImage(scSpr, Math.round(wp.x - 24), Math.round(wp.y - 33));
          if (hoveredTileKey === key) {
            this._drawPulseRing(ctx, wp.x, wp.y - 2, 22, "#ff9b70");
            hoveredOverlayTag = { x: wp.x, y: wp.y - 36, text: dScar.label };
          }
          tileMeta.kind = "scar";
          tileMeta.hotspotKind = "scar";
          tileMeta.scarKind = dScar.scarKind;
          tileMeta.glyph = dScar.scarKind;
          tileMeta.label = dScar.label;
          tileMeta.detail = dScar.detail;
          tileMeta.tooltipTitle = dScar.tooltipTitle;
          tileMeta.tooltipLive = dScar.tooltipLive;

          this.districtHotspots.push({
            kind: "district_hotspot",
            hotspotKind: "scar",
            scarKind: dScar.scarKind,
            regionId: r.id,
            gx,
            gy,
            x: Math.round(wp.x - 22),
            y: Math.round(wp.y - 28),
            w: 44,
            h: 38,
            glyph: dScar.scarKind,
            label: dScar.label,
            detail: dScar.detail,
            tooltipTitle: dScar.tooltipTitle,
            tooltipLive: dScar.tooltipLive,
            raw: dScar.scar,
          });
        }

        this.districtHitTiles.push(tileMeta);
      }
    }

    // Draw miniature progress bars cleanly on top of all scaffolding!
    for (const pb of pendingProgressBars) {
      this._drawConstructionProgressBar(ctx, pb.wx, pb.wy, pb.pct, pb.isSovereign);
    }

    // Subtle rising pixel chimney/brazier smoke wisps above workshops & bazaars
    if (smokeEmitters.length) {
      ctx.save();
      for (const em of smokeEmitters) {
        for (let i = 0; i < 3; i++) {
          const phase = ((ts / 1400) + (em.seed % 11) * 0.13 + i * 0.33) % 1;
          const sx = Math.round(em.x + Math.sin(phase * 4.5 + em.seed) * 2.2);
          const sy = Math.round(em.y - phase * 11);
          const alpha = ((1 - phase) * 0.45).toFixed(2);
          ctx.fillStyle = em.warm
            ? `rgba(218, 206, 186, ${alpha})`
            : `rgba(176, 172, 178, ${alpha})`;
          ctx.fillRect(sx, sy, phase > 0.55 ? 2 : 1, phase > 0.55 ? 2 : 1);
        }
      }
      ctx.restore();
    }

    // Wave A4: Render Individual Walking Living Citizens from /v1/spectator/town (or static crowd fallback)
    const sqOrigin = tileToWorld(7.2, 8.5, 1);
    const hasLivingPeople =
      this.townDetail &&
      this.townDetail.region_id === r.id &&
      Array.isArray(this.townDetail.people) &&
      this.townDetail.people.length > 0;

    if (hasLivingPeople) {
      this._drawLivingTownPeople(ctx, r, ts, pulse);
    } else {
      this.personHitboxes = [];
      this._drawDistrictCrowd(ctx, r, ts);
      this.districtHotspots.push({
        kind: "district_hotspot",
        hotspotKind: "crowd",
        regionId: r.id,
        gx: 7,
        gy: 8,
        x: Math.round(sqOrigin.x - 38),
        y: Math.round(sqOrigin.y - 18),
        w: 76,
        h: 36,
        glyph: "pops",
        label: `${r.name} Town Square Crowd`,
        detail: crowdDetail,
        tooltipTitle: `☻ ${r.name} Town Square Crowd`,
        tooltipLive: crowdTooltip,
      });
      if (hoveredCrowd) {
        hoveredOverlayTag = { x: sqOrigin.x, y: sqOrigin.y - 24, text: `Town Square (${r.pop_total ?? 0} POP)` };
      }
    }

    // Crisp floating pixel reticle label over hovered District Hotspot
    if (hoveredOverlayTag) {
      ctx.save();
      ctx.font = '700 9.5px "JetBrains Mono", monospace';
      const tw = ctx.measureText(hoveredOverlayTag.text).width + 10;
      const bx = Math.round(hoveredOverlayTag.x - tw / 2);
      const by = Math.round(hoveredOverlayTag.y - 12);
      ctx.fillStyle = "rgba(16, 13, 9, 0.94)";
      ctx.fillRect(bx, by, tw, 15);
      ctx.strokeStyle = "#ffe478";
      ctx.lineWidth = 1;
      ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 14);
      ctx.fillStyle = "#fff3cf";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(hoveredOverlayTag.text, bx + tw / 2, by + 8);
      ctx.restore();
    }

    // Bazaar Floating Price Placard anchored on actual Bazaar cell
    const bazElev = this._districtElevation(Math.round(bazaarCoord[0]), Math.round(bazaarCoord[1]));
    const bazPos = tileToWorld(bazaarCoord[0], bazaarCoord[1], bazElev);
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
    const holdElev = this._districtElevation(holdCoord[0], holdCoord[1]);
    const holdWp = tileToWorld(holdCoord[0], holdCoord[1], holdElev);
    if (sp >= 0.42) this._drawSporeMotes(ctx, centerWp.x, centerWp.y, r.id, sp * 1.4, ts);
    if ((r.contagion_ticks || 0) > 0) {
      this._drawContagionHaze(ctx, centerWp.x, centerWp.y, r.id, r.contagion_ticks, ts, 1.7);
    }
    if (lootedMap.has(r.id)) {
      const gElev = this._districtElevation(Math.round(granaryCoord[0]), Math.round(granaryCoord[1]));
      const granWp = tileToWorld(granaryCoord[0], granaryCoord[1], gElev);
      this._drawLootEmbers(ctx, granWp.x, granWp.y - 10, r.id, ts, 1.5);
    }
    if ((r.symptoms || []).includes("sym:glass_storm")) this._drawGlassStorm(ctx, centerWp.x, centerWp.y, r.id, ts);
    if (r.governor?.plotting_coup) {
      this._drawPulseRing(ctx, holdWp.x, holdWp.y - 6, 26 + pulse * 6, `rgba(242, 72, 64, ${(0.55 + 0.45 * pulse).toFixed(2)})`);
    }

    // Golden Merchant Balance Scale Customs Seizure Banner in 16×16 District View!
    const seizedInfo = this._seizedCustomsMap().get(r.id);
    if (seizedInfo && atlas.decals.customs_banner) {
      const bobY = Math.round(Math.sin(ts / 340 + r.id) * 1.5);
      const bx = Math.round(holdWp.x - 12);
      const by = Math.round(holdWp.y - 64 + bobY);
      this._drawPulseRing(ctx, holdWp.x, holdWp.y - 36, 19 + pulse * 3, `rgba(240, 196, 81, ${(0.45 + 0.35 * pulse).toFixed(2)})`);
      ctx.drawImage(atlas.decals.customs_banner, bx, by);

      const tag = `⚖ CUSTOMS SEIZED · ${seizedInfo.syndicate_name}`;
      ctx.save();
      ctx.font = '700 9.5px "JetBrains Mono", monospace';
      const tw = ctx.measureText(tag).width + 12;
      const px0 = Math.round(holdWp.x - tw / 2);
      const py0 = by - 18;
      ctx.fillStyle = "rgba(62, 18, 16, 0.94)";
      ctx.fillRect(px0, py0, tw, 15);
      ctx.strokeStyle = "#f0c451";
      ctx.lineWidth = 1;
      ctx.strokeRect(px0 + 0.5, py0 + 0.5, tw - 1, 14);
      ctx.fillStyle = "#ffe896";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(tag, px0 + tw / 2, py0 + 8);
      ctx.restore();

      this.districtHotspots.push({
        kind: "district_hotspot",
        hotspotKind: "customs_banner",
        regionId: r.id,
        gx: holdCoord[0],
        gy: holdCoord[1],
        x: bx - 4,
        y: py0 - 2,
        w: Math.max(32, tw),
        h: 46,
        glyph: "customs_seized",
        label: `⚖ Customs Seized (${r.name})`,
        detail: `${seizedInfo.syndicate_name} collects port tariffs in ${r.name}`,
        tooltipTitle: `⚖ Port Customs Seized — ${r.name}`,
        tooltipLive: `${seizedInfo.syndicate_name} seized port tariffs in ${r.name} following sovereign default.`,
      });
    }

    // Click-on-Map GM Toolbelt Target Reticle in 16×16 District View!
    if (this.gmTool && this.hoveredHit) {
      const meta = this._gmToolMeta();
      if (meta) {
        const text = `[GM: ${meta.verb} ${r.name}]`;
        ctx.save();
        ctx.font = '700 11px "JetBrains Mono", monospace';
        const tw = ctx.measureText(text).width + 16;
        const bx = Math.round(centerWp.x - tw / 2);
        const by = Math.round(centerWp.y - 84);
        ctx.fillStyle = "rgba(48, 10, 10, 0.95)";
        ctx.fillRect(bx, by, tw, 20);
        ctx.strokeStyle = pulse > 0.5 ? "#ffe066" : "#ff4c45";
        ctx.lineWidth = 1.5;
        ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 19);
        ctx.fillStyle = "#fff1b8";
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(text, bx + tw / 2, by + 10.5);
        ctx.restore();
      }
    }
  }

  _drawSubDiamondFill(ctx, cx, cy, halfW, halfH, fillStyle) {
    ctx.fillStyle = fillStyle;
    ctx.beginPath();
    ctx.moveTo(cx, cy - halfH);
    ctx.lineTo(cx + halfW, cy);
    ctx.lineTo(cx, cy + halfH);
    ctx.lineTo(cx - halfW, cy);
    ctx.closePath();
    ctx.fill();
  }

  _drawBioTileSubcells(ctx, bio, gx, gy, tileCx, tileCy, pulse, frame2) {
    const bw = bio.width || 32;
    const bh = bio.height || 32;
    const subHW = TILE_W / 4; // 12
    const subHH = TILE_H / 4; // 6

    // 4 sub-diamonds (ox, oy) cleanly partition macro tile (gx, gy)
    for (let oy = 0; oy < 2; oy++) {
      for (let ox = 0; ox < 2; ox++) {
        const bx = gx * 2 + ox;
        const by = gy * 2 + oy;
        if (bx < 0 || by < 0 || bx >= bw || by >= bh) continue;
        const idx = by * bw + bx;

        // Relative center offset inside macro diamond
        const sx = tileCx + (ox - oy) * subHW;
        const sy = tileCy + (ox + oy - 1) * subHH;

        const water = bio.water?.[idx] ?? 0;
        const org = bio.organism?.[idx] ?? 0;
        const biomass = bio.biomass?.[idx] ?? 0;
        const pathLoad = bio.pathogen_load?.[idx] ?? 0;

        // 1. Blue-teal shimmer where water > 130
        if (water > 130) {
          const wFrac = clamp((water - 130) / 125, 0, 1);
          const wAlpha = (0.16 + wFrac * 0.28 + pulse * 0.05).toFixed(2);
          this._drawSubDiamondFill(ctx, sx, sy, subHW, subHH, `rgba(52, 202, 218, ${wAlpha})`);
          if (wFrac > 0.35 && ((bx + by + frame2) & 1) === 0) {
            ctx.fillStyle = "rgba(182, 250, 255, 0.55)";
            ctx.fillRect(Math.round(sx - 2), Math.round(sy), 4, 1);
          }
        }

        // 2. Colored cellular organism colonies scaled by biomass
        const orgMeta = BIO_ORGANISMS[org];
        if (orgMeta && biomass > 4) {
          const bFrac = clamp(biomass / 255, 0.08, 1);
          const [r0, g0, b0] = orgMeta.rgb;
          const isLichen = org === 3;
          // Tone down AlkaliLichen alpha (<= 0.32) so town buildings, roads & walking citizens stay razor-sharp!
          const fillA = isLichen
            ? (0.12 + bFrac * 0.20).toFixed(2)
            : (0.20 + bFrac * 0.52).toFixed(2);
          this._drawSubDiamondFill(ctx, sx, sy, subHW - 0.5, subHH - 0.3, `rgba(${r0},${g0},${b0},${fillA})`);
          // Crisp pixel colony cluster in center of micro-cell
          ctx.fillStyle = isLichen ? `rgba(${r0},${g0},${b0},0.40)` : orgMeta.color;
          ctx.fillRect(Math.round(sx - 1), Math.round(sy - 1), 2, 2);
          if (biomass > 110 && !isLichen) {
            ctx.fillStyle = "rgba(255, 252, 232, 0.78)";
            ctx.fillRect(Math.round(sx), Math.round(sy - 1), 1, 1);
            ctx.fillStyle = orgMeta.color;
            ctx.fillRect(Math.round(sx - 3), Math.round(sy), 2, 1);
            ctx.fillRect(Math.round(sx + 2), Math.round(sy), 2, 1);
          } else if (biomass > 150 && isLichen) {
            ctx.fillStyle = "rgba(232, 226, 208, 0.32)";
            ctx.fillRect(Math.round(sx), Math.round(sy - 1), 1, 1);
          }
        }

        // 3. Pulsing crimson biohazard overlay wherever pathogen_load > 15
        if (pathLoad > 15) {
          const pFrac = clamp((pathLoad - 15) / 180, 0.15, 1);
          const pAlpha = (0.26 + pFrac * 0.42 + pulse * 0.18).toFixed(2);
          this._drawSubDiamondFill(ctx, sx, sy, subHW, subHH, `rgba(255, 42, 68, ${pAlpha})`);
          ctx.fillStyle = pulse > 0.5 ? "#ffd0d6" : "#ff425a";
          ctx.fillRect(Math.round(sx - 1), Math.round(sy - 1), 2, 2);
        }
      }
    }
  }

  _drawLivingTownPeople(ctx, r, ts, pulse) {
    const people = this.townDetail?.people || [];
    const now = performance.now();
    this.personHitboxes = [];

    const drawList = [];
    for (const p of people) {
      if (p?.id == null) continue;
      const interp = this._personInterp.get(p.id);
      let ix = Number(p.x ?? 16);
      let iy = Number(p.y ?? 16);
      if (interp) {
        const t = clamp((now - interp.startedAt) / Math.max(1, interp.duration), 0, 1);
        const ease = 1 - (1 - t) * (1 - t);
        ix = interp.fromX + (interp.toX - interp.fromX) * ease;
        iy = interp.fromY + (interp.toY - interp.fromY) * ease;
        interp.curX = ix;
        interp.curY = iy;
      }

      const gx = clamp(ix / 2.0, 0, 15.5);
      const gy = clamp(iy / 2.0, 0, 15.5);
      const elev = this._districtElevation(clamp(Math.floor(gx), 0, 15), clamp(Math.floor(gy), 0, 15));
      const wp = tileToWorld(gx, gy, elev);
      drawList.push({ p, gx, gy, wx: wp.x, wy: wp.y });
    }

    // Painter's order: draw back-to-front so nearer citizens stand cleanly in front
    drawList.sort((a, b) => (a.gx + a.gy) - (b.gx + b.gy) || a.p.id - b.p.id);

    let selectedTag = null;
    let hoveredTag = null;

    for (const item of drawList) {
      const { p, wx, wy } = item;
      const roleStr = String(p.role || "Citizen");
      const roleLow = roleStr.toLowerCase();
      const fsmLow = String(p.fsm_state || "idle").toLowerCase();
      const isSick = Number(p.infection_strain ?? 0) > 0 && String(p.infection_stage || "").toLowerCase() === "symptomatic";
      const isHealer = roleLow.includes("heal");
      const isSelected = this.selectedPersonId === p.id;
      const isHovered = this.hoveredHit?.kind === "person" && this.hoveredHit.personId === p.id;
      const isStill = fsmLow.includes("sick") || fsmLow.includes("sleep") || fsmLow.includes("rest");
      const bob = isStill ? 0 : (((this.animTick + p.id) >> 1) & 1);

      const fx = Math.round(wx - 2);
      const fy = Math.round(wy - 8 - bob);

      // Selected citizen bright golden diamond ring underneath
      if (isSelected || isHovered) {
        ctx.save();
        ctx.strokeStyle = isSelected ? "#ffe46b" : "#fff5cc";
        ctx.lineWidth = isSelected ? 1.8 : 1.2;
        ctx.beginPath();
        ctx.moveTo(wx, wy - 5);
        ctx.lineTo(wx + 9, wy);
        ctx.lineTo(wx, wy + 5);
        ctx.lineTo(wx - 9, wy);
        ctx.closePath();
        ctx.stroke();
        if (isSelected) {
          ctx.fillStyle = `rgba(255, 224, 102, ${(0.18 + 0.14 * pulse).toFixed(2)})`;
          ctx.fill();
        }
        ctx.restore();
      }

      // Symptomatic pulsing bio-crimson/green halo
      if (isSick) {
        this._drawPulseRing(
          ctx,
          wx,
          wy - 3,
          7 + pulse * 2.5,
          pulse > 0.5 ? "rgba(255, 62, 78, 0.85)" : "rgba(136, 232, 78, 0.80)"
        );
      }

      // Ground shadow dot
      ctx.fillStyle = "rgba(0, 0, 0, 0.52)";
      ctx.fillRect(fx, Math.round(wy - 1), 5, 2);

      // Crisp 6×10 pixel figure (dark 1px outline + head + role-colored tunic)
      ctx.fillStyle = "#120e0b";
      ctx.fillRect(fx - 1, fy - 1, 6, 10);

      // Head (seeded skin tone, slightly pale if sick)
      const skinCol = isSick
        ? "#c7d4a6"
        : PERSON_SKIN_TONES[hashInt(p.id * 17) % PERSON_SKIN_TONES.length];
      ctx.fillStyle = skinCol;
      ctx.fillRect(fx + 1, fy, 2, 2);

      // Role-colored tunic
      const tunicCol = personRoleColor(p.role, p.creed);
      ctx.fillStyle = tunicCol;
      ctx.fillRect(fx, fy + 2, 4, 5);
      // Subtle tunic shoulder highlight
      ctx.fillStyle = "rgba(255, 255, 255, 0.25)";
      ctx.fillRect(fx, fy + 2, 1, 4);
      // Boots / legs (alternating stride pixels when moving)
      ctx.fillStyle = "#261d15";
      ctx.fillRect(fx, fy + 7, 1, 1);
      ctx.fillRect(fx + 3, fy + 7 - (bob ? 0 : 0), 1, 1);

      // Healer bright emerald-white cross pip
      if (isHealer) {
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(fx + 1, fy + 3, 2, 1);
        ctx.fillRect(fx + 2, fy + 2, 1, 3);
      }

      // Carried-item pixel dot
      const carryCol = carryingPipColor(p.carrying);
      if (carryCol) {
        ctx.fillStyle = "#120e0b";
        ctx.fillRect(fx + 3, fy + 3, 3, 3);
        ctx.fillStyle = carryCol;
        ctx.fillRect(fx + 4, fy + 4, 2, 2);
      }

      // Tiny sparkle pip when actively healing_neighbor or building_tile!
      if (fsmLow === "healing_neighbor" || fsmLow === "building_tile") {
        const spCol = fsmLow === "healing_neighbor" ? "#72ffbd" : "#ffe670";
        const spY = fy - 4 - (((this.animTick + p.id) >> 1) & 1);
        ctx.fillStyle = spCol;
        ctx.fillRect(Math.round(wx), spY, 1, 3);
        ctx.fillRect(Math.round(wx - 1), spY + 1, 3, 1);
      }

      const carrySuffix = p.carrying && String(p.carrying).toLowerCase() !== "none"
        ? ` (carrying ${p.carrying})`
        : "";
      const sickSuffix = isSick ? " · ☣ SICK" : "";
      const label = `${p.name || `Citizen #${p.id}`} · ${roleStr} · ${formatPersonStateLabel(p.fsm_state)}${carrySuffix}${sickSuffix}`;

      const healthPct = Math.round(clamp(Number(p.health ?? 255), 0, 255) / 2.55);
      const moodSigned = Math.round(clamp(Number(p.mood ?? 0), -100, 100));
      const moodStr = moodSigned > 0 ? `+${moodSigned}` : `${moodSigned}`;

      this.personHitboxes.push({
        kind: "person",
        entityId: p.id,
        personId: p.id,
        regionId: r.id,
        x: fx - 4,
        y: fy - 4,
        w: 13,
        h: 15,
        glyph: "human_fsm",
        label,
        detail: `Age ${p.age_seasons ?? "?"}s · Mood ${moodStr} · Health ${healthPct}% · Click for Life Card`,
        tooltipTitle: `👤 ${p.name || `Citizen #${p.id}`}`,
        tooltipLive: `${roleStr} (${p.creed || "local"}) — ${formatPersonStateLabel(p.fsm_state)}${carrySuffix}. Health ${healthPct}%, Mood ${moodStr}, Coin ${Math.round(p.coin ?? 0)}.${isSick ? " Symptomatic infection active!" : ""}`,
        person: p,
      });

      if (isSelected) {
        selectedTag = { x: wx, y: fy - 8, text: `★ ${p.name || `#${p.id}`}` };
      } else if (isHovered) {
        hoveredTag = { x: wx, y: fy - 8, text: p.name || `#${p.id}` };
      }
    }

    // Draw crisp floating nameplate for selected (and hovered) citizen
    const drawTag = (tag, borderCol, textCol) => {
      if (!tag) return;
      ctx.save();
      ctx.font = '700 9px "JetBrains Mono", monospace';
      const tw = ctx.measureText(tag.text).width + 10;
      const bx = Math.round(tag.x - tw / 2);
      const by = Math.round(tag.y - 14);
      ctx.fillStyle = "rgba(14, 11, 8, 0.94)";
      ctx.fillRect(bx, by, tw, 14);
      ctx.strokeStyle = borderCol;
      ctx.lineWidth = 1;
      ctx.strokeRect(bx + 0.5, by + 0.5, tw - 1, 13);
      ctx.fillStyle = textCol;
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(tag.text, bx + tw / 2, by + 7.5);
      ctx.restore();
    };
    drawTag(hoveredTag, "#d4c39a", "#f5ebd6");
    drawTag(selectedTag, "#ffe46b", "#fff4bd");
  }

  _drawBioOverlayHud(ctx, viewW, viewH) {
    const bio = this.townDetail?.biosphere;
    const counts = { 1: 0, 2: 0, 3: 0, 4: 0, 5: 0, water: 0, pathogen: 0 };
    if (bio) {
      const len = (bio.width || 32) * (bio.height || 32);
      for (let i = 0; i < len; i++) {
        const o = bio.organism?.[i] ?? 0;
        if (counts[o] != null) counts[o]++;
        if ((bio.water?.[i] ?? 0) > 130) counts.water++;
        if ((bio.pathogen_load?.[i] ?? 0) > 15) counts.pathogen++;
      }
    }

    ctx.save();
    const w = 248;
    const h = 114;
    const x = 12;
    const y = Math.max(12, viewH - h - 12);

    ctx.fillStyle = "rgba(10, 14, 11, 0.92)";
    ctx.fillRect(x, y, w, h);
    ctx.strokeStyle = "#5ec97a";
    ctx.lineWidth = 1;
    ctx.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1);

    ctx.font = '700 10px "JetBrains Mono", monospace';
    ctx.fillStyle = "#8ff5a4";
    ctx.fillText("🌿 32×32 CELLULAR BIOSPHERE [B]", x + 8, y + 15);

    ctx.font = '9.5px "JetBrains Mono", monospace';
    const items = [
      ["#76d160", `GrainCrop`, counts[1], 10, 32],
      ["#4ad1bc", `SaltReed`, counts[2], 130, 32],
      ["#e0dac8", `AlkaliLichen`, counts[3], 10, 48],
      ["#f0b341", `AmberMycelia`, counts[4], 130, 48],
      ["#d96be8", `SporeCap`, counts[5], 10, 64],
      ["#34cada", `Water >130`, counts.water, 130, 64],
    ];
    for (const [col, name, cnt, ox, oy] of items) {
      ctx.fillStyle = col;
      ctx.fillRect(x + ox, y + oy - 7, 7, 7);
      ctx.fillStyle = "#e6dec8";
      ctx.fillText(`${name} ${bio ? cnt : ""}`, x + ox + 11, y + oy);
    }

    ctx.fillStyle = counts.pathogen > 0 ? "#ff4c61" : "#8fa092";
    ctx.fillText(
      counts.pathogen > 0
        ? `☣ PATHOGEN PLUME: ${counts.pathogen} cell(s)!`
        : "☣ PATHOGEN PLUME: none active",
      x + 10,
      y + 84
    );

    ctx.fillStyle = "#8a998d";
    ctx.fillText("[B] Hide Bio · [U] Underground · Click citizen", x + 10, y + 102);
    ctx.restore();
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
    this.districtHotspots = [];
    this.personHitboxes = [];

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
      // 0) Highest priority: individual walking living citizens (front-to-back)
      if (!this.underground && this.personHitboxes.length) {
        for (let i = this.personHitboxes.length - 1; i >= 0; i--) {
          const pb = this.personHitboxes[i];
          if (wp.x >= pb.x && wp.x <= pb.x + pb.w && wp.y >= pb.y && wp.y <= pb.y + pb.h) {
            return { ...pb };
          }
        }
      }
      // 1) Test clickable District Building / Crowd / Scar hotspots front-to-back first!
      for (let i = this.districtHotspots.length - 1; i >= 0; i--) {
        const hs = this.districtHotspots[i];
        if (wp.x >= hs.x && wp.x <= hs.x + hs.w && wp.y >= hs.y && wp.y <= hs.y + hs.h) {
          return { ...hs };
        }
      }
      // 2) Fallback: test flat tiles in front-to-back order (reverse of painter's order)
      for (let i = this.districtHitTiles.length - 1; i >= 0; i--) {
        const t = this.districtHitTiles[i];
        const dx = Math.abs(wp.x - t.wx) / (TILE_W / 2);
        const dy = Math.abs(wp.y - t.wy) / (TILE_H / 2);
        if (dx + dy <= 1.02) {
          return {
            kind: "district_tile",
            hotspotKind: t.hotspotKind || t.kind,
            regionId: this.districtRegionId,
            gx: t.gx,
            gy: t.gy,
            glyph: t.glyph,
            label: t.label,
            detail: t.detail,
            bioBrief: t.bioBrief || "",
            siteId: t.siteId ?? null,
            archiveId: t.archiveId ?? null,
            scarKind: t.scarKind ?? null,
            tooltipTitle: t.tooltipTitle || null,
            tooltipLive: t.tooltipLive || null,
          };
        }
      }
      return null;
    }

    // World mode: 1) test moving entities & world scar hitboxes top-down (couriers prioritized)
    for (let i = this.entityHitboxes.length - 1; i >= 0; i--) {
      const eb = this.entityHitboxes[i];
      if (wp.x >= eb.x && wp.x <= eb.x + eb.w && wp.y >= eb.y && wp.y <= eb.y + eb.h) {
        return {
          kind: eb.kind,
          entityId: eb.id,
          regionId: eb.regionId,
          scarKind: eb.scarKind ?? null,
          glyph: eb.glyph,
          label: eb.label,
          detail: eb.detail,
          tooltipTitle: eb.tooltipTitle || null,
          tooltipLive: eb.tooltipLive || null,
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
      const prevKey = this.hoveredHit ? `${this.hoveredHit.kind}:${this.hoveredHit.personId ?? ""}:${this.hoveredHit.hotspotKind || ""}:${this.hoveredHit.regionId}:${this.hoveredHit.entityId}:${this.hoveredHit.gx},${this.hoveredHit.gy}` : "";
      const nextKey = hit ? `${hit.kind}:${hit.personId ?? ""}:${hit.hotspotKind || ""}:${hit.regionId}:${hit.entityId}:${hit.gx},${hit.gy}` : "";
      this.hoveredHit = hit;
      if (this.gmTool) {
        this.canvas.style.cursor = "crosshair";
      } else {
        this.canvas.style.cursor =
          hit && (hit.kind === "person" || hit.kind === "district_hotspot" || hit.kind === "scar" || hit.kind === "courier" || hit.kind === "hoard_vault" || hit.kind === "customs_banner")
            ? "pointer"
            : "";
      }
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
        if (this.gmTool) {
          const rid = hit?.regionId ?? (this.mode === "district" ? this.districtRegionId : null);
          if (rid != null) {
            this.cb.onGmPaint?.(rid, this.gmTool);
          }
          return;
        }
        if (hit && hit.kind === "person" && hit.person) {
          this.cb.onSelectPerson?.(hit.person, hit);
          return;
        }
        if (hit) this.cb.onSelect?.(hit, ev);
      }
    };

    this._onPointerLeave = () => {
      this.dragging = false;
      this.canvas.classList.remove("grabbing");
      this.canvas.style.cursor = "";
      this.hoveredHit = null;
      this.dirty = true;
      this.cb.onHover?.(null, null);
    };

    this._onDblClick = (ev) => {
      if (this.gmTool) return;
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
