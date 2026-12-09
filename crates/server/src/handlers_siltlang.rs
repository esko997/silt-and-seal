use crate::state::{AppState, ServerRuntime};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use policy_dsl::{
    canonical_metric, canonical_symptom, parse_entity_str, parse_siltlang_stmt, split_statements,
    AgendaOp, Arg, Collection, CompOp, FilterExpr, ReduceOp, ScopeExpr, Selector, SiltAction,
    SiltStmt, ValueLit,
};
use protocol::*;
use serde::Deserialize;
use sim_core::{
    EntityLocation, MemoryKind, RelationKind, SiltLangLibraryStore, SiltLangProgramRecord,
    WorldState,
};
use std::collections::{BTreeMap, BTreeSet};

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer "))
}

async fn auth_actor(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<ActorId, (StatusCode, Json<ApiErrorBody>)> {
    let Some(tok) = bearer_token(headers) else {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "unauthorized".into(),
                message: "missing Authorization: Bearer <token>".into(),
            }),
        ));
    };
    let rt = state.inner.read().await;
    rt.token_to_actor.get(tok).copied().ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "unauthorized".into(),
                message: "invalid actor token".into(),
            }),
        )
    })
}

fn scope_collection_tag(scope: &ScopeExpr) -> &'static str {
    match scope {
        ScopeExpr::OwnRegions | ScopeExpr::NamedRegion(_) => "@r",
        ScopeExpr::OwnSites | ScopeExpr::NamedSite(_) => "@s",
        ScopeExpr::OwnRoutes | ScopeExpr::BorderRoutes | ScopeExpr::NamedRoute(_) => "@e",
        ScopeExpr::OwnEstates => "@t",
        ScopeExpr::OwnArmies => "@a",
        ScopeExpr::OwnCaravans => "@c",
        ScopeExpr::OwnArchives => "@arc",
    }
}

fn collect_stmt_metadata(
    raw: &str,
    stmt: &SiltStmt,
    verbs: &mut BTreeSet<String>,
    collections: &mut BTreeSet<String>,
) {
    match stmt {
        SiltStmt::Query { selector, .. } | SiltStmt::Reduce { selector, .. } => {
            collections.insert(selector.collection.tag().to_string());
        }
        SiltStmt::Action { selector, actions } => {
            if raw.trim_start().starts_with('@') {
                collections.insert(selector.collection.tag().to_string());
            }
            for act in actions {
                verbs.insert(act.name.to_ascii_lowercase());
            }
        }
        SiltStmt::PolicySet { ast, .. } => {
            collections.insert(scope_collection_tag(&ast.scope).to_string());
            for act in &ast.actions {
                verbs.insert(act.name.to_ascii_lowercase());
            }
        }
        SiltStmt::PolicyRemove { .. } => {
            verbs.insert("policy_rm".to_string());
        }
        SiltStmt::FsmSet(fsm) => {
            collections.insert(scope_collection_tag(&fsm.scope).to_string());
            for tr in &fsm.transitions {
                for act in &tr.actions {
                    verbs.insert(act.name.to_ascii_lowercase());
                }
            }
        }
        SiltStmt::FsmRemove { .. } => {
            verbs.insert("fsm_rm".to_string());
        }
        SiltStmt::Agenda(_) => {
            verbs.insert("agenda".to_string());
        }
    }
}

/// Sync live FSM and standing policy trigger counts from `WorldState` into both
/// the per-world `SqliteStore` and the optional cross-experiment `SiltLangLibraryStore`.
pub fn sync_live_siltlang_triggers(rt: &ServerRuntime, lib: Option<&SiltLangLibraryStore>) {
    let w = &rt.engine.world;
    let world_id = w.world_id.as_str();

    for (&aid, fsms) in &w.actor_fsms {
        for fsm in fsms {
            let triggers = fsm.trigger_count as i64;
            if triggers > 0 {
                let _ = rt
                    .store
                    .update_trigger_count(world_id, aid.0, "fsm", &fsm.name, triggers);
                if let Some(store) = lib {
                    let _ = store.update_trigger_count(world_id, aid.0, "fsm", &fsm.name, triggers);
                }
            }
        }
    }

    let mut policy_fires: BTreeMap<(ActorId, String), i64> = BTreeMap::new();
    for tr in &w.policy_traces {
        if !tr.is_fsm && tr.outcome == "fired" {
            *policy_fires
                .entry((tr.actor_id, tr.rule_name.clone()))
                .or_insert(0) += 1;
        }
    }
    for ((aid, rule_name), fires) in policy_fires {
        let _ = rt
            .store
            .update_trigger_count(world_id, aid.0, "policy", &rule_name, fires);
        if let Some(store) = lib {
            let _ = store.update_trigger_count(world_id, aid.0, "policy", &rule_name, fires);
        }
    }
}

/// Execute one or more semicolon-separated SiltLang statements strictly against the actor's
/// `EpistemicLedger` (never `TruthRegistry`; all `DeceptionTrace` and secret fields redacted).
pub async fn post_siltlang_exec(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<SiltLangExecRequest>,
) -> Result<Json<SiltLangExecResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let tick = rt.engine.world.tick;

    let raw_stmts = split_statements(&req.program);
    if raw_stmts.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "empty_program".into(),
                message: "program contains no SiltLang statements".into(),
            }),
        ));
    }

    let mut results = Vec::with_capacity(raw_stmts.len());
    let mut batch_verbs: BTreeSet<String> = BTreeSet::new();
    let mut batch_cols: BTreeSet<String> = BTreeSet::new();
    let mut ok_count: i64 = 0;
    let mut err_count: i64 = 0;
    let mut first_error = String::new();
    let mut installed_programs: Vec<(&'static str, String, String, Vec<String>, Vec<String>)> =
        Vec::new();

    for raw in &raw_stmts {
        match parse_siltlang_stmt(raw) {
            Err(err) => {
                let msg = format!("syntax_error: {err}");
                err_count += 1;
                if first_error.is_empty() {
                    first_error = msg.clone();
                }
                results.push(SiltLangStmtOutput {
                    stmt: (*raw).to_string(),
                    ok: false,
                    output: msg,
                });
            }
            Ok(stmt) => {
                let mut stmt_verbs = BTreeSet::new();
                let mut stmt_cols = BTreeSet::new();
                collect_stmt_metadata(raw, &stmt, &mut stmt_verbs, &mut stmt_cols);
                batch_verbs.extend(stmt_verbs.iter().cloned());
                batch_cols.extend(stmt_cols.iter().cloned());

                let dedicated = match &stmt {
                    SiltStmt::PolicySet { ast, .. } => Some(("policy", ast.name.clone())),
                    SiltStmt::FsmSet(fsm) => Some(("fsm", fsm.name.clone())),
                    _ => None,
                };

                match exec_stmt(&mut rt, aid, stmt) {
                    Ok(out) => {
                        ok_count += 1;
                        if let Some((kind, name)) = dedicated {
                            installed_programs.push((
                                kind,
                                name,
                                (*raw).to_string(),
                                stmt_verbs.into_iter().collect(),
                                stmt_cols.into_iter().collect(),
                            ));
                        }
                        results.push(SiltLangStmtOutput {
                            stmt: (*raw).to_string(),
                            ok: true,
                            output: out,
                        });
                    }
                    Err(err) => {
                        err_count += 1;
                        if first_error.is_empty() {
                            first_error = err.clone();
                        }
                        results.push(SiltLangStmtOutput {
                            stmt: (*raw).to_string(),
                            ok: false,
                            output: err,
                        });
                    }
                }
            }
        }
    }

    // Auto-record every executed SiltLang batch and every successfully installed policy/FSM
    let world_id = rt.engine.world.world_id.clone();
    let seed = rt.engine.world.seed;
    let timestamp_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let actor_name = rt
        .engine
        .world
        .graph
        .actors
        .get(&aid)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| aid.to_string());
    let model = rt
        .actor_activities
        .get(&aid)
        .and_then(|a| a.model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string();

    let batch_rec = SiltLangProgramRecord {
        id: 0,
        world_id: world_id.clone(),
        seed,
        tick,
        timestamp_ms,
        actor_id: aid.0,
        actor_name: actor_name.clone(),
        model: model.clone(),
        kind: "exec_batch".into(),
        name: String::new(),
        source: req.program.clone(),
        stmt_count: raw_stmts.len() as i64,
        ok_count,
        err_count,
        first_error,
        verbs_used: batch_verbs.into_iter().collect(),
        collections_used: batch_cols.into_iter().collect(),
        trigger_count: 0,
    };
    let _ = rt.store.record_program(&batch_rec);
    if let Some(lib) = &state.siltlang_library {
        let _ = lib.record_program(&batch_rec);
    }

    for (kind, name, source, verbs_used, collections_used) in installed_programs {
        let rec = SiltLangProgramRecord {
            id: 0,
            world_id: world_id.clone(),
            seed,
            tick,
            timestamp_ms,
            actor_id: aid.0,
            actor_name: actor_name.clone(),
            model: model.clone(),
            kind: kind.into(),
            name,
            source,
            stmt_count: 1,
            ok_count: 1,
            err_count: 0,
            first_error: String::new(),
            verbs_used,
            collections_used,
            trigger_count: 0,
        };
        let _ = rt.store.record_program(&rec);
        if let Some(lib) = &state.siltlang_library {
            let _ = lib.record_program(&rec);
        }
    }

    Ok(Json(SiltLangExecResponse { tick, results }))
}

/// Read the actor's compaction-safe Royal Agenda ("working brief").
pub async fn get_agenda(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RoyalAgendaResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let tick = rt.engine.world.tick;
    let agenda = rt.engine.world.actor_agendas.get(&aid).cloned();
    Ok(Json(RoyalAgendaResponse { tick, agenda }))
}

/// Set or clear the actor's compaction-safe Royal Agenda.
pub async fn post_agenda(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<RoyalAgendaUpdateRequest>,
) -> Result<Json<RoyalAgendaResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let tick = rt.engine.world.tick;

    if req.clear {
        rt.engine.world.actor_agendas.remove(&aid);
        return Ok(Json(RoyalAgendaResponse { tick, agenda: None }));
    }

    let ag = apply_agenda_update(
        &mut rt.engine.world,
        aid,
        if req.doing.trim().is_empty() { None } else { Some(req.doing) },
        if req.why.trim().is_empty() { None } else { Some(req.why) },
        if req.next.trim().is_empty() { None } else { Some(req.next) },
    );
    Ok(Json(RoyalAgendaResponse {
        tick,
        agenda: Some(ag),
    }))
}

#[derive(Debug, Deserialize)]
pub struct ArchiveSearchQuery {
    pub q: String,
    pub limit: Option<usize>,
}

/// Hybrid BM25 + recency search across the actor's controlled Archives.
/// Strictly searches `entry.rendered_body()` (respecting institutional clarity blur!).
pub async fn get_archive_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ArchiveSearchQuery>,
) -> Result<Json<ArchiveSearchResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let limit = q.limit.unwrap_or(8).clamp(1, 50);
    let hits = search_actor_archives(w, aid, &q.q, limit);
    Ok(Json(ArchiveSearchResponse {
        tick: w.tick,
        query: q.q,
        hits,
    }))
}

// ---------------------------------------------------------------------------
// SiltLang Execution Engine
// ---------------------------------------------------------------------------

fn exec_stmt(rt: &mut ServerRuntime, aid: ActorId, stmt: SiltStmt) -> Result<String, String> {
    match stmt {
        SiltStmt::Agenda(op) => exec_agenda(&mut rt.engine.world, aid, op),
        SiltStmt::PolicyRemove { name } => {
            if rt.engine.remove_policy(aid, &name) {
                Ok(format!("policy '{name}' removed"))
            } else {
                Err(format!("policy '{name}' not found"))
            }
        }
        SiltStmt::FsmRemove { name } => {
            if rt.engine.remove_fsm(aid, &name) {
                Ok(format!("fsm '{name}' removed"))
            } else {
                Err(format!("fsm '{name}' not found"))
            }
        }
        SiltStmt::FsmSet(fsm) => {
            let rep = rt.engine.schema_registry.validate_fsm(&fsm);
            if !rep.valid {
                return Err(format!(
                    "fsm_validation_error: {}",
                    rep.errors.join("; ")
                ));
            }
            let mut states: Vec<String> = vec![fsm.init_state.clone()];
            for tr in &fsm.transitions {
                if tr.from_state != "*" && !states.iter().any(|s| s == &tr.from_state) {
                    states.push(tr.from_state.clone());
                }
                if !states.iter().any(|s| s == &tr.to_state) {
                    states.push(tr.to_state.clone());
                }
            }
            rt.consume_decree_budget(aid).map_err(|(u, l)| {
                format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
            })?;
            let name = fsm.name.clone();
            rt.engine.set_fsm(aid, fsm);
            Ok(format!(
                "fsm '{name}' installed (states={}, codex chip inscribed)",
                states.join(",")
            ))
        }
        SiltStmt::PolicySet { ast, canonical } => {
            let (rep, matches) = rt
                .engine
                .validate_policy(aid, &canonical)
                .map_err(|e| format!("policy_syntax_error: {e}"))?;
            if !rep.valid {
                let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
                let cap = rt.engine.world.bureaucratic_capacity(aid);
                return Err(format!(
                    "policy_validation_error: {} (load {load}/{cap})",
                    rep.errors.join("; ")
                ));
            }
            rt.consume_decree_budget(aid).map_err(|(u, l)| {
                format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
            })?;
            let _ = rt.engine.set_policy(aid, &canonical);
            let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
            let cap = rt.engine.world.bureaucratic_capacity(aid);
            let mlist: Vec<String> = matches.iter().map(|e| e.to_string()).collect();
            let warn = if rep.warnings.is_empty() {
                String::new()
            } else {
                format!(" warnings=[{}]", rep.warnings.join("; "))
            };
            Ok(format!(
                "policy '{}' installed (load {}/{}, matches=[{}]){}",
                ast.name,
                load,
                cap,
                mlist.join(","),
                warn
            ))
        }
        SiltStmt::Query { selector, fields } => {
            let w = &rt.engine.world;
            let rows = resolve_selector(w, aid, &selector);
            let cols: Vec<String> = if fields.is_empty() {
                default_fields(selector.collection)
                    .iter()
                    .map(|s| (*s).to_string())
                    .collect()
            } else {
                fields
            };

            let mut lines = Vec::with_capacity(rows.len() + 1);
            lines.push(cols.join("\t"));
            if rows.is_empty() {
                lines.push("(0 rows)".into());
            } else {
                for row in &rows {
                    let cells: Vec<String> = cols
                        .iter()
                        .map(|f| format_field_cell(w, aid, selector.collection, row, f))
                        .collect();
                    lines.push(cells.join("\t"));
                }
            }
            Ok(lines.join("\n"))
        }
        SiltStmt::Reduce {
            op,
            selector,
            field,
        } => {
            let w = &rt.engine.world;
            let rows = resolve_selector(w, aid, &selector);
            if op == ReduceOp::Count {
                let count = match &field {
                    None => rows.len(),
                    Some(f) => rows
                        .iter()
                        .filter(|row| get_field_value(w, aid, selector.collection, row, f).is_some())
                        .count(),
                };
                return Ok(count.to_string());
            }

            let f = field.as_deref().unwrap_or("");
            let mut vals = Vec::new();
            for row in &rows {
                if let Some(v) = get_field_value(w, aid, selector.collection, row, f)
                    .and_then(|fv| fv.as_f64())
                {
                    vals.push(v);
                }
            }
            if vals.is_empty() {
                return Ok(format!("null (0/{} observed)", rows.len()));
            }
            let scalar = match op {
                ReduceOp::Sum => vals.iter().sum::<f64>(),
                ReduceOp::Min => vals.iter().copied().fold(f64::INFINITY, f64::min),
                ReduceOp::Max => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                ReduceOp::Avg => vals.iter().sum::<f64>() / (vals.len() as f64),
                ReduceOp::Count => vals.len() as f64,
            };
            let formatted = if (scalar - scalar.round()).abs() < 1e-6 && op != ReduceOp::Avg {
                format!("{}", scalar.round() as i64)
            } else {
                format!("{scalar:.2}")
            };
            if vals.len() < rows.len() {
                Ok(format!("{formatted} ({}/{} observed)", vals.len(), rows.len()))
            } else {
                Ok(formatted)
            }
        }
        SiltStmt::Action { selector, actions } => {
            let targets = if selector.collection == Collection::Currency && selector.filter.is_none()
            {
                vec![RowRef::Entity(aid)]
            } else {
                resolve_selector(&rt.engine.world, aid, &selector)
            };
            if targets.is_empty() {
                return Err(format!(
                    "no matching entities in {} for action",
                    selector.collection.tag()
                ));
            }
            let mut notes = Vec::new();
            let mut adopted_actions: BTreeSet<usize> = BTreeSet::new();
            for row in targets {
                let eid = row.entity_id();
                for (act_idx, act) in actions.iter().enumerate() {
                    let act_lower = act.name.to_ascii_lowercase();
                    if act_lower == "adopt_codex"
                        || (act_lower == "adopt"
                            && !is_blueprint_adopt_action(selector.collection, act))
                    {
                        if adopted_actions.insert(act_idx) {
                            let note = exec_adopt_codex(rt, aid, act)?;
                            notes.push(note);
                        }
                        continue;
                    }
                    if act_lower == "ration" || act_lower == "set_ration" {
                        let note = exec_set_ration(rt, aid, selector.collection, eid, act)?;
                        notes.push(note);
                        continue;
                    }
                    if act_lower == "dossier" {
                        let note = exec_dossier(rt, aid, selector.collection, eid, act)?;
                        notes.push(note);
                        continue;
                    }
                    if act_lower == "promise" {
                        let note = exec_promise(rt, aid, selector.collection, eid, act)?;
                        notes.push(note);
                        continue;
                    }
                    if matches!(
                        act_lower.as_str(),
                        "respond_petition" | "answer_petition" | "reply_petition"
                    ) {
                        let note = exec_respond_petition(rt, aid, act)?;
                        notes.push(note);
                        continue;
                    }
                    let (verb, params) =
                        build_order_from_action(&rt.engine.world, selector.collection, eid, act)?;
                    let (used, limit) = rt.consume_decree_budget(aid).map_err(|(u, l)| {
                        format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
                    })?;
                    let oid = rt.engine.submit_order(aid, verb.clone(), params);
                    rt.register_decree_order(aid, oid);
                    let next_tick = rt.engine.world.tick + 1;
                    notes.push(format!(
                        "order#{oid} {verb}@{eid} queued(t{next_tick}, decrees {used}/{limit})"
                    ));
                }
            }
            Ok(notes.join("; "))
        }
    }
}

fn extract_blueprint_id_from_codex(
    w: &WorldState,
    entry_id: &str,
    body_trimmed: &str,
) -> Option<u32> {
    if let Some(pos) = body_trimmed.find("BLUEPRINT #") {
        let rest = &body_trimmed[pos + "BLUEPRINT #".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<u32>() {
            return Some(id);
        }
    }
    for prefix in ["stolen_codex_tech_", "licensed_codex_tech_", "codex_tech_"] {
        if let Some(code) = entry_id.strip_prefix(prefix) {
            if let Some(bp) = w.tech_blueprints.iter().find(|b| b.code == code) {
                return Some(bp.id);
            }
        }
    }
    None
}

fn exec_adopt_codex(
    rt: &mut ServerRuntime,
    aid: ActorId,
    act: &SiltAction,
) -> Result<String, String> {
    let entry_id = arg_str(&act.args, 0, &["entry_id", "id", "codex", "chip"])
        .ok_or_else(|| {
            "adopt_codex requires an archive entry_id, e.g. `! adopt_codex(codex_fsm_guard)`"
                .to_string()
        })?
        .trim()
        .to_string();

    let own_sites: BTreeSet<SiteId> = rt.engine.world.graph.actor_sites(aid).into_iter().collect();
    let found = rt
        .engine
        .world
        .graph
        .archives
        .values()
        .filter(|a| own_sites.contains(&a.site_id))
        .find_map(|a| {
            a.entries
                .get(&entry_id)
                .map(|e| (a.id, e.kind, e.clarity, e.body.clone()))
        });

    let Some((arc_id, kind, clarity, body)) = found else {
        return Err(format!(
            "codex entry '{entry_id}' not found in your controlled archives"
        ));
    };

    let body_trimmed = body.trim();
    let looks_executable = kind == EntryKind::CodexChip
        || body_trimmed.contains("BLUEPRINT #")
        || body_trimmed.contains("fsm:")
        || body_trimmed.contains("FSM:")
        || body_trimmed.contains("p:")
        || body_trimmed.contains("P:")
        || body_trimmed.contains("POLICY ");
    if !looks_executable {
        return Err(format!(
            "archive entry '{entry_id}' is not a CodexChip or executable policy/FSM"
        ));
    }

    if clarity < 0.60 {
        return Err(
            "codex chip too blurred (clarity < 0.60); recopy or reconstruct first".to_string(),
        );
    }

    let installed_desc = if let Some(bp_id) =
        extract_blueprint_id_from_codex(&rt.engine.world, &entry_id, body_trimmed)
    {
        if !rt
            .engine
            .world
            .tech_blueprints
            .iter()
            .any(|b| b.id == bp_id)
        {
            return Err(format!(
                "codex blueprint #{bp_id} not found in world blueprints"
            ));
        }
        let target_rid = arg_str(&act.args, 1, &["region", "target"])
            .and_then(parse_entity_str)
            .filter(|rid| {
                rt.engine
                    .world
                    .graph
                    .region_controller
                    .get(rid)
                    .copied()
                    .flatten()
                    == Some(aid)
            })
            .or_else(|| rt.engine.world.graph.actor_capital_region(aid))
            .or_else(|| rt.engine.world.graph.actor_regions(aid).into_iter().next())
            .ok_or_else(|| {
                "adopt_codex blueprint requires a controlled target region".to_string()
            })?;
        rt.consume_decree_budget(aid).map_err(|(u, l)| {
            format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
        })?;
        if let Some(bp) = rt
            .engine
            .world
            .tech_blueprints
            .iter_mut()
            .find(|b| b.id == bp_id)
        {
            if !bp.known_by_actors.contains(&aid) {
                bp.known_by_actors.push(aid);
            }
        }
        let mut params = BTreeMap::new();
        params.insert("blueprint_id".into(), FieldValue::Int(bp_id as i64));
        params.insert("region".into(), FieldValue::Entity(target_rid));
        let oid = rt.engine.submit_order(aid, "adopt_blueprint", params);
        rt.register_decree_order(aid, oid);
        format!("blueprint:#{bp_id}@{target_rid} (order#{oid})")
    } else if body_trimmed.len() >= 7 && body_trimmed[..7].eq_ignore_ascii_case("policy ") {
        let (rep, _) = rt
            .engine
            .validate_policy(aid, body_trimmed)
            .map_err(|e| format!("codex policy syntax error: {e}"))?;
        if !rep.valid {
            return Err(format!(
                "codex policy validation error: {}",
                rep.errors.join("; ")
            ));
        }
        rt.consume_decree_budget(aid).map_err(|(u, l)| {
            format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
        })?;
        let _ = rt.engine.set_policy(aid, body_trimmed);
        format!("policy:{entry_id}")
    } else {
        match parse_siltlang_stmt(body_trimmed) {
            Ok(SiltStmt::FsmSet(fsm)) => {
                let rep = rt.engine.schema_registry.validate_fsm(&fsm);
                if !rep.valid {
                    return Err(format!(
                        "codex fsm validation error: {}",
                        rep.errors.join("; ")
                    ));
                }
                let fname = fsm.name.clone();
                rt.consume_decree_budget(aid).map_err(|(u, l)| {
                    format!(
                        "decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})"
                    )
                })?;
                rt.engine.set_fsm(aid, fsm);
                format!("fsm:{fname}")
            }
            Ok(SiltStmt::PolicySet { ast, canonical }) => {
                let (rep, _) = rt
                    .engine
                    .validate_policy(aid, &canonical)
                    .map_err(|e| format!("codex policy syntax error: {e}"))?;
                if !rep.valid {
                    return Err(format!(
                        "codex policy validation error: {}",
                        rep.errors.join("; ")
                    ));
                }
                rt.consume_decree_budget(aid).map_err(|(u, l)| {
                    format!(
                        "decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})"
                    )
                })?;
                let _ = rt.engine.set_policy(aid, &canonical);
                format!("policy:{}", ast.name)
            }
            Ok(_) => {
                return Err(format!(
                    "codex chip '{entry_id}' does not contain a standing policy or FSM"
                ));
            }
            Err(e) => {
                return Err(format!(
                    "codex chip '{entry_id}' could not be parsed as policy or FSM: {e}"
                ));
            }
        }
    };

    let tick = rt.engine.world.tick;
    if let Some(arc) = rt.engine.world.graph.archives.get_mut(&arc_id) {
        if let Some(entry) = arc.entries.get_mut(&entry_id) {
            entry.record_event(
                tick,
                Some(aid),
                "adopted",
                format!("Adopted {installed_desc} from Codex-Chip"),
            );
        }
    }

    rt.engine.bus.emit(
        tick,
        "siltlang",
        EventKind::CodexAdopted,
        aid,
        vec![arc_id],
        serde_json::json!({
            "entry_id": entry_id,
            "installed": installed_desc,
        }),
        ChronicleTier::Notable,
    );

    Ok(format!("adopted codex '{entry_id}'"))
}

fn exec_set_ration(
    rt: &mut ServerRuntime,
    aid: ActorId,
    col: Collection,
    eid: EntityId,
    act: &SiltAction,
) -> Result<String, String> {
    let extract_entity = |v: &ValueLit| -> Option<EntityId> {
        match v {
            ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
            ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
            _ => None,
        }
    };
    let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
        match v {
            ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
            _ => None,
        }
    };
    let named_arg = |names: &[&str]| -> Option<&ValueLit> {
        for n in names {
            if let Some(a) = act.args.iter().find(|a| {
                a.name
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case(n))
                    .unwrap_or(false)
            }) {
                return Some(&a.value);
            }
        }
        None
    };

    let sel_region = resolve_target_region(&rt.engine.world, col, eid);
    let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
    let mut rate = named_arg(&["rate", "ratio", "ration", "value", "level"]).and_then(|v| v.as_f64());

    let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
    let mut idx = 0usize;
    if sel_region.is_some() {
        if region.is_none() && pos.len() >= 2 && extract_explicit_entity(&pos[0].value).is_some() {
            region = extract_explicit_entity(&pos[0].value);
            idx = 1;
        } else if region.is_none() {
            region = sel_region;
        }
    } else if region.is_none()
        && (pos.len() >= 2 || (pos.len() == 1 && rate.is_some()))
    {
        if let Some(r) = pos.first().and_then(|a| extract_entity(&a.value)) {
            region = Some(r);
            idx = 1;
        }
    }
    if rate.is_none() {
        rate = pos.get(idx).and_then(|a| a.value.as_f64());
    }

    let raw_rate = rate.ok_or_else(|| {
        "set_ration requires a numeric rate (0.4..1.2), e.g. `@r[own] ! ration(0.75)` or `! ration(e1, 0.75)`"
            .to_string()
    })?;
    if !raw_rate.is_finite() || raw_rate <= 0.0 {
        return Err(
            "set_ration rate must be a positive number (clamped to 0.4..1.2)".to_string(),
        );
    }
    let clamped = raw_rate.clamp(0.4, 1.2);

    if let Some(rid) = region {
        if rt
            .engine
            .world
            .graph
            .region_controller
            .get(&rid)
            .copied()
            .flatten()
            != Some(aid)
        {
            return Err(format!(
                "set_ration requires an owned region ({rid} is not controlled by you)"
            ));
        }
        let (used, limit) = rt.consume_decree_budget(aid).map_err(|(u, l)| {
            format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
        })?;
        rt.engine.world.region_rations.insert(rid, clamped);
        Ok(format!(
            "set_ration@{rid} = {clamped:.2} (decrees {used}/{limit})"
        ))
    } else if col == Collection::Currency {
        let own_regions = rt.engine.world.graph.actor_regions(aid);
        if own_regions.is_empty() {
            return Err("set_ration requires at least one owned region".to_string());
        }
        let (used, limit) = rt.consume_decree_budget(aid).map_err(|(u, l)| {
            format!("decree_budget_exceeded: decree bandwidth exhausted this season ({u}/{l})")
        })?;
        let labels: Vec<String> = own_regions.iter().map(|r| r.to_string()).collect();
        for rid in own_regions {
            rt.engine.world.region_rations.insert(rid, clamped);
        }
        Ok(format!(
            "set_ration@{} = {clamped:.2} (decrees {used}/{limit})",
            labels.join(",")
        ))
    } else {
        Err(format!(
            "set_ration requires a region selector or region id, got {}",
            col.tag()
        ))
    }
}

/// Pure internal CoALA Theory-of-Mind update (`! dossier(rival, trust?, hypothesis?, needs?)`).
/// Zero decree cost.
fn exec_dossier(
    rt: &mut ServerRuntime,
    aid: ActorId,
    col: Collection,
    eid: EntityId,
    act: &SiltAction,
) -> Result<String, String> {
    let extract_actor = |w: &WorldState, v: &ValueLit| -> Option<ActorId> {
        match v {
            ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
            ValueLit::Ident(s) | ValueLit::Str(s) => {
                parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
            }
            _ => None,
        }
    };
    let named_arg = |names: &[&str]| -> Option<&ValueLit> {
        for n in names {
            if let Some(a) = act.args.iter().find(|a| {
                a.name
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case(n))
                    .unwrap_or(false)
            }) {
                return Some(&a.value);
            }
        }
        None
    };

    let (rival_id, trust, hypothesis, needs) = {
        let w = &rt.engine.world;
        let mut rival =
            named_arg(&["rival", "actor", "target", "partner"]).and_then(|v| extract_actor(w, v));
        let mut trust = named_arg(&["trust", "trust_score"]).and_then(|v| v.as_f64());
        let mut hypothesis = named_arg(&["hypothesis", "strategic_hypothesis", "note", "model"])
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let mut needs_raw = named_arg(&["needs", "inferred_needs"])
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
        let mut idx = 0usize;
        if rival.is_none() {
            if col == Collection::Tom {
                rival = Some(eid);
            } else if let Some(a) = pos.get(idx) {
                if let Some(r) = extract_actor(w, &a.value) {
                    rival = Some(r);
                    idx += 1;
                }
            }
        }
        if trust.is_none() {
            if let Some(a) = pos.get(idx) {
                if let Some(t) = a.value.as_f64() {
                    trust = Some(t);
                    idx += 1;
                }
            }
        }
        if hypothesis.is_none() {
            if let Some(a) = pos.get(idx) {
                if let Some(s) = a.value.as_str() {
                    hypothesis = Some(s.to_string());
                    idx += 1;
                }
            }
        }
        if needs_raw.is_none() {
            if let Some(a) = pos.get(idx) {
                if let Some(s) = a.value.as_str() {
                    needs_raw = Some(s.to_string());
                }
            }
        }

        let rival_id = rival.ok_or_else(|| {
            "dossier requires a contacted rival actor id or name, e.g. `! dossier(e91, 0.3, \"wants grain\", \"grain,coal\")`"
                .to_string()
        })?;
        let needs = needs_raw.map(|raw| {
            raw.split([',', '|'])
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<String>>()
        });
        (rival_id, trust, hypothesis, needs)
    };

    let tick = rt.engine.world.tick;
    let updated = sim_modules::cliodynamics_v1::apply_dossier_update(
        &mut rt.engine.world,
        aid,
        rival_id,
        trust,
        hypothesis,
        needs,
        tick,
    )?;
    Ok(format!(
        "dossier@{} updated (trust={:+.2}, 0 decrees)",
        updated.rival_actor, updated.trust_score
    ))
}

/// Pure internal CoALA / CICERO diplomatic commitment log (`! promise(rival, summary, due_ticks?)`
/// or `! promise(kept=id)` / `! promise(id=N, status=kept|broken)`). Zero decree cost.
fn exec_promise(
    rt: &mut ServerRuntime,
    aid: ActorId,
    col: Collection,
    eid: EntityId,
    act: &SiltAction,
) -> Result<String, String> {
    let extract_actor = |w: &WorldState, v: &ValueLit| -> Option<ActorId> {
        match v {
            ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
            ValueLit::Ident(s) | ValueLit::Str(s) => {
                parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
            }
            _ => None,
        }
    };
    let named_arg = |names: &[&str]| -> Option<&ValueLit> {
        for n in names {
            if let Some(a) = act.args.iter().find(|a| {
                a.name
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case(n))
                    .unwrap_or(false)
            }) {
                return Some(&a.value);
            }
        }
        None
    };

    let (rival, summary, due_ticks, promise_id, status_override) = {
        let w = &rt.engine.world;
        let mut promise_id = named_arg(&["id", "promise_id", "promise"])
            .and_then(|v| v.as_f64())
            .filter(|&n| n >= 1.0)
            .map(|n| n.round() as u32);
        let mut status_override = named_arg(&["status", "state"])
            .and_then(|v| v.as_str())
            .and_then(PromiseStatus::parse);

        if promise_id.is_none() {
            if let Some(v) = named_arg(&["kept", "keep", "fulfill"]) {
                if let Some(n) = v.as_f64().filter(|&n| n >= 1.0) {
                    promise_id = Some(n.round() as u32);
                    status_override = Some(PromiseStatus::Kept);
                }
            } else if let Some(v) = named_arg(&["broken", "break", "betray"]) {
                if let Some(n) = v.as_f64().filter(|&n| n >= 1.0) {
                    promise_id = Some(n.round() as u32);
                    status_override = Some(PromiseStatus::Broken);
                }
            }
        }

        let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
        // Shorthand `! promise(1, kept)` or `! promise(1, broken)`
        if promise_id.is_none() && pos.len() == 2 {
            if let (ValueLit::Int(pid), Some(st)) = (
                &pos[0].value,
                pos[1].value.as_str().and_then(PromiseStatus::parse),
            ) {
                if *pid >= 1 {
                    promise_id = Some(*pid as u32);
                    status_override = Some(st);
                }
            }
        }

        if promise_id.is_some() {
            (None, None, None, promise_id, status_override)
        } else {
            let mut rival = named_arg(&["rival", "actor", "target", "partner", "to"])
                .and_then(|v| extract_actor(w, v));
            let mut summary = named_arg(&["summary", "text", "terms", "pledge"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut due_ticks = named_arg(&["due_ticks", "due", "ticks", "ttl"])
                .and_then(|v| v.as_f64())
                .filter(|&n| n >= 1.0)
                .map(|n| n.round() as u64);

            let mut idx = 0usize;
            if rival.is_none() {
                if col == Collection::Tom {
                    rival = Some(eid);
                } else if let Some(a) = pos.get(idx) {
                    if let Some(r) = extract_actor(w, &a.value) {
                        rival = Some(r);
                        idx += 1;
                    }
                }
            }
            if summary.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        summary = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if due_ticks.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(n) = a.value.as_f64().filter(|&n| n >= 1.0) {
                        due_ticks = Some(n.round() as u64);
                    }
                }
            }
            (rival, summary, due_ticks, None, status_override)
        }
    };

    let tick = rt.engine.world.tick;
    let rec = sim_modules::cliodynamics_v1::apply_promise_action(
        &mut rt.engine.world,
        aid,
        rival,
        summary,
        due_ticks,
        promise_id,
        status_override,
        tick,
    )?;
    Ok(format!(
        "promise#{} {}->{} [{}] (due t{}, 0 decrees)",
        rec.id,
        rec.promisor,
        rec.promisee,
        rec.status.code(),
        rec.due_tick
    ))
}

fn exec_respond_petition(
    rt: &mut ServerRuntime,
    aid: ActorId,
    act: &SiltAction,
) -> Result<String, String> {
    let mut pet_id: Option<u32> = None;
    let mut response_text: Option<String> = None;

    for a in &act.args {
        if let Some(k) = a.name.as_deref() {
            match k.to_ascii_lowercase().as_str() {
                "id" | "petition" | "petition_id" => {
                    if let Some(n) = a.value.as_f64() {
                        if n >= 1.0 {
                            pet_id = Some(n.round() as u32);
                        }
                    } else if let Some(s) = a.value.as_str() {
                        if let Ok(n) = s.trim_start_matches('#').parse::<u32>() {
                            pet_id = Some(n);
                        }
                    }
                }
                "response" | "reply" | "answer" | "body" | "text" | "note" => {
                    if let Some(s) = a.value.as_str() {
                        response_text = Some(s.to_string());
                    }
                }
                _ => {}
            }
        }
    }

    for a in act.args.iter().filter(|a| a.name.is_none()) {
        if pet_id.is_none() {
            if let Some(n) = a.value.as_f64().filter(|&n| n >= 1.0) {
                pet_id = Some(n.round() as u32);
                continue;
            }
        }
        if response_text.is_none() {
            if let Some(s) = a.value.as_str() {
                response_text = Some(s.to_string());
            }
        }
    }

    let reply = clamp_str(
        response_text.unwrap_or_else(|| "Petition acknowledged by the Crown.".to_string()),
        220,
    );
    if reply.is_empty() {
        return Err("respond_petition requires non-empty response text".to_string());
    }

    let tick = rt.engine.world.tick;
    let idx = if let Some(wanted) = pet_id {
        rt.engine
            .world
            .domestic_petitions
            .iter()
            .position(|p| p.id == wanted && p.target_actor_id == aid)
            .ok_or_else(|| format!("petition #{wanted} not found for actor {aid}"))?
    } else {
        rt.engine
            .world
            .domestic_petitions
            .iter()
            .rposition(|p| p.target_actor_id == aid && !p.acknowledged)
            .or_else(|| {
                rt.engine
                    .world
                    .domestic_petitions
                    .iter()
                    .rposition(|p| p.target_actor_id == aid)
            })
            .ok_or_else(|| format!("no domestic petitions addressed to {aid}"))?
    };

    let (pid, rid, author, title, was_ack) = {
        let p = &mut rt.engine.world.domestic_petitions[idx];
        let was_ack = p.acknowledged;
        p.acknowledged = true;
        p.sovereign_response = reply.clone();
        p.response_tick = tick;
        (
            p.id,
            p.region_id,
            p.author_name.clone(),
            p.title.clone(),
            was_ack,
        )
    };

    // First-time sovereign acknowledgment modestly calms local unrest & Cliodynamics PSI.
    if !was_ack {
        if let Some(clio) = rt.engine.world.cliodynamics.get_mut(&aid) {
            clio.political_stress_index = (clio.political_stress_index - 2.5).max(0.0);
        }
        for est in rt.engine.world.graph.estates.values_mut() {
            if est.region_id == rid {
                est.unrest = (est.unrest - 0.03).max(0.0);
            }
        }
    }

    rt.engine.bus.emit(
        tick,
        "siltlang",
        EventKind::CitizenMilestone,
        rid,
        vec![aid],
        serde_json::json!({
            "kind": "petition_responded",
            "petition_id": pid,
            "region_id": rid,
            "actor_id": aid,
            "author_name": author,
            "title": title,
            "response": reply,
            "summary": format!("Crown answered petition #{pid} from '{author}': \"{reply}\""),
        }),
        ChronicleTier::Notable,
    );

    Ok(format!("petition#{pid} answered@t{tick} (0 decrees)"))
}

fn clamp_str(s: String, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}

fn apply_agenda_update(
    w: &mut WorldState,
    aid: ActorId,
    doing: Option<String>,
    why: Option<String>,
    next: Option<String>,
) -> RoyalAgenda {
    let tick = w.tick;
    let ag = if let Some(d) = doing {
        RoyalAgenda {
            doing: clamp_str(d, 240),
            why: clamp_str(why.unwrap_or_default(), 240),
            next: clamp_str(next.unwrap_or_default(), 240),
            updated_tick: tick,
        }
    } else {
        let mut cur = w.actor_agendas.get(&aid).cloned().unwrap_or_default();
        if let Some(w_str) = why {
            cur.why = clamp_str(w_str, 240);
        }
        if let Some(n_str) = next {
            cur.next = clamp_str(n_str, 240);
        }
        cur.updated_tick = tick;
        cur
    };
    w.actor_agendas.insert(aid, ag.clone());
    ag
}

fn exec_agenda(w: &mut WorldState, aid: ActorId, op: AgendaOp) -> Result<String, String> {
    match op {
        AgendaOp::Show => match w.actor_agendas.get(&aid) {
            Some(ag) => Ok(format!(
                "doing={} | why={} | next={} (t{})",
                ag.doing, ag.why, ag.next, ag.updated_tick
            )),
            None => Ok("(no agenda set)".into()),
        },
        AgendaOp::Clear => {
            w.actor_agendas.remove(&aid);
            Ok("agenda cleared".into())
        }
        AgendaOp::Set { doing, why, next } => {
            let ag = apply_agenda_update(w, aid, doing, why, next);
            Ok(format!(
                "agenda set (t{}): doing={} | why={} | next={}",
                ag.updated_tick, ag.doing, ag.why, ag.next
            ))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RowRef {
    Entity(EntityId),
    Pop { site_id: SiteId, idx: usize },
    Fsm { actor_id: ActorId, idx: usize },
    Seam { id: u32, idx: usize },
    Herd { id: u32, idx: usize },
    Workplace { id: u32, idx: usize },
    Skill { id: u32, idx: usize },
    Tech(usize),
    Grid(RegionId),
    Ideology(RegionId),
    Levy(usize),
    Supply(usize),
    Scout(usize),
    Contact(usize),
    Good(RegionId, CommodityKind),
    Clearing(String),
    Future(usize),
    Convoy(usize),
    LandClaim(usize),
    Pioneer(usize),
    River(RegionId),
    Credit(usize),
    Household(RegionId),
    Policy { actor_id: ActorId, idx: usize },
    Dispute(usize),
    Mastery { region_id: RegionId, skill_id: u32 },
    Dossier { key: String, rival_actor: ActorId },
    Clio(ActorId),
    Bank(RegionId),
    Edict(usize),
    Dam(RegionId),
    Petition(usize),
}

fn json_to_opt_entity<T: serde::Serialize>(v: &T) -> Option<EntityId> {
    serde_json::to_value(v)
        .ok()
        .and_then(|jv| jv.as_u64())
        .map(EntityId)
}

fn json_to_string_label<T: serde::Serialize + std::fmt::Debug>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(other) => other.to_string(),
        Err(_) => format!("{v:?}"),
    }
}

fn json_to_field_value<T: serde::Serialize>(v: &T) -> Option<FieldValue> {
    match serde_json::to_value(v).ok()? {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(FieldValue::Bool(b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Some(FieldValue::Int(i))
            } else {
                n.as_f64().map(FieldValue::Float)
            }
        }
        serde_json::Value::String(s) => Some(FieldValue::Text(s)),
        serde_json::Value::Array(arr) => {
            let items: Vec<String> = arr
                .into_iter()
                .map(|x| match x {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                })
                .collect();
            Some(FieldValue::List(items))
        }
        serde_json::Value::Object(_) => Some(FieldValue::Text(
            serde_json::to_string(v).unwrap_or_default(),
        )),
    }
}

impl RowRef {
    fn entity_id(&self) -> EntityId {
        match self {
            RowRef::Entity(id) => *id,
            RowRef::Pop { site_id, .. } => *site_id,
            RowRef::Fsm { actor_id, .. } => *actor_id,
            RowRef::Seam { id, .. } => EntityId(*id as u64),
            RowRef::Herd { id, .. } => EntityId(*id as u64),
            RowRef::Workplace { id, .. } => EntityId(*id as u64),
            RowRef::Skill { id, .. } => EntityId(*id as u64),
            RowRef::Tech(idx) => EntityId((*idx as u64) + 1),
            RowRef::Grid(rid) => *rid,
            RowRef::Ideology(rid) => *rid,
            RowRef::Levy(idx) => EntityId((*idx as u64) + 1),
            RowRef::Supply(idx) => EntityId((*idx as u64) + 1),
            RowRef::Scout(idx) => EntityId((*idx as u64) + 1),
            RowRef::Contact(idx) => EntityId((*idx as u64) + 1),
            RowRef::Good(rid, _) => *rid,
            RowRef::Clearing(_) => EntityId(0),
            RowRef::Future(idx) => EntityId((*idx as u64) + 1),
            RowRef::Convoy(idx) => EntityId((*idx as u64) + 1),
            RowRef::LandClaim(idx) => EntityId((*idx as u64) + 1),
            RowRef::Pioneer(idx) => EntityId((*idx as u64) + 1),
            RowRef::River(rid) => *rid,
            RowRef::Credit(idx) => EntityId((*idx as u64) + 1),
            RowRef::Household(rid) => *rid,
            RowRef::Policy { actor_id, .. } => *actor_id,
            RowRef::Dispute(idx) => EntityId((*idx as u64) + 1),
            RowRef::Mastery { region_id, .. } => *region_id,
            RowRef::Dossier { rival_actor, .. } => *rival_actor,
            RowRef::Clio(actor_id) => *actor_id,
            RowRef::Bank(rid) => *rid,
            RowRef::Edict(idx) => EntityId((*idx as u64) + 1),
            RowRef::Dam(rid) => *rid,
            RowRef::Petition(idx) => EntityId((*idx as u64) + 1),
        }
    }

    fn ledger_entity(&self, w: &WorldState) -> EntityId {
        match self {
            RowRef::Entity(id) => *id,
            RowRef::Pop { site_id, idx } => w
                .pops
                .get(site_id)
                .and_then(|v| v.get(*idx))
                .map(|c| c.region_id)
                .unwrap_or(*site_id),
            RowRef::Fsm { actor_id, .. } => *actor_id,
            RowRef::Seam { id, idx } => w
                .worldmap
                .seams
                .get(*idx)
                .and_then(|s| s.nearest_region)
                .unwrap_or(EntityId(*id as u64)),
            RowRef::Herd { id, idx } => w
                .worldmap
                .herds
                .get(*idx)
                .and_then(|h| h.domesticated_by)
                .unwrap_or(EntityId(*id as u64)),
            RowRef::Workplace { id, idx } => w
                .workplaces
                .get(*idx)
                .map(|wp| wp.region_id)
                .unwrap_or(EntityId(*id as u64)),
            RowRef::Skill { id, .. } => EntityId(*id as u64),
            RowRef::Tech(idx) => w
                .tech_blueprints
                .get(*idx)
                .map(|bp| bp.origin_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Grid(rid) => *rid,
            RowRef::Ideology(rid) => *rid,
            RowRef::Levy(idx) => w
                .levies
                .get(*idx)
                .map(|l| l.home_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Supply(idx) => w
                .supply_trains
                .get(*idx)
                .map(|s| s.origin_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Scout(idx) => w
                .scout_parties
                .get(*idx)
                .map(|s| s.origin_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Contact(idx) => w
                .first_contacts
                .get(*idx)
                .and_then(|fc| json_to_opt_entity(&fc.discovered_region_id))
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Good(rid, _) => *rid,
            RowRef::Clearing(pair_key) => w
                .clearing_houses
                .get(pair_key)
                .map(|ch| ch.region_a)
                .unwrap_or(EntityId(0)),
            RowRef::Future(idx) => w
                .futures_contracts
                .get(*idx)
                .map(|fc| fc.region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Convoy(idx) => w
                .trade_convoys
                .get(*idx)
                .map(|c| c.origin_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::LandClaim(idx) => w
                .land_claims
                .get(*idx)
                .map(|c| c.actor_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Pioneer(idx) => w
                .pioneer_convoys
                .get(*idx)
                .map(|c| c.origin_region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::River(rid) => *rid,
            RowRef::Credit(idx) => w
                .bilateral_credits
                .get(*idx)
                .map(|c| c.creditor_actor_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Household(rid) => *rid,
            RowRef::Policy { actor_id, .. } => *actor_id,
            RowRef::Dispute(idx) => w
                .border_disputes
                .get(*idx)
                .map(|d| d.actor_a)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Mastery { region_id, .. } => *region_id,
            RowRef::Dossier { rival_actor, .. } => *rival_actor,
            RowRef::Clio(actor_id) => *actor_id,
            RowRef::Bank(rid) => *rid,
            RowRef::Edict(idx) => w
                .civic_edicts
                .get(*idx)
                .map(|e| e.region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
            RowRef::Dam(rid) => *rid,
            RowRef::Petition(idx) => w
                .domestic_petitions
                .get(*idx)
                .map(|p| p.region_id)
                .unwrap_or(EntityId((*idx as u64) + 1)),
        }
    }
}

fn resolve_selector(w: &WorldState, aid: ActorId, sel: &Selector) -> Vec<RowRef> {
    let candidates = collection_candidates(w, aid, sel.collection);
    match &sel.filter {
        None => candidates,
        Some(f) => candidates
            .into_iter()
            .filter(|row| eval_filter(w, aid, sel.collection, row, f))
            .collect(),
    }
}

fn collection_candidates(w: &WorldState, aid: ActorId, col: Collection) -> Vec<RowRef> {
    let ledger = w.ledgers.get(&aid);
    match col {
        Collection::Regions => w
            .graph
            .regions
            .keys()
            .copied()
            .filter(|&rid| w.actor_knows_region(aid, rid))
            .map(RowRef::Entity)
            .collect(),
        Collection::Sites => w.graph.sites.keys().copied().map(RowRef::Entity).collect(),
        Collection::Routes => w.graph.routes.keys().copied().map(RowRef::Entity).collect(),
        Collection::Caravans => w
            .graph
            .caravans
            .values()
            .filter(|c| {
                c.active
                    && (c.owner_actor_id == aid
                        || ledger.map(|l| l.entities.contains_key(&c.id)).unwrap_or(false))
            })
            .map(|c| RowRef::Entity(c.id))
            .collect(),
        Collection::Armies => w
            .graph
            .armies
            .values()
            .filter(|a| {
                a.active
                    && (a.owner_actor_id == aid
                        || ledger.map(|l| l.entities.contains_key(&a.id)).unwrap_or(false))
            })
            .map(|a| RowRef::Entity(a.id))
            .collect(),
        Collection::Couriers => ledger
            .map(|l| {
                l.courier_inbox
                    .iter()
                    .map(|c| RowRef::Entity(c.courier_id))
                    .collect()
            })
            .unwrap_or_default(),
        Collection::Officials => w
            .graph
            .characters
            .values()
            .filter(|c| c.home_actor_id == aid && c.alive)
            .map(|c| RowRef::Entity(c.id))
            .collect(),
        Collection::Estates => {
            let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();
            w.graph
                .estates
                .values()
                .filter(|e| own_regions.contains(&e.region_id))
                .map(|e| RowRef::Entity(e.id))
                .collect()
        }
        Collection::Archives => {
            let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();
            w.graph
                .archives
                .values()
                .filter(|a| own_sites.contains(&a.site_id))
                .map(|a| RowRef::Entity(a.id))
                .collect()
        }
        Collection::Pops => {
            let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();
            let mut out = Vec::new();
            for (&site_id, cohorts) in &w.pops {
                for (idx, c) in cohorts.iter().enumerate() {
                    if c.size <= 0 {
                        continue;
                    }
                    if own_regions.contains(&c.region_id)
                        || ledger
                            .map(|l| l.entities.contains_key(&c.region_id))
                            .unwrap_or(false)
                    {
                        out.push(RowRef::Pop { site_id, idx });
                    }
                }
            }
            out
        }
        Collection::Markets => {
            let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();
            w.graph
                .regions
                .keys()
                .copied()
                .filter(|rid| {
                    own_regions.contains(rid)
                        || ledger.map(|l| l.entities.contains_key(rid)).unwrap_or(false)
                })
                .map(RowRef::Entity)
                .collect()
        }
        Collection::Currency => {
            let mut out = vec![RowRef::Entity(aid)];
            for &other_id in w.currencies.keys() {
                if other_id != aid
                    && w.graph
                        .actors
                        .get(&other_id)
                        .map(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                        .unwrap_or(false)
                    && w.actor_knows_actor(aid, other_id)
                {
                    out.push(RowRef::Entity(other_id));
                }
            }
            out
        }
        Collection::Districts => {
            let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();
            w.graph
                .regions
                .keys()
                .copied()
                .filter(|rid| {
                    own_regions.contains(rid)
                        || ledger.map(|l| l.entities.contains_key(rid)).unwrap_or(false)
                })
                .map(RowRef::Entity)
                .collect()
        }
        Collection::Fsms => w
            .actor_fsms
            .get(&aid)
            .map(|list| {
                (0..list.len())
                    .map(|idx| RowRef::Fsm { actor_id: aid, idx })
                    .collect()
            })
            .unwrap_or_default(),
        Collection::Biosphere => {
            let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();
            w.graph
                .regions
                .keys()
                .copied()
                .filter(|rid| {
                    own_regions.contains(rid)
                        || ledger.map(|l| l.entities.contains_key(rid)).unwrap_or(false)
                })
                .map(RowRef::Entity)
                .collect()
        }
        Collection::Seams => w
            .worldmap
            .seams
            .iter()
            .enumerate()
            .filter(|(_, s)| {
                if w.known_regions_by_actor.is_empty() || w.actor_knows_seam(aid, s.id) {
                    return true;
                }
                if s.claimed_by_actor == Some(aid)
                    || s.claimed_by_actor
                        .map(|a| w.actor_knows_actor(aid, a))
                        .unwrap_or(false)
                    || s.nearest_region
                        .map(|r| w.actor_knows_region(aid, r))
                        .unwrap_or(false)
                {
                    return true;
                }
                let sx = s.x as f32;
                let sy = s.y as f32;
                let scout_seen = w.scout_parties.iter().any(|sp| {
                    sp.actor_id == aid
                        && (((sp.x - sx).powi(2) + (sp.y - sy).powi(2) <= 32.0 * 32.0)
                            || sp.discoveries.iter().any(|d| d.contains(&s.name)))
                });
                let levy_seen = w.levies.iter().any(|lv| {
                    lv.actor_id == aid
                        && lv.status != LevyStatus::Demobilized
                        && (lv.x - sx).powi(2) + (lv.y - sy).powi(2) <= 32.0 * 32.0
                });
                scout_seen || levy_seen
            })
            .map(|(idx, s)| RowRef::Seam { id: s.id, idx })
            .collect(),
        Collection::Herds => w
            .worldmap
            .herds
            .iter()
            .enumerate()
            .map(|(idx, h)| RowRef::Herd { id: h.id, idx })
            .collect(),
        Collection::Workplaces => w
            .workplaces
            .iter()
            .enumerate()
            .filter(|(_, wp)| w.actor_knows_region(aid, wp.region_id))
            .map(|(idx, wp)| RowRef::Workplace { id: wp.id, idx })
            .collect(),
        Collection::Skills => w
            .skill_registry
            .skills
            .iter()
            .enumerate()
            .map(|(idx, s)| RowRef::Skill { id: s.id, idx })
            .collect(),
        Collection::Techs => w
            .tech_blueprints
            .iter()
            .enumerate()
            .filter(|(_, bp)| {
                bp.origin_actor_id == Some(aid)
                    || bp.known_by_actors.contains(&aid)
                    || w.actor_knows_region(aid, bp.origin_region_id)
                    || bp
                        .origin_actor_id
                        .map(|a| w.actor_knows_actor(aid, a))
                        .unwrap_or(false)
            })
            .map(|(idx, _)| RowRef::Tech(idx))
            .collect(),
        Collection::Grids => w
            .power_grids
            .keys()
            .copied()
            .filter(|&rid| w.actor_knows_region(aid, rid))
            .map(RowRef::Grid)
            .collect(),
        Collection::Ideologies => w
            .region_ideologies
            .keys()
            .copied()
            .filter(|&rid| w.actor_knows_region(aid, rid))
            .map(RowRef::Ideology)
            .collect(),
        Collection::Levies => w
            .levies
            .iter()
            .enumerate()
            .filter(|(_, lv)| {
                lv.actor_id == aid
                    || w.actor_knows_actor(aid, lv.actor_id)
                    || w.actor_knows_region(aid, lv.home_region_id)
            })
            .map(|(idx, _)| RowRef::Levy(idx))
            .collect(),
        Collection::Supplies => (0..w.supply_trains.len()).map(RowRef::Supply).collect(),
        Collection::Scouts => w
            .scout_parties
            .iter()
            .enumerate()
            .filter(|(_, s)| s.actor_id == aid)
            .map(|(idx, _)| RowRef::Scout(idx))
            .collect(),
        Collection::Contacts => w
            .first_contacts
            .iter()
            .enumerate()
            .filter(|(_, fc)| fc.actor_a == aid || fc.actor_b == aid)
            .map(|(idx, _)| RowRef::Contact(idx))
            .collect(),
        Collection::Goods => {
            let mut out = Vec::new();
            for &rid in w.graph.regions.keys() {
                if !w.actor_knows_region(aid, rid) {
                    continue;
                }
                let inv = w.region_inventories.get(&rid);
                let mkt = w.commodity_markets.get(&rid);
                for &c in CommodityKind::all() {
                    let stock = inv.map(|i| i.get(c)).unwrap_or(0);
                    let has_quote = mkt.map(|m| m.contains_key(&c)).unwrap_or(false);
                    if stock > 0 || has_quote {
                        out.push(RowRef::Good(rid, c));
                    }
                }
            }
            out
        }
        Collection::Clearing => w
            .clearing_houses
            .iter()
            .filter(|(_, ch)| {
                ch.actor_a == aid
                    || ch.actor_b == aid
                    || (w.actor_knows_actor(aid, ch.actor_a)
                        && w.actor_knows_actor(aid, ch.actor_b))
            })
            .map(|(k, _)| RowRef::Clearing(k.clone()))
            .collect(),
        Collection::Futures => w
            .futures_contracts
            .iter()
            .enumerate()
            .filter(|(_, fc)| fc.actor_id == aid || w.actor_knows_region(aid, fc.region_id))
            .map(|(idx, _)| RowRef::Future(idx))
            .collect(),
        Collection::Convoys => w
            .trade_convoys
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.seller_actor_id == aid
                    || c.buyer_actor_id == aid
                    || w.actor_knows_actor(aid, c.seller_actor_id)
                    || w.actor_knows_actor(aid, c.buyer_actor_id)
            })
            .map(|(idx, _)| RowRef::Convoy(idx))
            .collect(),
        Collection::Land => w
            .land_claims
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.actor_id == aid
                    || w.actor_knows_actor(aid, c.actor_id)
                    || c.contested_by == Some(aid)
            })
            .map(|(idx, _)| RowRef::LandClaim(idx))
            .collect(),
        Collection::Pioneers => w
            .pioneer_convoys
            .iter()
            .enumerate()
            .filter(|(_, c)| c.actor_id == aid || w.actor_knows_actor(aid, c.actor_id))
            .map(|(idx, _)| RowRef::Pioneer(idx))
            .collect(),
        Collection::Rivers => w
            .region_river_metrics
            .keys()
            .copied()
            .filter(|&rid| {
                w.graph.region_controller.get(&rid).copied().flatten() == Some(aid)
                    || w.actor_knows_region(aid, rid)
            })
            .map(RowRef::River)
            .collect(),
        Collection::Credits => w
            .bilateral_credits
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.creditor_actor_id == aid
                    || c.debtor_actor_id == aid
                    || w.actor_knows_actor(aid, c.creditor_actor_id)
                    || w.actor_knows_actor(aid, c.debtor_actor_id)
            })
            .map(|(idx, _)| RowRef::Credit(idx))
            .collect(),
        Collection::Households => w
            .household_economies
            .keys()
            .copied()
            .filter(|&rid| {
                w.graph.region_controller.get(&rid).copied().flatten() == Some(aid)
                    || w.actor_knows_region(aid, rid)
            })
            .map(RowRef::Household)
            .collect(),
        Collection::Policies => w
            .policies
            .get(&aid)
            .map(|list| {
                (0..list.len())
                    .map(|idx| RowRef::Policy { actor_id: aid, idx })
                    .collect()
            })
            .unwrap_or_default(),
        Collection::Disputes => w
            .border_disputes
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                d.actor_a == aid
                    || d.actor_b == aid
                    || (w.actor_knows_actor(aid, d.actor_a)
                        && w.actor_knows_actor(aid, d.actor_b))
            })
            .map(|(idx, _)| RowRef::Dispute(idx))
            .collect(),
        Collection::Mastery => {
            let mut out = Vec::new();
            for &rid in w.graph.regions.keys() {
                if !w.actor_knows_region(aid, rid) {
                    continue;
                }
                let mut by_skill: BTreeMap<u32, u8> = BTreeMap::new();
                for p in &w.people {
                    if p.alive && p.region_id == rid {
                        for &(sid, lvl) in &p.skills {
                            if lvl > 0 {
                                let e = by_skill.entry(sid).or_insert(0);
                                if lvl > *e {
                                    *e = lvl;
                                }
                            }
                        }
                    }
                }
                let mut ranked: Vec<(u8, u32)> =
                    by_skill.into_iter().map(|(sid, lvl)| (lvl, sid)).collect();
                ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
                for (_, skill_id) in ranked {
                    out.push(RowRef::Mastery {
                        region_id: rid,
                        skill_id,
                    });
                }
            }
            out
        }
        Collection::Tom => w
            .rival_dossiers
            .iter()
            .filter(|(_, d)| {
                d.owner_actor == aid
                    && d.rival_actor != aid
                    && w.actor_knows_actor(aid, d.rival_actor)
            })
            .map(|(k, d)| RowRef::Dossier {
                key: k.clone(),
                rival_actor: d.rival_actor,
            })
            .collect(),
        Collection::Clio => w
            .cliodynamics
            .keys()
            .copied()
            .filter(|&actor_id| actor_id == aid || w.actor_knows_actor(aid, actor_id))
            .map(RowRef::Clio)
            .collect(),
        Collection::Banks => w
            .exchange_houses
            .keys()
            .copied()
            .filter(|&rid| w.actor_knows_region(aid, rid))
            .map(RowRef::Bank)
            .collect(),
        Collection::Edicts => {
            let mut out = Vec::new();
            for (idx, e) in w.civic_edicts.iter().enumerate() {
                if e.actor_id == aid || w.actor_knows_region(aid, e.region_id) {
                    out.push(RowRef::Edict(idx));
                }
            }
            for &rid in w.river_dams.keys() {
                if w.actor_knows_region(aid, rid) {
                    out.push(RowRef::Dam(rid));
                }
            }
            out
        }
        Collection::Petitions => w
            .domestic_petitions
            .iter()
            .enumerate()
            .filter(|(_, p)| p.target_actor_id == aid)
            .map(|(idx, _)| RowRef::Petition(idx))
            .collect(),
    }
}

fn eval_filter(
    w: &WorldState,
    aid: ActorId,
    col: Collection,
    row: &RowRef,
    expr: &FilterExpr,
) -> bool {
    let ledger = w.ledgers.get(&aid);
    let eid = row.entity_id();
    let ledger_eid = row.ledger_entity(w);
    match expr {
        FilterExpr::And(a, b) => {
            eval_filter(w, aid, col, row, a) && eval_filter(w, aid, col, row, b)
        }
        FilterExpr::Or(a, b) => {
            eval_filter(w, aid, col, row, a) || eval_filter(w, aid, col, row, b)
        }
        FilterExpr::Not(inner) => !eval_filter(w, aid, col, row, inner),
        FilterExpr::Id(target) => match row {
            RowRef::Pop { site_id, idx } => {
                *site_id == *target
                    || w.pops
                        .get(site_id)
                        .and_then(|v| v.get(*idx))
                        .map(|c| c.region_id == *target)
                        .unwrap_or(false)
            }
            RowRef::Fsm { actor_id, .. } => *actor_id == *target,
            RowRef::Seam { id, .. } => target.0 == *id as u64,
            RowRef::Herd { id, .. } => target.0 == *id as u64,
            RowRef::Workplace { id, .. } => target.0 == *id as u64,
            RowRef::Skill { id, .. } => target.0 == *id as u64,
            RowRef::Tech(idx) => w
                .tech_blueprints
                .get(*idx)
                .map(|bp| target.0 == bp.id as u64)
                .unwrap_or(false),
            RowRef::Grid(rid) => {
                *rid == *target || w.graph.region_primary_site(*rid) == Some(*target)
            }
            RowRef::Ideology(rid) => {
                *rid == *target || w.graph.region_primary_site(*rid) == Some(*target)
            }
            RowRef::Levy(idx) => w
                .levies
                .get(*idx)
                .map(|l| target.0 == l.id as u64)
                .unwrap_or(false),
            RowRef::Supply(idx) => w
                .supply_trains
                .get(*idx)
                .map(|s| target.0 == s.id as u64)
                .unwrap_or(false),
            RowRef::Scout(idx) => w
                .scout_parties
                .get(*idx)
                .map(|s| target.0 == s.id as u64)
                .unwrap_or(false),
            RowRef::Contact(idx) => w
                .first_contacts
                .get(*idx)
                .map(|fc| {
                    fc.actor_a == *target
                        || fc.actor_b == *target
                        || json_to_opt_entity(&fc.discovered_region_id) == Some(*target)
                })
                .unwrap_or(false),
            RowRef::Good(rid, _) => {
                *rid == *target || w.graph.region_primary_site(*rid) == Some(*target)
            }
            RowRef::Clearing(pair_key) => w
                .clearing_houses
                .get(pair_key)
                .map(|ch| {
                    ch.actor_a == *target
                        || ch.actor_b == *target
                        || ch.region_a == *target
                        || ch.region_b == *target
                })
                .unwrap_or(false),
            RowRef::Future(idx) => w
                .futures_contracts
                .get(*idx)
                .map(|fc| target.0 == fc.id as u64)
                .unwrap_or(false),
            RowRef::Convoy(idx) => w
                .trade_convoys
                .get(*idx)
                .map(|c| target.0 == c.id as u64)
                .unwrap_or(false),
            RowRef::LandClaim(idx) => w
                .land_claims
                .get(*idx)
                .map(|c| target.0 == c.id as u64)
                .unwrap_or(false),
            RowRef::Pioneer(idx) => w
                .pioneer_convoys
                .get(*idx)
                .map(|c| target.0 == c.id as u64)
                .unwrap_or(false),
            RowRef::River(rid) => {
                *rid == *target || w.graph.region_primary_site(*rid) == Some(*target)
            }
            RowRef::Credit(idx) => w
                .bilateral_credits
                .get(*idx)
                .map(|c| target.0 == c.id as u64)
                .unwrap_or(false),
            RowRef::Household(rid) => {
                *rid == *target || w.graph.region_primary_site(*rid) == Some(*target)
            }
            RowRef::Policy { actor_id, .. } => *actor_id == *target,
            RowRef::Dispute(idx) => w
                .border_disputes
                .get(*idx)
                .map(|d| target.0 == d.id as u64 || d.actor_a == *target || d.actor_b == *target)
                .unwrap_or(false),
            RowRef::Mastery { region_id, .. } => {
                *region_id == *target || w.graph.region_primary_site(*region_id) == Some(*target)
            }
            RowRef::Dossier { rival_actor, .. } => *rival_actor == *target,
            RowRef::Clio(actor_id) => *actor_id == *target,
            RowRef::Bank(rid) => *rid == *target,
            RowRef::Edict(idx) => w
                .civic_edicts
                .get(*idx)
                .map(|e| target.0 == e.id as u64 || e.region_id == *target)
                .unwrap_or(false),
            RowRef::Dam(rid) => *rid == *target,
            RowRef::Petition(idx) => w
                .domestic_petitions
                .get(*idx)
                .map(|p| target.0 == p.id as u64 || p.region_id == *target)
                .unwrap_or(false),
            RowRef::Entity(id) => {
                *id == *target
                    || (matches!(
                        col,
                        Collection::Markets | Collection::Districts | Collection::Biosphere
                    ) && w.graph.region_primary_site(*id) == Some(*target))
            }
        },
        FilterExpr::Own => match col {
            Collection::Regions
            | Collection::Markets
            | Collection::Districts
            | Collection::Biosphere => {
                w.graph.region_controller.get(&eid).copied().flatten() == Some(aid)
            }
            Collection::Sites => w.graph.site_controller.get(&eid).copied().flatten() == Some(aid),
            Collection::Pops => {
                w.graph.region_controller.get(&ledger_eid).copied().flatten() == Some(aid)
            }
            Collection::Routes => {
                let Some(r) = w.graph.routes.get(&eid) else {
                    return false;
                };
                w.graph.region_controller.get(&r.from_region).copied().flatten() == Some(aid)
                    || w.graph.region_controller.get(&r.to_region).copied().flatten() == Some(aid)
            }
            Collection::Caravans => w
                .graph
                .caravans
                .get(&eid)
                .map(|c| c.owner_actor_id == aid)
                .unwrap_or(false),
            Collection::Armies => w
                .graph
                .armies
                .get(&eid)
                .map(|a| a.owner_actor_id == aid)
                .unwrap_or(false),
            Collection::Couriers
            | Collection::Officials
            | Collection::Estates
            | Collection::Archives
            | Collection::Fsms
            | Collection::Policies => true,
            Collection::Currency => eid == aid,
            Collection::Seams => match row {
                RowRef::Seam { idx, .. } => w
                    .worldmap
                    .seams
                    .get(*idx)
                    .map(|s| {
                        s.claimed_by_actor == Some(aid)
                            || s.nearest_region
                                .and_then(|rid| {
                                    w.graph.region_controller.get(&rid).copied().flatten()
                                })
                                == Some(aid)
                    })
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Herds => match row {
                RowRef::Herd { idx, .. } => w
                    .worldmap
                    .herds
                    .get(*idx)
                    .and_then(|h| h.domesticated_by)
                    == Some(aid),
                _ => false,
            },
            Collection::Workplaces => match row {
                RowRef::Workplace { idx, .. } => w
                    .workplaces
                    .get(*idx)
                    .and_then(|wp| w.graph.region_controller.get(&wp.region_id).copied().flatten())
                    == Some(aid),
                _ => false,
            },
            Collection::Skills => match row {
                RowRef::Skill { id, .. } => {
                    let own_regions: BTreeSet<RegionId> =
                        w.graph.actor_regions(aid).into_iter().collect();
                    w.people
                        .iter()
                        .any(|p| p.alive && own_regions.contains(&p.region_id) && p.skill_level(*id) > 0)
                }
                _ => false,
            },
            Collection::Techs => match row {
                RowRef::Tech(idx) => w
                    .tech_blueprints
                    .get(*idx)
                    .map(|bp| {
                        bp.origin_actor_id == Some(aid)
                            || bp.known_by_actors.contains(&aid)
                            || w.graph
                                .region_controller
                                .get(&bp.origin_region_id)
                                .copied()
                                .flatten()
                                == Some(aid)
                    })
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Grids => match row {
                RowRef::Grid(rid) => {
                    w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Ideologies => match row {
                RowRef::Ideology(rid) => {
                    w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Levies => match row {
                RowRef::Levy(idx) => w
                    .levies
                    .get(*idx)
                    .map(|l| l.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Supplies => match row {
                RowRef::Supply(idx) => w
                    .supply_trains
                    .get(*idx)
                    .map(|s| s.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Scouts => match row {
                RowRef::Scout(idx) => w
                    .scout_parties
                    .get(*idx)
                    .map(|s| s.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Contacts => match row {
                RowRef::Contact(idx) => w
                    .first_contacts
                    .get(*idx)
                    .map(|fc| fc.actor_a == aid || fc.actor_b == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Goods => match row {
                RowRef::Good(rid, _) => {
                    w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Clearing => match row {
                RowRef::Clearing(pair_key) => w
                    .clearing_houses
                    .get(pair_key)
                    .map(|ch| ch.actor_a == aid || ch.actor_b == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Futures => match row {
                RowRef::Future(idx) => w
                    .futures_contracts
                    .get(*idx)
                    .map(|fc| fc.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Convoys => match row {
                RowRef::Convoy(idx) => w
                    .trade_convoys
                    .get(*idx)
                    .map(|c| c.seller_actor_id == aid || c.buyer_actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Land => match row {
                RowRef::LandClaim(idx) => w
                    .land_claims
                    .get(*idx)
                    .map(|c| c.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Pioneers => match row {
                RowRef::Pioneer(idx) => w
                    .pioneer_convoys
                    .get(*idx)
                    .map(|c| c.actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Rivers => match row {
                RowRef::River(rid) => {
                    w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Credits => match row {
                RowRef::Credit(idx) => w
                    .bilateral_credits
                    .get(*idx)
                    .map(|c| c.creditor_actor_id == aid || c.debtor_actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Households => match row {
                RowRef::Household(rid) => {
                    w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Disputes => match row {
                RowRef::Dispute(idx) => w
                    .border_disputes
                    .get(*idx)
                    .map(|d| d.actor_a == aid || d.actor_b == aid)
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Mastery => match row {
                RowRef::Mastery { region_id, .. } => {
                    w.graph.region_controller.get(region_id).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Tom => true,
            Collection::Clio => match row {
                RowRef::Clio(actor_id) => *actor_id == aid,
                _ => false,
            },
            Collection::Banks => match row {
                RowRef::Bank(rid) => {
                    w.exchange_houses
                        .get(rid)
                        .map(|h| h.owner_actor == aid)
                        .unwrap_or(false)
                        || w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                }
                _ => false,
            },
            Collection::Edicts => match row {
                RowRef::Edict(idx) => w
                    .civic_edicts
                    .get(*idx)
                    .map(|e| {
                        e.actor_id == aid
                            || w.graph.region_controller.get(&e.region_id).copied().flatten()
                                == Some(aid)
                    })
                    .unwrap_or(false),
                RowRef::Dam(rid) => w
                    .river_dams
                    .get(rid)
                    .map(|d| {
                        d.owner_actor == aid
                            || w.graph.region_controller.get(rid).copied().flatten() == Some(aid)
                    })
                    .unwrap_or(false),
                _ => false,
            },
            Collection::Petitions => match row {
                RowRef::Petition(idx) => w
                    .domestic_petitions
                    .get(*idx)
                    .map(|p| p.target_actor_id == aid)
                    .unwrap_or(false),
                _ => false,
            },
        },
        FilterExpr::BorderAny => match col {
            Collection::Routes => {
                let Some(r) = w.graph.routes.get(&eid) else {
                    return false;
                };
                let a =
                    w.graph.region_controller.get(&r.from_region).copied().flatten() == Some(aid);
                let b = w.graph.region_controller.get(&r.to_region).copied().flatten() == Some(aid);
                a ^ b
            }
            Collection::Regions
            | Collection::Markets
            | Collection::Districts
            | Collection::Biosphere => {
                let own = w.graph.region_controller.get(&eid).copied().flatten() == Some(aid);
                own && w
                    .graph
                    .neighbor_regions(eid)
                    .into_iter()
                    .any(|nb| w.graph.region_controller.get(&nb).copied().flatten() != Some(aid))
            }
            _ => false,
        },
        FilterExpr::Border(target_str) => {
            let Some(ta) = resolve_actor_ref(w, target_str) else {
                return false;
            };
            match col {
                Collection::Routes => {
                    let Some(r) = w.graph.routes.get(&eid) else {
                        return false;
                    };
                    let ca = w.graph.region_controller.get(&r.from_region).copied().flatten();
                    let cb = w.graph.region_controller.get(&r.to_region).copied().flatten();
                    (ca == Some(aid) && cb == Some(ta)) || (cb == Some(aid) && ca == Some(ta))
                }
                Collection::Regions
                | Collection::Markets
                | Collection::Districts
                | Collection::Biosphere => w
                    .graph
                    .neighbor_regions(eid)
                    .into_iter()
                    .any(|nb| w.graph.region_controller.get(&nb).copied().flatten() == Some(ta)),
                _ => false,
            }
        }
        FilterExpr::Symptom(sym) => {
            let norm = canonical_symptom(sym);
            ledger.map(|l| l.has_symptom(ledger_eid, &norm)).unwrap_or(false)
        }
        FilterExpr::Contradicted(field_opt) => {
            let Some(l) = ledger else {
                return false;
            };
            if let Some(f) = field_opt {
                l.is_contradicted(ledger_eid, &canonical_metric(f))
            } else {
                l.contradictions.iter().any(|c| c.entity_id == ledger_eid)
                    || l.entities
                        .get(&ledger_eid)
                        .map(|eb| {
                            eb.fields
                                .values()
                                .any(|r| r.audit_status == AuditStatus::Contradicted)
                        })
                        .unwrap_or(false)
            }
        }
        FilterExpr::Unknown(field) => {
            let key = canonical_metric(field);
            ledger.and_then(|l| l.get_field(ledger_eid, &key)).is_none()
        }
        FilterExpr::BoolFlag(flag) => get_field_value(w, aid, col, row, flag)
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        FilterExpr::Compare { metric, op, value } => {
            let Some(actual) = get_field_value(w, aid, col, row, metric) else {
                return false;
            };
            compare_field(&actual, *op, value)
        }
    }
}

fn resolve_actor_ref(w: &WorldState, raw: &str) -> Option<ActorId> {
    if let Some(eid) = parse_entity_str(raw) {
        if w.graph.actors.contains_key(&eid) {
            return Some(eid);
        }
    }
    let q = raw.trim().to_ascii_lowercase();
    w.graph
        .actors
        .values()
        .find(|a| a.name.to_ascii_lowercase() == q)
        .or_else(|| {
            w.graph
                .actors
                .values()
                .find(|a| a.name.to_ascii_lowercase().contains(&q))
        })
        .map(|a| a.id)
}

fn compare_field(actual: &FieldValue, op: CompOp, rhs: &ValueLit) -> bool {
    if let (Some(a), Some(b)) = (actual.as_f64(), rhs.as_f64()) {
        return match op {
            CompOp::Lt => a < b,
            CompOp::Le => a <= b,
            CompOp::Gt => a > b,
            CompOp::Ge => a >= b,
            CompOp::Eq => (a - b).abs() < 1e-6,
            CompOp::Ne => (a - b).abs() >= 1e-6,
        };
    }
    if let Some(a_eid) = actual.as_entity() {
        let b_eid = match rhs {
            ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
            ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
            _ => None,
        };
        if let Some(b) = b_eid {
            return match op {
                CompOp::Eq => a_eid == b,
                CompOp::Ne => a_eid != b,
                _ => false,
            };
        }
    }
    if let (Some(a), ValueLit::Bool(b)) = (actual.as_bool(), rhs) {
        return match op {
            CompOp::Eq => a == *b,
            CompOp::Ne => a != *b,
            _ => false,
        };
    }
    if let (Some(a), Some(b)) = (actual.as_str(), rhs.as_str()) {
        return match op {
            CompOp::Eq => a.eq_ignore_ascii_case(b),
            CompOp::Ne => !a.eq_ignore_ascii_case(b),
            _ => false,
        };
    }
    false
}

fn default_fields(col: Collection) -> &'static [&'static str] {
    match col {
        Collection::Regions => &["id", "name", "ctrl", "food_d", "unr", "sym", "ep"],
        Collection::Sites => &["id", "name", "region", "kind", "integrity"],
        Collection::Routes => &["id", "name", "from", "to", "kind", "ticks", "haz"],
        Collection::Caravans => &["id", "owner", "loc", "dest", "cargo"],
        Collection::Armies => &["id", "name", "owner", "loc", "str", "mor", "food"],
        Collection::Couriers => &["id", "from", "tick", "read", "seal", "subj"],
        Collection::Officials => &["id", "name", "office", "region", "loy"],
        Collection::Estates => &["id", "region", "kind", "inf", "loy", "wealth", "unr"],
        Collection::Archives => &["id", "site", "region", "entries", "slots", "clarity"],
        Collection::Pops => &["region", "prof", "creed", "sz", "surv", "mil", "lit", "wealth"],
        Collection::Markets => &["id", "name", "$food", "$water", "$salvage", "$spores", "inf", "ep"],
        Collection::Currency => &[
            "actor", "code", "treasury", "reserves", "supply", "purity", "fx", "inf", "debt",
            "frozen",
        ],
        Collection::Districts => &[
            "region", "name", "charter", "roads", "canals", "buildings", "building",
        ],
        Collection::Fsms => &["name", "init", "transitions", "triggers", "states"],
        Collection::Biosphere => &[
            "id",
            "name",
            "crops",
            "reeds",
            "mycelia",
            "pathogens",
            "pop",
            "sick",
            "mood",
        ],
        Collection::Seams => &[
            "id",
            "name",
            "kind",
            "x",
            "y",
            "tiles",
            "richness",
            "region",
            "claimed_by",
            "depth",
        ],
        Collection::Herds => &["id", "species", "count", "x", "y", "owner"],
        Collection::Workplaces => &[
            "id",
            "name",
            "kind",
            "region",
            "workers",
            "max_workers",
            "wage",
            "output",
            "output_stock",
            "produced",
            "skill",
            "stall_reason",
        ],
        Collection::Skills => &[
            "id",
            "code",
            "name",
            "title",
            "aptitude",
            "origin",
            "practitioners",
            "tick",
        ],
        Collection::Techs => &[
            "id",
            "code",
            "name",
            "domain",
            "watts",
            "grid_watts",
            "eff",
            "rel",
            "rolling",
            "skill",
            "inventor",
            "region",
            "adopted",
            "codex",
        ],
        Collection::Grids => &[
            "region",
            "conductor",
            "gen_w",
            "use_w",
            "loss_w",
            "powered",
            "poles",
        ],
        Collection::Ideologies => &[
            "region",
            "ethos",
            "commons_guild",
            "eco_ind",
            "open_secret",
            "auto_state",
            "weariness",
            "tension",
            "drift",
        ],
        Collection::Levies => &[
            "id", "name", "actor", "home", "target", "status", "members", "gear", "supply",
            "morale", "strength", "x", "y",
        ],
        Collection::Supplies => &[
            "id",
            "levy",
            "actor",
            "origin",
            "mode",
            "rations",
            "returning",
            "intercepted",
            "x",
            "y",
        ],
        Collection::Scouts => &["id", "region", "x", "y", "tx", "ty", "status", "discoveries"],
        Collection::Contacts => &["actor_a", "actor_b", "tick", "x", "y", "region", "summary"],
        Collection::Goods => &[
            "region",
            "commodity",
            "stock",
            "spot",
            "bid",
            "ask",
            "trend",
            "supply",
            "demand",
        ],
        Collection::Clearing => &[
            "pair",
            "actor_a",
            "actor_b",
            "gross_ab",
            "gross_ba",
            "net_a",
            "fx_ab",
            "shipments",
            "tariffs",
        ],
        Collection::Futures => &[
            "id",
            "actor",
            "region",
            "commodity",
            "side",
            "qty",
            "strike",
            "maturity",
            "settled",
            "pnl",
        ],
        Collection::Convoys => &[
            "id",
            "commodity",
            "qty",
            "from",
            "to",
            "seller",
            "buyer",
            "mode",
            "state",
        ],
        Collection::Land => &[
            "id",
            "actor",
            "name",
            "x",
            "y",
            "radius",
            "contested",
            "rival",
        ],
        Collection::Pioneers => &[
            "id",
            "actor",
            "kind",
            "name",
            "from",
            "x",
            "y",
            "tx",
            "ty",
            "settlers",
            "timber",
            "stone",
            "tools",
            "food",
        ],
        Collection::Rivers => &[
            "region",
            "river",
            "pos_pct",
            "flow",
            "effluent",
            "draw",
            "pathogen",
            "tenure",
        ],
        Collection::Credits => &[
            "id",
            "creditor",
            "debtor",
            "principal",
            "limit",
            "rate",
            "due",
            "frozen",
            "defaulted",
        ],
        Collection::Households => &[
            "region",
            "avg_wage",
            "wages",
            "spending",
            "tax",
            "savings",
            "strikes",
            "drain_out",
            "drain_in",
        ],
        Collection::Policies => &["name", "priority", "cooldown", "created", "source"],
        Collection::Disputes => &[
            "id", "actor_a", "actor_b", "claim_a", "claim_b", "overlap", "tension", "age", "x", "y",
        ],
        Collection::Mastery => &["region", "skill", "name", "practitioners", "max_lvl", "avg_lvl"],
        Collection::Tom => &[
            "rival",
            "name",
            "trust",
            "kept",
            "broken",
            "lies",
            "needs",
            "hypothesis",
        ],
        Collection::Clio => &[
            "actor",
            "name",
            "phase",
            "psi",
            "eor",
            "aspirants",
            "positions",
            "counter_elites",
            "real_wage",
            "fiscal_stress",
        ],
        Collection::Banks => &[
            "region",
            "name",
            "owner",
            "reserve",
            "deposits",
            "loans",
            "rate",
            "run_active",
            "founded",
        ],
        Collection::Edicts => &[
            "entry_type",
            "id",
            "region",
            "name",
            "kind",
            "owner",
            "clarity",
            "drifted",
            "note",
        ],
        Collection::Petitions => &[
            "id",
            "tick",
            "region",
            "faction",
            "author",
            "demand",
            "title",
            "acknowledged",
            "body",
        ],
    }
}

fn get_field_value(
    w: &WorldState,
    aid: ActorId,
    col: Collection,
    row: &RowRef,
    raw_field: &str,
) -> Option<FieldValue> {
    let f = raw_field.trim().to_ascii_lowercase();
    let ledger = w.ledgers.get(&aid);
    let eid = row.entity_id();

    match col {
        Collection::Regions => {
            let reg = w.graph.regions.get(&eid)?;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(eid)),
                "name" => Some(FieldValue::Text(reg.name.clone())),
                "basin" | "basin_id" => Some(FieldValue::Int(reg.basin_id as i64)),
                "biome" => Some(FieldValue::Text(reg.biome_tag.clone())),
                "tenure" | "land_tenure" | "rights" => Some(FieldValue::Text(
                    w.region_tenure
                        .get(&eid)
                        .copied()
                        .unwrap_or_default()
                        .code()
                        .to_string(),
                )),
                "coords" => Some(FieldValue::Text(format!("{},{}", reg.coords.0, reg.coords.1))),
                "ctrl" | "controller" | "owner" => w
                    .graph
                    .region_controller
                    .get(&eid)
                    .copied()
                    .flatten()
                    .map(FieldValue::Entity),
                "gov" | "governor" => w
                    .graph
                    .office_assignment
                    .get(&(eid, OfficeKind::Governor))
                    .copied()
                    .map(FieldValue::Entity),
                "age" | "report_age" => ledger
                    .and_then(|l| l.max_report_age(eid, w.tick))
                    .map(|a| FieldValue::Int(a as i64)),
                "ep" => ledger
                    .and_then(|l| l.entities.get(&eid))
                    .and_then(|b| b.fields.get("stocks.food").or_else(|| b.fields.values().next()))
                    .map(|r| FieldValue::Text(r.ep_stamp(w.tick))),
                "sym" | "symptoms" => {
                    let syms: Vec<String> = ledger
                        .and_then(|l| l.entities.get(&eid))
                        .map(|b| {
                            b.symptoms
                                .keys()
                                .map(|s| s.strip_prefix("sym:").unwrap_or(s).to_string())
                                .collect()
                        })
                        .unwrap_or_default();
                    if syms.is_empty() {
                        None
                    } else {
                        Some(FieldValue::Text(syms.join(",")))
                    }
                }
                "contra" => {
                    let cnt = ledger
                        .map(|l| l.contradictions.iter().filter(|c| c.entity_id == eid).count())
                        .unwrap_or(0);
                    Some(FieldValue::Int(cnt as i64))
                }
                "loy" | "loyalty" | "estate.loyalty" => {
                    if let Some(rec) = ledger.and_then(|l| l.get_field(eid, "estate.loyalty")) {
                        return Some(rec.value.clone());
                    }
                    // For controlled regions, court estate loyalty is already visible via `silt court estates`.
                    if w.graph.region_controller.get(&eid).copied().flatten() == Some(aid) {
                        let (sum, cnt) = w.graph.estates.values().filter(|e| e.region_id == eid).fold(
                            (0.0, 0usize),
                            |(s, c), e| (s + e.loyalty, c + 1),
                        );
                        if cnt > 0 {
                            return Some(FieldValue::Float(sum / cnt as f64));
                        }
                    }
                    None
                }
                _ => {
                    let key = canonical_metric(&f);
                    ledger
                        .and_then(|l| l.get_field(eid, &key))
                        .map(|r| r.value.clone())
                }
            }
        }
        Collection::Sites => {
            let s = w.graph.sites.get(&eid)?;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(s.id)),
                "name" => Some(FieldValue::Text(s.name.clone())),
                "region" | "region_id" => Some(FieldValue::Entity(s.region_id)),
                "kind" | "site_kind" => Some(FieldValue::Text(format!("{:?}", s.site_kind))),
                "tier" => Some(FieldValue::Int(s.tier as i64)),
                "integrity" | "int" => Some(FieldValue::Float(s.integrity)),
                "ctrl" | "owner" => w
                    .graph
                    .site_controller
                    .get(&eid)
                    .copied()
                    .flatten()
                    .map(FieldValue::Entity),
                _ => ledger
                    .and_then(|l| l.get_field(eid, &canonical_metric(&f)))
                    .map(|r| r.value.clone()),
            }
        }
        Collection::Routes => {
            let r = w.graph.routes.get(&eid)?;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(r.id)),
                "name" => Some(FieldValue::Text(r.name.clone())),
                "from" | "from_region" => Some(FieldValue::Entity(r.from_region)),
                "to" | "to_region" => Some(FieldValue::Entity(r.to_region)),
                "kind" | "route_kind" => Some(FieldValue::Text(format!("{:?}", r.route_kind))),
                "ticks" | "travel" | "base_travel_ticks" => {
                    Some(FieldValue::Int(r.base_travel_ticks as i64))
                }
                "haz" | "hazard" | "route_hazard" => ledger
                    .and_then(|l| l.get_field(r.id, "route_hazard"))
                    .map(|rec| rec.value.clone()),
                "ep" => ledger
                    .and_then(|l| l.get_field(r.id, "route_hazard"))
                    .map(|rec| FieldValue::Text(rec.ep_stamp(w.tick))),
                _ => ledger
                    .and_then(|l| l.get_field(r.id, &canonical_metric(&f)))
                    .map(|rec| rec.value.clone()),
            }
        }
        Collection::Caravans => {
            let c = w.graph.caravans.get(&eid)?;
            let is_own = c.owner_actor_id == aid;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(c.id)),
                "owner" => Some(FieldValue::Entity(c.owner_actor_id)),
                "loc" | "location" => {
                    if is_own {
                        Some(FieldValue::Text(format_loc(&c.location)))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(c.id, "location_region"))
                            .map(|r| r.value.clone())
                    }
                }
                "region" => {
                    if is_own {
                        Some(FieldValue::Entity(c.location.current_region()))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(c.id, "location_region"))
                            .map(|r| r.value.clone())
                    }
                }
                "dest" | "dest_site" => {
                    if is_own {
                        Some(FieldValue::Entity(c.dest_site_id))
                    } else {
                        None
                    }
                }
                "cargo" => {
                    if is_own {
                        // Declared cargo manifest ONLY (never leak smuggled cargo!)
                        let items: Vec<String> = c
                            .declared_cargo
                            .iter()
                            .map(|(k, v)| format!("{k}:{v}"))
                            .collect();
                        Some(FieldValue::Text(items.join(",")))
                    } else {
                        None
                    }
                }
                "food" | "water" | "salvage" | "salv" | "spores" => {
                    if is_own {
                        let rk = ResourceKind::parse(if f == "salv" { "salvage" } else { &f })?;
                        Some(FieldValue::Int(
                            c.declared_cargo.get(&rk).copied().unwrap_or(0),
                        ))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        Collection::Armies => {
            let a = w.graph.armies.get(&eid)?;
            let is_own = a.owner_actor_id == aid;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(a.id)),
                "name" => Some(FieldValue::Text(a.name.clone())),
                "owner" => Some(FieldValue::Entity(a.owner_actor_id)),
                "loc" | "location" => {
                    if is_own {
                        Some(FieldValue::Text(format_loc(&a.location)))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(a.id, "location_region"))
                            .map(|r| r.value.clone())
                    }
                }
                "region" => {
                    if is_own {
                        Some(FieldValue::Entity(a.location.current_region()))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(a.id, "location_region"))
                            .map(|r| r.value.clone())
                    }
                }
                "str" | "strength" | "army.strength" => {
                    if is_own {
                        Some(FieldValue::Int(a.strength))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(a.id, "army.strength"))
                            .map(|r| r.value.clone())
                    }
                }
                "mor" | "morale" | "army.morale" => {
                    if is_own {
                        Some(FieldValue::Float(a.morale))
                    } else {
                        ledger
                            .and_then(|l| l.get_field(a.id, "army.morale"))
                            .map(|r| r.value.clone())
                    }
                }
                "food" | "food_supply" => {
                    if is_own {
                        Some(FieldValue::Int(a.food_supply))
                    } else {
                        None
                    }
                }
                "water" | "water_supply" => {
                    if is_own {
                        Some(FieldValue::Int(a.water_supply))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        Collection::Couriers => {
            let c = ledger?.courier_inbox.iter().find(|c| c.courier_id == eid)?;
            // Strictly redact true_sender / original_body / tampered!
            match f.as_str() {
                "id" => Some(FieldValue::Entity(c.courier_id)),
                "from" | "sender" => Some(FieldValue::Entity(c.payload.claimed_sender)),
                "tick" => Some(FieldValue::Int(c.delivered_tick as i64)),
                "read" => Some(FieldValue::Bool(c.read)),
                "unread" => Some(FieldValue::Bool(!c.read)),
                "intercepted" => Some(FieldValue::Bool(c.intercepted_copy)),
                "seal" => Some(FieldValue::Text(format!("{:?}", c.payload.seal_integrity))),
                "subj" | "subject" => Some(FieldValue::Text(sanitize_tsv(&c.payload.subject))),
                "body" => Some(FieldValue::Text(sanitize_tsv(&c.payload.body))),
                "attach" => c
                    .payload
                    .attached_treatise
                    .as_ref()
                    .map(|t| FieldValue::Text(t.entry_id.clone())),
                _ => None,
            }
        }
        Collection::Officials => {
            let c = w.graph.characters.get(&eid)?;
            if c.home_actor_id != aid || !c.alive {
                return None;
            }
            // Never leak plotting_coup, greed, ambition, audit_fear, secret stashes,
            // secret Vendetta edges, or true loyalty!
            let perceived_loy = if c.plotting_coup {
                (c.loyalty + 0.25).min(0.85)
            } else {
                c.loyalty
            };
            match f.as_str() {
                "id" => Some(FieldValue::Entity(c.id)),
                "name" => Some(FieldValue::Text(c.name.clone())),
                "office" => Some(FieldValue::Text(format!("{:?}", c.office))),
                "region" | "location" => Some(FieldValue::Entity(c.location_region_id)),
                "loy" | "loyalty" | "perceived_loyalty" | "estate.loyalty" => {
                    Some(FieldValue::Float(perceived_loy))
                }
                "alive" => Some(FieldValue::Bool(c.alive)),
                "mem" | "memory" => {
                    let latest = c
                        .memories
                        .iter()
                        .rev()
                        .find(|m| {
                            matches!(
                                m.kind,
                                MemoryKind::WitnessedPurge
                                    | MemoryKind::WasAudited
                                    | MemoryKind::ReceivedPatronage
                                    | MemoryKind::SurvivedFamine
                                    | MemoryKind::LostKin
                            )
                        })
                        .map(|m| m.summary.clone())
                        .unwrap_or_else(|| "-".to_string());
                    Some(FieldValue::Text(latest))
                }
                "kin" => {
                    let mut kin_ids = BTreeSet::new();
                    for e in &w.graph.relationships {
                        if matches!(e.kind, RelationKind::Kin | RelationKind::Protege) {
                            if e.from == c.id && e.to != c.id {
                                kin_ids.insert(e.to);
                            } else if e.to == c.id && e.from != c.id {
                                kin_ids.insert(e.from);
                            }
                        }
                    }
                    let names: Vec<String> = kin_ids
                        .into_iter()
                        .filter_map(|oid| w.graph.characters.get(&oid).map(|ch| ch.name.clone()))
                        .collect();
                    let rendered = if names.is_empty() {
                        "-".to_string()
                    } else {
                        names.join(",")
                    };
                    Some(FieldValue::Text(rendered))
                }
                _ => None,
            }
        }
        Collection::Estates => {
            let e = w.graph.estates.get(&eid)?;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(e.id)),
                "region" | "region_id" => Some(FieldValue::Entity(e.region_id)),
                "kind" | "estate_kind" => Some(FieldValue::Text(e.estate_kind.as_str().into())),
                "inf" | "influence" | "estate.influence" => Some(FieldValue::Float(e.influence)),
                "loy" | "loyalty" | "estate.loyalty" => Some(FieldValue::Float(e.loyalty)),
                "wealth" => Some(FieldValue::Int(e.wealth)),
                "unr" | "unrest" => Some(FieldValue::Float(e.unrest)),
                _ => None,
            }
        }
        Collection::Archives => {
            let a = w.graph.archives.get(&eid)?;
            match f.as_str() {
                "id" => Some(FieldValue::Entity(a.id)),
                "site" | "site_id" => Some(FieldValue::Entity(a.site_id)),
                "region" | "region_id" => Some(FieldValue::Entity(a.region_id)),
                "entries" => Some(FieldValue::Int(a.entries.len() as i64)),
                "slots" | "capacity" => Some(FieldValue::Int(a.capacity_slots as i64)),
                "clarity" | "archive_clarity" => {
                    let avg = if a.entries.is_empty() {
                        1.0
                    } else {
                        a.entries.values().map(|e| e.clarity).sum::<f64>()
                            / (a.entries.len() as f64)
                    };
                    Some(FieldValue::Float(avg))
                }
                "ids" => {
                    let keys: Vec<&str> = a.entries.keys().map(|k| k.as_str()).collect();
                    Some(FieldValue::Text(keys.join(",")))
                }
                _ => None,
            }
        }
        Collection::Pops => {
            let RowRef::Pop { site_id, idx } = row else {
                return None;
            };
            let c = w.pops.get(site_id)?.get(*idx)?;
            match f.as_str() {
                "id" | "site" | "site_id" => Some(FieldValue::Entity(c.site_id)),
                "region" | "region_id" => Some(FieldValue::Entity(c.region_id)),
                "name" => w
                    .graph
                    .regions
                    .get(&c.region_id)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "prof" | "profession" => Some(FieldValue::Text(c.profession.as_str().into())),
                "estate" => Some(FieldValue::Text(c.profession.estate_kind().as_str().into())),
                "creed" => Some(FieldValue::Text(c.creed.clone())),
                "sz" | "size" => Some(FieldValue::Int(c.size)),
                "surv" | "need_survival" | "survival" => Some(FieldValue::Float(c.need_survival)),
                "everyday" | "need_everyday" => Some(FieldValue::Float(c.need_everyday)),
                "status" | "need_status" => Some(FieldValue::Float(c.need_status)),
                "mil" | "militancy" => Some(FieldValue::Float(c.militancy)),
                "lit" | "literacy" => Some(FieldValue::Float(c.literacy)),
                "health" | "hp" => Some(FieldValue::Float(c.health)),
                "wealth" => Some(FieldValue::Float(c.wealth)),
                _ => None,
            }
        }
        Collection::Markets => {
            let reg = w.graph.regions.get(&eid)?;
            let is_own = w.graph.region_controller.get(&eid).copied().flatten() == Some(aid);
            let site_mkt = w
                .graph
                .region_primary_site(eid)
                .and_then(|sid| w.markets.get(&sid));
            // Strictly use EpistemicLedger reported prices when present; fallback to official_prices
            // (never raw street prices!) for owned regions so Official-vs-Street Price Fog is preserved.
            let reported_price = |ledger_key: &str, rk: ResourceKind| -> Option<FieldValue> {
                if let Some(rec) = ledger.and_then(|l| l.get_field(eid, ledger_key)) {
                    return Some(rec.value.clone());
                }
                if is_own {
                    if let Some(p) = site_mkt.and_then(|m| m.official_prices.get(&rk)).copied() {
                        return Some(FieldValue::Float(p));
                    }
                }
                None
            };
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(eid)),
                "name" => Some(FieldValue::Text(reg.name.clone())),
                "food" | "$food" | "food_price" | "market.food_price" => {
                    reported_price("market.food_price", ResourceKind::Food)
                }
                "water" | "$water" | "water_price" | "market.water_price" => {
                    reported_price("market.water_price", ResourceKind::Water)
                }
                "salvage" | "$salvage" | "salv" | "$salv" | "salvage_price"
                | "market.salvage_price" => {
                    reported_price("market.salvage_price", ResourceKind::Salvage)
                }
                "spores" | "$spores" | "spores_price" | "market.spores_price" => {
                    reported_price("market.spores_price", ResourceKind::Spores)
                }
                "inf" | "inflation" | "market.inflation" => ledger
                    .and_then(|l| l.get_field(eid, "market.inflation"))
                    .map(|r| r.value.clone())
                    .or_else(|| {
                        if is_own {
                            site_mkt.map(|m| FieldValue::Float(m.inflation_ema))
                        } else {
                            None
                        }
                    }),
                "ep" => ledger
                    .and_then(|l| l.get_field(eid, "market.food_price"))
                    .map(|r| FieldValue::Text(r.ep_stamp(w.tick))),
                _ => ledger
                    .and_then(|l| l.get_field(eid, &canonical_metric(&f)))
                    .map(|r| r.value.clone()),
            }
        }
        Collection::Currency => {
            let cur = w.currencies.get(&eid);
            let debt_total: f64 = w
                .debts
                .iter()
                .filter(|d| d.debtor_actor_id == eid && !d.defaulted)
                .map(|d| d.principal)
                .sum();
            match f.as_str() {
                "id" | "actor" | "actor_id" => Some(FieldValue::Entity(eid)),
                "name" | "actor_name" => w
                    .graph
                    .actors
                    .get(&eid)
                    .map(|a| FieldValue::Text(a.name.clone())),
                "code" => cur.map(|c| FieldValue::Text(c.code.clone())),
                "treasury" | "treasury_coin" | "coin" => {
                    cur.map(|c| FieldValue::Float(c.treasury_coin))
                }
                "reserves" | "salvage_reserves" => {
                    cur.map(|c| FieldValue::Float(c.salvage_reserves))
                }
                "supply" | "money_supply" => cur.map(|c| FieldValue::Float(c.money_supply)),
                "purity" | "pur" => cur.map(|c| FieldValue::Float(c.purity)),
                "fx" | "fx_vs_salvage" => cur.map(|c| FieldValue::Float(c.fx_vs_salvage)),
                "inf" | "inflation" | "inflation_rate" => {
                    cur.map(|c| FieldValue::Float(c.inflation_rate))
                }
                "debase" | "debase_count" => cur.map(|c| FieldValue::Int(c.debase_count as i64)),
                "debt" | "debt_total" => Some(FieldValue::Float(debt_total)),
                "frozen" => Some(FieldValue::Bool(
                    cur.map(|c| c.credit_frozen_until > w.tick).unwrap_or(false),
                )),
                "frozen_until" | "credit_frozen_until" => {
                    cur.map(|c| FieldValue::Int(c.credit_frozen_until as i64))
                }
                "reserve" | "is_reserve" => Some(FieldValue::Bool(
                    w.reserve_currency_actor == Some(eid),
                )),
                _ => None,
            }
        }
        Collection::Districts => {
            let reg = w.graph.regions.get(&eid)?;
            let grid = w.districts.get(&eid);
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(eid)),
                "name" => Some(FieldValue::Text(reg.name.clone())),
                "charter" => {
                    let mode = match grid.map(|g| g.charter).unwrap_or_default() {
                        UrbanCharter::OrganicSprawl => "organic",
                        UrbanCharter::PlannedGrid => "planned",
                    };
                    Some(FieldValue::Text(mode.to_string()))
                }
                "roads" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Road))
                        .unwrap_or(0) as i64,
                )),
                "canals" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Canal))
                        .unwrap_or(0) as i64,
                )),
                "farms" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::FarmTerrace))
                        .unwrap_or(0) as i64,
                )),
                "quarries" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Quarry))
                        .unwrap_or(0) as i64,
                )),
                "bazaars" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Bazaar))
                        .unwrap_or(0) as i64,
                )),
                "tenements" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Tenement))
                        .unwrap_or(0) as i64,
                )),
                "granaries" => Some(FieldValue::Int(
                    grid.map(|g| g.count_completed(DistrictTileKind::Granary))
                        .unwrap_or(0) as i64,
                )),
                "buildings" => {
                    let cnt = grid
                        .map(|g| {
                            g.cells
                                .iter()
                                .filter(|c| {
                                    c.is_complete()
                                        && !matches!(
                                            c.kind,
                                            DistrictTileKind::Road
                                                | DistrictTileKind::Canal
                                                | DistrictTileKind::Ruin
                                        )
                                })
                                .count()
                        })
                        .unwrap_or(0);
                    Some(FieldValue::Int(cnt as i64))
                }
                "building" | "under_construction" => Some(FieldValue::Int(
                    grid.map(|g| g.active_construction_count()).unwrap_or(0) as i64,
                )),
                _ => None,
            }
        }
        Collection::Fsms => {
            let RowRef::Fsm { actor_id, idx } = row else {
                return None;
            };
            let fsm = w.actor_fsms.get(actor_id)?.get(*idx)?;
            match f.as_str() {
                "name" | "id" => Some(FieldValue::Text(fsm.name.clone())),
                "init" | "init_state" => Some(FieldValue::Text(fsm.init_state.clone())),
                "transitions" | "rules" => Some(FieldValue::Int(fsm.transitions.len() as i64)),
                "triggers" | "trigger_count" => Some(FieldValue::Int(fsm.trigger_count as i64)),
                "last_fired" | "last_fired_tick" => {
                    Some(FieldValue::Int(fsm.last_fired_tick as i64))
                }
                "created" | "created_tick" => Some(FieldValue::Int(fsm.created_tick as i64)),
                "states" => {
                    if fsm.entity_states.is_empty() {
                        Some(FieldValue::Text("-".into()))
                    } else {
                        let rendered: Vec<String> = fsm
                            .entity_states
                            .iter()
                            .map(|(k, v)| format!("{k}:{v}"))
                            .collect();
                        Some(FieldValue::Text(rendered.join(",")))
                    }
                }
                "source" => Some(FieldValue::Text(fsm.source.clone())),
                _ => None,
            }
        }
        Collection::Biosphere => {
            let reg = w.graph.regions.get(&eid)?;
            let is_own = w.graph.region_controller.get(&eid).copied().flatten() == Some(aid);
            let bio_metric = |key: &str| -> Option<FieldValue> {
                if let Some(rec) = ledger.and_then(|l| l.get_field(eid, key)) {
                    return Some(rec.value.clone());
                }
                if is_own {
                    return w.truth.get_measured(eid, key).cloned();
                }
                None
            };
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(eid)),
                "name" => Some(FieldValue::Text(reg.name.clone())),
                "crops" | "crops_ripe" | "bio.crops_ripe" => bio_metric("bio.crops_ripe"),
                "reeds" | "reed_cells" | "bio.reed_cells" => bio_metric("bio.reed_cells"),
                "mycelia" | "mycelia_cells" | "bio.mycelia_cells" => {
                    bio_metric("bio.mycelia_cells")
                }
                "pathogens" | "pathogen_cells" | "bio.pathogen_cells" => {
                    bio_metric("bio.pathogen_cells")
                }
                "pop" | "people" | "citizens" | "people.count" => bio_metric("people.count"),
                "sick" | "people.sick" => bio_metric("people.sick"),
                "mood" | "avg_mood" | "people.avg_mood" => bio_metric("people.avg_mood"),
                "building" | "people.building" => bio_metric("people.building"),
                "ep" => ledger
                    .and_then(|l| {
                        l.get_field(eid, "people.count")
                            .or_else(|| l.get_field(eid, "bio.crops_ripe"))
                    })
                    .map(|r| FieldValue::Text(r.ep_stamp(w.tick))),
                _ => ledger
                    .and_then(|l| l.get_field(eid, &canonical_metric(&f)))
                    .map(|r| r.value.clone()),
            }
        }
        Collection::Seams => {
            let RowRef::Seam { idx, .. } = row else {
                return None;
            };
            let s = w.worldmap.seams.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(s.id as i64)),
                "name" => Some(FieldValue::Text(s.name.clone())),
                "kind" | "kind_name" => Some(FieldValue::Text(s.kind_name().to_string())),
                "kind_id" => Some(FieldValue::Int(s.kind as i64)),
                "x" => Some(FieldValue::Int(s.x as i64)),
                "y" => Some(FieldValue::Int(s.y as i64)),
                "tiles" => Some(FieldValue::Int(s.tiles as i64)),
                "richness" | "richness_total" => Some(FieldValue::Int(s.richness_total as i64)),
                "region" | "region_id" | "nearest_region" => {
                    s.nearest_region.map(FieldValue::Entity)
                }
                "claimed_by" | "claimed_by_actor" | "owner" => {
                    s.claimed_by_actor.map(FieldValue::Entity)
                }
                "claimed_region" => s.claimed_region.map(FieldValue::Entity),
                "depth" | "deep_prospects" => Some(FieldValue::Int(s.deep_prospects as i64)),
                _ => None,
            }
        }
        Collection::Herds => {
            let RowRef::Herd { idx, .. } = row else {
                return None;
            };
            let h = w.worldmap.herds.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(h.id as i64)),
                "species" | "species_name" => Some(FieldValue::Text(h.species_name().to_string())),
                "species_id" => Some(FieldValue::Int(h.species as i64)),
                "count" => Some(FieldValue::Int(h.count as i64)),
                "x" => Some(FieldValue::Float(h.x as f64)),
                "y" => Some(FieldValue::Float(h.y as f64)),
                "home_x" => Some(FieldValue::Int(h.home_x as i64)),
                "home_y" => Some(FieldValue::Int(h.home_y as i64)),
                "owner" | "domesticated_by" => h.domesticated_by.map(FieldValue::Entity),
                _ => None,
            }
        }
        Collection::Workplaces => {
            let RowRef::Workplace { idx, .. } = row else {
                return None;
            };
            let wp = w.workplaces.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(wp.id as i64)),
                "name" => Some(FieldValue::Text(wp.name.clone())),
                "kind" | "kind_label" => Some(FieldValue::Text(wp.kind.label().to_string())),
                "region" | "region_id" => Some(FieldValue::Entity(wp.region_id)),
                "owner" | "owner_actor" => wp.owner_actor.map(FieldValue::Entity),
                "x" => Some(FieldValue::Int(wp.x as i64)),
                "y" => Some(FieldValue::Int(wp.y as i64)),
                "workers" | "worker_count" => Some(FieldValue::Int(wp.worker_ids.len() as i64)),
                "max_workers" | "cap" => Some(FieldValue::Int(wp.max_workers as i64)),
                "wage" | "wage_offer" => Some(FieldValue::Int(wp.wage_offer as i64)),
                "input" | "input_item" => wp.input_item.clone().map(FieldValue::Text),
                "input_stock" => Some(FieldValue::Int(wp.input_stock as i64)),
                "output" | "output_item" => Some(FieldValue::Text(wp.output_item.clone())),
                "output_stock" | "stock" => Some(FieldValue::Int(wp.output_stock as i64)),
                "output_per_shift" => Some(FieldValue::Int(wp.output_per_shift as i64)),
                "produced" | "total_produced" => Some(FieldValue::Int(wp.total_produced as i64)),
                "skill" | "primary_skill" => {
                    let label = w
                        .skill_registry
                        .get(wp.primary_skill_id)
                        .map(|s| s.code.clone())
                        .unwrap_or_else(|| wp.primary_skill_id.to_string());
                    Some(FieldValue::Text(label))
                }
                "skill_id" | "primary_skill_id" => {
                    Some(FieldValue::Int(wp.primary_skill_id as i64))
                }
                "tech" | "active_tech" => wp.active_tech_name.clone().map(FieldValue::Text),
                "striking" | "on_strike" => Some(FieldValue::Bool(wp.striking_until_tick > w.tick)),
                "striking_until" | "striking_until_tick" => {
                    Some(FieldValue::Int(wp.striking_until_tick as i64))
                }
                "stall_reason" | "stall" => {
                    if wp.striking_until_tick > w.tick {
                        Some(FieldValue::Text("on_strike".into()))
                    } else if let Some(reason) = w
                        .region_inventories
                        .get(&wp.region_id)
                        .and_then(|inv| {
                            let prefix = format!("{}: ", wp.name);
                            inv.stalled_workplaces
                                .iter()
                                .find_map(|s| s.strip_prefix(&prefix).map(|r| r.to_string()))
                        })
                    {
                        Some(FieldValue::Text(reason))
                    } else if wp.worker_ids.is_empty() {
                        Some(FieldValue::Text("no_workers".into()))
                    } else if let Some(last) = wp.recent_log.last() {
                        let lower = last.to_ascii_lowercase();
                        if lower.contains("stalled")
                            || lower.contains("strike")
                            || lower.contains("missing")
                            || lower.contains("starved")
                        {
                            let detail = last
                                .split_once(": ")
                                .map(|(_, rhs)| rhs)
                                .unwrap_or(last.as_str());
                            Some(FieldValue::Text(detail.to_string()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        Collection::Skills => {
            let RowRef::Skill { idx, .. } = row else {
                return None;
            };
            let s = w.skill_registry.skills.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(s.id as i64)),
                "code" => Some(FieldValue::Text(s.code.clone())),
                "name" => Some(FieldValue::Text(s.name.clone())),
                "title" | "title_noun" => Some(FieldValue::Text(s.title_noun.clone())),
                "aptitude" | "primary_aptitude" => Some(FieldValue::Text(
                    protocol::skills::aptitude_name(s.primary_aptitude).to_string(),
                )),
                "origin" => Some(FieldValue::Text(format!("{:?}", s.origin))),
                "practitioners" => Some(FieldValue::Int(s.practitioners as i64)),
                "own_practitioners" => {
                    let own_regions: BTreeSet<RegionId> =
                        w.graph.actor_regions(aid).into_iter().collect();
                    let cnt = w
                        .people
                        .iter()
                        .filter(|p| {
                            p.alive && own_regions.contains(&p.region_id) && p.skill_level(s.id) > 0
                        })
                        .count();
                    Some(FieldValue::Int(cnt as i64))
                }
                "own_max" | "max_level" | "max_lvl" => {
                    let own_regions: BTreeSet<RegionId> =
                        w.graph.actor_regions(aid).into_iter().collect();
                    let mx = w
                        .people
                        .iter()
                        .filter(|p| p.alive && own_regions.contains(&p.region_id))
                        .map(|p| p.skill_level(s.id))
                        .max()
                        .unwrap_or(0);
                    Some(FieldValue::Int(mx as i64))
                }
                "tick" | "created_tick" => Some(FieldValue::Int(s.created_tick as i64)),
                _ => None,
            }
        }
        Collection::Techs => {
            let RowRef::Tech(idx) = row else {
                return None;
            };
            let bp = w.tech_blueprints.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(bp.id as i64)),
                "code" => Some(FieldValue::Text(bp.code.clone())),
                "name" => Some(FieldValue::Text(bp.name.clone())),
                "domain" => Some(FieldValue::Text(bp.domain.code().to_string())),
                "domain_label" => Some(FieldValue::Text(bp.domain.label().to_string())),
                "watts" | "power" | "power_watts" => Some(FieldValue::Int(bp.power_watts as i64)),
                "grid_watts" | "grid" => Some(FieldValue::Int(bp.grid_watts as i64)),
                "eff" | "efficiency" | "efficiency_pct" => {
                    Some(FieldValue::Int(bp.efficiency_pct as i64))
                }
                "rel" | "reliability" | "reliability_pct" => {
                    Some(FieldValue::Int(bp.reliability_pct as i64))
                }
                "rolling" | "rolling_factor" | "rolling_factor_x10" => {
                    Some(FieldValue::Int(bp.rolling_factor_x10 as i64))
                }
                "skill" | "minted_skill" | "minted_skill_name" => {
                    Some(FieldValue::Text(bp.minted_skill_name.clone()))
                }
                "skill_id" | "minted_skill_id" => Some(FieldValue::Int(bp.minted_skill_id as i64)),
                "inventor" | "inventor_name" => Some(FieldValue::Text(bp.inventor_name.clone())),
                "region" | "region_id" | "origin_region" | "origin_region_id" => {
                    Some(FieldValue::Entity(bp.origin_region_id))
                }
                "tick" | "discovered_tick" => Some(FieldValue::Int(bp.discovered_tick as i64)),
                "adopted" | "adopted_workplaces" => {
                    Some(FieldValue::Int(bp.adopted_workplaces as i64))
                }
                "codex" | "codex_archive_id" => bp
                    .codex_archive_id
                    .map(|id| FieldValue::Entity(EntityId(id as u64))),
                "couplers" => Some(FieldValue::List(
                    bp.couplers.iter().map(|c| c.label()).collect(),
                )),
                _ => None,
            }
        }
        Collection::Grids => {
            let RowRef::Grid(rid) = row else {
                return None;
            };
            let g = w.power_grids.get(rid)?;
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(g.region_id)),
                "name" => w
                    .graph
                    .regions
                    .get(&g.region_id)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "conductor" | "conductor_mat" => {
                    Some(FieldValue::Text(g.conductor_mat.code().to_string()))
                }
                "conductor_label" => Some(FieldValue::Text(g.conductor_mat.label().to_string())),
                "gen_w" | "generated" | "generated_watts" => {
                    Some(FieldValue::Int(g.generated_watts as i64))
                }
                "use_w" | "consumed" | "consumed_watts" => {
                    Some(FieldValue::Int(g.consumed_watts as i64))
                }
                "loss_w" | "loss" | "line_loss_watts" => {
                    Some(FieldValue::Int(g.line_loss_watts as i64))
                }
                "powered" | "powered_workplaces" => {
                    Some(FieldValue::Int(g.powered_workplaces as i64))
                }
                "poles" | "pole_count" => Some(FieldValue::Int(g.pole_tiles.len() as i64)),
                "links" | "link_count" => Some(FieldValue::Int(g.links.len() as i64)),
                _ => None,
            }
        }
        Collection::Ideologies => {
            let RowRef::Ideology(rid) = row else {
                return None;
            };
            let st = w.region_ideologies.get(rid)?;
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(st.region_id)),
                "name" | "region_name" => w
                    .graph
                    .regions
                    .get(&st.region_id)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "actor" | "actor_id" | "ctrl" | "controller" => w
                    .graph
                    .region_controller
                    .get(&st.region_id)
                    .copied()
                    .flatten()
                    .map(FieldValue::Entity),
                "ethos" | "dominant_ethos" => Some(FieldValue::Text(st.dominant_ethos.clone())),
                "commons_guild" | "commons_vs_guild" => {
                    Some(FieldValue::Int(st.profile.commons_vs_guild as i64))
                }
                "eco_ind" | "ecology_vs_industry" => {
                    Some(FieldValue::Int(st.profile.ecology_vs_industry as i64))
                }
                "open_secret" | "open_vs_secret" => {
                    Some(FieldValue::Int(st.profile.open_vs_secret as i64))
                }
                "auto_state" | "autonomy_vs_state" => {
                    Some(FieldValue::Int(st.profile.autonomy_vs_state as i64))
                }
                "weariness" | "war_weariness" => Some(FieldValue::Int(st.war_weariness as i64)),
                "tension" | "tension_score" => Some(FieldValue::Int(st.tension_score as i64)),
                "drift" | "drift_summary" => Some(FieldValue::Text(st.drift_summary.clone())),
                _ => None,
            }
        }
        Collection::Levies => {
            let RowRef::Levy(idx) = row else {
                return None;
            };
            let l = w.levies.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(l.id as i64)),
                "name" => Some(FieldValue::Text(l.name.clone())),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(l.actor_id)),
                "home" | "home_region" | "home_region_id" => {
                    Some(FieldValue::Entity(l.home_region_id))
                }
                "target" | "target_region" | "target_region_id" => {
                    Some(FieldValue::Entity(l.target_region_id))
                }
                "status" => Some(FieldValue::Text(l.status.code().to_string())),
                "status_label" => Some(FieldValue::Text(l.status.label().to_string())),
                "members" | "member_count" | "size" => {
                    Some(FieldValue::Int(l.member_person_ids.len() as i64))
                }
                "gear" | "gear_tier" => Some(FieldValue::Text(l.gear_tier.code().to_string())),
                "gear_label" => Some(FieldValue::Text(l.gear_label.clone())),
                "gear_units" | "gear_units_crafted" => {
                    Some(FieldValue::Int(l.gear_units_crafted as i64))
                }
                "supply" | "rations" | "supply_rations" => {
                    Some(FieldValue::Int(l.supply_rations as i64))
                }
                "morale" | "mor" => Some(FieldValue::Int(l.morale as i64)),
                "strength" | "str" | "strength_score" => {
                    Some(FieldValue::Int(l.strength_score as i64))
                }
                "x" => Some(FieldValue::Float(l.x as f64)),
                "y" => Some(FieldValue::Float(l.y as f64)),
                "tick" | "created_tick" => Some(FieldValue::Int(l.created_tick as i64)),
                _ => None,
            }
        }
        Collection::Supplies => {
            let RowRef::Supply(idx) = row else {
                return None;
            };
            let s = w.supply_trains.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(s.id as i64)),
                "levy" | "levy_id" => Some(FieldValue::Int(s.levy_id as i64)),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(s.actor_id)),
                "origin" | "origin_region" | "origin_region_id" => {
                    Some(FieldValue::Entity(s.origin_region_id))
                }
                "mode" => Some(FieldValue::Text(s.mode.code().to_string())),
                "mode_label" => Some(FieldValue::Text(s.mode.label().to_string())),
                "rations" | "cargo" | "cargo_rations" => {
                    Some(FieldValue::Int(s.cargo_rations as i64))
                }
                "returning" => Some(FieldValue::Bool(s.returning)),
                "intercepted" => Some(FieldValue::Bool(s.intercepted)),
                "x" => Some(FieldValue::Float(s.x as f64)),
                "y" => Some(FieldValue::Float(s.y as f64)),
                _ => None,
            }
        }
        Collection::Scouts => {
            let RowRef::Scout(idx) = row else {
                return None;
            };
            let s = w.scout_parties.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(s.id as i64)),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(s.actor_id)),
                "region" | "origin" | "origin_region" | "origin_region_id" => {
                    Some(FieldValue::Entity(s.origin_region_id))
                }
                "x" => Some(FieldValue::Float(s.x as f64)),
                "y" => Some(FieldValue::Float(s.y as f64)),
                "tx" | "target_x" => Some(FieldValue::Int(s.target_x as i64)),
                "ty" | "target_y" => Some(FieldValue::Int(s.target_y as i64)),
                "status" => Some(FieldValue::Text(json_to_string_label(&s.status))),
                "ticks" | "ticks_active" => Some(FieldValue::Int(s.ticks_active as i64)),
                "discoveries" | "found" => json_to_field_value(&s.discoveries),
                _ => None,
            }
        }
        Collection::Contacts => {
            let RowRef::Contact(idx) = row else {
                return None;
            };
            let fc = w.first_contacts.get(*idx)?;
            match f.as_str() {
                "actor_a" => Some(FieldValue::Entity(fc.actor_a)),
                "actor_b" => Some(FieldValue::Entity(fc.actor_b)),
                "other" | "partner" => {
                    let other = if fc.actor_a == aid { fc.actor_b } else { fc.actor_a };
                    Some(FieldValue::Entity(other))
                }
                "tick" => Some(FieldValue::Int(fc.tick as i64)),
                "x" => Some(FieldValue::Int(fc.x as i64)),
                "y" => Some(FieldValue::Int(fc.y as i64)),
                "region" | "region_id" | "discovered_region" | "discovered_region_id" => {
                    json_to_opt_entity(&fc.discovered_region_id).map(FieldValue::Entity)
                }
                "summary" => Some(FieldValue::Text(fc.summary.clone())),
                _ => None,
            }
        }
        Collection::Goods => {
            let RowRef::Good(rid, commodity) = row else {
                return None;
            };
            let rid = *rid;
            let commodity = *commodity;
            let inv = w.region_inventories.get(&rid);
            let quote = w.commodity_markets.get(&rid).and_then(|m| m.get(&commodity));
            let stock = inv
                .map(|i| i.get(commodity))
                .or_else(|| quote.map(|q| q.stock))
                .unwrap_or(0);
            let spot = quote
                .map(|q| q.spot_price)
                .unwrap_or_else(|| commodity.base_price());
            let bid = quote.map(|q| q.bid_price).unwrap_or(spot * 0.95);
            let ask = quote.map(|q| q.ask_price).unwrap_or(spot * 1.05);
            match f.as_str() {
                "id" | "region" | "region_id" => Some(FieldValue::Entity(rid)),
                "name" | "region_name" => w
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "commodity" | "good" | "code" => {
                    Some(FieldValue::Text(commodity.code().to_string()))
                }
                "label" => Some(FieldValue::Text(commodity.label().to_string())),
                "stock" | "qty" => Some(FieldValue::Int(stock as i64)),
                "spot" | "price" | "spot_price" => Some(FieldValue::Float(spot)),
                "bid" | "bid_price" => Some(FieldValue::Float(bid)),
                "ask" | "ask_price" => Some(FieldValue::Float(ask)),
                "trend" | "trend_pct" | "price_trend_pct" => {
                    Some(FieldValue::Float(quote.map(|q| q.price_trend_pct).unwrap_or(0.0)))
                }
                "supply" | "supply_per_cycle" => Some(FieldValue::Int(
                    quote.map(|q| q.supply_per_cycle).unwrap_or(0) as i64,
                )),
                "demand" | "demand_per_cycle" => Some(FieldValue::Int(
                    quote.map(|q| q.demand_per_cycle).unwrap_or(0) as i64,
                )),
                "is_metal" | "metal" => Some(FieldValue::Bool(commodity.is_metal())),
                "is_fuel" | "fuel" => Some(FieldValue::Bool(commodity.is_fuel())),
                _ => None,
            }
        }
        Collection::Clearing => {
            let RowRef::Clearing(pair_key) = row else {
                return None;
            };
            let ch = w.clearing_houses.get(pair_key)?;
            match f.as_str() {
                "pair" | "pair_key" | "id" => Some(FieldValue::Text(ch.pair_key.clone())),
                "actor_a" => Some(FieldValue::Entity(ch.actor_a)),
                "actor_b" => Some(FieldValue::Entity(ch.actor_b)),
                "region_a" => Some(FieldValue::Entity(ch.region_a)),
                "region_b" => Some(FieldValue::Entity(ch.region_b)),
                "gross_ab" | "gross_a_to_b" => Some(FieldValue::Float(ch.gross_a_to_b)),
                "gross_ba" | "gross_b_to_a" => Some(FieldValue::Float(ch.gross_b_to_a)),
                "net_a" | "net_balance_a" => Some(FieldValue::Float(ch.net_balance_a)),
                "fx_ab" | "fx" | "fx_a_per_b" => Some(FieldValue::Float(ch.fx_a_per_b)),
                "shipments" | "total_shipments" => Some(FieldValue::Int(ch.total_shipments as i64)),
                "tariffs" | "total_tariffs" => Some(FieldValue::Float(ch.total_tariffs)),
                "tick" | "last_settlement_tick" => {
                    Some(FieldValue::Int(ch.last_settlement_tick as i64))
                }
                _ => None,
            }
        }
        Collection::Futures => {
            let RowRef::Future(idx) = row else {
                return None;
            };
            let fc = w.futures_contracts.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(fc.id as i64)),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(fc.actor_id)),
                "region" | "region_id" => Some(FieldValue::Entity(fc.region_id)),
                "commodity" | "good" | "code" => {
                    Some(FieldValue::Text(fc.commodity.code().to_string()))
                }
                "side" => Some(FieldValue::Text(
                    if fc.is_long { "long" } else { "short" }.to_string(),
                )),
                "is_long" => Some(FieldValue::Bool(fc.is_long)),
                "qty" | "quantity" => Some(FieldValue::Int(fc.qty as i64)),
                "strike" | "strike_price" => Some(FieldValue::Float(fc.strike_price)),
                "created" | "created_tick" => Some(FieldValue::Int(fc.created_tick as i64)),
                "maturity" | "maturity_tick" => Some(FieldValue::Int(fc.maturity_tick as i64)),
                "settled" => Some(FieldValue::Bool(fc.settled)),
                "pnl" | "settlement_pnl" => Some(FieldValue::Float(fc.settlement_pnl)),
                "npc" | "is_speculative_npc" => Some(FieldValue::Bool(fc.is_speculative_npc)),
                _ => None,
            }
        }
        Collection::Convoys => {
            let RowRef::Convoy(idx) = row else {
                return None;
            };
            let c = w.trade_convoys.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(c.id as i64)),
                "commodity" | "good" | "code" => {
                    Some(FieldValue::Text(c.commodity.code().to_string()))
                }
                "qty" | "quantity" | "amount" => Some(FieldValue::Int(c.qty as i64)),
                "from" | "origin" | "origin_region" | "origin_region_id" => {
                    Some(FieldValue::Entity(c.origin_region_id))
                }
                "to" | "dest" | "dest_region" | "dest_region_id" => {
                    Some(FieldValue::Entity(c.dest_region_id))
                }
                "seller" | "seller_actor" | "seller_actor_id" => {
                    Some(FieldValue::Entity(c.seller_actor_id))
                }
                "buyer" | "buyer_actor" | "buyer_actor_id" => {
                    Some(FieldValue::Entity(c.buyer_actor_id))
                }
                "mode" => Some(FieldValue::Text(c.mode.code().to_string())),
                "mode_label" => Some(FieldValue::Text(c.mode.label().to_string())),
                "state" | "status" => {
                    let st = if c.intercepted {
                        "intercepted"
                    } else {
                        "en_route"
                    };
                    Some(FieldValue::Text(st.to_string()))
                }
                "kind" => {
                    let k = if c.is_state_caravan {
                        "state"
                    } else {
                        "merchant"
                    };
                    Some(FieldValue::Text(k.to_string()))
                }
                "is_state_caravan" => Some(FieldValue::Bool(c.is_state_caravan)),
                "intercepted" => Some(FieldValue::Bool(c.intercepted)),
                "bullion" | "is_bullion_settlement" => {
                    Some(FieldValue::Bool(c.is_bullion_settlement))
                }
                "x" => Some(FieldValue::Float(c.x as f64)),
                "y" => Some(FieldValue::Float(c.y as f64)),
                "tariff" | "tariff_paid" => Some(FieldValue::Float(c.tariff_paid)),
                "price" | "unit_price" => Some(FieldValue::Float(c.unit_price)),
                _ => None,
            }
        }
        Collection::Land => {
            let RowRef::LandClaim(idx) = row else {
                return None;
            };
            let c = w.land_claims.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(c.id as i64)),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(c.actor_id)),
                "actor_name" => w
                    .graph
                    .actors
                    .get(&c.actor_id)
                    .map(|a| FieldValue::Text(a.name.clone())),
                "name" => Some(FieldValue::Text(c.name.clone())),
                "x" => Some(FieldValue::Int(c.x as i64)),
                "y" => Some(FieldValue::Int(c.y as i64)),
                "radius" | "r" => Some(FieldValue::Int(c.radius as i64)),
                "contested" | "is_contested" => Some(FieldValue::Bool(c.is_contested)),
                "rival" | "contested_by" => c.contested_by.map(FieldValue::Entity),
                "tick" | "claimed_tick" => Some(FieldValue::Int(c.claimed_tick as i64)),
                "disputes" | "dispute_count" => {
                    let count = w
                        .border_disputes
                        .iter()
                        .filter(|d| d.claim_a_id == c.id || d.claim_b_id == c.id)
                        .count();
                    Some(FieldValue::Int(count as i64))
                }
                _ => None,
            }
        }
        Collection::Pioneers => {
            let RowRef::Pioneer(idx) = row else {
                return None;
            };
            let c = w.pioneer_convoys.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(c.id as i64)),
                "actor" | "actor_id" | "owner" => Some(FieldValue::Entity(c.actor_id)),
                "kind" | "type" => Some(FieldValue::Text(c.kind.code().to_string())),
                "kind_label" => Some(FieldValue::Text(c.kind.label().to_string())),
                "name" | "target_name" => Some(FieldValue::Text(c.target_name.clone())),
                "from" | "origin" | "origin_region" | "origin_region_id" => {
                    Some(FieldValue::Entity(c.origin_region_id))
                }
                "x" => Some(FieldValue::Float(c.x as f64)),
                "y" => Some(FieldValue::Float(c.y as f64)),
                "tx" | "target_x" => Some(FieldValue::Int(c.target_x as i64)),
                "ty" | "target_y" => Some(FieldValue::Int(c.target_y as i64)),
                "settlers" | "settler_count" | "pop" => {
                    Some(FieldValue::Int(c.settler_person_ids.len() as i64))
                }
                "timber" => Some(FieldValue::Int(c.timber as i64)),
                "stone" => Some(FieldValue::Int(c.stone as i64)),
                "tools" => Some(FieldValue::Int(c.tools as i64)),
                "food" => Some(FieldValue::Int(c.food as i64)),
                "intercepted" => Some(FieldValue::Bool(c.intercepted)),
                "state" | "status" => {
                    let st = if c.intercepted {
                        "intercepted"
                    } else {
                        "en_route"
                    };
                    Some(FieldValue::Text(st.to_string()))
                }
                _ => None,
            }
        }
        Collection::Rivers => {
            let RowRef::River(rid) = row else {
                return None;
            };
            let rm = w.region_river_metrics.get(rid)?;
            match f.as_str() {
                "region" | "region_id" | "id" => Some(FieldValue::Entity(*rid)),
                "region_name" => w
                    .graph
                    .regions
                    .get(rid)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "river" | "river_name" | "name" => Some(FieldValue::Text(rm.river_name.clone())),
                "river_id" => Some(FieldValue::Int(rm.river_id as i64)),
                "pos_pct" | "river_pos_pct" | "pos" => {
                    Some(FieldValue::Int(rm.river_pos_pct as i64))
                }
                "flow" | "water_flow" => Some(FieldValue::Float(rm.water_flow)),
                "effluent" | "pollution" => Some(FieldValue::Float(rm.effluent)),
                "draw" | "upstream_draw" => Some(FieldValue::Float(rm.upstream_draw)),
                "pathogen" | "pathogen_inflow" | "pathogens" => {
                    Some(FieldValue::Float(rm.pathogen_inflow))
                }
                "tenure" | "land_tenure" | "rights" => Some(FieldValue::Text(
                    w.region_tenure
                        .get(rid)
                        .copied()
                        .unwrap_or_default()
                        .code()
                        .to_string(),
                )),
                "ctrl" | "controller" | "owner" => w
                    .graph
                    .region_controller
                    .get(rid)
                    .copied()
                    .flatten()
                    .map(FieldValue::Entity),
                _ => None,
            }
        }
        Collection::Credits => {
            let RowRef::Credit(idx) = row else {
                return None;
            };
            let c = w.bilateral_credits.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(c.id as i64)),
                "creditor" | "creditor_actor" | "creditor_actor_id" => {
                    Some(FieldValue::Entity(c.creditor_actor_id))
                }
                "creditor_name" => w
                    .graph
                    .actors
                    .get(&c.creditor_actor_id)
                    .map(|a| FieldValue::Text(a.name.clone())),
                "debtor" | "debtor_actor" | "debtor_actor_id" => {
                    Some(FieldValue::Entity(c.debtor_actor_id))
                }
                "debtor_name" => w
                    .graph
                    .actors
                    .get(&c.debtor_actor_id)
                    .map(|a| FieldValue::Text(a.name.clone())),
                "principal" | "balance" | "owed" => Some(FieldValue::Float(c.principal)),
                "limit" | "credit_limit" => Some(FieldValue::Float(c.credit_limit)),
                "rate" | "interest" | "interest_rate" | "interest_rate_per_season" => {
                    Some(FieldValue::Float(c.interest_rate_per_season))
                }
                "issued" | "issued_tick" => Some(FieldValue::Int(c.issued_tick as i64)),
                "due" | "due_tick" => Some(FieldValue::Int(c.due_tick as i64)),
                "frozen" => Some(FieldValue::Bool(c.frozen)),
                "defaulted" => Some(FieldValue::Bool(c.defaulted)),
                _ => None,
            }
        }
        Collection::Households => {
            let RowRef::Household(rid) = row else {
                return None;
            };
            let h = w.household_economies.get(rid)?;
            match f.as_str() {
                "region" | "region_id" | "id" => Some(FieldValue::Entity(*rid)),
                "region_name" | "name" => w
                    .graph
                    .regions
                    .get(rid)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "avg_wage" | "wage" => Some(FieldValue::Float(h.avg_wage)),
                "wages" | "total_wages_paid" | "wages_paid" => {
                    Some(FieldValue::Float(h.total_wages_paid))
                }
                "spending" | "bazaar_spending" | "bazaar" => {
                    Some(FieldValue::Float(h.bazaar_spending))
                }
                "tax" | "tax_collected" => Some(FieldValue::Float(h.tax_collected)),
                "savings" | "avg_savings" => Some(FieldValue::Float(h.avg_savings)),
                "strikes" | "striking_workplaces" => {
                    Some(FieldValue::Int(h.striking_workplaces as i64))
                }
                "drain_out" | "brain_drain_out" => Some(FieldValue::Int(h.brain_drain_out as i64)),
                "drain_in" | "brain_drain_in" => Some(FieldValue::Int(h.brain_drain_in as i64)),
                "ctrl" | "controller" | "owner" => w
                    .graph
                    .region_controller
                    .get(rid)
                    .copied()
                    .flatten()
                    .map(FieldValue::Entity),
                _ => None,
            }
        }
        Collection::Policies => {
            let RowRef::Policy { actor_id, idx } = row else {
                return None;
            };
            let pol = w.policies.get(actor_id)?.get(*idx)?;
            match f.as_str() {
                "name" | "id" => Some(FieldValue::Text(pol.ast.name.clone())),
                "priority" | "prio" => Some(FieldValue::Int(pol.ast.priority as i64)),
                "cooldown" | "cd" => Some(FieldValue::Int(pol.ast.cooldown as i64)),
                "created" | "created_tick" | "tick" => Some(FieldValue::Int(pol.created_tick as i64)),
                "source" | "src" => Some(FieldValue::Text(pol.source.clone())),
                "scope" => Some(FieldValue::Text(format!("{:?}", pol.ast.scope))),
                "actions" => Some(FieldValue::Int(pol.ast.actions.len() as i64)),
                _ => None,
            }
        }
        Collection::Disputes => {
            let RowRef::Dispute(idx) = row else {
                return None;
            };
            let d = w.border_disputes.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(d.id as i64)),
                "actor_a" => Some(FieldValue::Entity(d.actor_a)),
                "actor_b" => Some(FieldValue::Entity(d.actor_b)),
                "rival" => {
                    let other = if d.actor_a == aid { d.actor_b } else { d.actor_a };
                    Some(FieldValue::Entity(other))
                }
                "claim_a" | "claim_a_id" => Some(FieldValue::Int(d.claim_a_id as i64)),
                "claim_b" | "claim_b_id" => Some(FieldValue::Int(d.claim_b_id as i64)),
                "overlap" | "overlap_tiles" => Some(FieldValue::Int(d.overlap_tiles as i64)),
                "tension" | "tension_bonus" => Some(FieldValue::Int(d.tension_bonus as i64)),
                "age" => Some(FieldValue::Int(w.tick.saturating_sub(d.opened_tick) as i64)),
                "tick" | "opened" | "opened_tick" => Some(FieldValue::Int(d.opened_tick as i64)),
                "x" => Some(FieldValue::Int(d.x as i64)),
                "y" => Some(FieldValue::Int(d.y as i64)),
                _ => None,
            }
        }
        Collection::Mastery => {
            let RowRef::Mastery {
                region_id,
                skill_id,
            } = row
            else {
                return None;
            };
            let rid = *region_id;
            let sid = *skill_id;
            let skill_def = w.skill_registry.get(sid);
            match f.as_str() {
                "region" | "region_id" | "id" => Some(FieldValue::Entity(rid)),
                "region_name" => w
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| FieldValue::Text(r.name.clone())),
                "skill" | "code" => Some(FieldValue::Text(
                    skill_def
                        .map(|s| s.code.clone())
                        .unwrap_or_else(|| sid.to_string()),
                )),
                "skill_id" => Some(FieldValue::Int(sid as i64)),
                "name" => Some(FieldValue::Text(
                    skill_def
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| sid.to_string()),
                )),
                "practitioners" | "max_lvl" | "max" | "level" | "avg_lvl" | "avg" => {
                    let mut cnt = 0u64;
                    let mut sum = 0u64;
                    let mut mx = 0u8;
                    for p in &w.people {
                        if p.alive && p.region_id == rid {
                            let lvl = p.skill_level(sid);
                            if lvl > 0 {
                                cnt += 1;
                                sum += lvl as u64;
                                if lvl > mx {
                                    mx = lvl;
                                }
                            }
                        }
                    }
                    match f.as_str() {
                        "practitioners" => Some(FieldValue::Int(cnt as i64)),
                        "max_lvl" | "max" | "level" => Some(FieldValue::Int(mx as i64)),
                        _ => {
                            let avg = if cnt > 0 {
                                (sum as f64) / (cnt as f64)
                            } else {
                                0.0
                            };
                            Some(FieldValue::Float(avg))
                        }
                    }
                }
                _ => None,
            }
        }
        Collection::Tom => {
            let RowRef::Dossier { key, .. } = row else {
                return None;
            };
            let d = w.rival_dossiers.get(key)?;
            match f.as_str() {
                "rival" | "rival_actor" | "id" | "actor" => Some(FieldValue::Entity(d.rival_actor)),
                "name" | "rival_name" => Some(FieldValue::Text(
                    w.graph
                        .actors
                        .get(&d.rival_actor)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| d.rival_actor.to_string()),
                )),
                "trust" | "trust_score" => Some(FieldValue::Float(d.trust_score)),
                "kept" | "promises_kept" => Some(FieldValue::Int(d.promises_kept as i64)),
                "broken" | "promises_broken" => Some(FieldValue::Int(d.promises_broken as i64)),
                "lies" | "suspected_lies" => Some(FieldValue::Int(d.suspected_lies as i64)),
                "needs" | "inferred_needs" => {
                    if d.inferred_needs.is_empty() {
                        Some(FieldValue::Text("-".into()))
                    } else {
                        Some(FieldValue::List(d.inferred_needs.clone()))
                    }
                }
                "hypothesis" | "strategic_hypothesis" => {
                    if d.strategic_hypothesis.is_empty() {
                        Some(FieldValue::Text("-".into()))
                    } else {
                        Some(FieldValue::Text(d.strategic_hypothesis.clone()))
                    }
                }
                "updated" | "updated_tick" => Some(FieldValue::Int(d.updated_tick as i64)),
                "open_promises" => {
                    let cnt = w
                        .diplomatic_promises
                        .iter()
                        .filter(|p| {
                            p.status == PromiseStatus::Open
                                && ((p.promisor == aid && p.promisee == d.rival_actor)
                                    || (p.promisor == d.rival_actor && p.promisee == aid))
                        })
                        .count();
                    Some(FieldValue::Int(cnt as i64))
                }
                _ => None,
            }
        }
        Collection::Clio => {
            let RowRef::Clio(actor_id) = row else {
                return None;
            };
            let c = w.cliodynamics.get(actor_id)?;
            match f.as_str() {
                "actor" | "actor_id" | "id" => Some(FieldValue::Entity(c.actor_id)),
                "name" | "actor_name" => Some(FieldValue::Text(
                    w.graph
                        .actors
                        .get(&c.actor_id)
                        .map(|a| a.name.clone())
                        .unwrap_or_else(|| c.actor_id.to_string()),
                )),
                "phase" | "secular_phase" => {
                    Some(FieldValue::Text(c.secular_phase.code().to_string()))
                }
                "psi" | "political_stress_index" | "stress" => {
                    Some(FieldValue::Float(c.political_stress_index))
                }
                "eor" | "elite_overproduction_ratio" => {
                    Some(FieldValue::Float(c.elite_overproduction_ratio))
                }
                "aspirants" | "elite_aspirants" => Some(FieldValue::Int(c.elite_aspirants as i64)),
                "positions" | "elite_positions" => Some(FieldValue::Int(c.elite_positions as i64)),
                "counter_elites" | "counter" => Some(FieldValue::Int(c.counter_elites as i64)),
                "real_wage" | "real_wage_index" | "wage" => {
                    Some(FieldValue::Float(c.real_wage_index))
                }
                "fiscal_stress" | "fiscal" => Some(FieldValue::Float(c.fiscal_stress)),
                "last_reform" | "last_reform_tick" => {
                    Some(FieldValue::Int(c.last_reform_tick as i64))
                }
                _ => None,
            }
        }
        Collection::Banks => {
            let RowRef::Bank(rid) = row else {
                return None;
            };
            let h = w.exchange_houses.get(rid)?;
            match f.as_str() {
                "region" | "region_id" | "id" => Some(FieldValue::Entity(h.region_id)),
                "name" | "region_name" => Some(FieldValue::Text(
                    w.graph
                        .regions
                        .get(&h.region_id)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| h.region_id.to_string()),
                )),
                "owner" | "owner_actor" | "actor" => Some(FieldValue::Entity(h.owner_actor)),
                "reserve" | "reserve_coin" => Some(FieldValue::Float(h.reserve_coin)),
                "deposits" | "deposits_coin" => Some(FieldValue::Float(h.deposits_coin)),
                "loans" | "loans_outstanding" => Some(FieldValue::Float(h.loans_outstanding)),
                "rate" | "interest_rate" => Some(FieldValue::Float(h.interest_rate)),
                "run" | "run_active" => Some(FieldValue::Bool(h.run_active)),
                "founded" | "founded_tick" => Some(FieldValue::Int(h.founded_tick as i64)),
                "last_run" | "last_run_tick" => Some(FieldValue::Int(h.last_run_tick as i64)),
                _ => None,
            }
        }
        Collection::Edicts => match row {
            RowRef::Edict(idx) => {
                let e = w.civic_edicts.get(*idx)?;
                match f.as_str() {
                    "entry_type" | "type" => Some(FieldValue::Text("edict".into())),
                    "id" => Some(FieldValue::Int(e.id as i64)),
                    "region" | "region_id" => Some(FieldValue::Entity(e.region_id)),
                    "name" => Some(FieldValue::Text(e.name.clone())),
                    "kind" | "edict_kind" => Some(FieldValue::Text(e.kind.code().to_string())),
                    "owner" | "actor" | "actor_id" => Some(FieldValue::Entity(e.actor_id)),
                    "clarity" | "integrity" => Some(FieldValue::Float(e.clarity)),
                    "drifted" => Some(FieldValue::Bool(e.drifted)),
                    "note" | "drift_note" => {
                        if e.drift_note.is_empty() {
                            Some(FieldValue::Text("-".into()))
                        } else {
                            Some(FieldValue::Text(e.drift_note.clone()))
                        }
                    }
                    "enacted" | "enacted_tick" => Some(FieldValue::Int(e.enacted_tick as i64)),
                    _ => None,
                }
            }
            RowRef::Dam(rid) => {
                let d = w.river_dams.get(rid)?;
                let rname = w
                    .graph
                    .regions
                    .get(&d.region_id)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| d.region_id.to_string());
                match f.as_str() {
                    "entry_type" | "type" => Some(FieldValue::Text("river_dam".into())),
                    "id" => Some(FieldValue::Int(d.region_id.0 as i64)),
                    "region" | "region_id" => Some(FieldValue::Entity(d.region_id)),
                    "name" => Some(FieldValue::Text(format!("{rname} Sluice Dam"))),
                    "kind" => Some(FieldValue::Text("river_dam".into())),
                    "owner" | "owner_actor" | "actor" => Some(FieldValue::Entity(d.owner_actor)),
                    "clarity" | "integrity" => Some(FieldValue::Float(d.integrity)),
                    "drifted" => Some(FieldValue::Bool(false)),
                    "note" => Some(FieldValue::Text(format!(
                        "up=+{:.2} down=-{:.2}",
                        d.upstream_bonus, d.downstream_cut
                    ))),
                    "upstream_bonus" => Some(FieldValue::Float(d.upstream_bonus)),
                    "downstream_cut" => Some(FieldValue::Float(d.downstream_cut)),
                    "built" | "built_tick" => Some(FieldValue::Int(d.built_tick as i64)),
                    _ => None,
                }
            }
            _ => None,
        },
        Collection::Petitions => {
            let RowRef::Petition(idx) = row else {
                return None;
            };
            let p = w.domestic_petitions.get(*idx)?;
            match f.as_str() {
                "id" => Some(FieldValue::Int(p.id as i64)),
                "tick" => Some(FieldValue::Int(p.tick as i64)),
                "region" | "region_id" => Some(FieldValue::Entity(p.region_id)),
                "target" | "target_actor" | "actor" => Some(FieldValue::Entity(p.target_actor_id)),
                "faction" | "faction_role" => Some(FieldValue::Text(p.faction_role.clone())),
                "author" | "author_name" => Some(FieldValue::Text(p.author_name.clone())),
                "demand" | "demand_kind" => Some(FieldValue::Text(p.demand_kind.clone())),
                "title" => Some(FieldValue::Text(p.title.clone())),
                "body" => Some(FieldValue::Text(p.body.clone())),
                "acknowledged" | "ack" => Some(FieldValue::Bool(p.acknowledged)),
                _ => None,
            }
        }
    }
}

fn format_field_cell(
    w: &WorldState,
    aid: ActorId,
    col: Collection,
    row: &RowRef,
    raw_field: &str,
) -> String {
    let f = raw_field.trim().to_ascii_lowercase();
    match get_field_value(w, aid, col, row, raw_field) {
        None => match f.as_str() {
            "ep" => "ep:blind".into(),
            "sym" | "symptoms" | "ctrl" | "controller" | "owner" | "attach" | "mem" | "memory"
            | "kin" | "input" | "input_item" | "tech" | "active_tech" | "codex"
            | "codex_archive_id" | "target" | "target_region" | "target_region_id"
            | "discoveries" | "claimed_by" | "claimed_by_actor" | "claimed_region" | "rival"
            | "contested_by" | "stall_reason" | "stall" => "-".into(),
            _ => "?".into(),
        },
        Some(fv) => match fv {
            FieldValue::Int(i) => i.to_string(),
            FieldValue::Float(x) => {
                let clean = if x.abs() < 1e-9 { 0.0 } else { x };
                format!("{clean:.2}")
            }
            FieldValue::Bool(b) => if b { "true" } else { "false" }.into(),
            FieldValue::Text(s) => sanitize_tsv(&s),
            FieldValue::Entity(id) => id.to_string(),
            FieldValue::List(v) => v.join(","),
            FieldValue::Map(m) => m
                .iter()
                .map(|(k, v)| format!("{k}:{v}"))
                .collect::<Vec<_>>()
                .join(","),
        },
    }
}

fn format_loc(loc: &EntityLocation) -> String {
    match loc {
        EntityLocation::AtSite { site_id, region_id } => format!("{region_id}/{site_id}"),
        EntityLocation::InRegion { region_id } => format!("{region_id}"),
        EntityLocation::OnRoute {
            from,
            to,
            progress,
            total,
            ..
        } => format!("{from}->{to}({progress}/{total})"),
    }
}

fn sanitize_tsv(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

fn resolve_target_region(w: &WorldState, col: Collection, eid: EntityId) -> Option<RegionId> {
    match col {
        Collection::Regions
        | Collection::Markets
        | Collection::Districts
        | Collection::Biosphere => Some(eid),
        Collection::Sites => w.graph.sites.get(&eid).map(|s| s.region_id),
        Collection::Estates => w.graph.estates.get(&eid).map(|e| e.region_id),
        Collection::Archives => w.graph.archives.get(&eid).map(|a| a.region_id),
        Collection::Workplaces => w
            .workplaces
            .iter()
            .find(|wp| wp.id as u64 == eid.0)
            .map(|wp| wp.region_id),
        Collection::Techs => w
            .tech_blueprints
            .iter()
            .find(|bp| bp.id as u64 == eid.0)
            .or_else(|| w.tech_blueprints.get(eid.0.saturating_sub(1) as usize))
            .map(|bp| bp.origin_region_id),
        Collection::Grids => Some(eid),
        Collection::Ideologies => Some(eid),
        Collection::Levies => w
            .levies
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.levies.iter().find(|l| l.id as u64 == eid.0))
            .map(|l| l.home_region_id),
        Collection::Supplies => w
            .supply_trains
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.supply_trains.iter().find(|s| s.id as u64 == eid.0))
            .map(|s| s.origin_region_id),
        Collection::Scouts => w
            .scout_parties
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.scout_parties.iter().find(|s| s.id as u64 == eid.0))
            .map(|s| s.origin_region_id),
        Collection::Contacts => w
            .first_contacts
            .get(eid.0.saturating_sub(1) as usize)
            .and_then(|fc| json_to_opt_entity(&fc.discovered_region_id)),
        Collection::Goods => Some(eid),
        Collection::Futures => w
            .futures_contracts
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.futures_contracts.iter().find(|f| f.id as u64 == eid.0))
            .map(|f| f.region_id),
        Collection::Convoys => w
            .trade_convoys
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.trade_convoys.iter().find(|c| c.id as u64 == eid.0))
            .map(|c| c.origin_region_id),
        Collection::Pioneers => w
            .pioneer_convoys
            .get(eid.0.saturating_sub(1) as usize)
            .or_else(|| w.pioneer_convoys.iter().find(|c| c.id as u64 == eid.0))
            .map(|c| c.origin_region_id),
        Collection::Rivers => Some(eid),
        Collection::Households => Some(eid),
        Collection::Mastery => Some(eid),
        Collection::Banks => Some(eid),
        _ => None,
    }
}

fn arg_str<'a>(args: &'a [Arg], idx: usize, names: &[&str]) -> Option<&'a str> {
    for n in names {
        if let Some(a) = args
            .iter()
            .find(|a| a.name.as_deref().map(|k| k.eq_ignore_ascii_case(n)).unwrap_or(false))
        {
            return a.value.as_str();
        }
    }
    let pos: Vec<&Arg> = args.iter().filter(|a| a.name.is_none()).collect();
    pos.get(idx).and_then(|a| a.value.as_str())
}

fn arg_entity(args: &[Arg], idx: usize, names: &[&str]) -> Option<EntityId> {
    let extract = |v: &ValueLit| -> Option<EntityId> {
        match v {
            ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
            ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
            _ => None,
        }
    };
    for n in names {
        if let Some(a) = args
            .iter()
            .find(|a| a.name.as_deref().map(|k| k.eq_ignore_ascii_case(n)).unwrap_or(false))
        {
            return extract(&a.value);
        }
    }
    let pos: Vec<&Arg> = args.iter().filter(|a| a.name.is_none()).collect();
    pos.get(idx).and_then(|a| extract(&a.value))
}

fn arg_i64(args: &[Arg], names: &[&str]) -> Option<i64> {
    for n in names {
        if let Some(a) = args
            .iter()
            .find(|a| a.name.as_deref().map(|k| k.eq_ignore_ascii_case(n)).unwrap_or(false))
        {
            return match &a.value {
                ValueLit::Int(i) => Some(*i),
                ValueLit::Float(f) => Some(f.round() as i64),
                _ => None,
            };
        }
    }
    None
}

fn arg_f64(args: &[Arg], idx: usize, names: &[&str]) -> Option<f64> {
    for n in names {
        if let Some(a) = args
            .iter()
            .find(|a| a.name.as_deref().map(|k| k.eq_ignore_ascii_case(n)).unwrap_or(false))
        {
            return a.value.as_f64();
        }
    }
    let pos: Vec<&Arg> = args.iter().filter(|a| a.name.is_none()).collect();
    pos.get(idx).and_then(|a| a.value.as_f64())
}

fn build_order_from_action(
    w: &WorldState,
    col: Collection,
    eid: EntityId,
    act: &SiltAction,
) -> Result<(String, BTreeMap<String, FieldValue>), String> {
    let mut params = BTreeMap::new();
    match act.name.to_ascii_lowercase().as_str() {
        "audit" => {
            let rid = resolve_target_region(w, col, eid)
                .ok_or_else(|| format!("audit requires a region selector, got {}", col.tag()))?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("audit".into(), params))
        }
        "exp" | "experiment" => {
            let rid = resolve_target_region(w, col, eid)
                .ok_or_else(|| format!("exp requires a region selector, got {}", col.tag()))?;
            let tag = arg_str(&act.args, 0, &["action", "tag"])
                .ok_or_else(|| "exp requires a treatment tag, e.g. `exp(silt_leach)`".to_string())?;
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("action".into(), FieldValue::Text(tag.to_string()));
            Ok(("experiment".into(), params))
        }
        "spy" => {
            let rid = resolve_target_region(w, col, eid)
                .ok_or_else(|| format!("spy requires a region selector, got {}", col.tag()))?;
            let mode = arg_str(&act.args, 0, &["mode"]).unwrap_or("watch_route");
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("mode".into(), FieldValue::Text(mode.to_string()));
            Ok(("spy".into(), params))
        }
        "caravan" => {
            let from_r = resolve_target_region(w, col, eid)
                .ok_or_else(|| format!("caravan requires an origin region selector, got {}", col.tag()))?;
            let to_r = arg_entity(&act.args, 0, &["to", "to_region"]).ok_or_else(|| {
                "caravan requires destination `to=eN` (e.g. `caravan(to=e2,food=50)`)".to_string()
            })?;
            params.insert("from_region".into(), FieldValue::Entity(from_r));
            params.insert("to_region".into(), FieldValue::Entity(to_r));
            for (canon, aliases) in [
                ("food", &["food"][..]),
                ("water", &["water"][..]),
                ("salvage", &["salvage", "salv"][..]),
                ("spores", &["spores", "spore"][..]),
            ] {
                if let Some(amt) = arg_i64(&act.args, aliases) {
                    if amt > 0 {
                        params.insert(canon.into(), FieldValue::Int(amt));
                    }
                }
            }
            Ok(("caravan".into(), params))
        }
        "purge" => {
            let cid = match col {
                Collection::Officials => Some(eid),
                Collection::Regions => w
                    .graph
                    .office_assignment
                    .get(&(eid, OfficeKind::Governor))
                    .copied(),
                _ => None,
            }
            .ok_or_else(|| {
                format!("purge requires an official (@o[id=eN]) or region with governor, got {eid}")
            })?;
            params.insert("character".into(), FieldValue::Entity(cid));
            Ok(("purge".into(), params))
        }
        "march" | "army_march" => {
            if col != Collection::Armies {
                return Err(format!("march requires an army selector (@a), got {}", col.tag()));
            }
            let to_r = arg_entity(&act.args, 0, &["to", "to_region"]).ok_or_else(|| {
                "march requires a destination region, e.g. `march(e4)`".to_string()
            })?;
            params.insert("army".into(), FieldValue::Entity(eid));
            params.insert("to_region".into(), FieldValue::Entity(to_r));
            Ok(("army_march".into(), params))
        }
        "debase" => {
            let rate = arg_f64(&act.args, 0, &["rate"]).ok_or_else(|| {
                "debase requires a rate, e.g. `! debase(0.15)`".to_string()
            })?;
            params.insert("rate".into(), FieldValue::Float(rate));
            Ok(("debase".into(), params))
        }
        "borrow" => {
            let amt = arg_f64(&act.args, 0, &["amount", "amt"]).ok_or_else(|| {
                "borrow requires an amount, e.g. `! borrow(300)`".to_string()
            })?;
            params.insert("amount".into(), FieldValue::Float(amt));
            if let Some(rid) =
                arg_entity(&act.args, 1, &["region"]).or_else(|| resolve_target_region(w, col, eid))
            {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("borrow".into(), params))
        }
        "repay" => {
            let amt = arg_f64(&act.args, 0, &["amount", "amt"]).ok_or_else(|| {
                "repay requires an amount, e.g. `! repay(200)`".to_string()
            })?;
            params.insert("amount".into(), FieldValue::Float(amt));
            Ok(("repay".into(), params))
        }
        "default" => Ok(("default".into(), params)),
        "subsidize" | "sub" => {
            let sel_region = resolve_target_region(w, col, eid);
            let pos_count = act.args.iter().filter(|a| a.name.is_none()).count();
            let has_named_region = act.args.iter().any(|a| {
                a.name
                    .as_deref()
                    .map(|k| k.eq_ignore_ascii_case("region"))
                    .unwrap_or(false)
            });
            let (rid, res_raw, amt) = if sel_region.is_some() && pos_count == 2 && !has_named_region
            {
                let rid = sel_region.unwrap();
                let res = arg_str(&act.args, 0, &["resource", "res"]).ok_or_else(|| {
                    "subsidize requires a resource (food|water|salvage|spores)".to_string()
                })?;
                let amt = arg_f64(&act.args, 1, &["amount", "amt"]).ok_or_else(|| {
                    "subsidize requires an amount, e.g. `subsidize(food, 50)`".to_string()
                })?;
                (rid, res, amt)
            } else {
                let rid = arg_entity(&act.args, 0, &["region"])
                    .or(sel_region)
                    .ok_or_else(|| {
                        "subsidize requires a region, e.g. `! subsidize(e5, food, 50)`".to_string()
                    })?;
                let res = arg_str(&act.args, 1, &["resource", "res"]).ok_or_else(|| {
                    "subsidize requires a resource (food|water|salvage|spores)".to_string()
                })?;
                let amt = arg_f64(&act.args, 2, &["amount", "amt"]).ok_or_else(|| {
                    "subsidize requires an amount, e.g. `! subsidize(e5, food, 50)`".to_string()
                })?;
                (rid, res, amt)
            };
            let rk = ResourceKind::parse(res_raw).ok_or_else(|| {
                format!(
                    "unknown resource '{res_raw}' in subsidize (expected food, water, salvage, or spores)"
                )
            })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("resource".into(), FieldValue::Text(rk.as_str().to_string()));
            params.insert("amount".into(), FieldValue::Float(amt));
            Ok(("subsidize".into(), params))
        }
        "incite_revolt" | "revolt" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "incite_revolt requires a region, e.g. `! incite_revolt(e5)` or `@r[id=e5] ! incite_revolt`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("incite_revolt".into(), params))
        }
        "petition_sanctuary" | "sanctuary" => {
            let to_actor = arg_entity(&act.args, 0, &["to_actor", "to", "actor"])
                .or_else(|| {
                    arg_str(&act.args, 0, &["to_actor", "to", "actor"])
                        .and_then(|s| resolve_actor_ref(w, s))
                })
                .ok_or_else(|| {
                    "petition_sanctuary requires a target sovereign actor id, e.g. `! petition_sanctuary(e145)`"
                        .to_string()
                })?;
            params.insert("to_actor".into(), FieldValue::Entity(to_actor));
            Ok(("petition_sanctuary".into(), params))
        }
        "abdicate" => {
            if let Some(epitaph) = arg_str(&act.args, 0, &["epitaph", "note", "reason"]) {
                let trimmed = epitaph.trim();
                if !trimmed.is_empty() {
                    params.insert("epitaph".into(), FieldValue::Text(trimmed.to_string()));
                }
            }
            Ok(("abdicate".into(), params))
        }
        "hire_mercs" | "hire" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let mut merc_actor = named_arg(&["merc_actor", "merc", "actor"]).and_then(|v| {
                extract_entity(v).or_else(|| v.as_str().and_then(|s| resolve_actor_ref(w, s)))
            });
            let mut payment =
                named_arg(&["payment", "amount", "amt", "coin"]).and_then(|v| v.as_f64());
            let mut region = named_arg(&["region", "to", "target"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if let Some(first) = pos.first() {
                if matches!(first.value, ValueLit::Int(_) | ValueLit::Float(_)) {
                    // Shorthand: `! hire_mercs(250)` or `! hire_mercs(250, eRegion)` (auto-pick first merc)
                    if payment.is_none() {
                        payment = first.value.as_f64();
                    }
                    if region.is_none() {
                        if let Some(second) = pos.get(1) {
                            region = Some(extract_entity(&second.value).ok_or_else(|| {
                                "hire_mercs target region must be a region id (e.g. e5)".to_string()
                            })?);
                        }
                    }
                } else {
                    // Explicit merc: `! hire_mercs(eMerc, 250[, eRegion])`
                    if merc_actor.is_none() {
                        let resolved = extract_entity(&first.value)
                            .or_else(|| {
                                first.value.as_str().and_then(|s| resolve_actor_ref(w, s))
                            })
                            .ok_or_else(|| {
                                "hire_mercs requires a mercenary actor id or name (e.g. e150)"
                                    .to_string()
                            })?;
                        merc_actor = Some(resolved);
                    }
                    if payment.is_none() {
                        if let Some(second) = pos.get(1) {
                            payment = Some(second.value.as_f64().ok_or_else(|| {
                                "hire_mercs payment must be a number, e.g. `! hire_mercs(e150, 250)`"
                                    .to_string()
                            })?);
                        }
                    }
                    if region.is_none() {
                        if let Some(third) = pos.get(2) {
                            region = Some(extract_entity(&third.value).ok_or_else(|| {
                                "hire_mercs target region must be a region id (e.g. e5)".to_string()
                            })?);
                        }
                    }
                }
            }

            if region.is_none() {
                region = resolve_target_region(w, col, eid);
            }

            if let Some(mid) = merc_actor {
                params.insert("merc_actor".into(), FieldValue::Entity(mid));
            }
            if let Some(pay) = payment {
                params.insert("payment".into(), FieldValue::Float(pay));
            }
            if let Some(rid) = region {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("hire_mercs".into(), params))
        }
        "build" | "zone" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_coord = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "to", "target"]).and_then(extract_entity);
            let mut kind_raw = named_arg(&["kind", "tile", "building"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut x_coord = named_arg(&["x"]).and_then(extract_coord);
            let mut y_coord = named_arg(&["y"]).and_then(extract_coord);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut coord_start = pos.len();

            if kind_raw.is_none() && !pos.is_empty() {
                let first_is_kind = pos[0]
                    .value
                    .as_str()
                    .and_then(DistrictTileKind::parse)
                    .is_some();
                let second_is_kind = pos
                    .get(1)
                    .and_then(|a| a.value.as_str())
                    .and_then(DistrictTileKind::parse)
                    .is_some();
                let first_is_e_str = matches!(
                    &pos[0].value,
                    ValueLit::Ident(s) | ValueLit::Str(s) if parse_entity_str(s).is_some()
                );
                let second_is_e_str = pos
                    .get(1)
                    .map(|a| {
                        matches!(
                            &a.value,
                            ValueLit::Ident(s) | ValueLit::Str(s) if parse_entity_str(s).is_some()
                        )
                    })
                    .unwrap_or(false);

                if first_is_kind {
                    kind_raw = pos[0].value.as_str().map(|s| s.to_string());
                    if region.is_none() && second_is_e_str {
                        region = extract_entity(&pos[1].value);
                        coord_start = 2;
                    } else if region.is_none()
                        && sel_region.is_none()
                        && pos.len() >= 2
                        && pos.len() != 3
                        && extract_entity(&pos[1].value).is_some()
                    {
                        region = extract_entity(&pos[1].value);
                        coord_start = 2;
                    } else {
                        coord_start = 1;
                    }
                } else if second_is_kind && extract_entity(&pos[0].value).is_some() {
                    if region.is_none() {
                        region = extract_entity(&pos[0].value);
                    }
                    kind_raw = pos[1].value.as_str().map(|s| s.to_string());
                    coord_start = 2;
                } else if first_is_e_str && pos.len() >= 2 {
                    if region.is_none() {
                        region = extract_entity(&pos[0].value);
                    }
                    kind_raw = pos[1].value.as_str().map(|s| s.to_string());
                    coord_start = 2;
                } else if second_is_e_str && pos.len() >= 2 {
                    kind_raw = pos[0].value.as_str().map(|s| s.to_string());
                    if region.is_none() {
                        region = extract_entity(&pos[1].value);
                    }
                    coord_start = 2;
                } else {
                    kind_raw = pos[0].value.as_str().map(|s| s.to_string());
                    coord_start = 1;
                }
            } else if region.is_none() && !pos.is_empty() {
                if let Some(r) = extract_entity(&pos[0].value) {
                    region = Some(r);
                    coord_start = 1;
                } else {
                    coord_start = 0;
                }
            }

            if x_coord.is_none() {
                x_coord = pos.get(coord_start).and_then(|a| extract_coord(&a.value));
            }
            if y_coord.is_none() {
                y_coord = pos
                    .get(coord_start + 1)
                    .and_then(|a| extract_coord(&a.value));
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "build/zone requires a region, e.g. `! build(granary, e5)` or `@r[id=e5] ! build(granary)`"
                    .to_string()
            })?;
            let raw_k = kind_raw.ok_or_else(|| {
                "build/zone requires a tile kind (road|canal|granary|farm|quarry|bazaar|tenement|workshop|archive|sluice|shrine)"
                    .to_string()
            })?;
            let tile_kind = DistrictTileKind::parse(&raw_k).ok_or_else(|| {
                format!(
                    "unknown district tile kind '{raw_k}' (valid: road, canal, granary, farm, quarry, bazaar, tenement, workshop, archive, sluice, shrine, hold, vault)"
                )
            })?;

            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert(
                "kind".into(),
                FieldValue::Text(tile_kind.as_str().to_string()),
            );
            if let Some(x) = x_coord {
                params.insert("x".into(), FieldValue::Int(x));
            }
            if let Some(y) = y_coord {
                params.insert("y".into(), FieldValue::Int(y));
            }
            Ok(("zone_tile".into(), params))
        }
        "charter" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let normalize_charter = |s: &str| -> Option<&'static str> {
                match s.trim().to_ascii_lowercase().as_str() {
                    "organic" | "organic_sprawl" | "sprawl" => Some("organic"),
                    "planned" | "planned_grid" | "grid" => Some("planned"),
                    _ => None,
                }
            };
            let sel_region = resolve_target_region(w, col, eid);
            let mut region = act
                .args
                .iter()
                .find(|a| {
                    a.name
                        .as_deref()
                        .map(|k| k.eq_ignore_ascii_case("region"))
                        .unwrap_or(false)
                })
                .and_then(|a| extract_entity(&a.value));
            let mut charter_raw = act
                .args
                .iter()
                .find(|a| {
                    a.name
                        .as_deref()
                        .map(|k| {
                            k.eq_ignore_ascii_case("charter") || k.eq_ignore_ascii_case("mode")
                        })
                        .unwrap_or(false)
                })
                .and_then(|a| a.value.as_str())
                .map(|s| s.to_string());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if pos.len() >= 2 {
                if pos[0].value.as_str().and_then(normalize_charter).is_some() {
                    if charter_raw.is_none() {
                        charter_raw = pos[0].value.as_str().map(|s| s.to_string());
                    }
                    if region.is_none() {
                        region = extract_entity(&pos[1].value);
                    }
                } else {
                    if region.is_none() {
                        region = extract_entity(&pos[0].value);
                    }
                    if charter_raw.is_none() {
                        charter_raw = pos[1].value.as_str().map(|s| s.to_string());
                    }
                }
            } else if pos.len() == 1 && charter_raw.is_none() {
                charter_raw = pos[0].value.as_str().map(|s| s.to_string());
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "charter requires a region, e.g. `! charter(e5, planned)` or `@r[id=e5] ! charter(planned)`"
                    .to_string()
            })?;
            let raw_c = charter_raw.ok_or_else(|| {
                "charter requires a mode (organic|planned), e.g. `! charter(e5, planned)`"
                    .to_string()
            })?;
            let mode = normalize_charter(&raw_c).ok_or_else(|| {
                format!("unknown urban charter '{raw_c}' (expected organic or planned)")
            })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("charter".into(), FieldValue::Text(mode.to_string()));
            Ok(("set_charter".into(), params))
        }
        "plant_reeds" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "plant_reeds requires a region, e.g. `! plant_reeds(e1)` or `@r[id=e1] ! plant_reeds`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("plant_reeds".into(), params))
        }
        "commission_healers" | "healers" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "commission_healers requires a region, e.g. `! healers(e1)` or `@r[id=e1] ! commission_healers`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("commission_healers".into(), params))
        }
        "quarantine" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "quarantine requires a region, e.g. `! quarantine(e1)` or `@r[id=e1] ! quarantine`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("quarantine".into(), params))
        }
        "sponsor_festival" | "festival" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "sponsor_festival requires a region, e.g. `! festival(e1)` or `@r[id=e1] ! sponsor_festival`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("sponsor_festival".into(), params))
        }
        "repair" | "repair_infra" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let is_explicit_entity = |v: &ValueLit| -> bool {
                matches!(
                    v,
                    ValueLit::Ident(s) | ValueLit::Str(s) if parse_entity_str(s).is_some()
                )
            };
            let extract_amt = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut amount = named_arg(&["amount", "amt", "salvage"]).and_then(extract_amt);
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();

            if sel_region.is_some() {
                if let Some(first) = pos.first() {
                    if is_explicit_entity(&first.value) && region.is_none() {
                        region = extract_entity(&first.value);
                        if amount.is_none() {
                            amount = pos.get(1).and_then(|a| extract_amt(&a.value));
                        }
                    } else if amount.is_none() {
                        amount = extract_amt(&first.value);
                    }
                }
            } else if let Some(first) = pos.first() {
                if is_explicit_entity(&first.value) {
                    if region.is_none() {
                        region = extract_entity(&first.value);
                    }
                    if amount.is_none() {
                        amount = pos.get(1).and_then(|a| extract_amt(&a.value));
                    }
                } else if pos.len() >= 2 && is_explicit_entity(&pos[1].value) {
                    if amount.is_none() {
                        amount = extract_amt(&first.value);
                    }
                    if region.is_none() {
                        region = extract_entity(&pos[1].value);
                    }
                } else {
                    if region.is_none() {
                        region = extract_entity(&first.value);
                    }
                    if amount.is_none() {
                        amount = pos.get(1).and_then(|a| extract_amt(&a.value));
                    }
                }
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "repair requires a region, e.g. `! repair(e1, 2)` or `@r[id=e1] ! repair(2)`"
                    .to_string()
            })?;
            let amt = amount.unwrap_or(2).clamp(1, 20);
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("amount".into(), FieldValue::Int(amt));
            Ok(("repair_infra".into(), params))
        }
        "settle" | "settle_frontier" | "charter_town" => {
            let rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid))
                .ok_or_else(|| {
                    "settle requires an unclaimed frontier region, e.g. `! settle(e6)` or `@r[id=e6] ! settle`"
                        .to_string()
                })?;
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("settle_frontier".into(), params))
        }
        "found_guild" | "guild" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let is_entity_lit = |v: &ValueLit| -> bool {
                match v {
                    ValueLit::Int(n) => *n >= 0,
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s).is_some(),
                    _ => false,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut code = named_arg(&["code", "skill_code", "id"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut name = named_arg(&["name", "title"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut aptitude = named_arg(&["aptitude", "apt", "stat"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if code.is_none() {
                code = pos.first().and_then(|a| a.value.as_str()).map(str::to_string);
            }
            if name.is_none() {
                name = pos.get(1).and_then(|a| a.value.as_str()).map(str::to_string);
            }
            if pos.len() >= 4 {
                if region.is_none() && is_entity_lit(&pos[2].value) {
                    region = extract_entity(&pos[2].value);
                }
                if aptitude.is_none() {
                    aptitude = pos[3].value.as_str().map(str::to_string);
                }
            } else if pos.len() == 3 {
                if is_entity_lit(&pos[2].value) && region.is_none() {
                    region = extract_entity(&pos[2].value);
                } else if aptitude.is_none() {
                    aptitude = pos[2].value.as_str().map(str::to_string);
                }
            }

            let raw_code = code.ok_or_else(|| {
                "found_guild requires a skill code, e.g. `! found_guild(signal_corps, \"Signal Corps\", e1, wit)`"
                    .to_string()
            })?;
            let clean_code = raw_code.trim().to_ascii_lowercase().replace(' ', "_");
            if clean_code.is_empty() {
                return Err("found_guild skill code cannot be empty".to_string());
            }
            let clean_name = name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| clean_code.replace('_', " "));
            let rid = region.or(sel_region).ok_or_else(|| {
                "found_guild requires a region, e.g. `! found_guild(signal_corps, \"Signal Corps\", e1, wit)` or `@r[id=e1] ! found_guild(signal_corps, Signal_Corps, wit)`"
                    .to_string()
            })?;
            let raw_apt = aptitude.unwrap_or_else(|| "wit".to_string());
            let clean_apt = match raw_apt.trim().to_ascii_lowercase().as_str() {
                "str" | "strength" => "strength",
                "dex" | "dexterity" => "dexterity",
                "wit" | "int" | "intellect" | "mind" => "wit",
                "att" | "attunement" | "intuition" => "attunement",
                "pre" | "pres" | "presence" | "cha" | "charisma" => "presence",
                other => {
                    return Err(format!(
                        "unknown aptitude '{other}' in found_guild (expected strength, dexterity, wit, attunement, or presence)"
                    ));
                }
            };

            params.insert("code".into(), FieldValue::Text(clean_code));
            params.insert("name".into(), FieldValue::Text(clean_name));
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("aptitude".into(), FieldValue::Text(clean_apt.to_string()));
            Ok(("found_guild".into(), params))
        }
        "prototype" | "proto" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut preset = named_arg(&["preset", "design", "name"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let mut couplers: Vec<String> = Vec::new();
            if let Some(cv) = named_arg(&["couplers", "coupler"]) {
                if let Some(s) = cv.as_str() {
                    for part in s.split(',') {
                        let t = part.trim();
                        if !t.is_empty() {
                            couplers.push(t.to_string());
                        }
                    }
                }
            }

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut rest_start = 0usize;
            if region.is_none() {
                if let Some(first) = pos.first() {
                    if let Some(r) = extract_entity(&first.value) {
                        region = Some(r);
                        rest_start = 1;
                    }
                }
            }

            let rem: Vec<String> = pos[rest_start..]
                .iter()
                .filter_map(|a| a.value.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();

            if preset.is_none() && couplers.is_empty() {
                if rem.len() == 1 && !rem[0].contains(':') {
                    preset = Some(rem[0].clone());
                } else if !rem.is_empty() {
                    couplers = rem;
                }
            } else if !rem.is_empty() {
                couplers.extend(rem);
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "prototype requires a region, e.g. `! prototype(e1, steam_piston)` or `@r[id=e1] ! prototype(hydro_dynamo)`"
                    .to_string()
            })?;
            if preset.is_none() && couplers.is_empty() {
                return Err(
                    "prototype requires a preset (e.g. `steam_piston`) or couplers (e.g. `heat_vessel:coal:iron, pressure_to_torque:steam:iron`)"
                        .to_string(),
                );
            }

            params.insert("region".into(), FieldValue::Entity(rid));
            if let Some(p) = preset {
                params.insert("preset".into(), FieldValue::Text(p));
            }
            if !couplers.is_empty() {
                params.insert("couplers".into(), FieldValue::List(couplers));
            }
            Ok(("prototype".into(), params))
        }
        "adopt_blueprint" | "adopt" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut blueprint_id =
                named_arg(&["blueprint_id", "blueprint", "bp", "id"]).and_then(extract_blueprint_id);
            let mut region = named_arg(&["region", "target", "to"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if blueprint_id.is_none() {
                if let Some(first) = pos.first() {
                    if let Some(bid) = extract_blueprint_id(&first.value) {
                        blueprint_id = Some(bid);
                        if region.is_none() {
                            if let Some(second) = pos.get(1) {
                                region = extract_entity(&second.value);
                            }
                        }
                    } else if col == Collection::Techs {
                        blueprint_id = w
                            .tech_blueprints
                            .iter()
                            .find(|bp| bp.id as u64 == eid.0)
                            .or_else(|| w.tech_blueprints.get(eid.0.saturating_sub(1) as usize))
                            .map(|bp| bp.id);
                        if region.is_none() {
                            region = extract_entity(&first.value);
                        }
                    }
                } else if col == Collection::Techs {
                    blueprint_id = w
                        .tech_blueprints
                        .iter()
                        .find(|bp| bp.id as u64 == eid.0)
                        .or_else(|| w.tech_blueprints.get(eid.0.saturating_sub(1) as usize))
                        .map(|bp| bp.id);
                }
            } else if region.is_none() {
                if let Some(first) = pos.first() {
                    region = extract_entity(&first.value);
                }
            }

            let bp_id = blueprint_id.ok_or_else(|| {
                "adopt_blueprint requires a blueprint id, e.g. `! adopt_blueprint(1, e2)` or `@r[id=e2] ! adopt_blueprint(1)`"
                    .to_string()
            })?;
            let rid = region.or(sel_region).ok_or_else(|| {
                "adopt_blueprint requires a target region, e.g. `! adopt_blueprint(1, e2)` or `@r[id=e2] ! adopt_blueprint(1)`"
                    .to_string()
            })?;

            params.insert("blueprint_id".into(), FieldValue::Int(bp_id as i64));
            params.insert("region".into(), FieldValue::Entity(rid));
            Ok(("adopt_blueprint".into(), params))
        }
        "raise_levy" | "levy" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_count = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "home", "from"]).and_then(extract_entity);
            let mut count =
                named_arg(&["count", "size", "members", "n"]).and_then(extract_count);
            let mut target = named_arg(&["target", "to", "dest"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if region.is_none() {
                if let Some(sr) = sel_region {
                    if pos.len() >= 2
                        && extract_explicit_entity(&pos[0].value).is_some()
                        && extract_count(&pos[1].value).is_some()
                    {
                        region = extract_explicit_entity(&pos[0].value);
                        idx = 1;
                    } else {
                        region = Some(sr);
                    }
                } else if let Some(first) = pos.first() {
                    if let Some(r) = extract_entity(&first.value) {
                        region = Some(r);
                        idx = 1;
                    }
                }
            }

            for arg in &pos[idx..] {
                if count.is_none() {
                    if let Some(n) = extract_count(&arg.value) {
                        count = Some(n);
                        continue;
                    }
                }
                if target.is_none() {
                    if let Some(t) = extract_entity(&arg.value) {
                        target = Some(t);
                    }
                }
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "raise_levy requires a region, e.g. `! raise_levy(e1, 8, e2)` or `@r[id=e1] ! raise_levy(8, e2)`"
                    .to_string()
            })?;
            let cnt = count.unwrap_or(6);
            if cnt <= 0 {
                return Err("raise_levy count must be positive".to_string());
            }

            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("count".into(), FieldValue::Int(cnt));
            if let Some(t) = target {
                params.insert("target".into(), FieldValue::Entity(t));
            }
            Ok(("raise_levy".into(), params))
        }
        "march_levy" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_levy_id = if col == Collection::Levies {
                w.levies
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.levies.iter().find(|l| l.id as u64 == eid.0))
                    .map(|l| l.id as i64)
            } else {
                None
            };
            let mut levy_id = named_arg(&["levy_id", "levy", "id"]).and_then(extract_levy_id);
            let mut target = named_arg(&["target", "to", "region", "dest"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if levy_id.is_none() {
                if let Some(slid) = sel_levy_id {
                    if pos.len() >= 2
                        && extract_levy_id(&pos[0].value).is_some()
                        && extract_entity(&pos[1].value).is_some()
                    {
                        levy_id = extract_levy_id(&pos[0].value);
                        if target.is_none() {
                            target = extract_entity(&pos[1].value);
                        }
                    } else {
                        levy_id = Some(slid);
                        if target.is_none() {
                            if let Some(first) = pos.first() {
                                target = extract_entity(&first.value);
                            }
                        }
                    }
                } else {
                    if let Some(first) = pos.first() {
                        levy_id = extract_levy_id(&first.value);
                    }
                    if target.is_none() {
                        if let Some(second) = pos.get(1) {
                            target = extract_entity(&second.value);
                        }
                    }
                }
            } else if target.is_none() {
                if let Some(first) = pos.first() {
                    target = extract_entity(&first.value);
                }
            }

            let lid = levy_id.ok_or_else(|| {
                "march_levy requires a levy_id, e.g. `! march_levy(1, e3)` or `@levy[id=1] ! march_levy(e3)`"
                    .to_string()
            })?;
            let tid = target.ok_or_else(|| {
                "march_levy requires a target region, e.g. `! march_levy(1, e3)` or `@levy[id=1] ! march_levy(e3)`"
                    .to_string()
            })?;

            params.insert("levy_id".into(), FieldValue::Int(lid));
            params.insert("target".into(), FieldValue::Entity(tid));
            Ok(("march_levy".into(), params))
        }
        "demobilize" | "disband" => {
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let sel_levy_id = if col == Collection::Levies {
                w.levies
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.levies.iter().find(|l| l.id as u64 == eid.0))
                    .map(|l| l.id as i64)
            } else {
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let lid = named_arg(&["levy_id", "levy", "id"])
                .and_then(extract_levy_id)
                .or_else(|| pos.first().and_then(|a| extract_levy_id(&a.value)))
                .or(sel_levy_id)
                .ok_or_else(|| {
                    "demobilize requires a levy_id, e.g. `! demobilize(1)` or `@levy[id=1] ! demobilize`"
                        .to_string()
                })?;

            params.insert("levy_id".into(), FieldValue::Int(lid));
            Ok(("demobilize".into(), params))
        }
        "dispatch_supply" | "resupply" => {
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let sel_levy_id = match col {
                Collection::Levies => w
                    .levies
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.levies.iter().find(|l| l.id as u64 == eid.0))
                    .map(|l| l.id as i64),
                Collection::Supplies => w
                    .supply_trains
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.supply_trains.iter().find(|s| s.id as u64 == eid.0))
                    .map(|s| s.levy_id as i64),
                _ => None,
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let lid = named_arg(&["levy_id", "levy", "id"])
                .and_then(extract_levy_id)
                .or_else(|| pos.first().and_then(|a| extract_levy_id(&a.value)))
                .or(sel_levy_id)
                .ok_or_else(|| {
                    "dispatch_supply requires a levy_id, e.g. `! dispatch_supply(1)` or `@levy[id=1] ! dispatch_supply`"
                        .to_string()
                })?;

            params.insert("levy_id".into(), FieldValue::Int(lid));
            Ok(("dispatch_supply".into(), params))
        }
        "scout" | "range" => {
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s)
                        if s.starts_with('e') || s.starts_with('E') =>
                    {
                        parse_entity_str(s)
                    }
                    _ => None,
                }
            };
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_coord = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "from", "origin"]).and_then(extract_entity);
            let mut dir = named_arg(&["dir", "direction"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());
            let mut target_x = named_arg(&["target_x", "tx", "x"]).and_then(extract_coord);
            let mut target_y = named_arg(&["target_y", "ty", "y"]).and_then(extract_coord);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if region.is_none() {
                if let Some(first) = pos.first() {
                    if let Some(r) = extract_explicit_entity(&first.value) {
                        region = Some(r);
                        idx = 1;
                    }
                }
            }
            if region.is_none() {
                region = sel_region;
            }

            let rem = &pos[idx..];
            if rem.len() >= 2 && target_x.is_none() && target_y.is_none() {
                if let (Some(tx), Some(ty)) = (
                    extract_coord(&rem[0].value),
                    extract_coord(&rem[1].value),
                ) {
                    target_x = Some(tx);
                    target_y = Some(ty);
                }
            }
            if dir.is_none() && target_x.is_none() {
                if let Some(first_rem) = rem.first() {
                    if let Some(dest_r) = extract_explicit_entity(&first_rem.value) {
                        if let Some(anchor) = w.worldmap.settlement_anchor(dest_r) {
                            target_x = Some(anchor.x as i64);
                            target_y = Some(anchor.y as i64);
                        } else {
                            dir = Some(dest_r.to_string());
                        }
                    } else if let Some(s) = first_rem.value.as_str() {
                        let t = s.trim().to_ascii_lowercase();
                        if !t.is_empty() {
                            dir = Some(t);
                        }
                    }
                }
            }

            if let Some(rid) = region {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            if let Some(d) = dir {
                params.insert("dir".into(), FieldValue::Text(d));
            }
            if let Some(tx) = target_x {
                params.insert("target_x".into(), FieldValue::Int(tx));
            }
            if let Some(ty) = target_y {
                params.insert("target_y".into(), FieldValue::Int(ty));
            }
            Ok(("scout".into(), params))
        }
        "build_corridor" | "blaze_road" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut from_r = named_arg(&["from", "from_region", "origin", "region"])
                .and_then(extract_entity);
            let mut to_r =
                named_arg(&["to", "to_region", "dest", "target"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if sel_region.is_some() {
                if from_r.is_none() && to_r.is_none() && pos.len() >= 2 {
                    from_r = extract_entity(&pos[0].value);
                    to_r = extract_entity(&pos[1].value);
                } else {
                    if from_r.is_none() {
                        from_r = sel_region;
                    }
                    if to_r.is_none() {
                        if let Some(first) = pos.first() {
                            to_r = extract_entity(&first.value);
                        }
                    }
                }
            } else {
                let mut pos_idx = 0usize;
                if from_r.is_none() {
                    if let Some(first) = pos.get(pos_idx) {
                        from_r = extract_entity(&first.value);
                        pos_idx += 1;
                    }
                }
                if to_r.is_none() {
                    if let Some(next) = pos.get(pos_idx) {
                        to_r = extract_entity(&next.value);
                    }
                }
            }

            let from_id = from_r.ok_or_else(|| {
                "build_corridor requires origin and destination regions, e.g. `! build_corridor(e1, e3)` or `@r[id=e1] ! build_corridor(e3)`"
                    .to_string()
            })?;
            let to_id = to_r.ok_or_else(|| {
                "build_corridor requires a destination region, e.g. `! build_corridor(e1, e3)` or `@r[id=e1] ! build_corridor(e3)`"
                    .to_string()
            })?;
            if from_id == to_id {
                return Err("build_corridor requires two distinct regions".to_string());
            }

            params.insert("from".into(), FieldValue::Entity(from_id));
            params.insert("to".into(), FieldValue::Entity(to_id));
            Ok(("build_corridor".into(), params))
        }
        "mint_coin" | "mint" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut metal_raw = named_arg(&["metal", "commodity", "good"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut amount = named_arg(&["amount", "amt", "qty"]).and_then(extract_i64);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if region.is_none() {
                if let Some(sr) = sel_region {
                    if pos.len() >= 3 && extract_explicit_entity(&pos[0].value).is_some() {
                        region = extract_explicit_entity(&pos[0].value);
                        idx = 1;
                    } else {
                        region = Some(sr);
                    }
                } else if let Some(first) = pos.first() {
                    if let Some(r) = extract_entity(&first.value) {
                        region = Some(r);
                        idx = 1;
                    }
                }
            }
            if metal_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        metal_raw = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if amount.is_none() {
                if let Some(a) = pos.get(idx) {
                    amount = extract_i64(&a.value);
                }
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "mint_coin requires a region, e.g. `! mint_coin(e1, salvage_alloy, 4)` or `@r[id=e1] ! mint_coin(copper_wire, 6)`"
                    .to_string()
            })?;
            let raw_metal = metal_raw.ok_or_else(|| {
                "mint_coin requires a metal commodity (salvage_alloy|copper_wire|copper_ore|iron_ingot)"
                    .to_string()
            })?;
            let ck = CommodityKind::parse(&raw_metal).ok_or_else(|| {
                format!(
                    "unknown metal commodity '{raw_metal}' in mint_coin (expected salvage_alloy, copper_wire, copper_ore, or iron_ingot)"
                )
            })?;
            let amt = amount.ok_or_else(|| {
                "mint_coin requires a positive amount, e.g. `! mint_coin(e1, salvage_alloy, 4)`"
                    .to_string()
            })?;
            if amt <= 0 {
                return Err("mint_coin amount must be positive".to_string());
            }

            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("metal".into(), FieldValue::Text(ck.code().to_string()));
            params.insert("amount".into(), FieldValue::Int(amt));
            Ok(("mint_coin".into(), params))
        }
        "tariff_good" => {
            let comm_raw = arg_str(&act.args, 0, &["commodity", "good"]).ok_or_else(|| {
                "tariff_good requires a commodity, e.g. `! tariff_good(copper_ore, 0.25)`"
                    .to_string()
            })?;
            let ck = CommodityKind::parse(comm_raw).ok_or_else(|| {
                format!("unknown commodity '{comm_raw}' in tariff_good")
            })?;
            let rate = arg_f64(&act.args, 1, &["rate", "tariff"]).ok_or_else(|| {
                "tariff_good requires a numeric rate, e.g. `! tariff_good(copper_ore, 0.25)`"
                    .to_string()
            })?;
            if !rate.is_finite() || rate < 0.0 {
                return Err("tariff_good rate must be a non-negative number".to_string());
            }

            params.insert("commodity".into(), FieldValue::Text(ck.code().to_string()));
            params.insert("rate".into(), FieldValue::Float(rate));
            Ok(("tariff_good".into(), params))
        }
        "embargo" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let is_lift_word = |s: &str| -> bool {
                matches!(
                    s.trim().to_ascii_lowercase().as_str(),
                    "lift" | "clear" | "remove" | "end" | "off" | "unembargo"
                )
            };

            let mut target = named_arg(&["target", "actor", "target_actor"]).and_then(|v| {
                extract_entity(v).or_else(|| v.as_str().and_then(|s| resolve_actor_ref(w, s)))
            });
            let mut commodity_raw = named_arg(&["commodity", "good"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut lift = named_arg(&["lift", "clear", "remove"]).and_then(|v| match v {
                ValueLit::Bool(b) => Some(*b),
                ValueLit::Ident(s) | ValueLit::Str(s) => Some(is_lift_word(s)),
                _ => None,
            });

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if target.is_none() {
                if let Some(first) = pos.first() {
                    target = extract_entity(&first.value)
                        .or_else(|| first.value.as_str().and_then(|s| resolve_actor_ref(w, s)));
                    idx = 1;
                }
            }
            for arg in &pos[idx..] {
                match &arg.value {
                    ValueLit::Bool(b) => {
                        if lift.is_none() {
                            lift = Some(*b);
                        }
                    }
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        if is_lift_word(s) {
                            lift = Some(true);
                        } else if commodity_raw.is_none() {
                            commodity_raw = Some(s.clone());
                        }
                    }
                    _ => {}
                }
            }

            let target_id = target.ok_or_else(|| {
                "embargo requires a target actor id or name, e.g. `! embargo(e84, crude_oil)` or `! embargo(e84, all)`"
                    .to_string()
            })?;
            params.insert("target".into(), FieldValue::Entity(target_id));

            if let Some(raw_c) = commodity_raw {
                let norm = raw_c.trim().to_ascii_lowercase();
                if !norm.is_empty() && norm != "all" && norm != "*" {
                    let ck = CommodityKind::parse(&raw_c).ok_or_else(|| {
                        format!("unknown commodity '{raw_c}' in embargo (or use `all`)")
                    })?;
                    params.insert("commodity".into(), FieldValue::Text(ck.code().to_string()));
                }
            }
            if let Some(l) = lift {
                params.insert("lift".into(), FieldValue::Bool(l));
            }
            Ok(("embargo".into(), params))
        }
        "export_floor" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut commodity_raw = named_arg(&["commodity", "good"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut min_stock =
                named_arg(&["min_stock", "min", "floor", "stock", "amount", "qty"])
                    .and_then(extract_i64);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if region.is_none() {
                if let Some(sr) = sel_region {
                    if pos.len() >= 3 && extract_explicit_entity(&pos[0].value).is_some() {
                        region = extract_explicit_entity(&pos[0].value);
                        idx = 1;
                    } else {
                        region = Some(sr);
                    }
                } else if let Some(first) = pos.first() {
                    if let Some(r) = extract_entity(&first.value) {
                        region = Some(r);
                        idx = 1;
                    }
                }
            }
            if commodity_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        commodity_raw = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if min_stock.is_none() {
                if let Some(a) = pos.get(idx) {
                    min_stock = extract_i64(&a.value);
                }
            }

            let rid = region.or(sel_region).ok_or_else(|| {
                "export_floor requires a region, e.g. `! export_floor(e1, coal, 20)`".to_string()
            })?;
            let raw_c = commodity_raw.ok_or_else(|| {
                "export_floor requires a commodity, e.g. `! export_floor(e1, coal, 20)`".to_string()
            })?;
            let ck = CommodityKind::parse(&raw_c).ok_or_else(|| {
                format!("unknown commodity '{raw_c}' in export_floor")
            })?;
            let floor = min_stock.ok_or_else(|| {
                "export_floor requires a non-negative min_stock, e.g. `! export_floor(e1, coal, 20)`"
                    .to_string()
            })?;
            if floor < 0 {
                return Err("export_floor min_stock must be non-negative".to_string());
            }

            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("commodity".into(), FieldValue::Text(ck.code().to_string()));
            params.insert("min_stock".into(), FieldValue::Int(floor));
            Ok(("export_floor".into(), params))
        }
        "ship_good" | "ship" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut from_r =
                named_arg(&["from", "from_region", "origin"]).and_then(extract_entity);
            let mut to_r =
                named_arg(&["to", "to_region", "dest", "target"]).and_then(extract_entity);
            let mut commodity_raw = named_arg(&["commodity", "good"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut qty = named_arg(&["qty", "amount", "amt", "quantity"]).and_then(extract_i64);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if sel_region.is_some() {
                if from_r.is_none() && to_r.is_none() && pos.len() >= 4 {
                    from_r = extract_entity(&pos[0].value);
                    to_r = extract_entity(&pos[1].value);
                    idx = 2;
                } else {
                    if from_r.is_none() {
                        from_r = sel_region;
                    }
                    if to_r.is_none() {
                        if let Some(a) = pos.get(idx) {
                            to_r = extract_entity(&a.value);
                            idx += 1;
                        }
                    }
                }
            } else if from_r.is_none() && to_r.is_none() {
                // Distinguish 4-arg `(from, to, commodity, qty)` from 3-arg `(to, commodity, qty)`.
                let second_is_entity = pos
                    .get(1)
                    .map(|a| {
                        extract_explicit_entity(&a.value).is_some()
                            || (extract_entity(&a.value).is_some()
                                && (pos.len() >= 4 || (commodity_raw.is_some() && qty.is_some())))
                    })
                    .unwrap_or(false);
                if second_is_entity {
                    if let Some(a) = pos.get(idx) {
                        from_r = extract_entity(&a.value);
                        idx += 1;
                    }
                    if let Some(a) = pos.get(idx) {
                        to_r = extract_entity(&a.value);
                        idx += 1;
                    }
                } else if let Some(a) = pos.get(idx) {
                    to_r = extract_entity(&a.value);
                    idx += 1;
                }
            } else {
                if from_r.is_none() {
                    if let Some(a) = pos.get(idx) {
                        if extract_explicit_entity(&a.value).is_some()
                            || (extract_entity(&a.value).is_some()
                                && commodity_raw.is_some()
                                && qty.is_some())
                        {
                            from_r = extract_entity(&a.value);
                            idx += 1;
                        }
                    }
                }
                if to_r.is_none() {
                    if let Some(a) = pos.get(idx) {
                        to_r = extract_entity(&a.value);
                        idx += 1;
                    }
                }
            }
            if commodity_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        commodity_raw = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if qty.is_none() {
                if let Some(a) = pos.get(idx) {
                    qty = extract_i64(&a.value);
                }
            }

            let to_id = to_r.ok_or_else(|| {
                "ship_good requires a destination region, e.g. `! ship_good(e7, grain, 40)` or `! ship_good(e1, e7, grain, 40)`"
                    .to_string()
            })?;
            if let Some(from_id) = from_r {
                if from_id == to_id {
                    return Err("ship_good requires two distinct regions".to_string());
                }
            }
            let raw_c = commodity_raw.ok_or_else(|| {
                "ship_good requires a commodity, e.g. `! ship_good(e7, grain, 40)` or `! ship_good(e1, e7, grain, 40)`"
                    .to_string()
            })?;
            let ck = CommodityKind::parse(&raw_c).ok_or_else(|| {
                format!("unknown commodity '{raw_c}' in ship_good")
            })?;
            let q = qty.ok_or_else(|| {
                "ship_good requires a positive qty, e.g. `! ship_good(e7, grain, 40)` or `! ship_good(e1, e7, grain, 40)`"
                    .to_string()
            })?;
            if q <= 0 {
                return Err("ship_good qty must be positive".to_string());
            }

            if let Some(from_id) = from_r {
                params.insert("from".into(), FieldValue::Entity(from_id));
            }
            params.insert("to".into(), FieldValue::Entity(to_id));
            params.insert("commodity".into(), FieldValue::Text(ck.code().to_string()));
            params.insert("qty".into(), FieldValue::Int(q));
            Ok(("ship_good".into(), params))
        }
        "future" | "speculate" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut side_raw = named_arg(&["side", "dir", "position"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut region = named_arg(&["region", "target"]).and_then(extract_entity);
            let mut commodity_raw = named_arg(&["commodity", "good"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut qty = named_arg(&["qty", "amount", "amt", "quantity"]).and_then(extract_i64);
            let mut maturity =
                named_arg(&["maturity", "ticks", "horizon", "expiry"]).and_then(extract_i64);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if side_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        side_raw = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if region.is_none() {
                if let Some(sr) = sel_region {
                    if pos
                        .get(idx)
                        .and_then(|a| extract_explicit_entity(&a.value))
                        .is_some()
                    {
                        region = extract_explicit_entity(&pos[idx].value);
                        idx += 1;
                    } else {
                        region = Some(sr);
                    }
                } else if let Some(a) = pos.get(idx) {
                    if let Some(r) = extract_entity(&a.value) {
                        region = Some(r);
                        idx += 1;
                    }
                }
            }
            if commodity_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        commodity_raw = Some(s.to_string());
                        idx += 1;
                    }
                }
            }
            if qty.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(q) = extract_i64(&a.value) {
                        qty = Some(q);
                        idx += 1;
                    }
                }
            }
            if maturity.is_none() {
                if let Some(a) = pos.get(idx) {
                    maturity = extract_i64(&a.value);
                }
            }

            let raw_side = side_raw.ok_or_else(|| {
                "future requires a side (buy|sell|long|short), e.g. `! future(buy, e1, coal, 20, 48)`"
                    .to_string()
            })?;
            let side = match raw_side.trim().to_ascii_lowercase().as_str() {
                "buy" | "long" | "bid" => "buy",
                "sell" | "short" | "ask" => "sell",
                other => {
                    return Err(format!(
                        "unknown future side '{other}' (expected buy, sell, long, or short)"
                    ));
                }
            };
            let rid = region.or(sel_region).ok_or_else(|| {
                "future requires a region, e.g. `! future(buy, e1, coal, 20, 48)`".to_string()
            })?;
            let raw_c = commodity_raw.ok_or_else(|| {
                "future requires a commodity, e.g. `! future(buy, e1, coal, 20, 48)`".to_string()
            })?;
            let ck = CommodityKind::parse(&raw_c).ok_or_else(|| {
                format!("unknown commodity '{raw_c}' in future")
            })?;
            let q = qty.ok_or_else(|| {
                "future requires a positive qty, e.g. `! future(buy, e1, coal, 20, 48)`".to_string()
            })?;
            if q <= 0 {
                return Err("future qty must be positive".to_string());
            }
            if let Some(m) = maturity {
                if m <= 0 {
                    return Err("future maturity must be positive".to_string());
                }
            }

            params.insert("side".into(), FieldValue::Text(side.to_string()));
            params.insert("region".into(), FieldValue::Entity(rid));
            params.insert("commodity".into(), FieldValue::Text(ck.code().to_string()));
            params.insert("qty".into(), FieldValue::Int(q));
            if let Some(m) = maturity {
                params.insert("maturity".into(), FieldValue::Int(m));
            }
            Ok(("future".into(), params))
        }
        "prospect" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let region = if let Some(v) = named_arg(&["region", "target", "from"]) {
                let rid = extract_entity(v).ok_or_else(|| {
                    "prospect requires a valid region entity id, e.g. `! prospect(e1)` or `! prospect(region=e1)`"
                        .to_string()
                })?;
                Some(rid)
            } else if let Some(first) = pos.first() {
                let rid = extract_entity(&first.value).ok_or_else(|| {
                    "prospect requires a valid region entity id, e.g. `! prospect(e1)` or `! prospect()`"
                        .to_string()
                })?;
                Some(rid)
            } else {
                resolve_target_region(w, col, eid)
            };
            if let Some(rid) = region {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("prospect".into(), params))
        }
        "claim_seam" => {
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let seam_id = named_arg(&["seam_id", "seam", "id"])
                .and_then(extract_seam_id)
                .or_else(|| pos.first().and_then(|a| extract_seam_id(&a.value)))
                .or_else(|| {
                    if col == Collection::Seams && eid.0 > 0 {
                        Some(eid.0 as i64)
                    } else {
                        None
                    }
                })
                .ok_or_else(|| {
                    "claim_seam requires a positive seam id, e.g. `! claim_seam(14)` or `! claim_seam(seam=14)`"
                        .to_string()
                })?;
            params.insert("seam_id".into(), FieldValue::Int(seam_id));
            Ok(("claim_seam".into(), params))
        }
        "claim_land" => {
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            let mut x = named_arg(&["x", "tx", "target_x"]).and_then(extract_i64);
            let mut y = named_arg(&["y", "ty", "target_y"]).and_then(extract_i64);
            let mut radius = named_arg(&["radius", "r", "size"]).and_then(extract_i64);
            let mut name = named_arg(&["name", "label", "title"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            if x.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = extract_i64(&a.value) {
                        x = Some(v);
                        idx += 1;
                    }
                }
            }
            if y.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = extract_i64(&a.value) {
                        y = Some(v);
                        idx += 1;
                    }
                }
            }
            if radius.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = extract_i64(&a.value) {
                        radius = Some(v);
                        idx += 1;
                    }
                }
            }
            if name.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            name = Some(trimmed.to_string());
                        }
                    }
                }
            }

            let x_val = x.ok_or_else(|| {
                "claim_land requires x and y coordinates, e.g. `! claim_land(128, 128, 16, \"Midland Fork\")` or `! claim_land(x=128, y=128, radius=16)`"
                    .to_string()
            })?;
            let y_val = y.ok_or_else(|| {
                "claim_land requires x and y coordinates, e.g. `! claim_land(128, 128, 16, \"Midland Fork\")`"
                    .to_string()
            })?;
            if x_val < 0 || y_val < 0 {
                return Err("claim_land coordinates x and y must be non-negative".to_string());
            }
            if let Some(r) = radius {
                if r <= 0 {
                    return Err("claim_land radius must be positive".to_string());
                }
            }

            params.insert("x".into(), FieldValue::Int(x_val));
            params.insert("y".into(), FieldValue::Int(y_val));
            if let Some(r) = radius {
                params.insert("radius".into(), FieldValue::Int(r));
            }
            if let Some(n) = name {
                params.insert("name".into(), FieldValue::Text(n));
            }
            Ok(("claim_land".into(), params))
        }
        "renounce_claim" | "cede_claim" => {
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let extract_claim_id = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) if *n > 0 => Some(*n),
                    ValueLit::Float(f) if *f >= 1.0 => Some(f.round() as i64),
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        let trimmed = s.trim();
                        let stripped = trimmed
                            .strip_prefix("claim:")
                            .or_else(|| trimmed.strip_prefix("CLAIM:"))
                            .or_else(|| trimmed.strip_prefix("claim"))
                            .or_else(|| trimmed.strip_prefix("CLAIM"))
                            .or_else(|| trimmed.strip_prefix('c'))
                            .or_else(|| trimmed.strip_prefix('C'))
                            .or_else(|| trimmed.strip_prefix('e'))
                            .or_else(|| trimmed.strip_prefix('E'))
                            .unwrap_or(trimmed);
                        stripped.parse::<i64>().ok().filter(|&n| n > 0)
                    }
                    _ => None,
                }
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut claim_id = named_arg(&["claim_id", "id", "claim"]).and_then(extract_claim_id);
            let mut name = named_arg(&["name", "label", "title"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            if claim_id.is_none() && name.is_none() {
                if let Some(a) = pos.first() {
                    if let Some(cid) = extract_claim_id(&a.value) {
                        claim_id = Some(cid);
                    } else if let Some(s) = a.value.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            name = Some(trimmed.to_string());
                        }
                    }
                }
            }

            if claim_id.is_none() && name.is_none() {
                return Err(
                    "renounce_claim requires a claim_id or claim name, e.g. `! renounce_claim(8)` or `! renounce_claim(\"Midland Fork\")`"
                        .to_string(),
                );
            }
            if let Some(cid) = claim_id {
                params.insert("claim_id".into(), FieldValue::Int(cid));
            }
            if let Some(n) = name {
                params.insert("name".into(), FieldValue::Text(n));
            }
            Ok(("renounce_claim".into(), params))
        }
        "land_rights" => {
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s)
                        if s.starts_with('e') || s.starts_with('E') =>
                    {
                        parse_entity_str(s)
                    }
                    _ => None,
                }
            };
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut region = named_arg(&["region", "target", "id"]).and_then(extract_entity);
            let mut tenure_raw = named_arg(&["tenure", "rights", "mode", "regime"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if region.is_none() {
                if let Some(first) = pos.first() {
                    if let Some(r) = extract_explicit_entity(&first.value) {
                        region = Some(r);
                        idx = 1;
                    } else if sel_region.is_none()
                        && (pos.len() >= 2 || tenure_raw.is_some())
                    {
                        if let Some(r) = extract_entity(&first.value) {
                            region = Some(r);
                            idx = 1;
                        }
                    }
                }
            }
            if region.is_none() {
                region = sel_region;
            }
            if tenure_raw.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(s) = a.value.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            tenure_raw = Some(trimmed.to_string());
                        }
                    }
                }
            }

            let raw_t = tenure_raw.ok_or_else(|| {
                "land_rights requires a tenure (commons|freehold|guild_charter|crown_lease), e.g. `! land_rights(e1, freehold)` or `@r[own] ! land_rights(crown_lease)`"
                    .to_string()
            })?;
            let parsed = LandTenure::parse(&raw_t).ok_or_else(|| {
                format!(
                    "unknown land_rights tenure '{raw_t}' (expected commons, freehold, guild_charter, or crown_lease)"
                )
            })?;
            if let Some(rid) = region {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            params.insert("tenure".into(), FieldValue::Text(parsed.code().to_string()));
            Ok(("land_rights".into(), params))
        }
        verb @ ("found_city" | "found_fob") => {
            let extract_explicit_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s)
                        if s.starts_with('e') || s.starts_with('E') =>
                    {
                        parse_entity_str(s)
                    }
                    _ => None,
                }
            };
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let extract_i64 = |v: &ValueLit| -> Option<i64> {
                match v {
                    ValueLit::Int(n) => Some(*n),
                    ValueLit::Float(f) => Some(f.round() as i64),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut from = named_arg(&["from", "origin", "region"]).and_then(extract_entity);
            let mut x = named_arg(&["x", "tx", "target_x"]).and_then(extract_i64);
            let mut y = named_arg(&["y", "ty", "target_y"]).and_then(extract_i64);
            let mut name = named_arg(&["name", "label", "title"])
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;

            // Tolerate (from, x, y, name) if arg 0 is an explicit Entity (e.g. e1)
            if from.is_none() {
                if let Some(first) = pos.first() {
                    if let Some(r) = extract_explicit_entity(&first.value) {
                        from = Some(r);
                        idx = 1;
                    }
                }
            }
            if x.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = extract_i64(&a.value) {
                        x = Some(v);
                        idx += 1;
                    }
                }
            }
            if y.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = extract_i64(&a.value) {
                        y = Some(v);
                        idx += 1;
                    }
                }
            }
            while idx < pos.len() {
                let val = &pos[idx].value;
                if from.is_none() {
                    if let Some(r) = extract_explicit_entity(val) {
                        from = Some(r);
                        idx += 1;
                        continue;
                    }
                }
                if name.is_none() {
                    if let Some(s) = val.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() {
                            name = Some(trimmed.to_string());
                            idx += 1;
                            continue;
                        }
                    }
                }
                if from.is_none() {
                    if let Some(r) = extract_entity(val) {
                        from = Some(r);
                        idx += 1;
                        continue;
                    }
                }
                idx += 1;
            }
            if from.is_none() {
                from = sel_region;
            }

            let x_val = x.ok_or_else(|| {
                format!(
                    "{verb} requires x and y coordinates, e.g. `! {verb}(128, 128, \"Bridgeport\", e1)` or `! {verb}(x=128, y=128)`"
                )
            })?;
            let y_val = y.ok_or_else(|| {
                format!(
                    "{verb} requires x and y coordinates, e.g. `! {verb}(128, 128, \"Bridgeport\")`"
                )
            })?;
            if x_val < 0 || y_val < 0 {
                return Err(format!("{verb} coordinates x and y must be non-negative"));
            }

            params.insert("x".into(), FieldValue::Int(x_val));
            params.insert("y".into(), FieldValue::Int(y_val));
            if let Some(n) = name {
                params.insert("name".into(), FieldValue::Text(n));
            }
            if let Some(r) = from {
                params.insert("from".into(), FieldValue::Entity(r));
            }
            Ok((verb.to_string(), params))
        }
        "extend_credit" => {
            let extract_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let extract_explicit_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_debtor = if col == Collection::Credits {
                w.bilateral_credits
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.bilateral_credits.iter().find(|c| c.id as u64 == eid.0))
                    .map(|c| c.debtor_actor_id)
            } else {
                None
            };
            let mut debtor = named_arg(&["debtor", "actor", "target", "partner", "to"])
                .and_then(extract_actor);
            let mut limit = named_arg(&["limit", "credit_limit", "amount", "amt", "max"])
                .and_then(|v| v.as_f64());
            let mut rate = named_arg(&["rate", "interest", "interest_rate"])
                .and_then(|v| v.as_f64());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;
            if debtor.is_none() {
                if let Some(sd) = sel_debtor {
                    if let Some(a) = pos.get(idx) {
                        if let Some(d) = extract_explicit_actor(&a.value) {
                            debtor = Some(d);
                            idx += 1;
                        } else {
                            debtor = Some(sd);
                        }
                    } else {
                        debtor = Some(sd);
                    }
                } else if let Some(a) = pos.get(idx) {
                    if let Some(d) = extract_actor(&a.value) {
                        debtor = Some(d);
                        idx += 1;
                    }
                }
            }
            if limit.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(v) = a.value.as_f64() {
                        limit = Some(v);
                        idx += 1;
                    }
                }
            }
            if rate.is_none() {
                if let Some(a) = pos.get(idx) {
                    rate = a.value.as_f64();
                }
            }

            let debtor_id = debtor.ok_or_else(|| {
                "extend_credit requires a debtor actor id or name, e.g. `! extend_credit(e84, 500, 0.05)` or `! extend_credit(debtor=e84, limit=500)`"
                    .to_string()
            })?;
            let limit_val = limit.ok_or_else(|| {
                "extend_credit requires a positive credit limit, e.g. `! extend_credit(e84, 500, 0.05)`"
                    .to_string()
            })?;
            if !limit_val.is_finite() || limit_val <= 0.0 {
                return Err("extend_credit limit must be a positive finite number".to_string());
            }
            if let Some(r) = rate {
                if !r.is_finite() || r < 0.0 {
                    return Err("extend_credit rate must be a non-negative finite number".to_string());
                }
            }

            params.insert("debtor".into(), FieldValue::Entity(debtor_id));
            params.insert("limit".into(), FieldValue::Float(limit_val));
            if let Some(r) = rate {
                params.insert("rate".into(), FieldValue::Float(r));
            }
            Ok(("extend_credit".into(), params))
        }
        "call_loan" => {
            let extract_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let debtor_id = named_arg(&["debtor", "actor", "target", "partner"])
                .and_then(extract_actor)
                .or_else(|| pos.first().and_then(|a| extract_actor(&a.value)))
                .or_else(|| {
                    if col == Collection::Credits {
                        w.bilateral_credits
                            .get(eid.0.saturating_sub(1) as usize)
                            .or_else(|| w.bilateral_credits.iter().find(|c| c.id as u64 == eid.0))
                            .map(|c| c.debtor_actor_id)
                    } else {
                        None
                    }
                })
                .ok_or_else(|| {
                    "call_loan requires a debtor actor id or name, e.g. `! call_loan(e84)` or `! call_loan(debtor=e84)`"
                        .to_string()
                })?;

            params.insert("debtor".into(), FieldValue::Entity(debtor_id));
            Ok(("call_loan".into(), params))
        }
        "settle_clearing" => {
            let extract_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };
            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let partner_id = named_arg(&["partner", "actor", "target", "counterparty", "debtor"])
                .and_then(extract_actor)
                .or_else(|| pos.first().and_then(|a| extract_actor(&a.value)))
                .ok_or_else(|| {
                    "settle_clearing requires a partner actor id or name, e.g. `! settle_clearing(e84)` or `! settle_clearing(partner=e84)`"
                        .to_string()
                })?;

            params.insert("partner".into(), FieldValue::Entity(partner_id));
            Ok(("settle_clearing".into(), params))
        }
        "license_blueprint" | "license" => {
            let extract_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let extract_explicit_actor = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Ident(s) | ValueLit::Str(s) => {
                        parse_entity_str(s).or_else(|| resolve_actor_ref(w, s))
                    }
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_bp_id = if col == Collection::Techs {
                w.tech_blueprints
                    .get(eid.0.saturating_sub(1) as usize)
                    .or_else(|| w.tech_blueprints.iter().find(|bp| bp.id as u64 == eid.0))
                    .map(|bp| bp.id)
            } else {
                None
            };

            let mut blueprint_id =
                named_arg(&["bp_id", "blueprint_id", "blueprint", "bp", "id"])
                    .and_then(extract_blueprint_id);
            let mut to_actor =
                named_arg(&["to", "to_actor", "target", "actor", "buyer", "partner"])
                    .and_then(extract_actor);
            let mut price =
                named_arg(&["price", "fee", "cost", "amount"]).and_then(|v| v.as_f64());

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            let mut idx = 0usize;

            if blueprint_id.is_none() {
                if let Some(sel_id) = sel_bp_id {
                    if pos.len() >= 2
                        && extract_blueprint_id(&pos[0].value).is_some()
                        && extract_explicit_actor(&pos[1].value).is_some()
                    {
                        blueprint_id = extract_blueprint_id(&pos[0].value);
                        idx = 1;
                    } else {
                        blueprint_id = Some(sel_id);
                    }
                } else if let Some(first) = pos.get(idx) {
                    if let Some(bid) = extract_blueprint_id(&first.value) {
                        blueprint_id = Some(bid);
                        idx += 1;
                    }
                }
            }

            if to_actor.is_none() {
                if let Some(a) = pos.get(idx) {
                    if let Some(actor) = extract_actor(&a.value) {
                        to_actor = Some(actor);
                        idx += 1;
                    }
                }
            }

            if price.is_none() {
                if let Some(a) = pos.get(idx) {
                    price = a.value.as_f64();
                }
            }

            let bp_id = blueprint_id.ok_or_else(|| {
                "license_blueprint requires a blueprint id, e.g. `! license_blueprint(1, e91, 200)` or `@tech[id=1] ! license_blueprint(e91, 200)`"
                    .to_string()
            })?;
            let recipient = to_actor.ok_or_else(|| {
                "license_blueprint requires a recipient actor id or name, e.g. `! license_blueprint(1, e91, 200)` or `! license_blueprint(bp_id=1, to=e91, price=200)`"
                    .to_string()
            })?;
            if let Some(p) = price {
                if !p.is_finite() || p < 0.0 {
                    return Err(
                        "license_blueprint price must be a non-negative finite number".to_string(),
                    );
                }
            }

            params.insert("blueprint_id".into(), FieldValue::Int(bp_id as i64));
            params.insert("to_actor".into(), FieldValue::Entity(recipient));
            if let Some(p) = price {
                params.insert("price".into(), FieldValue::Float(p));
            }
            Ok(("license_blueprint".into(), params))
        }
        "reform_institutions" | "reform" => {
            let target_rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid));
            if let Some(rid) = target_rid {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("reform_institutions".into(), params))
        }
        "charter_bank" => {
            let target_rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid));
            if let Some(rid) = target_rid {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("charter_bank".into(), params))
        }
        "build_dam" => {
            let target_rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid));
            if let Some(rid) = target_rid {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("build_dam".into(), params))
        }
        "breach_dam" => {
            let target_rid = arg_entity(&act.args, 0, &["region", "target"])
                .or_else(|| resolve_target_region(w, col, eid));
            if let Some(rid) = target_rid {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("breach_dam".into(), params))
        }
        "enact_edict" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let mut name = named_arg(&["name", "title"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let mut region = named_arg(&["region", "target"])
                .and_then(extract_entity)
                .or_else(|| resolve_target_region(w, col, eid));
            let mut kind_str = named_arg(&["kind", "edict_kind", "type"])
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            for a in act.args.iter().filter(|a| a.name.is_none()) {
                if region.is_none() {
                    if let Some(r) = extract_entity(&a.value) {
                        region = Some(r);
                        continue;
                    }
                }
                if let Some(s) = a.value.as_str() {
                    if kind_str.is_none() && EdictKind::parse(s).is_some() {
                        kind_str = Some(s.to_string());
                        continue;
                    }
                    if name.is_none() {
                        name = Some(s.to_string());
                        continue;
                    }
                    if kind_str.is_none() {
                        kind_str = Some(s.to_string());
                    }
                }
            }

            let raw_kind = kind_str.ok_or_else(|| {
                "enact_edict requires kind (free_port|salt_tithe|guild_patent|conscription_oath|open_archives), e.g. `! enact_edict(name=\"Port Charter\", region=e1, kind=\"free_port\")`".to_string()
            })?;
            let parsed_kind = EdictKind::parse(&raw_kind).ok_or_else(|| {
                format!(
                    "unknown edict kind '{raw_kind}' (valid: free_port, salt_tithe, guild_patent, conscription_oath, open_archives)"
                )
            })?;
            params.insert("kind".into(), FieldValue::Text(parsed_kind.code().to_string()));
            if let Some(n) = name {
                params.insert("name".into(), FieldValue::Text(n));
            }
            if let Some(rid) = region {
                params.insert("region".into(), FieldValue::Entity(rid));
            }
            Ok(("enact_edict".into(), params))
        }
        "upgrade_corridor" => {
            let extract_entity = |v: &ValueLit| -> Option<EntityId> {
                match v {
                    ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    ValueLit::Ident(s) | ValueLit::Str(s) => parse_entity_str(s),
                    _ => None,
                }
            };
            let named_arg = |names: &[&str]| -> Option<&ValueLit> {
                for n in names {
                    if let Some(a) = act.args.iter().find(|a| {
                        a.name
                            .as_deref()
                            .map(|k| k.eq_ignore_ascii_case(n))
                            .unwrap_or(false)
                    }) {
                        return Some(&a.value);
                    }
                }
                None
            };

            let sel_region = resolve_target_region(w, col, eid);
            let mut from_r = named_arg(&["from", "from_region", "origin", "region"])
                .and_then(extract_entity);
            let mut to_r =
                named_arg(&["to", "to_region", "dest", "target"]).and_then(extract_entity);

            let pos: Vec<&Arg> = act.args.iter().filter(|a| a.name.is_none()).collect();
            if sel_region.is_some() {
                if from_r.is_none() && to_r.is_none() && pos.len() >= 2 {
                    from_r = extract_entity(&pos[0].value);
                    to_r = extract_entity(&pos[1].value);
                } else {
                    if from_r.is_none() {
                        from_r = sel_region;
                    }
                    if to_r.is_none() {
                        if let Some(first) = pos.first() {
                            to_r = extract_entity(&first.value);
                        }
                    }
                }
            } else {
                let mut pos_idx = 0usize;
                if from_r.is_none() {
                    if let Some(first) = pos.get(pos_idx) {
                        from_r = extract_entity(&first.value);
                        pos_idx += 1;
                    }
                }
                if to_r.is_none() {
                    if let Some(next) = pos.get(pos_idx) {
                        to_r = extract_entity(&next.value);
                    }
                }
            }

            let from_id = from_r.ok_or_else(|| {
                "upgrade_corridor requires origin and destination regions, e.g. `! upgrade_corridor(from=e1, to=e2)`"
                    .to_string()
            })?;
            let to_id = to_r.ok_or_else(|| {
                "upgrade_corridor requires a destination region, e.g. `! upgrade_corridor(from=e1, to=e2)`"
                    .to_string()
            })?;
            if from_id == to_id {
                return Err("upgrade_corridor requires two distinct regions".to_string());
            }
            params.insert("from".into(), FieldValue::Entity(from_id));
            params.insert("to".into(), FieldValue::Entity(to_id));
            Ok(("upgrade_corridor".into(), params))
        }
        other => Err(format!(
            "unknown SiltLang action '{other}' (valid: audit, exp(tag), spy(mode), caravan(to=eN,food=N,...), purge, march(eN), debase(rate), borrow(amt[,region]), repay(amt), default, subsidize(region,res,amt), incite_revolt(eN), petition_sanctuary(eN), abdicate([epitaph]), hire_mercs([merc,]payment[,region]), build(kind,eN[,x,y]), zone(eN,kind[,x,y]), charter(eN,organic|planned), adopt_codex(entry_id), ration([eN,]rate), plant_reeds(eN), healers(eN), quarantine(eN), festival(eN), repair(eN[,amt]), settle(eN), found_guild(code,name,eN,aptitude), prototype(eN,preset|couplers...), adopt_blueprint(bp_id,eN), license_blueprint(bp_id,to_actor[,price]), raise_levy(eN,count[,target]), march_levy(levy_id,eN), demobilize(levy_id), dispatch_supply(levy_id), scout([eN,]dir|x,y), build_corridor(eFrom,eTo), upgrade_corridor(from=eN,to=eM), mint_coin(eN,metal,amt), tariff_good(commodity,rate), embargo(actor[,commodity][,lift]), export_floor(eN,commodity,min_stock), ship_good([eFrom,]eTo,commodity,qty), future(buy|sell,eN,commodity,qty[,maturity]), prospect([eN]), claim_seam(seam_id), claim_land(x,y[,radius][,name]), renounce_claim(claim_id|name), land_rights([eN,]tenure), found_city(x,y[,name][,from]), found_fob(x,y[,name][,from]), extend_credit(debtor,limit[,rate]), call_loan(debtor), settle_clearing(partner), dossier(rival[,trust][,hypothesis][,needs]), promise(rival,summary[,due_ticks]), reform_institutions([eN]), charter_bank(region=eN), build_dam(region=eN), breach_dam(region=eN), enact_edict(name=\"...\",region=eN,kind=\"...\"), respond_petition([id,]\"reply\"))"
        )),
    }
}

fn parse_levy_id_str(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("levy:")
        .or_else(|| trimmed.strip_prefix("LEVY:"))
        .or_else(|| trimmed.strip_prefix("levy"))
        .or_else(|| trimmed.strip_prefix("LEVY"))
        .or_else(|| trimmed.strip_prefix('l'))
        .or_else(|| trimmed.strip_prefix('L'))
        .unwrap_or(trimmed);
    stripped.parse::<i64>().ok().filter(|&n| n > 0)
}

fn extract_levy_id(v: &ValueLit) -> Option<i64> {
    match v {
        ValueLit::Int(n) if *n > 0 => Some(*n),
        ValueLit::Ident(s) | ValueLit::Str(s) => parse_levy_id_str(s),
        _ => None,
    }
}

fn parse_seam_id_str(raw: &str) -> Option<i64> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("seam:")
        .or_else(|| trimmed.strip_prefix("SEAM:"))
        .or_else(|| trimmed.strip_prefix("seam"))
        .or_else(|| trimmed.strip_prefix("SEAM"))
        .or_else(|| trimmed.strip_prefix('e'))
        .or_else(|| trimmed.strip_prefix('E'))
        .unwrap_or(trimmed);
    stripped.parse::<i64>().ok().filter(|&n| n > 0)
}

fn extract_seam_id(v: &ValueLit) -> Option<i64> {
    match v {
        ValueLit::Int(n) if *n > 0 => Some(*n),
        ValueLit::Float(f) if *f >= 1.0 => Some(f.round() as i64),
        ValueLit::Ident(s) | ValueLit::Str(s) => parse_seam_id_str(s),
        _ => None,
    }
}

fn parse_blueprint_id_str(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("bp:")
        .or_else(|| trimmed.strip_prefix("BP:"))
        .or_else(|| trimmed.strip_prefix("bp"))
        .or_else(|| trimmed.strip_prefix("BP"))
        .or_else(|| trimmed.strip_prefix('t'))
        .or_else(|| trimmed.strip_prefix('T'))
        .unwrap_or(trimmed);
    stripped.parse::<u32>().ok()
}

fn extract_blueprint_id(v: &ValueLit) -> Option<u32> {
    match v {
        ValueLit::Int(n) if *n >= 0 && *n <= u32::MAX as i64 => Some(*n as u32),
        ValueLit::Ident(s) | ValueLit::Str(s) => parse_blueprint_id_str(s),
        _ => None,
    }
}

fn is_blueprint_adopt_action(col: Collection, act: &SiltAction) -> bool {
    if act.args.iter().any(|a| {
        a.name
            .as_deref()
            .map(|k| {
                matches!(
                    k.to_ascii_lowercase().as_str(),
                    "blueprint_id" | "blueprint" | "bp" | "tech" | "region"
                )
            })
            .unwrap_or(false)
    }) {
        return true;
    }
    if act.args.iter().any(|a| {
        a.name
            .as_deref()
            .map(|k| matches!(k.to_ascii_lowercase().as_str(), "entry_id" | "codex" | "chip"))
            .unwrap_or(false)
    }) {
        return false;
    }
    if matches!(col, Collection::Techs) {
        return true;
    }
    act.args
        .iter()
        .find(|a| a.name.is_none())
        .map(|a| extract_blueprint_id(&a.value).is_some())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Hybrid BM25 + Recency Archive Search (strictly on rendered/blurred text!)
// ---------------------------------------------------------------------------

struct IndexedDoc<'a> {
    archive_id: ArchiveId,
    site_id: SiteId,
    entry: &'a ArchiveEntry,
    rendered: String,
    tokens: Vec<String>,
}

fn search_actor_archives(
    w: &WorldState,
    aid: ActorId,
    query: &str,
    limit: usize,
) -> Vec<ArchiveSearchHit> {
    let query_terms: Vec<String> = {
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for tok in tokenize_terms(query) {
            if seen.insert(tok.clone()) {
                out.push(tok);
            }
        }
        out
    };
    if query_terms.is_empty() {
        return Vec::new();
    }

    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();
    let mut docs: Vec<IndexedDoc<'_>> = Vec::new();

    for arc in w.graph.archives.values() {
        if !own_sites.contains(&arc.site_id) {
            continue;
        }
        for entry in arc.entries.values() {
            // Strictly search rendered_body() so blurred words remain unsearchable!
            let rendered = entry.rendered_body();
            let mut tokens = Vec::new();
            // Boost title & tags by indexing them twice
            let title_toks = tokenize_terms(&entry.title);
            tokens.extend(title_toks.iter().cloned());
            tokens.extend(title_toks);
            for tag in &entry.tags {
                let tt = tokenize_terms(tag);
                tokens.extend(tt.iter().cloned());
                tokens.extend(tt);
            }
            tokens.extend(tokenize_terms(&rendered));

            docs.push(IndexedDoc {
                archive_id: arc.id,
                site_id: arc.site_id,
                entry,
                rendered,
                tokens,
            });
        }
    }

    if docs.is_empty() {
        return Vec::new();
    }

    let n = docs.len() as f64;
    let avgdl = (docs.iter().map(|d| d.tokens.len()).sum::<usize>() as f64 / n).max(1.0);
    let k1 = 1.2_f64;
    let b = 0.75_f64;

    // Document frequency per query term
    let mut dfs: Vec<f64> = Vec::with_capacity(query_terms.len());
    for qt in &query_terms {
        let df = docs
            .iter()
            .filter(|d| term_freq(&d.tokens, qt) > 0.0)
            .count() as f64;
        dfs.push(df);
    }

    let mut hits: Vec<ArchiveSearchHit> = Vec::new();
    for doc in &docs {
        let dl = (doc.tokens.len() as f64).max(1.0);
        let mut bm25 = 0.0_f64;
        for (qt, &df) in query_terms.iter().zip(dfs.iter()) {
            let tf = term_freq(&doc.tokens, qt);
            if tf <= 0.0 {
                continue;
            }
            let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
            bm25 += idf * (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * dl / avgdl));
        }
        if bm25 <= 0.0 {
            continue;
        }
        let latest_tick = doc.entry.last_recopied_tick.max(doc.entry.authored_tick);
        let age = w.tick.saturating_sub(latest_tick) as f64;
        let recency_boost = 1.0 + 0.25 / (1.0 + age / 60.0);
        let clarity_factor = 0.5 + 0.5 * doc.entry.clarity.clamp(0.0, 1.0);
        let score = (bm25 * recency_boost * clarity_factor * 1000.0).round() / 1000.0;

        hits.push(ArchiveSearchHit {
            archive_id: doc.archive_id,
            site_id: doc.site_id,
            entry_id: doc.entry.entry_id.clone(),
            title: doc.entry.title.clone(),
            clarity: doc.entry.clarity,
            score,
            snippet: build_snippet(&doc.rendered, &query_terms, 140),
        });
    }

    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.entry_id.cmp(&b.entry_id))
    });
    hits.truncate(limit);
    hits
}

fn tokenize_terms(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            if cur.len() >= 2 && cur != "blurred" {
                out.push(std::mem::take(&mut cur));
            } else {
                cur.clear();
            }
        }
    }
    if cur.len() >= 2 && cur != "blurred" {
        out.push(cur);
    }
    out
}

fn term_freq(tokens: &[String], query_term: &str) -> f64 {
    let mut tf = 0.0_f64;
    for tok in tokens {
        if tok == query_term {
            tf += 1.0;
        } else if query_term.len() >= 4 && tok.starts_with(query_term) {
            tf += 0.5;
        }
    }
    tf
}

fn build_snippet(rendered: &str, query_terms: &[String], max_chars: usize) -> String {
    let clean = sanitize_tsv(rendered);
    let chars: Vec<char> = clean.chars().collect();
    if chars.len() <= max_chars {
        return clean;
    }

    let lower = clean.to_ascii_lowercase();
    let match_byte = query_terms
        .iter()
        .filter_map(|qt| lower.find(qt.as_str()))
        .min();

    let start_char = match match_byte {
        Some(bidx) => {
            let match_c = clean[..bidx].chars().count();
            match_c.saturating_sub(max_chars / 3)
        }
        None => 0,
    };
    let end_char = (start_char + max_chars).min(chars.len());
    let mut snip: String = chars[start_char..end_char].iter().collect();
    if start_char > 0 {
        snip.insert_str(0, "...");
    }
    if end_char < chars.len() {
        snip.push_str("...");
    }
    snip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siltlang_exec_query_reduce_policy_and_agenda() {
        let (state, bundle) =
            AppState::bootstrap("siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let entry = bundle.actors.values().next().unwrap();
        let aid = entry.actor_id;

        let rt_lock = state.inner.try_write().unwrap();
        let mut rt = rt_lock;
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];

        // Query + Reduction + Policy + Agenda
        let prog = format!(
            "@r[own]{{id,food_d,ep}}; +/ @r[own].food; p:drought @r[own & (food_d<20 | ?crust)] -> ration(.7), !H:drought; ag: doing=stabilize {own_rid} | why=test | next=audit {own_rid}"
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec");
            assert!(!out.is_empty());
        }

        // Verify agenda persisted on WorldState
        let ag = rt.engine.world.actor_agendas.get(&aid).expect("agenda stored");
        assert!(ag.doing.contains(&own_rid.to_string()));
        assert_eq!(ag.why, "test");

        // Verify policy installed
        let pols = rt.engine.world.policies.get(&aid).expect("policy stored");
        assert_eq!(pols.len(), 1);
        assert_eq!(pols[0].ast.name, "drought");
    }

    #[test]
    fn archive_bm25_respects_rendered_blur_and_recency() {
        let (state, bundle) =
            AppState::bootstrap("arc_search_unit", 99, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        rt.engine.world.tick = 120;

        let own_sites: BTreeSet<SiteId> = rt.engine.world.graph.actor_sites(aid).into_iter().collect();
        let arc = rt
            .engine
            .world
            .graph
            .archives
            .values_mut()
            .find(|a| own_sites.contains(&a.site_id))
            .expect("actor should have an archive");
        arc.entries.insert(
            "tr_old".into(),
            ArchiveEntry {
                entry_id: "tr_old".into(),
                kind: EntryKind::Treatise,
                tags: vec!["soil".into()],
                title: "Alkali Note".into(),
                body: "silt_leach neutralizes white alkali crust reliably".into(),
                authored_tick: 5,
                last_recopied_tick: 5,
                clarity: 1.0,
                provenance: EntryProvenance::Authored,
                biography: Vec::new(),
            },
        );
        arc.entries.insert(
            "tr_new".into(),
            ArchiveEntry {
                entry_id: "tr_new".into(),
                kind: EntryKind::Treatise,
                tags: vec!["soil".into()],
                title: "Alkali Note".into(),
                body: "silt_leach neutralizes white alkali crust reliably".into(),
                authored_tick: 118,
                last_recopied_tick: 118,
                clarity: 1.0,
                provenance: EntryProvenance::Authored,
                biography: Vec::new(),
            },
        );

        let hits = search_actor_archives(&rt.engine.world, aid, "silt_leach alkali", 5);
        assert!(hits.len() >= 2);
        assert_eq!(hits[0].entry_id, "tr_new", "newer identical treatise should rank higher");
        assert!(hits[0].score > hits[1].score);
    }

    #[test]
    fn siltlang_exec_hire_mercs_explicit_and_autopick() {
        let (state, bundle) =
            AppState::bootstrap("hire_mercs_unit", 77, None, 1000, true).expect("bootstrap");
        let mut actors_iter = bundle.actors.values();
        let sov_a = actors_iter.next().expect("first sovereign").actor_id;
        let sov_b = actors_iter.next().expect("second sovereign").actor_id;

        let mut rt = state.inner.try_write().unwrap();
        sim_core::legends::LegendsGenerator::seed_legacy_free_powers(&mut rt.engine.world);
        let merc_id = rt
            .engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Mercenary)
            .map(|a| a.id)
            .expect("expected seeded Mercenary actor");
        let target_rid = rt.engine.world.graph.actor_regions(sov_b)[0];

        // 1. Explicit form: `! hire_mercs(eMerc, 250, eRegion)`
        let stmt1 = parse_siltlang_stmt(&format!("! hire_mercs({merc_id}, 250, {target_rid})"))
            .expect("parse explicit hire_mercs");
        let out1 = exec_stmt(&mut rt, sov_a, stmt1).expect("exec explicit hire_mercs");
        assert!(out1.contains("hire_mercs"));
        rt.engine.step_n(1);

        let c1 = rt
            .engine
            .world
            .merc_contracts
            .get(&merc_id)
            .expect("expected mercenary contract after explicit hire_mercs");
        assert_eq!(c1.employer_actor_id, sov_a);
        assert!((c1.coin_per_season - 250.0).abs() < 1e-6);
        assert_eq!(c1.target_region, Some(target_rid));

        // 2. Auto-pick form: `! hire_mercs(320)` from Sovereign B (> 1.25x outbid)
        let stmt2 = parse_siltlang_stmt("! hire_mercs(320)").expect("parse autopick hire_mercs");
        let out2 = exec_stmt(&mut rt, sov_b, stmt2).expect("exec autopick hire_mercs");
        assert!(out2.contains("hire_mercs"));
        rt.engine.step_n(1);

        let c2 = rt
            .engine
            .world
            .merc_contracts
            .get(&merc_id)
            .expect("expected updated mercenary contract after outbid");
        assert_eq!(c2.employer_actor_id, sov_b);
        assert!((c2.coin_per_season - 320.0).abs() < 1e-6);
        assert!(
            rt.engine.bus.history.iter().any(|e| {
                e.kind == EventKind::MercenaryDefected
                    && e.primary_entity == merc_id
                    && e.secondary_entities == vec![sov_a, sov_b]
                    && e.payload["reason"] == "outbid"
            }),
            "expected MercenaryDefected(outbid) event via SiltLang autopick outbid"
        );
    }

    #[test]
    fn siltlang_exec_fsm_and_adopt_stolen_codex_chip() {
        let (state, bundle) =
            AppState::bootstrap("fsm_codex_unit", 55, None, 1000, true).expect("bootstrap");
        let mut actors_iter = bundle.actors.values();
        let sov_a = actors_iter.next().expect("first sovereign").actor_id;
        let sov_b = actors_iter.next().expect("second sovereign").actor_id;

        let mut rt = state.inner.try_write().unwrap();

        // 1. Actor 1 installs a classical FSM mini-AI via SiltLang
        let fsm_src = "fsm:guard @r[own] init=CALM :: CALM: food_d<22 | ?crust -> ration(.75), !M:low => ALERT :: ALERT: food_d>=28 -> ration(1.0) => CALM";
        let stmt = parse_siltlang_stmt(fsm_src).expect("parse fsm:guard");
        let out = exec_stmt(&mut rt, sov_a, stmt).expect("exec fsm:guard");
        assert!(out.contains("fsm 'guard' installed"));
        assert!(out.contains("codex chip inscribed"));

        // Verify @fsm query returns the installed FSM for Actor 1
        let q_stmt = parse_siltlang_stmt("@fsm{name,init,transitions,triggers,states}")
            .expect("parse @fsm query");
        let q_out = exec_stmt(&mut rt, sov_a, q_stmt).expect("exec @fsm query");
        assert!(q_out.contains("guard\tCALM\t2\t0"));

        // 2. Verify physical CodexChip `codex_fsm_guard` was automatically etched in Actor 1's archive
        let sites_a: BTreeSet<SiteId> = rt.engine.world.graph.actor_sites(sov_a).into_iter().collect();
        let (arc_a_site, chip) = rt
            .engine
            .world
            .graph
            .archives
            .values()
            .filter(|a| sites_a.contains(&a.site_id))
            .find_map(|a| {
                a.entries
                    .get("codex_fsm_guard")
                    .cloned()
                    .map(|e| (a.site_id, e))
            })
            .expect("codex_fsm_guard CodexChip should be inscribed in Actor 1's archive");
        assert_eq!(chip.kind, EntryKind::CodexChip);

        // 3. Copy the chip into Actor 2's controlled archive (simulating spy theft)
        let sites_b: BTreeSet<SiteId> = rt.engine.world.graph.actor_sites(sov_b).into_iter().collect();
        let mut stolen_chip = chip.clone();
        stolen_chip.provenance = EntryProvenance::StolenFrom(arc_a_site);
        let mut blurred_chip = stolen_chip.clone();
        blurred_chip.entry_id = "codex_fsm_guard_blurred".into();
        blurred_chip.clarity = 0.45;
        let arc_b_id = {
            let arc_b = rt
                .engine
                .world
                .graph
                .archives
                .values_mut()
                .find(|a| sites_b.contains(&a.site_id))
                .expect("Actor 2 should control an archive");
            arc_b
                .entries
                .insert("codex_fsm_guard".into(), stolen_chip);
            arc_b
                .entries
                .insert("codex_fsm_guard_blurred".into(), blurred_chip);
            arc_b.id
        };

        // Clarity < 0.60 must be rejected cleanly
        let blur_stmt = parse_siltlang_stmt("! adopt_codex(codex_fsm_guard_blurred)")
            .expect("parse blurred adopt_codex");
        let blur_err = exec_stmt(&mut rt, sov_b, blur_stmt)
            .expect_err("blurred codex chip should be rejected");
        assert_eq!(
            blur_err,
            "codex chip too blurred (clarity < 0.60); recopy or reconstruct first"
        );

        // 4. Actor 2 executes `! adopt_codex(codex_fsm_guard)` and installs `guard`!
        let adopt_stmt = parse_siltlang_stmt("! adopt_codex(codex_fsm_guard)")
            .expect("parse adopt_codex");
        let adopt_out = exec_stmt(&mut rt, sov_b, adopt_stmt).expect("exec adopt_codex");
        assert_eq!(adopt_out, "adopted codex 'codex_fsm_guard'");

        let b_fsms = rt
            .engine
            .world
            .actor_fsms
            .get(&sov_b)
            .expect("Actor 2 should now have installed FSMs");
        assert_eq!(b_fsms.len(), 1);
        assert_eq!(b_fsms[0].name, "guard");
        assert_eq!(b_fsms[0].init_state, "CALM");
        assert_eq!(b_fsms[0].transitions.len(), 2);

        // Verify biography recorded "adopted" and EventKind::CodexAdopted emitted
        let adopted_entry = rt
            .engine
            .world
            .graph
            .archives
            .get(&arc_b_id)
            .and_then(|a| a.entries.get("codex_fsm_guard"))
            .expect("adopted entry present in Actor 2 archive");
        assert!(
            adopted_entry.biography.iter().any(|ev| ev.action == "adopted"),
            "expected 'adopted' in CodexChip biography"
        );
        assert!(
            rt.engine.bus.history.iter().any(|ev| {
                ev.kind == EventKind::CodexAdopted
                    && ev.primary_entity == sov_b
                    && ev.chronicle_tier == ChronicleTier::Notable
                    && ev.payload["entry_id"] == "codex_fsm_guard"
            }),
            "expected CodexAdopted Notable event on EventBus"
        );

        // 5. Verify `fsm:guard -` removes Actor 1's FSM cleanly
        let rm_stmt = parse_siltlang_stmt("fsm:guard -").expect("parse fsm remove");
        let rm_out = exec_stmt(&mut rt, sov_a, rm_stmt).expect("exec fsm remove");
        assert_eq!(rm_out, "fsm 'guard' removed");
        assert!(
            rt.engine
                .world
                .actor_fsms
                .get(&sov_a)
                .map(|v| v.is_empty())
                .unwrap_or(true)
        );
    }

    #[test]
    fn siltlang_exec_bio_query_and_steward_civic_orders() {
        let (state, bundle) =
            AppState::bootstrap("bio_steward_unit", 88, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];

        // 1. @bio[own] returns living valley TSV with all expected columns
        let bio_stmt = parse_siltlang_stmt("@bio[own]").expect("parse @bio[own]");
        let bio_out = exec_stmt(&mut rt, aid, bio_stmt).expect("exec @bio[own]");
        let first_line = bio_out.lines().next().unwrap_or("");
        assert_eq!(
            first_line,
            "id\tname\tcrops\treeds\tmycelia\tpathogens\tpop\tsick\tmood"
        );
        assert!(
            bio_out.contains(&own_rid.to_string()),
            "expected own region {own_rid} in @bio[own] output:\n{bio_out}"
        );

        // 2. Both bare/selector-less aliases and @r[id=eN] ! forms queue orders cleanly
        let prog = format!(
            "! plant_reeds({own_rid}); healers({own_rid}); quarantine({own_rid}); @r[id={own_rid}] ! sponsor_festival"
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse steward stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec steward stmt");
            assert!(out.contains("queued"), "expected queued order note, got {out}");
        }
        rt.engine.step_n(1);
        assert!(
            rt.engine
                .bus
                .history
                .iter()
                .any(|e| e.kind == EventKind::TownFestivalHeld && e.primary_entity == own_rid),
            "expected TownFestivalHeld after executing SiltLang steward civic orders"
        );
    }

    #[test]
    fn siltlang_exec_repair_settle_and_curly_fsm_query() {
        let (state, bundle) =
            AppState::bootstrap("repair_settle_unit", 61, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        if let Some(curr) = rt.engine.world.currencies.get_mut(&aid) {
            curr.treasury_coin = curr.treasury_coin.max(400.0);
        }

        // Find a route-adjacent unclaimed frontier region without hostile armies
        let own_regions = rt.engine.world.graph.actor_regions(aid);
        let frontier_rid = own_regions
            .iter()
            .flat_map(|&r| rt.engine.world.graph.neighbor_regions(r))
            .find(|nb| {
                rt.engine
                    .world
                    .graph
                    .region_controller
                    .get(nb)
                    .copied()
                    .flatten()
                    .is_none()
            })
            .unwrap_or_else(|| {
                let nb = rt.engine.world.graph.neighbor_regions(own_rid)[0];
                rt.engine.world.graph.region_controller.insert(nb, None);
                for army in rt.engine.world.graph.armies.values_mut() {
                    if army.owner_actor_id != aid && army.location.current_region() == nb {
                        army.active = false;
                    }
                }
                nb
            });

        // 1. Both targeted `@r[id=eN] ! repair(2)` and standalone `! repair(eN, 3)` queue `repair_infra`
        let repair_prog = format!("@r[id={own_rid}] ! repair(2); ! repair({own_rid}, 3)");
        for raw in split_statements(&repair_prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse repair");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec repair");
            assert!(out.contains("repair_infra"), "expected repair_infra order, got {out}");
        }

        // 2. `! settle(eFrontier)` queues `settle_frontier` and incorporates the frontier town
        let settle_stmt =
            parse_siltlang_stmt(&format!("! settle({frontier_rid})")).expect("parse settle");
        let settle_out = exec_stmt(&mut rt, aid, settle_stmt).expect("exec settle");
        assert!(
            settle_out.contains("settle_frontier"),
            "expected settle_frontier order, got {settle_out}"
        );
        rt.engine.step_n(1);

        assert_eq!(
            rt.engine
                .world
                .graph
                .region_controller
                .get(&frontier_rid)
                .copied()
                .flatten(),
            Some(aid),
            "expected frontier town {frontier_rid} to be peacefully chartered by {aid}"
        );

        // 3. Install FSM and query it with curly-brace filter `@fsm{name=steward}{name,init}`
        let fsm_stmt = parse_siltlang_stmt(
            "fsm:steward @r[own] init=CALM :: CALM: food_d<20 -> ration(.75) => ALERT",
        )
        .expect("parse fsm:steward");
        exec_stmt(&mut rt, aid, fsm_stmt).expect("install fsm:steward");

        let q_stmt =
            parse_siltlang_stmt("@fsm{name=steward}{name,init}").expect("parse curly @fsm filter");
        let q_out = exec_stmt(&mut rt, aid, q_stmt).expect("exec curly @fsm filter");
        assert!(
            q_out.contains("steward\tCALM"),
            "expected filtered @fsm row, got:\n{q_out}"
        );
    }

    #[test]
    fn siltlang_exec_seam_and_herd_queries() {
        let (state, bundle) =
            AppState::bootstrap("seam_herd_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];

        assert!(
            !rt.engine.world.worldmap.seams.is_empty(),
            "expected bootstrapped worldmap to contain resource seams"
        );
        assert!(
            !rt.engine.world.worldmap.herds.is_empty(),
            "expected bootstrapped worldmap to contain livestock herds"
        );

        // Ensure at least one seam is attached to an owned region and one herd is domesticated by aid
        let own_set: BTreeSet<RegionId> = rt.engine.world.graph.actor_regions(aid).into_iter().collect();
        if !rt
            .engine
            .world
            .worldmap
            .seams
            .iter()
            .any(|s| s.nearest_region.map(|r| own_set.contains(&r)).unwrap_or(false))
        {
            rt.engine.world.worldmap.seams[0].nearest_region = Some(own_rid);
        }
        if !rt
            .engine
            .world
            .worldmap
            .herds
            .iter()
            .any(|h| h.domesticated_by == Some(aid))
        {
            rt.engine.world.worldmap.herds[0].domesticated_by = Some(aid);
        }

        let own_seam = rt
            .engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.nearest_region.map(|r| own_set.contains(&r)).unwrap_or(false))
            .unwrap_or(&rt.engine.world.worldmap.seams[0]);
        let first_seam_id = own_seam.id;
        let first_seam_kind = own_seam.kind_name().to_string();
        let first_seam_name = own_seam.name.clone();

        // 1. Default @seam query returns full TSV header and rows
        let seam_all = parse_siltlang_stmt("@seam").expect("parse @seam");
        let seam_all_out = exec_stmt(&mut rt, aid, seam_all).expect("exec @seam");
        assert_eq!(
            seam_all_out.lines().next().unwrap_or(""),
            "id\tname\tkind\tx\ty\ttiles\trichness\tregion\tclaimed_by\tdepth"
        );
        assert!(seam_all_out.contains(&first_seam_name));

        // 2. Filtered @seam[own], @seam[id=...], and @seam[kind=...]
        let seam_own =
            parse_siltlang_stmt("@seam[own]{id,name,kind,x,y,richness,region}").expect("parse @seam[own]");
        let seam_own_out = exec_stmt(&mut rt, aid, seam_own).expect("exec @seam[own]");
        assert!(!seam_own_out.contains("(0 rows)"), "expected own seams:\n{seam_own_out}");

        let seam_by_id =
            parse_siltlang_stmt(&format!("@seam[id={first_seam_id}]{{id,name,kind}}"))
                .expect("parse @seam[id=...]");
        let seam_by_id_out = exec_stmt(&mut rt, aid, seam_by_id).expect("exec @seam[id=...]");
        assert_eq!(seam_by_id_out.lines().count(), 2);
        assert!(seam_by_id_out.contains(&first_seam_name));

        let seam_by_kind =
            parse_siltlang_stmt(&format!("@seam[kind=\"{first_seam_kind}\"]{{id,kind}}"))
                .expect("parse @seam[kind=...]");
        let seam_by_kind_out =
            exec_stmt(&mut rt, aid, seam_by_kind).expect("exec @seam[kind=...]");
        assert!(seam_by_kind_out.contains(&first_seam_kind));

        // 3. Default @herd and @herd[own] queries
        let herd_all = parse_siltlang_stmt("@herd{id,species,count,x,y,owner}").expect("parse @herd");
        let herd_all_out = exec_stmt(&mut rt, aid, herd_all).expect("exec @herd");
        assert_eq!(
            herd_all_out.lines().next().unwrap_or(""),
            "id\tspecies\tcount\tx\ty\towner"
        );
        assert!(!herd_all_out.contains("(0 rows)"));

        let herd_own = parse_siltlang_stmt("@herd[own]{id,species,count,owner}").expect("parse @herd[own]");
        let herd_own_out = exec_stmt(&mut rt, aid, herd_own).expect("exec @herd[own]");
        assert!(
            herd_own_out.contains(&aid.to_string()),
            "expected domesticated herd owned by {aid}:\n{herd_own_out}"
        );
    }

    #[test]
    fn siltlang_exec_workplaces_skills_and_found_guild() {
        let (state, bundle) =
            AppState::bootstrap("work_skill_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];

        assert!(
            !rt.engine.world.workplaces.is_empty(),
            "expected bootstrapped world to contain seeded workplaces"
        );
        assert!(
            !rt.engine.world.skill_registry.skills.is_empty(),
            "expected bootstrapped world to contain seeded skills"
        );

        // 1. @work[own] projection and full field list
        let work_own = parse_siltlang_stmt("@work[own]{id,name,kind,workers,output,wage}")
            .expect("parse @work[own]");
        let work_own_out = exec_stmt(&mut rt, aid, work_own).expect("exec @work[own]");
        assert_eq!(
            work_own_out.lines().next().unwrap_or(""),
            "id\tname\tkind\tworkers\toutput\twage"
        );
        assert!(
            !work_own_out.contains("(0 rows)"),
            "expected owned workplaces in @work[own]:\n{work_own_out}"
        );

        let work_full = parse_siltlang_stmt(
            "@work{id,name,kind,region,x,y,workers,max_workers,wage,input,input_stock,output,output_stock,produced,skill}",
        )
        .expect("parse full @work");
        let work_full_out = exec_stmt(&mut rt, aid, work_full).expect("exec full @work");
        assert_eq!(
            work_full_out.lines().next().unwrap_or(""),
            "id\tname\tkind\tregion\tx\ty\tworkers\tmax_workers\twage\tinput\tinput_stock\toutput\toutput_stock\tproduced\tskill"
        );
        assert!(work_full_out.lines().count() >= 2);

        // 2. @skill full query
        let skill_q = parse_siltlang_stmt(
            "@skill{id,code,name,title,aptitude,origin,practitioners,tick}",
        )
        .expect("parse @skill");
        let skill_out = exec_stmt(&mut rt, aid, skill_q).expect("exec @skill");
        assert_eq!(
            skill_out.lines().next().unwrap_or(""),
            "id\tcode\tname\ttitle\taptitude\torigin\tpractitioners\ttick"
        );
        assert!(skill_out.lines().count() >= 2);

        // 3. Standalone `! found_guild(...)` and selector-targeted `@r[id=...] ! guild(...)`
        let fg1 = parse_siltlang_stmt(&format!(
            "! found_guild(signal_corps, \"Signal Corps\", {own_rid}, wit)"
        ))
        .expect("parse standalone found_guild");
        let fg1_out = exec_stmt(&mut rt, aid, fg1).expect("exec standalone found_guild");
        assert!(
            fg1_out.contains("found_guild") && fg1_out.contains("queued"),
            "expected queued found_guild order, got {fg1_out}"
        );

        let fg2 = parse_siltlang_stmt(&format!(
            "@r[id={own_rid}] ! guild(silt_watchers, Silt_Watchers, presence)"
        ))
        .expect("parse targeted guild alias");
        let fg2_out = exec_stmt(&mut rt, aid, fg2).expect("exec targeted guild alias");
        assert!(
            fg2_out.contains("found_guild") && fg2_out.contains("queued"),
            "expected queued found_guild order from guild alias, got {fg2_out}"
        );

        let queued: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "found_guild")
            .collect();
        assert_eq!(queued.len(), 2, "expected 2 queued found_guild orders");
        assert_eq!(
            queued[0].params.get("code"),
            Some(&FieldValue::Text("signal_corps".into()))
        );
        assert_eq!(
            queued[0].params.get("name"),
            Some(&FieldValue::Text("Signal Corps".into()))
        );
        assert_eq!(
            queued[0].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            queued[0].params.get("aptitude"),
            Some(&FieldValue::Text("wit".into()))
        );
        assert_eq!(
            queued[1].params.get("code"),
            Some(&FieldValue::Text("silt_watchers".into()))
        );
        assert_eq!(
            queued[1].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            queued[1].params.get("aptitude"),
            Some(&FieldValue::Text("presence".into()))
        );
    }

    #[test]
    fn siltlang_exec_tech_grid_prototype_and_adopt() {
        let (state, bundle) =
            AppState::bootstrap("tech_grid_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 12;
        let own_regions = rt.engine.world.graph.actor_regions(aid);
        let own_rid = own_regions[0];
        let second_rid = own_regions.get(1).copied().unwrap_or(own_rid);

        // Seed v2.1 craft mastery & local iron/coal/copper seams at own_rid so steam_piston & hydro_dynamo succeed
        {
            let (ax, ay) = rt
                .engine
                .world
                .worldmap
                .settlement_anchor(own_rid)
                .map(|s| (s.x, s.y))
                .unwrap_or((44, 44));
            let base_id = rt.engine.world.worldmap.seams.len() as u32 + 100;
            for (idx, dep) in [
                (0u32, protocol::DEPOSIT_IRON_ORE),
                (1u32, protocol::DEPOSIT_COAL_SEAM),
                (2u32, protocol::DEPOSIT_COPPER_ORE),
            ] {
                rt.engine.world.worldmap.seams.push(protocol::ResourceSeam {
                    id: base_id + idx,
                    name: format!("Test Seam {idx}"),
                    kind: dep,
                    x: ax.saturating_add(idx as u16 + 1),
                    y: ay,
                    tiles: 12,
                    richness_total: 5000,
                    nearest_region: Some(own_rid),
                    claimed_by_actor: None,
                    claimed_region: None,
                    deep_prospects: 0,
                });
            }
            for code in ["metal_smelting", "kiln_firing", "wood_carpentry"] {
                if let Some(sk) = rt.engine.world.skill_registry.find_by_code(code).map(|s| s.id) {
                    if let Some(p) = rt.engine.world.people.iter_mut().find(|p| p.alive && p.region_id == own_rid) {
                        p.set_skill_level(sk, 70);
                    }
                }
            }
            {
                let inv = rt.engine.world.region_inventories.entry(own_rid).or_default();
                inv.add(CommodityKind::IronIngot, 40);
                inv.add(CommodityKind::Coal, 40);
                inv.add(CommodityKind::CopperOre, 40);
                inv.add(CommodityKind::CopperWire, 20);
                inv.add(CommodityKind::Timber, 40);
                inv.add(CommodityKind::Stone, 40);
            }
        }

        // 1. Default @tech and @grid queries return exact TSV headers
        let tech_q = parse_siltlang_stmt("@tech").expect("parse @tech");
        let tech_out = exec_stmt(&mut rt, aid, tech_q).expect("exec @tech");
        assert_eq!(
            tech_out.lines().next().unwrap_or(""),
            "id\tcode\tname\tdomain\twatts\tgrid_watts\teff\trel\trolling\tskill\tinventor\tregion\tadopted\tcodex"
        );

        let grid_q = parse_siltlang_stmt("@grid").expect("parse @grid");
        let grid_out = exec_stmt(&mut rt, aid, grid_q).expect("exec @grid");
        assert_eq!(
            grid_out.lines().next().unwrap_or(""),
            "region\tconductor\tgen_w\tuse_w\tloss_w\tpowered\tpoles"
        );

        // 2. Prototype preset, explicit couplers, and region-targeted preset
        let p1 = parse_siltlang_stmt(&format!("! prototype({own_rid}, steam_piston)"))
            .expect("parse prototype preset");
        let p1_out = exec_stmt(&mut rt, aid, p1).expect("exec prototype preset");
        assert!(p1_out.contains("prototype") && p1_out.contains("queued"));

        let p2 = parse_siltlang_stmt(&format!(
            "! prototype({own_rid}, heat_vessel:coal:iron, pressure_to_torque:steam:iron)"
        ))
        .expect("parse prototype couplers");
        let p2_out = exec_stmt(&mut rt, aid, p2).expect("exec prototype couplers");
        assert!(p2_out.contains("prototype") && p2_out.contains("queued"));

        let p3 = parse_siltlang_stmt(&format!("@r[id={own_rid}] ! prototype(hydro_dynamo)"))
            .expect("parse targeted prototype");
        let p3_out = exec_stmt(&mut rt, aid, p3).expect("exec targeted prototype");
        assert!(p3_out.contains("prototype") && p3_out.contains("queued"));

        let proto_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "prototype")
            .collect();
        assert_eq!(proto_orders.len(), 3, "expected 3 queued prototype orders");
        assert_eq!(
            proto_orders[0].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            proto_orders[0].params.get("preset"),
            Some(&FieldValue::Text("steam_piston".into()))
        );
        assert_eq!(
            proto_orders[1].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            proto_orders[1].params.get("couplers"),
            Some(&FieldValue::List(vec![
                "heat_vessel:coal:iron".into(),
                "pressure_to_torque:steam:iron".into(),
            ]))
        );
        assert_eq!(
            proto_orders[2].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            proto_orders[2].params.get("preset"),
            Some(&FieldValue::Text("hydro_dynamo".into()))
        );

        // 3. Step simulation so prototype orders mint blueprints/grids, then query @tech & @grid
        rt.engine.step_n(1);
        assert!(
            rt.engine.world.tech_blueprints.len() >= 2,
            "expected steam_piston and hydro_dynamo blueprints after stepping prototype orders"
        );
        assert!(
            rt.engine.world.power_grids.contains_key(&own_rid),
            "expected power grid in {own_rid} after prototyping hydro_dynamo"
        );

        let first_bp_id = rt.engine.world.tech_blueprints[0].id;
        let bp_by_id = parse_siltlang_stmt(&format!(
            "@tech[id={first_bp_id}]{{id,code,name,domain,watts,region,adopted,codex}}"
        ))
        .expect("parse @tech[id=...]");
        let bp_by_id_out = exec_stmt(&mut rt, aid, bp_by_id).expect("exec @tech[id=...]");
        assert_eq!(bp_by_id_out.lines().count(), 2);

        let bp_own =
            parse_siltlang_stmt("@tech[own]{id,name,domain,watts}").expect("parse @tech[own]");
        let bp_own_out = exec_stmt(&mut rt, aid, bp_own).expect("exec @tech[own]");
        assert!(!bp_own_out.contains("(0 rows)"));

        let grid_own = parse_siltlang_stmt("@grid[own]{region,conductor,gen_w,powered,poles}")
            .expect("parse @grid[own]");
        let grid_own_out = exec_stmt(&mut rt, aid, grid_own).expect("exec @grid[own]");
        assert_eq!(
            grid_own_out.lines().next().unwrap_or(""),
            "region\tconductor\tgen_w\tpowered\tpoles"
        );
        assert!(!grid_own_out.contains("(0 rows)"));

        // 4. adopt_blueprint and adopt alias (plain integer, bp prefix, t prefix, targeted)
        let a1 = parse_siltlang_stmt(&format!("! adopt_blueprint(1, {second_rid})"))
            .expect("parse adopt_blueprint");
        let a1_out = exec_stmt(&mut rt, aid, a1).expect("exec adopt_blueprint");
        assert!(a1_out.contains("adopt_blueprint") && a1_out.contains("queued"));

        let a2 = parse_siltlang_stmt(&format!("! adopt(bp1, {second_rid})"))
            .expect("parse adopt bp alias");
        let a2_out = exec_stmt(&mut rt, aid, a2).expect("exec adopt bp alias");
        assert!(a2_out.contains("adopt_blueprint") && a2_out.contains("queued"));

        let a3 = parse_siltlang_stmt(&format!("@r[id={second_rid}] ! adopt_blueprint(t2)"))
            .expect("parse targeted adopt_blueprint");
        let a3_out = exec_stmt(&mut rt, aid, a3).expect("exec targeted adopt_blueprint");
        assert!(a3_out.contains("adopt_blueprint") && a3_out.contains("queued"));

        let adopt_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "adopt_blueprint")
            .collect();
        assert_eq!(adopt_orders.len(), 3, "expected 3 queued adopt_blueprint orders");
        assert_eq!(
            adopt_orders[0].params.get("blueprint_id"),
            Some(&FieldValue::Int(1))
        );
        assert_eq!(
            adopt_orders[0].params.get("region"),
            Some(&FieldValue::Entity(second_rid))
        );
        assert_eq!(
            adopt_orders[1].params.get("blueprint_id"),
            Some(&FieldValue::Int(1))
        );
        assert_eq!(
            adopt_orders[1].params.get("region"),
            Some(&FieldValue::Entity(second_rid))
        );
        assert_eq!(
            adopt_orders[2].params.get("blueprint_id"),
            Some(&FieldValue::Int(2))
        );
        assert_eq!(
            adopt_orders[2].params.get("region"),
            Some(&FieldValue::Entity(second_rid))
        );
    }

    #[test]
    fn siltlang_exec_ideology_levy_supply_and_demobilize() {
        let (state, bundle) =
            AppState::bootstrap("conflict_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 12;
        let own_regions = rt.engine.world.graph.actor_regions(aid);
        let own_rid = own_regions[0];
        let target_rid = rt
            .engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| rid != own_rid)
            .unwrap_or(own_rid);

        // 1. Default @ideol, @levy, and @supply queries return exact TSV headers
        let ideol_q = parse_siltlang_stmt("@ideol").expect("parse @ideol");
        let ideol_out = exec_stmt(&mut rt, aid, ideol_q).expect("exec @ideol");
        assert_eq!(
            ideol_out.lines().next().unwrap_or(""),
            "region\tethos\tcommons_guild\teco_ind\topen_secret\tauto_state\tweariness\ttension\tdrift"
        );

        let ideol_own_q =
            parse_siltlang_stmt("@ideol[own]{region,ethos,tension}").expect("parse @ideol[own]");
        let ideol_own_out = exec_stmt(&mut rt, aid, ideol_own_q).expect("exec @ideol[own]");
        assert_eq!(
            ideol_own_out.lines().next().unwrap_or(""),
            "region\tethos\ttension"
        );

        let levy_q = parse_siltlang_stmt("@levy").expect("parse @levy");
        let levy_out = exec_stmt(&mut rt, aid, levy_q).expect("exec @levy");
        assert_eq!(
            levy_out.lines().next().unwrap_or(""),
            "id\tname\tactor\thome\ttarget\tstatus\tmembers\tgear\tsupply\tmorale\tstrength\tx\ty"
        );

        let supply_q = parse_siltlang_stmt("@supply").expect("parse @supply");
        let supply_out = exec_stmt(&mut rt, aid, supply_q).expect("exec @supply");
        assert_eq!(
            supply_out.lines().next().unwrap_or(""),
            "id\tlevy\tactor\torigin\tmode\trations\treturning\tintercepted\tx\ty"
        );

        // 2. Standalone and targeted raise_levy orders
        let rl1 = parse_siltlang_stmt(&format!("! raise_levy({own_rid}, 6, {target_rid})"))
            .expect("parse standalone raise_levy");
        let rl1_out = exec_stmt(&mut rt, aid, rl1).expect("exec standalone raise_levy");
        assert!(rl1_out.contains("raise_levy") && rl1_out.contains("queued"));

        let rl2 = parse_siltlang_stmt(&format!("@r[id={own_rid}] ! raise_levy(4, {target_rid})"))
            .expect("parse targeted raise_levy");
        let rl2_out = exec_stmt(&mut rt, aid, rl2).expect("exec targeted raise_levy");
        assert!(rl2_out.contains("raise_levy") && rl2_out.contains("queued"));

        let raise_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "raise_levy")
            .collect();
        assert_eq!(raise_orders.len(), 2, "expected 2 queued raise_levy orders");
        assert_eq!(
            raise_orders[0].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            raise_orders[0].params.get("count"),
            Some(&FieldValue::Int(6))
        );
        assert_eq!(
            raise_orders[0].params.get("target"),
            Some(&FieldValue::Entity(target_rid))
        );
        assert_eq!(
            raise_orders[1].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert_eq!(
            raise_orders[1].params.get("count"),
            Some(&FieldValue::Int(4))
        );
        assert_eq!(
            raise_orders[1].params.get("target"),
            Some(&FieldValue::Entity(target_rid))
        );

        // 3. Step simulation so levies materialize, then query @levy and issue march/supply/demobilize
        rt.engine.step_n(1);
        assert!(
            !rt.engine.world.levies.is_empty(),
            "expected at least one levy after stepping raise_levy"
        );
        let first_levy_id = rt.engine.world.levies[0].id as i64;

        let levy_by_id = parse_siltlang_stmt(&format!(
            "@levy[id={first_levy_id}]{{id,name,actor,home,status,members,gear,supply,morale,strength}}"
        ))
        .expect("parse @levy[id=...]");
        let levy_by_id_out = exec_stmt(&mut rt, aid, levy_by_id).expect("exec @levy[id=...]");
        assert_eq!(levy_by_id_out.lines().count(), 2);

        let levy_own =
            parse_siltlang_stmt("@levy[own]{id,name,status,members}").expect("parse @levy[own]");
        let levy_own_out = exec_stmt(&mut rt, aid, levy_own).expect("exec @levy[own]");
        assert!(!levy_own_out.contains("(0 rows)"));

        let ml = parse_siltlang_stmt(&format!("! march_levy({first_levy_id}, {target_rid})"))
            .expect("parse march_levy");
        let ml_out = exec_stmt(&mut rt, aid, ml).expect("exec march_levy");
        assert!(ml_out.contains("march_levy") && ml_out.contains("queued"));

        let ds = parse_siltlang_stmt(&format!("! dispatch_supply({first_levy_id})"))
            .expect("parse dispatch_supply");
        let ds_out = exec_stmt(&mut rt, aid, ds).expect("exec dispatch_supply");
        assert!(ds_out.contains("dispatch_supply") && ds_out.contains("queued"));

        let dm = parse_siltlang_stmt(&format!("! demobilize({first_levy_id})"))
            .expect("parse demobilize");
        let dm_out = exec_stmt(&mut rt, aid, dm).expect("exec demobilize");
        assert!(dm_out.contains("demobilize") && dm_out.contains("queued"));

        let dm_targeted =
            parse_siltlang_stmt(&format!("@levy[id={first_levy_id}] ! disband"))
                .expect("parse targeted disband");
        let dm_targeted_out = exec_stmt(&mut rt, aid, dm_targeted).expect("exec targeted disband");
        assert!(dm_targeted_out.contains("demobilize") && dm_targeted_out.contains("queued"));

        let march_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "march_levy")
            .collect();
        assert_eq!(march_orders.len(), 1);
        assert_eq!(
            march_orders[0].params.get("levy_id"),
            Some(&FieldValue::Int(first_levy_id))
        );
        assert_eq!(
            march_orders[0].params.get("target"),
            Some(&FieldValue::Entity(target_rid))
        );

        let supply_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "dispatch_supply")
            .collect();
        assert_eq!(supply_orders.len(), 1);
        assert_eq!(
            supply_orders[0].params.get("levy_id"),
            Some(&FieldValue::Int(first_levy_id))
        );

        let demob_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "demobilize")
            .collect();
        assert_eq!(demob_orders.len(), 2);
        assert_eq!(
            demob_orders[0].params.get("levy_id"),
            Some(&FieldValue::Int(first_levy_id))
        );
        assert_eq!(
            demob_orders[1].params.get("levy_id"),
            Some(&FieldValue::Int(first_levy_id))
        );

        // 4. Step simulation to verify dispatch_supply / demobilize execute cleanly
        rt.engine.step_n(1);
    }

    #[tokio::test]
    async fn siltlang_library_records_programs_and_scout_contact() {
        let lib = std::sync::Arc::new(
            sim_core::SiltLangLibraryStore::open_in_memory().expect("open in-memory lib"),
        );
        let (state, bundle) =
            AppState::bootstrap("siltlang_lib_unit", 42, None, 1000, true).expect("bootstrap");
        let state = state.with_siltlang_library(lib.clone());
        let a1 = bundle.actors.values().next().expect("first sovereign").clone();

        let (own_rid, foreign_rid) = {
            let mut rt = state.inner.write().await;
            rt.wakeup_cfg.decree_bandwidth_per_season = 20;
            rt.actor_activities.insert(
                a1.actor_id,
                crate::state::ActorActivity {
                    actor_id: a1.actor_id,
                    state: "tool".into(),
                    detail: "siltlang test".into(),
                    step: Some(1),
                    max_steps: Some(8),
                    model: Some("qwen3:30b".into()),
                    tick: 0,
                    updated_at_epoch: 0,
                    error_count: 0,
                    reasoning: None,
                    command: None,
                    result_preview: None,
                    tokens_per_sec: None,
                },
            );
            let own_regions = rt.engine.world.graph.actor_regions(a1.actor_id);
            let own_set: BTreeSet<RegionId> = own_regions.iter().copied().collect();
            let own_rid = own_regions[0];
            let foreign_rid = rt
                .engine
                .world
                .graph
                .regions
                .keys()
                .copied()
                .find(|r| !own_set.contains(r))
                .expect("expected at least one non-owned region");
            (own_rid, foreign_rid)
        };

        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            format!("Bearer {}", a1.token).parse().unwrap(),
        );

        // 1. Execute mixed SiltLang batch: @r query, standing policy, FSM, scout variants, build_corridor variants, and 1 error
        let program = format!(
            concat!(
                "@r{{id,name}}; ",
                "p:scout_guard @r[own & food_d<20] -> ration(.75); ",
                "fsm:granary @r[own] init=CALM :: CALM: food_d<18 -> ration(.7) => ALERT :: ALERT: food_d>=25 -> ration(1.0) => CALM; ",
                "! scout({own_rid}, se); ",
                "! scout(center); ",
                "! scout({own_rid}, 160, 140); ",
                "@r[id={own_rid}] ! scout(nw); ",
                "! build_corridor({own_rid}, {foreign_rid}); ",
                "@r[id={own_rid}] ! build_corridor({foreign_rid}); ",
                "! bogus_action(e1)"
            ),
            own_rid = own_rid,
            foreign_rid = foreign_rid,
        );

        let Json(resp) = post_siltlang_exec(
            State(state.clone()),
            headers.clone(),
            Json(SiltLangExecRequest { program }),
        )
        .await
        .expect("post_siltlang_exec should return 200");

        assert_eq!(resp.results.len(), 10);
        assert!(resp.results[0].ok, "@r query should succeed");
        assert!(resp.results[1].ok, "p:scout_guard should install");
        assert!(resp.results[2].ok, "fsm:granary should install");
        for idx in 3..=6 {
            assert!(
                resp.results[idx].ok && resp.results[idx].output.contains("scout"),
                "scout stmt {idx} should queue: {:?}",
                resp.results[idx]
            );
        }
        for idx in 7..=8 {
            assert!(
                resp.results[idx].ok && resp.results[idx].output.contains("build_corridor"),
                "build_corridor stmt {idx} should queue: {:?}",
                resp.results[idx]
            );
        }
        assert!(!resp.results[9].ok, "bogus_action should fail");

        // 2. Verify queued order params and First-Contact fog on @r
        {
            let mut rt = state.inner.write().await;
            let scout_orders: Vec<_> = rt
                .engine
                .world
                .pending_orders
                .iter()
                .filter(|o| o.verb == "scout")
                .collect();
            assert_eq!(scout_orders.len(), 4);
            assert_eq!(
                scout_orders[0].params.get("region"),
                Some(&FieldValue::Entity(own_rid))
            );
            assert_eq!(
                scout_orders[0].params.get("dir"),
                Some(&FieldValue::Text("se".into()))
            );
            assert_eq!(
                scout_orders[1].params.get("dir"),
                Some(&FieldValue::Text("center".into()))
            );
            assert_eq!(
                scout_orders[2].params.get("target_x"),
                Some(&FieldValue::Int(160))
            );
            assert_eq!(
                scout_orders[2].params.get("target_y"),
                Some(&FieldValue::Int(140))
            );
            assert_eq!(
                scout_orders[3].params.get("region"),
                Some(&FieldValue::Entity(own_rid))
            );
            assert_eq!(
                scout_orders[3].params.get("dir"),
                Some(&FieldValue::Text("nw".into()))
            );

            let corr_orders: Vec<_> = rt
                .engine
                .world
                .pending_orders
                .iter()
                .filter(|o| o.verb == "build_corridor")
                .collect();
            assert_eq!(corr_orders.len(), 2);
            for co in corr_orders {
                assert_eq!(co.params.get("from"), Some(&FieldValue::Entity(own_rid)));
                assert_eq!(co.params.get("to"), Some(&FieldValue::Entity(foreign_rid)));
            }

            // Fog of First Contact: if foreign_rid is not known, @r must hide it; once known, @r reveals it
            if !rt.engine.world.actor_knows_region(a1.actor_id, foreign_rid) {
                assert!(
                    !resp.results[0].output.contains(&format!("{foreign_rid}\t")),
                    "unknown foreign region {foreign_rid} should be hidden by First-Contact fog in @r"
                );
                rt.engine
                    .world
                    .known_regions_by_actor
                    .entry(a1.actor_id)
                    .or_default()
                    .insert(foreign_rid);
                let q_after = exec_stmt(
                    &mut rt,
                    a1.actor_id,
                    parse_siltlang_stmt("@r{id,name}").unwrap(),
                )
                .unwrap();
                assert!(
                    q_after.contains(&format!("{foreign_rid}\t")),
                    "discovered foreign region {foreign_rid} should appear in @r"
                );
            }

            // Step engine so scout orders materialize into ScoutParty entries
            rt.engine.step_n(1);
        }

        // 3. Query @scout and @contact collections via post_siltlang_exec
        let Json(sc_resp) = post_siltlang_exec(
            State(state.clone()),
            headers,
            Json(SiltLangExecRequest {
                program: "@scout; @contact".into(),
            }),
        )
        .await
        .expect("@scout and @contact query should succeed");
        assert_eq!(sc_resp.results.len(), 2);
        assert!(sc_resp.results[0].ok);
        assert_eq!(
            sc_resp.results[0].output.lines().next().unwrap_or(""),
            "id\tregion\tx\ty\ttx\tty\tstatus\tdiscoveries"
        );
        assert!(sc_resp.results[1].ok);
        assert_eq!(
            sc_resp.results[1].output.lines().next().unwrap_or(""),
            "actor_a\tactor_b\ttick\tx\ty\tregion\tsummary"
        );

        // 4. Verify auto-recording into both per-world SqliteStore and cross-experiment SiltLangLibraryStore
        let global = lib
            .query_library(&sim_core::SiltLangLibraryFilter::default(), "global")
            .expect("query global library");
        assert_eq!(
            global.total_recorded, 4,
            "expected 2 exec_batch + 1 policy + 1 fsm records"
        );
        assert_eq!(global.total_errors, 1);
        assert!(global
            .programs
            .iter()
            .any(|p| p.kind == "policy" && p.name == "scout_guard" && p.model == "qwen3:30b"));
        assert!(global
            .programs
            .iter()
            .any(|p| p.kind == "fsm" && p.name == "granary" && p.model == "qwen3:30b"));
        assert!(global
            .top_errors
            .iter()
            .any(|e| e.label.contains("bogus_action")));
        assert!(global.top_verbs.iter().any(|v| v.label == "scout"));
        assert!(global.top_verbs.iter().any(|v| v.label == "build_corridor"));
        assert!(global.top_collections.iter().any(|c| c.label == "@scout"));
        assert!(global.top_collections.iter().any(|c| c.label == "@contact"));

        let rt = state.inner.read().await;
        let world_lib = rt
            .store
            .query_library(&sim_core::SiltLangLibraryFilter::default(), "world")
            .expect("query per-world library");
        assert_eq!(world_lib.total_recorded, 4);
    }

    #[test]
    fn siltlang_exec_goods_clearing_mint_ship_embargo_and_futures() {
        let (state, bundle) =
            AppState::bootstrap("trade_v2_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let mut actors_iter = bundle.actors.values();
        let aid = actors_iter.next().expect("first sovereign").actor_id;
        let other_aid = actors_iter.next().expect("second sovereign").actor_id;
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 20;

        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let other_rid = rt.engine.world.graph.actor_regions(other_aid)[0];
        let own_set: BTreeSet<RegionId> = rt.engine.world.graph.actor_regions(aid).into_iter().collect();
        let hidden_rid = rt
            .engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|r| !own_set.contains(r) && *r != other_rid);

        // Seed physical commodity stocks, quotes, clearing house, and futures contract
        {
            let inv = rt.engine.world.region_inventories.entry(own_rid).or_default();
            inv.add(CommodityKind::SalvageAlloy, 20);
            inv.add(CommodityKind::CopperWire, 25);
            inv.add(CommodityKind::Coal, 60);
            inv.add(CommodityKind::Grain, 80);
            inv.add(CommodityKind::CrudeOil, 30);
        }
        if let Some(hrid) = hidden_rid {
            rt.engine
                .world
                .region_inventories
                .entry(hrid)
                .or_default()
                .add(CommodityKind::IronIngot, 99);
        }
        rt.engine
            .world
            .commodity_markets
            .entry(own_rid)
            .or_default()
            .insert(
                CommodityKind::Coal,
                CommodityQuote {
                    commodity: CommodityKind::Coal,
                    stock: 60,
                    spot_price: 3.4,
                    bid_price: 3.2,
                    ask_price: 3.6,
                    supply_per_cycle: 12,
                    demand_per_cycle: 8,
                    price_trend_pct: 4.5,
                },
            );
        rt.engine.world.record_first_contact(
            aid,
            other_aid,
            0,
            64,
            64,
            other_rid,
            "Test trade contact".into(),
        );
        rt.engine.world.record_region_discovery(aid, other_rid);
        if let Some(hrid) = hidden_rid {
            if let Some(known) = rt.engine.world.known_regions_by_actor.get_mut(&aid) {
                known.remove(&hrid);
            }
        }
        rt.engine.world.built_corridors.insert((own_rid, other_rid));
        rt.engine.world.built_corridors.insert((other_rid, own_rid));

        let pair_key = format!("{aid}-{other_aid}");
        rt.engine.world.clearing_houses.insert(
            pair_key.clone(),
            ClearingHouseRecord {
                pair_key: pair_key.clone(),
                actor_a: aid,
                actor_b: other_aid,
                region_a: own_rid,
                region_b: other_rid,
                gross_a_to_b: 140.0,
                gross_b_to_a: 95.0,
                net_balance_a: 45.0,
                fx_a_per_b: 1.05,
                total_shipments: 3,
                total_tariffs: 12.5,
                last_settlement_tick: 1,
            },
        );
        rt.engine.world.futures_contracts.push(FuturesContract {
            id: 1,
            actor_id: aid,
            region_id: own_rid,
            commodity: CommodityKind::Coal,
            is_long: true,
            qty: 15,
            strike_price: 3.25,
            created_tick: 0,
            maturity_tick: 48,
            settled: false,
            settlement_pnl: 0.0,
            is_speculative_npc: false,
        });

        // 1. Query @goods (with trailing/double commas), @clearing, and @futures
        let goods_q = parse_siltlang_stmt("@goods").expect("parse @goods");
        let goods_out = exec_stmt(&mut rt, aid, goods_q).expect("exec @goods");
        assert_eq!(
            goods_out.lines().next().unwrap_or(""),
            "region\tcommodity\tstock\tspot\tbid\task\ttrend\tsupply\tdemand"
        );
        assert!(goods_out.contains("coal"));
        if let Some(hrid) = hidden_rid {
            if !rt.engine.world.actor_knows_region(aid, hrid) {
                assert!(
                    !goods_out.contains(&format!("{hrid}\t")),
                    "unknown region {hrid} goods must be hidden by First-Contact fog"
                );
            }
        }

        let goods_trailing =
            parse_siltlang_stmt("@goods[own]{region, , commodity, stock, spot, }")
                .expect("parse trailing-comma @goods");
        let goods_trailing_out = exec_stmt(&mut rt, aid, goods_trailing).expect("exec trailing @goods");
        assert_eq!(
            goods_trailing_out.lines().next().unwrap_or(""),
            "region\tcommodity\tstock\tspot"
        );

        let clear_q = parse_siltlang_stmt("@clearing").expect("parse @clearing");
        let clear_out = exec_stmt(&mut rt, aid, clear_q).expect("exec @clearing");
        assert_eq!(
            clear_out.lines().next().unwrap_or(""),
            "pair\tactor_a\tactor_b\tgross_ab\tgross_ba\tnet_a\tfx_ab\tshipments\ttariffs"
        );
        assert!(clear_out.contains(&pair_key));

        let fut_q = parse_siltlang_stmt("@futures[!settled]").expect("parse @futures");
        let fut_out = exec_stmt(&mut rt, aid, fut_q).expect("exec @futures");
        assert_eq!(
            fut_out.lines().next().unwrap_or(""),
            "id\tactor\tregion\tcommodity\tside\tqty\tstrike\tmaturity\tsettled\tpnl"
        );
        assert!(fut_out.contains("long\t15\t3.25\t48\tfalse"));

        // 2. Execute all v2.2 trade/mint/futures orders
        let prog = format!(
            concat!(
                "! mint_coin({own_rid}, salvage_alloy, 4); ",
                "@r[id={own_rid}] ! mint_coin(copper_wire, 6); ",
                "! tariff_good(copper_ore, 0.25); ",
                "! embargo({other_aid}, crude_oil); ",
                "! embargo({other_aid}, crude_oil, lift); ",
                "! embargo({other_aid}, all); ",
                "! export_floor({own_rid}, coal, 20); ",
                "! ship_good({own_rid}, {other_rid}, grain, 15); ",
                "! future(buy, {own_rid}, coal, 10, 48); ",
                "speculate(sell, {own_rid}, grain, 8)"
            ),
            own_rid = own_rid,
            other_rid = other_rid,
            other_aid = other_aid,
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse trade_v2 stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec trade_v2 stmt");
            assert!(out.contains("queued"), "expected queued order, got {out}");
        }

        let mint_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "mint_coin")
            .collect();
        assert_eq!(mint_orders.len(), 2);
        assert_eq!(mint_orders[0].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            mint_orders[0].params.get("metal"),
            Some(&FieldValue::Text("salvage_alloy".into()))
        );
        assert_eq!(mint_orders[0].params.get("amount"), Some(&FieldValue::Int(4)));
        assert_eq!(mint_orders[1].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            mint_orders[1].params.get("metal"),
            Some(&FieldValue::Text("copper_wire".into()))
        );
        assert_eq!(mint_orders[1].params.get("amount"), Some(&FieldValue::Int(6)));

        let tariff_order = rt
            .engine
            .world
            .pending_orders
            .iter()
            .find(|o| o.verb == "tariff_good")
            .expect("tariff_good order queued");
        assert_eq!(
            tariff_order.params.get("commodity"),
            Some(&FieldValue::Text("copper_ore".into()))
        );
        assert_eq!(tariff_order.params.get("rate"), Some(&FieldValue::Float(0.25)));

        let embargo_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "embargo")
            .collect();
        assert_eq!(embargo_orders.len(), 3);
        assert_eq!(
            embargo_orders[0].params.get("target"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert_eq!(
            embargo_orders[0].params.get("commodity"),
            Some(&FieldValue::Text("crude_oil".into()))
        );
        assert_eq!(embargo_orders[1].params.get("lift"), Some(&FieldValue::Bool(true)));
        assert!(embargo_orders[2].params.get("commodity").is_none());

        let floor_order = rt
            .engine
            .world
            .pending_orders
            .iter()
            .find(|o| o.verb == "export_floor")
            .expect("export_floor order queued");
        assert_eq!(floor_order.params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            floor_order.params.get("commodity"),
            Some(&FieldValue::Text("coal".into()))
        );
        assert_eq!(floor_order.params.get("min_stock"), Some(&FieldValue::Int(20)));

        let ship_order = rt
            .engine
            .world
            .pending_orders
            .iter()
            .find(|o| o.verb == "ship_good")
            .expect("ship_good order queued");
        assert_eq!(ship_order.params.get("from"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(ship_order.params.get("to"), Some(&FieldValue::Entity(other_rid)));
        assert_eq!(
            ship_order.params.get("commodity"),
            Some(&FieldValue::Text("grain".into()))
        );
        assert_eq!(ship_order.params.get("qty"), Some(&FieldValue::Int(15)));

        let fut_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "future")
            .collect();
        assert_eq!(fut_orders.len(), 2);
        assert_eq!(fut_orders[0].params.get("side"), Some(&FieldValue::Text("buy".into())));
        assert_eq!(fut_orders[0].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(fut_orders[0].params.get("commodity"), Some(&FieldValue::Text("coal".into())));
        assert_eq!(fut_orders[0].params.get("qty"), Some(&FieldValue::Int(10)));
        assert_eq!(fut_orders[0].params.get("maturity"), Some(&FieldValue::Int(48)));
        assert_eq!(fut_orders[1].params.get("side"), Some(&FieldValue::Text("sell".into())));
        assert!(fut_orders[1].params.get("maturity").is_none());

        rt.engine.step_n(1);
    }

    #[test]
    fn siltlang_v23_convoy_seam_ship_ration_prospect_and_claim_seam() {
        let (state, bundle) =
            AppState::bootstrap("v23_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let actors: Vec<ActorId> = bundle.actors.values().map(|a| a.actor_id).collect();
        let aid = actors[0];
        let known_aid = actors[1];
        let unknown_aid = actors.get(2).copied().unwrap_or(known_aid);
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 30;

        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let other_rid = rt.engine.world.graph.actor_regions(known_aid)[0];
        let third_rid = rt.engine.world.graph.actor_regions(unknown_aid)[0];

        // Configure epistemic visibility: aid knows known_aid, but not unknown_aid (when distinct)
        rt.engine.world.record_first_contact(
            aid,
            known_aid,
            0,
            64,
            64,
            other_rid,
            "Known trade partner".into(),
        );
        rt.engine.world.record_region_discovery(aid, other_rid);
        if unknown_aid != known_aid {
            if let Some(known) = rt.engine.world.known_actors_by_actor.get_mut(&aid) {
                known.remove(&unknown_aid);
            }
        }

        // Seed active trade convoys: own, known foreign, and (if 3+ actors) unknown foreign
        rt.engine.world.trade_convoys.push(TradeConvoy {
            id: 101,
            origin_region_id: own_rid,
            dest_region_id: other_rid,
            seller_actor_id: aid,
            buyer_actor_id: known_aid,
            commodity: CommodityKind::Grain,
            qty: 25,
            unit_price: 2.5,
            tariff_paid: 1.25,
            mode: SupplyMode::FreightCarts,
            x: 42.0,
            y: 55.0,
            route_tiles: vec![(42, 55), (43, 55)],
            route_idx: 0,
            is_state_caravan: true,
            intercepted: false,
            is_bullion_settlement: false,
        });
        rt.engine.world.trade_convoys.push(TradeConvoy {
            id: 102,
            origin_region_id: other_rid,
            dest_region_id: third_rid,
            seller_actor_id: known_aid,
            buyer_actor_id: known_aid,
            commodity: CommodityKind::Coal,
            qty: 18,
            unit_price: 3.1,
            tariff_paid: 0.0,
            mode: SupplyMode::PackBearers,
            x: 80.0,
            y: 90.0,
            route_tiles: vec![(80, 90)],
            route_idx: 0,
            is_state_caravan: false,
            intercepted: true,
            is_bullion_settlement: false,
        });
        if unknown_aid != known_aid {
            rt.engine.world.trade_convoys.push(TradeConvoy {
                id: 103,
                origin_region_id: third_rid,
                dest_region_id: third_rid,
                seller_actor_id: unknown_aid,
                buyer_actor_id: unknown_aid,
                commodity: CommodityKind::IronOre,
                qty: 9,
                unit_price: 4.0,
                tariff_paid: 0.0,
                mode: SupplyMode::PackBearers,
                x: 120.0,
                y: 120.0,
                route_tiles: vec![(120, 120)],
                route_idx: 0,
                is_state_caravan: false,
                intercepted: false,
                is_bullion_settlement: false,
            });
        }

        // 1. Query @convoy, @caravan, @convoy[own], @convoy[!own]
        let convoy_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@convoy").unwrap()).expect("@convoy");
        assert_eq!(
            convoy_out.lines().next().unwrap_or(""),
            "id\tcommodity\tqty\tfrom\tto\tseller\tbuyer\tmode\tstate"
        );
        assert!(convoy_out.contains("101\tgrain\t25\t"));
        assert!(convoy_out.contains("102\tcoal\t18\t"));
        assert!(convoy_out.contains("en_route"));
        assert!(convoy_out.contains("intercepted"));
        if unknown_aid != known_aid {
            assert!(
                !convoy_out.contains("103\tiron_ore"),
                "unknown actor convoy must be hidden by epistemic fog:\n{convoy_out}"
            );
        }

        let caravan_out = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@caravan[own]{id,commodity,kind,price,tariff,x,y}").unwrap(),
        )
        .expect("@caravan[own]");
        assert!(caravan_out.contains("101\tgrain\tstate\t2.50\t1.25\t42.00\t55.00"));
        assert!(!caravan_out.contains("102\tcoal"));

        let foreign_out = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@convoy[!own]{id,commodity,kind,state}").unwrap(),
        )
        .expect("@convoy[!own]");
        assert!(foreign_out.contains("102\tcoal\tmerchant\tintercepted"));
        assert!(!foreign_out.contains("101\tgrain"));

        // 2. Enriched @seam{id,name,claimed_by,claimed_region,depth}
        assert!(!rt.engine.world.worldmap.seams.is_empty());
        rt.engine.world.worldmap.seams[0].claimed_by_actor = Some(aid);
        rt.engine.world.worldmap.seams[0].claimed_region = Some(own_rid);
        rt.engine.world.worldmap.seams[0].deep_prospects = 2;
        let seam0_id = rt.engine.world.worldmap.seams[0].id;
        let seam0_name = rt.engine.world.worldmap.seams[0].name.clone();
        let seam_out = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt(&format!(
                "@seam[id={seam0_id}]{{id,name,claimed_by,claimed_region,depth}}"
            ))
            .unwrap(),
        )
        .expect("@seam enriched query");
        assert_eq!(
            seam_out.lines().next().unwrap_or(""),
            "id\tname\tclaimed_by\tclaimed_region\tdepth"
        );
        assert!(
            seam_out.contains(&format!("{seam0_id}\t{seam0_name}\t{aid}\t{own_rid}\t2")),
            "expected claimed seam row, got:\n{seam_out}"
        );

        // 3. Flexible ! ship_good (3-arg, 4-arg, keyword with aliases), ration alias, ! prospect, ! claim_seam
        let prog = format!(
            concat!(
                "! ship_good({other_rid}, grain, 12); ",
                "! ship_good({own_rid}, {other_rid}, coal, 10); ",
                "! ship_good(amount=14, good=grain, to={other_rid}); ",
                "! ship_good(from={own_rid}, to={other_rid}, commodity=coal, qty=8); ",
                "@r[id={own_rid}] ! ration(0.75); ",
                "! prospect({own_rid}); ",
                "! prospect(); ",
                "! prospect(region={own_rid}); ",
                "! claim_seam(14); ",
                "! claim_seam(e14); ",
                "! claim_seam(seam=14)"
            ),
            own_rid = own_rid,
            other_rid = other_rid,
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse v2.3 stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec v2.3 stmt");
            assert!(
                out.contains("queued") || out.contains("set_ration@"),
                "unexpected v2.3 output for `{raw}`: {out}"
            );
        }

        // Verify region_rations updated by immediate ration alias
        assert_eq!(rt.engine.world.region_rations.get(&own_rid), Some(&0.75));

        // Verify ship_good orders: 3-arg and keyword-without-from omit `from`, 4-arg and keyword-with-from include `from`
        let ship_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "ship_good")
            .collect();
        assert_eq!(ship_orders.len(), 4);
        assert!(ship_orders[0].params.get("from").is_none());
        assert_eq!(ship_orders[0].params.get("to"), Some(&FieldValue::Entity(other_rid)));
        assert_eq!(
            ship_orders[0].params.get("commodity"),
            Some(&FieldValue::Text("grain".into()))
        );
        assert_eq!(ship_orders[0].params.get("qty"), Some(&FieldValue::Int(12)));

        assert_eq!(ship_orders[1].params.get("from"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(ship_orders[1].params.get("to"), Some(&FieldValue::Entity(other_rid)));
        assert_eq!(
            ship_orders[1].params.get("commodity"),
            Some(&FieldValue::Text("coal".into()))
        );
        assert_eq!(ship_orders[1].params.get("qty"), Some(&FieldValue::Int(10)));

        assert!(ship_orders[2].params.get("from").is_none());
        assert_eq!(ship_orders[2].params.get("to"), Some(&FieldValue::Entity(other_rid)));
        assert_eq!(
            ship_orders[2].params.get("commodity"),
            Some(&FieldValue::Text("grain".into()))
        );
        assert_eq!(ship_orders[2].params.get("qty"), Some(&FieldValue::Int(14)));

        assert_eq!(ship_orders[3].params.get("from"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(ship_orders[3].params.get("to"), Some(&FieldValue::Entity(other_rid)));
        assert_eq!(
            ship_orders[3].params.get("commodity"),
            Some(&FieldValue::Text("coal".into()))
        );
        assert_eq!(ship_orders[3].params.get("qty"), Some(&FieldValue::Int(8)));

        // Verify prospect orders
        let prospect_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "prospect")
            .collect();
        assert_eq!(prospect_orders.len(), 3);
        assert_eq!(
            prospect_orders[0].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );
        assert!(prospect_orders[1].params.get("region").is_none());
        assert_eq!(
            prospect_orders[2].params.get("region"),
            Some(&FieldValue::Entity(own_rid))
        );

        // Verify claim_seam orders (14, e14, seam=14 all produce Int(14))
        let claim_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "claim_seam")
            .collect();
        assert_eq!(claim_orders.len(), 3);
        for co in claim_orders {
            assert_eq!(co.params.get("seam_id"), Some(&FieldValue::Int(14)));
        }
    }

    #[test]
    fn siltlang_v24a_land_claims_tenure_pioneers_and_rivers() {
        let (state, bundle) =
            AppState::bootstrap("v24a_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let actors: Vec<ActorId> = bundle.actors.values().map(|a| a.actor_id).collect();
        let aid = actors[0];
        let known_aid = actors[1];
        let unknown_aid = actors.get(2).copied().unwrap_or(known_aid);
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 40;

        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let other_rid = rt.engine.world.graph.actor_regions(known_aid)[0];
        let third_rid = rt.engine.world.graph.actor_regions(unknown_aid)[0];

        // Configure epistemic visibility: aid knows known_aid & other_rid, but not unknown_aid & third_rid
        rt.engine.world.record_first_contact(
            aid,
            known_aid,
            0,
            64,
            64,
            other_rid,
            "Known neighbor".into(),
        );
        rt.engine.world.record_region_discovery(aid, other_rid);
        if unknown_aid != known_aid {
            if let Some(known) = rt.engine.world.known_actors_by_actor.get_mut(&aid) {
                known.remove(&unknown_aid);
            }
            if let Some(known_regs) = rt.engine.world.known_regions_by_actor.get_mut(&aid) {
                known_regs.remove(&third_rid);
            }
        }

        // Seed land claims & border dispute
        rt.engine.world.land_claims.push(LandClaim {
            id: 201,
            actor_id: aid,
            name: "Midland Fork".into(),
            x: 128,
            y: 128,
            radius: 16,
            claimed_tick: 10,
            is_contested: true,
            contested_by: Some(known_aid),
        });
        rt.engine.world.land_claims.push(LandClaim {
            id: 202,
            actor_id: known_aid,
            name: "Red Terrace".into(),
            x: 138,
            y: 130,
            radius: 14,
            claimed_tick: 12,
            is_contested: true,
            contested_by: Some(aid),
        });
        if unknown_aid != known_aid {
            rt.engine.world.land_claims.push(LandClaim {
                id: 203,
                actor_id: unknown_aid,
                name: "Hidden Reach".into(),
                x: 220,
                y: 220,
                radius: 12,
                claimed_tick: 15,
                is_contested: false,
                contested_by: None,
            });
            // Overlapping claim by an uncontacted actor contesting aid MUST still be visible
            rt.engine.world.land_claims.push(LandClaim {
                id: 204,
                actor_id: unknown_aid,
                name: "Border Encroachment".into(),
                x: 132,
                y: 126,
                radius: 10,
                claimed_tick: 16,
                is_contested: true,
                contested_by: Some(aid),
            });
        }
        rt.engine.world.border_disputes.push(BorderDispute {
            id: 1,
            claim_a_id: 201,
            claim_b_id: 202,
            actor_a: aid,
            actor_b: known_aid,
            x: 133,
            y: 129,
            overlap_tiles: 42,
            opened_tick: 12,
            tension_bonus: 18,
        });

        // Seed region tenure
        rt.engine
            .world
            .region_tenure
            .insert(own_rid, LandTenure::Freehold);
        rt.engine
            .world
            .region_tenure
            .insert(other_rid, LandTenure::GuildCharter);

        // Seed pioneer convoys (own, known foreign, unknown foreign)
        rt.engine.world.pioneer_convoys.push(PioneerConvoy {
            id: 301,
            actor_id: aid,
            origin_region_id: own_rid,
            kind: PioneerKind::City,
            target_name: "Bridgeport".into(),
            target_x: 128,
            target_y: 128,
            x: 90.0,
            y: 95.0,
            settler_person_ids: vec![1, 2, 3, 4],
            timber: 30,
            stone: 20,
            tools: 10,
            food: 40,
            route_tiles: vec![(90, 95), (128, 128)],
            route_idx: 0,
            intercepted: false,
        });
        rt.engine.world.pioneer_convoys.push(PioneerConvoy {
            id: 302,
            actor_id: known_aid,
            origin_region_id: other_rid,
            kind: PioneerKind::ForwardBase,
            target_name: "Ironwatch".into(),
            target_x: 140,
            target_y: 120,
            x: 110.0,
            y: 115.0,
            settler_person_ids: vec![10, 11],
            timber: 18,
            stone: 15,
            tools: 6,
            food: 25,
            route_tiles: vec![(110, 115), (140, 120)],
            route_idx: 0,
            intercepted: false,
        });
        if unknown_aid != known_aid {
            rt.engine.world.pioneer_convoys.push(PioneerConvoy {
                id: 303,
                actor_id: unknown_aid,
                origin_region_id: third_rid,
                kind: PioneerKind::Boomtown,
                target_name: "Fog Camp".into(),
                target_x: 210,
                target_y: 210,
                x: 200.0,
                y: 200.0,
                settler_person_ids: vec![20],
                timber: 10,
                stone: 5,
                tools: 2,
                food: 12,
                route_tiles: vec![(200, 200)],
                route_idx: 0,
                intercepted: false,
            });
        }

        // Seed river metrics (own, discovered foreign, undiscovered foreign)
        rt.engine.world.region_river_metrics.insert(
            own_rid,
            RegionRiverMetrics {
                region_id: own_rid,
                river_id: 1,
                river_name: "Silt Reach".into(),
                river_pos_pct: 25,
                water_flow: 1.15,
                effluent: 0.12,
                upstream_draw: 0.05,
                pathogen_inflow: 0.02,
            },
        );
        rt.engine.world.region_river_metrics.insert(
            other_rid,
            RegionRiverMetrics {
                region_id: other_rid,
                river_id: 1,
                river_name: "Silt Reach".into(),
                river_pos_pct: 70,
                water_flow: 0.85,
                effluent: 0.38,
                upstream_draw: 0.25,
                pathogen_inflow: 0.14,
            },
        );
        if unknown_aid != known_aid {
            rt.engine.world.region_river_metrics.insert(
                third_rid,
                RegionRiverMetrics {
                    region_id: third_rid,
                    river_id: 2,
                    river_name: "Fog Basin".into(),
                    river_pos_pct: 50,
                    water_flow: 1.00,
                    effluent: 0.0,
                    upstream_draw: 0.0,
                    pathogen_inflow: 0.0,
                },
            );
        }

        // 1. @land queries + epistemic fog + [own]/[!own] + tick/disputes
        let land_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@land").unwrap()).expect("@land");
        assert_eq!(
            land_out.lines().next().unwrap_or(""),
            "id\tactor\tname\tx\ty\tradius\tcontested\trival"
        );
        assert!(land_out.contains(&format!(
            "201\t{aid}\tMidland Fork\t128\t128\t16\ttrue\t{known_aid}"
        )));
        assert!(land_out.contains(&format!(
            "202\t{known_aid}\tRed Terrace\t138\t130\t14\ttrue\t{aid}"
        )));
        if unknown_aid != known_aid {
            assert!(
                !land_out.contains("Hidden Reach"),
                "uncontested claim of unknown actor must be hidden:\n{land_out}"
            );
            assert!(
                land_out.contains("Border Encroachment"),
                "claim contesting actor must be visible even across fog:\n{land_out}"
            );
        }

        let land_own = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@land[own]{id,name,tick,disputes}").unwrap(),
        )
        .expect("@land[own]");
        assert!(land_own.contains("201\tMidland Fork\t10\t1"));
        assert!(!land_own.contains("Red Terrace"));

        let land_foreign = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@land[!own]{id,name}").unwrap(),
        )
        .expect("@land[!own]");
        assert!(land_foreign.contains("202\tRed Terrace"));
        assert!(!land_foreign.contains("Midland Fork"));

        // 2. @pioneer queries + epistemic fog + [own]/[!own]
        let pio_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@pioneer").unwrap()).expect("@pioneer");
        assert_eq!(
            pio_out.lines().next().unwrap_or(""),
            "id\tactor\tkind\tname\tfrom\tx\ty\ttx\tty\tsettlers\ttimber\tstone\ttools\tfood"
        );
        assert!(pio_out.contains(&format!(
            "301\t{aid}\tcity\tBridgeport\t{own_rid}\t90.00\t95.00\t128\t128\t4\t30\t20\t10\t40"
        )));
        assert!(pio_out.contains("302\t"));
        assert!(pio_out.contains("\tfob\tIronwatch\t"));
        if unknown_aid != known_aid {
            assert!(
                !pio_out.contains("Fog Camp"),
                "unknown actor pioneer must be hidden:\n{pio_out}"
            );
        }

        let pio_own = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@pioneer[own]{id,kind,name}").unwrap(),
        )
        .expect("@pioneer[own]");
        assert!(pio_own.contains("301\tcity\tBridgeport"));
        assert!(!pio_own.contains("Ironwatch"));

        let pio_foreign = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@pioneer[!own]{id,kind,name}").unwrap(),
        )
        .expect("@pioneer[!own]");
        assert!(pio_foreign.contains("302\tfob\tIronwatch"));
        assert!(!pio_foreign.contains("Bridgeport"));

        // 3. @river queries + epistemic fog + [own]/[!own] + @r.tenure
        let river_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@river").unwrap()).expect("@river");
        assert_eq!(
            river_out.lines().next().unwrap_or(""),
            "region\triver\tpos_pct\tflow\teffluent\tdraw\tpathogen\ttenure"
        );
        assert!(river_out.contains(&format!(
            "{own_rid}\tSilt Reach\t25\t1.15\t0.12\t0.05\t0.02\tfreehold"
        )));
        assert!(river_out.contains(&format!(
            "{other_rid}\tSilt Reach\t70\t0.85\t0.38\t0.25\t0.14\tguild_charter"
        )));
        if unknown_aid != known_aid {
            assert!(
                !river_out.contains("Fog Basin"),
                "undiscovered region river metrics must be hidden:\n{river_out}"
            );
        }

        let river_own = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@river[own]{region,tenure}").unwrap(),
        )
        .expect("@river[own]");
        assert!(river_own.contains(&format!("{own_rid}\tfreehold")));
        assert!(!river_own.contains(&format!("{other_rid}\tguild_charter")));

        let river_foreign = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@river[!own]{region,tenure}").unwrap(),
        )
        .expect("@river[!own]");
        assert!(river_foreign.contains(&format!("{other_rid}\tguild_charter")));
        assert!(!river_foreign.contains(&format!("{own_rid}\tfreehold")));

        let reg_tenure = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt(&format!("@r[id={own_rid}]{{id,tenure}}")).unwrap(),
        )
        .expect("@r tenure query");
        assert!(reg_tenure.contains(&format!("{own_rid}\tfreehold")));

        // 4. All 4 new order verbs: claim_land, land_rights, found_city, found_fob
        let prog = format!(
            concat!(
                "! claim_land(128, 128, 16, \"Midland Fork\"); ",
                "! claim_land(x=130, y=132, radius=12, name=\"Salt Ridge\"); ",
                "@r[id={own_rid}] ! land_rights(freehold); ",
                "! land_rights({own_rid}, guild_charter); ",
                "! land_rights(region={own_rid}, tenure=crown_lease); ",
                "! found_city(128, 128, \"Bridgeport\", {own_rid}); ",
                "! found_city({own_rid}, 126, 124, \"Eastford\"); ",
                "! found_city(x=120, y=122, name=\"New Weir\", from={own_rid}); ",
                "! found_fob(140, 120, \"Ironwatch\"); ",
                "! found_fob({own_rid}, 144, 118, \"Redoubt\"); ",
                "! found_fob(x=150, y=110, name=\"Outpost Nine\", from={own_rid})"
            ),
            own_rid = own_rid,
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse v2.4a stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec v2.4a stmt");
            assert!(
                out.contains("queued"),
                "expected queued order for `{raw}`, got: {out}"
            );
        }

        let claim_land_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "claim_land")
            .collect();
        assert_eq!(claim_land_orders.len(), 2);
        assert_eq!(claim_land_orders[0].params.get("x"), Some(&FieldValue::Int(128)));
        assert_eq!(claim_land_orders[0].params.get("y"), Some(&FieldValue::Int(128)));
        assert_eq!(claim_land_orders[0].params.get("radius"), Some(&FieldValue::Int(16)));
        assert_eq!(
            claim_land_orders[0].params.get("name"),
            Some(&FieldValue::Text("Midland Fork".into()))
        );
        assert_eq!(claim_land_orders[1].params.get("x"), Some(&FieldValue::Int(130)));
        assert_eq!(claim_land_orders[1].params.get("y"), Some(&FieldValue::Int(132)));
        assert_eq!(claim_land_orders[1].params.get("radius"), Some(&FieldValue::Int(12)));
        assert_eq!(
            claim_land_orders[1].params.get("name"),
            Some(&FieldValue::Text("Salt Ridge".into()))
        );

        let lr_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "land_rights")
            .collect();
        assert_eq!(lr_orders.len(), 3);
        assert_eq!(lr_orders[0].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            lr_orders[0].params.get("tenure"),
            Some(&FieldValue::Text("freehold".into()))
        );
        assert_eq!(lr_orders[1].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            lr_orders[1].params.get("tenure"),
            Some(&FieldValue::Text("guild_charter".into()))
        );
        assert_eq!(lr_orders[2].params.get("region"), Some(&FieldValue::Entity(own_rid)));
        assert_eq!(
            lr_orders[2].params.get("tenure"),
            Some(&FieldValue::Text("crown_lease".into()))
        );

        let city_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "found_city")
            .collect();
        assert_eq!(city_orders.len(), 3);
        assert_eq!(city_orders[0].params.get("x"), Some(&FieldValue::Int(128)));
        assert_eq!(city_orders[0].params.get("y"), Some(&FieldValue::Int(128)));
        assert_eq!(
            city_orders[0].params.get("name"),
            Some(&FieldValue::Text("Bridgeport".into()))
        );
        assert_eq!(city_orders[0].params.get("from"), Some(&FieldValue::Entity(own_rid)));

        assert_eq!(city_orders[1].params.get("x"), Some(&FieldValue::Int(126)));
        assert_eq!(city_orders[1].params.get("y"), Some(&FieldValue::Int(124)));
        assert_eq!(
            city_orders[1].params.get("name"),
            Some(&FieldValue::Text("Eastford".into()))
        );
        assert_eq!(city_orders[1].params.get("from"), Some(&FieldValue::Entity(own_rid)));

        assert_eq!(city_orders[2].params.get("x"), Some(&FieldValue::Int(120)));
        assert_eq!(city_orders[2].params.get("y"), Some(&FieldValue::Int(122)));
        assert_eq!(
            city_orders[2].params.get("name"),
            Some(&FieldValue::Text("New Weir".into()))
        );
        assert_eq!(city_orders[2].params.get("from"), Some(&FieldValue::Entity(own_rid)));

        let fob_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "found_fob")
            .collect();
        assert_eq!(fob_orders.len(), 3);
        assert_eq!(fob_orders[0].params.get("x"), Some(&FieldValue::Int(140)));
        assert_eq!(fob_orders[0].params.get("y"), Some(&FieldValue::Int(120)));
        assert_eq!(
            fob_orders[0].params.get("name"),
            Some(&FieldValue::Text("Ironwatch".into()))
        );
        assert!(fob_orders[0].params.get("from").is_none());

        assert_eq!(fob_orders[1].params.get("x"), Some(&FieldValue::Int(144)));
        assert_eq!(fob_orders[1].params.get("y"), Some(&FieldValue::Int(118)));
        assert_eq!(
            fob_orders[1].params.get("name"),
            Some(&FieldValue::Text("Redoubt".into()))
        );
        assert_eq!(fob_orders[1].params.get("from"), Some(&FieldValue::Entity(own_rid)));

        assert_eq!(fob_orders[2].params.get("x"), Some(&FieldValue::Int(150)));
        assert_eq!(fob_orders[2].params.get("y"), Some(&FieldValue::Int(110)));
        assert_eq!(
            fob_orders[2].params.get("name"),
            Some(&FieldValue::Text("Outpost Nine".into()))
        );
        assert_eq!(fob_orders[2].params.get("from"), Some(&FieldValue::Entity(own_rid)));
    }

    #[test]
    fn siltlang_v24b_credit_households_and_bullion_settlement() {
        let (state, bundle) =
            AppState::bootstrap("v24b_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let actors: Vec<ActorId> = bundle.actors.values().map(|a| a.actor_id).collect();
        let aid = actors[0];
        let known_aid = actors[1];
        let unknown_aid = actors.get(2).copied().unwrap_or(known_aid);
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 40;
        rt.engine.world.tick = 10;

        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let other_rid = rt.engine.world.graph.actor_regions(known_aid)[0];
        let third_rid = rt.engine.world.graph.actor_regions(unknown_aid)[0];

        // Configure epistemic visibility: aid knows known_aid & other_rid, not unknown_aid & third_rid
        rt.engine.world.record_first_contact(
            aid,
            known_aid,
            0,
            64,
            64,
            other_rid,
            "Known trading partner".into(),
        );
        rt.engine.world.record_region_discovery(aid, other_rid);
        if unknown_aid != known_aid {
            if let Some(known) = rt.engine.world.known_actors_by_actor.get_mut(&aid) {
                known.remove(&unknown_aid);
            }
            if let Some(known_regs) = rt.engine.world.known_regions_by_actor.get_mut(&aid) {
                known_regs.remove(&third_rid);
            }
        }

        // Seed bilateral credits: own, known foreign third-party, and (if 3+ actors) fully unknown foreign
        rt.engine.world.bilateral_credits.push(BilateralCreditLine {
            id: 401,
            creditor_actor_id: aid,
            debtor_actor_id: known_aid,
            principal: 120.0,
            interest_rate_per_season: 0.05,
            credit_limit: 500.0,
            issued_tick: 4,
            due_tick: 40,
            frozen: false,
            defaulted: false,
        });
        rt.engine.world.bilateral_credits.push(BilateralCreditLine {
            id: 402,
            creditor_actor_id: known_aid,
            debtor_actor_id: unknown_aid,
            principal: 80.0,
            interest_rate_per_season: 0.08,
            credit_limit: 250.0,
            issued_tick: 6,
            due_tick: 42,
            frozen: true,
            defaulted: false,
        });
        if unknown_aid != known_aid {
            rt.engine.world.bilateral_credits.push(BilateralCreditLine {
                id: 403,
                creditor_actor_id: unknown_aid,
                debtor_actor_id: unknown_aid,
                principal: 300.0,
                interest_rate_per_season: 0.12,
                credit_limit: 600.0,
                issued_tick: 2,
                due_tick: 38,
                frozen: false,
                defaulted: true,
            });
        }

        // Seed household economies: own, discovered foreign, and undiscovered foreign
        rt.engine.world.household_economies.insert(
            own_rid,
            HouseholdEconomySummary {
                region_id: own_rid,
                avg_wage: 14.5,
                total_wages_paid: 290.0,
                bazaar_spending: 210.25,
                tax_collected: 32.5,
                avg_savings: 48.0,
                striking_workplaces: 1,
                brain_drain_out: 0,
                brain_drain_in: 3,
            },
        );
        rt.engine.world.household_economies.insert(
            other_rid,
            HouseholdEconomySummary {
                region_id: other_rid,
                avg_wage: 9.0,
                total_wages_paid: 140.0,
                bazaar_spending: 115.0,
                tax_collected: 18.0,
                avg_savings: 12.5,
                striking_workplaces: 2,
                brain_drain_out: 4,
                brain_drain_in: 0,
            },
        );
        if unknown_aid != known_aid {
            rt.engine.world.household_economies.insert(
                third_rid,
                HouseholdEconomySummary {
                    region_id: third_rid,
                    avg_wage: 22.0,
                    total_wages_paid: 999.0,
                    bazaar_spending: 888.0,
                    tax_collected: 77.0,
                    avg_savings: 100.0,
                    striking_workplaces: 0,
                    brain_drain_out: 0,
                    brain_drain_in: 0,
                },
            );
        }

        // Seed bullion settlement convoy vs regular convoy
        rt.engine.world.trade_convoys.push(TradeConvoy {
            id: 501,
            origin_region_id: own_rid,
            dest_region_id: other_rid,
            seller_actor_id: aid,
            buyer_actor_id: known_aid,
            commodity: CommodityKind::SalvageAlloy,
            qty: 12,
            unit_price: 10.0,
            tariff_paid: 0.0,
            mode: SupplyMode::FreightCarts,
            x: 50.0,
            y: 50.0,
            route_tiles: vec![(50, 50), (51, 50)],
            route_idx: 0,
            is_state_caravan: true,
            intercepted: false,
            is_bullion_settlement: true,
        });
        rt.engine.world.trade_convoys.push(TradeConvoy {
            id: 502,
            origin_region_id: own_rid,
            dest_region_id: other_rid,
            seller_actor_id: aid,
            buyer_actor_id: known_aid,
            commodity: CommodityKind::Grain,
            qty: 20,
            unit_price: 2.0,
            tariff_paid: 0.5,
            mode: SupplyMode::PackBearers,
            x: 52.0,
            y: 52.0,
            route_tiles: vec![(52, 52)],
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });

        // Mark one workplace striking (striking_until_tick > world.tick) and one calm in a known region
        let known_wp_indices: Vec<usize> = rt
            .engine
            .world
            .workplaces
            .iter()
            .enumerate()
            .filter(|(_, wp)| rt.engine.world.actor_knows_region(aid, wp.region_id))
            .map(|(i, _)| i)
            .collect();
        assert!(
            known_wp_indices.len() >= 2,
            "bootstrap should provide at least 2 workplaces in known regions"
        );
        let strike_wp_idx = known_wp_indices[0];
        let calm_wp_idx = known_wp_indices[1];
        let strike_wp_id = rt.engine.world.workplaces[strike_wp_idx].id;
        let calm_wp_id = rt.engine.world.workplaces[calm_wp_idx].id;
        rt.engine.world.workplaces[strike_wp_idx].striking_until_tick = 25;
        rt.engine.world.workplaces[calm_wp_idx].striking_until_tick = 5;

        // 1. @credit queries + epistemic visibility + [own]/[!own]
        let credit_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@credit").unwrap()).expect("@credit");
        assert_eq!(
            credit_out.lines().next().unwrap_or(""),
            "id\tcreditor\tdebtor\tprincipal\tlimit\trate\tdue\tfrozen\tdefaulted"
        );
        assert!(credit_out.contains(&format!(
            "401\t{aid}\t{known_aid}\t120.00\t500.00\t0.05\t40\tfalse\tfalse"
        )));
        assert!(credit_out.contains(&format!(
            "402\t{known_aid}\t{unknown_aid}\t80.00\t250.00\t0.08\t42\ttrue\tfalse"
        )));
        if unknown_aid != known_aid {
            assert!(
                !credit_out.contains("403\t"),
                "unknown bilateral credit line must be hidden:\n{credit_out}"
            );
        }

        let credit_own = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@loans[own]{id,principal,limit}").unwrap(),
        )
        .expect("@loans[own]");
        assert!(credit_own.contains("401\t120.00\t500.00"));
        assert!(!credit_own.contains("402\t"));

        let credit_foreign = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@credit[!own]{id,frozen}").unwrap(),
        )
        .expect("@credit[!own]");
        assert!(credit_foreign.contains("402\ttrue"));
        assert!(!credit_foreign.contains("401\t"));

        // 2. @house queries + epistemic visibility + [own]/[!own]
        let house_out =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@house").unwrap()).expect("@house");
        assert_eq!(
            house_out.lines().next().unwrap_or(""),
            "region\tavg_wage\twages\tspending\ttax\tsavings\tstrikes\tdrain_out\tdrain_in"
        );
        assert!(house_out.contains(&format!(
            "{own_rid}\t14.50\t290.00\t210.25\t32.50\t48.00\t1\t0\t3"
        )));
        assert!(house_out.contains(&format!(
            "{other_rid}\t9.00\t140.00\t115.00\t18.00\t12.50\t2\t4\t0"
        )));
        if unknown_aid != known_aid {
            assert!(
                !house_out.contains("999.00"),
                "undiscovered region household economy must be hidden:\n{house_out}"
            );
        }

        let house_own = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@house[own]{region,avg_wage,strikes}").unwrap(),
        )
        .expect("@house[own]");
        assert!(house_own.contains(&format!("{own_rid}\t14.50\t1")));
        assert!(!house_own.contains(&format!("{other_rid}\t")));

        let house_foreign = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@wages[!own]{region,drain_out}").unwrap(),
        )
        .expect("@wages[!own]");
        assert!(house_foreign.contains(&format!("{other_rid}\t4")));
        assert!(!house_foreign.contains(&format!("{own_rid}\t")));

        // 3. @convoy.bullion and @work.striking fields
        let convoy_bullion = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt("@convoy{id,bullion}").unwrap(),
        )
        .expect("@convoy bullion");
        assert!(convoy_bullion.contains("501\ttrue"));
        assert!(convoy_bullion.contains("502\tfalse"));

        let work_strike = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt(&format!("@work[id={strike_wp_id}]{{id,striking}}")).unwrap(),
        )
        .expect("@work striking");
        assert!(work_strike.contains(&format!("{strike_wp_id}\ttrue")));

        let work_calm = exec_stmt(
            &mut rt,
            aid,
            parse_siltlang_stmt(&format!("@work[id={calm_wp_id}]{{id,striking}}")).unwrap(),
        )
        .expect("@work calm");
        assert!(work_calm.contains(&format!("{calm_wp_id}\tfalse")));

        // 4. All 3 new order verbs: extend_credit, call_loan, settle_clearing (positional + keyword)
        let prog = format!(
            concat!(
                "! extend_credit({known_aid}, 500, 0.05); ",
                "! extend_credit(debtor={known_aid}, limit=750); ",
                "! call_loan({known_aid}); ",
                "! call_loan(debtor={known_aid}); ",
                "! settle_clearing({known_aid}); ",
                "! settle_clearing(partner={known_aid})"
            ),
            known_aid = known_aid,
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse v2.4b stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec v2.4b stmt");
            assert!(
                out.contains("queued"),
                "expected queued order for `{raw}`, got: {out}"
            );
        }

        let ext_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "extend_credit")
            .collect();
        assert_eq!(ext_orders.len(), 2);
        assert_eq!(
            ext_orders[0].params.get("debtor"),
            Some(&FieldValue::Entity(known_aid))
        );
        assert_eq!(ext_orders[0].params.get("limit"), Some(&FieldValue::Float(500.0)));
        assert_eq!(ext_orders[0].params.get("rate"), Some(&FieldValue::Float(0.05)));
        assert_eq!(
            ext_orders[1].params.get("debtor"),
            Some(&FieldValue::Entity(known_aid))
        );
        assert_eq!(ext_orders[1].params.get("limit"), Some(&FieldValue::Float(750.0)));
        assert!(ext_orders[1].params.get("rate").is_none());

        let call_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "call_loan")
            .collect();
        assert_eq!(call_orders.len(), 2);
        for co in call_orders {
            assert_eq!(co.params.get("debtor"), Some(&FieldValue::Entity(known_aid)));
        }

        let settle_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "settle_clearing")
            .collect();
        assert_eq!(settle_orders.len(), 2);
        for so in settle_orders {
            assert_eq!(so.params.get("partner"), Some(&FieldValue::Entity(known_aid)));
        }
    }

    #[test]
    fn siltlang_v24c_economic_policy_and_license_blueprint() {
        let (state, bundle) =
            AppState::bootstrap("v24c_siltlang_unit", 42, None, 1000, true).expect("bootstrap");
        let actors: Vec<ActorId> = bundle.actors.values().map(|a| a.actor_id).collect();
        let aid = actors[0];
        let other_aid = actors[1];
        let mut rt = state.inner.try_write().unwrap();
        rt.wakeup_cfg.decree_bandwidth_per_season = 40;

        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let other_rid = rt.engine.world.graph.actor_regions(other_aid)[0];

        // 1. Economic standing policy: `p:coal_guard @r[own & coal < 30] -> prospect`
        rt.engine
            .world
            .region_inventories
            .entry(own_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Coal, 8);

        let pol_stmt = parse_siltlang_stmt("p:coal_guard @r[own & coal < 30] -> prospect")
            .expect("parse p:coal_guard");
        let pol_out = exec_stmt(&mut rt, aid, pol_stmt).expect("exec p:coal_guard");
        assert!(
            pol_out.contains("policy 'coal_guard' installed"),
            "expected coal_guard installed, got: {pol_out}"
        );
        let pols = rt.engine.world.policies.get(&aid).expect("policy stored");
        assert!(
            pols.iter().any(|p| p.ast.name == "coal_guard"
                && p.ast.actions.iter().any(|a| a.name == "prospect")),
            "expected coal_guard policy with prospect action"
        );

        // Step 1 tick: PolicyV1 publishes stocks.coal into actor ledger & Phase 7 fires coal_guard
        rt.engine.step_n(1);
        assert!(
            rt.engine.world.policy_traces.iter().any(|t| {
                t.actor_id == aid && t.rule_name == "coal_guard" && t.outcome == "fired"
            }),
            "expected coal_guard policy to fire when stocks.coal < 30"
        );
        assert!(
            rt.engine.world.pending_orders.iter().any(|o| {
                o.actor_id == aid
                    && o.verb == "prospect"
                    && o.params.get("region") == Some(&FieldValue::Entity(own_rid))
            }),
            "expected coal_guard to enqueue a prospect order for {own_rid}"
        );

        // 2. Seed first contact, licensee coin, and owned blueprint #1 for license_blueprint
        rt.engine.world.record_first_contact(
            aid,
            other_aid,
            1,
            64,
            64,
            other_rid,
            "Licensing contact".into(),
        );
        rt.engine.world.record_region_discovery(aid, other_rid);
        rt.engine
            .world
            .currencies
            .entry(other_aid)
            .or_insert_with(|| CurrencyState::new(other_aid, format!("C{}", other_aid.0)))
            .treasury_coin = 800.0;
        rt.engine.world.tech_blueprints.clear();
        rt.engine.world.tech_blueprints.push(TechBlueprint {
            id: 1,
            code: "edge_tool:iron".into(),
            name: "Tempered Iron Edge".into(),
            domain: TechDomain::Toolcraft,
            couplers: vec![Coupler::EdgeTool {
                mat: MaterialKind::Iron,
            }],
            inventor_person_id: None,
            inventor_name: "Master Smith".into(),
            origin_region_id: own_rid,
            origin_actor_id: Some(aid),
            discovered_tick: 1,
            minted_skill_id: 0,
            minted_skill_name: "Iron Toolcraft".into(),
            power_watts: 0,
            grid_watts: 0,
            efficiency_pct: 80,
            reliability_pct: 90,
            rolling_factor_x10: 10,
            adopted_workplaces: 1,
            codex_archive_id: None,
            known_by_actors: vec![aid],
        });

        // 3. Exercise positional, alias, keyword, and @tech selector forms of license_blueprint
        let prog = format!(
            concat!(
                "! license_blueprint(1, {other_aid}, 200); ",
                "! license(1, {other_aid}); ",
                "! license_blueprint(bp_id=1, to={other_aid}, price=180); ",
                "! license_blueprint(blueprint_id=1, to_actor={other_aid}); ",
                "! license_blueprint(id=1, target={other_aid}, price=250); ",
                "@tech[id=1] ! license_blueprint({other_aid}, 200)"
            ),
            other_aid = other_aid,
        );
        for raw in split_statements(&prog) {
            let stmt = parse_siltlang_stmt(raw).expect("parse v24c license stmt");
            let out = exec_stmt(&mut rt, aid, stmt).expect("exec v24c license stmt");
            assert!(
                out.contains("license_blueprint") && out.contains("queued"),
                "expected queued license_blueprint for `{raw}`, got: {out}"
            );
        }

        let lic_orders: Vec<_> = rt
            .engine
            .world
            .pending_orders
            .iter()
            .filter(|o| o.verb == "license_blueprint")
            .collect();
        assert_eq!(lic_orders.len(), 6, "expected 6 queued license_blueprint orders");
        assert_eq!(lic_orders[0].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[0].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert_eq!(lic_orders[0].params.get("price"), Some(&FieldValue::Float(200.0)));

        assert_eq!(lic_orders[1].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[1].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert!(lic_orders[1].params.get("price").is_none());

        assert_eq!(lic_orders[2].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[2].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert_eq!(lic_orders[2].params.get("price"), Some(&FieldValue::Float(180.0)));

        assert_eq!(lic_orders[3].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[3].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert!(lic_orders[3].params.get("price").is_none());

        assert_eq!(lic_orders[4].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[4].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert_eq!(lic_orders[4].params.get("price"), Some(&FieldValue::Float(250.0)));

        assert_eq!(lic_orders[5].params.get("blueprint_id"), Some(&FieldValue::Int(1)));
        assert_eq!(
            lic_orders[5].params.get("to_actor"),
            Some(&FieldValue::Entity(other_aid))
        );
        assert_eq!(lic_orders[5].params.get("price"), Some(&FieldValue::Float(200.0)));

        // 4. Execute the @tech[id=1] license_blueprint order end-to-end through TechV2Module
        let last_lic = rt
            .engine
            .world
            .pending_orders
            .iter()
            .rfind(|o| o.verb == "license_blueprint")
            .cloned()
            .expect("last license_blueprint order");
        rt.engine
            .world
            .pending_orders
            .retain(|o| o.verb != "license_blueprint");
        rt.engine.world.pending_orders.push(last_lic);
        rt.engine.step_n(1);

        assert!(
            rt.engine.world.tech_blueprints[0]
                .known_by_actors
                .contains(&other_aid),
            "expected licensee {other_aid} to receive blueprint #1"
        );
        assert!(
            rt.engine.bus.history.iter().any(|ev| {
                ev.payload.get("kind").and_then(|v| v.as_str()) == Some("blueprint_licensed")
                    && ev.payload.get("blueprint_id").and_then(|v| v.as_u64()) == Some(1)
            }),
            "expected blueprint_licensed chronicle event after stepping license_blueprint order"
        );
    }

    #[test]
    fn fsm_set_rejects_invalid_action_verbs_and_unknown_metrics_and_accepts_caretaker_fsm() {
        let (state, bundle) =
            AppState::bootstrap("fsm_validate_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();

        // 1. Invalid action verb must be rejected without installing or consuming decree budget
        let bad_verb_stmt = parse_siltlang_stmt(
            "fsm:broken @r[own] init=CALM :: CALM: food_d<20 -> bogus_magic_verb() => ALERT",
        )
        .expect("parse invalid-verb fsm");
        let err = exec_stmt(&mut rt, aid, bad_verb_stmt)
            .expect_err("FsmSet with invalid action verb must fail validation");
        assert!(
            err.contains("fsm_validation_error") && err.contains("bogus_magic_verb"),
            "unexpected error message: {err}"
        );
        assert!(
            rt.engine.world.actor_fsms.get(&aid).map(|v| v.is_empty()).unwrap_or(true),
            "invalid FSM must not be installed"
        );
        assert_eq!(
            rt.wake_trackers.get(&aid).map(|t| t.decrees_used_season).unwrap_or(0),
            0,
            "invalid FSM must not consume decree budget"
        );

        // 2. Unknown condition metric must also be rejected
        let bad_metric_stmt = parse_siltlang_stmt(
            "fsm:bad_metric @r[own] init=CALM :: CALM: fake_nonexistent_metric>5 -> ration(0.8) => ALERT",
        )
        .expect("parse unknown-metric fsm");
        let err_m = exec_stmt(&mut rt, aid, bad_metric_stmt)
            .expect_err("FsmSet with unknown metric must fail validation");
        assert!(
            err_m.contains("fsm_validation_error") && err_m.contains("fake_nonexistent_metric"),
            "unexpected metric error: {err_m}"
        );

        // 3. Valid caretaker FSM using healers/quarantine/festival/plant_reeds installs cleanly
        let good_fsm = parse_siltlang_stmt(
            "fsm:civic @r[own] init=CALM :: CALM: sick>2 -> healers(), quarantine() => CARE :: CARE: sick==0 -> festival(), plant_reeds() => CALM",
        )
        .expect("parse caretaker fsm");
        let ok_msg = exec_stmt(&mut rt, aid, good_fsm).expect("valid caretaker FSM should install");
        assert!(ok_msg.contains("fsm 'civic' installed"), "got: {ok_msg}");
    }

    #[test]
    fn policy_dispute_currency_and_mastery_collections_return_real_rows() {
        let (state, bundle) =
            AppState::bootstrap("pass1_collections_unit", 42, None, 1000, true).expect("bootstrap");
        let mut actors = bundle.actors.values();
        let aid = actors.next().unwrap().actor_id;
        let rival_aid = actors.next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();
        let own_rid = rt.engine.world.graph.actor_regions(aid)[0];
        let rival_rid = rt.engine.world.graph.actor_regions(rival_aid)[0];

        // Install a standing policy so @policy returns a real row
        let pol_stmt = parse_siltlang_stmt(
            "p:civic_healers prio=20 cd=10 @r[own & sick>2] -> healers(), festival()",
        )
        .expect("parse caretaker policy");
        let pol_out = exec_stmt(&mut rt, aid, pol_stmt).expect("install caretaker policy");
        assert!(pol_out.contains("policy 'civic_healers' installed"));

        let q_pol = exec_stmt(&mut rt, aid, parse_siltlang_stmt("@policy").unwrap())
            .expect("exec @policy");
        assert_eq!(
            q_pol.lines().next().unwrap_or(""),
            "name\tpriority\tcooldown\tcreated\tsource"
        );
        assert!(q_pol.contains("civic_healers"), "expected policy row:\n{q_pol}");

        // Seed a BorderDispute and verify @dispute returns real rows
        rt.engine.world.tick = 45;
        rt.engine.world.border_disputes.push(BorderDispute {
            id: 77,
            claim_a_id: 11,
            claim_b_id: 22,
            actor_a: aid,
            actor_b: rival_aid,
            x: 120,
            y: 124,
            overlap_tiles: 14,
            opened_tick: 30,
            tension_bonus: 18,
        });
        let q_disp = exec_stmt(&mut rt, aid, parse_siltlang_stmt("@dispute").unwrap())
            .expect("exec @dispute");
        assert_eq!(
            q_disp.lines().next().unwrap_or(""),
            "id\tactor_a\tactor_b\tclaim_a\tclaim_b\toverlap\ttension\tage\tx\ty"
        );
        assert!(
            q_disp.contains(&format!("77\t{aid}\t{rival_aid}\t11\t22\t14\t18\t15\t120\t124")),
            "expected dispute row:\n{q_disp}"
        );

        // Contact rival and verify @cur shows contacted rival currency too
        rt.engine.world.record_first_contact(
            aid,
            rival_aid,
            45,
            120,
            124,
            rival_rid,
            "Met in central valley".into(),
        );
        let q_cur =
            exec_stmt(&mut rt, aid, parse_siltlang_stmt("@cur[!own]{actor,treasury,fx}").unwrap())
                .expect("exec @cur[!own]");
        assert!(
            q_cur.contains(&rival_aid.to_string()),
            "expected contacted rival in @cur[!own]:\n{q_cur}"
        );

        // Seed citizen mastery and verify @mastery returns real rows for own_rid
        if let Some(sk_id) = rt
            .engine
            .world
            .skill_registry
            .find_by_code("metal_smelting")
            .map(|s| s.id)
        {
            if let Some(p) = rt
                .engine
                .world
                .people
                .iter_mut()
                .find(|p| p.alive && p.region_id == own_rid)
            {
                p.set_skill_level(sk_id, 64);
            }
        }
        let q_mast = exec_stmt(&mut rt, aid, parse_siltlang_stmt("@mastery[own]").unwrap())
            .expect("exec @mastery[own]");
        assert_eq!(
            q_mast.lines().next().unwrap_or(""),
            "region\tskill\tname\tpractitioners\tmax_lvl\tavg_lvl"
        );
        assert!(
            q_mast.contains("metal_smelting") && q_mast.contains("64"),
            "expected mastery row:\n{q_mast}"
        );
    }

    #[test]
    fn order_rejected_records_recent_outcome_alert_and_refunds_decree() {
        let (state, bundle) =
            AppState::bootstrap("order_reject_unit", 42, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();

        let (used_before, _) = rt.consume_decree_budget(aid).expect("consume decree");
        assert_eq!(used_before, 1);

        // Submit an unknown verb order that will be rejected by kernel on the next tick
        let oid = rt
            .engine
            .submit_order(aid, "nonexistent_test_verb", BTreeMap::new());
        rt.register_decree_order(aid, oid);
        rt.step_one_tick_locked();

        let ledger = rt.engine.world.ledgers.get(&aid).expect("actor ledger");
        let rec = ledger
            .recent_order_outcomes
            .iter()
            .rev()
            .find(|r| r.verb == "nonexistent_test_verb")
            .expect("rejected order should be recorded in recent_order_outcomes");
        assert!(!rec.accepted);
        assert!(rec.reason.contains("no module handles verb"));
        assert!(
            ledger.pending_alerts.iter().any(|a| a.tag == "order_rejected"),
            "rejected order should emit order_rejected WakeAlert"
        );
        let used_after = rt
            .wake_trackers
            .get(&aid)
            .map(|t| t.decrees_used_season)
            .unwrap_or(99);
        assert_eq!(
            used_after, 0,
            "rejected order should refund seasonal decree budget"
        );
    }

    #[test]
    fn decree_refund_skips_free_policy_and_archive_rejections() {
        let (state, bundle) =
            AppState::bootstrap("decree_refund_guard", 43, None, 1000, true).expect("bootstrap");
        let aid = bundle.actors.values().next().unwrap().actor_id;
        let mut rt = state.inner.try_write().unwrap();

        // Actor legitimately spends 2 seasonal decrees
        let (used1, _) = rt.consume_decree_budget(aid).expect("consume decree 1");
        let (used2, _) = rt.consume_decree_budget(aid).expect("consume decree 2");
        assert_eq!((used1, used2), (1, 2));

        // Free orders (policy_v1-queued, archive_write, send_courier) are NOT registered in decree_order_ids
        let _free_policy_oid = rt
            .engine
            .submit_order(aid, "prospect", BTreeMap::new()); // unregistered -> free policy order
        let _free_archive_oid = rt
            .engine
            .submit_order(aid, "archive_write", BTreeMap::new()); // missing site -> rejected
        let _free_courier_oid = rt
            .engine
            .submit_order(aid, "send_courier", BTreeMap::new()); // missing recipient -> rejected
        rt.step_one_tick_locked();

        let used_after_free = rt
            .wake_trackers
            .get(&aid)
            .map(|t| t.decrees_used_season)
            .unwrap_or(99);
        assert_eq!(
            used_after_free, 2,
            "rejecting free policy/archive/courier orders must NOT refund decrees_used_season"
        );

        // Now submit a registered decree-consuming order that gets rejected -> refunds exactly 1
        let (used3, _) = rt.consume_decree_budget(aid).expect("consume decree 3");
        assert_eq!(used3, 3);
        let bad_decree_oid = rt
            .engine
            .submit_order(aid, "nonexistent_decree_verb", BTreeMap::new());
        rt.register_decree_order(aid, bad_decree_oid);
        rt.step_one_tick_locked();

        let used_after_decree_reject = rt
            .wake_trackers
            .get(&aid)
            .map(|t| t.decrees_used_season)
            .unwrap_or(99);
        assert_eq!(
            used_after_decree_reject, 2,
            "rejecting a decree-consuming order must refund exactly that 1 decree"
        );
    }
}
