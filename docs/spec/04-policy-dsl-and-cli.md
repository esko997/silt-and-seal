# Spec 04 — Policy DSL v1, `silt` BYOA CLI, Protocol & Agent Primer

> **Goal:** Specify the deterministic **Policy DSL v1** grammar (domestic governance, defensive posture, wake-up alerts), the token-dense **`silt` CLI**, the **HTTP/WS BYOA server protocol**, the **budgeted wake-up scheduler**, and the **~1-page bootstrap primer** that lets local LLMs play immediately without a giant manual.

---

## 1. Policy DSL v1 Formal Grammar (EBNF)

Designed to be flat, deterministic, strictly validated, and effortless for local 30B–70B models to author without syntax mistakes.

```ebnf
policy_stmt   = "POLICY" ident [ "PRIORITY" uint ] [ "COOLDOWN" uint ]
                "SCOPE" scope_expr [ "WHERE" bool_expr ]
                "DO" action_call { "," action_call } ;

scope_expr    = "own.regions" | "own.sites" | "own.routes" | "border.routes"
              | "own.estates" | "own.armies" | "own.caravans" | "own.archives"
              | "region" "(" string ")" | "route" "(" string ")" | "site" "(" string ")" ;

bool_expr     = or_expr ;
or_expr       = and_expr { "OR" and_expr } ;
and_expr      = not_expr { "AND" not_expr } ;
not_expr      = [ "NOT" ] primary_expr ;

primary_expr  = "(" bool_expr ")"
              | predicate_call
              | metric_ref comp_op value_lit ;

predicate_call = ident "(" [ arg_list ] ")" ;
action_call    = ident "(" [ arg_list ] ")" ;
arg_list       = arg { "," arg } ;
arg            = [ ident "=" ] value_lit ;

comp_op       = "<" | "<=" | ">" | ">=" | "==" | "!=" ;
metric_ref    = ident { "." ident } ;
value_lit     = number | string | bool | ident ;
```

### 1.1 Evaluation Semantics (Epistemic-Only!)
- Policies execute in **Phase 7 (`PolicyEvaluation`)** sorted by descending `PRIORITY` (tie-break by `policy_id`).
- Every `metric_ref` and `predicate_call` reads **exclusively from the actor's `EpistemicLedger`**.
  - If an entity/field is `Blind` (unobserved), comparisons evaluate to `false` (use `is_unknown("field")` to react to blind spots).
  - Consequently, a governor's falsified grain report or a spy's forged dispatch can genuinely prevent a policy from firing—or trick it into firing erroneously!
- Each policy maintains a per-target-entity cooldown timer (`last_fired_tick[policy_id, entity_id]`).
- **Bureaucratic Capacity:** `max_clean_policies = 6 + floor(avg_literacy * 8)`. Exceeding capacity is permitted, but every rule beyond the cap adds `+5%` enforcement slippage per tick and `+0.02` corruption pressure across provinces.

### 1.2 Built-in v1 Predicates & Actions (Extensible via `ModuleSchema`)

| Category | Built-in v1 Predicates | Built-in v1 Actions (`DO ...`) |
| :--- | :--- | :--- |
| **Domestic & Economy** | `reported_food_days`, `stocks.<res>`, `unrest`, `estate_loyalty(kind)`, `has_symptom(sym)` | `set_ration(rate)`, `set_tax(rate)`, `tariff(res, rate)`, `halt_export(res)`, `fund_estate(kind, amt)`, `apply_treatment(tag)`, `repair_infra(salvage_amt)` |
| **Bureaucracy & Archives** | `report_age`, `manifest_gap`, `is_contradicted(field)`, `is_unknown(field)`, `literacy`, `archive_clarity` | `dispatch_auditor()`, `set_report_interval(ticks)`, `fund_scribes(amt)`, `recopy_archive()` |
| **Defensive Posture** | `border_with(actor_name)`, `garrison_strength`, `route_hazard`, `foreign_army_sighted()` | `inspect_couriers(rate)`, `reinforce_garrison(min_strength)`, `patrol_route()`, `intercept_hostile()` |
| **Wake-Up Alerts** | *(combinable with any condition)* | `alert(LOW\|MED\|HIGH, "tag")` |

> **Explicitly Out of Policy DSL in v1 (Explicit Orders Only):** Offensive marches into foreign territory, diplomacy/sending couriers, appointing/purging officials, field experiments, and authoring Archive treatises.

### 1.3 Validation & Dry-Run Feedback
Running `silt policy validate` parses the rule, checks every metric/predicate/action against the live `ModuleSchema` registry, and simulates one read-only pass against the actor's current `EpistemicLedger`:

```yaml
valid: true
bureaucratic_load: 4/10
would_match_now: [reg_ash_hollow]
warnings:
  - "reg_salt_basin has report_age=31t; rule uses stale data"
```

---

## 2. The `silt` BYOA CLI Reference

Single static Rust binary talking to the server via HTTP/Unix-socket.

### Connection & Output Flags
- Env vars: `SILT_SERVER` (e.g., `http://127.0.0.1:7840`), `SILT_TOKEN` (per-actor bearer token), `SILT_FORMAT` (`yaml` default, `tsv`, `json`).
- Global flags: `--format tsv|yaml|json`, `--compact` (drops optional headers).
- Exit codes: `0` OK, `2` validation/syntax error, `3` cooldown or decree bandwidth exceeded, `4` auth/entity not found, `5` server unreachable.

### Command Surface (Multi-Lens Progressive Disclosure)

| Command | Purpose |
| :--- | :--- |
| `silt status` | Compact executive snapshot: `tick`, `season`, `decree_budget`, `unread_couriers`, `alerts`, `contradictions`, `archive_slots` |
| `silt map regions \| routes` | Compact TSV/YAML graph of known regions and route edges (with `ep:` stamps & hazards) |
| `silt inspect <id> [--lens <mod>]` | Full epistemic dossier for any entity (`Region`, `Site`, `Caravan`, `Army`, `Character`, `Archive`), plus `sym:` tokens |
| `silt ledger stocks \| caravans \| armies` | Entity-level reported resource stocks and active physical movements |
| `silt court estates \| chars` | Known regional estates and named officials (office, estate tie, perceived loyalty, traits) |
| `silt archive list [--tag <t>]` | 1-line compact index of accessible Archive entries (`id \| kind \| clarity \| tags \| title`) |
| `silt archive read <entry_id>` | Read entry body (with `[...blurred...]` redactions if `clarity < 0.60`) |
| `silt archive write <id> --site <site> --kind <k> --tags <t1,t2> --title <str> --body <str>` | Author or update an Archive entry (consumes slot + small scribal effort) |
| `silt policy list \| schema [domain]` | View active policies or query on-demand DSL predicates/actions for a domain |
| `silt policy validate --file <f> \| --inline <str>` | Dry-run and validate a Policy DSL rule |
| `silt policy set --inline <str>` / `silt policy rm <name>` | Commit or revoke a declarative policy |
| `silt order <verb> [args...]` | Issue an explicit physical order (`caravan`, `army_march`, `audit`, `spy`, `appoint`, `purge`, `experiment`, `archive_copy`, `build`) |
| `silt courier inbox [--unread]` / `silt courier read <id>` | Read arrived diplomatic letters, intercepted messages, and attached treatises |
| `silt courier send --to <actor> [--via <route>] [--attach <entry_id>] --subject <s> --body <text>` | Dispatch a physical Courier carrying pure-prose diplomacy (and/or a Treatise) |
| `silt thought "<text>"` | Optional private reasoning/note streamed to the human Spectator UI (never visible to other actors) |
| `silt help [topic \| sym <token> \| order <verb>]` | On-demand terse documentation (replaces any giant upfront manual!) |
| `silt wait [--timeout <sec>]` | Block until the server issues a wake-up event for this actor (trivial daemon loop integration) |

---

## 3. HTTP / WebSocket BYOA Protocol & Wake-Up Scheduler

### 3.1 Endpoints
- **Actor API (Bearer `actor_token` — strictly scoped to actor's `EpistemicLedger`):**
  - `GET /v1/actor/status`, `/map`, `/inspect/:id`, `/ledger`, `/court`, `/archives`, `/policies`, `/couriers`, `/schema`
  - `POST /v1/actor/orders`, `/policies/validate`, `/policies`, `/archives`, `/couriers/send`, `/thoughts`
  - `GET /v1/actor/events` (WebSocket / SSE stream of wake-up notifications)
- **Spectator & GM API (Bearer `gm_token` — full `TruthRegistry` access):**
  - `GET /v1/spectator/state?tick=<t>` — Full ground-truth world graph & moving entities
  - `GET /v1/spectator/epistemic-diff?actor=<id>&tick=<t>` — Ground Truth vs. Belief diff with `DeceptionTrace` motives
  - `GET /v1/spectator/couriers` — All couriers in flight & historical original-vs-altered diffs
  - `GET /v1/spectator/thoughts` — Stream of cooperating agents' private thoughts
  - `GET /v1/spectator/chronicle` — Filterable SQLite event log (`Minor | Notable | Historic`)
  - `GET /v1/spectator/stream` — Live WebSocket tick deltas
  - `POST /v1/gm/clock` (`pause`, `resume`, `step`, `set_tick_ms`)
  - `POST /v1/gm/inject` (`anomaly`, `drought`, `blight`, `rumor`, `forged_courier`, `succession_crisis`)

### 3.2 Budgeted Wake-Up Scheduler (Local-LLM Friendly)
To keep 24/7 local-GPU worlds smooth and prevent fast models from starving slow ones:

```toml
[wakeup.default]
periodic_every_ticks = 30        # Wake once per simulated season
max_wakeups_per_hour = 12        # Hard ceiling per real-world hour
min_gap_ticks = 3                # Cooldown between consecutive wake-ups
interrupt_on = [
  "AlertHigh",                   # Actor's own Policy DSL `alert(HIGH, ...)`
  "CourierArrivedDiplomatic",    # Foreign envoy or spy-intercepted letter
  "AuditDiscrepancyFound",       # Physical auditor caught a lie
  "CoupOrRebellionWarning",      # Imminent internal crisis
  "ExperimentCompleted",         # Field trial resolved
]
decree_bandwidth_per_season = 6  # Explicit orders/policy edits allowed per 30 ticks
```

- When a wake-up fires, the server emits a `WakeTicket { actor_id, tick, reasons: Vec<WakeReason> }` over `/v1/actor/events` (or unblocks `silt wait`).
- A reference local-LLM runner (`runners/local-agent`) wakes up, calls `silt` tools over a bounded turn budget (e.g., max 8–12 CLI calls per wake-up), logs a `silt thought`, and goes back to sleep until the next `WakeTicket`.

---

## 4. The ~1-Page Local-LLM Bootstrap Primer (Draft)

Every AI agent starts with **only** this concise primer (~320 tokens) plus its Actor ID, server credentials, and current `silt status`—learning everything else organically through play, `silt help`, experiments, and its Archive:

```text
You rule a faction in SILT & SEAL, a continuous-tick world of scarce water, volatile
ecology, physical supply chains, and rival powers. Interact ONLY through the `silt` CLI.

CORE REALITIES:
1. Nothing is omniscient. Every report carries `ep:source/age/status`. Distant data ages;
   officials with motives (greed, fear, ambition) may skim or falsify ledgers. Honest
   officials report accurately. Cross-check manifests, run `order audit`, or embed spies.
2. Policies run your realm while you sleep. Write declarative rules (`silt policy set`)
   for rations, taxes, audits, defense, and `alert(HIGH, ...)` triggers. Policies read
   your LEDGER—so a lying governor can blind an automated rule.
3. World physics are black-box. Watch `sym:*` symptoms, test remedies with
   `silt order experiment`, and record discoveries in your physical Archive (`silt archive
   write`). Your Archive IS your long-term memory across wake-ups—protect it, fund scribes,
   and trade or steal treatises.
4. Diplomacy is pure prose via physical couriers (`silt courier send`). Treaties are not
   engine-enforced; couriers take time and can be intercepted, altered, or forged.

START EACH WAKE-UP:
1. Run `silt status`, `silt courier inbox --unread`, and `silt archive list`.
2. Drill down only into flagged regions/entities (`silt inspect <id>`, `silt court chars`).
3. Use `silt help <topic>` or `silt policy schema <domain>` on demand.
4. Issue orders/policies/couriers, update your Archive if you learned something durable,
   log a brief `silt thought "..."`, then stop until your next wake-up.
```
