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
import shlex
import subprocess
import sys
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
) -> None:
    try:
        url = f"{server.rstrip('/')}/v1/actor/activity"
        body = {
            "state": state,
            "detail": detail[:120],
            "step": step,
            "max_steps": max_steps,
            "model": model,
            "error_count": error_count,
        }
        req = urllib.request.Request(
            url,
            data=json.dumps(body).encode("utf-8"),
            headers={
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/json",
            },
            method="POST",
        )
        urllib.request.urlopen(req, timeout=3).read()
    except Exception:
        pass


def chat_completion(
    api_base: str,
    api_key: str,
    model: str,
    messages: list[dict],
    temperature: float,
    tools: list[dict] | None = None,
) -> dict:
    url = f"{api_base.rstrip('/')}/chat/completions"
    payload = {
        "model": model,
        "messages": messages,
        "tools": tools if tools is not None else TOOLS,
        "tool_choice": "auto",
        "temperature": temperature,
    }
    data = json.dumps(payload).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(url, data=data, headers=headers, method="POST")
    with urllib.request.urlopen(req, timeout=180) as resp:
        return json.loads(resp.read().decode("utf-8"))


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
                ["x", "@r[!own]{id,name,ctrl}; @k[unread]{id,from,seal,subj}"],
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
        _, archive_out = exec_silt(args.silt_bin, args.server, args.token, "archive list --format tsv")
        if use_siltlang:
            _, brief_x = exec_silt_argv(
                args.silt_bin,
                args.server,
                args.token,
                [
                    "x",
                    "@r[own]{id,name,food_d,unr,sym,ep}; @bio[own]{id,name,crops,reeds,mycelia,pathogens,pop,sick,mood}; @r[!own]{id,name,ctrl,ep}; @k[unread]{id,from,seal,subj}; @d[own]{id,charter,roads,buildings,building}; @fsm{name,init,triggers}",
                ],
            )
            boot_brief = (
                f"WAKE TRIGGER:\n{wake_note}\n\n"
                f"=== silt status ===\n{status_out}\n\n"
                f"=== silt x snapshot ===\n{brief_x}\n\n"
                f"=== silt archive list ===\n{archive_out}\n"
            )
        else:
            _, map_out = exec_silt(args.silt_bin, args.server, args.token, "map regions --format tsv")
            _, inbox_out = exec_silt(args.silt_bin, args.server, args.token, "courier inbox --unread")
            boot_brief = (
                f"WAKE TRIGGER:\n{wake_note}\n\n"
                f"=== silt status ===\n{status_out}\n\n"
                f"=== silt map regions --format tsv ===\n{map_out}\n\n"
                f"=== silt courier inbox --unread ===\n{inbox_out}\n\n"
                f"=== silt archive list ===\n{archive_out}\n"
            )

    persona_block = f"\nRULER TEMPERAMENT:\n{args.persona}\n" if args.persona else ""
    steward_hint = (
        "\nSTEWARD CIVIC ORDERS (Living Valley & Biosphere):\n"
        "Inspect `@bio[own]` each wake-up (crops, reeds, mycelia, pathogens, pop, sick, mood). "
        "Grounded civic orders: `! plant_reeds(eN)` (filter canal salt/pathogens), "
        "`! healers(eN)` (treat sick during outbreaks), `! quarantine(eN)` (contain contagion), "
        "`! festival(eN)` (lift citizen mood in prosperous towns), "
        "`@r[id=eN] ! repair(2)` (repair pre-collapse sluice/aquifer integrity on `sym:sluice_groan` instead of building duplicate sluices), "
        "`! settle(eN)` (peacefully charter & incorporate an adjacent unclaimed frontier town for 100 coin).\n"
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

    messages: list[dict] = [
        {"role": "system", "content": system_prompt},
        {"role": "user", "content": boot_brief},
    ]

    t0 = time.monotonic()
    consecutive_failures = 0
    last_failed_cmd = ""
    aborted_on_errors = False

    for step in range(1, args.max_steps + 1):
        think_state = "exiled" if is_exile else "thinking"
        think_detail = "planning comeback from exile" if is_exile else "deliberating"
        post_activity(args.server, args.token, think_state, think_detail, step, args.max_steps, args.model)
        try:
            resp = chat_completion(
                args.api_base, args.api_key, args.model, messages, args.temperature, tools=tools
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
                post_activity(args.server, args.token, "tool", f"silt x {program}", step, args.max_steps, args.model)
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
                post_activity(args.server, args.token, "tool", f"silt {cli_args}", step, args.max_steps, args.model)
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
    args = ap.parse_args()

    if not args.token:
        print("error: --token (or SILT_TOKEN) is required", file=sys.stderr)
        return 2

    primer_path = PRIMER_SILTLANG_PATH if args.siltlang else PRIMER_PATH
    primer = primer_path.read_text(encoding="utf-8")

    if args.once:
        run_wakeup_turn(args, primer, "manual --once wake-up")
        return 0

    print(f"local-agent watching {args.server} with model={args.model} via {args.api_base}")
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
