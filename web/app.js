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
  diff: null,
  thoughts: [],
  couriersAll: [],
  chronicle: [],
  snapshotTicks: [],
  replayTick: null, // null = LIVE
  lens: "god", // "god" or "e137"
  view: "df", // "df" | "matrix" | "svg"
  overlay: "terrain", // "terrain" | "salinity" | "water" | "unrest" | "belief"
  selectedRegionId: null,
  selectedCourierId: null,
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

    const [world, asciiMap, snaps, thoughts, couriersAll, chronicle] = await Promise.all([
      apiGet(`/v1/spectator/world${tickQs}`),
      apiGet(`/v1/spectator/ascii-map?${mapParams.toString()}`),
      apiGet("/v1/spectator/snapshots"),
      apiGet("/v1/spectator/thoughts?limit=60"),
      apiGet("/v1/spectator/couriers"),
      apiGet("/v1/spectator/chronicle?limit=140"),
    ]);

    state.world = world;
    state.asciiMap = asciiMap;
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
      return `
        <div class="faction-card ${sel} ${exile}" data-actor="e${a.id}">
          <span class="swatch" style="background:${actorColor(a.id)}"></span>
          <strong>${esc(a.name)}</strong>
          <span style="color:var(--muted)">${esc(a.actor_kind)} · ${a.region_count}r · ${a.policies.length}p</span>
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

function renderStage() {
  for (const v of ["df", "matrix", "svg"]) {
    $(`view-${v}`).classList.toggle("active", state.view === v);
  }
  if (state.view === "df") renderDfCanvas();
  else if (state.view === "matrix") renderMatrixView();
  else renderSvgMap();
}

function renderDfCanvas() {
  const grid = state.asciiMap;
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

  for (let y = 0; y < grid.height; y++) {
    const row = grid.rows[y];
    const py = offY + y * ch;
    for (let x = 0; x < grid.width; x++) {
      const cell = row[x];
      const px = offX + x * cw;
      ctx.fillStyle = cell.bg;
      ctx.fillRect(px, py, cw, ch);

      if (state.selectedRegionId != null && cell.region_id === state.selectedRegionId) {
        ctx.fillStyle = "rgba(255, 242, 214, 0.08)";
        ctx.fillRect(px, py, cw, ch);
      }

      if (cell.ch !== " ") {
        ctx.fillStyle = cell.fg;
        ctx.fillText(cell.ch, px + cw / 2, py + ch / 2 + 0.5);
      }
    }
  }
}

function dfCellAtEvent(ev) {
  const grid = state.asciiMap;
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
        ? `<span class="badge deceived">DEC:${dec.length} (${esc(dec[0].field)} ${fmtVal(dec[0].truth)}→${fmtVal(dec[0].believed)})</span>`
        : stale.length
        ? `<span class="badge stale">STALE:${stale.length}</span>`
        : state.lens !== "god"
        ? `<span class="badge">sync</span>`
        : "—";

      const fd = fmtVal(r.measured?.["reported_food_days"]);
      const h2o = fmtVal(r.hidden?.["eco.water_table"]);
      const sal = fmtVal(r.hidden?.["eco.salinity"]);
      const unr = r.measured?.["unrest"]?.val ?? 0;
      const her = fmtVal(r.measured?.["heresy_pressure"]);
      const sel = r.id === state.selectedRegionId ? "selected" : "";
      const decCls = dec.length ? "has-deceived" : "";

      return `
        <tr class="${sel} ${decCls}" data-region="${r.id}">
          <td><strong>e${r.id}</strong></td>
          <td>${esc(r.name)} ${r.governor?.plotting_coup ? '<span class="badge coup">✦</span>' : ""}</td>
          <td style="color:${actorColor(r.controller)}">${esc(actorName(r.controller).split(" (")[0])}</td>
          <td>${fd}d <span class="spark">${esc(r.spark_food || "")}</span></td>
          <td>${h2o}</td>
          <td>${sal} <span class="spark warn">${esc(r.spark_salinity || "")}</span></td>
          <td>${unr.toFixed(2)} <span class="spark warn">${esc(r.spark_unrest || "")}</span></td>
          <td>${her}</td>
          <td>${r.symptoms.map((s) => `<span class="badge sym">${esc(s.replace("sym:", ""))}</span>`).join("")}</td>
          <td>${diffBadge}</td>
        </tr>`;
    })
    .join("");

  $("view-matrix").innerHTML = `
    <table class="matrix-table">
      <thead>
        <tr>
          <th>ID</th><th>Region</th><th>Controller</th><th>Food(d) Trend</th>
          <th>H2O</th><th>Salinity Trend</th><th>Unrest Trend</th><th>Her</th>
          <th>Symptoms</th><th>Truth → Belief</th>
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
  if (!w || state.selectedRegionId == null) return;
  const r = w.regions.find((x) => x.id === state.selectedRegionId);
  if (!r) return;

  const diffs = state.diff ? state.diff.discrepancies.filter((d) => d.entity_id === r.id) : [];
  let diffCard = "";
  if (state.lens !== "god") {
    const rows = diffs
      .map((d) => `
        <tr class="cat-${esc(d.category)}">
          <td>${esc(d.field)}</td>
          <td><span class="badge ${esc(d.category)}">${esc(d.category)}</span></td>
          <td>${esc(fmtVal(d.truth))}</td>
          <td>${esc(fmtVal(d.believed))}</td>
          <td>${d.deception ? `<strong>${esc(d.deception.motive)}</strong>: ${esc(d.deception.summary)}` : d.age_ticks != null ? `${d.age_ticks}t stale` : "blind"}</td>
        </tr>`)
      .join("");
    diffCard = `
      <div class="card">
        <h3>Truth vs. Belief (${esc(state.lens)})</h3>
        ${diffs.length ? `<table class="diff-table"><thead><tr><th>Field</th><th>State</th><th>Truth</th><th>Believed</th><th>Cause</th></tr></thead><tbody>${rows}</tbody></table>` : `<div class="empty-hint">No discrepancies for ${esc(r.name)}.</div>`}
      </div>`;
  }

  const govHtml = r.governor
    ? `<div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Name</span><span>${esc(r.governor.name)} (e${r.governor.id})</span></div>
        <div class="kv-row"><span class="kv-k">Status</span><span>${r.governor.plotting_coup ? '<span class="badge coup">PLOTTING COUP</span>' : "Serving"}</span></div>
        <div class="kv-row"><span class="kv-k">Loyalty</span><span>${r.governor.loyalty.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Greed</span><span>${r.governor.greed.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Ambition</span><span>${r.governor.ambition.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Audit Fear</span><span>${r.governor.audit_fear.toFixed(2)}</span></div>
      </div>`
    : `<div class="empty-hint">No governor appointed.</div>`;

  el.innerHTML = `
    <div class="card">
      <h3>${esc(r.name)} (e${r.id})</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Controller</span><span>${esc(actorName(r.controller))}</span></div>
        <div class="kv-row"><span class="kv-k">Basin / Biome</span><span>B${r.basin_id} · ${esc(r.biome_tag)}</span></div>
        <div class="kv-row"><span class="kv-k">Food / Days</span><span>${esc(fmtVal(r.measured?.["stocks.food"]))} (${esc(fmtVal(r.measured?.["reported_food_days"]))}d)</span></div>
        <div class="kv-row"><span class="kv-k">Water / Salvage</span><span>${esc(fmtVal(r.measured?.["stocks.water"]))} / ${esc(fmtVal(r.measured?.["stocks.salvage"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Unrest / Heresy</span><span>${esc(fmtVal(r.measured?.["unrest"]))} / ${esc(fmtVal(r.measured?.["heresy_pressure"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Trends (F/U/S)</span><span class="spark">${esc(r.spark_food || "-")} / ${esc(r.spark_unrest || "-")}</span></div>
      </div>
      <div style="margin-top:6px">
        ${r.symptoms.length ? r.symptoms.map((s) => `<span class="badge sym">${esc(s)}</span>`).join("") : '<span class="badge">no symptoms</span>'}
      </div>
    </div>
    ${diffCard}
    <div class="card">
      <h3>Hidden Ecology (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Water Table</span><span>${esc(fmtVal(r.hidden?.["eco.water_table"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Salinity</span><span>${esc(fmtVal(r.hidden?.["eco.salinity"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Spore Density</span><span>${esc(fmtVal(r.hidden?.["eco.spore_density"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Sluice Stress</span><span>${esc(fmtVal(r.hidden?.["eco.sluice_stress"]))}</span></div>
      </div>
    </div>
    <div class="card"><h3>Governor</h3>${govHtml}</div>
    <div class="card">
      <h3>Sites &amp; Estates</h3>
      ${r.sites.map((s) => `<div class="kv-row"><span class="kv-k">${esc(s.name)} (e${s.id})</span><span>${esc(s.kind)} · int=${s.integrity.toFixed(2)}</span></div>`).join("")}
      <div style="height:5px"></div>
      ${r.estates.map((e) => `<div class="kv-row"><span class="kv-k">${esc(e.kind)}</span><span>loy=${e.loyalty.toFixed(2)} unr=${e.unrest.toFixed(2)} wlth=${e.wealth}</span></div>`).join("")}
    </div>
  `;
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
            ${c.payload.tampered ? '<span class="badge deceived">FORGED</span>' : ""}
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
      <div class="entry-item deceived">
        <strong>✦ ${esc(r.governor.name)}</strong> in ${esc(r.name)} (e${r.id}) · loy=${r.governor.loyalty.toFixed(2)} amb=${r.governor.ambition.toFixed(2)}
      </div>`).join("");

  const ops = (w.operatives || [])
    .map((o) => `
      <div class="entry-item">
        <strong>${esc(o.kind)} e${o.id}</strong> (${esc(actorName(o.owner_actor_id))}) → target e${o.target_region_id} ${o.spy_mode ? `[${esc(o.spy_mode)}]` : ""}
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
        <div class="kv-row"><span class="kv-k">Alkali Remedy</span><span style="color:var(--olive)">${esc(phys.alkali_remedy)}</span></div>
        <div class="kv-row"><span class="kv-k">Alkali Trap</span><span style="color:var(--crimson)">${esc(phys.alkali_aggravant)}</span></div>
        <div class="kv-row"><span class="kv-k">Spore Stabilizer</span><span style="color:var(--olive)">${esc(phys.spore_stabilizer)}</span></div>
        <div class="kv-row"><span class="kv-k">Blight Trigger</span><span style="color:var(--crimson)">${esc(phys.spore_blight_trigger)}</span></div>
      </div>
    </div>`;

  const archivesHtml = w.archives
    .map((a) => `
      <div class="card">
        <h3>Archive e${a.id} · ${esc(actorName(a.owner))} (${a.entries.length}/${a.capacity_slots})</h3>
        ${a.entries.map((e) => `<div class="entry-item"><div><strong>${esc(e.entry_id)}</strong> · ${esc(e.title)} <span class="badge">cl=${e.clarity.toFixed(2)}</span></div><pre>${esc(e.rendered_body)}</pre></div>`).join("") || '<div class="empty-hint">Empty.</div>'}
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

// Canvas interaction (hover + click)
$("df-canvas").onmousemove = (ev) => {
  const hit = dfCellAtEvent(ev);
  if (!hit) return;
  const r = hit.cell.region_id != null ? state.world?.regions.find((x) => x.id === hit.cell.region_id) : null;
  const ent = hit.cell.entity_id != null ? ` | entity e${hit.cell.entity_id}` : "";
  $("df-hover").textContent = r
    ? `[${hit.gx},${hit.gy}] '${hit.cell.ch}' — ${r.name} (e${r.id}) · ${actorName(r.controller)} · food=${fmtVal(r.measured?.["reported_food_days"])}d sal=${fmtVal(r.hidden?.["eco.salinity"])} unr=${fmtVal(r.measured?.["unrest"])}${ent}`
    : `[${hit.gx},${hit.gy}] wasteland`;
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
window.addEventListener("resize", () => { if (state.view === "df") renderDfCanvas(); });

// Controls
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
