use crate::module::{LegendsCtx, OrderCtx, PolicyCtx, SimModule, TickCtx};
use crate::truth::{compute_epistemic_diff, EpistemicLedger, OrderOutcomeRecord};
use crate::world::{EventBus, WorldState};
use policy_dsl::{
    parse_policy, Arg, CompiledFsm, CompiledPolicy, EpistemicEvalContext, PolicyAction,
    PolicySchemaRegistry, PolicyTraceEntry, PolicyVm, ScopeExpr, ValidationReport,
};
use protocol::*;
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use std::collections::{BTreeMap, BTreeSet};

pub struct SimEngine {
    pub world: WorldState,
    pub bus: EventBus,
    pub modules: Vec<Box<dyn SimModule>>,
    pub schema_registry: PolicySchemaRegistry,
}

impl SimEngine {
    pub fn new(world: WorldState, bus: EventBus, mut modules: Vec<Box<dyn SimModule>>) -> Self {
        // Deterministic ordering by (phase, module_id) and validate unique slots
        let mut seen_slots = BTreeSet::new();
        let mut schema_registry = PolicySchemaRegistry::with_core_defaults();
        for m in &modules {
            let s = m.schema();
            if let Some(slot) = &s.slot {
                assert!(
                    seen_slots.insert(slot.clone()),
                    "duplicate SimModule registered for slot '{slot}'"
                );
            }
            schema_registry.register_module_schema(&s);
        }
        modules.sort_by(|a, b| {
            let sa = a.schema();
            let sb = b.schema();
            sa.phase.cmp(&sb.phase).then_with(|| sa.id.cmp(&sb.id))
        });
        // Respect intra-phase `depends_on` edges via stable topological pass
        for _ in 0..modules.len() {
            let mut swapped = false;
            for i in 0..modules.len().saturating_sub(1) {
                let sa = modules[i].schema();
                let sb = modules[i + 1].schema();
                if sa.phase == sb.phase && sa.depends_on.iter().any(|d| d == &sb.id) {
                    modules.swap(i, i + 1);
                    swapped = true;
                }
            }
            if !swapped {
                break;
            }
        }

        let mut engine = Self {
            world,
            bus,
            modules,
            schema_registry,
        };
        engine.init_modules_legends();
        engine
    }

    fn module_rng(seed: u64, tick: u64, module_id: &str) -> ChaCha8Rng {
        let mut h = seed ^ tick.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for b in module_id.bytes() {
            h = h.wrapping_mul(1_099_511_628_211).wrapping_add(b as u64);
        }
        ChaCha8Rng::seed_from_u64(h)
    }

    fn init_modules_legends(&mut self) {
        for m in &mut self.modules {
            let id = m.schema().id;
            let mut rng = Self::module_rng(self.world.seed, 0, &id);
            let mut ctx = LegendsCtx {
                rng: &mut rng,
                world: &mut self.world,
                bus: &mut self.bus,
            };
            m.init_legends(&mut ctx);
        }
        self.publish_all_truth();
        self.seed_initial_ledgers();
    }

    /// Populate each actor's Tick 0 ledger with their own controlled regions and capital truth.
    fn seed_initial_ledgers(&mut self) {
        let actor_ids: Vec<ActorId> = self.world.graph.actors.keys().copied().collect();
        for aid in actor_ids {
            let owned_regions = self.world.graph.actor_regions(aid);
            let cap_rid = self.world.graph.actor_capital_region(aid);
            let ledger = self
                .world
                .ledgers
                .entry(aid)
                .or_insert_with(|| EpistemicLedger::new(aid));

            for rid in owned_regions {
                let src = if Some(rid) == cap_rid {
                    InfoSource::DirectCapital
                } else {
                    InfoSource::LegendsInit
                };
                if let Some(tdata) = self.world.truth.entities.get(&rid) {
                    for (k, v) in &tdata.measured {
                        ledger.upsert_field(
                            rid,
                            EntityKind::Region,
                            k.clone(),
                            BeliefRecord {
                                value: v.clone(),
                                observed_tick: 0,
                                received_tick: 0,
                                source: src.clone(),
                                audit_status: if Some(rid) == cap_rid {
                                    AuditStatus::Audited
                                } else {
                                    AuditStatus::Official
                                },
                                deception_trace: None,
                            },
                        );
                    }
                    ledger.set_symptoms(rid, EntityKind::Region, &tdata.symptoms, 0, src);
                }
            }
            // Seed own Actor-level direct truth (e.g., own currency treasury/FX/purity)
            if let Some(tdata) = self.world.truth.entities.get(&aid) {
                for (k, v) in &tdata.measured {
                    ledger.upsert_field(
                        aid,
                        EntityKind::Actor,
                        k.clone(),
                        BeliefRecord {
                            value: v.clone(),
                            observed_tick: 0,
                            received_tick: 0,
                            source: InfoSource::DirectCapital,
                            audit_status: AuditStatus::Audited,
                            deception_trace: None,
                        },
                    );
                }
            }
        }
    }

    pub fn submit_order(&mut self, actor_id: ActorId, verb: impl Into<String>, params: BTreeMap<String, FieldValue>) -> u64 {
        let id = self.world.next_order_id;
        self.world.next_order_id += 1;
        self.world.pending_orders.push(Order {
            order_id: id,
            actor_id,
            verb: verb.into(),
            params,
            submitted_tick: self.world.tick,
        });
        id
    }

    pub fn validate_policy(&self, actor_id: ActorId, source: &str) -> Result<(ValidationReport, Vec<EntityId>), String> {
        let ast = parse_policy(source).map_err(|e| e.to_string())?;
        let report = self.schema_registry.validate(&ast);
        let matches = if report.valid {
            let ctx = WorldEpistemicCtx {
                world: &self.world,
                actor_id,
            };
            PolicyVm::dry_run(&ast, &ctx)
        } else {
            Vec::new()
        };
        Ok((report, matches))
    }

    pub fn set_policy(&mut self, actor_id: ActorId, source: &str) -> Result<ValidationReport, String> {
        let ast = parse_policy(source).map_err(|e| e.to_string())?;
        let report = self.schema_registry.validate(&ast);
        if !report.valid {
            return Ok(report);
        }
        let compiled = CompiledPolicy {
            source: source.to_string(),
            ast: ast.clone(),
            created_tick: self.world.tick,
        };
        let list = self.world.policies.entry(actor_id).or_default();
        if let Some(slot) = list.iter_mut().find(|p| p.ast.name == ast.name) {
            *slot = compiled;
        } else {
            list.push(compiled);
        }
        // Automatically inscribe standing policy onto a physical stealable CodexChip in capital archive!
        self.inscribe_codex_chip(
            actor_id,
            &format!("codex_p_{}", ast.name),
            &format!("Policy Codex: {}", ast.name),
            source,
            vec!["codex".into(), "policy".into(), ast.name.clone()],
        );
        Ok(report)
    }

    pub fn set_fsm(&mut self, actor_id: ActorId, mut fsm: CompiledFsm) {
        fsm.created_tick = self.world.tick;
        let name = fsm.name.clone();
        let source = fsm.source.clone();
        let list = self.world.actor_fsms.entry(actor_id).or_default();
        if let Some(slot) = list.iter_mut().find(|f| f.name == name) {
            // Preserve live per-entity states when updating an existing FSM in place
            fsm.entity_states = slot.entity_states.clone();
            fsm.trigger_count = slot.trigger_count;
            *slot = fsm;
        } else {
            list.push(fsm);
        }
        // Automatically inscribe classical FSM mini-AI onto a physical stealable CodexChip!
        self.inscribe_codex_chip(
            actor_id,
            &format!("codex_fsm_{name}"),
            &format!("FSM Automaton Chip: {name}"),
            &source,
            vec!["codex".into(), "fsm".into(), "automaton".into(), name],
        );
    }

    pub fn remove_fsm(&mut self, actor_id: ActorId, name: &str) -> bool {
        if let Some(list) = self.world.actor_fsms.get_mut(&actor_id) {
            let before = list.len();
            list.retain(|f| f.name != name);
            return list.len() < before;
        }
        false
    }

    /// Inscribe a SiltLang policy or FSM onto a physical CodexChip inside the actor's archive.
    pub fn inscribe_codex_chip(
        &mut self,
        actor_id: ActorId,
        entry_id: &str,
        title: &str,
        code_body: &str,
        tags: Vec<String>,
    ) {
        let own_sites: BTreeSet<SiteId> = self.world.graph.actor_sites(actor_id).into_iter().collect();
        let target_arc = self
            .world
            .graph
            .archives
            .values_mut()
            .find(|a| own_sites.contains(&a.site_id));
        let Some(arc) = target_arc else {
            return;
        };
        let tick = self.world.tick;
        if let Some(existing) = arc.entries.get_mut(entry_id) {
            existing.body = code_body.to_string();
            existing.clarity = 1.0;
            existing.last_recopied_tick = tick;
            existing.record_event(tick, Some(actor_id), "revised", "Archon updated Codex-Chip logic");
        } else if arc.entries.len() < arc.capacity_slots as usize {
            let mut entry = ArchiveEntry {
                entry_id: entry_id.to_string(),
                kind: EntryKind::CodexChip,
                tags,
                title: title.to_string(),
                body: code_body.to_string(),
                authored_tick: tick,
                last_recopied_tick: tick,
                clarity: 1.0,
                provenance: EntryProvenance::Authored,
                biography: Vec::new(),
            };
            entry.record_event(tick, Some(actor_id), "inscribed", "Etched onto brass Codex-Chip");
            let arc_id = arc.id;
            arc.entries.insert(entry_id.to_string(), entry);
            self.bus.emit(
                tick,
                "kernel",
                EventKind::CodexInscribed,
                actor_id,
                vec![arc_id],
                serde_json::json!({ "entry_id": entry_id, "title": title }),
                ChronicleTier::Minor,
            );
        }
    }

    pub fn remove_policy(&mut self, actor_id: ActorId, name: &str) -> bool {
        if let Some(list) = self.world.policies.get_mut(&actor_id) {
            let before = list.len();
            list.retain(|p| p.ast.name != name);
            return list.len() < before;
        }
        false
    }

    /// Execute one full deterministic 8-phase simulation tick.
    pub fn tick(&mut self) {
        self.world.tick += 1;
        let tick = self.world.tick;
        self.bus.begin_tick();

        // Phase 1: Intake (Orders)
        let orders = std::mem::take(&mut self.world.pending_orders);
        for order in orders {
            let mut handled = false;
            for m in &mut self.modules {
                let id = m.schema().id;
                let mut rng = Self::module_rng(self.world.seed, tick, &id);
                let mut ctx = OrderCtx {
                    tick,
                    rng: &mut rng,
                    world: &mut self.world,
                    bus: &mut self.bus,
                };
                if let Some(outcome) = m.handle_order(&order, &mut ctx) {
                    handled = true;
                    match outcome {
                        OrderOutcome::Accepted { note } => {
                            self.bus.emit(
                                tick,
                                &id,
                                EventKind::OrderExecuted,
                                order.actor_id,
                                vec![],
                                serde_json::json!({ "order_id": order.order_id, "verb": order.verb, "note": note }),
                                ChronicleTier::Minor,
                            );
                            let ledger = self
                                .world
                                .ledgers
                                .entry(order.actor_id)
                                .or_insert_with(|| EpistemicLedger::new(order.actor_id));
                            ledger.push_order_outcome(OrderOutcomeRecord {
                                tick,
                                verb: order.verb.clone(),
                                accepted: true,
                                reason: note,
                            });
                        }
                        OrderOutcome::Rejected { reason } => {
                            self.bus.emit(
                                tick,
                                &id,
                                EventKind::OrderRejected,
                                order.actor_id,
                                vec![],
                                serde_json::json!({ "order_id": order.order_id, "verb": order.verb, "reason": reason }),
                                ChronicleTier::Silent,
                            );
                            let target_entity = order
                                .params
                                .get("region")
                                .or_else(|| order.params.get("site"))
                                .and_then(|v| v.as_entity());
                            let ledger = self
                                .world
                                .ledgers
                                .entry(order.actor_id)
                                .or_insert_with(|| EpistemicLedger::new(order.actor_id));
                            ledger.push_order_outcome(OrderOutcomeRecord {
                                tick,
                                verb: order.verb.clone(),
                                accepted: false,
                                reason: reason.clone(),
                            });
                            ledger.push_alert_bounded(WakeAlert {
                                tick,
                                actor_id: order.actor_id,
                                severity: AlertSeverity::Med,
                                tag: "order_rejected".into(),
                                entity_id: target_entity,
                                detail: format!("{}: {}", order.verb, reason),
                            });
                        }
                    }
                    break;
                }
            }
            if !handled {
                let reason = "no module handles verb".to_string();
                self.bus.emit(
                    tick,
                    "kernel",
                    EventKind::OrderRejected,
                    order.actor_id,
                    vec![],
                    serde_json::json!({ "order_id": order.order_id, "verb": order.verb, "reason": reason }),
                    ChronicleTier::Silent,
                );
                let ledger = self
                    .world
                    .ledgers
                    .entry(order.actor_id)
                    .or_insert_with(|| EpistemicLedger::new(order.actor_id));
                ledger.push_order_outcome(OrderOutcomeRecord {
                    tick,
                    verb: order.verb.clone(),
                    accepted: false,
                    reason: reason.clone(),
                });
                ledger.push_alert_bounded(WakeAlert {
                    tick,
                    actor_id: order.actor_id,
                    severity: AlertSeverity::Med,
                    tag: "order_rejected".into(),
                    entity_id: None,
                    detail: format!("{}: {}", order.verb, reason),
                });
            }
        }

        // Phases 2..=5: Environment, Logistics, EconomyAndProduction, SocietyAndPolitics
        for phase in [
            TickPhase::Environment,
            TickPhase::Logistics,
            TickPhase::EconomyAndProduction,
            TickPhase::SocietyAndPolitics,
        ] {
            if matches!(phase, TickPhase::EconomyAndProduction | TickPhase::SocietyAndPolitics) {
                // Ensure economy, POPs, politics & archives observe current tick's fresh truth
                self.publish_all_truth();
            }
            for m in &mut self.modules {
                if m.schema().phase != phase {
                    continue;
                }
                let id = m.schema().id;
                let mut rng = Self::module_rng(self.world.seed, tick, &id);
                let mut ctx = TickCtx {
                    tick,
                    rng: &mut rng,
                    world: &mut self.world,
                    bus: &mut self.bus,
                };
                m.tick(&mut ctx);
            }
        }

        // Publish ground truth before Epistemic & Comms phase so dispatches read current truth
        self.publish_all_truth();

        // Phase 6: EpistemicAndComms
        for m in &mut self.modules {
            if m.schema().phase != TickPhase::EpistemicAndComms {
                continue;
            }
            let id = m.schema().id;
            let mut rng = Self::module_rng(self.world.seed, tick, &id);
            let mut ctx = TickCtx {
                tick,
                rng: &mut rng,
                world: &mut self.world,
                bus: &mut self.bus,
            };
            m.tick(&mut ctx);
        }

        // Phase 7: PolicyEvaluation (strictly reads each Actor's EpistemicLedger!)
        let actor_ids: Vec<ActorId> = self
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active)
            .map(|a| a.id)
            .collect();

        let mut all_actions: Vec<PolicyAction> = Vec::new();
        let mut new_traces: Vec<PolicyTraceEntry> = Vec::new();
        let mut fsm_transitions_log: Vec<(ActorId, String, EntityId, String, String)> = Vec::new();
        let mut cooldowns = std::mem::take(&mut self.world.policy_cooldowns);
        let mut all_fsms = std::mem::take(&mut self.world.actor_fsms);
        for aid in actor_ids {
            let policies = self.world.policies.get(&aid).cloned().unwrap_or_default();
            let ctx = WorldEpistemicCtx {
                world: &self.world,
                actor_id: aid,
            };
            let truth_ctx = WorldTruthEvalCtx {
                world: &self.world,
                actor_id: aid,
            };
            if !policies.is_empty() {
                let cap = self.world.bureaucratic_capacity(aid);
                let eval = PolicyVm::evaluate_actor(&policies, &mut cooldowns, cap, self.world.seed, &ctx);
                for act in &eval.actions {
                    new_traces.push(PolicyTraceEntry {
                        tick,
                        actor_id: aid,
                        rule_name: act.policy_name.clone(),
                        is_fsm: false,
                        entity_id: act.target_entity,
                        outcome: "fired".into(),
                        detail: format!("policy {} -> {}", act.policy_name, act.action_name),
                        from_state: None,
                        to_state: None,
                    });
                }
                // Spectator-only `BLINDED BY LIE!` detection for policies
                if let Some(ledger) = self.world.ledgers.get(&aid) {
                    for p in &policies {
                        let ep_matches: BTreeSet<EntityId> = PolicyVm::dry_run(&p.ast, &ctx).into_iter().collect();
                        let tr_matches = PolicyVm::dry_run(&p.ast, &truth_ctx);
                        for eid in tr_matches {
                            if !ep_matches.contains(&eid) && ledger.entity_has_active_deception(eid) {
                                new_traces.push(PolicyTraceEntry {
                                    tick,
                                    actor_id: aid,
                                    rule_name: p.ast.name.clone(),
                                    is_fsm: false,
                                    entity_id: eid,
                                    outcome: "blinded_by_lie".into(),
                                    detail: format!("Policy '{}' failed to fire because falsified reports hid true crisis", p.ast.name),
                                    from_state: None,
                                    to_state: None,
                                });
                            }
                        }
                    }
                }
                all_actions.extend(eval.actions);
            }

            // Evaluate classical SiltLang FSM Mini-AIs for this actor
            if let Some(fsms) = all_fsms.get_mut(&aid) {
                for fsm in fsms.iter_mut() {
                    let step_out = fsm.evaluate(&ctx, Some(&truth_ctx));
                    for (fname, eid, from_s, to_s) in step_out.transitions {
                        fsm_transitions_log.push((aid, fname.clone(), eid, from_s.clone(), to_s.clone()));
                        new_traces.push(PolicyTraceEntry {
                            tick,
                            actor_id: aid,
                            rule_name: fname.clone(),
                            is_fsm: true,
                            entity_id: eid,
                            outcome: "transitioned".into(),
                            detail: format!("FSM {fname}: {from_s} => {to_s}"),
                            from_state: Some(from_s),
                            to_state: Some(to_s),
                        });
                    }
                    if let Some(ledger) = self.world.ledgers.get(&aid) {
                        for (fname, eid, cur_s, would_s) in step_out.blinded {
                            if ledger.entity_has_active_deception(eid) {
                                new_traces.push(PolicyTraceEntry {
                                    tick,
                                    actor_id: aid,
                                    rule_name: fname.clone(),
                                    is_fsm: true,
                                    entity_id: eid,
                                    outcome: "blinded_by_lie".into(),
                                    detail: format!("FSM '{fname}' stuck in {cur_s} (missed => {would_s}) due to falsified reports!"),
                                    from_state: Some(cur_s),
                                    to_state: Some(would_s),
                                });
                            }
                        }
                    }
                    all_actions.extend(step_out.actions);
                }
            }
        }
        self.world.policy_cooldowns = cooldowns;
        self.world.actor_fsms = all_fsms;
        for (aid, fname, eid, from_s, to_s) in fsm_transitions_log {
            self.bus.emit(
                tick,
                "policy-vm",
                EventKind::FsmTransitioned,
                aid,
                vec![eid],
                serde_json::json!({ "fsm": fname, "entity": eid, "from": from_s, "to": to_s }),
                ChronicleTier::Minor,
            );
        }
        if !new_traces.is_empty() {
            self.world.policy_traces.extend(new_traces);
            if self.world.policy_traces.len() > 512 {
                let excess = self.world.policy_traces.len() - 512;
                self.world.policy_traces.drain(0..excess);
            }
        }

        for action in all_actions {
            // Built-in kernel alert handling
            if action.action_name == "alert" {
                let sev = match action.arg_str(0, "severity").unwrap_or("MED").to_ascii_uppercase().as_str() {
                    "HIGH" => AlertSeverity::High,
                    "LOW" => AlertSeverity::Low,
                    _ => AlertSeverity::Med,
                };
                let tag = action.arg_str(1, "tag").unwrap_or("policy_alert").to_string();
                if let Some(ledger) = self.world.ledgers.get_mut(&action.actor_id) {
                    ledger.push_alert_bounded(WakeAlert {
                        tick,
                        actor_id: action.actor_id,
                        severity: sev,
                        tag: tag.clone(),
                        entity_id: Some(action.target_entity),
                        detail: format!("policy={} target={}", action.policy_name, action.target_entity),
                    });
                }
                self.bus.emit(
                    tick,
                    "policy-vm",
                    EventKind::PolicyFired,
                    action.actor_id,
                    vec![action.target_entity],
                    serde_json::json!({ "policy": action.policy_name, "action": "alert", "tag": tag }),
                    ChronicleTier::Silent,
                );
                continue;
            }

            // Route policy action to owning SimModule
            for m in &mut self.modules {
                let id = m.schema().id;
                let mut rng = Self::module_rng(self.world.seed, tick, &id);
                let mut ctx = PolicyCtx {
                    tick,
                    rng: &mut rng,
                    world: &mut self.world,
                    bus: &mut self.bus,
                };
                if m.apply_policy_action(&action, &mut ctx) {
                    self.bus.emit(
                        tick,
                        "policy-vm",
                        EventKind::PolicyFired,
                        action.actor_id,
                        vec![action.target_entity],
                        serde_json::json!({ "policy": action.policy_name, "action": action.action_name }),
                        ChronicleTier::Silent,
                    );
                    break;
                }
            }
        }

        // Route v2 simulation events into affected sovereign actors' bounded WakeAlert queues.
        self.dispatch_v2_wake_alerts(tick);
        for ledger in self.world.ledgers.values_mut() {
            ledger.enforce_bounds();
        }

        // Phase 8: CommitAndDispatch (refresh truth for spectator snapshot parity)
        self.publish_all_truth();
    }

    fn dispatch_v2_wake_alerts(&mut self, tick: u64) {
        fn json_entity_id(val: &serde_json::Value) -> Option<EntityId> {
            if let Some(n) = val.as_u64() {
                return Some(EntityId(n));
            }
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                let digits = trimmed.strip_prefix('e').unwrap_or(trimmed);
                if let Ok(n) = digits.parse::<u64>() {
                    return Some(EntityId(n));
                }
            }
            None
        }

        fn collect_playable_actor(world: &WorldState, eid: EntityId, out: &mut BTreeSet<ActorId>) {
            if let Some(actor) = world.graph.actors.get(&eid) {
                if actor.active
                    && matches!(actor.actor_kind, ActorKind::Sovereign | ActorKind::Exile)
                {
                    out.insert(eid);
                }
            } else if let Some(Some(ctrl)) = world.graph.region_controller.get(&eid) {
                if let Some(actor) = world.graph.actors.get(ctrl) {
                    if actor.active
                        && matches!(actor.actor_kind, ActorKind::Sovereign | ActorKind::Exile)
                    {
                        out.insert(*ctrl);
                    }
                }
            }
        }

        const PAYLOAD_ENTITY_KEYS: [&str; 22] = [
            "actor",
            "actor_id",
            "actor_a",
            "actor_b",
            "creditor",
            "creditor_actor_id",
            "debtor",
            "debtor_actor_id",
            "owner",
            "owner_actor",
            "to_actor",
            "from_actor",
            "rival",
            "old_controller",
            "new_controller",
            "new_owner",
            "prev_owner",
            "conqueror",
            "lost_region",
            "region",
            "region_id",
            "origin_region_id",
        ];

        let mut queued: Vec<(ActorId, WakeAlert)> = Vec::new();

        for ev in &self.bus.current_tick_events {
            let kind_str = ev
                .payload
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let alert_spec: Option<(&'static str, AlertSeverity)> =
                if ev.kind == EventKind::RegionCaptured {
                    Some(("city_captured", AlertSeverity::High))
                } else if ev.kind == EventKind::SovereignExiled {
                    Some(("sovereign_exiled", AlertSeverity::High))
                } else {
                    match kind_str {
                        "first_contact" => Some(("first_contact", AlertSeverity::High)),
                        "border_dispute_opened" => {
                            Some(("border_dispute_opened", AlertSeverity::High))
                        }
                        "border_harassment" => Some(("border_harassment", AlertSeverity::Med)),
                        "border_militia_mustered" => {
                            Some(("border_militia_mustered", AlertSeverity::High))
                        }
                        "border_claim_seized" | "claim_seized" | "seam_seized" => {
                            Some(("border_claim_seized", AlertSeverity::High))
                        }
                        "workplace_strike" => Some(("workplace_strike", AlertSeverity::Med)),
                        "seam_depleted" => Some(("seam_depleted", AlertSeverity::Med)),
                        "credit_extended" => Some(("credit_extended", AlertSeverity::High)),
                        "credit_called" => Some(("credit_called", AlertSeverity::High)),
                        "credit_default" | "credit_defaulted" => {
                            Some(("credit_default", AlertSeverity::High))
                        }
                        "pioneer_arrived" | "city_founded" | "fob_founded" => {
                            Some(("pioneer_arrived", AlertSeverity::High))
                        }
                        "pioneer_intercepted" => Some(("pioneer_intercepted", AlertSeverity::High)),
                        _ if ev.chronicle_tier == ChronicleTier::Historic
                            && ev.payload.get("blueprint_id").is_some() =>
                        {
                            Some(("blueprint_invented", AlertSeverity::Med))
                        }
                        _ => None,
                    }
                };

            let Some((tag, severity)) = alert_spec else {
                continue;
            };

            let mut affected = BTreeSet::new();
            collect_playable_actor(&self.world, ev.primary_entity, &mut affected);
            for &sec in &ev.secondary_entities {
                collect_playable_actor(&self.world, sec, &mut affected);
            }
            if let Some(obj) = ev.payload.as_object() {
                for key in PAYLOAD_ENTITY_KEYS {
                    if let Some(val) = obj.get(key) {
                        if let Some(eid) = json_entity_id(val) {
                            collect_playable_actor(&self.world, eid, &mut affected);
                        }
                    }
                }
            }

            if affected.is_empty() {
                continue;
            }

            let detail = ev
                .payload
                .get("summary")
                .or_else(|| ev.payload.get("name"))
                .or_else(|| ev.payload.get("message"))
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("{tag} on {}", ev.primary_entity));

            for aid in affected {
                queued.push((
                    aid,
                    WakeAlert {
                        tick,
                        actor_id: aid,
                        severity,
                        tag: tag.to_string(),
                        entity_id: Some(ev.primary_entity),
                        detail: detail.clone(),
                    },
                ));
            }
        }

        for (aid, alert) in queued {
            let ledger = self
                .world
                .ledgers
                .entry(aid)
                .or_insert_with(|| EpistemicLedger::new(aid));
            ledger.push_alert_bounded(alert);
        }
    }

    pub fn step_n(&mut self, n: u64) {
        for _ in 0..n {
            self.tick();
        }
    }

    fn publish_all_truth(&mut self) {
        self.world.truth.clear();
        for m in &self.modules {
            m.publish_truth(&mut self.world);
        }
    }

    pub fn epistemic_diff(&self, actor_id: ActorId) -> Option<EpistemicDiffReport> {
        let ledger = self.world.ledgers.get(&actor_id)?;
        Some(compute_epistemic_diff(
            self.world.tick,
            actor_id,
            &self.world.graph,
            &self.world.truth,
            ledger,
        ))
    }

    pub fn module_states(&self) -> BTreeMap<String, serde_json::Value> {
        self.modules
            .iter()
            .map(|m| (m.schema().id, m.save_state()))
            .collect()
    }

    pub fn state_hash(&self) -> String {
        let mstates = self.module_states();
        self.world.canonical_hash(&mstates)
    }
}

struct WorldEpistemicCtx<'a> {
    world: &'a WorldState,
    actor_id: ActorId,
}

/// Ground-truth evaluator used STRICTLY for spectator `BLINDED BY LIE!` telemetry.
/// Never exposed to actor actions or ledgers.
struct WorldTruthEvalCtx<'a> {
    world: &'a WorldState,
    actor_id: ActorId,
}

impl<'a> EpistemicEvalContext for WorldTruthEvalCtx<'a> {
    fn actor_id(&self) -> ActorId {
        self.actor_id
    }
    fn current_tick(&self) -> u64 {
        self.world.tick
    }
    fn resolve_scope(&self, scope: &ScopeExpr) -> Vec<EntityId> {
        let ep = WorldEpistemicCtx {
            world: self.world,
            actor_id: self.actor_id,
        };
        ep.resolve_scope(scope)
    }
    fn get_metric(&self, entity_id: EntityId, metric: &str) -> Option<FieldValue> {
        self.world
            .truth
            .get_measured(entity_id, metric)
            .cloned()
            .or_else(|| self.world.truth.get_hidden(entity_id, metric).cloned())
    }
    fn eval_predicate(&self, entity_id: EntityId, name: &str, args: &[Arg]) -> bool {
        match name {
            "has_symptom" => {
                let sym = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                self.world
                    .truth
                    .entities
                    .get(&entity_id)
                    .map(|t| t.symptoms.contains(sym) || t.symptoms.contains(&format!("sym:{sym}")))
                    .unwrap_or(false)
            }
            _ => {
                let ep = WorldEpistemicCtx {
                    world: self.world,
                    actor_id: self.actor_id,
                };
                ep.eval_predicate(entity_id, name, args)
            }
        }
    }
}

impl<'a> EpistemicEvalContext for WorldEpistemicCtx<'a> {
    fn actor_id(&self) -> ActorId {
        self.actor_id
    }

    fn current_tick(&self) -> u64 {
        self.world.tick
    }

    fn resolve_scope(&self, scope: &ScopeExpr) -> Vec<EntityId> {
        match scope {
            ScopeExpr::OwnRegions => self.world.graph.actor_regions(self.actor_id),
            ScopeExpr::OwnSites => self.world.graph.actor_sites(self.actor_id),
            ScopeExpr::OwnRoutes => {
                let own: BTreeSet<RegionId> = self.world.graph.actor_regions(self.actor_id).into_iter().collect();
                self.world
                    .graph
                    .routes
                    .values()
                    .filter(|r| own.contains(&r.from_region) || own.contains(&r.to_region))
                    .map(|r| r.id)
                    .collect()
            }
            ScopeExpr::BorderRoutes => {
                let own: BTreeSet<RegionId> = self.world.graph.actor_regions(self.actor_id).into_iter().collect();
                self.world
                    .graph
                    .routes
                    .values()
                    .filter(|r| own.contains(&r.from_region) ^ own.contains(&r.to_region))
                    .map(|r| r.id)
                    .collect()
            }
            ScopeExpr::OwnEstates => {
                let own: BTreeSet<RegionId> = self.world.graph.actor_regions(self.actor_id).into_iter().collect();
                self.world
                    .graph
                    .estates
                    .values()
                    .filter(|e| own.contains(&e.region_id))
                    .map(|e| e.id)
                    .collect()
            }
            ScopeExpr::OwnArmies => self
                .world
                .graph
                .armies
                .values()
                .filter(|a| a.active && a.owner_actor_id == self.actor_id)
                .map(|a| a.id)
                .collect(),
            ScopeExpr::OwnCaravans => self
                .world
                .graph
                .caravans
                .values()
                .filter(|c| c.active && c.owner_actor_id == self.actor_id)
                .map(|c| c.id)
                .collect(),
            ScopeExpr::OwnArchives => {
                let own_sites: BTreeSet<SiteId> = self.world.graph.actor_sites(self.actor_id).into_iter().collect();
                self.world
                    .graph
                    .archives
                    .values()
                    .filter(|a| own_sites.contains(&a.site_id))
                    .map(|a| a.id)
                    .collect()
            }
            ScopeExpr::NamedRegion(name) => self
                .world
                .graph
                .regions
                .values()
                .filter(|r| r.name.eq_ignore_ascii_case(name) || r.id.to_string() == *name)
                .map(|r| r.id)
                .collect(),
            ScopeExpr::NamedRoute(name) => self
                .world
                .graph
                .routes
                .values()
                .filter(|r| r.name.eq_ignore_ascii_case(name) || r.id.to_string() == *name)
                .map(|r| r.id)
                .collect(),
            ScopeExpr::NamedSite(name) => self
                .world
                .graph
                .sites
                .values()
                .filter(|s| s.name.eq_ignore_ascii_case(name) || s.id.to_string() == *name)
                .map(|s| s.id)
                .collect(),
        }
    }

    fn get_metric(&self, entity_id: EntityId, metric: &str) -> Option<FieldValue> {
        let ledger = self.world.ledgers.get(&self.actor_id)?;
        if metric == "report_age" {
            return ledger
                .max_report_age(entity_id, self.world.tick)
                .map(|a| FieldValue::Int(a as i64));
        }
        ledger.get_field(entity_id, metric).map(|r| r.value.clone())
    }

    fn eval_predicate(&self, entity_id: EntityId, name: &str, args: &[Arg]) -> bool {
        let Some(ledger) = self.world.ledgers.get(&self.actor_id) else {
            return false;
        };
        match name {
            "has_symptom" => {
                let sym = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                ledger.has_symptom(entity_id, sym)
            }
            "is_contradicted" => {
                let field = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                ledger.is_contradicted(entity_id, field)
            }
            "is_unknown" => {
                let field = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                ledger.get_field(entity_id, field).is_none()
            }
            "border_with" => {
                let target_actor = args.first().and_then(|a| match &a.value {
                    policy_dsl::ValueLit::Int(n) if *n >= 0 => Some(EntityId(*n as u64)),
                    policy_dsl::ValueLit::Str(s) | policy_dsl::ValueLit::Ident(s) => {
                        let stripped = s.trim().strip_prefix('e').unwrap_or(s.trim());
                        if let Ok(id) = stripped.parse::<u64>() {
                            Some(EntityId(id))
                        } else {
                            self.world
                                .graph
                                .actors
                                .values()
                                .find(|act| act.name.eq_ignore_ascii_case(s))
                                .map(|act| act.id)
                        }
                    }
                    _ => None,
                });
                let Some(ta) = target_actor else {
                    return false;
                };
                if let Some(route) = self.world.graph.routes.get(&entity_id) {
                    let ca = self.world.graph.region_controller.get(&route.from_region).copied().flatten();
                    let cb = self.world.graph.region_controller.get(&route.to_region).copied().flatten();
                    (ca == Some(self.actor_id) && cb == Some(ta))
                        || (cb == Some(self.actor_id) && ca == Some(ta))
                } else if self.world.graph.regions.contains_key(&entity_id) {
                    self.world
                        .graph
                        .neighbor_regions(entity_id)
                        .into_iter()
                        .any(|nb| self.world.graph.region_controller.get(&nb).copied().flatten() == Some(ta))
                } else {
                    false
                }
            }
            "foreign_army_sighted" => {
                // Only true if actor's ledger knows of a foreign army in or adjacent to `entity_id`.
                self.world.graph.armies.values().any(|a| {
                    a.active
                        && a.owner_actor_id != self.actor_id
                        && ledger
                            .get_field(a.id, "location_region")
                            .and_then(|r| r.value.as_entity())
                            .map(|rid| rid == entity_id || self.world.graph.neighbor_regions(entity_id).contains(&rid))
                            .unwrap_or(false)
                })
            }
            _ => false,
        }
    }
}
