// Pillar 4: Illustrated Valley Chronicle Storybook ([📖 TALE]) & 1-Click Self-Contained HTML Export
// Exposes window.SiltTale = { open, close, exportHtml, isOpen }
(function () {
  "use strict";

  const state = {
    open: false,
    loading: false,
    activeSection: "all", // "all" | "dispatches" | "citizens" | "pathogens" | "scars" | "letters"
    model: null,
    lastError: null,
    wired: false,
  };

  function escapeHtml(s) {
    return String(s ?? "")
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;")
      .replaceAll("'", "&#39;");
  }

  function fmtInt(n) {
    const v = Number(n);
    if (!Number.isFinite(v)) return "0";
    return Math.round(v).toLocaleString("en-US");
  }

  function toPct100(val, maxScale) {
    if (typeof val === "boolean") return val ? 100 : 0;
    const n = Number(val);
    if (!Number.isFinite(n) || n <= 0) return 0;
    if (maxScale === 255) {
      return Math.max(0, Math.min(100, Math.round(n / 2.55)));
    }
    if (n > 0 && n < 1) {
      return Math.max(1, Math.min(100, Math.round(n * 100)));
    }
    return Math.max(0, Math.min(100, Math.round(n)));
  }

  function healthToPct(c) {
    if (c && c.health_pct != null && Number.isFinite(Number(c.health_pct))) {
      return Math.max(0, Math.min(100, Math.round(Number(c.health_pct))));
    }
    const raw = Number(c?.health ?? 200);
    if (!Number.isFinite(raw)) return 80;
    // Biological Person.health is u8 (0..255); handle 0..1 float gracefully too
    if (raw > 0 && raw <= 1) return Math.round(raw * 100);
    if (raw > 100) return Math.max(0, Math.min(100, Math.round(raw / 2.55)));
    // Values <= 100 on 0..255 scale still scale accurately with /2.55 unless explicit pct flag exists
    if (c && c._healthIsPct) return Math.max(0, Math.min(100, Math.round(raw)));
    return Math.max(0, Math.min(100, Math.round(raw / 2.55)));
  }

  function fmtSeason(raw) {
    return String(raw || "dry")
      .replaceAll("_", " ")
      .replace(/([a-z])([A-Z])/g, "$1 $2")
      .trim()
      .toUpperCase();
  }

  function computeEraLabel(tick, explicitEra) {
    if (explicitEra && String(explicitEra).trim()) return String(explicitEra).trim();
    const year = Math.floor(Math.max(0, Number(tick || 0)) / 120) + 1;
    if (year <= 1) return "First Silt Reckoning";
    if (year <= 3) return "Era of the Dry Sluices";
    if (year <= 6) return "Era of Amber Spores";
    return "Late Basin Era";
  }

  const SCAR_LABELS = {
    collapsed_aquifer: { icon: "☈", label: "Collapsed Aquifer", effect: "−Aquifer Ceiling · Dry Chasm", cls: "scar-aquifer" },
    salt_sinkhole: { icon: "❖", label: "Salt Sinkhole", effect: "+Baseline Salinity · Subsidence Crater", cls: "scar-salt" },
    vitrified_pass: { icon: "▲", label: "Vitrified Pass", effect: "+Route Hazard · Fused Glass Spires", cls: "scar-glass" },
    scorched_scriptorium: { icon: "🔥", label: "Scorched Scriptorium", effect: "−Archive Capacity · Burned Vault", cls: "scar-scorch" },
  };

  function getScarMeta(kind) {
    const k = String(kind || "")
      .replace(/([a-z])([A-Z])/g, "$1_$2")
      .toLowerCase();
    return SCAR_LABELS[k] || {
      icon: "☈",
      label: String(kind || "World Scar").replaceAll("_", " "),
      effect: "Permanent Basin Scar",
      cls: "scar-aquifer",
    };
  }

  const TENET_NAMES = {
    refuses_canal_tax: "Refuses Canal Tax",
    hoards_spores: "Hoards Spores",
    protects_archives: "Protects Archives",
    pacifist_levy: "Pacifist Levy",
    zealous_militia: "Zealous Militia",
    black_market_guild: "Black Market Guild",
  };

  function fmtTenet(t) {
    const k = String(t || "")
      .replace(/([a-z])([A-Z])/g, "$1_$2")
      .toLowerCase();
    return TENET_NAMES[k] || String(t || "Tenet").replaceAll("_", " ");
  }

  function getFallbackState() {
    if (window.SiltApp && typeof window.SiltApp.getSnapshotFallback === "function") {
      try {
        return window.SiltApp.getSnapshotFallback() || {};
      } catch {}
    }
    const raw = window.__SILT_STATE__ || {};
    return {
      world: raw.world || null,
      chronicle: raw.chronicle || raw.chronicles || [],
      dispatches: raw.dispatches || [],
      couriersAll: raw.couriersAll || [],
      townDetail: raw.townDetail || null,
      replayTick: raw.replayTick ?? null,
    };
  }

  function getApiHeaders() {
    if (window.SiltApp && typeof window.SiltApp.getApiHeaders === "function") {
      try {
        return window.SiltApp.getApiHeaders() || {};
      } catch {}
    }
    const token = window.__SILT_STATE__?.token || localStorage.getItem("silt_gm_token") || "";
    return token ? { Authorization: `Bearer ${token}` } : {};
  }

  function normalizeModel(apiData, fallback, sourceLabel) {
    const d = apiData && typeof apiData === "object" ? apiData : {};
    const w = fallback?.world || {};
    const header = d.header || d.meta || d.summary || {};

    const regionNameMap = new Map();
    for (const r of w.regions || []) {
      if (r && r.id != null) regionNameMap.set(Number(r.id), r.name || `e${r.id}`);
    }
    for (const r of d.regions || d.towns || []) {
      if (r && r.id != null) regionNameMap.set(Number(r.id), r.name || `e${r.id}`);
    }
    const resolveRegionName = (rid, explicit) => {
      if (explicit && String(explicit).trim()) return String(explicit).trim();
      if (rid == null) return "The Basin";
      return regionNameMap.get(Number(rid)) || `Region e${rid}`;
    };

    const actorNameMap = new Map();
    for (const a of w.actors || []) {
      if (a && a.id != null) actorNameMap.set(Number(a.id), a.name || `e${a.id}`);
    }
    for (const a of d.actors || d.factions || []) {
      if (a && a.id != null) actorNameMap.set(Number(a.id), a.name || `e${a.id}`);
    }
    const resolveActorName = (aid, explicit) => {
      if (explicit && String(explicit).trim()) return String(explicit).trim();
      if (aid == null) return "Unknown Court";
      return actorNameMap.get(Number(aid)) || `House e${aid}`;
    };

    const tick = Number(d.tick ?? header.tick ?? w.tick ?? 0);
    const season = fmtSeason(d.season ?? header.season ?? w.season ?? "dry");
    const year = Number(d.year ?? header.year ?? (Math.floor(Math.max(0, tick) / 120) + 1));
    const era = computeEraLabel(tick, d.era ?? header.era ?? d.era_name);
    const seed = d.seed ?? header.seed ?? w.seed ?? "—";

    // 1. Dispatches
    const rawDispatches =
      (Array.isArray(d.dispatches) && d.dispatches) ||
      (Array.isArray(d.chronicle_dispatches) && d.chronicle_dispatches) ||
      (Array.isArray(fallback.dispatches) && fallback.dispatches.length ? fallback.dispatches : null) ||
      (Array.isArray(w.chronicle_dispatches) ? w.chronicle_dispatches : []);

    const dispatches = rawDispatches
      .filter(Boolean)
      .map((item) => ({
        id: item.id ?? null,
        from_tick: item.from_tick ?? item.start_tick ?? item.tick ?? null,
        to_tick: item.to_tick ?? item.end_tick ?? item.tick ?? null,
        headline: item.headline || item.title || "Valley Dispatch",
        body: item.body || item.prose || item.summary || "",
        bullets: Array.isArray(item.bullets) ? item.bullets : [],
        tags: Array.isArray(item.tags) ? item.tags : [],
        model: item.model || "",
        spotlight_region: item.spotlight_region ?? item.region_id ?? null,
        spotlight_region_name: resolveRegionName(item.spotlight_region ?? item.region_id, item.spotlight_region_name),
      }))
      .sort((a, b) => (b.to_tick ?? b.from_tick ?? 0) - (a.to_tick ?? a.from_tick ?? 0));

    // Historic event fallback when no chronicler dispatches exist yet
    const rawEvents =
      (Array.isArray(d.historic_events) && d.historic_events) ||
      (Array.isArray(d.events) && d.events) ||
      (Array.isArray(fallback.chronicle) && fallback.chronicle.length ? fallback.chronicle : null) ||
      (Array.isArray(w.recent_events) ? w.recent_events : []);
    const fallbackEvents = rawEvents
      .filter((ev) => ev && (ev.narration || ev.summary || ev.kind))
      .slice()
      .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0))
      .slice(0, 12);

    // 2. Notable Living Citizens
    let rawCitizens =
      (Array.isArray(d.notable_citizens) && d.notable_citizens) ||
      (Array.isArray(d.citizens) && d.citizens) ||
      (Array.isArray(d.biographies) && d.biographies) ||
      (Array.isArray(d.people) && d.people) ||
      [];

    if (!rawCitizens.length) {
      const collected = [];
      const seenPids = new Set();
      // Pull from currently loaded townDetail first
      const td = fallback.townDetail;
      if (td && Array.isArray(td.people)) {
        const sortedTownPeople = td.people.slice().sort((a, b) => {
          const score = (p) => {
            let sc = 0;
            const rl = String(p.role || "").toLowerCase();
            if (rl.includes("heal") || rl.includes("eld") || rl.includes("scrib")) sc += 30;
            if (rl.includes("build") || rl.includes("guard")) sc += 18;
            if ((p.journal || []).length) sc += 20;
            if ((p.skill || 0) >= 60) sc += 15;
            if (String(p.infection_stage || "").toLowerCase() === "symptomatic") sc += 25;
            return sc;
          };
          return score(b) - score(a) || (a.id ?? 0) - (b.id ?? 0);
        });
        for (const p of sortedTownPeople.slice(0, 12)) {
          seenPids.add(p.id);
          collected.push({
            ...p,
            region_id: p.region_id ?? td.region_id,
            region_name: resolveRegionName(p.region_id ?? td.region_id, td.region_name),
          });
        }
      }
      // Include governors/officials linked to living person_id
      for (const r of w.regions || []) {
        const offs = [];
        if (r.governor) offs.push({ ...r.governor, office: r.governor.office || "Governor" });
        for (const o of r.officials || []) {
          if (!r.governor || o.id !== r.governor.id) offs.push(o);
        }
        for (const o of offs) {
          if (o.person_id != null && !seenPids.has(o.person_id)) {
            seenPids.add(o.person_id);
            collected.push({
              id: o.person_id,
              person_id: o.person_id,
              name: o.name,
              role: String(o.office || "Governor").replaceAll("_", " "),
              region_id: r.id,
              region_name: r.name,
              age_seasons: null,
              mood: Math.round(((o.loyalty ?? 0.6) - 0.5) * 100),
              health: 220,
              fsm_state: o.plotting_coup ? "plotting_coup" : "governing_hold",
              journal: (o.memories || []).slice(-3).map((m) => ({
                tick: m.tick,
                text: m.summary || m.kind,
              })),
            });
          }
        }
      }
      rawCitizens = collected;
    }

    const citizens = rawCitizens.filter(Boolean).map((c) => {
      const pid = c.person_id ?? c.id ?? null;
      const rid = c.region_id ?? c.town_id ?? null;
      const rawJournal = c.journal || c.diary || c.recent_diary || c.diary_lines || [];
      const diary = (Array.isArray(rawJournal) ? rawJournal : [])
        .map((line) => {
          if (typeof line === "string") return { tick: null, text: line };
          return {
            tick: line.tick ?? null,
            text: line.text || line.summary || line.entry || line.message || "",
          };
        })
        .filter((x) => x.text)
        .slice(-5)
        .reverse();

      return {
        person_id: pid != null ? Number(pid) : null,
        name: c.name || (pid != null ? `Citizen #${pid}` : "Unnamed Resident"),
        vocation: String(c.vocation || c.role || c.office || "Resident").replaceAll("_", " "),
        title_badge: c.title || c.notable_reason || (c.is_governor ? "Governor" : ""),
        region_id: rid != null ? Number(rid) : null,
        region_name: resolveRegionName(rid, c.region_name || c.town_name || c.town),
        age_seasons: c.age_seasons ?? c.age ?? null,
        creed: c.creed || "",
        mood: Math.max(-100, Math.min(100, Math.round(Number(c.mood ?? 0)))),
        health_pct: healthToPct(c),
        fsm_state: String(c.fsm_state || c.activity || "idle").replaceAll("_", " "),
        infection_strain: Number(c.infection_strain ?? 0),
        infection_stage: String(c.infection_stage || "healthy"),
        skill: c.skill != null ? Number(c.skill) : null,
        diary,
      };
    });

    // 3. Pathogen Strains
    const rawStrains =
      (Array.isArray(d.pathogen_strains) && d.pathogen_strains) ||
      (Array.isArray(d.pathogens) && d.pathogens) ||
      (Array.isArray(d.strains) && d.strains) ||
      (Array.isArray(w.pathogen_strains) ? w.pathogen_strains : []);

    const strains = rawStrains.filter(Boolean).map((s) => {
      const parentRaw = s.parent_strain ?? s.parent_id ?? null;
      const parentId = parentRaw != null && Number(parentRaw) > 0 ? Number(parentRaw) : null;
      return {
        id: Number(s.id ?? 0),
        name: s.name || `Strain #${s.id ?? "?"}`,
        parent_strain: parentId,
        born_tick: s.born_tick ?? s.emerged_tick ?? 0,
        origin_region: s.origin_region ?? null,
        origin_region_name: resolveRegionName(s.origin_region, s.origin_region_name),
        waterborne: toPct100(s.waterborne, 100),
        airborne: toPct100(s.airborne, 100),
        severity: toPct100(s.severity, 100),
        salt_hardy: Boolean(s.salt_hardy),
        active_cases: Number(s.active_cases ?? 0),
        total_cases: Number(s.total_cases ?? s.cumulative_cases ?? s.active_cases ?? 0),
      };
    });

    // 4. World Scars & Mutating Sects
    let rawScars =
      (Array.isArray(d.world_scars) && d.world_scars) ||
      (Array.isArray(d.scars) && d.scars) ||
      [];
    if (!rawScars.length && Array.isArray(w.regions)) {
      const flat = [];
      for (const r of w.regions) {
        for (const sc of r.scars || []) {
          flat.push({
            ...sc,
            region_id: r.id,
            region_name: r.name,
          });
        }
      }
      rawScars = flat;
    }
    const scars = rawScars
      .filter(Boolean)
      .map((sc) => ({
        kind: sc.kind || "world_scar",
        formed_tick: sc.formed_tick ?? sc.tick ?? 0,
        region_id: sc.region_id ?? null,
        region_name: resolveRegionName(sc.region_id, sc.region_name),
        summary: sc.summary || "",
      }))
      .sort((a, b) => (b.formed_tick ?? 0) - (a.formed_tick ?? 0));

    const rawSects =
      (Array.isArray(d.sects) && d.sects) ||
      (Array.isArray(d.mutating_sects) && d.mutating_sects) ||
      (Array.isArray(w.sects) ? w.sects : []);
    const sects = rawSects.filter(Boolean).map((s) => ({
      id: s.id ?? "",
      name: s.name || "Unnamed Sect",
      origin_region: s.origin_region ?? null,
      origin_region_name: resolveRegionName(s.origin_region, s.origin_region_name),
      formed_tick: s.formed_tick ?? 0,
      color_hex: s.color_hex || "#b975eb",
      tenets: Array.isArray(s.tenets) ? s.tenets : [],
    }));

    // 5. Sealed Letters
    let rawLetters =
      (Array.isArray(d.sealed_letters) && d.sealed_letters) ||
      (Array.isArray(d.letters) && d.letters) ||
      (Array.isArray(d.diplomatic_letters) && d.diplomatic_letters) ||
      [];
    if (!rawLetters.length) {
      const pool = (fallback.couriersAll && fallback.couriersAll.length ? fallback.couriersAll : w.couriers) || [];
      rawLetters = pool.filter((c) => c && !c.is_bureaucratic);
    }
    const letters = rawLetters
      .filter(Boolean)
      .map((c) => {
        const p = c.payload && typeof c.payload === "object" ? c.payload : c;
        const tampered = Boolean(p.tampered ?? c.tampered ?? c.forged);
        const intercepted = Boolean(c.intercepted ?? p.intercepted);
        return {
          id: c.id ?? null,
          tick: c.dispatched_tick ?? c.created_tick ?? c.tick ?? tick,
          sender: resolveActorName(p.claimed_sender ?? c.from_actor, c.sender_name || p.sender_name),
          recipient: resolveActorName(p.intended_recipient ?? c.to_actor, c.recipient_name || p.recipient_name),
          subject: p.subject || c.subject || "(Unsealed Dispatch)",
          body: p.body || c.body || "",
          original_body: p.original_body || c.original_body || "",
          tampered,
          intercepted,
          active: Boolean(c.active),
        };
      })
      .sort((a, b) => (b.tick ?? 0) - (a.tick ?? 0))
      .slice(0, 14);

    // Header counts
    const worldLivingPop = (w.regions || []).reduce(
      (acc, r) => acc + Number(r.living_summary?.population ?? 0),
      0
    );
    const livingCitizensCount = Number(
      d.living_citizens_count ??
        header.living_citizens_count ??
        header.living_citizens ??
        d.living_population ??
        (worldLivingPop > 0 ? worldLivingPop : citizens.length)
    );
    const townsCount = Number(
      d.towns_count ??
        header.towns_count ??
        header.towns ??
        (Array.isArray(w.regions) ? w.regions.length : 0)
    );
    const activeStrainsCount = strains.filter((s) => s.active_cases > 0).length;

    return {
      source: sourceLabel,
      generatedAtIso: new Date().toISOString(),
      era,
      year,
      tick,
      season,
      seed,
      livingCitizensCount,
      townsCount,
      activeStrainsCount,
      totalStrainsCount: strains.length,
      scarsCount: scars.length,
      sectsCount: sects.length,
      dispatches,
      fallbackEvents,
      citizens,
      strains,
      scars,
      sects,
      letters,
    };
  }

  async function loadChronicleModel() {
    const fallback = getFallbackState();
    const qs = fallback.replayTick != null ? `?tick=${encodeURIComponent(fallback.replayTick)}` : "";
    try {
      const res = await fetch(`/v1/spectator/chronicle-export${qs}`, {
        headers: getApiHeaders(),
      });
      if (!res.ok) {
        throw new Error(`HTTP ${res.status}`);
      }
      const data = await res.json();
      state.lastError = null;
      state.model = normalizeModel(data, fallback, "chronicle-export");
      return state.model;
    } catch (err) {
      state.lastError = err?.message || "offline";
      state.model = normalizeModel(null, fallback, "live-fallback");
      return state.model;
    }
  }

  // Build hierarchical lineage tree for PathogenStrains
  function buildPathogenTree(strains) {
    const byId = new Map();
    for (const s of strains) byId.set(s.id, s);

    const childrenMap = new Map();
    const roots = [];
    for (const s of strains) {
      if (s.parent_strain != null && byId.has(s.parent_strain) && s.parent_strain !== s.id) {
        if (!childrenMap.has(s.parent_strain)) childrenMap.set(s.parent_strain, []);
        childrenMap.get(s.parent_strain).push(s);
      } else {
        roots.push(s);
      }
    }

    const ordered = [];
    const visited = new Set();
    const walk = (node, depth, parentName, isLast) => {
      if (visited.has(node.id)) return;
      visited.add(node.id);
      ordered.push({ strain: node, depth, parentName, isLast });
      const kids = (childrenMap.get(node.id) || []).slice().sort((a, b) => a.born_tick - b.born_tick || a.id - b.id);
      kids.forEach((child, idx) => walk(child, depth + 1, node.name, idx === kids.length - 1));
    };

    roots
      .slice()
      .sort((a, b) => a.born_tick - b.born_tick || a.id - b.id)
      .forEach((r, idx) => walk(r, 0, null, idx === roots.length - 1));

    // Include any disconnected cycle nodes defensively
    for (const s of strains) {
      if (!visited.has(s.id)) walk(s, 0, null, true);
    }
    return ordered;
  }

  function renderBannerHtml(m) {
    return `
      <div class="tale-banner-title-row">
        <div class="tale-era-block">
          <div class="tale-era-kicker">THE LIVING CHRONICLE OF THE SALT BASIN</div>
          <div class="tale-era-name">${escapeHtml(m.era)} · Year ${escapeHtml(m.year)} · ${escapeHtml(m.season)}</div>
          <div class="tale-era-sub">Tick T${escapeHtml(m.tick)} · Seed ${escapeHtml(m.seed)}</div>
        </div>
        <div class="tale-kpi-strip">
          <div class="tale-kpi">
            <span class="tale-kpi-val">${escapeHtml(fmtInt(m.livingCitizensCount))}</span>
            <span class="tale-kpi-lbl">Living Citizens</span>
          </div>
          <div class="tale-kpi">
            <span class="tale-kpi-val">${escapeHtml(fmtInt(m.townsCount))}</span>
            <span class="tale-kpi-lbl">Towns</span>
          </div>
          <div class="tale-kpi ${m.activeStrainsCount > 0 ? "kpi-alert" : "kpi-calm"}">
            <span class="tale-kpi-val">${escapeHtml(fmtInt(m.activeStrainsCount))}</span>
            <span class="tale-kpi-lbl">Active Strains</span>
          </div>
          <div class="tale-kpi ${m.scarsCount > 0 ? "kpi-warn" : ""}">
            <span class="tale-kpi-val">${escapeHtml(fmtInt(m.scarsCount))}</span>
            <span class="tale-kpi-lbl">World Scars</span>
          </div>
        </div>
      </div>`;
  }

  function renderDispatchesSectionHtml(m) {
    let cardsHtml = "";
    if (m.dispatches.length > 0) {
      cardsHtml = m.dispatches
        .map((d) => {
          const tickSpan =
            d.from_tick != null && d.to_tick != null && d.from_tick !== d.to_tick
              ? `T${d.from_tick}–T${d.to_tick}`
              : `T${d.to_tick ?? d.from_tick ?? m.tick}`;
          const paragraphs = String(d.body || "")
            .split(/\n{2,}/)
            .map((p) => p.trim())
            .filter(Boolean)
            .map((p) => `<p>${escapeHtml(p)}</p>`)
            .join("");
          const bullets = d.bullets.length
            ? `<ul class="tale-bullets">${d.bullets.map((b) => `<li>${escapeHtml(b)}</li>`).join("")}</ul>`
            : "";
          const tags = d.tags.map((t) => `<span class="tale-tag">${escapeHtml(t)}</span>`).join("");
          return `
            <article class="tale-dispatch-card">
              <div class="tale-dispatch-meta">
                <span class="tale-tick-pill">★ ${escapeHtml(tickSpan)}</span>
                ${d.spotlight_region != null ? `<span class="tale-region-chip">⌂ ${escapeHtml(d.spotlight_region_name)}</span>` : ""}
                ${d.model ? `<span class="tale-wire-tag">${escapeHtml(d.model)}</span>` : ""}
              </div>
              <h4 class="tale-dispatch-headline">${escapeHtml(d.headline)}</h4>
              <div class="tale-dispatch-prose">${paragraphs || `<p>${escapeHtml(d.body || "No dispatch prose recorded.")}</p>`}</div>
              ${bullets}
              ${tags ? `<div class="tale-tags-row">${tags}</div>` : ""}
            </article>`;
        })
        .join("");
    } else if (m.fallbackEvents.length > 0) {
      cardsHtml = `
        <div class="tale-quiet-note">Chronicler prose dispatches will appear once the valley chronicler posts its first wire. Recent historic ledger records:</div>
        <div class="tale-event-fallback-list">
          ${m.fallbackEvents
            .map(
              (ev) => `
                <div class="tale-event-fallback-row">
                  <span class="tale-tick-pill">T${escapeHtml(ev.tick ?? "?")}</span>
                  <span class="tale-event-text">${escapeHtml(ev.narration || ev.summary || String(ev.kind || "event").replaceAll("_", " "))}</span>
                </div>`
            )
            .join("")}
        </div>`;
    } else {
      cardsHtml = `<div class="tale-empty-card">No Chronicler dispatches have been inscribed for this basin yet.</div>`;
    }

    return `
      <section class="tale-section" id="sec-dispatches" data-tale-sec="dispatches">
        <div class="tale-section-head">
          <h3>📜 Chronicler&apos;s Dispatches — The Living Story</h3>
          <span class="tale-sec-count">${escapeHtml(m.dispatches.length)} dispatch${m.dispatches.length === 1 ? "" : "es"}</span>
        </div>
        <div class="tale-dispatch-list">${cardsHtml}</div>
      </section>`;
  }

  function renderCitizensSectionHtml(m, interactive) {
    let bodyHtml = "";
    if (m.citizens.length > 0) {
      bodyHtml = `<div class="tale-bio-grid">${m.citizens
        .map((c) => {
          const moodSign = c.mood > 0 ? `+${c.mood}` : `${c.mood}`;
          const moodCls = c.mood < -20 ? "mood-crit" : c.mood < 10 ? "mood-warn" : "mood-ok";
          const hpCls = c.health_pct < 35 ? "bar-crit" : c.health_pct < 65 ? "bar-warn" : "bar-ok";
          const isSick = c.infection_strain > 0 && c.infection_stage.toLowerCase() !== "healthy";
          const ageStr = c.age_seasons != null ? `${c.age_seasons} seasons` : "";
          const canVisit = interactive && c.region_id != null && c.person_id != null;
          const diaryHtml = c.diary.length
            ? `<div class="tale-bio-diary">
                <div class="tale-mini-head">RECENT DIARY</div>
                ${c.diary
                  .map(
                    (entry) => `
                      <div class="tale-diary-line">
                        ${entry.tick != null ? `<span class="tale-diary-tick">T${escapeHtml(entry.tick)}</span>` : ""}
                        <span>${escapeHtml(entry.text)}</span>
                      </div>`
                  )
                  .join("")}
              </div>`
            : `<div class="tale-bio-diary tale-diary-quiet">Quiet season — no personal journal entries inscribed yet.</div>`;

          return `
            <article class="tale-bio-card ${isSick ? "bio-sick" : ""}">
              <div class="tale-bio-top">
                <div class="tale-bio-ident">
                  <div class="tale-bio-name-row">
                    <strong class="tale-bio-name">${escapeHtml(c.name)}</strong>
                    ${c.title_badge ? `<span class="tale-tag tag-gold">${escapeHtml(c.title_badge)}</span>` : ""}
                  </div>
                  <div class="tale-bio-sub">
                    <span>${escapeHtml(c.vocation)}</span> · <span>⌂ ${escapeHtml(c.region_name)}</span>${ageStr ? ` · <span>${escapeHtml(ageStr)}</span>` : ""}
                  </div>
                </div>
                ${
                  canVisit
                    ? `<button type="button" class="tale-visit-btn" data-tale-visit-region="${escapeHtml(c.region_id)}" data-tale-visit-person="${escapeHtml(c.person_id)}" title="Zoom into ${escapeHtml(c.region_name)} and open ${escapeHtml(c.name)}'s Citizen Life Card">[📍 Visit]</button>`
                    : ""
                }
              </div>
              <div class="tale-bio-metrics">
                <span class="tale-mood-pill ${moodCls}">Mood ${escapeHtml(moodSign)}</span>
                <span class="tale-fsm-pill">${escapeHtml(c.fsm_state.toUpperCase())}</span>
                ${isSick ? `<span class="tale-sick-pill">☣ ${escapeHtml(c.infection_stage.toUpperCase())}</span>` : `<span class="tale-healthy-pill">✓ Healthy</span>`}
              </div>
              <div class="tale-bar-row">
                <span class="tale-bar-lbl">Health</span>
                <div class="tale-bar-track"><div class="tale-bar-fill ${hpCls}" style="width:${c.health_pct}%"></div></div>
                <span class="tale-bar-val">${escapeHtml(c.health_pct)}%</span>
              </div>
              ${diaryHtml}
            </article>`;
        })
        .join("")}</div>`;
    } else {
      bodyHtml = `<div class="tale-empty-card">No notable citizen biographies loaded yet. Zoom into any town or let the simulation run a few ticks to populate living diaries.</div>`;
    }

    return `
      <section class="tale-section" id="sec-citizens" data-tale-sec="citizens">
        <div class="tale-section-head">
          <h3>👤 Living Biographies — Notable Citizens</h3>
          <span class="tale-sec-count">${escapeHtml(m.citizens.length)} profiled</span>
        </div>
        ${bodyHtml}
      </section>`;
  }

  function renderPathogensSectionHtml(m) {
    let bodyHtml = "";
    if (m.strains.length === 0) {
      bodyHtml = `
        <div class="tale-ecology-calm">
          <div class="tale-eco-calm-head">🌿 Balanced Cellular Ecology — No Outbreaks Recorded</div>
          <p class="tale-eco-calm-prose">
            The valley&apos;s 32×32 town biospheres remain free of mutating pathogen strains at T${escapeHtml(m.tick)}.
            Irrigated terraces and canals sustain healthy micro-colonies across all ${escapeHtml(m.townsCount || "basin")} settlements:
          </p>
          <div class="tale-eco-species-grid">
            <div class="tale-species-pill sp-grain"><span class="sp-dot"></span><strong>GrainCrop</strong> · Irrigated emerald harvest terraces</div>
            <div class="tale-species-pill sp-reed"><span class="sp-dot"></span><strong>SaltReed</strong> · Verdigris canal-bank bio-filters</div>
            <div class="tale-species-pill sp-lichen"><span class="sp-dot"></span><strong>AlkaliLichen</strong> · Chalky mineral crust colonizers</div>
            <div class="tale-species-pill sp-mycelia"><span class="sp-dot"></span><strong>AmberMycelia</strong> · Symbiotic amber soil networks</div>
          </div>
        </div>`;
    } else {
      const treeNodes = buildPathogenTree(m.strains);
      bodyHtml = `<div class="tale-tree">${treeNodes
        .map(({ strain: s, depth, parentName, isLast }) => {
          const indentPx = Math.min(depth, 5) * 24;
          const isActive = s.active_cases > 0;
          const branchPrefix = depth === 0 ? "◈ ROOT STRAIN" : `${isLast ? "└─" : "├─"} MUTATED FROM ${parentName}`;
          const sevCls = s.severity >= 65 ? "bar-crit" : s.severity >= 35 ? "bar-warn" : "bar-ok";
          const modeBadges = [
            s.waterborne > 0 ? `<span class="tale-mode-badge mode-water">💧 Waterborne ${escapeHtml(s.waterborne)}</span>` : "",
            s.airborne > 0 ? `<span class="tale-mode-badge mode-air">🌬 Airborne ${escapeHtml(s.airborne)}</span>` : "",
            s.salt_hardy ? `<span class="tale-mode-badge mode-salt">❖ Salt-Hardy</span>` : "",
          ]
            .filter(Boolean)
            .join("");

          return `
            <div class="tale-strain-node ${isActive ? "strain-active" : "strain-dormant"}" style="margin-left:${indentPx}px">
              <div class="tale-strain-branch">${escapeHtml(branchPrefix)}</div>
              <div class="tale-strain-head">
                <div class="tale-strain-title">
                  <strong>☣ ${escapeHtml(s.name)}</strong>
                  <span class="tale-strain-id">#${escapeHtml(s.id)}</span>
                  <span class="tale-strain-status ${isActive ? "st-active" : "st-dormant"}">${isActive ? "ACTIVE" : "DORMANT"}</span>
                </div>
                <div class="tale-strain-cases">
                  <strong>${escapeHtml(fmtInt(s.active_cases))}</strong> active · <span>${escapeHtml(fmtInt(s.total_cases))} cumulative</span>
                </div>
              </div>
              <div class="tale-strain-origin">
                Origin: <strong>${escapeHtml(s.origin_region_name)}</strong> · Emerged T${escapeHtml(s.born_tick)}
              </div>
              <div class="tale-strain-modes">${modeBadges || `<span class="tale-mode-badge">Direct Contact</span>`}</div>
              <div class="tale-strain-bars">
                <div class="tale-bar-row">
                  <span class="tale-bar-lbl">Severity</span>
                  <div class="tale-bar-track"><div class="tale-bar-fill ${sevCls}" style="width:${s.severity}%"></div></div>
                  <span class="tale-bar-val">${escapeHtml(s.severity)}</span>
                </div>
                <div class="tale-bar-row">
                  <span class="tale-bar-lbl">💧 Water</span>
                  <div class="tale-bar-track"><div class="tale-bar-fill bar-water" style="width:${s.waterborne}%"></div></div>
                  <span class="tale-bar-val">${escapeHtml(s.waterborne)}</span>
                </div>
                <div class="tale-bar-row">
                  <span class="tale-bar-lbl">🌬 Air</span>
                  <div class="tale-bar-track"><div class="tale-bar-fill bar-air" style="width:${s.airborne}%"></div></div>
                  <span class="tale-bar-val">${escapeHtml(s.airborne)}</span>
                </div>
              </div>
            </div>`;
        })
        .join("")}</div>`;
    }

    return `
      <section class="tale-section" id="sec-pathogens" data-tale-sec="pathogens">
        <div class="tale-section-head">
          <h3>☣ Pathogen &amp; Cellular Ecology Lineage Tree</h3>
          <span class="tale-sec-count">${escapeHtml(m.activeStrainsCount)} active / ${escapeHtml(m.totalStrainsCount)} total strain${m.totalStrainsCount === 1 ? "" : "s"}</span>
        </div>
        ${bodyHtml}
      </section>`;
  }

  function renderScarsAndSectsSectionHtml(m) {
    const scarsHtml = m.scars.length
      ? m.scars
          .map((sc) => {
            const meta = getScarMeta(sc.kind);
            return `
              <div class="tale-scar-card ${escapeHtml(meta.cls)}">
                <div class="tale-scar-head">
                  <strong>${escapeHtml(meta.icon)} ${escapeHtml(meta.label)}</strong>
                  <span class="tale-tick-pill">T${escapeHtml(sc.formed_tick)} · ${escapeHtml(sc.region_name)}</span>
                </div>
                <div class="tale-scar-effect">${escapeHtml(meta.effect)}</div>
                ${sc.summary ? `<div class="tale-scar-summary">${escapeHtml(sc.summary)}</div>` : ""}
              </div>`;
          })
          .join("")
      : `<div class="tale-empty-card">No permanent ecological or war scars have been carved into the valley yet.</div>`;

    const sectsHtml = m.sects.length
      ? m.sects
          .map((s) => {
            const tenets = s.tenets.length
              ? s.tenets.map((t) => `<span class="tale-tenet-pill">${escapeHtml(fmtTenet(t))}</span>`).join("")
              : `<span class="tale-tenet-pill">Emerging Creed</span>`;
            return `
              <div class="tale-sect-card" style="border-left-color:${escapeHtml(s.color_hex)}">
                <div class="tale-sect-head">
                  <strong style="color:${escapeHtml(s.color_hex)}">☽ ${escapeHtml(s.name)}</strong>
                  <span class="tale-tick-pill">T${escapeHtml(s.formed_tick)} · ${escapeHtml(s.origin_region_name)}</span>
                </div>
                <div class="tale-tenet-row">${tenets}</div>
              </div>`;
          })
          .join("")
      : `<div class="tale-empty-card">No splinter or mutating sects have broken from basin orthodoxy yet.</div>`;

    return `
      <section class="tale-section" id="sec-scars" data-tale-sec="scars">
        <div class="tale-section-head">
          <h3>☈ World Scars &amp; Mutating Sects</h3>
          <span class="tale-sec-count">${escapeHtml(m.scarsCount)} scar${m.scarsCount === 1 ? "" : "s"} · ${escapeHtml(m.sectsCount)} sect${m.sectsCount === 1 ? "" : "s"}</span>
        </div>
        <div class="tale-two-col">
          <div class="tale-subcol">
            <div class="tale-subcol-head">PERMANENT WORLD SCARS</div>
            ${scarsHtml}
          </div>
          <div class="tale-subcol">
            <div class="tale-subcol-head">MUTATING SECTS &amp; TENETS</div>
            ${sectsHtml}
          </div>
        </div>
      </section>`;
  }

  function renderLettersSectionHtml(m) {
    const bodyHtml = m.letters.length
      ? `<div class="tale-letter-list">${m.letters
          .map((l) => {
            const sealCls = l.tampered ? "seal-forged" : l.intercepted ? "seal-intercepted" : "seal-intact";
            const sealText = l.tampered ? "🔥 REMELTED / FORGED" : l.intercepted ? "⚠ INTERCEPTED" : "◈ WAX SEAL INTACT";
            const statusTxt = l.active ? "IN FLIGHT" : "DELIVERED";
            return `
              <article class="tale-letter-card ${l.tampered ? "letter-forged" : ""}">
                <div class="tale-letter-head">
                  <div class="tale-letter-route">
                    <span class="tale-wax-seal ${sealCls}" aria-hidden="true">◈</span>
                    <div>
                      <div class="tale-letter-parties"><strong>${escapeHtml(l.sender)}</strong> → <strong>${escapeHtml(l.recipient)}</strong></div>
                      <div class="tale-letter-subject">${escapeHtml(l.subject)}</div>
                    </div>
                  </div>
                  <div class="tale-letter-badges">
                    <span class="tale-seal-pill ${sealCls}">${escapeHtml(sealText)}</span>
                    <span class="tale-tick-pill">T${escapeHtml(l.tick)} · ${escapeHtml(statusTxt)}</span>
                  </div>
                </div>
                <div class="tale-letter-body">${escapeHtml(l.body || "(Empty parchment)")}</div>
                ${
                  l.tampered && l.original_body
                    ? `<div class="tale-letter-orig"><strong>Original Unaltered Text:</strong> ${escapeHtml(l.original_body)}</div>`
                    : ""
                }
              </article>`;
          })
          .join("")}</div>`
      : `<div class="tale-empty-card">No sealed diplomatic letters have crossed the basin roads yet.</div>`;

    return `
      <section class="tale-section" id="sec-letters" data-tale-sec="letters">
        <div class="tale-section-head">
          <h3>✉ Sealed Letters of the Valley</h3>
          <span class="tale-sec-count">${escapeHtml(m.letters.length)} missive${m.letters.length === 1 ? "" : "s"}</span>
        </div>
        ${bodyHtml}
      </section>`;
  }

  function renderAllSectionsHtml(m, sectionFilter, interactive) {
    const parts = [];
    if (sectionFilter === "all" || sectionFilter === "dispatches") {
      parts.push(renderDispatchesSectionHtml(m));
    }
    if (sectionFilter === "all" || sectionFilter === "citizens") {
      parts.push(renderCitizensSectionHtml(m, interactive));
    }
    if (sectionFilter === "all" || sectionFilter === "pathogens") {
      parts.push(renderPathogensSectionHtml(m));
    }
    if (sectionFilter === "all" || sectionFilter === "scars") {
      parts.push(renderScarsAndSectsSectionHtml(m));
    }
    if (sectionFilter === "all" || sectionFilter === "letters") {
      parts.push(renderLettersSectionHtml(m));
    }
    return parts.join("");
  }

  function renderModal() {
    const bannerEl = document.getElementById("tale-banner");
    const bodyEl = document.getElementById("tale-body");
    const pillEl = document.getElementById("tale-source-pill");
    const navEl = document.getElementById("tale-nav");
    if (!bannerEl || !bodyEl) return;

    if (navEl) {
      for (const btn of navEl.querySelectorAll(".tale-tab[data-tale-section]")) {
        btn.classList.toggle("active", btn.dataset.taleSection === state.activeSection);
      }
    }

    if (state.loading && !state.model) {
      bannerEl.innerHTML = `<div class="tale-era-sub">Gathering dispatches, living biographies, and pathogen lineages…</div>`;
      bodyEl.innerHTML = `<div class="tale-empty-card">Unrolling the Valley Chronicle Storybook…</div>`;
      return;
    }

    const m = state.model;
    if (!m) {
      bannerEl.innerHTML = "";
      bodyEl.innerHTML = `<div class="tale-empty-card">Connect to a live basin to read the Valley Chronicle Storybook.</div>`;
      return;
    }

    if (pillEl) {
      pillEl.textContent = m.source === "chronicle-export" ? "EXPORT FEED" : "LIVE SNAPSHOT";
      pillEl.title =
        m.source === "chronicle-export"
          ? "Loaded directly from /v1/spectator/chronicle-export"
          : `Built from live local snapshot${state.lastError ? ` (export endpoint: ${state.lastError})` : ""}`;
    }

    bannerEl.innerHTML = renderBannerHtml(m);
    bodyEl.innerHTML = renderAllSectionsHtml(m, state.activeSection, true);

    for (const vBtn of bodyEl.querySelectorAll("[data-tale-visit-person]")) {
      vBtn.onclick = () => {
        const rid = Number(vBtn.dataset.taleVisitRegion);
        const pid = Number(vBtn.dataset.taleVisitPerson);
        close();
        if (window.SiltApp && typeof window.SiltApp.visitCitizen === "function") {
          window.SiltApp.visitCitizen(rid, pid);
        }
      };
    }
  }

  function buildStandaloneHtml(m) {
    const title = `SILT & SEAL — Valley Chronicle (Tick T${m.tick}, ${m.era})`;
    const bodyContent = renderAllSectionsHtml(m, "all", false);
    const bannerContent = renderBannerHtml(m);

    return `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>${escapeHtml(title)}</title>
  <style>
    :root {
      --bg: #0b0a08;
      --panel: #14110d;
      --panel-alt: #1b1712;
      --border: #3d3327;
      --border-hi: #665239;
      --ink: #eae0ca;
      --muted: #a49780;
      --ochre: #e09a3e;
      --amber: #f0c451;
      --copper: #52b2a5;
      --moss: #8ec06c;
      --cinnabar: #e2584f;
      --mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace;
      --serif: Georgia, "Iowan Old Style", "Palatino Linotype", Palatino, serif;
    }
    * { box-sizing: border-box; }
    body {
      margin: 0;
      background: radial-gradient(circle at top, #17130e 0%, var(--bg) 68%);
      color: var(--ink);
      font-family: var(--mono);
      font-size: 13px;
      line-height: 1.55;
      padding: 24px 16px 56px;
    }
    .page-wrap {
      max-width: 980px;
      margin: 0 auto;
      background: var(--panel);
      border: 1px solid var(--ochre);
      box-shadow: 0 20px 60px rgba(0, 0, 0, 0.72);
    }
    .book-topbar {
      display: flex;
      justify-content: space-between;
      align-items: center;
      flex-wrap: wrap;
      gap: 8px;
      padding: 12px 20px;
      background: #1c160e;
      border-bottom: 1px solid var(--ochre);
      color: var(--amber);
      font-weight: 700;
      letter-spacing: 0.08em;
      font-size: 12px;
    }
    .book-toc {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
      padding: 10px 20px;
      background: #110e0b;
      border-bottom: 1px solid var(--border);
    }
    .book-toc a {
      color: var(--ink);
      text-decoration: none;
      border: 1px solid var(--border);
      padding: 3px 9px;
      font-size: 11px;
      background: var(--panel-alt);
    }
    .book-toc a:hover { border-color: var(--ochre); color: var(--amber); }
    .tale-banner-title-row {
      display: flex;
      justify-content: space-between;
      align-items: center;
      flex-wrap: wrap;
      gap: 14px;
      padding: 18px 20px;
      background: linear-gradient(135deg, #21190f 0%, #15120d 100%);
      border-bottom: 1px solid var(--border-hi);
    }
    .tale-era-kicker { font-size: 10px; letter-spacing: 0.14em; color: var(--ochre); font-weight: 700; }
    .tale-era-name { font-family: var(--serif); font-size: 22px; font-weight: 700; color: #fff4da; margin: 3px 0; }
    .tale-era-sub { font-size: 12px; color: var(--muted); }
    .tale-kpi-strip { display: flex; flex-wrap: wrap; gap: 8px; }
    .tale-kpi {
      min-width: 98px;
      padding: 7px 10px;
      background: #0f0d0a;
      border: 1px solid var(--border);
      text-align: center;
    }
    .tale-kpi.kpi-alert { border-color: var(--cinnabar); background: #261010; }
    .tale-kpi.kpi-calm { border-color: #365e32; background: #101d12; }
    .tale-kpi.kpi-warn { border-color: var(--ochre); }
    .tale-kpi-val { display: block; font-size: 17px; font-weight: 700; color: #fff4da; }
    .tale-kpi-lbl { display: block; font-size: 10px; color: var(--muted); text-transform: uppercase; letter-spacing: 0.05em; }
    .book-content { padding: 20px; display: flex; flex-direction: column; gap: 26px; }
    .tale-section-head {
      display: flex;
      justify-content: space-between;
      align-items: baseline;
      gap: 10px;
      border-bottom: 1px solid var(--border-hi);
      padding-bottom: 6px;
      margin-bottom: 12px;
    }
    .tale-section-head h3 { margin: 0; font-size: 14px; color: var(--amber); letter-spacing: 0.05em; }
    .tale-sec-count { font-size: 11px; color: var(--muted); }
    .tale-dispatch-list, .tale-letter-list, .tale-tree { display: flex; flex-direction: column; gap: 12px; }
    .tale-dispatch-card {
      background: linear-gradient(180deg, #1f1a13 0%, #17130e 100%);
      border: 1px solid var(--border-hi);
      border-left: 3px solid var(--ochre);
      padding: 14px 16px;
    }
    .tale-dispatch-meta { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 6px; }
    .tale-dispatch-headline { font-family: var(--serif); margin: 0 0 8px 0; font-size: 17px; color: #fff4da; }
    .tale-dispatch-prose p { margin: 0 0 8px 0; font-family: var(--serif); font-size: 14.5px; color: #e8dec8; line-height: 1.62; }
    .tale-dispatch-prose p:last-child { margin-bottom: 0; }
    .tale-bullets { margin: 8px 0 0 18px; padding: 0; color: #d6cbb4; font-size: 12.5px; }
    .tale-tick-pill, .tale-region-chip, .tale-wire-tag, .tale-tag, .tale-tenet-pill, .tale-mode-badge, .tale-seal-pill, .tale-mood-pill, .tale-fsm-pill, .tale-sick-pill, .tale-healthy-pill, .tale-strain-status {
      display: inline-block;
      font-size: 10.5px;
      padding: 1px 7px;
      border: 1px solid var(--border);
      background: #120f0c;
      color: var(--ink);
    }
    .tale-tick-pill { color: var(--amber); border-color: #6b5225; background: #221a0d; font-weight: 700; }
    .tale-region-chip { color: #9de8dc; border-color: #2e635b; }
    .tale-tags-row, .tale-tenet-row, .tale-strain-modes, .tale-bio-metrics { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 8px; }
    .tale-bio-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 12px; }
    .tale-bio-card {
      background: var(--panel-alt);
      border: 1px solid var(--border);
      border-top: 2px solid var(--copper);
      padding: 12px;
      display: flex;
      flex-direction: column;
      gap: 7px;
    }
    .tale-bio-card.bio-sick { border-top-color: var(--cinnabar); background: #1e1213; }
    .tale-bio-name { font-size: 14px; color: #fff4da; }
    .tale-bio-sub { font-size: 11px; color: var(--muted); }
    .mood-ok, .tale-healthy-pill { color: #9cf0a0; border-color: #35683d; background: #112416; }
    .mood-warn { color: var(--amber); border-color: #705522; background: #241b0c; }
    .mood-crit, .tale-sick-pill { color: #ffb8bd; border-color: var(--cinnabar); background: #331215; font-weight: 700; }
    .tale-bar-row { display: grid; grid-template-columns: 68px 1fr 38px; gap: 8px; align-items: center; font-size: 11px; }
    .tale-bar-lbl { color: var(--muted); }
    .tale-bar-track { height: 7px; background: #0c0a08; border: 1px solid #382f24; }
    .tale-bar-fill { height: 100%; }
    .bar-ok { background: var(--moss); }
    .bar-warn { background: var(--amber); }
    .bar-crit { background: var(--cinnabar); }
    .bar-water { background: #48c9e0; }
    .bar-air { background: #c582f0; }
    .tale-bar-val { text-align: right; color: var(--ink); font-weight: 700; }
    .tale-bio-diary { border-top: 1px dotted var(--border); padding-top: 6px; font-size: 11px; color: #d8ccb4; display: flex; flex-direction: column; gap: 4px; }
    .tale-mini-head, .tale-subcol-head { font-size: 10px; font-weight: 700; letter-spacing: 0.08em; color: var(--ochre); margin-bottom: 4px; }
    .tale-diary-tick { color: var(--ochre); font-weight: 700; margin-right: 5px; }
    .tale-ecology-calm {
      background: linear-gradient(135deg, #102016 0%, #111813 100%);
      border: 1px solid #39704a;
      border-left: 4px solid #6ad184;
      padding: 15px 16px;
    }
    .tale-eco-calm-head { color: #9ff7b3; font-weight: 700; font-size: 14px; margin-bottom: 6px; }
    .tale-eco-calm-prose { margin: 0 0 10px 0; color: #cce6d2; font-size: 12.5px; }
    .tale-eco-species-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(210px, 1fr)); gap: 8px; }
    .tale-species-pill { background: #0d1610; border: 1px solid #2b4e36; padding: 6px 8px; font-size: 11px; color: #d7ebd9; }
    .sp-dot { display: inline-block; width: 8px; height: 8px; margin-right: 6px; vertical-align: middle; }
    .sp-grain .sp-dot { background: #6ad184; }
    .sp-reed .sp-dot { background: #52b2a5; }
    .sp-lichen .sp-dot { background: #d6d0be; }
    .sp-mycelia .sp-dot { background: #e8b048; }
    .tale-strain-node {
      background: #1a1213;
      border: 1px solid #5c2a30;
      border-left: 3px solid var(--cinnabar);
      padding: 11px 13px;
      display: flex;
      flex-direction: column;
      gap: 6px;
    }
    .tale-strain-node.strain-dormant { background: #161412; border-color: var(--border); border-left-color: var(--muted); }
    .tale-strain-branch { font-size: 10px; font-weight: 700; color: var(--ochre); letter-spacing: 0.05em; }
    .tale-strain-head { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; align-items: center; }
    .tale-strain-origin { font-size: 11px; color: var(--muted); }
    .mode-water { color: #8be8f8; border-color: #2b6f80; background: #0e2229; }
    .mode-air { color: #e2b8ff; border-color: #6b3d8a; background: #21122b; }
    .mode-salt { color: #f5dfb0; border-color: #7a6640; background: #241d11; }
    .st-active { color: #ffb8bd; border-color: var(--cinnabar); background: #361216; font-weight: 700; }
    .st-dormant { color: var(--muted); }
    .tale-two-col { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
    .tale-scar-card, .tale-sect-card {
      background: var(--panel-alt);
      border: 1px solid var(--border);
      border-left: 3px solid var(--cinnabar);
      padding: 10px 12px;
      margin-bottom: 8px;
    }
    .tale-scar-head, .tale-sect-head { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 6px; margin-bottom: 4px; }
    .tale-scar-effect { font-size: 11px; color: #f0b29e; }
    .tale-scar-summary { font-size: 11.5px; color: var(--ink); margin-top: 4px; }
    .tale-letter-card {
      background: linear-gradient(180deg, #1d1812 0%, #15120d 100%);
      border: 1px solid var(--border-hi);
      padding: 12px 14px;
    }
    .tale-letter-card.letter-forged { border-color: var(--cinnabar); background: #1f1212; }
    .tale-letter-head { display: flex; justify-content: space-between; flex-wrap: wrap; gap: 8px; align-items: flex-start; margin-bottom: 8px; }
    .tale-letter-route { display: flex; gap: 10px; align-items: center; }
    .tale-wax-seal {
      width: 28px; height: 28px; display: inline-flex; align-items: center; justify-content: center;
      border-radius: 50%; font-size: 14px; flex-shrink: 0; border: 1px solid var(--ochre);
    }
    .seal-intact { background: #3b1915; color: #ffd98a; border-color: #c9483b; }
    .seal-intercepted { background: #36270e; color: #ffe08a; border-color: var(--amber); }
    .seal-forged { background: #4a1214; color: #ffb5b5; border-color: #ff4f4b; font-weight: 700; }
    .tale-letter-subject { color: var(--amber); font-weight: 700; font-size: 12.5px; }
    .tale-letter-body { font-family: var(--serif); font-size: 13.5px; color: #e8dec8; white-space: pre-wrap; border-left: 2px solid var(--border-hi); padding-left: 10px; }
    .tale-letter-orig { margin-top: 8px; padding: 6px 9px; background: #14100d; border: 1px dashed #6b3b36; font-size: 11.5px; color: #d6b8b0; }
    .tale-empty-card, .tale-quiet-note { padding: 11px 13px; background: #12100d; border: 1px dashed var(--border); color: var(--muted); font-size: 12px; }
    .tale-event-fallback-list { display: flex; flex-direction: column; gap: 6px; margin-top: 8px; }
    .tale-event-fallback-row { display: flex; gap: 8px; align-items: baseline; padding: 6px 9px; background: var(--panel-alt); border: 1px solid var(--border); }
    .book-footer { padding: 12px 20px; border-top: 1px solid var(--border); color: var(--muted); font-size: 11px; text-align: center; background: #100e0b; }
    @media (max-width: 720px) { .tale-two-col { grid-template-columns: 1fr; } }
    @media print {
      body { background: #fff; color: #111; padding: 0; }
      .page-wrap { border: none; box-shadow: none; background: #fff; }
      .book-toc { display: none; }
    }
  </style>
</head>
<body>
  <div class="page-wrap">
    <header class="book-topbar">
      <span>◈ SILT &amp; SEAL — ILLUSTRATED VALLEY CHRONICLE</span>
      <span>TICK T${escapeHtml(m.tick)} · ${escapeHtml(m.season)} · SEED ${escapeHtml(m.seed)}</span>
    </header>
    ${bannerContent}
    <nav class="book-toc" aria-label="Chronicle Chapters">
      <a href="#sec-dispatches">📜 Chronicler Dispatches</a>
      <a href="#sec-citizens">👤 Living Biographies</a>
      <a href="#sec-pathogens">☣ Pathogen Lineage</a>
      <a href="#sec-scars">☈ Scars &amp; Sects</a>
      <a href="#sec-letters">✉ Sealed Letters</a>
    </nav>
    <main class="book-content">
      ${bodyContent}
    </main>
    <footer class="book-footer">
      Self-contained offline chronicle exported from Silt &amp; Seal at Tick T${escapeHtml(m.tick)} (${escapeHtml(m.generatedAtIso)}) · Zero external assets.
    </footer>
  </div>
</body>
</html>`;
  }

  async function exportHtml() {
    const model = state.model || (await loadChronicleModel());
    const html = buildStandaloneHtml(model);
    const filename = `silt-and-seal-chronicle-tick-${model.tick ?? 0}.html`;
    const blob = new Blob([html], { type: "text/html;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = filename;
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
    return filename;
  }

  function wireDomOnce() {
    if (state.wired) return;
    const modal = document.getElementById("tale-modal");
    if (!modal) return;
    state.wired = true;

    const btnClose = document.getElementById("btn-tale-close");
    if (btnClose) btnClose.onclick = () => close();

    const btnExport = document.getElementById("btn-tale-export");
    if (btnExport) {
      btnExport.onclick = async () => {
        btnExport.disabled = true;
        const prev = btnExport.textContent;
        btnExport.textContent = "[⏳ EXPORTING…]";
        try {
          await exportHtml();
          btnExport.textContent = "[✓ EXPORTED HTML]";
          setTimeout(() => {
            btnExport.textContent = prev;
            btnExport.disabled = false;
          }, 1400);
        } catch {
          btnExport.textContent = prev;
          btnExport.disabled = false;
        }
      };
    }

    const btnRefresh = document.getElementById("btn-tale-refresh");
    if (btnRefresh) {
      btnRefresh.onclick = async () => {
        state.loading = true;
        renderModal();
        await loadChronicleModel();
        state.loading = false;
        renderModal();
      };
    }

    const nav = document.getElementById("tale-nav");
    if (nav) {
      for (const tab of nav.querySelectorAll(".tale-tab[data-tale-section]")) {
        tab.onclick = () => {
          state.activeSection = tab.dataset.taleSection || "all";
          renderModal();
          const bodyEl = document.getElementById("tale-body");
          if (bodyEl) bodyEl.scrollTop = 0;
        };
      }
    }

    modal.addEventListener("click", (ev) => {
      if (ev.target === modal) close();
    });
  }

  async function open(section) {
    wireDomOnce();
    const modal = document.getElementById("tale-modal");
    if (!modal) return;
    if (section && ["all", "dispatches", "citizens", "pathogens", "scars", "letters"].includes(section)) {
      state.activeSection = section;
    } else if (!section) {
      state.activeSection = "all";
    }
    state.open = true;
    state.loading = true;
    modal.classList.remove("hidden");
    renderModal();
    await loadChronicleModel();
    state.loading = false;
    if (state.open) {
      renderModal();
    }
  }

  function close() {
    const modal = document.getElementById("tale-modal");
    if (modal) modal.classList.add("hidden");
    const wasOpen = state.open;
    state.open = false;
    return wasOpen;
  }

  function isOpen() {
    return state.open;
  }

  window.SiltTale = {
    open,
    close,
    exportHtml,
    isOpen,
  };
})();
