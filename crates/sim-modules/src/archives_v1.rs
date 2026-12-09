use policy_dsl::PolicyAction;
use protocol::*;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ArchivesV1 {
    pub scribal_stipend: BTreeMap<RegionId, i64>,
}

impl SimModule for ArchivesV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "archives.v1".to_string(),
            slot: Some("archives".to_string()),
            phase: TickPhase::SocietyAndPolitics,
            depends_on: vec!["politics.v1".into()],
            metrics: vec![
                MetricDescriptor {
                    key: "literacy".into(),
                    entity_kind: EntityKind::Region,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
                MetricDescriptor {
                    key: "archive_clarity".into(),
                    entity_kind: EntityKind::Archive,
                    visibility: MetricVisibility::Measured,
                    unit: "ratio".into(),
                    policy_readable: true,
                },
            ],
            symptoms: vec![],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "archive_write".into(),
                    summary: "Write treatise/dossier entry into an owned Archive site".into(),
                },
                OrderVerbSpec {
                    verb: "archive_copy".into(),
                    summary: "Copy an Archive entry to a second Archive site via physical courier".into(),
                },
                OrderVerbSpec {
                    verb: "enact_edict".into(),
                    summary: "Inscribe a mutable Civic Edict on an owned region (name, region?, kind)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec { name: "fund_scribes".into(), arity: 1, summary: "Fund scribal upkeep in region".into() },
                ActionSpec { name: "recopy_archive".into(), arity: 0, summary: "Recopy entries to slow institutional decay".into() },
            ],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "archive_write" => {
                let controls_archive = |a: &Archive, g: &EntityGraph, actor: ActorId| -> bool {
                    g.site_controller.get(&a.site_id).copied().flatten() == Some(actor)
                        || g.region_controller.get(&a.region_id).copied().flatten() == Some(actor)
                };

                let target_archive_id: ArchiveId =
                    if let Some(id) = order.params.get("site").and_then(|v| v.as_entity()) {
                        if ctx.world.graph.site_controller.get(&id).copied().flatten()
                            == Some(order.actor_id)
                        {
                            let Some(aid) = ctx
                                .world
                                .graph
                                .archives
                                .values()
                                .find(|a| a.site_id == id)
                                .map(|a| a.id)
                            else {
                                return Some(OrderOutcome::Rejected {
                                    reason: "site has no archive".into(),
                                });
                            };
                            aid
                        } else if let Some(arc) = ctx.world.graph.archives.get(&id) {
                            if controls_archive(arc, &ctx.world.graph, order.actor_id) {
                                arc.id
                            } else {
                                return Some(OrderOutcome::Rejected {
                                    reason: "actor does not control archive site".into(),
                                });
                            }
                        } else if ctx.world.graph.region_controller.get(&id).copied().flatten()
                            == Some(order.actor_id)
                        {
                            let Some(aid) = ctx
                                .world
                                .graph
                                .archives
                                .values()
                                .find(|a| a.region_id == id)
                                .map(|a| a.id)
                            else {
                                return Some(OrderOutcome::Rejected {
                                    reason: "region has no archive".into(),
                                });
                            };
                            aid
                        } else {
                            return Some(OrderOutcome::Rejected {
                                reason: "actor does not control archive site".into(),
                            });
                        }
                    } else {
                        let cap_rid = ctx.world.graph.actor_capital_region(order.actor_id);
                        let cap_arc = cap_rid.and_then(|cr| {
                            ctx.world
                                .graph
                                .archives
                                .values()
                                .find(|a| {
                                    a.region_id == cr
                                        && controls_archive(a, &ctx.world.graph, order.actor_id)
                                })
                                .map(|a| a.id)
                        });
                        let any_arc = cap_arc.or_else(|| {
                            ctx.world
                                .graph
                                .archives
                                .values()
                                .find(|a| controls_archive(a, &ctx.world.graph, order.actor_id))
                                .map(|a| a.id)
                        });
                        let Some(aid) = any_arc else {
                            return Some(OrderOutcome::Rejected {
                                reason: "actor controls no archive site".into(),
                            });
                        };
                        aid
                    };

                let entry_id = order
                    .params
                    .get("entry_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("entry")
                    .to_string();
                let title = order
                    .params
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Untitled")
                    .chars()
                    .take(48)
                    .collect::<String>();
                let body = order
                    .params
                    .get("body")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .chars()
                    .take(512)
                    .collect::<String>();
                let tags: Vec<String> = order
                    .params
                    .get("tags")
                    .and_then(|v| v.as_str())
                    .map(|s| s.split(',').take(4).map(|x| x.trim().to_string()).collect())
                    .unwrap_or_default();

                let Some(arc) = ctx.world.graph.archives.get_mut(&target_archive_id) else {
                    return Some(OrderOutcome::Rejected { reason: "site has no archive".into() });
                };
                if !arc.entries.contains_key(&entry_id) && arc.entries.len() >= arc.capacity_slots as usize {
                    return Some(OrderOutcome::Rejected { reason: "archive capacity full".into() });
                }
                let aid = arc.id;
                let site_id = arc.site_id;
                arc.entries.insert(
                    entry_id.clone(),
                    ArchiveEntry {
                        entry_id: entry_id.clone(),
                        kind: EntryKind::Treatise,
                        tags,
                        title,
                        body,
                        authored_tick: ctx.tick,
                        last_recopied_tick: ctx.tick,
                        clarity: 1.0,
                        provenance: EntryProvenance::Authored,
                        biography: vec![ProvenanceEvent {
                            tick: ctx.tick,
                            actor: Some(order.actor_id),
                            action: "authored".into(),
                            detail: format!("Inscribed in archive {}", aid),
                        }],
                    },
                );
                ctx.bus.emit(
                    ctx.tick,
                    "archives.v1",
                    EventKind::ArchiveEntryWritten,
                    aid,
                    vec![order.actor_id, site_id],
                    serde_json::json!({ "entry_id": entry_id }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted { note: format!("wrote {entry_id} to archive {aid}") })
            }
            "archive_copy" => {
                let Some(entry_id) = order.params.get("entry_id").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing entry_id".into() });
                };
                let Some(to_site) = order.params.get("to_site").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing to_site".into() });
                };
                let controls_archive = |a: &Archive, g: &EntityGraph, actor: ActorId| -> bool {
                    g.site_controller.get(&a.site_id).copied().flatten() == Some(actor)
                        || g.region_controller.get(&a.region_id).copied().flatten() == Some(actor)
                };
                let found = ctx
                    .world
                    .graph
                    .archives
                    .values()
                    .find(|a| {
                        controls_archive(a, &ctx.world.graph, order.actor_id)
                            && a.entries.contains_key(entry_id)
                    })
                    .and_then(|a| a.entries.get(entry_id).cloned());
                let Some(mut entry) = found else {
                    return Some(OrderOutcome::Rejected { reason: "entry not found in actor archives".into() });
                };
                let dest_meta = ctx
                    .world
                    .graph
                    .archives
                    .values()
                    .find(|a| a.site_id == to_site || a.id == to_site)
                    .map(|a| (a.id, controls_archive(a, &ctx.world.graph, order.actor_id)));
                let Some((dest_aid, owns_dest)) = dest_meta else {
                    return Some(OrderOutcome::Rejected { reason: "destination site has no archive".into() });
                };
                if !owns_dest {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor does not control destination archive site".into(),
                    });
                }
                let Some(dest_arc) = ctx.world.graph.archives.get_mut(&dest_aid) else {
                    return Some(OrderOutcome::Rejected { reason: "destination site has no archive".into() });
                };
                if !dest_arc.entries.contains_key(entry_id)
                    && dest_arc.entries.len() >= dest_arc.capacity_slots as usize
                {
                    return Some(OrderOutcome::Rejected { reason: "destination archive full".into() });
                }
                entry.provenance = EntryProvenance::Copied;
                entry.last_recopied_tick = ctx.tick;
                entry.record_event(
                    ctx.tick,
                    Some(order.actor_id),
                    "copied",
                    format!("Copied to archive {}", dest_aid),
                );
                dest_arc.entries.insert(entry.entry_id.clone(), entry);
                Some(OrderOutcome::Accepted { note: format!("copied {entry_id} to site {to_site}") })
            }
            "enact_edict" => {
                let Some(rid) = order
                    .params
                    .get("region")
                    .and_then(|v| v.as_entity())
                    .or_else(|| ctx.world.graph.actor_capital_region(order.actor_id))
                else {
                    return Some(OrderOutcome::Rejected {
                        reason: "enact_edict requires a valid owned 'region'".into(),
                    });
                };
                if !ctx.world.graph.regions.contains_key(&rid) {
                    return Some(OrderOutcome::Rejected {
                        reason: format!("unknown region {rid} for enact_edict"),
                    });
                }
                if ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                    != Some(order.actor_id)
                {
                    return Some(OrderOutcome::Rejected {
                        reason: "actor must own target region to enact a civic edict".into(),
                    });
                }
                let Some(kind_raw) = order.params.get("kind").and_then(|v| v.as_str()) else {
                    return Some(OrderOutcome::Rejected {
                        reason: "enact_edict requires 'kind' (free_port|salt_tithe|guild_patent|conscription_oath|open_archives)".into(),
                    });
                };
                let Some(kind) = EdictKind::parse(kind_raw) else {
                    return Some(OrderOutcome::Rejected {
                        reason: format!(
                            "unknown edict kind '{kind_raw}' (valid: free_port, salt_tithe, guild_patent, conscription_oath, open_archives)"
                        ),
                    });
                };
                let raw_name = order
                    .params
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| kind.label());
                let name: String = raw_name.chars().take(48).collect();

                // Replace any existing edict of the same kind on the same region, otherwise enforce cap of 4/region
                let mut replaced_id: Option<u32> = None;
                for existing in &mut ctx.world.civic_edicts {
                    if existing.region_id == rid && existing.kind == kind {
                        existing.name = name.clone();
                        existing.actor_id = order.actor_id;
                        existing.enacted_tick = ctx.tick;
                        existing.clarity = 1.0;
                        existing.drifted = false;
                        existing.drift_note.clear();
                        replaced_id = Some(existing.id);
                        break;
                    }
                }
                let edict_id = if let Some(eid) = replaced_id {
                    eid
                } else {
                    let count_in_region = ctx
                        .world
                        .civic_edicts
                        .iter()
                        .filter(|e| e.region_id == rid)
                        .count();
                    if count_in_region >= 4 {
                        return Some(OrderOutcome::Rejected {
                            reason: format!(
                                "region {rid} already holds maximum 4 active civic edicts"
                            ),
                        });
                    }
                    let next_id = ctx
                        .world
                        .civic_edicts
                        .iter()
                        .map(|e| e.id)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1);
                    ctx.world.civic_edicts.push(CivicEdict {
                        id: next_id,
                        name: name.clone(),
                        region_id: rid,
                        actor_id: order.actor_id,
                        kind,
                        enacted_tick: ctx.tick,
                        clarity: 1.0,
                        drifted: false,
                        drift_note: String::new(),
                    });
                    next_id
                };

                let rname = ctx
                    .world
                    .graph
                    .regions
                    .get(&rid)
                    .map(|r| r.name.clone())
                    .unwrap_or_else(|| rid.to_string());
                let summary = format!(
                    "Enacted civic edict #{edict_id} '{name}' ({}) in {rname} ({rid})",
                    kind.label()
                );
                ctx.bus.emit(
                    ctx.tick,
                    "archives.v1",
                    EventKind::ArchiveEntryWritten,
                    rid,
                    vec![order.actor_id],
                    serde_json::json!({
                        "kind": "civic_edict_enacted",
                        "edict_id": edict_id,
                        "edict_kind": kind.code(),
                        "name": name,
                        "region_id": rid,
                        "summary": summary,
                    }),
                    ChronicleTier::Notable,
                );
                Some(OrderOutcome::Accepted { note: summary })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        match action.action_name.as_str() {
            "fund_scribes" => {
                let amt = action.arg_i64(0, "amount").unwrap_or(20);
                *self.scribal_stipend.entry(action.target_entity).or_insert(0) += amt;
                for est in ctx.world.graph.estates.values_mut() {
                    if est.region_id == action.target_entity && est.estate_kind == EstateKind::Scribes {
                        est.loyalty = (est.loyalty + 0.08).min(1.0);
                        est.wealth += amt;
                    }
                }
                true
            }
            "recopy_archive" => {
                if let Some(arc) = ctx.world.graph.archives.get_mut(&action.target_entity) {
                    for e in arc.entries.values_mut() {
                        e.last_recopied_tick = ctx.tick;
                        e.clarity = (e.clarity + 0.12).min(1.0);
                        e.record_event(
                            ctx.tick,
                            Some(action.actor_id),
                            "recopied",
                            "Preserved by scribes before ink blurred",
                        );
                    }
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        // 1. Capture or burn archives on RegionCaptured (check current tick AND previous tick's
        //    later-phase events, e.g., ConflictV2Module CitizenLevy siege conquests).
        let mut captures: Vec<(RegionId, Option<ActorId>)> = ctx
            .bus
            .current_tick_events
            .iter()
            .filter(|e| e.kind == EventKind::RegionCaptured)
            .map(|e| {
                let new_owner = e.payload["new_owner"].as_u64().map(EntityId);
                (e.primary_entity, new_owner)
            })
            .collect();
        if ctx.tick > 0 {
            let prev_tick = ctx.tick - 1;
            let already_captured_prev: BTreeSet<RegionId> = ctx
                .bus
                .history
                .iter()
                .rev()
                .take_while(|e| e.tick >= prev_tick)
                .filter(|e| e.kind == EventKind::ArchiveCaptured)
                .flat_map(|e| e.secondary_entities.iter().copied())
                .collect();
            for e in ctx
                .bus
                .history
                .iter()
                .rev()
                .take_while(|e| e.tick >= prev_tick)
            {
                if e.tick == prev_tick
                    && e.kind == EventKind::RegionCaptured
                    && !already_captured_prev.contains(&e.primary_entity)
                    && !captures.iter().any(|(r, _)| *r == e.primary_entity)
                {
                    let new_owner = e.payload["new_owner"].as_u64().map(EntityId);
                    captures.push((e.primary_entity, new_owner));
                }
            }
        }
        for (rid, new_owner) in captures {
            let aids: Vec<(ArchiveId, SiteId)> = ctx
                .world
                .graph
                .archives
                .values()
                .filter(|a| a.region_id == rid)
                .map(|a| (a.id, a.site_id))
                .collect();
            for (aid, site_id) in aids {
                if let Some(site) = ctx.world.graph.sites.get_mut(&site_id) {
                    push_site_biography(
                        site,
                        ctx.tick,
                        new_owner,
                        "captured",
                        format!("Archive {} seized during capture of region {}", aid, rid),
                    );
                }
                ctx.bus.emit(
                    ctx.tick,
                    "archives.v1",
                    EventKind::ArchiveCaptured,
                    aid,
                    vec![rid],
                    serde_json::json!({ "new_owner": new_owner, "region": rid }),
                    ChronicleTier::Historic,
                );
            }
        }

        // 1b. Phase 4 (A5): Mutable Civic Edicts — gentle modifiers & clarity drift every 24 ticks
        if ctx.tick > 0 && ctx.tick % 24 == 0 && !ctx.world.civic_edicts.is_empty() {
            let edict_count = ctx.world.civic_edicts.len();
            for idx in 0..edict_count {
                let (edict_id, rid, kind, name) = {
                    let e = &ctx.world.civic_edicts[idx];
                    (e.id, e.region_id, e.kind, e.name.clone())
                };
                if let Some(new_owner) = ctx
                    .world
                    .graph
                    .region_controller
                    .get(&rid)
                    .copied()
                    .flatten()
                {
                    ctx.world.civic_edicts[idx].actor_id = new_owner;
                }
                let actor_id = ctx.world.civic_edicts[idx].actor_id;

                let has_stipend = self.scribal_stipend.get(&rid).copied().unwrap_or(0) > 0;
                let loyal_scribes = ctx.world.graph.estates.values().any(|est| {
                    est.region_id == rid
                        && est.estate_kind == EstateKind::Scribes
                        && est.loyalty >= 0.60
                        && est.unrest <= 0.45
                });
                let strong_archive = ctx
                    .world
                    .region_literacy
                    .get(&rid)
                    .copied()
                    .unwrap_or(0.30)
                    >= 0.55
                    && ctx.world.graph.archives.values().any(|a| {
                        a.region_id == rid
                            && !a.entries.is_empty()
                            && (a.entries.values().map(|e| e.clarity).sum::<f64>()
                                / a.entries.len() as f64)
                                >= 0.65
                    });
                let has_upkeep = has_stipend || loyal_scribes || strong_archive;

                let was_drifted = ctx.world.civic_edicts[idx].drifted;
                if has_upkeep {
                    if !was_drifted {
                        let next_c = ((ctx.world.civic_edicts[idx].clarity + 0.02).min(1.0) * 100.0)
                            .round()
                            / 100.0;
                        ctx.world.civic_edicts[idx].clarity = next_c;
                    }
                } else {
                    let next_c = ((ctx.world.civic_edicts[idx].clarity - 0.08).max(0.10) * 100.0)
                        .round()
                        / 100.0;
                    ctx.world.civic_edicts[idx].clarity = next_c;
                }

                let cur_clarity = ctx.world.civic_edicts[idx].clarity;
                if cur_clarity < 0.55 && !ctx.world.civic_edicts[idx].drifted {
                    let drift_note = match kind {
                        EdictKind::FreePort => {
                            "Harbor factors reinterpreted free-port exemptions into a closed customs cartel"
                        }
                        EdictKind::SaltTithe => {
                            "Tax farmers stretched the salt tithe clauses into arbitrary hearth levies"
                        }
                        EdictKind::GuildPatent => {
                            "Local scribes reinterpreted charter clauses into hereditary guild privilege"
                        }
                        EdictKind::ConscriptionOath => {
                            "Garrison captains twisted the muster oath into permanent corvee service"
                        }
                        EdictKind::OpenArchives => {
                            "Archivists quietly redacted public rolls into fee-gated patronage ledgers"
                        }
                    };
                    ctx.world.civic_edicts[idx].drifted = true;
                    ctx.world.civic_edicts[idx].drift_note = drift_note.to_string();

                    let rname = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| rid.to_string());
                    ctx.bus.emit(
                        ctx.tick,
                        "archives.v1",
                        EventKind::ArchiveEntryDecayed,
                        rid,
                        vec![actor_id],
                        serde_json::json!({
                            "kind": "civic_edict_drifted",
                            "edict_id": edict_id,
                            "edict_kind": kind.code(),
                            "name": name,
                            "clarity": cur_clarity,
                            "drift_note": drift_note,
                            "summary": format!(
                                "Civic edict '{name}' in {rname} drifted (clarity={cur_clarity:.2}): {drift_note}"
                            ),
                        }),
                        ChronicleTier::Notable,
                    );
                }

                // Apply gentle, coin-conserving regional modifiers while edict remains intact
                if !ctx.world.civic_edicts[idx].drifted {
                    match kind {
                        EdictKind::FreePort => {
                            let touching_routes: BTreeSet<RouteId> = ctx
                                .world
                                .graph
                                .routes
                                .values()
                                .filter(|r| r.from_region == rid || r.to_region == rid)
                                .map(|r| r.id)
                                .collect();
                            for ((route_id, _res), tariff) in ctx.world.route_tariffs.iter_mut() {
                                if touching_routes.contains(route_id) && *tariff > 0.0 {
                                    *tariff = ((*tariff - 0.01).max(0.0) * 100.0).round() / 100.0;
                                }
                            }
                            for est in ctx.world.graph.estates.values_mut() {
                                if est.region_id == rid && est.estate_kind == EstateKind::WaterGuild
                                {
                                    est.loyalty = (est.loyalty + 0.01).min(1.0);
                                }
                            }
                        }
                        EdictKind::SaltTithe => {
                            let tax = ctx.world.region_taxes.entry(rid).or_insert(0.15);
                            if *tax < 0.35 {
                                *tax = ((*tax + 0.005).min(0.35) * 1000.0).round() / 1000.0;
                            }
                        }
                        EdictKind::GuildPatent => {
                            let lit = ctx.world.region_literacy.entry(rid).or_insert(0.35);
                            *lit = (*lit + 0.005).min(0.95);
                            for est in ctx.world.graph.estates.values_mut() {
                                if est.region_id == rid
                                    && matches!(
                                        est.estate_kind,
                                        EstateKind::WaterGuild | EstateKind::Scribes
                                    )
                                {
                                    est.loyalty = (est.loyalty + 0.01).min(1.0);
                                }
                            }
                        }
                        EdictKind::ConscriptionOath => {
                            for est in ctx.world.graph.estates.values_mut() {
                                if est.region_id == rid && est.estate_kind == EstateKind::IronLevy {
                                    est.loyalty = (est.loyalty + 0.01).min(1.0);
                                }
                            }
                            for lv in &mut ctx.world.levies {
                                if lv.home_region_id == rid
                                    && lv.status != LevyStatus::Demobilized
                                {
                                    lv.morale = lv.morale.saturating_add(1).min(100);
                                }
                            }
                        }
                        EdictKind::OpenArchives => {
                            let lit = ctx.world.region_literacy.entry(rid).or_insert(0.35);
                            *lit = (*lit + 0.01).min(0.95);
                            for arc in ctx.world.graph.archives.values_mut() {
                                if arc.region_id == rid {
                                    for entry in arc.entries.values_mut() {
                                        entry.clarity = (entry.clarity + 0.03).min(1.0);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 2. Seasonal literacy update, institutional clarity decay, and zealot burning
        if ctx.tick % 30 != 0 {
            return;
        }

        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in rids {
            let stipend = self.scribal_stipend.remove(&rid).unwrap_or(0);
            let scribes = ctx
                .world
                .graph
                .estates
                .values()
                .find(|e| e.region_id == rid && e.estate_kind == EstateKind::Scribes)
                .cloned();
            let clergy_unrest = ctx
                .world
                .graph
                .estates
                .values()
                .find(|e| e.region_id == rid && e.estate_kind == EstateKind::SporeClergy)
                .map(|e| e.unrest)
                .unwrap_or(0.0);

            let lit = ctx.world.region_literacy.entry(rid).or_insert(0.35);
            if let Some(s) = &scribes {
                if stipend > 0 || s.loyalty > 0.65 {
                    *lit = (*lit + 0.02).min(0.95);
                } else if s.loyalty < 0.48 || s.unrest > 0.55 {
                    *lit = (*lit - 0.03).max(0.08);
                }
            }

            // Decay entries in poorly funded / unstable archives (halved if ProtectsArchives sect has >= 30 POPs)
            let protected_by_sect = ctx
                .world
                .graph
                .region_primary_site(rid)
                .and_then(|sid| ctx.world.pops.get(&sid))
                .map(|cohorts| {
                    let adherents: i64 = cohorts
                        .iter()
                        .filter(|c| {
                            ctx.world
                                .sects
                                .get(&c.creed)
                                .map(|s| s.tenets.contains(&SectTenet::ProtectsArchives))
                                .unwrap_or(false)
                        })
                        .map(|c| c.size.max(0))
                        .sum();
                    adherents >= 30
                })
                .unwrap_or(false);
            let clarity_decay = if protected_by_sect { 0.05 } else { 0.10 };
            let poor_upkeep = stipend == 0 && scribes.as_ref().map(|s| s.loyalty < 0.58).unwrap_or(true);
            let aids: Vec<ArchiveId> = ctx
                .world
                .graph
                .archives
                .values()
                .filter(|a| a.region_id == rid)
                .map(|a| a.id)
                .collect();
            for aid in aids {
                let mut burned_info: Option<(SiteId, String)> = None;
                if let Some(arc) = ctx.world.graph.archives.get_mut(&aid) {
                    if poor_upkeep {
                        for entry in arc.entries.values_mut() {
                            if ctx.tick.saturating_sub(entry.last_recopied_tick) >= 30 {
                                let prev = entry.clarity;
                                let next = (prev - clarity_decay).max(0.10);
                                entry.clarity = next;
                                let crossed_threshold = (prev > 0.75 && next <= 0.75 + 1e-6)
                                    || (prev > 0.50 && next <= 0.50 + 1e-6)
                                    || (prev > 0.25 && next <= 0.25 + 1e-6)
                                    || (prev > 0.10 + 1e-6 && next <= 0.10 + 1e-6);
                                if next < prev - 1e-6 && crossed_threshold {
                                    ctx.bus.emit(
                                        ctx.tick,
                                        "archives.v1",
                                        EventKind::ArchiveEntryDecayed,
                                        aid,
                                        vec![rid],
                                        serde_json::json!({ "entry_id": entry.entry_id, "clarity": entry.clarity }),
                                        ChronicleTier::Minor,
                                    );
                                }
                            }
                        }
                    }

                    // Extreme clerical unrest burns an unguarded flammable parchment treatise
                    // (etched alloy Codex-Chips survive archive fires and must be stolen, not burned).
                    if clergy_unrest > 0.72 && arc.entries.len() > 1 {
                        if let Some(victim_key) = arc
                            .entries
                            .iter()
                            .find(|(k, e)| !k.starts_with("charter_") && e.kind != EntryKind::CodexChip)
                            .map(|(k, _)| k.clone())
                        {
                            arc.entries.remove(&victim_key);
                            burned_info = Some((arc.site_id, victim_key.clone()));
                            ctx.bus.emit(
                                ctx.tick,
                                "archives.v1",
                                EventKind::ArchiveBurned,
                                aid,
                                vec![rid],
                                serde_json::json!({ "entry_id": victim_key, "reason": "zealot_purge" }),
                                ChronicleTier::Historic,
                            );
                        }
                    }
                }
                if let Some((site_id, victim_key)) = burned_info {
                    let site_name = ctx
                        .world
                        .graph
                        .sites
                        .get(&site_id)
                        .map(|s| s.name.clone())
                        .unwrap_or_else(|| site_id.to_string());
                    if let Some(site) = ctx.world.graph.sites.get_mut(&site_id) {
                        push_site_biography(
                            site,
                            ctx.tick,
                            None,
                            "burned",
                            format!("Zealots burned treatise '{}' in archive {}", victim_key, aid),
                        );
                    }
                    let already_scarred = ctx
                        .world
                        .graph
                        .regions
                        .get(&rid)
                        .map(|r| r.scars.iter().any(|s| s.kind == WorldScarKind::ScorchedScriptorium))
                        .unwrap_or(true);
                    if !already_scarred {
                        let summary = format!(
                            "Zealot purge scorched scriptorium {} leaving charred stacks and lost lore",
                            site_name
                        );
                        if let Some(region) = ctx.world.graph.regions.get_mut(&rid) {
                            region.scars.push(WorldScar {
                                kind: WorldScarKind::ScorchedScriptorium,
                                formed_tick: ctx.tick,
                                summary: summary.clone(),
                            });
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "archives.v1",
                            EventKind::WorldScarFormed,
                            rid,
                            vec![site_id],
                            serde_json::json!({
                                "scar": WorldScarKind::ScorchedScriptorium.as_str(),
                                "summary": summary,
                            }),
                            ChronicleTier::Historic,
                        );
                    }
                }
            }
        }
    }

    fn publish_truth(&self, world: &mut WorldState) {
        for (&rid, &lit) in &world.region_literacy {
            world.truth.set_measured(rid, "literacy", FieldValue::Float(lit));
        }
        let archives: Vec<(ArchiveId, f64)> = world
            .graph
            .archives
            .values()
            .map(|a| {
                let avg = if a.entries.is_empty() {
                    1.0
                } else {
                    a.entries.values().map(|e| e.clarity).sum::<f64>() / a.entries.len() as f64
                };
                (a.id, avg)
            })
            .collect();
        for (aid, clarity) in archives {
            world.truth.set_measured(aid, "archive_clarity", FieldValue::Float(clarity));
        }
    }

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap()
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn push_site_biography(
    site: &mut Site,
    tick: u64,
    actor: Option<ActorId>,
    action: &str,
    detail: String,
) {
    site.biography.push(ProvenanceEvent {
        tick,
        actor,
        action: action.to_string(),
        detail,
    });
    if site.biography.len() > 12 {
        let excess = site.biography.len() - 12;
        site.biography.drain(0..excess);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_decay_stops_emitting_events_at_floor_and_rejects_foreign_copy() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("archives_decay_floor_test", 94101, &cfg);

        // Keep only a single entry in the first archive and mark scribes poorly funded
        let first_aid = *w
            .graph
            .archives
            .keys()
            .next()
            .expect("expected at least one archive");
        let first_rid = w.graph.archives[&first_aid].region_id;
        let first_owner = w
            .graph
            .site_controller
            .get(&w.graph.archives[&first_aid].site_id)
            .copied()
            .flatten()
            .expect("expected owned archive");
        let rival_site = w
            .graph
            .archives
            .values()
            .find(|a| {
                w.graph.site_controller.get(&a.site_id).copied().flatten() != Some(first_owner)
            })
            .map(|a| a.site_id)
            .expect("expected a rival archive site");

        // Retain only the first archive and the rival archive so decay events belong solely to our test entries
        w.graph.archives.retain(|&aid, arc| aid == first_aid || arc.site_id == rival_site);
        if let Some(arc) = w.graph.archives.get_mut(&first_aid) {
            let first_entry = arc.entries.values().next().cloned().expect("expected charter");
            arc.entries.clear();
            arc.entries.insert(first_entry.entry_id.clone(), first_entry);
        }
        for est in w.graph.estates.values_mut() {
            if est.region_id == first_rid && est.estate_kind == EstateKind::Scribes {
                est.loyalty = 0.25;
            }
        }

        let mut engine = SimEngine::new(w, b, vec![Box::new(ArchivesV1::default())]);

        // Test archive_copy rejects foreign destination
        let entry_id = engine.world.graph.archives[&first_aid]
            .entries
            .keys()
            .next()
            .cloned()
            .unwrap();
        let mut copy_params = BTreeMap::new();
        copy_params.insert("entry_id".into(), FieldValue::Text(entry_id.clone()));
        copy_params.insert("to_site".into(), FieldValue::Entity(rival_site));
        engine.submit_order(first_owner, "archive_copy", copy_params);
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.payload["verb"] == "archive_copy"
                    && e.primary_entity == first_owner
            }),
            "expected archive_copy to rival archive rejected"
        );

        // Step 600 ticks: entry decays from 1.0 -> 0.10 by tick 270, then stays at 0.10 with zero further events
        engine.step_n(600);
        let clarity_after = engine.world.graph.archives[&first_aid].entries[&entry_id].clarity;
        assert!(
            (clarity_after - 0.10).abs() < 1e-6,
            "expected clarity floored at 0.10, got {clarity_after}"
        );
        let decay_events: Vec<&WorldEvent> = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::ArchiveEntryDecayed && e.primary_entity == first_aid)
            .collect();
        assert!(
            !decay_events.is_empty() && decay_events.len() <= 4,
            "expected 1..=4 threshold-crossing ArchiveEntryDecayed events, got {}",
            decay_events.len()
        );
        let after_300_events = decay_events.iter().filter(|e| e.tick > 300).count();
        assert_eq!(
            after_300_events, 0,
            "expected zero ArchiveEntryDecayed floor-spam events after reaching 0.10 clarity"
        );
    }

    #[test]
    fn v40_civic_edict_drifts_when_clarity_drops_below_threshold() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("v40_civic_edict_drift_test", 94003, &cfg);

        let aid = w
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = w
            .graph
            .actor_capital_region(aid)
            .expect("expected capital region");

        // Ensure scribes & archive upkeep are weak so edict clarity erodes
        w.region_literacy.insert(rid, 0.25);
        for est in w.graph.estates.values_mut() {
            if est.region_id == rid && est.estate_kind == EstateKind::Scribes {
                est.loyalty = 0.25;
                est.unrest = 0.60;
            }
        }

        let mut engine = SimEngine::new(w, b, vec![Box::new(ArchivesV1::default())]);

        let mut params = BTreeMap::new();
        params.insert("name".into(), FieldValue::Text("Salt Wharf Charter".into()));
        params.insert("region".into(), FieldValue::Entity(rid));
        params.insert("kind".into(), FieldValue::Text("guild_patent".into()));
        engine.submit_order(aid, "enact_edict", params);
        engine.step_n(1);

        assert_eq!(engine.world.civic_edicts.len(), 1);
        assert!(!engine.world.civic_edicts[0].drifted);
        assert!((engine.world.civic_edicts[0].clarity - 1.0).abs() < 1e-6);

        // Step across 6 x 24-tick cycles (144 ticks): clarity drops 1.0 -> 0.52 (< 0.55) and drifts
        engine.step_n(144);
        let edict = &engine.world.civic_edicts[0];
        assert!(
            edict.clarity < 0.55,
            "expected edict clarity < 0.55 after neglected upkeep, got {}",
            edict.clarity
        );
        assert!(
            edict.drifted,
            "expected edict to mark drifted = true below 0.55 clarity"
        );
        assert!(
            !edict.drift_note.is_empty(),
            "expected historical drift_note populated on edict drift"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ArchiveEntryDecayed
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "civic_edict_drifted"
            }),
            "expected Notable civic_edict_drifted event"
        );
    }
}
