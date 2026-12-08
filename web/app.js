import {
  GLOSSARY,
  explainContext,
  bindTooltips,
  showTooltipAt,
  hideTooltip,
} from "./tooltips.js";
import { IsoViewport } from "./iso/renderer.js";
import { ContiguousWorldViewport } from "/iso/worldmap.js";
import { getCoinDataUrl } from "./iso/sprites.js";
import { getFactionHeraldry, registerWorldActors } from "./iso/heraldry.js";
import { getPortraitDataUrl } from "/iso/portraits.js";
import {
  initOnboarding,
  openTour,
  openFieldGuide,
  closeOnboardingOverlays,
  maybeAutoStartTour,
} from "./tour.js";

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

const DEFAULT_VIEW = "world";

const state = {
  token: localStorage.getItem("silt_gm_token") || "",
  accessMode: null, // "gm" | "spectator" | null
  world: null,
  worldOverview: null, // latest /v1/spectator/worldmap/overview
  worldOverlay: "none", // "none" | "geology" | "ecology" | "power" | "topo"
  worldBordersOverlay: true, // [L: BORDERS] active by default
  worldRiverOverlay: false, // [H: RIVERS] flow & effluent overlay
  worldFeatureCard: null, // pinned seam/herd inspection card in [WORLD 256×256]
  worldOverviewLastFetchMs: 0,
  worldOverviewLastTick: -1,
  worldOverviewInFlight: false,
  techOverview: null, // latest /v1/spectator/tech
  techLastFetchMs: 0,
  techLastTick: -1,
  techInFlight: false,
  techMaterialsOpen: false,
  conflictOverview: null, // latest /v1/spectator/conflict
  conflictLastFetchMs: 0,
  conflictLastTick: -1,
  conflictInFlight: false,
  economyOverview: null, // latest /v1/spectator/economy (v2.2 closed physical economy)
  economyLastFetchMs: 0,
  economyLastTick: -1,
  economyInFlight: false,
  mintWarehouseRegionId: "all",
  asciiMap: null,
  asciiSite: null,
  townDetail: null, // latest /v1/spectator/town response when zoomed into a living town
  diff: null,
  thoughts: [],
  couriersAll: [],
  chronicle: [],
  dispatches: [],
  snapshotTicks: [],
  replayTick: null, // null = LIVE
  lens: "god", // "god" or "e137"
  view: DEFAULT_VIEW, // "world" | "iso" | "df" | "matrix" | "svg"
  overlay: "terrain", // "terrain" | "salinity" | "water" | "unrest" | "market" | "creed" | "belief"
  selectedRegionId: null,
  zoomedRegionId: null, // null = Macro World Map, number = Local District / 72x28 Zoom
  isoUnderground: false, // SC2K [U] Underground Cutaway toggle in ISO district mode
  isoBioOverlay: false, // Wave A4 [B] 32×32 Cellular Biosphere overlay in ISO district mode
  selectedPersonId: null, // Clicked individual living citizen on the zoomed town map
  selectedWorkplaceId: null, // Clicked workplace building on the 256×256 world map
  workplaceDetail: null, // Latest /v1/spectator/workplace?id=N payload
  workplaceLoading: false,
  workplaceError: null,
  selectedCourierId: null,
  selectedActorId: null, // Left-rail faction highlight/filter on map
  selectedScrollKey: null, // "${archiveId}:${entryId}" open in Scriptorium Parchment Reader
  readerShowTrueText: false, // God-Eye unblurred true text toggle in Parchment Reader
  selectedDistrictHotspot: null, // Clicked landmark in 16×16 District Diorama
  highlightedGlyphs: null, // Set<string> | null for interactive legend highlighting
  highlightRaf: null,
  ws: null,
  connected: false,
  legendPinned: false,
  activeTab: "story", // default active tab
  storyFilter: "all", // "all" | "chronicler" | "minds" | "letters" | "events"
  storyShowMinor: false,
  mintSortCol: "food_price", // sortable Basin Bazaar price board column
  mintSortDir: "desc", // "asc" | "desc"
  gmArmedTool: null, // null | "glass_storm" | "unrest_spike" | "forged_rumor"
  gmFeedbackLog: [], // recent GM paint/inject confirmations
  gmToastTimer: null,
  cinemaFollow: false, // Wave A4 [🎬 FOLLOW] auto-pan drama cinema mode
  cinemaTimer: null,
  cinemaCursor: 0,
  seenCalloutKeys: new Set(),
  calloutsPrimed: false,
  meetCitizenIdx: 0,
  dfLayout: { cellW: 8, cellH: 14, offX: 0, offY: 0 },
  langLibrary: {
    open: false,
    loading: false,
    scope: "global",
    kind: "",
    onlyErrors: false,
    model: "",
    q: "",
    data: null,
    error: null,
    knownModels: [],
    searchTimer: null,
  },
};

let isoViewport = null;
let worldViewport = null;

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

function fmtCompactPop(n) {
  const num = Number(n ?? 0);
  if (!Number.isFinite(num)) return "0";
  if (Math.abs(num) >= 1000) {
    return `${(num / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  }
  return String(Math.round(num));
}

function formatInflationInline(rate, compact = false) {
  const raw = Number(rate ?? 0);
  const clamped = Math.max(-0.99, Math.min(9.99, Number.isFinite(raw) ? raw : 0));
  const absPct = Math.abs(clamped * 100).toFixed(1);
  if (clamped < -0.05) {
    return {
      text: compact ? `−${absPct}% defl` : `deflation ${absPct}%`,
      cls: "sem-defl",
      isDeflation: true,
    };
  }
  const signedPct = `${clamped >= 0.005 ? "+" : ""}${(clamped * 100).toFixed(1)}%`;
  const cls = clamped >= 0.15 ? "sem-crit" : clamped >= 0.05 ? "sem-warn" : "sem-ok";
  return {
    text: compact ? signedPct : `inf ${signedPct}`,
    cls,
    isDeflation: false,
  };
}

function actorHeraldry(actorOrId) {
  if (actorOrId == null) return getFactionHeraldry(null);
  if (typeof actorOrId === "object") return getFactionHeraldry(actorOrId);
  const a = (state.world?.actors || []).find((x) => x.id === actorOrId);
  if (a) return getFactionHeraldry(a);
  return getFactionHeraldry(actorOrId);
}

function actorColor(actorId) {
  if (actorId == null) return "#544a3f";
  return actorHeraldry(actorId).primary;
}

function heraldryCrestImg(actorOrId, size = 20) {
  const h = actorHeraldry(actorOrId);
  if (!h.crestDataUrl) return "";
  return `<img class="heraldry-crest" src="${h.crestDataUrl}" width="${size}" height="${size}" alt="${esc(h.crestName)}" title="Heraldry: ${esc(h.crestName)}" />`;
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
    if (actState === "idle") return "No LLM runner connected";
    if (actState === "exiled") return "Plotting from exile";
    if (actState === "retired") return "Yielded the seal";
    return "Watching the basins";
  }

  const low = raw.toLowerCase();
  // Translate raw CLI/tool calls into plain English
  if (low.startsWith("silt ") || low.includes("silt ")) {
    if (/\bsilt\s+(x|survey|status|map|inspect|world|brief|look)\b/.test(low)) {
      if (/\bsettle\b/.test(low)) return "Chartering frontier settlement";
      if (/\brepair\b/.test(low)) return "Repairing basin infrastructure";
      if (/\b(plant_reeds|healers|quarantine|festival)\b/.test(low)) return "Issuing civic stewardship decree";
      return "Surveying realm & markets";
    }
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

function isRunnerConnected(actor, act) {
  if (!actor || actor.active === false || !act) return false;
  const st = String(act.state || "").toLowerCase();
  if (st !== "thinking" && st !== "tool" && st !== "sleeping") return false;
  const isHistorical = Boolean(state.world?.is_historical || state.replayTick != null);
  const staleSecs = act.stale_seconds != null && Number.isFinite(Number(act.stale_seconds))
    ? Number(act.stale_seconds)
    : null;
  if (!isHistorical && (act.updated_at_epoch ?? 0) > 0 && staleSecs != null && staleSecs >= 120) {
    return false;
  }
  return true;
}

function formatMindStatus(actor, act) {
  const isHistorical = Boolean(state.world?.is_historical || state.replayTick != null);
  const staleSecs = act?.stale_seconds != null && Number.isFinite(Number(act.stale_seconds))
    ? Number(act.stale_seconds)
    : null;
  const isStaleOffline = !isHistorical
    && (act?.updated_at_epoch ?? 0) > 0
    && staleSecs != null
    && staleSecs >= 120;
  const rawState = String(act?.state || (actor?.active === false ? "retired" : "idle")).toLowerCase();
  const st = actor?.active === false
    ? "retired"
    : (rawState === "offline" || isStaleOffline)
    ? "offline"
    : rawState;
  const stepParens = act?.step && act?.max_steps ? ` (${act.step}/${act.max_steps})` : "";
  const errStr = act?.error_count && act.error_count > 1 ? ` ×${act.error_count}` : "";
  const model = shortModelName(act?.model);
  const tick = Number(state.world?.tick ?? 0);
  const ticksToNextSeason = 30 - (tick % 30);

  let badgeText = "◇ NO RUNNER";
  let badgeHtml = esc(badgeText);
  let badgeClass = "ms-idle act-idle";
  let plainText = translateActivityDetail(act?.detail, st);

  switch (st) {
    case "thinking":
      badgeText = `● THINKING${stepParens}`;
      badgeHtml = `<span class="act-dot">●</span> THINKING${esc(stepParens)}`;
      badgeClass = "ms-thinking act-thinking";
      break;
    case "tool":
      badgeText = "● RUNNING CMD";
      badgeHtml = `<span class="act-dot">●</span> RUNNING CMD`;
      badgeClass = "ms-tool act-thinking";
      break;
    case "sleeping": {
      const fresh = staleSecs == null || staleSecs < 90;
      const suffix = fresh ? "" : ` (${Math.round(staleSecs)}s)`;
      badgeText = `● ONLINE · WATCHING${suffix}`;
      badgeHtml = `<span class="act-dot">●</span> ONLINE · WATCHING${esc(suffix)}`;
      badgeClass = "ms-sleeping act-online act-watching";
      plainText = model
        ? `${model} · next wake ~${ticksToNextSeason}t`
        : `next wake ~${ticksToNextSeason}t`;
      break;
    }
    case "error":
      badgeText = `⚠ ERROR${errStr}`;
      badgeHtml = esc(badgeText);
      badgeClass = "ms-error act-error";
      break;
    case "backoff":
      badgeText = "⚠ BACKOFF";
      badgeHtml = esc(badgeText);
      badgeClass = "ms-backoff act-backoff";
      break;
    case "offline": {
      const ago = staleSecs != null && staleSecs > 0 ? ` (${Math.round(staleSecs)}s ago)` : "";
      badgeText = `○ OFFLINE${ago}`;
      badgeHtml = esc(badgeText);
      badgeClass = "ms-offline act-offline";
      plainText = model ? `${model} · no recent heartbeat` : translateActivityDetail(act?.detail, "offline");
      break;
    }
    case "exiled":
      badgeText = "◇ EXILED";
      badgeHtml = esc(badgeText);
      badgeClass = "ms-exiled";
      break;
    case "retired":
      badgeText = "† RETIRED";
      badgeHtml = esc(badgeText);
      badgeClass = "ms-retired";
      break;
    default:
      badgeText = "◇ NO RUNNER";
      badgeHtml = esc(badgeText);
      badgeClass = "ms-idle act-idle";
      plainText = "No LLM runner connected";
      break;
  }

  const rawParts = [];
  if (model) rawParts.push(`model=${model}`);
  if (act?.step && act?.max_steps) rawParts.push(`step=${act.step}/${act.max_steps}`);
  if (act?.error_count) rawParts.push(`errors=${act.error_count}`);
  if (staleSecs != null && staleSecs > 0) rawParts.push(`stale=${Math.round(staleSecs)}s`);
  if (act?.detail) rawParts.push(`raw="${act.detail}"`);

  return {
    state: st,
    badgeText,
    badgeHtml,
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

// === Slice 2: Portraits, Episodic Memory & Relationship Helpers ===
function formatMemoryKind(kind) {
  const s = String(kind || "memory").trim();
  if (!s) return "Memory";
  return s
    .split(/[_\s-]+/)
    .filter(Boolean)
    .map((part) => part[0].toUpperCase() + part.slice(1))
    .join("");
}

function memoryKindClass(kind) {
  const k = String(kind || "").toLowerCase();
  if (k === "lost_kin" || k === "betrayed_by" || k === "led_coup") return "mem-crit";
  if (k === "witnessed_purge" || k === "survived_famine") return "mem-warn";
  if (k === "was_audited") return "mem-info";
  if (k === "received_patronage") return "mem-ok";
  return "mem-mid";
}

function relationMeta(kind) {
  const k = String(kind || "").toLowerCase();
  switch (k) {
    case "vendetta":
      return { tag: "VENDETTA", glyph: "⚔", cls: "rel-vendetta", tip: "blood_vendetta" };
    case "kin":
      return { tag: "KIN", glyph: "◈", cls: "rel-kin", tip: "kin_bond" };
    case "protege":
      return { tag: "PROTEGE", glyph: "★", cls: "rel-protege", tip: "kin_bond" };
    case "bribed_by":
      return { tag: "BRIBED", glyph: "$", cls: "rel-bribed", tip: "CoverEmbezzlement" };
    case "rival":
      return { tag: "RIVAL", glyph: "⚡", cls: "rel-rival", tip: "kin_bond" };
    default:
      return { tag: k.toUpperCase() || "LINK", glyph: "·", cls: "rel-kin", tip: "kin_bond" };
  }
}

function getCharacterRelations(charId, world) {
  if (!world || charId == null) return [];
  const out = [];
  for (const e of world.relationships || []) {
    if (e.from === charId) {
      const m = relationMeta(e.kind);
      out.push({
        ...m,
        kind: String(e.kind || "").toLowerCase(),
        otherId: e.to,
        otherName: e.to_name || `e${e.to}`,
        direction: "out",
        intensity: e.intensity ?? 1,
        sinceTick: e.since_tick ?? 0,
      });
    } else if (e.to === charId) {
      const m = relationMeta(e.kind);
      out.push({
        ...m,
        kind: String(e.kind || "").toLowerCase(),
        otherId: e.from,
        otherName: e.from_name || `e${e.from}`,
        direction: "in",
        intensity: e.intensity ?? 1,
        sinceTick: e.since_tick ?? 0,
      });
    }
  }
  return out;
}

function officialPortraitUrl(c, factionColor, actorId = null) {
  if (!c) return "";
  const aid = actorId ?? c.home_actor_id ?? null;
  const h = aid != null ? actorHeraldry(aid) : null;
  return getPortraitDataUrl({
    id: c.id ?? 0,
    name: c.name || "",
    role: c.office || "governor",
    actorId: aid,
    factionColor: factionColor || h?.primary || "#e09a3e",
    factionSecondary: h?.secondary || null,
    plotting: Boolean(c.plotting_coup),
    vendetta: Boolean(c.has_vendetta),
    stashing: (c.secret_food_stash || 0) > 0,
    fearful: (c.audit_fear || 0) > 0.55,
    fallen: c.alive === false,
  });
}

function sovereignPortraitUrl(actor, rStatus) {
  if (!actor) return "";
  const h = actorHeraldry(actor);
  return getPortraitDataUrl({
    id: actor.id ?? 0,
    name: actor.name || "",
    role: "sovereign",
    actorId: actor.id,
    actorKind: actor.actor_kind,
    factionColor: h.primary,
    factionSecondary: h.secondary,
    plotting: false,
    vendetta: false,
    stashing: false,
    fearful: rStatus === "bankrupt",
    fallen: rStatus === "fallen" || actor.active === false,
  });
}

// === Slice 3: World Scars, Provenance & Pixel Scriptorium Shelf Helpers ===
const SCAR_META = {
  collapsed_aquifer: {
    icon: "☈",
    label: "Collapsed Aquifer",
    effect: "−Aquifer Ceiling · Dry Chasm",
    cls: "scar-aquifer",
  },
  salt_sinkhole: {
    icon: "❖",
    label: "Salt Sinkhole",
    effect: "+Baseline Salinity · Subsidence Crater",
    cls: "scar-salt",
  },
  vitrified_pass: {
    icon: "▲",
    label: "Vitrified Pass",
    effect: "+Route Hazard · Fused Glass Spires",
    cls: "scar-glass",
  },
  scorched_scriptorium: {
    icon: "🔥",
    label: "Scorched Scriptorium",
    effect: "−Archive Capacity · Burned Vault",
    cls: "scar-scorch",
  },
};

function getScarInfo(kind) {
  const k = String(kind || "").toLowerCase();
  return SCAR_META[k] || {
    icon: "☈",
    label: k.replaceAll("_", " ") || "World Scar",
    effect: "Permanent Regional Scar",
    cls: "scar-aquifer",
  };
}

function formatEntryProvenance(prov) {
  if (!prov) return "authored";
  if (typeof prov === "string") return prov.replaceAll("_", " ");
  const k = String(prov.kind || "authored").toLowerCase();
  if (k === "received_from" && prov.id != null) return `received from ${actorShortName(prov.id)}`;
  if (k === "stolen_from" && prov.id != null) return `stolen from site e${prov.id}`;
  return k.replaceAll("_", " ");
}

function provenanceActionClass(action) {
  const a = String(action || "").toLowerCase();
  if (a.includes("stolen") || a.includes("burn") || a.includes("scorch") || a.includes("loot") || a.includes("captur") || a.includes("damag") || a.includes("fail")) {
    return "prov-crit";
  }
  if (a.includes("recop") || a.includes("repair") || a.includes("built") || a.includes("found")) {
    return "prov-ok";
  }
  if (a.includes("excavat") || a.includes("ruin") || a.includes("seal")) {
    return "prov-ruin";
  }
  return "prov-info";
}

function renderProvenanceRowsHtml(events, fallbackText = "") {
  const list = Array.isArray(events) ? events : [];
  if (!list.length) {
    return fallbackText ? `<div class="prov-empty">${esc(fallbackText)}</div>` : "";
  }
  return list.map((ev) => {
    const actCls = provenanceActionClass(ev.action);
    const actorTag = ev.actor != null
      ? `<span class="prov-actor" style="color:${actorColor(ev.actor)}">${esc(actorShortName(ev.actor))}</span>`
      : "";
    return `
      <div class="prov-row ${actCls}">
        <span class="prov-tick">t${ev.tick ?? "?"}</span>
        <span class="prov-sep">·</span>
        <span class="prov-action">${esc(String(ev.action || "recorded"))}</span>
        ${actorTag}
        ${ev.detail ? `<span class="prov-detail">${esc(ev.detail)}</span>` : ""}
      </div>`;
  }).join("");
}

function renderBlurredProseHtml(text) {
  const escaped = esc(text || "");
  return escaped.replaceAll(
    "[...blurred...]",
    `<span class="blurred-gap" data-tip="Clarity">[…blurred…]</span>`
  );
}

function buildPixelScrollSvg(entry, tier, isScorched) {
  const kind = String(entry?.kind || "").toLowerCase();
  const isChip = kind === "codex_chip";
  const isTablet = kind === "ruin_fragment";

  if (isChip) {
    // Crisp 24×28 glowing brass-and-cyan Silicon/Clay Data-Chip Cartridge
    return `
      <svg class="scroll-pixel-svg chip-pixel-svg" viewBox="0 0 24 28" width="28" height="32" shape-rendering="crispEdges">
        <rect x="2" y="2" width="20" height="24" fill="#4ce8dc" fill-opacity="0.16"/>
        <!-- Outer obsidian housing -->
        <rect x="4" y="3" width="16" height="20" fill="#101518"/>
        <rect x="6" y="2" width="12" height="2" fill="#101518"/>
        <!-- Notched brass cartridge frame -->
        <rect x="5" y="4" width="14" height="18" fill="#9c732e"/>
        <rect x="5" y="4" width="14" height="2" fill="#f0c451"/>
        <rect x="5" y="4" width="2" height="18" fill="#d9a542"/>
        <rect x="17" y="5" width="2" height="17" fill="#6b4b1a"/>
        <!-- Corner notch & brass mounting rivets -->
        <rect x="17" y="4" width="2" height="2" fill="#101518"/>
        <rect x="6" y="5" width="1" height="1" fill="#fff3b8"/>
        <rect x="6" y="20" width="1" height="1" fill="#fff3b8"/>
        <rect x="16" y="20" width="1" height="1" fill="#f0c451"/>
        <!-- Inner obsidian-silicon die window -->
        <rect x="7" y="7" width="10" height="12" fill="#0d1c22"/>
        <rect x="8" y="8" width="8" height="10" fill="#132b34"/>
        <!-- Glowing cyan SiltLang circuit traces & core -->
        <rect x="9" y="9" width="6" height="1" fill="#6bf7ec"/>
        <rect x="9" y="9" width="1" height="4" fill="#46cfc4"/>
        <rect x="14" y="9" width="1" height="6" fill="#46cfc4"/>
        <rect x="10" y="12" width="4" height="3" fill="#5ef2e8"/>
        <rect x="11" y="13" width="2" height="1" fill="#e6fffd"/>
        <rect x="9" y="16" width="5" height="1" fill="#f0c451"/>
        <rect x="15" y="16" width="1" height="1" fill="#6bf7ec"/>
        <!-- Gold edge connector contact pins at bottom -->
        <rect x="6" y="22" width="12" height="4" fill="#101518"/>
        <rect x="7" y="23" width="2" height="2" fill="#f0c451"/>
        <rect x="10" y="23" width="2" height="2" fill="#ffe484"/>
        <rect x="13" y="23" width="2" height="2" fill="#f0c451"/>
        <rect x="16" y="23" width="1" height="2" fill="#d9a542"/>
        ${isScorched ? `<rect x="5" y="19" width="5" height="3" fill="#140f0c" fill-opacity="0.55"/>` : ""}
      </svg>`;
  }

  const pal = tier === "gold"
    ? { body: "#f2dfaa", hi: "#fff6d6", sh: "#c7a35a", rod: "#8f5b28", rodHi: "#cf9348", seal: "#e0463f", sealHi: "#ff9b8a", ink: "#6e4e24", glow: "#f0c451" }
    : tier === "frayed"
    ? { body: "#cfb87c", hi: "#e6d29a", sh: "#967e49", rod: "#6e4a24", rodHi: "#996b38", seal: "#a84434", sealHi: "#d4765d", ink: "#614e2e", glow: "#c9963e" }
    : { body: "#6b635a", hi: "#877d72", sh: "#423c36", rod: "#382f28", rodHi: "#52463c", seal: "#5c2f2c", sealHi: "#804944", ink: "#2b2723", glow: "#5e564e" };

  if (isTablet) {
    // Crisp 24×28 pixel cuneiform clay tablet
    return `
      <svg class="scroll-pixel-svg" viewBox="0 0 24 28" width="28" height="32" shape-rendering="crispEdges">
        ${tier === "gold" ? `<rect x="2" y="2" width="20" height="24" fill="${pal.glow}" fill-opacity="0.16"/>` : ""}
        <rect x="4" y="3" width="16" height="22" fill="#17120e"/>
        <rect x="5" y="4" width="14" height="20" fill="${pal.body}"/>
        <rect x="5" y="4" width="14" height="2" fill="${pal.hi}"/>
        <rect x="5" y="4" width="2" height="20" fill="${pal.hi}"/>
        <rect x="17" y="5" width="2" height="19" fill="${pal.sh}"/>
        <rect x="5" y="22" width="14" height="2" fill="${pal.sh}"/>
        <rect x="8" y="8" width="7" height="1" fill="${pal.ink}"/>
        <rect x="8" y="10" width="5" height="1" fill="${pal.ink}"/>
        <rect x="14" y="10" width="2" height="1" fill="${pal.ink}"/>
        <rect x="8" y="13" width="8" height="1" fill="${pal.ink}"/>
        <rect x="8" y="15" width="4" height="1" fill="${pal.ink}"/>
        <rect x="8" y="18" width="6" height="1" fill="${pal.ink}"/>
        ${tier === "ash" ? `<rect x="13" y="4" width="2" height="4" fill="#17120e"/><rect x="15" y="8" width="2" height="3" fill="#17120e"/><rect x="6" y="19" width="3" height="2" fill="#2b2621"/>` : ""}
        ${tier === "frayed" ? `<rect x="17" y="12" width="2" height="3" fill="#17120e"/>` : ""}
        ${isScorched ? `<rect x="5" y="20" width="6" height="4" fill="#140f0c" fill-opacity="0.65"/>` : ""}
      </svg>`;
  }

  // Crisp 24×28 pixel rolled parchment scroll with dowels & wax seal
  return `
    <svg class="scroll-pixel-svg" viewBox="0 0 24 28" width="28" height="32" shape-rendering="crispEdges">
      ${tier === "gold" ? `<rect x="2" y="3" width="20" height="22" fill="${pal.glow}" fill-opacity="0.16"/>` : ""}
      <!-- Top & bottom wooden scroll dowels -->
      <rect x="3" y="3" width="18" height="4" fill="#17120e"/>
      <rect x="4" y="4" width="16" height="2" fill="${pal.rod}"/>
      <rect x="4" y="4" width="16" height="1" fill="${pal.rodHi}"/>
      <rect x="3" y="21" width="18" height="4" fill="#17120e"/>
      <rect x="4" y="22" width="16" height="2" fill="${pal.rod}"/>
      <rect x="4" y="22" width="16" height="1" fill="${pal.rodHi}"/>
      <!-- Parchment body -->
      <rect x="5" y="6" width="14" height="16" fill="#17120e"/>
      <rect x="6" y="7" width="12" height="14" fill="${pal.body}"/>
      <rect x="6" y="7" width="2" height="14" fill="${pal.hi}"/>
      <rect x="16" y="7" width="2" height="14" fill="${pal.sh}"/>
      <!-- Inscribed lines -->
      <rect x="9" y="9" width="6" height="1" fill="${pal.ink}"/>
      <rect x="9" y="11" width="5" height="1" fill="${pal.ink}"/>
      <rect x="9" y="17" width="6" height="1" fill="${pal.ink}"/>
      <!-- Ribbon & wax seal -->
      <rect x="6" y="13" width="12" height="2" fill="${pal.sh}"/>
      <rect x="10" y="12" width="4" height="4" fill="#1c0d0c"/>
      <rect x="11" y="13" width="2" height="2" fill="${pal.seal}"/>
      <rect x="11" y="13" width="1" height="1" fill="${pal.sealHi}"/>
      ${tier === "frayed" ? `<rect x="16" y="9" width="2" height="2" fill="#17120e"/><rect x="6" y="18" width="2" height="2" fill="#17120e"/>` : ""}
      ${tier === "ash" ? `<rect x="6" y="7" width="4" height="3" fill="#17120e"/><rect x="14" y="16" width="4" height="5" fill="#17120e"/><rect x="10" y="10" width="2" height="2" fill="#2e2925"/>` : ""}
      ${isScorched ? `<rect x="13" y="17" width="5" height="4" fill="#140e0b" fill-opacity="0.7"/>` : ""}
    </svg>`;
}

function buildEmptySlotSvg(isScorched) {
  return `
    <svg class="scroll-pixel-svg" viewBox="0 0 24 28" width="28" height="32" shape-rendering="crispEdges">
      <rect x="4" y="4" width="16" height="20" fill="#0d0a08"/>
      <rect x="5" y="5" width="14" height="18" fill="${isScorched ? "#14100e" : "#120e0b"}"/>
      <rect x="5" y="21" width="14" height="2" fill="#261d14"/>
      ${isScorched ? `<rect x="7" y="17" width="4" height="2" fill="#2e2420"/><rect x="12" y="19" width="5" height="2" fill="#241c18"/><rect x="10" y="18" width="1" height="1" fill="#c94f30"/>` : `<rect x="9" y="13" width="6" height="1" fill="#241d15"/>`}
    </svg>`;
}

// === API Helpers ===
async function apiGet(path) {
  const headers = {};
  if (state.token) {
    headers.Authorization = `Bearer ${state.token}`;
  }
  const res = await fetch(path, { headers });
  if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
  return res.json();
}

async function apiPost(path, body) {
  const headers = { "Content-Type": "application/json" };
  if (state.token) {
    headers.Authorization = `Bearer ${state.token}`;
  }
  const res = await fetch(path, {
    method: "POST",
    headers,
    body: JSON.stringify(body),
  });
  if (!res.ok) throw new Error(`${res.status} ${await res.text()}`);
  return res.json();
}

function applyAccessMode(mode) {
  const norm = mode === "spectator" ? "spectator" : "gm";
  state.accessMode = norm;
  const isSpec = norm === "spectator";
  document.body.classList.toggle("observatory-mode", isSpec);
  const pill = $("observatory-pill");
  const unlock = $("btn-gm-unlock");
  if (pill) pill.classList.toggle("hidden", !isSpec);
  if (unlock) unlock.classList.toggle("hidden", !isSpec);
  if (isSpec) {
    if (state.gmArmedTool) setGmArmedTool(null);
    if (state.activeTab === "gm") switchTab("story");
  }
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
  if (regionId == null) return null;
  try {
    return await apiGet(buildSiteQuery(regionId));
  } catch (err) {
    $("df-hover").textContent = `site zoom error: ${err.message}`;
    return null;
  }
}

async function fetchTownDetail(regionId) {
  if (regionId == null) return null;
  try {
    const qs = state.replayTick != null
      ? `?region=e${regionId}&tick=${state.replayTick}`
      : `?region=e${regionId}`;
    const data = await apiGet(`/v1/spectator/town${qs}`);
    if (state.zoomedRegionId === regionId || (state.view === "world" && state.selectedRegionId === regionId)) {
      state.townDetail = data;
      isoViewport?.setTownDetail(data);
    }
    return data;
  } catch {
    return null;
  }
}

async function fetchWorldOverview(force = false) {
  const now = performance.now();
  const currentTick = Number(state.world?.tick ?? -1);
  if (state.worldOverviewInFlight) return state.worldOverview;
  if (
    !force &&
    state.worldOverview &&
    currentTick >= 0 &&
    currentTick === state.worldOverviewLastTick &&
    now - state.worldOverviewLastFetchMs < 4000
  ) {
    return state.worldOverview;
  }
  if (!force && state.worldOverview && now - state.worldOverviewLastFetchMs < 2400) {
    return state.worldOverview;
  }
  state.worldOverviewInFlight = true;
  try {
    const qs = state.replayTick != null ? `?tick=${state.replayTick}` : "";
    const ov = await apiGet(`/v1/spectator/worldmap/overview${qs}`);
    if (ov && typeof ov === "object") {
      state.worldOverview = ov;
      state.worldOverviewLastFetchMs = performance.now();
      state.worldOverviewLastTick = Number(ov.tick ?? currentTick);
      worldViewport?.setOverview(ov, state.world);
      if (state.activeTab === "war") renderWarTab();
    }
    return ov;
  } catch {
    return state.worldOverview;
  } finally {
    state.worldOverviewInFlight = false;
  }
}

async function fetchTechOverview(force = false) {
  const now = performance.now();
  const currentTick = Number(state.world?.tick ?? -1);
  if (state.techInFlight) return state.techOverview;
  if (
    !force &&
    state.techOverview &&
    currentTick >= 0 &&
    currentTick === state.techLastTick &&
    now - state.techLastFetchMs < 4000
  ) {
    return state.techOverview;
  }
  if (!force && state.techOverview && now - state.techLastFetchMs < 2400) {
    return state.techOverview;
  }
  state.techInFlight = true;
  try {
    const headers = {};
    if (state.token) {
      headers.Authorization = `Bearer ${state.token}`;
    }
    const qs = state.replayTick != null ? `?tick=${state.replayTick}` : "";
    const res = await fetch(`/v1/spectator/tech${qs}`, { headers });
    if (res.status === 404 || !res.ok) {
      return state.techOverview;
    }
    const data = await res.json();
    if (data && typeof data === "object") {
      state.techOverview = data;
      state.techLastFetchMs = performance.now();
      state.techLastTick = Number(data.tick ?? currentTick);
      renderTechTab();
    }
    return data;
  } catch {
    return state.techOverview;
  } finally {
    state.techInFlight = false;
  }
}

async function fetchConflictOverview(force = false) {
  const now = performance.now();
  const currentTick = Number(state.world?.tick ?? -1);
  if (state.conflictInFlight) return state.conflictOverview;
  if (
    !force &&
    state.conflictOverview &&
    currentTick >= 0 &&
    currentTick === state.conflictLastTick &&
    now - state.conflictLastFetchMs < 4000
  ) {
    return state.conflictOverview;
  }
  if (!force && state.conflictOverview && now - state.conflictLastFetchMs < 2400) {
    return state.conflictOverview;
  }
  state.conflictInFlight = true;
  try {
    const headers = {};
    if (state.token) {
      headers.Authorization = `Bearer ${state.token}`;
    }
    const qs = state.replayTick != null ? `?tick=${state.replayTick}` : "";
    const res = await fetch(`/v1/spectator/conflict${qs}`, { headers });
    if (res.status === 404 || !res.ok) {
      return state.conflictOverview;
    }
    const data = await res.json();
    if (data && typeof data === "object") {
      state.conflictOverview = data;
      state.conflictLastFetchMs = performance.now();
      state.conflictLastTick = Number(data.tick ?? currentTick);
      worldViewport?.setConflictData?.(data);
      renderWarTab();
    }
    return data;
  } catch {
    return state.conflictOverview;
  } finally {
    state.conflictInFlight = false;
  }
}

async function fetchEconomyOverview(force = false) {
  const now = performance.now();
  const currentTick = Number(state.world?.tick ?? -1);
  if (state.economyInFlight) return state.economyOverview;
  if (
    !force &&
    state.economyOverview &&
    currentTick >= 0 &&
    currentTick === state.economyLastTick &&
    now - state.economyLastFetchMs < 4000
  ) {
    return state.economyOverview;
  }
  if (!force && state.economyOverview && now - state.economyLastFetchMs < 2400) {
    return state.economyOverview;
  }
  state.economyInFlight = true;
  try {
    const headers = {};
    if (state.token) {
      headers.Authorization = `Bearer ${state.token}`;
    }
    const qs = state.replayTick != null ? `?tick=${state.replayTick}` : "";
    const res = await fetch(`/v1/spectator/economy${qs}`, { headers });
    if (res.status === 404 || !res.ok) {
      return state.economyOverview;
    }
    const data = await res.json();
    if (data && typeof data === "object") {
      state.economyOverview = data;
      state.economyLastFetchMs = performance.now();
      state.economyLastTick = Number(data.tick ?? currentTick);
      worldViewport?.setEconomyData?.(data);
      renderMintTab();
    }
    return data;
  } catch {
    return state.economyOverview;
  } finally {
    state.economyInFlight = false;
  }
}

async function fetchWorkplaceDetail(workplaceId) {
  const wid = Number(workplaceId);
  if (!Number.isFinite(wid)) return null;
  try {
    const detail = await apiGet(`/v1/spectator/workplace?id=${wid}`);
    if (detail && typeof detail === "object") {
      if (state.selectedWorkplaceId === wid) {
        state.workplaceDetail = detail;
        state.workplaceError = null;
      }
      return detail;
    }
    return null;
  } catch (err) {
    if (state.selectedWorkplaceId === wid) {
      state.workplaceError = err?.message || "Workplace telemetry unavailable";
    }
    return null;
  }
}

async function selectWorkplace(workplaceOrId, { fly = false, zoom = null, fallbackPreview = null } = {}) {
  const isObj = workplaceOrId && typeof workplaceOrId === "object";
  const wid = Number(isObj ? workplaceOrId.id : workplaceOrId);
  if (!Number.isFinite(wid)) return;

  const knownFromChunks = (worldViewport?.chunkWorkplaces || []).find((w) => w && w.id === wid) || null;
  const seed = isObj ? workplaceOrId : knownFromChunks || fallbackPreview || null;

  state.selectedWorkplaceId = wid;
  state.selectedPersonId = null;
  state.selectedCourierId = null;
  state.selectedDistrictHotspot = null;
  state.worldFeatureCard = null;
  renderWorldHoverCard(null);

  if (seed?.region_id != null) {
    state.selectedRegionId = seed.region_id;
  }
  if (!state.workplaceDetail || state.workplaceDetail.id !== wid) {
    state.workplaceDetail = seed ? { ...seed } : null;
  }
  state.workplaceLoading = true;
  state.workplaceError = null;

  worldViewport?.setSelectedWorkplace(wid);
  worldViewport?.setSelectedPerson(null);
  isoViewport?.setSelectedPerson(null);
  if (state.selectedRegionId != null) {
    worldViewport?.setSelectedRegion(state.selectedRegionId);
  }

  switchTab("inspect");
  renderInspectTab();
  const insp = $("tab-inspect");
  if (insp) insp.scrollTop = 0;

  if (fly && seed && seed.x != null && seed.y != null) {
    if (state.view !== "world") {
      state.view = "world";
      updateChips();
      updateZoomBreadcrumb();
      renderStage();
    }
    const vp = ensureWorldViewport();
    if (vp) {
      vp.resize();
      vp.flyTo(seed.x, seed.y, zoom ?? Math.max(1.75, vp.cam.zoom), seed.name || seed.kind_label || "");
    }
  }

  const detail = await fetchWorkplaceDetail(wid);
  if (state.selectedWorkplaceId !== wid) return;
  state.workplaceLoading = false;
  if (detail) {
    state.workplaceDetail = detail;
    if (detail.region_id != null) {
      state.selectedRegionId = detail.region_id;
      worldViewport?.setSelectedRegion(detail.region_id);
    }
    if (fly && (!seed || seed.x == null || seed.y == null) && detail.x != null && detail.y != null) {
      if (state.view !== "world") {
        state.view = "world";
        updateChips();
        updateZoomBreadcrumb();
        renderStage();
      }
      const vp = ensureWorldViewport();
      if (vp) {
        vp.resize();
        vp.flyTo(detail.x, detail.y, zoom ?? Math.max(1.75, vp.cam.zoom), detail.name || detail.kind_label || "");
      }
    }
  }
  renderInspectTab();
}

async function selectWorldCitizen(regionId, personId) {
  const pid = Number(personId);
  if (!Number.isFinite(pid)) return;
  const rid = regionId ?? state.selectedRegionId ?? state.world?.regions?.[0]?.id ?? null;
  if (rid != null) {
    state.selectedRegionId = rid;
  }
  state.selectedPersonId = pid;
  state.selectedWorkplaceId = null;
  state.workplaceDetail = null;
  state.selectedCourierId = null;
  state.selectedDistrictHotspot = null;
  worldViewport?.setSelectedRegion(rid);
  worldViewport?.setSelectedPerson(pid);
  worldViewport?.setSelectedWorkplace(null);
  switchTab("inspect");
  renderInspectTab();
  const insp0 = $("tab-inspect");
  if (insp0) insp0.scrollTop = 0;

  if (rid != null) {
    let town = state.townDetail && state.townDetail.region_id === rid ? state.townDetail : null;
    if (!town || !(town.people || []).some((p) => p && p.id === pid)) {
      town = await fetchTownDetail(rid);
    }
    if (state.selectedPersonId === pid) {
      renderInspectTab();
      const insp = $("tab-inspect");
      if (insp) insp.scrollTop = 0;
    }
  }
}

async function flyToWorld(x, y, zoom = 1.35, label = "", regionId = null, personId = null, workplaceId = null) {
  if (state.view !== "world") {
    state.view = "world";
    updateChips();
    updateZoomBreadcrumb();
  }
  const vp = ensureWorldViewport();
  renderStage();
  if (!state.worldOverview) {
    fetchWorldOverview(true);
  }

  const targetZoom =
    zoom != null && Number.isFinite(Number(zoom))
      ? Number(zoom)
      : personId != null
      ? 2.15
      : workplaceId != null
      ? 1.75
      : regionId != null
      ? 1.05
      : 1.35;

  if (vp) {
    vp.resize();
    vp.flyTo(x, y, targetZoom, label || "");
  }

  if (workplaceId != null) {
    await selectWorkplace(workplaceId, {
      fly: false,
      fallbackPreview: {
        id: Number(workplaceId),
        name: label || `Workplace #${workplaceId}`,
        x,
        y,
        region_id: regionId ?? null,
      },
    });
  } else if (personId != null) {
    await selectWorldCitizen(regionId, personId);
  } else if (regionId != null) {
    state.selectedRegionId = regionId;
    state.selectedPersonId = null;
    state.selectedWorkplaceId = null;
    state.workplaceDetail = null;
    state.selectedCourierId = null;
    vp?.setSelectedRegion(regionId);
    vp?.setSelectedPerson(null);
    vp?.setSelectedWorkplace(null);
    switchTab("inspect");
    renderInspectTab();
  }
}

function selectCitizenById(personId) {
  if (personId == null) return;
  state.selectedPersonId = personId;
  state.selectedWorkplaceId = null;
  state.workplaceDetail = null;
  state.selectedCourierId = null;
  state.selectedDistrictHotspot = null;
  isoViewport?.setSelectedPerson(personId);
  worldViewport?.setSelectedPerson(personId);
  worldViewport?.setSelectedWorkplace(null);
  switchTab("inspect");
  renderInspectTab();
  const insp = $("tab-inspect");
  if (insp) insp.scrollTop = 0;
}

async function visitCitizen(regionId, personId) {
  const rid = regionId ?? state.zoomedRegionId ?? state.selectedRegionId ?? state.world?.regions?.[0]?.id;
  const pid = Number(personId);
  if (rid == null || !Number.isFinite(pid)) return;
  if (state.view !== "iso") {
    state.view = "iso";
    updateChips();
  }
  if (state.zoomedRegionId !== rid) {
    await enterSiteZoom(rid);
  }
  let town = state.townDetail && state.townDetail.region_id === rid ? state.townDetail : null;
  if (!town) {
    town = await fetchTownDetail(rid);
  }
  let people = Array.isArray(town?.people) ? town.people : [];
  if (!people.some((p) => p && p.id === pid)) {
    const fresh = await fetchTownDetail(rid);
    people = Array.isArray(fresh?.people) ? fresh.people : [];
  }
  if (people.some((p) => p && p.id === pid)) {
    selectCitizenById(pid);
  } else {
    showGmToast(`Citizen #${pid} is no longer walking in ${regionName(rid)}.`, false);
  }
}

async function meetCitizenInRegion(regionId) {
  const rid = regionId ?? state.zoomedRegionId ?? state.selectedRegionId ?? state.world?.regions?.[0]?.id;
  if (rid == null) return;
  if (state.view !== "iso") {
    state.view = "iso";
    updateChips();
  }
  if (state.zoomedRegionId !== rid) {
    await enterSiteZoom(rid);
  }
  let town = state.townDetail && state.townDetail.region_id === rid ? state.townDetail : null;
  if (!town) {
    town = await fetchTownDetail(rid);
  }
  const people = Array.isArray(town?.people) ? town.people : [];
  if (!people.length) {
    showGmToast("No living citizens loaded for this district yet.", false);
    return;
  }

  // Prioritize interesting active citizens: Sick, Healers, Builders, Haulers, Farmers
  const scorePerson = (p) => {
    let s = 0;
    const st = String(p.fsm_state || "").toLowerCase();
    const role = String(p.role || "").toLowerCase();
    if (String(p.infection_stage || "").toLowerCase() === "symptomatic" || st.includes("sick")) s += 50;
    if (st === "healing_neighbor" || role.includes("heal")) s += 45;
    if (st === "building_tile" || role.includes("build") || role.includes("stone")) s += 38;
    if (st === "hauling_goods" || (p.carrying && String(p.carrying).toLowerCase() !== "none")) s += 26;
    if (role.includes("farm")) s += 18;
    if ((p.journal || []).length > 0) s += 12;
    if ((p.ties || []).length > 0) s += 10;
    return s;
  };
  const ranked = people.slice().sort((a, b) => scorePerson(b) - scorePerson(a) || a.id - b.id);
  const pool = ranked.slice(0, Math.min(12, ranked.length));
  const chosen = pool[state.meetCitizenIdx % pool.length];
  state.meetCitizenIdx++;
  if (chosen) {
    selectCitizenById(chosen.id);
  }
}

async function enterSiteZoom(regionId) {
  if (regionId == null) return;
  const changedRegion = state.zoomedRegionId !== regionId;
  state.selectedRegionId = regionId;
  state.selectedCourierId = null;
  state.zoomedRegionId = regionId;
  if (changedRegion) {
    state.selectedPersonId = null;
    state.townDetail = null;
    isoViewport?.setSelectedPerson(null);
    isoViewport?.setTownDetail(null);
  }
  if (state.view === "iso") {
    ensureIsoViewport();
    syncIsoState();
    isoViewport.setMode("district", regionId);
    updateChips();
    updateZoomBreadcrumb();
    renderStage();
    renderInspectTab();
    await fetchTownDetail(regionId);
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
  state.townDetail = null;
  state.selectedPersonId = null;
  state.isoBioOverlay = false;
  state.selectedDistrictHotspot = null;
  if (isoViewport) {
    isoViewport.setSelectedPerson(null);
    isoViewport.setTownDetail(null);
    if (isoViewport.mode !== "world") {
      isoViewport.setMode("world", null);
    }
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
  if (state.selectedRegionId !== regionId) {
    state.selectedDistrictHotspot = null;
  }
  state.selectedRegionId = regionId;
  state.selectedCourierId = null;
  state.selectedWorkplaceId = null;
  state.workplaceDetail = null;
  worldViewport?.setSelectedWorkplace(null);
  if (openInspect) switchTab("inspect");
  if (zoom || state.zoomedRegionId != null) {
    enterSiteZoom(regionId);
  } else {
    renderStage();
    if (state.view === "world" && worldViewport) {
      worldViewport.setSelectedRegion(regionId);
      const st = (state.worldOverview?.settlements || []).find((s) => s.region_id === regionId);
      if (st && st.x != null && st.y != null) {
        worldViewport.flyTo(st.x, st.y, Math.max(1.05, worldViewport.cam.zoom), st.name || regionName(regionId));
      }
    } else if (state.view === "iso" && isoViewport) {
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
  const isoBio = $("btn-iso-bio");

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
    if (isoBio) isoBio.classList.remove("hidden");
    isoBar.classList.add("district-mode");
    isoBar.classList.toggle("strata-mode", state.isoUnderground);
    isoBar.classList.toggle("bio-mode", state.isoBioOverlay && !state.isoUnderground);
    isoHint.textContent = state.isoUnderground
      ? "16×16 UNDERGROUND STRATA · [U] Surface · [B] Bio Cells · [Esc] Basin"
      : state.isoBioOverlay
      ? "32×32 CELLULAR BIOSPHERE · Click citizens · [B] Hide Bio · [U] Strata · [Esc] Basin"
      : "16×16 LIVING TOWN · Click citizens · [B] Bio Cells · [U] Strata · [Esc] Basin";
  } else {
    bar.classList.add("hidden");
    zBtn.classList.remove("active");
    zBtn.textContent = "[⌖ ZOOM]";

    isoSep.classList.add("hidden");
    isoReg.classList.add("hidden");
    isoBack.classList.add("hidden");
    if (isoBio) isoBio.classList.add("hidden");
    isoBar.classList.remove("district-mode", "bio-mode");
    isoBar.classList.toggle("strata-mode", state.isoUnderground);
    isoHint.textContent = state.isoUnderground
      ? "BASIN UNDERGROUND STRATA · [U] Surface · Dbl-click 16×16 strata · [R] reset"
      : "Drag pan · Scroll zoom · [U] Underground · Dbl-click 16×16 living town · [R] reset";
  }

  if (isoBio) {
    isoBio.classList.toggle("bio-on", state.isoBioOverlay && !state.isoUnderground);
    isoBio.textContent = state.isoBioOverlay && !state.isoUnderground ? "[B: BIO ON]" : "[B: BIO CELLS]";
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
    const isActive = b.id === `tab-${name}`;
    b.classList.toggle("active", isActive);
    if (b.classList.contains("tab-panel")) {
      b.hidden = !isActive;
    }
  }
  if (name === "tech") {
    if (!state.techOverview) {
      fetchTechOverview(true);
    }
    renderTechTab();
  } else if (name === "war") {
    if (!state.conflictOverview) {
      fetchConflictOverview(true);
    }
    if (!state.worldOverview) {
      fetchWorldOverview(true);
    }
    renderWarTab();
  } else if (name === "mint") {
    if (!state.economyOverview) {
      fetchEconomyOverview(true);
    }
    renderMintTab();
  }
}

function openTechTab() {
  switchTab("tech");
  const el = $("tab-tech");
  if (el) el.scrollTop = 0;
}

function openWarTab() {
  switchTab("war");
  const el = $("tab-war");
  if (el) el.scrollTop = 0;
}

function openMintTab() {
  switchTab("mint");
  const el = $("tab-mint");
  if (el) el.scrollTop = 0;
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

// === Floating Map Callouts & Cinema Follow Mode ===
const CALLOUT_EVENT_MAP = {
  townfestivalheld: { tag: "🎉 FESTIVAL!", color: "#ffd859" },
  town_festival_held: { tag: "🎉 FESTIVAL!", color: "#ffd859" },
  outbreakdeclared: { tag: "☣ OUTBREAK!", color: "#ff4b5c" },
  outbreak_declared: { tag: "☣ OUTBREAK!", color: "#ff4b5c" },
  pathogenemerged: { tag: "☣ NEW STRAIN!", color: "#d96be8" },
  pathogen_emerged: { tag: "☣ NEW STRAIN!", color: "#d96be8" },
  couplaunched: { tag: "✦ COUP!", color: "#ff4540" },
  coup_launched: { tag: "✦ COUP!", color: "#ff4540" },
  worldscarformed: { tag: "☈ WORLD SCAR!", color: "#ff6e48" },
  world_scar_formed: { tag: "☈ WORLD SCAR!", color: "#ff6e48" },
  buildingcompleted: { tag: "⚒ BUILT!", color: "#7ee081" },
  building_completed: { tag: "⚒ BUILT!", color: "#7ee081" },
  courierdelivered: { tag: "✉ DISPATCH", color: "#6be8de" },
  courier_delivered: { tag: "✉ DISPATCH", color: "#6be8de" },
  archiveburned: { tag: "🔥 ARCHIVE BURNED!", color: "#ff5a36" },
  archive_burned: { tag: "🔥 ARCHIVE BURNED!", color: "#ff5a36" },
};

function emitCalloutsForEvents(events, primeOnly = false) {
  if (!Array.isArray(events) || !events.length) return;
  for (const ev of events) {
    if (!ev) continue;
    const rawKind = String(ev.kind || "").trim();
    const normKind = rawKind.toLowerCase();
    const spec = CALLOUT_EVENT_MAP[normKind] || CALLOUT_EVENT_MAP[normKind.replaceAll("_", "")];
    if (!spec) continue;
    const key = ev.id != null ? `id:${ev.id}` : `${ev.tick ?? "?"}|${normKind}|${ev.primary_entity ?? ""}`;
    if (state.seenCalloutKeys.has(key)) continue;
    state.seenCalloutKeys.add(key);
    if (state.seenCalloutKeys.size > 400) {
      const first = state.seenCalloutKeys.values().next().value;
      state.seenCalloutKeys.delete(first);
    }
    if (primeOnly) continue;
    const rid = extractRegionIdFromEvent(ev);
    if (rid != null && isoViewport) {
      isoViewport.pushCallout(rid, spec.tag, spec.color);
    }
  }
}

function panCinemaToDrama() {
  if (!state.world) return;
  const candidates = [];
  const latestDisp = state.dispatches?.[0];
  if (latestDisp?.spotlight_region != null && regionById(latestDisp.spotlight_region)) {
    candidates.push(latestDisp.spotlight_region);
  }
  const evs = getMergedEvents()
    .slice()
    .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0));
  for (const ev of evs) {
    const k = String(ev.kind || "").toLowerCase().replaceAll("_", "");
    if (CALLOUT_EVENT_MAP[k] || ev.chronicle_tier === "historic") {
      const rid = extractRegionIdFromEvent(ev);
      if (rid != null && !candidates.includes(rid)) candidates.push(rid);
    }
    if (candidates.length >= 6) break;
  }
  for (const c of state.world.crises || []) {
    if (c.region_id != null && regionById(c.region_id) && !candidates.includes(c.region_id)) {
      candidates.push(c.region_id);
    }
  }
  for (const r of state.world.regions || []) {
    if ((r.living_summary?.sick_count || 0) > 0 && !candidates.includes(r.id)) {
      candidates.push(r.id);
    }
  }
  if (!candidates.length) {
    for (const r of state.world.regions || []) candidates.push(r.id);
  }
  if (!candidates.length) return;

  const rid = candidates[state.cinemaCursor % candidates.length];
  state.cinemaCursor++;

  if (state.view !== "iso") {
    state.view = "iso";
    updateChips();
  }
  if (state.zoomedRegionId != null) {
    exitSiteZoom();
  }
  state.selectedRegionId = rid;
  renderStage();
  isoViewport?.centerOnRegion(rid);
  renderInspectTab();
}

function toggleCinemaFollow(force) {
  const next = typeof force === "boolean" ? force : !state.cinemaFollow;
  state.cinemaFollow = next;
  const btn = $("btn-cinema-follow");
  if (btn) {
    btn.classList.toggle("active", state.cinemaFollow);
    btn.textContent = state.cinemaFollow ? "[🎬 FOLLOWING]" : "[🎬 FOLLOW]";
  }
  if (state.cinemaTimer) {
    clearInterval(state.cinemaTimer);
    state.cinemaTimer = null;
  }
  if (state.cinemaFollow) {
    panCinemaToDrama();
    state.cinemaTimer = setInterval(() => {
      if (!state.cinemaFollow) return;
      panCinemaToDrama();
    }, 12000);
    showGmToast("🎬 Cinema Follow ON — panning to latest valley drama every 12s", false);
  }
}

// === Dismissible 1-Line Tab Reading Hints ===
function renderTabHintHtml(tabKey, text) {
  try {
    if (localStorage.getItem(`silt_hint_dismissed_${tabKey}`)) return "";
  } catch {}
  return `
    <div class="tab-read-hint" data-hint-box="${esc(tabKey)}">
      <span class="trh-text">ℹ ${esc(text)}</span>
      <button type="button" class="tbtn trh-close" data-dismiss-hint="${esc(tabKey)}" title="Dismiss hint">[×]</button>
    </div>`;
}

function bindDismissableHints(container) {
  if (!container) return;
  for (const btn of container.querySelectorAll("[data-dismiss-hint]")) {
    btn.onclick = (ev) => {
      ev.stopPropagation();
      const key = btn.dataset.dismissHint;
      try {
        localStorage.setItem(`silt_hint_dismissed_${key}`, "1");
      } catch {}
      const box = container.querySelector(`[data-hint-box="${key}"]`);
      if (box) box.remove();
    };
  }
}

// === Data Refresh & WebSocket ===
async function refreshAll() {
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
      const townQs = state.replayTick != null
        ? `?region=e${state.zoomedRegionId}&tick=${state.replayTick}`
        : `?region=e${state.zoomedRegionId}`;
      reqs.push(apiGet(`/v1/spectator/town${townQs}`).catch(() => null));
    }

    const results = await Promise.all(reqs);
    const [world, asciiMap, snaps, thoughts, couriersAll, chronicle] = results;

    state.world = world;
    registerWorldActors(world?.actors || []);
    state.asciiMap = asciiMap;
    if (state.zoomedRegionId != null) {
      state.asciiSite = results[6] || state.asciiSite;
      if (results[7]) {
        state.townDetail = results[7];
        isoViewport?.setTownDetail(results[7]);
      }
    }
    state.snapshotTicks = snaps.ticks || [];
    state.thoughts = Array.isArray(thoughts) ? thoughts : [];
    state.couriersAll = Array.isArray(couriersAll) ? couriersAll : [];
    state.chronicle = Array.isArray(chronicle) ? chronicle : [];

    // Apply Public Observatory vs GM access mode cleanly
    const detectedMode = world.access_mode || (state.token ? "gm" : "spectator");
    applyAccessMode(detectedMode);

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

    const firstConnect = !state.connected;
    if (firstConnect) {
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
    fetchWorldOverview(firstConnect || state.replayTick != null);
    fetchTechOverview(firstConnect || state.replayTick != null);
    fetchConflictOverview(firstConnect || state.replayTick != null);
    fetchEconomyOverview(firstConnect || state.replayTick != null);
    if (state.selectedWorkplaceId != null) {
      const wid = state.selectedWorkplaceId;
      fetchWorkplaceDetail(wid).then((d) => {
        if (d && state.selectedWorkplaceId === wid && state.activeTab === "inspect") {
          renderInspectTab();
        }
      });
    }
    renderDramaSpotlight();
    renderActiveTabs();

    // Prime historical events on initial load, then spawn live floating callouts on new events
    if (!state.calloutsPrimed) {
      emitCalloutsForEvents(world.recent_events || [], true);
      emitCalloutsForEvents(state.chronicle || [], true);
      state.calloutsPrimed = true;
    } else if (state.replayTick == null) {
      emitCalloutsForEvents(world.recent_events || [], false);
    }

    if (firstConnect) {
      if (!state.ws) connectWs();
      setTimeout(() => maybeAutoStartTour(), 350);
    }
  } catch (err) {
    state.connected = false;
    applyAccessMode("gm");
    $("auth-wrap").classList.add("open");
    $("world-meta").textContent = state.token ? `auth error: ${err.message}` : "enter GM token to connect";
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
  if (!state.token && state.accessMode !== "spectator") return;
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const qs = state.token ? `?token=${encodeURIComponent(state.token)}` : "";
  const ws = new WebSocket(`${proto}://${location.host}/v1/spectator/stream${qs}`);
  ws.onopen = () => setWsStatus(true);
  ws.onclose = () => {
    setWsStatus(false);
    setTimeout(() => {
      if (state.token || state.accessMode === "spectator") connectWs();
    }, 3000);
  };
  ws.onmessage = (ev) => {
    try {
      const msg = JSON.parse(ev.data);
      if (Array.isArray(msg.events) && state.replayTick == null) {
        emitCalloutsForEvents(msg.events, false);
      } else if (msg.event && state.replayTick == null) {
        emitCalloutsForEvents([msg.event], false);
      }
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
  const liveTick = state.world?.live_tick ?? state.world?.tick ?? 0;

  if (!ticks.length) {
    slider.min = "0";
    slider.max = "0";
    slider.value = "0";
    label.textContent = "LIVE";
    label.classList.remove("replay");
  } else {
    slider.min = "0";
    slider.max = String(ticks.length);
    if (state.replayTick == null) {
      slider.value = String(ticks.length);
      label.textContent = `LIVE · T${liveTick}`;
      label.classList.remove("replay");
    } else {
      const idx = ticks.indexOf(state.replayTick);
      slider.value = String(idx >= 0 ? idx : ticks.length - 1);
      label.textContent = `REPLAY @ T${state.replayTick}`;
      label.classList.add("replay");
    }
  }

  renderTimelineMilestones();
}

function milestoneKindClass(kind) {
  const k = String(kind || "").toLowerCase();
  if (k.includes("coup")) return "ms-coup";
  if (k.includes("exile") || k.includes("abdicat")) return "ms-fall";
  if (k.includes("scar")) return "ms-scar";
  if (k.includes("default") || k.includes("customs")) return "ms-econ";
  if (k.includes("mutin") || k.includes("defect")) return "ms-war";
  if (k.includes("schism") || k.includes("cult")) return "ms-creed";
  return "ms-coup";
}

function nearestSnapshotTick(targetTick) {
  const ticks = state.snapshotTicks || [];
  const liveTick = state.world?.live_tick ?? state.world?.tick ?? 0;
  if (!ticks.length) return null;
  let best = ticks[0];
  let bestDist = Math.abs(best - targetTick);
  for (const t of ticks) {
    const d = Math.abs(t - targetTick);
    if (d < bestDist) {
      best = t;
      bestDist = d;
    }
  }
  if (Math.abs(liveTick - targetTick) < bestDist) {
    return null; // closer to live head
  }
  return best;
}

function renderTimelineMilestones() {
  const container = $("timeline-milestones");
  if (!container) return;
  const milestones = state.world?.timeline_milestones || [];
  if (!milestones.length) {
    container.innerHTML = "";
    return;
  }

  const ticks = state.snapshotTicks || [];
  const liveTick = state.world?.live_tick ?? state.world?.tick ?? 0;
  const allTickNums = [
    ...ticks,
    liveTick,
    ...milestones.map((m) => Number(m.tick ?? 0)),
  ].filter((n) => Number.isFinite(n));
  const minTick = allTickNums.length ? Math.min(...allTickNums) : 0;
  const maxTick = Math.max(minTick + 1, liveTick, ...allTickNums);
  const span = Math.max(1, maxTick - minTick);

  // Stagger slight vertical offsets when two milestones share nearly identical positions
  let prevPct = -999;
  let stagger = 0;
  container.innerHTML = milestones.map((m, idx) => {
    const t = Number(m.tick ?? 0);
    const pct = Math.max(1.5, Math.min(98.5, ((t - minTick) / span) * 100));
    if (Math.abs(pct - prevPct) < 2.2) {
      stagger = (stagger + 1) % 2;
    } else {
      stagger = 0;
    }
    prevPct = pct;
    const cls = milestoneKindClass(m.kind);
    const isActive = state.replayTick != null && Math.abs(state.replayTick - t) <= 2;
    const icon = m.icon || "✦";
    const detail = `T${t} · ${m.label || String(m.kind || "milestone").replaceAll("_", " ")} (Click to jump)`;
    return `
      <button type="button"
        class="tl-notch ${cls} ${stagger ? "stagger" : ""} ${isActive ? "active" : ""}"
        style="left:${pct.toFixed(2)}%"
        data-ms-idx="${idx}"
        data-ms-tick="${t}"
        ${m.region_id != null ? `data-ms-region="${m.region_id}" data-region="${m.region_id}"` : ""}
        data-tip="era_timeline"
        data-tip-detail="${esc(detail)}">${esc(icon)}</button>`;
  }).join("");

  for (const btn of container.querySelectorAll(".tl-notch[data-ms-tick]")) {
    btn.onclick = (ev) => {
      ev.stopPropagation();
      const targetTick = Number(btn.dataset.msTick);
      const rid = btn.dataset.msRegion != null && btn.dataset.msRegion !== "" ? Number(btn.dataset.msRegion) : null;
      const snap = nearestSnapshotTick(targetTick);
      state.replayTick = snap;
      if (rid != null && regionById(rid)) {
        state.selectedRegionId = rid;
      }
      refreshAll().then(() => {
        if (rid != null && regionById(rid) && state.view === "iso" && state.zoomedRegionId == null && isoViewport) {
          isoViewport.centerOnRegion(rid);
        }
      });
    };
  }
}

// === LEFT RAIL: FACTIONS & MINDS + FREE POWERS ===
function isFreePowerActor(actor) {
  const k = String(actor?.actor_kind || "").toLowerCase();
  return k === "syndicate" || k === "mercenary" || k === "cult";
}

function freePowerMeta(actorKind) {
  const k = String(actorKind || "").toLowerCase();
  if (k === "syndicate") {
    return { emblem: "⚖", label: "Syndicate", cls: "fp-syndicate", tip: "syndicate", role: "governor" };
  }
  if (k === "mercenary") {
    return { emblem: "⚔", label: "Mercenary", cls: "fp-mercenary", tip: "mercenary", role: "general" };
  }
  return { emblem: "☽", label: "Cult", cls: "fp-cult", tip: "wandering_cult", role: "governor" };
}

function renderFactionRail() {
  const rail = $("faction-rail");
  const w = state.world;
  if (!w) return;

  const actors = (w.actors || [])
    .filter((a) => !isFreePowerActor(a))
    .slice()
    .sort((a, b) => {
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

  const activeActors = actors.filter((a) => a.active !== false);
  const onlineCount = activeActors.filter((a) => isRunnerConnected(a, getActorActivity(a))).length;
  const totalRunners = activeActors.length || actors.length;
  const countEl = $("factions-count");
  if (countEl) {
    countEl.textContent = `${onlineCount}/${totalRunners} ONLINE`;
    countEl.classList.toggle("all-online", totalRunners > 0 && onlineCount === totalRunners);
    countEl.classList.toggle("some-offline", totalRunners > 0 && onlineCount > 0 && onlineCount < totalRunners);
    countEl.classList.toggle("none-online", totalRunners > 0 && onlineCount === 0);
  }

  if (!actors.length) {
    rail.innerHTML = `<div class="empty-hint">No sovereign factions in basin.</div>`;
  } else {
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

      const portraitUrl = sovereignPortraitUrl(a, rStatus);
      const crestHtml = heraldryCrestImg(a, 20);

      return `
        <div class="faction-card ${isSel ? "selected" : ""} realm-${esc(rStatus)}" data-actor-id="${a.id}" style="border-left-color:${color}">
          <div class="fc-head-row">
            <div class="portrait-crest-stack">
              <img class="portrait-img portrait-34 ${rStatus === "fallen" ? "portrait-fallen" : ""}" src="${portraitUrl}" width="34" height="34" alt="${esc(a.name)}" title="${esc(a.name)} (e${a.id})" />
              ${crestHtml}
            </div>
            <div class="fc-head-main">
              <div class="fc-top">
                <span class="fc-name-wrap">
                  <span class="swatch" style="background:${color}"></span>
                  <span class="fc-name" title="${esc(a.name)} (e${a.id})">${esc(a.name)}</span>
                </span>
                <span class="realm-badge st-${esc(rStatus)}" data-actor-id="${a.id}" data-tip="realm_status">${esc(rLabel)}</span>
              </div>
              <div class="fc-mind">
                <span class="mind-tag ${mind.badgeClass}" data-actor-id="${a.id}" data-tip="agent_offline" ${mind.tipDetail ? `data-tip-detail="${esc(mind.tipDetail)}"` : ""}>${mind.badgeHtml}</span>
                <span class="mind-detail" title="${esc(mind.plainText)}${mind.model ? ` (${mind.model})` : ""}">${esc(mind.plainText)}</span>
              </div>
            </div>
          </div>
          <div class="fc-stats">
            <span class="fc-stat-seg">${a.region_count ?? 0} hold${(a.region_count ?? 0) === 1 ? "" : "s"} · ${fmtCompactPop(totalPops)} pop</span>
            <span class="fc-stat-seg">${(a.policies || []).length} pol${(a.fsms || []).length ? ` · ${a.fsms.length} fsm` : ""}</span>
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
        if (state.view === "world" && worldViewport) {
          worldViewport.setSelectedActor(state.selectedActorId);
          if (state.selectedActorId != null) {
            const st = (state.worldOverview?.settlements || []).find((s) => s.controller_actor === state.selectedActorId);
            if (st) worldViewport.flyTo(st.x, st.y, Math.max(0.75, worldViewport.cam.zoom), st.name || "");
          }
        } else if (state.view === "iso" && state.selectedActorId != null && state.zoomedRegionId == null && isoViewport) {
          const firstReg = (state.world?.regions || []).find((r) => r.controller === state.selectedActorId);
          if (firstReg) isoViewport.centerOnRegion(firstReg.id);
        }
      };
    }
  }

  renderFreePowersRail();
}

function renderFreePowersRail() {
  const section = $("free-powers-section");
  const rail = $("free-powers-rail");
  const countEl = $("free-powers-count");
  const w = state.world;
  if (!rail || !w) return;

  const freeActors = (w.actors || []).filter(isFreePowerActor);
  if (countEl) countEl.textContent = `${freeActors.length}`;
  if (section) section.hidden = freeActors.length === 0;

  if (!freeActors.length) {
    rail.innerHTML = "";
    return;
  }

  const customsBySynd = new Map();
  for (const sc of w.seized_customs || []) {
    if (!customsBySynd.has(sc.syndicate_id)) customsBySynd.set(sc.syndicate_id, []);
    customsBySynd.get(sc.syndicate_id).push(sc);
  }
  const contractByMerc = new Map();
  for (const mc of w.merc_contracts || []) {
    contractByMerc.set(mc.merc_actor_id, mc);
  }

  rail.innerHTML = freeActors.map((a) => {
    const kind = String(a.actor_kind || "").toLowerCase();
    const meta = freePowerMeta(kind);
    const h = actorHeraldry(a);
    const col = h.primary;
    const cur = actorCurrency(a.id);
    const isSel = state.selectedActorId === a.id;
    const portraitUrl = getPortraitDataUrl({
      id: a.id ?? 0,
      name: a.name || "",
      role: meta.role,
      actorId: a.id,
      actorKind: a.actor_kind,
      factionColor: h.primary,
      factionSecondary: h.secondary,
      plotting: false,
      vendetta: false,
      stashing: false,
      fearful: false,
      fallen: a.active === false,
    });
    const crestHtml = heraldryCrestImg(a, 20);

    let statusLine = "";
    let focusRegionId = null;
    if (kind === "syndicate") {
      const seizedList = customsBySynd.get(a.id) || [];
      if (seizedList.length) focusRegionId = seizedList[0].region_id;
      const treas = cur ? `${fmtInt(cur.treasury_coin)} ${cur.code}` : "Merchant House";
      const portTxt = seizedList.length
        ? `<span class="fp-pill fp-pill-gold" data-tip="customs_seized">⚖ ${seizedList.length} port${seizedList.length === 1 ? "" : "s"}</span>`
        : `<span class="fp-muted">Arbitrage &amp; Credit</span>`;
      statusLine = `<span>${esc(treas)}</span>${portTxt}`;
    } else if (kind === "mercenary") {
      const mc = contractByMerc.get(a.id);
      if (mc) {
        if (mc.target_region != null) focusRegionId = mc.target_region;
        statusLine = `<span class="fp-contract">→ ${esc(mc.employer_name)}</span><span class="fp-pill">${Math.round(mc.coin_per_season)}/s · t${mc.until_tick}</span>`;
      } else {
        const treas = cur ? ` · ${fmtInt(cur.treasury_coin)} coin` : "";
        statusLine = `<span class="fp-muted">Uncontracted${esc(treas)}</span>`;
      }
    } else {
      // wandering cult
      const doc = (a.doctrine_tags || []).slice(0, 2).join(" · ") || "Proselytizing";
      statusLine = `<span class="fp-muted">${esc(doc)}</span>`;
    }

    return `
      <div class="free-power-card ${meta.cls} ${isSel ? "selected" : ""}" data-fp-actor="${a.id}" ${focusRegionId != null ? `data-fp-region="${focusRegionId}"` : ""} data-actor-id="${a.id}" data-tip="${esc(meta.tip)}">
        <div class="portrait-crest-stack compact">
          <img class="portrait-img portrait-28 ${a.active === false ? "portrait-fallen" : ""}" src="${portraitUrl}" width="28" height="28" alt="${esc(a.name)}" />
          ${crestHtml}
        </div>
        <div class="fp-main">
          <div class="fp-top">
            <span class="fp-name" title="${esc(a.name)} (e${a.id})">${esc(a.name)}</span>
            <span class="fp-kind-badge ${meta.cls}">${meta.emblem} ${esc(meta.label)}</span>
          </div>
          <div class="fp-status">${statusLine}</div>
        </div>
      </div>`;
  }).join("");

  for (const el of rail.querySelectorAll(".free-power-card[data-fp-actor]")) {
    el.onclick = () => {
      const aid = Number(el.dataset.fpActor);
      const rid = el.dataset.fpRegion != null && el.dataset.fpRegion !== "" ? Number(el.dataset.fpRegion) : null;
      if (rid != null && regionById(rid)) {
        jumpToRegion(rid, { openInspect: true });
      } else {
        state.selectedActorId = state.selectedActorId === aid ? null : aid;
        renderFactionRail();
        switchTab("mint");
        renderMintTab();
      }
    };
  }
}

// === LEFT RAIL: ACTIVE CRISES ===
const CRISIS_META = {
  coup_plot: { tag: "[CRIT]", sevCls: "critical", tip: "✦", rank: 0 },
  blood_vendetta: { tag: "[VENDETTA]", sevCls: "critical", tip: "blood_vendetta", rank: 1 },
  army_mutiny: { tag: "[MUTINY]", sevCls: "critical", tip: "mutiny", rank: 2 },
  scarce_food: { tag: "[CRIT]", sevCls: "critical", tip: "Food Days", rank: 3 },
  customs_seized: { tag: "[⚖ CUSTOMS]", sevCls: "critical", tip: "customs_seized", rank: 4 },
  sovereign_default: { tag: "[CRIT]", sevCls: "critical", tip: "sovereign_debt", rank: 5 },
  actor_exiled: { tag: "[EXILE]", sevCls: "critical", tip: "exile", rank: 6 },
  agent_offline: { tag: "[OFFLINE]", sevCls: "high", tip: "agent_offline", rank: 7 },
  contagion_outbreak: { tag: "[☣ BIO]", sevCls: "high", tip: "contagion_outbreak", rank: 8 },
  actor_retired: { tag: "[RETIRED]", sevCls: "medium", tip: "abdicate", rank: 9 },
  price_spike: { tag: "[WARN]", sevCls: "high", tip: "market_price", rank: 10 },
  world_scar: { tag: "[SCAR]", sevCls: "high", tip: "world_scar", rank: 11 },
  refugee_flight: { tag: "[WARN]", sevCls: "high", tip: "refugees", rank: 12 },
  rule_blinded: { tag: "[BLINDED!]", sevCls: "fog", tip: "blinded_by_lie", rank: 12.5 },
  intel_leak: { tag: "[LEAK]", sevCls: "fog", tip: "intel_leak", rank: 13 },
  hidden_hoard: { tag: "[HOARD]", sevCls: "fog", tip: "hidden_hoard", rank: 14 },
  price_fog: { tag: "[FOG]", sevCls: "fog", tip: "price_fog", rank: 15 },
  active_deception: { tag: "[FOG]", sevCls: "fog", tip: "Belief Diff", rank: 16 },
  failing_sluice: { tag: "[WARN]", sevCls: "high", tip: "≡", rank: 17 },
  glass_storm: { tag: "[WARN]", sevCls: "medium", tip: "⚡", rank: 18 },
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
  const scars = (r.scars || []).length > 0
    ? ` · <span class="hb-crit">☈ ${r.scars.length} SCAR${r.scars.length > 1 ? "S" : ""}</span>`
    : "";
  return (
    `<span class="hb-name">${esc(r.name)}</span>` +
    ` · <span style="color:${actorColor(r.controller)}">${esc(actorShortName(r.controller))}</span>` +
    ` · Food: <span class="hb-${fSt.cls}">${esc(fSt.short)}</span>` +
    ` · Salinity: <span class="hb-${sSt.cls}">${esc(sSt.label)}</span>` +
    ` · Unrest: <span class="hb-${uSt.cls}">${esc(uSt.label)}</span>` +
    `${esc(fp)}${esc(pop)}${bio}${hoard}${scars}<span style="color:var(--dim)">${hint}</span>`
  );
}

function showGmToast(message, isError = false) {
  const el = $("gm-toast");
  if (!el) return;
  el.textContent = message;
  el.classList.remove("hidden", "error");
  if (isError) el.classList.add("error");
  if (state.gmToastTimer) clearTimeout(state.gmToastTimer);
  state.gmToastTimer = setTimeout(() => {
    el.classList.add("hidden");
    state.gmToastTimer = null;
  }, 3800);
}

function gmToolDisplayLabel(toolKind) {
  switch (toolKind) {
    case "glass_storm": return "⚡ Glass Storm";
    case "unrest_spike": return "🔥 Unrest Spike";
    case "forged_rumor": return "✉ Forged Rumor";
    default: return "";
  }
}

function setGmArmedTool(toolKind) {
  state.gmArmedTool = toolKind || null;
  if (state.gmArmedTool && state.view !== "iso") {
    state.view = "iso";
    updateChips();
    renderStage();
  }
  const vp = ensureIsoViewport();
  if (vp) vp.setGmTool(state.gmArmedTool);
  const bar = $("iso-hover");
  if (bar && state.gmArmedTool) {
    bar.innerHTML = `<span class="hb-crit">[GM ARMED: ${esc(gmToolDisplayLabel(state.gmArmedTool))}]</span> · Click any region on the Basin map to inject · [Esc] Disarm`;
  }
  renderGmTab();
}

async function handleGmMapPaint(regionId, toolKind) {
  const r = regionById(regionId);
  const rname = r ? r.name : `e${regionId}`;
  const defaultTexts = {
    glass_storm: `GM painted silica glass storm over ${rname}.`,
    unrest_spike: `GM painted sudden civic unrest spike in ${rname}.`,
    forged_rumor: `Whispers spread through ${rname}'s bazaars that the granary seals were broken in the night.`,
  };
  try {
    const res = await apiPost("/v1/gm/inject", {
      kind: toolKind,
      region_id: regionId,
      text: defaultTexts[toolKind] || `GM painted ${toolKind} at ${rname}.`,
    });
    const note = res.note || `${gmToolDisplayLabel(toolKind)} injected at ${rname}`;
    const tick = res.tick ?? state.world?.tick ?? "?";
    const entry = `T${tick} · ${note}`;
    state.gmFeedbackLog = [entry, ...(state.gmFeedbackLog || [])].slice(0, 8);
    showGmToast(`✓ GM PAINTED: ${note}`, false);
    const fb = $("gm-feedback");
    if (fb) fb.textContent = entry;
    await refreshAll();
  } catch (err) {
    const msg = `GM inject failed (${rname}): ${err.message}`;
    showGmToast(`✖ ${msg}`, true);
    const fb = $("gm-feedback");
    if (fb) fb.textContent = msg;
  }
}

function ensureIsoViewport() {
  if (isoViewport) return isoViewport;
  const canvas = $("iso-canvas");
  if (!canvas) return null;
  isoViewport = new IsoViewport(canvas, {
    getActorColor: actorColor,
    onGmPaint: (regionId, toolKind) => {
      handleGmMapPaint(regionId, toolKind);
    },
    onHover: (hit, ev) => {
      const bar = $("iso-hover");
      if (state.gmArmedTool) {
        const r = hit?.regionId != null ? regionById(hit.regionId) : (state.zoomedRegionId != null ? regionById(state.zoomedRegionId) : null);
        if (bar) {
          bar.innerHTML = r
            ? `<span class="hb-crit">[GM: ${esc(gmToolDisplayLabel(state.gmArmedTool))} → ${esc(r.name)}]</span> · Click to inject now · [Esc] Disarm`
            : `<span class="hb-crit">[GM ARMED: ${esc(gmToolDisplayLabel(state.gmArmedTool))}]</span> · Hover &amp; click any region to inject · [Esc] Disarm`;
        }
        hideTooltip();
        return;
      }
      if (!hit) {
        if (bar) {
          bar.textContent = state.zoomedRegionId != null
            ? "16×16 Living Town · Click any citizen for their Life Card · [B] Bio Cells · [U] Underground · [Esc] Back"
            : state.isoUnderground
            ? "Basin Underground Cutaway · Verdigris Aquifers, Alkali Veins, Stone Conduits & Hoard Vaults · [U] Surface"
            : "Drag to pan · Scroll to zoom · [U] Underground Cutaway · Click to inspect · Dbl-click for 16×16 Living Town.";
        }
        hideTooltip();
        return;
      }

      const r = hit.regionId != null ? regionById(hit.regionId) : null;
      if (hit.kind === "person" && hit.person) {
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">👤 ${esc(hit.label)}</span>` +
            `<span style="color:var(--dim)"> · click for Life Card &amp; Diary</span>`;
        }
      } else if (hit.kind === "region" && r) {
        if (bar) bar.innerHTML = formatRegionHoverHtml(r, " · dbl-click 16×16 living town");
        hideTooltip();
        return;
      } else if (hit.kind === "district_hotspot" || hit.kind === "district_tile") {
        if (bar) {
          const bioBit = hit.bioBrief
            ? ` · <span class="hb-bio">${esc(hit.bioBrief)}</span>`
            : "";
          const clickHint = hit.kind === "district_hotspot" ? " · click to inspect" : "";
          bar.innerHTML =
            `<span class="hb-name">${esc(hit.label)}</span>` +
            (hit.detail ? ` · ${esc(hit.detail)}` : "") +
            bioBit +
            `<span style="color:var(--dim)">${clickHint} · [U] ${state.isoUnderground ? "surface" : "strata"} · [Esc] basin</span>`;
        }
      } else {
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">${esc(hit.label)}</span>` +
            (hit.detail ? ` · ${esc(hit.detail)}` : "") +
            (r && hit.kind !== "scar" ? ` · near ${esc(r.name)}` : "");
        }
      }

      if (ev && (hit.glyph || hit.tooltipLive)) {
        const card = explainContext(hit.glyph || "world_scar", {
          region: r,
          world: state.world,
          diff: state.diff,
          entityId: hit.entityId,
        });
        if (hit.tooltipTitle) card.title = hit.tooltipTitle;
        if (hit.tooltipLive) card.whyHere = hit.tooltipLive;
        if (hit.glyph && (GLOSSARY[hit.glyph] || hit.tooltipLive)) {
          showTooltipAt(ev.clientX, ev.clientY, card);
        } else {
          hideTooltip();
        }
      } else {
        hideTooltip();
      }
    },
    onSelectPerson: (person) => {
      if (person?.id != null) {
        selectCitizenById(person.id);
      }
    },
    onSelect: (hit) => {
      if (!hit) return;
      if (hit.kind === "courier" && hit.entityId != null) {
        state.selectedCourierId = hit.entityId;
        state.selectedPersonId = null;
        isoViewport?.setSelectedPerson(null);
        switchTab("inspect");
        renderInspectTab();
        return;
      }
      if (hit.kind === "district_hotspot") {
        state.selectedDistrictHotspot = hit;
        state.selectedPersonId = null;
        isoViewport?.setSelectedPerson(null);
        if (hit.regionId != null) state.selectedRegionId = hit.regionId;
        state.selectedCourierId = null;
        switchTab("inspect");
        syncIsoState();
        renderInspectTab();
        return;
      }
      if (hit.regionId != null) {
        state.selectedRegionId = hit.regionId;
        state.selectedCourierId = null;
        if (hit.kind !== "district_tile") state.selectedDistrictHotspot = null;
        switchTab("inspect");
        syncIsoState();
        renderInspectTab();
      }
    },
    onZoom: (regionId) => {
      enterSiteZoom(regionId);
    },
    onModeChange: (mode, regionId, underground, bioOverlay) => {
      state.isoUnderground = Boolean(underground);
      state.isoBioOverlay = Boolean(bioOverlay);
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

function readViewportOverlayFlag(vp, propNames, fallback) {
  if (vp) {
    for (const key of propNames) {
      if (typeof vp[key] === "boolean") return vp[key];
    }
  }
  return Boolean(fallback);
}

function syncWorldLayerButtons() {
  const bordersBtn = $("wm-toggle-borders");
  const riversBtn = $("wm-toggle-rivers");
  const vp = worldViewport;
  const bordersOn = readViewportOverlayFlag(
    vp,
    ["showBordersOverlay", "showBorders", "bordersOverlay", "showLandClaims"],
    state.worldBordersOverlay
  );
  const riversOn = readViewportOverlayFlag(
    vp,
    ["showRiverOverlay", "showRivers", "riverOverlay", "showHydrology"],
    state.worldRiverOverlay
  );
  state.worldBordersOverlay = bordersOn;
  state.worldRiverOverlay = riversOn;

  if (bordersBtn) {
    bordersBtn.classList.toggle("active", bordersOn);
    bordersBtn.classList.toggle("wm-overlay-on", bordersOn);
    bordersBtn.textContent = bordersOn ? "[L: BORDERS ON]" : "[L: BORDERS]";
  }
  if (riversBtn) {
    riversBtn.classList.toggle("active", riversOn);
    riversBtn.classList.toggle("wm-overlay-on", riversOn);
    riversBtn.textContent = riversOn ? "[H: RIVERS ON]" : "[H: RIVERS]";
  }
}

function toggleWorldBordersOverlay() {
  const vp = ensureWorldViewport();
  if (vp && typeof vp.toggleBordersOverlay === "function") {
    const res = vp.toggleBordersOverlay();
    state.worldBordersOverlay =
      typeof res === "boolean"
        ? res
        : readViewportOverlayFlag(
            vp,
            ["showBordersOverlay", "showBorders", "bordersOverlay", "showLandClaims"],
            !state.worldBordersOverlay
          );
  } else {
    state.worldBordersOverlay = !state.worldBordersOverlay;
  }
  syncWorldLayerButtons();
  renderWorldLegend();
}

function toggleWorldRiversOverlay() {
  const vp = ensureWorldViewport();
  if (vp && typeof vp.toggleRiverOverlay === "function") {
    const res = vp.toggleRiverOverlay();
    state.worldRiverOverlay =
      typeof res === "boolean"
        ? res
        : readViewportOverlayFlag(
            vp,
            ["showRiverOverlay", "showRivers", "riverOverlay", "showHydrology"],
            !state.worldRiverOverlay
          );
  } else {
    state.worldRiverOverlay = !state.worldRiverOverlay;
  }
  syncWorldLayerButtons();
  renderWorldLegend();
}

function updateWorldHud(camInfo) {
  const tierEl = $("wm-tier-pill");
  const coordsEl = $("wm-coords");
  const geoBtn = $("btn-wm-geology");
  const ecoBtn = $("btn-wm-ecology");
  const pwrBtn = $("btn-wm-power");
  const topoBtn = $("wm-toggle-topo");

  const tier = camInfo?.tier ?? worldViewport?.getTier?.() ?? 1;
  const zoom = camInfo?.zoom ?? worldViewport?.cam?.zoom ?? 0.22;
  const overlay = camInfo?.overlay ?? state.worldOverlay ?? "none";
  state.worldOverlay = overlay;

  if (tierEl) {
    tierEl.textContent =
      tier === 3
        ? "TIER 3 · STREET & CITIZENS"
        : tier === 2
        ? "TIER 2 · TOWN QUARTER"
        : "TIER 1 · CONTINENT 256×256";
    tierEl.classList.toggle("tier-2", tier === 2);
    tierEl.classList.toggle("tier-3", tier === 3);
  }
  if (coordsEl) {
    const hx = camInfo?.hoverX ?? 128;
    const hy = camInfo?.hoverY ?? 128;
    coordsEl.textContent = `(${hx}, ${hy}) · ${zoom.toFixed(2)}×`;
  }
  if (geoBtn) {
    geoBtn.classList.toggle("wm-overlay-on", overlay === "geology");
    geoBtn.classList.toggle("active", overlay === "geology");
    geoBtn.textContent = overlay === "geology" ? "[G: GEOLOGY ON]" : "[G: GEOLOGY]";
  }
  if (ecoBtn) {
    ecoBtn.classList.toggle("wm-overlay-on", overlay === "ecology");
    ecoBtn.classList.toggle("active", overlay === "ecology");
    ecoBtn.textContent = overlay === "ecology" ? "[E: ECOLOGY ON]" : "[E: ECOLOGY]";
  }
  if (pwrBtn) {
    pwrBtn.classList.toggle("wm-overlay-on", overlay === "power");
    pwrBtn.classList.toggle("active", overlay === "power");
    pwrBtn.textContent = overlay === "power" ? "[P: POWER ON]" : "[P: POWER]";
  }
  if (topoBtn) {
    topoBtn.classList.toggle("wm-overlay-on", overlay === "topo");
    topoBtn.classList.toggle("active", overlay === "topo");
    topoBtn.textContent = overlay === "topo" ? "[T: TOPO ON]" : "[T: TOPO]";
  }
  syncWorldLayerButtons();
  renderWorldLegend();
}

function renderWorldLegend() {
  const el = $("worldmap-legend");
  if (!el) return;
  const ov = state.worldOverlay;
  if (ov === "geology") {
    el.classList.remove("hidden");
    el.innerHTML = `
      <div class="wm-leg-head">◆ GEOLOGY · MINERAL SEAMS</div>
      <div class="wm-leg-items">
        <span><i class="wm-swatch" style="background:#e86f3a"></i>Iron Ore</span>
        <span><i class="wm-swatch" style="background:#3ce0c2"></i>Copper Ore</span>
        <span><i class="wm-swatch" style="background:#f09b46"></i>Coal Seam</span>
        <span><i class="wm-swatch" style="background:#9d6bf0"></i>Crude Oil Seep</span>
        <span><i class="wm-swatch" style="background:#f2c649"></i>Ancient Salvage</span>
      </div>`;
  } else if (ov === "ecology") {
    el.classList.remove("hidden");
    el.innerHTML = `
      <div class="wm-leg-head">🌿 ECOLOGY · BIOSPHERE &amp; HERDS</div>
      <div class="wm-leg-items">
        <span><i class="wm-swatch" style="background:#46c9d8"></i>Rivers &amp; Canals</span>
        <span><i class="wm-swatch" style="background:#6ad184"></i>Fertile Soil</span>
        <span><i class="wm-swatch" style="background:#e8dca8"></i>Salinity Crust</span>
        <span><i class="wm-swatch" style="background:#c98b48"></i>Draft Oxen</span>
        <span><i class="wm-swatch" style="background:#f2ebd8"></i>Wool Goats</span>
        <span><i class="wm-swatch" style="background:#6be8e0"></i>Marsh Waterfowl</span>
      </div>`;
  } else if (ov === "power") {
    el.classList.remove("hidden");
    el.innerHTML = `
      <div class="wm-leg-head">⚡ POWER GRID · CONDUCTORS &amp; ENGINES</div>
      <div class="wm-leg-items">
        <span><i class="wm-swatch" style="background:#6cfaff"></i>Conductive Wire &amp; Pylons</span>
        <span><i class="wm-swatch" style="background:#4cf2f0"></i>Dynamo Turbine Hall</span>
        <span><i class="wm-swatch" style="background:#ff9d3b"></i>Steam Boiler House</span>
        <span><i class="wm-swatch" style="background:#e0a84b"></i>Cartwright &amp; Freight Carts</span>
      </div>`;
  } else if (ov === "topo") {
    el.classList.remove("hidden");
    el.innerHTML = `
      <div class="wm-leg-head">▲ TOPOGRAPHIC RELIEF · CONTOURS 0.10 (INDEX 0.30/0.50/0.70/0.90)</div>
      <div class="wm-leg-items">
        <span><i class="wm-swatch" style="background:#1c7a72"></i>River / Coastal Valley</span>
        <span><i class="wm-swatch" style="background:#8eae6e"></i>Sage Plains</span>
        <span><i class="wm-swatch" style="background:#ce9c54"></i>Ochre Foothills</span>
        <span><i class="wm-swatch" style="background:#8e8a8c"></i>Slate Highlands</span>
        <span><i class="wm-swatch" style="background:#f4f0e4"></i>Alpine Summits</span>
      </div>`;
  } else if (state.worldRiverOverlay) {
    el.classList.remove("hidden");
    el.innerHTML = `
      <div class="wm-leg-head">💧 RIVER HYDROLOGY · FLOW &amp; EFFLUENT</div>
      <div class="wm-leg-items">
        <span><i class="wm-swatch" style="background:#4ec7f0"></i>Clean Headwater Flow</span>
        <span><i class="wm-swatch" style="background:#c9a64b"></i>Downstream Draw / Silt</span>
        <span><i class="wm-swatch" style="background:#a665e8"></i>Industrial Effluent Plume</span>
      </div>`;
  } else {
    el.classList.add("hidden");
    el.innerHTML = "";
  }
}

function renderWorldHoverCard(feature, transient = false) {
  const el = $("worldmap-hover-card");
  if (!el) return;
  if (!feature) {
    el.classList.add("hidden");
    el.innerHTML = "";
    return;
  }
  el.classList.remove("hidden");
  el.classList.toggle("is-pinned", !transient);

  if (feature.kind === "seam") {
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || "#f0c451")}"></span>
        <span class="wm-fc-title">${esc(feature.title)}</span>
        <span class="wm-fc-tag">SEAM</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>${esc(feature.subtitle || "Mineral Deposit")} · <b>(${Math.round(feature.x)}, ${Math.round(feature.y)})</b></div>
        <div>Tiles: <b>${fmtInt(feature.tiles ?? 0)}</b> · Richness: <b>${fmtInt(feature.richness ?? 0)}</b>${feature.nearestRegionName ? ` · Near <b>${esc(feature.nearestRegionName)}</b>` : ""}</div>
      </div>`;
  } else if (feature.kind === "herd") {
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || "#c98b48")}"></span>
        <span class="wm-fc-title">${esc(feature.title)}</span>
        <span class="wm-fc-tag">HERD</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>${esc(feature.subtitle || "Livestock Herd")} · <b>(${Math.round(feature.x)}, ${Math.round(feature.y)})</b></div>
        <div>Count: <b>${fmtInt(feature.count ?? 0)}</b>${feature.domesticatedBy != null ? ` · Keeper: <b>${esc(actorShortName(feature.domesticatedBy))}</b>` : ""}</div>
      </div>`;
  } else if (feature.kind === "person" && feature.person) {
    const p = feature.person;
    const titleTag = p.emergent_title || p.role || "citizen";
    const activity = p.activity_label || String(p.fsm_state || "idle").replaceAll("_", " ");
    const carry = p.carrying && String(p.carrying).toLowerCase() !== "none" ? ` · Carrying: ${p.carrying.replaceAll("_", " ")}` : "";
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:#f0c451"></span>
        <span class="wm-fc-title">👤 ${esc(p.name || `Citizen #${p.id}`)}</span>
        <span class="wm-fc-tag">${esc(String(titleTag).toUpperCase())}</span>
      </div>
      <div class="wm-fc-body">
        <div><b>${esc(activity)}</b>${esc(carry)}</div>
        <div>Click for Citizen Life Card · Home ↔ Work X-Ray active</div>
      </div>`;
  } else if (feature.kind === "workplace" && feature.workplace) {
    const wp = feature.workplace;
    const kindTag = String(wp.kind_label || wp.kind || "workplace").replaceAll("_", " ").toUpperCase();
    const staff = `${wp.worker_count ?? 0}/${wp.max_workers ?? 0}`;
    const outStr = wp.output_item ? `${wp.output_item.replaceAll("_", " ")} (${fmtInt(wp.output_stock ?? 0)})` : "Local craft";
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:#e09a3e"></span>
        <span class="wm-fc-title">⚒ ${esc(wp.name || kindTag)}</span>
        <span class="wm-fc-tag">${esc(kindTag)}</span>
      </div>
      <div class="wm-fc-body">
        <div>Workers: <b>${esc(staff)}</b> · Wage: <b>${fmtInt(wp.wage_offer ?? 0)}c</b> · Skill: <b>${esc(wp.primary_skill_name || "Craft")}</b></div>
        <div>Output: <b>${esc(outStr)}</b> · Click for Building I/O &amp; Roster</div>
      </div>`;
  } else if (feature.kind === "levy" && feature.levy) {
    const lv = feature.levy;
    const statusLbl = String(lv.status_label || lv.status || "Marching").replaceAll("_", " ").toUpperCase();
    const gearLbl = lv.gear_label || warGearLabel(lv.gear_tier);
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || "#e2584f")}"></span>
        <span class="wm-fc-title">⚔ ${esc(lv.name || `Levy #${lv.id}`)}</span>
        <span class="wm-fc-tag">${esc(statusLbl)}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>Drafted: <b>${fmtInt(lv.member_count ?? 0)}</b> · Gear: <b>${esc(gearLbl)}</b> · Rations: <b>${fmtInt(lv.supply_rations ?? 0)}</b></div>
        <div>Pos: <b>(${Math.round(lv.x ?? 0)}, ${Math.round(lv.y ?? 0)})</b>${!transient ? ` · <button type="button" class="jump-link" id="btn-wm-fc-war">[⚔ Open WAR Tab]</button>` : " · click to inspect in [WAR]"}</div>
      </div>`;
  } else if (feature.kind === "supply_train" && feature.train) {
    const tr = feature.train;
    const mInfo = warSupplyModeMeta(tr.mode);
    const stTxt = tr.intercepted ? "INTERCEPTED" : tr.returning ? "RETURNING" : "EN ROUTE";
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || "#e0a848")}"></span>
        <span class="wm-fc-title">${mInfo.icon} ${esc(mInfo.label)}</span>
        <span class="wm-fc-tag">${esc(stTxt)}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>Cargo: <b>${fmtInt(tr.cargo_rations ?? 0)} rations</b> · Levy #${fmtInt(tr.levy_id ?? 0)} · <b>(${Math.round(tr.x ?? 0)}, ${Math.round(tr.y ?? 0)})</b></div>
        ${!transient ? `<div><button type="button" class="jump-link" id="btn-wm-fc-war">[⚔ Open WAR Tab]</button></div>` : ""}
      </div>`;
  } else if (feature.kind === "skirmish" && feature.skirmish) {
    const sk = feature.skirmish;
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:#ff5a4c"></span>
        <span class="wm-fc-title">⚔ ${esc(sk.terrain_note || "Chokepoint Skirmish")}</span>
        <span class="wm-fc-tag">T${esc(sk.tick ?? "?")}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>${esc(sk.summary || "Battle at chokepoint.")}</div>
        <div>Site: <b>(${Math.round(sk.x ?? 0)}, ${Math.round(sk.y ?? 0)})</b>${!transient ? ` · <button type="button" class="jump-link" id="btn-wm-fc-war">[⚔ Open WAR Tab]</button>` : ""}</div>
      </div>`;
  } else if (feature.kind === "scout" && feature.scout) {
    const sc = feature.scout;
    const stLbl = String(sc.status || "exploring").toUpperCase();
    const faction = sc.actor_id != null ? actorShortName(sc.actor_id) : "Frontier";
    const origin = sc.origin_region_id != null ? regionName(sc.origin_region_id) : "Wilderness";
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || "#f0c451")}"></span>
        <span class="wm-fc-title">🧭 ${esc(faction)} Scout #${fmtInt(sc.id ?? 0)}</span>
        <span class="wm-fc-tag">${esc(stLbl)}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>Origin: <b>${esc(origin)}</b> · Discoveries: <b>${fmtInt(sc.discoveries ?? 0)}</b></div>
        <div>Pos: <b>(${Math.round(sc.x ?? 0)}, ${Math.round(sc.y ?? 0)})</b> → Target: <b>(${Math.round(sc.target_x ?? sc.x ?? 0)}, ${Math.round(sc.target_y ?? sc.y ?? 0)})</b></div>
      </div>`;
  } else if (feature.kind === "first_contact" && feature.contact) {
    const fc = feature.contact;
    const nameA = fc.actor_a_name || actorShortName(fc.actor_a);
    const nameB = fc.actor_b_name || actorShortName(fc.actor_b);
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:#f0c451"></span>
        <span class="wm-fc-title">★ First Contact · ${esc(nameA)} ↔ ${esc(nameB)}</span>
        <span class="wm-fc-tag">T${esc(fc.tick ?? "?")}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>${esc(fc.summary || "Historic first contact between isolated civilizations.")}</div>
        <div>Beacon: <b>(${Math.round(fc.x ?? 0)}, ${Math.round(fc.y ?? 0)})</b>${fc.discovered_region_id != null ? ` · Region: <b>${esc(regionName(fc.discovered_region_id))}</b>` : ""}</div>
      </div>`;
  } else if (feature.kind === "trade_convoy" && feature.convoy) {
    const cv = feature.convoy;
    const mInfo = warSupplyModeMeta(cv.mode);
    const seller = cv.seller_actor_id != null ? actorShortName(cv.seller_actor_id) : "Free Merchant";
    const commLabel = cv.commodity_label || String(cv.commodity || "Cargo").replaceAll("_", " ");
    const stTxt = cv.intercepted ? "INTERCEPTED" : "IN TRANSIT";
    el.innerHTML = `
      <div class="wm-fc-head">
        <span class="wm-fc-dot" style="background:${esc(feature.color || econCommodityColor(cv.commodity))}"></span>
        <span class="wm-fc-title">📦 ${fmtInt(cv.qty ?? 0)} ${esc(commLabel)}</span>
        <span class="wm-fc-tag">${esc(stTxt)}</span>
        ${!transient ? `<button type="button" class="wm-fc-close" id="btn-wm-fc-close" title="Close">✕</button>` : ""}
      </div>
      <div class="wm-fc-body">
        <div>Seller: <b>${esc(seller)}</b> · Mode: <b>${mInfo.icon} ${esc(mInfo.label)}</b></div>
        <div>Pos: <b>(${Math.round(cv.x ?? 0)}, ${Math.round(cv.y ?? 0)})</b>${!transient ? ` · <button type="button" class="jump-link" data-wm-open-mint="1">[◈ Open MINT Tab]</button>` : " · click to pin / [MINT] desk"}</div>
      </div>`;
  }

  const warBtn = $("btn-wm-fc-war");
  if (warBtn) {
    warBtn.onclick = () => openWarTab();
  }
  const mintBtn = el.querySelector("[data-wm-open-mint]");
  if (mintBtn) {
    mintBtn.onclick = () => openMintTab();
  }

  const closeBtn = $("btn-wm-fc-close");
  if (closeBtn) {
    closeBtn.onclick = () => {
      state.worldFeatureCard = null;
      if (worldViewport) worldViewport.selectedFeature = null;
      renderWorldHoverCard(null);
    };
  }
}

function ensureWorldViewport() {
  if (worldViewport) return worldViewport;
  const canvas = $("worldmap-canvas");
  if (!canvas) return null;

  worldViewport = new ContiguousWorldViewport(canvas, {
    getApiHeaders: () => {
      const headers = {};
      if (state.token) headers.Authorization = `Bearer ${state.token}`;
      return headers;
    },
    getActorColor: actorColor,
    onSelectRegion: (regionId) => {
      state.selectedRegionId = regionId;
      state.selectedPersonId = null;
      state.selectedWorkplaceId = null;
      state.workplaceDetail = null;
      state.selectedCourierId = null;
      state.worldFeatureCard = null;
      renderWorldHoverCard(null);
      worldViewport?.setSelectedRegion(regionId);
      worldViewport?.setSelectedPerson(null);
      worldViewport?.setSelectedWorkplace(null);
      switchTab("inspect");
      renderInspectTab();
    },
    onSelectCitizen: (regionId, personId) => {
      state.worldFeatureCard = null;
      renderWorldHoverCard(null);
      selectWorldCitizen(regionId, personId);
    },
    onSelectWorkplace: (wp) => {
      state.worldFeatureCard = null;
      renderWorldHoverCard(null);
      selectWorkplace(wp, { fly: false });
    },
    onSelectFeature: (feature) => {
      state.worldFeatureCard = feature;
      renderWorldHoverCard(feature, false);
    },
    onHover: (info) => {
      const bar = $("worldmap-hover");
      const coordsEl = $("wm-coords");
      if (coordsEl && info?.valid && worldViewport) {
        coordsEl.textContent = `(${info.x}, ${info.y}) · ${worldViewport.cam.zoom.toFixed(2)}×`;
      }
      if (!info || !info.valid) {
        if (!state.worldFeatureCard) renderWorldHoverCard(null);
        if (bar) {
          bar.textContent =
            "Drag to pan · Scroll to zoom from 256×256 continent to street citizens · [Ctrl+K] Find · [G] Geology · [E] Ecology · [P] Power · [T] Topo · [L] Borders · [H] Rivers · [R] Full World.";
        }
        return;
      }

      const hit = info.hit;
      if (hit?.kind === "person" && hit.person) {
        const p = hit.person;
        const title = p.emergent_title || p.role || "citizen";
        const act = p.activity_label || String(p.fsm_state || "idle").replaceAll("_", " ").toUpperCase();
        const carry = p.carrying && String(p.carrying).toLowerCase() !== "none" ? ` · 🎒 ${p.carrying.replaceAll("_", " ")}` : "";
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "person", person: p }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">👤 ${esc(p.name || `Citizen #${p.id}`)}</span>` +
            ` · <em>${esc(title)}</em> · <b>${esc(act)}</b>${esc(carry)}` +
            `<span style="color:var(--dim)"> · click for Citizen Life Card</span>`;
        }
        return;
      }

      if (hit?.kind === "workplace" && hit.workplace) {
        const wp = hit.workplace;
        const kindLbl = wp.kind_label || wp.kind || "Workplace";
        const staff = `${wp.worker_count ?? 0}/${wp.max_workers ?? 0}`;
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "workplace", workplace: wp }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">⚒ ${esc(wp.name || kindLbl)}</span>` +
            ` · ${esc(kindLbl)} · <b>${esc(staff)} workers</b> · Wage ${fmtInt(wp.wage_offer ?? 0)}c` +
            `${wp.output_item ? ` · ${esc(wp.output_item.replaceAll("_", " "))} (${fmtInt(wp.output_stock ?? 0)})` : ""}` +
            `<span style="color:var(--dim)"> · click for Building I/O</span>`;
        }
        return;
      }

      if (hit?.kind === "levy" && hit.levy) {
        const lv = hit.levy;
        const stLbl = String(lv.status_label || lv.status || "Marching").replaceAll("_", " ").toUpperCase();
        const gearLbl = lv.gear_label || warGearLabel(lv.gear_tier);
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "levy", levy: lv, color: actorColor(lv.actor_id) }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">⚔ ${esc(lv.name || `Levy #${lv.id}`)}</span>` +
            ` · <b>${esc(stLbl)}</b> · ${fmtInt(lv.member_count ?? 0)} drafted · ${esc(gearLbl)} · Rations ${fmtInt(lv.supply_rations ?? 0)}` +
            `<span style="color:var(--dim)"> · click to pin / [WAR] tab</span>`;
        }
        return;
      }

      if (hit?.kind === "supply_train" && hit.train) {
        const tr = hit.train;
        const mInfo = warSupplyModeMeta(tr.mode);
        const flag = tr.intercepted ? " · <b style=\"color:#ff6b6b\">INTERCEPTED</b>" : tr.returning ? " · Returning" : "";
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "supply_train", train: tr, color: tr.intercepted ? "#ff4d45" : actorColor(tr.actor_id) }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">${mInfo.icon} ${esc(mInfo.label)}</span>` +
            ` · ${fmtInt(tr.cargo_rations ?? 0)} rations${flag}` +
            `<span style="color:var(--dim)"> · click to pin</span>`;
        }
        return;
      }

      if (hit?.kind === "trade_convoy" && hit.convoy) {
        const cv = hit.convoy;
        const mInfo = warSupplyModeMeta(cv.mode);
        const seller = cv.seller_actor_id != null ? actorShortName(cv.seller_actor_id) : "Merchant";
        const commLabel = cv.commodity_label || String(cv.commodity || "Cargo").replaceAll("_", " ");
        const flag = cv.intercepted ? " · <b style=\"color:#ff6b6b\">INTERCEPTED</b>" : "";
        if (!state.worldFeatureCard) {
          renderWorldHoverCard({
            kind: "trade_convoy",
            convoy: cv,
            color: cv.intercepted ? "#ff4d45" : hit.color || econCommodityColor(cv.commodity),
          }, true);
        }
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">📦 ${fmtInt(cv.qty ?? 0)} ${esc(commLabel)}</span>` +
            ` · <b>${esc(seller)}</b> · ${mInfo.icon} ${esc(mInfo.label)}${flag}` +
            `<span style="color:var(--dim)"> · click to pin / [MINT]</span>`;
        }
        return;
      }

      if (hit?.kind === "skirmish" && hit.skirmish) {
        const sk = hit.skirmish;
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "skirmish", skirmish: sk }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">⚔ Skirmish T${esc(sk.tick ?? "?")}</span>` +
            `${sk.terrain_note ? ` · <b>${esc(sk.terrain_note)}</b>` : ""}` +
            `${sk.summary ? ` · ${esc(sk.summary)}` : ""}`;
        }
        return;
      }

      if (hit?.kind === "scout" && hit.scout) {
        const sc = hit.scout;
        const faction = sc.actor_id != null ? actorShortName(sc.actor_id) : "Frontier";
        const stLbl = String(sc.status || "exploring").toUpperCase();
        if (!state.worldFeatureCard) {
          renderWorldHoverCard({ kind: "scout", scout: sc, color: actorColor(sc.actor_id) }, true);
        }
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">🧭 ${esc(faction)} Scout #${fmtInt(sc.id ?? 0)}</span>` +
            ` · <b>${esc(stLbl)}</b> · (${Math.round(sc.x ?? 0)}, ${Math.round(sc.y ?? 0)}) → (${Math.round(sc.target_x ?? sc.x ?? 0)}, ${Math.round(sc.target_y ?? sc.y ?? 0)})` +
            ` · Discoveries: <b>${fmtInt(sc.discoveries ?? 0)}</b>` +
            `<span style="color:var(--dim)"> · click to pin</span>`;
        }
        return;
      }

      if (hit?.kind === "first_contact" && hit.contact) {
        const fc = hit.contact;
        const nameA = fc.actor_a_name || actorShortName(fc.actor_a);
        const nameB = fc.actor_b_name || actorShortName(fc.actor_b);
        if (!state.worldFeatureCard) renderWorldHoverCard({ kind: "first_contact", contact: fc }, true);
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">★ FIRST CONTACT · T${esc(fc.tick ?? "?")}</span>` +
            ` · <b>${esc(nameA)} ↔ ${esc(nameB)}</b>` +
            `${fc.summary ? ` · ${esc(fc.summary)}` : ""}` +
            `<span style="color:var(--dim)"> · click to pin</span>`;
        }
        return;
      }

      if (!state.worldFeatureCard) renderWorldHoverCard(null);

      if (hit?.kind === "settlement" && hit.settlement) {
        const st = hit.settlement;
        const r = regionById(st.region_id);
        if (bar) {
          bar.innerHTML = r
            ? formatRegionHoverHtml(r, " · click to inspect · scroll to zoom streets")
            : `<span class="hb-name">⌂ ${esc(st.name)}</span> · ${esc(st.controller_name || "Unclaimed")} · ${fmtInt(st.pop_total ?? 0)} pop · (${Math.round(st.x)}, ${Math.round(st.y)})`;
        }
        return;
      }

      if (hit?.kind === "seam" && hit.seam) {
        const sm = hit.seam;
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">◆ ${esc(sm.name || sm.kind_name || "Mineral Seam")}</span>` +
            ` · ${esc(sm.kind_name || "")} · ${fmtInt(sm.tiles ?? 0)} tiles · richness ${fmtInt(sm.richness_total ?? 0)}` +
            `<span style="color:var(--dim)"> · click to pin</span>`;
        }
        return;
      }

      if (hit?.kind === "herd" && hit.herd) {
        const h = hit.herd;
        if (bar) {
          bar.innerHTML =
            `<span class="hb-name">🐂 ${esc(h.species_name || "Herd")}</span>` +
            ` · ×${fmtInt(h.count ?? 0)} · (${Math.round(h.x)}, ${Math.round(h.y)})` +
            `<span style="color:var(--dim)"> · click to pin</span>`;
        }
        return;
      }

      if (bar && info.tile) {
        const t = info.tile;
        const bits = [`(${t.x}, ${t.y})`, t.biome || "Basin"];
        if (Number.isFinite(t.elevation)) bits.push(`▲ ${Math.round(t.elevation * 255)}m`);
        if (t.structure) bits.push(`Structure: ${t.structure}`);
        if (t.deposit) bits.push(`Deposit: ${t.deposit}`);
        if (t.vegetation) bits.push(`Flora: ${t.vegetation}`);
        if (t.ownerActor != null) bits.push(`Realm: ${actorShortName(t.ownerActor)}`);
        bar.textContent = bits.join(" · ");
      }
    },
    onCameraChange: (camInfo) => updateWorldHud(camInfo),
  });

  if (state.worldOverview) {
    worldViewport.setOverview(state.worldOverview, state.world);
  }
  worldViewport.setSelectedRegion(state.selectedRegionId);
  worldViewport.setSelectedPerson(state.selectedPersonId);
  worldViewport.setSelectedWorkplace(state.selectedWorkplaceId);
  worldViewport.setSelectedActor(state.selectedActorId);
  updateWorldHud({ tier: worldViewport.getTier(), zoom: worldViewport.cam.zoom, overlay: worldViewport.overlay, hoverX: 128, hoverY: 128 });
  return worldViewport;
}

function renderStage() {
  const wmStage = $("worldmap-stage");
  if (wmStage) wmStage.classList.toggle("active", state.view === "world");
  for (const v of ["iso", "df", "matrix", "svg"]) {
    const el = $(`view-${v}`);
    if (el) el.classList.toggle("active", state.view === v);
  }
  if (state.view === "world") {
    const vp = ensureWorldViewport();
    if (vp) {
      vp.setSelectedRegion(state.selectedRegionId);
      vp.setSelectedPerson(state.selectedPersonId);
      vp.setSelectedWorkplace(state.selectedWorkplaceId);
      vp.setSelectedActor(state.selectedActorId);
      vp.resize();
      vp.start();
    }
  } else {
    worldViewport?.stop();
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
  const dramaticKinds = /coup|exile|mutiny|default|forged|intercept|revolt|famine|abdicate|seize|schism|stash|contagion|loot|vendetta|leak|treason|scar/i;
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
  renderMintTab();
  renderConspiracyTab();
  renderArchivesTab();
  renderTechTab();
  renderWarTab();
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

  // Compact pinned Latest Chronicler Dispatches strip so letter bursts never bury them
  const allDispatches = state.dispatches || [];
  let pinnedDispatchesHtml = "";
  if (state.storyFilter === "all" && allDispatches.length > 0) {
    const pinnedList = allDispatches.slice(0, 2);
    pinnedDispatchesHtml = `
      <div class="story-pinned-dispatches">
        <div class="story-pinned-head">
          <span class="dispatch-star-badge" data-tip="chronicler">★ LATEST DISPATCHES</span>
          ${allDispatches.length > 1 ? `<button type="button" class="jump-link" id="btn-story-all-dispatches">[View all ${allDispatches.length}]</button>` : ""}
        </div>
        <div class="story-pinned-list">
          ${pinnedList.map((d) => {
            const span = d.from_tick != null && d.to_tick != null ? `T${d.from_tick}–T${d.to_tick}` : `T${d.to_tick ?? d.from_tick ?? w.tick}`;
            const rid = d.spotlight_region != null && regionById(d.spotlight_region) ? d.spotlight_region : null;
            return `
              <div class="story-pinned-row">
                <span class="story-pinned-tick">${esc(span)}</span>
                <span class="story-pinned-hl" title="${esc(d.body || d.headline || "")}">${esc(d.headline || "Basin Dispatch")}</span>
                ${rid != null ? `<button type="button" class="jump-link" data-jump-region="${rid}">[→ ${esc(regionName(rid))}]</button>` : ""}
              </div>`;
          }).join("")}
        </div>
      </div>`;
  }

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
            <span class="story-kind" data-tip="chronicler"><span class="dispatch-star-badge">★ CHRONICLER</span> · ${esc(span)}</span>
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
      const crest = heraldryCrestImg(t.actor_id, 20);
      return `
        <article class="story-card story-mind" style="border-left-color:${col}">
          <div class="story-meta">
            <span class="story-kind story-kind-heraldic" style="color:${col}">${crest}<span>◉ ${esc(actorShortName(t.actor_id))}</span></span>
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
      const senderCrest = heraldryCrestImg(p.claimed_sender, 20);
      const forgedDiffHtml = forged && p.original_body ? renderForgedLetterDiffHtml(c, true) : "";
      return `
        <article class="story-card story-letter ${forged ? "forged" : ""}">
          <div class="story-meta">
            <span class="story-kind story-kind-heraldic">${senderCrest}<span>✉ ${esc(actorShortName(p.claimed_sender))} → ${esc(actorShortName(p.intended_recipient))}</span></span>
            <span>${sealBadge} ${esc(transit)}</span>
          </div>
          <div class="story-headline">${esc(p.subject || "(no subject)")}</div>
          ${forgedDiffHtml || `<div class="story-prose">${esc(excerpt)}</div>`}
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
  const storyHint = renderTabHintHtml("story", "Read Chronicler Dispatches, sovereign private thoughts, forged letters, and narrated events — click [→ Region] to jump on the map.");
  el.innerHTML = `
    ${storyHint}
    <div class="story-filters">
      ${fBtn("all", "[ALL]")}
      ${fBtn("chronicler", "[CHRONICLER]")}
      ${fBtn("minds", "[MINDS]")}
      ${fBtn("letters", "[LETTERS]")}
      ${fBtn("events", "[EVENTS]")}
      <button class="chip minor-toggle ${state.storyShowMinor ? "active" : ""}" id="btn-story-minor" title="Toggle minor routine events">[${state.storyShowMinor ? "✓" : "+"}minor]</button>
    </div>
    ${pinnedDispatchesHtml}
    <div class="story-stream">
      ${cardsHtml || `<div class="empty-hint">No entries matching this filter yet.</div>`}
    </div>
  `;
  bindDismissableHints(el);

  for (const b of el.querySelectorAll("[data-sf]")) {
    b.onclick = () => {
      state.storyFilter = b.dataset.sf;
      renderStoryTab();
    };
  }
  const allDispBtn = $("btn-story-all-dispatches");
  if (allDispBtn) {
    allDispBtn.onclick = () => {
      state.storyFilter = "chronicler";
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

// === SLICE 5C HELPERS: FORGED LETTER DIFF, FSM AUTOMATONS, URBAN CHARTER & MUTATING SECTS ===
function highlightDiffWords(text, otherText, cls) {
  const otherSet = new Set(
    String(otherText || "")
      .toLowerCase()
      .split(/\s+/)
      .map((w) => w.replace(/[^a-z0-9]/g, ""))
      .filter(Boolean)
  );
  return String(text || "")
    .split(/(\s+)/)
    .map((tok) => {
      if (!tok || /^\s+$/.test(tok)) return esc(tok);
      const norm = tok.toLowerCase().replace(/[^a-z0-9]/g, "");
      if (norm && !otherSet.has(norm)) {
        return `<span class="${cls}">${esc(tok)}</span>`;
      }
      return esc(tok);
    })
    .join("");
}

function renderForgedLetterDiffHtml(courier, compact = false) {
  const p = courier?.payload || {};
  if (!p.tampered || !p.original_body) return "";
  const orig = String(p.original_body || "");
  const delivered = String(p.body || "");
  const origHtml = highlightDiffWords(orig, delivered, "diff-tok-orig");
  const delivHtml = highlightDiffWords(delivered, orig, "diff-tok-altered");
  return `
    <div class="forged-diff-box ${compact ? "compact" : ""}" data-tip="sym:seal_remelted">
      <div class="forged-diff-grid">
        <div class="forged-diff-col diff-col-orig">
          <div class="diff-col-head">📜 ORIGINAL WRITTEN</div>
          <div class="diff-col-body">${origHtml}</div>
        </div>
        <div class="forged-diff-col diff-col-altered">
          <div class="diff-col-head">🔥 ALTERED DELIVERED (REMELTED SEAL)</div>
          <div class="diff-col-body">${delivHtml}</div>
        </div>
      </div>
    </div>`;
}

function fsmStateClass(stateName) {
  const s = String(stateName || "").toUpperCase();
  if (/ALERT|CRISIS|WAR|PURGE|EMERG|LOCK|FAMINE|HOSTILE|CRITICAL|SIEGE|STRIKE/.test(s)) return "fsm-st-crit";
  if (/WATCH|WARN|TENSE|CONSERVE|RATION|AUDIT|DEFEND|PREP/.test(s)) return "fsm-st-warn";
  if (/CALM|IDLE|NORMAL|STABLE|PEACE|OK|REST/.test(s)) return "fsm-st-ok";
  return "fsm-st-info";
}

function renderAutomatonCardHtml(w, { filterActorId = null, filterRegionId = null } = {}) {
  const actors = (w.actors || []).filter((a) =>
    filterActorId != null ? a.id === filterActorId : !isFreePowerActor(a)
  );
  const fsmRows = [];
  for (const a of actors) {
    const fsms = Array.isArray(a.fsms) ? a.fsms : [];
    const col = actorColor(a.id);
    const crest = heraldryCrestImg(a, 18);
    for (const f of fsms) {
      const statesArr = Array.isArray(f.entity_states)
        ? f.entity_states
        : f.entity_states && typeof f.entity_states === "object"
        ? Object.entries(f.entity_states).map(([eid, st]) => ({
            entity_id: Number(String(eid).replace(/^e/i, "")),
            entity_name: regionName(Number(String(eid).replace(/^e/i, ""))),
            state: st,
          }))
        : [];
      const filteredStates = filterRegionId != null
        ? statesArr.filter((es) => es.entity_id === filterRegionId)
        : statesArr;
      const shownStates = filteredStates.length ? filteredStates : statesArr;
      const badgesHtml = shownStates.length
        ? shownStates
            .slice(0, 8)
            .map((es) => {
              const stCls = fsmStateClass(es.state);
              const eName = es.entity_name || regionName(es.entity_id);
              const isReg = regionById(es.entity_id) != null;
              return `<span class="fsm-state-pill ${stCls}" ${isReg ? `data-region="${es.entity_id}"` : ""} data-tip="fsm_automaton">${esc(eName)} <strong>[${esc(es.state)}]</strong></span>`;
            })
            .join("")
        : `<span class="fsm-state-pill fsm-st-ok">init <strong>[${esc(f.init_state || "INIT")}]</strong></span>`;

      fsmRows.push(`
        <div class="fsm-item" style="border-left-color:${col}">
          <div class="fsm-item-head">
            <span class="fsm-title-wrap">
              ${crest}
              <strong class="fsm-name" data-tip="fsm_automaton">${esc(f.name)}</strong>
              <span class="fsm-owner" style="color:${col}">${esc(a.name)}</span>
            </span>
            <span class="fsm-stats">⚡ ${f.trigger_count ?? 0}× · ${f.transition_count ?? 0} rules${f.last_fired_tick ? ` · t${f.last_fired_tick}` : ""}</span>
          </div>
          <div class="fsm-state-strip">${badgesHtml}</div>
          ${f.source ? `<details class="fsm-src-details"><summary>SiltLang source</summary><pre class="fsm-src-pre">${esc(f.source)}</pre></details>` : ""}
        </div>`);
    }
  }

  const allTraces = Array.isArray(w.policy_traces) ? w.policy_traces : [];
  const relevantTraces = allTraces.filter((tr) => {
    if (filterRegionId != null && filterActorId != null) {
      return tr.entity_id === filterRegionId || tr.actor_id === filterActorId;
    }
    if (filterRegionId != null) return tr.entity_id === filterRegionId;
    if (filterActorId != null) return tr.actor_id === filterActorId;
    return true;
  });

  const blindedTraces = relevantTraces.filter((tr) => tr.outcome === "blinded_by_lie");
  const normalTraces = relevantTraces.filter((tr) => tr.outcome !== "blinded_by_lie");
  const maxShown = filterRegionId != null ? 6 : 12;
  const orderedTraces = [...blindedTraces.slice(0, maxShown), ...normalTraces.slice(0, Math.max(0, maxShown - blindedTraces.length))];

  const tracesHtml = orderedTraces.map((tr) => {
    const isBlinded = tr.outcome === "blinded_by_lie";
    const isReg = regionById(tr.entity_id) != null;
    const stateShift = tr.from_state && tr.to_state
      ? (isBlinded
          ? `<span class="trace-shift blinded">${esc(tr.from_state)} ✕→ ${esc(tr.to_state)}</span>`
          : `<span class="trace-shift">${esc(tr.from_state)} → ${esc(tr.to_state)}</span>`)
      : "";
    return `
      <div class="trace-row ${isBlinded ? "trace-blinded" : "trace-ok"}" ${isReg ? `data-region="${tr.entity_id}"` : ""} data-tip="${isBlinded ? "blinded_by_lie" : "fsm_automaton"}">
        <div class="trace-row-top">
          <span class="trace-left">
            ${isBlinded ? `<span class="blinded-flash-badge">⚠ BLINDED BY LIE!</span>` : `<span class="trace-ok-badge">${tr.is_fsm ? "⚙ FSM" : "◆ POL"}</span>`}
            <strong style="color:${actorColor(tr.actor_id)}">${esc(tr.actor_name || actorShortName(tr.actor_id))}</strong>
            <span class="trace-rule">[${esc(tr.rule_name)}]</span>
            ${stateShift}
          </span>
          <span class="trace-right">
            <span class="trace-tick">T${tr.tick ?? "?"}</span>
            ${isReg ? `<button class="jump-link" data-jump-region="${tr.entity_id}">[→ ${esc(tr.entity_name || regionName(tr.entity_id))}]</button>` : `<span class="trace-ent">${esc(tr.entity_name || "")}</span>`}
          </span>
        </div>
        ${tr.detail ? `<div class="trace-detail">${esc(tr.detail)}</div>` : ""}
      </div>`;
  }).join("");

  const blindedBadge = blindedTraces.length
    ? `<span class="blinded-flash-badge" data-tip="blinded_by_lie">⚠ ${blindedTraces.length} BLINDED!</span>`
    : `<span class="rail-count">${fsmRows.length} FSM · ${relevantTraces.length} trace</span>`;

  return `
    <div class="card automaton-card ${blindedTraces.length ? "has-blinded" : ""}">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="fsm_automaton">┌─ AUTOMATON MINDS &amp; POLICY TRACE ─┐</span></h3>
        ${blindedBadge}
      </div>
      ${fsmRows.length ? `<div class="fsm-list">${fsmRows.join("")}</div>` : `<div class="empty-hint">No SiltLang FSM automatons installed${filterActorId != null ? " by this sovereign" : ""} yet.</div>`}
      ${tracesHtml ? `<div class="trace-list"><div class="prov-head">LIVE POLICY &amp; FSM EXECUTION TRACE</div>${tracesHtml}</div>` : ""}
    </div>`;
}

const TENET_LABELS = {
  refuses_canal_tax: { label: "Refuses Canal Tax", cls: "tenet-warn" },
  hoards_spores: { label: "Hoards Spores", cls: "tenet-spore" },
  protects_archives: { label: "Protects Archives", cls: "tenet-ok" },
  pacifist_levy: { label: "Pacifist Levy", cls: "tenet-info" },
  zealous_militia: { label: "Zealous Militia", cls: "tenet-crit" },
  black_market_guild: { label: "Black Market Guild", cls: "tenet-warn" },
};

function renderDistrictCharterCardHtml(r) {
  const d = r?.district;
  if (!d) return "";
  const rawCharter = String(d.charter || "organic_sprawl").toLowerCase();
  const isPlanned = rawCharter === "planned_grid";
  const charterLbl = isPlanned ? "PLANNED GRID" : "ORGANIC SPRAWL";
  const cells = Array.isArray(d.cells) ? d.cells : [];
  const queue = cells.filter((c) => Number(c.progress ?? 0) < Number(c.total_work ?? 1));

  const queueHtml = queue.length
    ? `<div class="build-queue-list">
        <div class="prov-head" data-tip="civilian_sprawl">ACTIVE CONSTRUCTION QUEUE (${queue.length})</div>
        ${queue.slice(0, 8).map((c) => {
          const total = Math.max(1, Number(c.total_work ?? 1));
          const prog = Number(c.progress ?? 0);
          const pct = Math.min(99, Math.round((prog / total) * 100));
          const isSov = String(c.builder || "").toLowerCase() === "sovereign_decree";
          const profStr = c.owner_profession ? ` ${String(c.owner_profession).replaceAll("_", " ")}` : "";
          const originLbl = isSov ? "Sovereign Decree" : `Civilian${profStr || " Enterprise"}`;
          return `
            <div class="build-q-row" data-tip="${isSov ? "urban_charter" : "civilian_sprawl"}">
              <div class="build-q-top">
                <span><strong>${esc(String(c.kind || "tile").replaceAll("_", " "))}</strong> <span class="build-coord">(${c.x},${c.y})</span></span>
                <span class="badge ${isSov ? "stale" : "ok"}">${esc(originLbl)}</span>
              </div>
              <div class="build-q-bar-wrap">
                <div class="build-q-track"><div class="build-q-fill ${isSov ? "sov" : "civ"}" style="width:${pct}%"></div></div>
                <span class="build-q-pct">${pct}% (${prog}/${total})</span>
              </div>
            </div>`;
        }).join("")}
      </div>`
    : `<div class="empty-hint" style="margin-top:4px">No buildings currently under scaffolding.</div>`;

  return `
    <div class="card charter-card" data-region="${r.id}">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="urban_charter">⌂ Living City Charter</span></h3>
        <span class="charter-pill ${isPlanned ? "charter-planned" : "charter-organic"}" data-tip="urban_charter">${charterLbl}</span>
      </div>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="urban_charter">Grid</span><span>${d.width ?? 16}×${d.height ?? 16} (${cells.length} tiles)</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="urban_charter">Roads</span><span>${d.road_count ?? 0}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="civilian_sprawl">Buildings</span><span>${d.building_count ?? 0}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="civilian_sprawl">Scaffolding</span><span class="${(d.active_construction ?? 0) > 0 ? "sem-warn" : "sem-ok"}">${d.active_construction ?? 0} active</span></div>
      </div>
      ${queueHtml}
    </div>`;
}

function renderMutatingSectsCardHtml(r, w) {
  const allSects = Array.isArray(w?.sects) ? w.sects : [];
  if (!allSects.length) return "";
  const localCreeds = new Set(
    [
      r.dominant_creed,
      ...(r.pop_cohorts || []).map((c) => c.creed),
    ]
      .filter(Boolean)
      .map((s) => String(s).toLowerCase())
  );
  const localSects = allSects.filter((s) => {
    if (s.origin_region === r.id) return true;
    const nm = String(s.name || "").toLowerCase();
    const sid = String(s.id || "").toLowerCase();
    for (const cr of localCreeds) {
      if ((nm && cr.includes(nm)) || (sid && cr.includes(sid))) return true;
    }
    return false;
  });

  const shown = localSects.length ? localSects : allSects.slice(0, 3);
  const headerSub = localSects.length
    ? `${localSects.length} local`
    : `${allSects.length} basin-wide`;

  return `
    <div class="card sect-card" data-region="${r.id}">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="mutating_sect">☽ Mutating Local Sects</span></h3>
        <span class="rail-count">${esc(headerSub)}</span>
      </div>
      <div class="sect-list">
        ${shown.map((s) => {
          const hex = s.color_hex || "#b975eb";
          const tenets = (s.tenets || []).map((t) => {
            const k = String(t || "").toLowerCase();
            const meta = TENET_LABELS[k] || { label: k.replaceAll("_", " "), cls: "tenet-info" };
            return `<span class="tenet-pill ${meta.cls}" data-tip="mutating_sect">${esc(meta.label)}</span>`;
          }).join("");
          return `
            <div class="sect-item" style="border-left-color:${esc(hex)}" data-tip="mutating_sect">
              <div class="sect-head">
                <span class="sect-name-wrap">
                  <span class="swatch" style="background:${esc(hex)}"></span>
                  <strong style="color:${esc(hex)}">${esc(s.name)}</strong>
                </span>
                <span class="sect-origin">origin: ${esc(regionName(s.origin_region))} · t${s.formed_tick ?? "?"}</span>
              </div>
              <div class="sect-tenets">${tenets || '<span class="badge">emerging creed</span>'}</div>
            </div>`;
        }).join("")}
      </div>
    </div>`;
}

// === Wave A4: Citizen Life Card & Living Town Summary Helpers ===
function citizenRoleColorHex(role) {
  const k = String(role || "").toLowerCase();
  if (k.includes("water")) return "#48d1e8";
  if (k.includes("stone") || k.includes("build")) return "#d47a44";
  if (k.includes("bak") || k.includes("trad")) return "#f2e2bc";
  if (k.includes("heal")) return "#3ee888";
  if (k.includes("scrib")) return "#b47cf0";
  if (k.includes("guard") || k.includes("sold")) return "#6fa4eb";
  if (k.includes("eld")) return "#f2c649";
  if (k.includes("farm")) return "#a8b848";
  return "#e09a3e";
}

function citizenFsmBadgeClass(fsmState) {
  const s = String(fsmState || "").toLowerCase();
  if (s.includes("sick") || s.includes("starv") || s.includes("flee")) return "fsm-crit";
  if (s.includes("heal")) return "fsm-heal";
  if (s.includes("build")) return "fsm-build";
  if (s.includes("haul") || s.includes("work") || s.includes("harvest")) return "fsm-work";
  return "fsm-idle";
}

function findStrainInfo(strainId) {
  const list = [
    ...(state.townDetail?.pathogen_strains || []),
    ...(state.world?.pathogen_strains || []),
  ];
  return list.find((s) => s && s.id === strainId) || null;
}

function citizenNeedBarRow(label, val, invertBad = false) {
  // Biological Person fields (health, energy, hunger, thirst) are u8 (0..255)
  const clamped = Math.max(0, Math.min(255, Number(val ?? 0)));
  const pct = Math.round(clamped / 2.55);
  const frac = pct / 100;
  const score = invertBad ? 1 - frac : frac;
  const cls = score < 0.32 ? "crit" : score < 0.62 ? "warn" : "ok";
  return `
    <div class="cbar-row">
      <span class="cbar-lbl">${esc(label)}</span>
      <div class="cbar-track"><div class="cbar-fill cb-${cls}" style="width:${pct}%"></div></div>
      <span class="cbar-val sem-${cls}">${pct}%</span>
    </div>`;
}

function citizenMoodBarRow(moodVal) {
  // Person mood is i8 (-100..+100)
  const m = Math.max(-100, Math.min(100, Math.round(Number(moodVal ?? 0))));
  const fillPct = Math.round((m + 100) / 2);
  const cls = m < -25 ? "crit" : m < 10 ? "warn" : "ok";
  const signedStr = m > 0 ? `+${m}` : `${m}`;
  return `
    <div class="cbar-row">
      <span class="cbar-lbl">Mood</span>
      <div class="cbar-track cbar-track-centered">
        <div class="cbar-fill cb-${cls}" style="width:${fillPct}%"></div>
        <span class="cbar-midtick" title="Neutral mood (0)"></span>
      </div>
      <span class="cbar-val sem-${cls}">${signedStr}</span>
    </div>`;
}

function formatItemLabel(item) {
  if (!item) return "";
  return String(item).replaceAll("_", " ").trim();
}

function normalizeSkillPct(raw) {
  const n = Number(raw ?? 0);
  if (!Number.isFinite(n)) return 0;
  if (n > 0 && n <= 1.0) return Math.round(n * 100);
  return Math.max(0, Math.min(100, Math.round(n)));
}

function renderWorkplaceCard() {
  if (state.selectedWorkplaceId == null) return "";
  const wp = state.workplaceDetail;
  if (!wp) {
    if (state.workplaceLoading) {
      return `
        <div class="card workplace-card">
          <div class="card-head-row workplace-head-frame">
            <h3>⚒ BUILDING I/O · LOADING…</h3>
            <button type="button" class="tbtn" id="btn-workplace-back">[← Back to Region]</button>
          </div>
          <div class="empty-hint">Surveying building ledger &amp; worker roster…</div>
        </div>`;
    }
    return `
      <div class="card workplace-card">
        <div class="card-head-row workplace-head-frame">
          <h3>⚒ WORKPLACE #${esc(state.selectedWorkplaceId)}</h3>
          <button type="button" class="tbtn" id="btn-workplace-back">[← Back to Region]</button>
        </div>
        <div class="empty-hint">${esc(state.workplaceError || "Workplace details unavailable.")}</div>
      </div>`;
  }

  const kindTag = String(wp.kind_label || wp.kind || "workplace").replaceAll("_", " ").toUpperCase();
  const wx = wp.x != null ? Math.round(Number(wp.x)) : "?";
  const wy = wp.y != null ? Math.round(Number(wp.y)) : "?";
  const ownerTxt = wp.owner_name || (wp.owner_actor != null ? actorShortName(wp.owner_actor) : null);
  const regTxt = wp.region_name || (wp.region_id != null ? regionName(wp.region_id) : null);

  const inputName = formatItemLabel(wp.input_item);
  const inputBlock = inputName
    ? `<div class="io-node io-in">
        <span class="io-k">INPUT</span>
        <span class="io-v">${esc(inputName)}</span>
        <span class="io-stock">(${fmtInt(wp.input_stock ?? 0)})</span>
      </div>`
    : `<div class="io-node io-in io-raw">
        <span class="io-k">SOURCE</span>
        <span class="io-v">Local Site</span>
        <span class="io-stock">raw</span>
      </div>`;

  const avgSkill = normalizeSkillPct(wp.avg_skill ?? 0);
  const skillName = wp.primary_skill_name || wp.kind_label || "Craft";
  const aptHint = wp.primary_aptitude ? String(wp.primary_aptitude).slice(0, 3).toUpperCase() : "";

  const outputName = formatItemLabel(wp.output_item) || "goods";
  const outputBlock = `<div class="io-node io-out">
      <span class="io-k">OUTPUT</span>
      <span class="io-v">${esc(outputName)}</span>
      <span class="io-stock">(${fmtInt(wp.output_stock ?? 0)})</span>
    </div>`;

  const shiftRate = wp.output_per_shift != null && Number.isFinite(Number(wp.output_per_shift))
    ? Number(wp.output_per_shift).toFixed(1).replace(/\.0$/, "")
    : "—";

  const workers = Array.isArray(wp.workers) ? wp.workers : [];
  const maxWorkers = wp.max_workers ?? workers.length;
  const rosterHtml = workers.length
    ? `<div class="wp-roster-list">
        ${workers.map((w) => {
          const skPct = normalizeSkillPct(w.skill_level ?? 0);
          const skCls = skPct >= 70 ? "sem-ok" : skPct >= 40 ? "sem-warn" : "sem-mid";
          const m = w.mood != null ? Math.max(-100, Math.min(100, Math.round(Number(w.mood)))) : null;
          const mStr = m == null ? "—" : m > 0 ? `+${m}` : `${m}`;
          const mCls = m == null ? "sem-mid" : m < -20 ? "sem-crit" : m < 10 ? "sem-warn" : "sem-ok";
          const carry = w.carrying && String(w.carrying).toLowerCase() !== "none" ? formatItemLabel(w.carrying) : null;
          return `
            <button type="button" class="worker-roster-row"
              data-wp-worker-id="${esc(w.id)}"
              data-wp-worker-region="${wp.region_id ?? ""}"
              data-wp-worker-x="${w.x ?? wp.x ?? ""}"
              data-wp-worker-y="${w.y ?? wp.y ?? ""}">
              <span class="wr-top">
                <span class="wr-name-wrap">
                  <strong class="wr-name">${esc(w.name || `Worker #${w.id}`)}</strong>
                  ${w.emergent_title ? `<span class="wr-title">${esc(w.emergent_title)}</span>` : ""}
                </span>
                <span class="wr-pills">
                  <span class="wr-skill-pill ${skCls}" title="Skill Mastery">${skPct}%</span>
                  <span class="wr-mood-pill ${mCls}" title="Mood">☺ ${esc(mStr)}</span>
                </span>
              </span>
              <span class="wr-sub">
                <span class="wr-act">${esc(w.activity_label || "On shift")}</span>
                ${carry ? `<span class="wr-carry">🎒 ${esc(carry)}</span>` : ""}
              </span>
            </button>`;
        }).join("")}
      </div>`
    : `<div class="empty-hint" style="margin-top:4px">${state.workplaceLoading ? "Loading active shift…" : "No workers currently assigned to this shift."}</div>`;

  const rawLog = Array.isArray(wp.recent_log) ? wp.recent_log.slice(-4).reverse() : [];
  const logHtml = rawLog.length
    ? `<div class="wp-log-section">
        <div class="prov-head">RECENT BUILDING LOG (${rawLog.length})</div>
        <div class="wp-log-list">
          ${rawLog.map((entry) => {
            if (typeof entry === "string") {
              return `<div class="wp-log-row">${esc(entry)}</div>`;
            }
            const tStr = entry.tick != null ? `<span class="diary-tick">T${entry.tick}</span>` : "";
            const txt = entry.text || entry.summary || entry.message || JSON.stringify(entry);
            return `<div class="wp-log-row">${tStr}<span>${esc(txt)}</span></div>`;
          }).join("")}
        </div>
      </div>`
    : "";

  return `
    <div class="card workplace-card" data-workplace="${esc(wp.id)}">
      <div class="card-head-row workplace-head-frame">
        <div class="wp-title-group">
          <h3>⚒ ${esc(wp.name || kindTag)}</h3>
          <span class="wp-kind-badge">${esc(kindTag)}</span>
        </div>
        <div class="wp-head-actions">
          <button type="button" class="tbtn accent" id="btn-workplace-center" title="Center camera on building">[📍 Center]</button>
          <button type="button" class="tbtn" id="btn-workplace-back">[← Back to Region]</button>
        </div>
      </div>
      <div class="wp-submeta">
        <span>(${wx}, ${wy})</span>
        ${regTxt ? `<span>· ${esc(regTxt)}</span>` : ""}
        ${ownerTxt ? `<span>· <strong style="color:${wp.owner_actor != null ? actorColor(wp.owner_actor) : "var(--ochre)"}">${esc(ownerTxt)}</strong></span>` : ""}
        ${state.workplaceLoading ? `<span class="wp-syncing">↻ syncing…</span>` : ""}
      </div>

      <div class="io-flow-strip">
        ${inputBlock}
        <span class="io-arrow" aria-hidden="true">──▶</span>
        <div class="io-node io-proc">
          <span class="io-k">⚒ ${esc(skillName)}</span>
          <span class="io-v">avg ${avgSkill}%${aptHint ? ` · ${esc(aptHint)}` : ""}</span>
        </div>
        <span class="io-arrow" aria-hidden="true">──▶</span>
        ${outputBlock}
      </div>

      <div class="kv-grid wp-metrics-grid">
        <div class="kv-row"><span class="kv-k">Wage Offer</span><span class="sem-ok">${fmtInt(wp.wage_offer ?? 0)}c</span></div>
        <div class="kv-row"><span class="kv-k">Output / Shift</span><span>${esc(shiftRate)}</span></div>
        <div class="kv-row"><span class="kv-k">Total Produced</span><span class="sem-ok">${fmtInt(wp.total_produced ?? 0)}</span></div>
        <div class="kv-row"><span class="kv-k">Active Tech</span><span class="${wp.active_tech_name ? "wp-tech-active" : ""}">${esc(wp.active_tech_name || "Traditional")}</span></div>
      </div>

      <div class="wp-roster-wrap">
        <div class="prov-head">LIVE WORKER ROSTER (${workers.length} / ${maxWorkers} · click worker to follow)</div>
        ${rosterHtml}
      </div>

      ${logHtml}
    </div>`;
}

function renderCitizenLifeCardHtml(r) {
  if (state.selectedPersonId == null) return "";
  const people = state.townDetail?.people || [];
  const townP = people.find((x) => x && x.id === state.selectedPersonId) || null;
  const worldP = (worldViewport?.visiblePeople || []).find((x) => x && x.id === state.selectedPersonId) || null;
  const p = townP && worldP ? { ...worldP, ...townP, activity_label: townP.activity_label || worldP.activity_label, emergent_title: townP.emergent_title || worldP.emergent_title, carrying: townP.carrying ?? worldP.carrying, workplace_id: townP.workplace_id ?? worldP.workplace_id } : (townP || worldP);
  if (!p) return "";

  const roleStr = String(p.role || "Citizen");
  const emergentTitle = p.emergent_title ? String(p.emergent_title).trim() : "";
  const primaryTitle = emergentTitle || roleStr;
  const showSecondaryRole = Boolean(emergentTitle && roleStr && emergentTitle.toLowerCase() !== roleStr.toLowerCase());
  const roleCol = citizenRoleColorHex(primaryTitle || roleStr);
  const portraitRole = primaryTitle.toLowerCase().includes("guard")
    ? "general"
    : primaryTitle.toLowerCase().includes("elder")
    ? "sovereign"
    : "governor";
  const portraitUrl = getPortraitDataUrl({
    id: p.id ?? 0,
    name: p.name || "",
    role: portraitRole,
    factionColor: roleCol,
    plotting: false,
    vendetta: false,
    stashing: false,
    fearful: (p.stress || 0) > 0.65 || String(p.infection_stage || "").toLowerCase() === "symptomatic",
    fallen: false,
  });

  const cs = creedShort(p.creed);
  const fsmText = String(p.fsm_state || "idle").replaceAll("_", " ").toUpperCase();
  const fsmCls = citizenFsmBadgeClass(p.fsm_state);
  const carrying = p.carrying && String(p.carrying).toLowerCase() !== "none" ? formatItemLabel(p.carrying) : null;
  const activityLabel = p.activity_label ? String(p.activity_label).trim() : "";

  // 5 Base Aptitudes strip (STR · DEX · WIT · ATT · PRE)
  const apt = p.aptitudes && typeof p.aptitudes === "object" ? p.aptitudes : null;
  const aptList = apt
    ? [
        { k: "STR", v: normalizeSkillPct(apt.strength) },
        { k: "DEX", v: normalizeSkillPct(apt.dexterity) },
        { k: "WIT", v: normalizeSkillPct(apt.wit) },
        { k: "ATT", v: normalizeSkillPct(apt.attunement) },
        { k: "PRE", v: normalizeSkillPct(apt.presence) },
      ]
    : [];
  const aptitudesHtml = aptList.length
    ? `<div class="citizen-aptitudes-wrap">
        <div class="prov-head">BASE APTITUDES</div>
        <div class="aptitude-grid">
          ${aptList.map((a) => {
            const cls = a.v >= 70 ? "apt-hi" : a.v >= 45 ? "apt-mid" : "apt-lo";
            return `
              <div class="apt-cell ${cls}">
                <span class="apt-k">${a.k}</span>
                <span class="apt-v">${a.v}</span>
                <span class="apt-bar"><span class="apt-fill" style="width:${a.v}%"></span></span>
              </div>`;
          }).join("")}
        </div>
      </div>`
    : "";

  // Practiced Open-Ended Skills section
  const skills = Array.isArray(p.skills)
    ? p.skills
        .filter((s) => s && (s.name || s.code))
        .slice()
        .sort((a, b) => Number(b.level ?? 0) - Number(a.level ?? 0))
    : [];
  const skillsHtml = skills.length
    ? `<div class="citizen-skills-wrap">
        <div class="prov-head">PRACTICED SKILLS (${skills.length})</div>
        <div class="skill-pills">
          ${skills.map((sk) => {
            const pct = normalizeSkillPct(sk.level ?? 0);
            const sCls = pct >= 70 ? "sk-master" : pct >= 40 ? "sk-journeyman" : "sk-novice";
            return `
              <div class="skill-pill ${sCls}" title="${esc(sk.code || sk.name)} · ${pct}%">
                <div class="skill-pill-top">
                  <span class="skill-pill-name">${esc(sk.name || sk.code)}</span>
                  <span class="skill-pill-pct">${pct}%</span>
                </div>
                <div class="skill-pill-track"><div class="skill-pill-fill" style="width:${pct}%"></div></div>
              </div>`;
          }).join("")}
        </div>
      </div>`
    : "";

  // Visit Workplace action button when citizen has an assigned workplace
  const visitWpBtn = p.workplace_id != null
    ? `<button type="button" class="tbtn accent citizen-visit-wp-btn" id="btn-citizen-visit-workplace" data-workplace-id="${esc(p.workplace_id)}" title="Open ${esc(p.workplace_name || `Workplace #${p.workplace_id}`)} Building I/O Card &amp; fly camera">[⚒ Visit Workplace${p.workplace_name ? `: ${esc(p.workplace_name)}` : ""}]</button>`
    : "";

  // Pathogen & Immunity block (only show crimson INFECTED when infection_strain > 0 && stage !== "healthy")
  const strainNum = Number(p.infection_strain ?? 0);
  const stageLow = String(p.infection_stage || "healthy").toLowerCase();
  const isInfected = strainNum > 0 && stageLow !== "healthy";
  const infStrain = isInfected ? findStrainInfo(strainNum) : null;
  const infStage = p.infection_stage ? String(p.infection_stage).replaceAll("_", " ").toUpperCase() : "";
  const immList = Array.isArray(p.immune_strains) ? p.immune_strains : [];
  const immSummary = immList.length > 0
    ? `<span class="cpath-imm-count">Immune to ${immList.length} strain${immList.length === 1 ? "" : "s"}</span>`
    : "";
  const immLine = immList.length > 0
    ? `<div class="cpath-immune" data-tip="pathogen_strain">
        <span class="cpath-imm-lbl">IMMUNE:</span>
        ${immList.map((sid) => {
          const st = findStrainInfo(sid);
          return `<span class="badge ok">${esc(st?.name || `Strain #${sid}`)}</span>`;
        }).join("")}
      </div>`
    : "";
  const pathogenHtml = isInfected
    ? `<div class="citizen-pathogen-box">
        <div class="cpath-active" data-tip="pathogen_strain">
          <strong>☣ INFECTED:</strong> ${esc(infStrain?.name || `Strain #${strainNum}`)}
          <span class="badge deceived">${esc(infStage || "ACTIVE")}</span>
          ${infStrain ? `<span class="cpath-flags">${infStrain.waterborne ? "waterborne " : ""}${infStrain.airborne ? "airborne " : ""}${infStrain.salt_hardy ? "salt-hardy " : ""}sev ${Number(infStrain.severity ?? 0).toFixed(2)}</span>` : ""}
        </div>
        ${immLine}
      </div>`
    : `<div class="citizen-pathogen-box cpath-healthy-box">
        <div class="cpath-healthy-row" data-tip="pathogen_strain">
          <span class="badge ok cpath-healthy-badge">✓ Healthy</span>
          ${immSummary}
        </div>
        ${immLine}
      </div>`;

  // Clickable Social Ties (tie.strength is u8 0..100)
  const ties = Array.isArray(p.ties) ? p.ties : [];
  const tiesHtml = ties.length
    ? `<div class="citizen-ties-wrap">
        <div class="prov-head">SOCIAL TIES (${ties.length} · click to follow on map)</div>
        <div class="citizen-ties">
          ${ties.map((t) => {
            const kindRaw = String(t.kind || "Friend");
            const kLow = kindRaw.toLowerCase();
            const tCls = kLow.includes("grudge") ? "tie-grudge"
              : kLow.includes("heal") ? "tie-healer"
              : kLow.includes("family") ? "tie-family"
              : "tie-friend";
            const existsInTown = people.some((x) => x.id === t.other_id);
            return `<button type="button" class="tie-btn ${tCls}" data-select-person="${t.other_id}" ${existsInTown ? "" : 'disabled title="Not currently in this district"'}>
              <span class="tie-kind">${esc(kindRaw)}</span>
              <span class="tie-name">${esc(t.other_name || `#${t.other_id}`)}</span>
              ${t.strength != null ? `<span class="tie-str">${Math.round(Number(t.strength))}%</span>` : ""}
            </button>`;
          }).join("")}
        </div>
      </div>`
    : "";

  // Personal Life Diary (reverse-chronological)
  const journal = Array.isArray(p.journal) ? p.journal.slice().reverse() : [];
  const diaryHtml = journal.length
    ? `<div class="citizen-diary">
        <div class="prov-head">PERSONAL LIFE DIARY (${journal.length})</div>
        <div class="citizen-diary-list">
          ${journal.map((entry) => {
            if (typeof entry === "string") {
              return `<div class="diary-row">${esc(entry)}</div>`;
            }
            const tickStr = entry.tick != null ? `<span class="diary-tick">T${entry.tick}</span>` : "";
            const txt = entry.text || entry.summary || entry.entry || entry.message || JSON.stringify(entry);
            return `<div class="diary-row">${tickStr}<span>${esc(txt)}</span></div>`;
          }).join("")}
        </div>
      </div>`
    : `<div class="empty-hint" style="margin-top:6px">No diary entries recorded yet for ${esc(p.name)}.</div>`;

  return `
    <div class="card citizen-card" data-region="${r?.id ?? ""}">
      <div class="card-head-row citizen-head-frame">
        <h3><span class="tip-term" data-tip="human_fsm">┌─ CITIZEN LIFE CARD ─┐</span></h3>
        <button type="button" class="tbtn" id="btn-citizen-back">[← Back to Region]</button>
      </div>
      <div class="citizen-top">
        <img class="portrait-img citizen-portrait-48" src="${portraitUrl}" width="48" height="48" alt="${esc(p.name)}" />
        <div class="citizen-ident">
          <div class="citizen-name-row">
            <strong class="citizen-name">${esc(p.name || `Citizen #${p.id}`)}</strong>
            <span class="citizen-age">${p.age_seasons ?? "?"} seasons</span>
          </div>
          <div class="citizen-tags">
            <span class="badge citizen-emergent-title" style="color:${roleCol};border-color:${roleCol}">${esc(primaryTitle)}</span>
            ${showSecondaryRole ? `<span class="badge citizen-role-sub">${esc(roleStr)}</span>` : ""}
            <span class="badge" style="color:${cs.color}">${esc(cs.label)}</span>
            ${p.household_id != null ? `<span class="badge">Household #${p.household_id}</span>` : ""}
          </div>
          ${activityLabel ? `<div class="citizen-activity-pill">⚒ ${esc(activityLabel)}</div>` : ""}
          <div class="citizen-fsm-row">
            <span class="citizen-fsm-badge ${fsmCls}" data-tip="human_fsm">${esc(fsmText)}</span>
            ${carrying ? `<span class="citizen-carry-badge">🎒 ${esc(carrying)}</span>` : ""}
          </div>
        </div>
      </div>

      ${visitWpBtn ? `<div class="citizen-wp-action-row">${visitWpBtn}</div>` : ""}

      <div class="citizen-bars">
        ${citizenNeedBarRow("Health", p.health, false)}
        ${citizenNeedBarRow("Energy", p.energy, false)}
        ${citizenNeedBarRow("Hunger", p.hunger, true)}
        ${citizenNeedBarRow("Thirst", p.thirst, true)}
        ${citizenMoodBarRow(p.mood)}
      </div>

      ${aptitudesHtml}
      ${skillsHtml}

      <div class="kv-grid citizen-stats-grid">
        <div class="kv-row"><span class="kv-k">Coin</span><span class="sem-ok">${Math.round(Number(p.coin ?? 0))}</span></div>
        <div class="kv-row"><span class="kv-k">Skill</span><span>${Math.round(Number(p.skill ?? 0))}%</span></div>
        <div class="kv-row"><span class="kv-k">Honesty</span><span>${Math.round(Number(p.honesty ?? 0))}%</span></div>
        <div class="kv-row"><span class="kv-k">Diligence</span><span>${Math.round(Number(p.diligence ?? 0))}%</span></div>
      </div>

      ${pathogenHtml}
      ${tiesHtml}
      ${diaryHtml}
    </div>`;
}

function renderLivingSummaryCardHtml(r, w) {
  const ls = r?.living_summary || (state.townDetail?.region_id === r?.id ? state.townDetail.summary : null);
  const hasTownPeople = state.townDetail?.region_id === r?.id && (state.townDetail.people || []).length > 0;
  if (!ls && !hasTownPeople) {
    return `
      <div class="card living-summary-card" data-region="${r.id}">
        <div class="card-head-row">
          <h3><span class="tip-term" data-tip="human_fsm">👤 Living Citizens &amp; Outbreaks</span></h3>
          <button type="button" class="tbtn accent" id="btn-meet-citizen" data-meet-region="${r.id}">[👤 Meet a Citizen]</button>
        </div>
        <div class="empty-hint">Zoom into ${esc(r.name)} or click [👤 Meet a Citizen] to follow individual walking residents and the 32×32 cellular biosphere.</div>
      </div>`;
  }

  const pop = ls?.population ?? (state.townDetail?.people?.length || 0);
  const sick = ls?.sick_count ?? 0;
  const avgMood = ls?.avg_mood != null ? Math.max(-100, Math.min(100, Math.round(Number(ls.avg_mood)))) : null;
  const avgMoodStr = avgMood != null ? (avgMood > 0 ? `+${avgMood}` : `${avgMood}`) : "—";
  const avgMoodCls = avgMood == null ? "" : avgMood < -20 ? "sem-crit" : avgMood < 10 ? "sem-warn" : "sem-ok";
  const healers = ls?.healers ?? 0;
  const builders = ls?.builders ?? 0;
  const activeIds = Array.isArray(ls?.active_strain_ids) ? ls.active_strain_ids : [];
  const strains = [
    ...(state.townDetail?.pathogen_strains || []),
    ...(w?.pathogen_strains || []),
  ];
  const activeStrains = activeIds
    .map((id) => strains.find((s) => s && s.id === id) || { id, name: `Strain #${id}` });

  const strainsHtml = activeStrains.length
    ? `<div class="living-strains">
        ${activeStrains.map((st) => `
          <span class="strain-pill" data-tip="pathogen_strain">
            ☣ ${esc(st.name)}${st.active_cases != null ? ` (${st.active_cases})` : ""}
          </span>`).join("")}
      </div>`
    : `<div class="living-healthy-line">✓ No active pathogen outbreaks in ${esc(r.name)}.</div>`;

  return `
    <div class="card living-summary-card ${sick > 0 ? "has-outbreak" : ""}" data-region="${r.id}">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="human_fsm">👤 Living Citizens &amp; Outbreaks</span></h3>
        <button type="button" class="tbtn accent" id="btn-meet-citizen" data-meet-region="${r.id}">[👤 Meet a Citizen]</button>
      </div>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="human_fsm">Residents</span><span><strong>${fmtInt(pop)}</strong></span></div>
        <div class="kv-row"><span class="kv-k" data-tip="pathogen_strain">Sick Now</span><span class="${sick > 0 ? "sem-crit" : "sem-ok"}">${sick > 0 ? `☣ ${sick}` : "0"}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="human_fsm">Avg Mood</span><span class="${avgMoodCls}">${avgMoodStr}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="human_fsm">Healers / Build</span><span>${healers} / ${builders}</span></div>
      </div>
      ${strainsHtml}
    </div>`;
}

function renderPathogenEcologyCardHtml(r, w) {
  const dedup = new Map();
  for (const s of [...(state.townDetail?.pathogen_strains || []), ...(w?.pathogen_strains || [])]) {
    if (s && s.id != null) dedup.set(s.id, s);
  }
  const allStrains = [...dedup.values()];
  const byId = new Map(allStrains.map((s) => [s.id, s]));
  const localIds = new Set(Array.isArray(r?.living_summary?.active_strain_ids) ? r.living_summary.active_strain_ids : []);

  const activeStrains = allStrains
    .filter((s) => (s.active_cases || 0) > 0 || localIds.has(s.id))
    .sort((a, b) => {
      const aLocal = localIds.has(a.id) ? 1 : 0;
      const bLocal = localIds.has(b.id) ? 1 : 0;
      if (bLocal !== aLocal) return bLocal - aLocal;
      return (b.active_cases || 0) - (a.active_cases || 0) || a.id - b.id;
    });

  let bodyHtml = "";
  if (activeStrains.length > 0) {
    bodyHtml = `<div class="pec-list">${activeStrains
      .slice(0, 5)
      .map((s) => {
        const isLocal = localIds.has(s.id);
        const parent = s.parent_strain != null && s.parent_strain > 0 ? byId.get(s.parent_strain) : null;
        const parentTag = parent
          ? `<span class="pec-lineage">↳ ${esc(parent.name)}</span>`
          : s.parent_strain != null && s.parent_strain > 0
          ? `<span class="pec-lineage">↳ Strain #${s.parent_strain}</span>`
          : `<span class="pec-lineage">◈ root</span>`;
        const icons = [
          Number(s.waterborne ?? 0) > 0 ? `<span class="pec-mode pec-water" title="Waterborne ${s.waterborne}">💧</span>` : "",
          Number(s.airborne ?? 0) > 0 ? `<span class="pec-mode pec-air" title="Airborne ${s.airborne}">🌬</span>` : "",
          s.salt_hardy ? `<span class="pec-mode pec-salt" title="Salt-Hardy">❖</span>` : "",
        ]
          .filter(Boolean)
          .join("");
        return `
          <div class="pec-row ${isLocal ? "pec-local" : ""}" data-tip="pathogen_strain">
            <div class="pec-row-top">
              <span class="pec-name-wrap">
                <strong>☣ ${esc(s.name)}</strong>
                ${isLocal ? `<span class="badge deceived">HERE</span>` : ""}
                ${icons}
              </span>
              <span class="pec-cases"><strong>${fmtInt(s.active_cases ?? 0)}</strong> active${s.total_cases != null ? ` / ${fmtInt(s.total_cases)}` : ""}</span>
            </div>
            <div class="pec-row-sub">
              ${parentTag}
              <span class="pec-origin">origin ${esc(regionName(s.origin_region))} · T${s.born_tick ?? 0}</span>
            </div>
          </div>`;
      })
      .join("")}</div>`;
  } else {
    const histNote = allStrains.length > 0
      ? ` (${allStrains.length} dormant historical strain${allStrains.length === 1 ? "" : "s"} archived)`
      : "";
    bodyHtml = `
      <div class="pec-calm" data-tip="biosphere_ca">
        <span class="pec-calm-dot"></span>
        <span>🌿 Healthy cellular ecology — GrainCrop, SaltReed &amp; AmberMycelia balanced${esc(histNote)}.</span>
      </div>`;
  }

  return `
    <div class="card pathogen-ecology-card ${activeStrains.length > 0 ? "has-active-strains" : ""}" data-region="${r.id}">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="pathogen_strain">☣ Pathogen &amp; Ecology Tracker</span></h3>
        <button type="button" class="jump-link" id="btn-inspect-full-lineage" data-open-tale="pathogens" data-tip="valley_tale">[📖 Full Lineage]</button>
      </div>
      ${bodyHtml}
    </div>`;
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
      const forgedDiffHtml = renderForgedLetterDiffHtml(co, false);
      courierCard = `
        <div class="card ${p.tampered ? "forged-dossier-card" : ""}">
          <div class="card-head-row">
            <h3>✉ Courier e${co.id} (${co.active ? "IN FLIGHT" : "DELIVERED"})</h3>
            <button class="tbtn" id="btn-view-letters">[All Letters →]</button>
          </div>
          <div class="kv-grid">
            <div class="kv-row"><span class="kv-k">From</span><span class="inline-heraldry">${heraldryCrestImg(p.claimed_sender, 16)}${esc(actorName(p.claimed_sender))}</span></div>
            <div class="kv-row"><span class="kv-k">To</span><span class="inline-heraldry">${heraldryCrestImg(p.intended_recipient, 16)}${esc(actorName(p.intended_recipient))}</span></div>
            <div class="kv-row"><span class="kv-k">Type</span><span>${co.is_bureaucratic ? "Bureaucratic" : "Diplomatic"}</span></div>
            <div class="kv-row"><span class="kv-k">Seal</span><span>${seal}</span></div>
          </div>
          <div style="margin-top:6px;color:var(--ochre);font-weight:700">${esc(p.subject || "(no subject)")}</div>
          ${forgedDiffHtml || `<div class="entry-item"><pre>${esc(p.body || "")}</pre></div>`}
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

  const workplaceCard = renderWorkplaceCard();

  if (!r) {
    el.innerHTML =
      navBar +
      workplaceCard +
      courierCard +
      (workplaceCard || courierCard ? "" : `<div class="empty-hint">Click any Region, Workplace, Citizen, or Courier on the map to inspect.</div>`);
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

  const regScars = Array.isArray(r.scars) ? r.scars : [];
  const statusStrip = `
    <div class="status-grid" data-region="${r.id}">
      <span class="hstatus hs-${fSt.cls}" data-tip="Food Days"><span class="hs-k">Food:</span> ${esc(fSt.label)}${fd != null ? ` (${fd}d)` : ""}</span>
      <span class="hstatus hs-${sSt.cls}" data-tip="Salinity"><span class="hs-k">Salinity:</span> ${esc(sSt.label)}</span>
      <span class="hstatus hs-${wSt.cls}" data-tip="Water Table"><span class="hs-k">Aquifer:</span> ${esc(wSt.label)}</span>
      <span class="hstatus hs-${uSt.cls}" data-tip="Unrest"><span class="hs-k">Unrest:</span> ${esc(uSt.label)}</span>
      <span class="hstatus hs-${fogSt.cls}" data-tip="price_fog"><span class="hs-k">Price Fog:</span> ${esc(fogSt.label)}</span>
      ${regScars.length > 0 ? `<span class="hstatus hs-scar" data-tip="world_scar">☈ ${regScars.length} WORLD SCAR${regScars.length > 1 ? "S" : ""}</span>` : ""}
      ${r.seized_by ? `<span class="hstatus hs-crit" data-tip="customs_seized">⚖ CUSTOMS SEIZED (${esc(r.seized_by.actor_name)})</span>` : ""}
      ${(r.contagion_ticks || 0) > 0 ? `<span class="hstatus hs-warn" style="border-color:#9e5ad4;background:#1c2614;color:#a8f06c" data-tip="contagion_outbreak">☣ SPORE CONTAGION (${r.contagion_ticks}t)</span>` : ""}
      ${state.lens === "god" && (r.secret_stash_food || 0) > 0 ? `<span class="hstatus hs-crit" data-tip="hidden_hoard">HOARD: ${fmtInt(r.secret_stash_food)}f</span>` : ""}
      ${r.governor?.plotting_coup ? `<span class="hstatus hs-crit" data-tip="✦">✦ COUP PLOT</span>` : ""}
    </div>`;

  // Optional Focused District Landmark Spotlight when user clicks a 16×16 District Building/Crowd/Scar
  let hotspotCard = "";
  const hs = state.selectedDistrictHotspot;
  if (hs && hs.regionId === r.id) {
    const hsSite = hs.siteId != null ? (r.sites || []).find((s) => s.id === hs.siteId) : null;
    const hsBioHtml = hsSite && (hsSite.biography || []).length
      ? `<div class="site-bio-timeline" data-tip="provenance"><div class="prov-head">LANDMARK CHRONICLE</div>${renderProvenanceRowsHtml(hsSite.biography)}</div>`
      : "";
    const openShelfBtn = hs.hotspotKind === "scriptorium"
      ? `<button class="jump-link" id="btn-hotspot-open-shelf">[▤ Open Scriptorium Shelf]</button>`
      : "";
    hotspotCard = `
      <div class="card hotspot-focus-card" data-region="${r.id}">
        <div class="card-head-row">
          <h3>⌖ ${esc(hs.label || "District Landmark")}</h3>
          <div style="display:flex;gap:5px;align-items:center">
            ${openShelfBtn}
            <button class="tbtn" id="btn-hotspot-clear">[×]</button>
          </div>
        </div>
        <div class="hotspot-live-text">${esc(hs.tooltipLive || hs.detail || "")}</div>
        ${hsBioHtml}
      </div>`;
  }

  // Dramatic Crimson/Amber Permanent World Scars Block
  const scarsCard = regScars.length
    ? `
      <div class="card scar-block-card" data-region="${r.id}">
        <div class="card-head-row">
          <h3><span class="tip-term" data-tip="world_scar">☈ Permanent World Scars (${regScars.length})</span></h3>
          <span class="badge scar-perm-tag">IRREVERSIBLE</span>
        </div>
        <div class="scar-list">
          ${regScars.map((sc) => {
            const info = getScarInfo(sc.kind);
            return `
              <div class="scar-item ${info.cls}" data-tip="${esc(sc.kind)}">
                <div class="scar-item-head">
                  <span class="scar-item-title">${info.icon} ${esc(info.label)}</span>
                  <span class="scar-tick-pill">t${sc.formed_tick ?? "?"}</span>
                </div>
                <div class="scar-item-effect">${esc(info.effect)}</div>
                ${sc.summary ? `<div class="scar-item-summary">${esc(sc.summary)}</div>` : ""}
              </div>`;
          }).join("")}
        </div>
      </div>`
    : "";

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
        <div class="kv-row"><span class="kv-k" data-tip="inflation">$Spore / Inf</span><span>$${mkt.spores_price.toFixed(2)} · <span class="${formatInflationInline(mkt.inflation_ema, true).cls}">${formatInflationInline(mkt.inflation_ema, true).text}</span></span></div>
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

  // Governor & Region Officials with Layered 24×24 Portraits, Relationships & Episodic Memory Timeline
  const regionColor = actorColor(r.controller);
  const allOfficials = [];
  if (r.governor) {
    allOfficials.push({ ...r.governor, office: r.governor.office || "governor", isPrimaryGov: true });
  }
  for (const c of r.officials || []) {
    if (!r.governor || c.id !== r.governor.id) {
      allOfficials.push(c);
    }
  }

  const renderOfficialCard = (c) => {
    const pUrl = officialPortraitUrl(c, regionColor, r.controller);
    const officeLbl = String(c.office || "official").replaceAll("_", " ").toUpperCase();
    const stash = c.secret_food_stash ?? 0;
    const hoardPill = state.lens === "god" && stash > 0
      ? `<span class="badge coup" data-tip="secret_stash">HOARD: ${fmtInt(stash)}f</span>`
      : "";
    const coupPill = c.plotting_coup
      ? `<span class="badge coup" data-tip="✦">✦ COUP PLOT</span>`
      : "";
    const vendPill = c.has_vendetta
      ? `<span class="badge rel-vendetta" data-tip="blood_vendetta">⚔ VENDETTA</span>`
      : "";

    const rels = getCharacterRelations(c.id, w);
    const relsHtml = rels.length
      ? `<div class="official-rels">${rels.map((rel) => {
          const arrow = rel.direction === "out" ? "→" : "←";
          const detail = `${c.name} [${rel.tag}] ${arrow} ${rel.otherName} (intensity ${Number(rel.intensity).toFixed(2)}, since t${rel.sinceTick})`;
          return `<span class="badge ${rel.cls}" data-tip="${esc(rel.tip)}" data-tip-detail="${esc(detail)}">${rel.glyph} ${esc(rel.tag)} ${arrow} ${esc(rel.otherName)}</span>`;
        }).join("")}</div>`
      : "";

    const mems = Array.isArray(c.memories) ? c.memories.slice().reverse() : [];
    const memHtml = mems.length
      ? `<div class="memory-timeline" data-tip="character_memory">
          <div class="mem-head">EPISODIC MEMORY (${mems.length})</div>
          ${mems.map((m) => `
            <div class="mem-row ${memoryKindClass(m.kind)}">
              <span class="mem-tick">t${m.tick ?? "?"}</span>
              <span class="mem-sep">·</span>
              <span class="mem-kind">${esc(formatMemoryKind(m.kind))}:</span>
              <span class="mem-text">${esc(m.summary || "")}</span>
            </div>`).join("")}
        </div>`
      : "";

    return `
      <div class="official-card ${c.plotting_coup || c.has_vendetta ? "official-hostile" : ""}">
        <div class="official-top">
          <img class="portrait-img portrait-36" src="${pUrl}" width="36" height="36" alt="${esc(c.name)}" title="${esc(c.name)} (${esc(officeLbl)})" />
          <div class="official-meta">
            <div class="official-name-row">
              <strong class="official-name">${esc(c.name)}</strong>
              <span class="badge official-role">${esc(officeLbl)}</span>
              ${c.person_id != null ? `<button type="button" class="official-resident-pill" data-visit-region="${r.id}" data-visit-person="${c.person_id}" data-tip="human_fsm" title="Zoom into ${esc(r.name)} and open ${esc(c.name)}'s Citizen Life Card">[👤 Resident]</button>` : ""}
              <span class="official-id">e${c.id}</span>
            </div>
            <div class="official-badges">
              ${coupPill}${vendPill}${hoardPill}
              ${!coupPill && !vendPill ? `<span class="badge ok">${c.alive === false ? "DECEASED" : "SERVING"}</span>` : ""}
            </div>
          </div>
        </div>
        ${relsHtml}
        <div class="kv-grid" style="margin-top:5px">
          <div class="kv-row"><span class="kv-k" data-tip="Loyalty">Loyalty</span><span>${loyaltyBar(c.loyalty)}</span></div>
          <div class="kv-row"><span class="kv-k" data-tip="Greed">Greed</span><span>${riskTraitBar(c.greed, "GREEDY")}</span></div>
          ${c.ambition != null ? `<div class="kv-row"><span class="kv-k" data-tip="Ambition">Ambition</span><span>${riskTraitBar(c.ambition, "AMBITIOUS")}</span></div>` : ""}
          <div class="kv-row"><span class="kv-k" data-tip="Audit Fear">Audit Fear</span><span>${riskTraitBar(c.audit_fear, "TERRIFIED")}</span></div>
        </div>
        ${memHtml}
      </div>`;
  };

  const govHtml = allOfficials.length
    ? allOfficials.map(renderOfficialCard).join("")
    : `<div class="empty-hint">No governor or officials appointed.</div>`;

  const charterCard = renderDistrictCharterCardHtml(r);
  const sectsCard = renderMutatingSectsCardHtml(r, w);
  const automatonCard = renderAutomatonCardHtml(w, {
    filterActorId: r.controller ?? null,
    filterRegionId: r.id,
  });
  const citizenLifeCard = renderCitizenLifeCardHtml(r);
  const livingSummaryCard = renderLivingSummaryCardHtml(r, w);
  const pathogenEcologyCard = renderPathogenEcologyCardHtml(r, w);

  el.innerHTML = `
    ${navBar}
    ${workplaceCard}
    ${citizenLifeCard}
    ${courierCard}
    ${hotspotCard}
    ${livingSummaryCard}
    ${pathogenEcologyCard}
    <div class="card" data-region="${r.id}">
      <div class="card-head-row">
        <h3>⌂ ${esc(r.name)} (e${r.id})</h3>
        <span class="inline-heraldry" style="color:${actorColor(r.controller)};font-weight:700">${heraldryCrestImg(r.controller, 18)}${esc(actorShortName(r.controller))}</span>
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
    ${charterCard}
    ${sectsCard}
    ${automatonCard}
    ${scarsCard}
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
      <h3><span class="tip-term" data-tip="provenance">Sites, Biographies &amp; Estates</span></h3>
      ${(r.sites || []).map((s) => {
        const gTip = s.kind === "sluice" ? "≡" : s.kind === "archive" ? "▤" : s.kind === "shrine" ? "†" : s.kind === "ruin" || s.kind === "vault" ? "Ω" : "⌂";
        const bio = Array.isArray(s.biography) ? s.biography : [];
        const bioHtml = bio.length
          ? `<div class="site-bio-timeline" data-tip="provenance">
              <div class="prov-head">SITE BIOGRAPHY (${bio.length})</div>
              ${renderProvenanceRowsHtml(bio)}
            </div>`
          : "";
        return `
          <div class="site-entry">
            <div class="kv-row">
              <span class="kv-k" data-tip="${gTip}">${esc(s.name)} (e${s.id})</span>
              <span>${esc(s.kind)} · ${microBar(s.integrity, s.integrity.toFixed(2), s.integrity < 0.45 ? "FAILING" : "", s.integrity < 0.45 ? "crit" : s.integrity < 0.7 ? "warn" : "ok", 5)}</span>
            </div>
            ${bioHtml}
          </div>`;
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
  const hsClear = $("btn-hotspot-clear");
  if (hsClear) {
    hsClear.onclick = () => {
      state.selectedDistrictHotspot = null;
      renderInspectTab();
    };
  }
  const hsShelf = $("btn-hotspot-open-shelf");
  if (hsShelf && r) {
    hsShelf.onclick = () => {
      const arch = (state.world?.archives || []).find((a) => a.region_id === r.id);
      if (arch && (arch.entries || []).length > 0) {
        state.selectedScrollKey = `${arch.id}:${arch.entries[0].entry_id}`;
      }
      switchTab("archives");
      renderArchivesTab();
    };
  }
  const inspectEl = $("tab-inspect");
  if (inspectEl) {
    for (const jBtn of inspectEl.querySelectorAll("[data-jump-region]")) {
      jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
    }
    const wpCenter = $("btn-workplace-center");
    if (wpCenter && state.workplaceDetail) {
      wpCenter.onclick = () => {
        const wp = state.workplaceDetail;
        if (wp && wp.x != null && wp.y != null) {
          if (state.view !== "world") {
            state.view = "world";
            updateChips();
            updateZoomBreadcrumb();
            renderStage();
          }
          const vp = ensureWorldViewport();
          if (vp) {
            vp.resize();
            vp.setSelectedWorkplace(wp.id);
            vp.flyTo(wp.x, wp.y, Math.max(1.85, vp.cam.zoom), wp.name || wp.kind_label || "");
          }
        }
      };
    }
    const wpBack = $("btn-workplace-back");
    if (wpBack) {
      wpBack.onclick = () => {
        state.selectedWorkplaceId = null;
        state.workplaceDetail = null;
        worldViewport?.setSelectedWorkplace(null);
        renderInspectTab();
      };
    }
    for (const wBtn of inspectEl.querySelectorAll(".worker-roster-row[data-wp-worker-id]")) {
      wBtn.onclick = () => {
        const pid = Number(wBtn.dataset.wpWorkerId);
        const ridRaw = wBtn.dataset.wpWorkerRegion;
        const rid = ridRaw !== "" && Number.isFinite(Number(ridRaw)) ? Number(ridRaw) : (state.workplaceDetail?.region_id ?? r?.id ?? null);
        const wx = Number(wBtn.dataset.wpWorkerX);
        const wy = Number(wBtn.dataset.wpWorkerY);
        if (!Number.isFinite(pid)) return;
        if (Number.isFinite(wx) && Number.isFinite(wy)) {
          flyToWorld(wx, wy, 2.15, wBtn.querySelector(".wr-name")?.textContent || "", rid, pid, null);
        } else {
          selectWorldCitizen(rid, pid);
        }
      };
    }
    const visitWp = $("btn-citizen-visit-workplace");
    if (visitWp) {
      visitWp.onclick = () => {
        const wid = Number(visitWp.dataset.workplaceId);
        if (Number.isFinite(wid)) {
          selectWorkplace(wid, { fly: true });
        }
      };
    }
    const citBack = $("btn-citizen-back");
    if (citBack) {
      citBack.onclick = () => {
        state.selectedPersonId = null;
        isoViewport?.setSelectedPerson(null);
        worldViewport?.setSelectedPerson(null);
        renderInspectTab();
      };
    }
    for (const tBtn of inspectEl.querySelectorAll("[data-select-person]")) {
      tBtn.onclick = () => {
        const pid = Number(tBtn.dataset.selectPerson);
        if (Number.isFinite(pid)) selectCitizenById(pid);
      };
    }
    const meetBtn = $("btn-meet-citizen");
    if (meetBtn) {
      meetBtn.onclick = () => {
        const rid = Number(meetBtn.dataset.meetRegion);
        meetCitizenInRegion(Number.isFinite(rid) ? rid : r?.id);
      };
    }
    for (const vBtn of inspectEl.querySelectorAll("[data-visit-person]")) {
      vBtn.onclick = (ev) => {
        ev.stopPropagation();
        const rid = Number(vBtn.dataset.visitRegion);
        const pid = Number(vBtn.dataset.visitPerson);
        if (Number.isFinite(pid)) {
          visitCitizen(Number.isFinite(rid) ? rid : r?.id, pid);
        }
      };
    }
    for (const tLink of inspectEl.querySelectorAll("[data-open-tale]")) {
      tLink.onclick = (ev) => {
        ev.stopPropagation();
        window.SiltTale?.open(tLink.dataset.openTale || "pathogens");
      };
    }
  }
}

// === [PLOTS] TAB: VISUAL CONSPIRACY CORKBOARD + VENDETTAS, LEAKS & COVER-UPS ===
function collectConspiracyCharacters(w) {
  const byId = new Map();
  for (const c of w.characters || []) {
    byId.set(c.id, { ...c });
  }
  for (const r of w.regions || []) {
    const pushFromReg = (raw, officeFallback) => {
      if (!raw || raw.id == null) return;
      const prev = byId.get(raw.id) || {};
      byId.set(raw.id, {
        ...prev,
        ...raw,
        office: raw.office || prev.office || officeFallback,
        home_actor_id: prev.home_actor_id ?? r.controller,
        location_region_id: prev.location_region_id ?? r.id,
      });
    };
    if (r.governor) pushFromReg(r.governor, "governor");
    for (const o of r.officials || []) pushFromReg(o, "official");
  }
  return [...byId.values()];
}

function collectRecentLeaks(w) {
  const curTick = w.tick ?? 0;
  const evs = getMergedEvents()
    .filter((ev) => {
      const k = String(ev?.kind || "").toLowerCase();
      return (k === "intel_leaked" || k === "intelleaked") && (curTick - (ev.tick ?? curTick)) <= 60;
    })
    .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0))
    .slice(0, 8);

  return evs.map((ev) => {
    const p = (ev.payload && typeof ev.payload === "object") ? ev.payload : {};
    const sec = Array.isArray(ev.secondary_entities) ? ev.secondary_entities : [];
    const leakerId = typeof p.leaker === "number"
      ? p.leaker
      : typeof p.character === "number"
      ? p.character
      : typeof ev.primary_entity === "number" && !regionById(ev.primary_entity)
      ? ev.primary_entity
      : null;
    const regionId = extractRegionIdFromEvent(ev)
      ?? (sec.find((id) => regionById(id) != null) ?? null);
    let toActorId = typeof p.to_actor === "number"
      ? p.to_actor
      : typeof p.recipient === "number"
      ? p.recipient
      : typeof p.to === "number"
      ? p.to
      : null;
    if (toActorId == null) {
      toActorId = sec.find((id) => (w.actors || []).some((a) => a.id === id)) ?? null;
    }
    return {
      tick: ev.tick ?? curTick,
      leakerId,
      regionId,
      toActorId,
      narration: narrateEvent(ev),
    };
  });
}

function buildCorkboardSvg(w, allChars, activeRels, recentLeaks) {
  const W = 380;
  const H = 258;
  const charById = new Map(allChars.map((c) => [c.id, c]));
  const actorById = new Map((w.actors || []).map((a) => [a.id, a]));

  // Score officials for corkboard visibility (most dramatic conspirators first)
  const relCountByChar = new Map();
  for (const e of activeRels) {
    relCountByChar.set(e.from, (relCountByChar.get(e.from) || 0) + 1);
    if (charById.has(e.to)) relCountByChar.set(e.to, (relCountByChar.get(e.to) || 0) + 1);
  }
  const leakCharIds = new Set(recentLeaks.map((l) => l.leakerId).filter((x) => x != null));

  const scoredChars = allChars
    .map((c) => {
      let score = 0;
      if (c.has_vendetta) score += 110;
      if (c.plotting_coup) score += 95;
      if (leakCharIds.has(c.id)) score += 80;
      if ((c.secret_food_stash || 0) > 0) score += 60;
      score += (relCountByChar.get(c.id) || 0) * 32;
      if ((c.audit_fear || 0) > 0.55) score += 16;
      if ((c.loyalty ?? 1) < 0.45) score += 14;
      return { c, score };
    })
    .sort((a, b) => b.score - a.score || a.c.id - b.c.id);

  let boardChars = scoredChars.filter((x) => x.score > 0).slice(0, 6).map((x) => x.c);
  if (!boardChars.length) {
    boardChars = scoredChars.slice(0, 4).map((x) => x.c);
  }
  const boardCharSet = new Set(boardChars.map((c) => c.id));

  // Sovereigns implicated on the corkboard
  const actorIds = new Set();
  for (const c of boardChars) {
    if (c.home_actor_id != null && actorById.has(c.home_actor_id)) actorIds.add(c.home_actor_id);
  }
  for (const e of activeRels) {
    if (actorById.has(e.to) && boardCharSet.has(e.from)) actorIds.add(e.to);
  }
  for (const lk of recentLeaks) {
    if (lk.toActorId != null && actorById.has(lk.toActorId)) actorIds.add(lk.toActorId);
  }
  for (const a of w.actors || []) {
    if (actorIds.size >= 5) break;
    if (a.active !== false) actorIds.add(a.id);
  }
  const boardActors = [...actorIds].slice(0, 5).map((id) => actorById.get(id)).filter(Boolean);

  // Regions implicated on the corkboard
  const regionIds = new Set();
  for (const c of boardChars) {
    if (c.location_region_id != null && regionById(c.location_region_id)) regionIds.add(c.location_region_id);
  }
  for (const lk of recentLeaks) {
    if (lk.regionId != null && regionById(lk.regionId)) regionIds.add(lk.regionId);
  }
  for (const r of w.regions || []) {
    if (regionIds.size >= 6) break;
    if (r.governor?.plotting_coup || (r.secret_stash_food || 0) > 0) regionIds.add(r.id);
  }
  const boardRegions = [...regionIds].slice(0, 6).map((id) => regionById(id)).filter(Boolean);

  // Coordinate placement across 3 clean horizontal tiers
  const spreadX = (count, pad = 44) => {
    if (count <= 0) return [];
    if (count === 1) return [W / 2];
    const span = W - pad * 2;
    return Array.from({ length: count }, (_, i) => Math.round(pad + (span * i) / (count - 1)));
  };

  const posActor = new Map();
  const axList = spreadX(boardActors.length, 50);
  boardActors.forEach((a, i) => posActor.set(a.id, { x: axList[i], y: 38 }));

  const posChar = new Map();
  const cxList = spreadX(boardChars.length, 42);
  boardChars.forEach((c, i) => posChar.set(c.id, { x: cxList[i], y: 128 }));

  const posReg = new Map();
  const rxList = spreadX(boardRegions.length, 44);
  boardRegions.forEach((r, i) => posReg.set(r.id, { x: rxList[i], y: 218 }));

  const edges = [];
  const edgeDedup = new Set();
  const pushEdge = (key, html) => {
    if (edgeDedup.has(key)) return;
    edgeDedup.add(key);
    edges.push(html);
  };

  const shortLbl = (s, n = 11) => {
    const str = String(s || "");
    return str.length > n ? `${str.slice(0, n - 1)}…` : str;
  };

  // 1. Relationship Edges: VENDETTA (crimson dashed) & KIN / PROTEGE (cyan dotted)
  for (const e of activeRels) {
    const p1 = posChar.get(e.from);
    if (!p1) continue;
    const p2 = posActor.get(e.to) || posChar.get(e.to) || posReg.get(e.to);
    if (!p2) continue;
    const kind = String(e.kind || "").toLowerCase();
    const sameTier = Math.abs(p1.y - p2.y) < 5;

    if (kind === "vendetta") {
      const mx = (p1.x + p2.x) / 2;
      const my = sameTier ? p1.y - 32 : (p1.y + p2.y) / 2;
      const d = sameTier
        ? `M ${p1.x} ${p1.y - 14} Q ${mx} ${my} ${p2.x} ${p2.y - 14}`
        : `M ${p1.x} ${p1.y} Q ${mx + 14} ${my} ${p2.x} ${p2.y}`;
      const detail = `VENDETTA: ${e.from_name} swore vengeance against ${e.to_name} (intensity ${Number(e.intensity ?? 1).toFixed(2)}, since t${e.since_tick ?? "?"})`;
      pushEdge(
        `vend:${e.from}:${e.to}`,
        `<path class="cb-edge cb-vendetta" d="${d}" fill="none" stroke="#ff4b45" stroke-width="1.9" stroke-dasharray="5,3" data-tip="blood_vendetta" data-tip-detail="${esc(detail)}" />`
      );
    } else if (kind === "kin" || kind === "protege") {
      const mx = (p1.x + p2.x) / 2;
      const my = sameTier ? p1.y - 34 : (p1.y + p2.y) / 2;
      const d = sameTier
        ? `M ${p1.x} ${p1.y - 14} Q ${mx} ${my} ${p2.x} ${p2.y - 14}`
        : `M ${p1.x} ${p1.y} Q ${mx - 12} ${my} ${p2.x} ${p2.y}`;
      const detail = `${kind.toUpperCase()}: ${e.from_name} ↔ ${e.to_name} (since t${e.since_tick ?? "?"})`;
      pushEdge(
        `kin:${Math.min(e.from, e.to)}:${Math.max(e.from, e.to)}:${kind}`,
        `<path class="cb-edge cb-kin" d="${d}" fill="none" stroke="#5ce1e6" stroke-width="1.6" stroke-dasharray="2,3" data-tip="kin_bond" data-tip-detail="${esc(detail)}" />`
      );
    }
  }

  // 2. COUP PLOT strings (purple solid) & SKIMMING HOARD strings (amber solid)
  for (const c of boardChars) {
    const pc = posChar.get(c.id);
    if (!pc) continue;
    const pa = posActor.get(c.home_actor_id);
    const pr = posReg.get(c.location_region_id);

    if (c.plotting_coup) {
      if (pa) {
        const detail = `COUP PLOT: ${c.name} is plotting against ${actorShortName(c.home_actor_id)} (loyalty ${Number(c.loyalty ?? 0).toFixed(2)})`;
        pushEdge(
          `coup-a:${c.id}:${c.home_actor_id}`,
          `<line class="cb-edge cb-coup" x1="${pc.x}" y1="${pc.y}" x2="${pa.x}" y2="${pa.y}" stroke="#c078ff" stroke-width="2" data-tip="✦" data-tip-detail="${esc(detail)}" />`
        );
      }
      if (pr) {
        const detail = `COUP PLOT: ${c.name} preparing secession in ${regionName(c.location_region_id)}`;
        pushEdge(
          `coup-r:${c.id}:${c.location_region_id}`,
          `<line class="cb-edge cb-coup" x1="${pc.x}" y1="${pc.y}" x2="${pr.x}" y2="${pr.y}" stroke="#c078ff" stroke-width="1.8" data-tip="✦" data-tip-detail="${esc(detail)}" />`
        );
      }
    }

    if ((c.secret_food_stash || 0) > 0 && pr) {
      const mx = Math.round((pc.x + pr.x) / 2);
      const my = Math.round((pc.y + pr.y) / 2);
      const detail = `SKIMMING HOARD: ${c.name} holds ${fmtInt(c.secret_food_stash)}f hidden food in ${regionName(c.location_region_id)}`;
      pushEdge(
        `hoard:${c.id}:${c.location_region_id}`,
        `<g data-tip="secret_stash" data-tip-detail="${esc(detail)}">
          <line class="cb-edge cb-hoard" x1="${pc.x}" y1="${pc.y}" x2="${pr.x}" y2="${pr.y}" stroke="#f0c451" stroke-width="1.7" />
          <rect x="${mx - 13}" y="${my - 6}" width="26" height="11" fill="#1b1409" stroke="#f0c451" stroke-width="0.8" />
          <text x="${mx}" y="${my + 2.5}" text-anchor="middle" fill="#ffe08a" font-size="7.2" font-family="monospace">${fmtInt(c.secret_food_stash)}f</text>
        </g>`
      );
    }

    // Subtle fealty tether if official has no hotter edge to their sovereign
    if (pa && !c.plotting_coup && !c.has_vendetta) {
      pushEdge(
        `fealty:${c.id}:${c.home_actor_id}`,
        `<line x1="${pc.x}" y1="${pc.y}" x2="${pa.x}" y2="${pa.y}" stroke="#3b3125" stroke-width="0.9" stroke-opacity="0.7" />`
      );
    }
    if (pr && !c.plotting_coup && (c.secret_food_stash || 0) <= 0) {
      pushEdge(
        `post:${c.id}:${c.location_region_id}`,
        `<line x1="${pc.x}" y1="${pc.y}" x2="${pr.x}" y2="${pr.y}" stroke="#332b21" stroke-width="0.9" stroke-opacity="0.65" />`
      );
    }
  }

  // 3. INTEL LEAK strings (emerald dashed)
  for (const lk of recentLeaks) {
    const pSrc = (lk.leakerId != null ? posChar.get(lk.leakerId) : null) || (lk.regionId != null ? posReg.get(lk.regionId) : null);
    const pDst = lk.toActorId != null ? posActor.get(lk.toActorId) : null;
    if (!pSrc || !pDst) continue;
    const mx = (pSrc.x + pDst.x) / 2 - 18;
    const my = (pSrc.y + pDst.y) / 2;
    pushEdge(
      `leak:${lk.leakerId ?? lk.regionId}:${lk.toActorId}`,
      `<path class="cb-edge cb-leak" d="M ${pSrc.x} ${pSrc.y} Q ${mx} ${my} ${pDst.x} ${pDst.y}" fill="none" stroke="#5ee89c" stroke-width="1.9" stroke-dasharray="4,2" data-tip="intel_leak" data-tip-detail="${esc(lk.narration)}" />`
    );
  }

  // Render Nodes
  const nodes = [];

  // Tier 1: Sovereigns
  for (const a of boardActors) {
    const pt = posActor.get(a.id);
    const col = actorColor(a.id);
    const rSt = getRealmStatus(a, w);
    const pUrl = sovereignPortraitUrl(a, rSt);
    const firstReg = (w.regions || []).find((r) => r.controller === a.id);
    nodes.push(`
      <g class="cb-node cb-actor" data-cb-actor="${a.id}" ${firstReg ? `data-cb-region="${firstReg.id}"` : ""} data-actor-id="${a.id}" data-tip="realm_status">
        <rect x="${pt.x - 15}" y="${pt.y - 15}" width="30" height="30" fill="#16120d" stroke="${col}" stroke-width="1.8" />
        <image href="${pUrl}" x="${pt.x - 13}" y="${pt.y - 13}" width="26" height="26" style="image-rendering:pixelated" />
        <circle cx="${pt.x}" cy="${pt.y - 15}" r="2.6" fill="#e09a3e" stroke="#0b0a08" stroke-width="0.9" />
        <text x="${pt.x}" y="${pt.y + 24}" text-anchor="middle" fill="${col}" font-size="8" font-weight="700" font-family="monospace">${esc(shortLbl(a.name, 12))}</text>
      </g>`);
  }

  // Tier 2: Officials / Conspirators
  for (const c of boardChars) {
    const pt = posChar.get(c.id);
    const col = actorColor(c.home_actor_id);
    const pUrl = officialPortraitUrl(c, col);
    const frameCol = c.has_vendetta
      ? "#ff4b45"
      : c.plotting_coup
      ? "#c078ff"
      : (c.secret_food_stash || 0) > 0
      ? "#f0c451"
      : "#6b5d49";
    const pinCol = c.has_vendetta ? "#ff4b45" : c.plotting_coup ? "#c078ff" : "#5ce1e6";
    const tipKey = c.has_vendetta ? "blood_vendetta" : c.plotting_coup ? "✦" : (c.secret_food_stash || 0) > 0 ? "secret_stash" : "character_memory";
    const detail = `${c.name} (${c.office || "official"}) in ${regionName(c.location_region_id)} · L:${Number(c.loyalty ?? 0).toFixed(2)} G:${Number(c.greed ?? 0).toFixed(2)} F:${Number(c.audit_fear ?? 0).toFixed(2)}${(c.secret_food_stash || 0) > 0 ? ` · Hoard ${fmtInt(c.secret_food_stash)}f` : ""}`;
    nodes.push(`
      <g class="cb-node cb-official" ${c.location_region_id != null ? `data-cb-region="${c.location_region_id}" data-region="${c.location_region_id}"` : ""} data-tip="${esc(tipKey)}" data-tip-detail="${esc(detail)}">
        <rect x="${pt.x - 16}" y="${pt.y - 16}" width="32" height="32" fill="#14100b" stroke="${frameCol}" stroke-width="${c.has_vendetta || c.plotting_coup ? "2" : "1.4"}" />
        <image href="${pUrl}" x="${pt.x - 14}" y="${pt.y - 14}" width="28" height="28" style="image-rendering:pixelated" />
        <circle cx="${pt.x}" cy="${pt.y - 16}" r="2.6" fill="${pinCol}" stroke="#0b0a08" stroke-width="0.9" />
        <text x="${pt.x}" y="${pt.y + 25}" text-anchor="middle" fill="#efe4ce" font-size="7.8" font-weight="700" font-family="monospace">${esc(shortLbl(c.name, 11))}</text>
      </g>`);
  }

  // Tier 3: Implicated Regions
  for (const r of boardRegions) {
    const pt = posReg.get(r.id);
    const col = actorColor(r.controller);
    const hasHoard = (r.secret_stash_food || 0) > 0;
    const hasCoup = Boolean(r.governor?.plotting_coup);
    const strokeCol = hasCoup ? "#c078ff" : hasHoard ? "#f0c451" : col;
    nodes.push(`
      <g class="cb-node cb-region" data-cb-region="${r.id}" data-region="${r.id}" data-tip="⌂">
        <rect x="${pt.x - 24}" y="${pt.y - 12}" width="48" height="22" fill="#18130d" stroke="${strokeCol}" stroke-width="1.3" />
        <circle cx="${pt.x}" cy="${pt.y - 12}" r="2.2" fill="#9a8e79" stroke="#0b0a08" stroke-width="0.8" />
        <text x="${pt.x}" y="${pt.y + 2}" text-anchor="middle" fill="#e8dec8" font-size="7.6" font-family="monospace">⌂ ${esc(shortLbl(r.name, 7))}</text>
      </g>`);
  }

  const hotEdgeCount = activeRels.length + recentLeaks.length + boardChars.filter((c) => c.plotting_coup || (c.secret_food_stash || 0) > 0).length;
  const statusLine = hotEdgeCount > 0
    ? `${hotEdgeCount} ACTIVE THREAD${hotEdgeCount === 1 ? "" : "S"} · CLICK NODE TO INSPECT`
    : "COURT QUIET · CLICK ANY NODE TO INSPECT";

  return `
    <div class="corkboard-card">
      <div class="corkboard-head">
        <span>┌─ CONSPIRACY CORKBOARD ─┐</span>
        <span class="corkboard-meta">${esc(statusLine)}</span>
      </div>
      <div class="corkboard-svg-wrap">
        <svg class="corkboard-svg" viewBox="0 0 ${W} ${H}" preserveAspectRatio="xMidYMid meet">
          <defs>
            <pattern id="cb-grid" width="14" height="14" patternUnits="userSpaceOnUse">
              <circle cx="2" cy="2" r="0.7" fill="#32281c" />
            </pattern>
          </defs>
          <rect x="0" y="0" width="${W}" height="${H}" fill="#120e0a" />
          <rect x="0" y="0" width="${W}" height="${H}" fill="url(#cb-grid)" />
          <rect x="3" y="3" width="${W - 6}" height="${H - 6}" fill="none" stroke="#3c3022" stroke-width="1" />
          <text x="9" y="15" fill="#70624f" font-size="7" font-family="monospace">SOVEREIGNS</text>
          <text x="9" y="103" fill="#70624f" font-size="7" font-family="monospace">OFFICIALS</text>
          <text x="9" y="196" fill="#70624f" font-size="7" font-family="monospace">PROVINCES</text>
          ${edges.join("")}
          ${nodes.join("")}
        </svg>
      </div>
      <div class="corkboard-legend">
        <span class="cbl-item" data-tip="blood_vendetta"><span class="cbl-line cbl-vendetta"></span>VENDETTA</span>
        <span class="cbl-item" data-tip="✦"><span class="cbl-line cbl-coup"></span>COUP</span>
        <span class="cbl-item" data-tip="secret_stash"><span class="cbl-line cbl-hoard"></span>HOARD</span>
        <span class="cbl-item" data-tip="kin_bond"><span class="cbl-line cbl-kin"></span>KIN/PROT</span>
        <span class="cbl-item" data-tip="intel_leak"><span class="cbl-line cbl-leak"></span>LEAK</span>
      </div>
    </div>`;
}

function renderConspiracyTab() {
  const el = $("tab-conspiracy");
  const w = state.world;
  if (!w) return;

  const allChars = collectConspiracyCharacters(w);
  const charById = new Map(allChars.map((c) => [c.id, c]));
  const activeRels = (w.relationships || []).filter((e) => e.from_alive !== false);
  const recentLeaks = collectRecentLeaks(w);

  const corkboardHtml = buildCorkboardSvg(w, allChars, activeRels, recentLeaks);

  // 1. Vendettas & Intel Leaks
  const vendettas = activeRels
    .filter((e) => String(e.kind || "").toLowerCase() === "vendetta")
    .map((e) => {
      const c = charById.get(e.from);
      const rid = e.from_region ?? c?.location_region_id;
      const pUrl = c ? officialPortraitUrl(c, actorColor(c.home_actor_id)) : "";
      return `
        <div class="entry-item deceived" ${rid != null ? `data-region="${rid}"` : ""}>
          <div class="plot-row">
            ${pUrl ? `<img class="portrait-img portrait-28" src="${pUrl}" width="28" height="28" alt="${esc(e.from_name)}" />` : ""}
            <div class="plot-row-body">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
                <span><strong class="tip-term" data-tip="blood_vendetta">⚔ ${esc(e.from_name)}</strong> → ${esc(e.to_name)}</span>
                ${rid != null && regionById(rid) ? `<button class="jump-link" data-jump-region="${rid}">[→ ${esc(regionName(rid))}]</button>` : ""}
              </div>
              <div style="color:var(--muted);margin-top:2px">intensity=${Number(e.intensity ?? 1).toFixed(2)} · sworn t${e.since_tick ?? "?"}</div>
            </div>
          </div>
        </div>`;
    })
    .join("");

  const leaksHtml = recentLeaks
    .map((lk) => `
      <div class="entry-item plot-leak" ${lk.regionId != null ? `data-region="${lk.regionId}"` : ""}>
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <span><strong class="tip-term" data-tip="intel_leak">◈ T${lk.tick}</strong> ${esc(lk.narration)}</span>
          ${lk.regionId != null && regionById(lk.regionId) ? `<button class="jump-link" data-jump-region="${lk.regionId}">[→]</button>` : ""}
        </div>
      </div>`)
    .join("");

  // 2. Active Coup Plots, Cover-Ups & Hoards
  const plotters = (w.regions || [])
    .filter((r) => r.governor?.plotting_coup)
    .map((r) => {
      const pUrl = officialPortraitUrl(r.governor, actorColor(r.controller));
      return `
        <div class="entry-item deceived" data-region="${r.id}">
          <div class="plot-row">
            <img class="portrait-img portrait-28" src="${pUrl}" width="28" height="28" alt="${esc(r.governor.name)}" />
            <div class="plot-row-body">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
                <span><strong class="tip-term" data-tip="✦">✦ ${esc(r.governor.name)}</strong> in ${esc(r.name)}</span>
                <button class="jump-link" data-jump-region="${r.id}">[→ Inspect]</button>
              </div>
              <div style="color:var(--muted);margin-top:2px">loyalty=${r.governor.loyalty.toFixed(2)} · ambition=${r.governor.ambition.toFixed(2)} · fear=${r.governor.audit_fear.toFixed(2)}</div>
            </div>
          </div>
        </div>`;
    })
    .join("");

  const hoarders = allChars
    .filter((c) => (c.secret_food_stash || 0) > 0)
    .sort((a, b) => (b.secret_food_stash || 0) - (a.secret_food_stash || 0))
    .map((c) => {
      const pUrl = officialPortraitUrl(c, actorColor(c.home_actor_id));
      const rid = c.location_region_id;
      return `
        <div class="entry-item historic" ${rid != null ? `data-region="${rid}"` : ""}>
          <div class="plot-row">
            <img class="portrait-img portrait-28" src="${pUrl}" width="28" height="28" alt="${esc(c.name)}" />
            <div class="plot-row-body">
              <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
                <span><strong class="tip-term" data-tip="secret_stash">${esc(c.name)}</strong> hiding <strong style="color:var(--amber)">${fmtInt(c.secret_food_stash)}f</strong></span>
                ${rid != null && regionById(rid) ? `<button class="jump-link" data-jump-region="${rid}">[→ ${esc(regionName(rid))}]</button>` : ""}
              </div>
              <div style="color:var(--muted);margin-top:2px">greed=${Number(c.greed ?? 0).toFixed(2)} · fear=${Number(c.audit_fear ?? 0).toFixed(2)}</div>
            </div>
          </div>
        </div>`;
    })
    .join("");

  const coverups = (w.crises || [])
    .filter((cr) => cr.kind === "active_deception" || cr.kind === "price_fog")
    .slice(0, 6)
    .map((cr) => `
      <div class="entry-item" ${cr.region_id != null ? `data-region="${cr.region_id}"` : ""}>
        <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
          <span><strong class="tip-term" data-tip="${cr.kind === "price_fog" ? "price_fog" : "Belief Diff"}">${esc(cr.label || cr.kind)}</strong></span>
          ${cr.region_id != null && regionById(cr.region_id) ? `<button class="jump-link" data-jump-region="${cr.region_id}">[→]</button>` : ""}
        </div>
        ${cr.detail ? `<div style="color:var(--muted);margin-top:2px">${esc(cr.detail)}</div>` : ""}
      </div>`)
    .join("");

  const contradictions = getMergedEvents()
    .filter((ev) => String(ev?.kind || "").toLowerCase().includes("contradiction"))
    .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0))
    .slice(0, 4)
    .map((ev) => {
      const rid = extractRegionIdFromEvent(ev);
      return `
        <div class="entry-item" ${rid != null ? `data-region="${rid}"` : ""}>
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
            <span><strong>T${ev.tick ?? "?"}</strong> ${esc(narrateEvent(ev))}</span>
            ${rid != null && regionById(rid) ? `<button class="jump-link" data-jump-region="${rid}">[→]</button>` : ""}
          </div>
        </div>`;
    })
    .join("");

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

  // Slice 5C: Automaton Minds & Policy Trace (`BLINDED BY LIE!`)
  const automatonCardHtml = renderAutomatonCardHtml(w);

  // Slice 5C: Side-by-Side Wax-Sealed Forged Letter Diffs
  const allCouriers = [
    ...(state.couriersAll || []),
    ...(w.couriers || []),
  ];
  const seenCourierIds = new Set();
  const forgedCouriers = [];
  for (const c of allCouriers) {
    if (!c || seenCourierIds.has(c.id)) continue;
    seenCourierIds.add(c.id);
    if (c.payload?.tampered) forgedCouriers.push(c);
  }
  forgedCouriers.sort((a, b) => (b.payload?.dispatched_tick ?? b.id ?? 0) - (a.payload?.dispatched_tick ?? a.id ?? 0));

  const forgedLettersHtml = forgedCouriers.slice(0, 6).map((c) => {
    const p = c.payload || {};
    const diffHtml = renderForgedLetterDiffHtml(c, false);
    return `
      <div class="forged-letter-entry">
        <div class="forged-letter-head">
          <span class="inline-heraldry">
            ${heraldryCrestImg(p.claimed_sender, 16)}
            <strong>${esc(actorShortName(p.claimed_sender))} → ${esc(actorShortName(p.intended_recipient))}</strong>
          </span>
          <span class="badge deceived" data-tip="sym:seal_remelted">REMELTED SEAL · e${c.id}</span>
        </div>
        <div class="forged-letter-subj">${esc(p.subject || "Sealed Dispatch")}</div>
        ${diffHtml || `<div class="entry-item"><pre>${esc(p.body || "")}</pre></div>`}
      </div>`;
  }).join("");

  const plotsHint = renderTabHintHtml("conspiracy", "Trace blood vendettas, coup plots, skimming hoards, forged letters, and blinded automatons — click any corkboard node to inspect.");
  el.innerHTML = `
    ${plotsHint}
    ${corkboardHtml}
    ${automatonCardHtml}
    <div class="card forged-letters-card">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="sym:seal_remelted">✉ Forged Dispatches (Wax Seal Diff)</span></h3>
        <span class="rail-count">${forgedCouriers.length} tampered</span>
      </div>
      ${forgedLettersHtml || '<div class="empty-hint">No tampered or forged couriers intercepted yet.</div>'}
    </div>
    <div class="card">
      <h3>Vendettas &amp; Intel Leaks (⚔)</h3>
      ${vendettas}${leaksHtml}
      ${!vendettas && !leaksHtml ? '<div class="empty-hint">No active blood vendettas or treasonous leaks.</div>' : ""}
    </div>
    <div class="card">
      <h3>Active Cover-Ups, Coups &amp; Hoards (✦)</h3>
      ${plotters}${hoarders}${coverups}${contradictions}
      ${!plotters && !hoarders && !coverups && !contradictions ? '<div class="empty-hint">No active coup plots, hoards, or ledger cover-ups.</div>' : ""}
    </div>
    <div class="card"><h3>Active Spies &amp; Auditors (?)</h3>${ops || '<div class="empty-hint">No active field operatives.</div>'}</div>
    <div class="card"><h3>Diplomatic Channels (✉)</h3>${channels || '<div class="empty-hint">No inter-faction letters yet.</div>'}</div>
  `;

  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }
  bindDismissableHints(el);
  for (const node of el.querySelectorAll(".cb-node")) {
    node.onclick = () => {
      const aid = node.dataset.cbActor != null ? Number(node.dataset.cbActor) : null;
      const rid = node.dataset.cbRegion != null ? Number(node.dataset.cbRegion) : null;
      if (aid != null) {
        state.selectedActorId = aid;
        renderFactionRail();
        renderStage();
      }
      if (rid != null && regionById(rid)) {
        jumpToRegion(rid, { openInspect: true });
      }
    };
  }
}

// === [ARCHIVES] TAB → INTERACTIVE PIXEL SCRIPTORIUM SHELF ===
function renderArchivesTab() {
  const el = $("tab-archives");
  const w = state.world;
  if (!w) return;
  const prevScroll = el.scrollTop;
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
    .map((a) => {
      const reg = regionById(a.region_id);
      const isScorched = (reg?.scars || []).some(
        (sc) => String(sc.kind || "").toLowerCase() === "scorched_scriptorium"
      );
      const entries = Array.isArray(a.entries) ? a.entries : [];
      const cap = Math.max(a.capacity_slots || 0, entries.length, 4);
      const ownerCol = actorColor(a.owner);

      // Build wooden shelf plank rows (4 slots per row for crisp tactile cubbies)
      const perRow = 4;
      const rows = [];
      let selectedEntry = null;

      for (let start = 0; start < cap; start += perRow) {
        const cells = [];
        for (let idx = start; idx < Math.min(cap, start + perRow); idx++) {
          const e = entries[idx];
          if (e) {
            const cl = Number(e.clarity ?? 1);
            const isChip = String(e.kind || "").toLowerCase() === "codex_chip";
            const tier = cl >= 0.75 ? "gold" : cl >= 0.40 ? "frayed" : "ash";
            const scrollKey = `${a.id}:${e.entry_id}`;
            const isSel = state.selectedScrollKey === scrollKey;
            if (isSel) selectedEntry = e;
            const shortTitle = String(e.title || e.entry_id || (isChip ? "Codex-Chip" : "Scroll"));
            const displayLbl = shortTitle.length > 13 ? `${shortTitle.slice(0, 12)}…` : shortTitle;
            const bioCount = (e.biography || []).length;
            const tipKey = isChip ? "codex_chip" : "provenance";
            const tipDetail = isChip
              ? `[⚡ CODEX-CHIP] ${e.title} (${e.entry_id}) · Executable SiltLang logic · clarity ${Math.round(cl * 100)}% · ${bioCount} provenance event(s). Click to inspect cartridge.`
              : `${e.title} (${e.entry_id}) · ${String(e.kind || "").replaceAll("_", " ")} · clarity ${Math.round(cl * 100)}% · ${bioCount} provenance event(s). Click to unroll.`;

            cells.push(`
              <button type="button"
                class="shelf-slot slot-filled cl-${tier} ${isChip ? "slot-codex-chip" : ""} ${isSel ? "active-scroll" : ""}"
                data-scroll-key="${esc(scrollKey)}"
                data-tip="${tipKey}"
                data-tip-detail="${esc(tipDetail)}">
                ${buildPixelScrollSvg(e, tier, isScorched)}
                <span class="slot-title">${esc(displayLbl)}</span>
                ${isChip ? `<span class="slot-cl chip-badge">[⚡ CHIP]</span>` : `<span class="slot-cl cl-${tier}">${Math.round(cl * 100)}%</span>`}
              </button>`);
          } else {
            cells.push(`
              <div class="shelf-slot slot-empty" title="Empty archive recess">
                ${buildEmptySlotSvg(isScorched)}
                <span class="slot-title">${isScorched ? "ASH" : "EMPTY"}</span>
              </div>`);
          }
        }
        rows.push(`<div class="shelf-plank-row">${cells.join("")}</div>`);
      }

      // Tactile Parchment Reader directly below this shelf when one of its scrolls is selected
      let readerHtml = "";
      if (selectedEntry) {
        const cl = Number(selectedEntry.clarity ?? 1);
        const clPct = Math.round(cl * 100);
        const isChip = String(selectedEntry.kind || "").toLowerCase() === "codex_chip";
        const tier = cl >= 0.75 ? "gold" : cl >= 0.40 ? "frayed" : "ash";
        const clSem = isChip ? "SILICON-CLAY" : cl >= 0.75 ? "PRISTINE" : cl >= 0.40 ? "FRAYED" : "CRUMBLED";
        const isBlurred = cl < 0.60;
        const showTrue = Boolean(state.readerShowTrueText);
        const bodyHtml = showTrue
          ? esc(selectedEntry.body || selectedEntry.rendered_body || "")
          : renderBlurredProseHtml(selectedEntry.rendered_body || selectedEntry.body || "");

        const bioList = Array.isArray(selectedEntry.biography) && selectedEntry.biography.length
          ? selectedEntry.biography
          : [{
              tick: selectedEntry.authored_tick ?? 0,
              actor: a.owner ?? null,
              action: formatEntryProvenance(selectedEntry.provenance).replaceAll(" ", "_"),
              detail: `Inscribed as ${selectedEntry.entry_id} in ${regionName(a.region_id)}`,
            }];

        const tagsHtml = (selectedEntry.tags || []).map((t) => `<span class="badge">${esc(t)}</span>`).join("");

        readerHtml = `
          <div class="parchment-reader cl-${tier} ${isChip ? "reader-codex-chip" : ""}">
            <div class="pr-head">
              <div class="pr-title-wrap">
                <span class="pr-kind-tag ${isChip ? "chip-kind-tag" : ""}" ${isChip ? 'data-tip="codex_chip"' : ""}>${isChip ? "⚡ CODEX-CHIP" : esc(String(selectedEntry.kind || "scroll").replaceAll("_", " ").toUpperCase())}</span>
                <strong class="pr-title">${esc(selectedEntry.title || selectedEntry.entry_id)}</strong>
                <span class="pr-id">${esc(selectedEntry.entry_id)}</span>
              </div>
              <button type="button" class="tbtn" id="btn-reader-close">[×]</button>
            </div>
            <div class="pr-meta-bar">
              <div class="pr-clarity-wrap" data-tip="${isChip ? "codex_chip" : "Clarity"}">
                <span class="pr-cl-lbl">${isChip ? "INTEGRITY" : "CLARITY"}</span>
                <div class="pr-cl-track"><div class="pr-cl-fill ${isChip ? "cl-chip" : `cl-${tier}`}" style="width:${clPct}%"></div></div>
                <span class="pr-cl-val ${isChip ? "cl-chip" : `cl-${tier}`}">${clPct}% · ${clSem}</span>
              </div>
              <button type="button"
                class="tbtn pr-godeye-btn ${showTrue ? "active" : ""}"
                id="btn-reader-godeye"
                title="${isBlurred ? "Toggle omniscient unblurred ground-truth text" : "Scroll clarity >= 60% (no blurring yet)"}">
                ${showTrue ? "[📜 SCRIBE VIEW]" : "[👁 GOD-EYE: TRUE TEXT]"}
              </button>
            </div>
            ${showTrue && isBlurred ? `<div class="pr-godeye-banner">👁 GOD-EYE UNBLURRED TRUTH — Scribes currently read ${clPct}% clarity with missing gaps.</div>` : ""}
            <div class="pr-prose ${isChip ? "pr-codex-code" : ""} ${showTrue ? "pr-true-text" : ""}">${bodyHtml}</div>
            ${tagsHtml ? `<div class="pr-tags">${tagsHtml}<span class="badge">${esc(formatEntryProvenance(selectedEntry.provenance))}</span></div>` : ""}
            <div class="pr-provenance" data-tip="provenance">
              <div class="prov-head">◈ OBJECT PROVENANCE BIOGRAPHY (${bioList.length})</div>
              ${renderProvenanceRowsHtml(bioList)}
            </div>
          </div>`;
      } else if (entries.length > 0) {
        readerHtml = `<div class="shelf-hint">Click any pixel scroll above to unroll it on the Parchment Reader &amp; inspect its provenance lineage.</div>`;
      }

      return `
        <div class="card scriptorium-shelf ${isScorched ? "is-scorched" : ""}" data-region="${a.region_id}">
          <div class="card-head-row">
            <h3>
              <span class="swatch" style="background:${ownerCol}"></span>
              <span class="tip-term" data-tip="▤">Scriptorium e${a.id}</span> · ${esc(actorShortName(a.owner))}
              <span class="shelf-cap">(${entries.length}/${a.capacity_slots})</span>
            </h3>
            <div style="display:flex;align-items:center;gap:4px">
              ${isScorched ? `<span class="badge scar-scorch-badge" data-tip="scorched_scriptorium">🔥 SCORCHED</span>` : ""}
              ${reg ? `<button class="jump-link" data-jump-region="${a.region_id}">[→ ${esc(regionName(a.region_id))}]</button>` : ""}
            </div>
          </div>
          <div class="bookshelf-frame ${isScorched ? "scorched-frame" : ""}">
            ${rows.join("")}
          </div>
          ${readerHtml}
        </div>`;
    })
    .join("");

  const policiesHtml = (w.actors || [])
    .map((a) => `
      <div class="card">
        <h3>Policies · ${esc(a.name)} (${(a.policies || []).length}/${a.bureaucratic_capacity})</h3>
        ${(a.policies || []).map((p) => `<div class="entry-item"><div><strong>${esc(p.name)}</strong> (p=${p.priority}, cd=${p.cooldown})</div><pre>${esc(p.source)}</pre></div>`).join("") || '<div class="empty-hint">No standing policies.</div>'}
      </div>`).join("");

  const archivesHint = renderTabHintHtml("archives", "Click any pixel scroll or glowing Codex-Chip on a Scriptorium shelf to unroll it, toggle God-Eye unblurred truth, and read its lineage.");
  el.innerHTML = archivesHint + physicsHtml + (archivesHtml || `<div class="empty-hint">No physical archives in basin.</div>`) + policiesHtml;
  bindDismissableHints(el);

  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }
  for (const slotBtn of el.querySelectorAll(".shelf-slot[data-scroll-key]")) {
    slotBtn.onclick = () => {
      const k = slotBtn.dataset.scrollKey;
      state.selectedScrollKey = state.selectedScrollKey === k ? null : k;
      renderArchivesTab();
    };
  }
  const closeBtn = $("btn-reader-close");
  if (closeBtn) {
    closeBtn.onclick = () => {
      state.selectedScrollKey = null;
      renderArchivesTab();
    };
  }
  const godBtn = $("btn-reader-godeye");
  if (godBtn) {
    godBtn.onclick = () => {
      state.readerShowTrueText = !state.readerShowTrueText;
      renderArchivesTab();
    };
  }
  if (prevScroll > 12) el.scrollTop = prevScroll;
}

// === [MINT] TAB: SOVEREIGN & SYNDICATE MINTS, CLOSED ECONOMY, CLEARING HOUSES, FUTURES & BAZAAR ===
function econCommodityColor(raw) {
  const s = String(raw || "").toLowerCase().replace(/[^a-z0-9_]+/g, "");
  if (s === "salvage_alloy" || s.includes("salvage")) return "#5cf2e8";
  if (s === "copper_ore" || s === "copper_wire" || s.includes("copper")) return "#3ce0c2";
  if (s === "coal" || s.includes("coal")) return "#8f7e6a";
  if (s === "crude_oil" || s === "refined_fuel" || s.includes("oil") || s.includes("fuel")) return "#f5a623";
  if (s === "iron_ore" || s === "iron_ingot" || s.includes("iron")) return "#d4724a";
  if (s === "grain" || s === "bread" || s.includes("grain") || s.includes("bread")) return "#f0c451";
  if (s === "timber" || s.includes("timber") || s.includes("wood")) return "#b8733d";
  if (s.includes("tool")) return "#52d8e8";
  if (s.includes("herb") || s.includes("med")) return "#3ee888";
  return "#d4b97c";
}

function fmtEconQty(v) {
  const n = Number(v ?? 0);
  if (!Number.isFinite(n)) return "0";
  if (Math.abs(n) >= 1000) return `${(n / 1000).toFixed(1).replace(/\.0$/, "")}k`;
  return Number.isInteger(n) ? String(n) : n.toFixed(1).replace(/\.0$/, "");
}

function renderMintTab() {
  const el = $("tab-mint");
  const w = state.world;
  if (!el || !w) return;
  const prevScroll = el.scrollTop;
  const curTick = w.tick ?? 0;

  const actorById = new Map((w.actors || []).map((a) => [a.id, a]));
  const currencies = (w.currencies || []).slice().sort((a, b) => {
    const ka = String(actorById.get(a.actor_id)?.actor_kind || "");
    const kb = String(actorById.get(b.actor_id)?.actor_kind || "");
    const syndA = ka === "syndicate" ? 0 : 1;
    const syndB = kb === "syndicate" ? 0 : 1;
    if (syndA !== syndB) return syndA - syndB;
    return (b.treasury_coin ?? 0) - (a.treasury_coin ?? 0);
  });

  // 1. Sovereign & Syndicate Mints with Live Tarnishing Pixel Coins
  const mintRowsHtml = currencies.length
    ? currencies.map((c) => {
        const actor = actorById.get(c.actor_id);
        const kind = String(actor?.actor_kind || "sovereign").toLowerCase();
        const isSynd = kind === "syndicate";
        const col = actorColor(c.actor_id);
        const purity = Number(c.purity ?? 1);
        const purityPct = Math.round(purity * 100);
        const fx = Number(c.fx_vs_salvage ?? 1);
        const treas = Math.max(0, Number(c.treasury_coin ?? 0));
        const debt = Math.max(0, Number(c.debt_total ?? 0));
        const reserves = Math.max(0, Number(c.salvage_reserves ?? 0));
        const frozen = (c.credit_frozen_until || 0) > curTick;
        const coinUrl = getCoinDataUrl(purity, frozen);

        const tierInfo = purity >= 0.85
          ? { label: "PURE GOLD", cls: "mint-gold" }
          : purity >= 0.60
          ? { label: "OXIDIZED BRASS", cls: "mint-brass" }
          : { label: "CHIPPED LEAD", cls: "mint-lead" };

        const fxFrac = Math.max(0, Math.min(1, fx / 1.25));
        const fxCls = fx < 0.65 ? "crit" : fx < 0.85 ? "warn" : "ok";

        const balTotal = Math.max(1, treas + debt);
        const treasPct = Math.round((treas / balTotal) * 100);
        const debtPct = Math.round((debt / balTotal) * 100);

        return `
          <div class="mint-card ${frozen ? "mint-frozen" : ""} ${isSynd ? "mint-syndicate" : ""}" data-actor-id="${c.actor_id}" style="border-left-color:${col}">
            <div class="mint-head">
              <img class="coin-pixel-img" src="${coinUrl}" width="24" height="24" alt="${esc(c.code)} coin (${purityPct}%)" data-tip="debasement" />
              <div class="mint-head-info">
                <div class="mint-title-row">
                  ${heraldryCrestImg(c.actor_id, 18)}
                  <strong class="mint-actor" style="color:${col}">${esc(c.actor_name || actorShortName(c.actor_id))}</strong>
                  <span class="mint-code">${esc(c.code)}</span>
                  ${isSynd ? `<span class="fp-kind-badge fp-syndicate" data-tip="syndicate">⚖ Syndicate</span>` : ""}
                </div>
                <div class="mint-sub-row">
                  <span class="mint-purity-tag ${tierInfo.cls}" data-tip="debasement">${purityPct}% · ${tierInfo.label}</span>
                  <span class="mint-debase">debased ${c.debase_count ?? 0}× · <span class="${formatInflationInline(c.inflation_rate, false).cls}">${formatInflationInline(c.inflation_rate, false).text}</span></span>
                </div>
              </div>
              ${frozen ? `<span class="credit-frozen-stamp" data-tip="sovereign_debt">CREDIT FROZEN<br/>T${c.credit_frozen_until}</span>` : ""}
            </div>

            <div class="mint-meter-row" data-tip="fx_rate">
              <span class="mint-m-lbl">FX vs Salvage</span>
              <div class="mint-bar-track">
                <div class="mint-bar-fill fx-${fxCls}" style="width:${Math.round(fxFrac * 100)}%"></div>
                <span class="mint-parity-tick" style="left:80%" title="1.00 Parity"></span>
              </div>
              <span class="mint-m-val sem-${fxCls}">${fx.toFixed(2)}</span>
            </div>

            <div class="mint-meter-row" data-tip="sovereign_debt">
              <span class="mint-m-lbl">Treasury / Debt</span>
              <div class="mint-bar-track mint-dual-track">
                <div class="mint-bar-treas" style="width:${treasPct}%"></div>
                <div class="mint-bar-debt" style="width:${debtPct}%"></div>
              </div>
              <span class="mint-m-val">${fmtInt(treas)} / <span class="${debt > 0 ? "sem-crit" : "sem-ok"}">${fmtInt(debt)}</span></span>
            </div>

            <div class="mint-foot-meta">
              <span>Salvage Backing: <strong>${fmtInt(reserves)}</strong></span>
              <span>Money Supply: <strong>${fmtInt(c.money_supply ?? 0)}</strong></span>
            </div>
          </div>`;
      }).join("")
    : `<div class="empty-hint">No sovereign or syndicate currencies minted yet.</div>`;

  // 2. Active Customs Seizures Card
  const seizedList = w.seized_customs || [];
  const customsHtml = seizedList.length
    ? seizedList.map((sc) => `
        <div class="entry-item deceived" data-region="${sc.region_id}" data-tip="customs_seized">
          <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
            <span><strong style="color:var(--amber)">⚖ ${esc(sc.region_name)}</strong> · tariffs held by <strong style="color:${actorColor(sc.syndicate_id)}">${esc(sc.syndicate_name)}</strong></span>
            ${regionById(sc.region_id) ? `<button class="jump-link" data-jump-region="${sc.region_id}">[→ Port]</button>` : ""}
          </div>
        </div>`).join("")
    : `<div class="empty-hint">No regional port customs currently seized by syndicates.</div>`;

  // 3. Active Mercenary Contracts Card
  const contracts = w.merc_contracts || [];
  const mercsHtml = contracts.length
    ? contracts.map((mc) => {
        const rem = Math.max(0, (mc.until_tick ?? 0) - curTick);
        return `
          <div class="entry-item historic" ${mc.target_region != null ? `data-region="${mc.target_region}"` : ""} data-tip="mercenary">
            <div style="display:flex;justify-content:space-between;align-items:center;gap:6px">
              <span><strong style="color:#f5c96b">⚔ ${esc(mc.merc_name)}</strong> → <strong style="color:${actorColor(mc.employer_actor_id)}">${esc(mc.employer_name)}</strong></span>
              ${mc.target_region != null && regionById(mc.target_region) ? `<button class="jump-link" data-jump-region="${mc.target_region}">[→ ${esc(regionName(mc.target_region))}]</button>` : ""}
            </div>
            <div style="color:var(--muted);margin-top:2px">${Math.round(mc.coin_per_season ?? 0)} coin/season · expires t${mc.until_tick ?? "?"} (${rem}t left)</div>
          </div>`;
      }).join("")
    : `<div class="empty-hint">No active mercenary contracts across the basin.</div>`;

  // 4. Sortable Basin Bazaar Price Board
  const sortCol = state.mintSortCol || "food_price";
  const sortDir = state.mintSortDir === "asc" ? 1 : -1;
  const rowsData = (w.regions || []).map((r) => {
    const m = r.market || {};
    const food = m.food_price ?? numVal(r.measured?.["market.food_price"]) ?? 1.0;
    const offFood = m.official_food_price ?? food;
    const water = m.water_price ?? 1.0;
    const salvage = m.salvage_price ?? 3.0;
    const spores = m.spores_price ?? 2.5;
    const inf = m.inflation_ema ?? 0.0;
    const fogGap = Math.abs(food - offFood);
    return {
      region: r,
      name: r.name,
      food_price: food,
      official_food_price: offFood,
      water_price: water,
      salvage_price: salvage,
      spores_price: spores,
      inflation_ema: inf,
      fog_gap: fogGap,
      lying: fogGap > 0.35,
    };
  });

  rowsData.sort((a, b) => {
    if (sortCol === "name") return a.name.localeCompare(b.name) * sortDir;
    return ((a[sortCol] ?? 0) - (b[sortCol] ?? 0)) * sortDir;
  });

  const thBtn = (col, label, tip = "market_price") => {
    const arrow = sortCol === col ? (sortDir > 0 ? " ▲" : " ▼") : "";
    return `<th class="sortable-th ${sortCol === col ? "sorted" : ""}" data-mint-sort="${col}" data-tip="${tip}">${label}${arrow}</th>`;
  };

  const bazaarRows = rowsData.map((row) => {
    const r = row.region;
    const fCls = row.food_price > 2.2 ? "sem-crit" : row.food_price >= 1.3 ? "sem-warn" : "sem-ok";
    const wCls = row.water_price > 2.2 ? "sem-crit" : row.water_price >= 1.3 ? "sem-warn" : "sem-ok";
    const infInfo = formatInflationInline(row.inflation_ema, true);
    const fogHtml = row.lying
      ? `<span class="badge deceived" data-tip="price_fog" data-tip-detail="Street $${row.food_price.toFixed(2)} vs Official $${row.official_food_price.toFixed(2)}">FOG!</span>`
      : `<span class="badge ok" data-tip="price_fog">sync</span>`;
    const seizedTag = r.seized_by ? `<span class="bazaar-seized-dot" data-tip="customs_seized" title="Customs seized by ${esc(r.seized_by.actor_name)}">⚖</span>` : "";
    return `
      <tr class="bazaar-row ${r.id === state.selectedRegionId ? "selected" : ""}" data-region="${r.id}">
        <td><strong>${esc(r.name)}</strong>${seizedTag}</td>
        <td class="${fCls}">$${row.food_price.toFixed(2)}</td>
        <td class="${wCls}">$${row.water_price.toFixed(2)}</td>
        <td>$${row.salvage_price.toFixed(2)}</td>
        <td>$${row.spores_price.toFixed(2)}</td>
        <td class="${infInfo.cls}">${infInfo.text}</td>
        <td>${fogHtml}</td>
      </tr>`;
  }).join("");

  const mintHint = renderTabHintHtml("mint", "Inspect coin purity, physical mass conservation, bilateral clearing houses & FX cross-rates, regional commodity warehouses, metal-backed minting, and speculative futures.");

  // === v2.2 Closed Physical Economy, Clearing Houses, Warehouses, Metal Minting & Futures ===
  const econ = state.economyOverview;
  let econSectionsHtml = "";
  if (econ && typeof econ === "object") {
    const cons = econ.conservation || {};
    const clearing = Array.isArray(econ.clearing_houses) ? econ.clearing_houses : [];
    const warehouses = Array.isArray(econ.warehouses) ? econ.warehouses : [];
    const econConvoys = Array.isArray(econ.convoys) ? econ.convoys : [];
    const futures = Array.isArray(econ.futures) ? econ.futures : [];
    const mintLedger = Array.isArray(econ.minting_ledger) ? econ.minting_ledger : [];

    // 2a. Mass Conservation Ledger Strip
    const consHtml = `
      <div class="card">
        <div class="card-head-row">
          <h3>⚖ Mass Conservation Ledger</h3>
          <span class="rail-count">zero thin-air goods · T${fmtInt(econ.tick ?? curTick)}</span>
        </div>
        <div class="econ-conservation-strip">
          <div class="econ-cons-pill" title="Raw mass physically extracted from mineral seams, farms, and forests">
            <span class="econ-cons-lbl">Extracted</span>
            <strong class="econ-cons-val sem-ok">${fmtEconQty(cons.extracted)}</strong>
          </div>
          <div class="econ-cons-pill" title="Raw inputs transformed into refined goods by real workplaces">
            <span class="econ-cons-lbl">Processed</span>
            <strong class="econ-cons-val">${fmtEconQty(cons.processed_in)}→${fmtEconQty(cons.processed_out)}</strong>
          </div>
          <div class="econ-cons-pill" title="Physical sinks: food eaten, coal/fuel burned in boilers & engines, tools worn">
            <span class="econ-cons-lbl">Consumed</span>
            <strong class="econ-cons-val sem-warn">${fmtEconQty(cons.sunk_consumed)}</strong>
          </div>
          <div class="econ-cons-pill" title="Physical metal smelted into backed sovereign coinage">
            <span class="econ-cons-lbl">Minted Metal</span>
            <strong class="econ-cons-val" style="color:#ffe078">${fmtEconQty(cons.minted_metal)}</strong>
          </div>
          <div class="econ-cons-pill" title="Cargo currently riding blazed corridors inside active trade convoys">
            <span class="econ-cons-lbl">In-Transit</span>
            <strong class="econ-cons-val" style="color:#5ce8a4">${fmtEconQty(cons.in_transit)}</strong>
          </div>
        </div>
      </div>`;

    // 2b. Bilateral Clearing Houses & Live FX Cross-Rates
    const clearingHtml = clearing.length
      ? clearing.map((ch) => {
          const colA = ch.actor_a != null ? actorColor(ch.actor_a) : "var(--ochre)";
          const colB = ch.actor_b != null ? actorColor(ch.actor_b) : "var(--copper)";
          const netA = Number(ch.net_balance_a ?? 0);
          const netCls = netA > 0.05 ? "clearing-net-surplus" : netA < -0.05 ? "clearing-net-deficit" : "clearing-net-even";
          const netSign = netA > 0 ? "+" : "";
          const netLbl = netA > 0.05 ? "surplus" : netA < -0.05 ? "deficit" : "balanced";
          const fxCross = Number(ch.fx_a_per_b ?? 1);
          return `
            <div class="clearing-card">
              <div class="clearing-head">
                <div class="clearing-pair">
                  <strong style="color:${colA}">${esc(ch.actor_a_name || actorShortName(ch.actor_a))}</strong>
                  <span class="clearing-arrows">↔</span>
                  <strong style="color:${colB}">${esc(ch.actor_b_name || actorShortName(ch.actor_b))}</strong>
                </div>
                <span class="clearing-fx" title="Live bilateral FX cross-rate">FX ${fxCross.toFixed(2)}</span>
              </div>
              <div class="clearing-regions">
                <span>${esc(ch.region_a_name || "—")} ↔ ${esc(ch.region_b_name || "—")}</span>
                <span class="${netCls}">${netSign}${fmtEconQty(netA)} ${netLbl}</span>
              </div>
              <div class="clearing-metrics">
                <span>A→B <b>${fmtEconQty(ch.gross_a_to_b)}</b></span>
                <span>B→A <b>${fmtEconQty(ch.gross_b_to_a)}</b></span>
                <span>Shipments <b>${fmtInt(ch.total_shipments ?? 0)}</b></span>
                <span>Tariffs <b>${fmtEconQty(ch.total_tariffs)}c</b></span>
                ${ch.last_settlement_tick ? `<span class="clearing-tick">T${fmtInt(ch.last_settlement_tick)}</span>` : ""}
              </div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">No bilateral clearing settlements recorded yet — blaze corridors after First Contact to open cross-realm trade.</div>`;

    const clearingCardHtml = `
      <div class="card">
        <div class="card-head-row">
          <h3>⇄ Bilateral Clearing Houses &amp; FX</h3>
          <span class="rail-count">${clearing.length} corridor${clearing.length === 1 ? "" : "s"}</span>
        </div>
        <div class="clearing-list">${clearingHtml}</div>
      </div>`;

    // 2c. Regional Commodity Markets, Warehouses & Active Trade Convoys
    let selWhId = state.mintWarehouseRegionId ?? "all";
    if (selWhId !== "all" && !warehouses.some((wh) => String(wh.region_id) === String(selWhId))) {
      selWhId = "all";
      state.mintWarehouseRegionId = "all";
    }
    const whTabsHtml = warehouses.length > 1
      ? `<div class="econ-wh-tabs">
          <button type="button" class="chip ${selWhId === "all" ? "active" : ""}" data-econ-wh="all">[ALL ${warehouses.length}]</button>
          ${warehouses.map((wh) => `
            <button type="button" class="chip ${String(selWhId) === String(wh.region_id) ? "active" : ""}" data-econ-wh="${wh.region_id}">
              ${esc(wh.region_name || `e${wh.region_id}`)}
            </button>`).join("")}
        </div>`
      : "";

    const shownWarehouses = selWhId === "all"
      ? warehouses
      : warehouses.filter((wh) => String(wh.region_id) === String(selWhId));

    const whCardsHtml = shownWarehouses.length
      ? shownWarehouses.map((wh) => {
          const col = wh.actor_id != null ? actorColor(wh.actor_id) : "var(--ochre)";
          const allQuotes = Array.isArray(wh.quotes) ? wh.quotes.slice() : [];
          // Sort: show most volatile/scarce & highest-stock commodities first when showing ALL, full list when single region selected
          allQuotes.sort((a, b) => {
            const scoreA = Math.abs(Number(a.trend_pct ?? 0)) * 2 + (Number(a.stock ?? 0) > 0 ? 5 : 0) + (a.is_metal || a.is_fuel ? 3 : 0);
            const scoreB = Math.abs(Number(b.trend_pct ?? 0)) * 2 + (Number(b.stock ?? 0) > 0 ? 5 : 0) + (b.is_metal || b.is_fuel ? 3 : 0);
            return scoreB - scoreA || (Number(b.spot_price ?? 0) - Number(a.spot_price ?? 0));
          });
          const limit = selWhId === "all" ? 6 : 16;
          const quotes = allQuotes.slice(0, limit);
          const rowsHtml = quotes.length
            ? quotes.map((q) => {
                const trend = Number(q.trend_pct ?? 0);
                const tCls = trend > 0.5 ? "comm-trend-up" : trend < -0.5 ? "comm-trend-down" : "comm-trend-flat";
                const tArrow = trend > 0.5 ? `▲+${trend.toFixed(0)}%` : trend < -0.5 ? `▼${trend.toFixed(0)}%` : "—0%";
                const stockVal = Number(q.stock ?? 0);
                const stockCls = stockVal <= 2 ? "sem-crit" : stockVal <= 8 ? "sem-warn" : "";
                const swatch = econCommodityColor(q.code || q.label);
                const bidAskTip = `Bid $${Number(q.bid_price ?? 0).toFixed(2)} / Ask $${Number(q.ask_price ?? 0).toFixed(2)}`;
                return `
                  <div class="commodity-tape-row" title="${esc(bidAskTip)}">
                    <span class="comm-name">
                      <i class="comm-swatch" style="background:${swatch}"></i>
                      <span>${esc(q.label || q.code)}</span>
                      ${q.is_metal ? `<span class="comm-tag-metal">M</span>` : ""}
                      ${q.is_fuel ? `<span class="comm-tag-fuel">F</span>` : ""}
                    </span>
                    <span class="comm-stock ${stockCls}">${fmtEconQty(stockVal)}</span>
                    <span class="comm-spot">$${Number(q.spot_price ?? 0).toFixed(2)}</span>
                    <span class="comm-trend ${tCls}">${tArrow}</span>
                  </div>`;
              }).join("")
            : `<div class="empty-hint">No quotes posted yet.</div>`;

          return `
            <div class="econ-wh-card" style="border-left-color:${col}">
              <div class="econ-wh-head">
                <span class="econ-wh-title">
                  <strong style="color:${col}">${esc(wh.region_name || `e${wh.region_id}`)}</strong>
                  <span class="econ-wh-actor">${esc(wh.actor_name || actorShortName(wh.actor_id))}</span>
                </span>
                ${regionById(wh.region_id) ? `<button type="button" class="jump-link" data-jump-region="${wh.region_id}">[→ Town]</button>` : ""}
              </div>
              <div class="econ-wh-totals">
                <span>Ext <b>${fmtEconQty(wh.extracted_total)}</b></span>
                <span>Proc <b>${fmtEconQty(wh.processed_total)}</b></span>
                <span>Sink <b>${fmtEconQty(wh.consumed_total)}</b></span>
                <span>Imp <b>${fmtEconQty(wh.imported_total)}</b></span>
                <span>Exp <b>${fmtEconQty(wh.exported_total)}</b></span>
              </div>
              <div class="commodity-tape-list">${rowsHtml}</div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">No regional commodity warehouses reported yet.</div>`;

    const convoysHtml = econConvoys.length
      ? `<div class="econ-convoys-block">
          <div class="econ-subhead">📦 Active Commodity Convoys in Transit (${econConvoys.length})</div>
          ${econConvoys.slice(0, 8).map((cv) => {
            const mInfo = warSupplyModeMeta(cv.mode);
            const sellerCol = cv.seller_actor_id != null ? actorColor(cv.seller_actor_id) : "var(--copper)";
            const swatch = econCommodityColor(cv.commodity || cv.commodity_label);
            return `
              <div class="econ-convoy-row ${cv.intercepted ? "is-intercepted" : ""}">
                <span class="econ-convoy-main">
                  <i class="comm-swatch" style="background:${swatch}"></i>
                  <strong>${fmtEconQty(cv.qty)} ${esc(cv.commodity_label || cv.commodity)}</strong>
                  <span style="color:${sellerCol}">${esc(actorShortName(cv.seller_actor_id))}</span>
                  <span class="econ-convoy-mode">${mInfo.icon} ${esc(mInfo.label)}</span>
                  ${cv.intercepted ? `<span class="badge deceived">RAIDED</span>` : ""}
                </span>
                ${cv.x != null && cv.y != null ? `<button type="button" class="jump-link" data-fly-convoy="${cv.x},${cv.y}" data-fly-label="${esc(`${fmtEconQty(cv.qty)} ${cv.commodity_label || cv.commodity}`)}">[⌖ Map]</button>` : ""}
              </div>`;
          }).join("")}
        </div>`
      : "";

    const warehousesCardHtml = `
      <div class="card">
        <div class="card-head-row">
          <h3>📦 Regional Commodity Markets &amp; Warehouses</h3>
          <span class="rail-count">${warehouses.length} hub${warehouses.length === 1 ? "" : "s"} · ${econConvoys.length} in transit</span>
        </div>
        ${whTabsHtml}
        <div class="econ-wh-list">${whCardsHtml}</div>
        ${convoysHtml}
      </div>`;

    // 2d. Metal Minting Ledger & Speculative Futures Desk
    const ledgerHtml = mintLedger.length
      ? mintLedger.slice().reverse().slice(0, 8).map((ml) => {
          const col = ml.actor_id != null ? actorColor(ml.actor_id) : "#ffe078";
          const swatch = econCommodityColor(ml.metal || ml.metal_label);
          const purityAfter = Math.round(Number(ml.purity_after ?? 1) * 100);
          return `
            <div class="mint-ledger-row">
              <div class="mint-ledger-top">
                <span class="mint-ledger-tick">T${fmtInt(ml.tick ?? 0)}</span>
                <strong style="color:${col}">${esc(ml.actor_name || actorShortName(ml.actor_id))}</strong>
                <span class="mint-ledger-reg">${esc(ml.region_name || "")}</span>
              </div>
              <div class="mint-ledger-flow">
                <span><i class="comm-swatch" style="background:${swatch}"></i><b>${fmtEconQty(ml.metal_consumed)} ${esc(ml.metal_label || ml.metal)}</b></span>
                <span class="mint-ledger-arrow">→</span>
                <strong style="color:#ffe27a">${fmtInt(ml.coins_minted ?? 0)}c</strong>
                <span class="mint-ledger-meta">Purity ${purityAfter}% · FX ${Number(ml.fx_after ?? 1).toFixed(2)}</span>
              </div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">No physical metal-for-coin minting recorded yet (use <code>! mint_coin</code>).</div>`;

    const sortedFutures = futures.slice().sort((a, b) => {
      const sa = a.settled ? 1 : 0;
      const sb = b.settled ? 1 : 0;
      if (sa !== sb) return sa - sb;
      return (b.created_tick ?? 0) - (a.created_tick ?? 0);
    });
    const futuresHtml = sortedFutures.length
      ? sortedFutures.slice(0, 10).map((ft) => {
          const isLong = Boolean(ft.is_long);
          const sideCls = isLong ? "futures-side-long" : "futures-side-short";
          const sideTxt = isLong ? "LONG" : "SHORT";
          const col = ft.actor_id != null ? actorColor(ft.actor_id) : "var(--amber)";
          const swatch = econCommodityColor(ft.commodity || ft.commodity_label);
          const settled = Boolean(ft.settled);
          const pnl = Number(ft.settlement_pnl ?? 0);
          const pnlCls = pnl > 0 ? "futures-pnl-pos" : pnl < 0 ? "futures-pnl-neg" : "";
          const pnlStr = settled
            ? `<span class="${pnlCls}">PnL ${pnl >= 0 ? "+" : ""}${fmtEconQty(pnl)}c</span>`
            : `<span class="futures-mat">Mat T${fmtInt(ft.maturity_tick ?? 0)}</span>`;
          return `
            <div class="futures-card ${settled ? "is-settled" : ""}">
              <div class="futures-head">
                <span class="futures-side ${sideCls}">${sideTxt}</span>
                <span class="futures-comm"><i class="comm-swatch" style="background:${swatch}"></i><strong>${fmtEconQty(ft.qty)} ${esc(ft.commodity_label || ft.commodity)}</strong></span>
                <span class="futures-strike">@ $${Number(ft.strike_price ?? 0).toFixed(2)}</span>
                ${ft.is_speculative_npc ? `<span class="futures-npc-pill" title="Autonomous Merchant Guild / Syndicate Speculator">NPC SPEC</span>` : ""}
              </div>
              <div class="futures-foot">
                <span><strong style="color:${col}">${esc(ft.actor_name || actorShortName(ft.actor_id))}</strong> · ${esc(ft.region_name || "")}</span>
                <span>${settled ? `<span class="futures-settled-tag">SETTLED</span> ` : ""}${pnlStr}</span>
              </div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">No active or settled commodity futures contracts yet (use <code>! future</code>).</div>`;

    const mintFuturesCardHtml = `
      <div class="card">
        <div class="card-head-row">
          <h3>⚒ Physical Metal Minting Ledger</h3>
          <span class="rail-count">${mintLedger.length} strike${mintLedger.length === 1 ? "" : "s"}</span>
        </div>
        <div class="mint-ledger-list">${ledgerHtml}</div>
      </div>
      <div class="card">
        <div class="card-head-row">
          <h3>📈 Speculative Commodity Futures Tape</h3>
          <span class="rail-count">${futures.filter((f) => !f.settled).length} open · ${futures.filter((f) => f.settled).length} settled</span>
        </div>
        <div class="futures-list">${futuresHtml}</div>
      </div>`;

    econSectionsHtml = consHtml + clearingCardHtml + warehousesCardHtml + mintFuturesCardHtml;
  }

  const creditsCount = Array.isArray(econ?.bilateral_credits) ? econ.bilateral_credits.length : 0;
  const householdsCount = Array.isArray(econ?.household_economies) ? econ.household_economies.length : 0;

  el.innerHTML = `
    ${mintHint}
    <div class="card">
      <div class="card-head-row">
        <h3>🏛 Reserve Currency, Bullion &amp; Macro Pulse</h3>
        <span class="rail-count">${econ ? `T${fmtInt(econ.tick ?? curTick)}` : "awaiting economy"}</span>
      </div>
      <div class="mint-macro-strip" id="mint-macro-strip"></div>
    </div>
    <div class="card">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="fx_rate">Sovereign &amp; Syndicate Mints</span></h3>
        <span class="rail-count">${currencies.length} mint${currencies.length === 1 ? "" : "s"}</span>
      </div>
      <div class="mint-list">${mintRowsHtml}</div>
    </div>
    <div class="card">
      <div class="card-head-row">
        <h3>🤝 Bilateral Sovereign Credit Lines</h3>
        <span class="rail-count">${creditsCount} line${creditsCount === 1 ? "" : "s"}</span>
      </div>
      <div class="mint-credit-list" id="mint-credit-list"></div>
    </div>
    <div class="card">
      <div class="card-head-row">
        <h3>🏠 Household Coin Velocity, Wages &amp; Labor</h3>
        <span class="rail-count">${householdsCount} region${householdsCount === 1 ? "" : "s"}</span>
      </div>
      <div class="mint-households-list" id="mint-households-list"></div>
    </div>
    ${econSectionsHtml}
    <div class="card">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="customs_seized">⚖ Active Customs Seizures</span></h3>
        <span class="rail-count">${seizedList.length}</span>
      </div>
      ${customsHtml}
    </div>
    <div class="card">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="mercenary">⚔ Mercenary Contracts</span></h3>
        <span class="rail-count">${contracts.length}</span>
      </div>
      ${mercsHtml}
    </div>
    <div class="card">
      <div class="card-head-row">
        <h3><span class="tip-term" data-tip="market_price">Basin Bazaar Price Board</span></h3>
        <span class="rail-count">click header to sort</span>
      </div>
      <div class="bazaar-table-wrap">
        <table class="diff-table bazaar-table">
          <thead>
            <tr>
              ${thBtn("name", "Region", "market_price")}
              ${thBtn("food_price", "Food", "market_price")}
              ${thBtn("water_price", "Water", "market_price")}
              ${thBtn("salvage_price", "Salv", "market_price")}
              ${thBtn("spores_price", "Spore", "market_price")}
              ${thBtn("inflation_ema", "Inf%", "inflation")}
              ${thBtn("fog_gap", "Fog", "price_fog")}
            </tr>
          </thead>
          <tbody>${bazaarRows}</tbody>
        </table>
      </div>
    </div>
  `;

  // Populate v2.4 [MINT] macro strip, bilateral credit lines & household coin velocity
  const macroEl = $("mint-macro-strip");
  if (macroEl) {
    if (econ && typeof econ === "object") {
      const reserveName = econ.reserve_currency_name || "None";
      const hasReserve = Boolean(econ.reserve_currency_name);
      const reserveCol =
        econ.reserve_currency_actor != null ? actorColor(econ.reserve_currency_actor) : "#f0c451";
      const bullionTotal = Number(econ.bullion_settlements_total ?? 0);
      const tollsRaw = econ.transit_tolls;
      const tollsTotal = Array.isArray(tollsRaw)
        ? tollsRaw.reduce((acc, item) => acc + Number(item?.total_tolls ?? item?.tolls ?? 0), 0)
        : tollsRaw && typeof tollsRaw === "object"
        ? Object.values(tollsRaw).reduce((acc, v) => acc + Number(v ?? 0), 0)
        : Number(tollsRaw ?? 0);
      const smuggling = Number(econ.smuggling_incidents ?? 0);
      const strikesTotal = Number(econ.strikes_total ?? 0);
      const brainDrainTotal = Number(econ.brain_drain_total ?? 0);

      macroEl.innerHTML = `
        <div class="macro-pill ${hasReserve ? "macro-pill-reserve" : ""}" title="Reserve Currency Hegemon">
          <span class="macro-pill-lbl">Reserve Hegemon</span>
          <strong class="macro-pill-val" ${hasReserve ? `style="color:${esc(reserveCol)}"` : ""}>${hasReserve ? "★ " : ""}${esc(reserveName)}</strong>
        </div>
        <div class="macro-pill" title="Physical Bullion Clearing Settlements">
          <span class="macro-pill-lbl">Bullion Settled</span>
          <strong class="macro-pill-val" style="color:#ffe27a">${fmtInt(bullionTotal)}</strong>
        </div>
        <div class="macro-pill" title="Total Transit Tolls Collected Across Borders">
          <span class="macro-pill-lbl">Transit Tolls</span>
          <strong class="macro-pill-val">${fmtEconQty(tollsTotal)}c</strong>
        </div>
        <div class="macro-pill ${smuggling > 0 ? "macro-pill-warn" : ""}" title="Cross-Border Smuggling Incidents">
          <span class="macro-pill-lbl">Smuggling</span>
          <strong class="macro-pill-val ${smuggling > 0 ? "sem-warn" : ""}">${fmtInt(smuggling)}</strong>
        </div>
        <div class="macro-pill ${strikesTotal > 0 ? "macro-pill-crit" : ""}" title="Total Workplace Wage Strikes">
          <span class="macro-pill-lbl">Strikes</span>
          <strong class="macro-pill-val ${strikesTotal > 0 ? "sem-crit" : "sem-ok"}">${fmtInt(strikesTotal)}</strong>
        </div>
        <div class="macro-pill ${brainDrainTotal > 0 ? "macro-pill-warn" : ""}" title="Master Artisan Brain Drain Migrations">
          <span class="macro-pill-lbl">Brain Drain</span>
          <strong class="macro-pill-val ${brainDrainTotal > 0 ? "sem-warn" : ""}">${fmtInt(brainDrainTotal)}</strong>
        </div>
      `;
    } else {
      macroEl.innerHTML = `<div class="empty-hint">Awaiting reserve currency, bullion &amp; labor telemetry…</div>`;
    }
  }

  const creditEl = $("mint-credit-list");
  if (creditEl) {
    const credits = Array.isArray(econ?.bilateral_credits) ? econ.bilateral_credits : [];
    creditEl.innerHTML = credits.length
      ? credits.map((bc) => {
          const credCol = bc.creditor_actor_id != null ? actorColor(bc.creditor_actor_id) : "var(--ochre)";
          const debtCol = bc.debtor_actor_id != null ? actorColor(bc.debtor_actor_id) : "var(--copper)";
          const credName = bc.creditor_name || actorShortName(bc.creditor_actor_id);
          const debtName = bc.debtor_name || actorShortName(bc.debtor_actor_id);
          const principal = Number(bc.principal ?? 0);
          const limit = Number(bc.credit_limit ?? 0);
          const ratePct = (Number(bc.interest_rate_per_season ?? 0) * 100).toFixed(1);
          const frozen = Boolean(bc.frozen);
          const defaulted = Boolean(bc.defaulted);
          const utilPct = limit > 0 ? Math.min(100, Math.round((principal / limit) * 100)) : 0;
          return `
            <div class="credit-line-card ${defaulted ? "credit-defaulted" : frozen ? "credit-frozen" : ""}">
              <div class="credit-line-head">
                <span class="credit-line-pair">
                  <strong style="color:${esc(credCol)}">${esc(credName)}</strong>
                  <span class="credit-arrow">→</span>
                  <strong style="color:${esc(debtCol)}">${esc(debtName)}</strong>
                </span>
                <span class="credit-pills">
                  ${defaulted ? `<span class="credit-status-pill csp-default">DEFAULTED</span>` : ""}
                  ${frozen ? `<span class="credit-status-pill csp-frozen">FROZEN</span>` : ""}
                  ${!frozen && !defaulted ? `<span class="credit-status-pill csp-active">${ratePct}%/s</span>` : ""}
                </span>
              </div>
              <div class="credit-line-meta">
                <span>Principal <b>${fmtEconQty(principal)}c</b> / Limit <b>${fmtEconQty(limit)}c</b> (${utilPct}%)</span>
                <span>Rate <b>${ratePct}%</b>${bc.due_tick != null ? ` · Due T${fmtInt(bc.due_tick)}` : ""}</span>
              </div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">No bilateral sovereign credit lines extended yet (use <code>! extend_credit</code>).</div>`;
  }

  const hhEl = $("mint-households-list");
  if (hhEl) {
    const households = Array.isArray(econ?.household_economies) ? econ.household_economies : [];
    hhEl.innerHTML = households.length
      ? households.map((he) => {
          const rName = he.region_name || (he.region_id != null ? regionName(he.region_id) : "Region");
          const avgWage = Number(he.avg_wage ?? 0);
          const bazaar = Number(he.bazaar_spending ?? 0);
          const tax = Number(he.tax_collected ?? 0);
          const savings = Number(he.avg_savings ?? 0);
          const striking = Number(he.striking_workplaces ?? 0);
          const drainOut = Number(he.brain_drain_out ?? 0);
          const drainIn = Number(he.brain_drain_in ?? 0);
          const drainCls = drainOut > drainIn ? "sem-crit" : drainIn > drainOut ? "sem-ok" : "";
          return `
            <div class="household-econ-row ${striking > 0 ? "is-striking" : ""}">
              <div class="hh-row-head">
                <span class="hh-row-title">
                  <strong>${esc(rName)}</strong>
                  ${striking > 0 ? `<span class="strike-badge">STRIKE${striking > 1 ? ` ×${fmtInt(striking)}` : ""}</span>` : ""}
                </span>
                <span class="hh-row-right">
                  <span class="hh-drain ${drainCls}" title="Master artisans lost / gained via brain drain">drain −${fmtInt(drainOut)}/+${fmtInt(drainIn)}</span>
                  ${regionById(he.region_id) ? `<button type="button" class="jump-link" data-jump-region="${he.region_id}">[→ Town]</button>` : ""}
                </span>
              </div>
              <div class="hh-row-metrics">
                <span>Wage <b>${avgWage.toFixed(1)}c</b></span>
                <span>Bazaar <b>${fmtEconQty(bazaar)}c</b></span>
                <span>Tax <b>${fmtEconQty(tax)}c</b></span>
                <span>Savings <b>${savings.toFixed(1)}c</b></span>
              </div>
            </div>`;
        }).join("")
      : `<div class="empty-hint">Awaiting household coin velocity, wages &amp; strike telemetry…</div>`;
  }

  for (const th of el.querySelectorAll("th[data-mint-sort]")) {
    th.onclick = () => {
      const col = th.dataset.mintSort;
      if (state.mintSortCol === col) {
        state.mintSortDir = state.mintSortDir === "desc" ? "asc" : "desc";
      } else {
        state.mintSortCol = col;
        state.mintSortDir = col === "name" ? "asc" : "desc";
      }
      renderMintTab();
    };
  }
  for (const tr of el.querySelectorAll("tr.bazaar-row[data-region]")) {
    tr.onclick = () => jumpToRegion(Number(tr.dataset.region), { openInspect: true });
  }
  for (const jBtn of el.querySelectorAll("[data-jump-region]")) {
    jBtn.onclick = () => jumpToRegion(Number(jBtn.dataset.jumpRegion), { openInspect: true });
  }
  for (const whBtn of el.querySelectorAll("[data-econ-wh]")) {
    whBtn.onclick = () => {
      state.mintWarehouseRegionId = whBtn.dataset.econWh || "all";
      renderMintTab();
    };
  }
  for (const flyBtn of el.querySelectorAll("[data-fly-convoy]")) {
    flyBtn.onclick = () => {
      const [fx, fy] = String(flyBtn.dataset.flyConvoy || "").split(",").map(Number);
      if (Number.isFinite(fx) && Number.isFinite(fy)) {
        flyToWorld(fx, fy, 1.35, flyBtn.dataset.flyLabel || "Trade Convoy");
      }
    };
  }
  bindDismissableHints(el);
  if (prevScroll > 12) el.scrollTop = prevScroll;
}

// === [TECH] TAB: EMERGENT PHYSICS TECH TREE, POWER GRIDS & 12-MATERIAL REFERENCE ===
function techDomainStyle(domain, label) {
  const s = String(domain || label || "").toLowerCase();
  if (s.includes("electr") || s.includes("dynamo") || s.includes("grid") || s.includes("wire")) {
    return { cls: "td-electric", glyph: "⚡" };
  }
  if (s.includes("steam") || s.includes("boiler") || s.includes("thermal")) {
    return { cls: "td-steam", glyph: "♨" };
  }
  if (s.includes("combust") || s.includes("oil") || s.includes("engine") || s.includes("ic")) {
    return { cls: "td-combustion", glyph: "🔥" };
  }
  if (s.includes("haul") || s.includes("cart") || s.includes("wheel") || s.includes("transport")) {
    return { cls: "td-hauling", glyph: "☸" };
  }
  if (s.includes("metall") || s.includes("smelt") || s.includes("alloy") || s.includes("forge")) {
    return { cls: "td-metallurgy", glyph: "⚒" };
  }
  return { cls: "td-general", glyph: "◈" };
}

function fmtWatts(w) {
  const n = Number(w ?? 0);
  if (!Number.isFinite(n) || n <= 0) return "0 W";
  return `${fmtInt(n)} W`;
}

function fmtMaterialScalar(v) {
  if (v == null || !Number.isFinite(Number(v))) return "—";
  const n = Number(v);
  return Number.isInteger(n) ? String(n) : n.toFixed(1);
}

function renderTechTab() {
  const el = $("tab-tech");
  if (!el) return;
  const prevScroll = el.scrollTop;
  const existingDetails = $("tech-materials-details");
  if (existingDetails) {
    state.techMaterialsOpen = Boolean(existingDetails.open);
  }

  const tech = state.techOverview;
  const blueprints = Array.isArray(tech?.blueprints) ? tech.blueprints : [];
  const powerGrids = Array.isArray(tech?.power_grids) ? tech.power_grids : [];
  const materials = Array.isArray(tech?.materials) ? tech.materials : [];
  const pwrActive = state.worldOverlay === "power";

  // 1. Active Power Grids strip
  const totalGenW = powerGrids.reduce((acc, g) => acc + Math.max(0, Number(g?.generated_watts ?? 0)), 0);
  const gridsHtml = powerGrids.length
    ? powerGrids.map((g) => {
        const genW = Math.max(0, Number(g.generated_watts ?? 0));
        const conW = Math.max(0, Number(g.consumed_watts ?? 0));
        const lossW = Math.max(0, Number(g.line_loss_watts ?? 0));
        const utilPct = genW > 0 ? Math.min(100, Math.round((conW / genW) * 100)) : 0;
        const lossPct = genW > 0 ? Math.min(100 - utilPct, Math.round((lossW / genW) * 100)) : 0;
        const netCls = conW + lossW > genW ? "sem-crit" : utilPct > 80 ? "sem-warn" : "sem-ok";
        const conductor = g.conductor || g.conductor_code || "Conductive Wire";
        const rName = g.region_name || regionName(g.region_id);
        const linkCount = Array.isArray(g.links) ? g.links.length : Number(g.links ?? 0);
        return `
          <div class="power-grid-card" ${g.region_id != null ? `data-region="${g.region_id}"` : ""}>
            <div class="pg-head">
              <div class="pg-title-wrap">
                <strong class="pg-region">⚡ ${esc(rName)}</strong>
                <span class="pg-conductor-pill">${esc(conductor)}</span>
              </div>
              <button type="button" class="jump-link pg-fly-btn"
                data-fly-grid-x="${g.x ?? 128}"
                data-fly-grid-y="${g.y ?? 128}"
                data-fly-grid-name="${esc(rName)}"
                ${g.region_id != null ? `data-fly-grid-region="${g.region_id}"` : ""}>[📍 Fly to Grid]</button>
            </div>
            <div class="pg-stats-row">
              <div class="pg-stat">
                <span class="pg-stat-k">Generated</span>
                <span class="pg-stat-v pg-gen">${esc(fmtWatts(genW))}</span>
              </div>
              <div class="pg-stat">
                <span class="pg-stat-k">Consumed</span>
                <span class="pg-stat-v ${netCls}">${esc(fmtWatts(conW))}</span>
              </div>
              <div class="pg-stat">
                <span class="pg-stat-k">I²R Loss</span>
                <span class="pg-stat-v pg-loss">${esc(fmtWatts(lossW))}</span>
              </div>
            </div>
            <div class="pg-bar-track" title="Load ${utilPct}% · I²R Loss ${lossPct}%">
              <div class="pg-bar-load" style="width:${utilPct}%"></div>
              <div class="pg-bar-loss" style="width:${lossPct}%"></div>
            </div>
            <div class="pg-foot">
              <span>⚒ <strong>${fmtInt(g.powered_workplaces ?? 0)}</strong> powered workplace${Number(g.powered_workplaces ?? 0) === 1 ? "" : "s"}</span>
              <span>⌁ ${fmtInt(g.pole_count ?? 0)} pole${Number(g.pole_count ?? 0) === 1 ? "" : "s"}${linkCount > 0 ? ` · ${fmtInt(linkCount)} span${linkCount === 1 ? "" : "s"}` : ""}</span>
            </div>
          </div>`;
      }).join("")
    : `<div class="empty-hint">No conductive power grids energized yet. Dynamos and power poles will appear here once invented.</div>`;

  // 2. Discovered Tech Blueprints schematic cards
  const blueprintsHtml = blueprints.length
    ? blueprints.map((bp) => {
        const domLbl = String(bp.domain_label || bp.domain || "MECHANISM").replaceAll("_", " ").toUpperCase();
        const dom = techDomainStyle(bp.domain, bp.domain_label);
        const eff = Math.max(0, Math.min(100, Math.round(Number(bp.efficiency_pct ?? 0))));
        const rel = Math.max(0, Math.min(100, Math.round(Number(bp.reliability_pct ?? 0))));
        const powerW = Number(bp.power_watts ?? 0);
        const gridW = Number(bp.grid_watts ?? 0);
        const haulMult = Number(bp.rolling_factor_x10 ?? 0);
        const adopted = Number(bp.adopted_workplaces ?? 0);
        const couplers = Array.isArray(bp.couplers) ? bp.couplers.filter(Boolean) : [];
        const couplerHtml = couplers.length
          ? `<div class="coupler-chain">${couplers
              .map((c, idx) => `${idx > 0 ? `<span class="coupler-arrow" aria-hidden="true">──▶</span>` : ""}<span class="coupler-node">${esc(c)}</span>`)
              .join("")}</div>`
          : "";

        const specPills = [];
        if (powerW > 0) {
          specPills.push(`<span class="tech-spec-pill tsp-watt">⚡ ${esc(fmtWatts(powerW))}</span>`);
        }
        if (gridW > 0 && gridW !== powerW) {
          specPills.push(`<span class="tech-spec-pill tsp-grid">⌁ Grid ${esc(fmtWatts(gridW))}</span>`);
        }
        if (haulMult > 10) {
          specPills.push(`<span class="tech-spec-pill tsp-haul">☸ ${(haulMult / 10).toFixed(1)}× Haul</span>`);
        }
        if (adopted > 0) {
          specPills.push(`<span class="tech-spec-pill tsp-adopt">⚒ ${fmtInt(adopted)} workplace${adopted === 1 ? "" : "s"}</span>`);
        }

        const originName = bp.origin_region_name || (bp.origin_region_id != null ? regionName(bp.origin_region_id) : "Basin");
        const invLabel = bp.inventor_name ? `👤 ${bp.inventor_name}` : `📍 ${originName}`;

        return `
          <article class="tech-card ${dom.cls}" ${bp.origin_region_id != null ? `data-region="${bp.origin_region_id}"` : ""}>
            <div class="tech-card-head">
              <div class="tech-title-wrap">
                <strong class="tech-name">${dom.glyph} ${esc(bp.name || bp.code || `Blueprint #${bp.id}`)}</strong>
                <span class="tech-domain-badge ${dom.cls}">${esc(domLbl)}</span>
              </div>
              <span class="tech-tick-meta">T${bp.discovered_tick ?? "?"} · ${esc(originName)}</span>
            </div>
            ${specPills.length ? `<div class="tech-specs-row">${specPills.join("")}</div>` : ""}
            <div class="tech-meters">
              <div class="tech-meter-row">
                <span class="tm-lbl">Efficiency</span>
                <div class="tm-track"><div class="tm-fill tm-eff" style="width:${eff}%"></div></div>
                <span class="tm-val">${eff}%</span>
              </div>
              <div class="tech-meter-row">
                <span class="tm-lbl">Reliability</span>
                <div class="tm-track"><div class="tm-fill tm-rel" style="width:${rel}%"></div></div>
                <span class="tm-val">${rel}%</span>
              </div>
            </div>
            ${couplerHtml}
            <div class="tech-card-foot">
              <div class="tech-foot-pills">
                ${bp.minted_skill_name ? `<span class="tech-skill-pill">+ Skill: ${esc(bp.minted_skill_name)}</span>` : ""}
                ${bp.codex_archive_id != null ? `<button type="button" class="tech-codex-pill" data-open-codex="${bp.codex_archive_id}" title="Open in [ARCHIVES]">▤ Codex #${bp.codex_archive_id}</button>` : ""}
              </div>
              <button type="button" class="jump-link tech-inventor-btn"
                data-inv-x="${bp.origin_x ?? ""}"
                data-inv-y="${bp.origin_y ?? ""}"
                data-inv-region="${bp.origin_region_id ?? ""}"
                data-inv-person="${bp.inventor_person_id ?? ""}"
                data-inv-label="${esc(bp.inventor_name || bp.name || originName)}"
                title="Fly camera to inventor or origin settlement">[${esc(invLabel)}]</button>
            </div>
          </article>`;
      }).join("")
    : `<div class="empty-hint">${
        tech
          ? "No emergent physics blueprints invented yet. Citizens experiment at workshops, foundries, and cartwrights as basin materials converge."
          : "Awaiting /v1/spectator/tech telemetry from the basin server…"
      }</div>`;

  // 3. Collapsible 12-Material Physics Reference Table
  const matRows = materials.length
    ? materials.map((m) => {
        const tip = `Density ${fmtMaterialScalar(m.density)} · Hardness ${fmtMaterialScalar(m.hardness)} · Tensile ${fmtMaterialScalar(m.tensile)} · Workability ${fmtMaterialScalar(m.workability)}`;
        const condNum = Number(m.conductivity ?? 0);
        const energyNum = Number(m.energy_density ?? 0);
        const sealNum = Number(m.pressure_seal ?? 0);
        return `
          <tr title="${esc(tip)}">
            <td><strong>${esc(m.label || m.code || "Material")}</strong></td>
            <td>${esc(fmtMaterialScalar(m.melt_temp))}</td>
            <td class="${sealNum >= 70 ? "sem-ok" : ""}">${esc(fmtMaterialScalar(m.pressure_seal))}</td>
            <td class="${condNum >= 70 ? "mat-cond-hi" : ""}">${esc(fmtMaterialScalar(m.conductivity))}</td>
            <td class="${energyNum >= 70 ? "mat-energy-hi" : ""}">${esc(fmtMaterialScalar(m.energy_density))}</td>
          </tr>`;
      }).join("")
    : `<tr><td colspan="5" class="empty-hint">Material physics table awaiting server telemetry.</td></tr>`;

  const techHint = renderTabHintHtml(
    "tech",
    "Inspect emergent physics blueprints, coupler chains, minted trade skills, and live I²R conductive power grids across the 256×256 basin."
  );

  el.innerHTML = `
    ${techHint}
    <div class="card tech-grids-section">
      <div class="card-head-row">
        <h3>⚡ Active Power Grids (${powerGrids.length})</h3>
        <div class="tech-head-right">
          ${totalGenW > 0 ? `<span class="rail-count">${esc(fmtWatts(totalGenW))} total</span>` : ""}
          <button type="button" class="tbtn ${pwrActive ? "wm-overlay-on active" : ""}" id="btn-tech-power-overlay" title="Toggle [P: POWER] map overlay">[⚡ ${pwrActive ? "GRID ON" : "GRID VIEW"}]</button>
        </div>
      </div>
      <div class="power-grids-list">${gridsHtml}</div>
    </div>
    <div class="card tech-blueprints-section">
      <div class="card-head-row">
        <h3>◈ Discovered Tech Blueprints</h3>
        <span class="rail-count">${blueprints.length} schematic${blueprints.length === 1 ? "" : "s"}</span>
      </div>
      <div class="tech-blueprints-list">${blueprintsHtml}</div>
    </div>
    <div class="card tech-materials-section">
      <details id="tech-materials-details" class="tech-materials-details" ${state.techMaterialsOpen ? "open" : ""}>
        <summary class="tech-materials-summary">
          <span>▸ 12-Material Physics Reference</span>
          <span class="rail-count">${materials.length || 12} materials</span>
        </summary>
        <div class="material-ref-wrap">
          <table class="diff-table material-ref-table">
            <thead>
              <tr>
                <th>Material</th>
                <th title="Melting point scalar">Melt</th>
                <th title="Pressure seal containment scalar">Seal</th>
                <th title="Electrical conductivity scalar">Cond</th>
                <th title="Fuel / chemical energy density">Energy</th>
              </tr>
            </thead>
            <tbody>${matRows}</tbody>
          </table>
        </div>
      </details>
    </div>
  `;

  const matDetails = $("tech-materials-details");
  if (matDetails) {
    matDetails.ontoggle = () => {
      state.techMaterialsOpen = Boolean(matDetails.open);
    };
  }

  const pwrBtn = $("btn-tech-power-overlay");
  if (pwrBtn) {
    pwrBtn.onclick = () => {
      if (state.view !== "world") {
        state.view = "world";
        updateChips();
        updateZoomBreadcrumb();
        renderStage();
      }
      ensureWorldViewport()?.toggleOverlay("power");
      renderTechTab();
    };
  }

  for (const btn of el.querySelectorAll(".pg-fly-btn[data-fly-grid-x]")) {
    btn.onclick = () => {
      const gx = Number(btn.dataset.flyGridX);
      const gy = Number(btn.dataset.flyGridY);
      const gName = btn.dataset.flyGridName || "Power Grid";
      const rid = btn.dataset.flyGridRegion !== undefined && btn.dataset.flyGridRegion !== ""
        ? Number(btn.dataset.flyGridRegion)
        : null;
      if (state.view !== "world") {
        state.view = "world";
        updateChips();
        updateZoomBreadcrumb();
        renderStage();
      }
      const vp = ensureWorldViewport();
      if (vp) {
        vp.setOverlay("power");
        vp.resize();
        vp.flyTo(Number.isFinite(gx) ? gx : 128, Number.isFinite(gy) ? gy : 128, 1.35, `⚡ ${gName}`);
      } else if (rid != null) {
        jumpToRegion(rid, { openInspect: false });
      }
    };
  }

  for (const btn of el.querySelectorAll(".tech-inventor-btn")) {
    btn.onclick = () => {
      const rx = btn.dataset.invX !== "" ? Number(btn.dataset.invX) : null;
      const ry = btn.dataset.invY !== "" ? Number(btn.dataset.invY) : null;
      const rid = btn.dataset.invRegion !== "" ? Number(btn.dataset.invRegion) : null;
      const pid = btn.dataset.invPerson !== "" ? Number(btn.dataset.invPerson) : null;
      const lbl = btn.dataset.invLabel || "";
      if (rx != null && ry != null && Number.isFinite(rx) && Number.isFinite(ry)) {
        flyToWorld(rx, ry, pid != null ? 1.95 : 1.35, lbl, rid, pid, null);
      } else if (rid != null && Number.isFinite(rid)) {
        const st = (state.worldOverview?.settlements || []).find((s) => s.region_id === rid);
        if (st && st.x != null && st.y != null) {
          flyToWorld(st.x, st.y, pid != null ? 1.95 : 1.25, lbl, rid, pid, null);
        } else {
          jumpToRegion(rid, { openInspect: true });
        }
      }
    };
  }

  for (const btn of el.querySelectorAll(".tech-codex-pill[data-open-codex]")) {
    btn.onclick = () => {
      const archId = Number(btn.dataset.openCodex);
      if (Number.isFinite(archId)) {
        const arch = (state.world?.archives || []).find((a) => a.id === archId);
        if (arch && (arch.entries || []).length > 0) {
          const chip = arch.entries.find((e) => String(e.kind || "").toLowerCase() === "codex_chip") || arch.entries[0];
          state.selectedScrollKey = `${arch.id}:${chip.entry_id}`;
        }
      }
      switchTab("archives");
      renderArchivesTab();
    };
  }

  bindDismissableHints(el);
  if (prevScroll > 12) el.scrollTop = prevScroll;
}

// === [WAR] TAB: CITIZEN LEVIES, PHYSICAL SUPPLY CONVOYS, SKIRMISHES & IDEOLOGIES ===
function warGearLabel(tier) {
  const n = Number(tier ?? 0);
  if (n >= 3) return "Motorized Engine";
  if (n === 2) return "Powered Kit";
  if (n === 1) return "Iron Pikes";
  return "Militia Spears";
}

function warSupplyModeMeta(rawMode) {
  const m = String(rawMode || "pack_bearers").toLowerCase().replace(/[^a-z0-9]+/g, "_");
  if (m.includes("combustion") || m.includes("truck") || m.includes("lorry")) {
    return { icon: "🚛", label: "Combustion Truck", cls: "wsm-truck" };
  }
  if (m.includes("steam")) {
    return { icon: "🚂", label: "Steam Convoy", cls: "wsm-steam" };
  }
  if (m.includes("cart") || m.includes("wagon") || m.includes("freight")) {
    return { icon: "🛒", label: "Freight Carts", cls: "wsm-cart" };
  }
  return { icon: "🐴", label: "Pack Bearers", cls: "wsm-pack" };
}

function warStatusStyle(rawStatus, statusLabel) {
  const s = String(rawStatus || statusLabel || "").toLowerCase();
  const label = String(statusLabel || rawStatus || "MARCHING").replaceAll("_", " ").toUpperCase();
  if (s.includes("engag") || s.includes("combat") || s.includes("fight") || s.includes("skirmish")) {
    return { label, cls: "wst-engaged" };
  }
  if (s.includes("hold") || s.includes("choke") || s.includes("defend") || s.includes("garrison")) {
    return { label, cls: "wst-holding" };
  }
  if (s.includes("return") || s.includes("retreat") || s.includes("withdraw") || s.includes("disband")) {
    return { label, cls: "wst-returning" };
  }
  return { label, cls: "wst-marching" };
}

function parseTilePair(tile) {
  if (!tile) return null;
  if (Array.isArray(tile) && tile.length >= 2) {
    const x = Number(tile[0]);
    const y = Number(tile[1]);
    return Number.isFinite(x) && Number.isFinite(y) ? { x, y } : null;
  }
  if (typeof tile === "object") {
    const x = Number(tile.x);
    const y = Number(tile.y);
    return Number.isFinite(x) && Number.isFinite(y) ? { x, y } : null;
  }
  return null;
}

function renderWarTab() {
  const el = $("tab-war");
  if (!el) return;
  const prevScroll = el.scrollTop;

  const conflict = state.conflictOverview;
  const levies = Array.isArray(conflict?.levies) ? conflict.levies : [];
  const trains = Array.isArray(conflict?.supply_trains) ? conflict.supply_trains : [];
  const skirmishes = Array.isArray(conflict?.skirmishes)
    ? conflict.skirmishes.slice().sort((a, b) => Number(b?.tick ?? 0) - Number(a?.tick ?? 0))
    : [];
  const ideologies = Array.isArray(conflict?.ideologies)
    ? conflict.ideologies.slice().sort((a, b) => Number(b?.tension_score ?? 0) - Number(a?.tension_score ?? 0))
    : [];

  // Map supply trains by levy_id so each levy displays its linked physical supply convoys
  const trainsByLevy = new Map();
  const orphanTrains = [];
  const levyIds = new Set(levies.map((l) => l?.id).filter((id) => id != null));
  for (const tr of trains) {
    if (!tr) continue;
    if (tr.levy_id != null && levyIds.has(tr.levy_id)) {
      if (!trainsByLevy.has(tr.levy_id)) trainsByLevy.set(tr.levy_id, []);
      trainsByLevy.get(tr.levy_id).push(tr);
    } else {
      orphanTrains.push(tr);
    }
  }

  // Detect ideology axis scale (-100..100 vs -1..1) across all entries so small values render accurately
  let maxAxisAbs = 0;
  for (const idl of ideologies) {
    for (const k of ["commons_vs_guild", "ecology_vs_industry", "open_vs_secret", "autonomy_vs_state"]) {
      const v = Math.abs(Number(idl?.[k] ?? 0));
      if (Number.isFinite(v) && v > maxAxisAbs) maxAxisAbs = v;
    }
  }
  const axisScale = maxAxisAbs > 1.5 ? 100 : 1;

  // 1. Active Citizen Levies & Supply Trains
  const renderTrainStrip = (tr) => {
    const m = warSupplyModeMeta(tr.mode);
    const flagHtml = tr.intercepted
      ? `<span class="war-supply-flag wsf-intercepted">✕ INTERCEPTED</span>`
      : tr.returning
      ? `<span class="war-supply-flag wsf-returning">↩ RETURNING</span>`
      : `<span class="war-supply-flag wsf-active">▶ EN ROUTE</span>`;
    return `
      <div class="war-supply-strip ${tr.intercepted ? "war-supply-intercepted" : ""}">
        <span class="war-supply-info">
          <span class="war-supply-mode ${m.cls}">${m.icon} ${esc(m.label)}</span>
          <span class="war-supply-rations">· <b>${fmtInt(tr.cargo_rations ?? 0)}</b> rations</span>
          ${flagHtml}
        </span>
        ${
          tr.x != null && tr.y != null
            ? `<button type="button" class="jump-link war-fly-btn"
                data-war-x="${tr.x}" data-war-y="${tr.y}" data-war-zoom="1.5"
                data-war-label="${esc(`${m.icon} ${m.label}`)}">[📍]</button>`
            : ""
        }
      </div>`;
  };

  const leviesHtml = levies.length
    ? levies.map((lv) => {
        const crestCol = lv.actor_id != null
          ? getFactionHeraldry(lv.actor_id, null, lv.actor_name).primary
          : "#e2584f";
        const st = warStatusStyle(lv.status, lv.status_label);
        const gearLbl = lv.gear_label || warGearLabel(lv.gear_tier);
        const membersCount = Number(lv.member_count ?? (Array.isArray(lv.members) ? lv.members.length : 0));
        const rations = Math.max(0, Number(lv.supply_rations ?? 0));
        const maxRations = Math.max(40, membersCount * 12);
        const ratPct = Math.max(0, Math.min(100, Math.round((rations / maxRations) * 100)));
        const ratCls = ratPct >= 50 ? "wm-ok" : ratPct >= 20 ? "wm-warn" : "wm-crit";

        const rawMorale = Number(lv.morale ?? 0);
        const moralePct = Math.max(0, Math.min(100, Math.round(rawMorale <= 1.05 && rawMorale > 0 ? rawMorale * 100 : rawMorale)));
        const morCls = moralePct >= 60 ? "wm-ok" : moralePct >= 30 ? "wm-warn" : "wm-crit";

        const homeName = lv.home_region_name || (lv.home_region_id != null ? regionName(lv.home_region_id) : "Home");
        const targetName = lv.target_region_name || (lv.target_region_id != null ? regionName(lv.target_region_id) : "Frontier");
        const choke = parseTilePair(lv.chokepoint_tile);

        const membersList = Array.isArray(lv.members) ? lv.members : [];
        const membersHtml = membersList.length
          ? `<div class="war-members-wrap">
              <div class="war-sublabel">Drafted Citizens (${fmtInt(membersCount)})</div>
              <div class="war-members-pills">
                ${membersList
                  .map((m) => {
                    const hp = m.health != null ? ` · HP ${Math.round(Number(m.health) <= 1.05 ? Number(m.health) * 100 : Number(m.health))}%` : "";
                    const tip = `${m.emergent_title || "Levy Citizen"}${hp} — click to inspect citizen`;
                    return `<button type="button" class="war-citizen-pill"
                      data-war-person="${m.id}"
                      data-war-region="${lv.home_region_id ?? ""}"
                      data-war-x="${lv.x ?? ""}"
                      data-war-y="${lv.y ?? ""}"
                      data-war-label="${esc(m.name || `Citizen #${m.id}`)}"
                      title="${esc(tip)}">[👤 ${esc(m.name || `Citizen #${m.id}`)}]</button>`;
                  })
                  .join("")}
              </div>
            </div>`
          : `<div class="war-members-empty">Drafted Citizens: <b>${fmtInt(membersCount)}</b></div>`;

        const linkedTrains = trainsByLevy.get(lv.id) || [];
        const trainsHtml = linkedTrains.length
          ? `<div class="war-supply-list">${linkedTrains.map(renderTrainStrip).join("")}</div>`
          : `<div class="war-supply-none">No active physical supply convoy dispatched yet.</div>`;

        return `
          <article class="war-levy-card" style="border-left-color:${esc(crestCol)}">
            <div class="war-levy-head">
              <div class="war-levy-title-wrap">
                <span class="war-crest-dot" style="background:${esc(crestCol)}"></span>
                <strong class="war-levy-name">⚔ ${esc(lv.name || `Citizen Levy #${lv.id}`)}</strong>
              </div>
              <span class="war-status-pill ${st.cls}">${esc(st.label)}</span>
            </div>
            <div class="war-levy-meta">
              <span class="war-actor-lbl" style="color:${esc(crestCol)}">${esc(lv.actor_name || actorShortName(lv.actor_id))}</span>
              <span>· ${esc(homeName)} → ${esc(targetName)}</span>
              ${lv.created_tick != null ? `<span>· T${fmtInt(lv.created_tick)}</span>` : ""}
            </div>
            <div class="war-badges-row">
              <span class="war-gear-badge wt-tier-${Math.min(3, Math.max(0, Number(lv.gear_tier ?? 0)))}">⚙ ${esc(gearLbl)}${lv.gear_units_crafted != null ? ` (${fmtInt(lv.gear_units_crafted)})` : ""}</span>
              <span class="war-stat-chip">👥 ${fmtInt(membersCount)} drafted</span>
              ${lv.strength_score != null ? `<span class="war-stat-chip">⚡ Str ${fmtInt(lv.strength_score)}</span>` : ""}
            </div>
            <div class="war-meters">
              <div class="war-meter-row">
                <span class="wm-lbl">Rations</span>
                <div class="wm-track"><div class="wm-fill ${ratCls}" style="width:${ratPct}%"></div></div>
                <span class="wm-val">${fmtInt(rations)}</span>
              </div>
              <div class="war-meter-row">
                <span class="wm-lbl">Morale</span>
                <div class="wm-track"><div class="wm-fill ${morCls}" style="width:${moralePct}%"></div></div>
                <span class="wm-val">${moralePct}%</span>
              </div>
            </div>
            ${membersHtml}
            ${trainsHtml}
            <div class="war-card-foot">
              <button type="button" class="jump-link war-fly-btn"
                data-war-x="${lv.x ?? 128}"
                data-war-y="${lv.y ?? 128}"
                data-war-zoom="1.45"
                data-war-label="${esc(`⚔ ${lv.name || `Levy #${lv.id}`}`)}">[📍 Follow Levy]</button>
              ${
                choke
                  ? `<button type="button" class="jump-link war-fly-btn"
                      data-war-x="${choke.x}"
                      data-war-y="${choke.y}"
                      data-war-zoom="1.45"
                      data-war-label="Bridge Chokepoint">[⌖ Chokepoint (${Math.round(choke.x)},${Math.round(choke.y)})]</button>`
                  : `<span class="war-pos-txt">(${Math.round(lv.x ?? 0)}, ${Math.round(lv.y ?? 0)})</span>`
              }
            </div>
          </article>`;
      }).join("")
    : `<div class="empty-hint">${
        conflict
          ? "No citizen levies currently mobilized. Levies muster from Barracks when ideological or water tension crosses the flashpoint."
          : "Awaiting /v1/spectator/conflict telemetry from the basin server…"
      }</div>`;

  const orphanTrainsHtml = orphanTrains.length
    ? `<div class="war-orphan-trains">
        <div class="war-sublabel">In-Transit Supply Convoys (${orphanTrains.length})</div>
        ${orphanTrains.map(renderTrainStrip).join("")}
      </div>`
    : "";

  // 2. Chokepoint Skirmishes Log
  const skirmishesHtml = skirmishes.length
    ? skirmishes.slice(0, 18).map((sk) => {
        const winner = sk.winner_name || sk.winner || null;
        const casualties = sk.casualties != null ? sk.casualties : sk.total_casualties != null ? sk.total_casualties : null;
        return `
          <article class="war-skirmish-card">
            <div class="war-skirmish-head">
              <div class="war-skirmish-title-wrap">
                <span class="war-sk-tick">T${fmtInt(sk.tick ?? 0)}</span>
                <span class="war-terrain-pill">⚔ ${esc(sk.terrain_note || "Chokepoint Clash")}</span>
              </div>
              <button type="button" class="jump-link war-fly-btn"
                data-war-x="${sk.x ?? 128}"
                data-war-y="${sk.y ?? 128}"
                data-war-zoom="1.55"
                data-war-label="${esc(`⚔ ${sk.terrain_note || "Chokepoint Skirmish"}`)}">[📍 Jump to Chokepoint]</button>
            </div>
            ${
              winner || casualties != null
                ? `<div class="war-skirmish-pills">
                    ${winner ? `<span class="war-sk-pill wsp-win">⚑ Victor: ${esc(winner)}</span>` : ""}
                    ${casualties != null ? `<span class="war-sk-pill wsp-cas">☠ Casualties: ${fmtInt(casualties)}</span>` : ""}
                  </div>`
                : ""
            }
            <div class="war-skirmish-summary">${esc(sk.summary || "Forces clashed along the chokepoint corridor.")}</div>
          </article>`;
      }).join("")
    : `<div class="empty-hint">No chokepoint skirmishes recorded yet. Contested bridges and river crossings will log here.</div>`;

  // 3. Regional Ideologies & Downstream Tension
  const renderAxisBar = (leftLbl, rightLbl, rawVal) => {
    const val = Number(rawVal ?? 0);
    const norm = Math.max(-1, Math.min(1, Number.isFinite(val) ? val / axisScale : 0));
    const thumbPct = 50 + norm * 46;
    const fillLeft = norm >= 0 ? 50 : 50 + norm * 46;
    const fillWidth = Math.abs(norm) * 46;
    const sideCls = norm > 0.12 ? "ia-right" : norm < -0.12 ? "ia-left" : "ia-mid";
    const numTxt = axisScale === 100 ? `${Math.round(val) > 0 ? "+" : ""}${Math.round(val)}` : `${val > 0 ? "+" : ""}${Math.round(val * 100)}`;
    return `
      <div class="ideol-axis-row" title="${esc(leftLbl)} ↔ ${esc(rightLbl)}: ${esc(numTxt)}">
        <span class="ideol-pole ip-left ${norm < -0.15 ? "is-dom" : ""}">${esc(leftLbl)}</span>
        <div class="ideol-track">
          <div class="ideol-center-tick"></div>
          <div class="ideol-fill ${sideCls}" style="left:${fillLeft.toFixed(1)}%;width:${fillWidth.toFixed(1)}%"></div>
          <div class="ideol-thumb ${sideCls}" style="left:${thumbPct.toFixed(1)}%"></div>
        </div>
        <span class="ideol-pole ip-right ${norm > 0.15 ? "is-dom" : ""}">${esc(rightLbl)}</span>
      </div>`;
  };

  const ideologiesHtml = ideologies.length
    ? ideologies.map((idl) => {
        const crestCol = idl.actor_id != null
          ? getFactionHeraldry(idl.actor_id, null, idl.actor_name).primary
          : "#c79a4b";
        const tension = Math.max(0, Math.round(Number(idl.tension_score ?? 0)));
        const weariness = Math.max(0, Math.round(Number(idl.war_weariness ?? 0)));
        const tenCls = tension >= 70 ? "ip-crit" : tension >= 40 ? "ip-warn" : "ip-calm";
        const wearCls = weariness >= 65 ? "ip-crit" : weariness >= 35 ? "ip-warn" : "ip-calm";
        const rName = idl.region_name || (idl.region_id != null ? regionName(idl.region_id) : "Settlement");
        return `
          <article class="ideol-card" style="border-left-color:${esc(crestCol)}" ${idl.region_id != null ? `data-region="${idl.region_id}"` : ""}>
            <div class="ideol-head">
              <div class="ideol-title-wrap">
                <strong class="ideol-region">${esc(rName)}</strong>
                ${idl.actor_name ? `<span class="ideol-actor" style="color:${esc(crestCol)}">${esc(idl.actor_name)}</span>` : ""}
              </div>
              <button type="button" class="jump-link war-fly-btn"
                data-war-x="${idl.x ?? 128}"
                data-war-y="${idl.y ?? 128}"
                data-war-zoom="1.15"
                data-war-label="${esc(rName)}">[📍]</button>
            </div>
            <div class="ideol-pills-row">
              ${idl.dominant_ethos ? `<span class="ideol-ethos-pill">◈ ${esc(idl.dominant_ethos)}</span>` : ""}
              <span class="ideol-metric-pill ideol-pill-tension ${tenCls}">🔥 Tension ${tension}</span>
              <span class="ideol-metric-pill ideol-pill-weariness ${wearCls}">⏳ Weariness ${weariness}</span>
            </div>
            <div class="ideol-axes">
              ${renderAxisBar("Commons", "Guild", idl.commons_vs_guild)}
              ${renderAxisBar("Ecology", "Industry", idl.ecology_vs_industry)}
              ${renderAxisBar("Open", "Secret", idl.open_vs_secret)}
              ${renderAxisBar("Autonomy", "State", idl.autonomy_vs_state)}
            </div>
            ${idl.drift_summary ? `<div class="ideol-drift">↳ ${esc(idl.drift_summary)}</div>` : ""}
          </article>`;
      }).join("")
    : `<div class="empty-hint">No regional ideological profiles loaded yet.</div>`;

  const warHint = renderTabHintHtml(
    "war",
    "Track mobilized citizen levies, physical supply convoys along basin roads, chokepoint skirmishes, and how trade, ecology & crises drift each settlement's ideology."
  );

  const overview = state.worldOverview;
  const borderDisputes = Array.isArray(overview?.border_disputes)
    ? overview.border_disputes
    : Array.isArray(conflict?.border_disputes)
    ? conflict.border_disputes
    : [];
  const landClaims = Array.isArray(overview?.land_claims) ? overview.land_claims : [];

  el.innerHTML = `
    ${warHint}
    <div class="card war-section">
      <div class="card-head-row">
        <h3>⚑ Active Border Disputes &amp; Land Claims</h3>
        <span class="rail-count">${borderDisputes.length} dispute${borderDisputes.length === 1 ? "" : "s"} · ${landClaims.length} claim${landClaims.length === 1 ? "" : "s"}</span>
      </div>
      <div class="war-disputes-list" id="war-disputes-list"></div>
    </div>
    <div class="card war-section">
      <div class="card-head-row">
        <h3>⚔ Active Citizen Levies &amp; Supply Trains</h3>
        <span class="rail-count">${levies.length} lev${levies.length === 1 ? "y" : "ies"} · ${trains.length} convoy${trains.length === 1 ? "" : "s"}</span>
      </div>
      <div class="war-levies-list">${leviesHtml}</div>
      ${orphanTrainsHtml}
    </div>
    <div class="card war-section">
      <div class="card-head-row">
        <h3>⌖ Chokepoint Skirmishes Log</h3>
        <span class="rail-count">${skirmishes.length} battle${skirmishes.length === 1 ? "" : "s"}</span>
      </div>
      <div class="war-skirmishes-list">${skirmishesHtml}</div>
    </div>
    <div class="card war-section">
      <div class="card-head-row">
        <h3>◈ Regional Ideologies &amp; Tension</h3>
        <span class="rail-count">${ideologies.length} town${ideologies.length === 1 ? "" : "s"}</span>
      </div>
      <div class="war-ideologies-list">${ideologiesHtml}</div>
    </div>
  `;

  const disputesEl = $("war-disputes-list");
  if (disputesEl) {
    if (borderDisputes.length) {
      disputesEl.innerHTML = borderDisputes.map((bd) => {
        const nameA = bd.actor_a_name || actorShortName(bd.actor_a);
        const nameB = bd.actor_b_name || actorShortName(bd.actor_b);
        const colA = bd.actor_a != null ? actorColor(bd.actor_a) : "#e2584f";
        const colB = bd.actor_b != null ? actorColor(bd.actor_b) : "#f0c451";
        const overlap = Number(bd.overlap_tiles ?? 0);
        const tension = Number(bd.tension_bonus ?? 0);
        const dx = Number(bd.x ?? 128);
        const dy = Number(bd.y ?? 128);
        return `
          <article class="border-dispute-card">
            <div class="border-dispute-head">
              <span class="border-dispute-pair">
                <strong style="color:${esc(colA)}">${esc(nameA)}</strong>
                <span class="border-dispute-vs">vs</span>
                <strong style="color:${esc(colB)}">${esc(nameB)}</strong>
              </span>
              <button type="button" class="jump-link war-fly-btn"
                data-war-x="${dx}"
                data-war-y="${dy}"
                data-war-zoom="1.45"
                data-war-label="${esc(`⚑ ${nameA} vs ${nameB} Dispute`)}">[JUMP]</button>
            </div>
            <div class="border-dispute-meta">
              <span class="dispute-overlap-pill">◈ ${fmtInt(overlap)} overlap tile${overlap === 1 ? "" : "s"}</span>
              ${tension > 0 ? `<span class="dispute-tension-pill">+${Math.round(tension)} tension</span>` : ""}
              <span>(${Math.round(dx)}, ${Math.round(dy)})${bd.opened_tick != null ? ` · T${fmtInt(bd.opened_tick)}` : ""}</span>
            </div>
          </article>`;
      }).join("");
    } else if (landClaims.length) {
      disputesEl.innerHTML = `<div class="empty-hint">${fmtInt(landClaims.length)} territorial land claim${landClaims.length === 1 ? "" : "s"} staked across the basin — no overlapping border disputes yet.</div>`;
    } else {
      disputesEl.innerHTML = `<div class="empty-hint">No active border disputes or territorial claims yet (use <code>! claim_land</code>).</div>`;
    }
  }

  for (const btn of el.querySelectorAll(".war-fly-btn[data-war-x]")) {
    btn.onclick = () => {
      const wx = Number(btn.dataset.warX);
      const wy = Number(btn.dataset.warY);
      const wz = Number(btn.dataset.warZoom) || 1.45;
      const lbl = btn.dataset.warLabel || "";
      flyToWorld(Number.isFinite(wx) ? wx : 128, Number.isFinite(wy) ? wy : 128, wz, lbl, null, null, null);
    };
  }

  for (const btn of el.querySelectorAll(".war-citizen-pill[data-war-person]")) {
    btn.onclick = () => {
      const pid = Number(btn.dataset.warPerson);
      const rid = btn.dataset.warRegion !== "" ? Number(btn.dataset.warRegion) : null;
      const wx = btn.dataset.warX !== "" ? Number(btn.dataset.warX) : null;
      const wy = btn.dataset.warY !== "" ? Number(btn.dataset.warY) : null;
      const lbl = btn.dataset.warLabel || "";
      if (wx != null && wy != null && Number.isFinite(wx) && Number.isFinite(wy)) {
        flyToWorld(wx, wy, 1.95, lbl, Number.isFinite(rid) ? rid : null, pid, null);
      } else if (Number.isFinite(pid)) {
        selectWorldCitizen(Number.isFinite(rid) ? rid : null, pid);
      }
    };
  }

  bindDismissableHints(el);
  if (prevScroll > 12) el.scrollTop = prevScroll;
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
  const armed = state.gmArmedTool;
  const logHtml = (state.gmFeedbackLog || []).length
    ? `<div class="gm-log-list">${state.gmFeedbackLog.map((line) => `<div class="gm-log-row">${esc(line)}</div>`).join("")}</div>`
    : "";

  el.innerHTML = `
    <div class="card gm-toolbelt-card ${armed ? "is-armed" : ""}">
      <div class="card-head-row">
        <h3>⌖ Click-on-Map GM Toolbelt</h3>
        <span class="badge ${armed ? "coup" : ""}">${armed ? `ARMED: ${esc(gmToolDisplayLabel(armed))}` : "IDLE"}</span>
      </div>
      <div class="gm-toolbelt-hint">
        ${armed
          ? "Click any region on the Isometric Basin Map to inject immediately. Press [Esc] or click [✖ Disarm] to return to normal inspect."
          : "Arm a paint tool below, then click directly on any region on the Isometric Map to inject an event."}
      </div>
      <div class="gm-paint-grid">
        <button id="btn-gm-paint-storm" class="tbtn gm-paint-btn ${armed === "glass_storm" ? "armed" : ""}">[⚡ Paint Glass Storm]</button>
        <button id="btn-gm-paint-unrest" class="tbtn gm-paint-btn ${armed === "unrest_spike" ? "armed" : ""}">[🔥 Paint Unrest Spike]</button>
        <button id="btn-gm-paint-rumor" class="tbtn gm-paint-btn ${armed === "forged_rumor" ? "armed" : ""}">[✉ Paint Forged Rumor]</button>
        <button id="btn-gm-disarm" class="tbtn ${armed ? "danger" : ""}" ${armed ? "" : "disabled"}>[✖ Disarm]</button>
      </div>
      <div id="gm-feedback" class="empty-hint">${esc(state.gmFeedbackLog[0] || "")}</div>
      ${logHtml}
    </div>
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
  `;

  if (prevReg) $("gm-crisis-reg").value = prevReg;
  if (prevFrom) $("gm-forge-from").value = prevFrom;
  if (prevTo) $("gm-forge-to").value = prevTo;

  $("btn-gm-paint-storm").onclick = () => setGmArmedTool(state.gmArmedTool === "glass_storm" ? null : "glass_storm");
  $("btn-gm-paint-unrest").onclick = () => setGmArmedTool(state.gmArmedTool === "unrest_spike" ? null : "unrest_spike");
  $("btn-gm-paint-rumor").onclick = () => setGmArmedTool(state.gmArmedTool === "forged_rumor" ? null : "forged_rumor");
  $("btn-gm-disarm").onclick = () => setGmArmedTool(null);

  $("btn-gm-crisis").onclick = async () => {
    try {
      const r = await apiPost("/v1/gm/inject", { kind: "succession_crisis", region_id: Number($("gm-crisis-reg").value) });
      const msg = r.note || "Crisis injected.";
      state.gmFeedbackLog = [`T${r.tick ?? w.tick} · ${msg}`, ...(state.gmFeedbackLog || [])].slice(0, 8);
      $("gm-feedback").textContent = msg;
      showGmToast(`✓ ${msg}`, false);
      refreshAll();
    } catch (err) {
      $("gm-feedback").textContent = `error: ${err.message}`;
      showGmToast(`✖ ${err.message}`, true);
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
      const msg = r.note || "Forged courier dispatched.";
      state.gmFeedbackLog = [`T${r.tick ?? w.tick} · ${msg}`, ...(state.gmFeedbackLog || [])].slice(0, 8);
      $("gm-feedback").textContent = msg;
      showGmToast(`✓ ${msg}`, false);
      refreshAll();
    } catch (err) {
      $("gm-feedback").textContent = `error: ${err.message}`;
      showGmToast(`✖ ${err.message}`, true);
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
  if (state.view === "world") worldViewport?.resize();
  else if (state.view === "iso") isoViewport?.resize();
  else if (state.view === "df") renderDfCanvas();
});

window.addEventListener("keydown", (ev) => {
  const tag = ev.target?.tagName;
  const typing = tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT";

  if (ev.key === "Escape") {
    if (isLangLibraryOpen()) {
      closeLangLibrary();
      return;
    }
    if (window.SiltFinder?.isOpen?.()) {
      window.SiltFinder.close();
      return;
    }
    if (window.SiltTale?.isOpen?.()) {
      window.SiltTale.close();
      return;
    }
    if (closeOnboardingOverlays()) {
      return;
    }
    if (state.worldFeatureCard) {
      state.worldFeatureCard = null;
      if (worldViewport) worldViewport.selectedFeature = null;
      renderWorldHoverCard(null);
      return;
    }
    if (state.gmArmedTool) {
      setGmArmedTool(null);
      return;
    }
    if (state.zoomedRegionId != null) exitSiteZoom();
    if (state.legendPinned) {
      state.legendPinned = false;
      $("legend-popover").classList.add("hidden");
      $("btn-legend-toggle").classList.remove("active");
    }
    return;
  }

  if (typing || ev.ctrlKey || ev.metaKey || ev.altKey) return;

  if (state.view === "world") {
    const vp = ensureWorldViewport();
    if (!vp) return;
    if (ev.key === "g" || ev.key === "G") {
      vp.toggleOverlay("geology");
    } else if (ev.key === "e" || ev.key === "E") {
      vp.toggleOverlay("ecology");
    } else if (ev.key === "p" || ev.key === "P") {
      vp.toggleOverlay("power");
    } else if (ev.key === "t" || ev.key === "T") {
      vp.toggleOverlay("topo");
    } else if (ev.key === "l" || ev.key === "L") {
      toggleWorldBordersOverlay();
    } else if (ev.key === "h" || ev.key === "H") {
      toggleWorldRiversOverlay();
    } else if (ev.key === "r" || ev.key === "R") {
      vp.resetCamera(true);
    } else if (ev.key === "+" || ev.key === "=") {
      vp.zoomBy(1.42);
    } else if (ev.key === "-" || ev.key === "_") {
      vp.zoomBy(1 / 1.42);
    }
    return;
  }

  if ((ev.key === "b" || ev.key === "B") && state.view === "iso") {
    toggleIsoBioLayer();
  } else if ((ev.key === "u" || ev.key === "U") && state.view === "iso") {
    const vp = ensureIsoViewport();
    if (vp) {
      syncIsoState();
      vp.toggleUnderground();
      state.isoUnderground = Boolean(vp.underground);
      state.isoBioOverlay = Boolean(vp.bioOverlay);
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
async function toggleIsoBioLayer(force) {
  if (state.view !== "iso") {
    state.view = "iso";
    updateChips();
  }
  const vp = ensureIsoViewport();
  if (!vp) return;
  if (state.zoomedRegionId == null) {
    const rid = state.selectedRegionId ?? state.world?.regions?.[0]?.id;
    if (rid == null) return;
    await enterSiteZoom(rid);
  }
  syncIsoState();
  const next = typeof force === "boolean" ? vp.setBioOverlay(force) : vp.toggleBioOverlay();
  state.isoBioOverlay = Boolean(next);
  state.isoUnderground = Boolean(vp.underground);
  updateZoomBreadcrumb();
}

$("btn-iso-reset").onclick = () => isoViewport?.resetCamera(true);
if ($("btn-iso-bio")) {
  $("btn-iso-bio").onclick = () => toggleIsoBioLayer();
}
$("btn-iso-underground").onclick = () => {
  const vp = ensureIsoViewport();
  if (vp) {
    syncIsoState();
    vp.toggleUnderground();
    state.isoUnderground = Boolean(vp.underground);
    state.isoBioOverlay = Boolean(vp.bioOverlay);
    updateZoomBreadcrumb();
  }
};
if ($("btn-wm-geology")) {
  $("btn-wm-geology").onclick = () => ensureWorldViewport()?.toggleOverlay("geology");
}
if ($("btn-wm-ecology")) {
  $("btn-wm-ecology").onclick = () => ensureWorldViewport()?.toggleOverlay("ecology");
}
if ($("btn-wm-power")) {
  $("btn-wm-power").onclick = () => ensureWorldViewport()?.toggleOverlay("power");
}
if ($("wm-toggle-topo")) {
  $("wm-toggle-topo").onclick = () => ensureWorldViewport()?.toggleOverlay("topo");
}
if ($("wm-toggle-borders")) {
  $("wm-toggle-borders").onclick = () => toggleWorldBordersOverlay();
}
if ($("wm-toggle-rivers")) {
  $("wm-toggle-rivers").onclick = () => toggleWorldRiversOverlay();
}
syncWorldLayerButtons();
if ($("btn-wm-zoom-in")) {
  $("btn-wm-zoom-in").onclick = () => ensureWorldViewport()?.zoomBy(1.45);
}
if ($("btn-wm-zoom-out")) {
  $("btn-wm-zoom-out").onclick = () => ensureWorldViewport()?.zoomBy(1 / 1.45);
}
if ($("btn-wm-reset")) {
  $("btn-wm-reset").onclick = () => ensureWorldViewport()?.resetCamera(true);
}
if ($("btn-cinema-follow")) {
  $("btn-cinema-follow").onclick = () => toggleCinemaFollow();
}
if ($("btn-open-tale")) {
  $("btn-open-tale").onclick = () => window.SiltTale?.open();
}
if ($("btn-lang-library")) {
  $("btn-lang-library").onclick = () => openLangLibrary();
}
if ($("btn-open-tour")) {
  $("btn-open-tour").onclick = () => openTour(0);
}
if ($("btn-open-guide")) {
  $("btn-open-guide").onclick = () => openFieldGuide();
}
if ($("btn-gm-unlock")) {
  $("btn-gm-unlock").onclick = (ev) => {
    ev.stopPropagation();
    const wrap = $("auth-wrap");
    if (wrap) {
      wrap.classList.add("open");
      $("input-token")?.focus();
    }
  };
}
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
    if (state.view === "world" && !state.worldOverview) {
      fetchWorldOverview(true);
    } else if (state.view === "iso" && state.zoomedRegionId != null) {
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

// === Onboarding Tour & Illustrated Field Guide Wiring ===
initOnboarding({
  onOpenDistrict: () => {
    const rid = state.zoomedRegionId ?? state.selectedRegionId ?? state.world?.regions?.[0]?.id;
    if (rid != null) {
      if (state.view !== "iso") {
        state.view = "iso";
        updateChips();
      }
      if (state.zoomedRegionId !== rid) {
        enterSiteZoom(rid);
      }
    }
  },
  onToggleBio: (enabled) => {
    const vp = ensureIsoViewport();
    if (!vp) return;
    if (typeof enabled === "boolean") vp.setBioOverlay(enabled);
    else vp.toggleBioOverlay();
    state.isoBioOverlay = Boolean(vp.bioOverlay);
    state.isoUnderground = Boolean(vp.underground);
    updateZoomBreadcrumb();
  },
  onToggleUnderground: (enabled) => {
    const vp = ensureIsoViewport();
    if (!vp) return;
    vp.toggleUnderground(enabled);
    state.isoUnderground = Boolean(vp.underground);
    state.isoBioOverlay = Boolean(vp.bioOverlay);
    updateZoomBreadcrumb();
  },
  onOpenTab: (tabName) => {
    if (tabName) switchTab(tabName);
  },
  onSelectRandomCitizen: () => {
    const rid = state.zoomedRegionId ?? state.selectedRegionId ?? state.world?.regions?.[0]?.id;
    if (rid != null) meetCitizenInRegion(rid);
  },
  onExitZoom: () => {
    if (state.zoomedRegionId != null) exitSiteZoom();
  },
});

// === Cross-Civ [📚 LANG] SiltLang Program Library Modal ===
function isLangLibraryOpen() {
  const modal = $("lang-library-modal");
  return Boolean(modal && !modal.hidden && state.langLibrary.open);
}

function updateLangLibraryControls() {
  const ll = state.langLibrary;
  const gBtn = $("btn-lang-scope-global");
  const wBtn = $("btn-lang-scope-world");
  if (gBtn) gBtn.classList.toggle("active", ll.scope !== "world");
  if (wBtn) wBtn.classList.toggle("active", ll.scope === "world");

  const chipsWrap = $("lang-kind-chips");
  if (chipsWrap) {
    for (const btn of chipsWrap.querySelectorAll("button")) {
      if (btn.dataset.langErrors === "true") {
        btn.classList.toggle("active", Boolean(ll.onlyErrors));
      } else {
        const k = btn.dataset.langKind ?? "";
        const isActive = k === "" ? (ll.kind === "" && !ll.onlyErrors) : ll.kind === k;
        btn.classList.toggle("active", isActive);
      }
    }
  }

  const sel = $("lang-model-filter");
  if (sel) sel.value = ll.model || "";
  const inp = $("lang-search-input");
  if (inp && document.activeElement !== inp) inp.value = ll.q || "";
}

function syncLangModelSelect(byModel) {
  const sel = $("lang-model-filter");
  if (!sel) return;
  const ll = state.langLibrary;
  const merged = new Set(ll.knownModels || []);
  for (const row of byModel || []) {
    if (row?.model) merged.add(String(row.model));
  }
  if (ll.model) merged.add(ll.model);
  ll.knownModels = [...merged].sort((a, b) => a.localeCompare(b));

  const prevVal = ll.model || "";
  sel.innerHTML =
    `<option value="">All Models</option>` +
    ll.knownModels
      .map((m) => `<option value="${esc(m)}">${esc(m)}</option>`)
      .join("");
  sel.value = prevVal;
}

function renderLangAnalytics(data) {
  const el = $("lang-analytics");
  if (!el) return;
  const ll = state.langLibrary;

  if (ll.loading && !data) {
    el.innerHTML = `<div class="empty-hint">Querying SiltLang program corpus…</div>`;
    return;
  }
  if (ll.error && !data) {
    el.innerHTML = `<div class="lang-err-banner">Failed to load SiltLang library: ${esc(ll.error)}</div>`;
    return;
  }
  if (!data) {
    el.innerHTML = `<div class="empty-hint">No SiltLang telemetry recorded yet.</div>`;
    return;
  }

  const total = Number(data.total_recorded ?? 0);
  const worlds = Number(data.total_worlds ?? 0);
  const okTotal = Number(data.total_ok ?? 0);
  const errTotal = Number(data.total_errors ?? 0);
  const denom = okTotal + errTotal;
  const passRate = denom > 0 ? ((okTotal / denom) * 100).toFixed(1) : (total > 0 ? "100.0" : "—");
  const passCls = denom === 0 ? "mid" : (okTotal / denom) >= 0.9 ? "ok" : (okTotal / denom) >= 0.75 ? "warn" : "crit";

  const byModel = Array.isArray(data.by_model) ? data.by_model : [];
  const topErrors = Array.isArray(data.top_errors) ? data.top_errors : [];
  const topVerbs = Array.isArray(data.top_verbs) ? data.top_verbs : [];
  const topColls = Array.isArray(data.top_collections) ? data.top_collections : [];

  const summaryHtml = `
    <div class="lang-summary-pills">
      <div class="lang-stat-pill">
        <span class="lang-stat-lbl">TOTAL PROGRAMS</span>
        <span class="lang-stat-val">${fmtInt(total)}</span>
      </div>
      <div class="lang-stat-pill">
        <span class="lang-stat-lbl">WORLDS</span>
        <span class="lang-stat-val">${fmtInt(worlds)}</span>
      </div>
      <div class="lang-stat-pill sem-${passCls}">
        <span class="lang-stat-lbl">PASS RATE</span>
        <span class="lang-stat-val">${passRate === "—" ? "—" : `${passRate}%`}</span>
      </div>
      <div class="lang-stat-pill ${errTotal > 0 ? "sem-crit" : "sem-ok"}">
        <span class="lang-stat-lbl">ERRORS</span>
        <span class="lang-stat-val">${fmtInt(errTotal)}</span>
      </div>
    </div>`;

  const modelRowsHtml = byModel.length
    ? byModel
        .map((m) => {
          const mName = String(m.model || "unknown");
          const errRate = Number(m.error_rate_pct ?? 0);
          const rateCls = errRate <= 5 ? "sem-ok" : errRate <= 20 ? "sem-warn" : "sem-crit";
          const isSelected = ll.model === mName;
          return `
            <tr class="lang-model-row${isSelected ? " active" : ""}" data-lang-pick-model="${esc(mName)}" title="Click to filter by ${esc(mName)}">
              <td class="lang-model-cell">${esc(mName)}</td>
              <td>${fmtInt(m.total ?? 0)}</td>
              <td class="sem-ok">${fmtInt(m.ok_programs ?? 0)}</td>
              <td class="${(m.err_programs ?? 0) > 0 ? "sem-crit" : "muted"}">${fmtInt(m.err_programs ?? 0)}</td>
              <td class="${rateCls}">${errRate.toFixed(1)}%</td>
              <td>${fmtInt(m.fsm_count ?? 0)}</td>
              <td>${fmtInt(m.policy_count ?? 0)}</td>
            </tr>`;
        })
        .join("")
    : `<tr><td colspan="7" class="muted">No model telemetry in current scope.</td></tr>`;

  const errorsHtml = topErrors.length
    ? topErrors
        .slice(0, 10)
        .map((e) => {
          const lbl = String(e.label || "error");
          const active = ll.q === lbl && ll.onlyErrors;
          const shortLbl = lbl.length > 52 ? `${lbl.slice(0, 51)}…` : lbl;
          return `<button type="button" class="lang-err-chip${active ? " active" : ""}" data-lang-err-filter="${esc(lbl)}" title="Click to filter programs matching: ${esc(lbl)}"><span class="lang-chip-text">${esc(shortLbl)}</span><span class="lang-chip-cnt">×${fmtInt(e.count ?? 0)}</span></button>`;
        })
        .join("")
    : `<span class="muted">Zero syntax or runtime errors in this slice.</span>`;

  const verbsHtml = topVerbs.length
    ? topVerbs
        .slice(0, 12)
        .map((v) => {
          const lbl = String(v.label || "");
          const active = ll.q === lbl;
          return `<button type="button" class="lang-token-pill lang-verb-pill${active ? " active" : ""}" data-lang-token-filter="${esc(lbl)}" title="Filter by verb ${esc(lbl)}">! ${esc(lbl)} <span>${fmtInt(v.count ?? 0)}</span></button>`;
        })
        .join("")
    : `<span class="muted">—</span>`;

  const collsHtml = topColls.length
    ? topColls
        .slice(0, 12)
        .map((c) => {
          const lbl = String(c.label || "");
          const active = ll.q === lbl;
          return `<button type="button" class="lang-token-pill lang-coll-pill${active ? " active" : ""}" data-lang-token-filter="${esc(lbl)}" title="Filter by collection ${esc(lbl)}">${esc(lbl)} <span>${fmtInt(c.count ?? 0)}</span></button>`;
        })
        .join("")
    : `<span class="muted">—</span>`;

  el.innerHTML = `
    ${summaryHtml}
    <div class="lang-analytics-grid">
      <div class="lang-panel">
        <div class="lang-panel-head">PER-MODEL RELIABILITY</div>
        <div class="lang-table-wrap">
          <table class="lang-model-table">
            <thead>
              <tr>
                <th>Model</th>
                <th>Total</th>
                <th>OK</th>
                <th>Err</th>
                <th>Error %</th>
                <th>FSMs</th>
                <th>Policies</th>
              </tr>
            </thead>
            <tbody>${modelRowsHtml}</tbody>
          </table>
        </div>
      </div>
      <div class="lang-panel lang-chips-panel">
        <div class="lang-panel-head">TOP SYNTAX / RUNTIME ERRORS <span class="muted">(click to filter)</span></div>
        <div class="lang-chip-list">${errorsHtml}</div>
        <div class="lang-panel-head lang-sub-head">TOP VERBS &amp; COLLECTIONS</div>
        <div class="lang-chip-list">${verbsHtml}${collsHtml}</div>
      </div>
    </div>`;

  for (const row of el.querySelectorAll("[data-lang-pick-model]")) {
    row.onclick = () => {
      const m = row.dataset.langPickModel || "";
      state.langLibrary.model = state.langLibrary.model === m ? "" : m;
      updateLangLibraryControls();
      fetchSiltLangLibrary();
    };
  }
  for (const chip of el.querySelectorAll("[data-lang-err-filter]")) {
    chip.onclick = () => {
      const errTxt = chip.dataset.langErrFilter || "";
      if (state.langLibrary.q === errTxt && state.langLibrary.onlyErrors) {
        state.langLibrary.q = "";
        state.langLibrary.onlyErrors = false;
      } else {
        state.langLibrary.q = errTxt;
        state.langLibrary.onlyErrors = true;
      }
      const inp = $("lang-search-input");
      if (inp) inp.value = state.langLibrary.q;
      updateLangLibraryControls();
      fetchSiltLangLibrary();
    };
  }
  for (const pill of el.querySelectorAll("[data-lang-token-filter]")) {
    pill.onclick = () => {
      const tok = pill.dataset.langTokenFilter || "";
      state.langLibrary.q = state.langLibrary.q === tok ? "" : tok;
      const inp = $("lang-search-input");
      if (inp) inp.value = state.langLibrary.q;
      updateLangLibraryControls();
      fetchSiltLangLibrary();
    };
  }
}

function renderLangProgramList(data) {
  const el = $("lang-program-list");
  if (!el) return;
  const ll = state.langLibrary;

  if (ll.loading && !data) {
    el.innerHTML = `<div class="empty-hint">Loading SiltLang programs…</div>`;
    return;
  }
  if (ll.error && !data) {
    el.innerHTML = `<div class="empty-hint">Unable to query /v1/spectator/siltlang-library (${esc(ll.error)}).</div>`;
    return;
  }

  const programs = Array.isArray(data?.programs) ? data.programs : [];
  if (!programs.length) {
    el.innerHTML = `<div class="empty-hint">No SiltLang programs match the current filters.</div>`;
    return;
  }

  el.innerHTML = programs
    .map((prog) => {
      const rawKind = String(prog.kind || "exec").toLowerCase();
      const kindCls =
        rawKind === "fsm" ? "kind-fsm" : rawKind === "policy" ? "kind-policy" : "kind-exec";
      const kindLabel =
        rawKind === "fsm" ? "FSM" : rawKind === "policy" ? "POLICY" : "EXEC";
      const errCount = Number(prog.err_count ?? 0);
      const okCount = Number(prog.ok_count ?? 0);
      const hasErr = errCount > 0 || Boolean(prog.first_error);
      const trig = Number(prog.trigger_count ?? 0);
      const showFired = rawKind === "fsm" || rawKind === "policy" || trig > 0;
      const actColor = prog.actor_id != null ? actorColor(prog.actor_id) : "var(--ochre)";
      const actorDisp = prog.actor_name || (prog.actor_id != null ? actorShortName(prog.actor_id) : "Unknown");
      const nameHtml = prog.name ? `<span class="lang-prog-name">${esc(prog.name)}</span>` : "";
      const modelHtml = prog.model
        ? `<span class="lang-model-pill" title="${esc(prog.model)}">${esc(prog.model)}</span>`
        : "";
      const worldTick = `${prog.world_id || "world"} · T${prog.tick ?? "?"}`;
      const statusPill = hasErr
        ? `<span class="lang-status-pill is-err">ERR${errCount > 1 ? ` ×${errCount}` : ""}</span>`
        : `<span class="lang-status-pill is-ok">OK${okCount > 1 ? ` ×${okCount}` : ""}</span>`;
      const firedPill = showFired
        ? `<span class="lang-fired-pill">fired ×${fmtInt(trig)}</span>`
        : "";
      const errBanner = hasErr
        ? `<div class="lang-err-banner">⚠ ${esc(prog.first_error || `${errCount} statement error(s)`)}</div>`
        : "";
      const verbs = Array.isArray(prog.verbs_used) ? prog.verbs_used : [];
      const colls = Array.isArray(prog.collections_used) ? prog.collections_used : [];
      const footTags = [...colls.map((c) => `<span class="lang-meta-chip coll">${esc(c)}</span>`), ...verbs.map((v) => `<span class="lang-meta-chip verb">! ${esc(v)}</span>`)];
      const footHtml = footTags.length ? `<div class="lang-card-foot">${footTags.join("")}</div>` : "";

      return `
        <article class="lang-program-card${hasErr ? " has-error" : ""}">
          <div class="lang-card-head">
            <div class="lang-card-left">
              <span class="lang-kind-badge ${kindCls}">${kindLabel}</span>
              ${nameHtml}
              <span class="lang-actor-name" style="color:${esc(actColor)}">${esc(actorDisp)}</span>
              ${modelHtml}
            </div>
            <div class="lang-card-right">
              <span class="lang-world-tick">${esc(worldTick)}</span>
              ${firedPill}
              ${statusPill}
            </div>
          </div>
          <pre class="lang-code"><code>${esc(prog.source || "")}</code></pre>
          ${errBanner}
          ${footHtml}
        </article>`;
    })
    .join("");
}

async function fetchSiltLangLibrary() {
  const ll = state.langLibrary;
  ll.loading = true;
  ll.error = null;
  if (!ll.data) {
    renderLangAnalytics(null);
    renderLangProgramList(null);
  }

  const params = new URLSearchParams();
  params.set("scope", ll.scope === "world" ? "world" : "global");
  if (ll.kind) params.set("kind", ll.kind);
  if (ll.model) params.set("model", ll.model);
  params.set("only_errors", ll.onlyErrors ? "true" : "false");
  if (ll.q) params.set("q", ll.q);

  try {
    const data = await apiGet(`/v1/spectator/siltlang-library?${params.toString()}`);
    ll.data = data;
    ll.loading = false;
    syncLangModelSelect(data?.by_model || []);
    renderLangAnalytics(data);
    renderLangProgramList(data);
  } catch (err) {
    ll.loading = false;
    ll.error = err?.message || String(err);
    renderLangAnalytics(ll.data);
    renderLangProgramList(ll.data);
  }
}

function openLangLibrary() {
  const modal = $("lang-library-modal");
  if (!modal) return;
  state.langLibrary.open = true;
  modal.hidden = false;
  updateLangLibraryControls();
  fetchSiltLangLibrary();
}

function closeLangLibrary() {
  const modal = $("lang-library-modal");
  if (modal) modal.hidden = true;
  state.langLibrary.open = false;
}

if ($("btn-lang-close")) {
  $("btn-lang-close").onclick = () => closeLangLibrary();
}
if ($("lang-library-modal")) {
  $("lang-library-modal").addEventListener("click", (ev) => {
    if (ev.target === $("lang-library-modal")) closeLangLibrary();
  });
}
if ($("btn-lang-scope-global")) {
  $("btn-lang-scope-global").onclick = () => {
    state.langLibrary.scope = "global";
    updateLangLibraryControls();
    fetchSiltLangLibrary();
  };
}
if ($("btn-lang-scope-world")) {
  $("btn-lang-scope-world").onclick = () => {
    state.langLibrary.scope = "world";
    updateLangLibraryControls();
    fetchSiltLangLibrary();
  };
}
if ($("lang-kind-chips")) {
  for (const chip of $("lang-kind-chips").querySelectorAll("button")) {
    chip.onclick = () => {
      if (chip.dataset.langErrors === "true") {
        state.langLibrary.onlyErrors = !state.langLibrary.onlyErrors;
      } else {
        const k = chip.dataset.langKind ?? "";
        if (k === "") {
          state.langLibrary.kind = "";
          state.langLibrary.onlyErrors = false;
        } else {
          state.langLibrary.kind = state.langLibrary.kind === k ? "" : k;
        }
      }
      updateLangLibraryControls();
      fetchSiltLangLibrary();
    };
  }
}
if ($("lang-model-filter")) {
  $("lang-model-filter").onchange = (ev) => {
    state.langLibrary.model = ev.target.value || "";
    updateLangLibraryControls();
    fetchSiltLangLibrary();
  };
}
if ($("lang-search-input")) {
  $("lang-search-input").oninput = (ev) => {
    state.langLibrary.q = ev.target.value.trim();
    clearTimeout(state.langLibrary.searchTimer);
    state.langLibrary.searchTimer = setTimeout(() => fetchSiltLangLibrary(), 220);
  };
  $("lang-search-input").onkeydown = (ev) => {
    if (ev.key === "Enter") {
      clearTimeout(state.langLibrary.searchTimer);
      state.langLibrary.q = ev.target.value.trim();
      fetchSiltLangLibrary();
    }
  };
}
if ($("btn-lang-refresh")) {
  $("btn-lang-refresh").onclick = () => fetchSiltLangLibrary();
}

// === Public Hook for Valley Chronicle Storybook (web/tale.js) ===
window.__SILT_STATE__ = state;
window.SiltApp = {
  visitCitizen: (regionId, personId) => visitCitizen(regionId, personId),
  jumpToRegion: (regionId, opts) => jumpToRegion(regionId, opts),
  flyToWorld: (x, y, zoom, label, regionId, personId, workplaceId = null) =>
    flyToWorld(x, y, zoom, label, regionId, personId, workplaceId),
  openWorkplace: (workplaceId) => selectWorkplace(workplaceId, { fly: true }),
  openMintTab: () => openMintTab(),
  openTechTab: () => openTechTab(),
  openWarTab: () => openWarTab(),
  openLangLibrary: () => openLangLibrary(),
  getChunkWorkplaces: () => worldViewport?.chunkWorkplaces || [],
  getApiHeaders: () => {
    const headers = {};
    if (state.token) {
      headers.Authorization = `Bearer ${state.token}`;
    }
    return headers;
  },
  getSnapshotFallback: () => ({
    world: state.world,
    chronicle: state.chronicle,
    dispatches: state.dispatches,
    couriersAll: state.couriersAll,
    townDetail: state.townDetail,
    replayTick: state.replayTick,
  }),
};

// === Boot ===
ensureWorldViewport();
ensureIsoViewport();
updateChips();
renderStage();
const qsToken = new URLSearchParams(location.search).get("token");
if (qsToken) {
  state.token = qsToken;
  $("input-token").value = qsToken;
  localStorage.setItem("silt_gm_token", qsToken);
}
// Always attempt zero-token Observatory boot immediately (falls back cleanly to GM auth prompt if private)
refreshAll();
if (state.token) {
  connectWs();
}
