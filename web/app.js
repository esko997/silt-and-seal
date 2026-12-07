import {
  GLOSSARY,
  explainContext,
  bindTooltips,
  showTooltipAt,
  hideTooltip,
} from "./tooltips.js";

const FACTION_PALETTE = [
  "#e59f4b",
  "#63bdb3",
  "#96bd70",
  "#d47a94",
  "#86a8e8",
  "#d6b85a",
  "#c97f55",
  "#9f8cd6",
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
  snapshotTicks: [],
  replayTick: null, // null = LIVE
  lens: "god", // "god" or "e137"
  view: "df", // "df" | "matrix" | "svg"
  overlay: "terrain", // "terrain" | "salinity" | "water" | "unrest" | "market" | "creed" | "belief"
  selectedRegionId: null,
  zoomedRegionId: null, // null = Macro World Map, number = 72x28 Local Site Zoom
  selectedCourierId: null,
  highlightedGlyphs: null, // Set<string> | null for interactive legend highlighting
  highlightRaf: null,
  crisisCycleIdx: {},
  ws: null,
  chronicleFilter: "all",
  dfLayout: { cellW: 8, cellH: 14, offX: 0, offY: 0 },
};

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

function actorColor(actorId) {
  if (!state.world || actorId == null) return "#544a3f";
  const idx = state.world.actors.findIndex((a) => a.id === actorId);
  return idx >= 0 ? FACTION_PALETTE[idx % FACTION_PALETTE.length] : "#8d8170";
}

function actorName(actorId) {
  if (!state.world || actorId == null) return "Unclaimed";
  const a = state.world.actors.find((x) => x.id === actorId);
  return a ? `${a.name} (e${a.id})` : `e${actorId}`;
}

function regionById(id) {
  if (!state.world || id == null) return null;
  return state.world.regions.find((r) => r.id === id) || null;
}

// === Visual Micro-Bars & Semantic Labels ===
function microBar(frac, valueText, semLabel, semClass, barLen = 6) {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(frac) ? frac : 0));
  const filled = Math.round(clamped * barLen);
  const glyph = `[${"█".repeat(filled)}${"░".repeat(barLen - filled)}]`;
  return `<span class="mbar"><span class="mbar-glyph sem-${semClass}">${glyph}</span><span>${esc(valueText)}</span>${semLabel ? `<span class="sem-tag sem-${semClass}">${esc(semLabel)}</span>` : ""}</span>`;
}

function foodBar(days) {
  if (days == null) return "—";
  const [lbl, cls] =
    days < 10 ? ["STARVING", "crit"] :
    days < 18 ? ["SCARCE", "warn"] :
    days < 35 ? ["TIGHT", "mid"] :
    ["AMPLE", "ok"];
  return microBar(days / 60, `${days}d`, lbl, cls, 6);
}

function unrestBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.75 ? ["REVOLT", "crit"] :
    v >= 0.50 ? ["RESTLESS", "warn"] :
    v >= 0.25 ? ["UNEASY", "mid"] :
    ["CALM", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
}

function salinityBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v >= 0.62 ? ["SCALDED", "crit"] :
    v >= 0.45 ? ["CRUSTING", "warn"] :
    v >= 0.30 ? ["BRINY", "mid"] :
    ["SWEET", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
}

function waterBar(v) {
  if (v == null) return "—";
  const [lbl, cls] =
    v <= 0.25 ? ["PARCHED", "crit"] :
    v <= 0.42 ? ["LOW", "warn"] :
    v <= 0.62 ? ["STEADY", "mid"] :
    ["RICH", "ok"];
  return microBar(v, v.toFixed(2), lbl, cls, 6);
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

function actorCurrency(actorId) {
  if (!state.world || actorId == null) return null;
  const fromTop = (state.world.currencies || []).find((c) => c.actor_id === actorId);
  if (fromTop) return fromTop;
  const a = (state.world.actors || []).find((x) => x.id === actorId);
  return a?.currency || null;
}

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
  state.zoomedRegionId = regionId;
  if (state.view !== "df") {
    state.view = "df";
  }
  updateChips();
  updateZoomBreadcrumb();
  state.asciiSite = await fetchSiteGrid(regionId);
  renderStage();
  renderInspectTab();
}

function exitSiteZoom() {
  state.zoomedRegionId = null;
  state.asciiSite = null;
  hideTooltip();
  updateChips();
  updateZoomBreadcrumb();
  renderStage();
  renderInspectTab();
}

function updateZoomBreadcrumb() {
  const bar = $("zoom-breadcrumb");
  const zBtn = $("btn-zoom-region");
  if (state.zoomedRegionId != null) {
    const r = regionById(state.zoomedRegionId);
    $("crumb-region").textContent = r ? `e${r.id} ${r.name}` : `e${state.zoomedRegionId}`;
    bar.classList.remove("hidden");
    zBtn.classList.add("active");
    zBtn.textContent = "← Back to World";
  } else {
    bar.classList.add("hidden");
    zBtn.classList.remove("active");
    zBtn.textContent = "⌖ Zoom Into Region";
  }
}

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
    state.thoughts = thoughts;
    state.couriersAll = couriersAll;
    state.chronicle = chronicle;

    if (state.lens !== "god") {
      const dqs = state.replayTick != null
        ? `?actor=${state.lens}&tick=${state.replayTick}`
        : `?actor=${state.lens}`;
      state.diff = await apiGet(`/v1/spectator/epistemic-diff${dqs}`);
    } else {
      state.diff = null;
    }

    if (state.selectedRegionId == null && world.regions.length > 0) {
      state.selectedRegionId = world.regions[0].id;
    }

    renderHeader();
    renderActivityStrip();
    renderCrisisStrip();
    updateZoomBreadcrumb();
    renderTimeline();
    renderLensDropdown();
    renderFactionStrip();
    renderStage();
    renderActiveTabs();
  } catch (err) {
    $("world-meta").textContent = `auth/connect error: ${err.message}`;
  }
}

function connectWs() {
  if (state.ws) {
    state.ws.close();
    state.ws = null;
  }
  if (!state.token) return;
  const proto = location.protocol === "https:" ? "wss" : "ws";
  const ws = new WebSocket(`${proto}://${location.host}/v1/spectator/stream?token=${encodeURIComponent(state.token)}`);
  ws.onopen = () => $("ws-dot").classList.add("live");
  ws.onclose = () => {
    $("ws-dot").classList.remove("live");
    setTimeout(() => {
      if (state.token) connectWs();
    }, 3000);
  };
  ws.onmessage = (ev) => {
    try {
      const msg = JSON.parse(ev.data);
      if (msg.type === "activity" && state.world) {
        const a = state.world.actors.find((x) => x.id === msg.activity.actor_id);
        if (a) {
          a.activity = msg.activity;
          renderActivityStrip();
          return;
        }
      }
    } catch {}
    if (state.replayTick == null) refreshAll();
  };
  state.ws = ws;
}

function renderHeader() {
  const w = state.world;
  if (!w) return;
  $("world-meta").textContent = `${w.world_id} | seed ${w.seed} | ${w.is_historical ? "HISTORICAL SNAPSHOT" : `hash ${String(w.state_hash).slice(0, 10)}`}`;
  $("tick-badge").textContent = `TICK ${w.tick}`;
  $("season-badge").textContent = String(w.season).toUpperCase().replace("_", " ");
  $("btn-pause").textContent = w.paused ? "Resume" : "Pause";
  $("sel-speed").value = String(w.tick_ms);
}

function renderActivityStrip() {
  const strip = $("activity-strip");
  if (!state.world) return;
  const pills = state.world.actors
    .filter((a) => a.active)
    .map((a) => {
      const act = a.activity;
      const st = act?.state || "idle";
      const stepStr = act?.step && act?.max_steps ? ` [${act.step}/${act.max_steps}]` : "";
      const detail = act?.detail ? ` — ${act.detail}` : "";
      const model = act?.model ? ` (${act.model})` : "";
      return `
        <span class="act-pill ${esc(st)}">
          <span class="act-dot"></span>
          <strong style="color:${actorColor(a.id)}">${esc(a.name)}</strong>
          <span>${esc(st.toUpperCase())}${esc(stepStr)}${esc(model)}${esc(detail)}</span>
        </span>`;
    })
    .join("");
  strip.innerHTML = `<span class="act-label">LIVE MINDS</span>${pills || '<span class="subline">no active actors</span>'}`;
}

const CRISIS_META = {
  scarce_food: { icon: "⚠", title: "SCARCE FOOD", tip: "Food Days", rank: 0 },
  coup_plot: { icon: "✦", title: "COUP PLOT", tip: "✦", rank: 1 },
  sovereign_default: { icon: "⊘", title: "DEFAULT", tip: "sovereign_debt", rank: 2 },
  price_spike: { icon: "$", title: "PRICE SPIKE", tip: "market_price", rank: 3 },
  refugee_flight: { icon: "☻", title: "REFUGEE", tip: "refugees", rank: 4 },
  price_fog: { icon: "?", title: "PRICE FOG", tip: "price_fog", rank: 5 },
  active_deception: { icon: "⊘", title: "ACTIVE LIES", tip: "Belief Diff", rank: 6 },
  failing_sluice: { icon: "≡", title: "SLUICE RISK", tip: "≡", rank: 7 },
  glass_storm: { icon: "⚡", title: "STORM", tip: "⚡", rank: 8 },
};

function renderCrisisStrip() {
  const strip = $("crisis-strip");
  if (!state.world) return;
  const crises = state.world.crises || [];
  if (!crises.length) {
    strip.innerHTML = `
      <span class="crisis-label" style="color:var(--olive)">CRISES</span>
      <span class="crisis-pill sev-ok">✓ BASIN STABLE — NO ACTIVE CRISES</span>
    `;
    return;
  }

  const byKind = new Map();
  for (const c of crises) {
    if (!byKind.has(c.kind)) byKind.set(c.kind, []);
    byKind.get(c.kind).push(c);
  }

  const sevRank = (s) => (s === "critical" || s === "crit" ? 0 : s === "high" || s === "warn" ? 1 : 2);
  const groups = [...byKind.entries()].sort((a, b) => {
    const ra = Math.min(...a[1].map((x) => sevRank(x.severity)));
    const rb = Math.min(...b[1].map((x) => sevRank(x.severity)));
    if (ra !== rb) return ra - rb;
    return (CRISIS_META[a[0]]?.rank ?? 9) - (CRISIS_META[b[0]]?.rank ?? 9);
  });

  const html = groups
    .map(([kind, list]) => {
      const meta = CRISIS_META[kind] || { icon: "!", title: kind.toUpperCase(), tip: "Belief Diff" };
      const worstSev = list.some((x) => x.severity === "critical" || x.severity === "crit")
        ? "critical"
        : list.some((x) => x.severity === "high" || x.severity === "warn")
        ? "high"
        : "medium";
      const noPlural = meta.title.endsWith("S") || meta.title === "SCARCE FOOD" || meta.title === "SLUICE RISK" || meta.title === "PRICE FOG";
      const label = `${meta.icon} ${list.length} ${meta.title}${list.length > 1 && !noPlural ? "S" : ""}`;
      const detailSummary = list.map((x) => x.detail).join(" | ");
      return `
        <button class="crisis-pill sev-${worstSev}" data-crisis-kind="${esc(kind)}" data-tip="${esc(meta.tip)}" data-tip-detail="${esc(detailSummary)}">
          <span>${esc(label)}</span>
          <span class="crisis-zoom-icon" data-crisis-zoom="${esc(kind)}" title="Zoom straight into region">⌖</span>
        </button>`;
    })
    .join("");

  strip.innerHTML = `<span class="crisis-label">CRISES (${crises.length})</span>${html}`;

  for (const btn of strip.querySelectorAll(".crisis-pill[data-crisis-kind]")) {
    const kind = btn.dataset.crisisKind;
    const list = byKind.get(kind) || [];
    const pickNext = () => {
      const idx = (state.crisisCycleIdx[kind] || 0) % list.length;
      state.crisisCycleIdx[kind] = idx + 1;
      return list[idx];
    };

    btn.onclick = (ev) => {
      if (!list.length) return;
      const isZoomIcon = ev.target.closest?.("[data-crisis-zoom]");
      const item = pickNext();
      state.selectedRegionId = item.region_id;
      switchTab("inspect");
      $("df-hover").textContent = `CRISIS: ${item.detail}`;
      if (isZoomIcon || ev.shiftKey) {
        enterSiteZoom(item.region_id);
      } else if (state.zoomedRegionId != null) {
        enterSiteZoom(item.region_id);
      } else {
        renderStage();
        renderInspectTab();
      }
    };

    btn.ondblclick = () => {
      if (!list.length) return;
      const item = list[((state.crisisCycleIdx[kind] || 1) - 1 + list.length) % list.length];
      enterSiteZoom(item.region_id);
    };
  }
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
  slider.max = String(ticks.length); // index == ticks.length means LIVE
  if (state.replayTick == null) {
    slider.value = String(ticks.length);
    label.textContent = `LIVE (t${state.world?.live_tick ?? state.world?.tick ?? 0})`;
    label.classList.remove("replay");
  } else {
    const idx = ticks.indexOf(state.replayTick);
    slider.value = String(idx >= 0 ? idx : ticks.length - 1);
    label.textContent = `REPLAY @ t${state.replayTick}`;
    label.classList.add("replay");
  }
}

function renderLensDropdown() {
  const sel = $("sel-lens");
  const prev = state.lens;
  const opts = [`<option value="god">God-Eye (Ground Truth)</option>`];
  for (const a of state.world.actors) {
    opts.push(`<option value="e${a.id}">Belief: ${esc(a.name)} [${esc(a.actor_kind)}]</option>`);
  }
  sel.innerHTML = opts.join("");
  sel.value = prev;
}

function renderFactionStrip() {
  const w = state.world;
  const html = w.actors
    .map((a) => {
      const sel = state.lens === `e${a.id}` ? "selected" : "";
      const exile = a.actor_kind === "exile" ? "exile" : "";
      const cur = actorCurrency(a.id);
      let curBadge = "";
      if (cur) {
        const frozen = cur.credit_frozen_until > (w.tick ?? 0);
        const cls = frozen || cur.fx_vs_salvage < 0.65
          ? "deceived"
          : cur.purity < 0.85 || (cur.debt_total || 0) > 0
          ? "stale"
          : "";
        const txt = `${cur.code} fx ${cur.fx_vs_salvage.toFixed(2)} | pur ${Math.round(cur.purity * 100)}% | debt ${Math.round(cur.debt_total || 0)}${frozen ? " FRZ" : ""}`;
        curBadge = `<span class="badge ${cls}" data-actor-id="${a.id}" data-tip="fx_rate">${esc(txt)}</span>`;
      }
      return `
        <div class="faction-card ${sel} ${exile}" data-actor="e${a.id}" data-actor-id="${a.id}">
          <span class="swatch" style="background:${actorColor(a.id)}"></span>
          <strong>${esc(a.name)}</strong>
          <span style="color:var(--muted)">${esc(a.actor_kind)} · ${a.region_count}r · ${a.policies.length}p</span>
          ${curBadge}
        </div>`;
    })
    .join("");
  $("faction-strip").innerHTML = html;
  for (const el of $("faction-strip").querySelectorAll(".faction-card")) {
    el.onclick = () => {
      const target = el.dataset.actor;
      state.lens = state.lens === target ? "god" : target;
      if (state.lens !== "god") state.overlay = "belief";
      else if (state.overlay === "belief") state.overlay = "terrain";
      updateChips();
      refreshAll();
    };
  }
}

function activeDfGrid() {
  return state.zoomedRegionId != null ? state.asciiSite : state.asciiMap;
}

function renderStage() {
  for (const v of ["df", "matrix", "svg"]) {
    $(`view-${v}`).classList.toggle("active", state.view === v);
  }
  if (state.view === "df") renderDfCanvas(performance.now());
  else if (state.view === "matrix") renderMatrixView();
  else renderSvgMap();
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
  const cw = Math.max(6, cellW);
  const ch = Math.max(10, cellH);
  const totalW = cw * grid.width;
  const totalH = ch * grid.height;
  const offX = Math.floor((rect.width - totalW) / 2);
  const offY = Math.floor((rect.height - totalH) / 2);
  state.dfLayout = { cellW: cw, cellH: ch, offX, offY };

  ctx.fillStyle = "#0e0c0a";
  ctx.fillRect(0, 0, rect.width, rect.height);

  const fontSize = Math.max(9, Math.min(cw * 1.45, ch - 2));
  ctx.font = `600 ${fontSize}px "JetBrains Mono", ui-monospace, monospace`;
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";

  const hlSet = state.highlightedGlyphs;
  const pulse = hlSet ? 0.45 + 0.55 * (0.5 + 0.5 * Math.sin(now / 190)) : 0;
  const isZoomed = state.zoomedRegionId != null;

  for (let y = 0; y < grid.height; y++) {
    const row = grid.rows[y];
    const py = offY + y * ch;
    for (let x = 0; x < grid.width; x++) {
      const cell = row[x];
      const px = offX + x * cw;
      ctx.fillStyle = cell.bg;
      ctx.fillRect(px, py, cw, ch);

      if (!isZoomed && state.selectedRegionId != null && cell.region_id === state.selectedRegionId) {
        ctx.fillStyle = "rgba(255, 242, 214, 0.08)";
        ctx.fillRect(px, py, cw, ch);
      }

      const isHl = hlSet && hlSet.has(cell.ch);
      if (isHl) {
        ctx.fillStyle = `rgba(242, 198, 77, ${(0.22 + 0.28 * pulse).toFixed(3)})`;
        ctx.fillRect(px, py, cw, ch);
      }

      if (cell.ch !== " ") {
        ctx.fillStyle = isHl ? "#fff6d6" : cell.fg;
        ctx.fillText(cell.ch, px + cw / 2, py + ch / 2 + 0.5);
      }

      if (hlSet && !isHl) {
        ctx.fillStyle = "rgba(10, 8, 6, 0.48)";
        ctx.fillRect(px, py, cw, ch);
      } else if (isHl) {
        ctx.strokeStyle = `rgba(242, 198, 77, ${(0.55 + 0.45 * pulse).toFixed(3)})`;
        ctx.lineWidth = 1.25;
        ctx.strokeRect(px + 0.5, py + 0.5, cw - 1, ch - 1);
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
    for (const d of state.diff.discrepancies) {
      if (d.entity_kind !== "region") continue;
      if (!diffByReg.has(d.entity_id)) diffByReg.set(d.entity_id, []);
      diffByReg.get(d.entity_id).push(d);
    }
  }

  const rows = w.regions
    .map((r) => {
      const diffs = diffByReg.get(r.id) || [];
      const dec = diffs.filter((d) => d.category === "deceived");
      const stale = diffs.filter((d) => d.category === "stale");
      const diffBadge = dec.length
        ? `<span class="badge deceived" data-tip="${esc(dec[0].deception?.motive || "Belief Diff")}">DEC:${dec.length} (${esc(dec[0].field)} ${fmtVal(dec[0].truth)}→${fmtVal(dec[0].believed)})</span>`
        : stale.length
        ? `<span class="badge stale" data-tip="Belief Diff">STALE:${stale.length}</span>`
        : state.lens !== "god"
        ? `<span class="badge" data-tip="Belief Diff">sync</span>`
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
        ? `<span>${popTotal}</span> <span class="badge" style="color:${cs.color}" data-tip="creed_schism">${cs.code}${minStar}</span>`
        : "—";
      const mktFp = r.market?.food_price ?? numVal(r.measured?.["market.food_price"]);
      const mktOff = r.market?.official_food_price ?? null;
      const sel = r.id === state.selectedRegionId ? "selected" : "";
      const decCls = dec.length ? "has-deceived" : "";

      return `
        <tr class="${sel} ${decCls}" data-region="${r.id}">
          <td><strong>e${r.id}</strong></td>
          <td>${esc(r.name)} ${r.governor?.plotting_coup ? '<span class="badge coup" data-tip="✦">✦</span>' : ""}</td>
          <td style="color:${actorColor(r.controller)}">${esc(actorName(r.controller).split(" (")[0])}</td>
          <td data-tip="pops">${popCell}</td>
          <td data-tip="market_price">${priceBadge(mktFp, mktOff)}</td>
          <td data-tip="Food Days">${foodBar(fd)} <span class="spark">${esc(r.spark_food || "")}</span></td>
          <td data-tip="Water Table">${waterBar(h2o)}</td>
          <td data-tip="Salinity">${salinityBar(sal)} <span class="spark warn">${esc(r.spark_salinity || "")}</span></td>
          <td data-tip="Unrest">${unrestBar(unr)} <span class="spark warn">${esc(r.spark_unrest || "")}</span></td>
          <td data-tip="Heresy">${her != null ? her.toFixed(2) : "—"}</td>
          <td>${r.symptoms.map((s) => `<span class="badge sym" data-tip="${esc(s)}">${esc(s.replace("sym:", ""))}</span>`).join("")}</td>
          <td>${diffBadge}</td>
        </tr>`;
    })
    .join("");

  $("view-matrix").innerHTML = `
    <table class="matrix-table">
      <thead>
        <tr>
          <th>ID</th><th>Region</th><th>Controller</th>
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
      state.selectedRegionId = Number(tr.dataset.region);
      renderMatrixView();
      renderInspectTab();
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
  const coords = new Map(w.regions.map((r) => [r.id, r.coords]));
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const r of w.regions) {
    minX = Math.min(minX, r.coords[0]); maxX = Math.max(maxX, r.coords[0]);
    minY = Math.min(minY, r.coords[1]); maxY = Math.max(maxY, r.coords[1]);
  }
  const pad = 65;
  svg.setAttribute("viewBox", `${minX - pad} ${minY - pad} ${maxX - minX + pad * 2} ${maxY - minY + pad * 2}`);
  const parts = [];
  for (const rt of w.routes) {
    const a = coords.get(rt.from_region), b = coords.get(rt.to_region);
    if (!a || !b) continue;
    parts.push(`<line x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}" stroke="#5e4f3d" stroke-width="2" stroke-opacity="0.7" />`);
  }
  for (const r of w.regions) {
    const [x, y] = r.coords;
    const border = r.id === state.selectedRegionId ? "#fff2d6" : actorColor(r.controller);
    parts.push(`
      <g class="region-node" data-region="${r.id}" style="cursor:pointer">
        <circle cx="${x}" cy="${y}" r="20" fill="${actorColor(r.controller)}" fill-opacity="0.32" stroke="${border}" stroke-width="2.5" />
        <text x="${x}" y="${y + 3}" text-anchor="middle" fill="#f3ead8" font-size="8.5" font-family="monospace">e${r.id}</text>
        <text x="${x}" y="${y + 32}" text-anchor="middle" fill="#cfc3ad" font-size="8.5">${esc(r.name)}</text>
      </g>`);
  }
  svg.innerHTML = parts.join("");
  for (const g of svg.querySelectorAll(".region-node")) {
    g.onclick = () => {
      state.selectedRegionId = Number(g.dataset.region);
      renderSvgMap();
      renderInspectTab();
    };
    g.ondblclick = () => {
      enterSiteZoom(Number(g.dataset.region));
    };
  }
}

function renderActiveTabs() {
  renderInspectTab();
  renderMindsTab();
  renderConspiracyTab();
  renderArchivesTab();
  renderChronicleTab();
  renderGmTab();
}

function renderInspectTab() {
  const el = $("tab-inspect");
  const w = state.world;
  if (!w) return;

  const digest = w.situation_digest || [];
  const digestCard = `
    <div class="card digest-card">
      <h3>What's Happening Right Now</h3>
      ${digest.length
        ? `<ul class="digest-list">${digest.map((b) => `<li>${esc(b)}</li>`).join("")}</ul>`
        : `<div class="empty-hint">Awaiting live situation digest…</div>`}
    </div>`;

  const r = state.selectedRegionId != null ? regionById(state.selectedRegionId) : null;
  if (!r) {
    el.innerHTML = digestCard + `<div class="empty-hint">Click any Region on the map to inspect.</div>`;
    return;
  }

  const diffs = state.diff ? state.diff.discrepancies.filter((d) => d.entity_id === r.id) : [];
  let diffCard = "";
  if (state.lens !== "god") {
    const rows = diffs
      .map((d) => `
        <tr class="cat-${esc(d.category)}">
          <td>${esc(d.field)}</td>
          <td><span class="badge ${esc(d.category)}" data-tip="Belief Diff">${esc(d.category)}</span></td>
          <td>${esc(fmtVal(d.truth))}</td>
          <td>${esc(fmtVal(d.believed))}</td>
          <td>${d.deception ? `<strong class="tip-term" data-tip="${esc(d.deception.motive)}">${esc(d.deception.motive)}</strong>: ${esc(d.deception.summary)}` : d.age_ticks != null ? `${d.age_ticks}t stale` : "blind"}</td>
        </tr>`)
      .join("");
    diffCard = `
      <div class="card">
        <h3><span class="tip-term" data-tip="Belief Diff">Truth vs. Belief</span> (${esc(state.lens)})</h3>
        ${diffs.length ? `<table class="diff-table"><thead><tr><th>Field</th><th>State</th><th>Truth</th><th>Believed</th><th>Cause</th></tr></thead><tbody>${rows}</tbody></table>` : `<div class="empty-hint">No discrepancies for ${esc(r.name)}.</div>`}
      </div>`;
  }

  const govHtml = r.governor
    ? `<div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Name</span><span>${esc(r.governor.name)} (e${r.governor.id})</span></div>
        <div class="kv-row"><span class="kv-k">Status</span><span>${r.governor.plotting_coup ? '<span class="badge coup" data-tip="✦">✦ PLOTTING COUP</span>' : "Serving"}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Loyalty">Loyalty</span><span>${loyaltyBar(r.governor.loyalty)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Greed">Greed</span><span>${riskTraitBar(r.governor.greed, "GREEDY")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Ambition">Ambition</span><span>${riskTraitBar(r.governor.ambition, "AMBITIOUS")}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Audit Fear">Audit Fear</span><span>${riskTraitBar(r.governor.audit_fear, "TERRIFIED")}</span></div>
      </div>`
    : `<div class="empty-hint">No governor appointed.</div>`;

  const fd = numVal(r.measured?.["reported_food_days"]);
  const unr = numVal(r.measured?.["unrest"]);
  const her = numVal(r.measured?.["heresy_pressure"]);
  const wt = numVal(r.hidden?.["eco.water_table"]);
  const sal = numVal(r.hidden?.["eco.salinity"]);
  const sp = numVal(r.hidden?.["eco.spore_density"]);
  const stress = numVal(r.hidden?.["eco.sluice_stress"]);
  const isZoomedHere = state.zoomedRegionId === r.id;

  // Wave 2A: POPs & Creeds cohort breakdown card
  const cohorts = r.pop_cohorts || [];
  const cs = creedShort(r.dominant_creed);
  const minPct = Math.round((r.minority_share || 0) * 100);
  const localRefs = (w.refugees || []).filter(
    (rw) => rw.origin_region === r.id || rw.dest_region === r.id
  );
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
              <td>${c.size}</td>
              <td class="${sCls}">${Math.round(c.need_survival * 100)}%</td>
              <td class="${mCls}">${c.militancy.toFixed(2)}</td>
              <td>${Math.round(c.literacy * 100)}%</td>
              <td>${c.wealth.toFixed(1)}</td>
            </tr>`;
          }).join("")}
        </tbody>
      </table>`
    : `<div class="empty-hint">No POP cohorts recorded for this region.</div>`;
  const refHtml = localRefs.length
    ? `<div style="margin-top:6px">${localRefs.map((rw) => {
        const dir = rw.origin_region === r.id
          ? `departing → ${esc(rw.dest_name || `e${rw.dest_region}`)}`
          : `arriving ← ${esc(rw.origin_name || `e${rw.origin_region}`)}`;
        return `<div class="entry-item deceived" data-tip="refugees"><strong style="color:#ff9e3d">☻ ${rw.size} ${esc(rw.profession)}</strong> (${esc(rw.creed)}) ${dir}</div>`;
      }).join("")}</div>`
    : "";
  const popsCard = `
    <div class="card" data-region="${r.id}">
      <h3><span class="tip-term" data-tip="pops">POPs &amp; Creeds</span></h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="pops">Total POP</span><span>${r.pop_total ?? 0}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="creed_schism">Creed</span><span style="color:${cs.color}">${esc(cs.label)} (${minPct}% min${minPct > 20 ? "*" : ""})</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="pops">Survival</span><span>${survivalBar(r.pop_survival)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="pops">Militancy</span><span>${militancyBar(r.pop_militancy)}</span></div>
      </div>
      ${cohortTable}
      ${refHtml}
    </div>`;

  // Wave 2A: Local Market & Currency card
  const mkt = r.market;
  const ctrlCur = actorCurrency(r.controller);
  const priceFog = mkt && Math.abs((mkt.food_price ?? 1) - (mkt.official_food_price ?? mkt.food_price ?? 1)) > 0.35;
  const mktHtml = mkt
    ? `<div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="market_price">Street $Food</span><span>${priceBadge(mkt.food_price, mkt.official_food_price)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="price_fog">Official $Food</span><span>$${(mkt.official_food_price ?? mkt.food_price).toFixed(2)} ${priceFog ? '<span class="badge deceived" data-tip="price_fog">PRICE FOG!</span>' : '<span class="badge">sync</span>'}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="market_price">$Water / $Salv</span><span>$${mkt.water_price.toFixed(2)} / $${mkt.salvage_price.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="inflation">$Spore / Inf</span><span>$${mkt.spores_price.toFixed(2)} · ${(mkt.inflation_ema * 100).toFixed(1)}%</span></div>
      </div>`
    : `<div class="empty-hint">No local market telemetry.</div>`;
  const curFrozen = ctrlCur && ctrlCur.credit_frozen_until > (w.tick ?? 0);
  const curHtml = ctrlCur
    ? `<div class="kv-grid" style="margin-top:6px" data-actor-id="${r.controller}">
        <div class="kv-row"><span class="kv-k" data-tip="fx_rate">Currency</span><span><strong>${esc(ctrlCur.code)}</strong> · FX <span class="${ctrlCur.fx_vs_salvage < 0.65 ? "sem-crit" : "sem-ok"}">${ctrlCur.fx_vs_salvage.toFixed(2)}</span></span></div>
        <div class="kv-row"><span class="kv-k" data-tip="debasement">Purity / Debase</span><span>${Math.round(ctrlCur.purity * 100)}% (${ctrlCur.debase_count}×)</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="fx_rate">Treasury / Res</span><span>${Math.round(ctrlCur.treasury_coin)} / ${Math.round(ctrlCur.salvage_reserves)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="sovereign_debt">Sovereign Debt</span><span>${Math.round(ctrlCur.debt_total || 0)} ${curFrozen ? `<span class="badge deceived" data-tip="sovereign_debt">FROZEN t${ctrlCur.credit_frozen_until}</span>` : ""}</span></div>
      </div>`
    : "";
  const marketCard = `
    <div class="card" data-region="${r.id}">
      <h3><span class="tip-term" data-tip="market_price">Local Market &amp; Currency</span></h3>
      ${mktHtml}
      ${curHtml}
    </div>`;

  el.innerHTML = `
    ${digestCard}
    <div class="card">
      <div class="card-head-row">
        <h3>${esc(r.name)} (e${r.id})</h3>
        <button class="btn accent" id="btn-inspect-zoom">${isZoomedHere ? "← Back to World" : "⌖ Zoom Into Region"}</button>
      </div>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Controller</span><span style="color:${actorColor(r.controller)}">${esc(actorName(r.controller))}</span></div>
        <div class="kv-row"><span class="kv-k">Basin / Biome</span><span>B${r.basin_id} · ${esc(r.biome_tag)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Food Days">Food Days</span><span>${foodBar(fd)}</span></div>
        <div class="kv-row"><span class="kv-k">Stocks (F/W/S)</span><span>${esc(fmtVal(r.measured?.["stocks.food"]))} / ${esc(fmtVal(r.measured?.["stocks.water"]))} / ${esc(fmtVal(r.measured?.["stocks.salvage"]))}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Unrest">Unrest</span><span>${unrestBar(unr)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Heresy">Heresy</span><span>${heresyBar(her)}</span></div>
        <div class="kv-row"><span class="kv-k">Trends (F/U)</span><span class="spark">${esc(r.spark_food || "-")} / ${esc(r.spark_unrest || "-")}</span></div>
        <div class="kv-row"><span class="kv-k">Salinity Trend</span><span class="spark warn">${esc(r.spark_salinity || "-")}</span></div>
      </div>
      <div style="margin-top:6px">
        ${r.symptoms.length ? r.symptoms.map((s) => `<span class="badge sym" data-tip="${esc(s)}">${esc(s)}</span>`).join("") : '<span class="badge">no symptoms</span>'}
      </div>
    </div>
    ${diffCard}
    ${marketCard}
    ${popsCard}
    <div class="card">
      <h3>Hidden Ecology (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="Water Table">Water Table</span><span>${waterBar(wt)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Salinity</span><span>${salinityBar(sal)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Spore Density</span><span>${sporeBar(sp)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Sluice Stress">Sluice Stress</span><span>${sluiceStressBar(stress)}</span></div>
      </div>
    </div>
    <div class="card"><h3>Governor</h3>${govHtml}</div>
    <div class="card">
      <h3>Sites &amp; Estates</h3>
      ${r.sites.map((s) => {
        const gTip = s.kind === "sluice" ? "≡" : s.kind === "archive" ? "▤" : s.kind === "shrine" ? "†" : s.kind === "ruin" || s.kind === "vault" ? "Ω" : "⌂";
        return `<div class="kv-row"><span class="kv-k" data-tip="${gTip}">${esc(s.name)} (e${s.id})</span><span>${esc(s.kind)} · ${microBar(s.integrity, s.integrity.toFixed(2), s.integrity < 0.45 ? "FAILING" : "", s.integrity < 0.45 ? "crit" : s.integrity < 0.7 ? "warn" : "ok", 5)}</span></div>`;
      }).join("")}
      <div style="height:6px"></div>
      ${r.estates.map((e) => `<div class="kv-row"><span class="kv-k">${esc(e.kind)}</span><span>L:${loyaltyBar(e.loyalty, true)} U:${microBar(e.unrest, e.unrest.toFixed(2), "", e.unrest >= 0.65 ? "crit" : e.unrest >= 0.35 ? "warn" : "ok", 4)} w:${e.wealth}</span></div>`).join("")}
    </div>
  `;

  const zBtn = $("btn-inspect-zoom");
  if (zBtn) {
    zBtn.onclick = () => {
      if (state.zoomedRegionId === r.id) exitSiteZoom();
      else enterSiteZoom(r.id);
    };
  }
}

function renderMindsTab() {
  const el = $("tab-minds");
  if (!state.world) return;
  const thoughtsHtml = state.thoughts.length
    ? state.thoughts.slice().reverse().map((t) => `
        <div class="entry-item">
          <div><strong>t${t.tick}</strong> · ${esc(actorName(t.actor_id))}</div>
          <pre>${esc(t.body)}</pre>
        </div>`).join("")
    : `<div class="empty-hint">No private thoughts yet.</div>`;

  const diplomatic = state.couriersAll.filter((c) => !c.is_bureaucratic).slice(-25).reverse();
  const couriersHtml = diplomatic.length
    ? diplomatic.map((c) => `
        <div class="entry-item ${c.payload.tampered ? "deceived" : "historic"}">
          <div>
            <strong>Courier e${c.id}</strong> (${c.active ? "IN FLIGHT" : "DELIVERED"})
            · ${esc(actorName(c.payload.claimed_sender))} → ${esc(actorName(c.payload.intended_recipient))}
            ${c.payload.tampered ? '<span class="badge deceived" data-tip="sym:seal_remelted">FORGED</span>' : ""}
          </div>
          <div style="color:var(--ochre)">${esc(c.payload.subject)}</div>
          <pre>${esc(c.payload.body)}</pre>
        </div>`).join("")
    : `<div class="empty-hint">No diplomatic couriers yet.</div>`;

  el.innerHTML = `<div class="card"><h3>Private Agent Thoughts</h3>${thoughtsHtml}</div><div class="card"><h3>Diplomatic Couriers</h3>${couriersHtml}</div>`;
}

function renderConspiracyTab() {
  const el = $("tab-conspiracy");
  const w = state.world;
  if (!w) return;

  const plotters = w.regions
    .filter((r) => r.governor?.plotting_coup)
    .map((r) => `
      <div class="entry-item deceived" data-region="${r.id}">
        <strong class="tip-term" data-tip="✦">✦ ${esc(r.governor.name)}</strong> in ${esc(r.name)} (e${r.id}) · loy=${r.governor.loyalty.toFixed(2)} amb=${r.governor.ambition.toFixed(2)}
      </div>`).join("");

  const ops = (w.operatives || [])
    .map((o) => `
      <div class="entry-item">
        <strong class="tip-term" data-tip="?">${esc(o.kind)} e${o.id}</strong> (${esc(actorName(o.owner_actor_id))}) → target e${o.target_region_id} ${o.spy_mode ? `[${esc(o.spy_mode)}]` : ""}
      </div>`).join("");

  const pairCounts = new Map();
  for (const c of state.couriersAll.filter((x) => !x.is_bureaucratic)) {
    const k = `${actorName(c.payload.claimed_sender)} → ${actorName(c.payload.intended_recipient)}`;
    pairCounts.set(k, (pairCounts.get(k) || 0) + 1);
  }
  const channels = [...pairCounts.entries()]
    .map(([k, n]) => `<div class="kv-row"><span class="kv-k">${esc(k)}</span><span>${n} letters</span></div>`)
    .join("");

  el.innerHTML = `
    <div class="card"><h3>Active Coup Plots (✦)</h3>${plotters || '<div class="empty-hint">No governors actively plotting coups.</div>'}</div>
    <div class="card"><h3>Active Spies &amp; Auditors</h3>${ops || '<div class="empty-hint">No active field operatives.</div>'}</div>
    <div class="card"><h3>Diplomatic Channels</h3>${channels || '<div class="empty-hint">No inter-faction letters yet.</div>'}</div>
  `;
}

function renderArchivesTab() {
  const el = $("tab-archives");
  const w = state.world;
  if (!w) return;
  const phys = w.physics;
  const physicsHtml = `
    <div class="card">
      <h3>Hidden World Physics (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Alkali Remedy</span><span style="color:var(--olive)">${esc(phys.alkali_remedy)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Salinity">Alkali Trap</span><span style="color:var(--crimson)">${esc(phys.alkali_aggravant)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Spore Stabilizer</span><span style="color:var(--olive)">${esc(phys.spore_stabilizer)}</span></div>
        <div class="kv-row"><span class="kv-k" data-tip="Spore Density">Blight Trigger</span><span style="color:var(--crimson)">${esc(phys.spore_blight_trigger)}</span></div>
      </div>
    </div>`;

  const archivesHtml = w.archives
    .map((a) => `
      <div class="card" data-region="${a.region_id}">
        <h3><span class="tip-term" data-tip="▤">Archive e${a.id}</span> · ${esc(actorName(a.owner))} (${a.entries.length}/${a.capacity_slots})</h3>
        ${a.entries.map((e) => `<div class="entry-item"><div><strong>${esc(e.entry_id)}</strong> · ${esc(e.title)} <span class="badge" data-tip="Clarity">cl=${e.clarity.toFixed(2)}</span></div><pre>${esc(e.rendered_body)}</pre></div>`).join("") || '<div class="empty-hint">Empty.</div>'}
      </div>`).join("");

  const policiesHtml = w.actors
    .map((a) => `
      <div class="card">
        <h3>Policies · ${esc(a.name)} (${a.policies.length}/${a.bureaucratic_capacity})</h3>
        ${a.policies.map((p) => `<div class="entry-item"><div><strong>${esc(p.name)}</strong> (p=${p.priority}, cd=${p.cooldown})</div><pre>${esc(p.source)}</pre></div>`).join("") || '<div class="empty-hint">No policies.</div>'}
      </div>`).join("");

  el.innerHTML = physicsHtml + archivesHtml + policiesHtml;
}

function renderChronicleTab() {
  const el = $("tab-chronicle");
  if (!state.world) return;
  const list = state.chronicle.slice().reverse().filter((ev) => {
    if (state.chronicleFilter === "historic") return ev.chronicle_tier === "historic";
    if (state.chronicleFilter === "notable") return ev.chronicle_tier === "historic" || ev.chronicle_tier === "notable";
    return true;
  });
  el.innerHTML = `
    <div style="display:flex;gap:6px;margin-bottom:8px">
      <button class="chip ${state.chronicleFilter === "all" ? "active" : ""}" data-cf="all">All</button>
      <button class="chip ${state.chronicleFilter === "notable" ? "active" : ""}" data-cf="notable">Notable+</button>
      <button class="chip ${state.chronicleFilter === "historic" ? "active" : ""}" data-cf="historic">Historic</button>
    </div>
    ${list.map((ev) => `<div class="entry-item ${ev.chronicle_tier === "historic" ? "historic" : ""}"><div><strong>t${ev.tick}</strong> · <span style="color:var(--ochre)">${esc(ev.kind)}</span> · e${ev.primary_entity}</div><pre>${esc(JSON.stringify(ev.payload))}</pre></div>`).join("") || '<div class="empty-hint">No events.</div>'}
  `;
  for (const b of el.querySelectorAll("[data-cf]")) {
    b.onclick = () => { state.chronicleFilter = b.dataset.cf; renderChronicleTab(); };
  }
}

function renderGmTab() {
  const el = $("tab-gm");
  const w = state.world;
  if (!w) return;
  const regOpts = w.regions.map((r) => `<option value="${r.id}">${esc(r.name)} (e${r.id})</option>`).join("");
  const actOpts = w.actors.map((a) => `<option value="${a.id}">${esc(a.name)} (e${a.id})</option>`).join("");
  el.innerHTML = `
    <div class="card">
      <h3>Spark Succession Crisis</h3>
      <div class="form-stack">
        <label>Region <select id="gm-crisis-reg">${regOpts}</select></label>
        <button id="btn-gm-crisis" class="btn danger">Trigger Crisis</button>
      </div>
    </div>
    <div class="card">
      <h3>Inject Forged Courier</h3>
      <div class="form-stack">
        <label>Claimed Sender <select id="gm-forge-from">${actOpts}</select></label>
        <label>Recipient <select id="gm-forge-to">${actOpts}</select></label>
        <label>Body <textarea id="gm-forge-body" rows="3">Your border sluices will run dry before the next season unless you yield.</textarea></label>
        <button id="btn-gm-forge" class="btn accent">Dispatch Forged Courier</button>
      </div>
    </div>
    <div id="gm-feedback" class="subline"></div>
  `;
  $("btn-gm-crisis").onclick = async () => {
    const r = await apiPost("/v1/gm/inject", { kind: "succession_crisis", region_id: Number($("gm-crisis-reg").value) });
    $("gm-feedback").textContent = r.note;
    refreshAll();
  };
  $("btn-gm-forge").onclick = async () => {
    const r = await apiPost("/v1/gm/inject", { kind: "forged_courier", from_actor: Number($("gm-forge-from").value), to_actor: Number($("gm-forge-to").value), text: $("gm-forge-body").value });
    $("gm-feedback").textContent = r.note;
    refreshAll();
  };
}

function switchTab(name) {
  for (const t of document.querySelectorAll(".tab")) t.classList.toggle("active", t.dataset.tab === name);
  for (const b of document.querySelectorAll(".tab-body")) b.classList.toggle("active", b.id === `tab-${name}`);
}

function updateChips() {
  for (const c of document.querySelectorAll(".chip[data-view]")) c.classList.toggle("active", c.dataset.view === state.view);
  for (const c of document.querySelectorAll(".chip[data-overlay]")) c.classList.toggle("active", c.dataset.overlay === state.overlay);
}

// === DF Canvas interaction (hover + CK3/Qud tooltips + click + double-click zoom) ===
$("df-canvas").onmousemove = (ev) => {
  const hit = dfCellAtEvent(ev);
  if (!hit) {
    hideTooltip();
    return;
  }
  const r = hit.cell.region_id != null ? regionById(hit.cell.region_id) : null;
  const ent = hit.cell.entity_id != null ? ` | entity e${hit.cell.entity_id}` : "";
  const hint = state.zoomedRegionId != null ? " · [Esc] back to World" : " · dbl-click to zoom";
  const econStr = r
    ? `${r.pop_total != null ? ` pop=${r.pop_total}` : ""}${r.market?.food_price != null ? ` $fd=${r.market.food_price.toFixed(2)}` : ""}`
    : "";
  $("df-hover").textContent = r
    ? `[${hit.gx},${hit.gy}] '${hit.cell.ch}' — ${r.name} (e${r.id}) · ${actorName(r.controller)} · food=${fmtVal(r.measured?.["reported_food_days"])}d sal=${fmtVal(r.hidden?.["eco.salinity"])} unr=${fmtVal(r.measured?.["unrest"])}${econStr}${ent}${hint}`
    : `[${hit.gx},${hit.gy}] wasteland`;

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
    switchTab("minds");
    renderMindsTab();
    return;
  }
  if (hit.cell.region_id != null) {
    state.selectedRegionId = hit.cell.region_id;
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

window.addEventListener("resize", () => { if (state.view === "df") renderDfCanvas(); });
window.addEventListener("keydown", (ev) => {
  if (ev.key === "Escape" && state.zoomedRegionId != null) {
    exitSiteZoom();
  }
});

// === Interactive Legend Highlighting ===
for (const item of document.querySelectorAll("#map-legend .legend-item[data-glyphs]")) {
  item.addEventListener("mouseenter", () => {
    item.classList.add("legend-active");
    state.highlightedGlyphs = new Set([...item.dataset.glyphs]);
    startHighlightLoop();
  });
  item.addEventListener("mouseleave", () => {
    item.classList.remove("legend-active");
    stopHighlightLoop();
  });
}

// === Delegated CK3/Qud Floating Tooltips for Inspector, Matrix, Crisis Strip, Legend ===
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

// === Zoom Controls ===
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

// === Controls ===
$("input-token").value = state.token;
$("btn-connect").onclick = () => {
  state.token = $("input-token").value.trim();
  localStorage.setItem("silt_gm_token", state.token);
  refreshAll();
  connectWs();
};
$("btn-pause").onclick = async () => { if (!state.world) return; await apiPost("/v1/gm/clock", { action: state.world.paused ? "resume" : "pause" }); refreshAll(); };
$("btn-step-1").onclick = async () => { await apiPost("/v1/gm/clock", { action: "step", steps: 1 }); refreshAll(); };
$("btn-step-10").onclick = async () => { await apiPost("/v1/gm/clock", { action: "step", steps: 10 }); refreshAll(); };
$("btn-step-30").onclick = async () => { await apiPost("/v1/gm/clock", { action: "step", steps: 30 }); refreshAll(); };
$("sel-speed").onchange = async (e) => { await apiPost("/v1/gm/clock", { action: "set_tick_ms", tick_ms: Number(e.target.value) }); refreshAll(); };
$("sel-lens").onchange = (e) => {
  state.lens = e.target.value;
  if (state.lens !== "god") state.overlay = "belief";
  else if (state.overlay === "belief") state.overlay = "terrain";
  updateChips();
  refreshAll();
};
$("btn-live").onclick = () => { state.replayTick = null; refreshAll(); };
$("scrub-range").oninput = (e) => {
  const idx = Number(e.target.value);
  state.replayTick = idx >= state.snapshotTicks.length ? null : state.snapshotTicks[idx];
  refreshAll();
};

for (const c of document.querySelectorAll(".chip[data-view]")) {
  c.onclick = () => { state.view = c.dataset.view; updateChips(); renderStage(); };
}
for (const c of document.querySelectorAll(".chip[data-overlay]")) {
  c.onclick = () => { state.overlay = c.dataset.overlay; updateChips(); refreshAll(); };
}
for (const t of document.querySelectorAll(".tab")) {
  t.onclick = () => switchTab(t.dataset.tab);
}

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
