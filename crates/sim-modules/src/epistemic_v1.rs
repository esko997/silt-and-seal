use policy_dsl::PolicyAction;
use protocol::*;
use rand::Rng;
use serde::{Deserialize, Serialize};
use sim_core::*;
use std::collections::{BTreeMap, BTreeSet};

/// Active incentive-driven cover-up carried by an official until audited or purged.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveCoverup {
    pub perpetrator: EntityId,
    pub motive: DeceptionMotive,
    pub cumulative_delta: f64,
    pub override_value: Option<FieldValue>,
    pub tick_committed: u64,
    pub summary: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct EpistemicV1 {
    pub last_dispatch_tick: BTreeMap<RegionId, u64>,
    /// `(target_actor_id, entity_id, field) -> ActiveCoverup`
    #[serde(with = "protocol::vec_map")]
    pub active_coverups: BTreeMap<(ActorId, EntityId, String), ActiveCoverup>,
    /// Pending structured bureaucratic payloads carried by physical Couriers.
    pub bureau_snapshots: BTreeMap<CourierId, BureauDispatch>,
    /// Per-spy cooldown tick for `copy_archive` operations (40-tick cooldown).
    #[serde(default)]
    pub last_spy_copy_tick: BTreeMap<EntityId, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BureauDispatch {
    pub region_id: RegionId,
    pub observed_tick: u64,
    pub source: InfoSource,
    pub fields: BTreeMap<String, BeliefRecord>,
    pub symptoms: Vec<String>,
}

impl SimModule for EpistemicV1 {
    fn schema(&self) -> ModuleSchema {
        ModuleSchema {
            id: "epistemic.v1".to_string(),
            slot: Some("epistemic".to_string()),
            phase: TickPhase::EpistemicAndComms,
            depends_on: vec!["politics.v1".into(), "archives.v1".into()],
            metrics: vec![MetricDescriptor {
                key: "manifest_gap".into(),
                entity_kind: EntityKind::Region,
                visibility: MetricVisibility::Measured,
                unit: "ratio".into(),
                policy_readable: true,
            }],
            symptoms: vec![
                SymptomDescriptor {
                    token: "sym:granary_thin".into(),
                    gloss: "Visiting crew noted emptier bins than ledgers".into(),
                },
                SymptomDescriptor {
                    token: "sym:seal_remelted".into(),
                    gloss: "Wax seal shows signs of reheating".into(),
                },
            ],
            order_verbs: vec![
                OrderVerbSpec {
                    verb: "audit".into(),
                    summary: "Dispatch physical Auditor from capital to region".into(),
                },
                OrderVerbSpec {
                    verb: "send_courier".into(),
                    summary: "Send physical pure-prose diplomatic courier (to_actor, subject, body, attach_entry?)".into(),
                },
                OrderVerbSpec {
                    verb: "spy".into(),
                    summary: "Deploy spy operative (region, mode=watch_route|embed|copy_archive)".into(),
                },
            ],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec { name: "dispatch_auditor".into(), arity: 0, summary: "Dispatch physical auditor to region".into() },
                ActionSpec { name: "set_report_interval".into(), arity: 1, summary: "Set provincial courier cadence".into() },
                ActionSpec { name: "inspect_couriers".into(), arity: 1, summary: "Set border route courier inspection probability".into() },
            ],
        }
    }

    fn init_legends(&mut self, _ctx: &mut LegendsCtx) {}

    fn handle_order(&mut self, order: &Order, ctx: &mut OrderCtx) -> Option<OrderOutcome> {
        match order.verb.as_str() {
            "audit" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing region id".into() });
                };
                match spawn_auditor(order.actor_id, rid, ctx.tick, ctx.world, ctx.bus) {
                    Ok(oid) => Some(OrderOutcome::Accepted { note: format!("auditor {oid} dispatched to {rid}") }),
                    Err(e) => Some(OrderOutcome::Rejected { reason: e }),
                }
            }
            "send_courier" => {
                let Some(to_actor) = order.params.get("to_actor").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing to_actor".into() });
                };
                let subject = order.params.get("subject").and_then(|v| v.as_str()).unwrap_or("Missive").to_string();
                let body = order.params.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let attach_id = order.params.get("attach_entry").and_then(|v| v.as_str());

                let Some(from_r) = ctx.world.graph.actor_capital_region(order.actor_id)
                    .or_else(|| ctx.world.graph.actor_regions(order.actor_id).first().copied())
                    .or_else(|| ctx.world.graph.regions.keys().next().copied())
                else {
                    return Some(OrderOutcome::Rejected { reason: "no origin region".into() });
                };
                let Some(to_r) = ctx.world.graph.actor_capital_region(to_actor)
                    .or_else(|| ctx.world.graph.actor_regions(to_actor).first().copied())
                else {
                    return Some(OrderOutcome::Rejected { reason: "recipient has no reachable capital".into() });
                };
                let (init_location, path, overland, overland_ticks) =
                    if let Some(p) = ctx.world.graph.shortest_path(from_r, to_r) {
                        (EntityLocation::InRegion { region_id: from_r }, p, false, 0u32)
                    } else if ctx.world.actor_knows_actor(order.actor_id, to_actor) {
                        let dist: f64 = match (
                            ctx.world.worldmap.settlement_anchor(from_r),
                            ctx.world.worldmap.settlement_anchor(to_r),
                        ) {
                            (Some(a), Some(b)) => {
                                let dx = (a.x as f64) - (b.x as f64);
                                let dy = (a.y as f64) - (b.y as f64);
                                (dx * dx + dy * dy).sqrt()
                            }
                            _ => match (
                                ctx.world.graph.regions.get(&from_r),
                                ctx.world.graph.regions.get(&to_r),
                            ) {
                                (Some(a), Some(b)) => {
                                    let dx = (a.coords.0 - b.coords.0) as f64;
                                    let dy = (a.coords.1 - b.coords.1) as f64;
                                    (dx * dx + dy * dy).sqrt()
                                }
                                _ => 120.0,
                            },
                        };
                        let travel_ticks = (dist / 24.0).ceil().clamp(3.0, 14.0) as u32;
                        // LogisticsV1 advances fast_runner couriers by step=2 per tick,
                        // so total = travel_ticks * 2 arrives in exactly `travel_ticks` ticks.
                        (
                            EntityLocation::OnRoute {
                                route_id: EntityId(0),
                                from: from_r,
                                to: to_r,
                                progress: 0,
                                total: travel_ticks.saturating_mul(2),
                            },
                            Vec::new(),
                            true,
                            travel_ticks,
                        )
                    } else {
                        return Some(OrderOutcome::Rejected {
                            reason: "no route path to recipient (first contact required for overland courier)".into(),
                        });
                    };

                let attached_treatise = attach_id.and_then(|eid| {
                    ctx.world
                        .graph
                        .archives
                        .values()
                        .find(|a| {
                            (ctx.world.graph.site_controller.get(&a.site_id).copied().flatten() == Some(order.actor_id)
                                || ctx.world.graph.region_controller.get(&a.region_id).copied().flatten() == Some(order.actor_id))
                                && a.entries.contains_key(eid)
                        })
                        .and_then(|a| a.entries.get(eid).cloned())
                });

                let cid = ctx.world.graph.alloc_id();
                let pid = ctx.world.graph.alloc_id();
                ctx.world.graph.couriers.insert(
                    cid,
                    Courier {
                        id: cid,
                        location: init_location,
                        path,
                        stealth: 0.45,
                        payload: CourierPayload {
                            payload_id: pid,
                            true_sender: order.actor_id,
                            claimed_sender: order.actor_id,
                            intended_recipient: to_actor,
                            subject,
                            body,
                            attached_treatise,
                            tampered: false,
                            original_body: None,
                            seal_integrity: SealState::Intact,
                            dispatched_tick: ctx.tick,
                        },
                        active: true,
                        is_bureaucratic: false,
                        bureau_region_id: None,
                    },
                );
                ctx.bus.emit(
                    ctx.tick,
                    "epistemic.v1",
                    EventKind::DispatchSent,
                    cid,
                    vec![order.actor_id, to_actor],
                    serde_json::json!({
                        "from": order.actor_id,
                        "to": to_actor,
                        "diplomatic": true,
                        "overland": overland,
                        "travel_ticks": overland_ticks,
                    }),
                    ChronicleTier::Minor,
                );
                Some(OrderOutcome::Accepted {
                    note: if overland {
                        format!("overland courier {cid} dispatched to {to_actor} ({overland_ticks}t)")
                    } else {
                        format!("courier {cid} dispatched to {to_actor}")
                    },
                })
            }
            "spy" => {
                let Some(rid) = order.params.get("region").and_then(|v| v.as_entity()) else {
                    return Some(OrderOutcome::Rejected { reason: "missing target region".into() });
                };
                let mode = order.params.get("mode").and_then(|v| v.as_str()).unwrap_or("watch_route").to_string();
                let Some(from_r) = ctx.world.graph.actor_capital_region(order.actor_id)
                    .or_else(|| ctx.world.graph.regions.keys().next().copied())
                else {
                    return Some(OrderOutcome::Rejected { reason: "no origin".into() });
                };
                let Some(path) = ctx.world.graph.shortest_path(from_r, rid) else {
                    return Some(OrderOutcome::Rejected { reason: "unreachable target".into() });
                };
                let oid = ctx.world.graph.alloc_id();
                ctx.world.graph.operatives.insert(
                    oid,
                    Operative {
                        id: oid,
                        owner_actor_id: order.actor_id,
                        kind: OperativeKind::Spy,
                        location: EntityLocation::InRegion { region_id: from_r },
                        path,
                        target_region_id: rid,
                        skill: 0.65,
                        active: true,
                        spy_mode: Some(mode.clone()),
                    },
                );
                Some(OrderOutcome::Accepted { note: format!("spy {oid} deployed to {rid} ({mode})") })
            }
            _ => None,
        }
    }

    fn apply_policy_action(&mut self, action: &PolicyAction, ctx: &mut PolicyCtx) -> bool {
        match action.action_name.as_str() {
            "dispatch_auditor" => {
                spawn_auditor(action.actor_id, action.target_entity, ctx.tick, ctx.world, ctx.bus).is_ok()
            }
            "set_report_interval" => {
                if let Some(iv) = action.arg_i64(0, "ticks") {
                    ctx.world.report_intervals.insert(action.target_entity, iv.clamp(4, 30) as u64);
                    return true;
                }
                false
            }
            "inspect_couriers" => {
                if let Some(rate) = action.arg_f64(0, "rate") {
                    ctx.world.route_inspections.insert(action.target_entity, rate.clamp(0.0, 1.0));
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    fn tick(&mut self, ctx: &mut TickCtx) {
        // 1. Absorb newly emitted incentive-driven DeceptionIntents from this tick
        for intent in ctx.bus.deception_intents.clone() {
            let key = (intent.target_actor_id, intent.entity_id, intent.field.clone());
            let entry = self.active_coverups.entry(key).or_insert(ActiveCoverup {
                perpetrator: intent.perpetrator,
                motive: intent.motive,
                cumulative_delta: 0.0,
                override_value: None,
                tick_committed: intent.tick,
                summary: intent.summary.clone(),
            });
            if let Some(d) = intent.delta_add {
                entry.cumulative_delta += d;
            }
            if intent.override_value.is_some() {
                entry.override_value = intent.override_value;
            }
            entry.tick_committed = intent.tick;
            entry.summary = intent.summary;
        }

        // 2. Live unmediated capital vision + own active Armies/Caravans at friendly sites
        let actor_ids: Vec<ActorId> = ctx.world.graph.actors.keys().copied().collect();
        for aid in &actor_ids {
            if let Some(cap_r) = ctx.world.graph.actor_capital_region(*aid) {
                sync_direct_truth_to_ledger(ctx.world, *aid, cap_r, EntityKind::Region, ctx.tick, InfoSource::DirectCapital, AuditStatus::Audited);
            }
        }

        // 3. Periodic Bureaucratic Couriers from non-capital provinces
        let rids: Vec<RegionId> = ctx.world.graph.regions.keys().copied().collect();
        for rid in rids {
            let Some(owner) = ctx.world.graph.region_controller.get(&rid).copied().flatten() else {
                continue;
            };
            let Some(cap_r) = ctx.world.graph.actor_capital_region(owner) else {
                continue;
            };
            if rid == cap_r {
                continue;
            }
            let interval = ctx.world.report_intervals.get(&rid).copied().unwrap_or(12);
            let last = self.last_dispatch_tick.get(&rid).copied().unwrap_or(0);
            if ctx.tick.saturating_sub(last) < interval {
                continue;
            }
            self.last_dispatch_tick.insert(rid, ctx.tick);

            let gov_id = ctx.world.graph.office_assignment.get(&(rid, OfficeKind::Governor)).copied();
            let source = gov_id.map(InfoSource::OfficialReport).unwrap_or(InfoSource::LegendsInit);

            let mut fields = BTreeMap::new();
            let mut symptoms = Vec::new();
            if let Some(tdata) = ctx.world.truth.entities.get(&rid) {
                for (k, true_val) in &tdata.measured {
                    // Check if a modeled incentive-driven cover-up exists for this exact field!
                    let (reported_val, trace) = if let Some(cu) = self.active_coverups.get(&(owner, rid, k.clone())) {
                        let rep = if let Some(ov) = &cu.override_value {
                            ov.clone()
                        } else if let Some(f) = true_val.as_f64() {
                            match true_val {
                                FieldValue::Int(_) => FieldValue::Int((f + cu.cumulative_delta).round() as i64),
                                _ => FieldValue::Float(f + cu.cumulative_delta),
                            }
                        } else {
                            true_val.clone()
                        };
                        let tr = DeceptionTrace {
                            perpetrator: cu.perpetrator,
                            motive: cu.motive,
                            true_value_at_obs: true_val.clone(),
                            reported_value: rep.clone(),
                            tick_committed: cu.tick_committed,
                            summary: cu.summary.clone(),
                        };
                        (rep, Some(tr))
                    } else {
                        // Honest official: exact ground truth!
                        (true_val.clone(), None)
                    };

                    fields.insert(
                        k.clone(),
                        BeliefRecord {
                            value: reported_val,
                            observed_tick: ctx.tick,
                            received_tick: ctx.tick,
                            source: source.clone(),
                            audit_status: AuditStatus::Official,
                            deception_trace: trace,
                        },
                    );
                }

                // Suppress conspiracy symptoms if governor is actively concealing a plot
                let concealing_plot = self.active_coverups.get(&(owner, rid, "heresy_pressure".into())).is_some();
                for sym in &tdata.symptoms {
                    if concealing_plot && (sym == "sym:banner_restless" || sym == "sym:whispered_creed") {
                        continue;
                    }
                    symptoms.push(sym.clone());
                }
            }

            if let Some(path) = ctx.world.graph.shortest_path(rid, cap_r) {
                let cid = ctx.world.graph.alloc_id();
                let pid = ctx.world.graph.alloc_id();
                ctx.world.graph.couriers.insert(
                    cid,
                    Courier {
                        id: cid,
                        location: EntityLocation::InRegion { region_id: rid },
                        path,
                        stealth: 0.35,
                        payload: CourierPayload {
                            payload_id: pid,
                            true_sender: owner,
                            claimed_sender: owner,
                            intended_recipient: owner,
                            subject: format!("Provincial Ledger: {rid}"),
                            body: String::new(),
                            attached_treatise: None,
                            tampered: false,
                            original_body: None,
                            seal_integrity: SealState::Intact,
                            dispatched_tick: ctx.tick,
                        },
                        active: true,
                        is_bureaucratic: true,
                        bureau_region_id: Some(rid),
                    },
                );
                self.bureau_snapshots.insert(
                    cid,
                    BureauDispatch {
                        region_id: rid,
                        observed_tick: ctx.tick,
                        source,
                        fields,
                        symptoms,
                    },
                );
            }
        }

        // 4. Cross-Source Contradiction Detection from Honest Caravan Receipts!
        let arrivals: Vec<(EntityId, ActorId, RegionId, i64)> = ctx
            .bus
            .current_tick_events
            .iter()
            .filter(|e| e.kind == EventKind::CaravanArrived)
            .filter_map(|e| {
                Some((
                    e.primary_entity,
                    EntityId(e.payload["owner"].as_u64()?),
                    EntityId(e.payload["dest_region"].as_u64()?),
                    e.payload["pre_delivery_granary_food"].as_i64()?,
                ))
            })
            .collect();
        for (car_id, owner, dest_r, obs_food) in arrivals {
            let has_coverup = self
                .active_coverups
                .contains_key(&(owner, dest_r, "stocks.food".to_string()));
            if let Some(ledger) = ctx.world.ledgers.get_mut(&owner) {
                let official_opt = ledger.get_field(dest_r, "stocks.food").and_then(|r| {
                    r.value
                        .as_i64()
                        .map(|val| (val, r.deception_trace.is_some()))
                });
                if let Some((official_food, has_trace)) = official_opt {
                    let abs_gap = (official_food - obs_food).abs();
                    let denom = official_food.max(obs_food).max(1) as f64;
                    let gap = (abs_gap as f64) / denom;
                    // Routine courier-transit food drift (<25% relative OR <80 absolute when no DeceptionTrace)
                    // does not trigger false ContradictionDetected spam against honest governors.
                    let triggers = if has_trace || has_coverup {
                        gap > 0.15
                    } else {
                        gap >= 0.25 && abs_gap >= 80
                    };
                    if triggers {
                        if let Some(ent) = ledger.entities.get_mut(&dest_r) {
                            if let Some(rec) = ent.fields.get_mut("stocks.food") {
                                rec.audit_status = AuditStatus::Contradicted;
                            }
                            ent.fields.insert(
                                "manifest_gap".into(),
                                BeliefRecord {
                                    value: FieldValue::Float(gap),
                                    observed_tick: ctx.tick,
                                    received_tick: ctx.tick,
                                    source: InfoSource::CaravanReceipt(car_id),
                                    audit_status: AuditStatus::FieldSighting,
                                    deception_trace: None,
                                },
                            );
                            ent.symptoms.insert(
                                "sym:granary_thin".into(),
                                SymptomBelief {
                                    token: "sym:granary_thin".into(),
                                    observed_tick: ctx.tick,
                                    source: InfoSource::CaravanReceipt(car_id),
                                },
                            );
                        }
                        ledger.contradictions.push(ContradictionFlag {
                            entity_id: dest_r,
                            field: "stocks.food".into(),
                            official_value: FieldValue::Int(official_food),
                            conflicting_value: FieldValue::Int(obs_food),
                            conflicting_source: InfoSource::CaravanReceipt(car_id),
                            gap_ratio: gap,
                            detected_tick: ctx.tick,
                        });
                        ctx.bus.emit(
                            ctx.tick,
                            "epistemic.v1",
                            EventKind::ContradictionDetected,
                            dest_r,
                            vec![owner, car_id],
                            serde_json::json!({ "official": official_food, "caravan_saw": obs_food, "gap": gap }),
                            ChronicleTier::Notable,
                        );
                    }
                }
            }
        }

        // 5. Spy Interception & Courier Delivery
        let active_spies: Vec<(EntityId, ActorId, RegionId, f64, Option<String>)> = ctx
            .world
            .graph
            .operatives
            .values()
            .filter(|o| o.active && o.kind == OperativeKind::Spy && o.path.is_empty())
            .map(|o| (o.id, o.owner_actor_id, o.target_region_id, o.skill, o.spy_mode.clone()))
            .collect();

        let cids: Vec<CourierId> = ctx.world.graph.couriers.keys().copied().collect();
        for cid in cids {
            let Some(c) = ctx.world.graph.couriers.get(&cid).cloned() else { continue };
            if !c.active {
                continue;
            }
            let cur_r = c.location.current_region();

            // Check watch_route spy interception & border route_inspections on diplomatic couriers
            if !c.is_bureaucratic {
                for (spy_id, spy_owner, spy_r, skill, mode) in &active_spies {
                    if mode.as_deref() != Some("watch_route") {
                        continue;
                    }
                    if *spy_r == cur_r
                        && *spy_owner != c.payload.true_sender
                        && *spy_owner != c.payload.intended_recipient
                        && ctx.rng.gen_bool((*skill * (1.0 - c.stealth)).clamp(0.05, 0.70))
                    {
                        if let Some(spy_ledger) = ctx.world.ledgers.get_mut(spy_owner) {
                            spy_ledger.courier_inbox.push(DeliveredCourier {
                                courier_id: cid,
                                delivered_tick: ctx.tick,
                                intercepted_copy: true,
                                payload: c.payload.clone(),
                                read: false,
                            });
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "epistemic.v1",
                            EventKind::CourierIntercepted,
                            cid,
                            vec![*spy_id, *spy_owner],
                            serde_json::json!({ "interceptor": *spy_owner, "region": cur_r }),
                            ChronicleTier::Notable,
                        );
                        break;
                    }
                }

                // Wire world.route_inspections: inspected corridors check/tamper hostile couriers
                if let EntityLocation::OnRoute { route_id, from, to, .. } = c.location {
                    if let Some(&inspect_rate) = ctx.world.route_inspections.get(&route_id) {
                        let insp_actor = [from, to]
                            .into_iter()
                            .filter_map(|r| ctx.world.graph.region_controller.get(&r).copied().flatten())
                            .find(|&a| a != c.payload.true_sender);
                        if let Some(insp_owner) = insp_actor {
                            if inspect_rate > 0.0
                                && !c.payload.tampered
                                && ctx.rng.gen_bool((inspect_rate * (1.0 - c.stealth)).clamp(0.0, 0.85))
                            {
                                let updated_payload = if let Some(cm) = ctx.world.graph.couriers.get_mut(&cid) {
                                    cm.payload.tampered = true;
                                    cm.payload.seal_integrity = SealState::Suspicious;
                                    if cm.payload.original_body.is_none() {
                                        cm.payload.original_body = Some(cm.payload.body.clone());
                                    }
                                    Some(cm.payload.clone())
                                } else {
                                    None
                                };
                                if let Some(pl) = updated_payload {
                                    if insp_owner != pl.intended_recipient {
                                        if let Some(insp_ledger) = ctx.world.ledgers.get_mut(&insp_owner) {
                                            insp_ledger.courier_inbox.push(DeliveredCourier {
                                                courier_id: cid,
                                                delivered_tick: ctx.tick,
                                                intercepted_copy: true,
                                                payload: pl,
                                                read: false,
                                            });
                                        }
                                    }
                                }
                                ctx.bus.emit(
                                    ctx.tick,
                                    "epistemic.v1",
                                    EventKind::CourierAltered,
                                    cid,
                                    vec![insp_owner, route_id],
                                    serde_json::json!({
                                        "inspector": insp_owner,
                                        "route": route_id,
                                        "symptom": "sym:seal_remelted",
                                    }),
                                    ChronicleTier::Notable,
                                );
                            }
                        }
                    }
                }
            }

            // Arrived at destination?
            if c.path.is_empty() && matches!(c.location, EntityLocation::InRegion { .. } | EntityLocation::AtSite { .. }) {
                let delivered_payload = if let Some(cm) = ctx.world.graph.couriers.get_mut(&cid) {
                    cm.active = false;
                    cm.payload.clone()
                } else {
                    c.payload.clone()
                };
                if c.is_bureaucratic {
                    if let Some(dispatch) = self.bureau_snapshots.remove(&cid) {
                        if let Some(ledger) = ctx.world.ledgers.get_mut(&delivered_payload.intended_recipient) {
                            for (k, mut rec) in dispatch.fields {
                                rec.received_tick = ctx.tick;
                                ledger.upsert_field(dispatch.region_id, EntityKind::Region, k, rec);
                            }
                            let sym_set = dispatch.symptoms.into_iter().collect();
                            ledger.set_symptoms(
                                dispatch.region_id,
                                EntityKind::Region,
                                &sym_set,
                                dispatch.observed_tick,
                                dispatch.source,
                            );
                        }
                    }
                } else {
                    let recipient = delivered_payload.intended_recipient;
                    let seal_compromised = delivered_payload.tampered
                        || delivered_payload.seal_integrity != SealState::Intact;
                    if let Some(ledger) = ctx.world.ledgers.get_mut(&recipient) {
                        ledger.courier_inbox.push(DeliveredCourier {
                            courier_id: cid,
                            delivered_tick: ctx.tick,
                            intercepted_copy: false,
                            payload: delivered_payload.clone(),
                            read: false,
                        });
                        if seal_compromised {
                            let mut syms = BTreeSet::new();
                            syms.insert("sym:seal_remelted".to_string());
                            ledger.set_symptoms(
                                cid,
                                EntityKind::Courier,
                                &syms,
                                ctx.tick,
                                InfoSource::ForeignCourier(delivered_payload.claimed_sender),
                            );
                        }
                        ledger.pending_alerts.push(WakeAlert {
                            tick: ctx.tick,
                            actor_id: recipient,
                            severity: AlertSeverity::High,
                            tag: "courier_arrived".into(),
                            entity_id: Some(cid),
                            detail: if seal_compromised {
                                format!(
                                    "from={} subj={} [sym:seal_remelted]",
                                    delivered_payload.claimed_sender, delivered_payload.subject
                                )
                            } else {
                                format!(
                                    "from={} subj={}",
                                    delivered_payload.claimed_sender, delivered_payload.subject
                                )
                            },
                        });
                    }
                    ctx.bus.emit(
                        ctx.tick,
                        "epistemic.v1",
                        EventKind::CourierDelivered,
                        cid,
                        vec![delivered_payload.claimed_sender, recipient],
                        serde_json::json!({
                            "subject": delivered_payload.subject,
                            "tampered": seal_compromised,
                        }),
                        ChronicleTier::Minor,
                    );
                }
            }
        }

        // 6. Resolve arrived Auditors & Archive-Stealing Spies
        let arrived_ops: Vec<Operative> = ctx
            .world
            .graph
            .operatives
            .values()
            .filter(|o| o.active && o.path.is_empty())
            .cloned()
            .collect();

        for op in arrived_ops {
            match op.kind {
                OperativeKind::Auditor => {
                    ctx.world.graph.operatives.get_mut(&op.id).unwrap().active = false;
                    let rid = op.target_region_id;
                    let owner = op.owner_actor_id;

                    // Detect any active cover-ups before overwriting ledger with Audited truth!
                    let caught: Vec<(String, ActiveCoverup)> = self
                        .active_coverups
                        .iter()
                        .filter(|((a, e, _), _)| *a == owner && *e == rid)
                        .map(|((_, _, f), cu)| (f.clone(), cu.clone()))
                        .collect();

                    for (field, _) in &caught {
                        self.active_coverups.remove(&(owner, rid, field.clone()));
                    }

                    sync_direct_truth_to_ledger(
                        ctx.world,
                        owner,
                        rid,
                        EntityKind::Region,
                        ctx.tick,
                        InfoSource::DirectAudit(op.id),
                        AuditStatus::Audited,
                    );
                    if let Some(ledger) = ctx.world.ledgers.get_mut(&owner) {
                        ledger.upsert_field(
                            rid,
                            EntityKind::Region,
                            "manifest_gap",
                            BeliefRecord {
                                value: FieldValue::Float(0.0),
                                observed_tick: ctx.tick,
                                received_tick: ctx.tick,
                                source: InfoSource::DirectAudit(op.id),
                                audit_status: AuditStatus::Audited,
                                deception_trace: None,
                            },
                        );
                    }

                    // Raise audit_fear in region & neighbors; apply slight estate loyalty friction
                    let nearby: Vec<RegionId> = std::iter::once(rid)
                        .chain(ctx.world.graph.neighbor_regions(rid))
                        .collect();
                    for ch in ctx.world.graph.characters.values_mut() {
                        if ch.alive && ch.home_actor_id == owner && nearby.contains(&ch.location_region_id) {
                            ch.audit_fear = (ch.audit_fear + 0.35).min(0.95);
                        }
                    }
                    for est in ctx.world.graph.estates.values_mut() {
                        if est.region_id == rid && est.estate_kind == EstateKind::WaterGuild {
                            est.loyalty = (est.loyalty - 0.08).max(0.10);
                        }
                    }

                    if !caught.is_empty() {
                        let details: Vec<String> = caught.iter().map(|(f, c)| format!("{f}: {}", c.summary)).collect();
                        if let Some(ledger) = ctx.world.ledgers.get_mut(&owner) {
                            ledger.pending_alerts.push(WakeAlert {
                                tick: ctx.tick,
                                actor_id: owner,
                                severity: AlertSeverity::High,
                                tag: "audit_discrepancy".into(),
                                entity_id: Some(rid),
                                detail: details.join("; "),
                            });
                        }
                        ctx.bus.emit(
                            ctx.tick,
                            "epistemic.v1",
                            EventKind::AuditDiscrepancyFound,
                            rid,
                            vec![owner, op.id],
                            serde_json::json!({ "caught": details }),
                            ChronicleTier::Historic,
                        );

                        let rname = ctx
                            .world
                            .graph
                            .regions
                            .get(&rid)
                            .map(|r| r.name.clone())
                            .unwrap_or_else(|| rid.to_string());
                        let mut caught_officials = BTreeSet::new();
                        for (_, cu) in &caught {
                            caught_officials.insert(cu.perpetrator);
                        }
                        for off_id in caught_officials {
                            if let Some(ch) = ctx.world.graph.characters.get_mut(&off_id) {
                                ch.push_memory(
                                    ctx.tick,
                                    MemoryKind::WasAudited,
                                    Some(rid),
                                    format!("Caught by capital audit in {}", rname),
                                );
                            }
                        }

                        if let Some(&gov_id) = ctx
                            .world
                            .graph
                            .office_assignment
                            .get(&(rid, OfficeKind::Governor))
                        {
                            let stash = ctx
                                .world
                                .graph
                                .characters
                                .get(&gov_id)
                                .map(|c| c.secret_food_stash)
                                .unwrap_or(0);
                            if stash > 0 {
                                if let Some(gov) = ctx.world.graph.characters.get_mut(&gov_id) {
                                    gov.secret_food_stash = 0;
                                }
                                if let Some(primary_sid) = ctx.world.graph.region_primary_site(rid) {
                                    ctx.world
                                        .pending_stock_deltas
                                        .push((primary_sid, ResourceKind::Food, stash));
                                }
                                ctx.bus.emit(
                                    ctx.tick,
                                    "epistemic.v1",
                                    EventKind::StashSeized,
                                    rid,
                                    vec![gov_id, owner],
                                    serde_json::json!({
                                        "governor": gov_id,
                                        "food_seized": stash,
                                    }),
                                    ChronicleTier::Notable,
                                );
                            }
                        }
                    } else {
                        ctx.bus.emit(
                            ctx.tick,
                            "epistemic.v1",
                            EventKind::AuditClean,
                            rid,
                            vec![owner, op.id],
                            serde_json::json!({ "region": rid }),
                            ChronicleTier::Minor,
                        );
                    }
                }
                OperativeKind::Spy => {
                    match op.spy_mode.as_deref() {
                        Some("copy_archive") if ctx.tick % 20 == 0 => {
                            let last_copy = self.last_spy_copy_tick.get(&op.id).copied().unwrap_or(0);
                            if last_copy > 0 && ctx.tick.saturating_sub(last_copy) < 40 {
                                continue;
                            }

                            // Collect all entry IDs already held by spy's owner across owned archives
                            let mut owned_entry_ids: BTreeSet<String> = BTreeSet::new();
                            let mut own_arc_id: Option<ArchiveId> = None;
                            for a in ctx.world.graph.archives.values() {
                                let owned = ctx
                                    .world
                                    .graph
                                    .site_controller
                                    .get(&a.site_id)
                                    .copied()
                                    .flatten()
                                    == Some(op.owner_actor_id)
                                    || ctx
                                        .world
                                        .graph
                                        .region_controller
                                        .get(&a.region_id)
                                        .copied()
                                        .flatten()
                                        == Some(op.owner_actor_id);
                                if owned {
                                    if own_arc_id.is_none() {
                                        own_arc_id = Some(a.id);
                                    }
                                    for k in a.entries.keys() {
                                        owned_entry_ids.insert(k.clone());
                                        if let Some(base) = k.strip_prefix("stolen_") {
                                            owned_entry_ids.insert(base.to_string());
                                        }
                                    }
                                }
                            }
                            let Some(dest_arc_id) = own_arc_id else {
                                continue;
                            };

                            // Find target archive in target_region_id and prioritize un-stolen CodexChip entries
                            let target_arcs: Vec<Archive> = ctx
                                .world
                                .graph
                                .archives
                                .values()
                                .filter(|a| a.region_id == op.target_region_id && !a.entries.is_empty())
                                .cloned()
                                .collect();
                            let mut chosen: Option<(Archive, ArchiveEntry)> = None;
                            // Pass 1: prioritize un-stolen CodexChip
                            for arc in &target_arcs {
                                if let Some(entry) = arc.entries.values().find(|e| {
                                    e.kind == EntryKind::CodexChip
                                        && !owned_entry_ids.contains(&e.entry_id)
                                        && !owned_entry_ids.contains(&format!("stolen_{}", e.entry_id))
                                }) {
                                    chosen = Some((arc.clone(), entry.clone()));
                                    break;
                                }
                            }
                            // Pass 2: any other un-stolen entry
                            if chosen.is_none() {
                                for arc in &target_arcs {
                                    if let Some(entry) = arc.entries.values().find(|e| {
                                        !owned_entry_ids.contains(&e.entry_id)
                                            && !owned_entry_ids.contains(&format!("stolen_{}", e.entry_id))
                                    }) {
                                        chosen = Some((arc.clone(), entry.clone()));
                                        break;
                                    }
                                }
                            }

                            if let Some((arc, stolen)) = chosen {
                                let target_rname = ctx
                                    .world
                                    .graph
                                    .regions
                                    .get(&op.target_region_id)
                                    .map(|r| r.name.clone())
                                    .unwrap_or_else(|| op.target_region_id.to_string());
                                let mut copied = false;
                                if let Some(own_arc) = ctx.world.graph.archives.get_mut(&dest_arc_id) {
                                    let stolen_key = format!("stolen_{}", stolen.entry_id);
                                    let has_room = if own_arc.entries.contains_key(&stolen_key)
                                        || own_arc.entries.len() < own_arc.capacity_slots as usize
                                    {
                                        true
                                    } else if stolen.kind == EntryKind::CodexChip
                                        && own_arc.capacity_slots < 32
                                    {
                                        own_arc.capacity_slots =
                                            own_arc.capacity_slots.saturating_add(1);
                                        true
                                    } else {
                                        false
                                    };
                                    if has_room {
                                        let mut copy = stolen.clone();
                                        copy.provenance = EntryProvenance::StolenFrom(arc.site_id);
                                        copy.record_event(
                                            ctx.tick,
                                            Some(op.owner_actor_id),
                                            "stolen",
                                            format!("Copied covertly from {}", target_rname),
                                        );
                                        own_arc.entries.insert(stolen_key, copy);
                                        copied = true;
                                    }
                                }
                                if copied {
                                    self.last_spy_copy_tick.insert(op.id, ctx.tick);
                                    if let Some(victim_site) = ctx.world.graph.sites.get_mut(&arc.site_id) {
                                        victim_site.biography.push(ProvenanceEvent {
                                            tick: ctx.tick,
                                            actor: Some(op.owner_actor_id),
                                            action: "infiltrated".into(),
                                            detail: format!(
                                                "Spy covertly copied '{}' from archive {}",
                                                stolen.entry_id, arc.id
                                            ),
                                        });
                                        if victim_site.biography.len() > 12 {
                                            let excess = victim_site.biography.len() - 12;
                                            victim_site.biography.drain(0..excess);
                                        }
                                    }
                                    ctx.bus.emit(
                                        ctx.tick,
                                        "epistemic.v1",
                                        EventKind::ArchiveStolen,
                                        arc.id,
                                        vec![op.owner_actor_id, op.id],
                                        serde_json::json!({
                                            "entry_id": stolen.entry_id,
                                            "is_codex_chip": stolen.kind == EntryKind::CodexChip,
                                        }),
                                        ChronicleTier::Historic,
                                    );
                                }
                            }
                        }
                        Some("embed") if ctx.tick % 12 == 0 => {
                            let rid = op.target_region_id;
                            let owner = op.owner_actor_id;
                            sync_direct_truth_to_ledger(
                                ctx.world,
                                owner,
                                rid,
                                EntityKind::Region,
                                ctx.tick,
                                InfoSource::SpyReport(op.id),
                                AuditStatus::FieldSighting,
                            );

                            // Detect ActiveCoverups on the target region
                            if ctx.tick % 24 == 0 {
                                let detected: Vec<String> = self
                                    .active_coverups
                                    .iter()
                                    .filter(|((_, eid, _), _)| *eid == rid)
                                    .map(|((_, _, field), cu)| format!("{field}: {}", cu.summary))
                                    .collect();
                                if !detected.is_empty() {
                                    if let Some(ledger) = ctx.world.ledgers.get_mut(&owner) {
                                        ledger.pending_alerts.push(WakeAlert {
                                            tick: ctx.tick,
                                            actor_id: owner,
                                            severity: AlertSeverity::Med,
                                            tag: "spy_coverup_detected".into(),
                                            entity_id: Some(rid),
                                            detail: detected.join("; "),
                                        });
                                    }
                                    ctx.bus.emit(
                                        ctx.tick,
                                        "epistemic.v1",
                                        EventKind::ContradictionDetected,
                                        rid,
                                        vec![owner, op.id],
                                        serde_json::json!({
                                            "via": "embedded_spy",
                                            "spy_id": op.id,
                                            "coverups": detected,
                                        }),
                                        ChronicleTier::Notable,
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn publish_truth(&self, _world: &mut WorldState) {}

    fn save_state(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap()
    }

    fn load_state(&mut self, value: serde_json::Value) -> Result<(), String> {
        *self = serde_json::from_value(value).map_err(|e| e.to_string())?;
        Ok(())
    }
}

fn spawn_auditor(
    actor_id: ActorId,
    target_rid: RegionId,
    tick: u64,
    world: &mut WorldState,
    bus: &mut EventBus,
) -> Result<EntityId, String> {
    if world.graph.region_controller.get(&target_rid).copied().flatten() != Some(actor_id) {
        return Err("actor does not control target region".into());
    }
    // Avoid stacking duplicate en-route auditors to the same region
    let already = world.graph.operatives.values().any(|o| {
        o.active
            && o.owner_actor_id == actor_id
            && o.kind == OperativeKind::Auditor
            && o.target_region_id == target_rid
    });
    if already {
        return Err("auditor already en route to region".into());
    }
    let Some(cap_r) = world.graph.actor_capital_region(actor_id) else {
        return Err("actor has no capital".into());
    };
    let Some(path) = world.graph.shortest_path(cap_r, target_rid) else {
        return Err("no route to target region".into());
    };
    let oid = world.graph.alloc_id();
    world.graph.operatives.insert(
        oid,
        Operative {
            id: oid,
            owner_actor_id: actor_id,
            kind: OperativeKind::Auditor,
            location: EntityLocation::InRegion { region_id: cap_r },
            path,
            target_region_id: target_rid,
            skill: 0.85,
            active: true,
            spy_mode: None,
        },
    );
    bus.emit(
        tick,
        "epistemic.v1",
        EventKind::AuditDispatched,
        target_rid,
        vec![actor_id, oid],
        serde_json::json!({ "auditor": oid }),
        ChronicleTier::Minor,
    );
    Ok(oid)
}

fn sync_direct_truth_to_ledger(
    world: &mut WorldState,
    actor_id: ActorId,
    entity_id: EntityId,
    entity_kind: EntityKind,
    tick: u64,
    source: InfoSource,
    audit_status: AuditStatus,
) {
    let Some(tdata) = world.truth.entities.get(&entity_id).cloned() else {
        return;
    };
    let ledger = world
        .ledgers
        .entry(actor_id)
        .or_insert_with(|| EpistemicLedger::new(actor_id));
    for (k, v) in tdata.measured {
        ledger.upsert_field(
            entity_id,
            entity_kind,
            k,
            BeliefRecord {
                value: v,
                observed_tick: tick,
                received_tick: tick,
                source: source.clone(),
                audit_status,
                deception_trace: None,
            },
        );
    }
    ledger.set_symptoms(entity_id, entity_kind, &tdata.symptoms, tick, source);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logistics_v1::LogisticsV1;

    #[test]
    fn overland_courier_delivers_post_first_contact_without_corridor() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("epistemic_overland_test", 94201, &cfg);

        // Sever all macro routes so shortest_path returns None between sovereign capitals
        w.graph.routes.clear();
        w.built_corridors.clear();

        let sovereigns: Vec<ActorId> = w
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let sender = sovereigns[0];
        let recipient = sovereigns[1];
        let to_r = w.graph.actor_capital_region(recipient).unwrap();

        // Ensure no prior contact
        if let Some(k) = w.known_actors_by_actor.get_mut(&sender) {
            k.remove(&recipient);
        }

        let mut engine = SimEngine::new(
            w,
            b,
            vec![
                Box::new(LogisticsV1::default()),
                Box::new(EpistemicV1::default()),
            ],
        );

        let mut params = BTreeMap::new();
        params.insert("to_actor".into(), FieldValue::Entity(recipient));
        params.insert("subject".into(), FieldValue::Text("First Envoy".into()));
        params.insert("body".into(), FieldValue::Text("Greetings across the dunes.".into()));

        // Before first contact: rejected because no route and no contact
        engine.submit_order(sender, "send_courier", params.clone());
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.payload["verb"] == "send_courier"
                    && e.primary_entity == sender
            }),
            "expected pre-contact corridor-less courier to be rejected"
        );

        // Establish First Contact without building a corridor, then dispatch overland courier
        engine.world.record_first_contact(
            sender,
            recipient,
            engine.world.tick,
            128,
            128,
            to_r,
            "Overland scout contact".into(),
        );
        engine.submit_order(sender, "send_courier", params);
        engine.step_n(16);

        let inbox = &engine.world.ledgers[&recipient].courier_inbox;
        assert!(
            inbox
                .iter()
                .any(|m| !m.intercepted_copy && m.payload.subject == "First Envoy"),
            "expected overland courier to be delivered post-first-contact without any route corridor"
        );
    }

    #[test]
    fn spy_copy_archive_prioritizes_codex_chip_and_respects_cooldown() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("epistemic_spy_codex_test", 94202, &cfg);

        let sovereigns: Vec<ActorId> = w
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let spy_owner = sovereigns[0];
        let victim = sovereigns[1];
        let victim_cap = w.graph.actor_capital_region(victim).unwrap();

        // Add a CodexChip to victim's archive (lexicographically AFTER charter_ so .values().next() would miss it)
        let victim_arc_id = w
            .graph
            .archives
            .values()
            .find(|a| a.region_id == victim_cap)
            .map(|a| a.id)
            .expect("expected victim capital archive");
        if let Some(arc) = w.graph.archives.get_mut(&victim_arc_id) {
            arc.entries.insert(
                "zz_codex_tech_steam".to_string(),
                ArchiveEntry {
                    entry_id: "zz_codex_tech_steam".to_string(),
                    kind: EntryKind::CodexChip,
                    tags: vec!["codex".into(), "tech".into()],
                    title: "Tech Blueprint: Steam Piston".to_string(),
                    body: "BLUEPRINT #1".to_string(),
                    authored_tick: 0,
                    last_recopied_tick: 0,
                    clarity: 1.0,
                    provenance: EntryProvenance::Authored,
                    biography: Vec::new(),
                },
            );
        }

        // Place arrived copy_archive spy directly in victim_cap
        let oid = w.graph.alloc_id();
        w.graph.operatives.insert(
            oid,
            Operative {
                id: oid,
                owner_actor_id: spy_owner,
                kind: OperativeKind::Spy,
                location: EntityLocation::InRegion { region_id: victim_cap },
                path: Vec::new(),
                target_region_id: victim_cap,
                skill: 0.75,
                active: true,
                spy_mode: Some("copy_archive".to_string()),
            },
        );

        let mut engine = SimEngine::new(w, b, vec![Box::new(EpistemicV1::default())]);
        // Step 20 ticks -> tick 20 triggers first copy_archive
        engine.step_n(20);
        let stolen_codex = engine.world.graph.archives.values().any(|a| {
            engine.world.graph.site_controller.get(&a.site_id).copied().flatten() == Some(spy_owner)
                && a.entries.contains_key("stolen_zz_codex_tech_steam")
        });
        assert!(
            stolen_codex,
            "expected copy_archive spy to prioritize un-stolen CodexChip over earlier charter"
        );
        let stolen_events_t20 = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::ArchiveStolen)
            .count();
        assert_eq!(stolen_events_t20, 1);

        // Step 20 more ticks (to tick 40): 40-tick cooldown must prevent second theft at tick 40
        engine.step_n(20);
        let stolen_events_t40 = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::ArchiveStolen)
            .count();
        assert_eq!(
            stolen_events_t40, 1,
            "expected 40-tick spy cooldown to block immediate re-theft at tick 40"
        );
    }
}
