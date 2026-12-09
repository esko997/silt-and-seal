use crate::handlers_actor::parse_entity_id;
use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::{Courier, EntityLocation};

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer "))
}

async fn auth_gm(state: &AppState, headers: &HeaderMap) -> Result<(), (StatusCode, Json<ApiErrorBody>)> {
    let Some(tok) = bearer_token(headers) else {
        return Err((
            StatusCode::UNAUTHORIZED,
            Json(ApiErrorBody {
                code: "unauthorized".into(),
                message: "missing GM Bearer token".into(),
            }),
        ));
    };
    let rt = state.inner.read().await;
    if tok == rt.gm_token {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Json(ApiErrorBody {
                code: "forbidden".into(),
                message: "invalid GM token".into(),
            }),
        ))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AccessMode {
    Gm,
    Spectator,
}

impl AccessMode {
    fn as_str(self) -> &'static str {
        match self {
            AccessMode::Gm => "gm",
            AccessMode::Spectator => "spectator",
        }
    }
}

async fn auth_spectator_or_gm(
    state: &AppState,
    headers: &HeaderMap,
    query_tok: Option<&str>,
) -> Result<AccessMode, (StatusCode, Json<ApiErrorBody>)> {
    let provided = bearer_token(headers)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| query_tok.map(str::trim).filter(|s| !s.is_empty()));
    let rt = state.inner.read().await;
    match provided {
        Some(tok) if tok == rt.gm_token => Ok(AccessMode::Gm),
        Some(tok) if !rt.spectator_token.is_empty() && tok == rt.spectator_token => {
            Ok(AccessMode::Spectator)
        }
        None if rt.public_spectator => Ok(AccessMode::Spectator),
        _ => Err((
            StatusCode::FORBIDDEN,
            Json(ApiErrorBody {
                code: "forbidden".into(),
                message: "invalid or missing spectator/GM token".into(),
            }),
        )),
    }
}

#[derive(Deserialize)]
pub struct TokenQuery {
    pub token: Option<String>,
}

#[derive(Serialize)]
pub struct SpectatorStateWithAccess {
    #[serde(flatten)]
    pub state: SpectatorStateResponse,
    pub access_mode: &'static str,
}

pub async fn get_state(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Result<Json<SpectatorStateWithAccess>, (StatusCode, Json<ApiErrorBody>)> {
    let mode = auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let actors = w
        .graph
        .actors
        .values()
        .map(|a| SpectatorActorInfo {
            id: a.id,
            name: a.name.clone(),
            actor_kind: a.actor_kind,
            active: a.active,
            region_count: w.graph.actor_regions(a.id).len(),
        })
        .collect();
    let recent_chronicle = rt
        .engine
        .bus
        .history
        .iter()
        .rev()
        .filter(|e| e.chronicle_tier >= ChronicleTier::Notable)
        .take(25)
        .cloned()
        .collect();

    Ok(Json(SpectatorStateWithAccess {
        state: SpectatorStateResponse {
            world_id: w.world_id.clone(),
            seed: w.seed,
            tick: w.tick,
            season: w.season(),
            paused: rt.paused,
            tick_ms: rt.tick_ms,
            state_hash: rt.engine.state_hash(),
            actors,
            region_count: w.graph.regions.len(),
            active_caravans: w.graph.caravans.values().filter(|c| c.active).count(),
            active_armies: w.graph.armies.values().filter(|a| a.active).count(),
            active_couriers: w.graph.couriers.values().filter(|c| c.active).count(),
            recent_chronicle,
        },
        access_mode: mode.as_str(),
    }))
}

#[derive(Deserialize)]
pub struct DiffQuery {
    pub actor: String,
    pub tick: Option<u64>,
    pub token: Option<String>,
}

pub async fn get_epistemic_diff(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<DiffQuery>,
) -> Result<Json<EpistemicDiffReport>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let aid = parse_entity_id(&q.actor).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_actor_id".into(),
                message: format!("invalid actor id '{}'", q.actor),
            }),
        )
    })?;
    let rt = state.inner.read().await;
    if let Some(req_tick) = q.tick {
        if req_tick != rt.engine.world.tick {
            if let Ok(Some(hist_world)) = rt.store.load_world_snapshot(req_tick) {
                let ledger = hist_world.ledgers.get(&aid).ok_or_else(|| {
                    (
                        StatusCode::NOT_FOUND,
                        Json(ApiErrorBody {
                            code: "not_found".into(),
                            message: format!("no ledger for actor {aid} at tick {req_tick}"),
                        }),
                    )
                })?;
                return Ok(Json(sim_core::compute_epistemic_diff(
                    hist_world.tick,
                    aid,
                    &hist_world.graph,
                    &hist_world.truth,
                    ledger,
                )));
            }
        }
    }
    let report = rt.engine.epistemic_diff(aid).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("no ledger for actor {aid}"),
            }),
        )
    })?;
    Ok(Json(report))
}

#[derive(Deserialize)]
pub struct CausalChainQuery {
    pub seq: Option<u64>,
    pub depth: Option<usize>,
    pub token: Option<String>,
}

fn resolve_entity_region(w: &sim_core::WorldState, id: EntityId) -> Option<RegionId> {
    if w.graph.regions.contains_key(&id) {
        return Some(id);
    }
    if let Some(s) = w.graph.sites.get(&id) {
        return Some(s.region_id);
    }
    if let Some(arc) = w.graph.archives.get(&id) {
        return Some(arc.region_id);
    }
    if let Some(est) = w.graph.estates.get(&id) {
        return Some(est.region_id);
    }
    if let Some(ch) = w.graph.characters.get(&id) {
        return Some(ch.location_region_id);
    }
    if let Some(army) = w.graph.armies.get(&id) {
        return Some(army.location.current_region());
    }
    if let Some(car) = w.graph.caravans.get(&id) {
        return Some(car.location.current_region());
    }
    if let Some(c) = w.graph.couriers.get(&id) {
        return Some(c.location.current_region());
    }
    if let Some(op) = w.graph.operatives.get(&id) {
        return Some(op.location.current_region());
    }
    if let Some(an) = w.graph.anomalies.get(&id) {
        return Some(an.region_id);
    }
    if let Some(rw) = w.graph.refugees.get(&id) {
        return Some(rw.location.current_region());
    }
    if let Some(route) = w.graph.routes.get(&id) {
        return Some(route.from_region);
    }
    if w.graph.actors.contains_key(&id) {
        return w
            .graph
            .actor_capital_region(id)
            .or_else(|| w.graph.actor_regions(id).into_iter().next());
    }
    None
}

fn resolve_event_location(w: &sim_core::WorldState, ev: &WorldEvent) -> (String, u16, u16) {
    let rid = resolve_entity_region(w, ev.primary_entity)
        .or_else(|| {
            ev.secondary_entities
                .iter()
                .find_map(|&id| resolve_entity_region(w, id))
        })
        .or_else(|| {
            payload_entity(&ev.payload, "region")
                .or_else(|| payload_entity(&ev.payload, "region_id"))
                .and_then(|id| resolve_entity_region(w, id))
        });

    let payload_xy = ev
        .payload
        .get("x")
        .and_then(|v| v.as_u64())
        .zip(ev.payload.get("y").and_then(|v| v.as_u64()))
        .map(|(x, y)| (x.min(u16::MAX as u64) as u16, y.min(u16::MAX as u64) as u16));

    if let Some(rid) = rid {
        if let Some(anchor) = w.worldmap.settlement_anchor(rid) {
            let (x, y) = payload_xy.unwrap_or((anchor.x, anchor.y));
            return (anchor.name.clone(), x, y);
        }
        let name = resolve_region_name(w, rid);
        let (x, y) = payload_xy.unwrap_or((w.worldmap.width / 2, w.worldmap.height / 2));
        return (name, x, y);
    }

    let name = resolve_region_name(w, ev.primary_entity);
    let (x, y) = payload_xy.unwrap_or((w.worldmap.width / 2, w.worldmap.height / 2));
    (name, x, y)
}

pub async fn get_causal_chain(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<CausalChainQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let history = &rt.engine.bus.history;
    let max_depth = q.depth.unwrap_or(5).min(8);

    let by_seq: std::collections::HashMap<u64, &WorldEvent> =
        history.iter().map(|ev| (ev.seq, ev)).collect();

    let root_seq = match q.seq {
        Some(seq) => {
            if !by_seq.contains_key(&seq) {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(ApiErrorBody {
                        code: "not_found".into(),
                        message: format!("no event with seq {seq}"),
                    }),
                ));
            }
            seq
        }
        None => {
            let fallback = history
                .iter()
                .rev()
                .find(|ev| ev.chronicle_tier >= ChronicleTier::Notable)
                .or_else(|| history.last());
            match fallback {
                Some(ev) => ev.seq,
                None => {
                    return Ok(Json(serde_json::json!({
                        "root_seq": serde_json::Value::Null,
                        "nodes": [],
                        "edges": [],
                    })));
                }
            }
        }
    };

    let mut depths: std::collections::BTreeMap<u64, i32> = std::collections::BTreeMap::new();
    let mut edges_set: std::collections::BTreeSet<(u64, u64)> = std::collections::BTreeSet::new();
    let mut queue: std::collections::VecDeque<(u64, usize)> = std::collections::VecDeque::new();

    depths.insert(root_seq, 0);
    queue.push_back((root_seq, 0));

    // Walk `caused_by` backwards up to `max_depth` hops (deduplicated BFS).
    while let Some((cur_seq, hops)) = queue.pop_front() {
        if hops >= max_depth {
            continue;
        }
        if let Some(&ev) = by_seq.get(&cur_seq) {
            for &parent_seq in &ev.caused_by {
                if by_seq.contains_key(&parent_seq) {
                    edges_set.insert((parent_seq, cur_seq));
                    if !depths.contains_key(&parent_seq) {
                        depths.insert(parent_seq, -((hops + 1) as i32));
                        queue.push_back((parent_seq, hops + 1));
                    }
                }
            }
        }
    }

    // Include direct forward children (1 hop where `child.caused_by.contains(&root_seq)`).
    for ev in history {
        if ev.seq != root_seq && ev.caused_by.contains(&root_seq) {
            edges_set.insert((root_seq, ev.seq));
            depths.entry(ev.seq).or_insert(1);
        }
    }

    let mut node_rows: Vec<(i32, u64, u64, serde_json::Value)> = Vec::with_capacity(depths.len());
    for (&seq, &depth) in &depths {
        let Some(&ev) = by_seq.get(&seq) else {
            continue;
        };
        let role = if seq == root_seq {
            "focus"
        } else if depth > 0 {
            "effect"
        } else {
            let has_included_parent = ev
                .caused_by
                .iter()
                .any(|p| *p != seq && depths.contains_key(p));
            if has_included_parent {
                "ancestor"
            } else {
                "root_cause"
            }
        };
        let (region_name, x, y) = resolve_event_location(w, ev);
        node_rows.push((
            depth,
            ev.tick,
            ev.seq,
            serde_json::json!({
                "seq": ev.seq,
                "tick": ev.tick,
                "kind": ev.kind,
                "module": ev.source_module,
                "tier": ev.chronicle_tier,
                "narration": narrate_event(w, ev),
                "primary_entity": ev.primary_entity,
                "region_name": region_name,
                "x": x,
                "y": y,
                "role": role,
                "depth": depth,
                "caused_by": ev.caused_by,
            }),
        ));
    }
    node_rows.sort_by_key(|(depth, tick, seq, _)| (*depth, *tick, *seq));
    let nodes: Vec<serde_json::Value> = node_rows.into_iter().map(|(_, _, _, v)| v).collect();

    let edges: Vec<serde_json::Value> = edges_set
        .into_iter()
        .map(|(from, to)| serde_json::json!({ "from": from, "to": to }))
        .collect();

    Ok(Json(serde_json::json!({
        "root_seq": root_seq,
        "nodes": nodes,
        "edges": edges,
    })))
}

#[derive(Deserialize)]
pub struct EpistemicLensQuery {
    pub actor: Option<String>,
    pub token: Option<String>,
}

pub async fn get_epistemic_lens(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<EpistemicLensQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;

    let aid = match q.actor.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let parsed = parse_entity_id(raw).ok_or_else(|| {
                (
                    StatusCode::BAD_REQUEST,
                    Json(ApiErrorBody {
                        code: "bad_actor_id".into(),
                        message: format!("invalid actor id '{raw}'"),
                    }),
                )
            })?;
            if !w.graph.actors.contains_key(&parsed) {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(ApiErrorBody {
                        code: "not_found".into(),
                        message: format!("no actor with id {parsed}"),
                    }),
                ));
            }
            parsed
        }
        None => w
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .or_else(|| w.graph.actors.values().find(|a| a.active))
            .or_else(|| w.graph.actors.values().next())
            .map(|a| a.id)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    Json(ApiErrorBody {
                        code: "not_found".into(),
                        message: "no actors available in world".into(),
                    }),
                )
            })?,
    };

    let actor_name = resolve_actor_name(w, aid);

    // 1. Known actors: self + known_actors_by_actor + first_contacts partners.
    let mut known_actor_set: std::collections::BTreeSet<ActorId> =
        std::collections::BTreeSet::new();
    known_actor_set.insert(aid);
    if let Some(known) = w.known_actors_by_actor.get(&aid) {
        for &other in known {
            known_actor_set.insert(other);
        }
    }
    for fc in &w.first_contacts {
        if fc.actor_a == aid {
            known_actor_set.insert(fc.actor_b);
        } else if fc.actor_b == aid {
            known_actor_set.insert(fc.actor_a);
        }
    }

    // 2. Known seams: durable known_seams_by_actor + seams claimed by this actor.
    let mut known_seam_set: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    if let Some(seams) = w.known_seams_by_actor.get(&aid) {
        for &sid in seams {
            known_seam_set.insert(sid);
        }
    }
    for seam in &w.worldmap.seams {
        if seam.claimed_by_actor == Some(aid) {
            known_seam_set.insert(seam.id);
        }
    }

    // 3. Owned and known regions.
    let owned_regions: std::collections::BTreeSet<RegionId> =
        w.graph.actor_regions(aid).into_iter().collect();
    let mut known_region_set: std::collections::BTreeSet<RegionId> = owned_regions.clone();
    if let Some(known_regs) = w.known_regions_by_actor.get(&aid) {
        for &rid in known_regs {
            known_region_set.insert(rid);
        }
    }
    for fc in &w.first_contacts {
        if fc.actor_a == aid || fc.actor_b == aid {
            known_region_set.insert(fc.discovered_region_id);
        }
    }
    for &other_aid in &known_actor_set {
        for rid in w.graph.actor_regions(other_aid) {
            known_region_set.insert(rid);
        }
    }

    // 4. Vision bubbles for the 3D parchment fog mask.
    let mut vision_bubbles: Vec<serde_json::Value> = Vec::new();
    for s in &w.worldmap.settlements {
        let is_owned = owned_regions.contains(&s.region_id)
            || w.graph
                .region_controller
                .get(&s.region_id)
                .copied()
                .flatten()
                == Some(aid);
        if is_owned {
            vision_bubbles.push(serde_json::json!({
                "x": s.x,
                "y": s.y,
                "radius": 38,
                "kind": "settlement",
            }));
        }
    }

    let own_claims: Vec<(i32, i32, i32)> = w
        .land_claims
        .iter()
        .filter(|lc| lc.actor_id == aid)
        .map(|lc| {
            let radius = lc.radius as u16 + 16;
            vision_bubbles.push(serde_json::json!({
                "x": lc.x,
                "y": lc.y,
                "radius": radius,
                "kind": "land_claim",
            }));
            (lc.x as i32, lc.y as i32, radius as i32)
        })
        .collect();

    let active_scouts: Vec<(i32, i32)> = w
        .scout_parties
        .iter()
        .filter(|sp| sp.actor_id == aid && sp.status != "completed")
        .map(|sp| {
            let sx = sp.x.round().clamp(0.0, u16::MAX as f32) as u16;
            let sy = sp.y.round().clamp(0.0, u16::MAX as f32) as u16;
            vision_bubbles.push(serde_json::json!({
                "x": sx,
                "y": sy,
                "radius": 22,
                "kind": "scout",
            }));
            (sx as i32, sy as i32)
        })
        .collect();

    let known_seam_coords: Vec<(i32, i32)> = w
        .worldmap
        .seams
        .iter()
        .filter(|seam| known_seam_set.contains(&seam.id))
        .map(|seam| {
            vision_bubbles.push(serde_json::json!({
                "x": seam.x,
                "y": seam.y,
                "radius": 14,
                "kind": "seam",
            }));
            (seam.x as i32, seam.y as i32)
        })
        .collect();

    // Regions near claimed land, active scouts, or known seams are also known.
    for s in &w.worldmap.settlements {
        if known_region_set.contains(&s.region_id) {
            continue;
        }
        let sx = s.x as i32;
        let sy = s.y as i32;
        let near_claim = own_claims
            .iter()
            .any(|&(cx, cy, r)| (sx - cx).pow(2) + (sy - cy).pow(2) <= r * r);
        let near_scout = active_scouts
            .iter()
            .any(|&(cx, cy)| (sx - cx).pow(2) + (sy - cy).pow(2) <= 22 * 22);
        let near_seam = known_seam_coords
            .iter()
            .any(|&(cx, cy)| (sx - cx).pow(2) + (sy - cy).pow(2) <= 14 * 14);
        if near_claim || near_scout || near_seam {
            known_region_set.insert(s.region_id);
        }
    }

    // 5. Per-settlement epistemic projection & deception detection.
    let ledger = w.ledgers.get(&aid);
    let mut regions_out: Vec<serde_json::Value> = Vec::with_capacity(w.worldmap.settlements.len());
    for s in &w.worldmap.settlements {
        let rid = s.region_id;
        let owned = owned_regions.contains(&rid)
            || w.graph.region_controller.get(&rid).copied().flatten() == Some(aid);
        let visible = owned || known_region_set.contains(&rid);

        let mut deceptions: Vec<serde_json::Value> = Vec::new();
        let mut stale_ticks: u64 = 0;

        if let Some(led) = ledger {
            let mut entity_ids: Vec<EntityId> = vec![rid];
            if let Some(reg) = w.graph.regions.get(&rid) {
                entity_ids.extend(reg.site_ids.iter().copied());
            }
            for eid in entity_ids {
                if let Some(belief) = led.entities.get(&eid) {
                    for (field, rec) in &belief.fields {
                        let age = rec.age_ticks(w.tick);
                        if age > stale_ticks {
                            stale_ticks = age;
                        }
                        if let Some(trace) = &rec.deception_trace {
                            let truth_val = w
                                .truth
                                .get_measured(eid, field)
                                .unwrap_or(&trace.true_value_at_obs);
                            deceptions.push(serde_json::json!({
                                "field": field,
                                "believed_value": fmt_fv(&rec.value),
                                "truth_value": fmt_fv(truth_val),
                                "reason": trace.motive,
                                "stale_ticks": age,
                                "summary": trace.summary,
                            }));
                        }
                    }
                }
            }
        }

        let deceived = !deceptions.is_empty();
        regions_out.push(serde_json::json!({
            "region_id": rid,
            "name": s.name,
            "x": s.x,
            "y": s.y,
            "owned": owned,
            "visible": visible,
            "deceived": deceived,
            "deceptions": deceptions,
            "stale_ticks": stale_ticks,
        }));
    }

    let known_actor_ids: Vec<u64> = known_actor_set.into_iter().map(|id| id.0).collect();
    let known_region_ids: Vec<u64> = known_region_set.into_iter().map(|id| id.0).collect();
    let known_seam_ids: Vec<u32> = known_seam_set.into_iter().collect();

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "actor_id": aid,
        "actor_name": actor_name,
        "known_actor_ids": known_actor_ids,
        "known_region_ids": known_region_ids,
        "known_seam_ids": known_seam_ids,
        "vision_bubbles": vision_bubbles,
        "regions": regions_out,
    })))
}

pub async fn get_all_couriers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Result<Json<Vec<Courier>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let list = rt.engine.world.graph.couriers.values().cloned().collect();
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct LimitQuery {
    pub limit: Option<usize>,
    pub token: Option<String>,
}

pub async fn get_thoughts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LimitQuery>,
) -> Result<Json<Vec<ThoughtRecord>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let list = rt.store.list_thoughts(q.limit.unwrap_or(50)).unwrap_or_default();
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct SiltLangLibraryQuery {
    pub scope: Option<String>,
    pub world_id: Option<String>,
    pub kind: Option<String>,
    pub model: Option<String>,
    pub only_errors: Option<bool>,
    pub q: Option<String>,
    pub limit: Option<usize>,
    pub token: Option<String>,
}

/// Cross-civilization / cross-experiment SiltLang program library & error analytics
/// (`GET /v1/spectator/siltlang-library`).
pub async fn get_siltlang_library(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SiltLangLibraryQuery>,
) -> Result<Json<sim_core::SiltLangLibraryResponse>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    crate::handlers_siltlang::sync_live_siltlang_triggers(&rt, state.siltlang_library.as_deref());

    let req_scope = q
        .scope
        .as_deref()
        .unwrap_or("global")
        .trim()
        .to_ascii_lowercase();
    let use_world_scope = req_scope == "world" || state.siltlang_library.is_none();

    let filter = sim_core::SiltLangLibraryFilter {
        world_id: if req_scope == "world" {
            Some(rt.engine.world.world_id.clone())
        } else {
            q.world_id.filter(|s| !s.trim().is_empty())
        },
        kind: q.kind,
        model: q.model,
        only_errors: q.only_errors.unwrap_or(false),
        query: q.q,
        limit: q.limit.unwrap_or(200),
    };

    let res = if use_world_scope {
        rt.store.query_library(&filter, "world")
    } else {
        state
            .siltlang_library
            .as_ref()
            .unwrap()
            .query_library(&filter, "global")
    };

    match res {
        Ok(resp) => Ok(Json(resp)),
        Err(err) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiErrorBody {
                code: "db_error".into(),
                message: err,
            }),
        )),
    }
}

#[derive(Serialize)]
pub struct NarratedEvent {
    #[serde(flatten)]
    pub event: WorldEvent,
    pub narration: String,
}

#[derive(Deserialize)]
pub struct ChronicleQuery {
    pub limit: Option<usize>,
    pub token: Option<String>,
}

pub async fn get_chronicle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LimitQuery>,
) -> Result<Json<Vec<NarratedEvent>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let limit = q.limit.unwrap_or(100);
    let mut list: Vec<NarratedEvent> = rt
        .engine
        .bus
        .history
        .iter()
        .rev()
        .filter(|e| e.chronicle_tier >= ChronicleTier::Minor)
        .take(limit)
        .map(|e| NarratedEvent {
            narration: narrate_event(w, e),
            event: e.clone(),
        })
        .collect();
    list.reverse();
    Ok(Json(list))
}

pub async fn get_chronicle_dispatches(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ChronicleQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let limit = q.limit.unwrap_or(20).clamp(1, 200);
    let dispatches = rt.store.list_chronicle_dispatches(limit).unwrap_or_default();
    Ok(Json(serde_json::json!({ "dispatches": dispatches })))
}

pub async fn post_gm_chronicle_dispatch(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ChronicleDispatchRequest>,
) -> Result<Json<ChronicleDispatch>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rt = state.inner.read().await;
    let dispatch = rt.store.record_chronicle_dispatch(&req).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiErrorBody {
                code: "db_error".into(),
                message: format!("failed to persist chronicle dispatch: {e}"),
            }),
        )
    })?;
    let _ = rt.spectator_tx.send(
        serde_json::json!({
            "type": "chronicle_dispatch",
            "dispatch": dispatch,
        })
        .to_string(),
    );
    Ok(Json(dispatch))
}

fn parse_json_entity_id(v: &serde_json::Value) -> Option<EntityId> {
    if let Some(n) = v.as_u64() {
        return Some(EntityId(n));
    }
    if let Some(s) = v.as_str() {
        return parse_entity_id(s);
    }
    None
}

#[derive(Debug, Deserialize)]
pub struct GmPetitionRequest {
    pub region_id: serde_json::Value,
    #[serde(default)]
    pub target_actor_id: Option<serde_json::Value>,
    pub faction_role: String,
    pub author_name: String,
    pub title: String,
    pub demand_kind: String,
    pub body: String,
}

/// Phase 4 (A2): GM-authenticated endpoint delivering a domestic institutional petition to a sovereign.
pub async fn post_gm_petition(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GmPetitionRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let Some(region_id) = parse_json_entity_id(&req.region_id) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_region_id".into(),
                message: "invalid region_id (use integer or eN)".into(),
            }),
        ));
    };

    let mut rt = state.inner.write().await;
    if !rt.engine.world.graph.regions.contains_key(&region_id) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "unknown_region".into(),
                message: format!("unknown region_id {region_id}"),
            }),
        ));
    }

    let target_actor_id = if let Some(ref raw_target) = req.target_actor_id {
        let Some(aid) = parse_json_entity_id(raw_target) else {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody {
                    code: "bad_actor_id".into(),
                    message: "invalid target_actor_id (use integer or eN)".into(),
                }),
            ));
        };
        if !rt.engine.world.graph.actors.contains_key(&aid) {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody {
                    code: "unknown_actor".into(),
                    message: format!("unknown target_actor_id {aid}"),
                }),
            ));
        }
        aid
    } else {
        let Some(owner) = rt
            .engine
            .world
            .graph
            .region_controller
            .get(&region_id)
            .copied()
            .flatten()
        else {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody {
                    code: "unowned_region".into(),
                    message: format!(
                        "region {region_id} has no owner; supply target_actor_id explicitly"
                    ),
                }),
            ));
        };
        owner
    };

    let title: String = req.title.trim().chars().take(96).collect();
    let body: String = req.body.trim().chars().take(600).collect();
    if title.is_empty() || body.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "empty_petition".into(),
                message: "petition title and body must be non-empty".into(),
            }),
        ));
    }
    let faction_role: String = {
        let s: String = req.faction_role.trim().chars().take(48).collect();
        if s.is_empty() {
            "guild_council".into()
        } else {
            s
        }
    };
    let author_name: String = {
        let s: String = req.author_name.trim().chars().take(48).collect();
        if s.is_empty() {
            "Petitioner".into()
        } else {
            s
        }
    };
    let demand_kind: String = {
        let s: String = req.demand_kind.trim().chars().take(48).collect();
        if s.is_empty() {
            "grievance".into()
        } else {
            s
        }
    };

    let tick = rt.engine.world.tick;
    let id = rt
        .engine
        .world
        .domestic_petitions
        .iter()
        .map(|p| p.id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let petition = DomesticPetition {
        id,
        tick,
        region_id,
        target_actor_id,
        faction_role: faction_role.clone(),
        author_name: author_name.clone(),
        title: title.clone(),
        demand_kind: demand_kind.clone(),
        body: body.clone(),
        acknowledged: false,
        sovereign_response: String::new(),
        response_tick: 0,
    };

    rt.engine.world.domestic_petitions.push(petition.clone());
    if rt.engine.world.domestic_petitions.len() > 48 {
        let excess = rt.engine.world.domestic_petitions.len() - 48;
        rt.engine.world.domestic_petitions.drain(0..excess);
    }

    let rname = resolve_region_name(&rt.engine.world, region_id);
    let summary = format!(
        "Domestic petition #{id} from {faction_role} '{author_name}' at {rname}: \"{title}\" ({demand_kind})"
    );
    rt.engine.bus.emit(
        tick,
        "gm",
        EventKind::GmInjection,
        region_id,
        vec![target_actor_id],
        serde_json::json!({
            "kind": "domestic_petition",
            "petition_id": id,
            "region_id": region_id,
            "target_actor_id": target_actor_id,
            "faction_role": faction_role,
            "author_name": author_name,
            "title": title,
            "demand_kind": demand_kind,
            "summary": summary,
        }),
        ChronicleTier::Notable,
    );
    let _ = rt.spectator_tx.send(
        serde_json::json!({
            "type": "domestic_petition",
            "petition": petition,
        })
        .to_string(),
    );

    Ok(Json(serde_json::json!({
        "ok": true,
        "petition": petition,
    })))
}

#[derive(Deserialize)]
pub struct WorldQuery {
    pub tick: Option<u64>,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct TownQuery {
    pub region: Option<String>,
    pub tick: Option<u64>,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct AsciiMapQuery {
    pub lens: Option<String>,
    pub actor: Option<String>,
    pub w: Option<usize>,
    pub h: Option<usize>,
    pub tick: Option<u64>,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct AsciiSiteQuery {
    pub region: String,
    pub actor: Option<String>,
    pub w: Option<usize>,
    pub h: Option<usize>,
    pub tick: Option<u64>,
    pub token: Option<String>,
}

pub async fn get_snapshots(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let ticks = rt.store.list_snapshot_ticks().unwrap_or_default();
    Ok(Json(serde_json::json!({
        "current_tick": rt.engine.world.tick,
        "ticks": ticks,
    })))
}

pub async fn get_ascii_map(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AsciiMapQuery>,
) -> Result<Json<sim_core::AsciiMapGrid>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let lens = q.lens.as_deref().unwrap_or("terrain");
    let actor = q.actor.as_deref().and_then(parse_entity_id);
    let width = q.w.unwrap_or(96);
    let height = q.h.unwrap_or(40);

    if let Some(req_tick) = q.tick {
        if req_tick != rt.engine.world.tick {
            if let Ok(Some(hist_world)) = rt.store.load_world_snapshot(req_tick) {
                return Ok(Json(sim_core::render_ascii_world(
                    &hist_world,
                    width,
                    height,
                    lens,
                    actor,
                )));
            }
        }
    }

    Ok(Json(sim_core::render_ascii_world(
        &rt.engine.world,
        width,
        height,
        lens,
        actor,
    )))
}

pub async fn get_ascii_site(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AsciiSiteQuery>,
) -> Result<Json<sim_core::AsciiMapGrid>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rid = parse_entity_id(&q.region).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_region_id".into(),
                message: format!("invalid region id '{}'", q.region),
            }),
        )
    })?;
    let actor = q.actor.as_deref().and_then(parse_entity_id);
    let width = q.w.unwrap_or(72);
    let height = q.h.unwrap_or(28);

    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    if !w.graph.regions.contains_key(&rid) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("region {rid} not found"),
            }),
        ));
    }

    Ok(Json(sim_core::render_ascii_site(w, rid, width, height, actor)))
}

fn fmt_fv(fv: &FieldValue) -> String {
    match fv {
        FieldValue::Int(i) => i.to_string(),
        FieldValue::Float(f) => format!("{f:.2}"),
        FieldValue::Bool(b) => b.to_string(),
        FieldValue::Text(s) => s.clone(),
        FieldValue::Entity(id) => id.to_string(),
        FieldValue::List(v) => v.join(","),
        FieldValue::Map(m) => format!("{} keys", m.len()),
    }
}

fn season_display(s: Season) -> &'static str {
    match s {
        Season::Dry => "Dry",
        Season::AlkaliWind => "Alkali Wind",
        Season::SporeRains => "Spore Rains",
        Season::StaticCold => "Static Cold",
    }
}

fn payload_entity(p: &serde_json::Value, key: &str) -> Option<EntityId> {
    let v = p.get(key)?;
    if let Some(n) = v.as_u64() {
        Some(EntityId(n))
    } else if let Some(s) = v.as_str() {
        parse_entity_id(s)
    } else {
        None
    }
}

fn payload_str_or_entity<F>(
    p: &serde_json::Value,
    keys: &[&str],
    resolve_id: F,
) -> Option<String>
where
    F: Fn(EntityId) -> String,
{
    for key in keys {
        if let Some(id) = payload_entity(p, key) {
            return Some(resolve_id(id));
        }
        if let Some(s) = p
            .get(*key)
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_string());
        }
    }
    None
}

fn latest_memories_json(c: &sim_core::Character) -> Vec<serde_json::Value> {
    let start = c.memories.len().saturating_sub(5);
    c.memories[start..]
        .iter()
        .map(|m| {
            serde_json::json!({
                "tick": m.tick,
                "kind": m.kind,
                "summary": m.summary,
            })
        })
        .collect()
}

fn latest_provenance_json(events: &[ProvenanceEvent], max_len: usize) -> Vec<serde_json::Value> {
    let start = events.len().saturating_sub(max_len);
    events[start..]
        .iter()
        .map(|ev| {
            serde_json::json!({
                "tick": ev.tick,
                "actor": ev.actor,
                "action": ev.action,
                "detail": ev.detail,
            })
        })
        .collect()
}

fn scar_kind_display(kind: sim_core::WorldScarKind) -> &'static str {
    match kind {
        sim_core::WorldScarKind::CollapsedAquifer => "Collapsed Aquifer",
        sim_core::WorldScarKind::SaltSinkhole => "Salt Sinkhole",
        sim_core::WorldScarKind::VitrifiedPass => "Vitrified Pass",
        sim_core::WorldScarKind::ScorchedScriptorium => "Scorched Scriptorium",
    }
}

fn char_has_vendetta(w: &sim_core::WorldState, char_id: CharacterId) -> bool {
    w.graph
        .relationships
        .iter()
        .any(|edge| edge.from == char_id && edge.kind == sim_core::RelationKind::Vendetta)
}

fn resolve_entity_name(w: &sim_core::WorldState, id: EntityId) -> String {
    if let Some(r) = w.graph.regions.get(&id) {
        return r.name.clone();
    }
    if let Some(a) = w.graph.actors.get(&id) {
        return a.name.clone();
    }
    if let Some(c) = w.graph.characters.get(&id) {
        return c.name.clone();
    }
    if let Some(a) = w.graph.armies.get(&id) {
        return a.name.clone();
    }
    if let Some(s) = w.graph.sites.get(&id) {
        return s.name.clone();
    }
    if let Some(r) = w.graph.routes.get(&id) {
        return r.name.clone();
    }
    if let Some(arc) = w.graph.archives.get(&id) {
        if let Some(s) = w.graph.sites.get(&arc.site_id) {
            return format!("{} Archive", s.name);
        }
        if let Some(r) = w.graph.regions.get(&arc.region_id) {
            return format!("{} Archive", r.name);
        }
    }
    id.to_string()
}

fn resolve_region_name(w: &sim_core::WorldState, id: EntityId) -> String {
    if let Some(r) = w.graph.regions.get(&id) {
        return r.name.clone();
    }
    if let Some(s) = w.graph.sites.get(&id) {
        if let Some(r) = w.graph.regions.get(&s.region_id) {
            return r.name.clone();
        }
    }
    if let Some(arc) = w.graph.archives.get(&id) {
        if let Some(r) = w.graph.regions.get(&arc.region_id) {
            return r.name.clone();
        }
    }
    resolve_entity_name(w, id)
}

fn resolve_actor_name(w: &sim_core::WorldState, id: EntityId) -> String {
    w.graph
        .actors
        .get(&id)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| resolve_entity_name(w, id))
}

fn resolve_char_name(w: &sim_core::WorldState, id: EntityId) -> String {
    w.graph
        .characters
        .get(&id)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| resolve_entity_name(w, id))
}

fn resolve_army_name(w: &sim_core::WorldState, id: EntityId) -> String {
    w.graph
        .armies
        .get(&id)
        .map(|a| a.name.clone())
        .unwrap_or_else(|| resolve_entity_name(w, id))
}

fn narrate_event(w: &sim_core::WorldState, ev: &WorldEvent) -> String {
    let p = &ev.payload;
    let prim = ev.primary_entity;
    let sec0 = ev.secondary_entities.first().copied();
    let sec1 = ev.secondary_entities.get(1).copied();

    match ev.kind {
        EventKind::LegendsMilestone => p
            .get("summary")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("Historic milestone at {}.", resolve_entity_name(w, prim))),
        EventKind::GmInjection => {
            let kind = p.get("kind").and_then(|v| v.as_str()).unwrap_or("event");
            let rname = resolve_region_name(w, prim);
            match p.get("text").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                Some(txt) => format!("GM intervention ({kind}) in {rname}: {txt}"),
                None => format!("GM intervention ({kind}) struck {rname}."),
            }
        }
        EventKind::HarvestProduced => {
            let rname = resolve_region_name(w, prim);
            let food = p.get("food").and_then(|v| v.as_i64()).unwrap_or(0);
            let water = p.get("water").and_then(|v| v.as_i64()).unwrap_or(0);
            format!("{rname} brought in a harvest ({food} food, {water} water).")
        }
        EventKind::HarvestFailed => {
            let rname = resolve_region_name(w, prim);
            format!("Harvest failed in {rname} (salinity/water stress).")
        }
        EventKind::AquiferShifted => {
            let rname = resolve_region_name(w, prim);
            if let Some(wt) = p.get("water_table").and_then(|v| v.as_f64()) {
                format!("Aquifer shifted beneath {rname} (water table now {wt:.2}).")
            } else {
                format!("Subsurface aquifer shifted beneath {rname}.")
            }
        }
        EventKind::SporeCloudDrifted => {
            let to_name = resolve_region_name(w, prim);
            let from_id = payload_entity(p, "from").or(sec0);
            match from_id {
                Some(fid) => format!(
                    "Amber spore cloud drifted from {} into {to_name}.",
                    resolve_region_name(w, fid)
                ),
                None => format!("Amber spore cloud drifted over {to_name}."),
            }
        }
        EventKind::StormFormed => {
            let rname = resolve_region_name(w, prim);
            if let Some(dur) = p.get("duration").and_then(|v| v.as_u64()) {
                format!("Glass storm formed over {rname} (expected {dur} ticks).")
            } else {
                format!("Glass storm formed over {rname}.")
            }
        }
        EventKind::InfrastructureWorn => {
            let sname = resolve_entity_name(w, prim);
            let rname = payload_entity(p, "region")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            format!("{sname} suffered severe structural wear in {rname}.")
        }
        EventKind::InfrastructureFailed => {
            let sname = p
                .get("site")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| resolve_entity_name(w, prim));
            let rname = payload_entity(p, "region")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            format!("CRITICAL: {sname} failed in {rname}!")
        }
        EventKind::ExperimentResolved => {
            let rname = resolve_region_name(w, prim);
            let aname = payload_entity(p, "actor")
                .or(sec0)
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Scholars".into());
            let res = p.get("result").and_then(|v| v.as_str()).unwrap_or("concluded");
            format!("{aname} concluded field experiment in {rname}: {res}.")
        }
        EventKind::CaravanDispatched => {
            let aname = payload_entity(p, "actor")
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "A sovereign".into());
            let from_name = payload_entity(p, "from")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "origin".into());
            let to_name = payload_entity(p, "to")
                .or(sec1)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "destination".into());
            format!("{aname} dispatched a supply caravan from {from_name} to {to_name}.")
        }
        EventKind::CaravanArrived => {
            let owner = payload_entity(p, "owner")
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Supply".into());
            let dest = payload_entity(p, "dest_region")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "destination".into());
            format!("{owner} caravan arrived safely at {dest}.")
        }
        EventKind::CaravanRaided => {
            let owner = payload_entity(p, "owner")
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "supply".into());
            let route = payload_entity(p, "route")
                .or(sec0)
                .map(|r| resolve_entity_name(w, r))
                .unwrap_or_else(|| "an overland route".into());
            format!("Raiders struck a {owner} caravan along {route}!")
        }
        EventKind::ArmyMoved => {
            let army = resolve_army_name(w, prim);
            let dest = payload_entity(p, "to")
                .or(payload_entity(p, "region"))
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "new ground".into());
            format!("{army} marched into {dest}.")
        }
        EventKind::ArmyForaged => {
            let rname = resolve_region_name(w, prim);
            let army = payload_entity(p, "army")
                .or(sec0)
                .map(|a| resolve_army_name(w, a))
                .unwrap_or_else(|| "An army".into());
            let owner = payload_entity(p, "owner").map(|a| resolve_actor_name(w, a));
            match owner {
                Some(o) => format!("{army} ({o}) foraged off {rname}'s local stores."),
                None => format!("{army} foraged off {rname}'s local stores."),
            }
        }
        EventKind::BattleResolved => {
            let rname = resolve_region_name(w, prim);
            let army = payload_entity(p, "army")
                .or(sec0)
                .map(|a| resolve_army_name(w, a))
                .unwrap_or_else(|| "Assailing troops".into());
            let owner = payload_entity(p, "owner")
                .map(|a| format!(" ({})", resolve_actor_name(w, a)))
                .unwrap_or_default();
            let losses = p.get("attacker_losses").and_then(|v| v.as_i64()).unwrap_or(0);
            let repulsed = p.get("repulsed").and_then(|v| v.as_bool()).unwrap_or(false);
            if repulsed {
                format!("Battle in {rname}: {army}{owner} was repulsed with {losses} casualties.")
            } else {
                format!("Battle resolved in {rname} involving {army}{owner} ({losses} casualties).")
            }
        }
        EventKind::RegionCaptured => {
            let rname = resolve_region_name(w, prim);
            let new_owner = payload_entity(p, "new_owner")
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "An invader".into());
            match payload_entity(p, "prev_owner") {
                Some(prev) => format!(
                    "CONQUEST: {new_owner} captured {rname} from {}!",
                    resolve_actor_name(w, prev)
                ),
                None => format!("CONQUEST: {new_owner} seized {rname}!"),
            }
        }
        EventKind::SkimCommitted => {
            let rname = resolve_region_name(w, prim);
            let gov = payload_entity(p, "governor")
                .or(sec0)
                .map(|c| resolve_char_name(w, c))
                .unwrap_or_else(|| "An official".into());
            let amt = p.get("amount").and_then(|v| v.as_i64()).unwrap_or(0);
            format!("Governor {gov} secretly skimmed {amt} food from {rname} granaries.")
        }
        EventKind::FailureHidden => {
            let rname = resolve_region_name(w, prim);
            let gov = payload_entity(p, "governor")
                .or(sec0)
                .map(|c| resolve_char_name(w, c))
                .unwrap_or_else(|| "An official".into());
            let rep = p.get("reported_unrest").and_then(|v| v.as_f64());
            let tru = p.get("true_unrest").and_then(|v| v.as_f64());
            match (rep, tru) {
                (Some(r), Some(t)) => format!(
                    "Governor {gov} concealed unrest in {rname} (reported {r:.2}, true {t:.2})."
                ),
                _ => format!("Governor {gov} falsified civic failure reports in {rname}."),
            }
        }
        EventKind::TariffEvaded => {
            let route = sec0
                .map(|r| resolve_entity_name(w, r))
                .unwrap_or_else(|| "a border route".into());
            let act = p.get("actual").and_then(|v| v.as_i64()).unwrap_or(0);
            let dec = p.get("declared").and_then(|v| v.as_i64()).unwrap_or(0);
            format!("Smugglers on {route} evaded salvage tariffs (declared {dec}, carried {act}).")
        }
        EventKind::UnrestSpike => {
            let rname = resolve_region_name(w, prim);
            if let Some(u) = p.get("unrest").and_then(|v| v.as_f64()) {
                format!("Civic unrest spiked in {rname} (now {u:.2})!")
            } else {
                format!("Civic unrest spiked across {rname}!")
            }
        }
        EventKind::HeresyEmerged => {
            let rname = resolve_region_name(w, prim);
            if let Some(h) = p.get("heresy_pressure").and_then(|v| v.as_f64()) {
                format!("Heterodox fervor emerged in {rname} (heresy pressure {h:.2}).")
            } else {
                format!("Heterodox fervor emerged in {rname}.")
            }
        }
        EventKind::CoupLaunched => {
            let rname = resolve_region_name(w, prim);
            let gov = p
                .get("conspirator")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| sec0.map(|c| resolve_char_name(w, c)))
                .unwrap_or_else(|| "A rebellious governor".into());
            format!("COUP in {rname}! Governor {gov} staged a domestic palace revolt.")
        }
        EventKind::SovereignExiled => {
            let aname = resolve_actor_name(w, prim);
            format!("FALL OF A REALM: {aname} lost its final hold and fled into exile!")
        }
        EventKind::OfficialPurged => {
            let victim = resolve_char_name(w, prim);
            let actor = sec0
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "The crown".into());
            let rname = sec1
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "the province".into());
            match payload_entity(p, "replacement") {
                Some(rep) => format!(
                    "{actor} purged {victim} in {rname} and appointed {}.",
                    resolve_char_name(w, rep)
                ),
                None => format!("{actor} purged {victim} from office in {rname}."),
            }
        }
        EventKind::DispatchSent => {
            let from = payload_entity(p, "from")
                .or(sec0)
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "A faction".into());
            let to = payload_entity(p, "to")
                .or(sec1)
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "another court".into());
            format!("{from} dispatched a sealed courier to {to}.")
        }
        EventKind::CourierIntercepted => {
            let spy = payload_entity(p, "interceptor")
                .or(sec1)
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Rival".into());
            let rname = payload_entity(p, "region")
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "the frontier".into());
            format!("{spy}'s operatives intercepted a courier passing through {rname}!")
        }
        EventKind::CourierAltered => {
            let spy = payload_entity(p, "interceptor")
                .or_else(|| payload_entity(p, "actor"))
                .or(sec1)
                .map(|a| resolve_actor_name(w, a));
            let rname = payload_entity(p, "region").map(|r| resolve_region_name(w, r));
            match (spy, rname) {
                (Some(s), Some(r)) => {
                    format!("{s}'s operatives altered a sealed courier in {r}!")
                }
                (Some(s), None) => format!("{s}'s operatives altered a sealed courier in transit!"),
                (None, Some(r)) => format!("Spies tampered with a sealed courier in {r}!"),
                (None, None) => "Spies altered a sealed diplomatic courier in transit!".into(),
            }
        }
        EventKind::CourierDelivered => {
            let sender = sec0
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "an envoy".into());
            let recip = sec1
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "the court".into());
            let subj = p
                .get("subject")
                .and_then(|v| v.as_str())
                .unwrap_or("sealed dispatch");
            format!("Courier from {sender} delivered \"{subj}\" to {recip}.")
        }
        EventKind::AuditDispatched => {
            let rname = resolve_region_name(w, prim);
            let actor = sec0
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "The crown".into());
            format!("{actor} dispatched an auditor to inspect {rname}.")
        }
        EventKind::AuditDiscrepancyFound => {
            let rname = resolve_region_name(w, prim);
            format!("Auditor uncovered falsified ledgers in {rname}!")
        }
        EventKind::AuditClean => {
            let rname = resolve_region_name(w, prim);
            format!("Audit of {rname} closed clean — ledgers matched physical stocks.")
        }
        EventKind::ContradictionDetected => {
            let rname = resolve_region_name(w, prim);
            let off = p.get("official").and_then(|v| v.as_i64());
            let obs = p.get("caravan_saw").and_then(|v| v.as_i64());
            match (off, obs) {
                (Some(o), Some(c)) => format!(
                    "Caravan contradicted {rname}'s official food ledger (reported {o}, saw {c})!"
                ),
                _ => format!("Field report contradicted {rname}'s official ledger!"),
            }
        }
        EventKind::ArchiveEntryWritten => {
            let actor = sec0
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Scribes".into());
            let site = sec1
                .map(|s| resolve_entity_name(w, s))
                .unwrap_or_else(|| resolve_entity_name(w, prim));
            let eid = p
                .get("entry_id")
                .and_then(|v| v.as_str())
                .unwrap_or("treatise");
            format!("{actor} inscribed archive entry '{eid}' at {site}.")
        }
        EventKind::ArchiveEntryDecayed => {
            let rname = sec0
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            let eid = p
                .get("entry_id")
                .and_then(|v| v.as_str())
                .unwrap_or("record");
            if let Some(cl) = p.get("clarity").and_then(|v| v.as_f64()) {
                format!(
                    "Archive entry '{eid}' in {rname} degraded to {:.0}% clarity.",
                    cl * 100.0
                )
            } else {
                format!("Archive entry '{eid}' in {rname} degraded from decay.")
            }
        }
        EventKind::ArchiveCaptured => {
            let rname = payload_entity(p, "region")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            let owner = payload_entity(p, "new_owner")
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Conquerors".into());
            format!("{owner} captured the archives of {rname}!")
        }
        EventKind::ArchiveBurned => {
            let rname = sec0
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            let eid = p
                .get("entry_id")
                .and_then(|v| v.as_str())
                .unwrap_or("treatise");
            let reason = p.get("reason").and_then(|v| v.as_str()).unwrap_or("purge");
            format!("ARCHIVE BURNED in {rname}! Entry '{eid}' was destroyed ({reason}).")
        }
        EventKind::ArchiveStolen => {
            let rname = resolve_region_name(w, prim);
            let thief = sec0
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "Rival".into());
            let eid = p
                .get("entry_id")
                .and_then(|v| v.as_str())
                .unwrap_or("treatise");
            format!("{thief}'s spies stole archive entry '{eid}' from {rname}!")
        }
        EventKind::RefugeeWaveSpawned => {
            let size = p.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            let prof = p
                .get("profession")
                .and_then(|v| v.as_str())
                .unwrap_or("migrant");
            let creed = p.get("creed").and_then(|v| v.as_str()).unwrap_or("mixed");
            let orig = payload_entity(p, "origin")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "homeland".into());
            let dest = payload_entity(p, "dest")
                .or(sec1)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "neighboring basin".into());
            format!("{size} {prof}s ({creed}) fled {orig} toward {dest}.")
        }
        EventKind::RefugeeArrived => {
            let size = p.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            let dest = payload_entity(p, "dest")
                .or(sec1)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "a refuge".into());
            format!("{size} refugees arrived and settled in {dest}.")
        }
        EventKind::CreedSchism => {
            let rname = payload_entity(p, "region")
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            let conv = p.get("converted").and_then(|v| v.as_i64()).unwrap_or(0);
            let creed = p
                .get("minority_creed")
                .and_then(|v| v.as_str())
                .unwrap_or("a new creed");
            format!("Creed schism in {rname}: {conv} locals converted to {creed}.")
        }
        EventKind::PriceSpike => {
            let rname = resolve_region_name(w, prim);
            let fp = p.get("food_price").and_then(|v| v.as_f64()).unwrap_or(0.0);
            format!("Food price spiked to ${fp:.2} in {rname}!")
        }
        EventKind::MerchantArbitrageDispatched => {
            let orig = payload_entity(p, "origin")
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "surplus market".into());
            let dest = payload_entity(p, "dest")
                .or(sec1)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "shortage market".into());
            format!("Free merchants sent an arbitrage caravan from {orig} to {dest}.")
        }
        EventKind::CurrencyDebased => {
            let aname = resolve_actor_name(w, prim);
            let code = p.get("code").and_then(|v| v.as_str()).unwrap_or("coin");
            let purity = p.get("purity").and_then(|v| v.as_f64()).unwrap_or(0.0);
            format!(
                "{aname} debased {code} currency (purity now {:.0}%).",
                purity * 100.0
            )
        }
        EventKind::DebtBorrowed => {
            let aname = resolve_actor_name(w, prim);
            let amt = p.get("amount").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let cred = sec0
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "basin".into());
            format!("{aname} borrowed {amt:.0} coin from {cred} Merchant Houses.")
        }
        EventKind::DebtRepaid => {
            let aname = resolve_actor_name(w, prim);
            let paid = p.get("paid").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let rem = p
                .get("remaining_debt")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            format!("{aname} repaid {paid:.0} coin of sovereign debt ({rem:.0} remaining).")
        }
        EventKind::DebtDefaulted => {
            let aname = resolve_actor_name(w, prim);
            let prin = p
                .get("defaulted_principal")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let until = p
                .get("credit_frozen_until")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            format!(
                "DEFAULT! {aname} defaulted on {prin:.0} coin of debt (credit frozen until t{until})."
            )
        }
        EventKind::ArmyMutinied => {
            let army_id = payload_entity(p, "army").unwrap_or(prim);
            let army = p
                .get("army_name")
                .or_else(|| p.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| resolve_army_name(w, army_id));
            let reg = payload_entity(p, "region")
                .or_else(|| {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| w.graph.regions.contains_key(id))
                })
                .or_else(|| w.graph.armies.get(&army_id).map(|a| a.location.current_region()))
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "the field".into());
            let reason_raw = p
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("unpaid wages");
            let reason = match reason_raw {
                "unpaid_bankruptcy" => "unpaid wages".to_string(),
                other => other.replace('_', " "),
            };
            format!("MUTINY! {army} dissolved over {reason} in {reg}.")
        }
        EventKind::ExileRevoltIncited => {
            let actor_id = payload_entity(p, "actor")
                .or_else(|| payload_entity(p, "exile"))
                .unwrap_or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        prim
                    } else {
                        sec0.unwrap_or(prim)
                    }
                });
            let reg_id = payload_entity(p, "region")
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let aname = resolve_actor_name(w, actor_id);
            let rname = resolve_region_name(w, reg_id);
            let reclaimed = p
                .get("reclaimed")
                .or_else(|| p.get("success"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if reclaimed {
                format!("Exiled {aname} incited a loyalist uprising and reclaimed {rname}!")
            } else {
                format!("Exiled {aname} incited a loyalist uprising in {rname}!")
            }
        }
        EventKind::ExileSanctuaryPetitioned => {
            let aname = resolve_actor_name(w, prim);
            let host = payload_entity(p, "host")
                .or_else(|| payload_entity(p, "target_actor"))
                .or_else(|| payload_entity(p, "patron"))
                .or_else(|| payload_entity(p, "to_actor"))
                .or(sec0)
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| "a rival court".into());
            format!("Exiled {aname} petitioned {host} for sanctuary and backing.")
        }
        EventKind::ActorAbdicated => {
            let aname = resolve_actor_name(w, prim);
            match p
                .get("epitaph")
                .and_then(|v| v.as_str())
                .filter(|s| !s.trim().is_empty())
            {
                Some(ep) => format!("{aname} abdicated and passed into history: \"{ep}\""),
                None => format!("{aname} abdicated and passed into history."),
            }
        }
        EventKind::StashSeized => {
            let amt = p
                .get("food_seized")
                .or_else(|| p.get("amount"))
                .or_else(|| p.get("food"))
                .or_else(|| p.get("seized_food"))
                .or_else(|| p.get("stash"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let gov = p
                .get("governor_name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| {
                    payload_entity(p, "governor")
                        .or_else(|| payload_entity(p, "official"))
                        .or_else(|| payload_entity(p, "character"))
                        .or_else(|| {
                            ev.secondary_entities
                                .iter()
                                .copied()
                                .find(|id| w.graph.characters.contains_key(id))
                        })
                        .or_else(|| {
                            if w.graph.characters.contains_key(&prim) {
                                Some(prim)
                            } else {
                                None
                            }
                        })
                        .map(|c| resolve_char_name(w, c))
                })
                .unwrap_or_else(|| "an official".into());
            let rname = payload_entity(p, "region")
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            format!("Auditor seized {amt} hidden skimmed food from Governor {gov} in {rname}!")
        }
        EventKind::ContagionSpread => {
            let origin = payload_entity(p, "origin")
                .or_else(|| payload_entity(p, "origin_region"))
                .or_else(|| payload_entity(p, "from"))
                .or(sec0)
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| "a blighted basin".into());
            let dest = payload_entity(p, "dest")
                .or_else(|| payload_entity(p, "dest_region"))
                .or_else(|| payload_entity(p, "to"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        sec1
                    }
                })
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            format!("Refugees from {origin} carried spore-cough contagion into {dest}!")
        }
        EventKind::GranaryLooted => {
            let army_id = payload_entity(p, "army")
                .or_else(|| {
                    if w.graph.armies.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.armies.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let army = p
                .get("army_name")
                .or_else(|| p.get("name"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| resolve_army_name(w, army_id));
            let amt = p
                .get("food_looted")
                .or_else(|| p.get("amount"))
                .or_else(|| p.get("food"))
                .or_else(|| p.get("looted_food"))
                .or_else(|| p.get("loot"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            let rname = payload_entity(p, "region")
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .or_else(|| w.graph.armies.get(&army_id).map(|a| a.location.current_region()))
                .map(|r| resolve_region_name(w, r))
                .unwrap_or_else(|| resolve_region_name(w, prim));
            format!("Mutinying {army} looted {amt} food from {rname}'s granaries!")
        }
        EventKind::VendettaFormed => {
            let avenger_id = payload_entity(p, "avenger")
                .or_else(|| payload_entity(p, "from"))
                .or_else(|| payload_entity(p, "character"))
                .or_else(|| {
                    if w.graph.characters.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.characters.contains_key(id))
                    }
                });
            let avenger = payload_str_or_entity(
                p,
                &["avenger_name", "avenger", "from", "character"],
                |id| resolve_char_name(w, id),
            )
            .or_else(|| avenger_id.map(|id| resolve_char_name(w, id)))
            .unwrap_or_else(|| "A kinsman".into());
            let target = payload_str_or_entity(
                p,
                &["target_name", "target", "target_actor", "to", "sovereign", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| {
                if w.graph.actors.contains_key(&prim) {
                    Some(resolve_actor_name(w, prim))
                } else {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| w.graph.actors.contains_key(id))
                        .map(|id| resolve_actor_name(w, id))
                }
            })
            .or_else(|| sec0.map(|id| resolve_actor_name(w, id)))
            .unwrap_or_else(|| "the crown".into());
            let victim = payload_str_or_entity(
                p,
                &["victim_name", "victim", "purged", "kin"],
                |id| resolve_char_name(w, id),
            )
            .or_else(|| {
                ev.secondary_entities
                    .iter()
                    .copied()
                    .find(|id| Some(*id) != avenger_id && w.graph.characters.contains_key(id))
                    .map(|id| resolve_char_name(w, id))
            })
            .unwrap_or_else(|| "their kin".into());
            format!(
                "BLOOD VENDETTA: {avenger} swore vengeance against {target} after the purge of {victim}!"
            )
        }
        EventKind::IntelLeaked => {
            let leaker_id = payload_entity(p, "leaker")
                .or_else(|| payload_entity(p, "character"))
                .or_else(|| payload_entity(p, "official"))
                .or_else(|| {
                    if w.graph.characters.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.characters.contains_key(id))
                    }
                });
            let leaker = payload_str_or_entity(
                p,
                &["leaker_name", "leaker", "character_name", "character", "official"],
                |id| resolve_char_name(w, id),
            )
            .or_else(|| leaker_id.map(|id| resolve_char_name(w, id)))
            .unwrap_or_else(|| "A disloyal official".into());
            let region = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .or_else(|| {
                if w.graph.regions.contains_key(&prim) {
                    Some(resolve_region_name(w, prim))
                } else {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| w.graph.regions.contains_key(id))
                        .map(|id| resolve_region_name(w, id))
                }
            })
            .or_else(|| {
                leaker_id
                    .and_then(|cid| w.graph.characters.get(&cid))
                    .map(|c| resolve_region_name(w, c.location_region_id))
            })
            .unwrap_or_else(|| "the province".into());
            let to_actor = payload_str_or_entity(
                p,
                &["to_actor_name", "to_actor", "recipient_name", "recipient", "rival", "to", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| {
                ev.secondary_entities
                    .iter()
                    .copied()
                    .find(|id| w.graph.actors.contains_key(id))
                    .map(|id| resolve_actor_name(w, id))
            })
            .or_else(|| {
                if w.graph.actors.contains_key(&prim) {
                    Some(resolve_actor_name(w, prim))
                } else {
                    None
                }
            })
            .unwrap_or_else(|| "a rival court".into());
            format!("TREASON: {leaker} leaked ground-truth intel on {region} to {to_actor}!")
        }
        EventKind::SuccessionAppointed => {
            let char_id = payload_entity(p, "character")
                .or_else(|| payload_entity(p, "official"))
                .or_else(|| payload_entity(p, "replacement"))
                .or_else(|| {
                    if w.graph.characters.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.characters.contains_key(id))
                    }
                });
            let name = payload_str_or_entity(
                p,
                &["name", "character_name", "official_name", "character", "official", "replacement"],
                |id| resolve_char_name(w, id),
            )
            .or_else(|| char_id.map(|id| resolve_char_name(w, id)))
            .unwrap_or_else(|| "A new official".into());
            let region = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .or_else(|| {
                if w.graph.regions.contains_key(&prim) {
                    Some(resolve_region_name(w, prim))
                } else {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| w.graph.regions.contains_key(id))
                        .map(|id| resolve_region_name(w, id))
                }
            })
            .or_else(|| {
                char_id
                    .and_then(|cid| w.graph.characters.get(&cid))
                    .map(|c| resolve_region_name(w, c.location_region_id))
            })
            .unwrap_or_else(|| "the province".into());
            format!("{name} was appointed to office in {region} with estate patronage.")
        }
        EventKind::WorldScarFormed => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = resolve_region_name(w, reg_id);
            let summary = p
                .get("summary")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.trim_end_matches('!').to_string())
                .or_else(|| {
                    p.get("scar_kind")
                        .or_else(|| p.get("kind"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| s.replace('_', " "))
                })
                .unwrap_or_else(|| "permanent world scar".to_string());
            format!("WORLD SCAR in {rname}: {summary}!")
        }
        EventKind::CustomsSeized => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let synd_id = payload_entity(p, "syndicate")
                .or_else(|| payload_entity(p, "syndicate_id"))
                .or_else(|| payload_entity(p, "actor"))
                .or_else(|| {
                    if w.graph
                        .actors
                        .get(&prim)
                        .map(|a| a.actor_kind == ActorKind::Syndicate)
                        .unwrap_or(false)
                    {
                        Some(prim)
                    } else {
                        ev.secondary_entities.iter().copied().find(|id| {
                            w.graph
                                .actors
                                .get(id)
                                .map(|a| a.actor_kind == ActorKind::Syndicate)
                                .unwrap_or(false)
                        })
                    }
                })
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.actors.contains_key(id))
                    }
                });
            let synd = payload_str_or_entity(
                p,
                &["syndicate_name", "syndicate", "syndicate_id", "actor_name", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| synd_id.map(|id| resolve_actor_name(w, id)))
            .unwrap_or_else(|| "A Merchant Syndicate".into());
            let defaulter = payload_str_or_entity(
                p,
                &[
                    "defaulter_name",
                    "defaulter",
                    "debtor_name",
                    "debtor",
                    "debtor_actor_id",
                    "prev_owner",
                    "sovereign",
                ],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| {
                ev.secondary_entities
                    .iter()
                    .copied()
                    .find(|id| Some(*id) != synd_id && w.graph.actors.contains_key(id))
                    .map(|id| resolve_actor_name(w, id))
            })
            .unwrap_or_else(|| "the crown".into());
            format!(
                "CUSTOMS SEIZED: {synd} seized port tariffs in {rname} after {defaulter} defaulted!"
            )
        }
        EventKind::MercenaryContracted => {
            let merc_id = payload_entity(p, "merc")
                .or_else(|| payload_entity(p, "merc_actor_id"))
                .or_else(|| payload_entity(p, "mercenary"))
                .or_else(|| {
                    if w.graph
                        .actors
                        .get(&prim)
                        .map(|a| a.actor_kind == ActorKind::Mercenary)
                        .unwrap_or(false)
                    {
                        Some(prim)
                    } else {
                        ev.secondary_entities.iter().copied().find(|id| {
                            w.graph
                                .actors
                                .get(id)
                                .map(|a| a.actor_kind == ActorKind::Mercenary)
                                .unwrap_or(false)
                        })
                    }
                })
                .or(sec0);
            let merc = payload_str_or_entity(
                p,
                &["merc_name", "merc", "merc_actor_id", "mercenary"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| merc_id.map(|id| resolve_actor_name(w, id)))
            .unwrap_or_else(|| "a mercenary company".into());
            let employer = payload_str_or_entity(
                p,
                &["employer_name", "employer", "employer_actor_id", "patron", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| {
                if Some(prim) != merc_id && w.graph.actors.contains_key(&prim) {
                    Some(resolve_actor_name(w, prim))
                } else {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| Some(*id) != merc_id && w.graph.actors.contains_key(id))
                        .map(|id| resolve_actor_name(w, id))
                }
            })
            .unwrap_or_else(|| "A sovereign".into());
            let pay = p
                .get("coin_per_season")
                .or_else(|| p.get("payment"))
                .or_else(|| p.get("pay"))
                .or_else(|| p.get("rate"))
                .or_else(|| p.get("coin"))
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            format!("{employer} contracted {merc} for {pay:.0} coin/season.")
        }
        EventKind::MercenaryDefected => {
            let merc_id = payload_entity(p, "merc")
                .or_else(|| payload_entity(p, "merc_actor_id"))
                .or_else(|| payload_entity(p, "mercenary"))
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        None
                    }
                });
            let merc = payload_str_or_entity(
                p,
                &["merc_name", "merc", "merc_actor_id", "mercenary"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| merc_id.map(|id| resolve_actor_name(w, id)))
            .unwrap_or_else(|| resolve_actor_name(w, prim));
            let prev = payload_str_or_entity(
                p,
                &[
                    "prev_employer_name",
                    "prev_employer",
                    "employer_name",
                    "employer",
                    "employer_actor_id",
                    "from_actor",
                    "from",
                ],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| {
                ev.secondary_entities
                    .iter()
                    .copied()
                    .find(|id| Some(*id) != merc_id && w.graph.actors.contains_key(id))
                    .map(|id| resolve_actor_name(w, id))
            })
            .unwrap_or_else(|| "their employer".into());
            let reason = p
                .get("reason")
                .and_then(|v| v.as_str())
                .map(|s| s.replace('_', " "))
                .unwrap_or_else(|| "unpaid contract".into());
            format!("{merc} defected from {prev} ({reason})!")
        }
        EventKind::CultProselytized => {
            let cult_id = payload_entity(p, "cult")
                .or_else(|| payload_entity(p, "cult_actor_id"))
                .or_else(|| payload_entity(p, "actor"))
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.actors.contains_key(id))
                    }
                });
            let cult = payload_str_or_entity(
                p,
                &["cult_name", "cult", "cult_actor_id", "actor_name", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .or_else(|| cult_id.map(|id| resolve_actor_name(w, id)))
            .unwrap_or_else(|| "A wandering cult".into());
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let conv = p
                .get("converted")
                .or_else(|| p.get("count"))
                .or_else(|| p.get("size"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            format!("{cult} proselytized in {rname}, converting {conv} locals!")
        }
        EventKind::SectFounded => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "origin_region"))
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "origin_region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let name = p
                .get("name")
                .or_else(|| p.get("sect_name"))
                .or_else(|| p.get("sect"))
                .or_else(|| p.get("id"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("a heterodox sect");
            let tenets = p
                .get("tenets")
                .and_then(|v| {
                    if let Some(arr) = v.as_array() {
                        let list: Vec<String> = arr
                            .iter()
                            .filter_map(|x| x.as_str())
                            .map(|s| s.replace('_', " "))
                            .collect();
                        if list.is_empty() {
                            None
                        } else {
                            Some(list.join(", "))
                        }
                    } else {
                        v.as_str().map(|s| s.replace('_', " "))
                    }
                })
                .unwrap_or_else(|| "new doctrines".into());
            format!("NEW SECT in {rname}: {name} emerged with doctrines [{tenets}]!")
        }
        EventKind::BuildingStarted => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let raw_builder = payload_str_or_entity(
                p,
                &["builder", "origin", "builder_origin", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .unwrap_or_else(|| "Local builders".into());
            let builder = match raw_builder.as_str() {
                "civilian_enterprise" => "Civilian Enterprise".to_string(),
                "sovereign_decree" => "Sovereign Decree".to_string(),
                "legends_ancient" => "Ancient Builders".to_string(),
                other => other.replace('_', " "),
            };
            let kind = p
                .get("kind")
                .or_else(|| p.get("tile_kind"))
                .or_else(|| p.get("building"))
                .and_then(|v| v.as_str())
                .map(|s| s.replace('_', " "))
                .unwrap_or_else(|| "structure".into());
            let x = p.get("x").and_then(|v| v.as_u64()).unwrap_or(0);
            let y = p.get("y").and_then(|v| v.as_u64()).unwrap_or(0);
            format!("{builder} began laying a {kind} at ({x},{y}) in {rname}.")
        }
        EventKind::BuildingCompleted => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let raw_builder = payload_str_or_entity(
                p,
                &["builder", "origin", "builder_origin", "actor"],
                |id| resolve_actor_name(w, id),
            )
            .unwrap_or_else(|| "civilian enterprise".into());
            let builder = match raw_builder.as_str() {
                "civilian_enterprise" => "Civilian Enterprise".to_string(),
                "sovereign_decree" => "Sovereign Decree".to_string(),
                "legends_ancient" => "Ancient Builders".to_string(),
                other => other.replace('_', " "),
            };
            let kind = p
                .get("kind")
                .or_else(|| p.get("tile_kind"))
                .or_else(|| p.get("building"))
                .and_then(|v| v.as_str())
                .map(|s| s.replace('_', " "))
                .unwrap_or_else(|| "structure".into());
            format!("{rname} completed a new {kind} ({builder}).")
        }
        EventKind::FsmTransitioned => {
            let actor = payload_entity(p, "actor")
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        None
                    }
                })
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| resolve_actor_name(w, prim));
            let fsm = p
                .get("fsm")
                .or_else(|| p.get("name"))
                .or_else(|| p.get("rule_name"))
                .and_then(|v| v.as_str())
                .unwrap_or("automaton");
            let entity = payload_entity(p, "entity")
                .or_else(|| payload_entity(p, "entity_id"))
                .or(sec0)
                .map(|id| resolve_entity_name(w, id))
                .unwrap_or_else(|| "domain".into());
            let from = p
                .get("from")
                .or_else(|| p.get("from_state"))
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            let to = p
                .get("to")
                .or_else(|| p.get("to_state"))
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            format!("{actor}'s automaton [{fsm}] shifted {entity}: {from} → {to}.")
        }
        EventKind::CodexInscribed => {
            let actor = payload_entity(p, "actor")
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        sec0
                    }
                })
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| resolve_actor_name(w, prim));
            let title = p
                .get("title")
                .or_else(|| p.get("entry_id"))
                .and_then(|v| v.as_str())
                .unwrap_or("codex");
            format!("{actor} etched '{title}' onto a physical Codex-Chip.")
        }
        EventKind::CodexAdopted => {
            let actor = payload_entity(p, "actor")
                .or_else(|| {
                    if w.graph.actors.contains_key(&prim) {
                        Some(prim)
                    } else {
                        sec0
                    }
                })
                .map(|a| resolve_actor_name(w, a))
                .unwrap_or_else(|| resolve_actor_name(w, prim));
            let entry_id = p
                .get("entry_id")
                .or_else(|| p.get("title"))
                .or_else(|| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("codex");
            format!("{actor} adopted Codex-Chip '{entry_id}' into active governance!")
        }
        EventKind::PathogenEmerged => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| payload_entity(p, "origin_region"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "origin_region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let name = p
                .get("name")
                .or_else(|| p.get("strain_name"))
                .or_else(|| p.get("strain"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .or_else(|| {
                    p.get("strain_id")
                        .or_else(|| p.get("id"))
                        .and_then(|v| v.as_u64())
                        .and_then(|sid| w.pathogen_strains.get(&(sid as u16)))
                        .map(|s| s.name.clone())
                })
                .unwrap_or_else(|| "unknown pathogen".to_string());
            format!("NEW STRAIN in {rname}: '{name}' emerged in the basin waters!")
        }
        EventKind::OutbreakDeclared => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            let sick = p
                .get("sick")
                .or_else(|| p.get("sick_count"))
                .or_else(|| p.get("cases"))
                .or_else(|| p.get("count"))
                .and_then(|v| v.as_u64())
                .unwrap_or(1);
            let strain = p
                .get("strain")
                .or_else(|| p.get("strain_name"))
                .or_else(|| p.get("name"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .or_else(|| {
                    p.get("strain_id")
                        .and_then(|v| v.as_u64())
                        .and_then(|sid| w.pathogen_strains.get(&(sid as u16)))
                        .map(|s| s.name.clone())
                })
                .unwrap_or_else(|| "an unknown blight".to_string());
            format!("OUTBREAK in {rname}: {sick} citizens fell ill with {strain}.")
        }
        EventKind::HealerTreatedOutbreak => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            format!("Healers in {rname} curbed the outbreak — citizens returning to work.")
        }
        EventKind::TownFestivalHeld => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            format!("FESTIVAL in {rname}: prosperous citizens celebrated a bountiful harvest!")
        }
        EventKind::CitizenMilestone => {
            let reg_id = payload_entity(p, "region")
                .or_else(|| payload_entity(p, "region_id"))
                .or_else(|| {
                    if w.graph.regions.contains_key(&prim) {
                        Some(prim)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| w.graph.regions.contains_key(id))
                    }
                })
                .unwrap_or(prim);
            let rname = payload_str_or_entity(
                p,
                &["region_name", "region", "region_id"],
                |id| resolve_region_name(w, id),
            )
            .unwrap_or_else(|| resolve_region_name(w, reg_id));
            match p
                .get("summary")
                .or_else(|| p.get("detail"))
                .or_else(|| p.get("text"))
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                Some(summary) if summary.contains(&rname) => summary.to_string(),
                Some(summary) => format!("{rname}: {summary}"),
                None => {
                    let who = p
                        .get("person_name")
                        .or_else(|| p.get("name"))
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("A citizen");
                    format!("{who} reached a milestone in {rname}.")
                }
            }
        }
        EventKind::PolicyFired => {
            let aname = resolve_actor_name(w, prim);
            let pol = p.get("policy").and_then(|v| v.as_str()).unwrap_or("policy");
            let act = p.get("action").and_then(|v| v.as_str()).unwrap_or("action");
            let target = sec0
                .map(|t| resolve_entity_name(w, t))
                .unwrap_or_else(|| "domain".into());
            format!("{aname}'s standing policy '{pol}' fired {act} on {target}.")
        }
        EventKind::OrderExecuted => {
            let aname = resolve_actor_name(w, prim);
            let verb = p.get("verb").and_then(|v| v.as_str()).unwrap_or("order");
            match p.get("note").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
                Some(note) => format!("{aname} executed '{verb}': {note}."),
                None => format!("{aname} executed '{verb}'."),
            }
        }
        EventKind::OrderRejected => {
            let aname = resolve_actor_name(w, prim);
            let verb = p.get("verb").and_then(|v| v.as_str()).unwrap_or("order");
            let reason = p
                .get("reason")
                .and_then(|v| v.as_str())
                .unwrap_or("rejected");
            format!("{aname}'s '{verb}' order was rejected ({reason}).")
        }
    }
}

struct ActivityHealthAlert {
    actor_id: ActorId,
    actor_name: String,
    state: String,
    detail: String,
    stale_seconds: Option<u64>,
}

struct CrisisEntry {
    sev_rank: u8,
    region_id: RegionId,
    json: serde_json::Value,
}

struct DeceptionFinding {
    actor_name: String,
    region_id: RegionId,
    region_name: String,
    field: String,
    truth: FieldValue,
    believed: FieldValue,
    perpetrator_name: Option<String>,
    motive: DeceptionMotive,
    summary: String,
    field_count: usize,
}

fn compute_crises_and_digest(
    w: &sim_core::WorldState,
    history: &[WorldEvent],
    activity_alerts: &[ActivityHealthAlert],
) -> (Vec<serde_json::Value>, Vec<String>) {
    let mut entries: Vec<CrisisEntry> = Vec::new();
    let mut food_alerts: Vec<(i64, f64, String, String)> = Vec::new();
    let mut coup_alerts: Vec<(String, String, f64)> = Vec::new();
    let mut storm_regions: Vec<String> = Vec::new();
    let mut sluice_alerts: Vec<(f64, String, String)> = Vec::new();
    let mut price_alerts: Vec<(f64, String, String)> = Vec::new();
    let mut fog_alerts: Vec<(f64, f64, String)> = Vec::new();
    let mut default_alerts: Vec<(String, String, u64)> = Vec::new();
    let mut fx_alerts: Vec<(f64, String, String)> = Vec::new();
    let mut exiled_actors: Vec<String> = Vec::new();
    let mut retired_actors: Vec<String> = Vec::new();
    let mut mutiny_alerts: Vec<String> = Vec::new();
    let mut offline_alerts: Vec<String> = Vec::new();
    let mut contagion_alerts: Vec<(u32, String)> = Vec::new();
    let mut hoard_alerts: Vec<(i64, String)> = Vec::new();
    let mut vendetta_alerts: Vec<String> = Vec::new();
    let mut leak_alerts: Vec<String> = Vec::new();
    let mut scar_alerts: Vec<(u64, String, String, String)> = Vec::new();
    let fallback_rid = w.graph.regions.keys().next().copied().unwrap_or(EntityId(0));

    for r in w.graph.regions.values() {
        let tdata = w.truth.entities.get(&r.id);
        let ctrl_name = w
            .graph
            .region_controller
            .get(&r.id)
            .copied()
            .flatten()
            .and_then(|aid| w.graph.actors.get(&aid))
            .map(|a| a.name.clone())
            .unwrap_or_else(|| "Unclaimed".to_string());

        let food_days = tdata
            .and_then(|t| t.measured.get("reported_food_days"))
            .and_then(|v| v.as_i64())
            .unwrap_or(99);
        let unrest = tdata
            .and_then(|t| t.measured.get("unrest"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);

        // 1. Starving / scarce food
        if food_days < 18 {
            let (sev, rank) = if food_days < 8 {
                ("critical", 0)
            } else {
                ("high", 1)
            };
            food_alerts.push((food_days, unrest, ctrl_name.clone(), r.name.clone()));
            entries.push(CrisisEntry {
                sev_rank: rank,
                region_id: r.id,
                json: serde_json::json!({
                    "kind": "scarce_food",
                    "severity": sev,
                    "label": format!("{} ({}d food)", r.name, food_days),
                    "region_id": r.id,
                    "detail": format!(
                        "{}'s {} is down to {}d food with {:.2} unrest",
                        ctrl_name, r.name, food_days, unrest
                    ),
                }),
            });
        }

        // 2. Active coup plots
        if let Some(gov) = w
            .graph
            .office_assignment
            .get(&(r.id, OfficeKind::Governor))
            .and_then(|cid| w.graph.characters.get(cid))
        {
            if gov.plotting_coup {
                coup_alerts.push((gov.name.clone(), r.name.clone(), gov.loyalty));
                entries.push(CrisisEntry {
                    sev_rank: 0,
                    region_id: r.id,
                    json: serde_json::json!({
                        "kind": "coup_plot",
                        "severity": "critical",
                        "label": format!("{} coup plot", r.name),
                        "region_id": r.id,
                        "detail": format!(
                            "Gov. {} is plotting a coup in {} (loyalty {:.2}, ambition {:.2})",
                            gov.name, r.name, gov.loyalty, gov.ambition
                        ),
                    }),
                });
            }
        }

        // 3. Glass storms
        if tdata.map(|t| t.symptoms.contains("sym:glass_storm")).unwrap_or(false) {
            storm_regions.push(r.name.clone());
            entries.push(CrisisEntry {
                sev_rank: 2,
                region_id: r.id,
                json: serde_json::json!({
                    "kind": "glass_storm",
                    "severity": "medium",
                    "label": format!("{} glass storm", r.name),
                    "region_id": r.id,
                    "detail": format!(
                        "Active glass storm battering {} — caravan routes hazardous and fields scoured",
                        r.name
                    ),
                }),
            });
        }

        // 4. Failing sluices
        let sluice_stress = tdata
            .and_then(|t| t.hidden.get("eco.sluice_stress"))
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        for &sid in &r.site_ids {
            if let Some(site) = w.graph.sites.get(&sid) {
                if site.site_kind == SiteKind::Sluice && site.integrity < 0.45 {
                    let (sev, rank) = if site.integrity < 0.25 {
                        ("critical", 0)
                    } else {
                        ("high", 1)
                    };
                    sluice_alerts.push((site.integrity, site.name.clone(), r.name.clone()));
                    entries.push(CrisisEntry {
                        sev_rank: rank,
                        region_id: r.id,
                        json: serde_json::json!({
                            "kind": "failing_sluice",
                            "severity": sev,
                            "label": format!("{} sluice {:.0}%", r.name, site.integrity * 100.0),
                            "region_id": r.id,
                            "detail": format!(
                                "{} in {} is failing (integrity {:.2}, stress {:.2})",
                                site.name, r.name, site.integrity, sluice_stress
                            ),
                        }),
                    });
                }
            }
        }

        // 4b. Price spike & Official-vs-Street Price Fog
        let primary_mkt = w
            .graph
            .region_primary_site(r.id)
            .and_then(|sid| w.markets.get(&sid));
        let street_food = primary_mkt
            .and_then(|m| m.prices.get(&ResourceKind::Food).copied())
            .or_else(|| {
                tdata
                    .and_then(|t| t.measured.get("market.food_price"))
                    .and_then(|v| v.as_f64())
            });
        let official_food = primary_mkt
            .and_then(|m| m.official_prices.get(&ResourceKind::Food).copied())
            .or(street_food);

        if let Some(fp) = street_food {
            if fp >= 2.5 {
                let (sev, rank) = if fp >= 3.5 {
                    ("critical", 0)
                } else {
                    ("high", 1)
                };
                price_alerts.push((fp, r.name.clone(), ctrl_name.clone()));
                entries.push(CrisisEntry {
                    sev_rank: rank,
                    region_id: r.id,
                    json: serde_json::json!({
                        "kind": "price_spike",
                        "severity": sev,
                        "label": format!("{} $fd {:.2}", r.name, fp),
                        "region_id": r.id,
                        "detail": format!(
                            "Street food price in {} ({}) spiked to ${:.2} (base $1.00)",
                            r.name, ctrl_name, fp
                        ),
                    }),
                });
            }
            if let Some(off_fp) = official_food {
                if fp - off_fp > 0.40 {
                    fog_alerts.push((fp, off_fp, r.name.clone()));
                    entries.push(CrisisEntry {
                        sev_rank: 1,
                        region_id: r.id,
                        json: serde_json::json!({
                            "kind": "price_fog",
                            "severity": "high",
                            "label": format!("{} price fog (${:.2} vs ${:.2})", r.name, fp, off_fp),
                            "region_id": r.id,
                            "detail": format!(
                                "Official-vs-street price fog in {}: street food is ${:.2} while official ledgers report ${:.2}",
                                r.name, fp, off_fp
                            ),
                        }),
                    });
                }
            }
        }

        // 4b2. Spore-cough contagion outbreak
        let contagion_ticks = w.region_contagion_ticks.get(&r.id).copied().unwrap_or(0);
        if contagion_ticks > 0 {
            contagion_alerts.push((contagion_ticks, r.name.clone()));
            entries.push(CrisisEntry {
                sev_rank: 1,
                region_id: r.id,
                json: serde_json::json!({
                    "kind": "contagion_outbreak",
                    "severity": "warn",
                    "label": format!("☣ {} contagion ({}t)", r.name, contagion_ticks),
                    "region_id": r.id,
                    "detail": format!(
                        "Spore-cough contagion active in {} ({} ticks remaining) — stressing local cohorts and harvests",
                        r.name, contagion_ticks
                    ),
                }),
            });
        }

        // 4b3. God-Eye telemetry: hidden skimmed food hoard
        let secret_stash_food: i64 = w
            .graph
            .characters
            .values()
            .filter(|c| {
                c.alive
                    && (c.location_region_id == r.id
                        || w.graph.office_assignment.get(&(r.id, c.office)).copied() == Some(c.id))
            })
            .map(|c| c.secret_food_stash.max(0))
            .sum();
        if secret_stash_food >= 30 {
            hoard_alerts.push((secret_stash_food, r.name.clone()));
            entries.push(CrisisEntry {
                sev_rank: 1,
                region_id: r.id,
                json: serde_json::json!({
                    "kind": "hidden_hoard",
                    "severity": "fog",
                    "label": format!("{} hoard ({}f)", r.name, secret_stash_food),
                    "region_id": r.id,
                    "detail": format!(
                        "God-Eye: officials in {} hold {} skimmed food in hidden subterranean vaults (seizable via Audit)",
                        r.name, secret_stash_food
                    ),
                }),
            });
        }

        // 4b4. Slice 3 (D3): Permanent World Scars
        for sc in &r.scars {
            let kname = scar_kind_display(sc.kind);
            let detail = if sc.summary.trim().is_empty() {
                format!("Permanent {} scar formed t{} in {}", kname, sc.formed_tick, r.name)
            } else {
                format!(
                    "Permanent {} scar formed t{} in {}: {}",
                    kname, sc.formed_tick, r.name, sc.summary
                )
            };
            scar_alerts.push((sc.formed_tick, kname.to_string(), r.name.clone(), sc.summary.clone()));
            if sc.formed_tick <= w.tick && w.tick.saturating_sub(sc.formed_tick) <= 60 {
                entries.push(CrisisEntry {
                    sev_rank: 1,
                    region_id: r.id,
                    json: serde_json::json!({
                        "kind": "world_scar",
                        "severity": "warn",
                        "label": format!("{} ({})", r.name, kname),
                        "region_id": r.id,
                        "detail": detail,
                    }),
                });
            }
        }
    }

    // 4c. Currency hyperinflation / FX collapse & Sovereign default crises
    for cur in w.currencies.values() {
        let aname = w
            .graph
            .actors
            .get(&cur.actor_id)
            .map(|a| a.name.clone())
            .unwrap_or_else(|| cur.actor_id.to_string());
        let cap_rid = w
            .graph
            .actor_capital_region(cur.actor_id)
            .or_else(|| w.graph.actor_regions(cur.actor_id).into_iter().next())
            .or_else(|| w.graph.regions.keys().next().copied())
            .unwrap_or(EntityId(0));

        if cur.fx_vs_salvage < 0.65 {
            let (sev, rank) = if cur.fx_vs_salvage < 0.45 {
                ("critical", 0)
            } else {
                ("high", 1)
            };
            fx_alerts.push((cur.fx_vs_salvage, cur.code.clone(), aname.clone()));
            entries.push(CrisisEntry {
                sev_rank: rank,
                region_id: cap_rid,
                json: serde_json::json!({
                    "kind": "price_spike",
                    "severity": sev,
                    "label": format!("{} FX {:.2}", cur.code, cur.fx_vs_salvage),
                    "region_id": cap_rid,
                    "detail": format!(
                        "{}'s {} currency collapsed to FX {:.2} (purity {:.0}%, inflation {:+.1}%)",
                        aname,
                        cur.code,
                        cur.fx_vs_salvage,
                        cur.purity * 100.0,
                        cur.inflation_rate * 100.0
                    ),
                }),
            });
        }
        if cur.credit_frozen_until > w.tick {
            default_alerts.push((aname.clone(), cur.code.clone(), cur.credit_frozen_until));
            entries.push(CrisisEntry {
                sev_rank: 0,
                region_id: cap_rid,
                json: serde_json::json!({
                    "kind": "sovereign_default",
                    "severity": "critical",
                    "label": format!("{} credit frozen", cur.code),
                    "region_id": cap_rid,
                    "detail": format!(
                        "{} ({}) defaulted on sovereign debt — Merchant Houses froze credit until t{}",
                        aname, cur.code, cur.credit_frozen_until
                    ),
                }),
            });
        }
    }

    // 4c2. Slice 4 (D4): Syndicate Customs Seizures
    let mut customs_alerts: Vec<(String, String)> = Vec::new();
    for (&rid, &synd_id) in &w.seized_customs {
        let rname = resolve_region_name(w, rid);
        let sname = resolve_actor_name(w, synd_id);
        customs_alerts.push((sname.clone(), rname.clone()));
        entries.push(CrisisEntry {
            sev_rank: 0,
            region_id: rid,
            json: serde_json::json!({
                "kind": "customs_seized",
                "severity": "crit",
                "label": format!("⚖ {} customs seized", rname),
                "region_id": rid,
                "detail": format!(
                    "{} seized port tariffs & customs revenue in {} after sovereign default",
                    sname, rname
                ),
            }),
        });
    }

    // 4d. Active RefugeeWave flight crises
    let active_refugees: Vec<_> = w
        .graph
        .refugees
        .values()
        .filter(|rw| rw.active)
        .collect();
    let total_fleeing: i64 = active_refugees.iter().map(|rw| rw.size).sum();
    for rw in &active_refugees {
        let orig_name = w
            .graph
            .regions
            .get(&rw.origin_region)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rw.origin_region.to_string());
        let dest_name = w
            .graph
            .regions
            .get(&rw.dest_region)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rw.dest_region.to_string());
        let (sev, rank) = if rw.size >= 150 || total_fleeing >= 250 {
            ("crit", 0)
        } else {
            ("warn", 1)
        };
        entries.push(CrisisEntry {
            sev_rank: rank,
            region_id: rw.origin_region,
            json: serde_json::json!({
                "kind": "refugee_flight",
                "severity": sev,
                "label": format!("☻ {} {} {}→{}", rw.size, rw.profession.as_str(), orig_name, dest_name),
                "region_id": rw.origin_region,
                "detail": format!(
                    "{} {} ({}) fleeing {} toward {}",
                    rw.size,
                    rw.profession.as_str(),
                    rw.creed,
                    orig_name,
                    dest_name
                ),
            }),
        });
    }

    // 5. Active Deceived discrepancies across controlled regions (checking each sovereign's ledger)
    let mut deceptions: Vec<DeceptionFinding> = Vec::new();
    for actor in w.graph.actors.values() {
        let Some(ledger) = w.ledgers.get(&actor.id) else {
            continue;
        };
        let diff = sim_core::compute_epistemic_diff(w.tick, actor.id, &w.graph, &w.truth, ledger);
        let mut by_region: std::collections::BTreeMap<RegionId, Vec<EpistemicDiffItem>> =
            std::collections::BTreeMap::new();
        for item in diff.discrepancies {
            if item.category == EpistemicDiffCategory::Deceived
                && item.entity_kind == EntityKind::Region
                && w.graph.region_controller.get(&item.entity_id).copied().flatten()
                    == Some(actor.id)
            {
                by_region.entry(item.entity_id).or_default().push(item);
            }
        }
        for (rid, mut items) in by_region {
            items.sort_by_key(|it| match it.field.as_str() {
                "stocks.food" => 0,
                "reported_food_days" => 1,
                "unrest" => 2,
                "stocks.water" => 3,
                _ => 4,
            });
            let field_count = items.len();
            let top = &items[0];
            let Some(believed) = top.believed.clone() else {
                continue;
            };
            let Some(trace) = &top.deception else {
                continue;
            };
            let reg_name = w
                .graph
                .regions
                .get(&rid)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| rid.to_string());
            let perp_name = w
                .graph
                .characters
                .get(&trace.perpetrator)
                .map(|c| c.name.clone());

            let extra = if field_count > 1 {
                format!(" (+{} other fields)", field_count - 1)
            } else {
                String::new()
            };
            entries.push(CrisisEntry {
                sev_rank: 1,
                region_id: rid,
                json: serde_json::json!({
                    "kind": "active_deception",
                    "severity": "high",
                    "label": format!("{} falsified ({})", reg_name, top.field),
                    "region_id": rid,
                    "detail": format!(
                        "{} is deceived on {} in {} (truth {}, believed {}){} — {}",
                        actor.name,
                        top.field,
                        reg_name,
                        fmt_fv(&top.truth),
                        fmt_fv(&believed),
                        extra,
                        trace.summary
                    ),
                }),
            });

            deceptions.push(DeceptionFinding {
                actor_name: actor.name.clone(),
                region_id: rid,
                region_name: reg_name,
                field: top.field.clone(),
                truth: top.truth.clone(),
                believed,
                perpetrator_name: perp_name,
                motive: trace.motive,
                summary: trace.summary.clone(),
                field_count,
            });
        }
    }

    // 6. Wave 2D: Exiled sovereigns, fallen/retired actors, recent army mutinies, and offline/errored agents
    for actor in w.graph.actors.values() {
        let cap_rid = w
            .graph
            .actor_capital_region(actor.id)
            .or_else(|| w.graph.actor_regions(actor.id).into_iter().next())
            .unwrap_or(fallback_rid);
        if !actor.active {
            retired_actors.push(actor.name.clone());
            entries.push(CrisisEntry {
                sev_rank: 2,
                region_id: cap_rid,
                json: serde_json::json!({
                    "kind": "actor_retired",
                    "severity": "medium",
                    "label": format!("{} fallen", actor.name),
                    "region_id": cap_rid,
                    "detail": format!("{} abdicated or fell from history.", actor.name),
                }),
            });
        } else if actor.actor_kind == ActorKind::Exile {
            exiled_actors.push(actor.name.clone());
            entries.push(CrisisEntry {
                sev_rank: 1,
                region_id: cap_rid,
                json: serde_json::json!({
                    "kind": "actor_exiled",
                    "severity": "high",
                    "label": format!("{} exiled", actor.name),
                    "region_id": cap_rid,
                    "detail": format!("{} lost its final hold and now operates from exile.", actor.name),
                }),
            });
        }
    }

    for ev in history
        .iter()
        .rev()
        .filter(|e| e.kind == EventKind::ArmyMutinied && e.tick <= w.tick && w.tick.saturating_sub(e.tick) <= 30)
        .take(4)
    {
        let narr = narrate_event(w, ev);
        let reg_id = payload_entity(&ev.payload, "region")
            .or_else(|| {
                ev.secondary_entities
                    .iter()
                    .copied()
                    .find(|id| w.graph.regions.contains_key(id))
            })
            .or_else(|| w.graph.armies.get(&ev.primary_entity).map(|a| a.location.current_region()))
            .unwrap_or(fallback_rid);
        let rname = resolve_region_name(w, reg_id);
        mutiny_alerts.push(narr.clone());
        entries.push(CrisisEntry {
            sev_rank: 0,
            region_id: reg_id,
            json: serde_json::json!({
                "kind": "army_mutiny",
                "severity": "critical",
                "label": format!("Mutiny ({rname})"),
                "region_id": reg_id,
                "detail": narr,
            }),
        });
    }

    for al in activity_alerts {
        let cap_rid = w
            .graph
            .actor_capital_region(al.actor_id)
            .or_else(|| w.graph.actor_regions(al.actor_id).into_iter().next())
            .unwrap_or(fallback_rid);
        let msg = if let Some(age) = al.stale_seconds.filter(|&s| s > 120) {
            format!("{} runner offline ({age}s without heartbeat): {}", al.actor_name, al.detail)
        } else {
            format!("{} runner {}: {}", al.actor_name, al.state, al.detail)
        };
        offline_alerts.push(msg.clone());
        entries.push(CrisisEntry {
            sev_rank: 1,
            region_id: cap_rid,
            json: serde_json::json!({
                "kind": "agent_offline",
                "severity": "high",
                "label": format!("{} {}", al.actor_name, al.state),
                "region_id": cap_rid,
                "detail": msg,
            }),
        });
    }

    // 7. Slice 2 (D2): Blood vendettas against sovereigns & recent intel leaks
    for edge in &w.graph.relationships {
        if edge.kind != sim_core::RelationKind::Vendetta {
            continue;
        }
        let Some(c) = w.graph.characters.get(&edge.from) else {
            continue;
        };
        if !c.alive || !w.graph.actors.contains_key(&edge.to) {
            continue;
        }
        let target_name = resolve_actor_name(w, edge.to);
        let rname = resolve_region_name(w, c.location_region_id);
        let detail = format!(
            "BLOOD VENDETTA: {} in {} swore vengeance against {} (intensity {:.2}, since t{})",
            c.name, rname, target_name, edge.intensity, edge.since_tick
        );
        vendetta_alerts.push(detail.clone());
        entries.push(CrisisEntry {
            sev_rank: 0,
            region_id: c.location_region_id,
            json: serde_json::json!({
                "kind": "blood_vendetta",
                "severity": "crit",
                "label": format!("{} vendetta vs {}", c.name, target_name),
                "region_id": c.location_region_id,
                "detail": detail,
            }),
        });
    }

    for ev in history
        .iter()
        .rev()
        .filter(|e| {
            e.kind == EventKind::IntelLeaked
                && e.tick <= w.tick
                && w.tick.saturating_sub(e.tick) <= 25
        })
        .take(4)
    {
        let narr = narrate_event(w, ev);
        let reg_id = payload_entity(&ev.payload, "region")
            .or_else(|| payload_entity(&ev.payload, "region_id"))
            .or_else(|| {
                if w.graph.regions.contains_key(&ev.primary_entity) {
                    Some(ev.primary_entity)
                } else {
                    ev.secondary_entities
                        .iter()
                        .copied()
                        .find(|id| w.graph.regions.contains_key(id))
                }
            })
            .or_else(|| {
                payload_entity(&ev.payload, "leaker")
                    .or_else(|| {
                        if w.graph.characters.contains_key(&ev.primary_entity) {
                            Some(ev.primary_entity)
                        } else {
                            None
                        }
                    })
                    .and_then(|cid| w.graph.characters.get(&cid))
                    .map(|c| c.location_region_id)
            })
            .unwrap_or(fallback_rid);
        let rname = resolve_region_name(w, reg_id);
        leak_alerts.push(narr.clone());
        entries.push(CrisisEntry {
            sev_rank: 1,
            region_id: reg_id,
            json: serde_json::json!({
                "kind": "intel_leak",
                "severity": "fog",
                "label": format!("Intel leak ({rname})"),
                "region_id": reg_id,
                "detail": narr,
            }),
        });
    }

    // 8. Slice 5 (D5): Policy / FSM rules blinded by falsified reports in last 20 ticks
    let mut blinded_alerts: Vec<String> = Vec::new();
    let mut seen_blinded: std::collections::BTreeSet<(ActorId, String, EntityId)> =
        std::collections::BTreeSet::new();
    for tr in w.policy_traces.iter().rev() {
        if tr.outcome != "blinded_by_lie" {
            continue;
        }
        if tr.tick > w.tick || w.tick.saturating_sub(tr.tick) > 20 {
            continue;
        }
        if !seen_blinded.insert((tr.actor_id, tr.rule_name.clone(), tr.entity_id)) {
            continue;
        }
        let aname = resolve_actor_name(w, tr.actor_id);
        let ename = resolve_entity_name(w, tr.entity_id);
        let reg_id = if w.graph.regions.contains_key(&tr.entity_id) {
            tr.entity_id
        } else {
            w.graph
                .actor_capital_region(tr.actor_id)
                .or_else(|| w.graph.actor_regions(tr.actor_id).into_iter().next())
                .unwrap_or(fallback_rid)
        };
        let kind_lbl = if tr.is_fsm { "FSM" } else { "policy" };
        let detail = format!(
            "BLINDED BY LIE: {aname}'s {kind_lbl} '{}' failed to trigger on {ename} (t{}) — {}",
            tr.rule_name, tr.tick, tr.detail
        );
        blinded_alerts.push(detail.clone());
        entries.push(CrisisEntry {
            sev_rank: 1,
            region_id: reg_id,
            json: serde_json::json!({
                "kind": "rule_blinded",
                "severity": "fog",
                "label": format!("{} blinded ({})", aname, tr.rule_name),
                "region_id": reg_id,
                "actor_id": tr.actor_id,
                "detail": detail,
            }),
        });
        if seen_blinded.len() >= 6 {
            break;
        }
    }

    // 9. Active border disputes (escalating tension, unrest drain & convoy harassment)
    let mut border_dispute_alerts: Vec<String> = Vec::new();
    if !w.border_disputes.is_empty() {
        let mut sorted_disputes: Vec<&BorderDispute> = w.border_disputes.iter().collect();
        sorted_disputes.sort_by(|a, b| {
            b.tension_bonus
                .cmp(&a.tension_bonus)
                .then_with(|| a.opened_tick.cmp(&b.opened_tick))
                .then_with(|| a.id.cmp(&b.id))
        });
        for bd in sorted_disputes {
            let name_a = resolve_actor_name(w, bd.actor_a);
            let name_b = resolve_actor_name(w, bd.actor_b);
            let age = w.tick.saturating_sub(bd.opened_tick);
            let reg_id = w
                .graph
                .actor_capital_region(bd.actor_a)
                .or_else(|| w.graph.actor_regions(bd.actor_a).into_iter().next())
                .unwrap_or(fallback_rid);
            let (sev, rank) = if age >= 96 {
                ("critical", 0)
            } else {
                ("high", 1)
            };
            let detail = format!(
                "Border dispute between {name_a} & {name_b} at ({},{}) — unrest & convoy harassment rising; resolve via ! raise_levy or ! renounce_claim",
                bd.x, bd.y
            );
            border_dispute_alerts.push(detail.clone());
            entries.push(CrisisEntry {
                sev_rank: rank,
                region_id: reg_id,
                json: serde_json::json!({
                    "kind": "border_dispute",
                    "severity": sev,
                    "label": format!("Border dispute: {name_a} vs {name_b}"),
                    "region_id": reg_id,
                    "dispute_id": bd.id,
                    "x": bd.x,
                    "y": bd.y,
                    "age_ticks": age,
                    "tension_bonus": bd.tension_bonus,
                    "detail": detail,
                }),
            });
        }
    }

    // 10. Resource seam depletion (>= 30% or multiple seams exhausted)
    let mut seam_depletion_alert: Option<String> = None;
    let total_seams = w.worldmap.seams.len();
    if total_seams > 0 {
        let mut depleted_seams: Vec<&ResourceSeam> = w
            .worldmap
            .seams
            .iter()
            .filter(|s| s.richness_total == 0)
            .collect();
        depleted_seams.sort_by_key(|s| s.id);
        let depleted_count = depleted_seams.len();
        if depleted_count >= 2 || (depleted_count > 0 && depleted_count * 10 >= total_seams * 3) {
            let sample_rid = depleted_seams
                .iter()
                .find_map(|s| s.claimed_region.or(s.nearest_region))
                .unwrap_or(fallback_rid);
            let (sev, rank) = if depleted_count * 10 >= total_seams * 3 {
                ("high", 1)
            } else {
                ("medium", 2)
            };
            let detail = format!(
                "Resource depletion: {depleted_count}/{total_seams} seams exhausted — sink deep shafts with ! prospect({sample_rid}) or expand to active seams"
            );
            seam_depletion_alert = Some(detail.clone());
            entries.push(CrisisEntry {
                sev_rank: rank,
                region_id: sample_rid,
                json: serde_json::json!({
                    "kind": "resource_depletion",
                    "severity": sev,
                    "label": format!("{depleted_count}/{total_seams} seams exhausted"),
                    "region_id": sample_rid,
                    "depleted_seams": depleted_count,
                    "total_seams": total_seams,
                    "detail": detail,
                }),
            });
        }
    }

    // 11. Liquidity gap: sovereign holding > 3000 coin while a contacted partner has < 200 coin
    let mut liquidity_gap_alerts: Vec<(f64, f64, ActorId, ActorId, String)> = Vec::new();
    {
        let mut contacted: std::collections::BTreeMap<ActorId, std::collections::BTreeSet<ActorId>> =
            std::collections::BTreeMap::new();
        for fc in &w.first_contacts {
            if fc.actor_a != fc.actor_b {
                contacted.entry(fc.actor_a).or_default().insert(fc.actor_b);
                contacted.entry(fc.actor_b).or_default().insert(fc.actor_a);
            }
        }
        for (&aid, known) in &w.known_actors_by_actor {
            for &other in known {
                if other != aid {
                    contacted.entry(aid).or_default().insert(other);
                }
            }
        }
        for actor in w.graph.actors.values() {
            if !actor.active || actor.actor_kind != ActorKind::Sovereign {
                continue;
            }
            let rich_coin = w
                .currencies
                .get(&actor.id)
                .map(|c| c.treasury_coin)
                .unwrap_or(0.0);
            if rich_coin <= 3000.0 {
                continue;
            }
            let Some(partners) = contacted.get(&actor.id) else {
                continue;
            };
            for &partner_id in partners {
                let Some(partner) = w.graph.actors.get(&partner_id) else {
                    continue;
                };
                if !partner.active || partner.actor_kind != ActorKind::Sovereign {
                    continue;
                }
                let poor_coin = w
                    .currencies
                    .get(&partner_id)
                    .map(|c| c.treasury_coin)
                    .unwrap_or(0.0);
                if poor_coin < 200.0 {
                    let detail = format!(
                        "Liquidity gap: {} holds {:.0} coin while {} is cash-tight ({:.0} coin) — extend credit via ! extend_credit",
                        actor.name, rich_coin, partner.name, poor_coin
                    );
                    liquidity_gap_alerts.push((
                        rich_coin,
                        poor_coin,
                        actor.id,
                        partner_id,
                        detail.clone(),
                    ));
                    let cap_rid = w
                        .graph
                        .actor_capital_region(actor.id)
                        .or_else(|| w.graph.actor_regions(actor.id).into_iter().next())
                        .unwrap_or(fallback_rid);
                    entries.push(CrisisEntry {
                        sev_rank: 1,
                        region_id: cap_rid,
                        json: serde_json::json!({
                            "kind": "liquidity_gap",
                            "severity": "medium",
                            "label": format!("Liquidity gap: {} → {}", actor.name, partner.name),
                            "region_id": cap_rid,
                            "creditor_actor_id": actor.id,
                            "debtor_actor_id": partner_id,
                            "creditor_coin": rich_coin,
                            "debtor_coin": poor_coin,
                            "detail": detail,
                        }),
                    });
                }
            }
        }
        liquidity_gap_alerts.sort_by(|a, b| {
            b.0.partial_cmp(&a.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| a.3.cmp(&b.3))
        });
    }

    entries.sort_by_key(|e| (e.sev_rank, e.region_id.0));
    let crises: Vec<serde_json::Value> = entries.into_iter().map(|e| e.json).collect();

    // Build 3-6 crisp plain-English Situation Digest bullets
    let mut digest: Vec<String> = Vec::new();

    // Bullet A: Worst food / unrest pressure
    food_alerts.sort_by_key(|(fd, _, _, _)| *fd);
    if let Some((fd, unr, ctrl, reg)) = food_alerts.first() {
        let extra = if food_alerts.len() > 1 {
            format!(" ({} regions below 18d food)", food_alerts.len())
        } else {
            String::new()
        };
        digest.push(format!(
            "{ctrl}'s {reg} is down to {fd}d food with {unr:.2} unrest{extra}."
        ));
    }

    // Bullet B: Active deception / skimming
    if let Some(dec) = deceptions.first() {
        let _ = dec.region_id;
        let who = dec
            .perpetrator_name
            .as_deref()
            .map(|n| format!("Gov. {n}"))
            .unwrap_or_else(|| format!("An official under {}", dec.actor_name));
        let line = if dec.field == "stocks.food" {
            if let (Some(t), Some(b)) = (dec.truth.as_i64(), dec.believed.as_i64()) {
                let delta = (b - t).abs();
                format!(
                    "{who} is concealing {delta} skimmed food in {} (truth {t}, reported {b}).",
                    dec.region_name
                )
            } else {
                format!(
                    "{who} is falsifying {} in {} ({:?}: {}).",
                    dec.field, dec.region_name, dec.motive, dec.summary
                )
            }
        } else {
            let more = if dec.field_count > 1 {
                format!(" and {} other fields", dec.field_count - 1)
            } else {
                String::new()
            };
            format!(
                "{who} is falsifying {}{more} in {} (truth {}, believed {}) — {}.",
                dec.field,
                dec.region_name,
                fmt_fv(&dec.truth),
                fmt_fv(&dec.believed),
                dec.summary
            )
        };
        digest.push(line);
    }

    // Bullet B2: Urgent border disputes, seam depletion, and sovereign liquidity gaps
    if let Some(bd_msg) = border_dispute_alerts.first() {
        let extra = if border_dispute_alerts.len() > 1 {
            format!(" ({} active disputes)", border_dispute_alerts.len())
        } else {
            String::new()
        };
        digest.push(format!("{bd_msg}{extra}."));
    }
    if let Some(seam_msg) = seam_depletion_alert {
        digest.push(format!("{seam_msg}."));
    }
    if let Some((_, _, _, _, liq_msg)) = liquidity_gap_alerts.first() {
        digest.push(format!("{liq_msg}."));
    }

    // Bullet C: Active coup plot / recent army mutiny / exiled or fallen realms / offline agents
    if let Some(m) = mutiny_alerts.first() {
        digest.push(m.clone());
    }
    if let Some(v) = vendetta_alerts.first() {
        digest.push(v.clone());
    }
    if let Some(l) = leak_alerts.first() {
        digest.push(l.clone());
    }
    if let Some(bl) = blinded_alerts.first() {
        digest.push(bl.clone());
    }
    if let Some((gov_name, reg_name, loy)) = coup_alerts.first() {
        let extra = if coup_alerts.len() > 1 {
            format!(" ({} total coup plots active)", coup_alerts.len())
        } else {
            String::new()
        };
        digest.push(format!(
            "Gov. {gov_name} is plotting a coup in {reg_name} (loyalty {loy:.2}){extra}."
        ));
    }
    if !exiled_actors.is_empty() {
        digest.push(format!(
            "Exiled sovereign(s) plotting a comeback: {}.",
            exiled_actors.join(", ")
        ));
    }
    if !offline_alerts.is_empty() {
        digest.push(offline_alerts[0].clone());
    } else if !retired_actors.is_empty() {
        digest.push(format!(
            "Fallen / abdicated realm(s): {}.",
            retired_actors.join(", ")
        ));
    }

    // Bullet C2: Syndicate customs seizures / Sovereign default / Currency collapse / Street price spikes / Price fog / Refugees
    if let Some((sname, rname)) = customs_alerts.first() {
        let extra = if customs_alerts.len() > 1 {
            format!(" ({} ports seized)", customs_alerts.len())
        } else {
            String::new()
        };
        digest.push(format!(
            "{sname} holds seized port customs in {rname}{extra}."
        ));
    }
    if let Some((aname, code, until)) = default_alerts.first() {
        digest.push(format!(
            "{aname} ({code}) is in sovereign default — credit frozen until tick {until}."
        ));
    } else {
        price_alerts.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        fx_alerts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((fp, rname, ctrl)) = price_alerts.first() {
            let extra = if price_alerts.len() > 1 {
                format!(" ({} regions >= $2.50)", price_alerts.len())
            } else {
                String::new()
            };
            digest.push(format!(
                "Street food prices spiked to ${fp:.2} in {rname} ({ctrl}){extra}."
            ));
        } else if let Some((fx, code, aname)) = fx_alerts.first() {
            digest.push(format!(
                "{aname}'s {code} currency has fallen to FX {fx:.2} vs salvage."
            ));
        }
    }
    if !active_refugees.is_empty() {
        let first = active_refugees[0];
        let orig = w
            .graph
            .regions
            .get(&first.origin_region)
            .map(|r| r.name.as_str())
            .unwrap_or("?");
        let dest = w
            .graph
            .regions
            .get(&first.dest_region)
            .map(|r| r.name.as_str())
            .unwrap_or("?");
        digest.push(format!(
            "{} refugee wave(s) ({total_fleeing} POPs) on the roads — {} {} fleeing {orig} → {dest}.",
            active_refugees.len(),
            first.size,
            first.profession.as_str()
        ));
    } else if let Some((street, official, rname)) = fog_alerts.first() {
        digest.push(format!(
            "Price fog in {rname}: street food is ${street:.2} while official ledgers report ${official:.2}."
        ));
    }

    contagion_alerts.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((ticks, rname)) = contagion_alerts.first() {
        let extra = if contagion_alerts.len() > 1 {
            format!(" ({} regions afflicted)", contagion_alerts.len())
        } else {
            String::new()
        };
        digest.push(format!(
            "Spore-cough contagion is spreading in {rname} ({ticks}t remaining){extra}."
        ));
    }
    hoard_alerts.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((stash, rname)) = hoard_alerts.first() {
        digest.push(format!(
            "God-Eye: officials in {rname} are hiding {stash} skimmed food in underground vaults."
        ));
    }
    scar_alerts.sort_by(|a, b| b.0.cmp(&a.0));
    if let Some((formed_tick, kname, rname, summary)) = scar_alerts.first() {
        let extra = if scar_alerts.len() > 1 {
            format!(" ({} permanent scars across basin)", scar_alerts.len())
        } else {
            String::new()
        };
        let desc = if summary.trim().is_empty() {
            format!("{kname} scar formed t{formed_tick}")
        } else {
            summary.clone()
        };
        digest.push(format!(
            "Permanent world scar in {rname}: {desc}{extra}."
        ));
    }

    // Bullet D: Failing sluices or glass storms or severe salinity
    sluice_alerts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if let Some((integ, sname, rname)) = sluice_alerts.first() {
        digest.push(format!(
            "{sname} in {rname} is critically worn at {:.0}% integrity.",
            integ * 100.0
        ));
    } else if !storm_regions.is_empty() {
        let joined = storm_regions.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
        digest.push(format!(
            "Glass storms are sweeping {joined}, raising route hazards."
        ));
    } else if let Some((max_sal, rname, yld)) = w
        .graph
        .regions
        .values()
        .filter_map(|r| {
            let td = w.truth.entities.get(&r.id)?;
            let sal = td.hidden.get("eco.salinity")?.as_f64()?;
            let yld = td
                .measured
                .get("eco.yield_ratio")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            Some((sal, r.name.clone(), yld))
        })
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
    {
        if max_sal >= 0.45 {
            digest.push(format!(
                "Alkali crusting is heaviest in {rname} (salinity {max_sal:.2}, crop yield {:.0}%).",
                yld * 100.0
            ));
        }
    }

    // Bullet E: Moving couriers / caravans / armies / operatives pulse
    let dip_couriers = w
        .graph
        .couriers
        .values()
        .filter(|c| c.active && !c.is_bureaucratic)
        .count();
    let tampered_couriers = w
        .graph
        .couriers
        .values()
        .filter(|c| c.active && c.payload.tampered)
        .count();
    let active_caravans = w.graph.caravans.values().filter(|c| c.active).count();
    let active_armies = w.graph.armies.values().filter(|a| a.active).count();
    let active_ops = w.graph.operatives.values().filter(|o| o.active).count();

    if dip_couriers > 0 || active_armies > 0 || active_ops > 0 {
        let mut parts = Vec::new();
        if dip_couriers > 0 {
            let t_note = if tampered_couriers > 0 {
                format!(" ({tampered_couriers} forged)")
            } else {
                String::new()
            };
            parts.push(format!("{dip_couriers} diplomatic courier(s){t_note}"));
        }
        if active_caravans > 0 {
            parts.push(format!("{active_caravans} caravan(s)"));
        }
        if active_armies > 0 {
            parts.push(format!("{active_armies} field army/armies"));
        }
        if active_ops > 0 {
            parts.push(format!("{active_ops} spy/auditor operative(s)"));
        }
        digest.push(format!("In motion right now: {}.", parts.join(", ")));
    } else if active_caravans > 0 {
        digest.push(format!(
            "{active_caravans} supply caravan(s) are currently moving across regional routes."
        ));
    }

    // Pad up to at least 3 useful bullets when the basin is calm
    if digest.len() < 3 {
        let active_actors = w.graph.actors.values().filter(|a| a.active).count();
        digest.push(format!(
            "Season is {} at tick {} across {} regions and {} active factions.",
            season_display(w.season()),
            w.tick,
            w.graph.regions.len(),
            active_actors
        ));
    }
    if digest.len() < 3 {
        if let Some((min_fd, rname, ctrl)) = w
            .graph
            .regions
            .values()
            .filter_map(|r| {
                let fd = w
                    .truth
                    .entities
                    .get(&r.id)?
                    .measured
                    .get("reported_food_days")?
                    .as_i64()?;
                let cname = w
                    .graph
                    .region_controller
                    .get(&r.id)
                    .copied()
                    .flatten()
                    .and_then(|aid| w.graph.actors.get(&aid))
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "Unclaimed".into());
                Some((fd, r.name.clone(), cname))
            })
            .min_by_key(|(fd, _, _)| *fd)
        {
            digest.push(format!(
                "Tightest granary reserve is {rname} ({ctrl}) at {min_fd}d food."
            ));
        }
    }
    if digest.len() < 3 {
        if let Some((max_unr, rname, sal)) = w
            .graph
            .regions
            .values()
            .filter_map(|r| {
                let td = w.truth.entities.get(&r.id)?;
                let unr = td.measured.get("unrest")?.as_f64()?;
                let sal = td
                    .hidden
                    .get("eco.salinity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                Some((unr, r.name.clone(), sal))
            })
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        {
            digest.push(format!(
                "Highest civic tension is in {rname} (unrest {max_unr:.2}, salinity {sal:.2})."
            ));
        }
    }

    digest.truncate(6);
    (crises, digest)
}

fn organism_code(kind: OrganismKind) -> u8 {
    match kind {
        OrganismKind::None => 0,
        OrganismKind::GrainCrop => 1,
        OrganismKind::SaltReed => 2,
        OrganismKind::AlkaliLichen => 3,
        OrganismKind::AmberMycelia => 4,
        OrganismKind::SporeCap => 5,
    }
}

fn pathogen_strain_json(w: &sim_core::WorldState, s: &PathogenStrain) -> serde_json::Value {
    let transmission = ((s.waterborne as u16 + s.airborne as u16) / 2) as u8;
    serde_json::json!({
        "id": s.id,
        "name": s.name,
        "parent_strain": s.parent_strain,
        "transmission": transmission,
        "severity": s.severity,
        "waterborne": s.waterborne,
        "airborne": s.airborne,
        "born_tick": s.born_tick,
        "origin_tick": s.born_tick,
        "origin_region": s.origin_region,
        "origin_region_name": resolve_region_name(w, s.origin_region),
        "incubation_ticks": s.incubation_ticks,
        "shedding_ticks": s.shedding_ticks,
        "salt_hardy": s.salt_hardy,
        "active_cases": s.active_cases,
        "total_cases": s.total_cases,
    })
}

fn is_storybook_event(ev: &WorldEvent) -> bool {
    if ev.chronicle_tier >= ChronicleTier::Historic {
        return true;
    }
    matches!(
        ev.kind,
        EventKind::TownFestivalHeld
            | EventKind::OutbreakDeclared
            | EventKind::PathogenEmerged
            | EventKind::HealerTreatedOutbreak
            | EventKind::CitizenMilestone
            | EventKind::WorldScarFormed
            | EventKind::ArmyMutinied
            | EventKind::MercenaryDefected
            | EventKind::CoupLaunched
            | EventKind::SovereignExiled
            | EventKind::ActorAbdicated
            | EventKind::CodexAdopted
            | EventKind::CodexInscribed
            | EventKind::SectFounded
            | EventKind::CreedSchism
            | EventKind::RegionCaptured
            | EventKind::BattleResolved
            | EventKind::DebtDefaulted
            | EventKind::CustomsSeized
            | EventKind::VendettaFormed
            | EventKind::ArchiveBurned
            | EventKind::ArchiveStolen
            | EventKind::LegendsMilestone
            | EventKind::GmInjection
            | EventKind::CourierDelivered
            | EventKind::CourierAltered
    )
}

fn person_live_world_pos(w: &sim_core::WorldState, p: &Person) -> (f32, f32) {
    if p.world_x > 0.0 || p.world_y > 0.0 {
        (p.world_x, p.world_y)
    } else {
        w.worldmap.person_world_pos(p.region_id, p.x, p.y)
    }
}

fn carry_item_name(carrying: Option<(CarryKind, u8)>) -> Option<String> {
    let (kind, _) = carrying?;
    serde_json::to_value(kind)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .or_else(|| Some(format!("{kind:?}")))
}

/// Live individual human & 32x32 cellular biosphere detail for a single settlement (`GET /v1/spectator/town?region=eN`).
pub async fn get_town_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TownQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let mode = auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let is_historical = historical.is_some();
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let rid = match q.region.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => parse_entity_id(raw).ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody {
                    code: "bad_region_id".into(),
                    message: format!("invalid region id '{raw}'"),
                }),
            )
        })?,
        None => w.graph.regions.keys().next().copied().ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ApiErrorBody {
                    code: "not_found".into(),
                    message: "no regions available in world".into(),
                }),
            )
        })?,
    };

    let region = w.graph.regions.get(&rid).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("region {rid} not found"),
            }),
        )
    })?;

    let fallback_bio;
    let bio = match w.biospheres.get(&rid) {
        Some(b) => b,
        None => {
            fallback_bio = BiosphereGrid::new(rid);
            &fallback_bio
        }
    };
    let cell_count = bio.cells.len();
    let mut water = Vec::with_capacity(cell_count);
    let mut salt = Vec::with_capacity(cell_count);
    let mut organic = Vec::with_capacity(cell_count);
    let mut organism = Vec::with_capacity(cell_count);
    let mut biomass = Vec::with_capacity(cell_count);
    let mut pathogen_id = Vec::with_capacity(cell_count);
    let mut pathogen_load = Vec::with_capacity(cell_count);
    for c in &bio.cells {
        water.push(c.water);
        salt.push(c.salt);
        organic.push(c.organic);
        organism.push(organism_code(c.organism));
        biomass.push(c.biomass);
        pathogen_id.push(c.pathogen_id);
        pathogen_load.push(c.pathogen_load);
    }

    let person_names: std::collections::HashMap<u32, &str> = w
        .people
        .iter()
        .map(|p| (p.id, p.name.as_str()))
        .collect();
    let workplace_names: std::collections::HashMap<u32, &str> = w
        .workplaces
        .iter()
        .map(|wp| (wp.id, wp.name.as_str()))
        .collect();

    let mut people_json: Vec<serde_json::Value> = Vec::new();
    let mut population = 0usize;
    let mut sick_count = 0usize;
    let mut mood_sum = 0i64;
    for p in w.people.iter().filter(|p| p.alive && p.region_id == rid) {
        population += 1;
        if p.infection_stage != InfectionStage::Healthy {
            sick_count += 1;
        }
        mood_sum += p.mood as i64;
        let ties: Vec<serde_json::Value> = p
            .ties
            .iter()
            .map(|t| {
                serde_json::json!({
                    "other_id": t.other_id,
                    "other_name": person_names.get(&t.other_id).copied().unwrap_or("Unknown"),
                    "kind": t.kind,
                    "strength": t.strength,
                })
            })
            .collect();
        let mut sorted_skills: Vec<(u8, u32, String, String)> = p
            .skills
            .iter()
            .map(|&(sid, level)| {
                if let Some(def) = w.skill_registry.get(sid) {
                    (level, sid, def.code.clone(), def.name.clone())
                } else {
                    (level, sid, format!("skill_{sid}"), format!("Skill #{sid}"))
                }
            })
            .collect();
        sorted_skills.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let skills_json: Vec<serde_json::Value> = sorted_skills
            .into_iter()
            .map(|(level, id, code, name)| {
                serde_json::json!({
                    "id": id,
                    "code": code,
                    "name": name,
                    "level": level,
                })
            })
            .collect();
        let workplace_name = p
            .workplace_id
            .and_then(|wid| workplace_names.get(&wid).copied());
        let (world_x, world_y) = person_live_world_pos(w, p);
        people_json.push(serde_json::json!({
            "id": p.id,
            "name": p.name,
            "age_seasons": p.age_seasons,
            "household_id": p.household_id,
            "x": p.x,
            "y": p.y,
            "home_x": p.home_x,
            "home_y": p.home_y,
            "home_wx": p.home_wx,
            "home_wy": p.home_wy,
            "world_x": world_x,
            "world_y": world_y,
            "work_x": p.work_x,
            "work_y": p.work_y,
            "target_x": p.target_x,
            "target_y": p.target_y,
            "role": p.role,
            "emergent_title": p.emergent_title,
            "activity_label": p.activity_label,
            "workplace_id": p.workplace_id,
            "workplace_name": workplace_name,
            "creed": p.creed,
            "fsm_state": p.fsm_state,
            "hunger": p.hunger,
            "thirst": p.thirst,
            "energy": p.energy,
            "health": p.health,
            "mood": p.mood,
            "stress": p.stress,
            "honesty": p.honesty,
            "diligence": p.diligence,
            "sociability": p.sociability,
            "skill": p.skill,
            "aptitudes": {
                "strength": p.aptitudes.strength,
                "dexterity": p.aptitudes.dexterity,
                "wit": p.aptitudes.wit,
                "attunement": p.aptitudes.attunement,
                "presence": p.aptitudes.presence,
            },
            "skills": skills_json,
            "coin": p.coin,
            "carrying": carry_item_name(p.carrying),
            "infection_strain": p.infection_strain,
            "infection_stage": p.infection_stage,
            "immune_strains": p.immune_strains,
            "ties": ties,
            "journal": p.journal,
        }));
    }

    let avg_mood = if population > 0 {
        ((mood_sum as f64 / population as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };

    let building_count = w
        .districts
        .get(&rid)
        .map(|grid| {
            grid.cells
                .iter()
                .filter(|c| {
                    c.is_complete()
                        && !matches!(c.kind, DistrictTileKind::Road | DistrictTileKind::Canal)
                })
                .count()
        })
        .unwrap_or(0);

    let festivals_ready = population > 0 && sick_count == 0 && avg_mood >= 20.0;
    let pathogen_strains: Vec<serde_json::Value> = w
        .pathogen_strains
        .values()
        .map(|s| pathogen_strain_json(w, s))
        .collect();
    let region_workplaces: Vec<serde_json::Value> = w
        .workplaces
        .iter()
        .filter(|wp| wp.region_id == rid)
        .map(|wp| {
            let primary_skill_name = w
                .skill_registry
                .get(wp.primary_skill_id)
                .map(|s| s.name.as_str())
                .unwrap_or("Unknown");
            serde_json::json!({
                "id": wp.id,
                "name": wp.name,
                "kind": wp.kind,
                "kind_label": wp.kind.label(),
                "region_id": wp.region_id,
                "x": wp.x,
                "y": wp.y,
                "worker_count": wp.worker_ids.len(),
                "max_workers": wp.max_workers,
                "wage_offer": wp.wage_offer,
                "input_item": wp.input_item,
                "input_stock": wp.input_stock,
                "output_item": wp.output_item,
                "output_stock": wp.output_stock,
                "total_produced": wp.total_produced,
                "primary_skill_id": wp.primary_skill_id,
                "primary_skill_name": primary_skill_name,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "access_mode": mode.as_str(),
        "tick": w.tick,
        "season": w.season(),
        "is_historical": is_historical,
        "region_id": rid,
        "region_name": region.name,
        "biosphere": {
            "width": bio.width,
            "height": bio.height,
            "water": water,
            "salt": salt,
            "organic": organic,
            "organism": organism,
            "biomass": biomass,
            "pathogen_id": pathogen_id,
            "pathogen_load": pathogen_load,
        },
        "people": people_json,
        "workplaces": region_workplaces,
        "skill_registry_count": w.skill_registry.skills.len(),
        "pathogen_strains": pathogen_strains,
        "summary": {
            "population": population,
            "sick_count": sick_count,
            "avg_mood": avg_mood,
            "building_count": building_count,
            "festivals_ready": festivals_ready,
        },
    })))
}

#[derive(Deserialize)]
pub struct WorkplaceQuery {
    pub id: Option<u32>,
    pub x: Option<u16>,
    pub y: Option<u16>,
    pub token: Option<String>,
}

/// Live workplace inspection by id or exact `(x, y)` world tile (`GET /v1/spectator/workplace`).
pub async fn get_workplace_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorkplaceQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;

    let wp = if let Some(id) = q.id {
        w.workplaces.iter().find(|wp| wp.id == id)
    } else if let (Some(x), Some(y)) = (q.x, q.y) {
        w.workplaces.iter().find(|wp| wp.x == x && wp.y == y)
    } else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_query".into(),
                message: "provide either ?id=<workplace_id> or ?x=<x>&y=<y>".into(),
            }),
        ));
    };

    let Some(wp) = wp else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: "workplace not found".into(),
            }),
        ));
    };

    let primary_skill = w.skill_registry.get(wp.primary_skill_id);
    let primary_skill_code = primary_skill.map(|s| s.code.as_str()).unwrap_or("");
    let primary_skill_name = primary_skill.map(|s| s.name.as_str()).unwrap_or("Unknown");
    let primary_aptitude = primary_skill
        .map(|s| protocol::skills::aptitude_name(s.primary_aptitude))
        .unwrap_or("wit");

    let worker_set: std::collections::BTreeSet<u32> = wp.worker_ids.iter().copied().collect();
    let mut workers: Vec<serde_json::Value> = Vec::new();
    let mut skill_sum: u64 = 0;
    for p in w
        .people
        .iter()
        .filter(|p| p.alive && (worker_set.contains(&p.id) || p.workplace_id == Some(wp.id)))
    {
        let skill_level = p
            .skills
            .iter()
            .find(|(sid, _)| *sid == wp.primary_skill_id)
            .map(|(_, lvl)| *lvl)
            .unwrap_or(p.skill);
        skill_sum += skill_level as u64;
        let (wx, wy) = person_live_world_pos(w, p);
        workers.push(serde_json::json!({
            "id": p.id,
            "name": p.name,
            "emergent_title": p.emergent_title,
            "activity_label": p.activity_label,
            "skill_level": skill_level,
            "health": p.health,
            "mood": p.mood,
            "x": wx,
            "y": wy,
            "home_wx": p.home_wx,
            "home_wy": p.home_wy,
            "carrying": carry_item_name(p.carrying),
        }));
    }

    let worker_count = workers.len();
    let avg_skill = if worker_count > 0 {
        ((skill_sum as f64 / worker_count as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let owner_name = wp.owner_actor.map(|aid| resolve_actor_name(w, aid));

    Ok(Json(serde_json::json!({
        "id": wp.id,
        "name": wp.name,
        "kind": wp.kind,
        "kind_label": wp.kind.label(),
        "region_id": wp.region_id,
        "region_name": resolve_region_name(w, wp.region_id),
        "x": wp.x,
        "y": wp.y,
        "owner_actor": wp.owner_actor,
        "owner_name": owner_name,
        "primary_skill_id": wp.primary_skill_id,
        "primary_skill_code": primary_skill_code,
        "primary_skill_name": primary_skill_name,
        "primary_aptitude": primary_aptitude,
        "max_workers": wp.max_workers,
        "worker_count": worker_count,
        "wage_offer": wp.wage_offer,
        "avg_skill": avg_skill,
        "input_item": wp.input_item,
        "input_stock": wp.input_stock,
        "output_item": wp.output_item,
        "output_stock": wp.output_stock,
        "output_per_shift": wp.output_per_shift,
        "total_produced": wp.total_produced,
        "active_tech_name": wp.active_tech_name,
        "recent_log": wp.recent_log,
        "workers": workers,
    })))
}

fn collect_cart_regions(w: &sim_core::WorldState) -> Vec<RegionId> {
    let mut cart_bp_names: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut regions: std::collections::BTreeSet<RegionId> = std::collections::BTreeSet::new();
    for bp in &w.tech_blueprints {
        let code_l = bp.code.to_ascii_lowercase();
        let is_hauling = bp.domain == TechDomain::Hauling
            || bp.rolling_factor_x10 > 10
            || code_l.contains("cart")
            || code_l.contains("wagon");
        if is_hauling {
            cart_bp_names.insert(bp.name.to_ascii_lowercase());
            cart_bp_names.insert(code_l);
            if bp.adopted_workplaces > 0 {
                regions.insert(bp.origin_region_id);
            }
        }
    }
    for wp in &w.workplaces {
        if let Some(ref tech_name) = wp.active_tech_name {
            let tl = tech_name.to_ascii_lowercase();
            if cart_bp_names.contains(&tl)
                || tl.contains("cart")
                || tl.contains("wagon")
                || tl.contains("axle")
            {
                regions.insert(wp.region_id);
            }
        }
    }
    regions.into_iter().collect()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn region_is_abandoned(w: &sim_core::WorldState, rid: RegionId) -> bool {
    w.worldmap
        .settlement_anchor(rid)
        .map(|anc| w.worldmap.get_structure(anc.x, anc.y) == STRUCT_RUIN_SITE)
        .unwrap_or(false)
}

fn compute_power_grid_metrics(g: &PowerGridState) -> (u32, f64, bool) {
    let net_watts = g.generated_watts.saturating_sub(g.line_loss_watts);
    let brownout = g.consumed_watts > net_watts || (g.generated_watts > 0 && net_watts < 260);
    let power_ratio = if g.consumed_watts > 0 {
        round2((net_watts as f64 / g.consumed_watts as f64).clamp(0.0, 1.0))
    } else {
        1.0
    };
    (net_watts, power_ratio, brownout)
}

fn build_active_sieges_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    let default_x = w.worldmap.width / 2;
    let default_y = w.worldmap.height / 2;
    w.active_sieges
        .iter()
        .map(|s| {
            let (x, y) = w
                .worldmap
                .settlement_anchor(s.region_id)
                .map(|a| (a.x, a.y))
                .unwrap_or((default_x, default_y));
            let defender_name = s.defender_actor_id.map(|aid| resolve_actor_name(w, aid));
            serde_json::json!({
                "region_id": s.region_id,
                "region_name": resolve_region_name(w, s.region_id),
                "levy_id": s.levy_id,
                "attacker_actor_id": s.attacker_actor_id,
                "attacker_name": resolve_actor_name(w, s.attacker_actor_id),
                "defender_actor_id": s.defender_actor_id,
                "defender_name": defender_name,
                "ticks": s.ticks,
                "required_ticks": s.required_ticks,
                "x": x,
                "y": y,
            })
        })
        .collect()
}

fn build_water_grievances_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    let default_x = w.worldmap.width / 2;
    let default_y = w.worldmap.height / 2;
    let mut out = Vec::new();
    for (&down_rid, down_rm) in &w.region_river_metrics {
        if down_rm.effluent < 0.30 && down_rm.water_flow >= 0.72 {
            continue;
        }
        let Some(down_actor) = w.graph.region_controller.get(&down_rid).copied().flatten() else {
            continue;
        };
        let (x, y) = w
            .worldmap
            .settlement_anchor(down_rid)
            .map(|a| (a.x, a.y))
            .unwrap_or((default_x, default_y));
        for (&up_rid, up_rm) in &w.region_river_metrics {
            if up_rid == down_rid
                || up_rm.river_id != down_rm.river_id
                || up_rm.river_pos_pct >= down_rm.river_pos_pct
            {
                continue;
            }
            let Some(up_actor) = w.graph.region_controller.get(&up_rid).copied().flatten() else {
                continue;
            };
            if up_actor == down_actor {
                continue;
            }
            out.push(serde_json::json!({
                "river_id": down_rm.river_id,
                "upstream_region_id": up_rid,
                "upstream_region_name": resolve_region_name(w, up_rid),
                "upstream_actor_id": up_actor,
                "upstream_actor_name": resolve_actor_name(w, up_actor),
                "downstream_region_id": down_rid,
                "downstream_region_name": resolve_region_name(w, down_rid),
                "downstream_actor_id": down_actor,
                "downstream_actor_name": resolve_actor_name(w, down_actor),
                "effluent": round2(down_rm.effluent),
                "water_flow": round2(down_rm.water_flow),
                "x": x,
                "y": y,
            }));
        }
    }
    out
}

fn compute_total_world_coin_json(w: &sim_core::WorldState) -> serde_json::Value {
    let treasuries: f64 = w.currencies.values().map(|c| c.treasury_coin).sum();
    let citizen_savings: f64 = w
        .people
        .iter()
        .filter(|p| p.alive)
        .map(|p| p.coin_savings)
        .sum();
    let exchange_reserves: f64 = w.exchange_houses.values().map(|h| h.reserve_coin).sum();
    let futures_escrow = w.futures_escrow_coin;
    let total = treasuries + citizen_savings + exchange_reserves + futures_escrow;
    serde_json::json!({
        "treasuries": round2(treasuries),
        "citizen_savings": round2(citizen_savings),
        "exchange_reserves": round2(exchange_reserves),
        "futures_escrow": round2(futures_escrow),
        "total": round2(total),
    })
}

fn build_exchange_houses_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    w.exchange_houses
        .values()
        .map(|h| {
            serde_json::json!({
                "region_id": h.region_id,
                "region_name": resolve_region_name(w, h.region_id),
                "owner_actor": h.owner_actor,
                "owner_name": resolve_actor_name(w, h.owner_actor),
                "founded_tick": h.founded_tick,
                "reserve_coin": round2(h.reserve_coin),
                "deposits_coin": round2(h.deposits_coin),
                "loans_outstanding": round2(h.loans_outstanding),
                "interest_rate": h.interest_rate,
                "run_active": h.run_active,
                "last_run_tick": h.last_run_tick,
            })
        })
        .collect()
}

fn build_river_dams_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    w.river_dams
        .values()
        .map(|d| {
            serde_json::json!({
                "region_id": d.region_id,
                "region_name": resolve_region_name(w, d.region_id),
                "owner_actor": d.owner_actor,
                "owner_name": resolve_actor_name(w, d.owner_actor),
                "built_tick": d.built_tick,
                "integrity": round2(d.integrity),
                "upstream_bonus": round2(d.upstream_bonus),
                "downstream_cut": round2(d.downstream_cut),
            })
        })
        .collect()
}

fn build_civic_edicts_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    w.civic_edicts
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "name": e.name,
                "region_id": e.region_id,
                "region_name": resolve_region_name(w, e.region_id),
                "actor_id": e.actor_id,
                "actor_name": resolve_actor_name(w, e.actor_id),
                "kind": e.kind,
                "kind_label": e.kind.label(),
                "enacted_tick": e.enacted_tick,
                "clarity": round2(e.clarity),
                "drifted": e.drifted,
                "drift_note": e.drift_note,
            })
        })
        .collect()
}

fn build_domestic_petitions_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    w.domestic_petitions
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "tick": p.tick,
                "region_id": p.region_id,
                "region_name": resolve_region_name(w, p.region_id),
                "target_actor_id": p.target_actor_id,
                "target_actor_name": resolve_actor_name(w, p.target_actor_id),
                "faction_role": p.faction_role,
                "author_name": p.author_name,
                "title": p.title,
                "demand_kind": p.demand_kind,
                "body": p.body,
                "acknowledged": p.acknowledged,
                "sovereign_response": p.sovereign_response,
                "response_tick": p.response_tick,
            })
        })
        .collect()
}

fn build_corridors_summary_json(w: &sim_core::WorldState) -> Vec<serde_json::Value> {
    w.worldmap
        .corridors
        .iter()
        .map(|c| {
            serde_json::json!({
                "from_region": c.from_region,
                "from_name": resolve_region_name(w, c.from_region),
                "to_region": c.to_region,
                "to_name": resolve_region_name(w, c.to_region),
                "length": c.length,
                "tier": c.tier,
                "tier_name": corridor_tier_name(c.tier),
                "speed_mult": corridor_tier_speed_mult(c.tier),
            })
        })
        .collect()
}

fn workplace_stall_reason(w: &sim_core::WorldState, wp: &Workplace) -> Option<String> {
    if wp.striking_until_tick > w.tick {
        return Some("on_strike".into());
    }
    if let Some(reason) = w.region_inventories.get(&wp.region_id).and_then(|inv| {
        let prefix = format!("{}: ", wp.name);
        inv.stalled_workplaces
            .iter()
            .find_map(|s| s.strip_prefix(&prefix).map(|r| r.to_string()))
    }) {
        return Some(reason);
    }
    if wp.worker_ids.is_empty() {
        return Some("no_workers".into());
    }
    if let Some(last) = wp.recent_log.last() {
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
            return Some(detail.to_string());
        }
    }
    None
}

fn skill_origin_label(origin: &SkillOrigin) -> String {
    match origin {
        SkillOrigin::BaseCraft => "base_craft".to_string(),
        SkillOrigin::MaterialProcess { material } => format!("material_process:{material}"),
        SkillOrigin::TechBlueprint { blueprint_id } => format!("tech_blueprint:{blueprint_id}"),
        SkillOrigin::GuildDoctrine { code, .. } => format!("guild_doctrine:{code}"),
    }
}

/// Tech blueprints, regional power grids, and base material physics (`GET /v1/spectator/tech`).
pub async fn get_tech_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let default_x = w.worldmap.width / 2;
    let default_y = w.worldmap.height / 2;

    let blueprints: Vec<serde_json::Value> = w
        .tech_blueprints
        .iter()
        .map(|bp| {
            let (anchor_x, anchor_y) = w
                .worldmap
                .settlement_anchor(bp.origin_region_id)
                .map(|s| (s.x, s.y))
                .unwrap_or((default_x, default_y));
            let couplers: Vec<String> = bp.couplers.iter().map(|c| c.label()).collect();
            let known_by_actors: Vec<u64> = bp.known_by_actors.iter().map(|a| a.0).collect();
            serde_json::json!({
                "id": bp.id,
                "code": bp.code,
                "name": bp.name,
                "domain": bp.domain.code(),
                "domain_label": bp.domain.label(),
                "couplers": couplers,
                "inventor_person_id": bp.inventor_person_id,
                "inventor_name": bp.inventor_name,
                "origin_region_id": bp.origin_region_id,
                "origin_region_name": resolve_region_name(w, bp.origin_region_id),
                "origin_x": anchor_x,
                "origin_y": anchor_y,
                "discovered_tick": bp.discovered_tick,
                "minted_skill_id": bp.minted_skill_id,
                "minted_skill_name": bp.minted_skill_name,
                "power_watts": bp.power_watts,
                "grid_watts": bp.grid_watts,
                "efficiency_pct": bp.efficiency_pct,
                "reliability_pct": bp.reliability_pct,
                "rolling_factor_x10": bp.rolling_factor_x10,
                "adopted_workplaces": bp.adopted_workplaces,
                "codex_archive_id": bp.codex_archive_id,
                "known_by_actors": known_by_actors,
            })
        })
        .collect();

    let power_grids: Vec<serde_json::Value> = w
        .power_grids
        .values()
        .map(|g| {
            let (anchor_x, anchor_y) = w
                .worldmap
                .settlement_anchor(g.region_id)
                .map(|s| (s.x, s.y))
                .unwrap_or((default_x, default_y));
            let (net_watts, power_ratio, brownout) = compute_power_grid_metrics(g);
            let stalled_workplaces: Vec<String> = w
                .region_inventories
                .get(&g.region_id)
                .map(|inv| inv.stalled_workplaces.clone())
                .unwrap_or_default();
            serde_json::json!({
                "region_id": g.region_id,
                "region_name": resolve_region_name(w, g.region_id),
                "x": anchor_x,
                "y": anchor_y,
                "conductor": g.conductor_mat.label(),
                "conductor_code": g.conductor_mat.code(),
                "generated_watts": g.generated_watts,
                "consumed_watts": g.consumed_watts,
                "line_loss_watts": g.line_loss_watts,
                "net_watts": net_watts,
                "power_ratio": power_ratio,
                "brownout": brownout,
                "powered_workplaces": g.powered_workplaces,
                "stalled_workplaces": stalled_workplaces,
                "pole_count": g.pole_tiles.len(),
                "links": g.links,
            })
        })
        .collect();

    let mut skill_live_stats: std::collections::HashMap<u32, (u32, u8)> =
        std::collections::HashMap::new();
    for p in w.people.iter().filter(|p| p.alive) {
        for &(sid, lvl) in &p.skills {
            if lvl > 0 {
                let entry = skill_live_stats.entry(sid).or_insert((0, 0));
                entry.0 = entry.0.saturating_add(1);
                if lvl > entry.1 {
                    entry.1 = lvl;
                }
            }
        }
    }
    let mut ranked_skills: Vec<(&SkillDef, u32, u8)> = w
        .skill_registry
        .skills
        .iter()
        .map(|s| {
            let (live_count, max_level) = skill_live_stats.get(&s.id).copied().unwrap_or((0, 0));
            let practitioners = if live_count > 0 {
                live_count
            } else {
                s.practitioners
            };
            (s, practitioners, max_level)
        })
        .collect();
    ranked_skills.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| a.0.id.cmp(&b.0.id))
    });
    let skills_summary: Vec<serde_json::Value> = ranked_skills
        .into_iter()
        .take(32)
        .map(|(s, practitioners, max_level)| {
            serde_json::json!({
                "id": s.id,
                "code": s.code,
                "name": s.name,
                "origin": skill_origin_label(&s.origin),
                "practitioners": practitioners,
                "max_level": max_level,
            })
        })
        .collect();

    let materials: Vec<serde_json::Value> = MaterialKind::all()
        .iter()
        .map(|m| {
            let p = m.props();
            serde_json::json!({
                "code": m.code(),
                "label": m.label(),
                "density": p.density,
                "hardness": p.hardness,
                "tensile": p.tensile,
                "melt_temp": p.melt_temp,
                "pressure_seal": p.pressure_seal,
                "conductivity": p.conductivity,
                "energy_density": p.energy_density,
                "workability": p.workability,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "blueprints": blueprints,
        "power_grids": power_grids,
        "skills_summary": skills_summary,
        "materials": materials,
    })))
}

fn levy_is_active(levy: &CitizenLevy) -> bool {
    levy.status != LevyStatus::Demobilized
}

/// Regional ideologies, citizen levies, supply trains, and chokepoint skirmishes (`GET /v1/spectator/conflict`).
pub async fn get_conflict_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let default_x = w.worldmap.width / 2;
    let default_y = w.worldmap.height / 2;

    let person_by_id: std::collections::HashMap<u32, &Person> =
        w.people.iter().map(|p| (p.id, p)).collect();

    let ideologies: Vec<serde_json::Value> = w
        .region_ideologies
        .values()
        .map(|st| {
            let actor_id = w.graph.region_controller.get(&st.region_id).copied().flatten();
            let actor_name = actor_id.map(|aid| resolve_actor_name(w, aid));
            let (ax, ay) = w
                .worldmap
                .settlement_anchor(st.region_id)
                .map(|s| (s.x, s.y))
                .unwrap_or((default_x, default_y));
            serde_json::json!({
                "region_id": st.region_id,
                "region_name": resolve_region_name(w, st.region_id),
                "actor_id": actor_id,
                "actor_name": actor_name,
                "x": ax,
                "y": ay,
                "commons_vs_guild": st.profile.commons_vs_guild,
                "ecology_vs_industry": st.profile.ecology_vs_industry,
                "open_vs_secret": st.profile.open_vs_secret,
                "autonomy_vs_state": st.profile.autonomy_vs_state,
                "dominant_ethos": st.dominant_ethos,
                "drift_summary": st.drift_summary,
                "war_weariness": st.war_weariness,
                "tension_score": st.tension_score,
            })
        })
        .collect();

    let levies: Vec<serde_json::Value> = w
        .levies
        .iter()
        .map(|levy| {
            let route_tiles: Vec<[u16; 2]> =
                levy.route_tiles.iter().map(|&(tx, ty)| [tx, ty]).collect();
            let chokepoint_tile: Option<[u16; 2]> =
                levy.chokepoint_tile.map(|(tx, ty)| [tx, ty]);
            let members: Vec<serde_json::Value> = levy
                .member_person_ids
                .iter()
                .filter_map(|pid| {
                    person_by_id.get(pid).map(|p| {
                        serde_json::json!({
                            "id": p.id,
                            "name": p.name,
                            "emergent_title": p.emergent_title,
                            "health": p.health,
                        })
                    })
                })
                .collect();
            serde_json::json!({
                "id": levy.id,
                "name": levy.name,
                "actor_id": levy.actor_id,
                "actor_name": resolve_actor_name(w, levy.actor_id),
                "home_region_id": levy.home_region_id,
                "home_region_name": resolve_region_name(w, levy.home_region_id),
                "target_region_id": levy.target_region_id,
                "target_region_name": resolve_region_name(w, levy.target_region_id),
                "x": levy.x,
                "y": levy.y,
                "route_tiles": route_tiles,
                "chokepoint_tile": chokepoint_tile,
                "member_count": levy.member_person_ids.len(),
                "members": members,
                "gear_tier": levy.gear_tier.code(),
                "gear_label": levy.gear_label,
                "gear_units_crafted": levy.gear_units_crafted,
                "supply_rations": levy.supply_rations,
                "morale": levy.morale,
                "strength_score": levy.strength_score,
                "status": levy.status.code(),
                "status_label": levy.status.label(),
                "created_tick": levy.created_tick,
            })
        })
        .collect();

    let supply_trains: Vec<serde_json::Value> = w
        .supply_trains
        .iter()
        .map(|st| {
            serde_json::json!({
                "id": st.id,
                "levy_id": st.levy_id,
                "actor_id": st.actor_id,
                "origin_region_id": st.origin_region_id,
                "origin_region_name": resolve_region_name(w, st.origin_region_id),
                "x": st.x,
                "y": st.y,
                "mode": st.mode.code(),
                "mode_label": st.mode.label(),
                "cargo_rations": st.cargo_rations,
                "returning": st.returning,
                "intercepted": st.intercepted,
            })
        })
        .collect();

    let skirmishes: Vec<serde_json::Value> = w
        .skirmishes
        .iter()
        .map(|sk| {
            serde_json::json!({
                "id": sk.id,
                "tick": sk.tick,
                "x": sk.x,
                "y": sk.y,
                "terrain_note": sk.terrain_note,
                "attacker_levy_id": sk.attacker_levy_id,
                "attacker_actor_id": sk.attacker_actor_id,
                "attacker_name": resolve_actor_name(w, sk.attacker_actor_id),
                "defender_levy_id": sk.defender_levy_id,
                "defender_actor_id": sk.defender_actor_id,
                "defender_name": resolve_actor_name(w, sk.defender_actor_id),
                "winner_actor_id": sk.winner_actor_id,
                "winner_name": resolve_actor_name(w, sk.winner_actor_id),
                "casualties_attacker": sk.casualties_attacker,
                "casualties_defender": sk.casualties_defender,
                "summary": sk.summary,
            })
        })
        .collect();

    let active_sieges = build_active_sieges_json(w);
    let water_grievances = build_water_grievances_json(w);

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "ideologies": ideologies,
        "levies": levies,
        "supply_trains": supply_trains,
        "skirmishes": skirmishes,
        "active_sieges": active_sieges,
        "water_grievances": water_grievances,
    })))
}

/// Physical commodity warehouses, clearing houses, active trade convoys, futures contracts,
/// metal-backed minting ledger, and sovereign trade policies (`GET /v1/spectator/economy`).
pub async fn get_economy_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let conservation = serde_json::json!({
        "extracted": w.global_conservation.extracted,
        "processed_in": w.global_conservation.processed_in,
        "processed_out": w.global_conservation.processed_out,
        "sunk_consumed": w.global_conservation.sunk_consumed,
        "minted_metal": w.global_conservation.minted_metal,
        "in_transit": w.global_conservation.in_transit,
    });

    let warehouses: Vec<serde_json::Value> = w
        .graph
        .regions
        .keys()
        .copied()
        .map(|rid| {
            let actor_id = w.graph.region_controller.get(&rid).copied().flatten();
            let actor_name = actor_id.map(|aid| resolve_actor_name(w, aid));
            let inv = w.region_inventories.get(&rid);
            let mkt = w.commodity_markets.get(&rid);
            let quotes: Vec<serde_json::Value> = CommodityKind::all()
                .iter()
                .filter_map(|&c| {
                    let quote = mkt.and_then(|m| m.get(&c));
                    let stock = inv
                        .map(|i| i.get(c))
                        .or_else(|| quote.map(|q| q.stock))
                        .unwrap_or(0);
                    if stock == 0 && quote.is_none() {
                        return None;
                    }
                    let spot = quote.map(|q| q.spot_price).unwrap_or_else(|| c.base_price());
                    let bid = quote.map(|q| q.bid_price).unwrap_or(spot * 0.95);
                    let ask = quote.map(|q| q.ask_price).unwrap_or(spot * 1.05);
                    let trend_pct = quote.map(|q| q.price_trend_pct).unwrap_or(0.0);
                    Some(serde_json::json!({
                        "code": c.code(),
                        "label": c.label(),
                        "stock": stock,
                        "spot_price": spot,
                        "bid_price": bid,
                        "ask_price": ask,
                        "trend_pct": trend_pct,
                        "is_metal": c.is_metal(),
                        "is_fuel": c.is_fuel(),
                    }))
                })
                .collect();
            serde_json::json!({
                "region_id": rid,
                "region_name": resolve_region_name(w, rid),
                "actor_id": actor_id,
                "actor_name": actor_name,
                "extracted_total": inv.map(|i| i.extracted_total).unwrap_or(0),
                "processed_total": inv.map(|i| i.processed_total).unwrap_or(0),
                "consumed_total": inv.map(|i| i.consumed_total).unwrap_or(0),
                "imported_total": inv.map(|i| i.imported_total).unwrap_or(0),
                "exported_total": inv.map(|i| i.exported_total).unwrap_or(0),
                "stalled_workplaces": inv.map(|i| i.stalled_workplaces.clone()).unwrap_or_default(),
                "tools_count": inv.map(|i| i.get(CommodityKind::Tools)).unwrap_or(0),
                "bread_count": inv.map(|i| i.get(CommodityKind::Bread)).unwrap_or(0),
                "grain_count": inv.map(|i| i.get(CommodityKind::Grain)).unwrap_or(0),
                "quotes": quotes,
            })
        })
        .collect();

    let clearing_houses: Vec<serde_json::Value> = w
        .clearing_houses
        .values()
        .map(|ch| {
            serde_json::json!({
                "pair_key": ch.pair_key,
                "actor_a": ch.actor_a,
                "actor_a_name": resolve_actor_name(w, ch.actor_a),
                "actor_b": ch.actor_b,
                "actor_b_name": resolve_actor_name(w, ch.actor_b),
                "region_a_name": resolve_region_name(w, ch.region_a),
                "region_b_name": resolve_region_name(w, ch.region_b),
                "gross_a_to_b": ch.gross_a_to_b,
                "gross_b_to_a": ch.gross_b_to_a,
                "net_balance_a": ch.net_balance_a,
                "fx_a_per_b": ch.fx_a_per_b,
                "total_shipments": ch.total_shipments,
                "total_tariffs": ch.total_tariffs,
                "last_settlement_tick": ch.last_settlement_tick,
            })
        })
        .collect();

    let convoys: Vec<serde_json::Value> = w
        .trade_convoys
        .iter()
        .map(|cv| {
            serde_json::json!({
                "id": cv.id,
                "origin_region_name": resolve_region_name(w, cv.origin_region_id),
                "dest_region_name": resolve_region_name(w, cv.dest_region_id),
                "seller_actor_id": cv.seller_actor_id,
                "seller_name": resolve_actor_name(w, cv.seller_actor_id),
                "buyer_actor_id": cv.buyer_actor_id,
                "buyer_name": resolve_actor_name(w, cv.buyer_actor_id),
                "commodity": cv.commodity.code(),
                "commodity_label": cv.commodity.label(),
                "qty": cv.qty,
                "unit_price": cv.unit_price,
                "tariff_paid": cv.tariff_paid,
                "mode": cv.mode.code(),
                "mode_label": cv.mode.label(),
                "x": cv.x,
                "y": cv.y,
                "is_state_caravan": cv.is_state_caravan,
                "intercepted": cv.intercepted,
                "is_bullion_settlement": cv.is_bullion_settlement,
            })
        })
        .collect();

    let futures: Vec<serde_json::Value> = w
        .futures_contracts
        .iter()
        .map(|fc| {
            serde_json::json!({
                "id": fc.id,
                "actor_id": fc.actor_id,
                "actor_name": resolve_actor_name(w, fc.actor_id),
                "region_name": resolve_region_name(w, fc.region_id),
                "commodity": fc.commodity.code(),
                "commodity_label": fc.commodity.label(),
                "is_long": fc.is_long,
                "qty": fc.qty,
                "strike_price": fc.strike_price,
                "created_tick": fc.created_tick,
                "maturity_tick": fc.maturity_tick,
                "settled": fc.settled,
                "settlement_pnl": fc.settlement_pnl,
                "is_speculative_npc": fc.is_speculative_npc,
            })
        })
        .collect();

    let minting_ledger: Vec<serde_json::Value> = w
        .minting_ledger
        .iter()
        .rev()
        .take(100)
        .map(|ml| {
            serde_json::json!({
                "tick": ml.tick,
                "actor_id": ml.actor_id,
                "actor_name": resolve_actor_name(w, ml.actor_id),
                "region_name": resolve_region_name(w, ml.region_id),
                "metal": ml.metal.code(),
                "metal_label": ml.metal.label(),
                "metal_consumed": ml.metal_consumed,
                "coins_minted": ml.coins_minted,
                "purity_after": ml.purity_after,
                "fx_after": ml.fx_after,
            })
        })
        .collect();

    let trade_policies: Vec<serde_json::Value> = w
        .trade_policies
        .iter()
        .map(|(&aid, tp)| {
            let tariffs: Vec<serde_json::Value> = tp
                .tariffs
                .iter()
                .map(|(&c, &rate)| {
                    serde_json::json!({
                        "commodity": c.code(),
                        "rate": rate,
                    })
                })
                .collect();
            let embargo_all: Vec<String> = tp
                .embargo_all
                .iter()
                .map(|&target| resolve_actor_name(w, target))
                .collect();
            let embargoes: Vec<serde_json::Value> = tp
                .embargoes
                .iter()
                .map(|(&target, comms)| {
                    let commodities: Vec<&'static str> = comms.iter().map(|c| c.code()).collect();
                    serde_json::json!({
                        "target_name": resolve_actor_name(w, target),
                        "commodities": commodities,
                    })
                })
                .collect();
            serde_json::json!({
                "actor_id": aid,
                "actor_name": resolve_actor_name(w, aid),
                "tariffs": tariffs,
                "embargo_all": embargo_all,
                "embargoes": embargoes,
            })
        })
        .collect();

    let transit_tolls: Vec<serde_json::Value> = w
        .transit_tolls_collected
        .iter()
        .map(|(&aid, &total_tolls)| {
            serde_json::json!({
                "actor_id": aid,
                "actor_name": resolve_actor_name(w, aid),
                "total_tolls": total_tolls,
            })
        })
        .collect();

    let bilateral_credits: Vec<serde_json::Value> = w
        .bilateral_credits
        .iter()
        .map(|bc| {
            serde_json::json!({
                "id": bc.id,
                "creditor_actor_id": bc.creditor_actor_id,
                "creditor_name": resolve_actor_name(w, bc.creditor_actor_id),
                "debtor_actor_id": bc.debtor_actor_id,
                "debtor_name": resolve_actor_name(w, bc.debtor_actor_id),
                "principal": bc.principal,
                "credit_limit": bc.credit_limit,
                "interest_rate_per_season": bc.interest_rate_per_season,
                "issued_tick": bc.issued_tick,
                "due_tick": bc.due_tick,
                "frozen": bc.frozen,
                "defaulted": bc.defaulted,
            })
        })
        .collect();

    let household_economies: Vec<serde_json::Value> = w
        .household_economies
        .iter()
        .map(|(&rid, he)| {
            serde_json::json!({
                "region_id": rid,
                "region_name": resolve_region_name(w, rid),
                "avg_wage": he.avg_wage,
                "total_wages_paid": he.total_wages_paid,
                "bazaar_spending": he.bazaar_spending,
                "tax_collected": he.tax_collected,
                "avg_savings": he.avg_savings,
                "striking_workplaces": he.striking_workplaces,
                "brain_drain_out": he.brain_drain_out,
                "brain_drain_in": he.brain_drain_in,
            })
        })
        .collect();

    let reserve_currency_name = w
        .reserve_currency_actor
        .map(|aid| resolve_actor_name(w, aid));

    let total_world_coin = compute_total_world_coin_json(w);

    let workplaces_summary: Vec<serde_json::Value> = w
        .workplaces
        .iter()
        .map(|wp| {
            serde_json::json!({
                "id": wp.id,
                "region_id": wp.region_id,
                "region_name": resolve_region_name(w, wp.region_id),
                "owner_actor_id": wp.owner_actor,
                "kind": wp.kind,
                "name": wp.name,
                "workers": wp.worker_ids.len(),
                "max_workers": wp.max_workers,
                "wage_offer": wp.wage_offer,
                "output_per_shift": wp.output_per_shift,
                "total_produced": wp.total_produced,
                "active_tech_name": wp.active_tech_name,
                "striking": wp.striking_until_tick > w.tick,
                "stall_reason": workplace_stall_reason(w, wp),
            })
        })
        .collect();

    let seams_summary: Vec<serde_json::Value> = w
        .worldmap
        .seams
        .iter()
        .map(|seam| {
            let claimed_actor_name = seam
                .claimed_by_actor
                .map(|aid| resolve_actor_name(w, aid));
            serde_json::json!({
                "id": seam.id,
                "name": seam.name,
                "kind": seam.kind,
                "kind_label": seam.kind_name(),
                "x": seam.x,
                "y": seam.y,
                "richness_total": seam.richness_total,
                "deep_prospects": seam.deep_prospects,
                "claimed_by_actor": seam.claimed_by_actor,
                "claimed_actor_name": claimed_actor_name,
                "claimed_region": seam.claimed_region,
                "is_secondary": seam.name.starts_with("Deep "),
            })
        })
        .collect();

    let exchange_houses = build_exchange_houses_json(w);
    let river_dams = build_river_dams_json(w);
    let civic_edicts = build_civic_edicts_json(w);
    let domestic_petitions = build_domestic_petitions_json(w);
    let corridors = build_corridors_summary_json(w);

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "conservation": conservation,
        "futures_escrow_coin": round2(w.futures_escrow_coin),
        "total_world_coin": total_world_coin,
        "warehouses": warehouses,
        "workplaces_summary": workplaces_summary,
        "seams_summary": seams_summary,
        "clearing_houses": clearing_houses,
        "convoys": convoys,
        "futures": futures,
        "minting_ledger": minting_ledger,
        "trade_policies": trade_policies,
        "transit_tolls": transit_tolls,
        "smuggling_incidents": w.smuggling_incidents,
        "reserve_currency_actor": w.reserve_currency_actor.map(|a| a.0),
        "reserve_currency_name": reserve_currency_name,
        "bullion_settlements_total": w.bullion_settlements_total,
        "strikes_total": w.strikes_total,
        "brain_drain_total": w.brain_drain_total,
        "bilateral_credits": bilateral_credits,
        "household_economies": household_economies,
        "exchange_houses": exchange_houses,
        "river_dams": river_dams,
        "civic_edicts": civic_edicts,
        "domestic_petitions": domestic_petitions,
        "corridors": corridors,
    })))
}

/// Full ground-truth world snapshot for the Web Spectator & TUI clients (live or historical `?tick=T`).
pub async fn get_world_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let mode = auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;

    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let is_historical = historical.is_some();
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    #[derive(Default)]
    struct LivingAgg {
        population: usize,
        sick_count: usize,
        mood_sum: i64,
        hunger_sum: u64,
        healers: usize,
        builders: usize,
        active_strain_ids: std::collections::BTreeSet<u16>,
    }
    let mut living_by_region: std::collections::BTreeMap<RegionId, LivingAgg> =
        std::collections::BTreeMap::new();
    for p in w.people.iter().filter(|p| p.alive) {
        let agg = living_by_region.entry(p.region_id).or_default();
        agg.population += 1;
        agg.mood_sum += p.mood as i64;
        agg.hunger_sum += p.hunger as u64;
        if p.infection_stage != InfectionStage::Healthy {
            agg.sick_count += 1;
            if p.infection_strain > 0 {
                agg.active_strain_ids.insert(p.infection_strain);
            }
        }
        if p.role == HumanRole::Healer {
            agg.healers += 1;
        }
        if p.role == HumanRole::Builder {
            agg.builders += 1;
        }
    }

    let regions: Vec<serde_json::Value> = w
        .graph
        .regions
        .values()
        .map(|r| {
            let tdata = w.truth.entities.get(&r.id);
            let ctrl = w.graph.region_controller.get(&r.id).copied().flatten();
            let gov = w
                .graph
                .office_assignment
                .get(&(r.id, OfficeKind::Governor))
                .and_then(|cid| w.graph.characters.get(cid))
                .map(|c| {
                    serde_json::json!({
                        "id": c.id,
                        "name": c.name,
                        "office": c.office,
                        "alive": c.alive,
                        "loyalty": c.loyalty,
                        "greed": c.greed,
                        "ambition": c.ambition,
                        "audit_fear": c.audit_fear,
                        "plotting_coup": c.plotting_coup,
                        "secret_food_stash": c.secret_food_stash,
                        "secret_coin_stash": c.secret_coin_stash,
                        "memories": latest_memories_json(c),
                        "has_vendetta": char_has_vendetta(w, c.id),
                        "person_id": c.person_id,
                    })
                });
            let region_officials: Vec<&sim_core::Character> = w
                .graph
                .characters
                .values()
                .filter(|c| {
                    c.alive
                        && (c.location_region_id == r.id
                            || w.graph.office_assignment.get(&(r.id, c.office)).copied()
                                == Some(c.id))
                })
                .collect();
            let secret_stash_food: i64 = region_officials
                .iter()
                .map(|c| c.secret_food_stash.max(0))
                .sum();
            let contagion_ticks: u32 = w
                .region_contagion_ticks
                .get(&r.id)
                .copied()
                .unwrap_or(0);
            let officials: Vec<serde_json::Value> = region_officials
                .iter()
                .map(|c| {
                    serde_json::json!({
                        "id": c.id,
                        "name": c.name,
                        "office": c.office,
                        "alive": c.alive,
                        "loyalty": c.loyalty,
                        "greed": c.greed,
                        "ambition": c.ambition,
                        "audit_fear": c.audit_fear,
                        "plotting_coup": c.plotting_coup,
                        "secret_food_stash": c.secret_food_stash,
                        "secret_coin_stash": c.secret_coin_stash,
                        "memories": latest_memories_json(c),
                        "has_vendetta": char_has_vendetta(w, c.id),
                        "person_id": c.person_id,
                    })
                })
                .collect();
            let sites: Vec<serde_json::Value> = r
                .site_ids
                .iter()
                .filter_map(|sid| w.graph.sites.get(sid))
                .map(|s| {
                    serde_json::json!({
                        "id": s.id,
                        "name": s.name,
                        "kind": s.site_kind,
                        "tier": s.tier,
                        "integrity": s.integrity,
                        "biography": latest_provenance_json(&s.biography, 6),
                    })
                })
                .collect();
            let scars: Vec<serde_json::Value> = r
                .scars
                .iter()
                .map(|sc| {
                    serde_json::json!({
                        "kind": sc.kind,
                        "formed_tick": sc.formed_tick,
                        "summary": sc.summary,
                    })
                })
                .collect();
            let estates: Vec<serde_json::Value> = w
                .graph
                .estates
                .values()
                .filter(|e| e.region_id == r.id)
                .map(|e| {
                    serde_json::json!({
                        "id": e.id,
                        "kind": e.estate_kind,
                        "influence": e.influence,
                        "loyalty": e.loyalty,
                        "wealth": e.wealth,
                        "unrest": e.unrest,
                    })
                })
                .collect();

            let (sp_food, sp_unr, sp_sal) = if !is_historical {
                rt.region_history
                    .get(&r.id)
                    .map(|h| {
                        let f: Vec<f64> = h.food_days.iter().copied().collect();
                        let u: Vec<f64> = h.unrest.iter().copied().collect();
                        let s: Vec<f64> = h.salinity.iter().copied().collect();
                        (sim_core::sparkline(&f), sim_core::sparkline(&u), sim_core::sparkline(&s))
                    })
                    .unwrap_or_default()
            } else {
                (String::new(), String::new(), String::new())
            };

            // Wave 2A: POP cohorts & creeds aggregation for this region
            let mut cohorts_raw: Vec<&PopCohort> = Vec::new();
            let mut pop_total: i64 = 0;
            let mut creed_totals: std::collections::BTreeMap<&str, i64> =
                std::collections::BTreeMap::new();
            let mut surv_wsum = 0.0_f64;
            let mut mil_wsum = 0.0_f64;
            for &sid in &r.site_ids {
                if let Some(list) = w.pops.get(&sid) {
                    for c in list {
                        if c.size > 0 {
                            cohorts_raw.push(c);
                            pop_total += c.size;
                            *creed_totals.entry(c.creed.as_str()).or_insert(0) += c.size;
                            surv_wsum += c.need_survival * c.size as f64;
                            mil_wsum += c.militancy * c.size as f64;
                        }
                    }
                }
            }
            cohorts_raw.sort_by(|a, b| b.size.cmp(&a.size));

            let (dominant_creed, minority_share, pop_survival, pop_militancy) = if pop_total > 0 {
                let (dom, dom_sz) = creed_totals
                    .into_iter()
                    .max_by_key(|&(_, sz)| sz)
                    .unwrap_or(("", pop_total));
                let min_sh = ((pop_total - dom_sz) as f64 / pop_total as f64).clamp(0.0, 1.0);
                (
                    dom.to_string(),
                    min_sh,
                    (surv_wsum / pop_total as f64).clamp(0.0, 1.0),
                    (mil_wsum / pop_total as f64).clamp(0.0, 1.0),
                )
            } else {
                pop_total = tdata
                    .and_then(|t| t.measured.get("pop.total"))
                    .and_then(|v| v.as_i64())
                    .unwrap_or(0);
                let dom = tdata
                    .and_then(|t| t.measured.get("pop.dominant_creed"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let min_sh = tdata
                    .and_then(|t| t.measured.get("pop.minority_share"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let surv = tdata
                    .and_then(|t| t.measured.get("pop.need_survival"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                let mil = tdata
                    .and_then(|t| t.measured.get("pop.militancy"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                (dom, min_sh, surv, mil)
            };

            let pop_cohorts: Vec<serde_json::Value> = cohorts_raw
                .into_iter()
                .map(|c| {
                    serde_json::json!({
                        "profession": c.profession.as_str(),
                        "creed": c.creed,
                        "size": c.size,
                        "need_survival": c.need_survival,
                        "militancy": c.militancy,
                        "wealth": c.wealth,
                        "literacy": c.literacy,
                    })
                })
                .collect();

            // Wave 2A: Local SiteMarket summary
            let market_json: serde_json::Value = if let Some(mkt) = w
                .graph
                .region_primary_site(r.id)
                .and_then(|sid| w.markets.get(&sid))
            {
                let fp = mkt.prices.get(&ResourceKind::Food).copied().unwrap_or(1.0);
                let off_fp = mkt
                    .official_prices
                    .get(&ResourceKind::Food)
                    .copied()
                    .unwrap_or(fp);
                let wp = mkt.prices.get(&ResourceKind::Water).copied().unwrap_or(1.0);
                let svp = mkt.prices.get(&ResourceKind::Salvage).copied().unwrap_or(3.0);
                let spp = mkt.prices.get(&ResourceKind::Spores).copied().unwrap_or(2.5);
                serde_json::json!({
                    "food_price": fp,
                    "official_food_price": off_fp,
                    "water_price": wp,
                    "salvage_price": svp,
                    "spores_price": spp,
                    "inflation_ema": mkt.inflation_ema,
                })
            } else if let Some(fp) = tdata
                .and_then(|t| t.measured.get("market.food_price"))
                .and_then(|v| v.as_f64())
            {
                let wp = tdata
                    .and_then(|t| t.measured.get("market.water_price"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(1.0);
                let svp = tdata
                    .and_then(|t| t.measured.get("market.salvage_price"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(3.0);
                let spp = tdata
                    .and_then(|t| t.measured.get("market.spores_price"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.5);
                let inf = tdata
                    .and_then(|t| t.measured.get("market.inflation"))
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                serde_json::json!({
                    "food_price": fp,
                    "official_food_price": fp,
                    "water_price": wp,
                    "salvage_price": svp,
                    "spores_price": spp,
                    "inflation_ema": inf,
                })
            } else {
                serde_json::Value::Null
            };

            let seized_by: Option<serde_json::Value> = w.seized_customs.get(&r.id).map(|&aid| {
                serde_json::json!({
                    "actor_id": aid,
                    "actor_name": resolve_actor_name(w, aid),
                })
            });

            let district_json: serde_json::Value = match w.districts.get(&r.id) {
                Some(grid) => {
                    let road_count = grid.count_completed(DistrictTileKind::Road);
                    let building_count = grid
                        .cells
                        .iter()
                        .filter(|c| {
                            c.is_complete()
                                && !matches!(
                                    c.kind,
                                    DistrictTileKind::Road | DistrictTileKind::Canal
                                )
                        })
                        .count();
                    let active_construction = grid.active_construction_count();
                    serde_json::json!({
                        "charter": grid.charter,
                        "width": grid.width,
                        "height": grid.height,
                        "cells": grid.cells,
                        "road_count": road_count,
                        "building_count": building_count,
                        "active_construction": active_construction,
                    })
                }
                None => serde_json::Value::Null,
            };

            let (alive_people, avg_mood, avg_hunger, living_summary) =
                match living_by_region.get(&r.id) {
                    Some(agg) => {
                        let avg_mood = if agg.population > 0 {
                            ((agg.mood_sum as f64 / agg.population as f64) * 10.0).round() / 10.0
                        } else {
                            0.0
                        };
                        let avg_hunger = if agg.population > 0 {
                            ((agg.hunger_sum as f64 / agg.population as f64) * 10.0).round() / 10.0
                        } else {
                            0.0
                        };
                        let active_strain_ids: Vec<u16> =
                            agg.active_strain_ids.iter().copied().collect();
                        (
                            agg.population,
                            avg_mood,
                            avg_hunger,
                            serde_json::json!({
                                "population": agg.population,
                                "sick_count": agg.sick_count,
                                "avg_mood": avg_mood,
                                "healers": agg.healers,
                                "builders": agg.builders,
                                "active_strain_ids": active_strain_ids,
                            }),
                        )
                    }
                    None => (
                        0,
                        0.0,
                        0.0,
                        serde_json::json!({
                            "population": 0,
                            "sick_count": 0,
                            "avg_mood": 0.0,
                            "healers": 0,
                            "builders": 0,
                            "active_strain_ids": [],
                        }),
                    ),
                };

            let abandoned = region_is_abandoned(w, r.id);
            let collapse_ticks: u32 = w
                .settlement_collapse_ticks
                .get(&r.id)
                .copied()
                .unwrap_or(0);
            let stalled_count: usize = w
                .region_inventories
                .get(&r.id)
                .map(|inv| inv.stalled_workplaces.len())
                .unwrap_or(0);
            let tenure = w
                .region_tenure
                .get(&r.id)
                .copied()
                .unwrap_or_default()
                .code()
                .to_string();
            let river_metrics = w.region_river_metrics.get(&r.id);
            let river_flow = river_metrics.map(|rm| round2(rm.water_flow));
            let river_effluent = river_metrics.map(|rm| round2(rm.effluent));
            let (bio_crops, bio_reeds, bio_pathogens) = match w.biospheres.get(&r.id) {
                Some(grid) => {
                    let mut crops = 0usize;
                    let mut reeds = 0usize;
                    let mut pathogens = 0usize;
                    for cell in &grid.cells {
                        match cell.organism {
                            OrganismKind::GrainCrop => crops += 1,
                            OrganismKind::SaltReed => reeds += 1,
                            _ => {}
                        }
                        if cell.pathogen_load > 0 {
                            pathogens += 1;
                        }
                    }
                    (crops, reeds, pathogens)
                }
                None => (0, 0, 0),
            };
            let bio_summary = serde_json::json!({
                "crops": bio_crops,
                "reeds": bio_reeds,
                "pathogens": bio_pathogens,
            });

            serde_json::json!({
                "id": r.id,
                "name": r.name,
                "basin_id": r.basin_id,
                "biome_tag": r.biome_tag,
                "coords": r.coords,
                "controller": ctrl,
                "seized_by": seized_by,
                "governor": gov,
                "officials": officials,
                "secret_stash_food": secret_stash_food,
                "contagion_ticks": contagion_ticks,
                "scars": scars,
                "sites": sites,
                "estates": estates,
                "measured": tdata.map(|t| &t.measured),
                "hidden": tdata.map(|t| &t.hidden),
                "symptoms": tdata.map(|t| t.symptoms.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
                "spark_food": sp_food,
                "spark_unrest": sp_unr,
                "spark_salinity": sp_sal,
                "pop_total": pop_total,
                "dominant_creed": dominant_creed,
                "minority_share": minority_share,
                "pop_survival": pop_survival,
                "pop_militancy": pop_militancy,
                "pop_cohorts": pop_cohorts,
                "market": market_json,
                "district": district_json,
                "living_summary": living_summary,
                "abandoned": abandoned,
                "collapse_ticks": collapse_ticks,
                "alive_people": alive_people,
                "avg_mood": avg_mood,
                "avg_hunger": avg_hunger,
                "stalled_count": stalled_count,
                "tenure": tenure,
                "river_flow": river_flow,
                "river_effluent": river_effluent,
                "bio_summary": bio_summary,
            })
        })
        .collect();

    let routes: Vec<serde_json::Value> = w
        .graph
        .routes
        .values()
        .map(|r| {
            let hazard = w
                .truth
                .get_measured(r.id, "route_hazard")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.10);
            serde_json::json!({
                "id": r.id,
                "name": r.name,
                "from_region": r.from_region,
                "to_region": r.to_region,
                "route_kind": r.route_kind,
                "base_travel_ticks": r.base_travel_ticks,
                "hazard": hazard,
                "inspection_rate": w.route_inspections.get(&r.id).copied().unwrap_or(0.0),
            })
        })
        .collect();

    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let mut activities: Vec<serde_json::Value> = Vec::new();
    let mut activity_alerts: Vec<ActivityHealthAlert> = Vec::new();

    let actors: Vec<serde_json::Value> = w
        .graph
        .actors
        .values()
        .map(|a| {
            let owned_regions = w.graph.actor_regions(a.id);
            let policies: Vec<serde_json::Value> = w
                .policies
                .get(&a.id)
                .map(|list| {
                    list.iter()
                        .map(|p| {
                            serde_json::json!({
                                "name": p.ast.name,
                                "priority": p.ast.priority,
                                "cooldown": p.ast.cooldown,
                                "source": p.source,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let actor_currency = w.currencies.get(&a.id).map(|c| {
                let debt_total: f64 = w
                    .debts
                    .iter()
                    .filter(|d| d.debtor_actor_id == a.id && !d.defaulted)
                    .map(|d| d.principal)
                    .sum();
                serde_json::json!({
                    "actor_id": c.actor_id,
                    "code": c.code,
                    "treasury_coin": c.treasury_coin,
                    "salvage_reserves": c.salvage_reserves,
                    "money_supply": c.money_supply,
                    "purity": c.purity,
                    "fx_vs_salvage": c.fx_vs_salvage,
                    "inflation_rate": c.inflation_rate,
                    "debase_count": c.debase_count,
                    "credit_frozen_until": c.credit_frozen_until,
                    "debt_total": debt_total,
                })
            });

            let avg_unrest = if owned_regions.is_empty() {
                0.0
            } else {
                let sum: f64 = owned_regions
                    .iter()
                    .map(|rid| {
                        w.truth
                            .get_measured(*rid, "unrest")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0)
                    })
                    .sum();
                sum / owned_regions.len() as f64
            };
            let realm_status = if !a.active {
                "fallen"
            } else if a.actor_kind == ActorKind::Exile {
                "exiled"
            } else if w
                .currencies
                .get(&a.id)
                .map(|c| c.credit_frozen_until > w.tick)
                .unwrap_or(false)
            {
                "bankrupt"
            } else if avg_unrest > 0.65 {
                "distressed"
            } else {
                "stable"
            };

            let raw_act = rt.actor_activities.get(&a.id);
            let activity_json = if !a.active {
                serde_json::json!({
                    "actor_id": a.id,
                    "actor_name": a.name,
                    "state": "retired",
                    "detail": "abdicated / fallen",
                    "step": serde_json::Value::Null,
                    "max_steps": serde_json::Value::Null,
                    "model": raw_act.and_then(|x| x.model.clone()),
                    "tick": raw_act.map(|x| x.tick).unwrap_or(w.tick),
                    "updated_at_epoch": raw_act.map(|x| x.updated_at_epoch).unwrap_or(0),
                    "error_count": 0,
                    "stale_seconds": serde_json::Value::Null,
                })
            } else if let Some(act) = raw_act {
                let age_secs = now_epoch.saturating_sub(act.updated_at_epoch);
                let is_stale = !is_historical && act.updated_at_epoch > 0 && age_secs > 120;
                let (eff_state, eff_detail) = if is_stale {
                    (
                        "offline".to_string(),
                        format!("no heartbeat for {age_secs}s (last: {})", act.state),
                    )
                } else {
                    (act.state.clone(), act.detail.clone())
                };
                if !is_historical && (is_stale || eff_state == "error") {
                    activity_alerts.push(ActivityHealthAlert {
                        actor_id: a.id,
                        actor_name: a.name.clone(),
                        state: eff_state.clone(),
                        detail: eff_detail.clone(),
                        stale_seconds: if act.updated_at_epoch > 0 {
                            Some(age_secs)
                        } else {
                            None
                        },
                    });
                }
                serde_json::json!({
                    "actor_id": a.id,
                    "actor_name": a.name,
                    "state": eff_state,
                    "detail": eff_detail,
                    "step": act.step,
                    "max_steps": act.max_steps,
                    "model": act.model,
                    "tick": act.tick,
                    "updated_at_epoch": act.updated_at_epoch,
                    "error_count": act.error_count,
                    "stale_seconds": if act.updated_at_epoch > 0 { serde_json::json!(age_secs) } else { serde_json::Value::Null },
                })
            } else if a.actor_kind == ActorKind::Exile {
                serde_json::json!({
                    "actor_id": a.id,
                    "actor_name": a.name,
                    "state": "exiled",
                    "detail": "landless sovereign in exile",
                    "step": serde_json::Value::Null,
                    "max_steps": serde_json::Value::Null,
                    "model": serde_json::Value::Null,
                    "tick": w.tick,
                    "updated_at_epoch": 0,
                    "error_count": 0,
                    "stale_seconds": serde_json::Value::Null,
                })
            } else {
                serde_json::json!({
                    "actor_id": a.id,
                    "actor_name": a.name,
                    "state": "idle",
                    "detail": "",
                    "step": serde_json::Value::Null,
                    "max_steps": serde_json::Value::Null,
                    "model": serde_json::Value::Null,
                    "tick": w.tick,
                    "updated_at_epoch": 0,
                    "error_count": 0,
                    "stale_seconds": serde_json::Value::Null,
                })
            };

            activities.push(activity_json.clone());

            let fsms: Vec<serde_json::Value> = w
                .actor_fsms
                .get(&a.id)
                .map(|list| {
                    list.iter()
                        .map(|f| {
                            let entity_states: Vec<serde_json::Value> = f
                                .entity_states
                                .iter()
                                .map(|(&eid, st)| {
                                    serde_json::json!({
                                        "entity_id": eid,
                                        "entity_name": resolve_entity_name(w, eid),
                                        "state": st,
                                    })
                                })
                                .collect();
                            serde_json::json!({
                                "name": f.name,
                                "init_state": f.init_state,
                                "source": f.source,
                                "trigger_count": f.trigger_count,
                                "last_fired_tick": f.last_fired_tick,
                                "entity_states": entity_states,
                                "transition_count": f.transitions.len(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();

            let recent_order_outcomes: &[sim_core::OrderOutcomeRecord] = w
                .ledgers
                .get(&a.id)
                .map(|l| l.recent_order_outcomes.as_slice())
                .unwrap_or(&[]);
            let season_idx = w.tick / 30;
            let decrees_used: u32 = if is_historical {
                0
            } else {
                rt.wake_trackers
                    .get(&a.id)
                    .map(|t| {
                        if t.last_season_index == season_idx {
                            t.decrees_used_season
                        } else {
                            0
                        }
                    })
                    .unwrap_or(0)
            };
            let decrees_cap: u32 = rt.decree_limit_for_actor(a.id);
            let policy_count = policies.len();
            let fsm_count = fsms.len();

            serde_json::json!({
                "id": a.id,
                "name": a.name,
                "actor_kind": a.actor_kind,
                "active": a.active,
                "realm_status": realm_status,
                "region_count": owned_regions.len(),
                "doctrine_tags": a.doctrine_tags,
                "policies": policies,
                "policy_count": policy_count,
                "fsms": fsms,
                "fsm_count": fsm_count,
                "bureaucratic_capacity": w.bureaucratic_capacity(a.id),
                "decrees_used": decrees_used,
                "decrees_cap": decrees_cap,
                "recent_order_outcomes": recent_order_outcomes,
                "activity": activity_json,
                "currency": actor_currency,
            })
        })
        .collect();

    let caravans: Vec<_> = w.graph.caravans.values().filter(|c| c.active).collect();
    let armies: Vec<_> = w.graph.armies.values().filter(|a| a.active).collect();
    let couriers: Vec<_> = w.graph.couriers.values().filter(|c| c.active).collect();
    let operatives: Vec<_> = w.graph.operatives.values().filter(|o| o.active).collect();
    let currencies: Vec<serde_json::Value> = w
        .currencies
        .values()
        .map(|c| {
            let actor_name = w
                .graph
                .actors
                .get(&c.actor_id)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| c.actor_id.to_string());
            let debt_total: f64 = w
                .debts
                .iter()
                .filter(|d| d.debtor_actor_id == c.actor_id && !d.defaulted)
                .map(|d| d.principal)
                .sum();
            serde_json::json!({
                "actor_id": c.actor_id,
                "actor_name": actor_name,
                "code": c.code,
                "treasury_coin": c.treasury_coin,
                "salvage_reserves": c.salvage_reserves,
                "money_supply": c.money_supply,
                "purity": c.purity,
                "fx_vs_salvage": c.fx_vs_salvage,
                "inflation_rate": c.inflation_rate,
                "debase_count": c.debase_count,
                "credit_frozen_until": c.credit_frozen_until,
                "debt_total": debt_total,
            })
        })
        .collect();
    let debts: Vec<serde_json::Value> = w
        .debts
        .iter()
        .filter(|d| !d.defaulted && d.principal > 0.01)
        .map(|d| {
            let debtor_name = w
                .graph
                .actors
                .get(&d.debtor_actor_id)
                .map(|a| a.name.clone())
                .unwrap_or_else(|| d.debtor_actor_id.to_string());
            let creditor_region_name = w
                .graph
                .regions
                .get(&d.creditor_region_id)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| d.creditor_region_id.to_string());
            serde_json::json!({
                "debt_id": d.debt_id,
                "debtor_actor_id": d.debtor_actor_id,
                "debtor_name": debtor_name,
                "creditor_region_id": d.creditor_region_id,
                "creditor_region_name": creditor_region_name,
                "principal": d.principal,
                "interest_rate_per_season": d.interest_rate_per_season,
                "issued_tick": d.issued_tick,
                "defaulted": d.defaulted,
            })
        })
        .collect();
    let refugees: Vec<serde_json::Value> = w
        .graph
        .refugees
        .values()
        .filter(|rw| rw.active)
        .map(|rw| {
            let origin_name = w
                .graph
                .regions
                .get(&rw.origin_region)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| rw.origin_region.to_string());
            let dest_name = w
                .graph
                .regions
                .get(&rw.dest_region)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| rw.dest_region.to_string());
            serde_json::json!({
                "id": rw.id,
                "origin_region": rw.origin_region,
                "origin_name": origin_name,
                "dest_region": rw.dest_region,
                "dest_name": dest_name,
                "location": rw.location,
                "profession": rw.profession.as_str(),
                "creed": rw.creed,
                "size": rw.size,
                "active": rw.active,
                "carries_spore_cough": rw.carries_spore_cough,
            })
        })
        .collect();
    let archives: Vec<serde_json::Value> = w
        .graph
        .archives
        .values()
        .map(|a| {
            let owner = w.graph.site_controller.get(&a.site_id).copied().flatten();
            let entries: Vec<serde_json::Value> = a
                .entries
                .values()
                .map(|e| {
                    let biography: Vec<serde_json::Value> = e
                        .biography
                        .iter()
                        .map(|ev| {
                            serde_json::json!({
                                "tick": ev.tick,
                                "actor": ev.actor,
                                "action": ev.action,
                                "detail": ev.detail,
                            })
                        })
                        .collect();
                    serde_json::json!({
                        "entry_id": e.entry_id,
                        "kind": e.kind,
                        "title": e.title,
                        "tags": e.tags,
                        "authored_tick": e.authored_tick,
                        "last_recopied_tick": e.last_recopied_tick,
                        "clarity": e.clarity,
                        "provenance": e.provenance,
                        "body": e.body,
                        "rendered_body": e.rendered_body(),
                        "biography": biography,
                    })
                })
                .collect();
            serde_json::json!({
                "id": a.id,
                "site_id": a.site_id,
                "region_id": a.region_id,
                "owner": owner,
                "capacity_slots": a.capacity_slots,
                "entries": entries,
            })
        })
        .collect();

    let state_hash = if is_historical {
        "historical".to_string()
    } else {
        rt.engine.state_hash()
    };

    let recent_events: Vec<serde_json::Value> = rt
        .engine
        .bus
        .history
        .iter()
        .rev()
        .filter(|e| e.chronicle_tier != ChronicleTier::Silent && (!is_historical || e.tick <= w.tick))
        .take(40)
        .map(|e| {
            serde_json::json!({
                "seq": e.seq,
                "tick": e.tick,
                "source_module": &e.source_module,
                "kind": e.kind,
                "primary_entity": e.primary_entity,
                "secondary_entities": &e.secondary_entities,
                "payload": &e.payload,
                "chronicle_tier": e.chronicle_tier,
                "caused_by": &e.caused_by,
                "narration": narrate_event(w, e),
            })
        })
        .collect();

    let chronicle_dispatches = rt.store.list_chronicle_dispatches(12).unwrap_or_default();

    let relationships: Vec<serde_json::Value> = w
        .graph
        .relationships
        .iter()
        .map(|edge| {
            let from_char = w.graph.characters.get(&edge.from);
            serde_json::json!({
                "from": edge.from,
                "from_name": resolve_char_name(w, edge.from),
                "from_office": from_char.map(|c| c.office),
                "from_region": from_char.map(|c| c.location_region_id),
                "from_alive": from_char.map(|c| c.alive).unwrap_or(false),
                "to": edge.to,
                "to_name": resolve_entity_name(w, edge.to),
                "kind": edge.kind,
                "intensity": edge.intensity,
                "since_tick": edge.since_tick,
            })
        })
        .collect();

    let characters: Vec<serde_json::Value> = w
        .graph
        .characters
        .values()
        .filter(|c| c.alive && matches!(c.office, OfficeKind::Governor | OfficeKind::General))
        .map(|c| {
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "office": c.office,
                "home_actor_id": c.home_actor_id,
                "location_region_id": c.location_region_id,
                "loyalty": c.loyalty,
                "greed": c.greed,
                "ambition": c.ambition,
                "audit_fear": c.audit_fear,
                "plotting_coup": c.plotting_coup,
                "secret_food_stash": c.secret_food_stash,
                "has_vendetta": char_has_vendetta(w, c.id),
                "person_id": c.person_id,
                "memories": latest_memories_json(c),
            })
        })
        .collect();

    let seized_customs: Vec<serde_json::Value> = w
        .seized_customs
        .iter()
        .map(|(&rid, &aid)| {
            serde_json::json!({
                "region_id": rid,
                "region_name": resolve_region_name(w, rid),
                "syndicate_id": aid,
                "syndicate_name": resolve_actor_name(w, aid),
            })
        })
        .collect();

    let merc_contracts: Vec<serde_json::Value> = w
        .merc_contracts
        .values()
        .map(|mc| {
            serde_json::json!({
                "merc_actor_id": mc.merc_actor_id,
                "merc_name": resolve_actor_name(w, mc.merc_actor_id),
                "employer_actor_id": mc.employer_actor_id,
                "employer_name": resolve_actor_name(w, mc.employer_actor_id),
                "coin_per_season": mc.coin_per_season,
                "until_tick": mc.until_tick,
                "target_region": mc.target_region,
            })
        })
        .collect();

    let live_w = &rt.engine.world;
    let mut timeline_milestones: Vec<serde_json::Value> = rt
        .engine
        .bus
        .history
        .iter()
        .rev()
        .filter_map(|ev| {
            let icon = match ev.kind {
                EventKind::CoupLaunched => "✦",
                EventKind::SovereignExiled | EventKind::ActorAbdicated => "☠",
                EventKind::WorldScarFormed => "☈",
                EventKind::DebtDefaulted | EventKind::CustomsSeized => "$",
                EventKind::ArmyMutinied | EventKind::MercenaryDefected => "⚔",
                EventKind::CreedSchism | EventKind::SectFounded => "☽",
                EventKind::OutbreakDeclared => "☣",
                EventKind::TownFestivalHeld => "☀",
                _ => return None,
            };
            let reg_id = payload_entity(&ev.payload, "region")
                .or_else(|| payload_entity(&ev.payload, "region_id"))
                .or_else(|| payload_entity(&ev.payload, "target_region"))
                .or_else(|| {
                    if live_w.graph.regions.contains_key(&ev.primary_entity) {
                        Some(ev.primary_entity)
                    } else {
                        ev.secondary_entities
                            .iter()
                            .copied()
                            .find(|id| live_w.graph.regions.contains_key(id))
                    }
                })
                .or_else(|| {
                    if live_w.graph.actors.contains_key(&ev.primary_entity) {
                        live_w.graph.actor_capital_region(ev.primary_entity)
                    } else {
                        None
                    }
                });
            Some(serde_json::json!({
                "tick": ev.tick,
                "kind": ev.kind,
                "icon": icon,
                "label": narrate_event(live_w, ev),
                "region_id": reg_id,
            }))
        })
        .take(40)
        .collect();
    timeline_milestones.reverse();

    let sects: Vec<&SectDefinition> = w.sects.values().collect();
    let pathogen_strains: Vec<serde_json::Value> = w
        .pathogen_strains
        .values()
        .map(|s| pathogen_strain_json(w, s))
        .collect();
    let trace_start = w.policy_traces.len().saturating_sub(40);
    let policy_traces: Vec<serde_json::Value> = w.policy_traces[trace_start..]
        .iter()
        .rev()
        .map(|tr| {
            serde_json::json!({
                "tick": tr.tick,
                "actor_id": tr.actor_id,
                "actor_name": resolve_actor_name(w, tr.actor_id),
                "rule_name": tr.rule_name,
                "is_fsm": tr.is_fsm,
                "entity_id": tr.entity_id,
                "entity_name": resolve_entity_name(w, tr.entity_id),
                "outcome": tr.outcome,
                "detail": tr.detail,
                "from_state": tr.from_state,
                "to_state": tr.to_state,
            })
        })
        .collect();

    let (crises, situation_digest) =
        compute_crises_and_digest(w, &rt.engine.bus.history, &activity_alerts);

    let total_world_coin = compute_total_world_coin_json(w);

    let total_alive_people: usize = living_by_region.values().map(|a| a.population).sum();
    let total_mood_sum: i64 = living_by_region.values().map(|a| a.mood_sum).sum();
    let total_hunger_sum: u64 = living_by_region.values().map(|a| a.hunger_sum).sum();
    let world_avg_mood = if total_alive_people > 0 {
        ((total_mood_sum as f64 / total_alive_people as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let world_avg_hunger = if total_alive_people > 0 {
        ((total_hunger_sum as f64 / total_alive_people as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };
    let reg_count = w.graph.regions.len().max(1) as f64;
    let live_avg_food_days = round2(
        w.graph
            .regions
            .keys()
            .map(|&rid| {
                w.truth
                    .get_measured(rid, "reported_food_days")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            })
            .sum::<f64>()
            / reg_count,
    );
    let live_avg_unrest = round2(
        w.graph
            .regions
            .keys()
            .map(|&rid| {
                w.truth
                    .get_measured(rid, "unrest")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            })
            .sum::<f64>()
            / reg_count,
    );
    let live_avg_salinity = round2(
        w.graph
            .regions
            .keys()
            .map(|&rid| {
                w.truth
                    .get_hidden(rid, "eco.salinity")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0)
            })
            .sum::<f64>()
            / reg_count,
    );
    let total_stalled_workplaces: usize = w
        .region_inventories
        .values()
        .map(|inv| inv.stalled_workplaces.len())
        .sum();
    let active_levies_count: usize = w.levies.iter().filter(|l| levy_is_active(l)).count();

    let max_hist_len = if is_historical {
        0
    } else {
        rt.region_history
            .values()
            .map(|h| h.food_days.len())
            .max()
            .unwrap_or(0)
    };
    let mut hist_ticks: Vec<u64> = Vec::with_capacity(max_hist_len.max(1));
    let mut hist_food_days: Vec<f64> = Vec::with_capacity(max_hist_len.max(1));
    let mut hist_unrest: Vec<f64> = Vec::with_capacity(max_hist_len.max(1));
    let mut hist_salinity: Vec<f64> = Vec::with_capacity(max_hist_len.max(1));
    let mut hist_points: Vec<serde_json::Value> = Vec::with_capacity(max_hist_len.max(1));
    if max_hist_len > 0 {
        for i in 0..max_hist_len {
            let mut f_sum = 0.0_f64;
            let mut u_sum = 0.0_f64;
            let mut s_sum = 0.0_f64;
            let mut n = 0usize;
            for h in rt.region_history.values() {
                let len = h.food_days.len();
                if i + len >= max_hist_len {
                    let idx = i + len - max_hist_len;
                    f_sum += h.food_days.get(idx).copied().unwrap_or(0.0);
                    u_sum += h.unrest.get(idx).copied().unwrap_or(0.0);
                    s_sum += h.salinity.get(idx).copied().unwrap_or(0.0);
                    n += 1;
                }
            }
            let denom = n.max(1) as f64;
            let sample_tick = w.tick.saturating_sub((max_hist_len - 1 - i) as u64);
            let fd = round2(f_sum / denom);
            let un = round2(u_sum / denom);
            let sa = round2(s_sum / denom);
            hist_ticks.push(sample_tick);
            hist_food_days.push(fd);
            hist_unrest.push(un);
            hist_salinity.push(sa);
            hist_points.push(serde_json::json!({
                "tick": sample_tick,
                "avg_food_days": fd,
                "avg_unrest": un,
                "avg_salinity": sa,
            }));
        }
    } else {
        hist_ticks.push(w.tick);
        hist_food_days.push(live_avg_food_days);
        hist_unrest.push(live_avg_unrest);
        hist_salinity.push(live_avg_salinity);
        hist_points.push(serde_json::json!({
            "tick": w.tick,
            "avg_food_days": live_avg_food_days,
            "avg_unrest": live_avg_unrest,
            "avg_salinity": live_avg_salinity,
        }));
    }
    let metrics_history = serde_json::json!({
        "ticks": hist_ticks,
        "avg_food_days": hist_food_days,
        "avg_unrest": hist_unrest,
        "avg_salinity": hist_salinity,
        "points": hist_points,
        "live": {
            "tick": w.tick,
            "alive_people": total_alive_people,
            "avg_mood": world_avg_mood,
            "avg_hunger": world_avg_hunger,
            "avg_food_days": live_avg_food_days,
            "avg_unrest": live_avg_unrest,
            "avg_salinity": live_avg_salinity,
            "active_sieges": w.active_sieges.len(),
            "active_levies": active_levies_count,
            "active_convoys": w.trade_convoys.len(),
            "stalled_workplaces": total_stalled_workplaces,
            "tech_blueprints": w.tech_blueprints.len(),
            "power_grids": w.power_grids.len(),
            "total_world_coin": total_world_coin.get("total").and_then(|v| v.as_f64()).unwrap_or(0.0),
        },
    });

    let cliodynamics: Vec<serde_json::Value> = w
        .cliodynamics
        .values()
        .map(|c| {
            serde_json::json!({
                "actor_id": c.actor_id,
                "actor_name": resolve_actor_name(w, c.actor_id),
                "elite_aspirants": c.elite_aspirants,
                "elite_positions": c.elite_positions,
                "elite_overproduction_ratio": c.elite_overproduction_ratio,
                "real_wage_index": c.real_wage_index,
                "fiscal_stress": c.fiscal_stress,
                "political_stress_index": c.political_stress_index,
                "counter_elites": c.counter_elites,
                "secular_phase": c.secular_phase,
                "secular_phase_label": c.secular_phase.label(),
                "last_reform_tick": c.last_reform_tick,
            })
        })
        .collect();

    let rival_dossiers: Vec<serde_json::Value> = w
        .rival_dossiers
        .values()
        .map(|d| {
            serde_json::json!({
                "owner_actor": d.owner_actor,
                "owner_name": resolve_actor_name(w, d.owner_actor),
                "rival_actor": d.rival_actor,
                "rival_name": resolve_actor_name(w, d.rival_actor),
                "trust_score": d.trust_score,
                "inferred_needs": d.inferred_needs,
                "strategic_hypothesis": d.strategic_hypothesis,
                "promises_kept": d.promises_kept,
                "promises_broken": d.promises_broken,
                "suspected_lies": d.suspected_lies,
                "updated_tick": d.updated_tick,
            })
        })
        .collect();

    let diplomatic_promises: Vec<serde_json::Value> = w
        .diplomatic_promises
        .iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "promisor": p.promisor,
                "promisor_name": resolve_actor_name(w, p.promisor),
                "promisee": p.promisee,
                "promisee_name": resolve_actor_name(w, p.promisee),
                "summary": p.summary,
                "due_tick": p.due_tick,
                "status": p.status,
            })
        })
        .collect();

    let exchange_houses = build_exchange_houses_json(w);
    let river_dams = build_river_dams_json(w);
    let civic_edicts = build_civic_edicts_json(w);
    let domestic_petitions = build_domestic_petitions_json(w);
    let corridors = build_corridors_summary_json(w);

    Ok(Json(serde_json::json!({
        "access_mode": mode.as_str(),
        "world_id": w.world_id,
        "seed": w.seed,
        "tick": w.tick,
        "live_tick": rt.engine.world.tick,
        "server_epoch": now_epoch,
        "is_historical": is_historical,
        "season": w.season(),
        "paused": rt.paused,
        "pause_reason": rt.pause_reason,
        "tick_ms": rt.tick_ms,
        "state_hash": state_hash,
        "physics": w.physics,
        "total_world_coin": total_world_coin,
        "metrics_history": metrics_history,
        "actors": actors,
        "activities": activities,
        "regions": regions,
        "routes": routes,
        "caravans": caravans,
        "armies": armies,
        "couriers": couriers,
        "operatives": operatives,
        "archives": archives,
        "currencies": currencies,
        "debts": debts,
        "refugees": refugees,
        "seized_customs": seized_customs,
        "merc_contracts": merc_contracts,
        "sects": sects,
        "pathogen_strains": pathogen_strains,
        "policy_traces": policy_traces,
        "timeline_milestones": timeline_milestones,
        "relationships": relationships,
        "characters": characters,
        "recent_events": recent_events,
        "chronicle_dispatches": chronicle_dispatches,
        "crises": crises,
        "situation_digest": situation_digest,
        "cliodynamics": cliodynamics,
        "rival_dossiers": rival_dossiers,
        "diplomatic_promises": diplomatic_promises,
        "exchange_houses": exchange_houses,
        "river_dams": river_dams,
        "civic_edicts": civic_edicts,
        "domestic_petitions": domestic_petitions,
        "corridors": corridors,
    })))
}

/// Complete Valley Chronicle Storybook & 1-click offline HTML export bundle (`GET /v1/spectator/chronicle-export`).
pub async fn get_chronicle_export(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<TokenQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let _mode = auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;

    // 1. Valley-wide living citizens & cellular biosphere summary
    let mut total_people: usize = 0;
    let mut total_sick: usize = 0;
    let mut mood_sum: i64 = 0;
    let mut total_healers: usize = 0;
    let mut total_builders: usize = 0;
    for p in w.people.iter().filter(|p| p.alive) {
        total_people += 1;
        mood_sum += p.mood as i64;
        if p.infection_stage != InfectionStage::Healthy {
            total_sick += 1;
        }
        if p.role == HumanRole::Healer {
            total_healers += 1;
        }
        if p.role == HumanRole::Builder {
            total_builders += 1;
        }
    }
    let avg_mood = if total_people > 0 {
        ((mood_sum as f64 / total_people as f64) * 10.0).round() / 10.0
    } else {
        0.0
    };

    let mut crop_cells: usize = 0;
    let mut reed_cells: usize = 0;
    let mut lichen_cells: usize = 0;
    let mut mycelia_cells: usize = 0;
    let mut pathogen_cells: usize = 0;
    for grid in w.biospheres.values() {
        for cell in &grid.cells {
            match cell.organism {
                OrganismKind::GrainCrop => crop_cells += 1,
                OrganismKind::SaltReed => reed_cells += 1,
                OrganismKind::AlkaliLichen => lichen_cells += 1,
                OrganismKind::AmberMycelia => mycelia_cells += 1,
                OrganismKind::None | OrganismKind::SporeCap => {}
            }
            if cell.pathogen_load > 0 {
                pathogen_cells += 1;
            }
        }
    }
    let active_strains_count = w
        .pathogen_strains
        .values()
        .filter(|s| s.active_cases > 0)
        .count();

    let living_summary = serde_json::json!({
        "total_citizens": total_people,
        "sick_count": total_sick,
        "avg_mood": avg_mood,
        "healers": total_healers,
        "builders": total_builders,
        "crop_cells": crop_cells,
        "reed_cells": reed_cells,
        "lichen_cells": lichen_cells,
        "mycelia_cells": mycelia_cells,
        "pathogen_cells": pathogen_cells,
        "active_strains": active_strains_count,
    });

    let total_scars: usize = w.graph.regions.values().map(|r| r.scars.len()).sum();
    let total_fsms: usize = w.actor_fsms.values().map(|v| v.len()).sum();
    let year = (w.tick / 120) + 1;
    let era = if total_scars >= 2 {
        "Age of Scars"
    } else if total_sick >= 12 || active_strains_count >= 2 {
        "Age of Contagion"
    } else if w.sects.len() >= 2 {
        "Age of Schisms"
    } else if total_fsms >= 2 {
        "Age of Automata"
    } else {
        "Age of the Salt Basins"
    };

    // 2. Sovereign & Non-State Actors with FSMs and Codex-Chips
    let actors: Vec<serde_json::Value> = w
        .graph
        .actors
        .values()
        .map(|a| {
            let owned_regions = w.graph.actor_regions(a.id);
            let owned_sites: std::collections::BTreeSet<SiteId> =
                w.graph.actor_sites(a.id).into_iter().collect();
            let treasury = w
                .currencies
                .get(&a.id)
                .map(|c| (c.treasury_coin * 10.0).round() / 10.0)
                .unwrap_or(0.0);
            let (est_sum, est_cnt) = w
                .graph
                .estates
                .values()
                .filter(|e| owned_regions.contains(&e.region_id))
                .fold((0.0_f64, 0usize), |(s, c), e| (s + e.loyalty, c + 1));
            let reputation = if est_cnt > 0 {
                ((est_sum / est_cnt as f64) * 100.0).round() / 100.0
            } else if let Some(cur) = w.currencies.get(&a.id) {
                (cur.fx_vs_salvage.clamp(0.0, 1.0) * 100.0).round() / 100.0
            } else {
                0.5
            };
            let avg_unrest = if owned_regions.is_empty() {
                0.0
            } else {
                let sum: f64 = owned_regions
                    .iter()
                    .map(|rid| {
                        w.truth
                            .get_measured(*rid, "unrest")
                            .and_then(|v| v.as_f64())
                            .unwrap_or(0.0)
                    })
                    .sum();
                sum / owned_regions.len() as f64
            };
            let status = if !a.active {
                "fallen"
            } else if a.actor_kind == ActorKind::Exile {
                "exiled"
            } else if w
                .currencies
                .get(&a.id)
                .map(|c| c.credit_frozen_until > w.tick)
                .unwrap_or(false)
            {
                "bankrupt"
            } else if avg_unrest > 0.65 {
                "distressed"
            } else {
                "stable"
            };
            let regions_held: Vec<String> = owned_regions
                .iter()
                .map(|rid| resolve_region_name(w, *rid))
                .collect();
            let fsms: Vec<serde_json::Value> = w
                .actor_fsms
                .get(&a.id)
                .map(|list| {
                    list.iter()
                        .map(|f| {
                            serde_json::json!({
                                "name": f.name,
                                "init_state": f.init_state,
                                "trigger_count": f.trigger_count,
                                "last_fired_tick": f.last_fired_tick,
                                "transition_count": f.transitions.len(),
                                "source": f.source,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let codex_chips: Vec<serde_json::Value> = w
                .graph
                .archives
                .values()
                .filter(|arc| owned_sites.contains(&arc.site_id))
                .flat_map(|arc| arc.entries.values())
                .filter(|e| e.kind == EntryKind::CodexChip)
                .map(|e| {
                    serde_json::json!({
                        "entry_id": e.entry_id,
                        "title": e.title,
                        "clarity": e.clarity,
                        "authored_tick": e.authored_tick,
                        "provenance": e.provenance,
                    })
                })
                .collect();
            serde_json::json!({
                "id": a.id,
                "name": a.name,
                "kind": a.actor_kind,
                "treasury": treasury,
                "reputation": reputation,
                "status": status,
                "region_count": owned_regions.len(),
                "regions_held": regions_held,
                "fsms": fsms,
                "codex_chips": codex_chips,
            })
        })
        .collect();

    // 3. All ChronicleDispatches persisted in SQLite (chronological order)
    let mut raw_dispatches = rt.store.list_chronicle_dispatches(1000).unwrap_or_default();
    raw_dispatches.reverse();
    let dispatches: Vec<serde_json::Value> = raw_dispatches
        .into_iter()
        .map(|d| {
            let spot_name = d.spotlight_region.map(|rid| resolve_region_name(w, rid));
            serde_json::json!({
                "id": d.id,
                "from_tick": d.from_tick,
                "to_tick": d.to_tick,
                "headline": d.headline,
                "summary": d.body,
                "body": d.body,
                "bullets": d.bullets,
                "spotlight_region": d.spotlight_region,
                "spotlight_region_name": spot_name,
                "tags": d.tags,
                "model": d.model,
                "created_at_unix": d.created_at_epoch,
                "created_at_epoch": d.created_at_epoch,
            })
        })
        .collect();

    // 4. Top ~18 Notable Living Citizens across the valley
    let mut governor_pids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let mut official_pids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    for c in w.graph.characters.values().filter(|c| c.alive) {
        if let Some(pid) = c.person_id {
            official_pids.insert(pid);
            if c.office == OfficeKind::Governor {
                governor_pids.insert(pid);
            }
        }
    }
    let mut scored_people: Vec<(i64, &Person)> = w
        .people
        .iter()
        .filter(|p| p.alive)
        .map(|p| {
            let mut score: i64 = 0;
            if governor_pids.contains(&p.id) {
                score += 500;
            } else if official_pids.contains(&p.id) {
                score += 350;
            }
            score += (p.journal.len().min(4) as i64) * 60;
            if matches!(
                p.role,
                HumanRole::Healer | HumanRole::Builder | HumanRole::Scribe | HumanRole::Elder
            ) {
                score += 75;
            }
            if matches!(
                p.fsm_state,
                HumanFsmState::HealingNeighbor
                    | HumanFsmState::BuildingTile
                    | HumanFsmState::SickAtHome
                    | HumanFsmState::Migrating
            ) {
                score += 55;
            }
            if p.infection_stage != InfectionStage::Healthy {
                score += 45;
            }
            score += (p.skill as i64) / 2;
            score += (p.age_seasons / 4) as i64;
            (score, p)
        })
        .collect();
    scored_people.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));

    let mut selected_people: Vec<&Person> = Vec::with_capacity(18);
    let mut selected_ids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let mut per_region: std::collections::BTreeMap<RegionId, usize> =
        std::collections::BTreeMap::new();
    for &(_, p) in &scored_people {
        if selected_people.len() >= 18 {
            break;
        }
        let cnt = per_region.entry(p.region_id).or_insert(0);
        if *cnt < 3 {
            *cnt += 1;
            selected_ids.insert(p.id);
            selected_people.push(p);
        }
    }
    for &(_, p) in &scored_people {
        if selected_people.len() >= 18 {
            break;
        }
        if selected_ids.insert(p.id) {
            selected_people.push(p);
        }
    }
    let notable_citizens: Vec<serde_json::Value> = selected_people
        .into_iter()
        .map(|p| {
            serde_json::json!({
                "id": p.id,
                "person_id": p.id,
                "name": p.name,
                "region_id": p.region_id,
                "region_name": resolve_region_name(w, p.region_id),
                "vocation": p.role.as_str(),
                "creed": p.creed,
                "age": (p.age_seasons / 4).max(1),
                "age_seasons": p.age_seasons,
                "health": p.health,
                "mood": p.mood,
                "skill": p.skill,
                "is_governor": governor_pids.contains(&p.id),
                "state": p.fsm_state.as_str(),
                "fsm_state": p.fsm_state.as_str(),
                "infection_stage": p.infection_stage,
                "infection_strain": p.infection_strain,
                "recent_diary": p.journal,
            })
        })
        .collect();

    // 5. Pathogen lineage with resolved origin_region_name
    let pathogen_lineage: Vec<serde_json::Value> = w
        .pathogen_strains
        .values()
        .map(|s| pathogen_strain_json(w, s))
        .collect();

    // 6. Permanent World Scars across regions
    let mut scars_raw: Vec<(u64, RegionId, &str, &sim_core::WorldScar)> = Vec::new();
    for r in w.graph.regions.values() {
        for sc in &r.scars {
            scars_raw.push((sc.formed_tick, r.id, r.name.as_str(), sc));
        }
    }
    scars_raw.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let world_scars: Vec<serde_json::Value> = scars_raw
        .into_iter()
        .map(|(_, rid, rname, sc)| {
            serde_json::json!({
                "region_id": rid,
                "region_name": rname,
                "kind": sc.kind,
                "kind_label": scar_kind_display(sc.kind),
                "tick": sc.formed_tick,
                "formed_tick": sc.formed_tick,
                "cause": sc.summary,
                "summary": sc.summary,
            })
        })
        .collect();

    // 7. Emergent Sects
    let sects: Vec<serde_json::Value> = w
        .sects
        .values()
        .map(|sect| {
            let pop_adherents: i64 = w
                .pops
                .values()
                .flat_map(|list| list.iter())
                .filter(|c| c.size > 0 && (c.creed == sect.id || c.creed == sect.name))
                .map(|c| c.size)
                .sum();
            let adherents: i64 = if pop_adherents > 0 {
                pop_adherents
            } else {
                w.people
                    .iter()
                    .filter(|p| p.alive && (p.creed == sect.id || p.creed == sect.name))
                    .count() as i64
            };
            let mut creed_counts: std::collections::BTreeMap<&str, i64> =
                std::collections::BTreeMap::new();
            if let Some(reg) = w.graph.regions.get(&sect.origin_region) {
                for &sid in &reg.site_ids {
                    if let Some(list) = w.pops.get(&sid) {
                        for c in list {
                            if c.size > 0 && c.creed != sect.id && c.creed != sect.name {
                                *creed_counts.entry(c.creed.as_str()).or_insert(0) += c.size;
                            }
                        }
                    }
                }
            }
            let parent_creed = creed_counts
                .into_iter()
                .max_by_key(|&(_, sz)| sz)
                .map(|(cr, _)| cr.to_string())
                .or_else(|| {
                    w.truth
                        .get_measured(sect.origin_region, "pop.dominant_creed")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty() && *s != sect.id && *s != sect.name)
                        .map(|s| s.to_string())
                })
                .unwrap_or_else(|| "basin_orthodoxy".to_string());
            let tenets: Vec<&'static str> = sect.tenets.iter().map(|t| t.as_str()).collect();
            serde_json::json!({
                "id": sect.id,
                "name": sect.name,
                "parent_creed": parent_creed,
                "tenets": tenets,
                "adherents": adherents,
                "origin_region": sect.origin_region,
                "origin_region_name": resolve_region_name(w, sect.origin_region),
                "origin_tick": sect.formed_tick,
                "formed_tick": sect.formed_tick,
                "color_hex": sect.color_hex,
            })
        })
        .collect();

    // 8. Top 12 most recent diplomatic/courier letters (in-flight + delivered)
    struct LetterEntry {
        tick: u64,
        payload_id: EntityId,
        from_name: String,
        to_name: String,
        subject: String,
        body: String,
        sealed: bool,
        tampered: bool,
        intercepted: bool,
    }
    let mut letter_map: std::collections::BTreeMap<EntityId, LetterEntry> =
        std::collections::BTreeMap::new();
    for c in w.graph.couriers.values().filter(|c| !c.is_bureaucratic) {
        let p = &c.payload;
        letter_map.insert(
            p.payload_id,
            LetterEntry {
                tick: p.dispatched_tick,
                payload_id: p.payload_id,
                from_name: resolve_actor_name(w, p.claimed_sender),
                to_name: resolve_actor_name(w, p.intended_recipient),
                subject: p.subject.clone(),
                body: p.body.clone(),
                sealed: p.seal_integrity == SealState::Intact,
                tampered: p.tampered,
                intercepted: p.tampered || p.seal_integrity != SealState::Intact,
            },
        );
    }
    for ledger in w.ledgers.values() {
        for dc in &ledger.courier_inbox {
            let p = &dc.payload;
            let intercepted =
                dc.intercepted_copy || p.tampered || p.seal_integrity != SealState::Intact;
            letter_map
                .entry(p.payload_id)
                .and_modify(|existing| {
                    existing.tampered = existing.tampered || p.tampered;
                    existing.intercepted = existing.intercepted || intercepted;
                    if p.seal_integrity != SealState::Intact {
                        existing.sealed = false;
                    }
                })
                .or_insert_with(|| LetterEntry {
                    tick: p.dispatched_tick,
                    payload_id: p.payload_id,
                    from_name: resolve_actor_name(w, p.claimed_sender),
                    to_name: resolve_actor_name(w, p.intended_recipient),
                    subject: p.subject.clone(),
                    body: p.body.clone(),
                    sealed: p.seal_integrity == SealState::Intact,
                    tampered: p.tampered,
                    intercepted,
                });
        }
    }
    let mut letters: Vec<LetterEntry> = letter_map.into_values().collect();
    letters.sort_by(|a, b| {
        b.tick
            .cmp(&a.tick)
            .then_with(|| b.payload_id.0.cmp(&a.payload_id.0))
    });
    letters.truncate(12);
    let top_letters: Vec<serde_json::Value> = letters
        .into_iter()
        .map(|l| {
            serde_json::json!({
                "tick": l.tick,
                "from_name": l.from_name,
                "to_name": l.to_name,
                "sender_name": l.from_name,
                "recipient_name": l.to_name,
                "subject": l.subject,
                "body": l.body,
                "sealed": l.sealed,
                "tampered": l.tampered,
                "intercepted": l.intercepted,
            })
        })
        .collect();

    // 9. Up to 24 recent dramatic/historic chronicle events
    let mut chosen_events: Vec<&WorldEvent> = Vec::with_capacity(24);
    let mut chosen_seqs: std::collections::BTreeSet<u64> = std::collections::BTreeSet::new();
    for ev in rt.engine.bus.history.iter().rev() {
        if chosen_events.len() >= 24 {
            break;
        }
        if is_storybook_event(ev) && chosen_seqs.insert(ev.seq) {
            chosen_events.push(ev);
        }
    }
    if chosen_events.len() < 12 {
        for ev in rt.engine.bus.history.iter().rev() {
            if chosen_events.len() >= 24 {
                break;
            }
            if ev.chronicle_tier >= ChronicleTier::Notable && chosen_seqs.insert(ev.seq) {
                chosen_events.push(ev);
            }
        }
    }
    chosen_events.sort_by_key(|ev| (ev.tick, ev.seq));
    let notable_events: Vec<serde_json::Value> = chosen_events
        .into_iter()
        .map(|ev| {
            serde_json::json!({
                "seq": ev.seq,
                "tick": ev.tick,
                "kind": ev.kind,
                "tier": ev.chronicle_tier,
                "narration": narrate_event(w, ev),
                "primary_entity": ev.primary_entity,
                "region_name": resolve_region_name(w, ev.primary_entity),
                "caused_by": &ev.caused_by,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "generated_tick": w.tick,
        "tick": w.tick,
        "world_id": w.world_id,
        "era": era,
        "year": year,
        "season": w.season(),
        "seed": w.seed,
        "regions_count": w.graph.regions.len(),
        "towns_count": w.graph.regions.len(),
        "total_people": total_people,
        "living_citizens_count": total_people,
        "living_summary": living_summary,
        "actors": actors,
        "dispatches": dispatches,
        "notable_citizens": notable_citizens,
        "pathogen_lineage": &pathogen_lineage,
        "pathogen_strains": &pathogen_lineage,
        "world_scars": world_scars,
        "sects": sects,
        "top_letters": &top_letters,
        "sealed_letters": &top_letters,
        "notable_events": &notable_events,
        "historic_events": &notable_events,
    })))
}

#[derive(Deserialize)]
pub struct WorldmapChunksQuery {
    pub cx0: Option<u16>,
    pub cy0: Option<u16>,
    pub cx1: Option<u16>,
    pub cy1: Option<u16>,
    pub tick: Option<u64>,
    pub token: Option<String>,
}

#[derive(Deserialize)]
pub struct FinderQuery {
    pub q: Option<String>,
    pub category: Option<String>,
    pub limit: Option<usize>,
    pub token: Option<String>,
}

#[derive(Serialize)]
struct FinderItem {
    category: &'static str,
    id: String,
    title: String,
    subtitle: String,
    x: f32,
    y: f32,
    zoom: f32,
    region_id: Option<RegionId>,
    person_id: Option<u32>,
    workplace_id: Option<u32>,
}

/// Downsampled contiguous worldmap overview (`GET /v1/spectator/worldmap/overview`).
pub async fn get_worldmap_overview(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let ov = w.worldmap.overview_downsampled(4);

    let mut pop_by_region: std::collections::HashMap<RegionId, usize> =
        std::collections::HashMap::new();
    for p in w.people.iter().filter(|p| p.alive) {
        *pop_by_region.entry(p.region_id).or_insert(0) += 1;
    }

    let settlements: Vec<serde_json::Value> = w
        .worldmap
        .settlements
        .iter()
        .map(|s| {
            let pop_total = pop_by_region.get(&s.region_id).copied().unwrap_or(0);
            let controller_name = s.controller_actor.map(|aid| resolve_actor_name(w, aid));
            let abandoned = w.worldmap.get_structure(s.x, s.y) == STRUCT_RUIN_SITE;
            let collapse_ticks = w
                .settlement_collapse_ticks
                .get(&s.region_id)
                .copied()
                .unwrap_or(0);
            serde_json::json!({
                "region_id": s.region_id,
                "name": s.name,
                "x": s.x,
                "y": s.y,
                "radius": s.radius,
                "biome": s.biome,
                "biome_name": protocol::worldmap::biome_name(s.biome),
                "controller_actor": s.controller_actor,
                "controller_name": controller_name,
                "pop_total": pop_total,
                "abandoned": abandoned,
                "collapse_ticks": collapse_ticks,
            })
        })
        .collect();

    let seams: Vec<serde_json::Value> = w
        .worldmap
        .seams
        .iter()
        .map(|seam| {
            let nearest_region_name = seam.nearest_region.map(|rid| resolve_region_name(w, rid));
            let claimed_by_name = seam
                .claimed_by_actor
                .and_then(|aid| w.graph.actors.get(&aid).map(|a| a.name.clone()));
            serde_json::json!({
                "id": seam.id,
                "name": seam.name,
                "kind": seam.kind,
                "kind_name": seam.kind_name(),
                "x": seam.x,
                "y": seam.y,
                "tiles": seam.tiles,
                "richness_total": seam.richness_total,
                "nearest_region": seam.nearest_region,
                "nearest_region_name": nearest_region_name,
                "claimed_by_actor": seam.claimed_by_actor.map(|a| a.0),
                "claimed_by_name": claimed_by_name,
                "claimed_region": seam.claimed_region.map(|r| r.0),
                "deep_prospects": seam.deep_prospects,
            })
        })
        .collect();

    let herds: Vec<serde_json::Value> = w
        .worldmap
        .herds
        .iter()
        .map(|h| {
            serde_json::json!({
                "id": h.id,
                "species": h.species,
                "species_name": h.species_name(),
                "x": h.x,
                "y": h.y,
                "count": h.count,
                "domesticated_by": h.domesticated_by,
            })
        })
        .collect();

    let corridors: Vec<serde_json::Value> = w
        .worldmap
        .corridors
        .iter()
        .map(|c| {
            let n = c.tiles.len();
            let mut points: Vec<[u16; 2]> = Vec::with_capacity((n / 4) + 2);
            for (idx, &(tx, ty)) in c.tiles.iter().enumerate() {
                if idx == 0 || idx + 1 == n || idx % 4 == 0 {
                    points.push([tx, ty]);
                }
            }
            serde_json::json!({
                "from_region": c.from_region,
                "to_region": c.to_region,
                "length": c.length,
                "tier": c.tier,
                "tier_name": corridor_tier_name(c.tier),
                "speed_mult": corridor_tier_speed_mult(c.tier),
                "points": points,
            })
        })
        .collect();

    let total_tiles = (w.worldmap.width as usize) * (w.worldmap.height as usize);
    let developed_tiles: usize = w
        .worldmap
        .chunks
        .iter()
        .flat_map(|ch| ch.structure.iter())
        .filter(|&&st| st > 0)
        .count();
    let total_livestock: usize = w.worldmap.herds.iter().map(|h| h.count as usize).sum();
    let power_links: Vec<[u16; 4]> = w
        .power_grids
        .values()
        .flat_map(|g| g.links.iter().map(|&(x0, y0, x1, y1)| [x0, y0, x1, y1]))
        .collect();
    let cart_regions = collect_cart_regions(w);

    let levies: Vec<serde_json::Value> = w
        .levies
        .iter()
        .filter(|l| levy_is_active(l))
        .map(|l| {
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "actor_id": l.actor_id,
                "x": l.x,
                "y": l.y,
                "member_count": l.member_person_ids.len(),
                "gear_tier": l.gear_tier.code(),
                "supply_rations": l.supply_rations,
                "status": l.status.code(),
                "route_tiles": l.route_tiles,
                "chokepoint_tile": l.chokepoint_tile,
            })
        })
        .collect();

    let supply_trains: Vec<serde_json::Value> = w
        .supply_trains
        .iter()
        .map(|st| {
            serde_json::json!({
                "id": st.id,
                "levy_id": st.levy_id,
                "actor_id": st.actor_id,
                "x": st.x,
                "y": st.y,
                "mode": st.mode.code(),
                "cargo_rations": st.cargo_rations,
                "returning": st.returning,
                "intercepted": st.intercepted,
            })
        })
        .collect();

    let skirmishes: Vec<serde_json::Value> = w
        .skirmishes
        .iter()
        .rev()
        .take(24)
        .map(|sk| {
            serde_json::json!({
                "id": sk.id,
                "tick": sk.tick,
                "x": sk.x,
                "y": sk.y,
                "terrain_note": sk.terrain_note,
                "summary": sk.summary,
            })
        })
        .collect();

    let scouts: Vec<serde_json::Value> = w
        .scout_parties
        .iter()
        .map(|sp| {
            serde_json::json!({
                "id": sp.id,
                "actor_id": sp.actor_id,
                "origin_region_id": sp.origin_region_id,
                "x": sp.x,
                "y": sp.y,
                "target_x": sp.target_x,
                "target_y": sp.target_y,
                "status": sp.status,
                "discoveries": sp.discoveries,
            })
        })
        .collect();

    let first_contacts: Vec<serde_json::Value> = w
        .first_contacts
        .iter()
        .map(|fc| {
            serde_json::json!({
                "actor_a": fc.actor_a,
                "actor_b": fc.actor_b,
                "actor_a_name": resolve_actor_name(w, fc.actor_a),
                "actor_b_name": resolve_actor_name(w, fc.actor_b),
                "tick": fc.tick,
                "x": fc.x,
                "y": fc.y,
                "discovered_region_id": fc.discovered_region_id,
                "summary": fc.summary,
            })
        })
        .collect();

    let trade_convoys: Vec<serde_json::Value> = w
        .trade_convoys
        .iter()
        .map(|cv| {
            let route_tiles: Vec<[u16; 2]> =
                cv.route_tiles.iter().map(|&(tx, ty)| [tx, ty]).collect();
            serde_json::json!({
                "id": cv.id,
                "seller_actor_id": cv.seller_actor_id,
                "commodity": cv.commodity.code(),
                "commodity_label": cv.commodity.label(),
                "qty": cv.qty,
                "mode": cv.mode.code(),
                "x": cv.x,
                "y": cv.y,
                "route_tiles": route_tiles,
                "intercepted": cv.intercepted,
                "is_bullion_settlement": cv.is_bullion_settlement,
            })
        })
        .collect();

    let land_claims: Vec<serde_json::Value> = w
        .land_claims
        .iter()
        .map(|lc| {
            serde_json::json!({
                "id": lc.id,
                "actor_id": lc.actor_id,
                "actor_name": resolve_actor_name(w, lc.actor_id),
                "name": lc.name,
                "x": lc.x,
                "y": lc.y,
                "radius": lc.radius,
                "claimed_tick": lc.claimed_tick,
                "is_contested": lc.is_contested,
                "contested_by": lc.contested_by,
            })
        })
        .collect();

    let border_disputes: Vec<serde_json::Value> = w
        .border_disputes
        .iter()
        .map(|bd| {
            serde_json::json!({
                "id": bd.id,
                "claim_a_id": bd.claim_a_id,
                "claim_b_id": bd.claim_b_id,
                "actor_a": bd.actor_a,
                "actor_b": bd.actor_b,
                "actor_a_name": resolve_actor_name(w, bd.actor_a),
                "actor_b_name": resolve_actor_name(w, bd.actor_b),
                "x": bd.x,
                "y": bd.y,
                "overlap_tiles": bd.overlap_tiles,
                "opened_tick": bd.opened_tick,
                "tension_bonus": bd.tension_bonus,
            })
        })
        .collect();

    let pioneer_convoys: Vec<serde_json::Value> = w
        .pioneer_convoys
        .iter()
        .map(|pc| {
            let route_tiles: Vec<[u16; 2]> =
                pc.route_tiles.iter().map(|&(tx, ty)| [tx, ty]).collect();
            serde_json::json!({
                "id": pc.id,
                "actor_id": pc.actor_id,
                "actor_name": resolve_actor_name(w, pc.actor_id),
                "origin_region_id": pc.origin_region_id,
                "kind": pc.kind.code(),
                "target_name": pc.target_name,
                "target_x": pc.target_x,
                "target_y": pc.target_y,
                "x": pc.x,
                "y": pc.y,
                "settlers": pc.settler_person_ids.len(),
                "timber": pc.timber,
                "stone": pc.stone,
                "tools": pc.tools,
                "food": pc.food,
                "route_tiles": route_tiles,
                "route_idx": pc.route_idx,
            })
        })
        .collect();

    let river_hydrology: Vec<serde_json::Value> = w
        .river_hydrology
        .iter()
        .map(|rh| {
            serde_json::json!({
                "river_id": rh.river_id,
                "name": rh.name,
                "length_tiles": rh.length_tiles,
                "headwater_flow": rh.headwater_flow,
                "avg_effluent": rh.avg_effluent,
                "avg_salinity": rh.avg_salinity,
                "affected_regions": rh.affected_regions,
            })
        })
        .collect();

    let region_river_metrics: Vec<serde_json::Value> = w
        .region_river_metrics
        .values()
        .map(|rm| {
            serde_json::json!({
                "region_id": rm.region_id,
                "region_name": resolve_region_name(w, rm.region_id),
                "river_id": rm.river_id,
                "river_name": rm.river_name,
                "river_pos_pct": rm.river_pos_pct,
                "water_flow": rm.water_flow,
                "effluent": rm.effluent,
                "upstream_draw": rm.upstream_draw,
                "pathogen_inflow": rm.pathogen_inflow,
            })
        })
        .collect();

    let region_tenure: std::collections::BTreeMap<RegionId, serde_json::Value> = w
        .graph
        .regions
        .keys()
        .chain(w.region_tenure.keys())
        .copied()
        .map(|rid| {
            let tenure = w.region_tenure.get(&rid).copied().unwrap_or_default();
            (
                rid,
                serde_json::json!({
                    "code": tenure.code(),
                    "label": tenure.label(),
                }),
            )
        })
        .collect();

    let default_x = w.worldmap.width / 2;
    let default_y = w.worldmap.height / 2;
    let active_sieges = build_active_sieges_json(w);
    let power_grid_status: Vec<serde_json::Value> = w
        .power_grids
        .values()
        .map(|g| {
            let (net_watts, power_ratio, brownout) = compute_power_grid_metrics(g);
            let (x, y) = w
                .worldmap
                .settlement_anchor(g.region_id)
                .map(|a| (a.x, a.y))
                .unwrap_or((default_x, default_y));
            serde_json::json!({
                "region_id": g.region_id,
                "region_name": resolve_region_name(w, g.region_id),
                "conductor": g.conductor_mat.label(),
                "generated_watts": g.generated_watts,
                "line_loss_watts": g.line_loss_watts,
                "consumed_watts": g.consumed_watts,
                "net_watts": net_watts,
                "power_ratio": power_ratio,
                "brownout": brownout,
                "x": x,
                "y": y,
            })
        })
        .collect();
    let water_grievances = build_water_grievances_json(w);
    let couriers: Vec<serde_json::Value> = w
        .graph
        .couriers
        .values()
        .filter(|c| c.active && !c.is_bureaucratic)
        .filter_map(|c| {
            let EntityLocation::OnRoute {
                route_id,
                from,
                to,
                progress,
                total,
            } = c.location
            else {
                return None;
            };
            let sender_actor_id = c.payload.true_sender;
            let recipient_actor_id = c.payload.intended_recipient;
            let (from_x, from_y) = w
                .worldmap
                .settlement_anchor(from)
                .or_else(|| {
                    w.graph
                        .actor_capital_region(sender_actor_id)
                        .and_then(|rid| w.worldmap.settlement_anchor(rid))
                })
                .map(|a| (a.x, a.y))
                .unwrap_or((default_x, default_y));
            let (to_x, to_y) = w
                .worldmap
                .settlement_anchor(to)
                .or_else(|| {
                    w.graph
                        .actor_capital_region(recipient_actor_id)
                        .and_then(|rid| w.worldmap.settlement_anchor(rid))
                })
                .map(|a| (a.x, a.y))
                .unwrap_or((default_x, default_y));
            let progress_ratio = round2((progress as f64 / total.max(1) as f64).clamp(0.0, 1.0));
            Some(serde_json::json!({
                "id": c.id,
                "sender_actor_id": sender_actor_id,
                "sender_name": resolve_actor_name(w, sender_actor_id),
                "recipient_actor_id": recipient_actor_id,
                "recipient_name": resolve_actor_name(w, recipient_actor_id),
                "from_x": from_x,
                "from_y": from_y,
                "to_x": to_x,
                "to_y": to_y,
                "progress": progress_ratio,
                "overland": route_id.0 == 0,
                "subject": c.payload.subject,
            }))
        })
        .collect();

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "season": w.season(),
        "width": ov.width,
        "height": ov.height,
        "chunk_size": ov.chunk_size,
        "chunks_x": ov.chunks_x,
        "chunks_y": ov.chunks_y,
        "grid_w": ov.grid_w,
        "grid_h": ov.grid_h,
        "step": ov.step,
        "biome": ov.biome,
        "elevation": ov.elevation,
        "water": ov.water,
        "structure": ov.structure,
        "deposit_kind": ov.deposit_kind,
        "owner_actor": ov.owner_actor,
        "settlements": settlements,
        "seams": seams,
        "herds": herds,
        "corridors": corridors,
        "tech_count": w.tech_blueprints.len(),
        "power_links": power_links,
        "power_grid_status": power_grid_status,
        "cart_regions": cart_regions,
        "levies": levies,
        "active_sieges": active_sieges,
        "supply_trains": supply_trains,
        "skirmishes": skirmishes,
        "scouts": scouts,
        "first_contacts": first_contacts,
        "trade_convoys": trade_convoys,
        "couriers": couriers,
        "land_claims": land_claims,
        "border_disputes": border_disputes,
        "pioneer_convoys": pioneer_convoys,
        "river_hydrology": river_hydrology,
        "region_river_metrics": region_river_metrics,
        "water_grievances": water_grievances,
        "region_tenure": region_tenure,
        "stats": {
            "total_tiles": total_tiles,
            "developed_tiles": developed_tiles,
            "seams_count": w.worldmap.seams.len(),
            "herds_count": w.worldmap.herds.len(),
            "total_livestock": total_livestock,
        },
    })))
}

/// Stream viewport worldmap chunks, citizens, and herds (`GET /v1/spectator/worldmap/chunks`).
pub async fn get_worldmap_chunks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldmapChunksQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

    let chunk_size = if w.worldmap.chunk_size > 0 {
        w.worldmap.chunk_size
    } else {
        protocol::worldmap::WORLD_CHUNK_SIZE
    };

    if !w.worldmap.is_initialized() || w.worldmap.chunks_x == 0 || w.worldmap.chunks_y == 0 {
        return Ok(Json(serde_json::json!({
            "tick": w.tick,
            "season": w.season(),
            "chunk_size": chunk_size,
            "cx0": 0u16,
            "cy0": 0u16,
            "cx1": 0u16,
            "cy1": 0u16,
            "chunks": Vec::<serde_json::Value>::new(),
            "people": Vec::<serde_json::Value>::new(),
            "herds": Vec::<serde_json::Value>::new(),
            "workplaces": Vec::<serde_json::Value>::new(),
            "power_links": Vec::<[u16; 4]>::new(),
            "cart_regions": Vec::<RegionId>::new(),
            "levies": Vec::<serde_json::Value>::new(),
            "supply_trains": Vec::<serde_json::Value>::new(),
            "skirmishes": Vec::<serde_json::Value>::new(),
            "scouts": Vec::<serde_json::Value>::new(),
            "first_contacts": Vec::<serde_json::Value>::new(),
            "trade_convoys": Vec::<serde_json::Value>::new(),
        })));
    }

    let max_cx = w.worldmap.chunks_x - 1;
    let max_cy = w.worldmap.chunks_y - 1;
    let mut cx0 = q.cx0.unwrap_or(0).min(max_cx);
    let mut cy0 = q.cy0.unwrap_or(0).min(max_cy);
    let mut cx1 = q.cx1.unwrap_or(3).min(max_cx);
    let mut cy1 = q.cy1.unwrap_or(3).min(max_cy);
    if cx1 < cx0 {
        std::mem::swap(&mut cx0, &mut cx1);
    }
    if cy1 < cy0 {
        std::mem::swap(&mut cy0, &mut cy1);
    }
    while ((cx1 - cx0) as usize + 1) * ((cy1 - cy0) as usize + 1) > 36 {
        if (cx1 - cx0) >= (cy1 - cy0) && cx1 > cx0 {
            cx1 -= 1;
        } else if cy1 > cy0 {
            cy1 -= 1;
        } else {
            break;
        }
    }

    let mut chunks: Vec<serde_json::Value> =
        Vec::with_capacity(((cx1 - cx0) as usize + 1) * ((cy1 - cy0) as usize + 1));
    for cy in cy0..=cy1 {
        for cx in cx0..=cx1 {
            if let Some(ch) = w.worldmap.chunk(cx, cy) {
                chunks.push(serde_json::json!({
                    "cx": ch.cx,
                    "cy": ch.cy,
                    "elevation": ch.elevation,
                    "biome": ch.biome,
                    "water": ch.water,
                    "fertility": ch.fertility,
                    "salinity": ch.salinity,
                    "vegetation": ch.vegetation,
                    "deposit_kind": ch.deposit_kind,
                    "deposit_richness": ch.deposit_richness,
                    "structure": ch.structure,
                    "owner_actor": ch.owner_actor,
                    "controller_region": ch.controller_region,
                }));
            }
        }
    }

    let min_x = (cx0 as f32) * (chunk_size as f32);
    let max_x = ((cx1 as f32) + 1.0) * (chunk_size as f32);
    let min_y = (cy0 as f32) * (chunk_size as f32);
    let max_y = ((cy1 as f32) + 1.0) * (chunk_size as f32);

    let mut people: Vec<serde_json::Value> = Vec::new();
    for p in w.people.iter().filter(|p| p.alive) {
        let (wx, wy) = person_live_world_pos(w, p);
        if wx >= min_x && wx <= max_x && wy >= min_y && wy <= max_y {
            people.push(serde_json::json!({
                "id": p.id,
                "name": p.name,
                "region_id": p.region_id,
                "x": wx,
                "y": wy,
                "home_wx": p.home_wx,
                "home_wy": p.home_wy,
                "workplace_id": p.workplace_id,
                "emergent_title": p.emergent_title,
                "activity_label": p.activity_label,
                "role": p.role,
                "fsm_state": p.fsm_state,
                "mood": p.mood,
                "health": p.health,
                "infection_strain": p.infection_strain,
                "carrying": carry_item_name(p.carrying),
            }));
            if people.len() >= 1200 {
                break;
            }
        }
    }

    let herds: Vec<serde_json::Value> = w
        .worldmap
        .herds
        .iter()
        .filter(|h| h.x >= min_x && h.x <= max_x && h.y >= min_y && h.y <= max_y)
        .map(|h| {
            serde_json::json!({
                "id": h.id,
                "species": h.species,
                "species_name": h.species_name(),
                "x": h.x,
                "y": h.y,
                "count": h.count,
                "home_x": h.home_x,
                "home_y": h.home_y,
                "domesticated_by": h.domesticated_by,
            })
        })
        .collect();

    let workplaces: Vec<serde_json::Value> = w
        .workplaces
        .iter()
        .filter(|wp| {
            let wx = wp.x as f32;
            let wy = wp.y as f32;
            wx >= min_x && wx <= max_x && wy >= min_y && wy <= max_y
        })
        .map(|wp| {
            let primary_skill_name = w
                .skill_registry
                .get(wp.primary_skill_id)
                .map(|s| s.name.as_str())
                .unwrap_or("Unknown");
            serde_json::json!({
                "id": wp.id,
                "name": wp.name,
                "kind": wp.kind,
                "kind_label": wp.kind.label(),
                "region_id": wp.region_id,
                "x": wp.x,
                "y": wp.y,
                "worker_count": wp.worker_ids.len(),
                "max_workers": wp.max_workers,
                "wage_offer": wp.wage_offer,
                "output_item": wp.output_item,
                "output_stock": wp.output_stock,
                "total_produced": wp.total_produced,
                "primary_skill_name": primary_skill_name,
            })
        })
        .collect();

    let pad_min_x = min_x - 2.0;
    let pad_max_x = max_x + 2.0;
    let pad_min_y = min_y - 2.0;
    let pad_max_y = max_y + 2.0;
    let mut power_links: Vec<[u16; 4]> = Vec::new();
    for g in w.power_grids.values() {
        for &(x0, y0, x1, y1) in &g.links {
            let seg_min_x = x0.min(x1) as f32;
            let seg_max_x = x0.max(x1) as f32;
            let seg_min_y = y0.min(y1) as f32;
            let seg_max_y = y0.max(y1) as f32;
            if seg_max_x >= pad_min_x
                && seg_min_x <= pad_max_x
                && seg_max_y >= pad_min_y
                && seg_min_y <= pad_max_y
            {
                power_links.push([x0, y0, x1, y1]);
            }
        }
    }
    let cart_regions = collect_cart_regions(w);

    let levies: Vec<serde_json::Value> = w
        .levies
        .iter()
        .filter(|l| {
            levy_is_active(l)
                && l.x >= pad_min_x
                && l.x <= pad_max_x
                && l.y >= pad_min_y
                && l.y <= pad_max_y
        })
        .map(|l| {
            let route_tiles: Vec<[u16; 2]> =
                l.route_tiles.iter().map(|&(tx, ty)| [tx, ty]).collect();
            let chokepoint_tile: Option<[u16; 2]> = l.chokepoint_tile.map(|(tx, ty)| [tx, ty]);
            serde_json::json!({
                "id": l.id,
                "name": l.name,
                "actor_id": l.actor_id,
                "x": l.x,
                "y": l.y,
                "member_count": l.member_person_ids.len(),
                "gear_tier": l.gear_tier.code(),
                "supply_rations": l.supply_rations,
                "status": l.status.code(),
                "route_tiles": route_tiles,
                "chokepoint_tile": chokepoint_tile,
            })
        })
        .collect();

    let supply_trains: Vec<serde_json::Value> = w
        .supply_trains
        .iter()
        .filter(|st| {
            st.x >= pad_min_x && st.x <= pad_max_x && st.y >= pad_min_y && st.y <= pad_max_y
        })
        .map(|st| {
            serde_json::json!({
                "id": st.id,
                "levy_id": st.levy_id,
                "actor_id": st.actor_id,
                "x": st.x,
                "y": st.y,
                "mode": st.mode.code(),
                "cargo_rations": st.cargo_rations,
                "returning": st.returning,
                "intercepted": st.intercepted,
            })
        })
        .collect();

    let skirmishes: Vec<serde_json::Value> = w
        .skirmishes
        .iter()
        .rev()
        .take(24)
        .filter(|sk| {
            let kx = sk.x as f32;
            let ky = sk.y as f32;
            kx >= pad_min_x && kx <= pad_max_x && ky >= pad_min_y && ky <= pad_max_y
        })
        .map(|sk| {
            serde_json::json!({
                "id": sk.id,
                "tick": sk.tick,
                "x": sk.x,
                "y": sk.y,
                "terrain_note": sk.terrain_note,
                "summary": sk.summary,
            })
        })
        .collect();

    let scouts: Vec<serde_json::Value> = w
        .scout_parties
        .iter()
        .filter(|sp| {
            sp.x >= pad_min_x && sp.x <= pad_max_x && sp.y >= pad_min_y && sp.y <= pad_max_y
        })
        .map(|sp| {
            serde_json::json!({
                "id": sp.id,
                "actor_id": sp.actor_id,
                "origin_region_id": sp.origin_region_id,
                "x": sp.x,
                "y": sp.y,
                "target_x": sp.target_x,
                "target_y": sp.target_y,
                "status": sp.status,
                "discoveries": sp.discoveries,
            })
        })
        .collect();

    let first_contacts: Vec<serde_json::Value> = w
        .first_contacts
        .iter()
        .filter(|fc| {
            let fx = fc.x as f32;
            let fy = fc.y as f32;
            fx >= pad_min_x && fx <= pad_max_x && fy >= pad_min_y && fy <= pad_max_y
        })
        .map(|fc| {
            serde_json::json!({
                "actor_a": fc.actor_a,
                "actor_b": fc.actor_b,
                "actor_a_name": resolve_actor_name(w, fc.actor_a),
                "actor_b_name": resolve_actor_name(w, fc.actor_b),
                "tick": fc.tick,
                "x": fc.x,
                "y": fc.y,
                "discovered_region_id": fc.discovered_region_id,
                "summary": fc.summary,
            })
        })
        .collect();

    let trade_convoys: Vec<serde_json::Value> = w
        .trade_convoys
        .iter()
        .filter(|cv| {
            cv.x >= pad_min_x && cv.x <= pad_max_x && cv.y >= pad_min_y && cv.y <= pad_max_y
        })
        .map(|cv| {
            let route_tiles: Vec<[u16; 2]> =
                cv.route_tiles.iter().map(|&(tx, ty)| [tx, ty]).collect();
            serde_json::json!({
                "id": cv.id,
                "seller_actor_id": cv.seller_actor_id,
                "commodity": cv.commodity.code(),
                "commodity_label": cv.commodity.label(),
                "qty": cv.qty,
                "mode": cv.mode.code(),
                "x": cv.x,
                "y": cv.y,
                "route_tiles": route_tiles,
                "intercepted": cv.intercepted,
                "is_bullion_settlement": cv.is_bullion_settlement,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "season": w.season(),
        "chunk_size": chunk_size,
        "cx0": cx0,
        "cy0": cy0,
        "cx1": cx1,
        "cy1": cy1,
        "chunks": chunks,
        "people": people,
        "herds": herds,
        "workplaces": workplaces,
        "power_links": power_links,
        "cart_regions": cart_regions,
        "levies": levies,
        "supply_trains": supply_trains,
        "skirmishes": skirmishes,
        "scouts": scouts,
        "first_contacts": first_contacts,
        "trade_convoys": trade_convoys,
    })))
}

/// Universal Ctrl+K world finder across settlements, tech blueprints, workplaces, skills, seams, herds, citizens, and factions (`GET /v1/spectator/finder`).
pub async fn get_world_finder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<FinderQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;

    let raw_q = q.q.as_deref().unwrap_or("").trim();
    let q_lower = raw_q.to_ascii_lowercase();
    let limit = q.limit.unwrap_or(24).clamp(1, 50);
    let cat_filter: Option<String> = q
        .category
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(|s| s.to_ascii_lowercase());
    let allow_cat = |cat: &str| -> bool {
        match cat_filter.as_deref() {
            None => true,
            Some(f) => {
                f == cat || f.trim_end_matches('s') == cat || (cat == "levy" && f == "levies")
            }
        }
    };

    let mut pop_by_region: std::collections::HashMap<RegionId, usize> =
        std::collections::HashMap::new();
    for p in w.people.iter().filter(|p| p.alive) {
        *pop_by_region.entry(p.region_id).or_insert(0) += 1;
    }

    let mut governor_pids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    let mut official_pids: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
    for c in w.graph.characters.values().filter(|c| c.alive) {
        if let Some(pid) = c.person_id {
            official_pids.insert(pid);
            if c.office == OfficeKind::Governor {
                governor_pids.insert(pid);
            }
        }
    }

    let mut results: Vec<FinderItem> = Vec::with_capacity(limit);

    if q_lower.is_empty() {
        // Curated Ctrl+K highlights: all settlements, top 6 richest seams, top 4 largest herds,
        // linked governors / notable citizens, and active factions when space or category requests them.
        if allow_cat("settlement") {
            for s in &w.worldmap.settlements {
                let biome_name = protocol::worldmap::biome_name(s.biome);
                let ctrl_name = s.controller_actor.map(|aid| resolve_actor_name(w, aid));
                let pop = pop_by_region.get(&s.region_id).copied().unwrap_or(0);
                let subtitle = match &ctrl_name {
                    Some(c) => format!("{biome_name} · {c} · {pop} citizens"),
                    None => format!("{biome_name} · Unclaimed · {pop} citizens"),
                };
                results.push(FinderItem {
                    category: "settlement",
                    id: s.region_id.to_string(),
                    title: s.name.clone(),
                    subtitle,
                    x: s.x as f32,
                    y: s.y as f32,
                    zoom: 1.05,
                    region_id: Some(s.region_id),
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        if allow_cat("tech") {
            let mut sorted_bps: Vec<_> = w.tech_blueprints.iter().collect();
            sorted_bps.sort_by(|a, b| {
                b.adopted_workplaces
                    .cmp(&a.adopted_workplaces)
                    .then_with(|| b.power_watts.cmp(&a.power_watts))
                    .then_with(|| a.id.cmp(&b.id))
            });
            let take_n = if cat_filter.is_some() { limit } else { 6 };
            for bp in sorted_bps.into_iter().take(take_n) {
                let (tx, ty) = w
                    .worldmap
                    .settlement_anchor(bp.origin_region_id)
                    .map(|s| (s.x as f32, s.y as f32))
                    .unwrap_or((
                        (w.worldmap.width as f32) * 0.5,
                        (w.worldmap.height as f32) * 0.5,
                    ));
                let origin_region_name = resolve_region_name(w, bp.origin_region_id);
                results.push(FinderItem {
                    category: "tech",
                    id: format!("tech:{}", bp.id),
                    title: bp.name.clone(),
                    subtitle: format!(
                        "{} · {}W · {} · {}",
                        bp.domain.label(),
                        bp.power_watts,
                        bp.minted_skill_name,
                        origin_region_name
                    ),
                    x: tx,
                    y: ty,
                    zoom: 1.65,
                    region_id: Some(bp.origin_region_id),
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        if allow_cat("levy") {
            let mut sorted_levies: Vec<_> =
                w.levies.iter().filter(|l| levy_is_active(l)).collect();
            sorted_levies.sort_by(|a, b| {
                b.member_person_ids
                    .len()
                    .cmp(&a.member_person_ids.len())
                    .then_with(|| a.id.cmp(&b.id))
            });
            let take_n = if cat_filter.is_some() { limit } else { 6 };
            for levy in sorted_levies.into_iter().take(take_n) {
                results.push(FinderItem {
                    category: "levy",
                    id: format!("levy:{}", levy.id),
                    title: levy.name.clone(),
                    subtitle: format!(
                        "{} · {} citizens · {} · {}% supply",
                        levy.status.label(),
                        levy.member_person_ids.len(),
                        levy.gear_label,
                        levy.supply_rations
                    ),
                    x: levy.x,
                    y: levy.y,
                    zoom: 1.65,
                    region_id: Some(levy.home_region_id),
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        if allow_cat("workplace") {
            let mut sorted_wps: Vec<_> = w.workplaces.iter().collect();
            sorted_wps.sort_by(|a, b| {
                b.total_produced
                    .cmp(&a.total_produced)
                    .then_with(|| b.worker_ids.len().cmp(&a.worker_ids.len()))
                    .then_with(|| a.id.cmp(&b.id))
            });
            let take_n = if cat_filter.is_some() { limit } else { 6 };
            for wp in sorted_wps.into_iter().take(take_n) {
                results.push(FinderItem {
                    category: "workplace",
                    id: format!("wp:{}", wp.id),
                    title: wp.name.clone(),
                    subtitle: format!(
                        "{} · {}/{} workers · {} ({}) · wage {}",
                        wp.kind.label(),
                        wp.worker_ids.len(),
                        wp.max_workers,
                        wp.output_item,
                        wp.output_stock,
                        wp.wage_offer
                    ),
                    x: wp.x as f32,
                    y: wp.y as f32,
                    zoom: 1.65,
                    region_id: Some(wp.region_id),
                    person_id: None,
                    workplace_id: Some(wp.id),
                });
            }
        }

        if allow_cat("skill") {
            let mut sorted_skills: Vec<_> = w.skill_registry.skills.iter().collect();
            sorted_skills.sort_by(|a, b| {
                b.practitioners
                    .cmp(&a.practitioners)
                    .then_with(|| a.id.cmp(&b.id))
            });
            let take_n = if cat_filter.is_some() { limit } else { 6 };
            for s in sorted_skills.into_iter().take(take_n) {
                let best_wp = w
                    .workplaces
                    .iter()
                    .filter(|wp| wp.primary_skill_id == s.id)
                    .max_by(|a, b| {
                        a.total_produced
                            .cmp(&b.total_produced)
                            .then_with(|| a.output_stock.cmp(&b.output_stock))
                            .then_with(|| a.worker_ids.len().cmp(&b.worker_ids.len()))
                            .then_with(|| b.id.cmp(&a.id))
                    });
                let (tx, ty, zoom, reg_id, wp_id) = if let Some(wp) = best_wp {
                    (wp.x as f32, wp.y as f32, 1.65, Some(wp.region_id), Some(wp.id))
                } else if let Some(st) = w.worldmap.settlements.first() {
                    (st.x as f32, st.y as f32, 1.05, Some(st.region_id), None)
                } else {
                    (
                        (w.worldmap.width as f32) * 0.5,
                        (w.worldmap.height as f32) * 0.5,
                        1.0,
                        None,
                        None,
                    )
                };
                results.push(FinderItem {
                    category: "skill",
                    id: format!("skill:{}", s.id),
                    title: s.name.clone(),
                    subtitle: format!(
                        "{} practitioners · {}",
                        s.practitioners,
                        protocol::skills::aptitude_name(s.primary_aptitude)
                    ),
                    x: tx,
                    y: ty,
                    zoom,
                    region_id: reg_id,
                    person_id: None,
                    workplace_id: wp_id,
                });
            }
        }

        if allow_cat("seam") {
            let mut sorted_seams: Vec<_> = w.worldmap.seams.iter().collect();
            sorted_seams.sort_by(|a, b| {
                b.richness_total
                    .cmp(&a.richness_total)
                    .then_with(|| a.id.cmp(&b.id))
            });
            let take_n = if cat_filter.is_some() { limit } else { 6 };
            for seam in sorted_seams.into_iter().take(take_n) {
                let near = seam
                    .nearest_region
                    .map(|rid| format!(" · near {}", resolve_region_name(w, rid)))
                    .unwrap_or_default();
                results.push(FinderItem {
                    category: "seam",
                    id: format!("seam:{}", seam.id),
                    title: seam.name.clone(),
                    subtitle: format!(
                        "{} · {} tiles · richness {}{}",
                        seam.kind_name(),
                        seam.tiles,
                        seam.richness_total,
                        near
                    ),
                    x: seam.x as f32,
                    y: seam.y as f32,
                    zoom: 1.25,
                    region_id: seam.nearest_region,
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        if allow_cat("herd") {
            let mut sorted_herds: Vec<_> = w.worldmap.herds.iter().collect();
            sorted_herds.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.id.cmp(&b.id)));
            let take_n = if cat_filter.is_some() { limit } else { 4 };
            for h in sorted_herds.into_iter().take(take_n) {
                let subtitle = match h.domesticated_by {
                    Some(aid) => {
                        format!("{} head · {}", h.count, resolve_actor_name(w, aid))
                    }
                    None => format!("{} head · wild herd", h.count),
                };
                results.push(FinderItem {
                    category: "herd",
                    id: format!("herd:{}", h.id),
                    title: format!("{} Herd #{}", h.species_name(), h.id),
                    subtitle,
                    x: h.x,
                    y: h.y,
                    zoom: 1.35,
                    region_id: None,
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        if allow_cat("citizen") {
            let mut scored_people: Vec<(i64, &Person)> = w
                .people
                .iter()
                .filter(|p| p.alive)
                .map(|p| {
                    let mut score: i64 = 0;
                    if governor_pids.contains(&p.id) {
                        score += 500;
                    } else if official_pids.contains(&p.id) {
                        score += 350;
                    }
                    score += (p.journal.len().min(4) as i64) * 50;
                    if matches!(
                        p.role,
                        HumanRole::Healer | HumanRole::Builder | HumanRole::Scribe | HumanRole::Elder
                    ) {
                        score += 60;
                    }
                    score += (p.skill as i64) / 2;
                    (score, p)
                })
                .collect();
            scored_people.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.id.cmp(&b.1.id)));
            let take_n = if cat_filter.is_some() { limit } else { 8 };
            for (_, p) in scored_people.into_iter().take(take_n) {
                let (wx, wy) = person_live_world_pos(w, p);
                let gov_tag = if governor_pids.contains(&p.id) {
                    "Governor · "
                } else {
                    ""
                };
                let title_part = if !p.emergent_title.is_empty() {
                    p.emergent_title.as_str()
                } else {
                    p.role.as_str()
                };
                let activity_part = if !p.activity_label.is_empty() {
                    p.activity_label.as_str()
                } else {
                    p.fsm_state.as_str()
                };
                results.push(FinderItem {
                    category: "citizen",
                    id: format!("person:{}", p.id),
                    title: p.name.clone(),
                    subtitle: format!(
                        "{}{} · {} · {}",
                        gov_tag,
                        title_part,
                        activity_part,
                        resolve_region_name(w, p.region_id)
                    ),
                    x: wx,
                    y: wy,
                    zoom: 1.85,
                    region_id: Some(p.region_id),
                    person_id: Some(p.id),
                    workplace_id: None,
                });
            }
        }

        if allow_cat("faction") {
            for a in w.graph.actors.values().filter(|a| a.active) {
                let cap_rid = w.graph.actor_capital_region(a.id);
                let anchor = cap_rid
                    .and_then(|rid| w.worldmap.settlement_anchor(rid))
                    .or_else(|| {
                        w.worldmap
                            .settlements
                            .iter()
                            .find(|s| s.controller_actor == Some(a.id))
                    });
                let Some(anc) = anchor else {
                    continue;
                };
                let region_cnt = w.graph.actor_regions(a.id).len();
                results.push(FinderItem {
                    category: "faction",
                    id: a.id.to_string(),
                    title: a.name.clone(),
                    subtitle: format!(
                        "{:?} · {} regions · capital {}",
                        a.actor_kind, region_cnt, anc.name
                    ),
                    x: anc.x as f32,
                    y: anc.y as f32,
                    zoom: 0.65,
                    region_id: Some(anc.region_id),
                    person_id: None,
                    workplace_id: None,
                });
            }
        }

        results.truncate(limit);
    } else {
        // Scored substring search across all enabled categories.
        let mut ranked: Vec<(u8, FinderItem)> = Vec::new();

        if allow_cat("settlement") {
            for s in &w.worldmap.settlements {
                let biome_name = protocol::worldmap::biome_name(s.biome);
                let ctrl_name = s.controller_actor.map(|aid| resolve_actor_name(w, aid));
                let name_l = s.name.to_ascii_lowercase();
                let biome_l = biome_name.to_ascii_lowercase();
                let ctrl_l = ctrl_name
                    .as_deref()
                    .map(|n| n.to_ascii_lowercase())
                    .unwrap_or_default();
                if name_l.contains(&q_lower)
                    || biome_l.contains(&q_lower)
                    || (!ctrl_l.is_empty() && ctrl_l.contains(&q_lower))
                    || s.region_id.to_string().to_ascii_lowercase().contains(&q_lower)
                {
                    let prio = if name_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower) {
                        1
                    } else {
                        2
                    };
                    let pop = pop_by_region.get(&s.region_id).copied().unwrap_or(0);
                    let subtitle = match &ctrl_name {
                        Some(c) => format!("{biome_name} · {c} · {pop} citizens"),
                        None => format!("{biome_name} · Unclaimed · {pop} citizens"),
                    };
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "settlement",
                            id: s.region_id.to_string(),
                            title: s.name.clone(),
                            subtitle,
                            x: s.x as f32,
                            y: s.y as f32,
                            zoom: 1.05,
                            region_id: Some(s.region_id),
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("tech") {
            for bp in &w.tech_blueprints {
                let name_l = bp.name.to_ascii_lowercase();
                let code_l = bp.code.to_ascii_lowercase();
                let domain_l = bp.domain.label().to_ascii_lowercase();
                let domain_code_l = bp.domain.code().to_ascii_lowercase();
                let skill_l = bp.minted_skill_name.to_ascii_lowercase();
                let inv_l = bp.inventor_name.to_ascii_lowercase();
                let origin_region_name = resolve_region_name(w, bp.origin_region_id);
                let origin_l = origin_region_name.to_ascii_lowercase();
                let id_str = format!("tech:{}", bp.id);
                if name_l.contains(&q_lower)
                    || code_l.contains(&q_lower)
                    || domain_l.contains(&q_lower)
                    || domain_code_l.contains(&q_lower)
                    || skill_l.contains(&q_lower)
                    || inv_l.contains(&q_lower)
                    || origin_l.contains(&q_lower)
                    || id_str.contains(&q_lower)
                {
                    let prio = if name_l.starts_with(&q_lower) || code_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower)
                        || code_l.contains(&q_lower)
                        || domain_l.starts_with(&q_lower)
                        || skill_l.contains(&q_lower)
                    {
                        1
                    } else {
                        2
                    };
                    let (tx, ty) = w
                        .worldmap
                        .settlement_anchor(bp.origin_region_id)
                        .map(|s| (s.x as f32, s.y as f32))
                        .unwrap_or((
                            (w.worldmap.width as f32) * 0.5,
                            (w.worldmap.height as f32) * 0.5,
                        ));
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "tech",
                            id: id_str,
                            title: bp.name.clone(),
                            subtitle: format!(
                                "{} · {}W · {} · {}",
                                bp.domain.label(),
                                bp.power_watts,
                                bp.minted_skill_name,
                                origin_region_name
                            ),
                            x: tx,
                            y: ty,
                            zoom: 1.65,
                            region_id: Some(bp.origin_region_id),
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("levy") {
            for levy in w.levies.iter().filter(|l| levy_is_active(l)) {
                let name_l = levy.name.to_ascii_lowercase();
                let actor_l = resolve_actor_name(w, levy.actor_id).to_ascii_lowercase();
                let home_l = resolve_region_name(w, levy.home_region_id).to_ascii_lowercase();
                let target_l = resolve_region_name(w, levy.target_region_id).to_ascii_lowercase();
                let status_l = levy.status.label().to_ascii_lowercase();
                let status_code_l = levy.status.code().to_ascii_lowercase();
                let gear_l = levy.gear_label.to_ascii_lowercase();
                let gear_code_l = levy.gear_tier.code().to_ascii_lowercase();
                let id_str = format!("levy:{}", levy.id);
                if name_l.contains(&q_lower)
                    || actor_l.contains(&q_lower)
                    || home_l.contains(&q_lower)
                    || target_l.contains(&q_lower)
                    || status_l.contains(&q_lower)
                    || status_code_l.contains(&q_lower)
                    || gear_l.contains(&q_lower)
                    || gear_code_l.contains(&q_lower)
                    || id_str.contains(&q_lower)
                {
                    let prio = if name_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower)
                        || actor_l.contains(&q_lower)
                        || home_l.contains(&q_lower)
                    {
                        1
                    } else {
                        2
                    };
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "levy",
                            id: id_str,
                            title: levy.name.clone(),
                            subtitle: format!(
                                "{} · {} citizens · {} · {}% supply",
                                levy.status.label(),
                                levy.member_person_ids.len(),
                                levy.gear_label,
                                levy.supply_rations
                            ),
                            x: levy.x,
                            y: levy.y,
                            zoom: 1.65,
                            region_id: Some(levy.home_region_id),
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("workplace") {
            for wp in &w.workplaces {
                let primary_skill_name = w
                    .skill_registry
                    .get(wp.primary_skill_id)
                    .map(|s| s.name.as_str())
                    .unwrap_or("");
                let name_l = wp.name.to_ascii_lowercase();
                let kind_l = wp.kind.label().to_ascii_lowercase();
                let out_l = wp.output_item.to_ascii_lowercase();
                let skill_l = primary_skill_name.to_ascii_lowercase();
                let id_str = format!("wp:{}", wp.id);
                if name_l.contains(&q_lower)
                    || kind_l.contains(&q_lower)
                    || out_l.contains(&q_lower)
                    || (!skill_l.is_empty() && skill_l.contains(&q_lower))
                    || id_str.contains(&q_lower)
                {
                    let prio = if name_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower)
                        || kind_l.starts_with(&q_lower)
                        || out_l.starts_with(&q_lower)
                    {
                        1
                    } else {
                        2
                    };
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "workplace",
                            id: id_str,
                            title: wp.name.clone(),
                            subtitle: format!(
                                "{} · {}/{} workers · {} ({}) · wage {}",
                                wp.kind.label(),
                                wp.worker_ids.len(),
                                wp.max_workers,
                                wp.output_item,
                                wp.output_stock,
                                wp.wage_offer
                            ),
                            x: wp.x as f32,
                            y: wp.y as f32,
                            zoom: 1.65,
                            region_id: Some(wp.region_id),
                            person_id: None,
                            workplace_id: Some(wp.id),
                        },
                    ));
                }
            }
        }

        if allow_cat("skill") {
            for s in &w.skill_registry.skills {
                let name_l = s.name.to_ascii_lowercase();
                let code_l = s.code.to_ascii_lowercase();
                let noun_l = s.title_noun.to_ascii_lowercase();
                if name_l.contains(&q_lower)
                    || code_l.contains(&q_lower)
                    || noun_l.contains(&q_lower)
                {
                    let prio = if name_l.starts_with(&q_lower) || code_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower) || code_l.contains(&q_lower) {
                        1
                    } else {
                        2
                    };
                    let best_wp = w
                        .workplaces
                        .iter()
                        .filter(|wp| wp.primary_skill_id == s.id)
                        .max_by(|a, b| {
                            a.total_produced
                                .cmp(&b.total_produced)
                                .then_with(|| a.output_stock.cmp(&b.output_stock))
                                .then_with(|| a.worker_ids.len().cmp(&b.worker_ids.len()))
                                .then_with(|| b.id.cmp(&a.id))
                        });
                    let (tx, ty, zoom, reg_id, wp_id) = if let Some(wp) = best_wp {
                        (wp.x as f32, wp.y as f32, 1.65, Some(wp.region_id), Some(wp.id))
                    } else if let Some(st) = w.worldmap.settlements.first() {
                        (st.x as f32, st.y as f32, 1.05, Some(st.region_id), None)
                    } else {
                        (
                            (w.worldmap.width as f32) * 0.5,
                            (w.worldmap.height as f32) * 0.5,
                            1.0,
                            None,
                            None,
                        )
                    };
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "skill",
                            id: format!("skill:{}", s.id),
                            title: s.name.clone(),
                            subtitle: format!(
                                "{} practitioners · {}",
                                s.practitioners,
                                protocol::skills::aptitude_name(s.primary_aptitude)
                            ),
                            x: tx,
                            y: ty,
                            zoom,
                            region_id: reg_id,
                            person_id: None,
                            workplace_id: wp_id,
                        },
                    ));
                }
            }
        }

        if allow_cat("faction") {
            let fallback_x = (w.worldmap.width as f32) * 0.5;
            let fallback_y = (w.worldmap.height as f32) * 0.5;
            for a in w.graph.actors.values() {
                let name_l = a.name.to_ascii_lowercase();
                let kind_l = format!("{:?}", a.actor_kind).to_ascii_lowercase();
                if name_l.contains(&q_lower)
                    || kind_l.contains(&q_lower)
                    || a.id.to_string().to_ascii_lowercase().contains(&q_lower)
                {
                    let cap_rid = w.graph.actor_capital_region(a.id);
                    let anchor = cap_rid
                        .and_then(|rid| w.worldmap.settlement_anchor(rid))
                        .or_else(|| {
                            w.worldmap
                                .settlements
                                .iter()
                                .find(|s| s.controller_actor == Some(a.id))
                        });
                    let (ax, ay, reg_id, cap_label) = match anchor {
                        Some(anc) => (
                            anc.x as f32,
                            anc.y as f32,
                            Some(anc.region_id),
                            format!(" · capital {}", anc.name),
                        ),
                        None => (fallback_x, fallback_y, cap_rid, String::new()),
                    };
                    let prio = if name_l.starts_with(&q_lower) { 0 } else { 1 };
                    let region_cnt = w.graph.actor_regions(a.id).len();
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "faction",
                            id: a.id.to_string(),
                            title: a.name.clone(),
                            subtitle: format!(
                                "{:?} · {} regions{}",
                                a.actor_kind, region_cnt, cap_label
                            ),
                            x: ax,
                            y: ay,
                            zoom: 0.65,
                            region_id: reg_id,
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("seam") {
            for seam in &w.worldmap.seams {
                let name_l = seam.name.to_ascii_lowercase();
                let kind_l = seam.kind_name().to_ascii_lowercase();
                if name_l.contains(&q_lower) || kind_l.contains(&q_lower) {
                    let prio = if name_l.starts_with(&q_lower) || kind_l.starts_with(&q_lower) {
                        1
                    } else {
                        2
                    };
                    let near = seam
                        .nearest_region
                        .map(|rid| format!(" · near {}", resolve_region_name(w, rid)))
                        .unwrap_or_default();
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "seam",
                            id: format!("seam:{}", seam.id),
                            title: seam.name.clone(),
                            subtitle: format!(
                                "{} · {} tiles · richness {}{}",
                                seam.kind_name(),
                                seam.tiles,
                                seam.richness_total,
                                near
                            ),
                            x: seam.x as f32,
                            y: seam.y as f32,
                            zoom: 1.25,
                            region_id: seam.nearest_region,
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("herd") {
            for h in &w.worldmap.herds {
                let sp_l = h.species_name().to_ascii_lowercase();
                let owner_name = h.domesticated_by.map(|aid| resolve_actor_name(w, aid));
                let owner_l = owner_name
                    .as_deref()
                    .map(|n| n.to_ascii_lowercase())
                    .unwrap_or_default();
                if sp_l.contains(&q_lower) || (!owner_l.is_empty() && owner_l.contains(&q_lower)) {
                    let prio = if sp_l.starts_with(&q_lower) { 1 } else { 2 };
                    let subtitle = match &owner_name {
                        Some(owner) => format!("{} head · {}", h.count, owner),
                        None => format!("{} head · wild herd", h.count),
                    };
                    ranked.push((
                        prio,
                        FinderItem {
                            category: "herd",
                            id: format!("herd:{}", h.id),
                            title: format!("{} Herd #{}", h.species_name(), h.id),
                            subtitle,
                            x: h.x,
                            y: h.y,
                            zoom: 1.35,
                            region_id: None,
                            person_id: None,
                            workplace_id: None,
                        },
                    ));
                }
            }
        }

        if allow_cat("citizen") {
            let mut citizen_hits: Vec<(u8, &Person)> = Vec::new();
            for p in w.people.iter().filter(|p| p.alive) {
                let name_l = p.name.to_ascii_lowercase();
                let role_l = p.role.as_str().to_ascii_lowercase();
                let state_l = p.fsm_state.as_str().to_ascii_lowercase();
                let title_l = p.emergent_title.to_ascii_lowercase();
                let activity_l = p.activity_label.to_ascii_lowercase();
                if name_l.contains(&q_lower)
                    || role_l.contains(&q_lower)
                    || state_l.contains(&q_lower)
                    || (!title_l.is_empty() && title_l.contains(&q_lower))
                    || (!activity_l.is_empty() && activity_l.contains(&q_lower))
                {
                    let prio = if name_l.starts_with(&q_lower) {
                        0
                    } else if name_l.contains(&q_lower) || title_l.starts_with(&q_lower) {
                        2
                    } else {
                        3
                    };
                    citizen_hits.push((prio, p));
                }
            }
            citizen_hits.sort_by(|a, b| {
                a.0.cmp(&b.0)
                    .then_with(|| {
                        governor_pids
                            .contains(&b.1.id)
                            .cmp(&governor_pids.contains(&a.1.id))
                    })
                    .then_with(|| b.1.skill.cmp(&a.1.skill))
                    .then_with(|| a.1.id.cmp(&b.1.id))
            });
            for (prio, p) in citizen_hits.into_iter().take(limit) {
                let (wx, wy) = person_live_world_pos(w, p);
                let gov_tag = if governor_pids.contains(&p.id) {
                    "Governor · "
                } else {
                    ""
                };
                let title_part = if !p.emergent_title.is_empty() {
                    p.emergent_title.as_str()
                } else {
                    p.role.as_str()
                };
                let activity_part = if !p.activity_label.is_empty() {
                    p.activity_label.as_str()
                } else {
                    p.fsm_state.as_str()
                };
                ranked.push((
                    prio,
                    FinderItem {
                        category: "citizen",
                        id: format!("person:{}", p.id),
                        title: p.name.clone(),
                        subtitle: format!(
                            "{}{} · {} · {}",
                            gov_tag,
                            title_part,
                            activity_part,
                            resolve_region_name(w, p.region_id)
                        ),
                        x: wx,
                        y: wy,
                        zoom: 1.85,
                        region_id: Some(p.region_id),
                        person_id: Some(p.id),
                        workplace_id: None,
                    },
                ));
            }
        }

        ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.title.cmp(&b.1.title)));
        results = ranked
            .into_iter()
            .take(limit)
            .map(|(_, item)| item)
            .collect();
    }

    Ok(Json(serde_json::json!({
        "tick": w.tick,
        "query": raw_q,
        "category": cat_filter,
        "total": results.len(),
        "results": results,
    })))
}

pub async fn post_gm_clock(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GmClockRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    match req.action.as_str() {
        "pause" => {
            rt.paused = true;
            rt.pause_reason = Some("manual".into());
            rt.ignore_agent_health_pause = false;
        }
        "resume" => {
            rt.paused = false;
            rt.pause_reason = None;
            rt.ignore_agent_health_pause = true;
        }
        "set_tick_ms" => {
            if let Some(ms) = req.tick_ms {
                rt.tick_ms = ms.max(50);
            }
        }
        "step" => {
            let steps = req.steps.unwrap_or(1).clamp(1, 500);
            for _ in 0..steps {
                rt.step_one_tick_locked();
            }
        }
        other => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(ApiErrorBody {
                    code: "bad_action".into(),
                    message: format!("unknown clock action '{other}'"),
                }),
            ));
        }
    }
    let _ = rt.store.record_gm_action(
        rt.engine.world.tick,
        &format!("clock:{}", req.action),
        &serde_json::to_value(&req).unwrap_or_default(),
    );
    Ok(Json(serde_json::json!({
        "tick": rt.engine.world.tick,
        "paused": rt.paused,
        "pause_reason": rt.pause_reason,
        "tick_ms": rt.tick_ms,
    })))
}

pub async fn post_gm_inject(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<GmInjectRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let tick = rt.engine.world.tick;
    let note = match req.kind.as_str() {
        "forged_courier" => {
            let Some(from_a) = req.from_actor else {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(ApiErrorBody {
                        code: "missing_param".into(),
                        message: "forged_courier requires from_actor and to_actor".into(),
                    }),
                ));
            };
            let Some(to_a) = req.to_actor else {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(ApiErrorBody {
                        code: "missing_param".into(),
                        message: "forged_courier requires to_actor".into(),
                    }),
                ));
            };
            let to_r = rt
                .engine
                .world
                .graph
                .actor_capital_region(to_a)
                .or_else(|| rt.engine.world.graph.regions.keys().next().copied())
                .unwrap();
            let cid = rt.engine.world.graph.alloc_id();
            let pid = rt.engine.world.graph.alloc_id();
            rt.engine.world.graph.couriers.insert(
                cid,
                Courier {
                    id: cid,
                    location: EntityLocation::InRegion { region_id: to_r },
                    path: Vec::new(),
                    stealth: 0.90,
                    payload: CourierPayload {
                        payload_id: pid,
                        true_sender: EntityId(0),
                        claimed_sender: from_a,
                        intended_recipient: to_a,
                        subject: "Urgent Sealed Dispatch".into(),
                        body: req.text.clone().unwrap_or_else(|| "Rumor spreads from the border.".into()),
                        attached_treatise: None,
                        tampered: true,
                        original_body: Some("[GM forged courier]".into()),
                        seal_integrity: SealState::Suspicious,
                        dispatched_tick: tick,
                    },
                    active: true,
                    is_bureaucratic: false,
                    bureau_region_id: None,
                },
            );
            format!("injected forged courier {cid} claiming sender {from_a} -> {to_a}")
        }
        "glass_storm" => {
            let rid = req
                .region_id
                .or_else(|| rt.engine.world.graph.regions.keys().next().copied())
                .unwrap();
            rt.engine.world.truth.add_symptom(rid, "sym:glass_storm");
            let rname = resolve_region_name(&rt.engine.world, rid);
            rt.engine.bus.emit(
                tick,
                "gm",
                EventKind::StormFormed,
                rid,
                vec![],
                serde_json::json!({ "duration": 6, "gm": true }),
                ChronicleTier::Notable,
            );
            rt.engine.bus.emit(
                tick,
                "gm",
                EventKind::GmInjection,
                rid,
                vec![],
                serde_json::json!({ "kind": "glass_storm", "text": req.text }),
                ChronicleTier::Historic,
            );
            format!("dropped glass storm over {rname} ({rid})")
        }
        "succession_crisis" | "unrest_spike" => {
            let rid = req
                .region_id
                .or_else(|| rt.engine.world.graph.regions.keys().next().copied())
                .unwrap();
            for est in rt.engine.world.graph.estates.values_mut() {
                if est.region_id == rid {
                    est.unrest = (est.unrest + 0.35).min(0.98);
                    est.loyalty = (est.loyalty - 0.25).max(0.05);
                }
            }
            let cur_unr = rt
                .engine
                .world
                .truth
                .get_measured(rid, "unrest")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.20);
            let next_unr = (cur_unr + 0.35).min(0.98);
            rt.engine
                .world
                .truth
                .set_measured(rid, "unrest", FieldValue::Float(next_unr));
            if next_unr >= 0.50 {
                rt.engine.world.truth.add_symptom(rid, "sym:banner_restless");
            }
            let rname = resolve_region_name(&rt.engine.world, rid);
            rt.engine.bus.emit(
                tick,
                "gm",
                EventKind::UnrestSpike,
                rid,
                vec![],
                serde_json::json!({ "unrest": next_unr, "gm": true }),
                ChronicleTier::Notable,
            );
            format!("spiked unrest ({next_unr:.2}) & disloyalty in {rname} ({rid})")
        }
        "forged_rumor" => {
            let rid = req
                .region_id
                .or_else(|| rt.engine.world.graph.regions.keys().next().copied())
                .unwrap();
            let rname = resolve_region_name(&rt.engine.world, rid);
            let rumor_text = req
                .text
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| {
                    format!("Forged rumor circulating in {rname}: granary seals were broken in the night.")
                });
            if let Some(ctrl_id) = rt
                .engine
                .world
                .graph
                .region_controller
                .get(&rid)
                .copied()
                .flatten()
            {
                let claimed = rt
                    .engine
                    .world
                    .graph
                    .actors
                    .keys()
                    .copied()
                    .find(|&aid| aid != ctrl_id)
                    .unwrap_or(EntityId(0));
                let cid = rt.engine.world.graph.alloc_id();
                let pid = rt.engine.world.graph.alloc_id();
                rt.engine.world.graph.couriers.insert(
                    cid,
                    Courier {
                        id: cid,
                        location: EntityLocation::InRegion { region_id: rid },
                        path: Vec::new(),
                        stealth: 0.90,
                        payload: CourierPayload {
                            payload_id: pid,
                            true_sender: EntityId(0),
                            claimed_sender: claimed,
                            intended_recipient: ctrl_id,
                            subject: format!("Urgent Rumor from {rname}"),
                            body: rumor_text.clone(),
                            attached_treatise: None,
                            tampered: true,
                            original_body: Some("[GM forged rumor]".into()),
                            seal_integrity: SealState::Suspicious,
                            dispatched_tick: tick,
                        },
                        active: true,
                        is_bureaucratic: false,
                        bureau_region_id: None,
                    },
                );
            }
            rt.engine.bus.emit(
                tick,
                "gm",
                EventKind::GmInjection,
                rid,
                vec![],
                serde_json::json!({ "kind": "forged_rumor", "text": rumor_text }),
                ChronicleTier::Historic,
            );
            format!("planted forged rumor in {rname} ({rid})")
        }
        other => {
            let rid = req
                .region_id
                .or_else(|| rt.engine.world.graph.regions.keys().next().copied())
                .unwrap();
            rt.engine.bus.emit(
                tick,
                "gm",
                EventKind::GmInjection,
                rid,
                vec![],
                serde_json::json!({ "kind": other, "text": req.text }),
                ChronicleTier::Historic,
            );
            format!("recorded GM event '{other}' at {rid}")
        }
    };

    let _ = rt.store.record_gm_action(
        tick,
        &format!("inject:{}", req.kind),
        &serde_json::to_value(&req).unwrap_or_default(),
    );
    Ok(Json(serde_json::json!({ "ok": true, "tick": tick, "note": note })))
}

#[derive(Deserialize)]
pub struct WsAuthQuery {
    pub token: Option<String>,
}

pub async fn ws_spectator_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WsAuthQuery>,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiErrorBody>)> {
    let _mode = auth_spectator_or_gm(&state, &headers, q.token.as_deref()).await?;
    let rx = {
        let rt = state.inner.read().await;
        rt.spectator_tx.subscribe()
    };
    Ok(ws.on_upgrade(move |socket| handle_spectator_ws(socket, rx)))
}

async fn handle_spectator_ws(
    mut socket: WebSocket,
    mut rx: tokio::sync::broadcast::Receiver<String>,
) {
    while let Ok(msg) = rx.recv().await {
        if socket.send(Message::Text(msg.into())).await.is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_router;

    #[tokio::test]
    async fn chronicle_export_returns_bundle_under_public_spectator_mode() {
        let (state, _bundle) =
            AppState::bootstrap("chronicle_export_unit", 42, None, 1000, true).unwrap();
        state.set_public_spectator(true).await;

        {
            let mut rt = state.inner.write().await;
            let first_rid = rt.engine.world.graph.regions.keys().next().copied();
            rt.store
                .record_chronicle_dispatch(&ChronicleDispatchRequest {
                    from_tick: 0,
                    to_tick: 15,
                    model: "test-model".into(),
                    headline: "Salt Reeds Rise Along the Canals".into(),
                    body: "Healers and reed-cutters steadied the valley.".into(),
                    bullets: vec!["Reeds filtered the northern sluice.".into()],
                    spotlight_region: first_rid,
                    tags: vec!["ecology".into(), "civic".into()],
                })
                .unwrap();
            rt.step_one_tick_locked();
        }

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let handle = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            // 1. Chronicle export bundle returns 200 under public spectator mode with all expected keys
            let mut resp = client
                .get(&format!("{base}/v1/spectator/chronicle-export"))
                .call()
                .unwrap();
            assert_eq!(resp.status().as_u16(), 200);
            let export: serde_json::Value = resp.body_mut().read_json().unwrap();
            for key in [
                "generated_tick",
                "era",
                "year",
                "season",
                "seed",
                "regions_count",
                "total_people",
                "living_summary",
                "actors",
                "dispatches",
                "notable_citizens",
                "pathogen_lineage",
                "world_scars",
                "sects",
                "top_letters",
                "notable_events",
            ] {
                assert!(
                    export.get(key).is_some(),
                    "missing key '{key}' in /v1/spectator/chronicle-export"
                );
            }
            assert_eq!(export["generated_tick"].as_u64(), Some(1));
            assert_eq!(export["seed"].as_u64(), Some(42));
            let dispatches = export["dispatches"].as_array().unwrap();
            assert_eq!(dispatches.len(), 1);
            assert_eq!(
                dispatches[0]["headline"].as_str(),
                Some("Salt Reeds Rise Along the Canals")
            );
            assert!(dispatches[0].get("summary").is_some());
            assert!(dispatches[0].get("created_at_unix").is_some());
            assert!(!export["actors"].as_array().unwrap().is_empty());

            // 2. World snapshot exposes person_id on governors/officials and rich pathogen_strains
            let mut wresp = client
                .get(&format!("{base}/v1/spectator/world"))
                .call()
                .unwrap();
            assert_eq!(wresp.status().as_u16(), 200);
            let world: serde_json::Value = wresp.body_mut().read_json().unwrap();
            let regions = world["regions"].as_array().unwrap();
            assert!(!regions.is_empty());
            if let Some(gov) = regions.iter().find_map(|r| r.get("governor").filter(|v| v.is_object())) {
                assert!(
                    gov.as_object().unwrap().contains_key("person_id"),
                    "governor object should expose person_id"
                );
            }
            if let Some(strain) = world["pathogen_strains"]
                .as_array()
                .and_then(|arr| arr.first())
            {
                for skey in [
                    "id",
                    "name",
                    "parent_strain",
                    "transmission",
                    "severity",
                    "waterborne",
                    "airborne",
                    "origin_tick",
                    "origin_region",
                    "origin_region_name",
                    "active_cases",
                    "total_cases",
                ] {
                    assert!(
                        strain.as_object().unwrap().contains_key(skey),
                        "pathogen_strains entry missing key '{skey}'"
                    );
                }
            }
        });

        handle.await.unwrap();
        server_task.abort();
    }

    #[tokio::test]
    async fn worldmap_and_finder_endpoints_work_under_public_spectator_mode() {
        let (state, bundle) =
            AppState::bootstrap("worldmap_finder_unit", 42, None, 1000, true).unwrap();
        state.set_public_spectator(true).await;
        {
            let aid = bundle.actors.values().next().unwrap().actor_id;
            let mut rt = state.inner.write().await;
            let rid = rt.engine.world.graph.actor_regions(aid)[0];
            {
                let inv = rt.engine.world.region_inventories.entry(rid).or_default();
                inv.add(CommodityKind::CopperOre, 40);
                inv.add(CommodityKind::CopperWire, 20);
                inv.add(CommodityKind::Timber, 40);
                inv.add(CommodityKind::IronIngot, 20);
                inv.add(CommodityKind::Coal, 20);
            }
            for code in ["metal_smelting", "kiln_firing", "wood_carpentry"] {
                if let Some(sk) = rt.engine.world.skill_registry.find_by_code(code).map(|s| s.id) {
                    if let Some(p) = rt
                        .engine
                        .world
                        .people
                        .iter_mut()
                        .find(|p| p.alive && p.region_id == rid)
                    {
                        p.set_skill_level(sk, 70);
                    }
                }
            }
            let mut params = std::collections::BTreeMap::new();
            params.insert("region".to_string(), FieldValue::Entity(rid));
            params.insert("preset".to_string(), FieldValue::Text("hydro_dynamo".into()));
            rt.engine.submit_order(aid, "prototype", params);
            let mut levy_params = std::collections::BTreeMap::new();
            levy_params.insert("region".to_string(), FieldValue::Entity(rid));
            levy_params.insert("count".to_string(), FieldValue::Int(4));
            if let Some(&target_rid) = rt.engine.world.graph.regions.keys().find(|&&r| r != rid) {
                levy_params.insert("target".to_string(), FieldValue::Entity(target_rid));
            }
            rt.engine.submit_order(aid, "raise_levy", levy_params);
            rt.engine.step_n(1);
        }

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let handle = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            // 1. /v1/spectator/worldmap/overview
            let mut ov_resp = client
                .get(&format!("{base}/v1/spectator/worldmap/overview"))
                .call()
                .unwrap();
            assert_eq!(ov_resp.status().as_u16(), 200);
            let ov: serde_json::Value = ov_resp.body_mut().read_json().unwrap();
            for key in [
                "tick",
                "season",
                "width",
                "height",
                "chunk_size",
                "chunks_x",
                "chunks_y",
                "grid_w",
                "grid_h",
                "step",
                "biome",
                "elevation",
                "water",
                "structure",
                "deposit_kind",
                "owner_actor",
                "settlements",
                "seams",
                "herds",
                "corridors",
                "tech_count",
                "power_links",
                "cart_regions",
                "levies",
                "supply_trains",
                "skirmishes",
                "scouts",
                "first_contacts",
                "trade_convoys",
                "stats",
            ] {
                assert!(
                    ov.get(key).is_some(),
                    "missing key '{key}' in /v1/spectator/worldmap/overview"
                );
            }
            let settlements = ov["settlements"].as_array().unwrap();
            assert!(!settlements.is_empty(), "expected settlements in overview");
            assert!(settlements[0].get("pop_total").is_some());
            assert!(settlements[0].get("biome_name").is_some());
            assert!(ov["stats"]["total_tiles"].as_u64().unwrap_or(0) > 0);

            // 2. /v1/spectator/worldmap/chunks?cx0=0&cy0=0&cx1=2&cy1=2
            let mut ch_resp = client
                .get(&format!(
                    "{base}/v1/spectator/worldmap/chunks?cx0=0&cy0=0&cx1=2&cy1=2"
                ))
                .call()
                .unwrap();
            assert_eq!(ch_resp.status().as_u16(), 200);
            let ch: serde_json::Value = ch_resp.body_mut().read_json().unwrap();
            for key in [
                "tick",
                "season",
                "chunk_size",
                "cx0",
                "cy0",
                "cx1",
                "cy1",
                "chunks",
                "people",
                "herds",
                "workplaces",
                "power_links",
                "cart_regions",
                "levies",
                "supply_trains",
                "skirmishes",
                "scouts",
                "first_contacts",
                "trade_convoys",
            ] {
                assert!(
                    ch.get(key).is_some(),
                    "missing key '{key}' in /v1/spectator/worldmap/chunks"
                );
            }
            let chunks_arr = ch["chunks"].as_array().unwrap();
            assert_eq!(chunks_arr.len(), 9, "expected 3x3=9 chunks for 0..=2 x 0..=2");
            assert!(chunks_arr[0].get("elevation").is_some());
            assert!(chunks_arr[0].get("owner_actor").is_some());
            if let Some(first_person) = ch["people"].as_array().and_then(|arr| arr.first()) {
                for pkey in [
                    "home_wx",
                    "home_wy",
                    "workplace_id",
                    "emergent_title",
                    "activity_label",
                    "carrying",
                ] {
                    assert!(
                        first_person.as_object().unwrap().contains_key(pkey),
                        "chunk person missing key '{pkey}'"
                    );
                }
            }

            // Verify 36-chunk area clamp when requesting a huge window
            let mut big_resp = client
                .get(&format!(
                    "{base}/v1/spectator/worldmap/chunks?cx0=0&cy0=0&cx1=15&cy1=15"
                ))
                .call()
                .unwrap();
            assert_eq!(big_resp.status().as_u16(), 200);
            let big: serde_json::Value = big_resp.body_mut().read_json().unwrap();
            assert!(
                big["chunks"].as_array().unwrap().len() <= 36,
                "chunks endpoint must clamp viewport to <= 36 chunks"
            );

            // 3. /v1/spectator/town exposes skills, aptitudes, workplaces, and skill_registry_count
            let first_rid = settlements[0]["region_id"].as_u64().unwrap();
            let mut town_resp = client
                .get(&format!("{base}/v1/spectator/town?region=e{first_rid}"))
                .call()
                .unwrap();
            assert_eq!(town_resp.status().as_u16(), 200);
            let town: serde_json::Value = town_resp.body_mut().read_json().unwrap();
            assert!(
                town["skill_registry_count"].as_u64().unwrap_or(0) > 0,
                "expected seeded skills in /v1/spectator/town"
            );
            let town_wps = town["workplaces"].as_array().unwrap();
            assert!(
                !town_wps.is_empty(),
                "expected seeded workplaces in /v1/spectator/town"
            );
            if let Some(tp) = town["people"].as_array().and_then(|arr| arr.first()) {
                for pkey in [
                    "aptitudes",
                    "emergent_title",
                    "activity_label",
                    "workplace_id",
                    "workplace_name",
                    "home_wx",
                    "home_wy",
                    "world_x",
                    "world_y",
                    "skills",
                ] {
                    assert!(
                        tp.as_object().unwrap().contains_key(pkey),
                        "town person missing key '{pkey}'"
                    );
                }
                for akey in ["strength", "dexterity", "wit", "attunement", "presence"] {
                    assert!(
                        tp["aptitudes"].as_object().unwrap().contains_key(akey),
                        "town person aptitudes missing key '{akey}'"
                    );
                }
            }

            // 4. /v1/spectator/workplace?id=... and ?x=...&y=...
            let wp_id = town_wps[0]["id"].as_u64().unwrap();
            let wp_x = town_wps[0]["x"].as_u64().unwrap();
            let wp_y = town_wps[0]["y"].as_u64().unwrap();
            let mut wp_resp = client
                .get(&format!("{base}/v1/spectator/workplace?id={wp_id}"))
                .call()
                .unwrap();
            assert_eq!(wp_resp.status().as_u16(), 200);
            let wp_json: serde_json::Value = wp_resp.body_mut().read_json().unwrap();
            for wkey in [
                "id",
                "name",
                "kind",
                "kind_label",
                "region_id",
                "region_name",
                "x",
                "y",
                "owner_actor",
                "owner_name",
                "primary_skill_id",
                "primary_skill_code",
                "primary_skill_name",
                "primary_aptitude",
                "max_workers",
                "worker_count",
                "wage_offer",
                "avg_skill",
                "input_item",
                "input_stock",
                "output_item",
                "output_stock",
                "output_per_shift",
                "total_produced",
                "active_tech_name",
                "recent_log",
                "workers",
            ] {
                assert!(
                    wp_json.as_object().unwrap().contains_key(wkey),
                    "workplace detail missing key '{wkey}'"
                );
            }
            let mut wp_xy_resp = client
                .get(&format!("{base}/v1/spectator/workplace?x={wp_x}&y={wp_y}"))
                .call()
                .unwrap();
            assert_eq!(wp_xy_resp.status().as_u16(), 200);
            let wp_xy_json: serde_json::Value = wp_xy_resp.body_mut().read_json().unwrap();
            assert_eq!(wp_xy_json["id"].as_u64(), Some(wp_id));

            // 5. /v1/spectator/finder?q= (curated highlights) and filtered queries incl. workplace & skill
            let mut f_resp = client
                .get(&format!("{base}/v1/spectator/finder?q="))
                .call()
                .unwrap();
            assert_eq!(f_resp.status().as_u16(), 200);
            let finder: serde_json::Value = f_resp.body_mut().read_json().unwrap();
            let results = finder["results"].as_array().unwrap();
            assert!(!results.is_empty(), "expected curated highlights for empty q=");
            for key in [
                "category",
                "id",
                "title",
                "subtitle",
                "x",
                "y",
                "zoom",
                "region_id",
                "person_id",
                "workplace_id",
            ] {
                assert!(
                    results[0].as_object().unwrap().contains_key(key),
                    "finder item missing key '{key}'"
                );
            }
            assert!(
                results.iter().any(|r| r["category"] == "settlement"),
                "expected at least one settlement highlight"
            );

            // Workplace & skill categories in /v1/spectator/finder
            let mut wp_find_resp = client
                .get(&format!("{base}/v1/spectator/finder?q=&category=workplace"))
                .call()
                .unwrap();
            assert_eq!(wp_find_resp.status().as_u16(), 200);
            let wp_find: serde_json::Value = wp_find_resp.body_mut().read_json().unwrap();
            let wp_hits = wp_find["results"].as_array().unwrap();
            assert!(
                !wp_hits.is_empty() && wp_hits[0]["category"] == "workplace",
                "expected workplace hits in /v1/spectator/finder"
            );
            assert!(wp_hits[0]["workplace_id"].as_u64().is_some());

            let wp_name_tok: String = wp_json["name"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if !wp_name_tok.is_empty() {
                let mut wp_q_resp = client
                    .get(&format!(
                        "{base}/v1/spectator/finder?q={wp_name_tok}&category=workplace&limit=50"
                    ))
                    .call()
                    .unwrap();
                assert_eq!(wp_q_resp.status().as_u16(), 200);
                let wp_q: serde_json::Value = wp_q_resp.body_mut().read_json().unwrap();
                assert!(
                    wp_q["results"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|r| r["workplace_id"].as_u64() == Some(wp_id)),
                    "expected workplace id {wp_id} when searching '{wp_name_tok}'"
                );
            }

            let mut sk_find_resp = client
                .get(&format!("{base}/v1/spectator/finder?q=&category=skill"))
                .call()
                .unwrap();
            assert_eq!(sk_find_resp.status().as_u16(), 200);
            let sk_find: serde_json::Value = sk_find_resp.body_mut().read_json().unwrap();
            let sk_hits = sk_find["results"].as_array().unwrap();
            assert!(
                !sk_hits.is_empty() && sk_hits[0]["category"] == "skill",
                "expected skill hits in /v1/spectator/finder"
            );
            let sk_tok: String = sk_hits[0]["title"]
                .as_str()
                .unwrap_or("")
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if !sk_tok.is_empty() {
                let mut sk_q_resp = client
                    .get(&format!(
                        "{base}/v1/spectator/finder?q={sk_tok}&category=skill"
                    ))
                    .call()
                    .unwrap();
                assert_eq!(sk_q_resp.status().as_u16(), 200);
                let sk_q: serde_json::Value = sk_q_resp.body_mut().read_json().unwrap();
                assert!(
                    !sk_q["results"].as_array().unwrap().is_empty(),
                    "expected skill hit when searching '{sk_tok}'"
                );
            }

            // Search for the first alphanumeric token of the first settlement's name
            let first_name = settlements[0]["name"].as_str().unwrap_or("");
            let token: String = first_name
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if !token.is_empty() {
                let mut q_resp = client
                    .get(&format!(
                        "{base}/v1/spectator/finder?q={token}&category=settlement"
                    ))
                    .call()
                    .unwrap();
                assert_eq!(q_resp.status().as_u16(), 200);
                let q_json: serde_json::Value = q_resp.body_mut().read_json().unwrap();
                let q_res = q_json["results"].as_array().unwrap();
                assert!(
                    q_res.iter().any(|r| r["title"].as_str() == Some(first_name)),
                    "expected settlement '{first_name}' when searching '{token}'"
                );
            }

            // 6. /v1/spectator/tech overview (blueprints, power_grids, materials)
            let mut tech_resp = client
                .get(&format!("{base}/v1/spectator/tech"))
                .call()
                .unwrap();
            assert_eq!(tech_resp.status().as_u16(), 200);
            let tech_json: serde_json::Value = tech_resp.body_mut().read_json().unwrap();
            for tkey in ["tick", "blueprints", "power_grids", "materials"] {
                assert!(
                    tech_json.get(tkey).is_some(),
                    "missing key '{tkey}' in /v1/spectator/tech"
                );
            }
            let mats = tech_json["materials"].as_array().unwrap();
            assert!(!mats.is_empty(), "expected non-empty materials table in /v1/spectator/tech");
            for mkey in [
                "code",
                "label",
                "density",
                "hardness",
                "tensile",
                "melt_temp",
                "pressure_seal",
                "conductivity",
                "energy_density",
                "workability",
            ] {
                assert!(
                    mats[0].as_object().unwrap().contains_key(mkey),
                    "material row missing key '{mkey}'"
                );
            }
            let bps = tech_json["blueprints"].as_array().unwrap();
            if let Some(first_bp) = bps.first() {
                for bkey in [
                    "id",
                    "code",
                    "name",
                    "domain",
                    "domain_label",
                    "couplers",
                    "inventor_person_id",
                    "inventor_name",
                    "origin_region_id",
                    "origin_region_name",
                    "origin_x",
                    "origin_y",
                    "discovered_tick",
                    "minted_skill_id",
                    "minted_skill_name",
                    "power_watts",
                    "grid_watts",
                    "efficiency_pct",
                    "reliability_pct",
                    "rolling_factor_x10",
                    "adopted_workplaces",
                    "codex_archive_id",
                ] {
                    assert!(
                        first_bp.as_object().unwrap().contains_key(bkey),
                        "blueprint row missing key '{bkey}'"
                    );
                }
            }

            // 7. /v1/spectator/finder?category=tech
            let mut tf_resp = client
                .get(&format!("{base}/v1/spectator/finder?q=&category=tech"))
                .call()
                .unwrap();
            assert_eq!(tf_resp.status().as_u16(), 200);
            let tf_json: serde_json::Value = tf_resp.body_mut().read_json().unwrap();
            assert_eq!(tf_json["category"].as_str(), Some("tech"));
            let tf_hits = tf_json["results"].as_array().unwrap();
            for item in tf_hits {
                assert_eq!(item["category"].as_str(), Some("tech"));
                assert!(item["region_id"].as_u64().is_some());
            }
            if let Some(first_bp) = bps.first() {
                assert!(
                    !tf_hits.is_empty(),
                    "expected tech hits in /v1/spectator/finder?category=tech when blueprints exist"
                );
                let bp_tok: String = first_bp["name"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                if !bp_tok.is_empty() {
                    let mut tq_resp = client
                        .get(&format!(
                            "{base}/v1/spectator/finder?q={bp_tok}&category=tech"
                        ))
                        .call()
                        .unwrap();
                    assert_eq!(tq_resp.status().as_u16(), 200);
                    let tq_json: serde_json::Value = tq_resp.body_mut().read_json().unwrap();
                    assert!(
                        !tq_json["results"].as_array().unwrap().is_empty(),
                        "expected tech hit when searching '{bp_tok}'"
                    );
                }
            }

            // 8. /v1/spectator/conflict overview (ideologies, levies, supply_trains, skirmishes)
            let mut conf_resp = client
                .get(&format!("{base}/v1/spectator/conflict"))
                .call()
                .unwrap();
            assert_eq!(conf_resp.status().as_u16(), 200);
            let conf_json: serde_json::Value = conf_resp.body_mut().read_json().unwrap();
            for ckey in ["tick", "ideologies", "levies", "supply_trains", "skirmishes"] {
                assert!(
                    conf_json.get(ckey).is_some(),
                    "missing key '{ckey}' in /v1/spectator/conflict"
                );
            }
            let ideologies = conf_json["ideologies"].as_array().unwrap();
            if let Some(first_id) = ideologies.first() {
                for ikey in [
                    "region_id",
                    "region_name",
                    "actor_id",
                    "actor_name",
                    "x",
                    "y",
                    "commons_vs_guild",
                    "ecology_vs_industry",
                    "open_vs_secret",
                    "autonomy_vs_state",
                    "dominant_ethos",
                    "drift_summary",
                    "war_weariness",
                    "tension_score",
                ] {
                    assert!(
                        first_id.as_object().unwrap().contains_key(ikey),
                        "ideology row missing key '{ikey}'"
                    );
                }
            }
            let levies = conf_json["levies"].as_array().unwrap();
            if let Some(first_levy) = levies.first() {
                for lkey in [
                    "id",
                    "name",
                    "actor_id",
                    "actor_name",
                    "home_region_id",
                    "home_region_name",
                    "target_region_id",
                    "target_region_name",
                    "x",
                    "y",
                    "route_tiles",
                    "chokepoint_tile",
                    "member_count",
                    "members",
                    "gear_tier",
                    "gear_label",
                    "gear_units_crafted",
                    "supply_rations",
                    "morale",
                    "strength_score",
                    "status",
                    "status_label",
                    "created_tick",
                ] {
                    assert!(
                        first_levy.as_object().unwrap().contains_key(lkey),
                        "levy row missing key '{lkey}'"
                    );
                }
            }

            // 9. /v1/spectator/finder?category=levy
            let mut lf_resp = client
                .get(&format!("{base}/v1/spectator/finder?q=&category=levy"))
                .call()
                .unwrap();
            assert_eq!(lf_resp.status().as_u16(), 200);
            let lf_json: serde_json::Value = lf_resp.body_mut().read_json().unwrap();
            assert_eq!(lf_json["category"].as_str(), Some("levy"));
            let lf_hits = lf_json["results"].as_array().unwrap();
            for item in lf_hits {
                assert_eq!(item["category"].as_str(), Some("levy"));
                assert!(item["region_id"].as_u64().is_some());
            }
            if let Some(first_levy) = levies.first() {
                assert!(
                    !lf_hits.is_empty(),
                    "expected levy hits in /v1/spectator/finder?category=levy when levies exist"
                );
                let levy_tok: String = first_levy["name"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect();
                if !levy_tok.is_empty() {
                    let mut lq_resp = client
                        .get(&format!(
                            "{base}/v1/spectator/finder?q={levy_tok}&category=levy"
                        ))
                        .call()
                        .unwrap();
                    assert_eq!(lq_resp.status().as_u16(), 200);
                    let lq_json: serde_json::Value = lq_resp.body_mut().read_json().unwrap();
                    assert!(
                        !lq_json["results"].as_array().unwrap().is_empty(),
                        "expected levy hit when searching '{levy_tok}'"
                    );
                }
            }

            // 10. /v1/spectator/siltlang-library endpoint
            let mut sl_resp = client
                .get(&format!("{base}/v1/spectator/siltlang-library?scope=world"))
                .call()
                .unwrap();
            assert_eq!(sl_resp.status().as_u16(), 200);
            let sl_json: serde_json::Value = sl_resp.body_mut().read_json().unwrap();
            for skey in [
                "scope",
                "total_recorded",
                "total_worlds",
                "total_ok",
                "total_errors",
                "by_model",
                "top_errors",
                "top_verbs",
                "top_collections",
                "programs",
            ] {
                assert!(
                    sl_json.get(skey).is_some(),
                    "missing key '{skey}' in /v1/spectator/siltlang-library"
                );
            }

            // 11. /v1/spectator/economy endpoint
            let mut econ_resp = client
                .get(&format!("{base}/v1/spectator/economy"))
                .call()
                .unwrap();
            assert_eq!(econ_resp.status().as_u16(), 200);
            let econ_json: serde_json::Value = econ_resp.body_mut().read_json().unwrap();
            for ekey in [
                "tick",
                "conservation",
                "warehouses",
                "clearing_houses",
                "convoys",
                "futures",
                "minting_ledger",
                "trade_policies",
                "reserve_currency_actor",
                "reserve_currency_name",
                "bullion_settlements_total",
                "strikes_total",
                "brain_drain_total",
                "bilateral_credits",
                "household_economies",
            ] {
                assert!(
                    econ_json.get(ekey).is_some(),
                    "missing key '{ekey}' in /v1/spectator/economy"
                );
            }
            for ckey in [
                "extracted",
                "processed_in",
                "processed_out",
                "sunk_consumed",
                "minted_metal",
                "in_transit",
            ] {
                assert!(
                    econ_json["conservation"].get(ckey).is_some(),
                    "missing conservation key '{ckey}' in /v1/spectator/economy"
                );
            }
        });

        handle.await.unwrap();
        server_task.abort();
    }

    #[tokio::test]
    async fn causal_chain_walks_parent_dag_and_returns_edges() {
        let (state, _bundle) =
            AppState::bootstrap("causal_chain_unit", 42, None, 1000, true).unwrap();
        state.set_public_spectator(true).await;

        let (seq1, seq2, seq3, seq4) = {
            let mut rt = state.inner.write().await;
            let rid = *rt.engine.world.graph.regions.keys().next().unwrap();

            // 1. Root cause (no prior matching parents)
            let s1 = rt.engine.bus.emit(
                10,
                "epistemic.v1",
                EventKind::CourierIntercepted,
                rid,
                vec![],
                serde_json::json!({ "region": rid }),
                ChronicleTier::Minor,
            );
            // 2. Automatically inferred child of CourierIntercepted -> AuditDiscrepancyFound
            let s2 = rt.engine.bus.emit(
                15,
                "epistemic.v1",
                EventKind::AuditDiscrepancyFound,
                rid,
                vec![],
                serde_json::json!({ "region": rid, "field": "stocks.food" }),
                ChronicleTier::Notable,
            );
            // 3. Automatically inferred child of AuditDiscrepancyFound -> ArmyMutinied (2-hop chain)
            let s3 = rt.engine.bus.emit(
                20,
                "economy.v1",
                EventKind::ArmyMutinied,
                rid,
                vec![],
                serde_json::json!({ "region": rid }),
                ChronicleTier::Historic,
            );
            // 4. Direct forward effect using explicit `emit_with_causes`
            let s4 = rt.engine.bus.emit_with_causes(
                25,
                "politics.v1",
                EventKind::SovereignExiled,
                rid,
                vec![],
                serde_json::json!({ "region": rid }),
                ChronicleTier::Historic,
                vec![s3],
            );
            (s1, s2, s3, s4)
        };

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let handle = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            // 1. Explicit focus seq3: walks 2 hops back to seq1 and 1 hop forward to seq4
            let mut resp = client
                .get(&format!("{base}/v1/spectator/causal-chain?seq={seq3}&depth=5"))
                .call()
                .unwrap();
            assert_eq!(resp.status().as_u16(), 200);
            let dag: serde_json::Value = resp.body_mut().read_json().unwrap();
            assert_eq!(dag["root_seq"].as_u64(), Some(seq3));

            let nodes = dag["nodes"].as_array().unwrap();
            let find_node = |target: u64| {
                nodes
                    .iter()
                    .find(|n| n["seq"].as_u64() == Some(target))
                    .unwrap_or_else(|| panic!("missing node seq {target} in {nodes:?}"))
            };

            let n1 = find_node(seq1);
            assert_eq!(n1["role"].as_str(), Some("root_cause"));
            assert_eq!(n1["depth"].as_i64(), Some(-2));
            assert!(n1["x"].as_u64().is_some());
            assert!(n1["y"].as_u64().is_some());
            assert!(!n1["narration"].as_str().unwrap_or("").is_empty());

            let n2 = find_node(seq2);
            assert_eq!(n2["role"].as_str(), Some("ancestor"));
            assert_eq!(n2["depth"].as_i64(), Some(-1));
            assert_eq!(
                n2["caused_by"].as_array().unwrap(),
                &vec![serde_json::json!(seq1)]
            );

            let n3 = find_node(seq3);
            assert_eq!(n3["role"].as_str(), Some("focus"));
            assert_eq!(n3["depth"].as_i64(), Some(0));
            assert_eq!(
                n3["caused_by"].as_array().unwrap(),
                &vec![serde_json::json!(seq2)]
            );

            let n4 = find_node(seq4);
            assert_eq!(n4["role"].as_str(), Some("effect"));
            assert_eq!(n4["depth"].as_i64(), Some(1));

            let edges: std::collections::BTreeSet<(u64, u64)> = dag["edges"]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| (e["from"].as_u64().unwrap(), e["to"].as_u64().unwrap()))
                .collect();
            assert!(edges.contains(&(seq1, seq2)), "missing edge {seq1}->{seq2}");
            assert!(edges.contains(&(seq2, seq3)), "missing edge {seq2}->{seq3}");
            assert!(edges.contains(&(seq3, seq4)), "missing edge {seq3}->{seq4}");

            // 2. Omitted `seq` defaults to newest Notable/Historic event (seq4)
            let mut def_resp = client
                .get(&format!("{base}/v1/spectator/causal-chain"))
                .call()
                .unwrap();
            assert_eq!(def_resp.status().as_u16(), 200);
            let def_dag: serde_json::Value = def_resp.body_mut().read_json().unwrap();
            assert_eq!(def_dag["root_seq"].as_u64(), Some(seq4));

            // 3. `/v1/spectator/world` exposes `seq` and `caused_by` on `recent_events`
            let mut wresp = client
                .get(&format!("{base}/v1/spectator/world"))
                .call()
                .unwrap();
            assert_eq!(wresp.status().as_u16(), 200);
            let world_json: serde_json::Value = wresp.body_mut().read_json().unwrap();
            let recents = world_json["recent_events"].as_array().unwrap();
            let ev3 = recents
                .iter()
                .find(|e| e["seq"].as_u64() == Some(seq3))
                .expect("expected seq3 in recent_events");
            assert_eq!(
                ev3["caused_by"].as_array().unwrap(),
                &vec![serde_json::json!(seq2)]
            );
        });

        handle.await.unwrap();
        server_task.abort();
    }

    #[tokio::test]
    async fn epistemic_lens_hides_uncontacted_rivals_and_flags_deception() {
        let (state, _bundle) =
            AppState::bootstrap("epistemic_lens_unit", 42, None, 1000, true).unwrap();
        state.set_public_spectator(true).await;

        let (actor_a, actor_b, own_rid, rival_rid) = {
            let mut rt = state.inner.write().await;
            let sovereigns: Vec<ActorId> = rt
                .engine
                .world
                .graph
                .actors
                .values()
                .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
                .map(|a| a.id)
                .collect();
            assert!(sovereigns.len() >= 2, "expected at least 2 sovereign actors");
            let a = sovereigns[0];
            let b = sovereigns[1];
            let own_r = rt.engine.world.graph.actor_regions(a)[0];
            let rival_r = rt.engine.world.graph.actor_regions(b)[0];

            rt.engine.world.tick = 18;
            rt.engine
                .world
                .truth
                .set_measured(own_r, "stocks.food", FieldValue::Int(120));
            let ledger = rt
                .engine
                .world
                .ledgers
                .entry(a)
                .or_insert_with(|| sim_core::EpistemicLedger::new(a));
            ledger.upsert_field(
                own_r,
                EntityKind::Region,
                "stocks.food",
                BeliefRecord {
                    value: FieldValue::Int(240),
                    observed_tick: 12,
                    received_tick: 13,
                    source: InfoSource::OfficialReport(EntityId(999)),
                    audit_status: AuditStatus::Official,
                    deception_trace: Some(DeceptionTrace {
                        perpetrator: EntityId(999),
                        motive: DeceptionMotive::CoverEmbezzlement,
                        true_value_at_obs: FieldValue::Int(120),
                        reported_value: FieldValue::Int(240),
                        tick_committed: 12,
                        summary: "Governor padded granary tallies by 120 food".into(),
                    }),
                },
            );
            (a, b, own_r, rival_r)
        };

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let handle = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            let mut resp = client
                .get(&format!(
                    "{base}/v1/spectator/epistemic-lens?actor=e{}",
                    actor_a.0
                ))
                .call()
                .unwrap();
            assert_eq!(resp.status().as_u16(), 200);
            let lens: serde_json::Value = resp.body_mut().read_json().unwrap();

            assert_eq!(lens["actor_id"].as_u64(), Some(actor_a.0));
            assert!(!lens["actor_name"].as_str().unwrap_or("").is_empty());

            let known_actors: Vec<u64> = lens["known_actor_ids"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_u64())
                .collect();
            assert!(known_actors.contains(&actor_a.0));
            assert!(
                !known_actors.contains(&actor_b.0),
                "uncontacted rival {} should not be in known_actor_ids",
                actor_b.0
            );

            let known_regions: Vec<u64> = lens["known_region_ids"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| v.as_u64())
                .collect();
            assert!(known_regions.contains(&own_rid.0));
            assert!(
                !known_regions.contains(&rival_rid.0),
                "uncontacted rival region {} should not be in known_region_ids",
                rival_rid.0
            );

            let bubbles = lens["vision_bubbles"].as_array().unwrap();
            assert!(
                bubbles
                    .iter()
                    .any(|b| b["kind"].as_str() == Some("settlement") && b["radius"].as_u64() == Some(38)),
                "expected owned settlement vision bubble with radius 38"
            );

            let regions = lens["regions"].as_array().unwrap();
            let own_entry = regions
                .iter()
                .find(|r| r["region_id"].as_u64() == Some(own_rid.0))
                .expect("expected own region in lens.regions");
            assert_eq!(own_entry["owned"].as_bool(), Some(true));
            assert_eq!(own_entry["visible"].as_bool(), Some(true));
            assert_eq!(own_entry["deceived"].as_bool(), Some(true));
            assert!(own_entry["stale_ticks"].as_u64().unwrap_or(0) >= 6);
            let deceptions = own_entry["deceptions"].as_array().unwrap();
            let food_lie = deceptions
                .iter()
                .find(|d| d["field"].as_str() == Some("stocks.food"))
                .expect("expected stocks.food deception entry");
            assert_eq!(food_lie["believed_value"].as_str(), Some("240"));
            assert_eq!(food_lie["truth_value"].as_str(), Some("120"));
            assert_eq!(food_lie["reason"].as_str(), Some("cover_embezzlement"));
            assert_eq!(food_lie["stale_ticks"].as_u64(), Some(6));
            assert!(!food_lie["summary"].as_str().unwrap_or("").is_empty());

            let rival_entry = regions
                .iter()
                .find(|r| r["region_id"].as_u64() == Some(rival_rid.0))
                .expect("expected rival region in lens.regions");
            assert_eq!(rival_entry["owned"].as_bool(), Some(false));
            assert_eq!(rival_entry["visible"].as_bool(), Some(false));
            assert_eq!(rival_entry["deceived"].as_bool(), Some(false));

            // Also verify omitted `actor` defaults cleanly to first active Sovereign
            let mut def_resp = client
                .get(&format!("{base}/v1/spectator/epistemic-lens"))
                .call()
                .unwrap();
            assert_eq!(def_resp.status().as_u16(), 200);
            let def_lens: serde_json::Value = def_resp.body_mut().read_json().unwrap();
            assert_eq!(def_lens["actor_id"].as_u64(), Some(actor_a.0));
        });

        handle.await.unwrap();
        server_task.abort();
    }

    #[tokio::test]
    async fn v40_siltlang_commands_and_gm_petition_round_trip() {
        let (state, bundle) =
            AppState::bootstrap("v40_round_trip_unit", 94004, None, 1000, true).unwrap();
        state.set_public_spectator(true).await;

        let actor_entry = bundle
            .actors
            .values()
            .next()
            .expect("expected sovereign actor")
            .clone();
        let actor_id = actor_entry.actor_id;
        let actor_token = actor_entry.token.clone();
        let gm_token = bundle.gm_token.clone();

        let (own_rid, corr_other_rid) = {
            let mut rt = state.inner.write().await;
            rt.step_one_tick_locked();
            let own_r = rt
                .engine
                .world
                .graph
                .actor_capital_region(actor_id)
                .expect("expected capital region");

            // Ensure actor has plenty of treasury & physical materials for bank, dam, and corridor upgrade
            rt.engine
                .world
                .currencies
                .entry(actor_id)
                .or_insert_with(|| CurrencyState::new(actor_id, format!("C{}", actor_id.0)))
                .treasury_coin = 300.0;
            {
                let inv = rt.engine.world.region_inventories.entry(own_r).or_default();
                inv.add(CommodityKind::Stone, 24);
                inv.add(CommodityKind::Timber, 24);
            }

            // Pick an existing corridor touching own_r (or stamp one to another owned region)
            let other_r = rt
                .engine
                .world
                .worldmap
                .corridors
                .iter()
                .find_map(|c| {
                    if c.from_region == own_r {
                        Some(c.to_region)
                    } else if c.to_region == own_r {
                        Some(c.from_region)
                    } else {
                        None
                    }
                })
                .unwrap_or_else(|| {
                    let second = rt
                        .engine
                        .world
                        .graph
                        .actor_regions(actor_id)
                        .into_iter()
                        .find(|&r| r != own_r)
                        .expect("expected second owned region");
                    sim_core::stamp_road_corridor(
                        &mut rt.engine.world.worldmap,
                        94004,
                        own_r,
                        second,
                        RouteKind::Road,
                    );
                    rt.engine.world.built_corridors.insert((own_r, second));
                    rt.engine.world.built_corridors.insert((second, own_r));
                    second
                });
            (own_r, other_r)
        };

        let app = build_router(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let base = format!("http://{addr}");

        let server_task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let state_for_step = state.clone();
        let base_c = base.clone();
        let actor_tok_c = actor_token.clone();
        let gm_tok_c = gm_token.clone();

        // 1. Submit SiltLang commands (! charter_bank, ! build_dam, ! enact_edict, ! upgrade_corridor)
        //    and POST /v1/gm/petition via HTTP.
        let stage1 = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            let prog = format!(
                "! charter_bank(region={own_rid}); ! build_dam(region={own_rid}); ! enact_edict(name=\"Free Quay\", region={own_rid}, kind=\"free_port\"); ! upgrade_corridor(from={own_rid}, to={corr_other_rid})"
            );
            let mut exec_resp = client
                .post(&format!("{base_c}/v1/actor/exec"))
                .header("Authorization", &format!("Bearer {actor_tok_c}"))
                .send_json(serde_json::json!({ "program": prog }))
                .unwrap();
            assert_eq!(exec_resp.status().as_u16(), 200);
            let exec_body: SiltLangExecResponse = exec_resp.body_mut().read_json().unwrap();
            assert_eq!(exec_body.results.len(), 4);
            for r in &exec_body.results {
                assert!(r.ok, "expected SiltLang command accepted: {r:?}");
            }

            // POST /v1/gm/petition (omitting target_actor_id to test region-owner inference)
            let mut pet_resp = client
                .post(&format!("{base_c}/v1/gm/petition"))
                .header("Authorization", &format!("Bearer {gm_tok_c}"))
                .send_json(serde_json::json!({
                    "region_id": own_rid.0,
                    "faction_role": "water_guild",
                    "author_name": "Factor Orin",
                    "title": "Lower Canal Tolls",
                    "demand_kind": "tariff_relief",
                    "body": "Barge captains request relief on northern lock dues."
                }))
                .unwrap();
            assert_eq!(pet_resp.status().as_u16(), 200);
            let pet_body: serde_json::Value = pet_resp.body_mut().read_json().unwrap();
            assert_eq!(pet_body["ok"].as_bool(), Some(true));
            assert_eq!(
                pet_body["petition"]["target_actor_id"].as_u64(),
                Some(actor_id.0)
            );
        });
        stage1.await.unwrap();

        // 2. Step one tick so all queued orders execute inside SimEngine
        {
            let mut rt = state_for_step.inner.write().await;
            rt.step_one_tick_locked();
        }

        // 3. Query @banks, @edicts, @petitions, /v1/actor/brief, /v1/spectator/world, and /v1/spectator/economy
        let stage2 = tokio::task::spawn_blocking(move || {
            let client: ureq::Agent = ureq::Agent::config_builder()
                .http_status_as_error(false)
                .build()
                .into();

            let mut q_resp = client
                .post(&format!("{base}/v1/actor/exec"))
                .header("Authorization", &format!("Bearer {actor_token}"))
                .send_json(serde_json::json!({
                    "program": "@banks; @edicts; @petitions"
                }))
                .unwrap();
            assert_eq!(q_resp.status().as_u16(), 200);
            let q_body: SiltLangExecResponse = q_resp.body_mut().read_json().unwrap();
            assert_eq!(q_body.results.len(), 3);
            assert!(
                q_body.results[0].ok && q_body.results[0].output.contains(&own_rid.to_string()),
                "expected @banks row for {own_rid}: {:?}",
                q_body.results[0]
            );
            assert!(
                q_body.results[1].ok
                    && q_body.results[1].output.contains("Free Quay")
                    && q_body.results[1].output.contains("river_dam"),
                "expected @edicts rows for civic edict & river dam: {:?}",
                q_body.results[1]
            );
            assert!(
                q_body.results[2].ok
                    && q_body.results[2].output.contains("Lower Canal Tolls"),
                "expected @petitions row for GM petition: {:?}",
                q_body.results[2]
            );

            let mut brief_resp = client
                .get(&format!("{base}/v1/actor/brief"))
                .header("Authorization", &format!("Bearer {actor_token}"))
                .call()
                .unwrap();
            assert_eq!(brief_resp.status().as_u16(), 200);
            let brief_txt = brief_resp.body_mut().read_to_string().unwrap();
            assert!(
                brief_txt.contains("Civic Institutions") && brief_txt.contains("Lower Canal Tolls"),
                "expected Phase 4 institutions and petition in actor brief"
            );

            let mut world_resp = client
                .get(&format!("{base}/v1/spectator/world"))
                .call()
                .unwrap();
            assert_eq!(world_resp.status().as_u16(), 200);
            let world_json: serde_json::Value = world_resp.body_mut().read_json().unwrap();
            assert!(
                !world_json["exchange_houses"].as_array().unwrap().is_empty(),
                "expected exchange_houses in /v1/spectator/world"
            );
            assert!(
                !world_json["river_dams"].as_array().unwrap().is_empty(),
                "expected river_dams in /v1/spectator/world"
            );
            assert!(
                !world_json["civic_edicts"].as_array().unwrap().is_empty(),
                "expected civic_edicts in /v1/spectator/world"
            );
            assert!(
                !world_json["domestic_petitions"].as_array().unwrap().is_empty(),
                "expected domestic_petitions in /v1/spectator/world"
            );
            assert!(
                world_json["corridors"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["tier"].as_u64() == Some(1)),
                "expected upgraded tier-1 corridor in /v1/spectator/world"
            );

            let mut econ_resp = client
                .get(&format!("{base}/v1/spectator/economy"))
                .call()
                .unwrap();
            assert_eq!(econ_resp.status().as_u16(), 200);
            let econ_json: serde_json::Value = econ_resp.body_mut().read_json().unwrap();
            assert!(
                econ_json["total_world_coin"]["exchange_reserves"]
                    .as_f64()
                    .unwrap_or(0.0)
                    >= 40.0,
                "expected exchange_reserves in total_world_coin: {}",
                econ_json["total_world_coin"]
            );
            assert!(!econ_json["exchange_houses"].as_array().unwrap().is_empty());
            assert!(!econ_json["river_dams"].as_array().unwrap().is_empty());
            assert!(!econ_json["civic_edicts"].as_array().unwrap().is_empty());
            assert!(!econ_json["domestic_petitions"].as_array().unwrap().is_empty());

            // 4. Sovereign responds to domestic petition via ! respond_petition (0 decrees)
            let mut reply_resp = client
                .post(&format!("{base}/v1/actor/exec"))
                .header("Authorization", &format!("Bearer {actor_token}"))
                .send_json(serde_json::json!({
                    "program": "! respond_petition(id=1, response=\"The Crown lowers quay dues and backs your corridor.\")"
                }))
                .unwrap();
            assert_eq!(reply_resp.status().as_u16(), 200);
            let reply_json: serde_json::Value = reply_resp.body_mut().read_json().unwrap();
            assert!(
                reply_json["results"][0]["ok"].as_bool().unwrap_or(false),
                "respond_petition failed: {reply_json}"
            );

            let mut world_after_reply = client
                .get(&format!("{base}/v1/spectator/world"))
                .call()
                .unwrap();
            let world_after_json: serde_json::Value = world_after_reply.body_mut().read_json().unwrap();
            let pet0 = &world_after_json["domestic_petitions"].as_array().unwrap()[0];
            assert_eq!(pet0["acknowledged"].as_bool(), Some(true));
            assert!(
                pet0["sovereign_response"]
                    .as_str()
                    .unwrap_or("")
                    .contains("lowers quay dues"),
                "expected sovereign_response persisted on petition: {pet0}"
            );
        });
        stage2.await.unwrap();
        server_task.abort();
    }
}
