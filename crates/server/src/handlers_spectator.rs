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
    pub tick: Option<u64>,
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

#[derive(Deserialize)]
pub struct WorldQuery {
    pub tick: Option<u64>,
}

#[derive(Deserialize)]
pub struct AsciiMapQuery {
    pub lens: Option<String>,
    pub actor: Option<String>,
    pub w: Option<usize>,
    pub h: Option<usize>,
    pub tick: Option<u64>,
}

pub async fn get_snapshots(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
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
    auth_gm(&state, &headers).await?;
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

/// Full ground-truth world snapshot for the Web Spectator & TUI clients (live or historical `?tick=T`).
pub async fn get_world_snapshot(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WorldQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
    let rt = state.inner.read().await;

    let historical: Option<sim_core::WorldState> = match q.tick {
        Some(t) if t != rt.engine.world.tick => rt.store.load_world_snapshot(t).unwrap_or(None),
        _ => None,
    };
    let is_historical = historical.is_some();
    let w = historical.as_ref().unwrap_or(&rt.engine.world);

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
                        "loyalty": c.loyalty,
                        "greed": c.greed,
                        "ambition": c.ambition,
                        "audit_fear": c.audit_fear,
                        "plotting_coup": c.plotting_coup,
                    })
                });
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

            serde_json::json!({
                "id": r.id,
                "name": r.name,
                "basin_id": r.basin_id,
                "biome_tag": r.biome_tag,
                "coords": r.coords,
                "controller": ctrl,
                "governor": gov,
                "sites": sites,
                "estates": estates,
                "measured": tdata.map(|t| &t.measured),
                "hidden": tdata.map(|t| &t.hidden),
                "symptoms": tdata.map(|t| t.symptoms.iter().cloned().collect::<Vec<_>>()).unwrap_or_default(),
                "spark_food": sp_food,
                "spark_unrest": sp_unr,
                "spark_salinity": sp_sal,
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

    let actors: Vec<serde_json::Value> = w
        .graph
        .actors
        .values()
        .map(|a| {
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
            serde_json::json!({
                "id": a.id,
                "name": a.name,
                "actor_kind": a.actor_kind,
                "active": a.active,
                "region_count": w.graph.actor_regions(a.id).len(),
                "doctrine_tags": a.doctrine_tags,
                "policies": policies,
                "bureaucratic_capacity": w.bureaucratic_capacity(a.id),
                "activity": rt.actor_activities.get(&a.id),
            })
        })
        .collect();

    let caravans: Vec<_> = w.graph.caravans.values().filter(|c| c.active).collect();
    let armies: Vec<_> = w.graph.armies.values().filter(|a| a.active).collect();
    let couriers: Vec<_> = w.graph.couriers.values().filter(|c| c.active).collect();
    let operatives: Vec<_> = w.graph.operatives.values().filter(|o| o.active).collect();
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
                    serde_json::json!({
                        "entry_id": e.entry_id,
                        "kind": e.kind,
                        "title": e.title,
                        "tags": e.tags,
                        "clarity": e.clarity,
                        "provenance": e.provenance,
                        "body": e.body,
                        "rendered_body": e.rendered_body(),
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

    Ok(Json(serde_json::json!({
        "world_id": w.world_id,
        "seed": w.seed,
        "tick": w.tick,
        "live_tick": rt.engine.world.tick,
        "is_historical": is_historical,
        "season": w.season(),
        "paused": rt.paused,
        "tick_ms": rt.tick_ms,
        "state_hash": state_hash,
        "physics": w.physics,
        "actors": actors,
        "regions": regions,
        "routes": routes,
        "caravans": caravans,
        "armies": armies,
        "couriers": couriers,
        "operatives": operatives,
        "archives": archives,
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
    let tok = bearer_token(&headers)
        .map(|s| s.to_string())
        .or(q.token);
    let rx = {
        let rt = state.inner.read().await;
        if tok.as_deref() != Some(rt.gm_token.as_str()) {
            return Err((
                StatusCode::FORBIDDEN,
                Json(ApiErrorBody {
                    code: "forbidden".into(),
                    message: "invalid or missing GM token".into(),
                }),
            ));
        }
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
