// Wave A4: First-Visit 5-Step Interactive Spotlight Tour & Illustrated Pixel Field Guide
// Renders real pixel sprites from sprites.js, portraits.js, and heraldry.js.

import { getSpriteAtlas, getCoinDataUrl } from "./iso/sprites.js";
import { getPortraitDataUrl } from "./iso/portraits.js";
import { getFactionHeraldry } from "./iso/heraldry.js";

const TOUR_SEEN_KEY = "silt_tour_seen_v1";

let hooks = {
  onOpenDistrict: null,
  onToggleBio: null,
  onToggleUnderground: null,
  onOpenTab: null,
  onSelectRandomCitizen: null,
  onExitZoom: null,
};

let tourState = {
  open: false,
  step: 0,
};

let guideOpen = false;
let guideAssetCache = null;

function esc(s) {
  return String(s ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function canvasToUrl(c) {
  if (!c || typeof c.toDataURL !== "function") return "";
  try {
    return c.toDataURL("image/png");
  } catch {
    return "";
  }
}

function makePixelCitizenIconUrl(tunicHex = "#a8b848", carryingHex = "#ffd84d", isHealer = false, isSick = false) {
  if (typeof document === "undefined") return "";
  const c = document.createElement("canvas");
  c.width = 16;
  c.height = 16;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;

  if (isSick) {
    ctx.fillStyle = "rgba(255, 68, 88, 0.35)";
    ctx.fillRect(2, 2, 12, 12);
  }
  // Shadow
  ctx.fillStyle = "rgba(0,0,0,0.5)";
  ctx.fillRect(5, 13, 6, 2);
  // Dark outline
  ctx.fillStyle = "#120e0b";
  ctx.fillRect(5, 3, 6, 11);
  // Head
  ctx.fillStyle = isSick ? "#c8d6a8" : "#e6c39c";
  ctx.fillRect(6, 4, 4, 3);
  // Tunic
  ctx.fillStyle = tunicHex;
  ctx.fillRect(6, 7, 4, 5);
  if (isHealer) {
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(7, 8, 2, 3);
    ctx.fillRect(6, 9, 4, 1);
  }
  // Carried item pip
  if (carryingHex) {
    ctx.fillStyle = "#120e0b";
    ctx.fillRect(10, 8, 4, 4);
    ctx.fillStyle = carryingHex;
    ctx.fillRect(11, 9, 2, 2);
  }
  return c.toDataURL("image/png");
}

function makeBioSwatchCanvasUrl(colorHex, isPathogen = false) {
  if (typeof document === "undefined") return "";
  const c = document.createElement("canvas");
  c.width = 24;
  c.height = 16;
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;

  // Isometric mini-diamond cell
  ctx.fillStyle = "#14110d";
  ctx.fillRect(0, 0, 24, 16);
  ctx.fillStyle = colorHex;
  ctx.beginPath();
  ctx.moveTo(12, 2);
  ctx.lineTo(22, 8);
  ctx.lineTo(12, 14);
  ctx.lineTo(2, 8);
  ctx.closePath();
  ctx.globalAlpha = isPathogen ? 0.55 : 0.72;
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.strokeStyle = colorHex;
  ctx.lineWidth = 1;
  ctx.stroke();

  // Living pixel colony cluster
  ctx.fillStyle = isPathogen ? "#ffe0e4" : "#fff8df";
  ctx.fillRect(11, 7, 2, 2);
  ctx.fillStyle = colorHex;
  ctx.fillRect(9, 8, 2, 1);
  ctx.fillRect(13, 6, 2, 2);
  return c.toDataURL("image/png");
}

const TOUR_STEPS = [
  {
    title: "Welcome to the Living Valley",
    targetSelector: ".center-stage",
    dock: "stage-bottom-center",
    body: "You are watching a living desert valley of ~1,500 individual simulated humans, cellular organisms, and AI stewards. Every harvest, caravan, rumor, and outbreak emerges live from ground-level physics and human choices.",
    tip: "Tip: Drag to pan, scroll to zoom, and hover any badge or glyph for a live causal explanation.",
    onEnter: () => {
      hooks.onToggleBio?.(false);
      hooks.onToggleUnderground?.(false);
      hooks.onExitZoom?.();
    },
  },
  {
    title: "Zoom Into a Living Town",
    targetSelector: "#view-iso",
    dock: "stage-bottom-center",
    body: "Double-clicking any province opens its living 16×16 SimCity-style isometric district. Watch real pixel citizens walk the streets, haul grain and stone, tend irrigated terraces, and raise new buildings under animated scaffolding.",
    tip: "Hover any walking citizen to see their role and live task — or click them to read their diary.",
    onEnter: () => {
      hooks.onToggleUnderground?.(false);
      hooks.onToggleBio?.(false);
      hooks.onOpenDistrict?.();
    },
  },
  {
    title: "Toggle [B] Cellular Biosphere",
    targetSelector: "#view-iso",
    dock: "stage-bottom-center",
    body: "Press [B] (or click [B: BIO CELLS]) to reveal the live 32×32 cellular biosphere beneath every street. Watch GrainCrop, SaltReed, AlkaliLichen, AmberMycelia, SporeCap, and crimson waterborne Pathogen plumes grow and compete with the aquifer.",
    tip: "Emerald cells feed the town; pulsing crimson plumes spread waterborne illness to nearby residents.",
    onEnter: () => {
      hooks.onOpenDistrict?.();
      hooks.onToggleUnderground?.(false);
      hooks.onToggleBio?.(true);
    },
  },
  {
    title: "Toggle [U] SC2K Underground X-Ray",
    targetSelector: "#view-iso",
    dock: "stage-bottom-center",
    body: "Press [U] (or click [U: UNDERGROUND]) to peel back the desert crust into a SimCity 2000 subterranean cutaway. Trace glowing verdigris aquifers, creeping alkali salt veins, pre-collapse stone conduits, and corrupt governors' hidden skimming vaults.",
    tip: "Works both in the zoomed 16×16 district and across the full Basin World Atlas!",
    onEnter: () => {
      hooks.onOpenDistrict?.();
      hooks.onToggleBio?.(false);
      hooks.onToggleUnderground?.(true);
    },
  },
  {
    title: "Follow the Story & Click Anyone",
    targetSelector: ".right-rail",
    dock: "stage-bottom-center",
    body: "Track unfolding intrigue in the Drama Spotlight and Chronicler Dispatches on the right. Click any walking pixel citizen on the street to inspect their Life Card, family ties, and diary — or toggle [🎬 FOLLOW] for hands-free aquarium mode!",
    tip: "Re-open this tour anytime with [? TOUR], or browse every sprite & icon in [? GUIDE].",
    showMeetButton: true,
    onEnter: () => {
      hooks.onToggleUnderground?.(false);
      hooks.onToggleBio?.(false);
      hooks.onOpenTab?.("story");
    },
  },
];

// ---------------------------------------------------------------------------
// Spotlight Tour DOM & Positioning
// ---------------------------------------------------------------------------
function ensureTourDom() {
  let root = document.getElementById("tour-overlay-root");
  if (root) return root;

  root = document.createElement("div");
  root.id = "tour-overlay-root";
  root.className = "tour-overlay-root hidden";
  root.innerHTML = `
    <div class="tour-highlight-ring" id="tour-highlight-ring"></div>
    <aside class="tour-card" id="tour-spotlight-card" role="dialog" aria-label="Interactive Living Valley Tour">
      <div class="tour-head">
        <span class="tour-title" id="tour-title">┌─ TOUR [1/5] ─┐</span>
        <button type="button" class="tbtn" id="btn-tour-close" title="Close Tour [Esc]">[×]</button>
      </div>
      <div class="tour-body" id="tour-body"></div>
      <div class="tour-tip" id="tour-tip"></div>
      <div class="tour-extra hidden" id="tour-extra">
        <button type="button" class="tbtn accent" id="btn-tour-meet-citizen">[👤 Meet a Citizen Now]</button>
      </div>
      <div class="tour-foot">
        <button type="button" class="tbtn" id="btn-tour-prev">[← PREV]</button>
        <span class="tour-dots" id="tour-dots"></span>
        <div class="tour-foot-right">
          <button type="button" class="tbtn" id="btn-tour-skip">[SKIP]</button>
          <button type="button" class="tbtn accent" id="btn-tour-next">[NEXT →]</button>
        </div>
      </div>
    </aside>
  `;
  document.body.appendChild(root);

  document.getElementById("btn-tour-close").onclick = () => closeTour(true);
  document.getElementById("btn-tour-skip").onclick = () => closeTour(true);
  document.getElementById("btn-tour-prev").onclick = () => {
    if (tourState.step > 0) goToTourStep(tourState.step - 1);
  };
  document.getElementById("btn-tour-next").onclick = () => {
    if (tourState.step < TOUR_STEPS.length - 1) {
      goToTourStep(tourState.step + 1);
    } else {
      closeTour(true);
    }
  };
  document.getElementById("btn-tour-meet-citizen").onclick = () => {
    closeTour(true);
    hooks.onSelectRandomCitizen?.();
  };

  window.addEventListener("resize", positionTourElements);
  return root;
}

function positionTourElements() {
  if (!tourState.open) return;
  const stepDef = TOUR_STEPS[tourState.step];
  const ring = document.getElementById("tour-highlight-ring");
  const card = document.getElementById("tour-spotlight-card");
  if (!stepDef || !ring || !card) return;

  const target = document.querySelector(stepDef.targetSelector);
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  if (target) {
    const r = target.getBoundingClientRect();
    const pad = 4;
    ring.style.display = "block";
    ring.style.left = `${Math.max(2, Math.round(r.left - pad))}px`;
    ring.style.top = `${Math.max(2, Math.round(r.top - pad))}px`;
    ring.style.width = `${Math.max(24, Math.round(r.width + pad * 2))}px`;
    ring.style.height = `${Math.max(24, Math.round(r.height + pad * 2))}px`;
  } else {
    ring.style.display = "none";
  }

  // Anchor floating tour card at bottom-center of the map canvas, always clear of #drama-spotlight
  const stageEl = document.querySelector(".stage-wrap") || document.querySelector(".center-stage");
  const spotlightEl = document.getElementById("drama-spotlight");
  const stageRect = stageEl ? stageEl.getBoundingClientRect() : null;
  const maxStageW = stageRect && stageRect.width > 240 ? stageRect.width - 28 : vw - 24;
  const cw = Math.min(410, Math.max(280, Math.round(maxStageW)));
  card.style.width = `${cw}px`;
  card.style.bottom = "auto";
  card.style.transform = "none";

  const ch = card.offsetHeight || 210;
  let left = Math.round((vw - cw) / 2);
  let top = Math.round(vh - ch - 64);

  if (stageRect && stageRect.width > 200 && stageRect.height > 180) {
    left = Math.round(stageRect.left + (stageRect.width - cw) / 2);
    top = Math.round(Math.min(stageRect.bottom - ch - 34, vh - ch - 64));
  }

  // Defensive check: ensure the tour card never overlaps #drama-spotlight
  if (spotlightEl) {
    const sp = spotlightEl.getBoundingClientRect();
    const overlapsSp =
      left < sp.right + 8 &&
      left + cw > sp.left - 8 &&
      top < sp.bottom + 8 &&
      top + ch > sp.top - 8;
    if (overlapsSp) {
      if (sp.left - cw - 16 >= 12) {
        left = Math.round(sp.left - cw - 16);
      } else {
        top = Math.round(Math.min(vh - ch - 16, sp.bottom + 12));
      }
    }
  }

  left = Math.max(12, Math.min(left, vw - cw - 12));
  top = Math.max(44, Math.min(top, vh - ch - 12));
  card.style.left = `${left}px`;
  card.style.top = `${top}px`;
}

function goToTourStep(idx) {
  const clamped = Math.max(0, Math.min(TOUR_STEPS.length - 1, idx));
  tourState.step = clamped;
  const stepDef = TOUR_STEPS[clamped];
  const root = ensureTourDom();
  root.classList.remove("hidden");

  try {
    stepDef.onEnter?.();
  } catch {}

  const titleEl = document.getElementById("tour-title");
  const bodyEl = document.getElementById("tour-body");
  const tipEl = document.getElementById("tour-tip");
  const extraEl = document.getElementById("tour-extra");
  const dotsEl = document.getElementById("tour-dots");
  const prevBtn = document.getElementById("btn-tour-prev");
  const nextBtn = document.getElementById("btn-tour-next");

  titleEl.textContent = `┌─ TOUR ${clamped + 1}/${TOUR_STEPS.length} · ${stepDef.title.toUpperCase()} ─┐`;
  bodyEl.textContent = stepDef.body;
  tipEl.textContent = stepDef.tip || "";
  extraEl.classList.toggle("hidden", !stepDef.showMeetButton);

  dotsEl.innerHTML = TOUR_STEPS.map((_, i) =>
    `<span class="tour-dot ${i === clamped ? "active" : i < clamped ? "done" : ""}">${i === clamped ? "●" : "○"}</span>`
  ).join("");

  prevBtn.disabled = clamped === 0;
  nextBtn.textContent = clamped === TOUR_STEPS.length - 1 ? "[✓ FINISH]" : "[NEXT →]";

  requestAnimationFrame(positionTourElements);
}

function closeTour(markSeen = true) {
  tourState.open = false;
  if (markSeen) {
    try {
      localStorage.setItem(TOUR_SEEN_KEY, "1");
    } catch {}
  }
  const root = document.getElementById("tour-overlay-root");
  if (root) root.classList.add("hidden");
}

// ---------------------------------------------------------------------------
// Illustrated Pixel Field Guide Modal
// ---------------------------------------------------------------------------
function getGuideAssets() {
  if (guideAssetCache) return guideAssetCache;
  const atlas = getSpriteAtlas();
  const h1 = getFactionHeraldry({ id: 1, name: "Cistern Pact", actor_kind: "sovereign" });
  const hSynd = getFactionHeraldry({ id: 9, name: "Amber Syndicate", actor_kind: "syndicate" });

  guideAssetCache = {
    hold: canvasToUrl(atlas.getHoldSprite(h1.primary, 0)),
    granary: canvasToUrl(atlas.getGranarySprite(45, false)),
    sluice: canvasToUrl(atlas.buildings.sluice_ok),
    scaffolding: canvasToUrl(atlas.buildings.scaffolding[0]),
    archive: canvasToUrl(atlas.buildings.archive),
    hoardVault: canvasToUrl(atlas.buildings.hoard_vault.med[0]),
    caravan: canvasToUrl(atlas.entities.caravan[0]),
    courier: canvasToUrl(atlas.entities.courier_dip[0]),
    refugeeInf: canvasToUrl(atlas.entities.refugee_infected[0]),
    scarAquifer: canvasToUrl(atlas.scars.collapsed_aquifer[0]),
    scarSalt: canvasToUrl(atlas.scars.salt_sinkhole[0]),
    waxFog: canvasToUrl(atlas.decals.wax_fog_stamp),
    customs: canvasToUrl(atlas.decals.customs_banner),
    coinPure: getCoinDataUrl(0.96, false),
    coinLead: getCoinDataUrl(0.45, true),
    crest: h1.crestDataUrl,
    syndCrest: hSynd.crestDataUrl,
    portraitGov: getPortraitDataUrl({ id: 11, name: "Maren Saltborn", role: "governor", factionColor: h1.primary }),
    portraitHealer: getPortraitDataUrl({ id: 27, name: "Talia Reed", role: "governor", factionColor: "#3ee888" }),
    citizenFarmer: makePixelCitizenIconUrl("#a8b848", "#ffd84d", false, false),
    citizenHealer: makePixelCitizenIconUrl("#3ee888", "#5ceeff", true, false),
    citizenSick: makePixelCitizenIconUrl("#d47a44", null, false, true),
    bioGrain: makeBioSwatchCanvasUrl("#76d160", false),
    bioReed: makeBioSwatchCanvasUrl("#4ad1bc", false),
    bioLichen: makeBioSwatchCanvasUrl("#e0dac8", false),
    bioMycelia: makeBioSwatchCanvasUrl("#f0b341", false),
    bioSpore: makeBioSwatchCanvasUrl("#d96be8", false),
    bioPathogen: makeBioSwatchCanvasUrl("#ff3048", true),
  };
  return guideAssetCache;
}

function guideRow(imgUrl, title, desc, imgClass = "guide-sprite-img") {
  return `
    <div class="guide-item">
      <div class="guide-sprite-box">
        ${imgUrl ? `<img class="${imgClass}" src="${imgUrl}" alt="${esc(title)}" />` : `<span class="guide-fallback">◈</span>`}
      </div>
      <div class="guide-item-text">
        <div class="guide-item-title">${esc(title)}</div>
        <div class="guide-item-desc">${esc(desc)}</div>
      </div>
    </div>`;
}

function ensureGuideDom() {
  let modal = document.getElementById("field-guide-modal");
  if (modal) return modal;

  const a = getGuideAssets();
  modal = document.createElement("div");
  modal.id = "field-guide-modal";
  modal.className = "guide-backdrop hidden";
  modal.setAttribute("role", "dialog");
  modal.setAttribute("aria-label", "Silt & Seal Illustrated Pixel Field Guide");
  modal.innerHTML = `
    <div class="guide-modal">
      <div class="guide-head">
        <span>╔═ SILT &amp; SEAL · ILLUSTRATED PIXEL FIELD GUIDE ═╗</span>
        <button type="button" class="tbtn" id="btn-guide-close">[× CLOSE]</button>
      </div>
      <div class="guide-body">
        <section class="guide-section">
          <h4>┌─ LIVING TOWN &amp; PEOPLE ─┐</h4>
          <div class="guide-grid">
            ${guideRow(a.hold, "Settlement Hold (⌂)", "Regional capital, seat of the governor, and focal point of each 16×16 living town.")}
            ${guideRow(a.citizenFarmer, "Walking Citizens (Roles & Cargo)", "Individual humans walking streets in role-colored tunics, carrying grain, water, stone, or spores.")}
            ${guideRow(a.citizenHealer, "Healers & Builders", "Emerald-cross Healers tend sick neighbors while terracotta Builders raise scaffolded structures.")}
            ${guideRow(a.portraitGov, "Click Any Citizen → Life Card", "Procedural pixel portraits paired with health, mood, social ties, immunity, and a personal life diary.")}
            ${guideRow(a.scaffolding, "Civilian Scaffolding (⚒)", "Prosperous residents self-build tenements, workshops, quarries, and bazaars tile by tile.")}
            ${guideRow(a.sluice, "Pre-Collapse Sluice & Granary (≡)", "Ancient canal gates and food silos keeping regional water tables and granary days alive.")}
          </div>
        </section>

        <section class="guide-section">
          <h4>┌─ CELLULAR LIFE &amp; PATHOGENS ([B] LAYER) ─┐</h4>
          <div class="guide-grid">
            ${guideRow(a.bioGrain, "GrainCrop (#76d160)", "Irrigated food crops thriving on sweet, watered silt; harvested daily by town Farmers.")}
            ${guideRow(a.bioReed, "SaltReed (#4ad1bc)", "Hardy canal-bank reeds that tolerate brackish seepage and slowly filter alkaline soil.")}
            ${guideRow(a.bioLichen, "AlkaliLichen (#e0dac8)", "Pale desert crust organism colonizing dry, salted flats where crops cannot survive.")}
            ${guideRow(a.bioMycelia, "AmberMycelia (#f0b341)", "Symbiotic amber fungal mats digesting organic compost across damp district soil.")}
            ${guideRow(a.bioSpore, "SporeCap (#d96be8)", "Dense purple fruiting bodies releasing airborne spores — valuable if stabilized, dangerous if blighted.")}
            ${guideRow(a.bioPathogen, "Pathogen Plumes & Sick Citizens", "Pulsing crimson waterborne/airborne plumes infect nearby citizens until Healers & immunity halt the outbreak.")}
            ${guideRow(a.refugeeInf, "Contagion Refugee Wave (☣)", "Displaced POP columns fleeing famine or spore blooms that can carry illness to neighboring towns.")}
            ${guideRow(a.scarAquifer, "Permanent World Scars (☈)", "Irreversible basin catastrophes — Collapsed Aquifers, Salt Sinkholes, Vitrified Passes, Scorched Vaults.")}
          </div>
        </section>

        <section class="guide-section">
          <h4>┌─ ECONOMY, HERALDRY &amp; SECRETS ─┐</h4>
          <div class="guide-grid">
            ${guideRow(a.coinPure, "Pure Gold vs. Debased Coin", "Sovereign coins tarnish from gold to oxidized brass and chipped lead as rulers debase currency or default.")}
            ${guideRow(a.crest, "Faction Heraldry & Free Powers", "Unique pixel shield crests identify sovereign realms, Merchant Syndicates, Mercenaries, and Wandering Cults.")}
            ${guideRow(a.caravan, "Caravans & Sealed Couriers (♦ ✉)", "Physical convoys haul food and water along trade arcs while couriers carry reports — and forged letters.")}
            ${guideRow(a.waxFog, "Cracked Wax Seal (Epistemic Fog)", "Marks falsified governor reports, street-vs-official price fog, and remelted diplomatic seals.")}
            ${guideRow(a.hoardVault, "Secret Skimming Vault ([U] Layer)", "Pulsing crimson subterranean hoards where corrupt governors hide skimmed granary rations.")}
            ${guideRow(a.customs, "Customs Seizure Banner (⚖)", "Hanging golden scales show a Merchant Syndicate has foreclosed a defaulted sovereign's port tariffs.")}
          </div>
        </section>

        <section class="guide-section">
          <h4>┌─ CONTROLS &amp; SHORTCUTS ─┐</h4>
          <div class="guide-shortcuts">
            <div class="sc-row"><kbd>Double-Click</kbd><span>Zoom into any province's 16×16 Living Town diorama</span></div>
            <div class="sc-row"><kbd>B</kbd><span>Toggle 32×32 Cellular Biosphere overlay (crops, fungi &amp; pathogen plumes)</span></div>
            <div class="sc-row"><kbd>U</kbd><span>Toggle SC2K Underground X-Ray Cutaway (aquifers, salt veins &amp; hoard vaults)</span></div>
            <div class="sc-row"><kbd>R</kbd><span>Reset isometric camera &amp; zoom smoothly</span></div>
            <div class="sc-row"><kbd>Esc</kbd><span>Return to Basin Atlas / close modal / disarm GM tool</span></div>
            <div class="sc-row"><kbd>Click Citizen</kbd><span>Open individual Citizen Life Card, social ties &amp; personal diary</span></div>
            <div class="sc-row"><kbd>[🎬 FOLLOW]</kbd><span>Hands-free Cinema Mode — smoothly pans to latest basin drama every 12s</span></div>
          </div>
        </section>
      </div>
      <div class="guide-foot">
        <button type="button" class="tbtn" id="btn-guide-start-tour">[▶ Replay 5-Step Tour]</button>
        <button type="button" class="tbtn accent" id="btn-guide-ok">[✓ GOT IT]</button>
      </div>
    </div>
  `;
  document.body.appendChild(modal);

  modal.addEventListener("click", (ev) => {
    if (ev.target === modal) closeFieldGuide();
  });
  document.getElementById("btn-guide-close").onclick = closeFieldGuide;
  document.getElementById("btn-guide-ok").onclick = closeFieldGuide;
  document.getElementById("btn-guide-start-tour").onclick = () => {
    closeFieldGuide();
    openTour(0);
  };
  return modal;
}

function closeFieldGuide() {
  guideOpen = false;
  const modal = document.getElementById("field-guide-modal");
  if (modal) modal.classList.add("hidden");
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------
export function initOnboarding(callbacks = {}) {
  hooks = {
    onOpenDistrict: callbacks.onOpenDistrict || null,
    onToggleBio: callbacks.onToggleBio || null,
    onToggleUnderground: callbacks.onToggleUnderground || null,
    onOpenTab: callbacks.onOpenTab || null,
    onSelectRandomCitizen: callbacks.onSelectRandomCitizen || null,
    onExitZoom: callbacks.onExitZoom || null,
  };
  ensureTourDom();
}

export function maybeAutoStartTour() {
  try {
    if (localStorage.getItem(TOUR_SEEN_KEY)) return false;
  } catch {
    return false;
  }
  if (tourState.open || guideOpen) return false;
  openTour(0);
  return true;
}

export function openTour(startStep = 0) {
  closeFieldGuide();
  tourState.open = true;
  goToTourStep(startStep);
}

export function openFieldGuide() {
  closeTour(false);
  guideOpen = true;
  const modal = ensureGuideDom();
  modal.classList.remove("hidden");
}

export function closeOnboardingOverlays() {
  let closed = false;
  if (tourState.open) {
    closeTour(true);
    closed = true;
  }
  if (guideOpen) {
    closeFieldGuide();
    closed = true;
  }
  return closed;
}
