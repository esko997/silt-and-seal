use crate::ast::*;
use protocol::{ActorId, EntityId, FieldValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Read-only epistemic interface supplied by `sim-core` for a single `ActorId`.
/// Strictly exposes ONLY the actor's `EpistemicLedger` — never `TruthRegistry`.
pub trait EpistemicEvalContext {
    fn actor_id(&self) -> ActorId;
    fn current_tick(&self) -> u64;
    fn resolve_scope(&self, scope: &ScopeExpr) -> Vec<EntityId>;
    fn get_metric(&self, entity_id: EntityId, metric: &str) -> Option<FieldValue>;
    fn eval_predicate(&self, entity_id: EntityId, name: &str, args: &[Arg]) -> bool;
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PolicyCooldowns {
    /// `(actor_id, policy_name, target_entity) -> last_fired_tick`
    #[serde(with = "protocol::vec_map")]
    pub last_fired: BTreeMap<(ActorId, String, EntityId), u64>,
}

#[derive(Debug, Clone, Default)]
pub struct PolicyEvalResult {
    pub actions: Vec<PolicyAction>,
    pub slipped_count: usize,
}

pub struct PolicyVm;

impl PolicyVm {
    /// Dry-run a single policy AST against an actor's EpistemicLedger without mutating state.
    pub fn dry_run<C: EpistemicEvalContext>(ast: &PolicyAst, ctx: &C) -> Vec<EntityId> {
        ctx.resolve_scope(&ast.scope)
            .into_iter()
            .filter(|&eid| {
                ast.condition
                    .as_ref()
                    .map(|c| eval_bool(c, eid, ctx))
                    .unwrap_or(true)
            })
            .collect()
    }

    /// Evaluate all compiled policies for one actor in descending priority order.
    pub fn evaluate_actor<C: EpistemicEvalContext>(
        policies: &[CompiledPolicy],
        cooldowns: &mut PolicyCooldowns,
        bureaucratic_capacity: usize,
        world_seed: u64,
        ctx: &C,
    ) -> PolicyEvalResult {
        let actor_id = ctx.actor_id();
        let tick = ctx.current_tick();

        let mut sorted: Vec<&CompiledPolicy> = policies.iter().collect();
        sorted.sort_by(|a, b| {
            b.ast
                .priority
                .cmp(&a.ast.priority)
                .then_with(|| a.ast.name.cmp(&b.ast.name))
        });

        let overload = sorted.len().saturating_sub(bureaucratic_capacity);
        let slip_prob = (overload as f64 * 0.05).min(0.60);

        let mut result = PolicyEvalResult::default();

        for (idx, compiled) in sorted.into_iter().enumerate() {
            let ast = &compiled.ast;
            let targets = ctx.resolve_scope(&ast.scope);
            for eid in targets {
                // Cooldown check
                if ast.cooldown > 0 {
                    if let Some(&last) =
                        cooldowns
                            .last_fired
                            .get(&(actor_id, ast.name.clone(), eid))
                    {
                        if tick < last.saturating_add(ast.cooldown) {
                            continue;
                        }
                    }
                }

                let matched = ast
                    .condition
                    .as_ref()
                    .map(|c| eval_bool(c, eid, ctx))
                    .unwrap_or(true);
                if !matched {
                    continue;
                }

                // Bureaucratic overload slippage hits lower-priority rules beyond capacity.
                if idx >= bureaucratic_capacity && slip_prob > 0.0 {
                    let h = mix_u64(world_seed ^ tick ^ (actor_id.0 << 16) ^ eid.0 ^ (idx as u64));
                    let roll = (h % 10_000) as f64 / 10_000.0;
                    if roll < slip_prob {
                        result.slipped_count += 1;
                        continue;
                    }
                }

                cooldowns
                    .last_fired
                    .insert((actor_id, ast.name.clone(), eid), tick);

                for act in &ast.actions {
                    let mut positional = Vec::new();
                    let mut named = BTreeMap::new();
                    for a in &act.args {
                        let fv = a.value.to_field_value();
                        if let Some(k) = &a.name {
                            named.insert(k.clone(), fv);
                        } else {
                            positional.push(fv);
                        }
                    }
                    result.actions.push(PolicyAction {
                        policy_name: ast.name.clone(),
                        actor_id,
                        target_entity: eid,
                        action_name: act.name.clone(),
                        positional,
                        named,
                    });
                }
            }
        }

        result
    }
}

pub(crate) fn eval_bool<C: EpistemicEvalContext>(expr: &BoolExpr, entity_id: EntityId, ctx: &C) -> bool {
    match expr {
        BoolExpr::Or(a, b) => eval_bool(a, entity_id, ctx) || eval_bool(b, entity_id, ctx),
        BoolExpr::And(a, b) => eval_bool(a, entity_id, ctx) && eval_bool(b, entity_id, ctx),
        BoolExpr::Not(inner) => !eval_bool(inner, entity_id, ctx),
        BoolExpr::Predicate { name, args } => ctx.eval_predicate(entity_id, name, args),
        BoolExpr::Compare { metric, op, value } => {
            // Unobserved (Blind) fields evaluate to false!
            let Some(actual) = ctx.get_metric(entity_id, metric) else {
                return false;
            };
            compare_values(&actual, *op, value)
        }
    }
}

fn compare_values(actual: &FieldValue, op: CompOp, rhs: &ValueLit) -> bool {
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

fn mix_u64(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^= x >> 33;
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_policy;
    use crate::validator::PolicySchemaRegistry;
    use protocol::EntityId;

    struct MockCtx {
        actor: ActorId,
        tick: u64,
        regions: Vec<EntityId>,
        metrics: BTreeMap<(EntityId, String), FieldValue>,
        symptoms: BTreeMap<EntityId, Vec<String>>,
    }

    impl EpistemicEvalContext for MockCtx {
        fn actor_id(&self) -> ActorId {
            self.actor
        }
        fn current_tick(&self) -> u64 {
            self.tick
        }
        fn resolve_scope(&self, _scope: &ScopeExpr) -> Vec<EntityId> {
            self.regions.clone()
        }
        fn get_metric(&self, entity_id: EntityId, metric: &str) -> Option<FieldValue> {
            self.metrics.get(&(entity_id, metric.to_string())).cloned()
        }
        fn eval_predicate(&self, entity_id: EntityId, name: &str, args: &[Arg]) -> bool {
            match name {
                "has_symptom" => {
                    let sym = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                    self.symptoms
                        .get(&entity_id)
                        .map(|v| v.iter().any(|s| s == sym))
                        .unwrap_or(false)
                }
                "is_unknown" => {
                    let m = args.first().and_then(|a| a.value.as_str()).unwrap_or("");
                    self.get_metric(entity_id, m).is_none()
                }
                _ => false,
            }
        }
    }

    #[test]
    fn parse_validate_and_eval_epistemic_blindness() {
        let src = r#"
            POLICY drought_ration PRIORITY 10 COOLDOWN 5
              SCOPE own.regions WHERE reported_food_days < 20 OR has_symptom("soil_crust_white")
              DO set_ration(0.6), alert(HIGH, "drought_ration")
        "#;
        let ast = parse_policy(src).expect("should parse");
        let reg = PolicySchemaRegistry::with_core_defaults();
        let report = reg.validate(&ast);
        assert!(report.valid, "errors: {:?}", report.errors);

        let r1 = EntityId(1);
        let r2 = EntityId(2);
        let mut metrics = BTreeMap::new();
        // r1 looks healthy on paper (e.g., falsified ledger!), r2 is blind
        metrics.insert((r1, "reported_food_days".to_string()), FieldValue::Int(45));
        let mut symptoms = BTreeMap::new();
        symptoms.insert(r2, vec!["soil_crust_white".to_string()]);

        let ctx = MockCtx {
            actor: EntityId(100),
            tick: 10,
            regions: vec![r1, r2],
            metrics,
            symptoms,
        };

        let mut cd = PolicyCooldowns::default();
        let compiled = vec![CompiledPolicy {
            source: src.to_string(),
            ast,
            created_tick: 0,
        }];
        let res = PolicyVm::evaluate_actor(&compiled, &mut cd, 6, 42, &ctx);
        // Only r2 matches (via symptom), r1 is blinded by inflated reported_food_days=45
        assert_eq!(res.actions.len(), 2);
        assert_eq!(res.actions[0].target_entity, r2);
        assert_eq!(res.actions[0].action_name, "set_ration");

        // Cooldown prevents refiring on tick 12
        let ctx2 = MockCtx { tick: 12, ..ctx };
        let res2 = PolicyVm::evaluate_actor(&compiled, &mut cd, 6, 42, &ctx2);
        assert!(res2.actions.is_empty());
    }

    #[test]
    fn rejects_offensive_actions_in_v1() {
        let src = r#"
            POLICY bad_war SCOPE own.regions DO invade("north")
        "#;
        let ast = parse_policy(src).unwrap();
        let reg = PolicySchemaRegistry::with_core_defaults();
        let rep = reg.validate(&ast);
        assert!(!rep.valid);
        assert!(rep.errors[0].contains("disallowed in Policy DSL v1"));
    }

    #[test]
    fn evaluates_economic_frontier_actions_and_metrics() {
        use protocol::{
            ActionSpec, EntityKind, MetricDescriptor, MetricVisibility, ModuleSchema, TickPhase,
        };

        let mut reg = PolicySchemaRegistry::with_core_defaults();
        reg.register_module_schema(&ModuleSchema {
            id: "policy.v1".into(),
            slot: Some("policy".into()),
            phase: TickPhase::EpistemicAndComms,
            depends_on: vec![],
            metrics: [
                "stocks.coal",
                "stocks.iron_ingot",
                "stocks.copper_ore",
                "stocks.crude_oil",
                "stocks.grain",
                "stocks.tools",
                "currency.fx",
                "trade.clearing_net",
                "frontier.border_disputes",
                "river.effluent",
                "house.strikes",
            ]
            .into_iter()
            .map(|k| MetricDescriptor {
                key: k.into(),
                entity_kind: EntityKind::Region,
                visibility: MetricVisibility::Measured,
                unit: "val".into(),
                policy_readable: true,
            })
            .collect(),
            symptoms: vec![],
            order_verbs: vec![],
            policy_predicates: vec![],
            policy_actions: vec![
                ActionSpec {
                    name: "prospect".into(),
                    arity: 0,
                    summary: "prospect".into(),
                },
                ActionSpec {
                    name: "mint_coin".into(),
                    arity: 0,
                    summary: "mint_coin".into(),
                },
                ActionSpec {
                    name: "export_floor".into(),
                    arity: 2,
                    summary: "export_floor".into(),
                },
                ActionSpec {
                    name: "settle_clearing".into(),
                    arity: 0,
                    summary: "settle_clearing".into(),
                },
                ActionSpec {
                    name: "raise_levy".into(),
                    arity: 0,
                    summary: "raise_levy".into(),
                },
            ],
        });

        let src = r#"
            POLICY econ_frontier PRIORITY 20 COOLDOWN 6
              SCOPE own.regions
              WHERE stocks.coal < 10 AND frontier.border_disputes > 0
              DO prospect(), mint_coin(), export_floor("coal", 15), settle_clearing(), raise_levy()
        "#;
        let ast = parse_policy(src).expect("economic/frontier policy should parse");
        let rep = reg.validate(&ast);
        assert!(rep.valid, "unexpected validation errors: {:?}", rep.errors);
        assert!(rep.warnings.is_empty(), "unexpected warnings: {:?}", rep.warnings);

        let r1 = EntityId(10);
        let mut metrics = BTreeMap::new();
        metrics.insert((r1, "stocks.coal".into()), FieldValue::Int(4));
        metrics.insert((r1, "frontier.border_disputes".into()), FieldValue::Int(1));

        let ctx = MockCtx {
            actor: EntityId(100),
            tick: 12,
            regions: vec![r1],
            metrics,
            symptoms: BTreeMap::new(),
        };
        let mut cd = PolicyCooldowns::default();
        let compiled = vec![CompiledPolicy {
            source: src.to_string(),
            ast,
            created_tick: 0,
        }];
        let res = PolicyVm::evaluate_actor(&compiled, &mut cd, 8, 7, &ctx);
        assert_eq!(res.actions.len(), 5);
        assert_eq!(
            res.actions[0].as_economic_frontier(),
            Some(EconomicPolicyAction::Prospect)
        );
        assert_eq!(
            res.actions[1].as_economic_frontier(),
            Some(EconomicPolicyAction::MintCoin)
        );
        assert_eq!(
            res.actions[2].as_economic_frontier(),
            Some(EconomicPolicyAction::SetExportFloor {
                commodity: "coal".into(),
                min_stock: 15,
            })
        );
        assert_eq!(
            res.actions[3].as_economic_frontier(),
            Some(EconomicPolicyAction::SettleClearing)
        );
        assert_eq!(
            res.actions[4].as_economic_frontier(),
            Some(EconomicPolicyAction::RaiseLevy)
        );
    }
}
