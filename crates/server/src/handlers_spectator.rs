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

#[derive(Deserialize)]
pub struct AsciiSiteQuery {
    pub region: String,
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

pub async fn get_ascii_site(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<AsciiSiteQuery>,
) -> Result<Json<sim_core::AsciiMapGrid>, (StatusCode, Json<ApiErrorBody>)> {
    auth_gm(&state, &headers).await?;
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

    // Bullet C: Active coup plot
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

    // Bullet C2: Sovereign default / Currency collapse / Street price spikes / Price fog / Refugees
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
                "pop_total": pop_total,
                "dominant_creed": dominant_creed,
                "minority_share": minority_share,
                "pop_survival": pop_survival,
                "pop_militancy": pop_militancy,
                "pop_cohorts": pop_cohorts,
                "market": market_json,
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

    let (crises, situation_digest) = compute_crises_and_digest(w);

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
        "currencies": currencies,
        "debts": debts,
        "refugees": refugees,
        "crises": crises,
        "situation_digest": situation_digest,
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
