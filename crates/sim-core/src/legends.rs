use crate::graph::*;
use crate::truth::EpistemicLedger;
use crate::world::{EventBus, WorldState};
use protocol::*;
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use rand::SeedableRng;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegendsConfig {
    pub region_count: usize,
    pub actor_count: usize,
    pub prehistory_years: u32,
}

impl Default for LegendsConfig {
    fn default() -> Self {
        Self {
            region_count: 16,
            actor_count: 4,
            prehistory_years: 250,
        }
    }
}

const REGION_PREFIXES: &[&str] = &[
    "Ash", "Silt", "Ochre", "Glass", "Brine", "Salt", "Cinder", "Chalk",
    "Marl", "Umber", "Spore", "Flint", "Vesper", "Kestrel", "Cistern", "Dune",
    "Talc", "Shale", "Pumice", "Brim", "Lichen", "Alkali", "Tufa", "Vitrified",
];

const REGION_SUFFIXES: &[&str] = &[
    "Hollow", "Basin", "Reach", "Flats", "Sluice", "Steppe", "Wadi", "Crag",
    "Sink", "Fen", "Terrace", "Barrens", "Delta", "Pass", "Shelf", "Marches",
];

const ACTOR_NAMES: &[&str] = &[
    "Ochre League",
    "Silt Compact",
    "Cistern Hegemony",
    "Salt Wardens",
    "Spore Directorate",
    "Glass Basin Concord",
];

const CHAR_FIRST: &[&str] = &[
    "Kestrel", "Vane", "Orrin", "Maren", "Sable", "Corvus", "Tala", "Bram",
    "Vesper", "Daro", "Ilsa", "Nox", "Harrow", "Pell", "Riven", "Yara",
];

const CHAR_LAST: &[&str] = &[
    "of the Sluice", "Saltborn", "Ash-Keeper", "Vitrifier", "Dune-Walker",
    "Cistern-Scribe", "Marl", "Chalkhand", "Spore-Veiled", "Iron-Tally",
];

pub struct LegendsGenerator;

impl LegendsGenerator {
    pub fn generate(
        world_id: impl Into<String>,
        seed: u64,
        cfg: &LegendsConfig,
    ) -> (WorldState, EventBus) {
        let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0x5117_5EA1_1E6E_0001);
        let mut world = WorldState::new(world_id, seed);
        let mut bus = EventBus::default();

        let region_count = cfg.region_count.clamp(8, 24);
        let actor_count = cfg.actor_count.clamp(2, 6);
        let basins = 3u32;

        let mut region_ids = Vec::with_capacity(region_count);
        let biomes = ["alkali_steppe", "dried_sea", "spore_fen", "sluice_valley", "glass_badlands"];

        // 1. Create macro Regions arranged on a loose 4xN organic grid
        let cols = 4i32;
        for i in 0..region_count {
            let rid = world.graph.alloc_id();
            let pre = REGION_PREFIXES[(i + rng.gen_range(0..3)) % REGION_PREFIXES.len()];
            let suf = REGION_SUFFIXES[(i * 3 + rng.gen_range(0..2)) % REGION_SUFFIXES.len()];
            let gx = (i as i32) % cols;
            let gy = (i as i32) / cols;
            let x = gx * 100 + rng.gen_range(-18..=18);
            let y = gy * 100 + rng.gen_range(-18..=18);
            let basin_id = ((gx as u32 + gy as u32) % basins) + 1;
            let biome_tag = biomes[rng.gen_range(0..biomes.len())].to_string();

            world.graph.regions.insert(
                rid,
                Region {
                    id: rid,
                    name: format!("{pre} {suf}"),
                    basin_id,
                    biome_tag,
                    coords: (x, y),
                    site_ids: Vec::new(),
                },
            );
            world.graph.region_controller.insert(rid, None);
            world.region_rations.insert(rid, 1.0);
            world.region_taxes.insert(rid, 0.20);
            world.region_literacy.insert(rid, rng.gen_range(0.25..0.55));
            world.report_intervals.insert(rid, 12);
            region_ids.push(rid);
        }

        // 2. Connect adjacent grid neighbors + a few diagonal/chokepoint routes
        let route_kinds = [
            RouteKind::Road,
            RouteKind::Pass,
            RouteKind::Canal,
            RouteKind::SaltFlat,
            RouteKind::SporeTrail,
        ];
        for i in 0..region_count {
            let gx = i % (cols as usize);
            let gy = i / (cols as usize);
            let mut targets = Vec::new();
            if gx + 1 < cols as usize && i + 1 < region_count {
                targets.push(i + 1);
            }
            if i + (cols as usize) < region_count {
                targets.push(i + (cols as usize));
            }
            if gx + 1 < cols as usize && (gy + 1) * (cols as usize) + gx + 1 < region_count && rng.gen_bool(0.30) {
                targets.push(i + (cols as usize) + 1);
            }
            for t in targets {
                let a = region_ids[i];
                let b = region_ids[t];
                if world.graph.route_between(a, b).is_some() {
                    continue;
                }
                let route_id = world.graph.alloc_id();
                let rk = route_kinds[rng.gen_range(0..route_kinds.len())];
                let base_travel_ticks = match rk {
                    RouteKind::Canal => 2,
                    RouteKind::Road => 3,
                    RouteKind::SporeTrail => 4,
                    RouteKind::SaltFlat => 4,
                    RouteKind::Pass => 5,
                };
                let na = world.graph.regions[&a].name.clone();
                let nb = world.graph.regions[&b].name.clone();
                world.graph.routes.insert(
                    route_id,
                    Route {
                        id: route_id,
                        name: format!("{na}–{nb} {:?}", rk),
                        from_region: a,
                        to_region: b,
                        route_kind: rk,
                        base_travel_ticks,
                    },
                );
            }
        }

        // 3. Populate Sites inside each Region (Settlement + Granary + occasional Sluice/Ruin/Shrine)
        for (idx, &rid) in region_ids.iter().enumerate() {
            let rname = world.graph.regions[&rid].name.clone();
            let set_id = world.graph.alloc_id();
            world.graph.sites.insert(
                set_id,
                Site {
                    id: set_id,
                    region_id: rid,
                    name: format!("{rname} Hold"),
                    site_kind: SiteKind::Settlement,
                    tier: 1,
                    integrity: rng.gen_range(0.75..0.95),
                },
            );
            world.graph.site_controller.insert(set_id, None);
            world.graph.regions.get_mut(&rid).unwrap().site_ids.push(set_id);

            // Pre-collapse infrastructure or ancient ruin in ~50% of regions
            let extra_kind = match idx % 4 {
                0 => Some(SiteKind::Sluice),
                1 => Some(SiteKind::Ruin),
                2 => Some(SiteKind::Shrine),
                _ => None,
            };
            if let Some(kind) = extra_kind {
                let sid = world.graph.alloc_id();
                let label = match kind {
                    SiteKind::Sluice => format!("{rname} Pre-Collapse Sluice"),
                    SiteKind::Ruin => format!("{rname} Sunken Vault"),
                    SiteKind::Shrine => format!("{rname} Spore Shrine"),
                    _ => format!("{rname} Site"),
                };
                world.graph.sites.insert(
                    sid,
                    Site {
                        id: sid,
                        region_id: rid,
                        name: label,
                        site_kind: kind,
                        tier: 1,
                        integrity: rng.gen_range(0.45..0.85),
                    },
                );
                world.graph.site_controller.insert(sid, None);
                world.graph.regions.get_mut(&rid).unwrap().site_ids.push(sid);

                // Seed a degraded ancient RuinFragment archive in Ruins!
                if kind == SiteKind::Ruin {
                    let aid = world.graph.alloc_id();
                    let mut entries = BTreeMap::new();
                    let clue = format!(
                        "frag: ancient sluice basin={} obs:alkali_remedy={} sym:soil_crust_white",
                        world.graph.regions[&rid].basin_id,
                        world.physics.alkali_remedy
                    );
                    entries.insert(
                        format!("ruin_{}", sid.0),
                        ArchiveEntry {
                            entry_id: format!("ruin_{}", sid.0),
                            kind: EntryKind::RuinFragment,
                            tags: vec!["ruin".into(), "soil".into(), "pre_collapse".into()],
                            title: format!("Tablet of {rname}"),
                            body: clue,
                            authored_tick: 0,
                            last_recopied_tick: 0,
                            clarity: rng.gen_range(0.40..0.58),
                            provenance: EntryProvenance::ExcavatedRuin,
                        },
                    );
                    world.graph.archives.insert(
                        aid,
                        Archive {
                            id: aid,
                            site_id: sid,
                            region_id: rid,
                            capacity_slots: 6,
                            entries,
                        },
                    );
                }
            }

            // Seed Estates in each region
            for ek in [
                EstateKind::WaterGuild,
                EstateKind::SporeClergy,
                EstateKind::IronLevy,
                EstateKind::Scribes,
                EstateKind::Peasantry,
            ] {
                let eid = world.graph.alloc_id();
                world.graph.estates.insert(
                    eid,
                    Estate {
                        id: eid,
                        region_id: rid,
                        estate_kind: ek,
                        influence: rng.gen_range(0.15..0.35),
                        loyalty: rng.gen_range(0.55..0.80),
                        wealth: rng.gen_range(60..180),
                        unrest: rng.gen_range(0.05..0.22),
                    },
                );
            }
        }

        // 4. Emit Legends pre-history Chronicle milestones (precursor collapse!)
        for yr in [1, cfg.prehistory_years / 3, (cfg.prehistory_years * 2) / 3, cfg.prehistory_years] {
            let anchor = region_ids[rng.gen_range(0..region_ids.len())];
            let rname = world.graph.regions[&anchor].name.clone();
            let summary = match yr {
                1 => format!("Year -{}: Precursor Sluice Dynasty rises across {rname}.", cfg.prehistory_years),
                y if y < cfg.prehistory_years => format!(
                    "Year -{}: Over-irrigation triggers Great Alkali Drift from {rname}; ancient vaults sealed.",
                    cfg.prehistory_years - y
                ),
                _ => format!("Year 0: Successor sovereigns emerge from the fractured basins around {rname}."),
            };
            bus.emit(
                0,
                "legends",
                EventKind::LegendsMilestone,
                anchor,
                vec![],
                serde_json::json!({ "summary": summary }),
                ChronicleTier::Historic,
            );
        }

        // 5. Seed Sovereign Actors spread across the map (2-3 starting regions each)
        let stride = (region_count / actor_count).max(2);
        for a_idx in 0..actor_count {
            let aid = world.graph.alloc_id();
            let cap_rid = region_ids[(a_idx * stride) % region_count];
            let cap_sid = world.graph.region_primary_site(cap_rid).unwrap();

            world.graph.actors.insert(
                aid,
                Actor {
                    id: aid,
                    name: ACTOR_NAMES[a_idx % ACTOR_NAMES.len()].to_string(),
                    actor_kind: ActorKind::Sovereign,
                    active: true,
                    capital_site_id: Some(cap_sid),
                    doctrine_tags: vec![if a_idx % 2 == 0 {
                        "aquifer_stewardship".into()
                    } else {
                        "spore_orthodoxy".into()
                    }],
                },
            );
            world.ledgers.insert(aid, EpistemicLedger::new(aid));

            // Claim capital + 1-2 adjacent unclaimed regions
            let mut owned = vec![cap_rid];
            for nb in world.graph.neighbor_regions(cap_rid) {
                if owned.len() >= 3 {
                    break;
                }
                if world.graph.region_controller.get(&nb).copied().flatten().is_none() {
                    owned.push(nb);
                }
            }

            // Create Capital Archive site
            let arc_site_id = world.graph.alloc_id();
            let cap_rname = world.graph.regions[&cap_rid].name.clone();
            world.graph.sites.insert(
                arc_site_id,
                Site {
                    id: arc_site_id,
                    region_id: cap_rid,
                    name: format!("{cap_rname} Central Archive"),
                    site_kind: SiteKind::Archive,
                    tier: 1,
                    integrity: 0.90,
                },
            );
            world.graph.site_controller.insert(arc_site_id, Some(aid));
            world.graph.regions.get_mut(&cap_rid).unwrap().site_ids.push(arc_site_id);

            let arc_id = world.graph.alloc_id();
            let mut init_entries = BTreeMap::new();
            init_entries.insert(
                format!("charter_{}", aid.0),
                ArchiveEntry {
                    entry_id: format!("charter_{}", aid.0),
                    kind: EntryKind::Charter,
                    tags: vec!["founding".into(), "charter".into()],
                    title: format!("Founding Charter of {}", ACTOR_NAMES[a_idx % ACTOR_NAMES.len()]),
                    body: format!("capital={cap_rname} regions={} doctrine=initial", owned.len()),
                    authored_tick: 0,
                    last_recopied_tick: 0,
                    clarity: 1.0,
                    provenance: EntryProvenance::Authored,
                },
            );
            world.graph.archives.insert(
                arc_id,
                Archive {
                    id: arc_id,
                    site_id: arc_site_id,
                    region_id: cap_rid,
                    capacity_slots: 14,
                    entries: init_entries,
                },
            );

            // Assign regions, sites, named Governors, and a starting General + Army
            for (r_offset, &rid) in owned.iter().enumerate() {
                world.graph.region_controller.insert(rid, Some(aid));
                let sids = world.graph.regions[&rid].site_ids.clone();
                for sid in sids {
                    world.graph.site_controller.insert(sid, Some(aid));
                }

                // Appoint a named Governor (vary greed/loyalty so some provinces are honest and some tempt skimming!)
                let gov_id = world.graph.alloc_id();
                let estate_id = world
                    .graph
                    .estates
                    .values()
                    .find(|e| e.region_id == rid && e.estate_kind == EstateKind::WaterGuild)
                    .map(|e| e.id);
                let first = CHAR_FIRST[(a_idx * 4 + r_offset + rng.gen_range(0..4)) % CHAR_FIRST.len()];
                let last = CHAR_LAST[(rid.0 as usize + rng.gen_range(0..3)) % CHAR_LAST.len()];
                let greedy_bias: f64 = if r_offset > 0 && rng.gen_bool(0.55) { 0.30 } else { 0.0 };

                world.graph.characters.insert(
                    gov_id,
                    Character {
                        id: gov_id,
                        name: format!("{first} {last}"),
                        home_actor_id: aid,
                        estate_id,
                        office: OfficeKind::Governor,
                        location_region_id: rid,
                        alive: true,
                        loyalty: (rng.gen_range(0.45f64..0.85f64) - greedy_bias * 0.5).clamp(0.20, 0.95),
                        greed: (rng.gen_range(0.25f64..0.65f64) + greedy_bias).clamp(0.10, 0.95),
                        ambition: rng.gen_range(0.20..0.80),
                        self_preservation: rng.gen_range(0.30..0.80),
                        honor: rng.gen_range(0.25..0.75),
                        audit_fear: 0.10,
                        plotting_coup: false,
                    },
                );
                world
                    .graph
                    .office_assignment
                    .insert((rid, OfficeKind::Governor), gov_id);
            }

            // Starting General + standing Army at capital
            let gen_id = world.graph.alloc_id();
            let levy_estate = world
                .graph
                .estates
                .values()
                .find(|e| e.region_id == cap_rid && e.estate_kind == EstateKind::IronLevy)
                .map(|e| e.id);
            world.graph.characters.insert(
                gen_id,
                Character {
                    id: gen_id,
                    name: format!("Cmdr. {} {}", CHAR_FIRST[(a_idx + 7) % CHAR_FIRST.len()], CHAR_LAST[(a_idx + 3) % CHAR_LAST.len()]),
                    home_actor_id: aid,
                    estate_id: levy_estate,
                    office: OfficeKind::General,
                    location_region_id: cap_rid,
                    alive: true,
                    loyalty: rng.gen_range(0.45..0.80),
                    greed: rng.gen_range(0.20..0.55),
                    ambition: rng.gen_range(0.35..0.85),
                    self_preservation: rng.gen_range(0.30..0.75),
                    honor: rng.gen_range(0.30..0.75),
                    audit_fear: 0.10,
                    plotting_coup: false,
                },
            );
            let army_id = world.graph.alloc_id();
            world.graph.armies.insert(
                army_id,
                Army {
                    id: army_id,
                    name: format!("{} 1st Banner", ACTOR_NAMES[a_idx % ACTOR_NAMES.len()]),
                    owner_actor_id: aid,
                    commander_char_id: Some(gen_id),
                    location: EntityLocation::AtSite {
                        site_id: cap_sid,
                        region_id: cap_rid,
                    },
                    path: Vec::new(),
                    strength: 120,
                    morale: 0.80,
                    food_supply: 240,
                    water_supply: 240,
                    active: true,
                },
            );
            world
                .graph
                .office_assignment
                .insert((army_id, OfficeKind::General), gen_id);
        }

        (world, bus)
    }
}
