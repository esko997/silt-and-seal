use crate::graph::EntityGraph;
use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TruthEntityData {
    pub measured: BTreeMap<String, FieldValue>,
    pub hidden: BTreeMap<String, FieldValue>,
    pub symptoms: BTreeSet<String>,
}

/// Engine + Spectator-only ground-truth snapshot for the current tick.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TruthRegistry {
    pub entities: BTreeMap<EntityId, TruthEntityData>,
}

impl TruthRegistry {
    pub fn clear(&mut self) {
        self.entities.clear();
    }

    pub fn set_measured(&mut self, entity_id: EntityId, key: impl Into<String>, value: FieldValue) {
        self.entities
            .entry(entity_id)
            .or_default()
            .measured
            .insert(key.into(), value);
    }

    pub fn set_hidden(&mut self, entity_id: EntityId, key: impl Into<String>, value: FieldValue) {
        self.entities
            .entry(entity_id)
            .or_default()
            .hidden
            .insert(key.into(), value);
    }

    pub fn add_symptom(&mut self, entity_id: EntityId, token: impl Into<String>) {
        self.entities
            .entry(entity_id)
            .or_default()
            .symptoms
            .insert(token.into());
    }

    pub fn get_measured(&self, entity_id: EntityId, key: &str) -> Option<&FieldValue> {
        self.entities.get(&entity_id)?.measured.get(key)
    }

    pub fn get_hidden(&self, entity_id: EntityId, key: &str) -> Option<&FieldValue> {
        self.entities.get(&entity_id)?.hidden.get(key)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EntityBelief {
    pub entity_id: EntityId,
    pub entity_kind: EntityKind,
    pub fields: BTreeMap<String, BeliefRecord>,
    pub symptoms: BTreeMap<String, SymptomBelief>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderOutcomeRecord {
    pub tick: Tick,
    pub verb: String,
    pub accepted: bool,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpistemicLedger {
    pub actor_id: ActorId,
    pub entities: BTreeMap<EntityId, EntityBelief>,
    pub courier_inbox: Vec<DeliveredCourier>,
    pub contradictions: Vec<ContradictionFlag>,
    pub pending_alerts: Vec<WakeAlert>,
    pub experiment_log: Vec<String>,
    #[serde(default)]
    pub recent_order_outcomes: Vec<OrderOutcomeRecord>,
}

impl EpistemicLedger {
    pub fn new(actor_id: ActorId) -> Self {
        Self {
            actor_id,
            entities: BTreeMap::new(),
            courier_inbox: Vec::new(),
            contradictions: Vec::new(),
            pending_alerts: Vec::new(),
            experiment_log: Vec::new(),
            recent_order_outcomes: Vec::new(),
        }
    }

    pub fn push_order_outcome(&mut self, rec: OrderOutcomeRecord) {
        const CAP: usize = 16;
        self.recent_order_outcomes.push(rec);
        if self.recent_order_outcomes.len() > CAP {
            let excess = self.recent_order_outcomes.len() - CAP;
            self.recent_order_outcomes.drain(0..excess);
        }
    }

    /// Push a `WakeAlert` with 15-tick deduplication on `(tag, entity_id)` and a 64-entry ring buffer.
    pub fn push_alert_bounded(&mut self, alert: WakeAlert) {
        const CAP: usize = 64;
        const DEDUP_TICKS: u64 = 15;
        let is_dup = self.pending_alerts.iter().rev().any(|prev| {
            prev.tag == alert.tag
                && prev.entity_id == alert.entity_id
                && alert.tick.saturating_sub(prev.tick) < DEDUP_TICKS
        });
        if is_dup {
            return;
        }
        self.pending_alerts.push(alert);
        if self.pending_alerts.len() > CAP {
            let excess = self.pending_alerts.len() - CAP;
            self.pending_alerts.drain(0..excess);
        }
    }

    pub fn push_contradiction_bounded(&mut self, flag: ContradictionFlag) {
        const CAP: usize = 64;
        self.contradictions.push(flag);
        if self.contradictions.len() > CAP {
            let excess = self.contradictions.len() - CAP;
            self.contradictions.drain(0..excess);
        }
    }

    pub fn push_experiment_bounded(&mut self, entry: String) {
        const CAP: usize = 32;
        self.experiment_log.push(entry);
        if self.experiment_log.len() > CAP {
            let excess = self.experiment_log.len() - CAP;
            self.experiment_log.drain(0..excess);
        }
    }

    /// Enforce ring-buffer caps across all append-only ledger logs so long runs never grow unbounded.
    pub fn enforce_bounds(&mut self) {
        if self.pending_alerts.len() > 64 {
            let excess = self.pending_alerts.len() - 64;
            self.pending_alerts.drain(0..excess);
        }
        if self.contradictions.len() > 64 {
            let excess = self.contradictions.len() - 64;
            self.contradictions.drain(0..excess);
        }
        if self.experiment_log.len() > 32 {
            let excess = self.experiment_log.len() - 32;
            self.experiment_log.drain(0..excess);
        }
        if self.recent_order_outcomes.len() > 16 {
            let excess = self.recent_order_outcomes.len() - 16;
            self.recent_order_outcomes.drain(0..excess);
        }
    }

    pub fn upsert_field(
        &mut self,
        entity_id: EntityId,
        entity_kind: EntityKind,
        key: impl Into<String>,
        record: BeliefRecord,
    ) {
        let entry = self
            .entities
            .entry(entity_id)
            .or_insert_with(|| EntityBelief {
                entity_id,
                entity_kind,
                fields: BTreeMap::new(),
                symptoms: BTreeMap::new(),
            });
        entry.fields.insert(key.into(), record);
    }

    pub fn set_symptoms(
        &mut self,
        entity_id: EntityId,
        entity_kind: EntityKind,
        tokens: &BTreeSet<String>,
        observed_tick: u64,
        source: InfoSource,
    ) {
        let entry = self
            .entities
            .entry(entity_id)
            .or_insert_with(|| EntityBelief {
                entity_id,
                entity_kind,
                fields: BTreeMap::new(),
                symptoms: BTreeMap::new(),
            });
        entry.symptoms.clear();
        for tok in tokens {
            entry.symptoms.insert(
                tok.clone(),
                SymptomBelief {
                    token: tok.clone(),
                    observed_tick,
                    source: source.clone(),
                },
            );
        }
    }

    pub fn get_field(&self, entity_id: EntityId, key: &str) -> Option<&BeliefRecord> {
        self.entities.get(&entity_id)?.fields.get(key)
    }

    pub fn entity_has_active_deception(&self, entity_id: EntityId) -> bool {
        self.entities
            .get(&entity_id)
            .map(|b| b.fields.values().any(|r| r.deception_trace.is_some()))
            .unwrap_or(false)
    }

    pub fn has_symptom(&self, entity_id: EntityId, token: &str) -> bool {
        let norm = token.strip_prefix("sym:").unwrap_or(token);
        self.entities
            .get(&entity_id)
            .map(|e| {
                e.symptoms.contains_key(token)
                    || e.symptoms.contains_key(&format!("sym:{norm}"))
                    || e.symptoms.contains_key(norm)
            })
            .unwrap_or(false)
    }

    pub fn max_report_age(&self, entity_id: EntityId, current_tick: u64) -> Option<u64> {
        let e = self.entities.get(&entity_id)?;
        e.fields.values().map(|r| r.age_ticks(current_tick)).max()
    }

    pub fn is_contradicted(&self, entity_id: EntityId, field: &str) -> bool {
        self.entities
            .get(&entity_id)
            .and_then(|e| e.fields.get(field))
            .map(|r| r.audit_status == AuditStatus::Contradicted)
            .unwrap_or(false)
    }
}

/// Computes the Spectator "Ground Truth vs. Belief" diff for one Actor.
pub fn compute_epistemic_diff(
    tick: u64,
    actor_id: ActorId,
    graph: &EntityGraph,
    truth: &TruthRegistry,
    ledger: &EpistemicLedger,
) -> EpistemicDiffReport {
    let mut discrepancies = Vec::new();

    for (&entity_id, tdata) in &truth.entities {
        let Some(kind) = graph.entity_kind(entity_id) else {
            continue;
        };
        let belief = ledger.entities.get(&entity_id);
        for (field, true_val) in &tdata.measured {
            match belief.and_then(|b| b.fields.get(field)) {
                None => {
                    discrepancies.push(EpistemicDiffItem {
                        entity_id,
                        entity_kind: kind,
                        field: field.clone(),
                        category: EpistemicDiffCategory::Blind,
                        truth: true_val.clone(),
                        believed: None,
                        age_ticks: None,
                        deception: None,
                    });
                }
                Some(rec) => {
                    if let Some(trace) = &rec.deception_trace {
                        discrepancies.push(EpistemicDiffItem {
                            entity_id,
                            entity_kind: kind,
                            field: field.clone(),
                            category: EpistemicDiffCategory::Deceived,
                            truth: true_val.clone(),
                            believed: Some(rec.value.clone()),
                            age_ticks: Some(rec.age_ticks(tick)),
                            deception: Some(trace.clone()),
                        });
                    } else if true_val.differs_materially(&rec.value) {
                        discrepancies.push(EpistemicDiffItem {
                            entity_id,
                            entity_kind: kind,
                            field: field.clone(),
                            category: EpistemicDiffCategory::Stale,
                            truth: true_val.clone(),
                            believed: Some(rec.value.clone()),
                            age_ticks: Some(rec.age_ticks(tick)),
                            deception: None,
                        });
                    }
                }
            }
        }
    }

    EpistemicDiffReport {
        tick,
        actor_id,
        discrepancies,
    }
}
