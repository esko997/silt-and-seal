use crate::ids::{ActorId, SiteId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Treatise,
    Chronicle,
    Dossier,
    Charter,
    RuinFragment,
    CodexChip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "id", rename_all = "snake_case")]
pub enum EntryProvenance {
    Authored,
    Copied,
    ReceivedFrom(ActorId),
    StolenFrom(SiteId),
    ExcavatedRuin,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProvenanceEvent {
    pub tick: u64,
    pub actor: Option<ActorId>,
    pub action: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    pub entry_id: String,
    pub kind: EntryKind,
    pub tags: Vec<String>,
    pub title: String,
    pub body: String,
    pub authored_tick: u64,
    pub last_recopied_tick: u64,
    pub clarity: f64,
    pub provenance: EntryProvenance,
    #[serde(default)]
    pub biography: Vec<ProvenanceEvent>,
}

impl ArchiveEntry {
    pub fn record_event(&mut self, tick: u64, actor: Option<ActorId>, action: impl Into<String>, detail: impl Into<String>) {
        self.biography.push(ProvenanceEvent {
            tick,
            actor,
            action: action.into(),
            detail: detail.into(),
        });
        if self.biography.len() > 12 {
            let excess = self.biography.len() - 12;
            self.biography.drain(0..excess);
        }
    }
    /// Deterministic blurring when institutional clarity falls below 0.60.
    pub fn rendered_body(&self) -> String {
        if self.clarity >= 0.60 {
            return self.body.clone();
        }
        let keep_ratio = (self.clarity / 0.60).clamp(0.15, 1.0);
        let words: Vec<&str> = self.body.split_whitespace().collect();
        let mut out = Vec::with_capacity(words.len());
        for (i, w) in words.iter().enumerate() {
            // Deterministic hash per word index + entry_id
            let h = self
                .entry_id
                .bytes()
                .fold(i as u64 + 17, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u64));
            let frac = (h % 1000) as f64 / 1000.0;
            if frac <= keep_ratio {
                out.push(*w);
            } else {
                out.push("[...blurred...]");
            }
        }
        out.join(" ")
    }

    pub fn index_line(&self) -> String {
        format!(
            "{} | {:?} | cl={:.2} | [{}] | {}",
            self.entry_id,
            self.kind,
            self.clarity,
            self.tags.join(","),
            self.title
        )
    }
}
