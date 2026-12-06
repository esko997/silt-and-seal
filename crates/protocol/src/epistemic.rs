use crate::archive::ArchiveEntry;
use crate::ids::{ActorId, CharacterId, EntityId, EntityKind, FieldValue};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum InfoSource {
    DirectCapital,
    DirectAudit(EntityId),
    OfficialReport(CharacterId),
    CaravanReceipt(EntityId),
    ScoutSighting(EntityId),
    SpyReport(EntityId),
    ForeignCourier(ActorId),
    ArchiveExcerpt(EntityId),
    LegendsInit,
}

impl InfoSource {
    pub fn short_label(&self) -> String {
        match self {
            InfoSource::DirectCapital => "capital".to_string(),
            InfoSource::DirectAudit(id) => format!("audit_{}", id.0),
            InfoSource::OfficialReport(id) => format!("off_{}", id.0),
            InfoSource::CaravanReceipt(id) => format!("car_{}", id.0),
            InfoSource::ScoutSighting(id) => format!("sct_{}", id.0),
            InfoSource::SpyReport(id) => format!("spy_{}", id.0),
            InfoSource::ForeignCourier(id) => format!("for_{}", id.0),
            InfoSource::ArchiveExcerpt(id) => format!("arc_{}", id.0),
            InfoSource::LegendsInit => "init".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStatus {
    Audited,
    Official,
    FieldSighting,
    Unverified,
    Contradicted,
}

impl AuditStatus {
    pub fn short_str(&self) -> &'static str {
        match self {
            AuditStatus::Audited => "verified",
            AuditStatus::Official => "official",
            AuditStatus::FieldSighting => "sighting",
            AuditStatus::Unverified => "unverified",
            AuditStatus::Contradicted => "contradicted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeceptionMotive {
    CoverEmbezzlement,
    HideFailure,
    EvadeTariff,
    ExaggerateThreat,
    ConcealPlot,
    ActiveEspionage,
}

/// Spectator-only ground-truth provenance of a deliberate falsification.
/// Must ALWAYS be stripped from agent-facing CLI/API payloads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeceptionTrace {
    pub perpetrator: EntityId,
    pub motive: DeceptionMotive,
    pub true_value_at_obs: FieldValue,
    pub reported_value: FieldValue,
    pub tick_committed: u64,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeliefRecord {
    pub value: FieldValue,
    pub observed_tick: u64,
    pub received_tick: u64,
    pub source: InfoSource,
    pub audit_status: AuditStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deception_trace: Option<DeceptionTrace>,
}

impl BeliefRecord {
    pub fn age_ticks(&self, current_tick: u64) -> u64 {
        current_tick.saturating_sub(self.observed_tick)
    }

    pub fn ep_stamp(&self, current_tick: u64) -> String {
        format!(
            "ep:{}/{}t/{}",
            self.source.short_label(),
            self.age_ticks(current_tick),
            self.audit_status.short_str()
        )
    }

    pub fn redacted_for_agent(&self) -> Self {
        let mut copy = self.clone();
        copy.deception_trace = None;
        copy
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymptomBelief {
    pub token: String,
    pub observed_tick: u64,
    pub source: InfoSource,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContradictionFlag {
    pub entity_id: EntityId,
    pub field: String,
    pub official_value: FieldValue,
    pub conflicting_value: FieldValue,
    pub conflicting_source: InfoSource,
    pub gap_ratio: f64,
    pub detected_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SealState {
    Intact,
    Suspicious,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourierPayload {
    pub payload_id: EntityId,
    pub true_sender: ActorId,
    pub claimed_sender: ActorId,
    pub intended_recipient: ActorId,
    pub subject: String,
    pub body: String,
    pub attached_treatise: Option<ArchiveEntry>,
    pub tampered: bool,
    pub original_body: Option<String>,
    pub seal_integrity: SealState,
    pub dispatched_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeliveredCourier {
    pub courier_id: EntityId,
    pub delivered_tick: u64,
    pub intercepted_copy: bool,
    pub payload: CourierPayload,
    pub read: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpistemicDiffCategory {
    Stale,
    Blind,
    Deceived,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpistemicDiffItem {
    pub entity_id: EntityId,
    pub entity_kind: EntityKind,
    pub field: String,
    pub category: EpistemicDiffCategory,
    pub truth: FieldValue,
    pub believed: Option<FieldValue>,
    pub age_ticks: Option<u64>,
    pub deception: Option<DeceptionTrace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EpistemicDiffReport {
    pub tick: u64,
    pub actor_id: ActorId,
    pub discrepancies: Vec<EpistemicDiffItem>,
}
