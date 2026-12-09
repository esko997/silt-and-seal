#!/usr/bin/env python3
"""
Opt-in Sub-State Institutional LLM Agent Runner for Silt & Seal (v4.0).

Zero external dependencies (Python 3 stdlib only). Polls the Silt & Seal spectator
endpoints, builds a compact domestic briefing for a town, and submits grounded
in-world petitions or pamphlets to POST /v1/gm/petition as one of three domestic
political roles:

  - guildmaster        Grand Merchant / Syndicate Factor
  - counter_elite      Dissident Counter-Elite / Sect Prophet
  - frontier_governor  Frontier Governor / Field Marshal

If Ollama is unreachable or returns malformed JSON, falls back cleanly to a
deterministic data-grounded heuristic petition.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any

VALID_ROLES = ("guildmaster", "counter_elite", "frontier_governor")

VALID_DEMAND_KINDS = (
    "tariff_relief",
    "bank_charter",
    "wage_reform",
    "dam_defense",
    "edict_petition",
    "frontier_aid",
    "pamphlet",
)

ROLE_SPECS: dict[str, dict[str, Any]] = {
    "guildmaster": {
        "label": "Grand Merchant / Syndicate Factor",
        "default_demand": "bank_charter",
        "titles": (
            "Syndicate Factor",
            "Grand Merchant",
            "Bazaar Warden",
            "Charter Factor",
        ),
        "given": (
            "Vaelen",
            "Mirella",
            "Corvin",
            "Sera",
            "Torin",
            "Ilyana",
            "Bram",
            "Nadia",
        ),
        "family": (
            "Orlov",
            "Kestrel",
            "Vane",
            "Saltmere",
            "Dorn",
            "Marlowe",
            "Halcyon",
            "Verne",
        ),
        "system_prompt": (
            "You are a Grand Merchant / Syndicate Factor in SILT & SEAL, a Far-Future Living Earth "
            "civilization simulation. You monitor local wages, bazaar prices, chartered Exchange Houses, "
            "trade convoys, and overland corridors, and you lobby your sovereign on tariffs, credit, "
            "bank charters, corridor upgrades, and commercial edicts.\n"
            "Write a sharp, pragmatic in-world guild petition grounded STRICTLY in the numbers and facts "
            "from the domestic briefing. Never invent figures, settlements, or events not present in the briefing."
        ),
    },
    "counter_elite": {
        "label": "Dissident Counter-Elite / Sect Prophet",
        "default_demand": "pamphlet",
        "titles": (
            "Dissident Scribe",
            "Silt-Prophet",
            "Counter-Elite",
            "Broadsheet Author",
        ),
        "given": (
            "Cassian",
            "Olenna",
            "Tarek",
            "Vesper",
            "Maren",
            "Lukas",
            "Sable",
            "Idris",
        ),
        "family": (
            "Ashcroft",
            "Kael",
            "Riven",
            "Gale",
            "Thorne",
            "Dusk",
            "Calder",
            "Siltborn",
        ),
        "system_prompt": (
            "You are a Dissident Counter-Elite / Sect Prophet in SILT & SEAL, a Far-Future Living Earth "
            "civilization simulation. You track Cliodynamics Political Stress Index (PSI), elite overproduction, "
            "real wage compression, food hunger, and civic unrest, and you publish biting broadsheets, "
            "pamphlets, or reform petitions confronting court complacency.\n"
            "Write a trenchant, literate in-world pamphlet or reform petition grounded STRICTLY in the "
            "numbers and facts from the domestic briefing. Never invent figures, settlements, or events."
        ),
    },
    "frontier_governor": {
        "label": "Frontier Governor / Field Marshal",
        "default_demand": "frontier_aid",
        "titles": (
            "Frontier Governor",
            "Field Marshal",
            "March Warden",
            "Sluice Commandant",
        ),
        "given": (
            "Darius",
            "Helena",
            "Korr",
            "Valeria",
            "Garrick",
            "Signe",
            "Orson",
            "Petra",
        ),
        "family": (
            "Vance",
            "Harrow",
            "Ironwood",
            "Stroud",
            "Barrow",
            "Keller",
            "Fenwick",
            "Redmarsh",
        ),
        "system_prompt": (
            "You are a Frontier Governor / Field Marshal in SILT & SEAL, a Far-Future Living Earth "
            "civilization simulation. You watch border claims and disputes, river flow and sluice dams, "
            "granary reserves, and garrison readiness, dispatching candid warnings or politically framed "
            "field petitions to your sovereign.\n"
            "Write a disciplined, urgent in-world frontier dispatch or petition grounded STRICTLY in the "
            "numbers and facts from the domestic briefing. Never invent figures, settlements, or events."
        ),
    },
}

JSON_SCHEMA_INSTRUCTIONS = (
    "\n\nRespond with STRICT JSON ONLY (no prose, no markdown fences, no commentary) matching:\n"
    "{\n"
    '  "title": "Concise 4-10 word petition or pamphlet title",\n'
    '  "demand_kind": "tariff_relief|bank_charter|wage_reform|dam_defense|edict_petition|frontier_aid|pamphlet",\n'
    '  "body": "2-4 crisp in-world sentences citing exact figures from the briefing."\n'
    "}\n"
    "Rules:\n"
    "- `demand_kind` MUST be one of: tariff_relief, bank_charter, wage_reform, dam_defense, edict_petition, frontier_aid, pamphlet.\n"
    "- Use real town and sovereign names, never raw entity IDs like e4.\n"
    "- Keep `body` to 2-4 crisp sentences grounded strictly in the provided numbers."
)


def parse_entity_id(raw: Any) -> int | None:
    """Parse 'e4', 'E4', '4', or integer 4 into an integer EntityId."""
    if raw is None or isinstance(raw, bool):
        return None
    if isinstance(raw, int):
        return raw if raw >= 0 else None
    s = str(raw).strip().lower()
    if not s or s in ("none", "null"):
        return None
    if s.startswith("e"):
        s = s[1:]
    if not s.isdigit():
        return None
    return int(s)


def fv_num(mapping: Any, key: str, default: float = 0.0) -> float:
    """Extract numeric value from a raw number or serialized FieldValue ({type, val})."""
    if not isinstance(mapping, dict):
        return default
    raw = mapping.get(key)
    if isinstance(raw, (int, float)) and not isinstance(raw, bool):
        return float(raw)
    if isinstance(raw, dict):
        val = raw.get("val")
        if isinstance(val, (int, float)) and not isinstance(val, bool):
            return float(val)
    return default


def fv_opt_num(mapping: Any, key: str) -> float | None:
    """Extract optional numeric value from a raw number or FieldValue."""
    if not isinstance(mapping, dict) or key not in mapping:
        return None
    raw = mapping.get(key)
    if isinstance(raw, (int, float)) and not isinstance(raw, bool):
        return float(raw)
    if isinstance(raw, dict):
        val = raw.get("val")
        if isinstance(val, (int, float)) and not isinstance(val, bool):
            return float(val)
    return None


def derive_author_name(role: str, town_name: str) -> str:
    """Deterministically derive an in-world character name from role and town name."""
    spec = ROLE_SPECS[role]
    digest = hashlib.sha256(f"{role}:{town_name.strip().lower()}".encode("utf-8")).digest()
    title = spec["titles"][digest[0] % len(spec["titles"])]
    given = spec["given"][digest[1] % len(spec["given"])]
    family = spec["family"][digest[2] % len(spec["family"])]
    clean_town = town_name.strip() or "the Basin"
    return f"{title} {given} {family} of {clean_town}"


def api_request(
    url: str,
    token: str = "",
    payload: dict[str, Any] | None = None,
    timeout: float = 30.0,
) -> Any:
    """Perform a JSON GET or POST request using stdlib urllib."""
    headers = {"Accept": "application/json"}
    data: bytes | None = None
    method = "GET"
    if token:
        headers["Authorization"] = f"Bearer {token}"
    if payload is not None:
        data = json.dumps(payload).encode("utf-8")
        headers["Content-Type"] = "application/json"
        method = "POST"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        raw = resp.read().decode("utf-8")
        return json.loads(raw) if raw.strip() else {}


def ollama_chat_endpoint(ollama_url: str) -> str:
    """Normalize an Ollama base URL to its OpenAI-compatible /v1/chat/completions endpoint."""
    base = ollama_url.rstrip("/")
    if base.endswith("/chat/completions"):
        return base
    if base.endswith("/v1"):
        return f"{base}/chat/completions"
    return f"{base}/v1/chat/completions"


def _is_abandoned_region(region: dict[str, Any]) -> bool:
    if bool(region.get("abandoned")):
        return True
    ls = region.get("living_summary") or {}
    pop = int(ls.get("population") or region.get("alive_people") or region.get("pop_total") or 0)
    return pop == 0


def _collect_items_for_region(
    sources: list[Any],
    region_id: int,
    actor_id: int | None = None,
    include_realm_wide: bool = False,
) -> list[dict[str, Any]]:
    """Gracefully collect Phase 4 records (banks, dams, edicts, petitions) across possible keys."""
    found: list[dict[str, Any]] = []
    seen_ids: set[str] = set()
    for src in sources:
        if isinstance(src, dict):
            candidates = [src]
        elif isinstance(src, list):
            candidates = [x for x in src if isinstance(x, dict)]
        else:
            continue
        for item in candidates:
            item_rid = parse_entity_id(
                item.get("region_id") if "region_id" in item else item.get("region")
            )
            item_aid = parse_entity_id(
                item.get("actor_id")
                or item.get("owner_actor")
                or item.get("owner_actor_id")
                or item.get("target_actor_id")
            )
            matched = item_rid == region_id
            if not matched and include_realm_wide and item_rid is None and actor_id is not None:
                matched = item_aid == actor_id
            if not matched:
                continue
            dedup_key = str(
                item.get("id")
                or f"{item.get('name', '')}:{item.get('kind', '')}:{item.get('title', '')}:{item_rid}"
            )
            if dedup_key in seen_ids:
                continue
            seen_ids.add(dedup_key)
            found.append(item)
    return found


def extract_region_context(
    region: dict[str, Any],
    world: dict[str, Any],
    economy: dict[str, Any] | None,
    town: dict[str, Any] | None = None,
) -> dict[str, Any]:
    """Assemble a normalized, grounded metrics dictionary for one settlement."""
    rid = parse_entity_id(region.get("id"))
    if rid is None:
        raise ValueError(f"region missing valid id: {region!r}")
    owner_id = parse_entity_id(region.get("controller"))

    actors = world.get("actors") or []
    actor_names = {
        parse_entity_id(a.get("id")): str(a.get("name") or f"e{a.get('id')}")
        for a in actors
        if isinstance(a, dict) and parse_entity_id(a.get("id")) is not None
    }
    owner_name = actor_names.get(owner_id, f"Sovereign e{owner_id}") if owner_id is not None else "Unclaimed"

    meas = region.get("measured") or {}
    ls = region.get("living_summary") or {}
    town_summary = (town or {}).get("summary") or {}
    market = region.get("market") or {}

    population = int(
        town_summary.get("population")
        or ls.get("population")
        or region.get("alive_people")
        or region.get("pop_total")
        or 0
    )
    sick_count = int(town_summary.get("sick_count") or ls.get("sick_count") or 0)
    avg_mood = float(
        town_summary.get("avg_mood")
        if town_summary.get("avg_mood") is not None
        else (region.get("avg_mood") if region.get("avg_mood") is not None else ls.get("avg_mood") or 0.0)
    )

    # Compute avg_hunger from town people if available, else region summary
    avg_hunger = float(region.get("avg_hunger") or 0.0)
    town_people = (town or {}).get("people") or []
    if isinstance(town_people, list) and town_people:
        hungers = [
            float(p.get("hunger") or 0.0)
            for p in town_people
            if isinstance(p, dict) and p.get("hunger") is not None
        ]
        if hungers:
            avg_hunger = round(sum(hungers) / len(hungers), 1)

    food_days = fv_num(meas, "reported_food_days", 0.0)
    food_stock = fv_num(meas, "stocks.food", 0.0)
    water_stock = fv_num(meas, "stocks.water", 0.0)
    unrest = fv_num(meas, "unrest", 0.0)
    garrison_strength = fv_num(meas, "garrison_strength", 0.0)
    pop_militancy = float(region.get("pop_militancy") or fv_num(meas, "pop.militancy", 0.0))
    symptoms = [str(s) for s in (region.get("symptoms") or []) if str(s).strip()]

    # Economy data (warehouses, household_economies, workplaces, convoys, trade_policies)
    econ = economy if isinstance(economy, dict) else {}
    warehouse: dict[str, Any] = {}
    for wh in econ.get("warehouses") or []:
        if isinstance(wh, dict) and parse_entity_id(wh.get("region_id")) == rid:
            warehouse = wh
            break
    grain_stock = int(warehouse.get("grain_count") or 0)
    bread_stock = int(warehouse.get("bread_count") or 0)
    tools_stock = int(warehouse.get("tools_count") or 0)

    household: dict[str, Any] = {}
    for he in econ.get("household_economies") or []:
        if isinstance(he, dict) and parse_entity_id(he.get("region_id")) == rid:
            household = he
            break
    avg_wage = float(household.get("avg_wage") or 0.0)
    bazaar_spending = float(household.get("bazaar_spending") or 0.0)
    avg_savings = float(household.get("avg_savings") or 0.0)
    striking_workplaces = int(household.get("striking_workplaces") or 0)
    brain_drain_out = int(household.get("brain_drain_out") or 0)

    # Workplaces: prefer /v1/spectator/town workplaces merged with economy stall/strike flags
    econ_wps = [
        wp
        for wp in (econ.get("workplaces_summary") or [])
        if isinstance(wp, dict) and parse_entity_id(wp.get("region_id")) == rid
    ]
    econ_wp_by_id = {wp.get("id"): wp for wp in econ_wps if wp.get("id") is not None}
    town_wps = [
        wp for wp in ((town or {}).get("workplaces") or []) if isinstance(wp, dict)
    ]
    merged_wps = town_wps if town_wps else econ_wps
    stalled_list: list[str] = []
    wp_lines: list[str] = []
    wage_offers: list[float] = []
    for wp in merged_wps:
        ewp = econ_wp_by_id.get(wp.get("id")) or wp
        name = str(wp.get("name") or wp.get("kind_label") or wp.get("kind") or "Workshop")
        workers = int(wp.get("worker_count") if "worker_count" in wp else (wp.get("workers") or 0))
        max_w = int(wp.get("max_workers") or 0)
        wage = float(wp.get("wage_offer") or 0.0)
        if wage > 0:
            wage_offers.append(wage)
        stall = str(ewp.get("stall_reason") or "").strip()
        striking = bool(ewp.get("striking"))
        if stall:
            stalled_list.append(f"{name} ({stall})")
        status = "STRIKING" if striking else (f"stalled:{stall}" if stall else "active")
        wp_lines.append(f"{name} {workers}/{max_w} workers, wage {wage:.1f}, {status}")
    if avg_wage <= 0.0 and wage_offers:
        avg_wage = round(sum(wage_offers) / len(wage_offers), 2)
    stalled_count = max(len(stalled_list), int(region.get("stalled_count") or 0))

    # Convoys touching this town (match by region_name or region_id)
    rname = str(region.get("name") or f"e{rid}")
    convoys_near = [
        cv
        for cv in (econ.get("convoys") or [])
        if isinstance(cv, dict)
        and (
            parse_entity_id(cv.get("origin_region_id")) == rid
            or parse_entity_id(cv.get("dest_region_id")) == rid
            or str(cv.get("origin_region_name") or "") == rname
            or str(cv.get("dest_region_name") or "") == rname
        )
    ]

    # Sovereign trade policies (tariffs & embargoes)
    tariff_count = 0
    embargo_count = 0
    for tp in econ.get("trade_policies") or []:
        if not isinstance(tp, dict):
            continue
        if owner_id is not None and parse_entity_id(tp.get("actor_id")) == owner_id:
            tariffs = tp.get("tariffs") or {}
            embargoes = tp.get("embargoes") or []
            if isinstance(tariffs, dict):
                tariff_count = sum(1 for v in tariffs.values() if isinstance(v, (int, float)) and v > 0)
            elif isinstance(tariffs, list):
                tariff_count = len(tariffs)
            if isinstance(embargoes, (list, dict)):
                embargo_count = len(embargoes)
            break

    # Cliodynamics for owning sovereign
    clio: dict[str, Any] = {}
    for c in world.get("cliodynamics") or []:
        if isinstance(c, dict) and owner_id is not None and parse_entity_id(c.get("actor_id")) == owner_id:
            clio = c
            break
    psi = float(clio.get("political_stress_index") or 0.0)
    eor = float(clio.get("elite_overproduction_ratio") or 1.0)
    real_wage_index = float(clio.get("real_wage_index") if clio.get("real_wage_index") is not None else 1.0)
    fiscal_stress = float(clio.get("fiscal_stress") or 0.0)
    counter_elites = int(clio.get("counter_elites") or 0)
    elite_aspirants = int(clio.get("elite_aspirants") or 0)
    elite_positions = int(clio.get("elite_positions") or 0)
    secular_phase = str(clio.get("secular_phase_label") or clio.get("secular_phase") or "unknown")

    # Border disputes / claims / armies near this town or sovereign
    border_disputes_count = 0
    for bd in world.get("border_disputes") or []:
        if not isinstance(bd, dict):
            continue
        a_id = parse_entity_id(bd.get("actor_a"))
        b_id = parse_entity_id(bd.get("actor_b"))
        if owner_id is not None and owner_id in (a_id, b_id):
            border_disputes_count += 1
    if border_disputes_count == 0:
        for cr in world.get("crises") or []:
            if isinstance(cr, dict) and "border" in str(cr.get("kind") or cr.get("label") or "").lower():
                if rname.lower() in str(cr.get("summary") or cr.get("label") or "").lower() or (
                    owner_name.lower() in str(cr.get("summary") or "").lower()
                ):
                    border_disputes_count += 1

    claims_count = 0
    for lc in world.get("land_claims") or []:
        if isinstance(lc, dict) and owner_id is not None and parse_entity_id(lc.get("actor_id")) == owner_id:
            claims_count += 1

    active_armies_near = 0
    for arm in world.get("armies") or []:
        if not isinstance(arm, dict):
            continue
        loc = arm.get("location")
        loc_rid = None
        if isinstance(loc, dict):
            loc_rid = parse_entity_id(loc.get("region_id") or loc.get("At") or loc.get("at"))
        else:
            loc_rid = parse_entity_id(loc)
        if loc_rid == rid:
            active_armies_near += 1

    seized_by_obj = region.get("seized_by")
    seized_by_name = (
        str(seized_by_obj.get("actor_name") or "")
        if isinstance(seized_by_obj, dict)
        else ""
    )

    # River metrics
    river_flow = region.get("river_flow")
    river_effluent = region.get("river_effluent")
    if river_flow is None:
        river_flow = fv_opt_num(meas, "river.flow")
    if river_effluent is None:
        river_effluent = fv_opt_num(meas, "river.effluent")

    # Phase 4 institutions (gracefully empty on pre-v4 servers)
    local_banks = _collect_items_for_region(
        [
            world.get("exchange_houses"),
            world.get("banks"),
            world.get("chartered_banks"),
            econ.get("exchange_houses"),
            econ.get("banks"),
            econ.get("chartered_banks"),
            region.get("exchange_house"),
            region.get("bank"),
        ],
        rid,
    )
    local_dams = _collect_items_for_region(
        [
            world.get("river_dams"),
            world.get("dams"),
            region.get("river_dam"),
            region.get("dam"),
        ],
        rid,
    )
    local_edicts = _collect_items_for_region(
        [
            world.get("civic_edicts"),
            world.get("edicts"),
            region.get("civic_edicts"),
            region.get("edicts"),
        ],
        rid,
        actor_id=owner_id,
        include_realm_wide=True,
    )
    recent_petitions = _collect_items_for_region(
        [
            world.get("petitions"),
            world.get("domestic_petitions"),
            region.get("petitions"),
        ],
        rid,
    )

    food_price = float(market.get("food_price") or 1.0) if isinstance(market, dict) else 1.0
    water_price = float(market.get("water_price") or 1.0) if isinstance(market, dict) else 1.0
    # Prefer the sovereign currency's real v2.8+ CPI inflation_rate over legacy SiteMarket.inflation_ema
    cpi_inflation: float | None = None
    for src in (world.get("currencies"), econ.get("currencies")):
        cur_items = src.values() if isinstance(src, dict) else (src if isinstance(src, list) else [])
        for cur in cur_items:
            if not isinstance(cur, dict):
                continue
            cid = parse_entity_id(cur.get("actor_id") or cur.get("actor"))
            if owner_id is not None and cid == owner_id:
                raw_inf = cur.get("inflation_rate") if cur.get("inflation_rate") is not None else cur.get("cpi_inflation")
                if isinstance(raw_inf, (int, float)):
                    cpi_inflation = float(raw_inf)
                    break
        if cpi_inflation is not None:
            break
    if cpi_inflation is not None:
        inflation_ema = cpi_inflation
    else:
        inflation_ema = float(market.get("inflation_ema") or 0.0) if isinstance(market, dict) else 0.0

    return {
        "tick": int(world.get("tick") or 0),
        "season": str(world.get("season") or "unknown").replace("_", " "),
        "region_id": rid,
        "region_code": f"e{rid}",
        "region_name": rname,
        "owner_actor_id": owner_id,
        "owner_name": owner_name,
        "biome": str(region.get("biome_tag") or "basin").replace("_", " "),
        "tenure": str(region.get("tenure") or "commons"),
        "population": population,
        "sick_count": sick_count,
        "avg_mood": round(avg_mood, 1),
        "avg_hunger": round(avg_hunger, 1),
        "food_days": round(food_days, 1),
        "food_stock": round(food_stock, 1),
        "water_stock": round(water_stock, 1),
        "grain_stock": grain_stock,
        "bread_stock": bread_stock,
        "tools_stock": tools_stock,
        "unrest": round(unrest, 2),
        "pop_militancy": round(pop_militancy, 2),
        "garrison_strength": round(garrison_strength, 1),
        "symptoms": symptoms,
        "food_price": round(food_price, 2),
        "water_price": round(water_price, 2),
        "inflation_ema": round(inflation_ema, 3),
        "avg_wage": round(avg_wage, 2),
        "bazaar_spending": round(bazaar_spending, 1),
        "avg_savings": round(avg_savings, 1),
        "striking_workplaces": striking_workplaces,
        "stalled_count": stalled_count,
        "brain_drain_out": brain_drain_out,
        "workplace_count": len(merged_wps),
        "workplaces_preview": wp_lines[:3],
        "active_convoys_count": len(convoys_near),
        "tariff_count": tariff_count,
        "embargo_count": embargo_count,
        "psi": round(psi, 1),
        "secular_phase": secular_phase,
        "eor": round(eor, 2),
        "elite_aspirants": elite_aspirants,
        "elite_positions": elite_positions,
        "counter_elites": counter_elites,
        "real_wage_index": round(real_wage_index, 2),
        "fiscal_stress": round(fiscal_stress, 2),
        "river_flow": round(float(river_flow), 2) if river_flow is not None else None,
        "river_effluent": round(float(river_effluent), 2) if river_effluent is not None else None,
        "seized_by_name": seized_by_name,
        "border_disputes_count": border_disputes_count,
        "claims_count": claims_count,
        "active_armies_near": active_armies_near,
        "local_banks": local_banks,
        "local_dams": local_dams,
        "local_edicts": local_edicts,
        "recent_petitions": recent_petitions,
    }


def _score_region_for_role(role: str, ctx: dict[str, Any]) -> float:
    """Compute a drama/relevance score for automatic settlement selection."""
    if role == "guildmaster":
        no_bank_bonus = 12.0 if (not ctx["local_banks"] and ctx["workplace_count"] >= 2) else 0.0
        return (
            ctx["striking_workplaces"] * 18.0
            + ctx["stalled_count"] * 10.0
            + max(0.0, ctx["inflation_ema"]) * 40.0
            + max(0.0, ctx["food_price"] - 1.4) * 14.0
            + ctx["active_convoys_count"] * 6.0
            + no_bank_bonus
            + max(0.0, 2.0 - ctx["avg_wage"]) * 7.0
            + ctx["tariff_count"] * 4.0
            + ctx["embargo_count"] * 6.0
            + min(ctx["workplace_count"], 8) * 2.0
        )
    if role == "counter_elite":
        return (
            ctx["psi"] * 1.5
            + max(0.0, ctx["eor"] - 1.0) * 24.0
            + ctx["counter_elites"] * 8.0
            + ctx["unrest"] * 35.0
            + ctx["pop_militancy"] * 25.0
            + max(0.0, 1.0 - ctx["real_wage_index"]) * 28.0
            + ctx["avg_hunger"] * 0.45
            + max(0.0, 20.0 - ctx["food_days"]) * 1.5
            + max(0.0, -ctx["avg_mood"]) * 0.5
            + ctx["sick_count"] * 2.5
        )
    # frontier_governor
    flow_stress = 12.0 if (ctx["river_flow"] is not None and ctx["river_flow"] < 0.5) else 0.0
    effluent_stress = 10.0 if (ctx["river_effluent"] is not None and ctx["river_effluent"] > 0.25) else 0.0
    dam_bonus = 14.0 if ctx["local_dams"] else 0.0
    return (
        ctx["border_disputes_count"] * 25.0
        + (25.0 if ctx["seized_by_name"] else 0.0)
        + ctx["active_armies_near"] * 15.0
        + max(0.0, 22.0 - ctx["food_days"]) * 1.8
        + max(0.0, 15.0 - ctx["garrison_strength"]) * 1.2
        + dam_bonus
        + flow_stress
        + effluent_stress
        + ctx["unrest"] * 20.0
    )


def select_target_region(
    world: dict[str, Any],
    economy: dict[str, Any] | None,
    role: str,
    explicit_region: str | None,
    explicit_actor: str | None = None,
) -> dict[str, Any]:
    """Select either the requested --region or the most relevant owned settlement for the role/actor."""
    regions = [r for r in (world.get("regions") or []) if isinstance(r, dict)]
    if not regions:
        raise RuntimeError("world snapshot contains no regions")

    if explicit_region:
        wanted = parse_entity_id(explicit_region)
        if wanted is None:
            raise ValueError(f"invalid --region '{explicit_region}' (expected e.g. e4 or 4)")
        for r in regions:
            if parse_entity_id(r.get("id")) == wanted:
                if parse_entity_id(r.get("controller")) is None:
                    raise RuntimeError(
                        f"region e{wanted} ({r.get('name', '?')}) is currently unclaimed (no target sovereign)"
                    )
                return r
        raise RuntimeError(f"region e{wanted} not found in world snapshot")

    owned = [r for r in regions if parse_entity_id(r.get("controller")) is not None]
    if not owned:
        raise RuntimeError("no owned settlements found in world snapshot")

    if explicit_actor:
        wanted_aid = parse_entity_id(explicit_actor)
        if wanted_aid is None:
            needle = explicit_actor.strip().lower()
            for a in world.get("actors") or []:
                if isinstance(a, dict) and needle in str(a.get("name") or "").lower():
                    wanted_aid = parse_entity_id(a.get("id"))
                    if wanted_aid is not None:
                        break
        if wanted_aid is None:
            raise RuntimeError(f"actor '{explicit_actor}' not found in world snapshot")
        actor_owned = [r for r in owned if parse_entity_id(r.get("controller")) == wanted_aid]
        if actor_owned:
            owned = actor_owned

    living_owned = [r for r in owned if not _is_abandoned_region(r)]
    pool = living_owned if living_owned else owned

    scored: list[tuple[float, int, int, dict[str, Any]]] = []
    for r in pool:
        ctx = extract_region_context(r, world, economy, town=None)
        score = _score_region_for_role(role, ctx)
        scored.append((score, ctx["population"], -ctx["region_id"], r))
    scored.sort(key=lambda item: (item[0], item[1], item[2]), reverse=True)
    return scored[0][3]


def _fmt_banks(banks: list[dict[str, Any]]) -> str:
    if not banks:
        return "none chartered"
    parts: list[str] = []
    for b in banks[:2]:
        name = str(b.get("name") or "Exchange House")
        liq = b.get("liquidity") if b.get("liquidity") is not None else b.get("reserves")
        rate = b.get("interest_rate") if b.get("interest_rate") is not None else b.get("rate")
        bits = [name]
        if isinstance(liq, (int, float)):
            bits.append(f"liquidity {liq:.0f}")
        if isinstance(rate, (int, float)):
            bits.append(f"rate {rate * 100:.1f}%" if rate <= 1.0 else f"rate {rate:.1f}%")
        parts.append(" (".join([bits[0], ", ".join(bits[1:])]) + ")" if len(bits) > 1 else bits[0])
    return "; ".join(parts)


def _fmt_dams(dams: list[dict[str, Any]]) -> str:
    if not dams:
        return "none built"
    parts: list[str] = []
    for d in dams[:2]:
        name = str(d.get("name") or "River Sluice Dam")
        integ = d.get("integrity")
        breached = bool(d.get("breached"))
        state = "BREACHED" if breached else (f"integrity {integ:.0%}" if isinstance(integ, (int, float)) and integ <= 1.0 else (f"integrity {integ}" if integ is not None else "intact"))
        parts.append(f"{name} [{state}]")
    return "; ".join(parts)


def _fmt_edicts(edicts: list[dict[str, Any]]) -> str:
    if not edicts:
        return "none active"
    parts: list[str] = []
    for e in edicts[:3]:
        name = str(e.get("name") or e.get("title") or "Edict")
        kind = str(e.get("kind") or "")
        parts.append(f"{name} ({kind})" if kind else name)
    return "; ".join(parts)


def build_briefing(role: str, author_name: str, ctx: dict[str, Any]) -> str:
    """Assemble a compact (~200-250 word) strictly grounded domestic briefing."""
    role_label = ROLE_SPECS[role]["label"]
    sym_str = ", ".join(ctx["symptoms"][:4]) if ctx["symptoms"] else "none"
    wp_str = "; ".join(ctx["workplaces_preview"]) if ctx["workplaces_preview"] else "no active workplaces"

    river_bits: list[str] = []
    if ctx["river_flow"] is not None:
        river_bits.append(f"flow {ctx['river_flow']:.2f}")
    if ctx["river_effluent"] is not None:
        river_bits.append(f"effluent {ctx['river_effluent']:.2f}")
    river_str = ", ".join(river_bits) if river_bits else "no gauged river channel"

    border_bits = [f"garrison {ctx['garrison_strength']:.0f}"]
    if ctx["border_disputes_count"]:
        border_bits.append(f"{ctx['border_disputes_count']} active border dispute(s)")
    if ctx["claims_count"]:
        border_bits.append(f"{ctx['claims_count']} realm claim(s)")
    if ctx["seized_by_name"]:
        border_bits.append(f"customs seized by {ctx['seized_by_name']}")
    if ctx["active_armies_near"]:
        border_bits.append(f"{ctx['active_armies_near']} field army/armies present")

    lines = [
        f"DOMESTIC BRIEFING | Tick {ctx['tick']} ({ctx['season']}) | Role: {role_label} ({author_name})",
        f"Settlement: {ctx['region_name']} (Sovereign: {ctx['owner_name']}; biome: {ctx['biome']}; tenure: {ctx['tenure']})",
        (
            f"Population & Welfare: {ctx['population']} living ({ctx['sick_count']} sick), "
            f"avg hunger {ctx['avg_hunger']:.1f}, avg mood {ctx['avg_mood']:+.1f}, "
            f"unrest {ctx['unrest']:.2f}, militancy {ctx['pop_militancy']:.2f}, symptoms: {sym_str}."
        ),
        (
            f"Granary & Supplies: {ctx['food_days']:.0f} days food (stocks food {ctx['food_stock']:.0f}, "
            f"water {ctx['water_stock']:.0f}; warehouse grain {ctx['grain_stock']}, bread {ctx['bread_stock']}, "
            f"tools {ctx['tools_stock']})."
        ),
        (
            f"Local Economy: {ctx['workplace_count']} workplaces ({ctx['stalled_count']} stalled, "
            f"{ctx['striking_workplaces']} striking, {ctx['brain_drain_out']} master brain-drain); "
            f"avg wage {ctx['avg_wage']:.2f}, bazaar spend {ctx['bazaar_spending']:.1f}, "
            f"food price {ctx['food_price']:.2f}, inflation {ctx['inflation_ema']:+.1%}; "
            f"{ctx['active_convoys_count']} local convoy(s), {ctx['tariff_count']} tariff(s), {ctx['embargo_count']} embargo(es). "
            f"Workplaces: {wp_str}."
        ),
        (
            f"Sovereign Cliodynamics ({ctx['owner_name']}): PSI {ctx['psi']:.1f} ({ctx['secular_phase']}), "
            f"elite overproduction {ctx['eor']:.2f} ({ctx['elite_aspirants']} aspirants / {ctx['elite_positions']} seats, "
            f"{ctx['counter_elites']} counter-elites), real wage index {ctx['real_wage_index']:.2f}, "
            f"fiscal stress {ctx['fiscal_stress']:.2f}."
        ),
        (
            f"Frontier & Hydrology: {', '.join(border_bits)}; river {river_str}."
        ),
        (
            f"Institutions (v4.0): Exchange House: {_fmt_banks(ctx['local_banks'])} | "
            f"River Dam: {_fmt_dams(ctx['local_dams'])} | "
            f"Civic Edicts: {_fmt_edicts(ctx['local_edicts'])} | "
            f"Recent Petitions: {len(ctx['recent_petitions'])}."
        ),
    ]
    answered = [
        p for p in ctx["recent_petitions"]
        if isinstance(p, dict) and p.get("sovereign_response")
    ]
    if answered:
        latest_ans = answered[-1]
        lines.append(
            f"Latest Crown Response (to #{latest_ans.get('id', '?')} at T{latest_ans.get('response_tick', '?')}): "
            f"\"{str(latest_ans.get('sovereign_response'))[:160]}\""
        )
    return "\n".join(lines)


def extract_json_object(raw: str) -> dict[str, Any]:
    """Parse strict JSON from an LLM reply, stripping <think> tags or markdown fences."""
    cleaned = re.sub(r"<think>.*?</think>", "", raw, flags=re.DOTALL | re.IGNORECASE).strip()
    try:
        parsed = json.loads(cleaned)
        if isinstance(parsed, dict):
            return parsed
    except json.JSONDecodeError:
        pass

    fence = re.search(r"```(?:json)?\s*(\{.*?\})\s*```", cleaned, flags=re.DOTALL | re.IGNORECASE)
    if fence:
        try:
            parsed = json.loads(fence.group(1))
            if isinstance(parsed, dict):
                return parsed
        except json.JSONDecodeError:
            pass

    start = cleaned.find("{")
    end = cleaned.rfind("}")
    if start != -1 and end > start:
        try:
            parsed = json.loads(cleaned[start : end + 1])
            if isinstance(parsed, dict):
                return parsed
        except json.JSONDecodeError:
            pass

    raise ValueError(f"malformed JSON from LLM: {raw[:220]!r}")


def _normalize_demand_kind(raw_kind: Any, fallback_kind: str) -> str:
    slug = re.sub(r"[^a-z0-9_]+", "_", str(raw_kind or "").strip().lower()).strip("_")
    if slug in VALID_DEMAND_KINDS:
        return slug
    aliases = {
        "tariff": "tariff_relief",
        "trade": "tariff_relief",
        "corridor": "tariff_relief",
        "bank": "bank_charter",
        "credit": "bank_charter",
        "exchange": "bank_charter",
        "wages": "wage_reform",
        "strike": "wage_reform",
        "labor": "wage_reform",
        "dam": "dam_defense",
        "water": "dam_defense",
        "river": "dam_defense",
        "edict": "edict_petition",
        "charter": "edict_petition",
        "frontier": "frontier_aid",
        "garrison": "frontier_aid",
        "defense": "frontier_aid",
        "aid": "frontier_aid",
        "broadsheet": "pamphlet",
        "protest": "pamphlet",
    }
    for key, mapped in aliases.items():
        if key in slug:
            return mapped
    return fallback_kind


def call_ollama_petition(
    ollama_url: str,
    model: str,
    role: str,
    briefing: str,
    timeout: float = 90.0,
) -> dict[str, str]:
    """Call Ollama /v1/chat/completions for a grounded JSON petition."""
    url = ollama_chat_endpoint(ollama_url)
    system_prompt = ROLE_SPECS[role]["system_prompt"] + JSON_SCHEMA_INSTRUCTIONS
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": briefing},
        ],
        "temperature": 0.5,
        "max_tokens": 2600,
    }
    resp = api_request(url, payload=payload, timeout=timeout)
    choices = resp.get("choices") or []
    if not choices:
        raise RuntimeError(f"Ollama returned no choices: {resp}")
    msg = choices[0].get("message") or {}
    content = str(msg.get("content") or "").strip()
    if not content:
        raise RuntimeError("Ollama returned empty content")

    parsed = extract_json_object(content)
    title = " ".join(str(parsed.get("title") or "").split()).strip()
    body = " ".join(str(parsed.get("body") or "").split()).strip()
    raw_kind = parsed.get("demand_kind")
    if not title or len(body) < 20:
        raise ValueError(f"incomplete petition fields from LLM: {parsed!r}")

    demand_kind = _normalize_demand_kind(raw_kind, ROLE_SPECS[role]["default_demand"])
    return {
        "title": title[:120],
        "demand_kind": demand_kind,
        "body": body[:700],
    }


def fallback_petition(role: str, author_name: str, ctx: dict[str, Any]) -> dict[str, str]:
    """Deterministic, strictly grounded heuristic petition when Ollama is unavailable."""
    town = ctx["region_name"]
    owner = ctx["owner_name"]
    pop = ctx["population"]
    food_d = ctx["food_days"]
    unrest = ctx["unrest"]
    wage = ctx["avg_wage"]
    fprice = ctx["food_price"]
    inf_pct = ctx["inflation_ema"] * 100.0

    if role == "guildmaster":
        if not ctx["local_banks"]:
            return {
                "title": f"Charter an Exchange House in {town}",
                "demand_kind": "bank_charter",
                "body": (
                    f"{town}'s {ctx['workplace_count']} workplaces and {ctx['active_convoys_count']} active convoy(s) "
                    f"currently operate with no chartered Exchange House, leaving {pop} citizens dependent on thin credit. "
                    f"With bazaar food priced at {fprice:.2f} (inflation {inf_pct:+.1f}%) and {ctx['stalled_count']} stalled "
                    f"workshop(s), liquidity bottlenecks are choking payrolls averaging {wage:.2f} coin. "
                    f"The guild syndicate petitions {owner} to charter a local bank and upgrade our trade corridors before shipments dry up."
                ),
            }
        if ctx["striking_workplaces"] > 0 or wage < 1.8:
            return {
                "title": f"Stabilize Wages and Workshop Credit in {town}",
                "demand_kind": "wage_reform",
                "body": (
                    f"Payroll strain in {town} has produced {ctx['striking_workplaces']} striking and {ctx['stalled_count']} "
                    f"stalled workplace(s) across {ctx['workplace_count']} halls, with average wages at {wage:.2f} against "
                    f"bazaar food at {fprice:.2f}. Local spending stands at {ctx['bazaar_spending']:.1f} coin while unrest has "
                    f"reached {unrest:.2f}. Our factors urge {owner} to back wage stabilization and guild patents so skilled hands stay at their benches."
                ),
            }
        return {
            "title": f"Ease Tariffs and Open Corridors for {town}",
            "demand_kind": "tariff_relief",
            "body": (
                f"Factors in {town} report {ctx['active_convoys_count']} local convoy(s) moving under {ctx['tariff_count']} "
                f"active tariff(s) and {ctx['embargo_count']} embargo(es), pushing food prices to {fprice:.2f} "
                f"(inflation {inf_pct:+.1f}%). With {ctx['tools_stock']} tools and {ctx['grain_stock']} grain on warehouse floors, "
                f"lower duties or a Free Port edict from {owner} would swiftly revive regional turnover."
            ),
        }

    if role == "counter_elite":
        if ctx["psi"] >= 50.0 or ctx["eor"] >= 1.3 or ctx["counter_elites"] > 0:
            return {
                "title": f"Broadsheet Against Court Stagnation in {town}",
                "demand_kind": "pamphlet",
                "body": (
                    f"Across {owner}'s realm, Political Stress has climbed to {ctx['psi']:.1f} ({ctx['secular_phase']} phase) "
                    f"with {ctx['elite_aspirants']} aspirants competing for {ctx['elite_positions']} seats (overproduction {ctx['eor']:.2f}) "
                    f"and {ctx['counter_elites']} counter-elites already alienated. Here in {town}, {pop} citizens endure "
                    f"real wages at {ctx['real_wage_index']:.2f}, average hunger {ctx['avg_hunger']:.1f}, and {food_d:.0f} days of food "
                    f"while unrest sits at {unrest:.2f}. Open the institutions and archives before the street writes its own decree."
                ),
            }
        if ctx["real_wage_index"] < 0.95 or ctx["avg_hunger"] >= 25.0 or food_d < 18.0:
            return {
                "title": f"Bread and Living Wages for {town}",
                "demand_kind": "wage_reform",
                "body": (
                    f"Workers in {town} earn an average wage of {wage:.2f} while real wages stand at {ctx['real_wage_index']:.2f} "
                    f"and granaries hold only {food_d:.0f} days of food ({ctx['bread_stock']} bread, {ctx['grain_stock']} grain). "
                    f"Average hunger has reached {ctx['avg_hunger']:.1f} with mood at {ctx['avg_mood']:+.1f} and {ctx['sick_count']} sick. "
                    f"We demand {owner} answer this compression with wage relief and civic reform rather than quiet neglect."
                ),
            }
        return {
            "title": f"Petition for Open Archives and Civic Voice in {town}",
            "demand_kind": "edict_petition",
            "body": (
                f"Though {town}'s {pop} residents currently hold {food_d:.0f} days of food, Political Stress across {owner} "
                f"reads {ctx['psi']:.1f} ({ctx['secular_phase']}) with unrest at {unrest:.2f} and militancy at {ctx['pop_militancy']:.2f}. "
                f"Excluding capable scribes and artisans ({ctx['elite_aspirants']} aspirants for {ctx['elite_positions']} posts) breeds quiet dissent. "
                f"Enacting an Open Archives edict now is cheaper than suppressing a fracture later."
            ),
        }

    # frontier_governor
    if ctx["local_dams"] or (ctx["river_flow"] is not None and ctx["river_flow"] < 0.55) or (
        ctx["river_effluent"] is not None and ctx["river_effluent"] > 0.25
    ):
        flow_txt = f"river flow at {ctx['river_flow']:.2f}" if ctx["river_flow"] is not None else "strained watershed levels"
        eff_txt = f" and effluent at {ctx['river_effluent']:.2f}" if ctx["river_effluent"] is not None else ""
        return {
            "title": f"Secure Sluice and River Defenses at {town}",
            "demand_kind": "dam_defense",
            "body": (
                f"Hydrology watches at {town} report {flow_txt}{eff_txt}, with local dam status: {_fmt_dams(ctx['local_dams'])}. "
                f"Our garrison numbers {ctx['garrison_strength']:.0f} while granaries carry {food_d:.0f} days of food for {pop} souls "
                f"and unrest stands at {unrest:.2f}. I request {owner} reinforce sluice defenses and water security before the next dry shift."
            ),
        }
    if ctx["border_disputes_count"] > 0 or ctx["seized_by_name"] or food_d < 20.0 or ctx["garrison_strength"] < 12.0:
        threat_parts: list[str] = []
        if ctx["border_disputes_count"] > 0:
            threat_parts.append(f"{ctx['border_disputes_count']} active border dispute(s)")
        if ctx["seized_by_name"]:
            threat_parts.append(f"customs seized by {ctx['seized_by_name']}")
        if ctx["active_armies_near"] > 0:
            threat_parts.append(f"{ctx['active_armies_near']} field army/armies nearby")
        threat_txt = ", ".join(threat_parts) if threat_parts else "exposed frontier approaches"
        return {
            "title": f"Urgent Frontier Aid and Garrison Support for {town}",
            "demand_kind": "frontier_aid",
            "body": (
                f"Field muster at {town} shows a garrison of {ctx['garrison_strength']:.0f} facing {threat_txt}, "
                f"with {food_d:.0f} days of granary food ({ctx['grain_stock']} grain, {ctx['bread_stock']} bread) "
                f"and local unrest at {unrest:.2f}. With {pop} townsfolk holding the march at avg mood {ctx['avg_mood']:+.1f}, "
                f"I urge {owner} to dispatch frontier grain, tools ({ctx['tools_stock']} on hand), and fresh guard billets."
            ),
        }
    return {
        "title": f"Frontier Readiness Report and Edict Request from {town}",
        "demand_kind": "edict_petition",
        "body": (
            f"{town} holds steady with {pop} citizens, {food_d:.0f} days of food, and a garrison of {ctx['garrison_strength']:.0f} "
            f"under {ctx['tenure']} tenure, though unrest reads {unrest:.2f} and {ctx['stalled_count']} workplace(s) are stalled. "
            f"To lock in border readiness across our {ctx['claims_count']} realm claim(s), I recommend {owner} promulgate "
            f"a frontier civic edict and keep granary convoys rolling."
        ),
    }


def run_cycle(args: argparse.Namespace, world: dict[str, Any]) -> dict[str, Any]:
    """Execute one sub-state institutional petition cycle and return the payload (or server reply)."""
    base = args.url.rstrip("/")

    economy: dict[str, Any] | None = None
    try:
        raw_econ = api_request(f"{base}/v1/spectator/economy", token=args.gm_token, timeout=20.0)
        if isinstance(raw_econ, dict):
            economy = raw_econ
    except Exception as exc:
        print(f"[substate:{args.role}] warning: /v1/spectator/economy unavailable ({exc})", file=sys.stderr)

    region = select_target_region(world, economy, args.role, args.region, getattr(args, "actor", None))
    rid = parse_entity_id(region.get("id"))
    assert rid is not None

    town: dict[str, Any] | None = None
    try:
        raw_town = api_request(
            f"{base}/v1/spectator/town?{urllib.parse.urlencode({'region': f'e{rid}'})}",
            token=args.gm_token,
            timeout=20.0,
        )
        if isinstance(raw_town, dict):
            town = raw_town
    except Exception as exc:
        print(f"[substate:{args.role}] warning: /v1/spectator/town?region=e{rid} unavailable ({exc})", file=sys.stderr)

    ctx = extract_region_context(region, world, economy, town)
    if ctx["owner_actor_id"] is None:
        raise RuntimeError(f"selected region e{rid} ({ctx['region_name']}) has no owning sovereign")

    author_name = args.author.strip() if args.author else derive_author_name(args.role, ctx["region_name"])
    briefing = build_briefing(args.role, author_name, ctx)

    if args.dry_run:
        print("=== SUB-STATE DOMESTIC BRIEFING ===", file=sys.stderr)
        print(briefing, file=sys.stderr)
        print("===================================", file=sys.stderr)

    source = "ollama"
    try:
        petition = call_ollama_petition(
            ollama_url=args.ollama_url,
            model=args.model,
            role=args.role,
            briefing=briefing,
            timeout=180.0,
        )
    except Exception as exc:
        source = "heuristic-fallback"
        print(
            f"[substate:{args.role}] Ollama unavailable/invalid ({exc}); using deterministic heuristic fallback.",
            file=sys.stderr,
        )
        petition = fallback_petition(args.role, author_name, ctx)

    payload: dict[str, Any] = {
        "region_id": int(ctx["region_id"]),
        "target_actor_id": int(ctx["owner_actor_id"]),
        "faction_role": args.role,
        "author_name": author_name,
        "title": petition["title"],
        "demand_kind": petition["demand_kind"],
        "body": petition["body"],
    }

    if args.dry_run:
        print(f"[substate:{args.role}] dry-run complete (source={source}); not POSTing.", file=sys.stderr)
        print(json.dumps(payload, indent=2, ensure_ascii=False))
        return payload

    posted = api_request(
        f"{base}/v1/gm/petition",
        token=args.gm_token,
        payload=payload,
        timeout=20.0,
    )
    print(
        f"[substate:{args.role}] posted petition ({source}) for {ctx['region_name']} (e{rid}) -> "
        f"{ctx['owner_name']} (e{ctx['owner_actor_id']}) [{payload['demand_kind']}]: {payload['title']}"
    )
    return posted if isinstance(posted, dict) else payload


def _infer_last_petition_tick(
    world: dict[str, Any],
    role: str,
    explicit_region: str | None,
    current_tick: int,
    interval_ticks: int,
    initial_tick: int = 18,
) -> int:
    """Initialize last_petition_tick from existing server petitions (if present) or initial_tick stagger."""
    wanted_rid = parse_entity_id(explicit_region) if explicit_region else None
    existing = world.get("petitions") or world.get("domestic_petitions") or []
    matching_ticks: list[int] = []
    if isinstance(existing, list):
        for p in existing:
            if not isinstance(p, dict):
                continue
            p_role = str(p.get("faction_role") or p.get("role") or "").strip().lower()
            if p_role != role:
                continue
            p_rid = parse_entity_id(p.get("region_id") or p.get("region"))
            if wanted_rid is not None and p_rid != wanted_rid:
                continue
            t = p.get("tick") if p.get("tick") is not None else p.get("created_tick")
            if isinstance(t, (int, float)):
                matching_ticks.append(int(t))
    if matching_ticks:
        return max(matching_ticks)
    if current_tick < initial_tick:
        return initial_tick - interval_ticks
    return max(0, current_tick - interval_ticks)


def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description=(
            "Silt & Seal v4.0 Sub-State Institutional LLM Agent Runner "
            "(guildmaster | counter_elite | frontier_governor)"
        )
    )
    ap.add_argument(
        "--url",
        default=os.environ.get("SILT_SERVER", "http://127.0.0.1:7840"),
        help="Silt & Seal server base URL (default: http://127.0.0.1:7840)",
    )
    ap.add_argument(
        "--gm-token",
        default=os.environ.get("SILT_GM_TOKEN", ""),
        help="GM Bearer token (or env SILT_GM_TOKEN); required unless --dry-run",
    )
    ap.add_argument(
        "--role",
        required=True,
        choices=VALID_ROLES,
        help="Domestic political role: guildmaster, counter_elite, or frontier_governor",
    )
    ap.add_argument(
        "--region",
        default=None,
        help="Optional settlement region ID (e.g. e4); auto-selects most dramatic owned town if omitted",
    )
    ap.add_argument(
        "--actor",
        default=None,
        help="Optional sovereign actor ID (e.g. e28) or faction name substring to scope auto-selected towns",
    )
    ap.add_argument(
        "--initial-tick",
        type=int,
        default=18,
        help="First tick to fire an opening petition on a fresh world (default: 18)",
    )
    ap.add_argument(
        "--author",
        default="",
        help="Optional custom in-world author name (deterministically derived from role + town if omitted)",
    )
    ap.add_argument(
        "--model",
        default=os.environ.get("SILT_MODEL", "qwen3.8:27b-orcarouter"),
        help="Ollama model name (default: qwen3.8:27b-orcarouter)",
    )
    ap.add_argument(
        "--ollama-url",
        default=os.environ.get("OLLAMA_URL", "http://127.0.0.1:11434"),
        help="Ollama server URL (default: http://127.0.0.1:11434)",
    )
    ap.add_argument(
        "--interval-ticks",
        type=int,
        default=75,
        help="Minimum world ticks between petitions in daemon mode (default: 75)",
    )
    ap.add_argument(
        "--poll-secs",
        type=float,
        default=15.0,
        help="Seconds between world polls in daemon mode (default: 15.0)",
    )
    ap.add_argument(
        "--once",
        action="store_true",
        help="Run a single petition cycle immediately and exit",
    )
    ap.add_argument(
        "--dry-run",
        action="store_true",
        help="Build briefing and generate/fallback petition, printing JSON payload to stdout without POSTing",
    )
    return ap


def main() -> int:
    ap = build_arg_parser()
    args = ap.parse_args()

    if not args.dry_run and not args.gm_token:
        print("error: --gm-token (or SILT_GM_TOKEN) is required unless --dry-run is set", file=sys.stderr)
        return 2
    if args.interval_ticks < 1:
        print("error: --interval-ticks must be >= 1", file=sys.stderr)
        return 2
    if args.poll_secs <= 0:
        print("error: --poll-secs must be > 0", file=sys.stderr)
        return 2

    base = args.url.rstrip("/")

    if args.once:
        try:
            world = api_request(f"{base}/v1/spectator/world", token=args.gm_token, timeout=20.0)
            if not isinstance(world, dict):
                raise RuntimeError("unexpected non-object response from /v1/spectator/world")
            run_cycle(args, world)
            return 0
        except (urllib.error.URLError, ValueError, RuntimeError, OSError) as exc:
            print(f"[substate:{args.role}] error: {exc}", file=sys.stderr)
            return 1

    print(
        f"[substate:{args.role}] watching {base} every {args.interval_ticks} ticks "
        f"(poll={args.poll_secs}s, model={args.model}, ollama={args.ollama_url}, "
        f"region={args.region or 'auto'})",
        file=sys.stderr if args.dry_run else sys.stdout,
    )

    last_petition_tick: int | None = None
    backoff = 5.0

    try:
        while True:
            try:
                world = api_request(f"{base}/v1/spectator/world", token=args.gm_token, timeout=20.0)
                if not isinstance(world, dict):
                    raise RuntimeError("unexpected non-object response from /v1/spectator/world")
                current_tick = int(world.get("tick") or 0)

                if last_petition_tick is None:
                    last_petition_tick = _infer_last_petition_tick(
                        world, args.role, args.region, current_tick, args.interval_ticks, args.initial_tick
                    )
                    print(
                        f"[substate:{args.role}] initialized at tick={current_tick}, "
                        f"last_petition_tick={last_petition_tick}",
                        file=sys.stderr if args.dry_run else sys.stdout,
                    )

                if current_tick >= last_petition_tick + args.interval_ticks:
                    run_cycle(args, world)
                    last_petition_tick = current_tick
                    backoff = 5.0
            except (urllib.error.URLError, ValueError, RuntimeError, OSError) as exc:
                print(
                    f"[substate:{args.role}] error: {exc}; backing off {backoff:.0f}s",
                    file=sys.stderr,
                )
                time.sleep(backoff)
                backoff = min(60.0, backoff * 2.0)
                continue

            time.sleep(args.poll_secs)
    except KeyboardInterrupt:
        print(f"\n[substate:{args.role}] shutting down.", file=sys.stderr if args.dry_run else sys.stdout)
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
