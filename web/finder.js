// Instant Ctrl+K World Finder Command Palette for Silt & Seal v2
// Exposes window.SiltFinder = { open, close, isOpen }
(function () {
  "use strict";

  const CATEGORY_META = {
    settlement: { glyph: "⌂", label: "SETTLEMENT", cls: "fc-settlement", defaultZoom: 1.05 },
    workplace:  { glyph: "⚒", label: "WORK",       cls: "fc-workplace",  defaultZoom: 1.75 },
    skill:      { glyph: "✦", label: "SKILL",      cls: "fc-skill",      defaultZoom: 1.75 },
    tech:       { glyph: "⚡", label: "TECH",       cls: "fc-tech",       defaultZoom: 1.45 },
    levy:       { glyph: "⚔", label: "LEVY",       cls: "fc-levy",       defaultZoom: 1.40 },
    citizen:    { glyph: "👤", label: "CITIZEN",    cls: "fc-citizen",    defaultZoom: 2.15 },
    seam:       { glyph: "◆", label: "SEAM",       cls: "fc-seam",       defaultZoom: 1.25 },
    herd:       { glyph: "🐂", label: "HERD",       cls: "fc-herd",       defaultZoom: 1.35 },
    faction:    { glyph: "⚑", label: "FACTION",    cls: "fc-faction",    defaultZoom: 0.65 },
  };

  function normalizeCategory(raw) {
    const s = String(raw || "").toLowerCase().trim();
    if (!s || s === "all") return "all";
    if (s.startsWith("settle") || s === "region" || s === "regions" || s === "town") return "settlement";
    if (s.startsWith("work") || s === "building" || s === "shop" || s === "foundry" || s === "bakery" || s === "apothecary" || s === "scribe_hall") return "workplace";
    if (s.startsWith("skill") || s.startsWith("craft") || s.startsWith("trade")) return "skill";
    if (s.startsWith("tech") || s.startsWith("blue") || s.startsWith("invent") || s.startsWith("grid") || s.startsWith("power") || s.startsWith("boiler") || s.startsWith("dynamo") || s.startsWith("cart")) return "tech";
    if (s.startsWith("lev") || s.startsWith("army") || s.startsWith("militia") || s.startsWith("regiment") || s.startsWith("convoy") || s.startsWith("war")) return "levy";
    if (s.startsWith("citiz") || s.startsWith("person") || s === "people") return "citizen";
    if (s.startsWith("seam") || s.startsWith("deposit") || s.startsWith("mineral") || s.startsWith("ore")) return "seam";
    if (s.startsWith("herd") || s.startsWith("livestock") || s.startsWith("wildlife")) return "herd";
    if (s.startsWith("fact") || s.startsWith("actor") || s.startsWith("realm")) return "faction";
    return s;
  }

  function esc(s) {
    return String(s ?? "")
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;")
      .replaceAll("'", "&#39;");
  }

  const state = {
    open: false,
    category: "all",
    query: "",
    results: [],
    selectedIndex: 0,
    loading: false,
    error: null,
    debounceTimer: null,
    reqSeq: 0,
    abortCtrl: null,
    wired: false,
  };

  const $ = (id) => document.getElementById(id);

  function getApiHeaders() {
    if (window.SiltApp && typeof window.SiltApp.getApiHeaders === "function") {
      try {
        return window.SiltApp.getApiHeaders() || {};
      } catch {}
    }
    return {};
  }

  function buildLocalFallback(query, category) {
    const q = String(query || "").trim().toLowerCase();
    const s = window.__SILT_STATE__ || {};
    const ov = s.worldOverview;
    const world = s.world;
    const out = [];

    const matchText = (t) => !q || String(t || "").toLowerCase().includes(q);

    if (category === "all" || category === "settlement") {
      for (const st of ov?.settlements || []) {
        const sub = `${st.controller_name || "Unclaimed"} · ${st.biome_name || ""} · ${st.pop_total ?? 0} pop`;
        if (matchText(st.name) || matchText(sub)) {
          out.push({
            category: "settlement",
            id: st.region_id,
            title: st.name || `Region e${st.region_id}`,
            subtitle: sub,
            x: st.x,
            y: st.y,
            zoom: 1.05,
            region_id: st.region_id,
            person_id: null,
            workplace_id: null,
          });
        }
      }
    }

    if (category === "all" || category === "workplace") {
      const wps = window.SiltApp?.getChunkWorkplaces?.() || [];
      for (const wp of wps) {
        const sub = `${wp.kind_label || wp.kind || "Workplace"} · ${wp.worker_count ?? 0}/${wp.max_workers ?? 0} workers · ${wp.output_item || "goods"} (${wp.output_stock ?? 0})`;
        if (matchText(wp.name) || matchText(sub) || matchText(wp.primary_skill_name)) {
          out.push({
            category: "workplace",
            id: wp.id,
            title: wp.name || wp.kind_label || `Workplace #${wp.id}`,
            subtitle: sub,
            x: wp.x,
            y: wp.y,
            zoom: 1.75,
            region_id: wp.region_id ?? null,
            person_id: null,
            workplace_id: wp.id,
          });
        }
      }
    }

    if (category === "all" || category === "tech") {
      const bps = s.techOverview?.blueprints || [];
      for (const bp of bps) {
        const sub = `${bp.domain_label || bp.domain || "Tech"} · ${bp.origin_region_name || "Basin"}${bp.power_watts ? ` · ${bp.power_watts}W` : ""}${bp.minted_skill_name ? ` · +${bp.minted_skill_name}` : ""}`;
        const couplersTxt = Array.isArray(bp.couplers) ? bp.couplers.join(" ") : "";
        if (matchText(bp.name) || matchText(sub) || matchText(couplersTxt) || matchText(bp.inventor_name)) {
          out.push({
            category: "tech",
            id: bp.id,
            title: bp.name || bp.code || `Blueprint #${bp.id}`,
            subtitle: sub,
            x: bp.origin_x ?? 128,
            y: bp.origin_y ?? 128,
            zoom: 1.45,
            region_id: bp.origin_region_id ?? null,
            person_id: null,
            workplace_id: null,
          });
        }
      }
    }

    if (category === "all" || category === "levy") {
      const levies = Array.isArray(s.conflictOverview?.levies)
        ? s.conflictOverview.levies
        : Array.isArray(ov?.levies)
        ? ov.levies
        : [];
      for (const lv of levies) {
        const statusTxt = String(lv.status_label || lv.status || "Marching").replaceAll("_", " ");
        const gearTxt = lv.gear_label || (lv.gear_tier != null ? `Gear T${lv.gear_tier}` : "");
        const sub = `${lv.actor_name || "Levy"} · ${statusTxt} · ${lv.member_count ?? 0} drafted${gearTxt ? ` · ${gearTxt}` : ""}${lv.supply_rations != null ? ` · ${lv.supply_rations} rations` : ""}`;
        const memberNames = Array.isArray(lv.members) ? lv.members.map((m) => m?.name || "").join(" ") : "";
        if (
          matchText(lv.name) ||
          matchText(sub) ||
          matchText(lv.home_region_name) ||
          matchText(lv.target_region_name) ||
          matchText(memberNames)
        ) {
          out.push({
            category: "levy",
            id: lv.id,
            title: lv.name || `Citizen Levy #${lv.id}`,
            subtitle: sub,
            x: lv.x ?? 128,
            y: lv.y ?? 128,
            zoom: 1.4,
            region_id: null,
            person_id: null,
            workplace_id: null,
          });
        }
      }
    }

    if (category === "all" || category === "seam") {
      for (const sm of ov?.seams || []) {
        const sub = `${sm.kind_name || "Deposit"} · ${sm.tiles ?? 0} tiles · richness ${sm.richness_total ?? 0}${sm.nearest_region_name ? ` · near ${sm.nearest_region_name}` : ""}`;
        if (matchText(sm.name) || matchText(sub)) {
          out.push({
            category: "seam",
            id: sm.id,
            title: sm.name || sm.kind_name || "Mineral Seam",
            subtitle: sub,
            x: sm.x,
            y: sm.y,
            zoom: 1.25,
            region_id: sm.nearest_region ?? null,
            person_id: null,
          });
        }
      }
    }

    if (category === "all" || category === "herd") {
      for (const h of ov?.herds || []) {
        const sub = `${h.domesticated_by != null ? "Domesticated" : "Wild"} · ${h.count ?? 0} head`;
        if (matchText(h.species_name) || matchText(sub)) {
          out.push({
            category: "herd",
            id: h.id,
            title: `${h.species_name || "Livestock Herd"} (×${h.count ?? 0})`,
            subtitle: sub,
            x: h.x,
            y: h.y,
            zoom: 1.35,
            region_id: null,
            person_id: null,
          });
        }
      }
    }

    if (category === "all" || category === "faction") {
      for (const a of world?.actors || []) {
        const st = (ov?.settlements || []).find((x) => x.controller_actor === a.id);
        const sub = `${a.actor_kind || "sovereign"} · ${a.region_count ?? 0} regions`;
        if (matchText(a.name) || matchText(sub)) {
          out.push({
            category: "faction",
            id: a.id,
            title: a.name || `Actor e${a.id}`,
            subtitle: sub,
            x: st ? st.x : 128,
            y: st ? st.y : 128,
            zoom: 0.65,
            region_id: st ? st.region_id : null,
            person_id: null,
          });
        }
      }
    }

    return out.slice(0, 40);
  }

  async function runQuery(immediate = false) {
    if (state.debounceTimer) {
      clearTimeout(state.debounceTimer);
      state.debounceTimer = null;
    }

    const execute = async () => {
      const seq = ++state.reqSeq;
      if (state.abortCtrl) {
        try { state.abortCtrl.abort(); } catch {}
      }
      const ctrl = new AbortController();
      state.abortCtrl = ctrl;

      state.loading = true;
      state.error = null;
      renderStatus();

      const params = new URLSearchParams();
      params.set("q", state.query);
      if (state.category && state.category !== "all") {
        params.set("category", state.category);
      }

      try {
        const res = await fetch(`/v1/spectator/finder?${params.toString()}`, {
          headers: getApiHeaders(),
          signal: ctrl.signal,
        });
        if (seq !== state.reqSeq) return;
        if (!res.ok) {
          throw new Error(`HTTP ${res.status}`);
        }
        const data = await res.json();
        if (seq !== state.reqSeq) return;

        let list = Array.isArray(data?.results) ? data.results : [];

        // Resilient category matching: if backend expects plural or different casing and returned [],
        // fall back once to unfiltered query and filter by normalized category client-side.
        if (list.length === 0 && state.category !== "all") {
          const fallbackParams = new URLSearchParams();
          fallbackParams.set("q", state.query);
          const res2 = await fetch(`/v1/spectator/finder?${fallbackParams.toString()}`, {
            headers: getApiHeaders(),
            signal: ctrl.signal,
          });
          if (seq !== state.reqSeq) return;
          if (res2.ok) {
            const data2 = await res2.json();
            const allList = Array.isArray(data2?.results) ? data2.results : [];
            list = allList.filter((item) => normalizeCategory(item?.category) === state.category);
          }
        }

        state.results = list;
        state.selectedIndex = 0;
        state.loading = false;
        state.error = null;
        renderResults();
      } catch (err) {
        if (err && err.name === "AbortError") return;
        if (seq !== state.reqSeq) return;
        // Graceful fallback over local loaded overview/world if endpoint unavailable
        const fallback = buildLocalFallback(state.query, state.category);
        state.results = fallback;
        state.selectedIndex = 0;
        state.loading = false;
        state.error = fallback.length ? null : `Finder query unavailable (${err?.message || "offline"})`;
        renderResults();
      }
    };

    if (immediate) {
      execute();
    } else {
      state.debounceTimer = setTimeout(execute, 120);
    }
  }

  function renderCategoryChips() {
    const wrap = $("finder-categories");
    if (!wrap) return;
    for (const btn of wrap.querySelectorAll("[data-finder-cat], [data-cat]")) {
      const cat = btn.dataset.finderCat || btn.dataset.cat;
      btn.classList.toggle("active", cat === state.category);
    }
  }

  function renderStatus() {
    const el = $("finder-status");
    if (!el) return;
    if (state.loading) {
      el.textContent = "Searching 256×256 world…";
      return;
    }
    if (state.error) {
      el.textContent = state.error;
      return;
    }
    const count = state.results.length;
    const catTxt = state.category === "all" ? "all categories" : state.category;
    el.textContent = `${count} match${count === 1 ? "" : "es"} · ${catTxt} · [↑/↓] select · [Enter] fly · [Esc] close`;
  }

  function renderResults() {
    renderStatus();
    const listEl = $("finder-results");
    if (!listEl) return;

    if (!state.results.length) {
      listEl.innerHTML = `<div class="finder-empty">${
        state.query
          ? `No world features matched "${esc(state.query)}". Try another settlement, workplace, skill, tech blueprint, levy, citizen, seam, herd, or switch category.`
          : "Type a settlement, workplace, skill, tech blueprint, levy, citizen, mineral seam, herd, or faction name to fly straight there."
      }</div>`;
      return;
    }

    listEl.innerHTML = state.results
      .map((r, idx) => {
        const cat = normalizeCategory(r.category);
        const meta = CATEGORY_META[cat] || { glyph: "◈", label: String(r.category || "WORLD").toUpperCase(), cls: "fc-default" };
        const activeCls = idx === state.selectedIndex ? "active" : "";
        const coords = r.x != null && r.y != null ? `(${Math.round(r.x)}, ${Math.round(r.y)})` : "";
        const zoomHint = r.zoom != null ? `${Number(r.zoom).toFixed(1)}×` : "";
        return `
          <button type="button" class="finder-row ${activeCls}" data-finder-idx="${idx}" role="option" aria-selected="${idx === state.selectedIndex ? "true" : "false"}">
            <span class="finder-cat-badge ${meta.cls}">${meta.glyph} ${esc(meta.label)}</span>
            <span class="finder-row-main">
              <span class="finder-row-title">${esc(r.title || "Untitled")}</span>
              ${r.subtitle ? `<span class="finder-row-sub">${esc(r.subtitle)}</span>` : ""}
            </span>
            <span class="finder-row-coords">
              ${coords ? `<span class="finder-xy">${esc(coords)}</span>` : ""}
              ${zoomHint ? `<span class="finder-zoom">${esc(zoomHint)}</span>` : ""}
            </span>
          </button>`;
      })
      .join("");

    for (const btn of listEl.querySelectorAll(".finder-row[data-finder-idx]")) {
      btn.onclick = () => {
        const idx = Number(btn.dataset.finderIdx);
        selectResult(idx);
      };
      btn.onmouseenter = () => {
        const idx = Number(btn.dataset.finderIdx);
        if (idx !== state.selectedIndex) {
          state.selectedIndex = idx;
          updateActiveRowHighlight();
        }
      };
    }

    scrollActiveRowIntoView();
  }

  function updateActiveRowHighlight() {
    const listEl = $("finder-results");
    if (!listEl) return;
    const rows = listEl.querySelectorAll(".finder-row[data-finder-idx]");
    for (const row of rows) {
      const idx = Number(row.dataset.finderIdx);
      const isAct = idx === state.selectedIndex;
      row.classList.toggle("active", isAct);
      row.setAttribute("aria-selected", isAct ? "true" : "false");
    }
    scrollActiveRowIntoView();
  }

  function scrollActiveRowIntoView() {
    const listEl = $("finder-results");
    if (!listEl) return;
    const act = listEl.querySelector(".finder-row.active");
    if (act && typeof act.scrollIntoView === "function") {
      act.scrollIntoView({ block: "nearest" });
    }
  }

  function selectResult(idx) {
    const r = state.results[idx];
    if (!r) return;
    const cat = normalizeCategory(r.category);
    const meta = CATEGORY_META[cat] || { defaultZoom: 1.25 };
    const x = r.x != null && Number.isFinite(Number(r.x)) ? Number(r.x) : 128;
    const y = r.y != null && Number.isFinite(Number(r.y)) ? Number(r.y) : 128;
    const zoom = r.zoom != null && Number.isFinite(Number(r.zoom)) ? Number(r.zoom) : meta.defaultZoom;

    close();

    if (window.SiltApp && typeof window.SiltApp.flyToWorld === "function") {
      window.SiltApp.flyToWorld(
        x,
        y,
        zoom,
        r.title || "",
        cat === "levy" ? null : (r.region_id ?? null),
        r.person_id ?? null,
        r.workplace_id ?? null
      );
      if (cat === "levy" && typeof window.SiltApp.openWarTab === "function") {
        window.SiltApp.openWarTab();
      }
    } else if (r.workplace_id != null && window.SiltApp?.openWorkplace) {
      window.SiltApp.openWorkplace(r.workplace_id);
    } else if (r.person_id != null && window.SiltApp?.visitCitizen) {
      window.SiltApp.visitCitizen(r.region_id, r.person_id);
    } else if (r.region_id != null && window.SiltApp?.jumpToRegion) {
      window.SiltApp.jumpToRegion(r.region_id, { openInspect: true });
    }
  }

  function wireDom() {
    if (state.wired) return;
    const modal = $("finder-modal");
    const input = $("finder-input");
    const closeBtn = $("btn-finder-close");
    const openBtn = $("btn-open-finder");
    const cats = $("finder-categories");
    if (!modal || !input) return;

    state.wired = true;

    if (openBtn) {
      openBtn.addEventListener("click", () => open());
    }

    if (closeBtn) {
      closeBtn.addEventListener("click", () => close());
    }

    modal.addEventListener("mousedown", (ev) => {
      if (ev.target === modal) close();
    });

    input.addEventListener("input", () => {
      state.query = input.value.trim();
      runQuery(false);
    });

    input.addEventListener("keydown", (ev) => {
      if (ev.key === "ArrowDown") {
        ev.preventDefault();
        if (state.results.length) {
          state.selectedIndex = (state.selectedIndex + 1) % state.results.length;
          updateActiveRowHighlight();
        }
      } else if (ev.key === "ArrowUp") {
        ev.preventDefault();
        if (state.results.length) {
          state.selectedIndex = (state.selectedIndex - 1 + state.results.length) % state.results.length;
          updateActiveRowHighlight();
        }
      } else if (ev.key === "Enter") {
        ev.preventDefault();
        if (state.results.length) {
          selectResult(state.selectedIndex);
        }
      } else if (ev.key === "Escape") {
        ev.preventDefault();
        ev.stopPropagation();
        close();
      }
    });

    if (cats) {
      for (const btn of cats.querySelectorAll("[data-finder-cat], [data-cat]")) {
        btn.addEventListener("click", () => {
          state.category = btn.dataset.finderCat || btn.dataset.cat || "all";
          renderCategoryChips();
          runQuery(true);
          input.focus();
        });
      }
    }
  }

  function open(initialQuery = null) {
    wireDom();
    const modal = $("finder-modal");
    const input = $("finder-input");
    if (!modal || !input) return;

    state.open = true;
    modal.classList.remove("hidden");

    if (typeof initialQuery === "string") {
      input.value = initialQuery;
      state.query = initialQuery.trim();
    } else {
      state.query = input.value.trim();
    }

    renderCategoryChips();
    runQuery(true);

    requestAnimationFrame(() => {
      input.focus();
      input.select();
    });
  }

  function close() {
    const modal = $("finder-modal");
    if (modal) modal.classList.add("hidden");
    state.open = false;
    if (state.debounceTimer) {
      clearTimeout(state.debounceTimer);
      state.debounceTimer = null;
    }
    if (state.abortCtrl) {
      try { state.abortCtrl.abort(); } catch {}
      state.abortCtrl = null;
    }
  }

  function isOpen() {
    return Boolean(state.open);
  }

  // Global Ctrl+K / Cmd+K launcher
  window.addEventListener("keydown", (ev) => {
    const key = String(ev.key || "").toLowerCase();
    if ((ev.ctrlKey || ev.metaKey) && key === "k") {
      const target = ev.target;
      const tag = target?.tagName;
      const isFinderInput = target && target.id === "finder-input";
      const typingElsewhere = !isFinderInput && (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target?.isContentEditable);
      if (typingElsewhere) return;

      ev.preventDefault();
      if (state.open) close();
      else open();
      return;
    }

    if (ev.key === "Escape" && state.open) {
      ev.preventDefault();
      close();
    }
  });

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", wireDom);
  } else {
    wireDom();
  }

  window.SiltFinder = {
    open,
    close,
    isOpen,
  };
})();
