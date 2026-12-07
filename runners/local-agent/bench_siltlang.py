#!/usr/bin/env python3
"""
Controlled A/B benchmark harness: Verbose `silt` CLI vs. `SiltLang` (`--siltlang`).

Zero external dependencies (Python 3 stdlib only).
Drives a paused `silt-server` (either an already-running server via `--server`, or
identical cloned ephemeral servers per arm via `--silt-server-bin`) across one or more
OpenAI-compatible Ollama models (e.g. `qwen3.8:27b-orcarouter`, `qwen4:35b-a3b-unsloth`)
and reports prompt/completion tokens, LLM round-trips, CLI calls, syntax errors, and
valid strategic actions taken.

Examples:
  # Against an already-running paused silt-server:
  python3 runners/local-agent/bench_siltlang.py \
      --server http://127.0.0.1:7840 \
      --tokens-file ./runs/world1.tokens.json \
      --models qwen3.8:27b-orcarouter,qwen4:35b-a3b-unsloth

  # Spawning identical deterministic cloned paused worlds per arm:
  python3 runners/local-agent/bench_siltlang.py \
      --silt-server-bin ./target/release/silt-server \
      --silt-bin ./target/release/silt \
      --seed 1001 --warmup-steps 20 \
      --models qwen3.8:27b-orcarouter,qwen4:35b-a3b-unsloth \
      --out bench_results.json
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from contextlib import contextmanager
from pathlib import Path
from types import SimpleNamespace

RUNNER_DIR = Path(__file__).resolve().parent
if str(RUNNER_DIR) not in sys.path:
    sys.path.insert(0, str(RUNNER_DIR))

import agent as local_agent  # noqa: E402


def http_json(url: str, token: str, method: str = "GET", body: dict | None = None) -> dict:
    data = json.dumps(body).encode("utf-8") if body is not None else None
    headers = {"Authorization": f"Bearer {token}"}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.loads(resp.read().decode("utf-8"))


def find_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return int(s.getsockname()[1])


def wait_for_health(server: str, timeout_s: float = 15.0) -> None:
    deadline = time.monotonic() + timeout_s
    url = f"{server.rstrip('/')}/health"
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.5) as resp:
                if resp.status == 200:
                    return
        except Exception:
            time.sleep(0.15)
    raise RuntimeError(f"silt-server at {server} did not become healthy within {timeout_s}s")


@contextmanager
def cloned_server_arm(
    server_bin: str,
    seed: int,
    warmup_steps: int,
    actor_index: int,
    label: str,
):
    """Launch an isolated paused silt-server cloned to identical seed & warmup tick."""
    tmp_dir = Path(tempfile.mkdtemp(prefix=f"silt_bench_{label}_"))
    port = find_free_port()
    bind = f"127.0.0.1:{port}"
    server_url = f"http://{bind}"
    world_id = f"bench_{seed}"
    proc = subprocess.Popen(
        [
            server_bin,
            "--bind",
            bind,
            "--world-id",
            world_id,
            "--seed",
            str(seed),
            "--data-dir",
            str(tmp_dir),
            "--paused",
        ],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        wait_for_health(server_url)
        tokens_path = tmp_dir / f"{world_id}.tokens.json"
        for _ in range(50):
            if tokens_path.exists():
                break
            time.sleep(0.1)
        bundle = json.loads(tokens_path.read_text(encoding="utf-8"))
        gm_token = bundle["gm_token"]
        actors = list(bundle["actors"].values())
        actor = actors[actor_index % len(actors)]

        if warmup_steps > 0:
            http_json(
                f"{server_url}/v1/gm/clock",
                gm_token,
                method="POST",
                body={"action": "step", "steps": warmup_steps},
            )

        yield server_url, actor["token"], actor["actor_name"], gm_token
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()
        shutil.rmtree(tmp_dir, ignore_errors=True)


def reset_actor_policies_and_agenda(server: str, token: str) -> None:
    """Best-effort cleanup between arms when reusing an already-running paused server."""
    try:
        pols = http_json(f"{server.rstrip('/')}/v1/actor/policies", token)
        for p in pols.get("policies", []):
            name = p.get("name")
            if name:
                http_json(f"{server.rstrip('/')}/v1/actor/policies/{name}", token, method="DELETE")
    except Exception:
        pass
    try:
        http_json(
            f"{server.rstrip('/')}/v1/actor/agenda",
            token,
            method="POST",
            body={"clear": True},
        )
    except Exception:
        pass


def ensure_paused(server: str, gm_token: str) -> dict:
    st = http_json(f"{server.rstrip('/')}/v1/spectator/state", gm_token)
    if not st.get("paused", False):
        http_json(
            f"{server.rstrip('/')}/v1/gm/clock",
            gm_token,
            method="POST",
            body={"action": "pause"},
        )
        st = http_json(f"{server.rstrip('/')}/v1/spectator/state", gm_token)
    return st


def run_single_arm(
    *,
    server: str,
    token: str,
    silt_bin: str,
    api_base: str,
    api_key: str,
    model: str,
    mode: str,
    max_steps: int,
    temperature: float,
    persona: str,
    wake_note: str,
) -> dict:
    use_siltlang = mode == "siltlang"
    primer_path = local_agent.PRIMER_SILTLANG_PATH if use_siltlang else local_agent.PRIMER_PATH
    primer = primer_path.read_text(encoding="utf-8")

    ns = SimpleNamespace(
        server=server,
        token=token,
        silt_bin=silt_bin,
        api_base=api_base,
        api_key=api_key,
        model=model,
        persona=persona,
        temperature=temperature,
        max_steps=max_steps,
        dry_run=False,
        siltlang=use_siltlang,
    )
    metrics = local_agent.run_wakeup_turn(ns, primer, wake_note)
    calls = max(int(metrics["cli_calls"]), 1)
    errs = int(metrics["syntax_errors"])
    metrics["first_try_pass_rate"] = round(max(0.0, 1.0 - (errs / calls)), 3)
    return metrics


def summarize(records: list[dict]) -> list[dict]:
    groups: dict[tuple[str, str], list[dict]] = {}
    for rec in records:
        groups.setdefault((rec["model"], rec["mode"]), []).append(rec)

    rows = []
    for (model, mode), items in sorted(groups.items()):
        n = len(items)
        avg = lambda k: round(sum(x[k] for x in items) / n, 2)
        rows.append(
            {
                "model": model,
                "mode": mode,
                "trials": n,
                "prompt_tok": avg("prompt_tokens"),
                "comp_tok": avg("completion_tokens"),
                "total_tok": avg("total_tokens"),
                "rounds": avg("llm_rounds"),
                "cli_calls": avg("cli_calls"),
                "syntax_err": avg("syntax_errors"),
                "pass_rate": round(sum(x["first_try_pass_rate"] for x in items) / n, 3),
                "valid_acts": avg("valid_actions"),
                "wall_s": avg("wall_seconds"),
            }
        )
    return rows


def print_summary_table(rows: list[dict]) -> None:
    hdr = (
        f"{'MODEL':<28} {'MODE':<9} {'PROMPT':>8} {'COMP':>7} {'TOTAL':>8} "
        f"{'ROUNDS':>6} {'CALLS':>6} {'ERR':>5} {'PASS%':>6} {'ACTS':>5} {'SEC':>6}"
    )
    print("\n" + "=" * len(hdr))
    print(hdr)
    print("-" * len(hdr))
    by_model: dict[str, dict[str, dict]] = {}
    for r in rows:
        by_model.setdefault(r["model"], {})[r["mode"]] = r
        print(
            f"{r['model']:<28} {r['mode']:<9} {r['prompt_tok']:>8.0f} {r['comp_tok']:>7.0f} "
            f"{r['total_tok']:>8.0f} {r['rounds']:>6.1f} {r['cli_calls']:>6.1f} "
            f"{r['syntax_err']:>5.1f} {r['pass_rate']*100:>5.1f}% {r['valid_acts']:>5.1f} {r['wall_s']:>6.1f}"
        )
    print("-" * len(hdr))
    for model, modes in by_model.items():
        if "verbose" in modes and "siltlang" in modes:
            v = modes["verbose"]
            s = modes["siltlang"]
            tok_delta = (
                ((s["total_tok"] - v["total_tok"]) / v["total_tok"]) * 100.0
                if v["total_tok"] > 0
                else 0.0
            )
            rnd_delta = (
                ((s["rounds"] - v["rounds"]) / v["rounds"]) * 100.0
                if v["rounds"] > 0
                else 0.0
            )
            print(
                f"DELTA [{model}]: tokens {tok_delta:+.1f}% | llm_rounds {rnd_delta:+.1f}% | "
                f"siltlang pass_rate={s['pass_rate']*100:.1f}% | actions {v['valid_acts']:.1f} -> {s['valid_acts']:.1f}"
            )
    print("=" * len(hdr))


def main() -> int:
    ap = argparse.ArgumentParser(
        description="A/B benchmark: Verbose CLI vs SiltLang across Ollama models"
    )
    ap.add_argument("--server", default=os.environ.get("SILT_SERVER", "http://127.0.0.1:7840"))
    ap.add_argument("--token", default=os.environ.get("SILT_TOKEN", ""), help="Actor token (when reusing --server)")
    ap.add_argument("--gm-token", default=os.environ.get("SILT_GM_TOKEN", ""), help="GM token to ensure paused state")
    ap.add_argument("--tokens-file", default="", help="Path to <world>.tokens.json from silt-server")
    ap.add_argument("--actor-index", type=int, default=0, help="Actor index from tokens-file / cloned server")
    ap.add_argument(
        "--silt-server-bin",
        default="",
        help="Optional path to silt-server binary; spawns fresh identical cloned paused servers per arm",
    )
    ap.add_argument("--seed", type=int, default=1001, help="Seed for --silt-server-bin cloned worlds")
    ap.add_argument("--warmup-steps", type=int, default=20, help="GM warmup ticks before cloned turn")
    ap.add_argument("--silt-bin", default=os.environ.get("SILT_BIN", "silt"))
    ap.add_argument(
        "--api-base",
        default=os.environ.get("OPENAI_BASE_URL", "http://192.168.1.104:11434/v1"),
    )
    ap.add_argument("--api-key", default=os.environ.get("OPENAI_API_KEY", ""))
    ap.add_argument(
        "--models",
        default="qwen3.8:27b-orcarouter,qwen4:35b-a3b-unsloth",
        help="Comma-separated list of Ollama / OpenAI-compatible model IDs",
    )
    ap.add_argument(
        "--modes",
        default="verbose,siltlang",
        help="Comma-separated arms to run (verbose,siltlang)",
    )
    ap.add_argument("--trials", type=int, default=1)
    ap.add_argument("--max-steps", type=int, default=8)
    ap.add_argument("--temperature", type=float, default=0.30)
    ap.add_argument(
        "--persona",
        default="Pragmatic steward: audit suspicious governors, install defensive drought/audit policies, run ecological trials, and record a clear agenda.",
    )
    ap.add_argument("--out", default="", help="Optional path to write full JSON benchmark report")
    args = ap.parse_args()

    models = [m.strip() for m in args.models.split(",") if m.strip()]
    modes = [m.strip() for m in args.modes.split(",") if m.strip() in ("verbose", "siltlang")]
    if not models or not modes:
        print("error: specify at least one model and one valid mode (verbose,siltlang)", file=sys.stderr)
        return 2

    token = args.token
    gm_token = args.gm_token
    actor_tokens: list[tuple[str, str]] = []
    if args.tokens_file:
        bundle = json.loads(Path(args.tokens_file).read_text(encoding="utf-8"))
        gm_token = gm_token or bundle.get("gm_token", "")
        for entry in bundle.get("actors", {}).values():
            actor_tokens.append((entry["actor_name"], entry["token"]))
        if not token and actor_tokens:
            _, token = actor_tokens[args.actor_index % len(actor_tokens)]

    if not args.silt_server_bin and not token:
        print(
            "error: pass either --silt-server-bin (cloned worlds) or --token / --tokens-file (running server)",
            file=sys.stderr,
        )
        return 2

    if not args.silt_server_bin and gm_token:
        st = ensure_paused(args.server, gm_token)
        print(f"Verified paused server at {args.server} (tick={st.get('tick')}, seed={st.get('seed')})")

    wake_note = (
        "Periodic seasonal council (benchmark turn): assess your controlled regions, check for "
        "epistemic staleness/symptoms, install at least one standing policy, issue concrete "
        "orders (audit/experiment/spy/caravan as warranted), and record your strategy."
    )

    records: list[dict] = []
    for model in models:
        for trial in range(1, args.trials + 1):
            for mode_idx, mode in enumerate(modes):
                print(f"\n>>> BENCH model={model} mode={mode} trial={trial}/{args.trials}")
                try:
                    if args.silt_server_bin:
                        with cloned_server_arm(
                            args.silt_server_bin,
                            args.seed,
                            args.warmup_steps,
                            args.actor_index,
                            f"{mode}_{trial}",
                        ) as (srv_url, arm_tok, actor_name, _gm):
                            print(f"    cloned world ready: {srv_url} actor={actor_name}")
                            rec = run_single_arm(
                                server=srv_url,
                                token=arm_tok,
                                silt_bin=args.silt_bin,
                                api_base=args.api_base,
                                api_key=args.api_key,
                                model=model,
                                mode=mode,
                                max_steps=args.max_steps,
                                temperature=args.temperature,
                                persona=args.persona,
                                wake_note=wake_note,
                            )
                    else:
                        # Use distinct symmetric actor tokens if available so decree budgets stay fresh
                        if len(actor_tokens) >= len(modes) and not args.token:
                            _, arm_tok = actor_tokens[(args.actor_index + mode_idx) % len(actor_tokens)]
                        else:
                            arm_tok = token
                        reset_actor_policies_and_agenda(args.server, arm_tok)
                        rec = run_single_arm(
                            server=args.server,
                            token=arm_tok,
                            silt_bin=args.silt_bin,
                            api_base=args.api_base,
                            api_key=args.api_key,
                            model=model,
                            mode=mode,
                            max_steps=args.max_steps,
                            temperature=args.temperature,
                            persona=args.persona,
                            wake_note=wake_note,
                        )
                    rec["trial"] = trial
                    records.append(rec)
                except urllib.error.URLError as exc:
                    print(f"    LLM/server network error: {exc}", file=sys.stderr)
                except Exception as exc:
                    print(f"    benchmark arm error: {exc}", file=sys.stderr)

    summary_rows = summarize(records)
    print_summary_table(summary_rows)

    if args.out:
        report = {
            "models": models,
            "modes": modes,
            "trials": args.trials,
            "summary": summary_rows,
            "runs": records,
        }
        Path(args.out).write_text(json.dumps(report, indent=2), encoding="utf-8")
        print(f"Wrote JSON report to {args.out}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
