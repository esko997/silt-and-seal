use crate::handlers_actor::parse_entity_id;
use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use protocol::*;
use serde::Deserialize;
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

pub async fn get_state(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SpectatorStateResponse>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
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

    Ok(Json(SpectatorStateResponse {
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
    }))
}

#[derive(Deserialize)]
pub struct DiffQuery {
    pub actor: String,
}

pub async fn get_epistemic_diff(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<DiffQuery>,
) -> Result<Json<EpistemicDiffReport>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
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

pub async fn get_all_couriers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Courier>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rt = state.inner.read().await;
    let list = rt.engine.world.graph.couriers.values().cloned().collect();
    Ok(Json(list))
}

#[derive(Deserialize)]
pub struct LimitQuery {
    pub limit: Option<usize>,
}

pub async fn get_thoughts(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LimitQuery>,
) -> Result<Json<Vec<ThoughtRecord>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rt = state.inner.read().await;
    let list = rt.store.list_thoughts(q.limit.unwrap_or(50)).unwrap_or_default();
    Ok(Json(list))
}

pub async fn get_chronicle(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<LimitQuery>,
) -> Result<Json<Vec<WorldEvent>>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rt = state.inner.read().await;
    let limit = q.limit.unwrap_or(100);
    let mut list: Vec<WorldEvent> = rt
        .engine
        .bus
        .history
        .iter()
        .rev()
        .filter(|e| e.chronicle_tier >= ChronicleTier::Minor)
        .take(limit)
        .cloned()
        .collect();
    list.reverse();
    Ok(Json(list))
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
        }
        "resume" => {
            rt.paused = false;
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
        "succession_crisis" => {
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
            format!("spiked unrest & disloyalty in {rid}")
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

pub async fn ws_spectator_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rx = state.inner.read().await.spectator_tx.subscribe();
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
