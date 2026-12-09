use crate::ast::{ActionCall, BoolExpr, PolicyAst};
use crate::fsm::CompiledFsm;
use protocol::{ActionSpec, ModuleSchema, PredicateSpec};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default)]
pub struct PolicySchemaRegistry {
    pub predicates: BTreeMap<String, PredicateSpec>,
    pub actions: BTreeMap<String, ActionSpec>,
    pub readable_metrics: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl PolicySchemaRegistry {
    /// Core built-in v1 predicates, actions, and epistemic metrics.
    pub fn with_core_defaults() -> Self {
        let mut reg = Self::default();
        for (name, arity, summary) in [
            ("has_symptom", 1, "True if actor's ledger records symptom token on target"),
            ("is_contradicted", 1, "True if field has cross-source contradiction flag"),
            ("is_unknown", 1, "True if field is unobserved (Blind) in actor's ledger"),
            ("border_with", 1, "True if route/region borders named actor"),
            ("foreign_army_sighted", 0, "True if actor's ledger reports foreign army nearby"),
        ] {
            reg.predicates.insert(
                name.to_string(),
                PredicateSpec {
                    name: name.to_string(),
                    arity,
                    summary: summary.to_string(),
                },
            );
        }

        // Core domestic, defensive posture, bureaucracy & alert actions (v1 boundary).
        for (name, arity, summary) in [
            ("set_ration", 1, "Adjust regional food ration multiplier (0.4..1.2)"),
            ("set_tax", 1, "Adjust regional tax rate (0.05..0.50)"),
            ("tariff", 2, "Set border route tariff(resource, rate)"),
            ("halt_export", 1, "Suspend outbound caravans of resource"),
            ("fund_estate", 2, "Transfer stipend to regional estate(kind, amount)"),
            ("apply_treatment", 1, "Apply learned field treatment tag in region"),
            ("repair_infra", 1, "Spend salvage to maintain pre-collapse infrastructure"),
            ("dispatch_auditor", 0, "Dispatch physical auditor from capital to target region"),
            ("set_report_interval", 1, "Change bureaucratic courier dispatch cadence"),
            ("fund_scribes", 1, "Increase scribal archive budget"),
            ("recopy_archive", 0, "Refresh degrading entries in target archive"),
            ("inspect_couriers", 1, "Set border route courier inspection probability (0..1)"),
            ("reinforce_garrison", 1, "Raise local defensive garrison toward min strength"),
            ("patrol_route", 0, "Increase route patrol against raids"),
            ("intercept_hostile", 0, "Commit defensive force against hostile incursion"),
            ("subsidize", 2, "Subsidize local market resource(resource, amount)"),
            ("commission_healers", 0, "Commission town healers against outbreaks in target region"),
            ("quarantine", 0, "Enact public health quarantine in target region"),
            ("sponsor_festival", 0, "Sponsor civic festival to boost morale and reduce unrest"),
            ("plant_reeds", 0, "Plant salt-remediation reeds in target region"),
            ("dispatch_supply", 0, "Dispatch fresh supply convoy to active citizen levy"),
            ("demobilize", 0, "Demobilize active citizen levy back to home workplaces"),
            ("alert", 2, "Emit wake-up alert(LOW|MED|HIGH, tag)"),
        ] {
            reg.actions.insert(
                name.to_string(),
                ActionSpec {
                    name: name.to_string(),
                    arity,
                    summary: summary.to_string(),
                },
            );
        }

        for metric in [
            "reported_food_days",
            "stocks.food",
            "stocks.water",
            "stocks.salvage",
            "stocks.spores",
            "report_age",
            "manifest_gap",
            "unrest",
            "heresy_pressure",
            "literacy",
            "archive_clarity",
            "garrison_strength",
            "route_hazard",
            "estate.loyalty",
            "estate.influence",
        ] {
            reg.readable_metrics.insert(metric.to_string());
        }

        reg
    }

    pub fn register_module_schema(&mut self, schema: &ModuleSchema) {
        for p in &schema.policy_predicates {
            self.predicates.insert(p.name.clone(), p.clone());
        }
        for a in &schema.policy_actions {
            self.actions.insert(a.name.clone(), a.clone());
        }
        for m in &schema.metrics {
            if m.policy_readable {
                self.readable_metrics.insert(m.key.clone());
            }
        }
    }

    pub fn validate(&self, ast: &PolicyAst) -> ValidationReport {
        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        if ast.name.is_empty() {
            errors.push("policy name cannot be empty".to_string());
        }
        if ast.actions.is_empty() {
            errors.push("policy must specify at least one DO action".to_string());
        }

        if let Some(cond) = &ast.condition {
            self.validate_expr(cond, &mut errors, &mut warnings);
        }
        for act in &ast.actions {
            self.validate_action(act, &mut errors);
        }

        ValidationReport {
            valid: errors.is_empty(),
            errors,
            warnings,
        }
    }

    pub fn validate_fsm(&self, fsm: &CompiledFsm) -> ValidationReport {
        let mut errors = Vec::new();
        let warnings = Vec::new();

        if fsm.name.is_empty() {
            errors.push("fsm name cannot be empty".to_string());
        }
        if fsm.transitions.is_empty() {
            errors.push("fsm must specify at least one transition".to_string());
        }
        if fsm.transitions.len() > 32 {
            errors.push(format!(
                "fsm '{}' has {} transitions (max 32)",
                fsm.name,
                fsm.transitions.len()
            ));
        }

        let mut states = BTreeSet::new();
        states.insert(fsm.init_state.clone());
        for tr in &fsm.transitions {
            if tr.from_state != "*" {
                states.insert(tr.from_state.clone());
            }
            states.insert(tr.to_state.clone());
        }
        if states.len() > 16 {
            errors.push(format!(
                "fsm '{}' has {} states (max 16)",
                fsm.name,
                states.len()
            ));
        }

        for tr in &fsm.transitions {
            self.validate_expr_strict(&tr.condition, &mut errors);
            for act in &tr.actions {
                self.validate_action(act, &mut errors);
            }
        }

        ValidationReport {
            valid: errors.is_empty(),
            errors,
            warnings,
        }
    }

    fn validate_expr_strict(&self, expr: &BoolExpr, errors: &mut Vec<String>) {
        match expr {
            BoolExpr::Or(a, b) | BoolExpr::And(a, b) => {
                self.validate_expr_strict(a, errors);
                self.validate_expr_strict(b, errors);
            }
            BoolExpr::Not(inner) => self.validate_expr_strict(inner, errors),
            BoolExpr::Compare { metric, .. } => {
                if !self.readable_metrics.contains(metric) {
                    errors.push(format!(
                        "unknown metric '{metric}' in fsm condition (not in active schema registry)"
                    ));
                }
            }
            BoolExpr::Predicate { name, args } => {
                if let Some(spec) = self.predicates.get(name) {
                    if args.len() != spec.arity {
                        errors.push(format!(
                            "predicate '{name}' expects {} arg(s), got {}",
                            spec.arity,
                            args.len()
                        ));
                    }
                } else {
                    errors.push(format!("unknown predicate '{name}'"));
                }
            }
        }
    }

    fn validate_expr(&self, expr: &BoolExpr, errors: &mut Vec<String>, warnings: &mut Vec<String>) {
        match expr {
            BoolExpr::Or(a, b) | BoolExpr::And(a, b) => {
                self.validate_expr(a, errors, warnings);
                self.validate_expr(b, errors, warnings);
            }
            BoolExpr::Not(inner) => self.validate_expr(inner, errors, warnings),
            BoolExpr::Compare { metric, .. } => {
                if !self.readable_metrics.contains(metric) {
                    warnings.push(format!(
                        "metric '{metric}' is not in active schema registry (will evaluate false if unobserved)"
                    ));
                }
            }
            BoolExpr::Predicate { name, args } => {
                if let Some(spec) = self.predicates.get(name) {
                    if args.len() != spec.arity {
                        errors.push(format!(
                            "predicate '{name}' expects {} arg(s), got {}",
                            spec.arity,
                            args.len()
                        ));
                    }
                } else {
                    errors.push(format!("unknown predicate '{name}'"));
                }
            }
        }
    }

    fn validate_action(&self, act: &ActionCall, errors: &mut Vec<String>) {
        // Guard v1 boundary explicitly with helpful error messages for agents.
        if matches!(
            act.name.as_str(),
            "invade" | "attack" | "army_march" | "declare_war" | "send_courier" | "purge"
        ) {
            errors.push(format!(
                "action '{}' is disallowed in Policy DSL v1; use explicit `silt order` or `silt courier` instead",
                act.name
            ));
            return;
        }
        if let Some(spec) = self.actions.get(&act.name) {
            if act.args.len() != spec.arity {
                errors.push(format!(
                    "action '{}' expects {} arg(s), got {}",
                    act.name,
                    spec.arity,
                    act.args.len()
                ));
            }
        } else {
            errors.push(format!("unknown action '{}'", act.name));
        }
    }
}
