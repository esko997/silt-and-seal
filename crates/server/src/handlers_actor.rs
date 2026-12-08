use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::Json;
use protocol::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    raw.strip_prefix("Bearer ").or_else(|| raw.strip_prefix("bearer "))
}

async fn auth_actor(state: &AppState, headers: &HeaderMap) -> Result<ActorId, (StatusCode, Json<ApiErrorBody>)> {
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

pub async fn get_status(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ActorStatusResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let actor = w.graph.actors.get(&aid).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: "actor not found".into(),
            }),
        )
    })?;

    let controlled_regions = w.graph.actor_regions(aid);
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();
    let mut archive_entries_used = 0usize;
    let mut archive_slots_total = 0usize;
    for arc in w.graph.archives.values() {
        if own_sites.contains(&arc.site_id) {
            archive_entries_used += arc.entries.len();
            archive_slots_total += arc.capacity_slots as usize;
        }
    }

    let ledger = w.ledgers.get(&aid);
    let unread_couriers = ledger
        .map(|l| l.courier_inbox.iter().filter(|c| !c.read).count())
        .unwrap_or(0);
    let alerts = ledger
        .map(|l| l.pending_alerts.iter().rev().take(12).cloned().collect())
        .unwrap_or_default();
    let contradictions = ledger
        .map(|l| l.contradictions.iter().rev().take(10).cloned().collect())
        .unwrap_or_default();
    let recent_experiments = ledger
        .map(|l| l.experiment_log.iter().rev().take(8).cloned().collect())
        .unwrap_or_default();

    let tracker = rt.wake_trackers.get(&aid);
    let decree_used = tracker.map(|t| t.decrees_used_season).unwrap_or(0);

    Ok(Json(ActorStatusResponse {
        world_id: w.world_id.clone(),
        tick: w.tick,
        season: w.season(),
        paused: rt.paused,
        actor_id: aid,
        actor_name: actor.name.clone(),
        actor_kind: actor.actor_kind,
        active: actor.active,
        controlled_regions,
        decree_used_this_season: decree_used,
        decree_limit_per_season: rt.wakeup_cfg.decree_bandwidth_per_season,
        bureaucratic_load: w.policies.get(&aid).map(|v| v.len()).unwrap_or(0),
        bureaucratic_capacity: w.bureaucratic_capacity(aid),
        unread_couriers,
        archive_entries_used,
        archive_slots_total,
        alerts,
        contradictions,
        recent_experiments,
        agenda: w.actor_agendas.get(&aid).cloned(),
    }))
}

pub async fn get_map(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MapResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let ledger = w.ledgers.get(&aid);

    let mut regions = Vec::new();
    for reg in w.graph.regions.values() {
        let belief = ledger.and_then(|l| l.entities.get(&reg.id));
        let ep_stamp = belief
            .and_then(|b| b.fields.get("stocks.food").or_else(|| b.fields.values().next()))
            .map(|r| r.ep_stamp(w.tick));
        let food_days = belief
            .and_then(|b| b.fields.get("reported_food_days"))
            .and_then(|r| r.value.as_i64());
        let symptoms = belief
            .map(|b| b.symptoms.keys().cloned().collect())
            .unwrap_or_default();

        regions.push(MapRegionSummary {
            id: reg.id,
            name: reg.name.clone(),
            basin_id: reg.basin_id,
            biome_tag: reg.biome_tag.clone(),
            coords: reg.coords,
            controller: w.graph.region_controller.get(&reg.id).copied().flatten(),
            ep_stamp,
            food_days,
            symptoms,
        });
    }

    let mut routes = Vec::new();
    for r in w.graph.routes.values() {
        let hazard = ledger
            .and_then(|l| l.get_field(r.id, "route_hazard"))
            .and_then(|rec| rec.value.as_f64());
        routes.push(MapRouteSummary {
            id: r.id,
            name: r.name.clone(),
            from_region: r.from_region,
            to_region: r.to_region,
            route_kind: r.route_kind,
            base_travel_ticks: r.base_travel_ticks,
            hazard,
        });
    }

    Ok(Json(MapResponse {
        tick: w.tick,
        regions,
        routes,
    }))
}

pub async fn get_inspect(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<Json<InspectResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let eid = parse_entity_id(&raw_id).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_entity_id".into(),
                message: format!("invalid entity id '{raw_id}' (use e.g. e1 or 1)"),
            }),
        )
    })?;
    let Some(kind) = w.graph.entity_kind(eid) else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("unknown entity {eid}"),
            }),
        ));
    };

    let (name, mut summary) = match kind {
        EntityKind::Region => {
            let r = &w.graph.regions[&eid];
            let mut s = BTreeMap::new();
            s.insert("basin_id".into(), FieldValue::Int(r.basin_id as i64));
            s.insert("biome".into(), FieldValue::Text(r.biome_tag.clone()));
            if let Some(Some(owner)) = w.graph.region_controller.get(&eid) {
                s.insert("controller".into(), FieldValue::Entity(*owner));
            }
            if let Some(&gov) = w.graph.office_assignment.get(&(eid, OfficeKind::Governor)) {
                s.insert("governor".into(), FieldValue::Entity(gov));
            }
            (r.name.clone(), s)
        }
        EntityKind::Site => {
            let site = &w.graph.sites[&eid];
            let mut s = BTreeMap::new();
            s.insert("region_id".into(), FieldValue::Entity(site.region_id));
            s.insert("site_kind".into(), FieldValue::Text(format!("{:?}", site.site_kind)));
            s.insert("integrity".into(), FieldValue::Float(site.integrity));
            (site.name.clone(), s)
        }
        EntityKind::Character => {
            let ch = &w.graph.characters[&eid];
            let mut s = BTreeMap::new();
            s.insert("office".into(), FieldValue::Text(format!("{:?}", ch.office)));
            s.insert("region_id".into(), FieldValue::Entity(ch.location_region_id));
            s.insert("alive".into(), FieldValue::Bool(ch.alive));
            (ch.name.clone(), s)
        }
        EntityKind::Route => {
            let r = &w.graph.routes[&eid];
            let mut s = BTreeMap::new();
            s.insert("from_region".into(), FieldValue::Entity(r.from_region));
            s.insert("to_region".into(), FieldValue::Entity(r.to_region));
            s.insert("base_travel_ticks".into(), FieldValue::Int(r.base_travel_ticks as i64));
            (r.name.clone(), s)
        }
        EntityKind::Army => {
            let a = &w.graph.armies[&eid];
            let mut s = BTreeMap::new();
            s.insert("owner".into(), FieldValue::Entity(a.owner_actor_id));
            (a.name.clone(), s)
        }
        _ => (eid.to_string(), BTreeMap::new()),
    };

    // Pull strictly from the actor's EpistemicLedger and ALWAYS redact DeceptionTrace!
    let ledger = w.ledgers.get(&aid);
    let mut fields = BTreeMap::new();
    let mut symptoms = Vec::new();
    if let Some(bel) = ledger.and_then(|l| l.entities.get(&eid)) {
        for (k, rec) in &bel.fields {
            fields.insert(k.clone(), rec.redacted_for_agent());
        }
        symptoms = bel.symptoms.values().cloned().collect();
    } else {
        summary.insert("epistemic_note".into(), FieldValue::Text("unobserved (blind)".into()));
    }
    let contradictions = ledger
        .map(|l| {
            l.contradictions
                .iter()
                .filter(|c| c.entity_id == eid)
                .cloned()
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(InspectResponse {
        tick: w.tick,
        entity_id: eid,
        entity_kind: kind,
        name,
        summary,
        fields,
        symptoms,
        contradictions,
    }))
}

pub async fn get_ledger(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<LedgerResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let ledger = w.ledgers.get(&aid);

    let mut stocks = Vec::new();
    for rid in w.graph.actor_regions(aid) {
        let rname = w.graph.regions[&rid].name.clone();
        let bel = ledger.and_then(|l| l.entities.get(&rid));
        let ep_stamp = bel
            .and_then(|b| b.fields.get("stocks.food"))
            .map(|r| r.ep_stamp(w.tick))
            .unwrap_or_else(|| "ep:blind".into());
        stocks.push(LedgerStockRow {
            region_id: rid,
            region_name: rname,
            ep_stamp,
            food: bel.and_then(|b| b.fields.get("stocks.food")).and_then(|r| r.value.as_i64()),
            water: bel.and_then(|b| b.fields.get("stocks.water")).and_then(|r| r.value.as_i64()),
            salvage: bel.and_then(|b| b.fields.get("stocks.salvage")).and_then(|r| r.value.as_i64()),
            spores: bel.and_then(|b| b.fields.get("stocks.spores")).and_then(|r| r.value.as_i64()),
            food_days: bel.and_then(|b| b.fields.get("reported_food_days")).and_then(|r| r.value.as_i64()),
        });
    }

    let caravans = w
        .graph
        .caravans
        .values()
        .filter(|c| c.active && c.owner_actor_id == aid)
        .map(|c| LedgerCaravanRow {
            id: c.id,
            owner_actor_id: c.owner_actor_id,
            location: format!("{:?}", c.location),
            dest_site_id: c.dest_site_id,
            // Agent sees DECLARED cargo manifest (not undeclared smuggled cargo!)
            declared_cargo: c.declared_cargo.clone(),
        })
        .collect();

    let armies = w
        .graph
        .armies
        .values()
        .filter(|a| a.active && a.owner_actor_id == aid)
        .map(|a| LedgerArmyRow {
            id: a.id,
            name: a.name.clone(),
            owner_actor_id: a.owner_actor_id,
            location: format!("{:?}", a.location),
            strength: a.strength,
            morale: a.morale,
            food_supply: a.food_supply,
        })
        .collect();

    Ok(Json(LedgerResponse {
        tick: w.tick,
        stocks,
        caravans,
        armies,
    }))
}

pub async fn get_court(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<CourtResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_regions: BTreeSet<RegionId> = w.graph.actor_regions(aid).into_iter().collect();

    let estates = w
        .graph
        .estates
        .values()
        .filter(|e| own_regions.contains(&e.region_id))
        .map(|e| CourtEstateRow {
            id: e.id,
            region_id: e.region_id,
            estate_kind: e.estate_kind,
            influence: e.influence,
            loyalty: e.loyalty,
            wealth: e.wealth,
            unrest: e.unrest,
        })
        .collect();

    let characters = w
        .graph
        .characters
        .values()
        .filter(|c| c.home_actor_id == aid && c.alive)
        .map(|c| CourtCharacterRow {
            id: c.id,
            name: c.name.clone(),
            office: c.office,
            location_region_id: c.location_region_id,
            alive: c.alive,
            // Conspirators mask their true disloyalty slightly in court appearances
            perceived_loyalty: if c.plotting_coup { (c.loyalty + 0.25).min(0.85) } else { c.loyalty },
        })
        .collect();

    Ok(Json(CourtResponse {
        tick: w.tick,
        estates,
        characters,
    }))
}

#[derive(Deserialize)]
pub struct ArchiveQuery {
    pub tag: Option<String>,
}

pub async fn get_archives(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ArchiveQuery>,
) -> Result<Json<ArchiveListResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();

    let mut entries = Vec::new();
    for arc in w.graph.archives.values() {
        if !own_sites.contains(&arc.site_id) {
            continue;
        }
        for e in arc.entries.values() {
            if let Some(tag) = &q.tag {
                if !e.tags.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
                    continue;
                }
            }
            entries.push(ArchiveIndexItem {
                archive_id: arc.id,
                site_id: arc.site_id,
                region_id: arc.region_id,
                entry_id: e.entry_id.clone(),
                kind: e.kind,
                clarity: e.clarity,
                tags: e.tags.clone(),
                title: e.title.clone(),
            });
        }
    }

    Ok(Json(ArchiveListResponse {
        tick: w.tick,
        entries,
    }))
}

pub async fn get_archive_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(entry_id): Path<String>,
) -> Result<Json<ArchiveReadResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let own_sites: BTreeSet<SiteId> = w.graph.actor_sites(aid).into_iter().collect();

    for arc in w.graph.archives.values() {
        if !own_sites.contains(&arc.site_id) {
            continue;
        }
        if let Some(entry) = arc.entries.get(&entry_id) {
            let rendered = entry.rendered_body();
            let mut redacted_entry = entry.clone();
            redacted_entry.body = rendered.clone();
            return Ok(Json(ArchiveReadResponse {
                archive_id: arc.id,
                site_id: arc.site_id,
                rendered_body: rendered,
                entry: redacted_entry,
            }));
        }
    }

    // Helpful hint if agent passed an archive_id or site_id instead of an entry_id
    let mut hint = String::new();
    if let Some(eid) = parse_entity_id(&entry_id) {
        if let Some(arc) = w.graph.archives.values().find(|a| a.id == eid || a.site_id == eid) {
            let keys: Vec<&str> = arc.entries.keys().map(|k| k.as_str()).collect();
            hint = format!(" (pass an entry_id like: {})", keys.join(", "));
        }
    }

    Err((
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".into(),
            message: format!("archive entry '{entry_id}' not found in controlled archives{hint}"),
        }),
    ))
}

pub async fn post_archive_write(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ArchiveWriteRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    // Archive writes are bounded by physical archive capacity_slots, not military/economic decree cap.
    let used = rt.wake_trackers.get(&aid).map(|t| t.decrees_used_season).unwrap_or(0);
    let limit = rt.wakeup_cfg.decree_bandwidth_per_season;
    let mut params = BTreeMap::new();
    params.insert("site".into(), FieldValue::Entity(req.site_id));
    params.insert("entry_id".into(), FieldValue::Text(req.entry_id));
    params.insert("title".into(), FieldValue::Text(req.title));
    params.insert("tags".into(), FieldValue::Text(req.tags.join(",")));
    params.insert("body".into(), FieldValue::Text(req.body));
    let oid = rt.engine.submit_order(aid, "archive_write", params);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

pub async fn get_policies(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<PolicyListResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let w = &rt.engine.world;
    let policies = w
        .policies
        .get(&aid)
        .map(|list| {
            list.iter()
                .map(|p| PolicySummary {
                    name: p.ast.name.clone(),
                    priority: p.ast.priority,
                    cooldown: p.ast.cooldown,
                    source: p.source.clone(),
                    created_tick: p.created_tick,
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    Ok(Json(PolicyListResponse {
        tick: w.tick,
        bureaucratic_load: policies.len(),
        bureaucratic_capacity: w.bureaucratic_capacity(aid),
        policies,
    }))
}

pub async fn post_policy_validate(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PolicySourceRequest>,
) -> Result<Json<PolicyValidateResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
    let cap = rt.engine.world.bureaucratic_capacity(aid);
    match rt.engine.validate_policy(aid, &req.source) {
        Ok((rep, matches)) => Ok(Json(PolicyValidateResponse {
            valid: rep.valid,
            errors: rep.errors,
            warnings: rep.warnings,
            bureaucratic_load: load,
            bureaucratic_capacity: cap,
            would_match_now: matches,
        })),
        Err(parse_err) => Ok(Json(PolicyValidateResponse {
            valid: false,
            errors: vec![
                parse_err,
                "hint: syntax is `POLICY <name> PRIORITY 15 COOLDOWN 10 SCOPE own.regions WHERE <cond> DO <action>, alert(HIGH, \"tag\")`".into(),
            ],
            warnings: vec![],
            bureaucratic_load: load,
            bureaucratic_capacity: cap,
            would_match_now: vec![],
        })),
    }
}

pub async fn post_policy_set(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<PolicySourceRequest>,
) -> Result<Json<PolicyValidateResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;

    // Validate before consuming decree budget
    let (rep, matches) = rt.engine.validate_policy(aid, &req.source).map_err(|e| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "policy_syntax_error".into(),
                message: e,
            }),
        )
    })?;
    if !rep.valid {
        let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
        let cap = rt.engine.world.bureaucratic_capacity(aid);
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "policy_validation_error".into(),
                message: format!("{} (load {load}/{cap})", rep.errors.join("; ")),
            }),
        ));
    }

    rt.consume_decree_budget(aid).map_err(|(u, l)| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiErrorBody {
                code: "decree_budget_exceeded".into(),
                message: format!("decree bandwidth exhausted this season ({u}/{l})"),
            }),
        )
    })?;

    let _ = rt.engine.set_policy(aid, &req.source);
    let load = rt.engine.world.policies.get(&aid).map(|v| v.len()).unwrap_or(0);
    let cap = rt.engine.world.bureaucratic_capacity(aid);

    Ok(Json(PolicyValidateResponse {
        valid: true,
        errors: vec![],
        warnings: rep.warnings,
        bureaucratic_load: load,
        bureaucratic_capacity: cap,
        would_match_now: matches,
    }))
}

pub async fn delete_policy(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let removed = rt.engine.remove_policy(aid, &name);
    if !removed {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ApiErrorBody {
                code: "not_found".into(),
                message: format!("policy '{name}' not found"),
            }),
        ));
    }
    Ok(Json(serde_json::json!({ "removed": name })))
}

pub async fn post_order(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<OrderSubmitRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let (used, limit) = rt.consume_decree_budget(aid).map_err(|(u, l)| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            Json(ApiErrorBody {
                code: "decree_budget_exceeded".into(),
                message: format!("decree bandwidth exhausted this season ({u}/{l})"),
            }),
        )
    })?;
    let oid = rt.engine.submit_order(aid, req.verb, req.params);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

#[derive(Deserialize)]
pub struct InboxQuery {
    pub unread: Option<bool>,
}

pub async fn get_couriers(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<InboxQuery>,
) -> Result<Json<CourierInboxResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let only_unread = q.unread.unwrap_or(false);
    let couriers = rt
        .engine
        .world
        .ledgers
        .get(&aid)
        .map(|l| {
            l.courier_inbox
                .iter()
                .filter(|c| !only_unread || !c.read)
                .map(|c| {
                    // Redact true_sender / original_body so forged or altered letters remain mysterious!
                    let mut copy = c.clone();
                    copy.payload.true_sender = copy.payload.claimed_sender;
                    copy.payload.original_body = None;
                    copy.payload.tampered = false;
                    copy
                })
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(CourierInboxResponse {
        tick: rt.engine.world.tick,
        couriers,
    }))
}

pub async fn get_courier_read(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(raw_id): Path<String>,
) -> Result<Json<DeliveredCourier>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let cid = parse_entity_id(&raw_id).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "bad_id".into(),
                message: format!("invalid courier id '{raw_id}'"),
            }),
        )
    })?;
    let mut rt = state.inner.write().await;
    if let Some(ledger) = rt.engine.world.ledgers.get_mut(&aid) {
        if let Some(c) = ledger.courier_inbox.iter_mut().find(|c| c.courier_id == cid) {
            c.read = true;
            let mut copy = c.clone();
            copy.payload.true_sender = copy.payload.claimed_sender;
            copy.payload.original_body = None;
            copy.payload.tampered = false;
            return Ok(Json(copy));
        }
    }
    Err((
        StatusCode::NOT_FOUND,
        Json(ApiErrorBody {
            code: "not_found".into(),
            message: format!("courier {cid} not in inbox"),
        }),
    ))
}

pub async fn post_courier_send(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<CourierSendRequest>,
) -> Result<Json<OrderSubmitResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    if req.to_actor != aid && !rt.engine.world.actor_knows_actor(aid, req.to_actor) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ApiErrorBody {
                code: "no_first_contact".into(),
                message: "No first contact established with that faction yet — send scouts (! scout) to discover them first.".into(),
            }),
        ));
    }
    // Diplomatic correspondence never gets blocked by the physical order decree cap.
    let used = rt.wake_trackers.get(&aid).map(|t| t.decrees_used_season).unwrap_or(0);
    let limit = rt.wakeup_cfg.decree_bandwidth_per_season;
    let mut params = BTreeMap::new();
    params.insert("to_actor".into(), FieldValue::Entity(req.to_actor));
    params.insert("subject".into(), FieldValue::Text(req.subject));
    params.insert("body".into(), FieldValue::Text(req.body));
    if let Some(entry_id) = req.attach_entry {
        params.insert("attach_entry".into(), FieldValue::Text(entry_id));
    }
    let oid = rt.engine.submit_order(aid, "send_courier", params);
    Ok(Json(OrderSubmitResponse {
        order_id: oid,
        queued_for_tick: rt.engine.world.tick + 1,
        decree_used_this_season: used,
        decree_limit_per_season: limit,
        immediate_outcome: None,
    }))
}

#[derive(Deserialize)]
pub struct ActivityPostBody {
    pub state: String,
    pub detail: Option<String>,
    pub step: Option<u32>,
    pub max_steps: Option<u32>,
    pub model: Option<String>,
    #[serde(default)]
    pub error_count: Option<u32>,
}

pub async fn post_activity(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ActivityPostBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let mut rt = state.inner.write().await;
    let tick = rt.engine.world.tick;
    let now_epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let prev_err = rt.actor_activities.get(&aid).map(|a| a.error_count).unwrap_or(0);
    let error_count = req.error_count.unwrap_or_else(|| {
        if matches!(req.state.as_str(), "error" | "backoff") {
            prev_err.saturating_add(1)
        } else if matches!(req.state.as_str(), "sleeping" | "retired") {
            0
        } else {
            prev_err
        }
    });
    let act = crate::state::ActorActivity {
        actor_id: aid,
        state: req.state,
        detail: req.detail.unwrap_or_default(),
        step: req.step,
        max_steps: req.max_steps,
        model: req.model,
        tick,
        updated_at_epoch: now_epoch,
        error_count,
    };
    let is_healthy = matches!(act.state.as_str(), "thinking" | "tool" | "sleeping" | "exiled");
    rt.actor_activities.insert(aid, act.clone());
    if is_healthy {
        rt.ignore_agent_health_pause = false;
        if rt.paused && rt.pause_reason.as_deref() == Some("all_agents_offline") {
            rt.paused = false;
            rt.pause_reason = None;
            let _ = rt.spectator_tx.send(
                serde_json::json!({
                    "type": "auto_resumed",
                    "reason": "agent_heartbeat_restored",
                    "actor_id": aid,
                    "tick": tick,
                })
                .to_string(),
            );
        }
    }
    let _ = rt.spectator_tx.send(
        serde_json::json!({ "type": "activity", "activity": act }).to_string(),
    );
    Ok(Json(serde_json::json!({ "ok": true })))
}

pub async fn post_thought(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<ThoughtSubmitRequest>,
) -> Result<Json<ThoughtRecord>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let tick = rt.engine.world.tick;
    let _ = rt.store.record_thought(tick, aid, &req.body);
    let rec = ThoughtRecord {
        tick,
        actor_id: aid,
        body: req.body,
    };
    let _ = rt.spectator_tx.send(
        serde_json::json!({ "type": "thought", "thought": rec }).to_string(),
    );
    Ok(Json(rec))
}

pub async fn get_schema(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SchemaHelpResponse>, (StatusCode, Json<ApiErrorBody>)> {
    let _aid = auth_actor(&state, &headers).await?;
    let rt = state.inner.read().await;
    let mut metrics = Vec::new();
    let mut symptoms = Vec::new();
    let mut order_verbs = Vec::new();
    for m in &rt.engine.modules {
        let s = m.schema();
        for met in s.metrics {
            if met.visibility != MetricVisibility::Hidden {
                metrics.push(met);
            }
        }
        symptoms.extend(s.symptoms);
        order_verbs.extend(s.order_verbs);
    }
    let policy_predicates = rt.engine.schema_registry.predicates.values().cloned().collect();
    let policy_actions = rt.engine.schema_registry.actions.values().cloned().collect();

    Ok(Json(SchemaHelpResponse {
        metrics,
        symptoms,
        order_verbs,
        policy_predicates,
        policy_actions,
    }))
}

#[derive(Deserialize)]
pub struct WaitQuery {
    pub timeout: Option<u64>,
}

pub async fn get_wait(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<WaitQuery>,
) -> Result<Json<Option<WakeTicket>>, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let timeout_secs = q.timeout.unwrap_or(30).clamp(1, 300);

    let mut rx = {
        let mut rt = state.inner.write().await;
        if let Some(tracker) = rt.wake_trackers.get_mut(&aid) {
            if let Some(ticket) = tracker.pending_ticket.take() {
                return Ok(Json(Some(ticket)));
            }
        }
        let Some(tx) = rt.wake_channels.get(&aid) else {
            return Ok(Json(None));
        };
        tx.subscribe()
    };

    match tokio::time::timeout(Duration::from_secs(timeout_secs), rx.recv()).await {
        Ok(Ok(ticket)) => {
            let mut rt = state.inner.write().await;
            if let Some(t) = rt.wake_trackers.get_mut(&aid) {
                t.pending_ticket = None;
            }
            Ok(Json(Some(ticket)))
        }
        _ => Ok(Json(None)),
    }
}

pub async fn ws_actor_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, (StatusCode, Json<ApiErrorBody>)> {
    let aid = auth_actor(&state, &headers).await?;
    let rx = {
        let rt = state.inner.read().await;
        rt.wake_channels.get(&aid).map(|tx| tx.subscribe())
    };
    Ok(ws.on_upgrade(move |socket| handle_actor_ws(socket, rx)))
}

async fn handle_actor_ws(
    mut socket: WebSocket,
    rx: Option<tokio::sync::broadcast::Receiver<WakeTicket>>,
) {
    let Some(mut rx) = rx else { return };
    while let Ok(ticket) = rx.recv().await {
        let msg = serde_json::to_string(&ticket).unwrap_or_default();
        if socket.send(Message::Text(msg.into())).await.is_err() {
            break;
        }
    }
}

pub fn parse_entity_id(raw: &str) -> Option<EntityId> {
    let trimmed = raw.trim();
    let num = trimmed.strip_prefix('e').unwrap_or(trimmed);
    num.parse::<u64>().ok().map(EntityId)
}
