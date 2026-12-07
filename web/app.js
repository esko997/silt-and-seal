import {
  GLOSSARY,
  explainContext,
  bindTooltips,
  showTooltipAt,
  hideTooltip,
} from "./tooltips.js";
import { IsoViewport } from "./iso/renderer.js";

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

const state = {
  token: localStorage.getItem("silt_gm_token") || "",
  world: null,
  asciiMap: null,
  asciiSite: null,
  diff: null,
  thoughts: [],
  couriersAll: [],
  chronicle: [],
  dispatches: [],
  snapshotTicks: [],
  replayTick: null, // null = LIVE
  lens: "god", // "god" or "e137"
  view: "iso", // "iso" | "df" | "matrix" | "svg"
  overlay: "terrain", // "terrain" | "salinity" | "water" | "unrest" | "market" | "creed" | "belief"
  selectedRegionId: null,
  zoomedRegionId: null, // null = Macro World Map, number = Local District / 72x28 Zoom
  isoUnderground: false, // SC2K [U] Underground Cutaway toggle in ISO district mode
  selectedCourierId: null,
  selectedActorId: null, // Left-rail faction highlight/filter on map
  highlightedGlyphs: null, // Set<string> | null for interactive legend highlighting
  highlightRaf: null,
  ws: null,
  connected: false,
  legendPinned: false,
  activeTab: "story", // default active tab
  storyFilter: "all", // "all" | "chronicler" | "minds" | "letters" | "events"
  storyShowMinor: false,
  dfLayout: { cellW: 8, cellH: 14, offX: 0, offY: 0 },
};

let isoViewport = null;

const $ = (id) => document.getElementById(id);

function esc(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function numVal(fv) {
  if (fv == null) return null;
  if (typeof fv === "object" && "val" in fv) {
    return typeof fv.val === "number" ? fv.val : null;
  }
  return typeof fv === "number" ? fv : null;
}

function fmtVal(fv) {
  if (fv == null) return "—";
  if (typeof fv === "object" && "val" in fv) {
    return typeof fv.val === "number" && !Number.isInteger(fv.val)
      ? fv.val.toFixed(2)
      : String(fv.val);
  }
  return typeof fv === "number" && !Number.isInteger(fv) ? fv.toFixed(2) : String(fv);
}

function fmtInt(n) {
  if (n == null || !Number.isFinite(Number(n))) return "0";
  return Math.round(Number(n)).toLocaleString("en-US");
}

function actorColor(actorId) {
  if (!state.world || actorId == null) return "#544a3f";
  const idx = (state.world.actors || []).findIndex((a) => a.id === actorId);
  return idx >= 0 ? FACTION_PALETTE[idx % FACTION_PALETTE.length] : "#8d8170";
}

function actorShortName(actorId) {
  if (!state.world || actorId == null) return "Unclaimed";
  const a = (state.world.actors || []).find((x) => x.id === actorId);
  return a ? a.name : `e${actorId}`;
}

function actorName(actorId) {
  if (!state.world || actorId == null) return "Unclaimed";
  const a = (state.world.actors || []).find((x) => x.id === actorId);
  return a ? `${a.name} (e${a.id})` : `e${actorId}`;
}

function regionById(id) {
  if (!state.world || id == null) return null;
  return (state.world.regions || []).find((r) => r.id === id) || null;
}

function regionName(id) {
  const r = regionById(id);
  return r ? r.name : id != null ? `e${id}` : "Basin";
}

function actorCurrency(actorId) {
  if (!state.world || actorId == null) return null;
  const fromTop = (state.world.currencies || []).find((c) => c.actor_id === actorId);
  if (fromTop) return fromTop;
  const a = (state.world.actors || []).find((x) => x.id === actorId);
  return a?.currency || null;
}

function getActorActivity(actor) {
  if (!actor) return null;
  const fromTop = (state.world?.activities || []).find((x) => x.actor_id === actor.id);
  return fromTop || actor.activity || null;
}

function getRealmStatus(actor, world) {
  if (!actor) return "stable";
  if (actor.realm_status) return String(actor.realm_status).toLowerCase();
  if (actor.actor_kind === "exile") return "exiled";
  if (actor.active === false && (actor.region_count ?? 0) === 0) return "fallen";
  const cur = actorCurrency(actor.id);
  if (cur && cur.credit_frozen_until > (world?.tick ?? 0)) return "bankrupt";
  if ((actor.region_count ?? 0) === 0) return "exiled";
  return "stable";
}

function realmStatusLabel(status) {
  switch (status) {
    case "distressed": return "DISTRESSED";
    case "bankrupt": return "BANKRUPT";
    case "exiled": return "EXILED";
    case "fallen": return "FALLEN";
    default: return "SOVEREIGN";
  }
}

function shortModelName(model) {
  if (!model) return "";
  const s = String(model).trim();
  const base = s.includes("/") ? s.split("/").pop() : s;
  return base.split(":")[0].slice(0, 14);
}

function translateActivityDetail(detail, actState) {
  const raw = String(detail || "").trim();
  if (!raw) {
    if (actState === "thinking") return "Deliberating next decree";
    if (actState === "tool") return "Issuing state command";
    if (actState === "error") return "Turn failed — retrying";
    if (actState === "backoff") return "Cooling down before retry";
    if (actState === "offline") return "No recent heartbeat";
    if (actState === "exiled") return "Plotting from exile";
    if (actState === "retired") return "Yielded the seal";
    return "Awaiting next turn";
  }

  const low = raw.toLowerCase();
  // Translate raw CLI/tool calls into plain English
  if (low.startsWith("silt ") || low.includes("silt ")) {
    if (/\bsilt\s+(x|survey|status|map|inspect|world|brief|look)\b/.test(low)) return "Surveying realm & markets";
    if (/\bpolicy\b/.test(low)) return "Setting border & tax policy";
    if (/\bdebase\b/.test(low)) return "Debasing sovereign currency";
    if (/\b(borrow|repay|default|debt|loan)\b/.test(low)) return "Managing sovereign debt";
    if (/\bsubsid/.test(low)) return "Subsidizing distressed market";
    if (/\b(caravan|dispatch|ship|convoy|supply)\b/.test(low)) return "Dispatching supply caravan";
    if (/\baudit/.test(low)) return "Ordering regional audit";
    if (/\b(spy|operative|forge|infiltrat|embed)\b/.test(low)) return "Running covert operation";
    if (/\b(courier|letter|send|diplom|treaty|missive)\b/.test(low)) return "Sending diplomatic letter";
    if (/\b(army|march|levy|garrison|attack|mobilize|muster)\b/.test(low)) return "Directing military forces";
    if (/\b(appoint|purge|dismiss|governor|office)\b/.test(low)) return "Reshuffling regional officials";
    if (/\b(archive|recopy|excavat|experiment|treatise|research)\b/.test(low)) return "Researching basin ecology";
    if (/\babdicate\b/.test(low)) return "Contemplating abdication";
    const m = raw.match(/silt\s+([a-z0-9_-]+)/i);
    if (m) return `Executing ${m[1]}`;
  }

  if (low.startsWith("tool:") || low.startsWith("cmd:")) {
    return translateActivityDetail(`silt ${raw.slice(raw.indexOf(":") + 1).trim()}`, actState);
  }
  return raw.length > 48 ? `${raw.slice(0, 47)}…` : raw;
}

function formatMindStatus(actor, act) {
  const st = String(act?.state || (actor?.active === false ? "retired" : "sleeping")).toLowerCase();
  const stepStr = act?.step && act?.max_steps ? ` ${act.step}/${act.max_steps}` : "";
  const errStr = act?.error_count && act.error_count > 1 ? `×${act.error_count}` : "";

  let badgeText = "● IDLE";
  let badgeClass = "ms-sleeping";
  switch (st) {
    case "thinking":
      badgeText = `◉ THINK${stepStr}`;
      badgeClass = "ms-thinking";
      break;
    case "tool":
      badgeText = "⚙ ACTING";
      badgeClass = "ms-tool";
      break;
    case "error":
      badgeText = `▲ ERR${errStr}`;
      badgeClass = "ms-error";
      break;
    case "backoff":
      badgeText = "◌ BACKOFF";
      badgeClass = "ms-backoff";
      break;
    case "offline":
      badgeText = "✖ OFFLINE";
      badgeClass = "ms-offline";
      break;
    case "exiled":
      badgeText = "◇ EXILED";
      badgeClass = "ms-exiled";
      break;
    case "retired":
      badgeText = "† RETIRED";
      badgeClass = "ms-retired";
      break;
    default:
      badgeText = "● IDLE";
      badgeClass = "ms-sleeping";
      break;
  }

  const plainText = translateActivityDetail(act?.detail, st);
  const model = shortModelName(act?.model);
  const rawParts = [];
  if (model) rawParts.push(`model=${model}`);
  if (act?.step && act?.max_steps) rawParts.push(`step=${act.step}/${act.max_steps}`);
  if (act?.error_count) rawParts.push(`errors=${act.error_count}`);
  if (act?.stale_seconds != null && act.stale_seconds > 0) rawParts.push(`stale=${Math.round(act.stale_seconds)}s`);
  if (act?.detail) rawParts.push(`raw="${act.detail}"`);

  return {
    state: st,
    badgeText,
    badgeClass,
    plainText,
    model,
    tipDetail: rawParts.join(" · "),
  };
}

// === Human-First Status Classifiers ===
function foodStatus(days) {
  if (days == null) return { label: "UNKNOWN", cls: "mid", short: "—" };
  if (days < 10) return { label: "CRITICAL", cls: "crit", short: `${days}d (CRITICAL)` };
  if (days < 18) return { label: "SCARCE", cls: "warn", short: `${days}d (SCARCE)` };
  if (days < 35) return { label: "TIGHT", cls: "mid", short: `${days}d (TIGHT)` };
  return { label: "OK", cls: "ok", short: `${days}d (OK)` };
}

function salinityStatus(v) {
  if (v == null) return { label: "UNKNOWN", cls: "mid" };
  if (v >= 0.62) return { label: "CRITICAL", cls: "crit" };
  if (v >= 0.45) return { label: "HIGH", cls: "warn" };
  if (v >= 0.30) return { label: "MOD", cls: "mid" };
  return { label: "LOW", cls: "ok" };
}

function waterStatus(v) {
  if (v == null) return { label: "UNKNOWN", cls: "mid" };
  if (v <= 0.25) return { label: "CRITICAL", cls: "crit" };
  if (v <= 0.42) return { label: "LOW", cls: "warn" };
  if (v <= 0.62) return { label: "STABLE", cls: "ok" };
  return { label: "RICH", cls: "ok" };
}

function unrestStatus(v) {
  if (v == null) return { label: "UNKNOWN", cls: "mid" };
  if (v >= 0.75) return { label: "REVOLT", cls: "crit" };
  if (v >= 0.65) return { label: "VOLATILE", cls: "crit" };
  if (v >= 0.45) return { label: "RESTLESS", cls: "warn" };
  if (v >= 0.25) return { label: "UNEASY", cls: "mid" };
  return { label: "CALM", cls: "ok" };
}

function priceFogStatus(mkt) {
  if (!mkt) return { lying: false, label: "NO DATA", cls: "mid", gap: 0 };
  const st = mkt.food_price ?? 1;
  const off = mkt.official_food_price ?? st;
  const gap = Math.abs(st - off);
  if (gap > 0.35) return { lying: true, label: "GOVERNOR LYING", cls: "crit", gap };
  return { lying: false, label: "SYNCED", cls: "ok", gap };
}

// === Visual Micro-Bars & Semantic Labels (Matrix + Detailed Cards) ===
function microBar(frac, valueText, semLabel, semClass, barLen = 6) {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(frac) ? frac : 0));
  const filled = Math.round(clamped * barLen);
  const glyph = `[${"█".repeat(filled)}${"░".repeat(barLen - filled)}]`;
  return `<span class="mbar"><span class="mbar-glyph sem-${semClass}">${glyph}</span><span>${esc(valueText)}</span>${semLabel ? `<span class="sem-tag sem-${semClass}">${esc(semLabel)}</span>` : ""}</span>`;
}

function foodBar(days) {
  if (days == null) return "—";
  const st = foodStatus(days);
  return microBar(days / 60, `${days}d`, st.label, st.cls, 6);
}

function unrestBar(v) {
  if (v == null) return "—";
  const st = unrestStatus(v);
  return microBar(v, v.toFixed(2), st.label, st.cls, 6);
}

function salinityBar(v) {
  if (v == null) return "—";
  const st = salinityStatus(v);
  return microBar(v, v.toFixed(2), st.label, st.cls, 6);
}

function waterBar(v) {
  if (v == null) return "—";
  const st = waterStatus(v);
  return microBar(v, v.toFixed(2), st.label, st.cls, 6);
}

function sporeBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.60 ? ["BLOOMING", "crit"] :
    v >= 0.40 ? ["HAZY", "warn"] :
    ["LIGHT", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
}

function sluiceStressBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.70 ? ["CRITICAL", "crit"] :
    v >= 0.45 ? ["STRAINED", "warn"] :
    ["STABLE", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
}

function heresyBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.55 ? ["FERVENT", "crit"] :
    v >= 0.30 ? ["WHISPER", "warn"] :
    ["ORTHODOX", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
}

function loyaltyBar(v, compact = false) {
  if (v == null) return "—";
  const [lbl, cls] =
    v <= 0.30 ? ["DISLOYAL", "crit"] :
    v <= 0.55 ? ["WAVER", "warn"] :
    ["LOYAL", "ok"];
  return microBar(v, v.toFixed(2), compact ? "" : lbl, cls, compact ? 4 : 5);
}

function riskTraitBar(v, highLbl) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.68 ? [highLbl, "crit"] :
    v >= 0.45 ? ["MOD", "warn"] :
    ["LOW", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 5);
}

function survivalBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v < 0.45 ? ["FAMINE", "crit"] :
    v < 0.70 ? ["STRAINED", "warn"] :
    v < 0.85 ? ["STABLE", "mid"] :
    ["FED", "ok"];
  return microBar(v, `${Math.round(v * 100)}%`, lbl, cls, 5);
}

function militancyBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.65 ? ["REBELLIOUS", "crit"] :
    v >= 0.40 ? ["AGITATED", "warn"] :
    v >= 0.20 ? ["WARY", "mid"] :
    ["CALM", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 5);
}

function creedShort(creed) {
  const s = String(creed || "").toLowerCase();
  if (s.includes("spore") || s.includes("mystic")) return { code: "S", label: "Spore Mystic", color: "#d182e8" };
  if (s.includes("salt") || s.includes("ascetic")) return { code: "A", label: "Salt Ascetic", color: "#e8bc54" };
  if (s.includes("cistern") || s.includes("orthodox")) return { code: "C", label: "Cistern Orthodox", color: "#62c7e6" };
  return { code: "?", label: creed || "—", color: "var(--muted)" };
}

function priceBadge(fp, offFp) {
  if (fp == null) return "—";
  const cls = fp > 2.2 ? "crit" : fp >= 1.3 ? "warn" : "ok";
  const fog = offFp != null && Math.abs(fp - offFp) > 0.35
    ? ` <span class="badge deceived" data-tip="price_fog">FOG</span>`
    : "";
  return `<span class="sem-tag sem-${cls}">$${fp.toFixed(2)}</span>${fog}`;
}

// === API Helpers ===
async function apiGet(path) {
  const res = await fetch(path, {
    headers: { Authorization: `Bearer ${state.token}` },
  });
  if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
  return res.json();
}

async function apiPost(path, body) {
  const res = await fetch(path, {
    method: "POST",
    headers: {
      Authorization: `Bearer ${state.token}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(body),
  });
  if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
  return res.json();
}

// === Navigation & Zoom Helpers ===
function buildSiteQuery(regionId) {
  const params = new URLSearchParams({
    region: `e${regionId}`,
    w: "72",
    h: "28",
  });
  if (state.lens !== "god") params.set("actor", state.lens);
  if (state.replayTick != null) params.set("tick", String(state.replayTick));
  return `/v1/spectator/ascii-site?${params.toString()}`;
}

async function fetchSiteGrid(regionId) {
  if (!state.token || regionId == null) return null;
  try {
    return await apiGet(buildSiteQuery(regionId));
  } catch (err) {
    $("df-hover").textContent = `site zoom error: ${err.message}`;
    return null;
  }
}

async function enterSiteZoom(regionId) {
  if (regionId == null) return;
  state.selectedRegionId = regionId;
  state.selectedCourierId = null;
  state.zoomedRegionId = regionId;
  if (state.view === "iso") {
    ensureIsoViewport();
    syncIsoState();
    isoViewport.setMode("district", regionId);
    updateChips();
    updateZoomBreadcrumb();
    renderStage();
    renderInspectTab();
    return;
  }
  if (state.view !== "df") state.view = "df";
  updateChips();
  updateZoomBreadcrumb();
  state.asciiSite = await fetchSiteGrid(regionId);
  renderStage();
  renderInspectTab();
}

function exitSiteZoom() {
  state.zoomedRegionId = null;
  state.asciiSite = null;
  if (isoViewport && isoViewport.mode !== "world") {
    isoViewport.setMode("world", null);
  }
  state.isoUnderground = Boolean(isoViewport?.underground);
  hideTooltip();
  updateChips();
  updateZoomBreadcrumb();
  renderStage();
  renderInspectTab();
}

function jumpToRegion(regionId, { zoom = false, openInspect = true } = {}) {
  if (regionId == null || !regionById(regionId)) return;
  state.selectedRegionId = regionId;
  state.selectedCourierId = null;
  if (openInspect) switchTab("inspect");
  if (zoom || state.zoomedRegionId != null) {
    enterSiteZoom(regionId);
  } else {
    renderStage();
    if (state.view === "iso" && isoViewport) {
      isoViewport.centerOnRegion(regionId);
    }
    renderInspectTab();
  }
}

function updateZoomBreadcrumb() {
  const bar = $("zoom-breadcrumb");
  const zBtn = $("btn-zoom-region");
  const isoBar = $("iso-breadcrumb");
  const isoSep = $("iso-crumb-sep");
  const isoReg = $("iso-crumb-region");
  const isoHint = $("iso-crumb-hint");
  const isoBack = $("btn-iso-back");
  const isoUnd = $("btn-iso-underground");

  if (state.zoomedRegionId != null) {
    const r = regionById(state.zoomedRegionId);
    const rText = r ? `${r.name} (e${r.id})` : `e${state.zoomedRegionId}`;
    $("crumb-region").textContent = rText;
    bar.classList.remove("hidden");
    zBtn.classList.add("active");
    zBtn.textContent = state.view === "iso" ? "[← BASIN]" : "[← WORLD]";

    isoReg.textContent = rText;
    isoSep.classList.remove("hidden");
    isoReg.classList.remove("hidden");
    isoBack.classList.remove("hidden");
    isoBar.classList.add("district-mode");
    isoBar.classList.toggle("strata-mode", state.isoUnderground);
    isoHint.textContent = state.isoUnderground
      ? "16×16 UNDERGROUND STRATA · [U] Surface · [Esc] Basin"
      : "16×16 DISTRICT DIORAMA · [U] Strata · [Esc] Basin";
  } else {
    bar.classList.add("hidden");
    zBtn.classList.remove("active");
    zBtn.textContent = "[⌖ ZOOM]";

    isoSep.classList.add("hidden");
    isoReg.classList.add("hidden");
    isoBack.classList.add("hidden");
    isoBar.classList.remove("district-mode");
    isoBar.classList.toggle("strata-mode", state.isoUnderground);
    isoHint.textContent = state.isoUnderground
      ? "BASIN UNDERGROUND STRATA · [U] Surface · Dbl-click 16×16 strata · [R] reset"
      : "Drag pan · Scroll zoom · [U] Underground · Dbl-click 16×16 district · [R] reset";
  }

  if (isoUnd) {
    isoUnd.classList.toggle("strata-on", state.isoUnderground);
    isoUnd.textContent = state.isoUnderground ? "[U: SURFACE]" : "[U: UNDERGROUND]";
    isoUnd.setAttribute("data-tip", "underground_cutaway");
  }
}

function switchTab(name) {
  state.activeTab = name;
  for (const t of document.querySelectorAll(".tab")) {
    t.classList.toggle("active", t.dataset.tab === name);
  }
  for (const b of document.querySelectorAll(".tab-body")) {
    b.classList.toggle("active", b.id === `tab-${name}`);
  }
}

function updateChips() {
  for (const c of document.querySelectorAll(".chip[data-view]")) {
    c.classList.toggle("active", c.dataset.view === state.view);
  }
  for (const c of document.querySelectorAll(".chip[data-overlay]")) {
    c.classList.toggle("active", c.dataset.overlay === state.overlay);
  }
}

// === Dispatches & Narrated Events Merging ===
function mergeDispatches(incoming) {
  if (!Array.isArray(incoming) || !incoming.length) return;
  const byKey = new Map();
  for (const d of state.dispatches) {
    const k = d.id != null ? `id:${d.id}` : `t:${d.from_tick}-${d.to_tick}:${d.headline || ""}`;
    byKey.set(k, d);
  }
  for (const d of incoming) {
    if (!d) continue;
    const k = d.id != null ? `id:${d.id}` : `t:${d.from_tick}-${d.to_tick}:${d.headline || ""}`;
    byKey.set(k, d);
  }
  state.dispatches = [...byKey.values()].sort((a, b) => {
    const dt = (b.to_tick ?? 0) - (a.to_tick ?? 0);
    if (dt !== 0) return dt;
    const dc = (b.created_at_epoch ?? 0) - (a.created_at_epoch ?? 0);
    if (dc !== 0) return dc;
    return (b.id ?? 0) - (a.id ?? 0);
  });
}

function getMergedEvents() {
  const byKey = new Map();
  const addEv = (ev) => {
    if (!ev) return;
    const k = ev.id != null ? `id:${ev.id}` : `${ev.tick}|${ev.kind}|${ev.primary_entity ?? ""}`;
    const prev = byKey.get(k);
    if (!prev || (!prev.narration && ev.narration)) {
      byKey.set(k, ev);
    }
  };
  for (const ev of state.chronicle || []) addEv(ev);
  for (const ev of state.world?.recent_events || []) addEv(ev);
  return [...byKey.values()];
}

function extractRegionIdFromEvent(ev) {
  if (!ev) return null;
  if (ev.primary_entity != null && regionById(ev.primary_entity)) return ev.primary_entity;
  const p = ev.payload;
  if (p && typeof p === "object") {
    for (const k of ["region_id", "region", "dest_region", "origin_region", "target_region_id"]) {
      const v = p[k];
      if (typeof v === "number" && regionById(v)) return v;
    }
  }
  return null;
}

function narrateEvent(ev) {
  if (ev?.narration && String(ev.narration).trim()) {
    return String(ev.narration).trim();
  }
  const kind = String(ev?.kind || "event");
  const p = (ev?.payload && typeof ev.payload === "object") ? ev.payload : {};
  const rid = extractRegionIdFromEvent(ev);
  const rLabel = rid != null ? regionName(rid) : null;
  const prettyKind = kind
    .replaceAll("_", " ")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .trim();

  // Compact human fallback when server doesn't include `narration`
  const bits = [];
  if (p.summary) return String(p.summary);
  if (p.reason) bits.push(String(p.reason));
  if (p.actor_name || p.actor_id != null) {
    bits.push(p.actor_name ? String(p.actor_name) : actorShortName(p.actor_id));
  }
  if (rLabel) bits.push(`in ${rLabel}`);
  if (p.amount != null) bits.push(`(${p.amount})`);
  if (p.motive) bits.push(`[${p.motive}]`);
  if (p.subject) bits.push(`"${p.subject}"`);

  if (bits.length) return `${prettyKind}: ${bits.join(" ")}`;
  return rLabel ? `${prettyKind} in ${rLabel}.` : `${prettyKind} (e${ev?.primary_entity ?? "?"}).`;
}

// === Data Refresh & WebSocket ===
async function refreshAll() {
  if (!state.token) return;
  try {
    const tickQs = state.replayTick != null ? `?tick=${state.replayTick}` : "";
    const mapParams = new URLSearchParams({
      lens: state.overlay,
      w: "96",
      h: "40",
    });
    if (state.lens !== "god") mapParams.set("actor", state.lens);
    if (state.replayTick != null) mapParams.set("tick", String(state.replayTick));

    const reqs = [
      apiGet(`/v1/spectator/world${tickQs}`),
      apiGet(`/v1/spectator/ascii-map?${mapParams.toString()}`),
      apiGet("/v1/spectator/snapshots"),
      apiGet("/v1/spectator/thoughts?limit=60"),
      apiGet("/v1/spectator/couriers"),
      apiGet("/v1/spectator/chronicle?limit=140"),
    ];
    if (state.zoomedRegionId != null) {
      reqs.push(apiGet(buildSiteQuery(state.zoomedRegionId)).catch(() => null));
    }

    const results = await Promise.all(reqs);
    const [world, asciiMap, snaps, thoughts, couriersAll, chronicle] = results;

    state.world = world;
    state.asciiMap = asciiMap;
    if (state.zoomedRegionId != null) {
      state.asciiSite = results[6] || state.asciiSite;
    }
    state.snapshotTicks = snaps.ticks || [];
    state.thoughts = Array.isArray(thoughts) ? thoughts : [];
    state.couriersAll = Array.isArray(couriersAll) ? couriersAll : [];
    state.chronicle = Array.isArray(chronicle) ? chronicle : [];

    if (Array.isArray(world.chronicle_dispatches)) {
      if (state.replayTick != null) {
        state.dispatches = world.chronicle_dispatches.slice();
      } else {
        mergeDispatches(world.chronicle_dispatches);
      }
    }

    if (state.lens !== "god") {
      const dqs = state.replayTick != null
        ? `?actor=${state.lens}&tick=${state.replayTick}`
        : `?actor=${state.lens}`;
      state.diff = await apiGet(`/v1/spectator/epistemic-diff${dqs}`);
    } else {
      state.diff = null;
    }

    if (state.selectedRegionId == null && (world.regions || []).length > 0) {
      state.selectedRegionId = world.regions[0].id;
    }

    // Auto-collapse auth box once first successful fetch completes
    if (!state.connected) {
      state.connected = true;
      $("auth-wrap").classList.remove("open");
    }

    renderHeader();
    renderLensDropdown();
    renderFactionRail();
    renderCrisisRail();
    updateZoomBreadcrumb();
    renderTimeline();
    renderStage();
    renderDramaSpotlight();
    renderActiveTabs();
  } catch (err) {
    state.connected = false;
    $("auth-wrap").classList.add("open");
    $("world-meta").textContent = `auth error: ${err.message}`;
  }
}

function setWsStatus(live) {
  $("ws-dot").classList.toggle("live", live);
  $("ws-status").classList.toggle("live", live);
  $("ws-text").textContent = live ? "LIVE" : "OFF";
}

function connectWs() {
  if (state.ws) {
    state.ws.close();
    state.ws = null;
  }
  if (!state.token) return;
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const ws = new WebSocket(`${proto}://${location.host}/v1/spectator/stream?token=${encodeURIComponent(state.token)}`);
  ws.onopen = () => setWsStatus(true);
  ws.onclose = () => {
    setWsStatus(false);
    setTimeout(() => {
      if (state.token) connectWs();
    }, 3000);
  };
  ws.onmessage = (ev) => {
    try {
      const msg = JSON.parse(ev.data);
      if (msg.type === "activity" && msg.activity && state.world) {
        const act = msg.activity;
        if (!Array.isArray(state.world.activities)) state.world.activities = [];
        const idx = state.world.activities.findIndex((x) => x.actor_id === act.actor_id);
        if (idx >= 0) state.world.activities[idx] = act;
        else state.world.activities.push(act);
        const actor = (state.world.actors || []).find((x) => x.id === act.actor_id);
        if (actor) actor.activity = act;
        renderFactionRail();
        return;
      }
      if (msg.type === "chronicle_dispatch" && msg.dispatch) {
        mergeDispatches([msg.dispatch]);
        renderDramaSpotlight();
        renderStoryTab();
        return;
      }
      if (msg.type === "auto_paused") {
        if (state.world) {
          state.world.paused = true;
          state.world.pause_reason = msg.reason || "all_agents_offline";
          renderHeader();
        }
      }
      if (msg.type === "auto_resumed") {
        if (state.world) {
          state.world.paused = false;
          state.world.pause_reason = null;
          renderHeader();
        }
      }
    } catch {}
    if (state.replayTick == null) refreshAll();
  };
  state.ws = ws;
}

// === Header, Auto-Pause Safety Banner & Controls Rendering ===
function renderAutoPauseBanner() {
  const banner = $("autopause-banner");
  const msgEl = $("autopause-msg");
  const btn = $("btn-autopause-resume");
  const w = state.world;
  if (!banner || !msgEl || !btn) return;

  const reason = w?.pause_reason;
  const show = Boolean(w?.paused && reason && reason !== "manual");
  if (!show) {
    banner.classList.add("hidden");
    banner.classList.remove("reason-all_agents_offline", "reason-era_ended");
    return;
  }

  banner.classList.remove("hidden", "reason-all_agents_offline", "reason-era_ended");
  if (reason === "all_agents_offline") {
    banner.classList.add("reason-all_agents_offline");
    msgEl.textContent = "⏸ WORLD AUTO-PAUSED — ALL AGENT RUNNERS OFFLINE/ERROR (protecting world from unplayed ticks)";
    btn.textContent = "[▶ RESUME ANYWAY]";
  } else if (reason === "era_ended") {
    banner.classList.add("reason-era_ended");
    msgEl.textContent = "⏸ ERA ENDED — ALL PLAYABLE REALMS HAVE FALLEN";
    btn.textContent = "[▶ RESUME HEADLESS]";
  } else {
    msgEl.textContent = `⏸ WORLD AUTO-PAUSED — ${String(reason).replaceAll("_", " ").toUpperCase()}`;
    btn.textContent = "[▶ RESUME ANYWAY]";
  }
}

function renderHeader() {
  const w = state.world;
  if (!w) return;
  const season = String(w.season || "dry").toUpperCase().replaceAll("_", " ");
  const hist = w.is_historical ? ` · <span class="rd-hist">REPLAY</span>` : "";
  $("world-meta").innerHTML = `<span class="rd-tick">T${w.tick}</span> · <span class="rd-season">${esc(season)}</span> · seed ${esc(w.seed)}${hist}`;
  $("btn-pause").textContent = w.paused ? "[▶ RESUME]" : "[|| PAUSE]";
  $("sel-speed").value = String(w.tick_ms);
  renderAutoPauseBanner();
}

function renderLensDropdown() {
  const sel = $("sel-lens");
  const prev = state.lens;
  const opts = [`<option value="god">God-Eye (Ground Truth)</option>`];
  for (const a of state.world?.actors || []) {
    opts.push(`<option value="e${a.id}">Belief: ${esc(a.name)}</option>`);
  }
  sel.innerHTML = opts.join("");
  sel.value = prev;
}

function renderTimeline() {
  const ticks = state.snapshotTicks;
  const slider = $("scrub-range");
  const label = $("scrub-label");
  if (!ticks.length) {
    slider.min = "0";
    slider.max = "0";
    slider.value = "0";
    label.textContent = "LIVE";
    label.classList.remove("replay");
    return;
  }
  slider.min = "0";
  slider.max = String(ticks.length);
  if (state.replayTick == null) {
    slider.value = String(ticks.length);
    label.textContent = `LIVE · T${state.world?.live_tick ?? state.world?.tick ?? 0}`;
    label.classList.remove("replay");
  } else {
    const idx = ticks.indexOf(state.replayTick);
    slider.value = String(idx >= 0 ? idx : ticks.length - 1);
    label.textContent = `REPLAY @ T${state.replayTick}`;
    label.classList.add("replay");
  }
}

// === LEFT RAIL: FACTIONS & MINDS ===
function renderFactionRail() {
  const rail = $("faction-rail");
  const w = state.world;
  if (!w) return;

  const actors = (w.actors || []).slice().sort((a, b) => {
    const rank = (x) => {
      const s = getRealmStatus(x, w);
      if (s === "stable") return 0;
      if (s === "distressed") return 1;
      if (s === "bankrupt") return 2;
      if (s === "exiled") return 3;
      return 4;
    };
    const dr = rank(a) - rank(b);
    if (dr !== 0) return dr;
    return (b.region_count ?? 0) - (a.region_count ?? 0);
  });

  const popByActor = new Map();
  for (const r of w.regions || []) {
    if (r.controller != null) {
      popByActor.set(r.controller, (popByActor.get(r.controller) || 0) + (r.pop_total || 0));
    }
  }

  $("factions-count").textContent = `${actors.filter((a) => a.active !== false).length}/${actors.length}`;

  if (!actors.length) {
    rail.innerHTML = `<div class="empty-hint">No factions in basin.</div>`;
    return;
  }

  rail.innerHTML = actors.map((a) => {
    const color = actorColor(a.id);
    const rStatus = getRealmStatus(a, w);
    const rLabel = realmStatusLabel(rStatus);
    const act = getActorActivity(a);
    const mind = formatMindStatus(a, act);
    const cur = actorCurrency(a.id);
    const totalPops = popByActor.get(a.id) || 0;
    const isSel = state.selectedActorId === a.id;

    let curHtml = "";
    if (cur) {
      const frozen = (cur.credit_frozen_until || 0) > (w.tick ?? 0);
      const cls = frozen || cur.fx_vs_salvage < 0.65
        ? "deceived"
        : cur.purity < 0.85 || (cur.debt_total || 0) > 0
        ? "stale"
        : "";
      const txt = `${cur.code} fx ${cur.fx_vs_salvage.toFixed(2)} · pur ${Math.round(cur.purity * 100)}% · debt ${Math.round(cur.debt_total || 0)}${frozen ? " FRZ" : ""}`;
      curHtml = `
        <div class="fc-cur">
          <span class="badge ${cls}" data-actor-id="${a.id}" data-tip="fx_rate">${esc(txt)}</span>
        </div>`;
    }

    return `
      <div class="faction-card ${isSel ? "selected" : ""} realm-${esc(rStatus)}" data-actor-id="${a.id}" style="border-left-color:${color}">
        <div class="fc-top">
          <span class="fc-name-wrap">
            <span class="swatch" style="background:${color}"></span>
            <span class="fc-name" title="${esc(a.name)} (e${a.id})">${esc(a.name)}</span>
          </span>
          <span class="realm-badge st-${esc(rStatus)}" data-actor-id="${a.id}" data-tip="realm_status">${esc(rLabel)}</span>
        </div>
        <div class="fc-mind">
          <span class="mind-tag ${mind.badgeClass}" data-actor-id="${a.id}" data-tip="agent_offline" ${mind.tipDetail ? `data-tip-detail="${esc(mind.tipDetail)}"` : ""}>${esc(mind.badgeText)}</span>
          <span class="mind-detail" title="${esc(mind.plainText)}${mind.model ? ` (${mind.model})` : ""}">${esc(mind.plainText)}</span>
        </div>
        <div class="fc-stats">
          <span>${a.region_count ?? 0} hold${(a.region_count ?? 0) === 1 ? "" : "s"} · ${fmtInt(totalPops)} pop</span>
          <span>${(a.policies || []).length} pol${mind.model ? ` · ${esc(mind.model.slice(0, 8))}` : ""}</span>
        </div>
        ${curHtml}
      </div>`;
  }).join("");

  for (const el of rail.querySelectorAll(".faction-card[data-actor-id]")) {
    el.onclick = () => {
      const aid = Number(el.dataset.actorId);
      state.selectedActorId = state.selectedActorId === aid ? null : aid;
      renderFactionRail();
      renderStage();
      if (state.view === "iso" && state.selectedActorId != null && state.zoomedRegionId == null && isoViewport) {
        const firstReg = (state.world?.regions || []).find((r) => r.controller === state.selectedActorId);
        if (firstReg) isoViewport.centerOnRegion(firstReg.id);
      }
    };
  }
}

// === LEFT RAIL: ACTIVE CRISES ===
const CRISIS_META = {
  coup_plot: { tag: "[CRIT]", sevCls: "critical", tip: "✦", rank: 0 },
  army_mutiny: { tag: "[MUTINY]", sevCls: "critical", tip: "mutiny", rank: 1 },
  scarce_food: { tag: "[CRIT]", sevCls: "critical", tip: "Food Days", rank: 2 },
  sovereign_default: { tag: "[CRIT]", sevCls: "critical", tip: "sovereign_debt", rank: 3 },
  actor_exiled: { tag: "[EXILE]", sevCls: "critical", tip: "exile", rank: 4 },
  agent_offline: { tag: "[OFFLINE]", sevCls: "high", tip: "agent_offline", rank: 5 },
  contagion_outbreak: { tag: "[☣ BIO]", sevCls: "high", tip: "contagion_outbreak", rank: 6 },
  actor_retired: { tag: "[RETIRED]", sevCls: "medium", tip: "abdicate", rank: 7 },
  price_spike: { tag: "[WARN]", sevCls: "high", tip: "market_price", rank: 8 },
  refugee_flight: { tag: "[WARN]", sevCls: "high", tip: "refugees", rank: 9 },
  hidden_hoard: { tag: "[HOARD]", sevCls: "fog", tip: "hidden_hoard", rank: 10 },
  price_fog: { tag: "[FOG]", sevCls: "fog", tip: "price_fog", rank: 11 },
  active_deception: { tag: "[FOG]", sevCls: "fog", tip: "Belief Diff", rank: 12 },
  failing_sluice: { tag: "[WARN]", sevCls: "high", tip: "≡", rank: 13 },
  glass_storm: { tag: "[WARN]", sevCls: "medium", tip: "⚡", rank: 14 },
};

function renderCrisisRail() {
  const rail = $("crisis-rail");
  const w = state.world;
  if (!w) return;
  const crises = (w.crises || []).slice();
  $("crises-count").textContent = crises.length ? `${crises.length}` : "0";

  if (!crises.length) {
    rail.innerHTML = `<div class="crisis-row sev-ok"><span>✓ BASIN STABLE — NO ACTIVE CRISES</span></div>`;
    return;
  }

  const sevRank = (c) => {
    const s = String(c.severity || "").toLowerCase();
    if (s === "critical" || s === "crit") return 0;
    if (s === "high" || s === "warn") return 1;
    return 2;
  };
  crises.sort((a, b) => {
    const ds = sevRank(a) - sevRank(b);
    if (ds !== 0) return ds;
    return (CRISIS_META[a.kind]?.rank ?? 20) - (CRISIS_META[b.kind]?.rank ?? 20);
  });

  rail.innerHTML = crises.map((c, idx) => {
    const meta = CRISIS_META[c.kind] || { tag: "[WARN]", sevCls: "medium", tip: "Belief Diff" };
    let sevCls = meta.sevCls;
    let tag = meta.tag;
    const rawSev = String(c.severity || "").toLowerCase();
    if (c.kind === "scarce_food" && rawSev !== "critical" && rawSev !== "crit") {
      sevCls = "high";
      tag = "[WARN]";
    } else if (rawSev === "critical" || rawSev === "crit") {
      sevCls = "critical";
    } else if (rawSev === "fog") {
      sevCls = "fog";
    }
    const hasRegion = c.region_id != null && regionById(c.region_id) != null;
    const title = c.label || c.kind.replaceAll("_", " ").toUpperCase();
    const detail = c.detail || "";

    return `
      <div class="crisis-row sev-${sevCls}" data-crisis-idx="${idx}" ${hasRegion ? `data-region="${c.region_id}"` : ""} data-tip="${esc(meta.tip)}" data-tip-detail="${esc(detail)}">
        <span class="cr-tag">${esc(tag)}</span>
        <span class="cr-body">
          <span class="cr-title">${esc(title)}</span>
          ${detail ? `<span class="cr-sub">${esc(detail)}</span>` : ""}
        </span>
        ${hasRegion ? `<span class="cr-zoom" data-crisis-zoom="${c.region_id}" title="Zoom into 72×28 schematic">⌖</span>` : ""}
      </div>`;
  }).join("");

  for (const row of rail.querySelectorAll(".crisis-row[data-crisis-idx]")) {
    const c = crises[Number(row.dataset.crisisIdx)];
    row.onclick = (ev) => {
      const zoomEl = ev.target.closest?.("[data-crisis-zoom]");
      const rid = c.region_id != null && regionById(c.region_id) ? c.region_id : null;
      if (rid != null) {
        const msg = `CRISIS: ${c.detail || c.label || c.kind}`;
        $("df-hover").textContent = msg;
        if ($("iso-hover")) $("iso-hover").textContent = msg;
        jumpToRegion(rid, { zoom: Boolean(zoomEl || ev.shiftKey), openInspect: true });
      } else if (c.actor_id != null) {
        state.selectedActorId = c.actor_id;
        renderFactionRail();
        renderStage();
      }
    };
  }
}

// === CENTER STAGE: SC2K ISOMETRIC, ASCII CANVAS, MATRIX & SVG ===
function formatRegionHoverHtml(r, hint) {
  const fd = numVal(r.measured?.["reported_food_days"]);
  const sal = numVal(r.hidden?.["eco.salinity"]);
  const unr = numVal(r.measured?.["unrest"]);
  const fSt = foodStatus(fd);
  const sSt = salinityStatus(sal);
  const uSt = unrestStatus(unr);
  const fp = r.market?.food_price != null ? ` · $${r.market.food_price.toFixed(2)}` : "";
  const pop = r.pop_total != null ? ` · ${fmtInt(r.pop_total)} pop` : "";
  const bio = (r.contagion_ticks || 0) > 0
    ? ` · <span class="hb-warn" style="color:#a8f06c">☣ CONTAGION (${r.contagion_ticks}t)</span>`
    : "";
  const hoard = state.lens === "god" && (r.secret_stash_food || 0) > 0
    ? ` · <span class="hb-crit">HOARD: ${fmtInt(r.secret_stash_food)}f</span>`
    : "";
  return (
    `<span class="hb-name">${esc(r.name)}</span>` +
    ` · <span style="color:${actorColor(r.controller)}">${esc(actorShortName(r.controller))}</span>` +
    ` · Food: <span class="hb-${fSt.cls}">${esc(fSt.short)}</span>` +
    ` · Salinity: <span class="hb-${sSt.cls}">${esc(sSt.label)}</span>` +
    ` · Unrest: <span class="hb-${uSt.cls}">${esc(uSt.label)}</span>` +
    `${esc(fp)}${esc(pop)}${bio}${hoard}<span style="color:var(--dim)">${hint}</span>`
  );
}

function ensureIsoViewport() {
  if (isoViewport) return isoViewport;
  const canvas = $("iso-canvas");
  if (!canvas) return null;
  isoViewport = new IsoViewport(canvas, {
    getActorColor: actorColor,
    onHover: (hit, ev) => {
      const bar = $("iso-hover");
      if (!hit) {
        if (bar) {
          bar.textContent = state.zoomedRegionId != null
            ? "16×16 District Diorama · Hover buildings/strata · [U] Underground Cutaway · [Esc] Back to Basin"
            : state.isoUnderground
            ? "Basin Underground Cutaway · Verdigris Aquifers, Alkali Veins, Stone Conduits & Hoard Vaults · [U] Surface"
            : "Drag to pan · Scroll to zoom · [U] Underground Cutaway · Click to inspect · Dbl-click for 16×16 District.";
        }
        hideTooltip();
        return;
      }

      const r = hit.regionId != null ? regionById(hit.regionId) : null;
      if (hit.kind === "region" && r) {
        if (bar) bar.innerHTML = formatRegionHoverHtml(r, " · dbl-click 16×16 district");
        hideTooltip();
        return;
      }

      if (hit.kind === "district_tile") {
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">${esc(hit.label)}</span>` +
            ` · ${esc(hit.detail || "")}` +
            `<span style="color:var(--dim)"> · [U] ${state.isoUnderground ? "surface" : "strata"} · [Esc] basin</span>`;
        }
      } else {
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">${esc(hit.label)}</span>` +
            (hit.detail ? ` · ${esc(hit.detail)}` : "") +
            (r ? ` · near ${esc(r.name)}` : "");
        }
      }

      if (ev && hit.glyph && GLOSSARY[hit.glyph]) {
        const card = explainContext(hit.glyph, {
          region: r,
          world: state.world,
          diff: state.diff,
          entityId: hit.entityId,
        });
        showTooltipAt(ev.clientX, ev.clientY, card);
      } else {
        hideTooltip();
      }
    },
    onSelect: (hit) => {
      if (!hit) return;
      if (hit.kind === "courier" && hit.entityId != null) {
        state.selectedCourierId = hit.entityId;
        switchTab("inspect");
        renderInspectTab();
        return;
      }
      if (hit.regionId != null) {
        state.selectedRegionId = hit.regionId;
        state.selectedCourierId = null;
        switchTab("inspect");
        syncIsoState();
        renderInspectTab();
      }
    },
    onZoom: (regionId) => {
      enterSiteZoom(regionId);
    },
    onModeChange: (mode, regionId, underground) => {
      state.isoUnderground = Boolean(underground);
      state.zoomedRegionId = mode === "district" ? regionId : null;
      updateZoomBreadcrumb();
      renderInspectTab();
    },
  });
  return isoViewport;
}

function syncIsoState() {
  const vp = ensureIsoViewport();
  if (!vp) return;
  vp.setState({
    world: state.world,
    diff: state.diff,
    overlay: state.overlay,
    lens: state.lens,
    selectedRegionId: state.selectedRegionId,
    selectedActorId: state.selectedActorId,
    highlightedGlyphs: state.highlightedGlyphs,
  });
}

function activeDfGrid() {
  return state.zoomedRegionId != null ? state.asciiSite : state.asciiMap;
}

function renderStage() {
  for (const v of ["iso", "df", "matrix", "svg"]) {
    const el = $(`view-${v}`);
    if (el) el.classList.toggle("active", state.view === v);
  }
  if (state.view === "iso") {
    syncIsoState();
    isoViewport?.resize();
  } else if (state.view === "df") {
    renderDfCanvas(performance.now());
  } else if (state.view === "matrix") {
    renderMatrixView();
  } else {
    renderSvgMap();
  }
}

function renderDfCanvas(now = 0) {
  const grid = activeDfGrid();
  if (!grid) return;
  const canvas = $("df-canvas");
  const rect = canvas.getBoundingClientRect();
  if (rect.width < 10 || rect.height < 10) return;

  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.floor(rect.width * dpr);
  canvas.height = Math.floor(rect.height * dpr);
  const ctx = canvas.getContext("2d");
  ctx.scale(dpr, dpr);

  const cellW = Math.floor(rect.width / grid.width);
  const cellH = Math.floor(rect.height / grid.height);
  const cw = Math.max(7, cellW);
  const ch = Math.max(11, cellH);
  const totalW = cw * grid.width;
  const totalH = ch * grid.height;
  const offX = Math.floor((rect.width - totalW) / 2);
  const offY = Math.floor((rect.height - totalH) / 2);
  state.dfLayout = { cellW: cw, cellH: ch, offX, offY };

  ctx.fillStyle = "#0b0a08";
  ctx.fillRect(0, 0, rect.width, rect.height);

  const fontSize = Math.max(10, Math.min(cw * 1.5, ch - 1));
  ctx.font = `600 ${fontSize}px "JetBrains Mono", "Fira Code", ui-monospace, monospace`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";

  const hlSet = state.highlightedGlyphs;
  const pulse = hlSet ? 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(now / 190)) : 0;
  const isZoomed = state.zoomedRegionId != null;

  // Build faction-filter region set if user clicked a faction in left rail
  let actorRegions = null;
  if (!isZoomed && state.selectedActorId != null && state.world) {
    actorRegions = new Set(
      (state.world.regions || [])
        .filter((r) => r.controller === state.selectedActorId)
        .map((r) => r.id)
    );
  }

  for (let y = 0; y < grid.height; y++) {
    const row = grid.rows[y];
    const py = offY + y * ch;
    for (let x = 0; x < grid.width; x++) {
      const cell = row[x];
      const px = offX + x * cw;
      ctx.fillStyle = cell.bg;
      ctx.fillRect(px, py, cw, ch);

      if (!isZoomed && state.selectedRegionId != null && cell.region_id === state.selectedRegionId) {
        ctx.fillStyle = "rgba(240, 196, 81, 0.11)";
        ctx.fillRect(px, py, cw, ch);
      }

      const isHl = hlSet && hlSet.has(cell.ch);
      if (isHl) {
        ctx.fillStyle = `rgba(240, 196, 81, ${(0.22 + 0.28 * pulse).toFixed(3)})`;
        ctx.fillRect(px, py, cw, ch);
      }

      if (cell.ch !== " ") {
        ctx.fillStyle = isHl ? "#fff6d6" : cell.fg;
        ctx.fillText(cell.ch, px + cw / 2, py + ch / 2 + 0.5);
      }

      if (hlSet && !isHl) {
        ctx.fillStyle = "rgba(9, 8, 6, 0.52)";
        ctx.fillRect(px, py, cw, ch);
      } else if (isHl) {
        ctx.strokeStyle = `rgba(240, 196, 81, ${(0.55 + 0.45 * pulse).toFixed(3)})`;
        ctx.lineWidth = 1.25;
        ctx.strokeRect(px + 0.5, py + 0.5, cw - 1, ch - 1);
      } else if (actorRegions && (cell.region_id == null || !actorRegions.has(cell.region_id))) {
        ctx.fillStyle = "rgba(8, 7, 5, 0.56)";
        ctx.fillRect(px, py, cw, ch);
      }
    }
  }
}

function startHighlightLoop() {
  if (state.highlightRaf != null) return;
  const step = (ts) => {
    if (!state.highlightedGlyphs) {
      state.highlightRaf = null;
      return;
    }
    if (state.view === "df") renderDfCanvas(ts);
    state.highlightRaf = requestAnimationFrame(step);
  };
  state.highlightRaf = requestAnimationFrame(step);
}

function stopHighlightLoop() {
  state.highlightedGlyphs = null;
  if (state.highlightRaf != null) {
    cancelAnimationFrame(state.highlightRaf);
    state.highlightRaf = null;
  }
  if (state.view === "df") renderDfCanvas();
}

function dfCellAtEvent(ev) {
  const grid = activeDfGrid();
  if (!grid) return null;
  const canvas = $("df-canvas");
  const rect = canvas.getBoundingClientRect();
  const { cellW, cellH, offX, offY } = state.dfLayout;
  const gx = Math.floor((ev.clientX - rect.left - offX) / cellW);
  const gy = Math.floor((ev.clientY - rect.top - offY) / cellH);
  if (gx < 0 || gy < 0 || gx >= grid.width || gy >= grid.height) return null;
  return { gx, gy, cell: grid.rows[gy][gx] };
}

function renderMatrixView() {
  const w = state.world;
  if (!w) return;

  const diffByReg = new Map();
  if (state.diff) {
    for (const d of state.diff.discrepancies || []) {
      if (d.entity_kind !== "region") continue;
      if (!diffByReg.has(d.entity_id)) diffByReg.set(d.entity_id, []);
      diffByReg.get(d.entity_id).push(d);
    }
  }

  const regions = (w.regions || []).filter((r) =>
    state.selectedActorId == null ? true : r.controller === state.selectedActorId
  );

  const rows = regions.map((r) => {
    const diffs = diffByReg.get(r.id) || [];
    const dec = diffs.filter((d) => d.category === "deceived");
    const stale = diffs.filter((d) => d.category === "stale");
    const diffBadge = dec.length
      ? `<span class="badge deceived" data-tip="${esc(dec[0].deception?.motive || "Belief Diff")}">DEC:${dec.length} (${esc(dec[0].field)} ${fmtVal(dec[0].truth)}→${fmtVal(dec[0].believed)})</span>`
      : stale.length
      ? `<span class="badge stale" data-tip="Belief Diff">STALE:${stale.length}</span>`
      : state.lens !== "god"
      ? `<span class="badge ok" data-tip="Belief Diff">sync</span>`
      : "—";

    const fd = numVal(r.measured?.["reported_food_days"]);
    const h2o = numVal(r.hidden?.["eco.water_table"]);
    const sal = numVal(r.hidden?.["eco.salinity"]);
    const unr = numVal(r.measured?.["unrest"]);
    const her = numVal(r.measured?.["heresy_pressure"]);
    const popTotal = r.pop_total ?? numVal(r.measured?.["pop.total"]);
    const cs = creedShort(r.dominant_creed);
    const minStar = (r.minority_share || 0) > 0.2 ? "*" : "";
    const popCell = popTotal != null && popTotal > 0
      ? `<span>${fmtInt(popTotal)}</span> <span class="badge" style="color:${cs.color}" data-tip="creed_schism">${cs.code}${minStar}</span>`
      : "—";
    const mktFp = r.market?.food_price ?? numVal(r.measured?.["market.food_price"]);
    const mktOff = r.market?.official_food_price ?? null;
    const sel = r.id === state.selectedRegionId ? "selected" : "";
    const decCls = dec.length ? "has-deceived" : "";
    const hoardPill = state.lens === "god" && (r.secret_stash_food || 0) > 0
      ? ` <span class="badge coup" data-tip="hidden_hoard">HOARD:${fmtInt(r.secret_stash_food)}f</span>`
      : "";
    const bioPill = (r.contagion_ticks || 0) > 0
      ? `<span class="badge stale" style="border-color:#9e5ad4;background:#1c2614;color:#a8f06c" data-tip="contagion_outbreak">☣ ${r.contagion_ticks}t</span>`
      : "";

    return `
      <tr class="${sel} ${decCls}" data-region="${r.id}">
        <td><strong>${esc(r.name)}</strong> ${r.governor?.plotting_coup ? '<span class="badge coup" data-tip="✦">✦</span>' : ""}${hoardPill}</td>
        <td style="color:${actorColor(r.controller)}">${esc(actorShortName(r.controller))}</td>
        <td data-tip="pops">${popCell}</td>
        <td data-tip="market_price">${priceBadge(mktFp, mktOff)}</td>
        <td data-tip="Food Days">${foodBar(fd)} <span class="spark">${esc(r.spark_food || "")}</span></td>
        <td data-tip="Water Table">${waterBar(h2o)}</td>
        <td data-tip="Salinity">${salinityBar(sal)} <span class="spark warn">${esc(r.spark_salinity || "")}</span></td>
        <td data-tip="Unrest">${unrestBar(unr)} <span class="spark warn">${esc(r.spark_unrest || "")}</span></td>
        <td data-tip="Heresy">${her != null ? her.toFixed(2) : "—"}</td>
        <td>${bioPill}${(r.symptoms || []).map((s) => `<span class="badge sym" data-tip="${esc(s)}">${esc(s.replace("sym:", ""))}</span>`).join("")}</td>
        <td>${diffBadge}</td>
      </tr>`;
  }).join("");

  $("view-matrix").innerHTML = `
    <table class="matrix-table">
      <thead>
        <tr>
          <th>Region</th><th>Realm</th>
          <th data-tip="pops">POP</th>
          <th data-tip="market_price">$FD</th>
          <th data-tip="Food Days">Food(d) Trend</th>
          <th data-tip="Water Table">Aquifer</th>
          <th data-tip="Salinity">Salinity Trend</th>
          <th data-tip="Unrest">Unrest Trend</th>
          <th data-tip="Heresy">Her</th>
          <th>Symptoms</th>
          <th data-tip="Belief Diff">Truth → Belief</th>
        </tr>
      </thead>
      <tbody>${rows}</tbody>
    </table>
  `;
  for (const tr of $("view-matrix").querySelectorAll("tr[data-region]")) {
    tr.onclick = () => {
      jumpToRegion(Number(tr.dataset.region), { openInspect: true });
    };
    tr.ondblclick = () => {
      enterSiteZoom(Number(tr.dataset.region));
    };
  }
}

function renderSvgMap() {
  const w = state.world;
  if (!w) return;
  const svg = $("world-svg");
  const coords = new Map((w.regions || []).map((r) => [r.id, r.coords]));
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const r of w.regions || []) {
    minX = Math.min(minX, r.coords[0]); maxX = Math.max(maxX, r.coords[0]);
    minY = Math.min(minY, r.coords[1]); maxY = Math.max(maxY, r.coords[1]);
  }
  const pad = 65;
  svg.setAttribute("viewBox", `${minX - pad} ${minY - pad} ${maxX - minX + pad * 2} ${maxY - minY + pad * 2}`);
  const parts = [];
  for (const rt of w.routes || []) {
    const a = coords.get(rt.from_region), b = coords.get(rt.to_region);
    if (!a || !b) continue;
    parts.push(`<line x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}" stroke="#453a2d" stroke-width="1.8" stroke-opacity="0.75" />`);
  }
  for (const r of w.regions || []) {
    const [x, y] = r.coords;
    const dimmed = state.selectedActorId != null && r.controller !== state.selectedActorId;
    const border = r.id === state.selectedRegionId ? "#fff2d6" : actorColor(r.controller);
    parts.push(`
      <g class="region-node" data-region="${r.id}" style="cursor:pointer;opacity:${dimmed ? 0.28 : 1}">
        <rect x="${x - 16}" y="${y - 16}" width="32" height="32" fill="${actorColor(r.controller)}" fill-opacity="0.24" stroke="${border}" stroke-width="2" />
        <text x="${x}" y="${y + 3}" text-anchor="middle" fill="#e8dec8" font-size="8.5" font-family="monospace">⌂</text>
        <text x="${x}" y="${y + 28}" text-anchor="middle" fill="#e8dec8" font-size="8.5" font-family="monospace">${esc(r.name)}</text>
      </g>`);
  }
  svg.innerHTML = parts.join("");
  for (const g of svg.querySelectorAll(".region-node")) {
    g.onclick = () => {
      jumpToRegion(Number(g.dataset.region), { openInspect: true });
    };
    g.ondblclick = () => {
      enterSiteZoom(Number(g.dataset.region));
    };
  }
}

// === RIGHT RAIL: DOCKED DRAMA SPOTLIGHT ===
function renderDramaSpotlight() {
  const el = $("drama-spotlight");
  const w = state.world;
  if (!w) return;

  // 1. Prefer newest LLM Chronicler Dispatch when present
  const latest = state.dispatches[0] || null;
  if (latest) {
    const span = latest.from_tick != null && latest.to_tick != null
      ? `T${latest.from_tick}–T${latest.to_tick}`
      : latest.to_tick != null
      ? `T${latest.to_tick}`
      : `T${w.tick}`;
    const model = shortModelName(latest.model);
    const spotRid = latest.spotlight_region != null && regionById(latest.spotlight_region) ? latest.spotlight_region : null;
    const tags = (latest.tags || []).slice(0, 3).map((t) => `<span class="badge">${esc(t)}</span>`).join("");

    el.innerHTML = `
      <div class="spotlight-head">
        <span class="tip-term" data-tip="chronicler">╔═ DRAMA SPOTLIGHT ═╗</span>
        <span class="spotlight-meta">${esc(span)}${model ? ` · ${esc(model)}` : ""}</span>
      </div>
      <div class="spotlight-headline">${esc(latest.headline || "Basin Dispatch")}</div>
      ${latest.body ? `<div class="spotlight-body">${esc(latest.body)}</div>` : ""}
      <div class="spotlight-foot">
        <div class="spotlight-tags">${tags}</div>
        ${spotRid != null ? `<button class="jump-link" data-jump-region="${spotRid}">[JUMP → ${esc(regionName(spotRid))}]</button>` : ""}
      </div>
    `;
    const jBtn = el.querySelector("[data-jump-region]");
    if (jBtn) jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
    return;
  }

  // 2. Fallback: Top dramatic turning point or live Situation Digest
  const events = getMergedEvents();
  const dramaticKinds = /coup|exile|mutiny|default|forged|intercept|revolt|famine|abdicate|seize|schism|stash|contagion|loot/i;
  const topEv = events
    .slice()
    .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0))
    .find((e) => e.chronicle_tier === "historic" || dramaticKinds.test(String(e.kind || "")));

  const digest = w.situation_digest || [];
  const topCrisis = (w.crises || [])[0] || null;
  const spotRid = topEv ? extractRegionIdFromEvent(topEv) : (topCrisis?.region_id && regionById(topCrisis.region_id) ? topCrisis.region_id : null);

  let headline = `Basin Watch — Tick ${w.tick}`;
  if (topEv) {
    headline = narrateEvent(topEv);
  } else if (topCrisis) {
    headline = topCrisis.detail || topCrisis.label;
  }

  const bulletsHtml = digest.length
    ? `<ul class="spotlight-bullets">${digest.slice(0, 2).map((b) => `<li>${esc(b)}</li>`).join("")}</ul>`
    : "";

  el.innerHTML = `
    <div class="spotlight-head">
      <span class="tip-term" data-tip="chronicler">╔═ DRAMA SPOTLIGHT ═╗</span>
      <span class="spotlight-meta">LIVE WIRE · T${w.tick}</span>
    </div>
    <div class="spotlight-headline">${esc(headline)}</div>
    ${bulletsHtml}
    ${spotRid != null ? `<div class="spotlight-foot"><span></span><button class="jump-link" data-jump-region="${spotRid}">[JUMP → ${esc(regionName(spotRid))}]</button></div>` : ""}
  `;
  const jBtn = el.querySelector("[data-jump-region]");
  if (jBtn) jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
}

// === RIGHT RAIL: ACTIVE TABS ===
function renderActiveTabs() {
  renderStoryTab();
  renderInspectTab();
  renderConspiracyTab();
  renderArchivesTab();
  renderGmTab();
}

// === [STORY] TAB: UNIFIED PLAIN-ENGLISH NARRATIVE STREAM ===
function renderStoryTab() {
  const el = $("tab-story");
  const w = state.world;
  if (!w) return;

  const prevScroll = el.scrollTop;
  const items = [];

  // 1. Chronicler Dispatches
  if (state.storyFilter === "all" || state.storyFilter === "chronicler") {
    for (const d of state.dispatches || []) {
      items.push({
        type: "dispatch",
        sortTick: d.to_tick ?? d.from_tick ?? w.tick ?? 0,
        prio: 4,
        data: d,
      });
    }
  }

  // 2. Private Agent Thoughts
  if (state.storyFilter === "all" || state.storyFilter === "minds") {
    for (const t of state.thoughts || []) {
      items.push({
        type: "mind",
        sortTick: t.tick ?? 0,
        prio: 3,
        data: t,
      });
    }
  }

  // 3. Diplomatic Letters
  if (state.storyFilter === "all" || state.storyFilter === "letters") {
    for (const c of (state.couriersAll || []).filter((x) => !x.is_bureaucratic)) {
      const tick = c.dispatched_tick ?? c.created_tick ?? c.tick ?? w.tick ?? 0;
      items.push({
        type: "letter",
        sortTick: tick,
        prio: 2,
        data: c,
      });
    }
  }

  // 4. Narrated World Events
  if (state.storyFilter === "all" || state.storyFilter === "events") {
    for (const ev of getMergedEvents()) {
      const tier = String(ev.chronicle_tier || "minor").toLowerCase();
      if (!state.storyShowMinor && tier === "minor") continue;
      items.push({
        type: "event",
        sortTick: ev.tick ?? 0,
        prio: tier === "historic" ? 2.5 : 1,
        data: ev,
      });
    }
  }

  items.sort((a, b) => {
    const dt = (b.sortTick ?? 0) - (a.sortTick ?? 0);
    if (dt !== 0) return dt;
    return b.prio - a.prio;
  });

  const visible = items.slice(0, 120);

  const cardsHtml = visible.map((it) => {
    if (it.type === "dispatch") {
      const d = it.data;
      const span = d.from_tick != null && d.to_tick != null ? `T${d.from_tick}–T${d.to_tick}` : `T${it.sortTick}`;
      const model = shortModelName(d.model);
      const rid = d.spotlight_region != null && regionById(d.spotlight_region) ? d.spotlight_region : null;
      const bullets = Array.isArray(d.bullets) && d.bullets.length
        ? `<ul class="story-bullets">${d.bullets.map((b) => `<li>${esc(b)}</li>`).join("")}</ul>`
        : "";
      const tags = (d.tags || []).map((t) => `<span class="badge">${esc(t)}</span>`).join("");
      return `
        <article class="story-card story-dispatch">
          <div class="story-meta">
            <span class="story-kind" data-tip="chronicler">◈ CHRONICLER · ${esc(span)}</span>
            <span>${esc(model || "wire")}</span>
          </div>
          <div class="story-headline">${esc(d.headline || "Basin Dispatch")}</div>
          ${d.body ? `<div class="story-prose">${esc(d.body)}</div>` : ""}
          ${bullets}
          ${tags || rid != null ? `
            <div class="story-foot">
              <div>${tags}</div>
              ${rid != null ? `<button class="jump-link" data-jump-region="${rid}">[→ ${esc(regionName(rid))}]</button>` : ""}
            </div>` : ""}
        </article>`;
    }

    if (it.type === "mind") {
      const t = it.data;
      const col = actorColor(t.actor_id);
      return `
        <article class="story-card story-mind" style="border-left-color:${col}">
          <div class="story-meta">
            <span class="story-kind" style="color:${col}">◉ ${esc(actorShortName(t.actor_id))}</span>
            <span>T${t.tick ?? "?"} · private thought</span>
          </div>
          <div class="story-prose">${esc(t.body)}</div>
        </article>`;
    }

    if (it.type === "letter") {
      const c = it.data;
      const p = c.payload || {};
      const forged = Boolean(p.tampered);
      const intercepted = Boolean(c.intercepted);
      const sealBadge = forged
        ? `<span class="badge deceived" data-tip="sym:seal_remelted">FORGED</span>`
        : intercepted
        ? `<span class="badge stale" data-tip="sym:seal_remelted">INTERCEPTED</span>`
        : `<span class="badge ok">INTACT</span>`;
      const transit = c.active ? "IN FLIGHT" : "DELIVERED";
      const bodyStr = String(p.body || "");
      const excerpt = bodyStr.length > 260 ? `${bodyStr.slice(0, 259)}…` : bodyStr;
      return `
        <article class="story-card story-letter ${forged ? "forged" : ""}">
          <div class="story-meta">
            <span class="story-kind">✉ ${esc(actorShortName(p.claimed_sender))} → ${esc(actorShortName(p.intended_recipient))}</span>
            <span>${sealBadge} ${esc(transit)}</span>
          </div>
          <div class="story-headline">${esc(p.subject || "(no subject)")}</div>
          <div class="story-prose">${esc(excerpt)}</div>
        </article>`;
    }

    // World Event
    const ev = it.data;
    const tier = String(ev.chronicle_tier || "minor").toLowerCase();
    const rid = extractRegionIdFromEvent(ev);
    const prose = narrateEvent(ev);
    const tierTag = tier === "historic" ? "★ HISTORIC" : tier === "notable" ? "◆ NOTABLE" : "· MINOR";
    return `
      <article class="story-card story-event tier-${esc(tier)}">
        <div class="story-meta">
          <span class="story-kind">${tierTag} · T${ev.tick ?? "?"}</span>
          <span>${esc(String(ev.kind || "").replaceAll("_", " "))}</span>
        </div>
        <div class="story-prose">${esc(prose)}</div>
        ${rid != null ? `<div class="story-foot"><span></span><button class="jump-link" data-jump-region="${rid}">[→ ${esc(regionName(rid))}]</button></div>` : ""}
      </article>`;
  }).join("");

  const fBtn = (id, label) => `<button class="chip ${state.storyFilter === id ? "active" : ""}" data-sf="${id}">${label}</button>`;
  el.innerHTML = `
    <div class="story-filters">
      ${fBtn("all", "[ALL]")}
      ${fBtn("chronicler", "[CHRONICLER]")}
      ${fBtn("minds", "[MINDS]")}
      ${fBtn("letters", "[LETTERS]")}
      ${fBtn("events", "[EVENTS]")}
      <button class="chip minor-toggle ${state.storyShowMinor ? "active" : ""}" id="btn-story-minor" title="Toggle minor routine events">[${state.storyShowMinor ? "✓" : "+"}minor]</button>
    </div>
    <div class="story-stream">
      ${cardsHtml || `<div class="empty-hint">No entries matching this filter yet.</div>`}
    </div>
  `;

  for (const b of el.querySelectorAll("[data-sf]")) {
    b.onclick = () => {
      state.storyFilter = b.dataset.sf;
      renderStoryTab();
    };
  }
  const mBtn = $("btn-story-minor");
  if (mBtn) {
    mBtn.onclick = () => {
      state.storyShowMinor = !state.storyShowMinor;
      renderStoryTab();
    };
  }
  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }

  // Smooth non-jarring scroll preservation if user scrolled down reading
  if (prevScroll > 16) el.scrollTop = prevScroll;
}

// === [INSPECT] TAB: HUMAN-FIRST STATUS + FULL TELEMETRY ===
function renderInspectTab() {
  const el = $("tab-inspect");
  const w = state.world;
  if (!w) return;

  // Optional Courier Dossier Card if user clicked a courier glyph `✉`
  let courierCard = "";
  if (state.selectedCourierId != null) {
    const co = (state.couriersAll || []).find((c) => c.id === state.selectedCourierId)
      || (w.couriers || []).find((c) => c.id === state.selectedCourierId);
    if (co) {
      const p = co.payload || {};
      const seal = p.tampered
        ? `<span class="badge deceived" data-tip="sym:seal_remelted">FORGED</span>`
        : co.intercepted
        ? `<span class="badge stale" data-tip="sym:seal_remelted">INTERCEPTED</span>`
        : `<span class="badge ok">INTACT</span>`;
      courierCard = `
        <div class="card">
          <div class="card-head-row">
            <h3>✉ Courier e${co.id} (${co.active ? "IN FLIGHT" : "DELIVERED"})</h3>
            <button class="tbtn" id="btn-view-letters">[All Letters →]</button>
          </div>
          <div class="kv-grid">
            <div class="kv-row"><span class="kv-k">From</span><span>${esc(actorName(p.claimed_sender))}</span></div>
            <div class="kv-row"><span class="kv-k">To</span><span>${esc(actorName(p.intended_recipient))}</span></div>
            <div class="kv-row"><span class="kv-k">Type</span><span>${co.is_bureaucratic ? "Bureaucratic" : "Diplomatic"}</span></div>
            <div class="kv-row"><span class="kv-k">Seal</span><span>${seal}</span></div>
          </div>
          <div style="margin-top:6px;color:var(--ochre);font-weight:700">${esc(p.subject || "(no subject)")}</div>
          <div class="entry-item"><pre>${esc(p.body || "")}</pre></div>
        </div>`;
    }
  }

  const r = state.selectedRegionId != null ? regionById(state.selectedRegionId) : null;
  const zoomBtnLbl = state.zoomedRegionId === r?.id
    ? (state.view === "iso" ? "[← Basin Atlas]" : "[← World Map]")
    : (state.view === "iso" ? "[⌖ Zoom 16×16 District]" : "[⌖ Zoom 72×28 Schematic]");
  const navBar = `
    <div class="inspect-nav">
      <button class="tbtn" id="btn-back-story">[← Back to Story]</button>
      ${r ? `<button class="tbtn accent" id="btn-inspect-zoom">${zoomBtnLbl}</button>` : ""}
    </div>`;

  if (!r) {
    el.innerHTML = navBar + courierCard + `<div class="empty-hint">Click any Region or Courier on the map to inspect.</div>`;
    bindInspectNav(null);
    return;
  }

  const fd = numVal(r.measured?.["reported_food_days"]);
  const unr = numVal(r.measured?.["unrest"]);
  const her = numVal(r.measured?.["heresy_pressure"]);
  const wt = numVal(r.hidden?.["eco.water_table"]);
  const sal = numVal(r.hidden?.["eco.salinity"]);
  const sp = numVal(r.hidden?.["eco.spore_density"]);
  const stress = numVal(r.hidden?.["eco.sluice_stress"]);
  const mkt = r.market;

  const fSt = foodStatus(fd);
  const sSt = salinityStatus(sal);
  const wSt = waterStatus(wt);
  const uSt = unrestStatus(unr);
  const fogSt = priceFogStatus(mkt);

  const statusStrip = `
    <div class="status-grid" data-region="${r.id}">
      <span class="hstatus hs-${fSt.cls}" data-tip="Food Days"><span class="hs-k">Food:</span> ${esc(fSt.label)}${fd != null ? ` (${fd}d)` : ""}</span>
      <span class="hstatus hs-${sSt.cls}" data-tip="Salinity"><span class="hs-k">Salinity:</span> ${esc(sSt.label)}</span>
      <span class="hstatus hs-${wSt.cls}" data-tip="Water Table"><span class="hs-k">Aquifer:</span> ${esc(wSt.label)}</span>
      <span class="hstatus hs-${uSt.cls}" data-tip="Unrest"><span class="hs-k">Unrest:</span> ${esc(uSt.label)}</span>
      <span class="hstatus hs-${fogSt.cls}" data-tip="price_fog"><span class="hs-k">Price Fog:</span> ${esc(fogSt.label)}</span>
      ${(r.contagion_ticks || 0) > 0 ? `<span class="hstatus hs-warn" style="border-color:#9e5ad4;background:#1c2614;color:#a8f06c" data-tip="contagion_outbreak">☣ SPORE CONTAGION (${r.contagion_ticks}t)</span>` : ""}
      ${state.lens === "god" && (r.secret_stash_food || 0) > 0 ? `<span class="hstatus hs-crit" data-tip="hidden_hoard">HOARD: ${fmtInt(r.secret_stash_food)}f</span>` : ""}
      ${r.governor?.plotting_coup ? `<span class="hstatus hs-crit" data-tip="✦">✦ COUP PLOT</span>` : ""}
    </div>`;

  // Truth vs. Reported (Belief Diff)
  const diffs = state.diff ? (state.diff.discrepancies || []).filter((d) => d.entity_id === r.id) : [];
  let diffCard = "";
  if (state.lens !== "god") {
    const rows = diffs.map((d) => `
      <tr class="cat-${esc(d.category)}">
        <td>${esc(d.field)}</td>
        <td><span class="badge ${esc(d.category)}" data-tip="Belief Diff">${esc(d.category)}</span></td>
        <td>${esc(fmtVal(d.truth))}</td>
        <td>${esc(fmtVal(d.believed))}</td>
        <td>${d.deception ? `<strong class="tip-term" data-tip="${esc(d.deception.motive)}">${esc(d.deception.motive)}</strong>: ${esc(d.deception.summary)}` : d.age_ticks != null ? `${d.age_ticks}t stale` : "blind"}</td>
      </tr>`).join("");
    diffCard = `
      <div class="card" data-region="${r.id}">
        <h3><span class="tip-term" data-tip="Belief Diff">Truth vs. Reported</span> (${esc(state.lens)})</h3>
        ${diffs.length ? `<table class="diff-table"><thead><tr><th>Field</th><th>State</th><th>Truth</th><th>Believed</th><th>Cause</th></tr></thead><tbody>${rows}</tbody></table>` : `<div class="empty-hint">No discrepancies for ${esc(r.name)}.</div>`}
      </div>`;
  }

  // Local Market & Currency
  const ctrlCur = actorCurrency(r.controller);
  const mktHtml = mkt
    ? `<div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="market_price">Street $Food</span><span>${priceBadge(mkt.food_price, mkt.official_food_price)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="price_fog">Official $Food</span><span>$${(mkt.official_food_price ?? mkt.food_price).toFixed(2)} ${fogSt.lying ? '<span class="badge deceived" data-tip="price_fog">LYING</span>' : '<span class="badge ok">sync</span>'}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="market_price">$Water / $Salv</span><span>$${mkt.water_price.toFixed(2)} / $${mkt.salvage_price.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="inflation">$Spore / Inf</span><span>$${mkt.spores_price.toFixed(2)} · ${(mkt.inflation_ema * 100).toFixed(1)}%</span></div>
      </div>`
    : `<div class="empty-hint">No local market telemetry.</div>`;
  const curFrozen = ctrlCur && (ctrlCur.credit_frozen_until || 0) > (w.tick ?? 0);
  const curHtml = ctrlCur
    ? `<div class="kv-grid" style="margin-top:6px" data-actor-id="${r.controller}">
        <div class="kv-row"><span class="kv-k" data-tip="fx_rate">Currency</span><span><strong>${esc(ctrlCur.code)}</strong> · FX <span class="${ctrlCur.fx_vs_salvage < 0.65 ? "sem-crit" : "sem-ok"}">${ctrlCur.fx_vs_salvage.toFixed(2)}</span></span></div>
        <div class="kv-row"><span class="kv-k" data-tip="debasement">Purity / Debase</span><span>${Math.round(ctrlCur.purity * 100)}% (${ctrlCur.debase_count ?? 0}×)</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="fx_rate">Treasury / Res</span><span>${fmtInt(ctrlCur.treasury_coin)} / ${fmtInt(ctrlCur.salvage_reserves)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="sovereign_debt">Sovereign Debt</span><span>${fmtInt(ctrlCur.debt_total || 0)} ${curFrozen ? `<span class="badge deceived" data-tip="sovereign_debt">FROZEN T${ctrlCur.credit_frozen_until}</span>` : ""}</span></div>
      </div>`
    : "";
  const marketCard = `
    <div class="card" data-region="${r.id}">
      <h3><span class="tip-term" data-tip="market_price">Local Market &amp; Currency</span></h3>
      ${mktHtml}
      ${curHtml}
    </div>`;

  // POPs & Creeds
  const cohorts = r.pop_cohorts || [];
  const cs = creedShort(r.dominant_creed);
  const minPct = Math.round((r.minority_share || 0) * 100);
  const localRefs = (w.refugees || []).filter((rw) => rw.origin_region === r.id || rw.dest_region === r.id);
  const cohortTable = cohorts.length
    ? `<table class="diff-table" style="margin-top:6px">
        <thead><tr><th>Prof</th><th>Creed</th><th>Size</th><th>Surv</th><th>Mil</th><th>Lit</th><th>Wlth</th></tr></thead>
        <tbody>
          ${cohorts.map((c) => {
            const cInfo = creedShort(c.creed);
            const sCls = c.need_survival < 0.45 ? "sem-crit" : c.need_survival < 0.70 ? "sem-warn" : "sem-ok";
            const mCls = c.militancy >= 0.60 ? "sem-crit" : c.militancy >= 0.35 ? "sem-warn" : "sem-ok";
            return `<tr>
              <td>${esc(c.profession)}</td>
              <td style="color:${cInfo.color}" data-tip="creed_schism">${esc(cInfo.code)}</td>
              <td>${fmtInt(c.size)}</td>
              <td class="${sCls}">${Math.round(c.need_survival * 100)}%</td>
              <td class="${mCls}">${c.militancy.toFixed(2)}</td>
              <td>${Math.round(c.literacy * 100)}%</td>
              <td>${c.wealth.toFixed(1)}</td>
            </tr>`;
          }).join("")}
        </tbody>
      </table>`
    : `<div class="empty-hint">No POP cohorts recorded.</div>`;
  const refHtml = localRefs.length
    ? `<div style="margin-top:6px">${localRefs.map((rw) => {
        const dir = rw.origin_region === r.id
          ? `departing → ${esc(rw.dest_name || regionName(rw.dest_region))}`
          : `arriving ← ${esc(rw.origin_name || regionName(rw.origin_region))}`;
        const bioBadge = rw.carries_spore_cough
          ? ` <span class="badge stale" style="border-color:#9e5ad4;background:#1c2614;color:#a8f06c" data-tip="contagion">☣ SPORE CONTAGION</span>`
          : "";
        return `<div class="entry-item deceived" data-tip="refugees"><strong style="color:${rw.carries_spore_cough ? "#a8f06c" : "#ff9436"}">☻ ${fmtInt(rw.size)} ${esc(rw.profession)}</strong> (${esc(rw.creed)}) ${dir}${bioBadge}</div>`;
      }).join("")}</div>`
    : "";
  const popsCard = `
    <div class="card" data-region="${r.id}">
      <h3><span class="tip-term" data-tip="pops">POPs &amp; Creeds</span></h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="pops">Total POP</span><span>${fmtInt(r.pop_total ?? 0)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="creed_schism">Creed</span><span style="color:${cs.color}">${esc(cs.label)} (${minPct}% min${minPct > 20 ? "*" : ""})</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="pops">Survival</span><span>${survivalBar(r.pop_survival)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="pops">Militancy</span><span>${militancyBar(r.pop_militancy)}</span></div>
      </div>
      ${cohortTable}
      ${refHtml}
    </div>`;

  // Governor / Officials
  const govStash = r.governor?.secret_food_stash ?? 0;
  const govHoardPill = state.lens === "god" && govStash > 0
    ? ` <span class="badge coup" data-tip="secret_stash">HOARD: ${fmtInt(govStash)}f</span>`
    : "";
  const otherOfficials = (r.officials || []).filter((c) => !r.governor || c.id !== r.governor.id);
  const otherOfficialsHtml = otherOfficials.length
    ? `<div style="margin-top:6px">${otherOfficials.map((c) => {
        const st = c.secret_food_stash ?? 0;
        const hPill = state.lens === "god" && st > 0
          ? ` <span class="badge coup" data-tip="secret_stash">HOARD: ${fmtInt(st)}f</span>`
          : "";
        const officeLbl = String(c.office || "official").replaceAll("_", " ");
        return `<div class="kv-row"><span class="kv-k">${esc(officeLbl)}</span><span>${esc(c.name)} (e${c.id}) · L:${loyaltyBar(c.loyalty, true)}${hPill}</span></div>`;
      }).join("")}</div>`
    : "";
  const govHtml = r.governor
    ? `<div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Name</span><span>${esc(r.governor.name)} (e${r.governor.id})${govHoardPill}</span></div>
        <div class="kv-row"><span class="kv-k">Status</span><span>${r.governor.plotting_coup ? '<span class="badge coup" data-tip="✦">✦ PLOTTING COUP</span>' : "Serving"}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Loyalty">Loyalty</span><span>${loyaltyBar(r.governor.loyalty)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Greed">Greed</span><span>${riskTraitBar(r.governor.greed, "GREEDY")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Ambition">Ambition</span><span>${riskTraitBar(r.governor.ambition, "AMBITIOUS")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Audit Fear">Audit Fear</span><span>${riskTraitBar(r.governor.audit_fear, "TERRIFIED")}</span></div>
      </div>${otherOfficialsHtml}`
    : otherOfficialsHtml || `<div class="empty-hint">No governor appointed.</div>`;

  el.innerHTML = `
    ${navBar}
    ${courierCard}
    <div class="card" data-region="${r.id}">
      <div class="card-head-row">
        <h3>⌂ ${esc(r.name)} (e${r.id})</h3>
        <span style="color:${actorColor(r.controller)};font-weight:700">${esc(actorShortName(r.controller))}</span>
      </div>
      ${statusStrip}
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Basin / Biome</span><span>B${r.basin_id} · ${esc(r.biome_tag)}</span></div>
        <div class="kv-row"><span class="kv-k">Stocks (F/W/S)</span><span>${esc(fmtVal(r.measured?.["stocks.food"]))} / ${esc(fmtVal(r.measured?.["stocks.water"]))} / ${esc(fmtVal(r.measured?.["stocks.salvage"]))}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Heresy">Heresy</span><span>${heresyBar(her)}</span></div>
        <div class="kv-row"><span class="kv-k">Trends (F/U/S)</span><span><span class="spark">${esc(r.spark_food || "-")}</span> / <span class="spark warn">${esc(r.spark_unrest || "-")}</span> / <span class="spark warn">${esc(r.spark_salinity || "-")}</span></span></div>
      </div>
      <div style="margin-top:6px">
        ${(r.symptoms || []).length ? r.symptoms.map((s) => `<span class="badge sym" data-tip="${esc(s)}">${esc(s)}</span>`).join("") : '<span class="badge">no symptoms</span>'}
      </div>
    </div>
    ${diffCard}
    ${marketCard}
    ${popsCard}
    <div class="card" data-region="${r.id}">
      <h3>Hidden Ecology (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="Water Table">Aquifer</span><span>${waterBar(wt)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Salinity</span><span>${salinityBar(sal)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Spores</span><span>${sporeBar(sp)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Sluice Stress">Sluice Stress</span><span>${sluiceStressBar(stress)}</span></div>
      </div>
    </div>
    <div class="card" data-region="${r.id}"><h3>Officials</h3>${govHtml}</div>
    <div class="card" data-region="${r.id}">
      <h3>Sites &amp; Estates</h3>
      ${(r.sites || []).map((s) => {
        const gTip = s.kind === "sluice" ? "≡" : s.kind === "archive" ? "▤" : s.kind === "shrine" ? "†" : s.kind === "ruin" || s.kind === "vault" ? "Ω" : "⌂";
        return `<div class="kv-row"><span class="kv-k" data-tip="${gTip}">${esc(s.name)} (e${s.id})</span><span>${esc(s.kind)} · ${microBar(s.integrity, s.integrity.toFixed(2), s.integrity < 0.45 ? "FAILING" : "", s.integrity < 0.45 ? "crit" : s.integrity < 0.7 ? "warn" : "ok", 5)}</span></div>`;
      }).join("")}
      <div style="height:6px"></div>
      ${(r.estates || []).map((e) => `<div class="kv-row"><span class="kv-k">${esc(e.kind)}</span><span>L:${loyaltyBar(e.loyalty, true)} U:${microBar(e.unrest, e.unrest.toFixed(2), "", e.unrest >= 0.65 ? "crit" : e.unrest >= 0.35 ? "warn" : "ok", 4)} w:${e.wealth}</span></div>`).join("")}
    </div>
  `;

  bindInspectNav(r);
}

function bindInspectNav(r) {
  const bStory = $("btn-back-story");
  if (bStory) bStory.onclick = () => switchTab("story");
  const zBtn = $("btn-inspect-zoom");
  if (zBtn && r) {
    zBtn.onclick = () => {
      if (state.zoomedRegionId === r.id) exitSiteZoom();
      else enterSiteZoom(r.id);
    };
  }
  const vLet = $("btn-view-letters");
  if (vLet) {
    vLet.onclick = () => {
      state.storyFilter = "letters";
      switchTab("story");
      renderStoryTab();
    };
  }
}

// === [PLOTS] TAB ===
function renderConspiracyTab() {
  const el = $("tab-conspiracy");
  const w = state.world;
  if (!w) return;

  const plotters = (w.regions || [])
    .filter((r) => r.governor?.plotting_coup)
    .map((r) => `
      <div class="entry-item deceived" data-region="${r.id}">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <span><strong class="tip-term" data-tip="✦">✦ ${esc(r.governor.name)}</strong> in ${esc(r.name)}</span>
          <button class="jump-link" data-jump-region="${r.id}">[→ Inspect]</button>
        </div>
        <div style="color:var(--muted);margin-top:2px">loyalty=${r.governor.loyalty.toFixed(2)} · ambition=${r.governor.ambition.toFixed(2)} · fear=${r.governor.audit_fear.toFixed(2)}</div>
      </div>`).join("");

  const ops = (w.operatives || [])
    .map((o) => `
      <div class="entry-item">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <span><strong class="tip-term" data-tip="?">${esc(o.kind)} e${o.id}</strong> (${esc(actorShortName(o.owner_actor_id))}) → ${esc(regionName(o.target_region_id))} ${o.spy_mode ? `[${esc(o.spy_mode)}]` : ""}</span>
          ${regionById(o.target_region_id) ? `<button class="jump-link" data-jump-region="${o.target_region_id}">[→]</button>` : ""}
        </div>
      </div>`).join("");

  const pairCounts = new Map();
  for (const c of (state.couriersAll || []).filter((x) => !x.is_bureaucratic)) {
    const k = `${actorShortName(c.payload?.claimed_sender)} → ${actorShortName(c.payload?.intended_recipient)}`;
    pairCounts.set(k, (pairCounts.get(k) || 0) + 1);
  }
  const channels = [...pairCounts.entries()]
    .map(([k, n]) => `<div class="kv-row"><span class="kv-k">${esc(k)}</span><span>${n} letter${n === 1 ? "" : "s"}</span></div>`)
    .join("");

  el.innerHTML = `
    <div class="card"><h3>Active Coup Plots (✦)</h3>${plotters || '<div class="empty-hint">No governors actively plotting coups.</div>'}</div>
    <div class="card"><h3>Active Spies &amp; Auditors (?)</h3>${ops || '<div class="empty-hint">No active field operatives.</div>'}</div>
    <div class="card"><h3>Diplomatic Channels (✉)</h3>${channels || '<div class="empty-hint">No inter-faction letters yet.</div>'}</div>
  `;
  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }
}

// === [ARCHIVES] TAB ===
function renderArchivesTab() {
  const el = $("tab-archives");
  const w = state.world;
  if (!w) return;
  const phys = w.physics || {};
  const physicsHtml = `
    <div class="card">
      <h3>Hidden World Physics (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Alkali Remedy</span><span style="color:var(--moss)">${esc(phys.alkali_remedy || "—")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Alkali Trap</span><span style="color:var(--cinnabar)">${esc(phys.alkali_aggravant || "—")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Spore Stabilizer</span><span style="color:var(--moss)">${esc(phys.spore_stabilizer || "—")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Blight Trigger</span><span style="color:var(--cinnabar)">${esc(phys.spore_blight_trigger || "—")}</span></div>
      </div>
    </div>`;

  const archivesHtml = (w.archives || [])
    .map((a) => `
      <div class="card" data-region="${a.region_id}">
        <div class="card-head-row">
          <h3><span class="tip-term" data-tip="▤">Archive e${a.id}</span> · ${esc(actorShortName(a.owner))} (${(a.entries || []).length}/${a.capacity_slots})</h3>
          ${regionById(a.region_id) ? `<button class="jump-link" data-jump-region="${a.region_id}">[→ ${esc(regionName(a.region_id))}]</button>` : ""}
        </div>
        ${(a.entries || []).map((e) => `<div class="entry-item"><div><strong>${esc(e.entry_id)}</strong> · ${esc(e.title)} <span class="badge" data-tip="Clarity">cl=${e.clarity.toFixed(2)}</span></div><pre>${esc(e.rendered_body)}</pre></div>`).join("") || '<div class="empty-hint">Empty vault.</div>'}
      </div>`).join("");

  const policiesHtml = (w.actors || [])
    .map((a) => `
      <div class="card">
        <h3>Policies · ${esc(a.name)} (${(a.policies || []).length}/${a.bureaucratic_capacity})</h3>
        ${(a.policies || []).map((p) => `<div class="entry-item"><div><strong>${esc(p.name)}</strong> (p=${p.priority}, cd=${p.cooldown})</div><pre>${esc(p.source)}</pre></div>`).join("") || '<div class="empty-hint">No standing policies.</div>'}
      </div>`).join("");

  el.innerHTML = physicsHtml + archivesHtml + policiesHtml;
  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }
}

// === [GM] TAB ===
function renderGmTab() {
  const el = $("tab-gm");
  const w = state.world;
  if (!w) return;
  const prevReg = $("gm-crisis-reg")?.value;
  const prevFrom = $("gm-forge-from")?.value;
  const prevTo = $("gm-forge-to")?.value;
  const prevBody = $("gm-forge-body")?.value;

  const regOpts = (w.regions || []).map((r) => `<option value="${r.id}">${esc(r.name)} (e${r.id})</option>`).join("");
  const actOpts = (w.actors || []).map((a) => `<option value="${a.id}">${esc(a.name)} (e${a.id})</option>`).join("");

  el.innerHTML = `
    <div class="card">
      <h3>Spark Succession Crisis</h3>
      <div class="form-stack">
        <label>Target Region <select id="gm-crisis-reg">${regOpts}</select></label>
        <button id="btn-gm-crisis" class="tbtn danger">[! TRIGGER CRISIS]</button>
      </div>
    </div>
    <div class="card">
      <h3>Inject Forged Courier</h3>
      <div class="form-stack">
        <label>Claimed Sender <select id="gm-forge-from">${actOpts}</select></label>
        <label>Recipient <select id="gm-forge-to">${actOpts}</select></label>
        <label>Body <textarea id="gm-forge-body" rows="3">${esc(prevBody ?? "Your border sluices will run dry before the next season unless you yield.")}</textarea></label>
        <button id="btn-gm-forge" class="tbtn accent">[✉ DISPATCH FORGED COURIER]</button>
      </div>
    </div>
    <div id="gm-feedback" class="empty-hint"></div>
  `;

  if (prevReg) $("gm-crisis-reg").value = prevReg;
  if (prevFrom) $("gm-forge-from").value = prevFrom;
  if (prevTo) $("gm-forge-to").value = prevTo;

  $("btn-gm-crisis").onclick = async () => {
    try {
      const r = await apiPost("/v1/gm/inject", { kind: "succession_crisis", region_id: Number($("gm-crisis-reg").value) });
      $("gm-feedback").textContent = r.note || "Crisis injected.";
      refreshAll();
    } catch (err) {
      $("gm-feedback").textContent = `error: ${err.message}`;
    }
  };
  $("btn-gm-forge").onclick = async () => {
    try {
      const r = await apiPost("/v1/gm/inject", {
        kind: "forged_courier",
        from_actor: Number($("gm-forge-from").value),
        to_actor: Number($("gm-forge-to").value),
        text: $("gm-forge-body").value,
      });
      $("gm-feedback").textContent = r.note || "Forged courier dispatched.";
      refreshAll();
    } catch (err) {
      $("gm-feedback").textContent = `error: ${err.message}`;
    }
  };
}

// === DF Canvas Interaction (Human-First Hover + CK3/Qud Tooltips + Click + Double-Click Zoom) ===
$("df-canvas").onmousemove = (ev) => {
  const hit = dfCellAtEvent(ev);
  if (!hit) {
    hideTooltip();
    return;
  }
  const r = hit.cell.region_id != null ? regionById(hit.cell.region_id) : null;
  if (r) {
    const fd = numVal(r.measured?.["reported_food_days"]);
    const sal = numVal(r.hidden?.["eco.salinity"]);
    const unr = numVal(r.measured?.["unrest"]);
    const fSt = foodStatus(fd);
    const sSt = salinityStatus(sal);
    const uSt = unrestStatus(unr);
    const fp = r.market?.food_price != null ? ` · $${r.market.food_price.toFixed(2)}` : "";
    const pop = r.pop_total != null ? ` · ${fmtInt(r.pop_total)} pop` : "";
    const hint = state.zoomedRegionId != null ? " · [Esc] world" : " · dbl-click zoom";

    $("df-hover").innerHTML =
      `<span class="hb-name">${esc(r.name)}</span>` +
      ` · <span style="color:${actorColor(r.controller)}">${esc(actorShortName(r.controller))}</span>` +
      ` · Food: <span class="hb-${fSt.cls}">${esc(fSt.short)}</span>` +
      ` · Salinity: <span class="hb-${sSt.cls}">${esc(sSt.label)}</span>` +
      ` · Unrest: <span class="hb-${uSt.cls}">${esc(uSt.label)}</span>` +
      `${esc(fp)}${esc(pop)}<span style="color:var(--dim)">${hint}</span>`;
  } else {
    $("df-hover").textContent = `[${hit.gx},${hit.gy}] outer salt wasteland`;
  }

  if (GLOSSARY[hit.cell.ch]) {
    const card = explainContext(hit.cell.ch, {
      region: r,
      world: state.world,
      diff: state.diff,
      entityId: hit.cell.entity_id,
    });
    showTooltipAt(ev.clientX, ev.clientY, card);
  } else {
    hideTooltip();
  }
};

$("df-canvas").onmouseleave = () => {
  hideTooltip();
};

$("df-canvas").onclick = (ev) => {
  const hit = dfCellAtEvent(ev);
  if (!hit) return;
  if (hit.cell.ch === "✉" && hit.cell.entity_id != null) {
    state.selectedCourierId = hit.cell.entity_id;
    switchTab("inspect");
    renderInspectTab();
    return;
  }
  if (hit.cell.region_id != null) {
    state.selectedRegionId = hit.cell.region_id;
    state.selectedCourierId = null;
    switchTab("inspect");
    renderDfCanvas();
    renderInspectTab();
  }
};

$("df-canvas").ondblclick = (ev) => {
  if (state.zoomedRegionId != null) return;
  const hit = dfCellAtEvent(ev);
  if (!hit || hit.cell.region_id == null) return;
  enterSiteZoom(hit.cell.region_id);
};

window.addEventListener("resize", () => {
  if (state.view === "iso") isoViewport?.resize();
  else if (state.view === "df") renderDfCanvas();
});

window.addEventListener("keydown", (ev) => {
  const tag = ev.target?.tagName;
  const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

  if (ev.key === "Escape") {
    if (state.zoomedRegionId != null) exitSiteZoom();
    if (state.legendPinned) {
      state.legendPinned = false;
      $("legend-popover").classList.add("hidden");
      $("btn-legend-toggle").classList.remove("active");
    }
    return;
  }

  if (typing || ev.ctrlKey || ev.metaKey || ev.altKey) return;

  if ((ev.key === "u" || ev.key === "U") && state.view === "iso") {
    const vp = ensureIsoViewport();
    if (vp) {
      syncIsoState();
      vp.toggleUnderground();
      updateZoomBreadcrumb();
    }
  } else if ((ev.key === "r" || ev.key === "R") && state.view === "iso") {
    isoViewport?.resetCamera(true);
  }
});

// === Legend Popover + Interactive Glyph Highlighting ===
const legendWrap = $("legend-wrap");
const legendPop = $("legend-popover");
const legendBtn = $("btn-legend-toggle");

legendBtn.onclick = (ev) => {
  ev.stopPropagation();
  state.legendPinned = !state.legendPinned;
  legendPop.classList.toggle("hidden", !state.legendPinned);
  legendBtn.classList.toggle("active", state.legendPinned);
};
legendWrap.addEventListener("mouseenter", () => {
  legendPop.classList.remove("hidden");
});
legendWrap.addEventListener("mouseleave", () => {
  if (!state.legendPinned) legendPop.classList.add("hidden");
});
document.addEventListener("click", (ev) => {
  if (state.legendPinned && !legendWrap.contains(ev.target)) {
    state.legendPinned = false;
    legendPop.classList.add("hidden");
    legendBtn.classList.remove("active");
  }
  const authWrap = $("auth-wrap");
  if (state.connected && authWrap.classList.contains("open") && !authWrap.contains(ev.target)) {
    authWrap.classList.remove("open");
  }
});

for (const item of document.querySelectorAll("#map-legend .legend-item[data-glyphs]")) {
  item.addEventListener("mouseenter", () => {
    item.classList.add("legend-active");
    state.highlightedGlyphs = new Set([...item.dataset.glyphs]);
    if (state.view === "iso") syncIsoState();
    startHighlightLoop();
  });
  item.addEventListener("mouseleave", () => {
    item.classList.remove("legend-active");
    stopHighlightLoop();
    if (state.view === "iso") syncIsoState();
  });
}

// === Delegated CK3/Qud Floating Tooltips ===
bindTooltips(document.body, (el) => {
  const rowEl = el.closest?.("[data-region]");
  const rid = rowEl ? Number(rowEl.dataset.region) : state.selectedRegionId;
  const actEl = el.closest?.("[data-actor-id]");
  const actorId = actEl ? Number(actEl.dataset.actorId) : null;
  return {
    region: regionById(rid),
    world: state.world,
    diff: state.diff,
    actorId,
  };
});

// === Zoom & Topbar Controls ===
$("btn-zoom-region").onclick = () => {
  if (state.zoomedRegionId != null) {
    exitSiteZoom();
  } else if (state.selectedRegionId != null) {
    enterSiteZoom(state.selectedRegionId);
  } else if (state.world?.regions?.length) {
    enterSiteZoom(state.world.regions[0].id);
  }
};
$("btn-back-world").onclick = () => exitSiteZoom();
$("crumb-world").onclick = () => exitSiteZoom();
$("btn-iso-back").onclick = () => exitSiteZoom();
$("iso-crumb-world").onclick = () => {
  if (state.zoomedRegionId != null) exitSiteZoom();
  else isoViewport?.resetCamera(true);
};
$("btn-iso-reset").onclick = () => isoViewport?.resetCamera(true);
$("btn-iso-underground").onclick = () => {
  const vp = ensureIsoViewport();
  if (vp) {
    syncIsoState();
    vp.toggleUnderground();
    updateZoomBreadcrumb();
  }
};
$("btn-autopause-resume").onclick = async () => {
  await apiPost("/v1/gm/clock", { action: "resume" });
  refreshAll();
};

$("btn-auth-toggle").onclick = (ev) => {
  ev.stopPropagation();
  $("auth-wrap").classList.toggle("open");
  if ($("auth-wrap").classList.contains("open")) {
    $("input-token").focus();
  }
};

$("input-token").value = state.token;
$("input-token").onkeydown = (ev) => {
  if (ev.key === "Enter") $("btn-connect").click();
};
$("btn-connect").onclick = () => {
  state.token = $("input-token").value.trim();
  localStorage.setItem("silt_gm_token", state.token);
  refreshAll();
  connectWs();
};

$("btn-pause").onclick = async () => {
  if (!state.world) return;
  await apiPost("/v1/gm/clock", { action: state.world.paused ? "resume" : "pause" });
  refreshAll();
};
$("btn-step-1").onclick = async () => {
  await apiPost("/v1/gm/clock", { action: "step", steps: 1 });
  refreshAll();
};
$("btn-step-10").onclick = async () => {
  await apiPost("/v1/gm/clock", { action: "step", steps: 10 });
  refreshAll();
};
$("btn-step-30").onclick = async () => {
  await apiPost("/v1/gm/clock", { action: "step", steps: 30 });
  refreshAll();
};
$("sel-speed").onchange = async (e) => {
  await apiPost("/v1/gm/clock", { action: "set_tick_ms", tick_ms: Number(e.target.value) });
  refreshAll();
};
$("sel-lens").onchange = (e) => {
  state.lens = e.target.value;
  if (state.lens !== "god") state.overlay = "belief";
  else if (state.overlay === "belief") state.overlay = "terrain";
  updateChips();
  refreshAll();
};
$("btn-live").onclick = () => {
  state.replayTick = null;
  refreshAll();
};
$("scrub-range").oninput = (e) => {
  const idx = Number(e.target.value);
  state.replayTick = idx >= state.snapshotTicks.length ? null : state.snapshotTicks[idx];
  refreshAll();
};

for (const c of document.querySelectorAll(".chip[data-view]")) {
  c.onclick = async () => {
    state.view = c.dataset.view;
    if (state.view === "iso" && state.zoomedRegionId != null) {
      ensureIsoViewport();
      syncIsoState();
      isoViewport.setMode("district", state.zoomedRegionId);
    } else if (state.view === "df" && state.zoomedRegionId != null && !state.asciiSite) {
      state.asciiSite = await fetchSiteGrid(state.zoomedRegionId);
    }
    updateChips();
    updateZoomBreadcrumb();
    renderStage();
    renderInspectTab();
  };
}
for (const c of document.querySelectorAll(".chip[data-overlay]")) {
  c.onclick = () => {
    state.overlay = c.dataset.overlay;
    updateChips();
    refreshAll();
  };
}
for (const t of document.querySelectorAll(".tab")) {
  t.onclick = () => switchTab(t.dataset.tab);
}

// === Boot ===
ensureIsoViewport();
const qsToken = new URLSearchParams(location.search).get("token");
if (qsToken) {
  state.token = qsToken;
  $("input-token").value = qsToken;
  localStorage.setItem("silt_gm_token", qsToken);
}
if (state.token) {
  refreshAll();
  connectWs();
}
