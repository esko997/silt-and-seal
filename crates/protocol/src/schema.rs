use crate::ids::EntityKind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TickPhase {
    Intake = 1,
    Environment = 2,
    Logistics = 3,
    EconomyAndProduction = 4,
    SocietyAndPolitics = 5,
    EpistemicAndComms = 6,
    PolicyEvaluation = 7,
    CommitAndDispatch = 8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricVisibility {
    Hidden,
    Measured,
    SymptomOnly,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetricDescriptor {
    pub key: String,
    pub entity_kind: EntityKind,
    pub visibility: MetricVisibility,
    pub unit: String,
    pub policy_readable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymptomDescriptor {
    pub token: String,
    pub gloss: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderVerbSpec {
    pub verb: String,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PredicateSpec {
    pub name: String,
    pub arity: usize,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionSpec {
    pub name: String,
    pub arity: usize,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleSchema {
    pub id: String,
    pub slot: Option<String>,
    pub phase: TickPhase,
    pub depends_on: Vec<String>,
    pub metrics: Vec<MetricDescriptor>,
    pub symptoms: Vec<SymptomDescriptor>,
    pub order_verbs: Vec<OrderVerbSpec>,
    pub policy_predicates: Vec<PredicateSpec>,
    pub policy_actions: Vec<ActionSpec>,
}
