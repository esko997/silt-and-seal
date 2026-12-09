#!/usr/bin/env python3
"""
Reference local-LLM BYOA runner for Silt & Seal.

Zero external dependencies (Python 3 stdlib only). Connects to any OpenAI-compatible
chat-completions endpoint (e.g., Ollama on chungus2 at http://192.168.1.104:11434/v1)
and drives a single Actor exclusively through the `silt` CLI binary.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shlex
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

PRIMER_PATH = Path(__file__).parent / "PRIMER.md"
PRIMER_SILTLANG_PATH = Path(__file__).parent / "PRIMER_SILTLANG.md"

TOOLS = [
    {
        "type": "function",
        "function": {
            "name": "run_silt",
            "description": (
                "Run a `silt` CLI command (e.g. 'inspect e1', 'ledger stocks --format tsv', "
                "'policy validate --inline \"...\"', 'order experiment region=e1 action=mix_ash', "
                "'thought \"Planning an audit of Ash Hollow\"'). Do NOT include the leading 'silt'."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "args": {
                        "type": "string",
                        "description": "Arguments passed to the `silt` binary.",
                    }
                },
                "required": ["args"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "done",
            "description": "End this wake-up session and return to sleep until the next WakeTicket.",
            "parameters": {
                "type": "object",
                "properties": {
                    "summary": {
                        "type": "string",
                        "description": "One-sentence summary of actions taken this wake-up.",
                    }
                },
                "required": ["summary"],
            },
        },
    },
]

TOOLS_SILTLANG = [
    {
        "type": "function",
        "function": {
            "name": "run_silt_x",
            "description": (
                "Execute a batched SiltLang program (semicolon-separated queries, APL reductions, "
                "orders, standing policies, and Royal Agenda updates) in a single call. "
                "Use square brackets for filters (e.g. '@fsm[name=steward]{...}', NOT '@fsm{name=steward}{...}') "
                "and avoid ';' inside 'ag:' text values. "
                "Example: '@r[own]{id,food_d,unr,sym,ep}; @bio[own]{id,name,crops,reeds,mycelia,pathogens,pop,sick,mood}; "
                "@o{id,name,region,loy}; @r[id=e1] ! repair(2); ! settle(e5); "
                "! plant_reeds(e1); ! healers(e1); ! quarantine(e1); ! festival(e1); "
                "p:drought prio=20 cd=10 @r[own & (food_d<20 | ?crust)] -> ration(.7), !H:drought; "
                "ag: doing=stabilize south | why=salinity | next=audit e5'. "
                "Note: use '@r[id=eN] ! repair(2)' for 'sym:sluice_groan' (instead of building duplicate sluices) "
                "and '! settle(eN)' to peacefully charter & incorporate an adjacent unclaimed frontier town (100 coin)."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "program": {
                        "type": "string",
                        "description": "One or more SiltLang statements separated by `;` (do not use `;` inside `ag:` text).",
                    }
                },
                "required": ["program"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "run_silt",
            "description": (
                "Run a prose/archive `silt` CLI command (e.g. 'archive search \"alkali crust\"', "
                "'archive read ruin_39', 'archive write tr_1 --site e116 --title \"Soil\" --tags soil --body \"...\"', "
                "'courier send --to e123 --subject \"Pact\" --body \"...\"', 'thought \"strategy\"'). "
                "Do NOT include the leading 'silt'."
            ),
            "parameters": {
                "type": "object",
                "properties": {
                    "args": {
                        "type": "string",
                        "description": "Arguments passed to the `silt` binary.",
                    }
                },
                "required": ["args"],
            },
        },
    },
    {
        "type": "function",
        "function": {
            "name": "done",
            "description": "End this wake-up session and return to sleep until the next WakeTicket.",
            "parameters": {
                "type": "object",
                "properties": {
                    "summary": {
                        "type": "string",
                        "description": "One-sentence summary of actions taken this wake-up.",
                    }
                },
                "required": ["summary"],
            },
        },
    },
]


def exec_silt_argv(silt_bin: str, server: str, token: str, argv_tail: list[str]) -> tuple[int, str]:
    argv = [silt_bin] + argv_tail
    env = os.environ.copy()
    env["SILT_SERVER"] = server
    env["SILT_TOKEN"] = token
    env.setdefault("SILT_FORMAT", "yaml")
    try:
        proc = subprocess.run(argv, capture_output=True, text=True, timeout=45, env=env)
    except Exception as exc:
        return 5, f"runner error executing silt: {exc}"
    out = proc.stdout.strip()
    err = proc.stderr.strip()
    combined = out if not err else (f"{out}\n[stderr] {err}" if out else f"[stderr] {err}")
    # Keep single tool output compact for local model context hygiene
    if len(combined) > 6000:
        combined = combined[:6000] + "\n...[truncated]..."
    return proc.returncode, combined


def exec_silt(silt_bin: str, server: str, token: str, arg_str: str) -> tuple[int, str]:
    try:
        parts = shlex.split(arg_str)
    except ValueError as exc:
        return 2, f"syntax_error: shell quote parsing failed: {exc}"
    return exec_silt_argv(silt_bin, server, token, parts)


def post_activity(
    server: str,
    token: str,
    state: str,
    detail: str = "",
    step: int | None = None,
    max_steps: int | None = None,
    model: str | None = None,
    error_count: int | None = None,
    reasoning: str | None = None,
    command: str | None = None,
    result_preview: str | None = None,
    tokens_per_sec: float | None = None,
) -> None:
    try:
        url = f"{server.rstrip('/')}/v1/actor/activity"
        summary = (detail or "").strip()[:120]
        # Pack optional Glass-Box Mind Stream envelope inside detail for seamless zero-restart
        # compatibility with running servers, alongside first-class top-level typed fields.
        detail_wire = summary
        mind_meta: dict[str, object] = {}
        if reasoning:
            r_tail = reasoning.strip()[-1800:]
            mind_meta["r"] = r_tail
        if command:
            mind_meta["c"] = command.strip()[:300]
        if result_preview:
            mind_meta["o"] = result_preview.strip()[:320]
        if tokens_per_sec is not None and tokens_per_sec >= 0:
            mind_meta["tps"] = round(float(tokens_per_sec), 1)
        if mind_meta:
            detail_wire = f"{summary}\n<<MIND>>{json.dumps(mind_meta, separators=(',', ':'))}"

        body: dict[str, object] = {
            "state": state,
            "detail": detail_wire,
            "step": step,
            "max_steps": max_steps,
            "model": model,
            "error_count": error_count,
        }
        if reasoning:
            body["reasoning"] = reasoning.strip()[-3600:]
        if command:
            body["command"] = command.strip()[:380]
        if result_preview:
            body["result_preview"] = result_preview.strip()[:460]
        if tokens_per_sec is not None and tokens_per_sec >= 0:
            body["tokens_per_sec"] = round(float(tokens_per_sec), 1)

        req = urllib.request.Request(
            url,
            data=json.dumps(body).encode("utf-8"),
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        urllib.request.urlopen(req, timeout=2.0).read()
    except Exception:
        pass


def fetch_actor_brief(server: str, token: str) -> str | None:
    """Fetch the server's section-budgeted Markdown/TSV strategic brief (`GET /v1/actor/brief`)."""
    try:
        url = f"{server.rstrip('/')}/v1/actor/brief"
        req = urllib.request.Request(
            url,
            headers={
                "Authorization": f"Bearer {token}",
                "Accept": "text/plain, text/markdown",
            },
            method="GET",
        )
        with urllib.request.urlopen(req, timeout=10) as resp:
            text = resp.read().decode("utf-8").strip()
            return text if text else None
    except Exception:
        return None


def _compact_archive_summary(archive_out: str, max_entries: int = 3) -> str:
    """Summarize `silt archive list --format tsv` as total count + newest 3 entries (no 6KB dump)."""
    lines = [ln for ln in archive_out.splitlines() if ln.strip()]
    if len(lines) <= 1:
        return "Archives: 0 entries"
    rows = [ln for ln in lines[1:] if ln.strip() != "(0 rows)"]
    if not rows:
        return "Archives: 0 entries"
    newest = rows[-max_entries:]
    header = lines[0]
    return f"Archives: {len(rows)} entries (newest {len(newest)}):\n{header}\n" + "\n".join(newest)


def _extract_inline_think(raw_content: str) -> tuple[str, str]:
    """Split optional <think>...</think> reasoning block from visible assistant content."""
    if not raw_content:
        return "", ""
    m = re.search(r"<think>(.*?)(?:</think>|$)", raw_content, flags=re.DOTALL)
    if not m:
        return "", raw_content
    think_txt = m.group(1).strip()
    rest = (raw_content[: m.start()] + raw_content[m.end() :]).strip()
    return think_txt, rest


def chat_completion(
    api_base: str,
    api_key: str,
    model: str,
    messages: list[dict],
    temperature: float,
    tools: list[dict] | None = None,
    on_stream_delta=None,
) -> dict:
    url = f"{api_base.rstrip('/')}/chat/completions"
    use_stream = on_stream_delta is not None
    payload = {
        "model": model,
        "messages": messages,
        "tools": tools if tools is not None else TOOLS,
        "tool_choice": "auto",
        "temperature": temperature,
        "stream": use_stream,
    }
    if use_stream:
        payload["stream_options"] = {"include_usage": True}
    data = json.dumps(payload).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(url, data=data, headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=180) as resp:
        ctype = str(resp.headers.get("Content-Type") or "").lower()
        if not use_stream or "text/event-stream" not in ctype:
            obj = json.loads(resp.read().decode("utf-8"))
            if on_stream_delta is not None:
                try:
                    msg = (obj.get("choices") or [{}])[0].get("message") or {}
                    r_txt = str(msg.get("reasoning_content") or msg.get("reasoning") or "")
                    c_txt = str(msg.get("content") or "")
                    if not r_txt and "<think>" in c_txt:
                        r_txt, c_txt = _extract_inline_think(c_txt)
                    if r_txt or c_txt:
                        on_stream_delta(r_txt or c_txt, 0.0)
                except Exception:
                    pass
            return obj

        # Parse OpenAI/Ollama SSE stream cleanly & emit throttled live reasoning deltas
        t_start = time.monotonic()
        last_emit = 0.0
        chunk_count = 0
        reasoning_parts: list[str] = []
        content_parts: list[str] = []
        tc_acc: dict[int, dict] = {}
        usage: dict = {}
        role = "assistant"

        for raw_line in resp:
            line = raw_line.decode("utf-8", errors="replace").strip()
            if not line or not line.startswith("data:"):
                continue
            data_str = line[5:].strip()
            if data_str == "[DONE]":
                break
            try:
                ev = json.loads(data_str)
            except json.JSONDecodeError:
                continue
            if ev.get("usage"):
                usage = ev["usage"]
            choices = ev.get("choices") or []
            if not choices:
                continue
            delta = choices[0].get("delta") or {}
            if delta.get("role"):
                role = str(delta["role"])
            r_piece = delta.get("reasoning_content") or delta.get("reasoning") or ""
            c_piece = delta.get("content") or ""
            if r_piece:
                reasoning_parts.append(str(r_piece))
                chunk_count += 1
            if c_piece:
                content_parts.append(str(c_piece))
                chunk_count += 1
            for tc in delta.get("tool_calls") or []:
                idx = int(tc.get("index", 0))
                slot = tc_acc.setdefault(
                    idx,
                    {
                        "id": f"call_{idx}",
                        "type": "function",
                        "function": {"name": "", "arguments": ""},
                    },
                )
                if tc.get("id"):
                    slot["id"] = str(tc["id"])
                fn = tc.get("function") or {}
                if fn.get("name"):
                    slot["function"]["name"] += str(fn["name"])
                if fn.get("arguments"):
                    slot["function"]["arguments"] += str(fn["arguments"])
                chunk_count += 1

            now = time.monotonic()
            if now - last_emit >= 0.35:
                last_emit = now
                elapsed = max(0.1, now - t_start)
                tps = chunk_count / elapsed
                live_r = "".join(reasoning_parts)
                live_c = "".join(content_parts)
                if not live_r and "<think>" in live_c:
                    live_r, _ = _extract_inline_think(live_c)
                preview_txt = live_r or live_c
                if not preview_txt and tc_acc:
                    fn_names = [s["function"]["name"] for _, s in sorted(tc_acc.items()) if s["function"]["name"]]
                    if fn_names:
                        preview_txt = f"Preparing tool call: {', '.join(fn_names)}..."
                if preview_txt:
                    try:
                        on_stream_delta(preview_txt, tps)
                    except Exception:
                        pass

        full_r = "".join(reasoning_parts).strip()
        full_c = "".join(content_parts)
        if not full_r and "<think>" in full_c:
            full_r, full_c = _extract_inline_think(full_c)
        if full_r or full_c:
            try:
                elapsed = max(0.1, time.monotonic() - t_start)
                on_stream_delta(full_r or full_c, chunk_count / elapsed)
            except Exception:
                pass

        msg_out: dict[str, object] = {"role": role, "content": full_c}
        if full_r:
            msg_out["reasoning_content"] = full_r
        if tc_acc:
            msg_out["tool_calls"] = [slot for _, slot in sorted(tc_acc.items())]
        return {
            "choices": [{"index": 0, "message": msg_out}],
            "usage": usage,
        }


def _count_valid_actions_in_silt_x(output: str) -> int:
    count = 0
    for line in output.splitlines():
        s = line.strip()
        if (
            s.startswith("order#")
            or ("policy '" in s and "installed" in s)
            or ("policy '" in s and "removed" in s)
            or ("fsm '" in s and "installed" in s)
            or ("fsm '" in s and "removed" in s)
            or s.startswith("agenda set")
            or s == "agenda cleared"
        ):
            count += 1
    return count


def _is_mutating_silt_cmd(cli_args: str) -> bool:
    head = cli_args.strip().split()[:2]
    if not head:
        return False
    if head[0] in ("order", "thought"):
        return True
    if head[0] == "policy" and len(head) > 1 and head[1] in ("set", "rm"):
        return True
    if head[0] == "courier" and len(head) > 1 and head[1] == "send":
        return True
    if head[0] == "archive" and len(head) > 1 and head[1] == "write":
        return True
    if head[0] == "agenda" and len(head) > 1 and head[1] in ("set", "clear"):
        return True
    return False


def _parse_status_yaml(status_out: str) -> tuple[bool, str]:
    """Parse top-level `active:` and `actor_kind:` fields from `silt status` YAML."""
    active = True
    actor_kind = "sovereign"
    for raw_line in status_out.splitlines():
        if not raw_line or raw_line[0] in (" ", "\t", "-"):
            continue
        if ":" not in raw_line:
            continue
        key, val = raw_line.split(":", 1)
        key = key.strip()
        val = val.strip().strip("'\"").lower()
        if key == "active":
            active = val != "false"
        elif key == "actor_kind":
            actor_kind = val
    return active, actor_kind


def run_wakeup_turn(args: argparse.Namespace, primer: str, wake_note: str) -> dict:
    use_siltlang = bool(getattr(args, "siltlang", False))
    tools = TOOLS_SILTLANG if use_siltlang else TOOLS

    metrics = {
        "mode": "siltlang" if use_siltlang else "verbose",
        "model": args.model,
        "prompt_tokens": 0,
        "completion_tokens": 0,
        "total_tokens": 0,
        "llm_rounds": 0,
        "cli_calls": 0,
        "silt_x_calls": 0,
        "syntax_errors": 0,
        "valid_actions": 0,
        "finished": False,
        "retired": False,
        "exiled": False,
        "aborted_errors": False,
        "wall_seconds": 0.0,
    }

    _, status_out = exec_silt(args.silt_bin, args.server, args.token, "status")
    is_active, actor_kind = _parse_status_yaml(status_out)

    if not is_active:
        post_activity(
            args.server,
            args.token,
            "retired",
            "realm fallen / abdicated",
            None,
            None,
            args.model,
            error_count=0,
        )
        print("[agent] actor is inactive (active: false) — realm fallen / abdicated; exiting cleanly.")
        metrics["retired"] = True
        metrics["finished"] = True
        return metrics

    is_exile = actor_kind == "exile"
    if is_exile:
        metrics["exiled"] = True
        post_activity(
            args.server,
            args.token,
            "exiled",
            "planning comeback from exile",
            None,
            args.max_steps,
            args.model,
        )
        exile_reminder = (
            "=== EXILE BRIEF (0 REGIONS CONTROLLED) ===\n"
            "You have lost all territory and operate from exile. Your survival & comeback actions:\n"
            "- `! incite_revolt(eN)` — spark a loyalist uprising in a restless region eN (may reclaim it!)\n"
            "- `! petition_sanctuary(eA)` — petition rival sovereign eA for sanctuary and backing\n"
            "- `! abdicate(\"epitaph\")` — formally retire and pass into history if no comeback remains\n"
            "You may also send diplomatic couriers (`courier send --to eA ...`) and log `thought`.\n"
        )
        if use_siltlang:
            _, exile_x = exec_silt_argv(
                args.silt_bin,
                args.server,
                args.token,
                ["x", "@r[!own]{id,name,ctrl,unr}; @k[unread]{id,from,seal,subj}"],
            )
            boot_brief = (
                f"WAKE TRIGGER:\n{wake_note}\n\n"
                f"=== silt status ===\n{status_out}\n\n"
                f"{exile_reminder}\n"
                f"=== silt x exile snapshot ===\n{exile_x}\n"
            )
        else:
            _, map_out = exec_silt(args.silt_bin, args.server, args.token, "map regions --format tsv")
            _, inbox_out = exec_silt(args.silt_bin, args.server, args.token, "courier inbox --unread")
            boot_brief = (
                f"WAKE TRIGGER:\n{wake_note}\n\n"
                f"=== silt status ===\n{status_out}\n\n"
                f"{exile_reminder}\n"
                f"=== silt map regions --format tsv ===\n{map_out}\n\n"
                f"=== silt courier inbox --unread ===\n{inbox_out}\n"
            )
    else:
        if use_siltlang:
            brief_md = fetch_actor_brief(args.server, args.token)
            v24_hint = (
                "V2.4 HINTS: `! claim_land(x, y, radius?, \"Name\")` stakes territory (overlaps spark disputes; `! renounce_claim(claim_id)` drops a claim); "
                "`! found_city(x, y, \"Name\", from?)` / `! found_fob(x, y, \"Name\", from?)` sends settlers when crowded or near rich seams/bridges; "
                "`! land_rights(eN, commons|freehold|guild_charter|crown_lease)` sets tenure.\n"
                "FINANCE & AUTOMATION: `! extend_credit(eA, limit, rate)` / `! call_loan(eA)` / `! settle_clearing(eA)` manage credit & bullion; "
                "`! license_blueprint(bp_id, eA, price)` sells tech; install economic & caretaker `p:`/`fsm:` triggers (`healers`, `quarantine`, `festival`, `plant_reeds`, `prospect`, `mint_coin`, `export_floor`, `settle_clearing`, `raise_levy`, `dispatch_supply`, `demobilize`).\n"
                "STRATEGIC CHECKLIST (beyond food/healers):\n"
                "1. Seams (`@seam`): run `! prospect(eN)` on depleted/low seams or `! found_city(x, y, \"Name\")` near active seams.\n"
                "2. Border disputes (`@dispute` / `@land`): resolve painful unrest/harassment via `! raise_levy(eN, n, target)`, `! renounce_claim(claim_id)`, or diplomacy.\n"
                "3. Cash surplus / liquidity (`@cur` / `@clearing` / `@credit`): recycle surplus via `! extend_credit(eA, limit, rate)` or `! mint_coin(eN, metal, qty)`.\n"
                "4. Custom physical R&D (`@mastery` / `@tech` / `@goods`): compose alloy/compound chains via `! prototype(eN, heat_vessel:coal:salvage_alloy, pressure_to_torque:steam:salvage_alloy, pipe_conduit:copper)` or `! prototype(eN, current_to_torque:copper, edge_tool:iron)`, then `! adopt_blueprint(bp_id, eN)` or `! license_blueprint(bp_id, eA, price)`.\n"
            )
            if brief_md:
                boot_brief = (
                    f"WAKE TRIGGER:\n{wake_note}\n\n"
                    f"=== STRATEGIC BRIEF (/v1/actor/brief) ===\n{brief_md}\n\n"
                    f"{v24_hint}"
                )
            else:
                _, archive_out = exec_silt(args.silt_bin, args.server, args.token, "archive list --format tsv")
                archive_summary = _compact_archive_summary(archive_out)
                _, brief_x = exec_silt_argv(
                    args.silt_bin,
                    args.server,
                    args.token,
                    [
                        "x",
                        "@cur; @r[own]{id,name,food_d,unr,sym,ep}; @dispute; @k[unread]{id,from,seal,subj}; @contact{actor_a,actor_b,tick,region,summary}; @seam[own]{id,name,kind,richness,depth}; @tech{id,name,domain,watts,adopted}; @levy{id,name,actor,status,members,supply}; @policy{name,priority,cooldown}; @fsm{name,init,triggers}",
                    ],
                )
                boot_brief = (
                    f"WAKE TRIGGER:\n{wake_note}\n\n"
                    f"=== silt status ===\n{status_out}\n\n"
                    f"=== silt x compact snapshot ===\n{brief_x}\n\n"
                    f"=== {archive_summary} ===\n\n"
                    f"{v24_hint}"
                )
        else:
            _, archive_out = exec_silt(args.silt_bin, args.server, args.token, "archive list --format tsv")
            archive_summary = _compact_archive_summary(archive_out)
            _, map_out = exec_silt(args.silt_bin, args.server, args.token, "map regions --format tsv")
            _, inbox_out = exec_silt(args.silt_bin, args.server, args.token, "courier inbox --unread")
            boot_brief = (
                f"WAKE TRIGGER:\n{wake_note}\n\n"
                f"=== silt status ===\n{status_out}\n\n"
                f"=== silt map regions --format tsv ===\n{map_out}\n\n"
                f"=== silt courier inbox --unread ===\n{inbox_out}\n\n"
                f"=== {archive_summary} ===\n"
            )

    persona_block = f"\nRULER TEMPERAMENT:\n{args.persona}\n" if args.persona else ""
    steward_hint = (
        "\nSTEWARD V2.4 ORDERS (Frontier Claims, Rivers, Credit, Closed Physical Economy, Living Earth, Guilds, Physical Tech & Levies):\n"
        "Inspect `@bio[own]`, `@work[own]`, `@goods[own]`, `@convoy[own]`, `@clearing`, `@land[own]`, `@river[own]`, `@credit[own]`, `@scout`, `@contact`, `@tech`, `@grid`, `@ideol[own]`, and `@levy` each wake-up (query `@seam`, `@pioneer`, `@house[own]`, and `@futures` as needed). "
        "Wilderness, frontier & borders: send scouts with `! scout(eN, center|se|x,y)` to find seams and make First Contact, `! claim_seam(seam_id)` on central seams, `! prospect(eN)` on depleted seams, `! build_corridor(e_own, e_discovered)` for roads/bridges, `! claim_land(x, y, radius?, \"Name\")` to stake territory, `! renounce_claim(claim_id)` to yield a costly border dispute, `! found_city`/`! found_fob(x, y, \"Name\", from?)` when crowded or near rich seams/bridges, and `! land_rights(eN, commons|freehold|guild_charter|crown_lease)` for tenure. "
        "Closed economy, credit, minting & futures (zero thin-air goods): "
        "`! mint_coin(region, salvage_alloy|copper_wire|copper_ore|iron_ingot, amt)`, `! extend_credit(eA, limit, rate)`, `! call_loan(eA)`, `! settle_clearing(eA)`, "
        "`! ship_good(from_eN, to_eM, commodity, qty)`, `! tariff_good(commodity, rate)`, `! embargo(eActor, commodity|all)`, `! export_floor(eN, commodity, min_stock)`, `! future(buy|sell, region, commodity, qty, 36)`, and economic `p:`/`fsm:` triggers (`coal`, `iron`, `copper`, `oil`, `grain`, `tools`, `fx`, `clearing_net`, `disputes`, `effluent`, `strikes` -> `prospect`, `mint_coin`, `export_floor`, `settle_clearing`, `raise_levy`). "
        "Grounded orders: `! plant_reeds(eN)`, `! healers(eN)`, `! quarantine(eN)`, `! festival(eN)`, "
        "`@r[id=eN] ! repair(2)`, `! settle(eN)`, `! found_guild(code, Name, eN, wit|dexterity|strength|attunement|presence)`, "
        "`! prototype(eN, preset_or_coupler_chain)` (presets: `freight_cart|watermill|hydro_dynamo|steam_piston|steam_dynamo|combustion_engine|electric_motor|blast_furnace`, or custom 2–4 coupler alloy/compound chains like `heat_vessel:coal:salvage_alloy, pressure_to_torque:steam:salvage_alloy, pipe_conduit:copper` or `current_to_torque:copper, edge_tool:iron`), "
        "`! adopt_blueprint(bp_id, eN)`, `! license_blueprint(bp_id, to_actor, price)`, and when diplomacy fails `! raise_levy(eN, count, target_eM)` / `! demobilize(id)`.\n"
        if use_siltlang and not is_exile
        else ""
    )
    syntax_hint = (
        "\nSILTLANG SYNTAX REMINDERS:\n"
        "- Avoid `;` inside `ag:` text values (`;` separates statements).\n"
        "- Always use square brackets for filters: `@fsm[name=steward]{...}` (NOT `@fsm{name=steward}{...}`).\n"
        if use_siltlang
        else ""
    )
    system_prompt = primer + steward_hint + syntax_hint + persona_block

    if args.dry_run:
        print("=== DRY-RUN CONTEXT BRIEF ===")
        print(boot_brief)
        return metrics

    if getattr(args, "backend", "openai") == "codex":
        return _run_codex_wakeup_turn(args, system_prompt, boot_brief, is_exile, metrics)

    messages: list[dict] = [
        {"role": "system", "content": system_prompt},
        {"role": "user", "content": boot_brief},
    ]

    t0 = time.monotonic()
    consecutive_failures = 0
    last_failed_cmd = ""
    aborted_on_errors = False

    last_reasoning_text = ""
    for step in range(1, args.max_steps + 1):
        think_state = "exiled" if is_exile else "thinking"
        think_detail = "planning comeback from exile" if is_exile else "deliberating"
        post_activity(args.server, args.token, think_state, think_detail, step, args.max_steps, args.model)

        def _on_delta(live_txt: str, tps: float, _step: int = step) -> None:
            nonlocal last_reasoning_text
            last_reasoning_text = live_txt
            post_activity(
                args.server,
                args.token,
                think_state,
                f"streaming step {_step}/{args.max_steps}",
                _step,
                args.max_steps,
                args.model,
                reasoning=live_txt,
                tokens_per_sec=tps,
            )

        try:
            resp = chat_completion(
                args.api_base,
                args.api_key,
                args.model,
                messages,
                args.temperature,
                tools=tools,
                on_stream_delta=_on_delta,
            )
        except Exception as exc:
            post_activity(
                args.server,
                args.token,
                "error",
                f"LLM error: {str(exc)[:80]}",
                step,
                args.max_steps,
                args.model,
                error_count=1,
            )
            raise

        metrics["llm_rounds"] += 1
        usage = resp.get("usage") or {}
        metrics["prompt_tokens"] += int(usage.get("prompt_tokens") or 0)
        metrics["completion_tokens"] += int(usage.get("completion_tokens") or 0)
        metrics["total_tokens"] = metrics["prompt_tokens"] + metrics["completion_tokens"]

        choice = resp["choices"][0]["message"]
        messages.append(choice)
        tool_calls = choice.get("tool_calls") or []
        if not tool_calls:
            content = (choice.get("content") or "").strip()
            print(f"[step {step}] assistant reply (no tool call): {content[:240]}")
            break

        finished = False
        for tc in tool_calls:
            fn = tc["function"]["name"]
            raw_args = tc["function"].get("arguments", "{}")
            try:
                parsed = json.loads(raw_args) if isinstance(raw_args, str) else raw_args
            except json.JSONDecodeError:
                parsed = {}

            if fn == "done":
                print(f"[step {step}] done: {parsed.get('summary', '')}")
                finished = True
                metrics["finished"] = True
                messages.append(
                    {"role": "tool", "tool_call_id": tc["id"], "content": "ok"}
                )
            elif fn == "run_silt_x":
                program = str(parsed.get("program", "")).strip()
                metrics["cli_calls"] += 1
                metrics["silt_x_calls"] += 1
                post_activity(
                    args.server,
                    args.token,
                    "tool",
                    f"silt x {program[:95]}",
                    step,
                    args.max_steps,
                    args.model,
                    reasoning=last_reasoning_text or None,
                    command=f"silt x {program}",
                )
                rc, output = exec_silt_argv(args.silt_bin, args.server, args.token, ["x", program])
                cmd_sig = f"x:{program}"
                failed = rc != 0 or "syntax_error:" in output or ">> [ERR]" in output
                tool_content = f"exit_code={rc}\n{output}"
                if failed:
                    metrics["syntax_errors"] += 1
                    consecutive_failures += 1
                    repeated = cmd_sig == last_failed_cmd
                    last_failed_cmd = cmd_sig
                    if repeated or consecutive_failures >= 2:
                        tool_content += (
                            "\n[CIRCUIT BREAKER HINT] Do not repeat this failing command; "
                            "inspect syntax or call done."
                        )
                else:
                    consecutive_failures = 0
                    last_failed_cmd = ""
                metrics["valid_actions"] += _count_valid_actions_in_silt_x(output)
                preview = output.replace("\n", " | ")[:180]
                post_activity(
                    args.server,
                    args.token,
                    "tool",
                    f"silt x ({'ERR' if failed else 'OK'})",
                    step,
                    args.max_steps,
                    args.model,
                    reasoning=last_reasoning_text or None,
                    command=f"silt x {program}",
                    result_preview=f"[{'ERR' if failed else 'OK'}] {preview}",
                )
                print(f"[step {step}] silt x {program[:90]} -> rc={rc} :: {preview}")
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": tool_content,
                    }
                )
                if consecutive_failures >= 3:
                    post_activity(
                        args.server,
                        args.token,
                        "error",
                        "aborted turn after 3 consecutive command errors",
                        step,
                        args.max_steps,
                        args.model,
                        error_count=consecutive_failures,
                    )
                    print(
                        f"[step {step}] circuit breaker tripped after {consecutive_failures} "
                        "consecutive command errors; aborting turn."
                    )
                    aborted_on_errors = True
                    metrics["aborted_errors"] = True
                    break
            elif fn == "run_silt":
                cli_args = str(parsed.get("args", "")).strip()
                if cli_args.startswith("silt "):
                    cli_args = cli_args[5:].strip()
                metrics["cli_calls"] += 1
                post_activity(
                    args.server,
                    args.token,
                    "tool",
                    f"silt {cli_args[:95]}",
                    step,
                    args.max_steps,
                    args.model,
                    reasoning=last_reasoning_text or None,
                    command=f"silt {cli_args}",
                )
                rc, output = exec_silt(args.silt_bin, args.server, args.token, cli_args)
                cmd_sig = f"cli:{cli_args}"
                failed = rc != 0 or "syntax_error:" in output or ">> [ERR]" in output
                tool_content = f"exit_code={rc}\n{output}"
                if failed:
                    metrics["syntax_errors"] += 1
                    consecutive_failures += 1
                    repeated = cmd_sig == last_failed_cmd
                    last_failed_cmd = cmd_sig
                    if repeated or consecutive_failures >= 2:
                        tool_content += (
                            "\n[CIRCUIT BREAKER HINT] Do not repeat this failing command; "
                            "inspect syntax or call done."
                        )
                else:
                    consecutive_failures = 0
                    last_failed_cmd = ""
                    if _is_mutating_silt_cmd(cli_args):
                        metrics["valid_actions"] += 1
                preview = output.replace("\n", " | ")[:180]
                post_activity(
                    args.server,
                    args.token,
                    "tool",
                    f"silt ({'ERR' if failed else 'OK'})",
                    step,
                    args.max_steps,
                    args.model,
                    reasoning=last_reasoning_text or None,
                    command=f"silt {cli_args}",
                    result_preview=f"[{'ERR' if failed else 'OK'}] {preview}",
                )
                print(f"[step {step}] silt {cli_args} -> rc={rc} :: {preview}")
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": tool_content,
                    }
                )
                if consecutive_failures >= 3:
                    post_activity(
                        args.server,
                        args.token,
                        "error",
                        "aborted turn after 3 consecutive command errors",
                        step,
                        args.max_steps,
                        args.model,
                        error_count=consecutive_failures,
                    )
                    print(
                        f"[step {step}] circuit breaker tripped after {consecutive_failures} "
                        "consecutive command errors; aborting turn."
                    )
                    aborted_on_errors = True
                    metrics["aborted_errors"] = True
                    break
            else:
                metrics["syntax_errors"] += 1
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": f"unknown tool '{fn}'",
                    }
                )

        if finished or aborted_on_errors:
            break

    metrics["wall_seconds"] = round(time.monotonic() - t0, 2)
    if not aborted_on_errors:
        post_activity(
            args.server,
            args.token,
            "sleeping",
            "awaiting next wake ticket",
            None,
            None,
            args.model,
            error_count=0,
            reasoning=last_reasoning_text or None,
        )
    return metrics


def _run_codex_wakeup_turn(
    args: argparse.Namespace,
    system_prompt: str,
    boot_brief: str,
    is_exile: bool,
    metrics: dict,
) -> dict:
    """Drive a Silt & Seal wake-up turn via a persistent Codex CLI thread (`codex exec` / `exec resume`)."""
    t0 = time.monotonic()
    workdir = Path(args.codex_workdir).resolve() if args.codex_workdir else Path(tempfile.gettempdir()) / "silt-codex-actor"
    workdir.mkdir(parents=True, exist_ok=True)
    thread_file = workdir / "thread_id"
    turns_file = workdir / "thread_turns"
    thoughts_file = workdir / "recent_thoughts.json"
    existing_thread = thread_file.read_text(encoding="utf-8").strip() if thread_file.exists() else ""
    try:
        thread_turns = int(turns_file.read_text(encoding="utf-8").strip()) if turns_file.exists() else 0
    except ValueError:
        thread_turns = 0

    def _load_recent_thoughts() -> list[str]:
        if not thoughts_file.exists():
            return []
        try:
            data = json.loads(thoughts_file.read_text(encoding="utf-8"))
            if isinstance(data, list):
                return [str(x).strip() for x in data if str(x).strip()]
        except Exception:
            pass
        return []

    def _save_recent_thought(text: str) -> None:
        cleaned = " ".join(text.split()).strip()[:280]
        if not cleaned:
            return
        hist = _load_recent_thoughts()
        if not hist or hist[-1] != cleaned:
            hist.append(cleaned)
        try:
            thoughts_file.write_text(json.dumps(hist[-6:], ensure_ascii=False), encoding="utf-8")
        except OSError:
            pass

    CODEX_THREAD_MAX_TURNS = 12
    rotated_thread = False
    if existing_thread and thread_turns >= CODEX_THREAD_MAX_TURNS:
        print(
            f"[codex] rotating thread {existing_thread} after {thread_turns} turns "
            "to seed fresh strategic context"
        )
        rotated_thread = True
        existing_thread = ""
        thread_turns = 0
        try:
            thread_file.unlink(missing_ok=True)
        except OSError:
            pass

    silt_dir = str(Path(args.silt_bin).resolve().parent) if os.path.sep in args.silt_bin else ""
    env = os.environ.copy()
    env["SILT_SERVER"] = args.server
    env["SILT_TOKEN"] = args.token
    env["SILT_FORMAT"] = "yaml"
    if silt_dir:
        env["PATH"] = f"{silt_dir}:{env.get('PATH', '')}"
    if args.codex_home:
        env["CODEX_HOME"] = str(Path(args.codex_home).resolve())

    codex_rules = (
        "\nEXECUTION RULES FOR THIS TURN:\n"
        "- You are interacting with the live Silt & Seal server exclusively via the `silt` CLI binary already on your PATH (`SILT_SERVER` and `SILT_TOKEN` are already set in your environment).\n"
        "- Run `silt x \"<batched SiltLang statements>\"` and/or `silt courier send ...` / `silt archive write ...` / `silt thought \"...\"`.\n"
        "- Do NOT inspect, list, or edit local files on disk; ONLY run `silt` commands.\n"
        "- Run 1–2 targeted queries if needed, then 1 batched decree/policy program + diplomacy/thought, update your Royal Agenda (`ag:`), and reply with a concise 1-sentence summary of what you enacted.\n"
    )

    thought_cmd_re = re.compile(
        r"(?:^|[\s;&|'\"(])(?:\S*/)?silt(?:\s+(?:--\S+(?:=\S+|\s+\S+)?))*\s+thought\b"
    )

    def invoke_codex(resume_id: str | None) -> tuple[int, str, str, str, bool, str]:
        if resume_id:
            cmd = [
                args.codex_bin,
                "exec",
                "resume",
                resume_id,
                "-m",
                args.model,
                "-c",
                f'model_reasoning_effort="{args.codex_reasoning}"',
                "--dangerously-bypass-approvals-and-sandbox",
                "--skip-git-repo-check",
                "--json",
                "-",
            ]
            if is_exile:
                resume_hdr = (
                    "NEW SILT & SEAL WAKE-UP TURN (you are operating from EXILE with 0 regions; "
                    "plan your comeback via `silt x` / `silt` commands only, log a brief `silt thought`, then summarize in 1 sentence):\n\n"
                )
            else:
                resume_hdr = (
                    "NEW SILT & SEAL WAKE-UP TURN (you are continuing your reign as this sovereign; "
                    "run `silt x` / `silt` commands only, log a brief `silt thought`, then summarize in 1 sentence):\n\n"
                )
            prompt = resume_hdr + boot_brief
        else:
            cmd = [
                args.codex_bin,
                "exec",
                "-m",
                args.model,
                "-c",
                f'model_reasoning_effort="{args.codex_reasoning}"',
                "--dangerously-bypass-approvals-and-sandbox",
                "--skip-git-repo-check",
                "--json",
                "-C",
                str(workdir),
                "-",
            ]
            rotation_prefix = ""
            if rotated_thread:
                recent_th = _load_recent_thoughts()[-3:]
                th_block = ""
                if recent_th:
                    th_lines = "\n".join(f"- {t}" for t in recent_th)
                    th_block = f"\nRecent ruler thoughts (last {len(recent_th)}):\n{th_lines}\n"
                rotation_prefix = (
                    "CONTINUING REIGN (fresh context window — review your Royal Agenda & brief)"
                    f"{th_block}\n"
                )
            prompt = f"{rotation_prefix}{system_prompt}\n{codex_rules}\n\n{boot_brief}"

        think_state = "exiled" if is_exile else "thinking"
        post_activity(args.server, args.token, think_state, f"codex ({args.model}) deliberating", 1, args.max_steps, args.model)

        proc = subprocess.Popen(
            cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            cwd=str(workdir),
            env=env,
        )
        assert proc.stdin is not None and proc.stdout is not None and proc.stderr is not None
        try:
            proc.stdin.write(prompt)
            proc.stdin.close()
        except Exception:
            pass

        found_thread = resume_id or ""
        last_msg = ""
        logged_thought = False
        captured_thought = ""
        step_num = 0
        deadline = time.monotonic() + float(getattr(args, "codex_timeout", 240))

        for raw_line in proc.stdout:
            if time.monotonic() > deadline:
                proc.kill()
                raise TimeoutError(f"codex exec timed out after {getattr(args, 'codex_timeout', 240)}s")
            line = raw_line.strip()
            if not line:
                continue
            try:
                ev = json.loads(line)
            except json.JSONDecodeError:
                continue
            etype = ev.get("type", "")
            if etype == "thread.started" and ev.get("thread_id"):
                found_thread = str(ev["thread_id"])
            elif etype in ("item.started", "item.completed"):
                item = ev.get("item") or {}
                itype = item.get("type", "")
                if itype == "command_execution":
                    cmd_str = str(item.get("command") or "")
                    if etype == "item.started":
                        step_num += 1
                        metrics["cli_calls"] += 1
                        post_activity(
                            args.server,
                            args.token,
                            "tool",
                            cmd_str[:110],
                            step_num,
                            args.max_steps,
                            args.model,
                            command=cmd_str,
                        )
                    else:
                        if item.get("exit_code") in (0, None) and thought_cmd_re.search(cmd_str):
                            logged_thought = True
                            m_th = re.search(r"\bthought\s+([\"'])(.+?)\1", cmd_str, flags=re.DOTALL)
                            if m_th:
                                captured_thought = m_th.group(2).strip()
                        agg = str(item.get("aggregated_output") or "")
                        metrics["valid_actions"] += _count_valid_actions_in_silt_x(agg)
                        preview = agg.replace("\n", " | ")[:160]
                        post_activity(
                            args.server,
                            args.token,
                            "tool",
                            cmd_str[:90],
                            step_num,
                            args.max_steps,
                            args.model,
                            command=cmd_str,
                            result_preview=f"[rc={item.get('exit_code')}] {preview}",
                        )
                        print(f"[codex step {step_num}] {cmd_str[:90]} -> rc={item.get('exit_code')} :: {preview}")
                elif itype == "reasoning":
                    r_text = str(item.get("text") or "").strip()
                    if r_text:
                        post_activity(
                            args.server,
                            args.token,
                            think_state,
                            "codex reasoning",
                            max(1, step_num),
                            args.max_steps,
                            args.model,
                            reasoning=r_text,
                        )
                elif itype == "agent_message" and etype == "item.completed":
                    text = str(item.get("text") or "").strip()
                    if text:
                        last_msg = text
                        post_activity(
                            args.server,
                            args.token,
                            think_state,
                            "codex concluding turn",
                            max(1, step_num),
                            args.max_steps,
                            args.model,
                            reasoning=text,
                        )
            elif etype == "turn.completed":
                usage = ev.get("usage") or {}
                metrics["prompt_tokens"] += int(usage.get("input_tokens") or 0)
                metrics["completion_tokens"] += int(usage.get("output_tokens") or 0)
                metrics["total_tokens"] = metrics["prompt_tokens"] + metrics["completion_tokens"]
                metrics["llm_rounds"] += 1

        stderr_txt = proc.stderr.read().strip()
        rc = proc.wait(timeout=30)
        return rc, found_thread, last_msg or stderr_txt[:240], last_msg, logged_thought, captured_thought

    try:
        started_fresh = not bool(existing_thread)
        rc, tid, summary, agent_msg, logged_thought, captured_thought = invoke_codex(existing_thread or None)
        if rc != 0 and existing_thread:
            print(f"[codex] resume {existing_thread} failed (rc={rc}: {summary[:120]}); starting fresh thread...")
            started_fresh = True
            rotated_thread = True
            rc, tid, summary, agent_msg, logged_thought, captured_thought = invoke_codex(None)
        if tid:
            thread_file.write_text(tid + "\n", encoding="utf-8")
        if rc != 0:
            post_activity(args.server, args.token, "error", f"codex rc={rc}: {summary[:80]}", None, None, args.model, error_count=1)
            raise RuntimeError(f"codex exec exited rc={rc}: {summary[:200]}")
        new_turns = 1 if started_fresh else (thread_turns + 1)
        turns_file.write_text(f"{new_turns}\n", encoding="utf-8")
        if captured_thought:
            _save_recent_thought(captured_thought)
        elif agent_msg:
            _save_recent_thought(" ".join(agent_msg.split()).lstrip("-•* ").strip())
        if not logged_thought:
            fallback_thought = " ".join(agent_msg.split()).lstrip("-•* ").strip()
            if fallback_thought:
                try:
                    subprocess.run(
                        [
                            args.silt_bin,
                            "--server",
                            args.server,
                            "--token",
                            args.token,
                            "thought",
                            fallback_thought[:420],
                        ],
                        capture_output=True,
                        text=True,
                        timeout=15,
                        env=env,
                    )
                except Exception:
                    pass
        print(f"[codex done] thread={tid or '?'} actions={metrics['valid_actions']} summary={summary[:180]}")
        metrics["finished"] = True
    finally:
        metrics["wall_seconds"] = round(time.monotonic() - t0, 2)

    post_activity(
        args.server,
        args.token,
        "sleeping",
        "awaiting next wake ticket",
        None,
        None,
        args.model,
        error_count=0,
    )
    return metrics


def main() -> int:
    ap = argparse.ArgumentParser(description="Silt & Seal reference local-LLM BYOA agent runner")
    ap.add_argument("--server", default=os.environ.get("SILT_SERVER", "http://127.0.0.1:7840"))
    ap.add_argument("--token", default=os.environ.get("SILT_TOKEN", ""), help="Actor bearer token")
    ap.add_argument("--silt-bin", default=os.environ.get("SILT_BIN", "silt"))
    ap.add_argument(
        "--api-base",
        default=os.environ.get("OPENAI_BASE_URL", "http://192.168.1.104:11434/v1"),
        help="OpenAI-compatible LLM endpoint (default: Chungus2 Ollama)",
    )
    ap.add_argument("--api-key", default=os.environ.get("OPENAI_API_KEY", ""))
    ap.add_argument("--model", default=os.environ.get("SILT_MODEL", "qwen3.8:27b-orcarouter"))
    ap.add_argument("--persona", default="", help="Optional 1-2 sentence ruler temperament")
    ap.add_argument("--temperature", type=float, default=0.45)
    ap.add_argument("--max-steps", type=int, default=8)
    ap.add_argument("--wait-timeout", type=int, default=30)
    ap.add_argument("--once", action="store_true", help="Run a single wake-up immediately and exit")
    ap.add_argument("--dry-run", action="store_true", help="Print wake-up brief without calling LLM")
    ap.add_argument(
        "--siltlang",
        action="store_true",
        help="Use SiltLang micro-language mode (PRIMER_SILTLANG.md + run_silt_x batch tool)",
    )
    ap.add_argument(
        "--backend",
        choices=("openai", "codex"),
        default=os.environ.get("SILT_BACKEND", "openai"),
        help="LLM driver backend: 'openai' (/v1/chat/completions) or 'codex' (persistent Codex CLI thread)",
    )
    ap.add_argument("--codex-bin", default=os.environ.get("CODEX_BIN", "codex"))
    ap.add_argument("--codex-home", default=os.environ.get("SILT_CODEX_HOME", ""))
    ap.add_argument("--codex-workdir", default=os.environ.get("SILT_CODEX_WORKDIR", ""))
    ap.add_argument("--codex-reasoning", default=os.environ.get("SILT_CODEX_REASONING", "medium"))
    ap.add_argument("--codex-timeout", type=int, default=240)
    args = ap.parse_args()

    if not args.token:
        print("error: --token (or SILT_TOKEN) is required", file=sys.stderr)
        return 2

    primer_path = PRIMER_SILTLANG_PATH if args.siltlang else PRIMER_PATH
    primer = primer_path.read_text(encoding="utf-8")

    if args.once:
        run_wakeup_turn(args, primer, "manual --once wake-up")
        return 0

    backend_desc = f"codex ({args.codex_bin})" if args.backend == "codex" else args.api_base
    print(f"local-agent watching {args.server} with model={args.model} via {backend_desc}")
    post_activity(
        args.server,
        args.token,
        "sleeping",
        "watching the basins",
        None,
        None,
        args.model,
        error_count=0,
    )
    backoff = 5
    while True:
        rc, out = exec_silt(
            args.silt_bin, args.server, args.token, f"wait --timeout {args.wait_timeout}"
        )
        if rc != 0:
            print(f"wait returned rc={rc}: {out}; sleeping {backoff}s", file=sys.stderr)
            post_activity(
                args.server,
                args.token,
                "backoff",
                f"wait failed (rc={rc}), retrying in {backoff}s",
                None,
                None,
                args.model,
            )
            time.sleep(backoff)
            backoff = min(60, backoff * 2)
            continue
        if out.strip() in ("", "null", "~"):
            post_activity(
                args.server,
                args.token,
                "sleeping",
                "watching the basins",
                None,
                None,
                args.model,
            )
            continue
        print(f"WakeTicket received:\n{out}")
        try:
            result = run_wakeup_turn(args, primer, out)
            backoff = 5
            if result.get("retired"):
                return 0
        except urllib.error.URLError as exc:
            print(f"LLM endpoint error: {exc}; retrying in {backoff}s", file=sys.stderr)
            post_activity(
                args.server,
                args.token,
                "backoff",
                f"retrying in {backoff}s: {str(exc)[:70]}",
                None,
                None,
                args.model,
            )
            time.sleep(backoff)
            backoff = min(60, backoff * 2)
        except Exception as exc:
            print(f"wake-up turn error: {exc}; retrying in {backoff}s", file=sys.stderr)
            post_activity(
                args.server,
                args.token,
                "backoff",
                f"retrying in {backoff}s: {str(exc)[:70]}",
                None,
                None,
                args.model,
            )
            time.sleep(backoff)
            backoff = min(60, backoff * 2)


if __name__ == "__main__":
    raise SystemExit(main())
