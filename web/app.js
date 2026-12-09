// SILT & SEAL // GRAFANA TELEMETRY & SPREADSHEET OPERATIONS DESK
// Zero-build ES module — strict resilience against missing/optional fields on Tick 0 or paused worlds.

const $ = (id) => document.getElementById(id);

const ALL_COMMODITIES = [
  { code: "grain", label: "Grain", base: 1.0 },
  { code: "bread", label: "Bread", base: 2.0 },
  { code: "livestock", label: "Livestock", base: 4.5 },
  { code: "timber", label: "Timber", base: 1.5 },
  { code: "stone", label: "Stone", base: 1.6 },
  { code: "clay", label: "Clay", base: 1.3 },
  { code: "clay_brick", label: "Clay Brick", base: 2.6 },
  { code: "salt", label: "Salt", base: 2.2 },
  { code: "herbal_tonic", label: "Herbal Tonic", base: 4.0 },
  { code: "iron_ore", label: "Iron Ore", base: 2.8 },
  { code: "iron_ingot", label: "Iron Ingot", base: 5.5 },
  { code: "copper_ore", label: "Copper Ore", base: 3.0 },
  { code: "copper_wire", label: "Copper Wire", base: 6.2 },
  { code: "coal", label: "Coal", base: 2.5 },
  { code: "crude_oil", label: "Crude Oil", base: 3.8 },
  { code: "refined_fuel", label: "Refined Fuel", base: 6.8 },
  { code: "salvage_alloy", label: "Salvage Alloy", base: 7.5 },
  { code: "tools", label: "Tools", base: 8.0 },
];

const ACTOR_PALETTE = [
  "#38bdf8", // cyan
  "#10b981", // emerald
  "#f59e0b", // amber
  "#a78bfa", // violet
  "#f43f5e", // rose
  "#2dd4bf", // teal
  "#fb923c", // orange
  "#818cf8", // indigo
];

const CURRENCY_COLORS = {
  OCH: "#f59e0b",
  SLT: "#38bdf8",
  CST: "#10b981",
  SLW: "#a78bfa",
};

const BIOME_RGB = {
  0: [16, 56, 88],   // river_water
  1: [44, 72, 54],   // alluvial_plain
  2: [30, 62, 42],   // hardwood_forest
  3: [54, 76, 48],   // grassland_pasture
  4: [68, 72, 78],   // highland_stone
  5: [78, 62, 44],   // arid_oil_basin
  6: [36, 68, 66],   // coastal_marsh
  7: [66, 54, 76],   // ancient_ruin_field
};

const MAX_HISTORY = 120;

const state = {
  token: localStorage.getItem("silt_gm_token") || "",
  accessMode: "spectator", // "gm" | "spectator"
  connected: false,
  wsLive: false,
  ws: null,
  wsReconnectTimer: null,
  pollTimer: null,
  refreshDebounce: null,
  refreshInFlight: false,

  activeTab: "overview",
  replayTick: null,
  snapshots: [],
  regionFilterId: null,

  // Raw API payloads
  world: null,
  worldOverview: null,
  economyOverview: null,
  techOverview: null,
  conflictOverview: null,
  thoughts: [],
  chronicle: [],
  dispatches: [],
  couriersAll: [],
  siltlangData: null,
  skillsFallback: [],
  townWorkplacesCache: new Map(), // regionId -> workplace[]
  townWorkplacesScannedTick: -1,

  // Active Town Drill-Down Modal
  townModalOpen: false,
  townModalRegionId: null,
  townDetail: null,
  townSelectedCitizenId: null,
  townCitizenSearch: "",

  // Phase 2 (v2.9): Causal Provenance DAG Modal
  causalModalOpen: false,
  causalChainData: null,
  causalCrisisRows: [],
  causalEventRows: [],

  // UI Filter states (preserved across live ticks)
  matrixMode: "stock", // "stock" | "price" | "sd" | "all"
  matrixRegion: "",
  matrixSearch: "",
  regionSearch: "",
  wpRegion: "",
  wpStalledOnly: false,
  wpStrikingOnly: false,
  wpSearch: "",
  seamSearch: "",
  techBpSearch: "",
  techSkillSearch: "",
  thoughtActor: "",
  thoughtSearch: "",
  evTier: "all",
  evModule: "",
  evSearch: "",
  slFilter: {
    scope: "global",
    kind: "",
    model: "",
    onlyErrors: false,
    q: "",
    searchTimer: null,
    loading: false,
    error: null,
  },

  // Persistent sort state per tableId: { key, dir: 'asc'|'desc' }
  sorts: {},
  // Latest rendered rows per tableId for CSV export
  exportTables: {},

  // Client-side 120-sample telemetry history ring buffer
  historyWorldId: null,
  history: {
    ticks: [],
    treasuries: {}, // code -> number[]
    fx: {},         // code -> number[]
    prices: { bread: [], iron_ingot: [], coal: [], tools: [] },
    popAlive: [],
    avgMood: [],
    tradeVol: [],
    convoys: [],
    blueprints: [],
    gridNetW: [],
  },

  // Radar hover hit-targets
  radarTargets: [],
};

// ======================== UTILITIES ========================

function esc(v) {
  return String(v ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function num(v, fallback = 0) {
  const n = Number(v);
  return Number.isFinite(n) ? n : fallback;
}

function fmtInt(v) {
  const n = Number(v);
  if (!Number.isFinite(n)) return "—";
  return Math.round(n).toLocaleString("en-US");
}

function fmtCompact(v) {
  const n = Number(v);
  if (!Number.isFinite(n)) return "—";
  const abs = Math.abs(n);
  if (abs >= 1e9) return `${(n / 1e9).toFixed(2)}B`;
  if (abs >= 1e6) return `${(n / 1e6).toFixed(2)}M`;
  if (abs >= 1e4) return `${(n / 1e3).toFixed(1)}k`;
  return Math.round(n).toLocaleString("en-US");
}

function fmtDec(v, digits = 2) {
  const n = Number(v);
  if (!Number.isFinite(n)) return "—";
  return n.toFixed(digits);
}

function fmtPct(v, digits = 1) {
  const n = Number(v);
  if (!Number.isFinite(n)) return "—";
  return `${n.toFixed(digits)}%`;
}

function fmtSeason(raw) {
  return String(raw || "DRY")
    .replaceAll("_", " ")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .trim()
    .toUpperCase();
}

function parseNumId(id) {
  if (id == null) return null;
  if (typeof id === "number") return Number.isFinite(id) ? id : null;
  const s = String(id).trim().replace(/^e/i, "");
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
}

function actorColor(actorId, code = null) {
  if (code && CURRENCY_COLORS[String(code).toUpperCase()]) {
    return CURRENCY_COLORS[String(code).toUpperCase()];
  }
  const n = parseNumId(actorId) ?? 0;
  return ACTOR_PALETTE[Math.abs(n) % ACTOR_PALETTE.length];
}

function resolveActorName(actorId, explicit = null) {
  if (explicit && String(explicit).trim()) return String(explicit).trim();
  const aid = parseNumId(actorId);
  if (aid == null) return "Unclaimed";
  const a = (state.world?.actors || []).find((x) => parseNumId(x.id) === aid);
  return a?.name || `Actor e${aid}`;
}

function resolveRegionName(regionId, explicit = null) {
  if (explicit && String(explicit).trim()) return String(explicit).trim();
  const rid = parseNumId(regionId);
  if (rid == null) return "—";
  const r = (state.world?.regions || []).find((x) => parseNumId(x.id) === rid);
  if (r?.name) return r.name;
  const s = (state.worldOverview?.settlements || []).find((x) => parseNumId(x.region_id) === rid);
  return s?.name || `Region e${rid}`;
}

function showToast(msg, isErr = false) {
  const el = $("gm-toast");
  if (!el) return;
  el.textContent = msg;
  el.style.borderColor = isErr ? "var(--crimson)" : "var(--cyan)";
  el.classList.remove("hidden");
  clearTimeout(showToast._t);
  showToast._t = setTimeout(() => el.classList.add("hidden"), 3400);
}

// ======================== API LAYER ========================

function getApiHeaders() {
  const headers = {};
  if (state.token) {
    headers.Authorization = `Bearer ${state.token}`;
  }
  return headers;
}

async function apiGet(path) {
  let res = await fetch(path, { headers: getApiHeaders() });
  if ((res.status === 401 || res.status === 403) && state.token) {
    // Stale token from a previous world: clear it and retry cleanly in Public Observatory Mode
    state.token = "";
    localStorage.removeItem("silt_gm_token");
    const inp = $("input-token");
    if (inp) inp.value = "";
    res = await fetch(path, { headers: getApiHeaders() });
  }
  if (!res.ok) {
    let txt = "";
    try { txt = await res.text(); } catch {}
    throw new Error(`${res.status} ${txt || res.statusText}`);
  }
  return res.json();
}

async function apiGetOptional(path) {
  try {
    let res = await fetch(path, { headers: getApiHeaders() });
    if ((res.status === 401 || res.status === 403) && state.token) {
      state.token = "";
      localStorage.removeItem("silt_gm_token");
      const inp = $("input-token");
      if (inp) inp.value = "";
      res = await fetch(path, { headers: getApiHeaders() });
    }
    if (!res.ok) return null;
    return await res.json();
  } catch {
    return null;
  }
}

async function apiPost(path, body) {
  const headers = { "Content-Type": "application/json", ...getApiHeaders() };
  const res = await fetch(path, {
    method: "POST",
    headers,
    body: JSON.stringify(body),
  });
  if (!res.ok) {
    let txt = "";
    try { txt = await res.text(); } catch {}
    throw new Error(`${res.status} ${txt || res.statusText}`);
  }
  return res.json();
}

// ======================== GENERIC SORTABLE TABLE ENGINE ========================

function renderDataTable(containerId, tableId, columns, rows, opts = {}) {
  const el = $(containerId);
  if (!el) return;

  const list = Array.isArray(rows) ? rows.slice() : [];
  const sort = state.sorts[tableId] || opts.defaultSort || null;

  if (sort && sort.key) {
    const col = columns.find((c) => c.key === sort.key);
    const mult = sort.dir === "asc" ? 1 : -1;
    list.sort((a, b) => {
      const va = col?.sortVal ? col.sortVal(a) : a?.[sort.key];
      const vb = col?.sortVal ? col.sortVal(b) : b?.[sort.key];
      if (va == null && vb == null) return 0;
      if (va == null) return 1;
      if (vb == null) return -1;
      if (typeof va === "number" && typeof vb === "number") {
        return (va - vb) * mult;
      }
      return String(va).localeCompare(String(vb), undefined, { numeric: true, sensitivity: "base" }) * mult;
    });
  }

  // Save flat exportable table for CSV download
  state.exportTables[tableId] = {
    headers: columns.map((c) => c.label),
    rows: list.map((r) =>
      columns.map((c) => {
        if (typeof c.csvVal === "function") return c.csvVal(r);
        if (typeof c.sortVal === "function") return c.sortVal(r);
        return r?.[c.key] ?? "";
      })
    ),
  };

  if (!list.length) {
    el.innerHTML = `<div class="empty-hint">${esc(opts.emptyText || "No records in current slice.")}</div>`;
    return;
  }

  const ths = columns
    .map((c, idx) => {
      const isSort = sort && sort.key === c.key;
      const arrow = isSort ? `<span class="sort-arrow">${sort.dir === "asc" ? "▲" : "▼"}</span>` : "";
      const cls = [
        c.sortable !== false ? "sortable" : "",
        c.num ? "num" : "",
        opts.stickyFirst && idx === 0 ? "sticky-col" : "",
      ]
        .filter(Boolean)
        .join(" ");
      return `<th class="${cls}" ${c.sortable !== false ? `data-sort-key="${esc(c.key)}"` : ""} title="${esc(c.title || c.label)}">${esc(c.label)}${arrow}</th>`;
    })
    .join("");

  const trs = list
    .map((r, ridx) => {
      const rCls = [
        opts.onRowClick ? "clickable-row" : "",
        typeof opts.rowClass === "function" ? opts.rowClass(r) : "",
      ]
        .filter(Boolean)
        .join(" ");
      const tds = columns
        .map((c, cidx) => {
          const cellCls = [
            c.num ? "num" : "",
            c.wrap ? "wrap-cell" : "",
            opts.stickyFirst && cidx === 0 ? "sticky-col" : "",
            typeof c.cellClass === "function" ? c.cellClass(r) : c.cellClass || "",
          ]
            .filter(Boolean)
            .join(" ");
          const html = typeof c.render === "function" ? c.render(r) : esc(r?.[c.key] ?? "—");
          return `<td class="${cellCls}">${html}</td>`;
        })
        .join("");
      return `<tr class="${rCls}" data-row-idx="${ridx}">${tds}</tr>`;
    })
    .join("");

  el.innerHTML = `<table class="gtable"><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table>`;

  for (const th of el.querySelectorAll("th[data-sort-key]")) {
    th.onclick = () => {
      const k = th.dataset.sortKey;
      const prev = state.sorts[tableId] || opts.defaultSort || null;
      const nextDir = prev && prev.key === k && prev.dir === "desc" ? "asc" : "desc";
      state.sorts[tableId] = { key: k, dir: nextDir };
      renderDataTable(containerId, tableId, columns, rows, opts);
    };
  }

  if (typeof opts.onRowClick === "function") {
    for (const tr of el.querySelectorAll("tbody tr[data-row-idx]")) {
      tr.onclick = (ev) => {
        if (ev?.target?.closest?.("button, a")) return;
        const idx = Number(tr.dataset.rowIdx);
        if (list[idx] != null) opts.onRowClick(list[idx]);
      };
    }
  }
}

// ======================== TELEMETRY RING BUFFER (120 SAMPLES) ========================

function resetHistory(worldId) {
  state.historyWorldId = worldId;
  state.history = {
    ticks: [],
    treasuries: {},
    fx: {},
    prices: { bread: [], iron_ingot: [], coal: [], tools: [] },
    popAlive: [],
    avgMood: [],
    tradeVol: [],
    convoys: [],
    blueprints: [],
    gridNetW: [],
  };
}

function pushToSeries(arr, val) {
  arr.push(val);
  if (arr.length > MAX_HISTORY) arr.shift();
}

function computeAvgCommodityPrice(code) {
  const warehouses = state.economyOverview?.warehouses || [];
  let sum = 0;
  let cnt = 0;
  for (const wh of warehouses) {
    const q = (wh.quotes || []).find((x) => x.code === code);
    if (q && Number.isFinite(Number(q.spot_price))) {
      sum += Number(q.spot_price);
      cnt++;
    }
  }
  if (cnt > 0) return sum / cnt;
  const meta = ALL_COMMODITIES.find((c) => c.code === code);
  return meta ? meta.base : 0;
}

function recordTelemetrySample() {
  const w = state.world;
  if (!w || state.replayTick != null) return;

  if (state.historyWorldId !== w.world_id) {
    resetHistory(w.world_id);
  }

  const h = state.history;
  const tick = num(w.tick, 0);
  if (h.ticks.length > 0 && h.ticks[h.ticks.length - 1] === tick) {
    return; // already sampled this tick
  }

  pushToSeries(h.ticks, tick);
  const sampleLen = h.ticks.length;

  // 1 & 2. Treasuries and FX per currency code
  const curList = Array.isArray(w.currencies) ? w.currencies : [];
  const seenCodes = new Set();
  for (const c of curList) {
    const code = String(c.code || `A${parseNumId(c.actor_id) ?? 0}`).toUpperCase();
    seenCodes.add(code);
    if (!h.treasuries[code]) h.treasuries[code] = new Array(sampleLen - 1).fill(null);
    if (!h.fx[code]) h.fx[code] = new Array(sampleLen - 1).fill(null);
    pushToSeries(h.treasuries[code], num(c.treasury_coin, 0));
    pushToSeries(h.fx[code], num(c.fx_vs_salvage, 1));
  }
  for (const code of Object.keys(h.treasuries)) {
    if (!seenCodes.has(code)) {
      pushToSeries(h.treasuries[code], null);
      pushToSeries(h.fx[code], null);
    }
  }

  // 3. Avg staple commodity prices
  for (const code of ["bread", "iron_ingot", "coal", "tools"]) {
    pushToSeries(h.prices[code], computeAvgCommodityPrice(code));
  }

  // 4. Alive citizens & avg mood
  let alivePop = 0;
  let moodWeighted = 0;
  for (const r of w.regions || []) {
    const pop = num(r.living_summary?.population, 0);
    alivePop += pop;
    moodWeighted += num(r.living_summary?.avg_mood, 0) * pop;
  }
  const avgMood = alivePop > 0 ? moodWeighted / alivePop : 0;
  pushToSeries(h.popAlive, alivePop);
  pushToSeries(h.avgMood, avgMood);

  // 5. Cumulative trade volume & active convoys
  const chs = state.economyOverview?.clearing_houses || [];
  let tradeVol = 0;
  for (const ch of chs) {
    tradeVol += num(ch.gross_a_to_b, 0) + num(ch.gross_b_to_a, 0);
  }
  const convoysCount = (state.economyOverview?.convoys || state.worldOverview?.trade_convoys || []).length;
  pushToSeries(h.tradeVol, tradeVol);
  pushToSeries(h.convoys, convoysCount);

  // 6. Tech blueprints & total grid net watts
  const bpCount = (state.techOverview?.blueprints || []).length || num(state.worldOverview?.tech_count, 0);
  let netW = 0;
  for (const g of state.techOverview?.power_grids || []) {
    netW += Math.max(0, num(g.generated_watts, 0) - num(g.line_loss_watts, 0));
  }
  pushToSeries(h.blueprints, bpCount);
  pushToSeries(h.gridNetW, netW);

  const pill = $("sample-count-pill");
  if (pill) pill.textContent = `${h.ticks.length}/${MAX_HISTORY} samples`;
}

// ======================== CANVAS SPARKLINE RENDERER ========================

function drawSparklineChart(canvasId, legendId, metaId, seriesList, opts = {}) {
  const canvas = $(canvasId);
  const legendEl = $(legendId);
  const metaEl = $(metaId);
  if (!canvas) return;

  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(200, Math.floor(rect.width || 320));
  const h = Math.max(100, Math.floor(rect.height || 138));
  if (canvas.width !== Math.floor(w * dpr) || canvas.height !== Math.floor(h * dpr)) {
    canvas.width = Math.floor(w * dpr);
    canvas.height = Math.floor(h * dpr);
  }

  const ctx = canvas.getContext("2d");
  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.clearRect(0, 0, w, h);

  const padL = 8;
  const padR = 8;
  const padT = 10;
  const padB = 18;
  const pw = w - padL - padR;
  const ph = h - padT - padB;

  // Gridlines
  ctx.strokeStyle = "rgba(31, 41, 55, 0.85)";
  ctx.lineWidth = 1;
  ctx.setLineDash([2, 3]);
  for (let i = 0; i <= 3; i++) {
    const gy = padT + (ph * i) / 3;
    ctx.beginPath();
    ctx.moveTo(padL, gy);
    ctx.lineTo(w - padR, gy);
    ctx.stroke();
  }
  ctx.setLineDash([]);

  const ticks = state.history.ticks;
  const n = ticks.length;

  if (n === 0 || !seriesList.length) {
    ctx.fillStyle = "#64748b";
    ctx.font = "10.5px ui-monospace, monospace";
    ctx.fillText("Awaiting live tick samples…", padL + 6, padT + ph / 2);
    ctx.restore();
    if (legendEl) legendEl.innerHTML = `<span class="c-dim">No samples yet</span>`;
    if (metaEl) metaEl.textContent = "—";
    return;
  }

  // Global min/max if shared scale, else per-series normalized (for dual-metric charts)
  const dualNormalize = Boolean(opts.dualNormalize);
  let gMin = Infinity;
  let gMax = -Infinity;
  if (!dualNormalize) {
    for (const s of seriesList) {
      for (const v of s.data) {
        if (v != null && Number.isFinite(v)) {
          if (v < gMin) gMin = v;
          if (v > gMax) gMax = v;
        }
      }
    }
    if (!Number.isFinite(gMin)) {
      gMin = 0;
      gMax = 1;
    }
    if (gMax - gMin < 1e-6) {
      gMin = Math.max(0, gMin - 1);
      gMax = gMax + 1;
    }
  }

  const legendParts = [];
  for (const s of seriesList) {
    const vals = s.data || [];
    let sMin = Infinity;
    let sMax = -Infinity;
    let cur = null;
    for (const v of vals) {
      if (v != null && Number.isFinite(v)) {
        if (v < sMin) sMin = v;
        if (v > sMax) sMax = v;
        cur = v;
      }
    }
    const lo = dualNormalize ? (Number.isFinite(sMin) ? sMin : 0) : gMin;
    const hi = dualNormalize ? (Number.isFinite(sMax) ? sMax : 1) : gMax;
    const span = Math.max(hi - lo, 1e-6);

    ctx.strokeStyle = s.color;
    ctx.lineWidth = 1.75;
    ctx.beginPath();
    let started = false;
    let lastX = padL;
    let lastY = padT + ph;

    for (let i = 0; i < vals.length; i++) {
      const v = vals[i];
      if (v == null || !Number.isFinite(v)) {
        started = false;
        continue;
      }
      const x = n === 1 ? padL + pw : padL + (i / Math.max(1, n - 1)) * pw;
      const y = padT + ph - ((v - lo) / span) * ph;
      if (!started) {
        ctx.moveTo(x, y);
        started = true;
      } else {
        ctx.lineTo(x, y);
      }
      lastX = x;
      lastY = y;
    }
    ctx.stroke();

    // Subtle area fill for single-series or first dual series
    if (seriesList.length <= 2 && started) {
      ctx.save();
      ctx.lineTo(lastX, padT + ph);
      ctx.lineTo(padL, padT + ph);
      ctx.closePath();
      ctx.globalAlpha = 0.08;
      ctx.fillStyle = s.color;
      ctx.fill();
      ctx.restore();
    }

    // Current point dot
    if (started) {
      ctx.fillStyle = s.color;
      ctx.beginPath();
      ctx.arc(lastX, lastY, 2.5, 0, Math.PI * 2);
      ctx.fill();
    }

    const fmt = s.fmt || ((x) => fmtDec(x, 1));
    legendParts.push(`
      <span class="spark-leg-item">
        <span class="spark-swatch" style="background:${esc(s.color)}"></span>
        <span>${esc(s.label)}</span>
        <span class="spark-leg-val">${cur != null ? esc(fmt(cur)) : "—"}</span>
        <span class="spark-leg-mm">[${Number.isFinite(sMin) ? esc(fmt(sMin)) : "—"}..${Number.isFinite(sMax) ? esc(fmt(sMax)) : "—"}]</span>
      </span>
    `);
  }

  // Tick axis labels
  ctx.fillStyle = "#64748b";
  ctx.font = "9.5px ui-monospace, monospace";
  ctx.fillText(`T${ticks[0]}`, padL, h - 4);
  const lastLbl = `T${ticks[n - 1]}`;
  const lw = ctx.measureText(lastLbl).width;
  ctx.fillText(lastLbl, w - padR - lw, h - 4);

  ctx.restore();

  if (legendEl) legendEl.innerHTML = legendParts.join("");
  if (metaEl) metaEl.textContent = `T${ticks[0]}→T${ticks[n - 1]} (${n} pts)`;
}

function renderAllSparklines() {
  const h = state.history;

  // 1. Sovereign Treasuries
  const trSeries = Object.keys(h.treasuries).map((code, i) => ({
    label: code,
    color: CURRENCY_COLORS[code] || ACTOR_PALETTE[i % ACTOR_PALETTE.length],
    data: h.treasuries[code],
    fmt: fmtCompact,
  }));
  drawSparklineChart("chart-treasuries", "legend-treasuries", "spark-meta-treasuries", trSeries);

  // 2. FX Rates vs Salvage
  const fxSeries = Object.keys(h.fx).map((code, i) => ({
    label: code,
    color: CURRENCY_COLORS[code] || ACTOR_PALETTE[i % ACTOR_PALETTE.length],
    data: h.fx[code],
    fmt: (v) => fmtDec(v, 3),
  }));
  drawSparklineChart("chart-fx", "legend-fx", "spark-meta-fx", fxSeries);

  // 3. Staple Commodity Prices
  const priceSeries = [
    { label: "Bread", color: "#f59e0b", data: h.prices.bread, fmt: (v) => fmtDec(v, 2) },
    { label: "Iron", color: "#38bdf8", data: h.prices.iron_ingot, fmt: (v) => fmtDec(v, 2) },
    { label: "Coal", color: "#94a3b8", data: h.prices.coal, fmt: (v) => fmtDec(v, 2) },
    { label: "Tools", color: "#10b981", data: h.prices.tools, fmt: (v) => fmtDec(v, 2) },
  ];
  drawSparklineChart("chart-prices", "legend-prices", "spark-meta-prices", priceSeries);

  // 4. Alive Citizens & Avg Mood
  drawSparklineChart(
    "chart-pop",
    "legend-pop",
    "spark-meta-pop",
    [
      { label: "Alive Pop", color: "#10b981", data: h.popAlive, fmt: fmtInt },
      { label: "Avg Mood", color: "#38bdf8", data: h.avgMood, fmt: (v) => fmtDec(v, 1) },
    ],
    { dualNormalize: true }
  );

  // 5. Cumulative Trade Volume & Active Convoys
  drawSparklineChart(
    "chart-trade",
    "legend-trade",
    "spark-meta-trade",
    [
      { label: "Trade Vol", color: "#f59e0b", data: h.tradeVol, fmt: fmtCompact },
      { label: "Convoys", color: "#38bdf8", data: h.convoys, fmt: fmtInt },
    ],
    { dualNormalize: true }
  );

  // 6. Tech Blueprints & Total Grid Net Watts
  drawSparklineChart(
    "chart-tech",
    "legend-tech",
    "spark-meta-tech",
    [
      { label: "Blueprints", color: "#a78bfa", data: h.blueprints, fmt: fmtInt },
      { label: "Net Watts", color: "#10b981", data: h.gridNetW, fmt: (v) => `${fmtCompact(v)}W` },
    ],
    { dualNormalize: true }
  );
}

// ======================== 2D TOPOLOGY RADAR CANVAS (320×320) ========================

function hexToRgb(hex) {
  const m = String(hex || "#38bdf8").replace("#", "");
  const v = parseInt(m.length === 3 ? m.replace(/(.)/g, "$1$1") : m, 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

function isRegionRuined(region, settlement) {
  if (!region && !settlement) return false;
  if (region?.abandoned || region?.ruined || settlement?.abandoned || settlement?.ruined) return true;
  const st = String(region?.status || settlement?.status || "").toLowerCase();
  if (st.includes("ruin") || st.includes("abandon") || st.includes("collaps")) return true;
  if (region?.collapse_reason) return true;
  return false;
}

function renderTopologyRadar() {
  const canvas = $("radar-canvas");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");
  const W = canvas.width;
  const H = canvas.height;
  ctx.clearRect(0, 0, W, H);
  ctx.fillStyle = "#070b12";
  ctx.fillRect(0, 0, W, H);

  const ov = state.worldOverview;
  const world = state.world;
  if (!ov || !Array.isArray(ov.biome) || !ov.grid_w || !ov.grid_h) {
    ctx.fillStyle = "#64748b";
    ctx.font = "11px ui-monospace, monospace";
    ctx.fillText("Awaiting worldmap overview…", 70, H / 2);
    return;
  }

  const gw = ov.grid_w;
  const gh = ov.grid_h;
  const mapW = num(ov.width, 256);
  const mapH = num(ov.height, 256);
  const cellW = W / gw;
  const cellH = H / gh;
  const img = ctx.createImageData(W, H);
  const data = img.data;

  // Render terrain elevation, rivers, faction territory tint & borders
  for (let py = 0; py < H; py++) {
    const gy = Math.min(gh - 1, Math.floor(py / cellH));
    for (let px = 0; px < W; px++) {
      const gx = Math.min(gw - 1, Math.floor(px / cellW));
      const idx = gy * gw + gx;
      const biome = ov.biome[idx] ?? 1;
      const elev = num(ov.elevation?.[idx], 128);
      const water = num(ov.water?.[idx], 0);
      const owner = ov.owner_actor?.[idx] ?? 0;

      let [r, g, b] = BIOME_RGB[biome] || [42, 56, 48];
      const shade = 0.65 + (elev / 255) * 0.7;
      r = Math.min(255, r * shade);
      g = Math.min(255, g * shade);
      b = Math.min(255, b * shade);

      // Rivers / water overlay
      if (biome === 0 || water > 110) {
        const wt = biome === 0 ? 0.85 : Math.min(0.75, (water - 100) / 180);
        r = r * (1 - wt) + 22 * wt;
        g = g * (1 - wt) + 115 * wt;
        b = b * (1 - wt) + 172 * wt;
      }

      // Faction ownership tint & crisp 1px border
      if (owner > 0) {
        const [ar, ag, ab] = hexToRgb(actorColor(owner));
        const rightOwner = gx + 1 < gw ? (ov.owner_actor?.[idx + 1] ?? 0) : owner;
        const downOwner = gy + 1 < gh ? (ov.owner_actor?.[idx + gw] ?? 0) : owner;
        const isBorder = rightOwner !== owner || downOwner !== owner;
        const blend = isBorder ? 0.62 : 0.16;
        r = r * (1 - blend) + ar * blend;
        g = g * (1 - blend) + ag * blend;
        b = b * (1 - blend) + ab * blend;
      }

      const off = (py * W + px) * 4;
      data[off] = r;
      data[off + 1] = g;
      data[off + 2] = b;
      data[off + 3] = 255;
    }
  }
  ctx.putImageData(img, 0, 0);

  const toCanvas = (x, y) => [(num(x, 0) / mapW) * W, (num(y, 0) / mapH) * H];

  // Trade corridors (subtle dashed slate lines)
  ctx.strokeStyle = "rgba(148, 163, 184, 0.25)";
  ctx.lineWidth = 1;
  for (const cor of ov.corridors || []) {
    const pts = cor.points || [];
    if (pts.length < 2) continue;
    ctx.beginPath();
    pts.forEach((p, i) => {
      const [cx, cy] = toCanvas(p[0], p[1]);
      if (i === 0) ctx.moveTo(cx, cy);
      else ctx.lineTo(cx, cy);
    });
    ctx.stroke();
  }

  // Border disputes (violet crosses)
  for (const bd of ov.border_disputes || []) {
    const [cx, cy] = toCanvas(bd.x, bd.y);
    ctx.strokeStyle = "#a78bfa";
    ctx.lineWidth = 1.6;
    ctx.beginPath();
    ctx.moveTo(cx - 4, cy - 4);
    ctx.lineTo(cx + 4, cy + 4);
    ctx.moveTo(cx + 4, cy - 4);
    ctx.lineTo(cx - 4, cy + 4);
    ctx.stroke();
  }

  // Active trade convoys (amber diamonds)
  const convoys = state.economyOverview?.convoys || ov.trade_convoys || [];
  for (const cv of convoys) {
    const [cx, cy] = toCanvas(cv.x, cv.y);
    ctx.fillStyle = cv.is_bullion_settlement ? "#fde047" : "#f59e0b";
    ctx.beginPath();
    ctx.moveTo(cx, cy - 3.2);
    ctx.lineTo(cx + 3.2, cy);
    ctx.lineTo(cx, cy + 3.2);
    ctx.lineTo(cx - 3.2, cy);
    ctx.closePath();
    ctx.fill();
  }

  // Active levies & sieges
  const levies = state.conflictOverview?.levies || ov.levies || [];
  const activeSieges = state.conflictOverview?.active_sieges || world?.active_sieges || [];
  const siegeTargets = new Set();
  for (const sg of activeSieges) {
    const tid = parseNumId(sg.region_id);
    if (tid != null) siegeTargets.add(tid);
    if (sg.x != null && sg.y != null) {
      const [sx, sy] = toCanvas(sg.x, sg.y);
      ctx.strokeStyle = "#f43f5e";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(sx, sy, 8.5, 0, Math.PI * 2);
      ctx.stroke();
    }
  }
  for (const lv of levies) {
    const st = String(lv.status || "").toLowerCase();
    if (st === "demobilized") continue;
    const [cx, cy] = toCanvas(lv.x, lv.y);
    ctx.fillStyle = "#ef4444";
    ctx.beginPath();
    ctx.moveTo(cx, cy - 4.5);
    ctx.lineTo(cx + 4, cy + 3.5);
    ctx.lineTo(cx - 4, cy + 3.5);
    ctx.closePath();
    ctx.fill();

    if (st.includes("siege") || lv.siege_target_region_id != null || num(lv.siege_ticks, 0) > 0) {
      const tid = parseNumId(lv.siege_target_region_id ?? lv.target_region_id);
      if (tid != null) siegeTargets.add(tid);
      ctx.strokeStyle = "#f43f5e";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.arc(cx, cy, 7.5, 0, Math.PI * 2);
      ctx.stroke();
    }
  }

  // Settlements / Cities (active + ruined)
  const regionMap = new Map();
  for (const r of world?.regions || []) {
    regionMap.set(parseNumId(r.id), r);
  }
  const targets = [];
  ctx.font = "bold 9px ui-monospace, monospace";
  ctx.textBaseline = "middle";

  for (const s of ov.settlements || []) {
    const rid = parseNumId(s.region_id);
    const reg = regionMap.get(rid);
    const ruined = isRegionRuined(reg, s);
    const selected = state.regionFilterId != null && state.regionFilterId === rid;
    const [cx, cy] = toCanvas(s.x, s.y);
    const col = ruined ? "#64748b" : s.controller_actor != null ? actorColor(s.controller_actor) : "#38bdf8";

    if (siegeTargets.has(rid)) {
      ctx.strokeStyle = "#ef4444";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(cx, cy, 9.5, 0, Math.PI * 2);
      ctx.stroke();
    }

    if (selected) {
      ctx.strokeStyle = "#ffffff";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(cx, cy, 7.5, 0, Math.PI * 2);
      ctx.stroke();
    }

    if (ruined) {
      ctx.strokeStyle = "#ef4444";
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(cx - 3.5, cy - 3.5);
      ctx.lineTo(cx + 3.5, cy + 3.5);
      ctx.moveTo(cx + 3.5, cy - 3.5);
      ctx.lineTo(cx - 3.5, cy + 3.5);
      ctx.stroke();
    } else {
      ctx.fillStyle = "#0b0f17";
      ctx.beginPath();
      ctx.arc(cx, cy, 4.6, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.arc(cx, cy, 3.2, 0, Math.PI * 2);
      ctx.fill();
    }

    const label = String(s.name || `e${rid}`).slice(0, 12);
    ctx.fillStyle = "rgba(11, 15, 23, 0.85)";
    const tw = ctx.measureText(label).width;
    const lx = Math.min(W - tw - 4, Math.max(2, cx + 6));
    const ly = Math.max(8, Math.min(H - 8, cy));
    ctx.fillRect(lx - 1, ly - 5, tw + 2, 10);
    ctx.fillStyle = ruined ? "#94a3b8" : "#f8fafc";
    ctx.fillText(label, lx, ly);

    targets.push({
      regionId: rid,
      name: s.name || `Region e${rid}`,
      owner: s.controller_name || "Unclaimed",
      pop: num(s.pop_total, num(reg?.living_summary?.population, 0)),
      ruined,
      wx: s.x,
      wy: s.y,
      cx,
      cy,
    });
  }

  state.radarTargets = targets;
}

// ======================== EXECUTIVE KPI STRIP (10 TILES) ========================

function renderKpiStrip() {
  const w = state.world;
  const ov = state.worldOverview;
  const econ = state.economyOverview;
  const tech = state.techOverview;
  const conf = state.conflictOverview;
  if (!w) return;

  // Topbar meta badge
  const histTag = state.replayTick != null ? ` · SNAP T${state.replayTick}` : "";
  $("world-meta").textContent = `${w.world_id || "world"} · seed ${w.seed ?? "—"} · T${w.tick ?? 0} · ${fmtSeason(w.season)}${histTag}`;

  // 1. TICK / SEASON
  $("kpi-tick-val").textContent = `T${fmtInt(w.tick ?? 0)} · ${fmtSeason(w.season)}`;
  $("kpi-tick-sub").textContent = w.paused ? `PAUSED (${w.pause_reason || "manual"})` : `RUNNING · ${w.tick_ms ?? 4000}ms/tick`;
  $("kpi-tick").className = `kpi-tile ${w.paused ? "kpi-amber" : "kpi-cyan"}`;

  // 2. LIVING POP
  let alivePop = 0;
  let moodWeighted = 0;
  let hungerWeighted = 0;
  let hasHunger = false;
  let sickTotal = 0;
  for (const r of w.regions || []) {
    const p = num(r.alive_people ?? r.living_summary?.population, 0);
    alivePop += p;
    moodWeighted += num(r.avg_mood ?? r.living_summary?.avg_mood, 0) * p;
    sickTotal += num(r.living_summary?.sick_count, 0);
    if (r.avg_hunger != null || r.living_summary?.avg_hunger != null) {
      hasHunger = true;
      hungerWeighted += num(r.avg_hunger ?? r.living_summary?.avg_hunger, 0) * p;
    }
  }
  const avgMood = alivePop > 0 ? moodWeighted / alivePop : 0;
  const avgHunger = alivePop > 0 ? hungerWeighted / alivePop : 0;
  $("kpi-pop-val").textContent = fmtInt(alivePop);
  $("kpi-pop-sub").textContent = hasHunger
    ? `mood ${fmtDec(avgMood, 1)} · hunger ${fmtDec(avgHunger, 1)}`
    : `mood ${fmtDec(avgMood, 1)} · sick ${fmtInt(sickTotal)}`;
  $("kpi-pop").className = `kpi-tile ${alivePop > 0 && avgMood >= 0 ? "kpi-emerald" : "kpi-amber"}`;

  // 3. CITIES
  const regions = w.regions || [];
  let activeCities = 0;
  let ruinedCities = 0;
  const settMap = new Map((ov?.settlements || []).map((s) => [parseNumId(s.region_id), s]));
  for (const r of regions) {
    if (isRegionRuined(r, settMap.get(parseNumId(r.id)))) ruinedCities++;
    else activeCities++;
  }
  $("kpi-cities-val").textContent = `${fmtInt(activeCities)} / ${fmtInt(ruinedCities)}`;
  $("kpi-cities-sub").textContent = `${activeCities} active · ${ruinedCities} ruined`;
  $("kpi-cities").className = `kpi-tile ${ruinedCities > 0 ? "kpi-amber" : "kpi-cyan"}`;

  // 4. WORLD COIN (Treasuries + Savings + Escrow = Total)
  const wc = econ?.total_world_coin || w.total_world_coin || null;
  const trSum = wc?.treasuries != null ? num(wc.treasuries, 0) : (w.currencies || []).reduce((acc, c) => acc + num(c.treasury_coin, 0), 0);
  let savSum = 0;
  if (wc?.citizen_savings != null) {
    savSum = num(wc.citizen_savings, 0);
  } else {
    const heMap = new Map((econ?.household_economies || []).map((h) => [parseNumId(h.region_id), h]));
    for (const r of regions) {
      const he = heMap.get(parseNumId(r.id));
      if (he?.total_savings != null) savSum += num(he.total_savings, 0);
      else if (he?.avg_savings != null) savSum += num(he.avg_savings, 0) * num(r.alive_people ?? r.living_summary?.population, 0);
    }
  }
  const escrow = num(wc?.futures_escrow ?? econ?.futures_escrow_coin ?? w.futures_escrow_coin, 0);
  const totalCoin = wc?.total != null ? num(wc.total, trSum + savSum + escrow) : trSum + savSum + escrow;
  $("kpi-coin-val").textContent = fmtCompact(totalCoin);
  $("kpi-coin-sub").textContent = `Tr ${fmtCompact(trSum)} + Sav ${fmtCompact(savSum)} + Esc ${fmtCompact(escrow)}`;
  $("kpi-coin").className = "kpi-tile kpi-cyan";

  // 5. MASS CONSERVATION
  const cons = econ?.conservation || {};
  const ext = num(cons.extracted, 0);
  const proc = num(cons.processed_out ?? cons.processed_in, 0);
  const sunk = num(cons.sunk_consumed, 0);
  const mint = num(cons.minted_metal, 0);
  const transit = num(cons.in_transit, 0);
  $("kpi-mass-val").textContent = `${fmtCompact(ext)} ext`;
  $("kpi-mass-sub").textContent = `P:${fmtCompact(proc)} S:${fmtCompact(sunk)} M:${fmtCompact(mint)} T:${fmtCompact(transit)}`;
  $("kpi-mass").className = "kpi-tile kpi-emerald";

  // 6. ACTIVE CONVOYS
  const convoys = econ?.convoys || ov?.trade_convoys || [];
  const bullion = num(econ?.bullion_settlements_total, 0);
  $("kpi-convoys-val").textContent = fmtInt(convoys.length);
  $("kpi-convoys-sub").textContent = `bullion settles: ${fmtInt(bullion)}`;
  $("kpi-convoys").className = "kpi-tile kpi-cyan";

  // 7. WAR & SIEGES
  const allLevies = conf?.levies || ov?.levies || [];
  const activeLevies = allLevies.filter((l) => String(l.status || "").toLowerCase() !== "demobilized");
  const activeSiegesList = Array.isArray(conf?.active_sieges)
    ? conf.active_sieges
    : Array.isArray(w.active_sieges)
    ? w.active_sieges
    : activeLevies.filter((l) => String(l.status || "").toLowerCase().includes("siege") || num(l.siege_ticks, 0) > 0);
  const disputes = ov?.border_disputes || conf?.border_disputes || [];
  $("kpi-war-val").textContent = `${fmtInt(activeLevies.length)} / ${fmtInt(activeSiegesList.length)}`;
  $("kpi-war-sub").textContent = `levies / sieges · ${fmtInt(disputes.length)} disputes`;
  $("kpi-war").className = `kpi-tile ${activeSiegesList.length > 0 ? "kpi-crimson" : activeLevies.length > 0 ? "kpi-amber" : ""}`;

  // 8. TECH & GRIDS
  const bps = tech?.blueprints || [];
  const grids = tech?.power_grids || [];
  let genW = 0;
  let brownouts = 0;
  for (const g of grids) {
    const gen = num(g.generated_watts, 0);
    const loss = num(g.line_loss_watts, 0);
    const consW = num(g.consumed_watts, 0);
    const net = Math.max(0, gen - loss);
    const ratio = g.power_ratio != null ? num(g.power_ratio, 1) : consW > 0 ? net / consW : 1;
    genW += gen;
    if (g.brownout || (consW > 0 && ratio < 0.999)) brownouts++;
  }
  $("kpi-tech-val").textContent = `${fmtInt(bps.length || ov?.tech_count || 0)} · ${fmtCompact(genW)}W`;
  $("kpi-tech-sub").innerHTML =
    brownouts > 0
      ? `<span class="kpi-badge-red">BROWNOUTS: ${fmtInt(brownouts)}</span>`
      : `grids: ${fmtInt(grids.length)} · brownouts: 0`;
  $("kpi-tech").className = `kpi-tile ${brownouts > 0 ? "kpi-crimson" : "kpi-cyan"}`;

  // 9. AI AGENTS
  const actors = w.actors || [];
  const activeActors = actors.filter((a) => a.active);
  const onlineActors = activeActors.filter((a) => {
    const st = String(a.activity?.state || "").toLowerCase();
    return st && st !== "offline" && st !== "retired" && st !== "error";
  });
  const slTotal = num(state.siltlangData?.total_programs, 0);
  const slErr = num(state.siltlangData?.error_programs, 0);
  const slRate = slTotal > 0 ? `${((slErr / slTotal) * 100).toFixed(1)}%` : "—";
  $("kpi-ai-val").textContent = `${onlineActors.length}/${activeActors.length}`;
  $("kpi-ai-sub").textContent = `SiltLang err ${slRate}`;
  $("kpi-ai").className = `kpi-tile ${onlineActors.length < activeActors.length ? "kpi-amber" : "kpi-emerald"}`;

  // 10. ACTIVE CRISES
  const crises = Array.isArray(w.crises) ? w.crises : [];
  const highSev = crises.filter((c) => {
    const s = String(c.severity || "").toLowerCase();
    return s === "high" || s === "critical" || s === "crit" || num(c.severity, 0) >= 3;
  }).length;
  $("kpi-crises-val").textContent = fmtInt(crises.length);
  $("kpi-crises-sub").textContent = `high-sev: ${fmtInt(highSev)}`;
  $("kpi-crises").className = `kpi-tile ${highSev > 0 ? "kpi-crimson" : crises.length > 0 ? "kpi-amber" : "kpi-emerald"}`;

  // Auto-pause banner
  const banner = $("autopause-banner");
  const isAutoPaused = w.paused && w.pause_reason && w.pause_reason !== "manual";
  if (banner) {
    banner.classList.toggle("hidden", !isAutoPaused);
    if (isAutoPaused) {
      $("autopause-msg").textContent = `⚠ AUTO-PAUSED AT T${w.tick}: ${w.pause_reason}`;
    }
  }
}

// ======================== TAB 1: OVERVIEW ========================

function renderOverviewTab() {
  renderAllSparklines();
  renderTopologyRadar();

  const w = state.world;
  const digestEl = $("situation-digest");
  if (digestEl) {
    const d = w?.situation_digest;
    if (typeof d === "string" && d.trim()) {
      digestEl.textContent = d;
    } else if (d && typeof d === "object") {
      const headline = d.headline || d.summary || "";
      const lines = Array.isArray(d.bullets) ? d.bullets : Array.isArray(d.lines) ? d.lines : [];
      digestEl.innerHTML = `${headline ? `<strong>${esc(headline)}</strong>` : ""}${
        lines.length ? `<ul style="margin:4px 0 0 16px;padding:0">${lines.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>` : ""
      }` || "Basin telemetry nominal.";
    } else {
      digestEl.textContent = "No active situation digest reported.";
    }
  }

  let crises = Array.isArray(w?.crises) ? w.crises : [];
  if (state.regionFilterId != null) {
    crises = crises.filter((c) => parseNumId(c.region_id) === state.regionFilterId);
  }
  const crisisRows = crises.map((c, idx) => ({ ...c, _traceIdx: idx }));
  state.causalCrisisRows = crisisRows;
  const meta = $("overview-crises-meta");
  if (meta) meta.textContent = `${crisisRows.length} alert${crisisRows.length === 1 ? "" : "s"}`;

  renderDataTable(
    "tbl-overview-crises",
    "overview_crises",
    [
      {
        key: "severity",
        label: "Severity",
        render: (r) => {
          const s = String(r.severity || "warn").toUpperCase();
          const cls = s.includes("CRIT") || s.includes("HIGH") ? "badge-crimson" : s.includes("MED") || s.includes("WARN") ? "badge-amber" : "badge-cyan";
          return `<span class="badge ${cls}">${esc(s)}</span>`;
        },
      },
      { key: "kind", label: "Kind", render: (r) => `<span class="c-cyan">${esc(r.kind || r.category || "alert")}</span>` },
      {
        key: "region",
        label: "Region / Actor",
        sortVal: (r) => resolveRegionName(r.region_id, r.region_name || r.actor_name),
        render: (r) => esc(r.region_name || (r.region_id != null ? resolveRegionName(r.region_id) : r.actor_name || "Basin")),
      },
      {
        key: "summary",
        label: "Summary",
        wrap: true,
        render: (r) => esc(r.summary || r.message || r.title || r.detail || "—"),
      },
      { key: "tick", label: "Tick", num: true, render: (r) => (r.tick != null ? `T${r.tick}` : `T${w?.tick ?? 0}`) },
      {
        key: "trace",
        label: "Why",
        sortable: false,
        csvVal: () => "",
        render: (r) => `<button type="button" class="tbtn tbtn-trace" data-trace-crisis="${r._traceIdx}" title="Trace causal provenance DAG">↗ Trace</button>`,
      },
    ],
    crisisRows,
    {
      emptyText: "Zero active basin crises.",
      onRowClick: (r) => {
        const rid = parseNumId(r.region_id);
        if (rid != null) openTownModal(rid);
      },
    }
  );
}

// ======================== TAB 2: ECONOMY & MARKETS ========================

function renderEconomyTab() {
  const w = state.world;
  const econ = state.economyOverview;
  const tick = num(w?.tick, 0);
  const reserveActorId = parseNumId(econ?.reserve_currency_actor);

  // 1. Factions & Currencies Table
  const actors = Array.isArray(w?.actors) ? w.actors : [];
  const curByActor = new Map((w?.currencies || []).map((c) => [parseNumId(c.actor_id), c]));
  const factionRows = actors.map((a) => {
    const aid = parseNumId(a.id);
    const cur = a.currency || curByActor.get(aid) || {};
    const frozenUntil = num(cur.credit_frozen_until, 0);
    const isFrozen = frozenUntil > tick;
    const decreesUsed = a.decrees_used ?? a.orders_used_this_tick ?? null;
    const decreesCap = a.decrees_cap ?? a.bureaucratic_capacity ?? null;
    return {
      actor_id: aid,
      actor: a.name || `Actor e${aid}`,
      kind: String(a.actor_kind || "sovereign"),
      code: cur.code || "—",
      treasury: num(cur.treasury_coin, 0),
      reserves: num(cur.salvage_reserves, 0),
      fx: num(cur.fx_vs_salvage, 0),
      cpi_inflation: num(cur.inflation_rate, 0) * (Math.abs(num(cur.inflation_rate, 0)) <= 2 ? 100 : 1),
      purity: num(cur.purity, 1) * (num(cur.purity, 1) <= 1.01 ? 100 : 1),
      reserve_hegemon: reserveActorId != null && reserveActorId === aid,
      credit_frozen: isFrozen ? `T${frozenUntil}` : "OK",
      is_frozen: isFrozen,
      decrees: decreesUsed != null && decreesCap != null ? `${decreesUsed}/${decreesCap}` : decreesCap != null ? `cap ${decreesCap}` : "—",
      decrees_num: num(decreesCap, 0),
    };
  });

  $("econ-factions-meta").textContent = `${factionRows.length} actors · hegemon: ${econ?.reserve_currency_name || "none"}`;
  renderDataTable(
    "tbl-econ-factions",
    "econ_factions",
    [
      {
        key: "actor",
        label: "Actor",
        render: (r) => `<span style="color:${esc(actorColor(r.actor_id, r.code))};font-weight:700">${esc(r.actor)}</span>`,
      },
      { key: "kind", label: "Kind", render: (r) => `<span class="badge badge-muted">${esc(r.kind)}</span>` },
      { key: "code", label: "Code", render: (r) => `<span class="badge badge-cyan">${esc(r.code)}</span>` },
      { key: "treasury", label: "Treasury", num: true, render: (r) => fmtDec(r.treasury, 1) },
      { key: "reserves", label: "Reserves", num: true, render: (r) => fmtDec(r.reserves, 1) },
      { key: "fx", label: "FX vs Salvage", num: true, render: (r) => fmtDec(r.fx, 3) },
      {
        key: "cpi_inflation",
        label: "CPI Infl%",
        num: true,
        render: (r) => `<span class="${r.cpi_inflation > 10 ? "c-crit" : r.cpi_inflation > 3 ? "c-warn" : "c-ok"}">${fmtPct(r.cpi_inflation, 1)}</span>`,
      },
      { key: "purity", label: "Purity%", num: true, render: (r) => fmtPct(r.purity, 1) },
      {
        key: "reserve_hegemon",
        label: "Hegemon",
        render: (r) => (r.reserve_hegemon ? `<span class="badge badge-amber">★ RESERVE</span>` : `<span class="c-dim">—</span>`),
      },
      {
        key: "credit_frozen",
        label: "Credit",
        render: (r) => (r.is_frozen ? `<span class="badge badge-crimson">FROZEN ${esc(r.credit_frozen)}</span>` : `<span class="badge badge-emerald">OPEN</span>`),
      },
      { key: "decrees", label: "Decrees", num: true, sortVal: (r) => r.decrees_num, render: (r) => esc(r.decrees) },
    ],
    factionRows,
    { defaultSort: { key: "treasury", dir: "desc" } }
  );

  // 2. Full 18-Commodity × All-Regions Spreadsheet Matrix
  const warehouses = Array.isArray(econ?.warehouses) ? econ.warehouses : [];
  syncSelectOptions(
    "econ-matrix-region",
    warehouses.map((wh) => ({ value: String(parseNumId(wh.region_id)), label: wh.region_name || `e${wh.region_id}` })),
    "All Regions",
    state.matrixRegion
  );

  const filterRid = state.matrixRegion ? Number(state.matrixRegion) : state.regionFilterId;
  const activeWhs = filterRid != null ? warehouses.filter((wh) => parseNumId(wh.region_id) === filterRid) : warehouses;
  const qSearch = state.matrixSearch.trim().toLowerCase();
  const filteredCommodities = ALL_COMMODITIES.filter(
    (c) => !qSearch || c.code.includes(qSearch) || c.label.toLowerCase().includes(qSearch)
  );

  const matrixCols = [
    {
      key: "commodity",
      label: "Commodity (18)",
      render: (r) => `<strong>${esc(r.label)}</strong> <span class="c-dim">${esc(r.code)}</span>`,
      sortVal: (r) => r.label,
    },
    {
      key: "total_stock",
      label: "World Stock",
      num: true,
      cellClass: (r) => (r.total_stock === 0 ? "cell-zero" : ""),
      render: (r) => fmtInt(r.total_stock),
    },
    {
      key: "avg_price",
      label: "Avg Spot",
      num: true,
      cellClass: (r) => (r.avg_price > r.base * 1.45 ? "cell-spike" : ""),
      render: (r) => fmtDec(r.avg_price, 2),
    },
  ];

  for (const wh of activeWhs) {
    const rid = parseNumId(wh.region_id);
    const colKey = `r_${rid}`;
    matrixCols.push({
      key: colKey,
      label: String(wh.region_name || `e${rid}`).slice(0, 14),
      title: `${wh.region_name || `e${rid}`} (${wh.actor_name || "Unclaimed"})`,
      num: true,
      sortVal: (r) => {
        const cell = r.byRegion[rid];
        if (!cell) return -1;
        return state.matrixMode === "price" ? cell.spot : cell.stock;
      },
      csvVal: (r) => {
        const cell = r.byRegion[rid];
        if (!cell) return 0;
        if (state.matrixMode === "price") return cell.spot.toFixed(2);
        if (state.matrixMode === "sd") return `${cell.supply}/${cell.demand}`;
        if (state.matrixMode === "all") return `${cell.stock} @ ${cell.spot.toFixed(2)}`;
        return cell.stock;
      },
      cellClass: (r) => {
        const cell = r.byRegion[rid];
        if (!cell) return "cell-zero";
        if (state.matrixMode === "price") {
          return cell.spot > r.base * 1.45 || cell.trend > 8 ? "cell-spike" : "";
        }
        if (cell.stock === 0) return "cell-zero";
        if (cell.spot > r.base * 1.45) return "cell-spike";
        return "";
      },
      render: (r) => {
        const cell = r.byRegion[rid];
        if (!cell) return "0";
        if (state.matrixMode === "stock") {
          return fmtInt(cell.stock);
        }
        if (state.matrixMode === "price") {
          const arrow = cell.trend > 2 ? "▲" : cell.trend < -2 ? "▼" : "";
          return `${fmtDec(cell.spot, 2)}${arrow ? `<span class="cell-sub">${arrow}${fmtPct(cell.trend, 0)}</span>` : ""}`;
        }
        if (state.matrixMode === "sd") {
          return `${fmtInt(cell.supply)} / ${fmtInt(cell.demand)}<span class="cell-sub">Δ${fmtPct(cell.trend, 0)}</span>`;
        }
        return `${fmtInt(cell.stock)}<span class="cell-sub">$${fmtDec(cell.spot, 2)} · ${cell.trend >= 0 ? "+" : ""}${fmtDec(cell.trend, 0)}%</span>`;
      },
    });
  }

  const matrixRows = filteredCommodities.map((c) => {
    const byRegion = {};
    let totalStock = 0;
    let priceSum = 0;
    let priceCnt = 0;
    for (const wh of activeWhs) {
      const rid = parseNumId(wh.region_id);
      const q = (wh.quotes || []).find((x) => x.code === c.code);
      const stock = num(q?.stock, 0);
      const spot = num(q?.spot_price, c.base);
      const trend = num(q?.trend_pct, 0);
      const supply = num(q?.supply ?? q?.stock, stock);
      const demand = num(q?.demand, Math.max(0, Math.round((spot / Math.max(0.1, c.base)) * 10)));
      byRegion[rid] = { stock, spot, trend, supply, demand };
      totalStock += stock;
      if (q) {
        priceSum += spot;
        priceCnt++;
      }
    }
    return {
      code: c.code,
      label: c.label,
      base: c.base,
      total_stock: totalStock,
      avg_price: priceCnt > 0 ? priceSum / priceCnt : c.base,
      byRegion,
    };
  });

  renderDataTable("tbl-econ-matrix", "econ_matrix", matrixCols, matrixRows, {
    stickyFirst: true,
    emptyText: "Awaiting regional commodity warehouses…",
  });

  // 3. Bilateral Clearing Houses
  const chs = Array.isArray(econ?.clearing_houses) ? econ.clearing_houses : [];
  $("econ-clearing-meta").textContent = `${chs.length} bilateral pairs`;
  renderDataTable(
    "tbl-econ-clearing",
    "econ_clearing",
    [
      {
        key: "pair",
        label: "Pair",
        sortVal: (r) => `${r.actor_a_name} ↔ ${r.actor_b_name}`,
        render: (r) => `${esc(r.actor_a_name)} <span class="c-dim">↔</span> ${esc(r.actor_b_name)}`,
      },
      { key: "gross_a_to_b", label: "Gross A→B", num: true, render: (r) => fmtDec(r.gross_a_to_b, 1) },
      { key: "gross_b_to_a", label: "Gross B→A", num: true, render: (r) => fmtDec(r.gross_b_to_a, 1) },
      {
        key: "net_balance_a",
        label: "Unpaid Net",
        num: true,
        render: (r) => {
          const v = num(r.net_balance_a, 0);
          return `<span class="${Math.abs(v) > 50 ? "c-warn" : "c-ok"}">${v >= 0 ? "+" : ""}${fmtDec(v, 1)}</span>`;
        },
      },
      { key: "fx_a_per_b", label: "FX", num: true, render: (r) => fmtDec(r.fx_a_per_b, 3) },
      { key: "total_shipments", label: "Ships", num: true, render: (r) => fmtInt(r.total_shipments) },
      { key: "total_tariffs", label: "Tariffs", num: true, render: (r) => fmtDec(r.total_tariffs, 1) },
      { key: "last_settlement_tick", label: "Last Settle", num: true, render: (r) => (r.last_settlement_tick != null ? `T${r.last_settlement_tick}` : "—") },
    ],
    chs,
    { emptyText: "No bilateral clearing houses active." }
  );

  // 4. Bilateral Credit Lines (+ sovereign debts fallback/merged)
  const credits = [];
  for (const bc of econ?.bilateral_credits || []) {
    credits.push({
      creditor: bc.creditor_name || resolveActorName(bc.creditor_actor_id),
      debtor: bc.debtor_name || resolveActorName(bc.debtor_actor_id),
      principal: num(bc.principal, 0),
      limit: num(bc.credit_limit, 0),
      rate: num(bc.interest_rate_per_season, 0) * 100,
      due_tick: bc.due_tick,
      frozen: Boolean(bc.frozen),
      defaulted: Boolean(bc.defaulted),
    });
  }
  for (const d of w?.debts || []) {
    credits.push({
      creditor: d.creditor_region_name || resolveRegionName(d.creditor_region_id),
      debtor: d.debtor_name || resolveActorName(d.debtor_actor_id),
      principal: num(d.principal, 0),
      limit: null,
      rate: num(d.interest_rate_per_season, 0) * 100,
      due_tick: d.due_tick ?? null,
      frozen: false,
      defaulted: Boolean(d.defaulted),
    });
  }
  $("econ-credit-meta").textContent = `${credits.length} facilities`;
  renderDataTable(
    "tbl-econ-credit",
    "econ_credit",
    [
      { key: "creditor", label: "Creditor" },
      { key: "debtor", label: "Debtor" },
      {
        key: "principal",
        label: "Principal / Limit",
        num: true,
        render: (r) => `${fmtDec(r.principal, 1)}${r.limit != null ? ` / ${fmtDec(r.limit, 0)}` : ""}`,
      },
      { key: "rate", label: "Rate/Ssn", num: true, render: (r) => fmtPct(r.rate, 1) },
      { key: "due_tick", label: "Due", num: true, render: (r) => (r.due_tick != null ? `T${r.due_tick}` : "—") },
      {
        key: "status",
        label: "Status",
        sortVal: (r) => (r.defaulted ? 2 : r.frozen ? 1 : 0),
        render: (r) =>
          r.defaulted
            ? `<span class="badge badge-crimson">DEFAULT</span>`
            : r.frozen
            ? `<span class="badge badge-amber">FROZEN</span>`
            : `<span class="badge badge-emerald">ACTIVE</span>`,
      },
    ],
    credits,
    { emptyText: "No bilateral credit lines or sovereign debts." }
  );

  // 4b. Phase 4: Chartered Houses of Exchange (graceful when absent on pre-Phase-4 servers)
  const rawExchanges = Array.isArray(w?.exchange_houses)
    ? w.exchange_houses
    : Array.isArray(econ?.exchange_houses)
    ? econ.exchange_houses
    : [];
  const exchangeRows = rawExchanges
    .filter(Boolean)
    .map((h) => {
      const rid = parseNumId(h.region_id);
      const deposits = num(h.deposits_coin ?? h.deposits ?? h.total_deposits, 0);
      const loans = num(h.loans_outstanding ?? h.loans ?? h.total_loans, 0);
      const reserves = num(h.reserve_coin ?? h.reserves ?? h.coin_reserves ?? h.vault_reserves, 0);
      let reserveRatio = 100;
      if (h.reserve_ratio_pct != null) {
        reserveRatio = num(h.reserve_ratio_pct, 0);
      } else if (h.reserve_ratio != null) {
        const rr = num(h.reserve_ratio, 0);
        reserveRatio = rr <= 2 ? rr * 100 : rr;
      } else if (deposits > 0) {
        reserveRatio = (reserves / deposits) * 100;
      }
      const rawIr = num(h.interest_rate ?? h.interest_rate_per_season ?? h.loan_rate, 0);
      const interestRate = Math.abs(rawIr) <= 1.5 ? rawIr * 100 : rawIr;
      const runActive = Boolean(
        h.run_active === true || h.bank_run === true || String(h.status || "").toLowerCase().includes("run")
      );
      const ownerId = parseNumId(h.owner_actor ?? h.owner_actor_id ?? h.actor_id);
      return {
        region_id: rid,
        region: h.region_name || resolveRegionName(h.region_id),
        owner_id: ownerId,
        owner: h.owner_name || h.actor_name || resolveActorName(ownerId),
        deposits,
        loans,
        reserves,
        reserve_ratio: reserveRatio,
        interest_rate: interestRate,
        run_active: runActive,
      };
    });
  const exMetaEl = $("econ-exchanges-meta");
  if (exMetaEl) {
    const runCnt = exchangeRows.filter((r) => r.run_active).length;
    exMetaEl.textContent = exchangeRows.length
      ? `${exchangeRows.length} houses${runCnt ? ` · ⚠ ${runCnt} BANK RUN` : " · all solvent"}`
      : "no chartered houses";
  }
  renderDataTable(
    "tbl-econ-exchanges",
    "econ_exchanges",
    [
      { key: "region", label: "Region", render: (r) => `<strong>${esc(r.region)}</strong>` },
      {
        key: "owner",
        label: "Owner",
        render: (r) => `<span style="color:${esc(actorColor(r.owner_id))};font-weight:600">${esc(r.owner)}</span>`,
      },
      { key: "deposits", label: "Deposits", num: true, render: (r) => fmtDec(r.deposits, 1) },
      { key: "loans", label: "Loans", num: true, render: (r) => fmtDec(r.loans, 1) },
      { key: "reserves", label: "Reserves", num: true, render: (r) => fmtDec(r.reserves, 1) },
      {
        key: "reserve_ratio",
        label: "Reserve Ratio %",
        num: true,
        render: (r) => {
          const cls = r.reserve_ratio < 20 ? "c-crit" : r.reserve_ratio < 35 ? "c-warn" : "c-ok";
          return `<span class="${cls}">${fmtPct(r.reserve_ratio, 1)}</span>`;
        },
      },
      { key: "interest_rate", label: "Interest Rate", num: true, render: (r) => fmtPct(r.interest_rate, 1) },
      {
        key: "run_active",
        label: "Status",
        sortVal: (r) => (r.run_active ? 1 : 0),
        render: (r) =>
          r.run_active
            ? `<span class="badge badge-crimson badge-pulse">⚠ BANK RUN</span>`
            : `<span class="badge badge-emerald">SOLVENT</span>`,
      },
    ],
    exchangeRows,
    {
      defaultSort: { key: "deposits", dir: "desc" },
      rowClass: (r) => (r.run_active ? "row-alert" : ""),
      emptyText: "No chartered houses of exchange established yet.",
    }
  );

  // 5. Futures Tape & Escrow Pool
  const futures = Array.isArray(econ?.futures) ? econ.futures : [];
  const escrowPool = num(econ?.futures_escrow_coin ?? w?.futures_escrow_coin, 0);
  $("futures-escrow-badge").textContent = `ESCROW POOL: ${fmtDec(escrowPool, 1)} COIN`;
  $("econ-futures-meta").textContent = `${futures.length} contracts`;
  renderDataTable(
    "tbl-econ-futures",
    "econ_futures",
    [
      { key: "id", label: "ID", num: true },
      { key: "actor_name", label: "Actor" },
      { key: "region_name", label: "Region" },
      { key: "commodity_label", label: "Commodity", render: (r) => esc(r.commodity_label || r.commodity) },
      {
        key: "is_long",
        label: "Side",
        render: (r) => (r.is_long ? `<span class="badge badge-emerald">LONG</span>` : `<span class="badge badge-crimson">SHORT</span>`),
      },
      { key: "qty", label: "Qty", num: true, render: (r) => fmtInt(r.qty) },
      { key: "strike_price", label: "Strike", num: true, render: (r) => fmtDec(r.strike_price, 2) },
      { key: "maturity_tick", label: "Maturity", num: true, render: (r) => `T${r.maturity_tick ?? "—"}` },
      {
        key: "settlement_pnl",
        label: "PnL",
        num: true,
        render: (r) => {
          if (r.settlement_pnl == null) return `<span class="c-dim">open</span>`;
          const v = num(r.settlement_pnl, 0);
          return `<span class="${v >= 0 ? "c-ok" : "c-crit"}">${v >= 0 ? "+" : ""}${fmtDec(v, 2)}</span>`;
        },
      },
      {
        key: "is_speculative_npc",
        label: "Desk",
        render: (r) => (r.is_speculative_npc ? `<span class="badge badge-muted">NPC</span>` : `<span class="badge badge-cyan">SOV</span>`),
      },
    ],
    futures,
    { defaultSort: { key: "maturity_tick", dir: "desc" }, emptyText: "No futures contracts on tape." }
  );

  // 6. Active Convoys
  const convoys = Array.isArray(econ?.convoys) ? econ.convoys : [];
  $("econ-convoys-meta").textContent = `${convoys.length} in transit`;
  renderDataTable(
    "tbl-econ-convoys",
    "econ_convoys",
    [
      { key: "id", label: "ID", num: true },
      {
        key: "route",
        label: "Origin → Dest",
        sortVal: (r) => r.origin_region_name,
        render: (r) => `${esc(r.origin_region_name || "—")} → ${esc(r.dest_region_name || "—")}`,
      },
      {
        key: "parties",
        label: "Seller → Buyer",
        sortVal: (r) => r.seller_name,
        render: (r) => `${esc(r.seller_name || "—")} → ${esc(r.buyer_name || "—")}`,
      },
      { key: "commodity_label", label: "Cargo", render: (r) => esc(r.commodity_label || r.commodity) },
      { key: "qty", label: "Qty", num: true, render: (r) => fmtInt(r.qty) },
      { key: "unit_price", label: "Price", num: true, render: (r) => fmtDec(r.unit_price, 2) },
      { key: "tariff_paid", label: "Tariff", num: true, render: (r) => fmtDec(r.tariff_paid, 1) },
      {
        key: "flags",
        label: "Flags",
        sortable: false,
        render: (r) => {
          const out = [];
          if (r.is_bullion_settlement) out.push(`<span class="badge badge-amber">BULLION</span>`);
          if (r.is_state_caravan) out.push(`<span class="badge badge-cyan">STATE</span>`);
          if (r.intercepted) out.push(`<span class="badge badge-crimson">INTERCEPTED</span>`);
          return out.join(" ") || `<span class="badge badge-muted">${esc(r.mode_label || r.mode || "cart")}</span>`;
        },
      },
    ],
    convoys,
    { emptyText: "No active trade convoys in transit." }
  );

  // 7. Physical Minting Ledger
  const mints = Array.isArray(econ?.minting_ledger) ? econ.minting_ledger : [];
  $("econ-mint-meta").textContent = `${mints.length} recent mintings`;
  renderDataTable(
    "tbl-econ-mint",
    "econ_mint",
    [
      { key: "tick", label: "Tick", num: true, render: (r) => `T${r.tick ?? "—"}` },
      { key: "actor_name", label: "Actor" },
      { key: "region_name", label: "Region" },
      { key: "metal_label", label: "Metal", render: (r) => `<span class="badge badge-amber">${esc(r.metal_label || r.metal)}</span>` },
      { key: "metal_consumed", label: "Metal Used", num: true, render: (r) => fmtInt(r.metal_consumed) },
      { key: "coins_minted", label: "Coins Minted", num: true, render: (r) => `<span class="c-ok">+${fmtDec(r.coins_minted, 1)}</span>` },
      { key: "purity_after", label: "Purity", num: true, render: (r) => fmtPct(num(r.purity_after, 1) * (num(r.purity_after, 1) <= 1.01 ? 100 : 1), 1) },
      { key: "fx_after", label: "FX After", num: true, render: (r) => fmtDec(r.fx_after, 3) },
    ],
    mints,
    { defaultSort: { key: "tick", dir: "desc" }, emptyText: "No physical metal minting recorded yet." }
  );
}

// ======================== TAB 3: CITIES, WORKPLACES & ECOLOGY ========================

function collectAllWorkplaces() {
  const map = new Map();
  const addList = (arr) => {
    if (!Array.isArray(arr)) return;
    for (const wp of arr) {
      if (wp && wp.id != null) map.set(wp.id, wp);
    }
  };
  addList(state.economyOverview?.workplaces_summary);
  addList(state.world?.workplaces);
  addList(state.economyOverview?.workplaces);
  addList(state.worldOverview?.workplaces);
  for (const list of state.townWorkplacesCache.values()) {
    addList(list);
  }
  return Array.from(map.values());
}

async function scanAllTownWorkplaces(force = false) {
  const regions = state.world?.regions || [];
  const tick = num(state.world?.tick, 0);
  if (!regions.length) return;
  if (!force && state.townWorkplacesScannedTick === tick && state.townWorkplacesCache.size >= regions.length) {
    return;
  }
  // If backend already supplies economy.workplaces_summary or world.workplaces, skip fan-out
  if (
    !force &&
    ((Array.isArray(state.economyOverview?.workplaces_summary) && state.economyOverview.workplaces_summary.length > 0) ||
      (Array.isArray(state.world?.workplaces) && state.world.workplaces.length > 0))
  ) {
    return;
  }
  state.townWorkplacesScannedTick = tick;
  const qsTick = state.replayTick != null ? `&tick=${state.replayTick}` : "";
  await Promise.all(
    regions.map(async (r) => {
      const rid = parseNumId(r.id);
      if (rid == null) return;
      const td = await apiGetOptional(`/v1/spectator/town?region=e${rid}&region_id=${rid}${qsTick}`);
      if (td && Array.isArray(td.workplaces)) {
        state.townWorkplacesCache.set(rid, td.workplaces);
      }
    })
  );
  if (state.activeTab === "cities") renderCitiesTab();
}

function renderCitiesTab() {
  const w = state.world;
  const ov = state.worldOverview;
  const econ = state.economyOverview;
  const regions = Array.isArray(w?.regions) ? w.regions : [];

  const settMap = new Map((ov?.settlements || []).map((s) => [parseNumId(s.region_id), s]));
  const riverMap = new Map((ov?.region_river_metrics || []).map((rm) => [parseNumId(rm.region_id), rm]));
  const tenureObj = ov?.region_tenure || {};
  const heMap = new Map((econ?.household_economies || []).map((h) => [parseNumId(h.region_id), h]));
  const allWps = collectAllWorkplaces();

  const stallsByRegion = new Map();
  for (const wp of allWps) {
    if (wp.stall_reason || wp.stalled) {
      const rid = parseNumId(wp.region_id);
      stallsByRegion.set(rid, (stallsByRegion.get(rid) || 0) + 1);
    }
  }

  let regionRows = regions.map((r) => {
    const rid = parseNumId(r.id);
    const sett = settMap.get(rid);
    const rm = riverMap.get(rid);
    const he = heMap.get(rid);
    const ten = r.tenure || tenureObj[rid] || tenureObj[`e${rid}`] || null;
    const ruined = isRegionRuined(r, sett);
    const collapseTicks = num(r.collapse_ticks, 0);
    const unrest = num(r.measured?.unrest?.Float ?? r.measured?.unrest, 0);
    const alivePop = num(r.alive_people ?? r.living_summary?.population, num(sett?.pop_total, 0));
    const avgMood = num(r.avg_mood ?? r.living_summary?.avg_mood, 0);
    const avgHunger = r.avg_hunger ?? r.living_summary?.avg_hunger ?? null;
    const bioCrops = r.bio_summary?.crops ?? r.measured?.["bio.crops"] ?? null;
    const bioReeds = r.bio_summary?.reeds ?? r.measured?.["bio.reeds"] ?? null;
    const bioPath = r.bio_summary?.pathogens ?? r.living_summary?.sick_count ?? 0;

    return {
      id: rid,
      name: r.name || `Region e${rid}`,
      owner_id: parseNumId(r.controller),
      owner: resolveActorName(r.controller, sett?.controller_name),
      status: ruined
        ? r.collapse_reason
          ? `RUIN (${r.collapse_reason})`
          : "RUIN"
        : collapseTicks > 0
        ? `COLLAPSING (${collapseTicks}t)`
        : "LIVE",
      ruined,
      alive_pop: alivePop,
      avg_mood: avgMood,
      avg_hunger: avgHunger != null ? num(avgHunger, 0) : null,
      unrest: unrest * (unrest <= 1.01 ? 100 : 1),
      tenure: typeof ten === "string" ? ten : ten?.label || ten?.code || "—",
      river_flow: r.river_flow != null ? num(r.river_flow, 0) : rm ? num(rm.water_flow, 0) : null,
      river_effluent: r.river_effluent != null ? num(r.river_effluent, 0) : rm ? num(rm.effluent, 0) : null,
      bio_crops: bioCrops,
      bio_reeds: bioReeds,
      bio_pathogens: num(bioPath, 0),
      stalls: num(r.stalled_count ?? r.stalled_workplaces, stallsByRegion.get(rid) || 0),
      wage: he ? num(he.avg_wage, 0) : null,
      savings: he ? num(he.avg_savings, 0) : null,
      tax: he ? num(he.tax_collected, 0) : null,
    };
  });

  if (state.regionFilterId != null) {
    regionRows = regionRows.filter((r) => r.id === state.regionFilterId);
  }
  const rq = state.regionSearch.trim().toLowerCase();
  if (rq) {
    regionRows = regionRows.filter(
      (r) =>
        r.name.toLowerCase().includes(rq) ||
        r.owner.toLowerCase().includes(rq) ||
        r.tenure.toLowerCase().includes(rq) ||
        r.status.toLowerCase().includes(rq)
    );
  }

  $("cities-regions-meta").textContent = `${regionRows.length} regions`;
  renderDataTable(
    "tbl-cities-regions",
    "cities_regions",
    [
      { key: "id", label: "ID", num: true, render: (r) => `e${r.id}` },
      { key: "name", label: "Region", render: (r) => `<strong class="c-cyan">${esc(r.name)}</strong>` },
      {
        key: "owner",
        label: "Owner",
        render: (r) => `<span style="color:${esc(actorColor(r.owner_id))}">${esc(r.owner)}</span>`,
      },
      {
        key: "status",
        label: "Status",
        render: (r) =>
          r.ruined
            ? `<span class="badge badge-crimson">${esc(r.status)}</span>`
            : `<span class="badge badge-emerald">LIVE</span>`,
      },
      { key: "alive_pop", label: "Alive Pop", num: true, render: (r) => fmtInt(r.alive_pop) },
      {
        key: "avg_mood",
        label: "Mood",
        num: true,
        render: (r) => `<span class="${r.avg_mood < 0 ? "c-crit" : r.avg_mood < 15 ? "c-warn" : "c-ok"}">${fmtDec(r.avg_mood, 1)}</span>`,
      },
      {
        key: "avg_hunger",
        label: "Hunger",
        num: true,
        render: (r) => (r.avg_hunger != null ? fmtDec(r.avg_hunger, 1) : `<span class="c-dim">—</span>`),
      },
      {
        key: "unrest",
        label: "Unrest%",
        num: true,
        render: (r) => `<span class="${r.unrest >= 60 ? "c-crit" : r.unrest >= 35 ? "c-warn" : "c-ok"}">${fmtPct(r.unrest, 0)}</span>`,
      },
      { key: "tenure", label: "Tenure", render: (r) => `<span class="badge badge-muted">${esc(r.tenure)}</span>` },
      {
        key: "river_flow",
        label: "River Flow/Effl",
        num: true,
        render: (r) =>
          r.river_flow != null
            ? `${fmtDec(r.river_flow, 1)} / <span class="${r.river_effluent > 0.35 ? "c-crit" : "c-muted"}">${fmtDec(r.river_effluent, 2)}</span>`
            : `<span class="c-dim">—</span>`,
      },
      {
        key: "bio_pathogens",
        label: "Bio C/R/Path",
        num: true,
        render: (r) => {
          const c = r.bio_crops != null ? fmtInt(r.bio_crops) : "—";
          const rd = r.bio_reeds != null ? fmtInt(r.bio_reeds) : "—";
          const p = r.bio_pathogens;
          return `${c}/${rd}/<span class="${p > 0 ? "c-crit" : "c-ok"}">${fmtInt(p)}</span>`;
        },
      },
      {
        key: "stalls",
        label: "Stalls",
        num: true,
        render: (r) => (r.stalls > 0 ? `<span class="badge badge-amber">${r.stalls}</span>` : `<span class="c-dim">0</span>`),
      },
      {
        key: "wage",
        label: "Wage/Sav/Tax",
        num: true,
        render: (r) =>
          r.wage != null
            ? `${fmtDec(r.wage, 1)} / ${fmtDec(r.savings, 1)} / ${fmtDec(r.tax, 0)}`
            : `<span class="c-dim">—</span>`,
      },
    ],
    regionRows,
    {
      defaultSort: { key: "alive_pop", dir: "desc" },
      onRowClick: (r) => openTownModal(r.id),
      emptyText: "No regions available.",
    }
  );

  // 2. Full Workplaces Spreadsheet
  syncSelectOptions(
    "wp-filter-region",
    regions.map((r) => ({ value: String(parseNumId(r.id)), label: r.name || `e${r.id}` })),
    "All Regions",
    state.wpRegion
  );

  const wpRegFilter = state.wpRegion ? Number(state.wpRegion) : state.regionFilterId;
  const wq = state.wpSearch.trim().toLowerCase();
  let wpRows = allWps.map((wp) => {
    const rid = parseNumId(wp.region_id);
    const stallReason = wp.stall_reason || (wp.stalled ? "stalled" : "");
    return {
      id: wp.id,
      region_id: rid,
      region: resolveRegionName(rid, wp.region_name),
      kind: wp.kind_label || wp.kind || "workplace",
      name: wp.name || `Workplace #${wp.id}`,
      workers: num(wp.workers ?? wp.worker_count, 0),
      max_workers: num(wp.max_workers, 0),
      wage: num(wp.wage_offer ?? wp.wage, 0),
      out_shift: wp.output_per_shift ?? wp.output_stock ?? 0,
      output_item: wp.output_item || "",
      total_prod: num(wp.total_produced, 0),
      active_tech: wp.active_tech_name || wp.active_tech || wp.primary_skill_name || "—",
      striking: Boolean(wp.striking),
      stall_reason: stallReason,
    };
  });

  if (wpRegFilter != null) wpRows = wpRows.filter((x) => x.region_id === wpRegFilter);
  if (state.wpStalledOnly) wpRows = wpRows.filter((x) => Boolean(x.stall_reason));
  if (state.wpStrikingOnly) wpRows = wpRows.filter((x) => x.striking);
  if (wq) {
    wpRows = wpRows.filter(
      (x) =>
        x.name.toLowerCase().includes(wq) ||
        String(x.kind).toLowerCase().includes(wq) ||
        x.region.toLowerCase().includes(wq) ||
        String(x.active_tech).toLowerCase().includes(wq) ||
        String(x.stall_reason).toLowerCase().includes(wq)
    );
  }

  $("cities-wp-meta").textContent = `${wpRows.length} workplaces`;
  renderDataTable(
    "tbl-cities-workplaces",
    "cities_workplaces",
    [
      { key: "id", label: "ID", num: true },
      { key: "region", label: "Region" },
      { key: "kind", label: "Kind", render: (r) => `<span class="badge badge-muted">${esc(r.kind)}</span>` },
      { key: "name", label: "Name", render: (r) => `<strong>${esc(r.name)}</strong>` },
      {
        key: "workers",
        label: "Workers/Max",
        num: true,
        render: (r) => `<span class="${r.workers === 0 ? "c-warn" : "c-ok"}">${r.workers}/${r.max_workers}</span>`,
      },
      { key: "wage", label: "Wage", num: true, render: (r) => fmtDec(r.wage, 2) },
      {
        key: "out_shift",
        label: "Out/Stock",
        num: true,
        render: (r) => `${fmtInt(r.out_shift)}${r.output_item ? ` <span class="c-dim">${esc(r.output_item)}</span>` : ""}`,
      },
      { key: "total_prod", label: "Total Prod", num: true, render: (r) => fmtInt(r.total_prod) },
      { key: "active_tech", label: "Tech / Skill", render: (r) => `<span class="c-cyan">${esc(r.active_tech)}</span>` },
      {
        key: "striking",
        label: "Strike",
        render: (r) => (r.striking ? `<span class="badge badge-crimson">STRIKING</span>` : `<span class="c-dim">—</span>`),
      },
      {
        key: "stall_reason",
        label: "Stall Reason",
        render: (r) => (r.stall_reason ? `<span class="badge badge-amber">${esc(r.stall_reason)}</span>` : `<span class="c-ok">OK</span>`),
      },
    ],
    wpRows,
    {
      defaultSort: { key: "total_prod", dir: "desc" },
      rowClass: (r) => (r.striking ? "row-alert" : r.stall_reason ? "row-warn" : ""),
      onRowClick: (r) => {
        if (r.region_id != null) openTownModal(r.region_id);
      },
      emptyText: "No workplaces loaded yet — click [↻ LOAD ALL] to scan town rosters.",
    }
  );

  // 3. All Resource Seams Spreadsheet
  const sq = state.seamSearch.trim().toLowerCase();
  const rawSeams =
    Array.isArray(econ?.seams_summary) && econ.seams_summary.length ? econ.seams_summary : ov?.seams || [];
  let seamRows = rawSeams.map((sm) => ({
    id: sm.id,
    name: sm.name || `Seam #${sm.id}`,
    resource: sm.kind_label || sm.kind_name || sm.resource || String(sm.kind ?? "ore"),
    coords: `(${sm.x ?? 0}, ${sm.y ?? 0})`,
    x: num(sm.x, 0),
    richness_total: num(sm.richness_total, 0),
    deep_prospects: num(sm.deep_prospects, 0),
    claimed_by:
      sm.claimed_actor_name ||
      sm.claimed_by_name ||
      (sm.claimed_by_actor != null ? resolveActorName(sm.claimed_by_actor) : "Unclaimed"),
    claimed_actor_id: parseNumId(sm.claimed_by_actor),
    nearest_region: parseNumId(sm.nearest_region ?? sm.claimed_region),
    secondary_vein: sm.is_secondary ? "DEEP VEIN" : sm.secondary_vein || sm.secondary_resource || "—",
  }));
  if (state.regionFilterId != null) {
    seamRows = seamRows.filter((s) => s.nearest_region === state.regionFilterId);
  }
  if (sq) {
    seamRows = seamRows.filter(
      (s) =>
        s.name.toLowerCase().includes(sq) ||
        s.resource.toLowerCase().includes(sq) ||
        s.claimed_by.toLowerCase().includes(sq) ||
        String(s.secondary_vein).toLowerCase().includes(sq)
    );
  }

  $("cities-seams-meta").textContent = `${seamRows.length} seams`;
  renderDataTable(
    "tbl-cities-seams",
    "cities_seams",
    [
      { key: "id", label: "ID", num: true },
      { key: "name", label: "Seam Name", render: (r) => `<strong>${esc(r.name)}</strong>` },
      { key: "resource", label: "Resource", render: (r) => `<span class="badge badge-amber">${esc(r.resource)}</span>` },
      { key: "coords", label: "Coords", sortVal: (r) => r.x },
      { key: "richness_total", label: "Richness", num: true, render: (r) => fmtInt(r.richness_total) },
      { key: "deep_prospects", label: "Deep Prosp.", num: true, render: (r) => fmtInt(r.deep_prospects) },
      {
        key: "claimed_by",
        label: "Claimed By",
        render: (r) =>
          r.claimed_actor_id != null
            ? `<span style="color:${esc(actorColor(r.claimed_actor_id))}">${esc(r.claimed_by)}</span>`
            : `<span class="c-dim">Unclaimed</span>`,
      },
      { key: "secondary_vein", label: "Secondary Vein", render: (r) => esc(r.secondary_vein) },
    ],
    seamRows,
    { defaultSort: { key: "richness_total", dir: "desc" }, emptyText: "No mineral seams surveyed." }
  );

  // 4. Phase 4: Watershed Sluice Dams & Corridor Transport Tiers
  const rawDams = Array.isArray(w?.river_dams)
    ? w.river_dams
    : Array.isArray(ov?.river_dams)
    ? ov.river_dams
    : [];
  let damRows = rawDams.filter(Boolean).map((d, idx) => {
    const rid = parseNumId(d.region_id);
    const ownerId = parseNumId(d.owner_actor ?? d.owner_actor_id ?? d.actor_id);
    const rawCut = d.downstream_cut ?? d.retention_pct ?? d.flow_retention ?? d.diversion_pct ?? d.gate_level ?? null;
    const cutPct = rawCut != null ? (num(rawCut, 0) <= 1.01 ? num(rawCut, 0) * 100 : num(rawCut, 0)) : null;
    const rawInteg = d.integrity != null ? num(d.integrity, 1) : null;
    const integPct = rawInteg != null ? (rawInteg <= 1.01 ? rawInteg * 100 : rawInteg) : null;
    const rawUp = d.upstream_bonus != null ? num(d.upstream_bonus, 0) : null;
    const upPct = rawUp != null ? (rawUp <= 1.01 ? rawUp * 100 : rawUp) : null;
    const hydroW = d.hydro_watts ?? d.power_watts ?? d.generated_watts ?? null;
    const breached = Boolean(d.breached || (integPct != null && integPct <= 5));
    const statusStr = breached
      ? "BREACHED"
      : d.active === false
      ? "OPEN"
      : String(d.status || "HOLDING").toUpperCase();
    return {
      id: d.id ?? idx + 1,
      region_id: rid,
      region: d.region_name || resolveRegionName(d.region_id),
      owner_id: ownerId,
      owner: d.owner_name || d.actor_name || resolveActorName(ownerId),
      river: d.river_name || (d.river_id != null ? `River #${d.river_id}` : "Basin River"),
      retention: cutPct,
      upstream_bonus: upPct,
      integrity: integPct,
      hydro_watts: hydroW != null ? num(hydroW, 0) : null,
      status: statusStr,
      breached,
    };
  });
  if (state.regionFilterId != null) {
    damRows = damRows.filter((d) => d.region_id === state.regionFilterId);
  }
  const damsMeta = $("cities-dams-meta");
  if (damsMeta) damsMeta.textContent = damRows.length ? `${damRows.length} sluice dams` : "no river dams";
  renderDataTable(
    "tbl-cities-dams",
    "cities_dams",
    [
      { key: "region", label: "Region", render: (r) => `<strong>${esc(r.region)}</strong>` },
      {
        key: "owner",
        label: "Owner",
        render: (r) => `<span style="color:${esc(actorColor(r.owner_id))}">${esc(r.owner)}</span>`,
      },
      { key: "river", label: "River" },
      {
        key: "retention",
        label: "Downstream Cut",
        num: true,
        render: (r) =>
          r.retention != null
            ? `<span class="${r.retention >= 40 ? "c-warn" : "c-ok"}">-${fmtPct(r.retention, 0)}</span>${
                r.upstream_bonus != null ? ` <span class="c-dim">(+${fmtPct(r.upstream_bonus, 0)} up)</span>` : ""
              }`
            : `<span class="c-dim">—</span>`,
      },
      {
        key: "integrity",
        label: "Integrity / W",
        num: true,
        render: (r) =>
          r.integrity != null
            ? `<span class="${r.integrity < 40 ? "c-crit" : r.integrity < 75 ? "c-warn" : "c-ok"}">${fmtPct(r.integrity, 0)}</span>`
            : r.hydro_watts != null
            ? `${fmtInt(r.hydro_watts)}W`
            : `<span class="c-dim">—</span>`,
      },
      {
        key: "status",
        label: "Status",
        render: (r) =>
          r.breached
            ? `<span class="badge badge-crimson badge-pulse">BREACHED</span>`
            : r.status === "OPEN"
            ? `<span class="badge badge-amber">OPEN</span>`
            : `<span class="badge badge-cyan">${esc(r.status)}</span>`,
      },
    ],
    damRows,
    { emptyText: "No watershed sluice dams constructed yet." }
  );

  const TIER_LABELS = ["T0 Dirt Track", "T1 Cobble Road", "T2 Canal Barge", "T3 Steam Rail", "T4 Electric Freight"];
  const rawCorridors = Array.isArray(ov?.corridors)
    ? ov.corridors
    : Array.isArray(w?.corridors)
    ? w.corridors
    : [];
  let corrRows = rawCorridors.filter(Boolean).map((c, idx) => {
    const fromRid = parseNumId(c.from_region);
    const toRid = parseNumId(c.to_region);
    const rawTier = c.tier ?? c.transport_tier ?? 0;
    let tierNum = 0;
    if (typeof rawTier === "number" && Number.isFinite(rawTier)) {
      tierNum = Math.max(0, Math.min(4, Math.round(rawTier)));
    } else {
      const ts = String(rawTier || "").toLowerCase();
      if (ts.includes("electr")) tierNum = 4;
      else if (ts.includes("rail") || ts.includes("steam")) tierNum = 3;
      else if (ts.includes("canal") || ts.includes("barge")) tierNum = 2;
      else if (ts.includes("cobble") || ts.includes("stone")) tierNum = 1;
    }
    return {
      id: c.id ?? idx + 1,
      from_id: fromRid,
      to_id: toRid,
      route: `${c.from_region_name || resolveRegionName(fromRid)} ↔ ${c.to_region_name || resolveRegionName(toRid)}`,
      tier: tierNum,
      tier_label: TIER_LABELS[tierNum] || `T${tierNum}`,
      length: num(c.length ?? c.tiles?.length ?? c.points?.length, 0),
    };
  });
  if (state.regionFilterId != null) {
    corrRows = corrRows.filter((c) => c.from_id === state.regionFilterId || c.to_id === state.regionFilterId);
  }
  const corrMeta = $("cities-corridors-meta");
  if (corrMeta) {
    const maxTier = corrRows.reduce((m, r) => Math.max(m, r.tier), 0);
    corrMeta.textContent = corrRows.length ? `${corrRows.length} corridors · peak T${maxTier}` : "0 corridors";
  }
  renderDataTable(
    "tbl-cities-corridors",
    "cities_corridors",
    [
      { key: "route", label: "Corridor Link", render: (r) => `<strong>${esc(r.route)}</strong>` },
      {
        key: "tier",
        label: "Transport Tier",
        num: true,
        render: (r) => `<span class="badge badge-tier-${r.tier}">${esc(r.tier_label)}</span>`,
      },
      { key: "length", label: "Tiles", num: true, render: (r) => fmtInt(r.length) },
    ],
    corrRows,
    { defaultSort: { key: "tier", dir: "desc" }, emptyText: "No inter-city corridors blazed yet." }
  );
}

// ======================== TAB 4: TECH, GRIDS & ARCHIVES ========================

async function ensureSkillsFallback() {
  if (state.techOverview?.skills || state.world?.skills || state.skillsFallback.length) return;
  const res = await apiGetOptional("/v1/spectator/finder?category=skill&q=");
  if (res && Array.isArray(res.results)) {
    state.skillsFallback = res.results.map((it) => {
      const m = String(it.subtitle || "").match(/(\d+)\s*pract/i);
      const mLv = String(it.subtitle || "").match(/max\s*(?:lv|lvl|level)?\s*(\d+)/i);
      return {
        name: it.title || "Skill",
        origin: it.subtitle || "Basin Craft",
        practitioners: m ? Number(m[1]) : 0,
        max_level: mLv ? Number(mLv[1]) : null,
      };
    });
    if (state.activeTab === "tech") renderTechTab();
  }
}

function renderTechTab() {
  const tech = state.techOverview;
  const w = state.world;

  // 1. Tech Blueprints
  const bq = state.techBpSearch.trim().toLowerCase();
  let bps = (tech?.blueprints || []).map((bp) => {
    const knownBy = Array.isArray(bp.known_by_names)
      ? bp.known_by_names.join(", ")
      : Array.isArray(bp.known_by_actors)
      ? bp.known_by_actors.map((aid) => resolveActorName(aid)).join(", ")
      : bp.known_by || "—";
    return {
      id: bp.id,
      tick: num(bp.discovered_tick, 0),
      name: bp.name || bp.code || `BP #${bp.id}`,
      domain: bp.domain_label || bp.domain || "tech",
      origin_region_id: parseNumId(bp.origin_region_id),
      origin: bp.origin_region_name || resolveRegionName(bp.origin_region_id),
      inventor: bp.inventor_name || "Unknown",
      couplers: Array.isArray(bp.couplers) ? bp.couplers.join(", ") : "—",
      power_watts: num(bp.power_watts, 0),
      grid_watts: num(bp.grid_watts, 0),
      efficiency_pct: num(bp.efficiency_pct, 0),
      reliability_pct: num(bp.reliability_pct, 0),
      adopted: num(bp.adopted_workplaces, 0),
      known_by: knownBy,
    };
  });
  if (state.regionFilterId != null) bps = bps.filter((b) => b.origin_region_id === state.regionFilterId);
  if (bq) {
    bps = bps.filter(
      (b) =>
        b.name.toLowerCase().includes(bq) ||
        b.domain.toLowerCase().includes(bq) ||
        b.inventor.toLowerCase().includes(bq) ||
        b.origin.toLowerCase().includes(bq) ||
        b.couplers.toLowerCase().includes(bq)
    );
  }

  $("tech-bp-meta").textContent = `${bps.length} blueprints`;
  renderDataTable(
    "tbl-tech-blueprints",
    "tech_blueprints",
    [
      { key: "id", label: "ID", num: true },
      { key: "tick", label: "Tick", num: true, render: (r) => `T${r.tick}` },
      { key: "name", label: "Blueprint", render: (r) => `<strong class="c-cyan">${esc(r.name)}</strong>` },
      { key: "domain", label: "Domain", render: (r) => `<span class="badge badge-violet">${esc(r.domain)}</span>` },
      { key: "origin", label: "Origin" },
      { key: "inventor", label: "Inventor" },
      { key: "couplers", label: "Couplers", wrap: true },
      { key: "power_watts", label: "Power W", num: true, render: (r) => fmtInt(r.power_watts) },
      { key: "grid_watts", label: "Grid W", num: true, render: (r) => fmtInt(r.grid_watts) },
      { key: "efficiency_pct", label: "Eff%", num: true, render: (r) => fmtPct(r.efficiency_pct, 0) },
      { key: "reliability_pct", label: "Rel%", num: true, render: (r) => fmtPct(r.reliability_pct, 0) },
      { key: "adopted", label: "Adopted", num: true, render: (r) => fmtInt(r.adopted) },
      { key: "known_by", label: "Known By", wrap: true },
    ],
    bps,
    { defaultSort: { key: "tick", dir: "desc" }, emptyText: "No emergent tech blueprints invented yet." }
  );

  // 2. Power Grids
  let grids = (tech?.power_grids || []).map((g) => {
    const gen = num(g.generated_watts, 0);
    const loss = num(g.line_loss_watts, 0);
    const net = g.net_watts != null ? num(g.net_watts, 0) : Math.max(0, gen - loss);
    const cons = num(g.consumed_watts, 0);
    const ratioPct = g.power_ratio != null ? num(g.power_ratio, 1) * 100 : cons > 0 ? Math.min(100, (net / cons) * 100) : 100;
    const isBrownout = Boolean(g.brownout) || (cons > 0 && ratioPct < 99.9);
    return {
      region_id: parseNumId(g.region_id),
      region: g.region_name || resolveRegionName(g.region_id),
      conductor: g.conductor || g.conductor_code || "copper",
      gen_w: gen,
      loss_w: loss,
      net_w: net,
      consumed_w: cons,
      power_ratio: ratioPct,
      status: isBrownout ? "BROWNOUT" : "OK",
      isBrownout,
      linked_wps: num(g.powered_workplaces, 0),
      stalls: num(g.stalled_workplaces ?? g.brownout_stalls, isBrownout ? 1 : 0),
    };
  });
  if (state.regionFilterId != null) grids = grids.filter((g) => g.region_id === state.regionFilterId);

  $("tech-grids-meta").textContent = `${grids.length} grids`;
  renderDataTable(
    "tbl-tech-grids",
    "tech_grids",
    [
      { key: "region", label: "Region", render: (r) => `<strong>${esc(r.region)}</strong>` },
      { key: "conductor", label: "Conductor", render: (r) => `<span class="badge badge-amber">${esc(r.conductor)}</span>` },
      { key: "gen_w", label: "Gen W", num: true, render: (r) => fmtInt(r.gen_w) },
      { key: "loss_w", label: "Loss W", num: true, render: (r) => fmtInt(r.loss_w) },
      { key: "net_w", label: "Net W", num: true, render: (r) => `<strong class="c-ok">${fmtInt(r.net_w)}</strong>` },
      { key: "consumed_w", label: "Consumed W", num: true, render: (r) => fmtInt(r.consumed_w) },
      {
        key: "power_ratio",
        label: "Power Ratio%",
        num: true,
        render: (r) => `<span class="${r.power_ratio < 95 ? "c-crit" : "c-ok"}">${fmtPct(r.power_ratio, 1)}</span>`,
      },
      {
        key: "status",
        label: "Status",
        render: (r) => (r.isBrownout ? `<span class="badge badge-crimson">BROWNOUT</span>` : `<span class="badge badge-emerald">OK</span>`),
      },
      { key: "linked_wps", label: "Linked WPs", num: true, render: (r) => fmtInt(r.linked_wps) },
      { key: "stalls", label: "Stalls", num: true, render: (r) => fmtInt(r.stalls) },
    ],
    grids,
    {
      defaultSort: { key: "net_w", dir: "desc" },
      rowClass: (r) => (r.isBrownout ? "row-alert" : ""),
      emptyText: "No regional power grids constructed yet.",
    }
  );

  // 3. Skill Registry & Masters
  const rawSkills = tech?.skills_summary || tech?.skills || w?.skills || w?.skill_registry?.skills || state.skillsFallback || [];
  const skq = state.techSkillSearch.trim().toLowerCase();
  let skills = rawSkills.map((s) => ({
    skill: s.name || s.code || "Skill",
    origin: s.origin || s.origin_kind || (s.origin_blueprint_id ? `BP #${s.origin_blueprint_id}` : "Base Craft"),
    practitioners: num(s.practitioners ?? s.practitioner_count, 0),
    max_level: s.max_level != null ? num(s.max_level, 0) : null,
  }));
  if (skq) {
    skills = skills.filter((s) => s.skill.toLowerCase().includes(skq) || String(s.origin).toLowerCase().includes(skq));
  }
  $("tech-skills-meta").textContent = `${skills.length} skills`;
  renderDataTable(
    "tbl-tech-skills",
    "tech_skills",
    [
      { key: "skill", label: "Skill", render: (r) => `<strong>${esc(r.skill)}</strong>` },
      { key: "origin", label: "Origin", render: (r) => `<span class="c-muted">${esc(r.origin)}</span>` },
      { key: "practitioners", label: "Practitioners", num: true, render: (r) => fmtInt(r.practitioners) },
      { key: "max_level", label: "Max Level", num: true, render: (r) => (r.max_level != null ? fmtInt(r.max_level) : "—") },
    ],
    skills,
    { defaultSort: { key: "practitioners", dir: "desc" }, emptyText: "No skills registered." }
  );

  // 4. Archives & Codex-Chips
  let archives = (w?.archives || []).map((a) => {
    const entries = Array.isArray(a.entries) ? a.entries : [];
    const avgClarity = entries.length
      ? (entries.reduce((acc, e) => acc + num(e.clarity, 0), 0) / entries.length) * 100
      : 0;
    const kinds = [...new Set(entries.map((e) => String(e.kind || "note")))].join(", ") || "empty";
    return {
      archive_id: a.id,
      region_id: parseNumId(a.region_id),
      region: resolveRegionName(a.region_id),
      slots: `${entries.length}/${num(a.capacity_slots, 0)}`,
      entries: entries.length,
      clarity: avgClarity,
      kind: kinds,
    };
  });
  if (state.regionFilterId != null) archives = archives.filter((a) => a.region_id === state.regionFilterId);

  $("tech-archives-meta").textContent = `${archives.length} vaults`;
  renderDataTable(
    "tbl-tech-archives",
    "tech_archives",
    [
      { key: "archive_id", label: "Archive", render: (r) => `e${parseNumId(r.archive_id) ?? r.archive_id}` },
      { key: "region", label: "Region" },
      { key: "slots", label: "Slots", num: true, sortVal: (r) => r.entries },
      { key: "entries", label: "Entries", num: true },
      { key: "clarity", label: "Avg Clarity", num: true, render: (r) => fmtPct(r.clarity, 0) },
      { key: "kind", label: "Kinds", wrap: true },
    ],
    archives,
    { defaultSort: { key: "entries", dir: "desc" }, emptyText: "No archives or codex vaults found." }
  );
}

// ======================== TAB 5: WAR, BORDERS & POLITICS ========================

function renderBipolarBar(val, leftLbl, rightLbl) {
  const n = Math.max(-1, Math.min(1, num(val, 0)));
  const pct = Math.abs(n) * 50;
  const left = n >= 0 ? 50 : 50 - pct;
  const color = n >= 0 ? "#38bdf8" : "#f59e0b";
  return `
    <div class="bipolar" title="${esc(leftLbl)} (-1) ↔ ${esc(rightLbl)} (+1): ${n.toFixed(2)}">
      <div class="bipolar-track">
        <div class="bipolar-mid"></div>
        <div class="bipolar-fill" style="left:${left}%;width:${pct}%;background:${color}"></div>
      </div>
      <span>${n >= 0 ? "+" : ""}${n.toFixed(2)}</span>
    </div>`;
}

function renderWarTab() {
  const w = state.world;
  const ov = state.worldOverview;
  const conf = state.conflictOverview;

  // 1. Active Levies & Siege Progress
  const siegeByLevy = new Map();
  for (const sg of conf?.active_sieges || w?.active_sieges || []) {
    if (sg.levy_id != null) siegeByLevy.set(Number(sg.levy_id), sg);
  }
  const levies = (conf?.levies || ov?.levies || []).map((l) => {
    const sg = siegeByLevy.get(Number(l.id));
    const siegeTicks = num(sg?.ticks ?? l.siege_ticks, 0);
    const siegeReq = num(sg?.required_ticks ?? l.siege_required_ticks ?? l.siege_ticks_required, 0);
    const st = sg ? "Besieging" : String(l.status_label || l.status || "active");
    const isSiege = Boolean(sg) || st.toLowerCase().includes("siege") || siegeTicks > 0;
    return {
      id: l.id,
      name: l.name || `Levy #${l.id}`,
      owner_id: parseNumId(l.actor_id),
      owner: l.actor_name || resolveActorName(l.actor_id),
      status: st,
      isSiege,
      troops: num(l.member_count, 0),
      gear: l.gear_label || (l.gear_tier ? `T${l.gear_tier}` : "—"),
      rations: num(l.supply_rations, 0),
      morale: num(l.morale, 0),
      siege_target:
        sg?.region_name ||
        l.siege_target_name ||
        l.target_region_name ||
        resolveRegionName(sg?.region_id ?? l.siege_target_region_id ?? l.target_region_id),
      siege_ticks: siegeTicks,
      siege_req: siegeReq || (isSiege ? 12 : 0),
    };
  });

  $("war-levies-meta").textContent = `${levies.length} levies`;
  renderDataTable(
    "tbl-war-levies",
    "war_levies",
    [
      { key: "id", label: "ID", num: true },
      { key: "name", label: "Levy Name", render: (r) => `<strong>${esc(r.name)}</strong>` },
      {
        key: "owner",
        label: "Owner",
        render: (r) => `<span style="color:${esc(actorColor(r.owner_id))}">${esc(r.owner)}</span>`,
      },
      {
        key: "status",
        label: "Status",
        render: (r) =>
          r.isSiege
            ? `<span class="badge badge-crimson">⚔ ${esc(r.status.toUpperCase())}</span>`
            : `<span class="badge badge-amber">${esc(r.status)}</span>`,
      },
      { key: "troops", label: "Troops", num: true, render: (r) => fmtInt(r.troops) },
      { key: "gear", label: "Gear" },
      { key: "rations", label: "Rations", num: true, render: (r) => fmtInt(r.rations) },
      {
        key: "morale",
        label: "Morale",
        num: true,
        render: (r) => `<span class="${r.morale < 35 ? "c-crit" : r.morale < 65 ? "c-warn" : "c-ok"}">${fmtDec(r.morale, 0)}</span>`,
      },
      { key: "siege_target", label: "Target" },
      {
        key: "siege_ticks",
        label: "Siege Progress",
        render: (r) => {
          if (!r.isSiege && r.siege_ticks === 0) return `<span class="c-dim">—</span>`;
          const req = Math.max(1, r.siege_req || 12);
          const pct = Math.min(100, (r.siege_ticks / req) * 100);
          return `<div class="pbar"><div class="pbar-track"><div class="pbar-fill fill-crimson" style="width:${pct}%"></div></div><span>${r.siege_ticks}/${req}</span></div>`;
        },
      },
    ],
    levies,
    {
      defaultSort: { key: "troops", dir: "desc" },
      rowClass: (r) => (r.isSiege ? "row-alert" : ""),
      emptyText: "No citizen levies raised.",
    }
  );

  // 2. Border Disputes
  const disputes = (ov?.border_disputes || conf?.border_disputes || []).map((bd) => ({
    id: bd.id,
    actors: `${bd.actor_a_name || resolveActorName(bd.actor_a)} vs ${bd.actor_b_name || resolveActorName(bd.actor_b)}`,
    coords: `(${bd.x ?? 0}, ${bd.y ?? 0})`,
    overlap_tiles: num(bd.overlap_tiles, 0),
    tension_bonus: num(bd.tension_bonus, 0),
    opened_tick: num(bd.opened_tick, 0),
  }));
  $("war-disputes-meta").textContent = `${disputes.length} disputes`;
  renderDataTable(
    "tbl-war-disputes",
    "war_disputes",
    [
      { key: "id", label: "ID", num: true },
      { key: "actors", label: "Actors" },
      { key: "coords", label: "Coords" },
      { key: "overlap_tiles", label: "Overlap", num: true, render: (r) => fmtInt(r.overlap_tiles) },
      { key: "tension_bonus", label: "Tension+", num: true, render: (r) => `<span class="c-warn">+${fmtDec(r.tension_bonus, 2)}</span>` },
      { key: "opened_tick", label: "Opened", num: true, render: (r) => `T${r.opened_tick}` },
    ],
    disputes,
    { defaultSort: { key: "overlap_tiles", dir: "desc" }, emptyText: "No active border disputes." }
  );

  // 3. Water-Rights Grievances (explicit grievances or synthesized from region_river_metrics)
  let waterRows = [];
  const rawGriev =
    conf?.water_grievances ||
    w?.water_grievances ||
    conf?.water_rights_grievances ||
    w?.water_rights_grievances ||
    ov?.water_rights_grievances ||
    [];
  if (rawGriev.length) {
    waterRows = rawGriev.map((g) => ({
      river: g.river_name || `River #${g.river_id ?? 0}`,
      upstream: `${g.upstream_region_name || g.upstream_name || resolveRegionName(g.upstream_region_id)}${g.upstream_actor_name ? ` (${g.upstream_actor_name})` : ""}`,
      downstream: `${g.downstream_region_name || g.downstream_name || resolveRegionName(g.downstream_region_id)}${g.downstream_actor_name ? ` (${g.downstream_actor_name})` : ""}`,
      effluent: num(g.effluent, 0),
      water_flow: num(g.water_flow, 0),
    }));
  } else {
    const byRiver = new Map();
    for (const rm of ov?.region_river_metrics || []) {
      const k = rm.river_name || `River #${rm.river_id}`;
      if (!byRiver.has(k)) byRiver.set(k, []);
      byRiver.get(k).push(rm);
    }
    for (const [rname, list] of byRiver.entries()) {
      list.sort((a, b) => num(a.river_pos_pct, 0) - num(b.river_pos_pct, 0));
      for (let i = 0; i < list.length; i++) {
        const cur = list[i];
        const up = i > 0 ? list[i - 1] : null;
        waterRows.push({
          river: rname,
          upstream: up ? up.region_name : "Headwaters",
          downstream: cur.region_name || resolveRegionName(cur.region_id),
          effluent: num(cur.effluent, 0),
          water_flow: num(cur.water_flow, 0),
        });
      }
    }
  }
  $("war-water-meta").textContent = `${waterRows.length} river reaches`;
  renderDataTable(
    "tbl-war-water",
    "war_water",
    [
      { key: "river", label: "River" },
      { key: "upstream", label: "Upstream" },
      { key: "downstream", label: "Downstream" },
      {
        key: "effluent",
        label: "Effluent",
        num: true,
        render: (r) => `<span class="${r.effluent > 0.35 ? "c-crit" : r.effluent > 0.15 ? "c-warn" : "c-ok"}">${fmtDec(r.effluent, 3)}</span>`,
      },
      { key: "water_flow", label: "Flow", num: true, render: (r) => fmtDec(r.water_flow, 2) },
    ],
    waterRows,
    { defaultSort: { key: "effluent", dir: "desc" }, emptyText: "No river hydrology grievances recorded." }
  );

  // 4. 4-Axis Ideology Matrix
  let ideos = (conf?.ideologies || []).map((idg) => ({
    region_id: parseNumId(idg.region_id),
    region: idg.region_name || resolveRegionName(idg.region_id),
    ethos: idg.dominant_ethos || "Balanced",
    commons_vs_guild: num(idg.commons_vs_guild, 0),
    ecology_vs_industry: num(idg.ecology_vs_industry, 0),
    open_vs_secret: num(idg.open_vs_secret, 0),
    autonomy_vs_state: num(idg.autonomy_vs_state, 0),
    tension: num(idg.tension_score, 0),
    weariness: num(idg.war_weariness, 0),
  }));
  if (state.regionFilterId != null) ideos = ideos.filter((i) => i.region_id === state.regionFilterId);

  $("war-ideology-meta").textContent = `${ideos.length} regions`;
  renderDataTable(
    "tbl-war-ideologies",
    "war_ideologies",
    [
      { key: "region", label: "Region", render: (r) => `<strong>${esc(r.region)}</strong>` },
      { key: "ethos", label: "Dominant Ethos", render: (r) => `<span class="badge badge-violet">${esc(r.ethos)}</span>` },
      { key: "commons_vs_guild", label: "Commons ↔ Guild", render: (r) => renderBipolarBar(r.commons_vs_guild, "Commons", "Guild") },
      { key: "ecology_vs_industry", label: "Eco ↔ Ind", render: (r) => renderBipolarBar(r.ecology_vs_industry, "Ecology", "Industry") },
      { key: "open_vs_secret", label: "Open ↔ Secret", render: (r) => renderBipolarBar(r.open_vs_secret, "Open", "Secret") },
      { key: "autonomy_vs_state", label: "Auto ↔ State", render: (r) => renderBipolarBar(r.autonomy_vs_state, "Autonomy", "State") },
      {
        key: "tension",
        label: "Tension",
        num: true,
        render: (r) => `<span class="${r.tension > 0.6 ? "c-crit" : r.tension > 0.35 ? "c-warn" : "c-ok"}">${fmtDec(r.tension, 2)}</span>`,
      },
      { key: "weariness", label: "Weariness", num: true, render: (r) => fmtDec(r.weariness, 2) },
    ],
    ideos,
    { defaultSort: { key: "tension", dir: "desc" }, emptyText: "No regional ideology data yet." }
  );

  // 4b. Cliodynamics & Secular Cycles (Turchin SDT — graceful when absent on pre-restart servers)
  const clioRaw = Array.isArray(w?.cliodynamics) ? w.cliodynamics : [];
  const clioRows = clioRaw.map((c) => {
    const aid = parseNumId(c.actor_id);
    const phaseRaw = String(c.secular_phase || "expansion").toLowerCase();
    return {
      actor_id: aid,
      actor: c.actor_name || resolveActorName(c.actor_id),
      secular_phase: phaseRaw,
      secular_phase_label: phaseRaw.replace(/_/g, " ").toUpperCase(),
      psi: num(c.political_stress_index, 0),
      eor: num(c.elite_overproduction_ratio, 1),
      elite_aspirants: num(c.elite_aspirants, 0),
      elite_positions: num(c.elite_positions, 0),
      counter_elites: num(c.counter_elites, 0),
      real_wage_index: num(c.real_wage_index, 1),
      fiscal_stress: num(c.fiscal_stress, 0),
    };
  });
  const clioMetaEl = $("war-clio-meta");
  if (clioMetaEl) {
    const crisisCnt = clioRows.filter((r) => r.secular_phase.includes("crisis") || r.psi >= 65).length;
    clioMetaEl.textContent = clioRows.length
      ? `${clioRows.length} realms${crisisCnt ? ` · ${crisisCnt} crisis` : ""}`
      : "awaiting SDT cycle";
  }
  renderDataTable(
    "tbl-war-clio",
    "war_clio",
    [
      {
        key: "actor",
        label: "Actor",
        render: (r) => `<strong style="color:${esc(actorColor(r.actor_id))}">${esc(r.actor)}</strong>`,
      },
      {
        key: "secular_phase_label",
        label: "Secular Phase",
        render: (r) => {
          const ph = r.secular_phase;
          const cls =
            ph.includes("crisis") || ph.includes("collapse")
              ? "badge-crimson"
              : ph.includes("stagflation")
              ? "badge-amber"
              : ph.includes("depress")
              ? "badge-violet"
              : "badge-emerald";
          return `<span class="badge ${cls}">${esc(r.secular_phase_label)}</span>`;
        },
      },
      {
        key: "psi",
        label: "PSI (0-100)",
        num: true,
        render: (r) => {
          const pct = Math.max(0, Math.min(100, r.psi));
          const fill = r.psi >= 65 ? "fill-crimson" : r.psi >= 40 ? "fill-amber" : "fill-emerald";
          const txtCls = r.psi >= 65 ? "c-crit" : r.psi >= 40 ? "c-warn" : "c-ok";
          return `<div class="pbar"><div class="pbar-track"><div class="pbar-fill ${fill}" style="width:${pct}%"></div></div><span class="${txtCls}">${fmtDec(r.psi, 1)}</span></div>`;
        },
      },
      {
        key: "eor",
        label: "Elite Overproduction (EOR)",
        num: true,
        render: (r) => {
          const cls = r.eor >= 1.6 ? "c-crit" : r.eor >= 1.2 ? "c-warn" : "c-ok";
          return `<span class="${cls}">${fmtDec(r.eor, 2)}×</span><span class="clio-eor-sub">(${fmtInt(r.elite_aspirants)}/${fmtInt(r.elite_positions)})</span>`;
        },
      },
      {
        key: "counter_elites",
        label: "Counter-Elites",
        num: true,
        render: (r) => `<span class="${r.counter_elites >= 15 ? "c-crit" : r.counter_elites >= 6 ? "c-warn" : ""}">${fmtInt(r.counter_elites)}</span>`,
      },
      {
        key: "real_wage_index",
        label: "Real Wage Index",
        num: true,
        render: (r) => `<span class="${r.real_wage_index < 0.75 ? "c-crit" : r.real_wage_index < 0.95 ? "c-warn" : "c-ok"}">${fmtDec(r.real_wage_index, 2)}</span>`,
      },
      {
        key: "fiscal_stress",
        label: "Fiscal Stress",
        num: true,
        render: (r) => {
          const pct = r.fiscal_stress * 100;
          const cls = r.fiscal_stress >= 0.6 ? "c-crit" : r.fiscal_stress >= 0.3 ? "c-warn" : "c-ok";
          return `<span class="${cls}">${fmtPct(pct, 1)}</span>`;
        },
      },
    ],
    clioRows,
    {
      defaultSort: { key: "psi", dir: "desc" },
      rowClass: (r) => (r.psi >= 65 || r.secular_phase.includes("crisis") ? "row-alert" : ""),
      emptyText: "No cliodynamics telemetry recorded yet.",
    }
  );

  // 4c. Phase 4: Mutable Civic Edicts & Semantic Drift (graceful when absent)
  const rawEdicts = Array.isArray(w?.civic_edicts)
    ? w.civic_edicts
    : Array.isArray(conf?.civic_edicts)
    ? conf.civic_edicts
    : [];
  let edictRows = rawEdicts.filter(Boolean).map((e, idx) => {
    const rid = parseNumId(e.region_id);
    const rawClarity = e.clarity_pct != null ? num(e.clarity_pct, 100) : num(e.clarity, 1);
    const clarityPct = e.clarity_pct != null ? rawClarity : rawClarity <= 1.01 ? rawClarity * 100 : rawClarity;
    const driftNote = String(e.drift_note || e.drifted_effect || e.drift_reason || "").trim();
    const drifted = Boolean(e.drifted === true || e.is_drifted === true || driftNote.length > 0);
    return {
      id: e.id ?? idx + 1,
      name: e.name || e.title || `Edict #${e.id ?? idx + 1}`,
      region_id: rid,
      region: e.region_name || resolveRegionName(e.region_id),
      kind: String(e.kind || e.edict_kind || "civic").replace(/_/g, " "),
      clarity: clarityPct,
      drifted,
      drift_note: driftNote,
    };
  });
  if (state.regionFilterId != null) {
    edictRows = edictRows.filter((e) => e.region_id === state.regionFilterId);
  }
  const edictsMeta = $("war-edicts-meta");
  if (edictsMeta) {
    const driftedCnt = edictRows.filter((r) => r.drifted).length;
    edictsMeta.textContent = edictRows.length
      ? `${edictRows.length} edicts${driftedCnt ? ` · ⚠ ${driftedCnt} drifted` : ""}`
      : "no active edicts";
  }
  renderDataTable(
    "tbl-war-edicts",
    "war_edicts",
    [
      { key: "name", label: "Name", render: (r) => `<strong>${esc(r.name)}</strong>` },
      { key: "region", label: "Region" },
      { key: "kind", label: "Kind", render: (r) => `<span class="badge badge-muted">${esc(r.kind)}</span>` },
      {
        key: "clarity",
        label: "Clarity %",
        num: true,
        render: (r) => {
          const cls = r.clarity < 45 ? "c-crit" : r.clarity < 75 ? "c-warn" : "c-ok";
          return `<span class="${cls}">${fmtPct(r.clarity, 0)}</span>`;
        },
      },
      {
        key: "drifted",
        label: "Drift Status",
        wrap: true,
        sortVal: (r) => (r.drifted ? 1 : 0),
        render: (r) =>
          r.drifted
            ? `<span class="badge badge-crimson badge-pulse">DRIFTED</span>${
                r.drift_note ? `<span class="edict-drift-note">${esc(r.drift_note)}</span>` : ""
              }`
            : `<span class="badge badge-emerald">CLEAR</span>`,
      },
    ],
    edictRows,
    {
      defaultSort: { key: "drifted", dir: "desc" },
      rowClass: (r) => (r.drifted ? "row-alert" : ""),
      emptyText: "No mutable civic edicts enacted yet.",
    }
  );

  // 4d. Phase 4: Domestic Institutional Petitions (graceful when absent)
  const rawPetitions = Array.isArray(w?.domestic_petitions)
    ? w.domestic_petitions
    : Array.isArray(conf?.domestic_petitions)
    ? conf.domestic_petitions
    : [];
  let petRows = rawPetitions.filter(Boolean).map((p, idx) => {
    const rid = parseNumId(p.region_id);
    const roleRaw = String(p.faction_role || p.role || p.petitioner_role || "guildmaster")
      .toLowerCase()
      .replace(/[\s-]+/g, "_");
    return {
      id: p.id ?? idx + 1,
      role: roleRaw,
      role_label: roleRaw.replace(/_/g, " ").toUpperCase(),
      author: p.author_name || p.author || p.petitioner_name || "Petitioner",
      region_id: rid,
      town: p.region_name || p.town_name || resolveRegionName(p.region_id),
      title: p.title || p.subject || "Institutional Petition",
      demand_kind: String(p.demand_kind || p.kind || "reform").replace(/_/g, " "),
      body: p.body || p.text || p.summary || "—",
      acknowledged: Boolean(p.acknowledged),
      sovereign_response: p.sovereign_response || "",
      response_tick: p.response_tick || 0,
    };
  });
  if (state.regionFilterId != null) {
    petRows = petRows.filter((p) => p.region_id === state.regionFilterId);
  }
  const petMeta = $("war-petitions-meta");
  if (petMeta) {
    petMeta.textContent = petRows.length ? `${petRows.length} petitions` : "no active petitions";
  }
  renderDataTable(
    "tbl-war-petitions",
    "war_petitions",
    [
      {
        key: "role",
        label: "Role",
        render: (r) => {
          const roleCls =
            r.role === "counter_elite"
              ? "badge-role-counter_elite"
              : r.role === "frontier_governor"
              ? "badge-role-frontier_governor"
              : "badge-role-guildmaster";
          return `<span class="badge ${roleCls}">${esc(r.role_label)}</span>`;
        },
      },
      { key: "author", label: "Author", render: (r) => `<strong>${esc(r.author)}</strong>` },
      { key: "town", label: "Town" },
      { key: "title", label: "Title", render: (r) => `<strong>${esc(r.title)}</strong>` },
      {
        key: "demand_kind",
        label: "Demand Kind",
        render: (r) => `<span class="badge badge-violet">${esc(r.demand_kind)}</span>`,
      },
      {
        key: "body",
        label: "Body & Crown Reply",
        wrap: true,
        render: (r) => {
          const base = esc(r.body);
          if (r.sovereign_response) {
            return `${base}<div class="mono" style="margin-top:4px;font-size:11px;color:#34d399"><span class="badge badge-ok" style="margin-right:4px">CROWN T${esc(r.response_tick)}</span>${esc(r.sovereign_response)}</div>`;
          }
          return base;
        },
      },
    ],
    petRows,
    { emptyText: "No domestic institutional petitions submitted yet." }
  );

  // 5. Skirmishes Table (fixing casualties_attacker + casualties_defender!)
  const skirmishes = (conf?.skirmishes || []).map((sk) => ({
    id: sk.id,
    tick: num(sk.tick, 0),
    coords: `(${sk.x ?? 0}, ${sk.y ?? 0})`,
    terrain: sk.terrain_note || "chokepoint",
    attacker: sk.attacker_name || resolveActorName(sk.attacker_actor_id),
    defender: sk.defender_name || resolveActorName(sk.defender_actor_id),
    winner: sk.winner_name || resolveActorName(sk.winner_actor_id),
    casualties_attacker: num(sk.casualties_attacker, 0),
    casualties_defender: num(sk.casualties_defender, 0),
    casualties_total: num(sk.casualties_attacker, 0) + num(sk.casualties_defender, 0),
    summary: sk.summary || "—",
  }));
  $("war-skirmishes-meta").textContent = `${skirmishes.length} skirmishes`;
  renderDataTable(
    "tbl-war-skirmishes",
    "war_skirmishes",
    [
      { key: "tick", label: "Tick", num: true, render: (r) => `T${r.tick}` },
      { key: "coords", label: "Coords" },
      { key: "terrain", label: "Terrain" },
      { key: "attacker", label: "Attacker" },
      { key: "defender", label: "Defender" },
      { key: "winner", label: "Winner", render: (r) => `<span class="badge badge-emerald">${esc(r.winner)}</span>` },
      { key: "casualties_attacker", label: "Atk Cas.", num: true, render: (r) => `<span class="c-crit">${fmtInt(r.casualties_attacker)}</span>` },
      { key: "casualties_defender", label: "Def Cas.", num: true, render: (r) => `<span class="c-warn">${fmtInt(r.casualties_defender)}</span>` },
      { key: "casualties_total", label: "Total Cas.", num: true, render: (r) => `<strong>${fmtInt(r.casualties_total)}</strong>` },
      { key: "summary", label: "Summary", wrap: true },
    ],
    skirmishes,
    { defaultSort: { key: "tick", dir: "desc" }, emptyText: "No skirmishes fought yet." }
  );

  // 6. Sects, Pathogens, Coups & Couriers
  const sects = Array.isArray(w?.sects) ? w.sects : [];
  const pathogens = Array.isArray(w?.pathogen_strains) ? w.pathogen_strains : [];
  $("war-sects-meta").textContent = `${sects.length} sects · ${pathogens.length} strains`;
  renderDataTable(
    "tbl-war-sects",
    "war_sects",
    [
      { key: "name", label: "Sect", render: (r) => `<strong>${esc(r.name || r.id)}</strong>` },
      { key: "parent_creed", label: "Origin Creed", render: (r) => esc(r.parent_creed || r.origin_creed || "—") },
      {
        key: "tenets",
        label: "Tenets",
        wrap: true,
        render: (r) => (Array.isArray(r.tenets) ? r.tenets.join(", ") : "—"),
      },
      { key: "founded_tick", label: "Founded", num: true, render: (r) => (r.founded_tick != null ? `T${r.founded_tick}` : "—") },
    ],
    sects,
    { emptyText: "No schismatic sects founded." }
  );

  renderDataTable(
    "tbl-war-pathogens",
    "war_pathogens",
    [
      { key: "name", label: "Strain", render: (r) => `<strong class="c-crit">${esc(r.name || `#${r.id}`)}</strong>` },
      { key: "active_cases", label: "Cases", num: true, render: (r) => fmtInt(r.active_cases ?? r.cases ?? 0) },
      { key: "virulence", label: "Virulence", num: true, render: (r) => fmtDec(r.virulence, 2) },
      { key: "mortality", label: "Mortality", num: true, render: (r) => fmtDec(r.mortality, 2) },
      {
        key: "active",
        label: "Status",
        render: (r) =>
          num(r.active_cases ?? r.cases, 0) > 0
            ? `<span class="badge badge-crimson">ACTIVE</span>`
            : `<span class="badge badge-muted">DORMANT</span>`,
      },
    ],
    pathogens,
    { emptyText: "No pathogen strains active." }
  );

  const officials = (w?.characters || []).map((c) => ({
    name: c.name || `Char #${c.id}`,
    office: String(c.office || "Official"),
    region: resolveRegionName(c.location_region_id),
    loyalty: num(c.loyalty, 0),
    ambition: num(c.ambition, 0),
    plotting_coup: Boolean(c.plotting_coup),
    stash: num(c.secret_food_stash, 0),
  }));
  const couriers = (w?.couriers || state.couriersAll || []).map((c) => {
    const p = c.payload || {};
    return {
      id: c.id,
      route: `${resolveActorName(p.claimed_sender)} → ${resolveActorName(p.intended_recipient)}`,
      subject: p.subject || "Sealed Dispatch",
      seal: String(p.seal_integrity || "Intact"),
      tampered: Boolean(p.tampered),
      tick: p.dispatched_tick ?? null,
    };
  });
  $("war-coups-meta").textContent = `${officials.filter((o) => o.plotting_coup).length} coup plots · ${couriers.length} couriers`;
  renderDataTable(
    "tbl-war-coups",
    "war_coups",
    [
      { key: "name", label: "Official" },
      { key: "office", label: "Office" },
      { key: "region", label: "Region" },
      { key: "loyalty", label: "Loyalty", num: true, render: (r) => fmtDec(r.loyalty, 2) },
      { key: "ambition", label: "Ambition", num: true, render: (r) => fmtDec(r.ambition, 2) },
      {
        key: "plotting_coup",
        label: "Coup",
        render: (r) => (r.plotting_coup ? `<span class="badge badge-crimson">PLOTTING</span>` : `<span class="c-dim">—</span>`),
      },
    ],
    officials,
    { defaultSort: { key: "loyalty", dir: "asc" }, rowClass: (r) => (r.plotting_coup ? "row-alert" : ""), emptyText: "No officials tracked." }
  );

  renderDataTable(
    "tbl-war-couriers",
    "war_couriers",
    [
      { key: "id", label: "ID", render: (r) => `e${parseNumId(r.id) ?? r.id}` },
      { key: "route", label: "Claimed → Recipient" },
      { key: "subject", label: "Subject", wrap: true },
      {
        key: "tampered",
        label: "Seal",
        render: (r) =>
          r.tampered
            ? `<span class="badge badge-crimson">FORGED (${esc(r.seal)})</span>`
            : `<span class="badge badge-emerald">${esc(r.seal)}</span>`,
      },
      { key: "tick", label: "Sent", num: true, render: (r) => (r.tick != null ? `T${r.tick}` : "—") },
    ],
    couriers,
    { rowClass: (r) => (r.tampered ? "row-alert" : ""), emptyText: "No active couriers in flight." }
  );
}

// ======================== TAB 6: AI MINDS & SILTLANG ========================

function renderAiTab() {
  const w = state.world;
  const actors = Array.isArray(w?.actors) ? w.actors : [];
  const thoughts = Array.isArray(state.thoughts) ? state.thoughts : [];

  const latestThoughtByActor = new Map();
  for (const th of thoughts) {
    const aid = parseNumId(th.actor_id);
    if (aid == null) continue;
    const prev = latestThoughtByActor.get(aid);
    if (!prev || num(th.tick, 0) >= num(prev.tick, 0)) {
      latestThoughtByActor.set(aid, th);
    }
  }

  // 1. Sovereign / Exile Agent Telemetry Cards
  const cardsEl = $("ai-agent-cards");
  $("ai-agents-meta").textContent = `${actors.length} actors`;
  state.exportTables.ai_agents = {
    headers: ["Actor", "Kind", "Model", "State", "Errors", "Decrees", "Policies", "FSMs", "Detail", "Latest Thought"],
    rows: actors.map((a) => {
      const aid = parseNumId(a.id);
      const act = a.activity || {};
      const decUsed = a.decrees_used ?? a.orders_used_this_tick ?? null;
      const decCap = a.decrees_cap ?? a.bureaucratic_capacity ?? "";
      const latestTh = latestThoughtByActor.get(aid);
      return [
        a.name || `Actor e${aid}`,
        a.actor_kind || "sovereign",
        act.model || "",
        act.state || "idle",
        num(act.error_count, 0),
        decUsed != null ? `${decUsed}/${decCap}` : decCap,
        (a.policies || []).length,
        (a.fsms || []).length,
        act.detail || "",
        latestTh?.text || latestTh?.content || latestTh?.thought || "",
      ];
    }),
  };
  if (cardsEl) {
    if (!actors.length) {
      cardsEl.innerHTML = `<div class="empty-hint">No actors in world snapshot.</div>`;
    } else {
      cardsEl.innerHTML = actors
        .map((a) => {
          const aid = parseNumId(a.id);
          const act = a.activity || {};
          const rawActDetail = String(act.detail || "");
          const mindSep = rawActDetail.indexOf("\n<<MIND>>");
          let actSummary = mindSep !== -1 ? rawActDetail.slice(0, mindSep).trim() : rawActDetail;
          let liveReasoning = String(act.reasoning || "");
          if (!liveReasoning && mindSep !== -1) {
            try {
              const m = JSON.parse(rawActDetail.slice(mindSep + 9));
              if (m && m.r) liveReasoning = String(m.r);
            } catch {}
          }
          const st = String(act.state || "idle").toLowerCase();
          const cardCls =
            st === "error" || st === "offline"
              ? "st-err"
              : String(a.actor_kind || "").toLowerCase() === "exile"
              ? "st-exile"
              : st === "idle"
              ? "st-idle"
              : "";
          const badgeCls =
            st === "error" || st === "offline"
              ? "badge-crimson"
              : st === "thinking" || st === "acting" || st === "running"
              ? "badge-emerald"
              : "badge-cyan";
          const col = actorColor(aid, a.currency?.code);
          const decUsed = a.decrees_used ?? a.orders_used_this_tick ?? null;
          const decCap = a.decrees_cap ?? a.bureaucratic_capacity ?? "—";
          const decTxt = decUsed != null ? `${decUsed}/${decCap}` : `cap ${decCap}`;
          const polCnt = (a.policies || []).length;
          const fsmCnt = (a.fsms || []).length;
          const outcomes = Array.isArray(a.recent_order_outcomes) ? a.recent_order_outcomes.slice(-5).reverse() : [];
          const latestTh = latestThoughtByActor.get(aid);
          const thoughtTxt = latestTh?.text || latestTh?.content || latestTh?.thought || "";

          return `
            <div class="agent-card ${cardCls}" style="border-top-color:${esc(col)}">
              <div class="agent-card-head">
                <span class="agent-name" style="color:${esc(col)}">${esc(a.name || `Actor e${aid}`)}</span>
                <span class="badge ${badgeCls}">${esc(st.toUpperCase())}</span>
              </div>
              <div class="agent-meta-row">
                <span class="badge badge-muted">${esc(act.model || "no-model")}</span>
                <span>err: <strong class="${num(act.error_count, 0) > 0 ? "c-crit" : "c-ok"}">${fmtInt(act.error_count ?? 0)}</strong></span>
                <span>decrees: <strong>${esc(decTxt)}</strong></span>
                <span>pol/fsm: <strong>${polCnt}/${fsmCnt}</strong></span>
              </div>
              ${actSummary ? `<div class="c-muted" style="font-size:10.5px">${esc(actSummary)}</div>` : ""}
              ${
                liveReasoning
                  ? `<div class="agent-thought" style="border-left-color:#38bdf8"><span class="c-cyan">LIVE</span> ${esc(liveReasoning.slice(-260))}</div>`
                  : thoughtTxt
                  ? `<div class="agent-thought"><span class="c-cyan">T${latestTh?.tick ?? "?"}</span> ${esc(thoughtTxt)}</div>`
                  : `<div class="c-dim" style="font-size:10.5px">No recent thought recorded.</div>`
              }
              ${
                outcomes.length
                  ? `<div class="agent-outcomes">${outcomes
                      .map((o) => {
                        const ok = o.accepted === true || o.ok === true || String(o.status || "").toLowerCase() === "accepted";
                        return `<div class="outcome-row"><span class="badge ${ok ? "badge-emerald" : "badge-crimson"}">${ok ? "OK" : "REJ"}</span><span>${esc(o.order_kind || o.kind || o.verb || "order")}</span><span class="c-muted">${esc(o.reason || o.detail || "")}</span></div>`;
                      })
                      .join("")}</div>`
                  : ""
              }
            </div>`;
        })
        .join("");
    }
  }

  // 2. Live Thought Stream
  syncSelectOptions(
    "ai-thought-actor",
    actors.map((a) => ({ value: String(parseNumId(a.id)), label: a.name || `e${a.id}` })),
    "All Actors",
    state.thoughtActor
  );
  const thEl = $("ai-thought-stream");
  if (thEl) {
    const tq = state.thoughtSearch.trim().toLowerCase();
    const filteredTh = thoughts
      .slice()
      .sort((a, b) => num(b.tick, 0) - num(a.tick, 0))
      .filter((t) => {
        if (state.thoughtActor && String(parseNumId(t.actor_id)) !== state.thoughtActor) return false;
        const body = String(t.text || t.content || t.thought || "");
        if (tq && !body.toLowerCase().includes(tq) && !resolveActorName(t.actor_id).toLowerCase().includes(tq)) return false;
        return true;
      });
    if (!filteredTh.length) {
      thEl.innerHTML = `<div class="empty-hint">No matching thoughts in stream.</div>`;
    } else {
      thEl.innerHTML = filteredTh
        .slice(0, 60)
        .map((t) => {
          const aid = parseNumId(t.actor_id);
          const col = actorColor(aid);
          const body = t.text || t.content || t.thought || "";
          return `
            <div class="thought-item" style="border-left-color:${esc(col)}">
              <div class="thought-head">
                <strong style="color:${esc(col)}">${esc(resolveActorName(aid, t.actor_name))}</strong>
                <span class="c-muted">T${t.tick ?? "—"}</span>
              </div>
              <div class="thought-body">${esc(body)}</div>
            </div>`;
        })
        .join("");
    }
  }

  // 3. Policy & FSM Inspector + Epistemic Traces
  const polEl = $("ai-policy-inspector");
  const traces = Array.isArray(w?.policy_traces) ? w.policy_traces : [];
  let totalPol = 0;
  let totalFsm = 0;
  for (const a of actors) {
    totalPol += (a.policies || []).length;
    totalFsm += (a.fsms || []).length;
  }
  $("ai-policy-meta").textContent = `${totalPol} policies · ${totalFsm} FSMs · ${traces.length} traces`;
  if (polEl) {
    const blocks = [];
    for (const tr of traces.slice(0, 25)) {
      const text = `${tr.outcome || ""} ${tr.detail || ""}`.toLowerCase();
      const isLie = text.includes("lie") || text.includes("forged") || text.includes("blinded") || text.includes("deceiv") || text.includes("false");
      blocks.push(`
        <div class="trace-card ${isLie ? "trace-lie" : ""}">
          <div style="display:flex;justify-content:space-between;gap:6px;flex-wrap:wrap">
            <span><strong>${esc(tr.actor_name || resolveActorName(tr.actor_id))}</strong> · <span class="c-cyan">${esc(tr.rule_name || "rule")}</span> ${tr.is_fsm ? `<span class="badge badge-violet">FSM</span>` : ""}</span>
            <span>${isLie ? `<span class="badge badge-crimson">BLINDED BY LIE!</span> ` : ""}<span class="c-muted">T${tr.tick ?? "—"}</span></span>
          </div>
          <div class="c-muted" style="margin-top:3px">${esc(tr.entity_name || "")} ${tr.from_state ? `(${esc(tr.from_state)}→${esc(tr.to_state)}) ` : ""}· <strong>${esc(tr.outcome || "")}</strong> ${esc(tr.detail || "")}</div>
        </div>`);
    }
    for (const a of actors) {
      for (const f of a.fsms || []) {
        const statesTxt = (f.entity_states || []).map((es) => `${es.entity_name}:${es.state}`).join(", ");
        blocks.push(`
          <div class="trace-card">
            <div style="display:flex;justify-content:space-between">
              <span><span class="badge badge-violet">FSM</span> <strong>${esc(f.name)}</strong> (${esc(a.name)})</span>
              <span class="c-muted">fired ×${fmtInt(f.trigger_count ?? 0)}</span>
            </div>
            ${statesTxt ? `<div class="c-cyan" style="margin-top:2px">${esc(statesTxt)}</div>` : ""}
            ${f.source ? `<pre class="policy-code">${esc(f.source)}</pre>` : ""}
          </div>`);
      }
      for (const p of a.policies || []) {
        blocks.push(`
          <div class="trace-card">
            <div style="display:flex;justify-content:space-between">
              <span><span class="badge badge-cyan">POLICY</span> <strong>${esc(p.name)}</strong> (${esc(a.name)})</span>
              <span class="c-muted">prio ${p.priority ?? 0} · cd ${p.cooldown ?? 0}</span>
            </div>
            ${p.source ? `<pre class="policy-code">${esc(p.source)}</pre>` : ""}
          </div>`);
      }
    }
    polEl.innerHTML = blocks.length ? blocks.join("") : `<div class="empty-hint">No policies, FSMs, or traces active.</div>`;
  }

  // 3b. Rival Theory-of-Mind Dossiers & Diplomatic Promises (Phase 3 — graceful when absent)
  const dossiersRaw = Array.isArray(w?.rival_dossiers) ? w.rival_dossiers : [];
  const promisesRaw = Array.isArray(w?.diplomatic_promises) ? w.diplomatic_promises : [];
  const tomRows = dossiersRaw.map((d) => {
    const ownerId = parseNumId(d.owner_actor);
    const rivalId = parseNumId(d.rival_actor);
    const needs = Array.isArray(d.inferred_needs) ? d.inferred_needs : [];
    const kept = num(d.promises_kept, 0);
    const broken = num(d.promises_broken, 0);
    return {
      owner_id: ownerId,
      owner: resolveActorName(d.owner_actor, d.owner_name),
      rival_id: rivalId,
      rival: resolveActorName(d.rival_actor, d.rival_name),
      trust_score: num(d.trust_score, 0),
      kept,
      broken,
      kept_broken_sort: kept - broken * 2,
      suspected_lies: num(d.suspected_lies, 0),
      inferred_needs: needs,
      inferred_needs_csv: needs.join(", "),
      strategic_hypothesis: d.strategic_hypothesis || "—",
    };
  });
  const promiseRows = promisesRaw.map((p) => {
    const promisorId = parseNumId(p.promisor);
    const promiseeId = parseNumId(p.promisee);
    const stRaw = String(p.status || "open").toLowerCase();
    return {
      id: p.id,
      promisor_id: promisorId,
      promisee_id: promiseeId,
      route: `${resolveActorName(p.promisor, p.promisor_name)} → ${resolveActorName(p.promisee, p.promisee_name)}`,
      summary: p.summary || "—",
      due_tick: p.due_tick != null ? num(p.due_tick, 0) : null,
      status: stRaw,
    };
  });
  const tomMetaEl = $("ai-tom-meta");
  if (tomMetaEl) {
    tomMetaEl.textContent = `${tomRows.length} dossiers · ${promiseRows.length} promises`;
  }
  renderDataTable(
    "tbl-ai-tom",
    "ai_tom",
    [
      {
        key: "owner",
        label: "Owner",
        render: (r) => `<strong style="color:${esc(actorColor(r.owner_id))}">${esc(r.owner)}</strong>`,
      },
      {
        key: "rival",
        label: "Rival",
        render: (r) => `<span style="color:${esc(actorColor(r.rival_id))}">${esc(r.rival)}</span>`,
      },
      {
        key: "trust_score",
        label: "Trust Score",
        num: true,
        render: (r) => {
          const sign = r.trust_score >= 0 ? "+" : "";
          const cls = r.trust_score >= 0.25 ? "badge-emerald" : r.trust_score <= -0.25 ? "badge-crimson" : "badge-amber";
          return `<span class="badge ${cls}">${sign}${fmtDec(r.trust_score, 2)}</span>`;
        },
      },
      {
        key: "kept_broken_sort",
        label: "Kept / Broken",
        num: true,
        csvVal: (r) => `${r.kept}/${r.broken}`,
        render: (r) => `<span class="c-ok">${fmtInt(r.kept)}</span> <span class="c-dim">/</span> <span class="${r.broken > 0 ? "c-crit" : "c-muted"}">${fmtInt(r.broken)}</span>`,
      },
      {
        key: "suspected_lies",
        label: "Suspected Lies",
        num: true,
        render: (r) =>
          r.suspected_lies > 0
            ? `<span class="badge badge-crimson">${fmtInt(r.suspected_lies)}</span>`
            : `<span class="c-dim">0</span>`,
      },
      {
        key: "inferred_needs_csv",
        label: "Inferred Needs",
        render: (r) =>
          r.inferred_needs.length
            ? `<div class="need-chips-row">${r.inferred_needs.map((n) => `<span class="need-chip">${esc(n)}</span>`).join("")}</div>`
            : `<span class="c-dim">—</span>`,
      },
      {
        key: "strategic_hypothesis",
        label: "Strategic Hypothesis",
        wrap: true,
      },
    ],
    tomRows,
    {
      defaultSort: { key: "trust_score", dir: "desc" },
      rowClass: (r) => (r.suspected_lies > 0 || r.trust_score <= -0.4 ? "row-alert" : ""),
      emptyText: "No rival theory-of-mind dossiers recorded yet.",
    }
  );

  renderDataTable(
    "tbl-ai-promises",
    "ai_promises",
    [
      { key: "id", label: "ID", num: true },
      { key: "route", label: "Promisor → Promisee" },
      { key: "summary", label: "Promise Summary", wrap: true },
      { key: "due_tick", label: "Due Tick", num: true, render: (r) => (r.due_tick != null ? `T${r.due_tick}` : "—") },
      {
        key: "status",
        label: "Status",
        render: (r) => {
          const st = r.status;
          const cls =
            st === "kept" || st === "fulfilled"
              ? "badge-emerald"
              : st === "broken" || st === "breached" || st === "defaulted"
              ? "badge-crimson"
              : "badge-cyan";
          return `<span class="badge ${cls}">${esc(st.toUpperCase())}</span>`;
        },
      },
    ],
    promiseRows,
    {
      defaultSort: { key: "due_tick", dir: "asc" },
      rowClass: (r) => (r.status === "broken" || r.status === "breached" ? "row-alert" : ""),
      emptyText: "No diplomatic promises recorded yet.",
    }
  );

  // 4. SiltLang Program Library Analytics
  renderSiltLangSection();
}

function renderSiltLangSection() {
  const analyticsEl = $("sl-analytics");
  const progsEl = $("sl-programs");
  if (!analyticsEl || !progsEl) return;

  const data = state.siltlangData;
  if (!data) {
    analyticsEl.innerHTML = `<div class="empty-hint">${state.slFilter.loading ? "Loading SiltLang library…" : state.slFilter.error ? `Error: ${esc(state.slFilter.error)}` : "Awaiting SiltLang library telemetry…"}</div>`;
    progsEl.innerHTML = "";
    return;
  }

  const total = num(data.total_programs, 0);
  const errs = num(data.error_programs, 0);
  const ok = Math.max(0, total - errs);
  const errPct = total > 0 ? (errs / total) * 100 : 0;
  const byModel = Array.isArray(data.by_model) ? data.by_model : [];
  const topVerbs = Array.isArray(data.top_verbs) ? data.top_verbs : [];
  const topErrors = Array.isArray(data.top_errors) ? data.top_errors : [];

  syncSelectOptions(
    "sl-model-filter",
    byModel.map((m) => ({ value: m.model || "unknown", label: `${m.model || "unknown"} (${m.total ?? 0})` })),
    "All Models",
    state.slFilter.model
  );

  const modelRows = byModel
    .map((m) => {
      const mt = num(m.total, 0);
      const me = num(m.err_programs, 0);
      const rate = mt > 0 ? (me / mt) * 100 : 0;
      return `<tr>
        <td><strong>${esc(m.model || "unknown")}</strong></td>
        <td class="num">${fmtInt(mt)}</td>
        <td class="num c-ok">${fmtInt(m.ok_programs ?? 0)}</td>
        <td class="num ${me > 0 ? "c-crit" : "c-dim"}">${fmtInt(me)}</td>
        <td class="num ${rate > 25 ? "c-crit" : rate > 10 ? "c-warn" : "c-ok"}">${fmtPct(rate, 1)}</td>
        <td class="num">${fmtInt(m.fsm_count ?? 0)}</td>
        <td class="num">${fmtInt(m.policy_count ?? 0)}</td>
      </tr>`;
    })
    .join("");

  analyticsEl.innerHTML = `
    <div class="sl-kpi-row">
      <div class="sl-kpi"><div class="sl-kpi-lbl">TOTAL PROGS</div><div class="sl-kpi-val">${fmtInt(total)}</div></div>
      <div class="sl-kpi"><div class="sl-kpi-lbl">OK</div><div class="sl-kpi-val c-ok">${fmtInt(ok)}</div></div>
      <div class="sl-kpi"><div class="sl-kpi-lbl">ERRORS</div><div class="sl-kpi-val ${errs > 0 ? "c-crit" : "c-ok"}">${fmtInt(errs)}</div></div>
      <div class="sl-kpi"><div class="sl-kpi-lbl">ERROR RATE</div><div class="sl-kpi-val ${errPct > 20 ? "c-crit" : errPct > 8 ? "c-warn" : "c-ok"}">${fmtPct(errPct, 1)}</div></div>
    </div>
    <div class="two-col-grid">
      <div class="table-wrap" style="max-height:200px">
        <table class="gtable">
          <thead><tr><th>Model</th><th class="num">Total</th><th class="num">OK</th><th class="num">Err</th><th class="num">Err%</th><th class="num">FSM</th><th class="num">Pol</th></tr></thead>
          <tbody>${modelRows || `<tr><td colspan="7" class="c-dim">No model telemetry.</td></tr>`}</tbody>
        </table>
      </div>
      <div>
        <div class="gm-sec-title" style="margin-bottom:4px">TOP VERBS</div>
        <div class="sl-chips-wrap">${
          topVerbs.slice(0, 14).map((v) => `<span class="badge badge-cyan">! ${esc(v.label)} ×${fmtInt(v.count)}</span>`).join("") || `<span class="c-dim">—</span>`
        }</div>
        <div class="gm-sec-title" style="margin:8px 0 4px">TOP ERRORS</div>
        <div class="sl-chips-wrap">${
          topErrors.slice(0, 8).map((e) => `<span class="badge badge-crimson">${esc(String(e.label || "").slice(0, 46))} ×${fmtInt(e.count)}</span>`).join("") || `<span class="c-ok">Zero errors</span>`
        }</div>
      </div>
    </div>`;

  const programs = Array.isArray(data.programs) ? data.programs : [];
  if (!programs.length) {
    progsEl.innerHTML = `<div class="empty-hint">No SiltLang programs match current filters.</div>`;
    return;
  }
  progsEl.innerHTML = programs
    .slice(0, 30)
    .map((p) => {
      const hasErr = num(p.err_count, 0) > 0 || Boolean(p.first_error);
      return `
        <article class="sl-prog-card ${hasErr ? "has-err" : ""}">
          <div class="sl-prog-head">
            <span><span class="badge badge-violet">${esc(String(p.kind || "exec").toUpperCase())}</span> <strong>${esc(p.actor_name || resolveActorName(p.actor_id))}</strong> ${p.model ? `<span class="c-muted">${esc(p.model)}</span>` : ""}</span>
            <span><span class="c-dim">${esc(p.world_id || "")} T${p.tick ?? "?"}</span> <span class="badge ${hasErr ? "badge-crimson" : "badge-emerald"}">${hasErr ? "ERR" : "OK"}</span></span>
          </div>
          <pre class="policy-code">${esc(p.source || "")}</pre>
          ${hasErr ? `<div class="sl-err-box">⚠ ${esc(p.first_error || `${p.err_count} error(s)`)}</div>` : ""}
        </article>`;
    })
    .join("");
}

async function fetchSiltLangLibrary() {
  const f = state.slFilter;
  f.loading = true;
  f.error = null;
  const params = new URLSearchParams();
  params.set("scope", f.scope === "world" ? "world" : "global");
  if (f.kind) params.set("kind", f.kind);
  if (f.model) params.set("model", f.model);
  params.set("only_errors", f.onlyErrors ? "true" : "false");
  if (f.q) params.set("q", f.q);
  params.set("limit", "60");

  try {
    const data = await apiGet(`/v1/spectator/siltlang-library?${params.toString()}`);
    state.siltlangData = data;
    f.loading = false;
  } catch (err) {
    f.loading = false;
    f.error = err?.message || String(err);
  }
  renderKpiStrip();
  if (state.activeTab === "ai") renderSiltLangSection();
}

// ======================== TAB 7: CHRONICLE & GM DESK ========================

function renderChronicleTab() {
  const w = state.world;
  const dispatches = state.dispatches.length ? state.dispatches : w?.chronicle_dispatches || [];

  $("chron-dispatches-meta").textContent = `${dispatches.length} dispatches`;
  const dEl = $("chron-dispatches");
  if (dEl) {
    if (!dispatches.length) {
      dEl.innerHTML = `<div class="empty-hint">No chronicler dispatches published yet.</div>`;
    } else {
      dEl.innerHTML = dispatches
        .map((d) => {
          const bullets = Array.isArray(d.bullets) ? d.bullets : [];
          return `
            <article class="dispatch-card">
              <div class="dispatch-head">
                <span class="badge badge-amber">T${d.from_tick ?? "?"}–T${d.to_tick ?? "?"}</span>
                <span class="c-muted">${esc(d.model || "chronicler")}</span>
              </div>
              <h4 class="dispatch-title">${esc(d.headline || "Valley Dispatch")}</h4>
              <div class="dispatch-body">${esc(d.body || "")}</div>
              ${bullets.length ? `<ul class="dispatch-bullets">${bullets.map((b) => `<li>${esc(b)}</li>`).join("")}</ul>` : ""}
            </article>`;
        })
        .join("");
    }
  }

  // Raw Event Stream
  const rawEvents = state.chronicle.length ? state.chronicle : w?.recent_events || [];
  const modules = [...new Set(rawEvents.map((e) => String(e.module || "sim")).filter(Boolean))].sort();
  syncSelectOptions(
    "ev-module-filter",
    modules.map((m) => ({ value: m, label: m })),
    "All Modules",
    state.evModule
  );

  const eq = state.evSearch.trim().toLowerCase();
  const filteredEv = rawEvents
    .slice()
    .reverse()
    .filter((e) => {
      const tier = String(e.chronicle_tier || "minor").toLowerCase();
      if (state.evTier !== "all" && tier !== state.evTier) return false;
      if (state.evModule && String(e.module || "") !== state.evModule) return false;
      if (eq) {
        const hay = `${e.kind || ""} ${e.module || ""} ${e.narration || ""} ${JSON.stringify(e.payload || {})}`.toLowerCase();
        if (!hay.includes(eq)) return false;
      }
      return true;
    })
    .map((e, idx) => ({ ...e, _traceIdx: idx }));

  state.causalEventRows = filteredEv;

  renderDataTable(
    "tbl-chron-events",
    "chron_events",
    [
      { key: "tick", label: "Tick", num: true, render: (r) => `T${r.tick ?? "—"}` },
      {
        key: "chronicle_tier",
        label: "Tier",
        render: (r) => {
          const t = String(r.chronicle_tier || "Minor");
          const cls = t.toLowerCase() === "historic" ? "badge-amber" : t.toLowerCase() === "notable" ? "badge-cyan" : "badge-muted";
          return `<span class="badge ${cls}">${esc(t)}</span>`;
        },
      },
      { key: "module", label: "Module", render: (r) => `<span class="c-muted">${esc(r.module || "sim")}</span>` },
      { key: "kind", label: "Kind", render: (r) => `<span class="c-cyan">${esc(r.kind || "event")}</span>` },
      { key: "narration", label: "Narration", wrap: true, render: (r) => esc(r.narration || JSON.stringify(r.payload || {})) },
      {
        key: "trace",
        label: "Why",
        sortable: false,
        csvVal: () => "",
        render: (r) => `<button type="button" class="tbtn tbtn-trace" data-trace-event="${r._traceIdx}" title="Trace causal provenance DAG">↗ Trace</button>`,
      },
    ],
    filteredEv,
    { defaultSort: { key: "tick", dir: "desc" }, emptyText: "No events match filters." }
  );

  // Sync GM console dropdowns & lock state
  syncGmConsole();
}

function syncGmConsole() {
  const isGm = state.accessMode === "gm" && Boolean(state.token);
  const badge = $("gm-status-badge");
  const note = $("gm-locked-note");
  const body = $("gm-controls-body");
  if (badge) {
    badge.textContent = isGm ? "GM UNLOCKED" : "READ-ONLY";
    badge.className = `badge ${isGm ? "badge-emerald" : "badge-muted"}`;
  }
  if (note) note.classList.toggle("hidden", isGm);
  if (body) body.classList.toggle("is-locked", !isGm);

  const w = state.world;
  if (w) {
    const slider = $("gm-speed-slider");
    const lbl = $("gm-speed-label");
    if (slider && document.activeElement !== slider && w.tick_ms != null) {
      slider.value = String(w.tick_ms);
    }
    if (lbl && w.tick_ms != null) {
      lbl.textContent = `${w.tick_ms} ms`;
    }
    const regs = (w.regions || []).map((r) => ({ value: String(parseNumId(r.id)), label: `${r.name} (e${parseNumId(r.id)})` }));
    syncSelectOptions("gm-inject-region", regs, null, $("gm-inject-region")?.value || "");
    const acts = (w.actors || []).map((a) => ({ value: String(parseNumId(a.id)), label: `${a.name} (e${parseNumId(a.id)})` }));
    syncSelectOptions("gm-inject-from", acts, null, $("gm-inject-from")?.value || "");
    syncSelectOptions("gm-inject-to", acts, null, $("gm-inject-to")?.value || "");
  }
}

// ======================== TOWN CITIZEN DRILL-DOWN MODAL ========================

async function openTownModal(regionId, highlightPersonId = null) {
  const rid = parseNumId(regionId);
  if (rid == null) return;
  state.townModalOpen = true;
  state.townModalRegionId = rid;
  state.townSelectedCitizenId = highlightPersonId != null ? Number(highlightPersonId) : null;

  const modal = $("town-modal");
  if (modal) modal.classList.remove("hidden");
  $("town-modal-id").textContent = `e${rid}`;
  $("town-modal-title").textContent = resolveRegionName(rid);
  $("town-modal-meta").textContent = "Loading town citizens…";
  $("tbl-town-citizens").innerHTML = `<div class="empty-hint">Fetching /v1/spectator/town?region=e${rid}…</div>`;
  $("town-citizen-detail").classList.add("hidden");

  const qsTick = state.replayTick != null ? `&tick=${state.replayTick}` : "";
  const data = await apiGetOptional(`/v1/spectator/town?region=e${rid}&region_id=${rid}${qsTick}`);
  if (!state.townModalOpen || state.townModalRegionId !== rid) return;
  state.townDetail = data;
  if (data && Array.isArray(data.workplaces)) {
    state.townWorkplacesCache.set(rid, data.workplaces);
  }
  renderTownModal();
}

function closeTownModal() {
  state.townModalOpen = false;
  const modal = $("town-modal");
  if (modal) modal.classList.add("hidden");
}

function renderTownModal() {
  const td = state.townDetail;
  if (!td) {
    $("town-modal-meta").textContent = "Unable to load town telemetry";
    $("tbl-town-citizens").innerHTML = `<div class="empty-hint">Town endpoint unavailable.</div>`;
    return;
  }
  const sum = td.summary || {};
  $("town-modal-title").textContent = td.region_name || resolveRegionName(td.region_id);
  $("town-modal-meta").textContent = `T${td.tick ?? "?"} · ${fmtSeason(td.season)} · ${(td.workplaces || []).length} workplaces`;

  $("town-kpi-bar").innerHTML = `
    <span class="badge badge-emerald">ALIVE: ${fmtInt(sum.population ?? (td.people || []).length)}</span>
    <span class="badge ${num(sum.sick_count, 0) > 0 ? "badge-crimson" : "badge-muted"}">SICK: ${fmtInt(sum.sick_count ?? 0)}</span>
    <span class="badge badge-cyan">AVG MOOD: ${fmtDec(sum.avg_mood ?? 0, 1)}</span>
    <span class="badge badge-muted">BUILDINGS: ${fmtInt(sum.building_count ?? 0)}</span>
    <span class="badge badge-amber">WORKPLACES: ${fmtInt((td.workplaces || []).length)}</span>
    <span class="badge badge-violet">SKILLS REG: ${fmtInt(td.skill_registry_count ?? 0)}</span>
  `;

  const cq = state.townCitizenSearch.trim().toLowerCase();
  const people = (td.people || [])
    .map((p) => {
      const topSk = Array.isArray(p.skills) && p.skills.length ? `${p.skills[0].name} Lv${p.skills[0].level}` : p.skill != null ? `Skill ${p.skill}` : "—";
      const healthPct = num(p.health, 200) > 100 ? Math.round(num(p.health, 200) / 2.55) : num(p.health, 80);
      return {
        raw: p,
        id: p.id,
        name: p.name || `Citizen #${p.id}`,
        age: Math.floor(num(p.age_seasons, 0) / 4),
        vocation: p.workplace_name ? `${p.role || "Worker"} @ ${p.workplace_name}` : String(p.role || "Citizen"),
        mood: num(p.mood, 0),
        hunger: num(p.hunger, 0),
        health: healthPct,
        coin_savings: num(p.coin, 0),
        top_skill: topSk,
        title: p.emergent_title || "—",
      };
    })
    .filter((p) => {
      if (!cq) return true;
      return (
        p.name.toLowerCase().includes(cq) ||
        p.vocation.toLowerCase().includes(cq) ||
        p.top_skill.toLowerCase().includes(cq) ||
        p.title.toLowerCase().includes(cq)
      );
    });

  renderDataTable(
    "tbl-town-citizens",
    "town_citizens",
    [
      { key: "name", label: "Name", render: (r) => `<strong>${esc(r.name)}</strong>` },
      { key: "age", label: "Age", num: true, render: (r) => `${r.age}y` },
      { key: "vocation", label: "Vocation" },
      {
        key: "mood",
        label: "Mood",
        num: true,
        render: (r) => `<span class="${r.mood < 0 ? "c-crit" : r.mood < 15 ? "c-warn" : "c-ok"}">${fmtDec(r.mood, 0)}</span>`,
      },
      {
        key: "hunger",
        label: "Hunger",
        num: true,
        render: (r) => `<span class="${r.hunger > 150 ? "c-crit" : r.hunger > 90 ? "c-warn" : "c-ok"}">${fmtInt(r.hunger)}</span>`,
      },
      {
        key: "health",
        label: "Health%",
        num: true,
        render: (r) => `<span class="${r.health < 40 ? "c-crit" : r.health < 70 ? "c-warn" : "c-ok"}">${r.health}%</span>`,
      },
      { key: "coin_savings", label: "Coin Savings", num: true, render: (r) => fmtDec(r.coin_savings, 1) },
      { key: "top_skill", label: "Top Skill", render: (r) => `<span class="c-cyan">${esc(r.top_skill)}</span>` },
      { key: "title", label: "Title", render: (r) => (r.title !== "—" ? `<span class="badge badge-amber">${esc(r.title)}</span>` : `<span class="c-dim">—</span>`) },
    ],
    people,
    {
      defaultSort: { key: "coin_savings", dir: "desc" },
      rowClass: (r) => (state.townSelectedCitizenId === r.id ? "row-selected" : ""),
      onRowClick: (r) => {
        state.townSelectedCitizenId = r.id;
        renderTownCitizenDetail(r.raw);
      },
      emptyText: "No living citizens match filter in this settlement.",
    }
  );

  if (state.townSelectedCitizenId != null) {
    const match = people.find((p) => p.id === state.townSelectedCitizenId);
    if (match) renderTownCitizenDetail(match.raw);
  }
}

function renderTownCitizenDetail(p) {
  const el = $("town-citizen-detail");
  if (!el || !p) return;
  el.classList.remove("hidden");
  const skills = (p.skills || []).map((s) => `<span class="badge badge-cyan">${esc(s.name)} Lv${s.level}</span>`).join(" ");
  const journal = (p.journal || []).slice(-6).reverse().map((j) => `<div><span class="c-amber">T${j.tick ?? "?"}</span> ${esc(j.text || j.entry || j)}</div>`).join("");
  const ties = (p.ties || []).slice(0, 6).map((t) => `<span class="badge badge-muted">${esc(t.kind)}: ${esc(t.other_name)}</span>`).join(" ");
  el.innerHTML = `
    <div style="display:flex;justify-content:space-between;flex-wrap:wrap;gap:6px;margin-bottom:6px">
      <strong>${esc(p.name)}</strong>
      <span class="c-muted">FSM: ${esc(p.fsm_state || "—")} · Creed: ${esc(p.creed || "—")} · Carrying: ${esc(p.carrying || "none")} · Infection: ${esc(p.infection_stage || "Healthy")}</span>
    </div>
    <div style="display:flex;flex-wrap:wrap;gap:4px;margin-bottom:6px">${skills || `<span class="c-dim">No specialized skills</span>`}</div>
    ${ties ? `<div style="display:flex;flex-wrap:wrap;gap:4px;margin-bottom:6px">${ties}</div>` : ""}
    ${journal ? `<div style="font-family:var(--mono);font-size:10.5px;color:#cbd5e1">${journal}</div>` : `<div class="c-dim">No journal entries.</div>`}
  `;
}

// ======================== PHASE 2 (v2.9): CAUSAL PROVENANCE DAG MODAL ========================

function collectKnownEventsPool() {
  const byKey = new Map();
  const add = (arr) => {
    if (!Array.isArray(arr)) return;
    for (const e of arr) {
      if (!e || typeof e !== "object") continue;
      const k = e.seq != null ? `seq:${e.seq}` : `k:${e.tick ?? 0}:${e.kind ?? ""}:${String(e.narration || "").slice(0, 40)}`;
      if (!byKey.has(k)) byKey.set(k, e);
    }
  };
  add(state.chronicle);
  add(state.world?.recent_events);
  return Array.from(byKey.values()).sort((a, b) => num(a.tick, 0) - num(b.tick, 0) || num(a.seq, 0) - num(b.seq, 0));
}

function resolveCausalRegion(node) {
  const pe = parseNumId(node?.primary_entity ?? node?.region_id);
  const settMap = new Map((state.worldOverview?.settlements || []).map((s) => [parseNumId(s.region_id), s]));
  const regMap = new Map((state.world?.regions || []).map((r) => [parseNumId(r.id), r]));
  if (pe != null && (settMap.has(pe) || regMap.has(pe))) {
    const s = settMap.get(pe);
    const r = regMap.get(pe);
    return {
      regionId: pe,
      regionName: node?.region_name || r?.name || s?.name || `Region e${pe}`,
      x: node?.x ?? s?.x ?? null,
      y: node?.y ?? s?.y ?? null,
    };
  }
  if (node?.region_name) {
    const target = String(node.region_name).toLowerCase();
    for (const s of settMap.values()) {
      if (String(s.name || "").toLowerCase() === target) {
        return { regionId: parseNumId(s.region_id), regionName: s.name, x: s.x, y: s.y };
      }
    }
  }
  return {
    regionId: null,
    regionName: node?.region_name || null,
    x: node?.x ?? null,
    y: node?.y ?? null,
  };
}

function synthesizeCausalChainFallback(seed) {
  const pool = collectKnownEventsPool();
  const seedSeq = seed?.seq != null && Number.isFinite(Number(seed.seq)) ? Number(seed.seq) : null;
  const seedRegId = parseNumId(seed?.region_id ?? seed?.primary_entity);

  let focusEv = seedSeq != null ? pool.find((e) => Number(e.seq) === seedSeq) : null;
  if (!focusEv && seed?.summary) {
    const needle = String(seed.summary).slice(0, 32).toLowerCase();
    focusEv = pool.slice().reverse().find((e) => String(e.narration || "").toLowerCase().includes(needle));
  }
  if (!focusEv && seedRegId != null) {
    focusEv = pool.slice().reverse().find((e) => parseNumId(e.primary_entity) === seedRegId);
  }

  const focusRaw = focusEv || {
    seq: seedSeq ?? (num(pool[pool.length - 1]?.seq, 0) + 1),
    tick: num(seed?.tick ?? state.world?.tick, 0),
    kind: seed?.kind || seed?.category || "crisis_alert",
    chronicle_tier: seed?.chronicle_tier || seed?.tier || "notable",
    narration: seed?.narration || seed?.summary || seed?.message || seed?.title || "Selected telemetry event",
    primary_entity: seed?.primary_entity ?? seed?.region_id ?? null,
    region_name: seed?.region_name || (seedRegId != null ? resolveRegionName(seedRegId) : null),
  };

  const focusSeq = num(focusRaw.seq, 0);
  const focusTick = num(focusRaw.tick, 0);
  const focusPe = parseNumId(focusRaw.primary_entity ?? seed?.region_id);
  const focusLoc = resolveCausalRegion(focusRaw);
  const regNeedle = String(focusLoc.regionName || "").toLowerCase();
  const actorNeedle = String(seed?.actor_name || "").toLowerCase();

  const matchesRelated = (e) => {
    if (num(e.seq, -1) === focusSeq && e.seq != null) return false;
    if (focusPe != null && parseNumId(e.primary_entity) === focusPe) return true;
    const hay = `${e.narration || ""} ${e.kind || ""}`.toLowerCase();
    if (regNeedle.length > 2 && hay.includes(regNeedle)) return true;
    if (actorNeedle.length > 2 && hay.includes(actorNeedle)) return true;
    return false;
  };

  let before = pool.filter(
    (e) => matchesRelated(e) && (num(e.tick, 0) < focusTick || (num(e.tick, 0) === focusTick && num(e.seq, 0) < focusSeq))
  );
  let after = pool.filter(
    (e) => matchesRelated(e) && (num(e.tick, 0) > focusTick || (num(e.tick, 0) === focusTick && num(e.seq, 0) > focusSeq))
  );

  if (before.length < 2) {
    const pad = pool.filter(
      (e) =>
        num(e.seq, -1) !== focusSeq &&
        !before.some((b) => b.seq != null && b.seq === e.seq) &&
        (num(e.tick, 0) < focusTick || (num(e.tick, 0) === focusTick && num(e.seq, 0) < focusSeq)) &&
        !String(e.kind || "").toLowerCase().includes("decay")
    );
    before = [...pad.slice(-(2 - before.length)), ...before];
  }

  const pickedBefore = before.slice(-3);
  const pickedAfter = after.slice(0, 1);

  const toNode = (e, role, depth) => {
    const loc = resolveCausalRegion(e);
    return {
      seq: num(e.seq, 0),
      tick: num(e.tick, 0),
      kind: e.kind || "event",
      tier: String(e.chronicle_tier || e.tier || "notable").toLowerCase(),
      narration: e.narration || JSON.stringify(e.payload || {}),
      primary_entity: e.primary_entity ?? loc.regionId ?? null,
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
    nodes.push(toNode(e, idx === 0 ? "root_cause" : "ancestor", idx - pickedBefore.length));
  });
  const focusNode = toNode(focusRaw, "focus", 0);
  nodes.push(focusNode);
  pickedAfter.forEach((e, idx) => {
    nodes.push(toNode(e, "effect", idx + 1));
  });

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
      <marker id="desk-causal-arr-in" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 1.5 L 8 5 L 0 8.5 z" fill="#38bdf8" />
      </marker>
      <marker id="desk-causal-arr-out" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="6" markerHeight="6" orient="auto-start-reverse">
        <path d="M 0 1.5 L 8 5 L 0 8.5 z" fill="#10b981" />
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
    const stroke = isEffect ? "#10b981" : "#38bdf8";
    const marker = isEffect ? "url(#desk-causal-arr-out)" : "url(#desk-causal-arr-in)";
    let dAttr = "";
    if (r2.left > r1.right + 8) {
      const x1 = r1.right - cRect.left;
      const y1 = r1.top + r1.height * 0.5 - cRect.top;
      const x2 = r2.left - cRect.left;
      const y2 = r2.top + r2.height * 0.5 - cRect.top;
      const dx = Math.max(24, Math.abs(x2 - x1) * 0.48);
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
    badgeEl.className = `badge ${chain._fallback ? "badge-amber" : "badge-cyan"}`;
  }
  if (subEl) {
    subEl.textContent = chain._fallback
      ? `Synthesized ${nodes.length}-node causal story (${edges.length} links) from buffered event history · Click [📍 Town] to inspect citizens or [↗ Trace] to re-center.`
      : `Backend causal provenance graph (${nodes.length} nodes, ${edges.length} links) · Click [📍 Town] to inspect citizens or [↗ Trace] to re-center.`;
  }

  const buckets = { root_cause: [], ancestor: [], focus: [], effect: [] };
  for (const n of nodes) {
    const role = buckets[n.role]
      ? n.role
      : Number(n.depth) < -1
      ? "root_cause"
      : Number(n.depth) < 0
      ? "ancestor"
      : Number(n.depth) > 0
      ? "effect"
      : "focus";
    buckets[role].push(n);
  }
  for (const k of Object.keys(buckets)) {
    buckets[k].sort((a, b) => num(a.tick, 0) - num(b.tick, 0) || num(a.seq, 0) - num(b.seq, 0));
  }

  const laneSpecs = [
    { key: "root_cause", label: "ROOT CAUSES" },
    { key: "ancestor", label: "CHAIN" },
    { key: "focus", label: "FOCUS EVENT" },
    { key: "effect", label: "DOWNSTREAM EFFECTS" },
  ];

  colsEl.innerHTML = laneSpecs
    .map((lane) => {
      const list = buckets[lane.key];
      const cards = list.length
        ? list
            .map((n) => {
              const loc = resolveCausalRegion(n);
              const tier = String(n.tier || "notable").toLowerCase();
              const tierCls = tier === "historic" ? "badge-amber" : tier === "notable" ? "badge-cyan" : "badge-muted";
              const kindPretty = String(n.kind || "event").replaceAll("_", " ");
              const locTxt = loc.regionName || (loc.x != null && loc.y != null ? `(${Math.round(loc.x)}, ${Math.round(loc.y)})` : "Basin");
              return `
                <article class="causal-node-card role-${lane.key}" data-seq="${esc(n.seq)}">
                  <div class="causal-node-meta">
                    <span class="badge badge-amber">T${esc(n.tick ?? "?")}</span>
                    <span class="badge badge-cyan">${esc(kindPretty)}</span>
                    <span class="badge ${tierCls}">${esc(tier.toUpperCase())}</span>
                  </div>
                  <div class="causal-node-narration">${esc(n.narration || "—")}</div>
                  <div class="causal-node-foot">
                    <span>${esc(locTxt)} · #${esc(n.seq)}</span>
                    <span class="causal-node-actions">
                      ${loc.regionId != null ? `<button type="button" class="tbtn tbtn-trace" data-causal-town="${loc.regionId}" title="Open Town Citizen Drill-Down">📍 Town</button>` : ""}
                      ${lane.key !== "focus" && n.seq != null ? `<button type="button" class="tbtn" data-causal-retrace="${esc(n.seq)}" title="Re-center DAG on this event">↗</button>` : ""}
                    </span>
                  </div>
                </article>`;
            })
            .join("")
        : `<div class="causal-col-empty">None recorded</div>`;

      return `
        <div class="causal-col">
          <div class="causal-col-head role-${lane.key}">
            <span>${lane.label}</span>
            <span>${list.length}</span>
          </div>
          ${cards}
        </div>`;
    })
    .join("");

  for (const btn of colsEl.querySelectorAll("[data-causal-town]")) {
    btn.onclick = () => {
      const rid = Number(btn.dataset.causalTown);
      closeCausalModal();
      openTownModal(rid);
    };
  }
  for (const btn of colsEl.querySelectorAll("[data-causal-retrace]")) {
    btn.onclick = () => {
      openCausalModal({ seq: Number(btn.dataset.causalRetrace) });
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
  $("causal-meta-badge").className = "badge badge-cyan";
  $("causal-subbar").textContent = "Querying /v1/spectator/causal-chain…";
  $("causal-columns").innerHTML = "";
  $("causal-svg-layer").innerHTML = "";

  let chain = null;
  if (seed?.seq != null && Number.isFinite(Number(seed.seq))) {
    const resp = await apiGetOptional(`/v1/spectator/causal-chain?seq=${encodeURIComponent(seed.seq)}&depth=5`);
    if (resp && Array.isArray(resp.nodes) && resp.nodes.length > 0) {
      chain = resp;
    }
  }
  if (!chain) {
    chain = synthesizeCausalChainFallback(seed);
  }
  if (!state.causalModalOpen) return;
  state.causalChainData = chain;
  renderCausalModal(chain);
}

// ======================== SHARED SELECT & EXPORT HELPERS ========================

function syncSelectOptions(selectId, items, allLabel, selectedVal) {
  const sel = $(selectId);
  if (!sel) return;
  const key = items.map((x) => `${x.value}:${x.label}`).join("|");
  if (sel.dataset.optKey !== key) {
    sel.dataset.optKey = key;
    const opts = [];
    if (allLabel != null) opts.push(`<option value="">${esc(allLabel)}</option>`);
    for (const it of items) {
      opts.push(`<option value="${esc(it.value)}">${esc(it.label)}</option>`);
    }
    sel.innerHTML = opts.join("");
  }
  if (selectedVal != null && sel.value !== String(selectedVal)) {
    const exists = Array.from(sel.options).some((o) => o.value === String(selectedVal));
    if (exists) sel.value = String(selectedVal);
  }
}

function downloadFile(filename, content, mime) {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function exportActiveCsv() {
  const primaryTableByTab = {
    overview: "overview_crises",
    economy: "econ_matrix",
    cities: "cities_regions",
    tech: "tech_blueprints",
    war: "war_levies",
    ai: "ai_agents",
    chronicle: "chron_events",
  };
  const tid = primaryTableByTab[state.activeTab] || Object.keys(state.exportTables)[0];
  const tbl = state.exportTables[tid];
  if (!tbl || !tbl.headers?.length) {
    showToast("No tabular data on active tab to export", true);
    return;
  }
  const csvEsc = (v) => {
    const s = String(v ?? "");
    return /[",\n\r]/.test(s) ? `"${s.replaceAll('"', '""')}"` : s;
  };
  const lines = [tbl.headers.map(csvEsc).join(","), ...tbl.rows.map((r) => r.map(csvEsc).join(","))];
  const tick = state.world?.tick ?? 0;
  downloadFile(`silt-seal-${tid}-T${tick}.csv`, lines.join("\n"), "text/csv;charset=utf-8");
  showToast(`Exported ${tid} (${tbl.rows.length} rows)`);
}

function exportFullJson() {
  const bundle = {
    exported_at: new Date().toISOString(),
    tick: state.world?.tick ?? 0,
    world: state.world,
    worldOverview: state.worldOverview,
    economyOverview: state.economyOverview,
    techOverview: state.techOverview,
    conflictOverview: state.conflictOverview,
    thoughts: state.thoughts,
    chronicle: state.chronicle,
    dispatches: state.dispatches,
    siltlangData: state.siltlangData,
    history: state.history,
  };
  const tick = state.world?.tick ?? 0;
  downloadFile(`silt-seal-telemetry-T${tick}.json`, JSON.stringify(bundle, null, 2), "application/json;charset=utf-8");
  showToast(`Exported full telemetry JSON at T${tick}`);
}

// ======================== NAVIGATION & FILTERS ========================

function switchTab(tabName) {
  state.activeTab = tabName;
  for (const btn of document.querySelectorAll(".nav-tab[data-tab]")) {
    const active = btn.dataset.tab === tabName;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  }
  for (const panel of document.querySelectorAll(".tab-panel")) {
    panel.classList.toggle("active", panel.id === `tab-${tabName}`);
  }
  if (tabName === "cities") scanAllTownWorkplaces(false);
  if (tabName === "tech") ensureSkillsFallback();
  if (tabName === "ai" && !state.siltlangData) fetchSiltLangLibrary();
  renderActiveTab();
}

function setGlobalRegionFilter(regionId) {
  const rid = parseNumId(regionId);
  state.regionFilterId = state.regionFilterId === rid ? null : rid;
  const pill = $("global-region-pill");
  if (pill) {
    pill.classList.toggle("hidden", state.regionFilterId == null);
    if (state.regionFilterId != null) {
      $("global-region-label").textContent = `Filter: ${resolveRegionName(state.regionFilterId)}`;
    }
  }
  renderActiveTab();
}

function renderActiveTab() {
  if (state.activeTab === "overview") renderOverviewTab();
  else if (state.activeTab === "economy") renderEconomyTab();
  else if (state.activeTab === "cities") renderCitiesTab();
  else if (state.activeTab === "tech") renderTechTab();
  else if (state.activeTab === "war") renderWarTab();
  else if (state.activeTab === "ai") renderAiTab();
  else if (state.activeTab === "chronicle") renderChronicleTab();
}

// ======================== DATA REFRESH & WEBSOCKET ========================

function updateAuthUi() {
  const btn = $("btn-auth-toggle");
  const hint = $("auth-hint");
  if (!btn) return;
  if (state.accessMode === "gm" && state.token) {
    btn.textContent = "🔐 GM UNLOCKED";
    btn.classList.add("is-gm");
    btn.classList.remove("is-spec");
    if (hint) hint.textContent = "Authenticated as Game Master. Clock & injection controls enabled.";
  } else if (state.connected) {
    btn.textContent = "👁 OBSERVATORY";
    btn.classList.add("is-spec");
    btn.classList.remove("is-gm");
    if (hint) hint.textContent = "Read-only Spectator Observatory mode. Paste GM token to unlock controls.";
  } else {
    btn.textContent = "🔐 GM AUTH";
    btn.classList.remove("is-gm", "is-spec");
  }
}

function setWsUi(live) {
  state.wsLive = live;
  const pill = $("ws-status");
  const txt = $("ws-text");
  if (!pill || !txt) return;
  const paused = Boolean(state.world?.paused);
  pill.classList.toggle("live", live && !paused);
  pill.classList.toggle("paused", live && paused);
  txt.textContent = !live ? "OFF" : paused ? "PAUSED" : "LIVE";
}

function connectWs() {
  if (state.ws) {
    try { state.ws.close(); } catch {}
    state.ws = null;
  }
  clearTimeout(state.wsReconnectTimer);
  if (!state.token && state.accessMode !== "spectator") return;

  const proto = location.protocol === "https:" ? "wss" : "ws";
  const qs = state.token ? `?token=${encodeURIComponent(state.token)}` : "";
  const ws = new WebSocket(`${proto}://${location.host}/v1/spectator/stream${qs}`);
  state.ws = ws;

  ws.onopen = () => setWsUi(true);
  ws.onmessage = () => {
    if (state.replayTick != null) return;
    clearTimeout(state.refreshDebounce);
    state.refreshDebounce = setTimeout(() => refreshAll(false), 260);
  };
  ws.onerror = () => {};
  ws.onclose = () => {
    if (state.ws === ws) state.ws = null;
    setWsUi(false);
    state.wsReconnectTimer = setTimeout(() => {
      if (state.token || state.accessMode === "spectator") connectWs();
    }, 3500);
  };
}

function syncSnapshotsSelect(snapResp) {
  const sel = $("sel-snapshot");
  if (!sel || !snapResp) return;
  const ticks = Array.isArray(snapResp.ticks) ? snapResp.ticks : [];
  state.snapshots = ticks;
  const curVal = state.replayTick != null ? String(state.replayTick) : "live";
  const opts = [`<option value="live">LIVE (T${snapResp.current_tick ?? state.world?.tick ?? 0})</option>`];
  for (const t of ticks.slice().reverse()) {
    opts.push(`<option value="${t}">Snapshot T${t}</option>`);
  }
  sel.innerHTML = opts.join("");
  if (Array.from(sel.options).some((o) => o.value === curVal)) {
    sel.value = curVal;
  }
  $("btn-live-snap")?.classList.toggle("hidden", state.replayTick == null);
}

async function refreshAll(includeAux = true) {
  if (state.refreshInFlight) return;
  state.refreshInFlight = true;
  const qs = state.replayTick != null ? `?tick=${state.replayTick}` : "";

  try {
    const world = await apiGet(`/v1/spectator/world${qs}`);
    state.world = world;
    state.connected = true;
    state.accessMode = world.access_mode === "gm" ? "gm" : "spectator";
    updateAuthUi();
    setWsUi(state.wsLive);

    // Parallel fetch of specialized telemetry endpoints
    const [ov, econ, tech, conf, snaps, thoughts, chronicle, dispatches, couriersAll] = await Promise.all([
      apiGetOptional(`/v1/spectator/worldmap/overview${qs}`),
      apiGetOptional(`/v1/spectator/economy${qs}`),
      apiGetOptional(`/v1/spectator/tech${qs}`),
      apiGetOptional(`/v1/spectator/conflict${qs}`),
      includeAux ? apiGetOptional("/v1/spectator/snapshots") : Promise.resolve(null),
      includeAux || state.activeTab === "ai" ? apiGetOptional("/v1/spectator/thoughts?limit=80") : Promise.resolve(null),
      includeAux || state.activeTab === "chronicle" ? apiGetOptional("/v1/spectator/chronicle?limit=150") : Promise.resolve(null),
      includeAux || state.activeTab === "chronicle" ? apiGetOptional("/v1/spectator/chronicles?limit=30") : Promise.resolve(null),
      includeAux || state.activeTab === "war" ? apiGetOptional("/v1/spectator/couriers") : Promise.resolve(null),
    ]);

    if (ov) state.worldOverview = ov;
    if (econ) state.economyOverview = econ;
    if (tech) state.techOverview = tech;
    if (conf) state.conflictOverview = conf;
    if (snaps) syncSnapshotsSelect(snaps);
    if (Array.isArray(thoughts)) state.thoughts = thoughts;
    if (Array.isArray(chronicle)) state.chronicle = chronicle;
    if (dispatches && Array.isArray(dispatches.dispatches)) state.dispatches = dispatches.dispatches;
    if (Array.isArray(couriersAll)) state.couriersAll = couriersAll;

    recordTelemetrySample();
    renderKpiStrip();
    renderActiveTab();

    if (includeAux && !state.siltlangData) {
      fetchSiltLangLibrary();
    }
    if (state.townModalOpen && state.townModalRegionId != null && state.replayTick == null) {
      const td = await apiGetOptional(`/v1/spectator/town?region=e${state.townModalRegionId}&region_id=${state.townModalRegionId}`);
      if (td) {
        state.townDetail = td;
        renderTownModal();
      }
    }
    if (!state.ws) {
      connectWs();
    }
  } catch (err) {
    state.connected = false;
    updateAuthUi();
    $("world-meta").textContent = state.token ? `AUTH ERROR: ${err.message}` : "LOCKED — CLICK [🔐 GM AUTH]";
  } finally {
    state.refreshInFlight = false;
  }
}

// ======================== DOM EVENT WIRING ========================

function wireEvents() {
  // Tabs
  for (const btn of document.querySelectorAll(".nav-tab[data-tab]")) {
    btn.onclick = () => switchTab(btn.dataset.tab);
  }

  // Topbar Utilities
  $("btn-open-tale").onclick = () => window.SiltTale?.open?.();
  $("btn-export-csv").onclick = () => exportActiveCsv();
  $("btn-export-json").onclick = () => exportFullJson();
  $("btn-force-refresh").onclick = () => {
    refreshAll(true);
    showToast("Telemetry synced");
  };

  // Global Region Filter Clear
  $("btn-clear-region-filter").onclick = () => setGlobalRegionFilter(null);

  // Auth Popover
  $("btn-auth-toggle").onclick = (ev) => {
    ev.stopPropagation();
    $("auth-wrap").classList.toggle("open");
    if ($("auth-wrap").classList.contains("open")) {
      $("input-token").focus();
    }
  };
  document.addEventListener("click", (ev) => {
    const wrap = $("auth-wrap");
    if (wrap && !wrap.contains(ev.target)) wrap.classList.remove("open");
  });
  $("btn-connect").onclick = () => {
    state.token = $("input-token").value.trim();
    if (state.token) localStorage.setItem("silt_gm_token", state.token);
    else localStorage.removeItem("silt_gm_token");
    $("auth-wrap").classList.remove("open");
    refreshAll(true);
    connectWs();
  };
  $("input-token").onkeydown = (ev) => {
    if (ev.key === "Enter") $("btn-connect").click();
  };

  // Auto-pause Resume
  $("btn-autopause-resume").onclick = async () => {
    try {
      await apiPost("/v1/gm/clock", { action: "resume" });
      showToast("Simulation resumed");
      refreshAll(false);
    } catch (err) {
      showToast(`Resume failed: ${err.message}`, true);
    }
  };

  // Snapshot Time-Travel
  $("sel-snapshot").onchange = (ev) => {
    const v = ev.target.value;
    state.replayTick = v === "live" ? null : Number(v);
    const url = new URL(location.href);
    if (state.replayTick != null) url.searchParams.set("tick", String(state.replayTick));
    else url.searchParams.delete("tick");
    history.replaceState(null, "", url.toString());
    $("btn-live-snap").classList.toggle("hidden", state.replayTick == null);
    refreshAll(true);
  };
  $("btn-live-snap").onclick = () => {
    state.replayTick = null;
    $("sel-snapshot").value = "live";
    const url = new URL(location.href);
    url.searchParams.delete("tick");
    history.replaceState(null, "", url.toString());
    $("btn-live-snap").classList.add("hidden");
    refreshAll(true);
  };

  // 2D Radar Interactions
  const radar = $("radar-canvas");
  const findNearestTarget = (ev) => {
    const rect = radar.getBoundingClientRect();
    const x = ((ev.clientX - rect.left) / rect.width) * radar.width;
    const y = ((ev.clientY - rect.top) / rect.height) * radar.height;
    let best = null;
    let bestD = 16;
    for (const t of state.radarTargets) {
      const d = Math.hypot(t.cx - x, t.cy - y);
      if (d < bestD) {
        bestD = d;
        best = t;
      }
    }
    const wx = Math.round((x / radar.width) * num(state.worldOverview?.width, 256));
    const wy = Math.round((y / radar.height) * num(state.worldOverview?.height, 256));
    return { best, wx, wy };
  };
  radar.onmousemove = (ev) => {
    const { best, wx, wy } = findNearestTarget(ev);
    $("radar-coords").textContent = `(${wx}, ${wy})`;
    $("radar-hover").textContent = best
      ? `${best.name} (${best.owner}) · ${best.ruined ? "RUINED" : `${best.pop} pop`} · Click to filter / Dbl-click citizens`
      : `Tile (${wx}, ${wy}) · Click any city to filter tables`;
  };
  radar.onclick = (ev) => {
    const { best } = findNearestTarget(ev);
    if (best) setGlobalRegionFilter(best.regionId);
  };
  radar.ondblclick = (ev) => {
    const { best } = findNearestTarget(ev);
    if (best) openTownModal(best.regionId);
  };

  // Tab 2: Economy Matrix Controls
  for (const btn of document.querySelectorAll("#matrix-mode-group [data-matrix-mode]")) {
    btn.onclick = () => {
      state.matrixMode = btn.dataset.matrixMode;
      for (const b of document.querySelectorAll("#matrix-mode-group [data-matrix-mode]")) {
        b.classList.toggle("active", b.dataset.matrixMode === state.matrixMode);
      }
      renderEconomyTab();
    };
  }
  $("econ-matrix-region").onchange = (ev) => {
    state.matrixRegion = ev.target.value;
    renderEconomyTab();
  };
  $("econ-matrix-search").oninput = (ev) => {
    state.matrixSearch = ev.target.value;
    renderEconomyTab();
  };

  // Tab 3: Cities & Workplaces Controls
  $("cities-region-search").oninput = (ev) => {
    state.regionSearch = ev.target.value;
    renderCitiesTab();
  };
  $("wp-filter-region").onchange = (ev) => {
    state.wpRegion = ev.target.value;
    renderCitiesTab();
  };
  $("btn-wp-stalled").onclick = () => {
    state.wpStalledOnly = !state.wpStalledOnly;
    $("btn-wp-stalled").classList.toggle("active", state.wpStalledOnly);
    renderCitiesTab();
  };
  $("btn-wp-striking").onclick = () => {
    state.wpStrikingOnly = !state.wpStrikingOnly;
    $("btn-wp-striking").classList.toggle("active", state.wpStrikingOnly);
    renderCitiesTab();
  };
  $("wp-filter-search").oninput = (ev) => {
    state.wpSearch = ev.target.value;
    renderCitiesTab();
  };
  $("btn-wp-scan-towns").onclick = async () => {
    showToast("Scanning all town workplaces…");
    await scanAllTownWorkplaces(true);
    showToast("Workplace rosters refreshed");
  };
  $("seams-filter-search").oninput = (ev) => {
    state.seamSearch = ev.target.value;
    renderCitiesTab();
  };

  // Tab 4: Tech Controls
  $("tech-bp-search").oninput = (ev) => {
    state.techBpSearch = ev.target.value;
    renderTechTab();
  };
  $("tech-skill-search").oninput = (ev) => {
    state.techSkillSearch = ev.target.value;
    renderTechTab();
  };

  // Tab 6: AI & SiltLang Controls
  $("ai-thought-actor").onchange = (ev) => {
    state.thoughtActor = ev.target.value;
    renderAiTab();
  };
  $("ai-thought-search").oninput = (ev) => {
    state.thoughtSearch = ev.target.value;
    renderAiTab();
  };
  for (const btn of document.querySelectorAll("#sl-scope-group [data-sl-scope]")) {
    btn.onclick = () => {
      state.slFilter.scope = btn.dataset.slScope;
      for (const b of document.querySelectorAll("#sl-scope-group [data-sl-scope]")) {
        b.classList.toggle("active", b.dataset.slScope === state.slFilter.scope);
      }
      fetchSiltLangLibrary();
    };
  }
  for (const btn of document.querySelectorAll("#sl-kind-group [data-sl-kind]")) {
    btn.onclick = () => {
      state.slFilter.kind = btn.dataset.slKind;
      for (const b of document.querySelectorAll("#sl-kind-group [data-sl-kind]")) {
        b.classList.toggle("active", b.dataset.slKind === state.slFilter.kind);
      }
      fetchSiltLangLibrary();
    };
  }
  $("btn-sl-errors").onclick = () => {
    state.slFilter.onlyErrors = !state.slFilter.onlyErrors;
    $("btn-sl-errors").classList.toggle("active", state.slFilter.onlyErrors);
    fetchSiltLangLibrary();
  };
  $("sl-model-filter").onchange = (ev) => {
    state.slFilter.model = ev.target.value;
    fetchSiltLangLibrary();
  };
  $("sl-search-input").oninput = (ev) => {
    state.slFilter.q = ev.target.value.trim();
    clearTimeout(state.slFilter.searchTimer);
    state.slFilter.searchTimer = setTimeout(() => fetchSiltLangLibrary(), 240);
  };
  $("btn-sl-refresh").onclick = () => fetchSiltLangLibrary();

  // Tab 7: Chronicle & GM Console Controls
  for (const btn of document.querySelectorAll("#ev-tier-group [data-ev-tier]")) {
    btn.onclick = () => {
      state.evTier = btn.dataset.evTier;
      for (const b of document.querySelectorAll("#ev-tier-group [data-ev-tier]")) {
        b.classList.toggle("active", b.dataset.evTier === state.evTier);
      }
      renderChronicleTab();
    };
  }
  $("ev-module-filter").onchange = (ev) => {
    state.evModule = ev.target.value;
    renderChronicleTab();
  };
  $("ev-search-input").oninput = (ev) => {
    state.evSearch = ev.target.value;
    renderChronicleTab();
  };

  const runClock = async (payload, label) => {
    try {
      await apiPost("/v1/gm/clock", payload);
      showToast(label);
      await refreshAll(false);
    } catch (err) {
      showToast(`GM clock error: ${err.message}`, true);
    }
  };
  $("gm-btn-pause").onclick = () => runClock({ action: "pause" }, "Simulation paused");
  $("gm-btn-resume").onclick = () => runClock({ action: "resume" }, "Simulation resumed");
  $("gm-btn-step-1").onclick = () => runClock({ action: "step", steps: 1 }, "Stepped +1 tick");
  $("gm-btn-step-10").onclick = () => runClock({ action: "step", steps: 10 }, "Stepped +10 ticks");
  $("gm-btn-step-30").onclick = () => runClock({ action: "step", steps: 30 }, "Stepped +30 ticks");
  $("gm-btn-step-n").onclick = () => {
    const n = Math.max(1, Math.min(500, Number($("gm-step-n").value) || 1));
    runClock({ action: "step", steps: n }, `Stepped +${n} ticks`);
  };
  $("gm-speed-slider").oninput = (ev) => {
    $("gm-speed-label").textContent = `${ev.target.value} ms`;
  };
  $("gm-speed-slider").onchange = (ev) => {
    const ms = Math.max(50, Number(ev.target.value) || 4000);
    runClock({ action: "set_tick_ms", tick_ms: ms }, `Tick interval set to ${ms}ms`);
  };
  for (const btn of document.querySelectorAll("[data-gm-ms]")) {
    btn.onclick = () => {
      const ms = Number(btn.dataset.gmMs);
      $("gm-speed-slider").value = String(ms);
      $("gm-speed-label").textContent = `${ms} ms`;
      runClock({ action: "set_tick_ms", tick_ms: ms }, `Tick interval set to ${ms}ms`);
    };
  }
  $("gm-inject-kind").onchange = (ev) => {
    $("gm-courier-actors-row").classList.toggle("hidden", ev.target.value !== "forged_courier");
  };
  $("gm-btn-inject").onclick = async () => {
    const kind = $("gm-inject-kind").value;
    const regionId = parseNumId($("gm-inject-region").value);
    const text = $("gm-inject-text").value.trim();
    const payload = { kind, text: text || null };
    if (kind === "forged_courier") {
      payload.from_actor = parseNumId($("gm-inject-from").value);
      payload.to_actor = parseNumId($("gm-inject-to").value);
    } else if (regionId != null) {
      payload.region_id = regionId;
    }
    try {
      const res = await apiPost("/v1/gm/inject", payload);
      showToast(res?.note || `Injected ${kind}`);
      await refreshAll(true);
    } catch (err) {
      showToast(`Injection failed: ${err.message}`, true);
    }
  };
  $("gm-btn-export-json").onclick = () => exportFullJson();

  // Town Drill-Down Modal
  $("btn-town-close").onclick = () => closeTownModal();
  $("btn-town-refresh").onclick = () => {
    if (state.townModalRegionId != null) openTownModal(state.townModalRegionId, state.townSelectedCitizenId);
  };
  $("town-citizen-search").oninput = (ev) => {
    state.townCitizenSearch = ev.target.value;
    renderTownModal();
  };
  $("town-modal").addEventListener("mousedown", (ev) => {
    if (ev.target === $("town-modal")) closeTownModal();
  });

  // Causal Provenance DAG Modal ("Trace Why ↗")
  $("btn-causal-close")?.addEventListener("click", () => closeCausalModal());
  $("causal-modal")?.addEventListener("mousedown", (ev) => {
    if (ev.target === $("causal-modal")) closeCausalModal();
  });
  $("tbl-overview-crises")?.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-trace-crisis]");
    if (!btn) return;
    ev.stopPropagation();
    const row = state.causalCrisisRows[Number(btn.dataset.traceCrisis)];
    if (row) openCausalModal(row);
  });
  $("tbl-chron-events")?.addEventListener("click", (ev) => {
    const btn = ev.target.closest("[data-trace-event]");
    if (!btn) return;
    ev.stopPropagation();
    const row = state.causalEventRows[Number(btn.dataset.traceEvent)];
    if (row) openCausalModal(row);
  });

  window.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      if (state.causalModalOpen) closeCausalModal();
      else if (state.townModalOpen) closeTownModal();
      else if (window.SiltTale?.isOpen?.()) window.SiltTale.close();
    }
  });

  window.addEventListener("resize", () => {
    if (state.activeTab === "overview") renderAllSparklines();
    if (state.causalModalOpen && state.causalChainData) {
      requestAnimationFrame(() => drawCausalSvgConnectors(state.causalChainData));
    }
  });
}

// ======================== PUBLIC HOOKS (tale.js & finder.js) ========================

window.__SILT_STATE__ = state;
window.SiltApp = {
  getApiHeaders,
  getSnapshotFallback: () => ({
    world: state.world,
    chronicle: state.chronicle,
    dispatches: state.dispatches,
    couriersAll: state.couriersAll,
    townDetail: state.townDetail,
    replayTick: state.replayTick,
  }),
  getChunkWorkplaces: () => collectAllWorkplaces(),
  visitCitizen: (regionId, personId) => {
    if (window.SiltTale?.isOpen?.()) window.SiltTale.close();
    if (regionId != null) openTownModal(regionId, personId);
  },
  jumpToRegion: (regionId) => {
    if (regionId != null) openTownModal(regionId);
  },
  openWorkplace: (workplaceId) => {
    switchTab("cities");
    const wp = collectAllWorkplaces().find((x) => x.id === Number(workplaceId));
    if (wp) {
      state.wpSearch = wp.name || "";
      $("wp-filter-search").value = state.wpSearch;
      renderCitiesTab();
    }
  },
  openMintTab: () => switchTab("economy"),
  openTechTab: () => switchTab("tech"),
  openWarTab: () => switchTab("war"),
  openCausalModal: (seed) => openCausalModal(seed),
  flyToWorld: (_x, _y, _zoom, label, regionId, personId, workplaceId = null) => {
    if (personId != null && regionId != null) {
      openTownModal(regionId, personId);
      return;
    }
    if (workplaceId != null) {
      window.SiltApp.openWorkplace(workplaceId);
      return;
    }
    if (regionId != null) {
      openTownModal(regionId);
      return;
    }
    if (label) {
      const l = String(label).toLowerCase();
      if ((state.techOverview?.blueprints || []).some((b) => String(b.name || "").toLowerCase().includes(l))) {
        state.techBpSearch = label;
        $("tech-bp-search").value = label;
        switchTab("tech");
        return;
      }
      if ((state.worldOverview?.seams || []).some((s) => String(s.name || "").toLowerCase().includes(l))) {
        state.seamSearch = label;
        $("seams-filter-search").value = label;
        switchTab("cities");
        return;
      }
    }
    switchTab("overview");
  },
};

// ======================== BOOT ========================

function boot() {
  wireEvents();

  const params = new URLSearchParams(location.search);
  const qsToken = params.get("token");
  if (qsToken) {
    state.token = qsToken;
    localStorage.setItem("silt_gm_token", qsToken);
  }
  if (state.token && $("input-token")) {
    $("input-token").value = state.token;
  }

  const qsTick = params.get("tick");
  if (qsTick != null && qsTick !== "" && Number.isFinite(Number(qsTick))) {
    state.replayTick = Number(qsTick);
  }

  refreshAll(true);

  // Resilient background polling fallback (4s) if WS misses or is disconnected
  state.pollTimer = setInterval(() => {
    if (state.replayTick == null && !document.hidden) {
      refreshAll(false);
    }
  }, 4000);
}

boot();
