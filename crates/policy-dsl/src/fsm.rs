use crate::ast::{ActionCall, BoolExpr, PolicyAction, ScopeExpr};
use crate::vm::{eval_bool, EpistemicEvalContext};
use protocol::{ActorId, EntityId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A single state transition inside a classical SiltLang Finite State Machine (mini-AI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FsmTransition {
    pub from_state: String,
    pub condition: BoolExpr,
    pub actions: Vec<ActionCall>,
    pub to_state: String,
}

/// Deterministic stateful mini-AI authored by an agent in SiltLang and persisted per actor.
/// Evaluates strictly against the actor's EpistemicLedger (so Governor lies can blind an FSM!).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledFsm {
    pub name: String,
    pub source: String,
    pub scope: ScopeExpr,
    pub init_state: String,
    pub transitions: Vec<FsmTransition>,
    #[serde(default)]
    pub entity_states: BTreeMap<EntityId, String>,
    #[serde(default)]
    pub trigger_count: u64,
    #[serde(default)]
    pub last_fired_tick: u64,
    #[serde(default)]
    pub created_tick: u64,
}

/// Spectator-only telemetry trace showing policy/FSM executions AND cases where a lie blinded a rule!
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyTraceEntry {
    pub tick: u64,
    pub actor_id: ActorId,
    pub rule_name: String,
    pub is_fsm: bool,
    pub entity_id: EntityId,
    pub outcome: String, // "fired" | "transitioned" | "blinded_by_lie"
    pub detail: String,
    #[serde(default)]
    pub from_state: Option<String>,
    #[serde(default)]
    pub to_state: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct FsmStepOutput {
    pub actions: Vec<PolicyAction>,
    pub transitions: Vec<(String, EntityId, String, String)>, // (fsm_name, entity, from, to)
    pub blinded: Vec<(String, EntityId, String, String)>,     // (fsm_name, entity, current_state, would_be_next)
}

impl CompiledFsm {
    /// Step this FSM over all scoped entities using the actor's EpistemicLedger.
    /// Optionally compares against a ground-truth context strictly for spectator `BLINDED BY LIE!` telemetry.
    pub fn evaluate<C: EpistemicEvalContext, T: EpistemicEvalContext>(
        &mut self,
        epistemic_ctx: &C,
        truth_ctx: Option<&T>,
    ) -> FsmStepOutput {
        let mut out = FsmStepOutput::default();
        let actor_id = epistemic_ctx.actor_id();
        let tick = epistemic_ctx.current_tick();
        let targets = epistemic_ctx.resolve_scope(&self.scope);

        for eid in targets {
            let cur_state = self
                .entity_states
                .entry(eid)
                .or_insert_with(|| self.init_state.clone())
                .clone();

            let mut fired = false;
            for tr in &self.transitions {
                if !tr.from_state.eq_ignore_ascii_case(&cur_state) && tr.from_state != "*" {
                    continue;
                }
                if eval_bool(&tr.condition, eid, epistemic_ctx) {
                    self.entity_states.insert(eid, tr.to_state.clone());
                    self.trigger_count += 1;
                    self.last_fired_tick = tick;
                    out.transitions.push((
                        self.name.clone(),
                        eid,
                        cur_state.clone(),
                        tr.to_state.clone(),
                    ));
                    for act in &tr.actions {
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
                        out.actions.push(PolicyAction {
                            policy_name: format!("fsm:{}", self.name),
                            actor_id,
                            target_entity: eid,
                            action_name: act.name.clone(),
                            positional,
                            named,
                        });
                    }
                    fired = true;
                    break;
                }
            }

            // Spectator-only check: did ground truth satisfy a transition that the epistemic ledger missed?
            if !fired {
                if let Some(tctx) = truth_ctx {
                    for tr in &self.transitions {
                        if !tr.from_state.eq_ignore_ascii_case(&cur_state) && tr.from_state != "*" {
                            continue;
                        }
                        if eval_bool(&tr.condition, eid, tctx) {
                            out.blinded.push((
                                self.name.clone(),
                                eid,
                                cur_state.clone(),
                                tr.to_state.clone(),
                            ));
                            break;
                        }
                    }
                }
            }
        }

        out
    }
}
