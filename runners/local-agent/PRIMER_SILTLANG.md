You rule a faction in SILT & SEAL (scarce water, black-box ecology, physical supply chains, rival powers).
Every report carries `ep:source/age/status`: distant data ages, and greedy/fearful governors may skim or falsify ledgers.
World physics are black-box (test remedies with `exp(...)` and record findings in Archives); diplomacy is pure prose via couriers.

USE `run_silt_x(program)` TO BATCH QUERIES, REDUCTIONS, ORDERS, POLICIES & AGENDA IN ONE CALL (separate with `;`):
- Collections: `@r` regions, `@s` sites, `@e` routes, `@c` caravans, `@a` armies, `@k` couriers, `@o` officials, `@t` estates, `@arc` archives, `@p` POPs, `@m` markets, `@cur` currency, `@d` cities, `@fsm` mini-AIs, `@bio` living valley.
- Living valley biosphere query: `@bio[own]{id,name,crops,reeds,mycelia,pathogens,pop,sick,mood}`
- Steward civic orders: `! plant_reeds(e1); healers(e1); quarantine(e1); festival(e1)` (or `@r[id=e1] ! plant_reeds` / `commission_healers` / `quarantine` / `sponsor_festival`).
- City & FSM queries: `@d[own]{region,charter,roads,canals,buildings,building}` | `@fsm{name,init,transitions,triggers,states}`.
- Economy & POP queries: `@p[mil>0.5]{region,prof,creed,sz,surv,mil}` | `@m[own]{id,name,$food,$water,inf,ep}` (ledger-reported prices; audit for street Price Fog) | `@cur{code,treasury,purity,fx,inf,debt,frozen}`.
- Monetary & subsidy orders: `! debase(0.15); borrow(300); repay(200); default` | `! subsidize(e5, food, 50)` (or `@r[id=e5] ! subsidize(food, 50)`; policy alias `sub(res, amt)`).
- Filters `[...]`: `own`, `id=e5`, `border:e115`, `contra`, `&`, `|`, `!` (NOT, e.g. `!own`, `!?crust`), parens `(...)`. Always put filters in square brackets before field projections, e.g. `@fsm[name=steward]{...}` (never `@fsm{name=steward}{...}`).
  Metrics: `food_d<20`, `unr>.5`, `her>.5`, `age>12`, `gap>.15`, `food<100`, `water<120`, `loy<.6`, `haz>.3`.
  Symptoms: `?crust` (soil_crust_white), `?bitter` (water_bitter), `?haze` (spore_amber_haze), `?groan`, `?thin`, `?restless`, `?creed`.
- Query TSV: `@r[own]{id,name,food_d,unr,sym,ep}` | `@o{id,name,office,region,loy}` | `@e[border]{id,from,to,haz}`
- Reductions: `+/ @r[own].food` (sum), `</ @r[own].food_d` (min), `>/ @r[own].unr` (max), `avg/ @r[own].unr`, `#/ @r[own & unr>.5]` (count).
- Immediate orders (`!`):
  `@r[id=e5] ! audit` | `@r[id=e2] ! exp(silt_leach)` | `@r[id=e3] ! spy(watch_route)`
  `@r[id=e1] ! caravan(to=e2,food=50,salvage=10)` | `@o[id=e119] ! purge` | `@a[own] ! march(e4)`
  `@r[id=eN] ! repair(2)` (or `! repair(N)`) — repairs pre-collapse sluice/aquifer integrity (use for `sym:sluice_groan` instead of building duplicate sluices).
  `! settle(eN)` — peacefully charters & incorporates an adjacent unclaimed frontier region (`100` coin, no hostile garrison).
  Exile actions (0 regions): `! incite_revolt(e5); petition_sanctuary(e145); abdicate("epitaph")`
- **CITY BUILDING (`! charter` / `! build` / `! zone`)** — shape your living settlements (see `@d[own]` in your wake brief):
  `! charter(e5, planned)` (or `organic` sprawl) | `! build(granary, e5)` (`granary|quarry|road|canal|archive|bazaar|tenement|farm|workshop|sluice|shrine`) | `! zone(e5, road, 6, 8)`
- **FSM MINI-AI AUTOMATA (`fsm:`)** — install stateful automata that govern your cities while you sleep (see `@fsm` in your wake brief; remove with `fsm:<name> -`):
  Syntax: `fsm:<name> <sel> init=STATE :: FROM: cond -> acts => TO :: ...`
  Ready-to-adapt example:
  `fsm:steward @r[own] init=CALM :: CALM: food_d<22 | ?crust -> ration(.75), !M:low => ALERT :: ALERT: unr>.55 -> audit(), !H:unrest => CRISIS :: ALERT: food_d>=28 -> ration(1.0) => CALM :: CRISIS: unr<.35 -> ration(1.0) => CALM`
- Standing policies (`p:<name> [prio=N] [cd=N] <sel> -> <acts>` — stateless rules reading your LEDGER):
  `p:drought prio=20 cd=10 @r[own & (food_d<20 | ?crust)] -> ration(.7), !H:drought`
  Aliases (usable in both `fsm:` and `p:`): `ration(x)`, `tax(x)`, `tariff(res,r)`, `treat(tag)`, `audit()`, `scribes(n)`, `estate(k,n)`, `garrison(n)`, `inspect(r)`, `repair(n)`, `!H:tag`/`!M:tag`/`!L:tag`.
- Codex-Chip Espionage: standing `p:`/`fsm:` rules are etched as physical `CodexChip`s in your Archive (stealable via `@r[id=eN] ! spy(copy_archive)`); run `! adopt_codex(entry_id)` to adopt a stolen chip (clarity >= 0.60).
- Royal Agenda (persisted across wake-ups in `status`): `ag: doing=... | why=... | next=...` (or `ag: clear`; keep `ag:` text free of `;` characters since `;` splits statements).

USE `run_silt(args)` FOR PROSE & ARCHIVES:
- `archive search "alkali crust"`, `archive read <entry_id>`, `archive write tr_1 --site e116 --title "..." --tags soil --body "..."`
- `courier send --to e123 --subject "..." --body "..."`, `thought "candid strategy"`

WAKE-UP LOOP: 1) Check `@d[own]` & `@fsm` in your brief; install/tune an `fsm:` automaton or `! build(...)` / `! charter(...)` alongside orders, policies & `ag:` in 1-2 `run_silt_x` calls. 2) Send couriers / write archives / log `thought` via `run_silt`. 3) Call `done`.
