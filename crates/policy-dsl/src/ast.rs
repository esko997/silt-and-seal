use protocol::{ActorId, EntityId, FieldValue};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyAst {
    pub name: String,
    pub priority: u32,
    pub cooldown: u64,
    pub scope: ScopeExpr,
    pub condition: Option<BoolExpr>,
    pub actions: Vec<ActionCall>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScopeExpr {
    OwnRegions,
    OwnSites,
    OwnRoutes,
    BorderRoutes,
    OwnEstates,
    OwnArmies,
    OwnCaravans,
    OwnArchives,
    NamedRegion(String),
    NamedRoute(String),
    NamedSite(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BoolExpr {
    Or(Box<BoolExpr>, Box<BoolExpr>),
    And(Box<BoolExpr>, Box<BoolExpr>),
    Not(Box<BoolExpr>),
    Compare {
        metric: String,
        op: CompOp,
        value: ValueLit,
    },
    Predicate {
        name: String,
        args: Vec<Arg>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompOp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arg {
    pub name: Option<String>,
    pub value: ValueLit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ValueLit {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    Ident(String),
}

impl ValueLit {
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            ValueLit::Int(i) => Some(*i as f64),
            ValueLit::Float(f) => Some(*f),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            ValueLit::Str(s) | ValueLit::Ident(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn to_field_value(&self) -> FieldValue {
        match self {
            ValueLit::Int(i) => FieldValue::Int(*i),
            ValueLit::Float(f) => FieldValue::Float(*f),
            ValueLit::Bool(b) => FieldValue::Bool(*b),
            ValueLit::Str(s) | ValueLit::Ident(s) => FieldValue::Text(s.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActionCall {
    pub name: String,
    pub args: Vec<Arg>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledPolicy {
    pub source: String,
    pub ast: PolicyAst,
    pub created_tick: u64,
}

/// A concrete action emitted by the Policy VM for a specific target entity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PolicyAction {
    pub policy_name: String,
    pub actor_id: ActorId,
    pub target_entity: EntityId,
    pub action_name: String,
    pub positional: Vec<FieldValue>,
    pub named: BTreeMap<String, FieldValue>,
}

impl PolicyAction {
    pub fn arg_f64(&self, idx: usize, name: &str) -> Option<f64> {
        self.named
            .get(name)
            .or_else(|| self.positional.get(idx))
            .and_then(|v| v.as_f64())
    }

    pub fn arg_i64(&self, idx: usize, name: &str) -> Option<i64> {
        self.named
            .get(name)
            .or_else(|| self.positional.get(idx))
            .and_then(|v| v.as_i64())
    }

    pub fn arg_str(&self, idx: usize, name: &str) -> Option<&str> {
        self.named
            .get(name)
            .or_else(|| self.positional.get(idx))
            .and_then(|v| v.as_str())
    }

    pub fn arg_u32(&self, idx: usize, name: &str) -> Option<u32> {
        self.arg_i64(idx, name).and_then(|v| u32::try_from(v).ok())
    }

    /// Decode an economic or frontier policy action emitted by a standing policy or FSM.
    pub fn as_economic_frontier(&self) -> Option<EconomicPolicyAction> {
        match self.action_name.as_str() {
            "prospect" => Some(EconomicPolicyAction::Prospect),
            "mint_coin" => Some(EconomicPolicyAction::MintCoin),
            "export_floor" => {
                let commodity = self.arg_str(0, "commodity")?.to_string();
                let min_stock = self
                    .arg_u32(1, "min_stock")
                    .or_else(|| self.arg_i64(1, "min_stock").map(|v| v.max(0) as u32))
                    .unwrap_or(0);
                Some(EconomicPolicyAction::SetExportFloor {
                    commodity,
                    min_stock,
                })
            }
            "settle_clearing" => Some(EconomicPolicyAction::SettleClearing),
            "raise_levy" => Some(EconomicPolicyAction::RaiseLevy),
            _ => None,
        }
    }
}

/// Typed economic & frontier actions supported by Policy DSL standing rules and FSM mini-AIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum EconomicPolicyAction {
    Prospect,
    MintCoin,
    SetExportFloor { commodity: String, min_stock: u32 },
    SettleClearing,
    RaiseLevy,
}
