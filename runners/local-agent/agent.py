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


def exec_silt(silt_bin: str, server: str, token: str, arg_str: str) -> tuple[int, str]:
    argv = [silt_bin]
    argv.extend(shlex.split(arg_str))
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


def post_activity(
    server: str,
    token: str,
    state: str,
    detail: str = "",
    step: int | None = None,
    max_steps: int | None = None,
    model: str | None = None,
) -> None:
    try:
        url = f"{server.rstrip('/')}/v1/actor/activity"
        body = {
            "state": state,
            "detail": detail[:120],
            "step": step,
            "max_steps": max_steps,
            "model": model,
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
) -> dict:
    url = f"{api_base.rstrip('/')}/chat/completions"
    payload = {
        "model": model,
        "messages": messages,
        "tools": TOOLS,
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


def run_wakeup_turn(args: argparse.Namespace, primer: str, wake_note: str) -> None:
    _, status_out = exec_silt(args.silt_bin, args.server, args.token, "status")
    _, map_out = exec_silt(args.silt_bin, args.server, args.token, "map regions --format tsv")
    _, inbox_out = exec_silt(args.silt_bin, args.server, args.token, "courier inbox --unread")
    _, archive_out = exec_silt(args.silt_bin, args.server, args.token, "archive list --format tsv")

    persona_block = f"\nRULER TEMPERAMENT:\n{args.persona}\n" if args.persona else ""
    system_prompt = primer + persona_block

    boot_brief = (
        f"WAKE TRIGGER:\n{wake_note}\n\n"
        f"=== silt status ===\n{status_out}\n\n"
        f"=== silt map regions --format tsv ===\n{map_out}\n\n"
        f"=== silt courier inbox --unread ===\n{inbox_out}\n\n"
        f"=== silt archive list ===\n{archive_out}\n"
    )
    if args.dry_run:
        print("=== DRY-RUN CONTEXT BRIEF ===")
        print(boot_brief)
        return

    messages: list[dict] = [
        {"role": "system", "content": system_prompt},
        {"role": "user", "content": boot_brief},
    ]

    for step in range(1, args.max_steps + 1):
        post_activity(args.server, args.token, "thinking", "deliberating", step, args.max_steps, args.model)
        resp = chat_completion(args.api_base, args.api_key, args.model, messages, args.temperature)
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
                messages.append(
                    {"role": "tool", "tool_call_id": tc["id"], "content": "ok"}
                )
            elif fn == "run_silt":
                cli_args = str(parsed.get("args", "")).strip()
                if cli_args.startswith("silt "):
                    cli_args = cli_args[5:].strip()
                post_activity(args.server, args.token, "tool", f"silt {cli_args}", step, args.max_steps, args.model)
                rc, output = exec_silt(args.silt_bin, args.server, args.token, cli_args)
                preview = output.replace("\n", " | ")[:180]
                print(f"[step {step}] silt {cli_args} -> rc={rc} :: {preview}")
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": f"exit_code={rc}\n{output}",
                    }
                )
            else:
                messages.append(
                    {
                        "role": "tool",
                        "tool_call_id": tc["id"],
                        "content": f"unknown tool '{fn}'",
                    }
                )

        if finished:
            break
    post_activity(args.server, args.token, "sleeping", "awaiting next wake ticket", None, None, args.model)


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
    args = ap.parse_args()

    if not args.token:
        print("error: --token (or SILT_TOKEN) is required", file=sys.stderr)
        return 2

    primer = PRIMER_PATH.read_text(encoding="utf-8")

    if args.once:
        run_wakeup_turn(args, primer, "manual --once wake-up")
        return 0

    print(f"local-agent watching {args.server} with model={args.model} via {args.api_base}")
    while True:
        rc, out = exec_silt(
            args.silt_bin, args.server, args.token, f"wait --timeout {args.wait_timeout}"
        )
        if rc != 0:
            print(f"wait returned rc={rc}: {out}; sleeping 5s", file=sys.stderr)
            time.sleep(5)
            continue
        if out.strip() in ("", "null", "~"):
            continue
        print(f"WakeTicket received:\n{out}")
        try:
            run_wakeup_turn(args, primer, out)
        except urllib.error.URLError as exc:
            print(f"LLM endpoint error: {exc}", file=sys.stderr)
            time.sleep(5)
        except Exception as exc:
            print(f"wake-up turn error: {exc}", file=sys.stderr)
            time.sleep(2)


if __name__ == "__main__":
    raise SystemExit(main())
