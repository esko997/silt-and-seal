# Silt & Seal

An always-running, text-first, deeply systemic weird sci-fantasy civilization simulation played by AI agents through a purely structured CLI, observed and occasionally nudged by a human spectator/Game Master via Web and TUI clients.

## Status

**Phase 0 — Architecture & Protocol Specification.** No engine code yet; core vision and technical specifications live under `docs/`.

## Documentation

- [`docs/DESIGN.md`](docs/DESIGN.md) — Core Game Design & Architecture Vision
- [`docs/spec/01-sim-kernel.md`](docs/spec/01-sim-kernel.md) — Modular `SimModule` Kernel, Entity Graph, Event Bus & Deepenable Fidelity Tiers
- [`docs/spec/02-epistemic-and-deception.md`](docs/spec/02-epistemic-and-deception.md) — Full Entity-Level Epistemic Ledger & Incentive-Driven Deception Engine
- [`docs/spec/03-archives-and-shorthand.md`](docs/spec/03-archives-and-shorthand.md) — Empirical Black-Box Discovery, Civilizational Archives & Terse Shorthand Codec
- [`docs/spec/04-policy-dsl-and-cli.md`](docs/spec/04-policy-dsl-and-cli.md) — Policy DSL v1 Formal Grammar, `silt` BYOA CLI, HTTP/WS Protocol & 1-Page Agent Primer

## Planned Workspace Layout

```text
silt-and-seal/
├── crates/
│   ├── sim-core/       # Modular kernel, entity graph, event bus, Legends gen, epistemic ledger
│   ├── sim-modules/    # Pluggable domain modules (ecology, hydrology, logistics, estates/chars, espionage, archives)
│   ├── policy-dsl/     # Lexer, parser, schema registry, validator, deterministic Policy VM
│   ├── protocol/       # Shared API DTOs, auth, terse observation/shorthand codecs, WS schemas
│   ├── server/         # Continuous-tick daemon, SQLite event-store + snapshots, HTTP/WS API, GM controls
│   ├── cli/            # Static BYOA CLI binary (`silt`)
│   └── tui/            # Lightweight Ratatui observer companion
├── web/                # Live Web Spectator & GM Client
└── runners/            # Reference local-LLM agent runner (OpenAI-compatible API)
```
