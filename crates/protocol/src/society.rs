use crate::ids::ActorId;
use serde::{Deserialize, Serialize};
use std::fmt;

/// Canonical JSON-safe map key for a directed `(owner_actor, rival_actor)` dossier pair.
pub fn dossier_key(owner_actor: ActorId, rival_actor: ActorId) -> String {
    format!("{}:{}", owner_actor.0, rival_actor.0)
}

/// Resolution status of a tracked explicit diplomatic commitment.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum PromiseStatus {
    #[default]
    Open,
    Kept,
    Broken,
}

impl PromiseStatus {
    pub fn code(self) -> &'static str {
        match self {
            PromiseStatus::Open => "open",
            PromiseStatus::Kept => "kept",
            PromiseStatus::Broken => "broken",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PromiseStatus::Open => "Open",
            PromiseStatus::Kept => "Kept",
            PromiseStatus::Broken => "Broken",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "open" | "active" | "pending" => Some(PromiseStatus::Open),
            "kept" | "fulfilled" | "honored" | "done" => Some(PromiseStatus::Kept),
            "broken" | "betrayed" | "violated" | "failed" => Some(PromiseStatus::Broken),
            _ => None,
        }
    }
}

impl fmt::Display for PromiseStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Explicit diplomatic commitment tracked between two sovereign actors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiplomaticPromise {
    pub id: u32,
    pub promisor: ActorId,
    pub promisee: ActorId,
    pub summary: String,
    pub due_tick: u64,
    pub status: PromiseStatus,
}

/// CoALA + CICERO explicit Theory-of-Mind mental model maintained by one actor about a contacted rival.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RivalDossier {
    pub owner_actor: ActorId,
    pub rival_actor: ActorId,
    /// Directed trust estimate in `-1.0..=1.0`.
    pub trust_score: f64,
    #[serde(default)]
    pub inferred_needs: Vec<String>,
    #[serde(default)]
    pub strategic_hypothesis: String,
    #[serde(default)]
    pub promises_kept: u32,
    #[serde(default)]
    pub promises_broken: u32,
    #[serde(default)]
    pub suspected_lies: u32,
    #[serde(default)]
    pub updated_tick: u64,
}

impl RivalDossier {
    pub fn new(owner_actor: ActorId, rival_actor: ActorId, tick: u64) -> Self {
        Self {
            owner_actor,
            rival_actor,
            trust_score: 0.0,
            inferred_needs: Vec::new(),
            strategic_hypothesis: String::new(),
            promises_kept: 0,
            promises_broken: 0,
            suspected_lies: 0,
            updated_tick: tick,
        }
    }
}

/// Turchin Structural-Demographic Theory (SDT) secular cycle phase for a sovereign polity.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default,
)]
#[serde(rename_all = "snake_case")]
pub enum SecularPhase {
    #[default]
    Integrative,
    Stagflation,
    Crisis,
    Reform,
}

impl SecularPhase {
    pub fn code(self) -> &'static str {
        match self {
            SecularPhase::Integrative => "integrative",
            SecularPhase::Stagflation => "stagflation",
            SecularPhase::Crisis => "crisis",
            SecularPhase::Reform => "reform",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SecularPhase::Integrative => "Integrative",
            SecularPhase::Stagflation => "Stagflation",
            SecularPhase::Crisis => "Crisis",
            SecularPhase::Reform => "Reform",
        }
    }
}

impl fmt::Display for SecularPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Per-sovereign Turchin Cliodynamics / Structural-Demographic state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliodynamicsState {
    pub actor_id: ActorId,
    pub elite_aspirants: u32,
    pub elite_positions: u32,
    pub elite_overproduction_ratio: f64,
    pub real_wage_index: f64,
    pub fiscal_stress: f64,
    /// Political Stress Indicator (`0.0..=100.0`).
    pub political_stress_index: f64,
    pub counter_elites: u32,
    pub secular_phase: SecularPhase,
    #[serde(default)]
    pub last_reform_tick: u64,
}
