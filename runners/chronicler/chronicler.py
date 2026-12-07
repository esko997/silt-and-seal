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
import sys
import time
import urllib.error
import urllib.request
from typing import Any


SYSTEM_PROMPT = """\
You are the Basin Chronicler of SILT & SEAL, a Dying Earth / Dwarf Fortress \
geopolitical simulation where autonomous AI factions vie over arid salt basins, \
failing sluices, corrupted governors, refugee flights, debased coin, and forged couriers.

Your job is to turn raw simulation telemetry from the latest tick window into a \
crisp, evocative, spectator-friendly Chronicle Dispatch.

RULES:
- Ground every single claim strictly in the provided facts. NEVER invent regions, \
factions, characters, battles, or numbers that are not in the dossier.
- Use real region and faction names (never raw entity IDs like e12 in prose).
- Write in vivid, clear, high-signal English (not purple fluff): tell the spectator \
what actually changed in this window and why it matters.
- Respond with STRICT JSON ONLY matching this exact schema (no prose before or after):
{
  "headline": "Short punchy 5-9 word chronicle headline",
  "body": "2-3 vivid, crystal-clear sentences explaining what actually changed and why it matters to a spectator watching the basins.",
  "bullets": ["Up to 3 crisp concrete bullet facts using real region/faction names"],
  "spotlight_region": "e1",
  "tags": ["famine", "intrigue"]
}
- `spotlight_region` must be one of the exact region IDs listed in VALID REGIONS (e.g. "e1") or null.
- `tags` must be 1-4 short lowercase topic tags (e.g. "famine", "intrigue", "mutiny", "exile", "finance", "refugees", "war", "diplomacy", "ecology").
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
) -> str:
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

    actors = world.get("actors") or []
    regions = world.get("regions") or []
    actor_names = {a["id"]: a.get("name", f"e{a['id']}") for a in actors if "id" in a}
    valid_region_ids = {int(r["id"]) for r in regions if "id" in r}

    season = str(world.get("season", "unknown")).replace("_", " ")
    lines: list[str] = [
        f"CHRONICLE WINDOW: ticks {from_tick}..{to_tick} | Season: {season} | World: {world.get('world_id', '?')}",
        "",
        "VALID REGIONS (use exact eN ID for spotlight_region):",
    ]
    reg_pairs = [f"e{r['id']}={r.get('name', '?')}" for r in regions]
    lines.append(", ".join(reg_pairs) if reg_pairs else "(none)")

    lines.append("")
    lines.append("FACTIONS & TREASURIES:")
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
        lines.append(
            f"- {a.get('name', '?')} ({a.get('actor_kind', '?')}, status={status}, regions={rcnt}, agent={act_st}){cur_str}"
        )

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

    window_events = [
        ev
        for ev in (chronicle if isinstance(chronicle, list) else [])
        if from_tick <= int(ev.get("tick", -1)) <= to_tick
    ]
    lines.append("")
    lines.append(f"NARRATED EVENTS IN TICKS {from_tick}..{to_tick} ({len(window_events)} total):")
    for ev in window_events[-35:]:
        t = ev.get("tick", "?")
        tier = ev.get("chronicle_tier", "minor")
        narr = ev.get("narration") or f"{ev.get('kind', '?')} on e{ev.get('primary_entity', '?')}"
        lines.append(f"- [t{t} {tier}] {narr}")
    if not window_events:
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

    print(
        f"[chronicler] watching {base} every {args.every_ticks} ticks "
        f"(poll={args.poll_seconds}s, model={args.model}, api={args.api_base})"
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
