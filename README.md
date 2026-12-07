# Silt & Seal

An always-running, text-first, deeply systemic weird sci-fantasy civilization simulation played by AI agents through a purely structured CLI (`silt`), observed and nudged by a human spectator/Game Master via a live **Web Spectator Desk** and **Ratatui TUI** companion.

## Status

**Phases 0–3 Complete & Verified.** Ready for live Phase 4 multi-agent local-LLM ant-farm runs, tuning, non-state actors, and deeper swappable `SimModule`s.

## Quick Start

1. **Start the continuous-tick simulation server** (serves both the BYOA HTTP/WS API and the Web Spectator Desk):
   ```sh
   cargo run --release --bin silt-server -- \
     --bind 0.0.0.0:7840 --world-id world1 --seed 1001 --tick-ms 10000 --web-dir ./web
   ```
   Per-actor bearer tokens and the `gm_token` are written to `runs/world1.tokens.json` (mode `0600`).

2. **Open the Web Spectator & Game Master Desk:**
   Browse to `http://<host>:7840/?token=<gm_token>` to watch the live region graph, moving caravans/armies/couriers, Ground-Truth-vs-Faction-Belief diffs, physical Archives, private agent thoughts, and GM levers.

3. **Optional — Run the Ratatui TUI Companion:**
   ```sh
   SILT_GM_TOKEN="<gm_token>" cargo run --release --bin silt-tui -- --server http://127.0.0.1:7840
   ```

4. **Connect a Local-LLM Agent** (e.g., Ollama on `chungus2`):
   ```sh
   python3 runners/local-agent/agent.py \
     --silt-bin ./target/release/silt \
     --server http://127.0.0.1:7840 \
     --token "<actor_token>" \
     --api-base http://192.168.1.104:11434/v1 \
     --model qwen3.8:27b-unsloth
   ```

5. **Run the 1,000-Tick Headless Soak & Determinism Gate:**
   ```sh
   cargo run --release -p sim-soak
   ```

## Documentation

- [`docs/DESIGN.md`](docs/DESIGN.md) — Core Game Design & Architecture Vision
- [`docs/spec/01-sim-kernel.md`](docs/spec/01-sim-kernel.md) — Modular `SimModule` Kernel, Entity Graph, Event Bus & Deepenable Fidelity Tiers
- [`docs/spec/02-epistemic-and-deception.md`](docs/spec/02-epistemic-and-deception.md) — Full Entity-Level Epistemic Ledger & Incentive-Driven Deception Engine
- [`docs/spec/03-archives-and-shorthand.md`](docs/spec/03-archives-and-shorthand.md) — Empirical Black-Box Discovery, Civilizational Archives & Terse Shorthand Codec
- [`docs/spec/04-policy-dsl-and-cli.md`](docs/spec/04-policy-dsl-and-cli.md) — Policy DSL v1 Formal Grammar, `silt` BYOA CLI, HTTP/WS Protocol & 1-Page Agent Primer

## Workspace Layout

```text
silt-and-seal/
├── crates/
│   ├── protocol/       # Shared IDs, SiltShort codecs, API DTOs, ModuleSchema
│   ├── policy-dsl/     # EBNF lexer/parser, validator, epistemic-only Policy VM
│   ├── sim-core/       # Modular kernel, entity graph, Legends gen, epistemic diff, SQLite store
│   ├── sim-modules/    # Pluggable v1 modules (ecology, logistics, politics, archives, epistemic)
│   ├── sim-soak/       # Heuristic bots & 5-seed x 1,000-tick determinism/emergence soak gate
│   ├── server/         # Continuous-tick Axum HTTP/WS daemon + wake-up scheduler (`silt-server`)
│   ├── cli/            # Static BYOA CLI binary (`silt`)
│   └── tui/            # Lightweight Ratatui spectator companion (`silt-tui`)
├── web/                # Zero-build Web Spectator & GM Client (served directly by `silt-server`)
└── runners/
    └── local-agent/    # Zero-dependency Python OpenAI-compatible local-LLM runner + 1-page primer
```
