use crate::module::{LegendsCtx, OrderCtx, PolicyCtx, SimModule, TickCtx};
use crate::truth::{compute_epistemic_diff, EpistemicLedger};
use crate::world::{EventBus, WorldState};
use policy_dsl::{
    parse_policy, Arg, CompiledPolicy, EpistemicEvalContext, PolicyAction, PolicySchemaRegistry,
    PolicyVm, ScopeExpr, ValidationReport,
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
        Ok(report)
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
                                serde_json::json!({ "verb": order.verb, "note": note }),
                                ChronicleTier::Minor,
                            );
                        }
                        OrderOutcome::Rejected { reason } => {
                            self.bus.emit(
                                tick,
                                &id,
                                EventKind::OrderRejected,
                                order.actor_id,
                                vec![],
                                serde_json::json!({ "verb": order.verb, "reason": reason }),
                                ChronicleTier::Silent,
                            );
                        }
                    }
                    break;
                }
            }
            if !handled {
                self.bus.emit(
                    tick,
                    "kernel",
                    EventKind::OrderRejected,
                    order.actor_id,
                    vec![],
                    serde_json::json!({ "verb": order.verb, "reason": "no module handles verb" }),
                    ChronicleTier::Silent,
                );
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
        let mut cooldowns = std::mem::take(&mut self.world.policy_cooldowns);
        for aid in actor_ids {
            let policies = self.world.policies.get(&aid).cloned().unwrap_or_default();
            if policies.is_empty() {
                continue;
            }
            let cap = self.world.bureaucratic_capacity(aid);
            let ctx = WorldEpistemicCtx {
                world: &self.world,
                actor_id: aid,
            };
            let eval = PolicyVm::evaluate_actor(&policies, &mut cooldowns, cap, self.world.seed, &ctx);
            all_actions.extend(eval.actions);
        }
        self.world.policy_cooldowns = cooldowns;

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
                    ledger.pending_alerts.push(WakeAlert {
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

        // Phase 8: CommitAndDispatch (refresh truth for spectator snapshot parity)
        self.publish_all_truth();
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
