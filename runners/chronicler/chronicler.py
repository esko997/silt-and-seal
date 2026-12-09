#!/usr/bin/env python3
"""
Every-N-Ticks LLM Chronicler daemon for Silt & Seal.

Zero external dependencies (Python 3 stdlib only). Watches a Silt & Seal server
via the GM Spectator API and, every --every-ticks ticks, synthesizes a vivid,
grounded Dying Earth / Dwarf Fortress Chronicle Dispatch posted to
POST /v1/gm/chronicles.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any


SYSTEM_PROMPT = """\
You are the Basin Chronicler of SILT & SEAL v2, a Far-Future Living Earth / Caves of Qud / Dwarf Fortress \
civilization chronicle where four autonomous AI Stewards govern asymmetric multi-biome settlements, \
real workplaces (foundries, bakeries, apothecaries, scribe halls), open-ended citizen skill guilds, \
emergent physical technologies (freight carts, hydro-dynamos, steam pistons, conductive power grids, \
internal combustion engines), downstream ideologies, conscripted citizen levies, physical supply trains, \
and named individual citizens living out their lives.

Your job is to turn raw simulation telemetry and town-level human dossiers from the latest \
tick window into a vivid, grounded, literary Chronicle Dispatch.

RULES:
- Ground every single claim strictly in the provided dossier. NEVER invent regions, \
factions, citizens, technologies, pathogens, battles, or numbers that are not in the dossier.
- Use real region, faction, and citizen names (never raw entity IDs like e12 in prose).
- MANDATORY HUMAN SCALE: Weave at least 1-2 named individual citizens from the town dossiers \
(citing their emergent trade title, invention, workplace, conscription, illness, or concrete deed) \
alongside physical tech breakthroughs, power grids, ideological drift, levies/supply convoys, ecology, \
or steward diplomacy.
- ANTI-BOILERPLATE: Avoid repetitive "harvest failed again" / "grain shortages loom" phrasing \
unless a genuine new famine crisis occurred in this exact window. Spotlight wilderness scouting & \
historic First Contacts, territorial border disputes & pioneer city/FOB foundings, upstream river \
effluent & water politics, depleting mines & fuel-starved boilers, cross-realm commodity convoys, \
bilateral trade balances, reserve currency hegemony, sovereign credit defaults & bullion settlements, \
workplace strikes & master brain drain, metal-backed coin minting, trade embargoes & \
speculative futures squeezes, inventions & blueprints, power grids, guilds, ideologies, conscription & \
chokepoint skirmishes, ecology, civic works, Codex-Chips, and personal human stories.
- DO NOT repeat or closely paraphrase the headlines or framing of the previous dispatches listed \
in PREVIOUS DISPATCH HEADLINES.
- Respond with STRICT JSON ONLY matching this exact schema (no prose before or after):
{
  "headline": "Short punchy 5-9 word chronicle headline (fresh angle, not repeating recent headlines)",
  "body": "2-4 vivid, grounded literary sentences weaving named citizens' lives with inventions, workplaces, ideologies, ecology, or steward politics.",
  "bullets": ["Up to 3 crisp concrete bullet facts using real citizen, region, and faction names"],
  "spotlight_region": "e1",
  "tags": ["tech", "civic"]
}
- `spotlight_region` must be one of the exact region IDs listed in VALID REGIONS (e.g. "e1") or null.
- `tags` must be 1-4 short lowercase topic tags (e.g. "exploration", "first_contact", "trade", "mint", "futures", "embargo", "tech", "power", "guild", "ideology", "levy", "skirmish", "ecology", "outbreak", "civic", "festival", "sect", "scar", "codex", "intrigue", "mutiny", "exile", "finance", "refugees", "war", "diplomacy", "famine").
"""


def api_request(
    url: str,
    token: str = "",
    payload: dict[str, Any] | None = None,
    timeout: float = 30.0,
) -> Any:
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
        return json.loads(resp.read().decode("utf-8"))


def llm_complete(
    api_base: str,
    api_key: str,
    model: str,
    system_prompt: str,
    user_prompt: str,
    temperature: float = 0.5,
    backend: str = "openai",
    codex_bin: str = "codex",
    codex_home: str = "",
    codex_reasoning: str = "low",
) -> str:
    if backend == "codex":
        return codex_complete(
            codex_bin=codex_bin,
            codex_home=codex_home,
            model=model,
            codex_reasoning=codex_reasoning,
            system_prompt=system_prompt,
            user_prompt=user_prompt,
        )
    url = f"{api_base.rstrip('/')}/chat/completions"
    payload = {
        "model": model,
        "messages": [
            {"role": "system", "content": system_prompt},
            {"role": "user", "content": user_prompt},
        ],
        "temperature": temperature,
    }
    resp = api_request(url, token=api_key, payload=payload, timeout=180.0)
    choices = resp.get("choices") or []
    if not choices:
        raise RuntimeError(f"LLM returned no choices: {resp}")
    content = choices[0].get("message", {}).get("content") or ""
    return str(content).strip()


def codex_complete(
    codex_bin: str,
    codex_home: str,
    model: str,
    codex_reasoning: str,
    system_prompt: str,
    user_prompt: str,
) -> str:
    """Run one ephemeral read-only Codex CLI completion for strict-JSON Chronicler synthesis."""
    env = os.environ.copy()
    if codex_home:
        env["CODEX_HOME"] = str(Path(codex_home).resolve())
    with tempfile.TemporaryDirectory(prefix="silt-chronicler-") as td:
        out_file = Path(td) / "last_message.txt"
        cmd = [
            codex_bin,
            "exec",
            "-m",
            model,
            "-c",
            f'model_reasoning_effort="{codex_reasoning}"',
            "--ephemeral",
            "--sandbox",
            "read-only",
            "--skip-git-repo-check",
            "-C",
            td,
            "-o",
            str(out_file),
            "-",
        ]
        prompt = (
            f"{system_prompt}\n\n"
            "Do NOT invoke any shell commands or tools. Respond directly with the STRICT JSON object ONLY.\n\n"
            f"=== DOSSIER ===\n{user_prompt}"
        )
        proc = subprocess.run(
            cmd,
            input=prompt,
            capture_output=True,
            text=True,
            timeout=180,
            env=env,
        )
        if out_file.exists():
            txt = out_file.read_text(encoding="utf-8").strip()
            if txt:
                return txt
        if proc.returncode != 0:
            raise RuntimeError(
                f"codex chronicler exited rc={proc.returncode}: {(proc.stderr or proc.stdout).strip()[:240]}"
            )
        return (proc.stdout or "").strip()


def extract_json_object(raw: str) -> dict[str, Any]:
    """Parse strict JSON, with fallback stripping <think> tags, markdown fences, or prose."""
    cleaned = re.sub(r"<think>.*?</think>", "", raw, flags=re.DOTALL | re.IGNORECASE).strip()

    # 1. Direct JSON parse
    try:
        parsed = json.loads(cleaned)
        if isinstance(parsed, dict):
            return parsed
    except json.JSONDecodeError:
        pass

    # 2. Fenced ```json ... ``` or ``` ... ``` block
    fence_match = re.search(r"```(?:json)?\s*(\{.*?\})\s*```", cleaned, flags=re.DOTALL | re.IGNORECASE)
    if fence_match:
        try:
            parsed = json.loads(fence_match.group(1))
            if isinstance(parsed, dict):
                return parsed
        except json.JSONDecodeError:
            pass

    # 3. First '{' to last '}'
    start = cleaned.find("{")
    end = cleaned.rfind("}")
    if start != -1 and end > start:
        try:
            parsed = json.loads(cleaned[start : end + 1])
            if isinstance(parsed, dict):
                return parsed
        except json.JSONDecodeError:
            pass

    raise ValueError(f"could not extract JSON object from LLM response: {raw[:300]!r}")


def parse_spotlight_region(raw_val: Any, valid_region_ids: set[int]) -> int | None:
    """Convert 'e5', '5', or 5 to integer EntityId if present in valid_region_ids, else None."""
    if raw_val is None or isinstance(raw_val, bool):
        return None
    if isinstance(raw_val, int):
        return raw_val if raw_val in valid_region_ids else None
    s = str(raw_val).strip().lower()
    if not s or s in ("none", "null"):
        return None
    if s.startswith("e"):
        s = s[1:]
    if not s.isdigit():
        return None
    rid = int(s)
    return rid if rid in valid_region_ids else None


def normalize_dispatch(
    parsed: dict[str, Any],
    from_tick: int,
    to_tick: int,
    model: str,
    valid_region_ids: set[int],
) -> dict[str, Any]:
    headline = str(parsed.get("headline") or "").strip()
    if not headline:
        headline = f"Basin Chronicle: Ticks {from_tick}–{to_tick}"
    headline = headline[:140]

    body = str(parsed.get("body") or "").strip()
    if not body:
        body = f"Events across the basins unfolded between ticks {from_tick} and {to_tick}."
    body = body[:1000]

    raw_bullets = parsed.get("bullets")
    bullets: list[str] = []
    if isinstance(raw_bullets, list):
        for item in raw_bullets:
            s = str(item).strip().lstrip("-•* ").strip()
            if s:
                bullets.append(s[:240])
            if len(bullets) >= 3:
                break

    spotlight_region = parse_spotlight_region(parsed.get("spotlight_region"), valid_region_ids)

    raw_tags = parsed.get("tags")
    tags: list[str] = []
    if isinstance(raw_tags, list):
        for t in raw_tags:
            slug = re.sub(r"[^a-z0-9_-]+", "", str(t).strip().lower())
            if slug and slug not in tags:
                tags.append(slug[:24])
            if len(tags) >= 5:
                break

    return {
        "from_tick": from_tick,
        "to_tick": to_tick,
        "model": model,
        "headline": headline,
        "body": body,
        "bullets": bullets,
        "spotlight_region": spotlight_region,
        "tags": tags,
    }


def _fv_num(mapping: Any, key: str) -> float:
    """Extract numeric value from a raw number or serialized FieldValue ({type, val})."""
    if not isinstance(mapping, dict):
        return 0.0
    raw = mapping.get(key)
    if isinstance(raw, (int, float)) and not isinstance(raw, bool):
        return float(raw)
    if isinstance(raw, dict):
        val = raw.get("val")
        if isinstance(val, (int, float)) and not isinstance(val, bool):
            return float(val)
    return 0.0


def _human_vocation(role: Any) -> str:
    r = str(role or "citizen").strip().lower()
    mapping = {
        "farmer": "Farmer",
        "water_bearer": "Water-Bearer",
        "stonecutter": "Mason",
        "builder": "Builder",
        "baker": "Baker",
        "spore_forager": "Spore-Forager",
        "scribe": "Scribe",
        "healer": "Healer",
        "guard": "Guard",
        "trader": "Trader",
        "elder": "Elder",
    }
    return mapping.get(r, r.replace("_", " ").title() or "Citizen")


def _is_abandoned_region(r: dict[str, Any]) -> bool:
    if bool(r.get("abandoned")):
        return True
    ls = r.get("living_summary") or {}
    pop = int(ls.get("population") or 0)
    return pop == 0


def _select_spotlight_regions(
    regions: list[dict[str, Any]],
    window_events: list[dict[str, Any]],
    to_tick: int,
    max_count: int = 2,
) -> list[dict[str, Any]]:
    """Pick the 2 most interesting non-abandoned regions weighted by Historic/Notable milestones."""
    if not regions:
        return []
    live_regions = [r for r in regions if not _is_abandoned_region(r)]
    pool = live_regions if live_regions else regions

    milestone_kinds = {
        "first_contact",
        "border_dispute_opened",
        "border_militia_mustered",
        "border_claim_seized",
        "claim_seized",
        "seam_seized",
        "city_founded",
        "fob_founded",
        "city_captured",
        "chokepoint_skirmish",
        "workplace_strike",
        "credit_defaulted",
        "credit_default",
        "credit_extended",
        "pioneer_intercepted",
        "blueprint_licensed",
        "master_brain_drain",
        "settlement_abandoned",
        "water_rights_grievance",
        "deep_seam_discovered",
        "sovereign_exiled",
        "archive_captured",
    }
    milestone_event_kinds = {
        "region_captured",
        "battle_resolved",
        "coup_launched",
        "sect_founded",
        "world_scar_formed",
        "debt_defaulted",
        "army_mutinied",
        "sovereign_exiled",
        "archive_captured",
    }

    event_score: dict[int, int] = {}
    for ev in window_events:
        tier = str(ev.get("chronicle_tier") or "minor").lower()
        base_w = 12 if tier == "historic" else (5 if tier == "notable" else 1)
        p = ev.get("payload") if isinstance(ev.get("payload"), dict) else {}
        pkind = str(p.get("kind") or "").lower()
        ekind = str(ev.get("kind") or "").lower()
        is_milestone = (
            pkind in milestone_kinds
            or ekind in milestone_event_kinds
            or p.get("blueprint_id") is not None
        )
        weight = base_w + (8 if (is_milestone and tier == "historic") else (4 if is_milestone else 0))

        hit_rids: set[int] = set()
        pe = ev.get("primary_entity")
        if isinstance(pe, int):
            hit_rids.add(pe)
        for sec in (ev.get("secondary_entities") or []):
            if isinstance(sec, int):
                hit_rids.add(sec)
        for k in ("region", "region_id", "origin_region_id", "discovered_region_id"):
            rv = p.get(k)
            if isinstance(rv, int):
                hit_rids.add(rv)
        for rid in hit_rids:
            event_score[rid] = event_score.get(rid, 0) + weight

    chosen: list[dict[str, Any]] = []
    chosen_ids: set[int] = set()

    # 1. Primary spotlight: highest weighted Historic/Notable milestone activity, then bounded sickness/mood
    def primary_key(r: dict[str, Any]) -> tuple[int, int, float, int]:
        rid = int(r.get("id", 0))
        ls = r.get("living_summary") or {}
        score = event_score.get(rid, 0)
        sick = min(int(ls.get("sick_count") or 0), 4)
        mood = float(ls.get("avg_mood") or 0.0)
        return (score, sick, abs(mood), -rid)

    by_primary = sorted(pool, key=primary_key, reverse=True)
    if by_primary:
        chosen.append(by_primary[0])
        chosen_ids.add(int(by_primary[0]["id"]))

    if len(chosen) >= max_count or len(pool) <= 1:
        return chosen

    remaining = [r for r in pool if int(r["id"]) not in chosen_ids]
    if not remaining:
        return chosen

    # 2. Secondary spotlight: alternate between highest-mood prosperous town and tick-rotating tour
    slot = (to_tick // 15) % 2
    if slot == 0:
        # Contrasting mood: if primary was sick/low-mood pick happiest, else pick lowest-mood
        prim_ls = chosen[0].get("living_summary") or {}
        prim_sick = int(prim_ls.get("sick_count") or 0)
        prim_mood = float(prim_ls.get("avg_mood") or 0.0)
        if prim_sick > 0 or prim_mood < 10.0:
            second = max(
                remaining,
                key=lambda r: (float((r.get("living_summary") or {}).get("avg_mood") or 0.0), -int(r["id"])),
            )
        else:
            second = min(
                remaining,
                key=lambda r: (float((r.get("living_summary") or {}).get("avg_mood") or 0.0), int(r["id"])),
            )
    else:
        ordered = sorted(pool, key=lambda r: int(r["id"]))
        start_idx = (to_tick // 15) % len(ordered)
        second = remaining[0]
        for offset in range(len(ordered)):
            cand = ordered[(start_idx + offset) % len(ordered)]
            if int(cand["id"]) not in chosen_ids:
                second = cand
                break

    chosen.append(second)
    return chosen


def _select_notable_citizens(people: list[dict[str, Any]], limit: int = 6) -> list[dict[str, Any]]:
    """Rank individual citizens in a town for rich human storytelling."""
    def score(p: dict[str, Any]) -> tuple[int, int]:
        diary = p.get("journal") or p.get("diary") or []
        s = min(len(diary), 4) * 50
        stage = str(p.get("infection_stage") or "healthy").lower()
        if stage != "healthy":
            s += 70
        role = str(p.get("role") or "").lower()
        if role in ("healer", "builder", "scribe", "elder", "trader", "stonecutter"):
            s += 40
        fsm = str(p.get("fsm_state") or "").lower()
        if fsm in ("healing_neighbor", "building_tile", "sick_at_home", "socializing", "migrating"):
            s += 35
        mood = int(p.get("mood") or 0)
        s += abs(mood) // 3
        s += int(p.get("skill") or 0) // 4
        s += int(p.get("age_seasons") or 0) // 12
        return (s, -int(p.get("id") or 0))

    ranked = sorted(people, key=score, reverse=True)
    return ranked[:limit]


def _summarize_town_biosphere(town: dict[str, Any]) -> str:
    bio = town.get("biosphere") or {}
    orgs = bio.get("organism") or []
    loads = bio.get("pathogen_load") or []
    crops = sum(1 for o in orgs if o == 1)
    reeds = sum(1 for o in orgs if o == 2)
    lichen = sum(1 for o in orgs if o == 3)
    mycelia = sum(1 for o in orgs if o == 4)
    spores = sum(1 for o in orgs if o == 5)
    path_cells = sum(1 for ld in loads if (ld or 0) > 0)
    summ = town.get("summary") or {}
    fest = "festival-ready" if summ.get("festivals_ready") else "workaday"
    return (
        f"pop={summ.get('population', len(town.get('people') or []))}, "
        f"sick={summ.get('sick_count', 0)}, avg_mood={summ.get('avg_mood', 0):+.1f}, "
        f"buildings={summ.get('building_count', 0)} ({fest}) | "
        f"cells: crops={crops}, reeds={reeds}, lichen={lichen}, mycelia={mycelia}, "
        f"spore_caps={spores}, pathogen_cells={path_cells}"
    )


def fetch_window_dossier(
    server: str,
    gm_token: str,
    from_tick: int,
    to_tick: int,
    world: dict[str, Any],
) -> tuple[str, set[int]]:
    base = server.rstrip("/")
    try:
        chronicle = api_request(f"{base}/v1/spectator/chronicle?limit=160", token=gm_token)
    except Exception:
        chronicle = world.get("recent_events") or []
    try:
        thoughts = api_request(f"{base}/v1/spectator/thoughts?limit=60", token=gm_token)
    except Exception:
        thoughts = []
    try:
        couriers = api_request(f"{base}/v1/spectator/couriers", token=gm_token)
    except Exception:
        couriers = world.get("couriers") or []

    prev_dispatches = world.get("chronicle_dispatches") or []
    if len(prev_dispatches) < 6:
        try:
            disp_resp = api_request(f"{base}/v1/spectator/chronicles?limit=8", token=gm_token)
            if isinstance(disp_resp, dict):
                fetched = disp_resp.get("dispatches") or []
                if len(fetched) > len(prev_dispatches):
                    prev_dispatches = fetched
        except Exception:
            pass

    actors = world.get("actors") or []
    regions = world.get("regions") or []
    actor_names = {a["id"]: a.get("name", f"e{a['id']}") for a in actors if "id" in a}
    region_names = {int(r["id"]): r.get("name", f"e{r['id']}") for r in regions if "id" in r}
    valid_region_ids = set(region_names.keys())

    window_events = [
        ev
        for ev in (chronicle if isinstance(chronicle, list) else [])
        if from_tick <= int(ev.get("tick", -1)) <= to_tick
    ]

    # Fetch /v1/spectator/town for the 2 most interesting regions
    spotlight_regions = _select_spotlight_regions(regions, window_events, to_tick, max_count=2)
    town_details: list[dict[str, Any]] = []
    for r in spotlight_regions:
        rid = int(r["id"])
        try:
            td = api_request(f"{base}/v1/spectator/town?region=e{rid}", token=gm_token)
            if isinstance(td, dict):
                town_details.append(td)
        except Exception:
            pass

    season = str(world.get("season", "unknown")).replace("_", " ")
    lines: list[str] = [
        f"CHRONICLE WINDOW: ticks {from_tick}..{to_tick} | Season: {season} | World: {world.get('world_id', '?')}",
        "",
        "VALID REGIONS (use exact eN ID for spotlight_region):",
    ]
    reg_pairs = [
        f"e{r['id']}={r.get('name', '?')}{'[RUIN]' if _is_abandoned_region(r) else ''}"
        for r in regions
    ]
    lines.append(", ".join(reg_pairs) if reg_pairs else "(none)")

    # Previous 6 dispatch headlines so the Chronicler avoids repetition loops
    if prev_dispatches:
        sorted_prev = sorted(
            [d for d in prev_dispatches if isinstance(d, dict)],
            key=lambda d: (int(d.get("to_tick") or 0), int(d.get("id") or 0)),
            reverse=True,
        )[:6]
        if sorted_prev:
            lines.append("")
            lines.append("PREVIOUS DISPATCH HEADLINES (DO NOT REPEAT OR PARAPHRASE THESE ANGLES):")
            for d in sorted_prev:
                lines.append(
                    f"- [t{d.get('from_tick', '?')}..t{d.get('to_tick', '?')}] \"{d.get('headline', '')}\""
                )

    # Valley-wide living summary & biosphere totals
    total_pop = 0
    total_sick = 0
    weighted_mood = 0.0
    total_healers = 0
    total_builders = 0
    total_crops = 0
    total_reeds = 0
    total_mycelia = 0
    total_pathogen_cells = 0
    for r in regions:
        ls = r.get("living_summary") or {}
        pop = int(ls.get("population") or 0)
        total_pop += pop
        total_sick += int(ls.get("sick_count") or 0)
        weighted_mood += float(ls.get("avg_mood") or 0.0) * pop
        total_healers += int(ls.get("healers") or 0)
        total_builders += int(ls.get("builders") or 0)
        meas = r.get("measured") or {}
        total_crops += int(_fv_num(meas, "bio.crops_ripe"))
        total_reeds += int(_fv_num(meas, "bio.reed_cells"))
        total_mycelia += int(_fv_num(meas, "bio.mycelia_cells"))
        total_pathogen_cells += int(_fv_num(meas, "bio.pathogen_cells"))
    avg_valley_mood = (weighted_mood / total_pop) if total_pop > 0 else 0.0

    lines.append("")
    lines.append("LIVING VALLEY & BIOSPHERE SUMMARY:")
    lines.append(
        f"- Valley citizens: {total_pop} living ({total_sick} sick, avg mood {avg_valley_mood:+.1f}, "
        f"{total_healers} healers, {total_builders} builders) | "
        f"Biosphere cells: {total_crops} ripe crops, {total_reeds} salt reeds, "
        f"{total_mycelia} amber mycelia, {total_pathogen_cells} pathogen cells."
    )

    # Active pathogen strains
    strains = world.get("pathogen_strains") or []
    strain_names: dict[int, str] = {}
    for st in strains:
        if isinstance(st, dict) and "id" in st:
            strain_names[int(st["id"])] = str(st.get("name") or f"Strain #{st['id']}")
    for td in town_details:
        for st in (td.get("pathogen_strains") or []):
            if isinstance(st, dict) and "id" in st:
                strain_names[int(st["id"])] = str(st.get("name") or f"Strain #{st['id']}")

    if strains:
        lines.append("")
        lines.append("PATHOGEN STRAINS & LINEAGE:")
        for st in strains[:8]:
            if not isinstance(st, dict):
                continue
            origin_rid = st.get("origin_region")
            if st.get("origin_region_name"):
                origin_rname = str(st["origin_region_name"])
            elif origin_rid is not None:
                orid_int = parse_spotlight_region(origin_rid, valid_region_ids)
                origin_rname = region_names.get(orid_int, f"e{origin_rid}") if orid_int is not None else f"e{origin_rid}"
            else:
                origin_rname = "unknown"
            parent = st.get("parent_strain")
            lineage = f" (mutated from {strain_names.get(int(parent), f'#{parent}')})" if parent else " (ancestral)"
            born = st.get("origin_tick", st.get("born_tick", 0))
            lines.append(
                f"- {st.get('name', '?')}{lineage}: active={st.get('active_cases', 0)}, "
                f"total={st.get('total_cases', 0)}, severity={st.get('severity', 0)}, "
                f"water={st.get('waterborne', 0)}/air={st.get('airborne', 0)}, "
                f"origin={origin_rname} (t{born})"
            )

    # Spotlight towns & named individual citizens from /v1/spectator/town
    if town_details:
        lines.append("")
        lines.append("SPOTLIGHT TOWNS & NAMED CITIZENS (WEAVE 1-2 INTO PROSE):")
        for td in town_details:
            tname = td.get("region_name") or region_names.get(int(td.get("region_id") or 0), "?")
            lines.append(f"### {tname} ({_summarize_town_biosphere(td)})")
            people = td.get("people") or []
            picked = _select_notable_citizens(people, limit=6)
            for p in picked:
                pname = p.get("name", "?")
                voc = _human_vocation(p.get("role"))
                age_y = max(1, int(p.get("age_seasons") or 0) // 4)
                hh = p.get("household_id", "?")
                fsm = str(p.get("fsm_state") or "idle").replace("_", " ")
                mood = int(p.get("mood") or 0)
                hp_pct = round(int(p.get("health") or 0) / 2.55)
                stage = str(p.get("infection_stage") or "healthy").lower()
                sid = int(p.get("infection_strain") or 0)
                if stage != "healthy":
                    ill = f"{stage} ({strain_names.get(sid, f'strain #{sid}')})"
                else:
                    ill = "healthy"
                diary = p.get("journal") or p.get("diary") or []
                diary_str = " | diary: " + " ; ".join(str(x)[:110] for x in diary[-2:]) if diary else ""
                lines.append(
                    f"- {pname} ({voc}, age {age_y}, house #{hh}, {fsm}, mood {mood:+d}, "
                    f"health {hp_pct}%, {ill}){diary_str}"
                )

    # World Scars & Emergent Sects
    scars_list: list[str] = []
    for r in regions:
        rname = r.get("name", "?")
        for sc in (r.get("scars") or []):
            if isinstance(sc, dict):
                kind = str(sc.get("kind", "scar")).replace("_", " ")
                scars_list.append(
                    f"- [scar t{sc.get('formed_tick', '?')}] {rname} ({kind}): {sc.get('summary', '')}"
                )
    sects = world.get("sects") or []
    if scars_list or sects:
        lines.append("")
        lines.append("PERMANENT WORLD SCARS & EMERGENT SECTS:")
        for s_line in scars_list[:8]:
            lines.append(s_line)
        for s in sects[:6]:
            if isinstance(s, dict):
                orid = s.get("origin_region")
                orname = region_names.get(int(orid), f"e{orid}") if orid is not None else "?"
                tenets = ", ".join(str(t).replace("_", " ") for t in (s.get("tenets") or []))
                lines.append(
                    f"- [sect t{s.get('formed_tick', '?')}] {s.get('name', '?')} in {orname} (tenets: {tenets or 'none'})"
                )

    lines.append("")
    lines.append("FACTIONS, TREASURIES & AUTOMATA (FSMs):")
    for a in actors:
        status = a.get("realm_status") or ("active" if a.get("active", True) else "fallen")
        rcnt = a.get("region_count", 0)
        cur = a.get("currency")
        cur_str = ""
        if isinstance(cur, dict):
            code = cur.get("code", "?")
            fx = float(cur.get("fx_vs_salvage", 1.0))
            purity = float(cur.get("purity", 1.0)) * 100.0
            debt = float(cur.get("debt_total", 0.0))
            frozen = int(cur.get("credit_frozen_until", 0))
            frozen_note = f", CREDIT FROZEN until t{frozen}" if frozen > to_tick else ""
            cur_str = f" | {code}: FX {fx:.2f}, purity {purity:.0f}%, debt {debt:.0f}{frozen_note}"
        act = a.get("activity") or {}
        act_st = act.get("state", "idle")
        fsms = a.get("fsms") or []
        fsm_str = ""
        if fsms:
            fsm_names = [
                f"{f.get('name', '?')}(fired={f.get('trigger_count', 0)})"
                for f in fsms[:4]
                if isinstance(f, dict)
            ]
            if fsm_names:
                fsm_str = f" | FSMs: {', '.join(fsm_names)}"
        lines.append(
            f"- {a.get('name', '?')} ({a.get('actor_kind', '?')}, status={status}, regions={rcnt}, agent={act_st}){cur_str}{fsm_str}"
        )

    # v2 Physical Technology Blueprints & Conductive Power Grids
    try:
        tech_data = api_request(f"{base}/v1/spectator/tech", token=gm_token, timeout=15.0)
    except Exception:
        tech_data = {}
    if isinstance(tech_data, dict):
        bps = tech_data.get("blueprints") or []
        grids = tech_data.get("power_grids") or []
        if bps or grids:
            lines.append("")
            lines.append("PHYSICAL TECH BLUEPRINTS & CONDUCTIVE POWER GRIDS (v2):")
            for bp in bps[-8:]:
                lines.append(
                    f"- [t{bp.get('discovered_tick', '?')}] {bp.get('name', '?')} ({bp.get('domain_label', '?')}, "
                    f"{bp.get('power_watts', 0)}W, eff {bp.get('efficiency_pct', 0)}%) by {bp.get('inventor_name', '?')} "
                    f"in {bp.get('origin_region_name', '?')} -> minted skill '{bp.get('minted_skill_name', '?')}' "
                    f"(adopted in {bp.get('adopted_workplaces', 0)} workplaces)"
                )
            for g in grids[:6]:
                gen_w = int(g.get("generated_watts") or 0)
                use_w = int(g.get("consumed_watts") or 0)
                loss_w = int(g.get("line_loss_watts") or 0)
                brownout_tag = " [BROWNOUT]" if (gen_w - loss_w) < use_w else ""
                lines.append(
                    f"- [grid] {g.get('region_name', '?')}: {g.get('conductor', '?')} wire, "
                    f"gen {gen_w}W / use {use_w}W / "
                    f"I^2R loss {loss_w}W ({g.get('powered_workplaces', 0)} workplaces powered){brownout_tag}"
                )

    # v2 Downstream Ideologies, Citizen Levies, Supply Convoys & Chokepoint Skirmishes
    try:
        conf_data = api_request(f"{base}/v1/spectator/conflict", token=gm_token, timeout=15.0)
    except Exception:
        conf_data = {}
    if isinstance(conf_data, dict):
        ideols = conf_data.get("ideologies") or []
        levs = conf_data.get("levies") or []
        sups = conf_data.get("supply_trains") or []
        skirms = conf_data.get("skirmishes") or []
        if ideols or levs or skirms:
            lines.append("")
            lines.append("DOWNSTREAM IDEOLOGIES, CITIZEN LEVIES & CHOKEPOINT CONFLICT (v2):")
            for idl in ideols[:8]:
                lines.append(
                    f"- [ideol] {idl.get('region_name', '?')}: {idl.get('dominant_ethos', '?')} "
                    f"(tension {idl.get('tension_score', 0)}, weariness {idl.get('war_weariness', 0)}) — {idl.get('drift_summary', '')}"
                )
            for lv in levs[:6]:
                names = ", ".join(m.get("name", "?") for m in (lv.get("members") or [])[:4])
                lines.append(
                    f"- [levy] {lv.get('name', '?')} ({lv.get('actor_name', '?')}): {lv.get('status_label', '?')}, "
                    f"{lv.get('member_count', 0)} drafted ({names}), gear={lv.get('gear_label', '?')}, "
                    f"supply={lv.get('supply_rations', 0)}%, morale={lv.get('morale', 0)}%"
                )
            for st in sups[:4]:
                lines.append(
                    f"- [supply] {st.get('mode_label', '?')} from {st.get('origin_region_name', '?')} "
                    f"(rations={st.get('cargo_rations', 0)}, returning={st.get('returning')}, intercepted={st.get('intercepted')})"
                )
            for sk in skirms[-4:]:
                lines.append(
                    f"- [skirmish t{sk.get('tick', '?')}] {sk.get('terrain_note', '?')}: {sk.get('summary', '')}"
                )

    # v2.1 Wilderness Scouting & Historic First Contacts
    try:
        wm_overview = api_request(f"{base}/v1/spectator/worldmap/overview", token=gm_token, timeout=15.0)
    except Exception:
        wm_overview = {}
    if isinstance(wm_overview, dict):
        scouts = wm_overview.get("scouts") or []
        first_contacts = wm_overview.get("first_contacts") or []
        if first_contacts or scouts:
            lines.append("")
            lines.append("FIRST CONTACTS & WILDERNESS SCOUTING:")
            for fc in first_contacts[-8:]:
                if not isinstance(fc, dict):
                    continue
                name_a = fc.get("actor_a_name") or actor_names.get(fc.get("actor_a"), f"e{fc.get('actor_a', '?')}")
                name_b = fc.get("actor_b_name") or actor_names.get(fc.get("actor_b"), f"e{fc.get('actor_b', '?')}")
                drid = fc.get("discovered_region_id")
                dr_note = ""
                if drid is not None:
                    dr_int = parse_spotlight_region(drid, valid_region_ids)
                    dr_name = region_names.get(dr_int, f"e{drid}") if dr_int is not None else f"e{drid}"
                    dr_note = f" near {dr_name}"
                summary = str(fc.get("summary") or "").strip()
                lines.append(
                    f"- [FIRST CONTACT t{fc.get('tick', '?')}] {name_a} <-> {name_b} "
                    f"at ({fc.get('x', '?')}, {fc.get('y', '?')}){dr_note}"
                    f"{f': {summary}' if summary else ''}"
                )
            for sc in scouts[:10]:
                if not isinstance(sc, dict):
                    continue
                aname = actor_names.get(sc.get("actor_id"), f"e{sc.get('actor_id', '?')}")
                orid = sc.get("origin_region_id")
                or_int = parse_spotlight_region(orid, valid_region_ids) if orid is not None else None
                orname = region_names.get(or_int, f"e{orid}") if or_int is not None else (f"e{orid}" if orid is not None else "frontier")
                lines.append(
                    f"- [scout #{sc.get('id', '?')}] {aname} from {orname} ({sc.get('status', '?')}): "
                    f"at ({sc.get('x', '?')}, {sc.get('y', '?')}) -> ({sc.get('target_x', '?')}, {sc.get('target_y', '?')}), "
                    f"discoveries={sc.get('discoveries', 0)}"
                )

        border_disputes = [bd for bd in (wm_overview.get("border_disputes") or []) if isinstance(bd, dict)]
        pioneer_convoys = [pc for pc in (wm_overview.get("pioneer_convoys") or []) if isinstance(pc, dict)]
        high_effluent_rivers = [
            rm
            for rm in (wm_overview.get("region_river_metrics") or [])
            if isinstance(rm, dict) and float(rm.get("effluent") or 0.0) > 0.20
        ]
        if border_disputes or pioneer_convoys or high_effluent_rivers:
            lines.append("")
            lines.append("BORDER DISPUTES, PIONEER CONVOYS & RIVER EFFLUENT (v2.4):")
            for bd in border_disputes[:8]:
                na = bd.get("actor_a_name") or actor_names.get(bd.get("actor_a"), f"e{bd.get('actor_a', '?')}")
                nb = bd.get("actor_b_name") or actor_names.get(bd.get("actor_b"), f"e{bd.get('actor_b', '?')}")
                lines.append(
                    f"- [BORDER DISPUTE t{bd.get('opened_tick', '?')}] {na} vs {nb} "
                    f"at ({bd.get('x', '?')}, {bd.get('y', '?')}): "
                    f"overlap={bd.get('overlap_tiles', 0)} tiles, tension_bonus=+{float(bd.get('tension_bonus') or 0.0):.0f}"
                )
            for pc in pioneer_convoys[:6]:
                aname = pc.get("actor_name") or actor_names.get(pc.get("actor_id"), f"e{pc.get('actor_id', '?')}")
                lines.append(
                    f"- [pioneer #{pc.get('id', '?')}] {aname} {pc.get('kind', 'city')} convoy -> "
                    f"'{pc.get('target_name', '?')}' ({pc.get('settlers', 0)} settlers, "
                    f"at ({pc.get('x', '?')}, {pc.get('y', '?')}) -> ({pc.get('target_x', '?')}, {pc.get('target_y', '?')}))"
                )
            high_effluent_rivers.sort(key=lambda rm: float(rm.get("effluent") or 0.0), reverse=True)
            for rm in high_effluent_rivers[:8]:
                rname = rm.get("region_name") or region_names.get(int(rm.get("region_id") or 0), "?")
                lines.append(
                    f"- [river effluent] {rname} on {rm.get('river_name', 'River')}: "
                    f"effluent={float(rm.get('effluent') or 0.0):.2f}, "
                    f"flow={float(rm.get('water_flow') or 0.0):.2f}, "
                    f"upstream_draw={float(rm.get('upstream_draw') or 0.0):.2f}"
                )

    # v2.2 Closed Physical Economy: Commodity Markets, Clearing Houses, Metal Minting & Futures
    try:
        econ_data = api_request(f"{base}/v1/spectator/economy", token=gm_token, timeout=15.0)
    except Exception:
        econ_data = {}
    if isinstance(econ_data, dict):
        cons = econ_data.get("conservation") or {}
        warehouses = econ_data.get("warehouses") or []
        clearing_houses = econ_data.get("clearing_houses") or []
        convoys = econ_data.get("convoys") or []
        futures = econ_data.get("futures") or []
        mint_ledger = econ_data.get("minting_ledger") or []
        trade_policies = econ_data.get("trade_policies") or []
        bilateral_credits = [bc for bc in (econ_data.get("bilateral_credits") or []) if isinstance(bc, dict)]
        household_economies = [he for he in (econ_data.get("household_economies") or []) if isinstance(he, dict)]
        reserve_currency_name = econ_data.get("reserve_currency_name")
        bullion_settlements_total = int(econ_data.get("bullion_settlements_total") or 0)
        strikes_total = int(econ_data.get("strikes_total") or 0)
        brain_drain_total = int(econ_data.get("brain_drain_total") or 0)
        smuggling_incidents = int(econ_data.get("smuggling_incidents") or 0)
        has_v24_macro = bool(
            reserve_currency_name
            or bullion_settlements_total
            or strikes_total
            or brain_drain_total
            or bilateral_credits
        )
        if cons or warehouses or clearing_houses or convoys or futures or mint_ledger or trade_policies or has_v24_macro:
            lines.append("")
            lines.append("COMMODITY MARKETS, CLEARING HOUSES, CREDIT, BULLION & LABOR (v2.4):")
            if has_v24_macro:
                lines.append(
                    f"- [macro] reserve_currency={reserve_currency_name or 'None'}, "
                    f"bullion_settlements={bullion_settlements_total}, "
                    f"strikes_total={strikes_total}, brain_drain_total={brain_drain_total}, "
                    f"smuggling={smuggling_incidents}"
                )
            defaulted_credits = [bc for bc in bilateral_credits if bc.get("defaulted")]
            active_credits = [bc for bc in bilateral_credits if not bc.get("defaulted")]
            for bc in (defaulted_credits + active_credits)[:6]:
                cn = bc.get("creditor_name") or actor_names.get(bc.get("creditor_actor_id"), f"e{bc.get('creditor_actor_id', '?')}")
                dn = bc.get("debtor_name") or actor_names.get(bc.get("debtor_actor_id"), f"e{bc.get('debtor_actor_id', '?')}")
                flags = []
                if bc.get("defaulted"):
                    flags.append("DEFAULTED")
                if bc.get("frozen"):
                    flags.append("FROZEN")
                flag_str = f" [{'/'.join(flags)}]" if flags else ""
                lines.append(
                    f"- [credit #{bc.get('id', '?')}] {cn} -> {dn}{flag_str}: "
                    f"principal={float(bc.get('principal') or 0.0):.1f}/{float(bc.get('credit_limit') or 0.0):.1f}c, "
                    f"rate={float(bc.get('interest_rate_per_season') or 0.0) * 100:.1f}%/s"
                )
            striking_regions = [he for he in household_economies if int(he.get("striking_workplaces") or 0) > 0]
            for he in striking_regions[:6]:
                rname = he.get("region_name") or region_names.get(int(he.get("region_id") or 0), "?")
                lines.append(
                    f"- [strike] {rname}: {he.get('striking_workplaces', 0)} striking workplaces, "
                    f"avg_wage={float(he.get('avg_wage') or 0.0):.1f}c, "
                    f"drain=-{he.get('brain_drain_out', 0)}/+{he.get('brain_drain_in', 0)}"
                )
            if isinstance(cons, dict) and cons:
                lines.append(
                    f"- [conservation] extracted={cons.get('extracted', 0)}, "
                    f"processed={cons.get('processed_in', 0)}->{cons.get('processed_out', 0)}, "
                    f"sunk_consumed={cons.get('sunk_consumed', 0)}, "
                    f"minted_metal={cons.get('minted_metal', 0)}, "
                    f"in_transit={cons.get('in_transit', 0)}"
                )
            for wh in warehouses[:6]:
                if not isinstance(wh, dict):
                    continue
                rname = wh.get("region_name") or region_names.get(int(wh.get("region_id") or 0), "?")
                aname = wh.get("actor_name") or actor_names.get(wh.get("actor_id"), f"e{wh.get('actor_id', '?')}")
                quotes = [q for q in (wh.get("quotes") or []) if isinstance(q, dict)]
                quotes.sort(
                    key=lambda q: (
                        abs(float(q.get("trend_pct") or 0.0)),
                        1 if (q.get("is_fuel") or q.get("is_metal")) else 0,
                        float(q.get("spot_price") or 0.0),
                    ),
                    reverse=True,
                )
                q_parts = []
                for q in quotes[:5]:
                    tr = float(q.get("trend_pct") or 0.0)
                    tr_s = f"{tr:+.0f}%" if abs(tr) >= 0.5 else "0%"
                    q_parts.append(
                        f"{q.get('label') or q.get('code', '?')}: stock={q.get('stock', 0)}, "
                        f"spot=${float(q.get('spot_price') or 0.0):.2f} ({tr_s})"
                    )
                lines.append(
                    f"- [warehouse] {rname} ({aname}, ext={wh.get('extracted_total', 0)}, "
                    f"proc={wh.get('processed_total', 0)}, sink={wh.get('consumed_total', 0)}, "
                    f"imp={wh.get('imported_total', 0)}, exp={wh.get('exported_total', 0)}): "
                    + ("; ".join(q_parts) if q_parts else "no quotes")
                )
            for ch in clearing_houses[:6]:
                if not isinstance(ch, dict):
                    continue
                na = ch.get("actor_a_name") or actor_names.get(ch.get("actor_a"), f"e{ch.get('actor_a', '?')}")
                nb = ch.get("actor_b_name") or actor_names.get(ch.get("actor_b"), f"e{ch.get('actor_b', '?')}")
                net_a = float(ch.get("net_balance_a") or 0.0)
                lines.append(
                    f"- [clearing] {na} <-> {nb} ({ch.get('region_a_name', '?')} <-> {ch.get('region_b_name', '?')}): "
                    f"A->B={ch.get('gross_a_to_b', 0)}, B->A={ch.get('gross_b_to_a', 0)}, "
                    f"net_A={net_a:+.1f}, FX={float(ch.get('fx_a_per_b') or 1.0):.2f}, "
                    f"shipments={ch.get('total_shipments', 0)}, tariffs={ch.get('total_tariffs', 0)}c"
                )
            for cv in convoys[:6]:
                if not isinstance(cv, dict):
                    continue
                seller = actor_names.get(cv.get("seller_actor_id"), f"e{cv.get('seller_actor_id', '?')}")
                raided = " [INTERCEPTED]" if cv.get("intercepted") else ""
                lines.append(
                    f"- [convoy #{cv.get('id', '?')}] {seller}: {cv.get('qty', 0)} "
                    f"{cv.get('commodity_label') or cv.get('commodity', '?')} via {cv.get('mode', '?')} "
                    f"at ({cv.get('x', '?')}, {cv.get('y', '?')}){raided}"
                )
            for ml in mint_ledger[-6:]:
                if not isinstance(ml, dict):
                    continue
                aname = ml.get("actor_name") or actor_names.get(ml.get("actor_id"), f"e{ml.get('actor_id', '?')}")
                lines.append(
                    f"- [mint t{ml.get('tick', '?')}] {aname} ({ml.get('region_name', '?')}): "
                    f"{ml.get('metal_consumed', 0)} {ml.get('metal_label') or ml.get('metal', '?')} -> "
                    f"{ml.get('coins_minted', 0)}c (purity {float(ml.get('purity_after') or 1.0) * 100:.0f}%, "
                    f"FX {float(ml.get('fx_after') or 1.0):.2f})"
                )
            for ft in futures[-8:]:
                if not isinstance(ft, dict):
                    continue
                side = "LONG" if ft.get("is_long") else "SHORT"
                who = ft.get("actor_name") or actor_names.get(ft.get("actor_id"), f"e{ft.get('actor_id', '?')}")
                npc_tag = " [NPC SPECULATOR]" if ft.get("is_speculative_npc") else ""
                if ft.get("settled"):
                    st_str = f"SETTLED PnL={float(ft.get('settlement_pnl') or 0.0):+.1f}c"
                else:
                    st_str = f"OPEN matures t{ft.get('maturity_tick', '?')}"
                lines.append(
                    f"- [future #{ft.get('id', '?')}] {side}{npc_tag} {who} ({ft.get('region_name', '?')}): "
                    f"{ft.get('qty', 0)} {ft.get('commodity_label') or ft.get('commodity', '?')} "
                    f"@ strike ${float(ft.get('strike_price') or 0.0):.2f} ({st_str})"
                )
            for tp in trade_policies[:6]:
                if isinstance(tp, dict):
                    lines.append(f"- [trade_policy] {json.dumps(tp, sort_keys=True)[:180]}")

    # Physical Codex-Chips in archives
    codex_lines: list[str] = []
    for arc in (world.get("archives") or []):
        if not isinstance(arc, dict):
            continue
        ar_rname = region_names.get(int(arc.get("region_id") or 0), "?")
        for entry in (arc.get("entries") or []):
            if isinstance(entry, dict) and str(entry.get("kind", "")).lower() == "codex_chip":
                cl = float(entry.get("clarity") or 0.0) * 100.0
                codex_lines.append(
                    f"- '{entry.get('title') or entry.get('entry_id', '?')}' at {ar_rname} (clarity {cl:.0f}%)"
                )
    if codex_lines:
        lines.append("")
        lines.append("CODEX-CHIPS IN ARCHIVES:")
        lines.extend(codex_lines[:6])

    crises = world.get("crises") or []
    digest = world.get("situation_digest") or []
    lines.append("")
    lines.append("ACTIVE CRISES & SITUATION DIGEST:")
    if digest:
        for b in digest[:6]:
            lines.append(f"- [digest] {b}")
    for c in crises[:10]:
        lines.append(
            f"- [{c.get('severity', 'med')}:{c.get('kind', '?')}] {c.get('detail') or c.get('label', '')}"
        )
    if not digest and not crises:
        lines.append("- Basins calm; no active crises.")

    # Deduplicate same-tick RegionCaptured + city_captured milestones for the same region
    city_captured_keys: set[tuple[Any, Any]] = set()
    for ev in window_events:
        p = ev.get("payload") if isinstance(ev.get("payload"), dict) else {}
        if str(p.get("kind") or "").lower() == "city_captured":
            city_captured_keys.add((ev.get("tick"), ev.get("primary_entity")))
    deduped_events: list[dict[str, Any]] = []
    seen_cap_keys: set[tuple[Any, Any]] = set()
    for ev in window_events:
        ekind = str(ev.get("kind") or "").lower()
        p = ev.get("payload") if isinstance(ev.get("payload"), dict) else {}
        pkind = str(p.get("kind") or "").lower()
        key = (ev.get("tick"), ev.get("primary_entity"))
        if ekind == "region_captured" and key in city_captured_keys:
            continue
        if pkind == "city_captured":
            if key in seen_cap_keys:
                continue
            seen_cap_keys.add(key)
        deduped_events.append(ev)

    lines.append("")
    lines.append(f"NARRATED EVENTS IN TICKS {from_tick}..{to_tick} ({len(deduped_events)} total):")
    tier_rank = {"historic": 3, "notable": 2, "minor": 1, "silent": 0}
    prioritized_events = sorted(
        deduped_events,
        key=lambda ev: (
            tier_rank.get(str(ev.get("chronicle_tier") or "minor").lower(), 1),
            int(ev.get("tick") or 0),
            int(ev.get("seq") or 0),
        ),
        reverse=True,
    )[:35]
    prioritized_events.sort(key=lambda ev: (int(ev.get("tick") or 0), int(ev.get("seq") or 0)))
    for ev in prioritized_events:
        t = ev.get("tick", "?")
        tier = ev.get("chronicle_tier", "minor")
        narr = ev.get("narration") or f"{ev.get('kind', '?')} on e{ev.get('primary_entity', '?')}"
        lines.append(f"- [t{t} {tier}] {narr}")
    if not deduped_events:
        lines.append("- No notable or minor events recorded in this tick window.")

    window_thoughts = [
        th
        for th in (thoughts if isinstance(thoughts, list) else [])
        if from_tick <= int(th.get("tick", -1)) <= to_tick
    ]
    lines.append("")
    lines.append(f"RULER THOUGHTS IN TICKS {from_tick}..{to_tick}:")
    for th in window_thoughts[-12:]:
        aid = th.get("actor_id")
        aname = actor_names.get(aid, f"e{aid}")
        body_excerpt = str(th.get("body", "")).replace("\n", " ").strip()[:200]
        lines.append(f"- [t{th.get('tick', '?')}] {aname}: \"{body_excerpt}\"")
    if not window_thoughts:
        lines.append("- None recorded in this window.")

    recent_couriers = []
    for c in (couriers if isinstance(couriers, list) else []):
        if c.get("is_bureaucratic"):
            continue
        p = c.get("payload") or {}
        dtick = int(p.get("dispatched_tick", 0))
        if c.get("active") or dtick >= max(0, from_tick - 5):
            recent_couriers.append((dtick, c, p))
    recent_couriers.sort(key=lambda item: item[0], reverse=True)

    lines.append("")
    lines.append("RECENT DIPLOMATIC COURIERS:")
    for dtick, c, p in recent_couriers[:10]:
        claimed = actor_names.get(p.get("claimed_sender"), f"e{p.get('claimed_sender')}")
        recip = actor_names.get(p.get("intended_recipient"), f"e{p.get('intended_recipient')}")
        tampered = " [TAMPERED/FORGED]" if p.get("tampered") else ""
        subj = str(p.get("subject", "")).strip()[:80]
        excerpt = str(p.get("body", "")).replace("\n", " ").strip()[:140]
        lines.append(f"- [t{dtick}] {claimed} -> {recip}{tampered}: \"{subj}\" — {excerpt}")
    if not recent_couriers:
        lines.append("- No active or recent diplomatic couriers.")

    return "\n".join(lines), valid_region_ids


def run_one_dispatch(
    args: argparse.Namespace,
    world: dict[str, Any],
    from_tick: int,
    to_tick: int,
) -> dict[str, Any]:
    prompt, valid_region_ids = fetch_window_dossier(
        args.server, args.gm_token, from_tick, to_tick, world
    )
    if args.dry_run:
        print("=== CHRONICLER PROMPT ===")
        print(prompt)
        print("=========================")

    raw = llm_complete(
        api_base=args.api_base,
        api_key=args.api_key,
        model=args.model,
        system_prompt=SYSTEM_PROMPT,
        user_prompt=prompt,
        backend=args.backend,
        codex_bin=args.codex_bin,
        codex_home=args.codex_home,
        codex_reasoning=args.codex_reasoning,
    )
    parsed = extract_json_object(raw)
    dispatch_req = normalize_dispatch(parsed, from_tick, to_tick, args.model, valid_region_ids)

    if args.dry_run:
        print("=== PARSED DISPATCH (DRY-RUN, NOT POSTED) ===")
        print(json.dumps(dispatch_req, indent=2))
        return dispatch_req

    posted = api_request(
        f"{args.server.rstrip('/')}/v1/gm/chronicles",
        token=args.gm_token,
        payload=dispatch_req,
        timeout=20.0,
    )
    print(
        f"[chronicler] posted dispatch #{posted.get('id', '?')} "
        f"(t{from_tick}..t{to_tick}): {dispatch_req['headline']}"
    )
    return posted


def main() -> int:
    ap = argparse.ArgumentParser(description="Silt & Seal every-N-ticks LLM Chronicler daemon")
    ap.add_argument("--server", default=os.environ.get("SILT_SERVER", "http://127.0.0.1:7840"))
    ap.add_argument("--gm-token", default=os.environ.get("SILT_GM_TOKEN", ""), help="GM bearer token")
    ap.add_argument(
        "--api-base",
        default=(
            os.environ.get("QWEN_API_BASE")
            or os.environ.get("OPENAI_BASE_URL")
            or "http://192.168.1.104:11434/v1"
        ),
        help="OpenAI-compatible LLM endpoint (Qwen API or local Chungus2 Ollama)",
    )
    ap.add_argument(
        "--api-key",
        default=os.environ.get("QWEN_API_KEY") or os.environ.get("OPENAI_API_KEY") or "",
    )
    ap.add_argument(
        "--model",
        default=(
            os.environ.get("QWEN_MODEL")
            or os.environ.get("SILT_CHRONICLER_MODEL")
            or "qwen4:35b-a3b-unsloth"
        ),
    )
    ap.add_argument(
        "--backend",
        choices=("openai", "codex"),
        default=os.environ.get("SILT_CHRONICLER_BACKEND", "openai"),
        help="LLM backend: 'openai' (/v1/chat/completions) or 'codex' (ephemeral read-only Codex CLI)",
    )
    ap.add_argument("--codex-bin", default=os.environ.get("CODEX_BIN", "codex"))
    ap.add_argument("--codex-home", default=os.environ.get("SILT_CODEX_HOME", ""))
    ap.add_argument("--codex-reasoning", default=os.environ.get("SILT_CHRONICLER_REASONING", "low"))
    ap.add_argument("--every-ticks", type=int, default=15, help="Emit a dispatch every N ticks")
    ap.add_argument("--poll-seconds", type=float, default=4.0, help="Server poll interval in seconds")
    ap.add_argument("--once", action="store_true", help="Summarize the latest window once and exit")
    ap.add_argument("--dry-run", action="store_true", help="Print prompt and parsed dispatch without posting")
    args = ap.parse_args()

    if not args.gm_token:
        print("error: --gm-token (or SILT_GM_TOKEN) is required", file=sys.stderr)
        return 2
    if args.every_ticks < 1:
        print("error: --every-ticks must be >= 1", file=sys.stderr)
        return 2

    base = args.server.rstrip("/")

    if args.once:
        world = api_request(f"{base}/v1/spectator/world", token=args.gm_token)
        to_tick = int(world.get("tick", 0))
        from_tick = max(0, to_tick - args.every_ticks)
        run_one_dispatch(args, world, from_tick, to_tick)
        return 0

    backend_desc = f"codex ({args.codex_bin})" if args.backend == "codex" else args.api_base
    print(
        f"[chronicler] watching {base} every {args.every_ticks} ticks "
        f"(poll={args.poll_seconds}s, model={args.model}, backend={backend_desc})"
    )

    last_chronicled_tick: int | None = None
    backoff = 5.0

    try:
        while True:
            try:
                world = api_request(f"{base}/v1/spectator/world", token=args.gm_token)
                current_tick = int(world.get("tick", 0))

                if last_chronicled_tick is None:
                    existing = world.get("chronicle_dispatches") or []
                    if existing:
                        last_chronicled_tick = max(int(d.get("to_tick", 0)) for d in existing)
                    else:
                        last_chronicled_tick = max(0, current_tick - args.every_ticks)
                    print(
                        f"[chronicler] initialized at world tick={current_tick}, "
                        f"last_chronicled_tick={last_chronicled_tick}"
                    )

                if current_tick >= last_chronicled_tick + args.every_ticks and current_tick > last_chronicled_tick:
                    from_tick = last_chronicled_tick + 1 if last_chronicled_tick > 0 else 0
                    run_one_dispatch(args, world, from_tick, current_tick)
                    last_chronicled_tick = current_tick
                    backoff = 5.0
            except (urllib.error.URLError, ValueError, RuntimeError, OSError) as exc:
                print(
                    f"[chronicler] error: {exc}; backing off {backoff:.0f}s",
                    file=sys.stderr,
                )
                time.sleep(backoff)
                backoff = min(60.0, backoff * 2.0)
                continue

            time.sleep(args.poll_seconds)
    except KeyboardInterrupt:
        print("\n[chronicler] shutting down.")
        return 0


if __name__ == "__main__":
    raise SystemExit(main())
