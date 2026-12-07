const FACTION_PALETTE = [
  "#d88f3b",
  "#58a69e",
  "#87ab63",
  "#c66b85",
  "#7b9ad9",
  "#c4a64b",
  "#b5724c",
  "#8e7cc3",
];

const state = {
  token: localStorage.getItem("silt_gm_token") || "",
  world: null,
  diff: null,
  thoughts: [],
  couriersAll: [],
  chronicle: [],
  lens: "god", // "god" or actor_id string
  overlay: "control",
  selectedRegionId: null,
  selectedCourierId: null,
  ws: null,
  chronicleFilter: "all",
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
    const [world, thoughts, couriersAll, chronicle] = await Promise.all([
      apiGet("/v1/spectator/world"),
      apiGet("/v1/spectator/thoughts?limit=60"),
      apiGet("/v1/spectator/couriers"),
      apiGet("/v1/spectator/chronicle?limit=120"),
    ]);
    state.world = world;
    state.thoughts = thoughts;
    state.couriersAll = couriersAll;
    state.chronicle = chronicle;

    if (state.lens !== "god") {
      state.diff = await apiGet(`/v1/spectator/epistemic-diff?actor=${state.lens}`);
    } else {
      state.diff = null;
    }

    if (state.selectedRegionId == null && world.regions.length > 0) {
      state.selectedRegionId = world.regions[0].id;
    }

    renderHeader();
    renderLensDropdown();
    renderFactionStrip();
    renderMap();
    renderActiveTab();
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
  ws.onmessage = () => refreshAll();
  state.ws = ws;
}

function renderHeader() {
  const w = state.world;
  if (!w) return;
  $("world-meta").textContent = `${w.world_id} | seed ${w.seed} | hash ${w.state_hash.slice(0, 10)}`;
  $("tick-badge").textContent = `TICK ${w.tick}`;
  $("season-badge").textContent = String(w.season).toUpperCase().replace("_", " ");
  $("btn-pause").textContent = w.paused ? "Resume" : "Pause";
  $("sel-speed").value = String(w.tick_ms);
}

function renderLensDropdown() {
  const sel = $("sel-lens");
  const prev = state.lens;
  const opts = [`<option value="god">God-Eye (Ground Truth)</option>`];
  for (const a of state.world.actors) {
    opts.push(
      `<option value="e${a.id}">Belief Lens: ${esc(a.name)} [${esc(a.actor_kind)}]</option>`
    );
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
          <span style="color:var(--muted)">${esc(a.actor_kind)} · ${a.region_count} reg · ${a.policies.length} pol</span>
        </div>
      `;
    })
    .join("");
  $("faction-strip").innerHTML = html;
  for (const el of $("faction-strip").querySelectorAll(".faction-card")) {
    el.onclick = () => {
      const target = el.dataset.actor;
      state.lens = state.lens === target ? "god" : target;
      if (state.lens !== "god") state.overlay = "belief";
      updateOverlayChips();
      refreshAll();
    };
  }
}

function regionCoordMap() {
  const map = new Map();
  for (const r of state.world.regions) {
    map.set(r.id, r.coords);
  }
  return map;
}

function entityPos(loc, coords) {
  if (!loc) return null;
  if (loc.kind === "at_site" || loc.kind === "in_region") {
    return coords.get(loc.region_id) || null;
  }
  if (loc.kind === "on_route") {
    const a = coords.get(loc.from);
    const b = coords.get(loc.to);
    if (!a || !b) return a || b || null;
    const t = Math.max(0.1, Math.min(0.9, (loc.progress || 1) / Math.max(1, loc.total || 1)));
    return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
  }
  return null;
}

function renderMap() {
  const w = state.world;
  if (!w) return;
  const svg = $("world-svg");
  const coords = regionCoordMap();

  // Compute dynamic viewBox around region coords
  let minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
  for (const r of w.regions) {
    minX = Math.min(minX, r.coords[0]);
    maxX = Math.max(maxX, r.coords[0]);
    minY = Math.min(minY, r.coords[1]);
    maxY = Math.max(maxY, r.coords[1]);
  }
  const pad = 65;
  svg.setAttribute("viewBox", `${minX - pad} ${minY - pad} ${maxX - minX + pad * 2} ${maxY - minY + pad * 2}`);

  // Index epistemic diff by entity_id if Belief Lens active
  const diffByEntity = new Map();
  if (state.diff) {
    for (const d of state.diff.discrepancies) {
      if (!diffByEntity.has(d.entity_id)) diffByEntity.set(d.entity_id, []);
      diffByEntity.get(d.entity_id).push(d);
    }
  }

  const parts = [];

  // 1. Routes
  for (const rt of w.routes) {
    const a = coords.get(rt.from_region);
    const b = coords.get(rt.to_region);
    if (!a || !b) continue;
    let stroke = "#5e4f3d";
    let dash = "";
    if (rt.route_kind === "canal") stroke = "#3a7d78";
    else if (rt.route_kind === "pass") { stroke = "#7d6d5c"; dash = "5 4"; }
    else if (rt.route_kind === "spore_trail") { stroke = "#627d4a"; dash = "2 4"; }
    else if (rt.route_kind === "salt_flat") { stroke = "#918369"; dash = "8 3"; }
    const width = rt.hazard > 0.45 ? 3.2 : 2.0;
    if (rt.hazard > 0.45) stroke = "#c96242";
    parts.push(
      `<line x1="${a[0]}" y1="${a[1]}" x2="${b[0]}" y2="${b[1]}" stroke="${stroke}" stroke-width="${width}" ${dash ? `stroke-dasharray="${dash}"` : ""} stroke-opacity="0.75" />`
    );
  }

  // 2. Regions
  for (const r of w.regions) {
    const [x, y] = r.coords;
    const isSel = r.id === state.selectedRegionId;
    const diffs = diffByEntity.get(r.id) || [];
    const hasDeceived = diffs.some((d) => d.category === "deceived");
    const hasStale = diffs.some((d) => d.category === "stale");
    const allBlind = diffs.length > 0 && diffs.every((d) => d.category === "blind");

    let fill = "#231f1a";
    let opacity = 1.0;
    if (state.overlay === "control") {
      fill = r.controller ? actorColor(r.controller) : "#2e2a25";
      opacity = r.controller ? 0.34 : 0.7;
    } else if (state.overlay === "salinity") {
      const s = r.hidden?.["eco.salinity"]?.val ?? 0.2;
      fill = s > 0.55 ? "#d8c89c" : s > 0.38 ? "#9e8650" : "#30483a";
      opacity = 0.72;
    } else if (state.overlay === "water") {
      const wt = r.hidden?.["eco.water_table"]?.val ?? 0.5;
      fill = wt > 0.55 ? "#3d8c88" : wt > 0.35 ? "#6e7a56" : "#8f4e2e";
      opacity = 0.72;
    } else if (state.overlay === "unrest") {
      const u = r.measured?.["unrest"]?.val ?? 0.1;
      fill = u > 0.60 ? "#c43f3a" : u > 0.35 ? "#c98b34" : "#3a5a42";
      opacity = 0.72;
    } else if (state.overlay === "belief") {
      if (hasDeceived) { fill = "#b8322e"; opacity = 0.65; }
      else if (hasStale) { fill = "#b88d2e"; opacity = 0.48; }
      else if (allBlind) { fill = "#1b1917"; opacity = 0.45; }
      else { fill = "#355d47"; opacity = 0.50; }
    }

    const border = isSel ? "#fff2d6" : r.controller ? actorColor(r.controller) : "#574e42";
    const strokeW = isSel ? 3.2 : 2.2;

    if (hasDeceived) {
      parts.push(
        `<circle cx="${x}" cy="${y}" r="28" fill="none" stroke="#e05650" stroke-width="2.5" class="node-deceived-ring" />`
      );
    }

    parts.push(`
      <g class="region-node" data-region="${r.id}" style="cursor:pointer">
        <circle cx="${x}" cy="${y}" r="22" fill="${fill}" fill-opacity="${opacity}" stroke="${border}" stroke-width="${strokeW}" />
        <text x="${x}" y="${y + 3}" text-anchor="middle" fill="#f3ead8" font-size="8.5" font-family="monospace" font-weight="700">e${r.id}</text>
        <text x="${x}" y="${y + 34}" text-anchor="middle" fill="#cfc3ad" font-size="8.5" font-family="sans-serif">${esc(r.name)}</text>
        ${r.symptoms.length ? `<text x="${x + 18}" y="${y - 14}" fill="#e2b44c" font-size="9">▲${r.symptoms.length}</text>` : ""}
        ${r.governor?.plotting_coup ? `<text x="${x - 24}" y="${y - 14}" fill="#e05650" font-size="9">✦</text>` : ""}
      </g>
    `);
  }

  // 3. Moving Caravans, Armies, and Clickable Couriers
  for (const c of w.caravans) {
    const pos = entityPos(c.location, coords);
    if (!pos) continue;
    const [x, y] = pos;
    parts.push(
      `<polygon points="${x},${y - 14} ${x + 5},${y - 9} ${x},${y - 4} ${x - 5},${y - 9}" fill="#e2b44c" stroke="#12100d" stroke-width="1"><title>Caravan e${c.id}</title></polygon>`
    );
  }
  for (const a of w.armies) {
    const pos = entityPos(a.location, coords);
    if (!pos) continue;
    const [x, y] = pos;
    parts.push(
      `<rect x="${x - 16}" y="${y - 13}" width="9" height="9" rx="1.5" fill="#89a9d6" stroke="#12100d" stroke-width="1"><title>${esc(a.name)} (str ${a.strength})</title></rect>`
    );
  }
  for (const co of w.couriers) {
    const pos = entityPos(co.location, coords);
    if (!pos) continue;
    const [x, y] = pos;
    const fill = co.is_bureaucratic ? "#d88f3b" : "#e05650";
    parts.push(
      `<circle class="courier-dot" data-courier="${co.id}" cx="${x + 12}" cy="${y + 10}" r="5" fill="${fill}" stroke="#fff2d6" stroke-width="1.2" style="cursor:pointer"><title>Courier e${co.id}: ${esc(co.payload.subject)}</title></circle>`
    );
  }

  svg.innerHTML = parts.join("");

  for (const g of svg.querySelectorAll(".region-node")) {
    g.onclick = () => {
      state.selectedRegionId = Number(g.dataset.region);
      state.selectedCourierId = null;
      renderMap();
      renderInspectTab();
    };
  }
  for (const dot of svg.querySelectorAll(".courier-dot")) {
    dot.onclick = (ev) => {
      ev.stopPropagation();
      state.selectedCourierId = Number(dot.dataset.courier);
      switchTab("minds");
      renderMindsTab();
    };
  }
}

function renderActiveTab() {
  renderInspectTab();
  renderMindsTab();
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

  const diffs = state.diff
    ? state.diff.discrepancies.filter((d) => d.entity_id === r.id)
    : [];

  let diffCard = "";
  if (state.lens !== "god") {
    const rows = diffs
      .map(
        (d) => `
        <tr class="cat-${esc(d.category)}">
          <td>${esc(d.field)}</td>
          <td><span class="badge ${esc(d.category)}">${esc(d.category)}</span></td>
          <td>${esc(fmtVal(d.truth))}</td>
          <td>${esc(fmtVal(d.believed))}</td>
          <td>${d.deception ? `<strong>${esc(d.deception.motive)}</strong>: ${esc(d.deception.summary)}` : d.age_ticks != null ? `${d.age_ticks}t stale` : "unobserved"}</td>
        </tr>`
      )
      .join("");
    diffCard = `
      <div class="card">
        <h3>Truth vs. Belief (${esc(state.lens)})</h3>
        ${
          diffs.length
            ? `<table class="diff-table"><thead><tr><th>Field</th><th>State</th><th>Truth</th><th>Believed</th><th>Cause / Motive</th></tr></thead><tbody>${rows}</tbody></table>`
            : `<div class="empty-hint">No discrepancies for ${esc(r.name)} under this lens.</div>`
        }
      </div>
    `;
  }

  const govHtml = r.governor
    ? `
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Name</span><span>${esc(r.governor.name)} (e${r.governor.id})</span></div>
        <div class="kv-row"><span class="kv-k">Status</span><span>${r.governor.plotting_coup ? '<span class="badge coup">PLOTTING COUP</span>' : "Serving"}</span></div>
        <div class="kv-row"><span class="kv-k">Loyalty</span><span>${r.governor.loyalty.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Greed</span><span>${r.governor.greed.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Ambition</span><span>${r.governor.ambition.toFixed(2)}</span></div>
        <div class="kv-row"><span class="kv-k">Audit Fear</span><span>${r.governor.audit_fear.toFixed(2)}</span></div>
      </div>`
    : `<div class="empty-hint">No governor appointed.</div>`;

  const estatesHtml = r.estates
    .map(
      (e) =>
        `<div class="kv-row"><span class="kv-k">${esc(e.kind)}</span><span>loy=${e.loyalty.toFixed(2)} unr=${e.unrest.toFixed(2)} wlth=${e.wealth}</span></div>`
    )
    .join("");

  const sitesHtml = r.sites
    .map(
      (s) =>
        `<div class="kv-row"><span class="kv-k">${esc(s.name)} (e${s.id})</span><span>${esc(s.kind)} · int=${s.integrity.toFixed(2)}</span></div>`
    )
    .join("");

  el.innerHTML = `
    <div class="card">
      <h3>${esc(r.name)} (e${r.id})</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Controller</span><span>${esc(actorName(r.controller))}</span></div>
        <div class="kv-row"><span class="kv-k">Basin / Biome</span><span>B${r.basin_id} · ${esc(r.biome_tag)}</span></div>
        <div class="kv-row"><span class="kv-k">Food / Days</span><span>${esc(fmtVal(r.measured?.["stocks.food"]))} (${esc(fmtVal(r.measured?.["reported_food_days"]))}d)</span></div>
        <div class="kv-row"><span class="kv-k">Water / Salvage</span><span>${esc(fmtVal(r.measured?.["stocks.water"]))} / ${esc(fmtVal(r.measured?.["stocks.salvage"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Unrest / Heresy</span><span>${esc(fmtVal(r.measured?.["unrest"]))} / ${esc(fmtVal(r.measured?.["heresy_pressure"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Literacy / Gar.</span><span>${esc(fmtVal(r.measured?.["literacy"]))} / ${esc(fmtVal(r.measured?.["garrison_strength"]))}</span></div>
      </div>
      <div style="margin-top:7px">
        ${r.symptoms.length ? r.symptoms.map((s) => `<span class="badge sym">${esc(s)}</span>`).join("") : '<span class="badge">no symptoms</span>'}
      </div>
    </div>

    ${diffCard}

    <div class="card">
      <h3>Hidden Ecology (God-Eye Only)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Water Table</span><span>${esc(fmtVal(r.hidden?.["eco.water_table"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Salinity</span><span>${esc(fmtVal(r.hidden?.["eco.salinity"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Spore Density</span><span>${esc(fmtVal(r.hidden?.["eco.spore_density"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Sluice Stress</span><span>${esc(fmtVal(r.hidden?.["eco.sluice_stress"]))}</span></div>
        <div class="kv-row"><span class="kv-k">Yield Ratio</span><span>${esc(fmtVal(r.measured?.["eco.yield_ratio"]))}</span></div>
      </div>
    </div>

    <div class="card">
      <h3>Governor</h3>
      ${govHtml}
    </div>

    <div class="card">
      <h3>Sites &amp; Estates</h3>
      ${sitesHtml}
      <div style="height:6px"></div>
      ${estatesHtml}
    </div>
  `;
}

function renderMindsTab() {
  const el = $("tab-minds");
  if (!state.world) return;

  const thoughtsHtml = state.thoughts.length
    ? state.thoughts
        .slice()
        .reverse()
        .map(
          (t) => `
          <div class="entry-item">
            <div><strong>t${t.tick}</strong> · ${esc(actorName(t.actor_id))}</div>
            <pre>${esc(t.body)}</pre>
          </div>`
        )
        .join("")
    : `<div class="empty-hint">No private agent thoughts logged yet (via \`silt thought\`).</div>`;

  const diplomatic = state.couriersAll
    .filter((c) => !c.is_bureaucratic)
    .slice(-25)
    .reverse();

  const couriersHtml = diplomatic.length
    ? diplomatic
        .map((c) => {
          const cls = c.payload.tampered ? "deceived" : "historic";
          const hi = state.selectedCourierId === c.id ? " style='border-color:#fff2d6'" : "";
          return `
            <div class="entry-item ${cls}"${hi}>
              <div>
                <strong>Courier e${c.id}</strong> (${c.active ? "IN FLIGHT" : "DELIVERED"})
                · ${esc(actorName(c.payload.claimed_sender))} → ${esc(actorName(c.payload.intended_recipient))}
                ${c.payload.tampered ? '<span class="badge deceived">FORGED/ALTERED</span>' : ""}
              </div>
              <div style="color:var(--ochre)">${esc(c.payload.subject)}</div>
              <pre>${esc(c.payload.body)}</pre>
              ${c.payload.original_body ? `<div style="color:var(--crimson);margin-top:4px">Original: ${esc(c.payload.original_body)}</div>` : ""}
            </div>`;
        })
        .join("")
    : `<div class="empty-hint">No diplomatic couriers dispatched yet.</div>`;

  el.innerHTML = `
    <div class="card">
      <h3>Private Agent Thoughts</h3>
      ${thoughtsHtml}
    </div>
    <div class="card">
      <h3>Diplomatic Couriers (In-Flight &amp; Delivered)</h3>
      ${couriersHtml}
    </div>
  `;
}

function renderArchivesTab() {
  const el = $("tab-archives");
  const w = state.world;
  if (!w) return;

  const phys = w.physics;
  const physicsHtml = `
    <div class="card">
      <h3>Hidden World Physics Profile (God-Eye)</h3>
      <div class="kv-grid">
        <div class="kv-row"><span class="kv-k">Alkali Remedy</span><span style="color:var(--olive)">${esc(phys.alkali_remedy)}</span></div>
        <div class="kv-row"><span class="kv-k">Alkali Trap</span><span style="color:var(--crimson)">${esc(phys.alkali_aggravant)}</span></div>
        <div class="kv-row"><span class="kv-k">Spore Stabilizer</span><span style="color:var(--olive)">${esc(phys.spore_stabilizer)}</span></div>
        <div class="kv-row"><span class="kv-k">Blight Trigger</span><span style="color:var(--crimson)">${esc(phys.spore_blight_trigger)}</span></div>
        <div class="kv-row"><span class="kv-k">Sluice Limit</span><span>${phys.sluice_stress_threshold.toFixed(2)}</span></div>
      </div>
    </div>
  `;

  const archivesHtml = w.archives
    .map((a) => {
      const entries = a.entries
        .map(
          (e) => `
          <div class="entry-item">
            <div><strong>${esc(e.entry_id)}</strong> · ${esc(e.title)} <span class="badge">cl=${e.clarity.toFixed(2)}</span></div>
            <pre>${esc(e.rendered_body)}</pre>
          </div>`
        )
        .join("");
      return `
        <div class="card">
          <h3>Archive e${a.id} · ${esc(actorName(a.owner))} (${a.entries.length}/${a.capacity_slots})</h3>
          ${entries || '<div class="empty-hint">Empty archive.</div>'}
        </div>`;
    })
    .join("");

  const policiesHtml = w.actors
    .map((a) => {
      const list = a.policies
        .map(
          (p) => `
          <div class="entry-item">
            <div><strong>${esc(p.name)}</strong> (prio=${p.priority}, cd=${p.cooldown})</div>
            <pre>${esc(p.source)}</pre>
          </div>`
        )
        .join("");
      return `
        <div class="card">
          <h3>Policies · ${esc(a.name)} (${a.policies.length}/${a.bureaucratic_capacity})</h3>
          ${list || '<div class="empty-hint">No standing policies installed.</div>'}
        </div>`;
    })
    .join("");

  el.innerHTML = physicsHtml + archivesHtml + policiesHtml;
}

function renderChronicleTab() {
  const el = $("tab-chronicle");
  if (!state.world) return;
  const list = state.chronicle
    .slice()
    .reverse()
    .filter((ev) => {
      if (state.chronicleFilter === "historic") return ev.chronicle_tier === "historic";
      if (state.chronicleFilter === "notable") return ev.chronicle_tier === "historic" || ev.chronicle_tier === "notable";
      return true;
    });

  const items = list
    .map(
      (ev) => `
      <div class="entry-item ${ev.chronicle_tier === "historic" ? "historic" : ""}">
        <div><strong>t${ev.tick}</strong> · <span style="color:var(--ochre)">${esc(ev.kind)}</span> · e${ev.primary_entity} <span class="badge">${esc(ev.chronicle_tier)}</span></div>
        <pre>${esc(JSON.stringify(ev.payload))}</pre>
      </div>`
    )
    .join("");

  el.innerHTML = `
    <div style="display:flex;gap:6px;margin-bottom:8px">
      <button class="chip ${state.chronicleFilter === "all" ? "active" : ""}" data-cf="all">All</button>
      <button class="chip ${state.chronicleFilter === "notable" ? "active" : ""}" data-cf="notable">Notable+</button>
      <button class="chip ${state.chronicleFilter === "historic" ? "active" : ""}" data-cf="historic">Historic Only</button>
    </div>
    ${items || '<div class="empty-hint">No chronicle events yet.</div>'}
  `;

  for (const b of el.querySelectorAll("[data-cf]")) {
    b.onclick = () => {
      state.chronicleFilter = b.dataset.cf;
      renderChronicleTab();
    };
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
      <h3>Spark Succession Crisis / Unrest</h3>
      <div class="form-stack">
        <label>Target Region <select id="gm-crisis-reg">${regOpts}</select></label>
        <button id="btn-gm-crisis" class="btn danger">Trigger Succession Crisis</button>
      </div>
    </div>

    <div class="card">
      <h3>Inject Forged Diplomatic Courier</h3>
      <div class="form-stack">
        <label>Claimed Sender <select id="gm-forge-from">${actOpts}</select></label>
        <label>Recipient <select id="gm-forge-to">${actOpts}</select></label>
        <label>Forged Letter Body <textarea id="gm-forge-body" rows="3">Border scouts report your granaries are empty; surrender the sluice pass at once.</textarea></label>
        <button id="btn-gm-forge" class="btn accent">Dispatch Forged Courier</button>
      </div>
    </div>

    <div class="card">
      <h3>Inject Custom Chronicle Event</h3>
      <div class="form-stack">
        <label>Event Kind <input id="gm-ev-kind" value="drought" /></label>
        <label>Region <select id="gm-ev-reg">${regOpts}</select></label>
        <label>Note <input id="gm-ev-text" value="A red alkali storm sweeps across the basin." /></label>
        <button id="btn-gm-ev" class="btn">Inject Event</button>
      </div>
    </div>
    <div id="gm-feedback" class="subline"></div>
  `;

  $("btn-gm-crisis").onclick = async () => {
    const res = await apiPost("/v1/gm/inject", {
      kind: "succession_crisis",
      region_id: Number($("gm-crisis-reg").value),
    });
    $("gm-feedback").textContent = res.note;
    refreshAll();
  };
  $("btn-gm-forge").onclick = async () => {
    const res = await apiPost("/v1/gm/inject", {
      kind: "forged_courier",
      from_actor: Number($("gm-forge-from").value),
      to_actor: Number($("gm-forge-to").value),
      text: $("gm-forge-body").value,
    });
    $("gm-feedback").textContent = res.note;
    refreshAll();
  };
  $("btn-gm-ev").onclick = async () => {
    const res = await apiPost("/v1/gm/inject", {
      kind: $("gm-ev-kind").value || "rumor",
      region_id: Number($("gm-ev-reg").value),
      text: $("gm-ev-text").value,
    });
    $("gm-feedback").textContent = res.note;
    refreshAll();
  };
}

function switchTab(name) {
  for (const t of document.querySelectorAll(".tab")) {
    t.classList.toggle("active", t.dataset.tab === name);
  }
  for (const b of document.querySelectorAll(".tab-body")) {
    b.classList.toggle("active", b.id === `tab-${name}`);
  }
}

function updateOverlayChips() {
  for (const c of document.querySelectorAll(".chip[data-overlay]")) {
    c.classList.toggle("active", c.dataset.overlay === state.overlay);
  }
}

// Wire controls
$("input-token").value = state.token;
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
  else if (state.overlay === "belief") state.overlay = "control";
  updateOverlayChips();
  refreshAll();
};

for (const c of document.querySelectorAll(".chip[data-overlay]")) {
  c.onclick = () => {
    state.overlay = c.dataset.overlay;
    updateOverlayChips();
    renderMap();
  };
}
for (const t of document.querySelectorAll(".tab")) {
  t.onclick = () => switchTab(t.dataset.tab);
}

// Support ?token=... query parameter for quick one-click bookmarking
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
