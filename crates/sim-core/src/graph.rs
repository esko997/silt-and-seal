use protocol::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldScarKind {
    CollapsedAquifer,
    SaltSinkhole,
    VitrifiedPass,
    ScorchedScriptorium,
}

impl WorldScarKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            WorldScarKind::CollapsedAquifer => "collapsed_aquifer",
            WorldScarKind::SaltSinkhole => "salt_sinkhole",
            WorldScarKind::VitrifiedPass => "vitrified_pass",
            WorldScarKind::ScorchedScriptorium => "scorched_scriptorium",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldScar {
    pub kind: WorldScarKind,
    pub formed_tick: u64,
    pub summary: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Region {
    pub id: RegionId,
    pub name: String,
    pub basin_id: u32,
    pub biome_tag: String,
    pub coords: (i32, i32),
    pub site_ids: Vec<SiteId>,
    #[serde(default)]
    pub scars: Vec<WorldScar>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub id: RouteId,
    pub name: String,
    pub from_region: RegionId,
    pub to_region: RegionId,
    pub route_kind: RouteKind,
    pub base_travel_ticks: u32,
}

impl Route {
    pub fn other_end(&self, region: RegionId) -> Option<RegionId> {
        if self.from_region == region {
            Some(self.to_region)
        } else if self.to_region == region {
            Some(self.from_region)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub id: SiteId,
    pub region_id: RegionId,
    pub name: String,
    pub site_kind: SiteKind,
    pub tier: u8,
    pub integrity: f64,
    #[serde(default)]
    pub biography: Vec<ProvenanceEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Actor {
    pub id: ActorId,
    pub name: String,
    pub actor_kind: ActorKind,
    pub active: bool,
    pub capital_site_id: Option<SiteId>,
    pub doctrine_tags: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estate {
    pub id: EstateId,
    pub region_id: RegionId,
    pub estate_kind: EstateKind,
    pub influence: f64,
    pub loyalty: f64,
    pub wealth: i64,
    pub unrest: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryKind {
    WitnessedPurge,
    WasAudited,
    SurvivedFamine,
    LostKin,
    BetrayedBy,
    ReceivedPatronage,
    LedCoup,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharacterMemory {
    pub tick: u64,
    pub kind: MemoryKind,
    pub subject: Option<EntityId>,
    pub summary: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Kin,
    Vendetta,
    Protege,
    BribedBy,
    Rival,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelationshipEdge {
    pub from: CharacterId,
    pub to: EntityId,
    pub kind: RelationKind,
    pub intensity: f64,
    pub since_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Character {
    pub id: CharacterId,
    pub name: String,
    pub home_actor_id: ActorId,
    pub estate_id: Option<EstateId>,
    pub office: OfficeKind,
    pub location_region_id: RegionId,
    pub alive: bool,
    pub loyalty: f64,
    pub greed: f64,
    pub ambition: f64,
    pub self_preservation: f64,
    pub honor: f64,
    pub audit_fear: f64,
    pub plotting_coup: bool,
    #[serde(default)]
    pub secret_food_stash: i64,
    #[serde(default)]
    pub secret_coin_stash: f64,
    #[serde(default)]
    pub memories: Vec<CharacterMemory>,
    /// Optional link to this official's actual living individual `Person` in `world.people`.
    #[serde(default)]
    pub person_id: Option<u32>,
}

impl Character {
    pub fn push_memory(&mut self, tick: u64, kind: MemoryKind, subject: Option<EntityId>, summary: impl Into<String>) {
        self.memories.push(CharacterMemory {
            tick,
            kind,
            subject,
            summary: summary.into(),
        });
        if self.memories.len() > 12 {
            let excess = self.memories.len() - 12;
            self.memories.drain(0..excess);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntityLocation {
    AtSite { site_id: SiteId, region_id: RegionId },
    InRegion { region_id: RegionId },
    OnRoute { route_id: RouteId, from: RegionId, to: RegionId, progress: u32, total: u32 },
}

impl EntityLocation {
    pub fn current_region(&self) -> RegionId {
        match *self {
            EntityLocation::AtSite { region_id, .. } => region_id,
            EntityLocation::InRegion { region_id } => region_id,
            EntityLocation::OnRoute { from, to, progress, total, .. } => {
                if progress * 2 >= total.max(1) {
                    to
                } else {
                    from
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Caravan {
    pub id: CaravanId,
    pub owner_actor_id: ActorId,
    pub master_char_id: Option<CharacterId>,
    pub location: EntityLocation,
    pub path: Vec<RegionId>,
    pub dest_site_id: SiteId,
    pub cargo: BTreeMap<ResourceKind, i64>,
    pub declared_cargo: BTreeMap<ResourceKind, i64>,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Army {
    pub id: ArmyId,
    pub name: String,
    pub owner_actor_id: ActorId,
    pub commander_char_id: Option<CharacterId>,
    pub location: EntityLocation,
    pub path: Vec<RegionId>,
    pub strength: i64,
    pub morale: f64,
    pub food_supply: i64,
    pub water_supply: i64,
    pub active: bool,
    #[serde(default)]
    pub biography: Vec<ProvenanceEvent>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Courier {
    pub id: CourierId,
    pub location: EntityLocation,
    pub path: Vec<RegionId>,
    pub stealth: f64,
    pub payload: CourierPayload,
    pub active: bool,
    pub is_bureaucratic: bool,
    pub bureau_region_id: Option<RegionId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Archive {
    pub id: ArchiveId,
    pub site_id: SiteId,
    pub region_id: RegionId,
    pub capacity_slots: u16,
    pub entries: BTreeMap<String, ArchiveEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperativeKind {
    Auditor,
    Spy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Operative {
    pub id: EntityId,
    pub owner_actor_id: ActorId,
    pub kind: OperativeKind,
    pub location: EntityLocation,
    pub path: Vec<RegionId>,
    pub target_region_id: RegionId,
    pub skill: f64,
    pub active: bool,
    pub spy_mode: Option<String>, // "watch_route" | "embed" | "copy_archive"
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anomaly {
    pub id: AnomalyId,
    pub region_id: RegionId,
    pub anomaly_kind: String,
    pub intensity: f64,
    pub mobile: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RefugeeWave {
    pub id: EntityId,
    pub origin_region: RegionId,
    pub dest_region: RegionId,
    pub location: EntityLocation,
    pub path: Vec<RegionId>,
    pub profession: Profession,
    pub creed: String,
    pub size: i64,
    pub active: bool,
    #[serde(default)]
    pub carries_spore_cough: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EntityGraph {
    pub next_id: u64,
    pub regions: BTreeMap<RegionId, Region>,
    pub routes: BTreeMap<RouteId, Route>,
    pub sites: BTreeMap<SiteId, Site>,
    pub actors: BTreeMap<ActorId, Actor>,
    pub estates: BTreeMap<EstateId, Estate>,
    pub characters: BTreeMap<CharacterId, Character>,
    pub caravans: BTreeMap<CaravanId, Caravan>,
    pub armies: BTreeMap<ArmyId, Army>,
    pub couriers: BTreeMap<CourierId, Courier>,
    pub archives: BTreeMap<ArchiveId, Archive>,
    pub operatives: BTreeMap<EntityId, Operative>,
    pub anomalies: BTreeMap<AnomalyId, Anomaly>,
    #[serde(default)]
    pub refugees: BTreeMap<EntityId, RefugeeWave>,
    #[serde(default)]
    pub relationships: Vec<RelationshipEdge>,

    // Mutable kernel-owned relations (territory is optional for any Actor)
    pub region_controller: BTreeMap<RegionId, Option<ActorId>>,
    pub site_controller: BTreeMap<SiteId, Option<ActorId>>,
    #[serde(with = "protocol::vec_map")]
    pub office_assignment: BTreeMap<(EntityId, OfficeKind), CharacterId>,
}

impl EntityGraph {
    pub fn alloc_id(&mut self) -> EntityId {
        self.next_id += 1;
        EntityId(self.next_id)
    }

    pub fn entity_kind(&self, id: EntityId) -> Option<EntityKind> {
        if self.regions.contains_key(&id) {
            Some(EntityKind::Region)
        } else if self.routes.contains_key(&id) {
            Some(EntityKind::Route)
        } else if self.sites.contains_key(&id) {
            Some(EntityKind::Site)
        } else if self.actors.contains_key(&id) {
            Some(EntityKind::Actor)
        } else if self.estates.contains_key(&id) {
            Some(EntityKind::Estate)
        } else if self.characters.contains_key(&id) {
            Some(EntityKind::Character)
        } else if self.caravans.contains_key(&id) {
            Some(EntityKind::Caravan)
        } else if self.armies.contains_key(&id) {
            Some(EntityKind::Army)
        } else if self.couriers.contains_key(&id) {
            Some(EntityKind::Courier)
        } else if self.archives.contains_key(&id) {
            Some(EntityKind::Archive)
        } else if self.anomalies.contains_key(&id) {
            Some(EntityKind::Anomaly)
        } else if self.refugees.contains_key(&id) {
            Some(EntityKind::RefugeeWave)
        } else {
            None
        }
    }

    pub fn actor_regions(&self, actor_id: ActorId) -> Vec<RegionId> {
        self.region_controller
            .iter()
            .filter_map(|(&rid, &owner)| if owner == Some(actor_id) { Some(rid) } else { None })
            .collect()
    }

    pub fn actor_sites(&self, actor_id: ActorId) -> Vec<SiteId> {
        self.site_controller
            .iter()
            .filter_map(|(&sid, &owner)| if owner == Some(actor_id) { Some(sid) } else { None })
            .collect()
    }

    pub fn actor_capital_region(&self, actor_id: ActorId) -> Option<RegionId> {
        let cap_site = self.actors.get(&actor_id)?.capital_site_id?;
        self.sites.get(&cap_site).map(|s| s.region_id)
    }

    pub fn routes_from(&self, region_id: RegionId) -> Vec<&Route> {
        self.routes
            .values()
            .filter(|r| r.from_region == region_id || r.to_region == region_id)
            .collect()
    }

    pub fn route_between(&self, a: RegionId, b: RegionId) -> Option<&Route> {
        self.routes.values().find(|r| {
            (r.from_region == a && r.to_region == b) || (r.from_region == b && r.to_region == a)
        })
    }

    pub fn neighbor_regions(&self, region_id: RegionId) -> Vec<RegionId> {
        let mut out = BTreeSet::new();
        for r in self.routes_from(region_id) {
            if let Some(o) = r.other_end(region_id) {
                out.insert(o);
            }
        }
        out.into_iter().collect()
    }

    /// Deterministic BFS shortest region path (including destination, excluding `start`).
    pub fn shortest_path(&self, start: RegionId, goal: RegionId) -> Option<Vec<RegionId>> {
        if start == goal {
            return Some(Vec::new());
        }
        let mut queue = VecDeque::new();
        let mut parent: BTreeMap<RegionId, RegionId> = BTreeMap::new();
        let mut visited = BTreeSet::new();
        visited.insert(start);
        queue.push_back(start);

        while let Some(curr) = queue.pop_front() {
            for next in self.neighbor_regions(curr) {
                if visited.insert(next) {
                    parent.insert(next, curr);
                    if next == goal {
                        let mut rev = vec![goal];
                        let mut cur = goal;
                        while let Some(&p) = parent.get(&cur) {
                            if p == start {
                                break;
                            }
                            rev.push(p);
                            cur = p;
                        }
                        rev.reverse();
                        return Some(rev);
                    }
                    queue.push_back(next);
                }
            }
        }
        None
    }

    pub fn region_primary_site(&self, region_id: RegionId) -> Option<SiteId> {
        let reg = self.regions.get(&region_id)?;
        reg.site_ids
            .iter()
            .copied()
            .find(|sid| {
                self.sites
                    .get(sid)
                    .map(|s| s.site_kind == SiteKind::Settlement)
                    .unwrap_or(false)
            })
            .or_else(|| reg.site_ids.first().copied())
    }
}
