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

const CURRENCY_CODES: &[&str] = &["OCH", "SLT", "CST", "SLW", "SPR", "GLS"];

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

        let region_count = cfg.region_count.clamp(3, 24);
        let actor_count = cfg.actor_count.clamp(2, 6);
        let basins = 3u32;

        let mut region_ids = Vec::with_capacity(region_count);
        let biomes = ["alkali_steppe", "dried_sea", "spore_fen", "sluice_valley", "glass_badlands"];

        // 1. Create macro Regions arranged on an organic grid (3x2 for compact Living Valleys, 4xN for basins)
        let cols = if region_count <= 6 { 3i32 } else { 4i32 };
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
                    scars: Vec::new(),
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
        let mut ruin_idx = 0usize;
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
                    biography: vec![ProvenanceEvent {
                        tick: 0,
                        actor: None,
                        action: "founded".into(),
                        detail: format!("Settled during precursor aftermath in {rname}"),
                    }],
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
                        biography: vec![ProvenanceEvent {
                            tick: 0,
                            actor: None,
                            action: "relic_built".into(),
                            detail: format!("Pre-collapse {:?} survived the Great Alkali Drift", kind),
                        }],
                    },
                );
                world.graph.site_controller.insert(sid, None);
                world.graph.regions.get_mut(&rid).unwrap().site_ids.push(sid);

                // Seed a degraded ancient RuinFragment archive in Ruins!
                // Alternate alkali_remedy and spore_stabilizer tablets so both hidden remedies are empirically discoverable.
                if kind == SiteKind::Ruin {
                    let aid = world.graph.alloc_id();
                    let mut entries = BTreeMap::new();
                    let basin = world.graph.regions[&rid].basin_id;
                    let clarity = rng.gen_range(0.40..0.58);
                    let is_spore_tablet = ruin_idx % 2 == 1;
                    let (tags, title, clue) = if is_spore_tablet {
                        (
                            vec!["ruin".into(), "spores".into(), "pre_collapse".into()],
                            format!("Spore Tablet of {rname}"),
                            format!(
                                "frag: ancient conservatory basin={} obs:spore_stabilizer={} sym:spore_amber_haze",
                                basin, world.physics.spore_stabilizer
                            ),
                        )
                    } else {
                        (
                            vec!["ruin".into(), "soil".into(), "pre_collapse".into()],
                            format!("Tablet of {rname}"),
                            format!(
                                "frag: ancient sluice basin={} obs:alkali_remedy={} sym:soil_crust_white",
                                basin, world.physics.alkali_remedy
                            ),
                        )
                    };
                    entries.insert(
                        format!("ruin_{}", sid.0),
                        ArchiveEntry {
                            entry_id: format!("ruin_{}", sid.0),
                            kind: EntryKind::RuinFragment,
                            tags,
                            title,
                            body: clue,
                            authored_tick: 0,
                            last_recopied_tick: 0,
                            clarity,
                            provenance: EntryProvenance::ExcavatedRuin,
                            biography: vec![ProvenanceEvent {
                                tick: 0,
                                actor: None,
                                action: "sealed_in_ruin".into(),
                                detail: format!("Pre-collapse clay tablet sealed in {rname} Sunken Vault"),
                            }],
                        },
                    );
                    // In compact 4-5 region worlds with only 1 Ruin site, include a companion spore_stabilizer tablet too.
                    if region_count >= 4 && region_count <= 5 && ruin_idx == 0 {
                        let spore_id = format!("ruin_spore_{}", sid.0);
                        entries.insert(
                            spore_id.clone(),
                            ArchiveEntry {
                                entry_id: spore_id,
                                kind: EntryKind::RuinFragment,
                                tags: vec!["ruin".into(), "spores".into(), "pre_collapse".into()],
                                title: format!("Spore Tablet of {rname}"),
                                body: format!(
                                    "frag: ancient conservatory basin={} obs:spore_stabilizer={} sym:spore_amber_haze",
                                    basin, world.physics.spore_stabilizer
                                ),
                                authored_tick: 0,
                                last_recopied_tick: 0,
                                clarity,
                                provenance: EntryProvenance::ExcavatedRuin,
                                biography: vec![ProvenanceEvent {
                                    tick: 0,
                                    actor: None,
                                    action: "sealed_in_ruin".into(),
                                    detail: format!("Pre-collapse spore clay tablet sealed in {rname} Sunken Vault"),
                                }],
                            },
                        );
                    }
                    ruin_idx += 1;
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

        // 5. Seed Sovereign Actors spread across the map (1-3 starting regions each depending on region_count / actor_count)
        let per_actor = (region_count / actor_count).max(1);
        let max_owned = per_actor.min(3);
        let reserved_caps: std::collections::BTreeSet<RegionId> = (0..actor_count)
            .map(|i| region_ids[(i * per_actor) % region_count])
            .collect();
        for a_idx in 0..actor_count {
            let aid = world.graph.alloc_id();
            let cap_rid = region_ids[(a_idx * per_actor) % region_count];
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
            world.currencies.insert(
                aid,
                CurrencyState::new(aid, CURRENCY_CODES[a_idx % CURRENCY_CODES.len()]),
            );

            // Claim capital + adjacent unclaimed non-capital regions up to max_owned
            let mut owned = vec![cap_rid];
            for nb in world.graph.neighbor_regions(cap_rid) {
                if owned.len() >= max_owned {
                    break;
                }
                if !reserved_caps.contains(&nb)
                    && world.graph.region_controller.get(&nb).copied().flatten().is_none()
                {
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
                    biography: vec![ProvenanceEvent {
                        tick: 0,
                        actor: Some(aid),
                        action: "chartered".into(),
                        detail: format!("Built as Central Archive of {}", ACTOR_NAMES[a_idx % ACTOR_NAMES.len()]),
                    }],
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
                    biography: vec![ProvenanceEvent {
                        tick: 0,
                        actor: Some(aid),
                        action: "authored".into(),
                        detail: format!("Founding charter inscribed by {}", ACTOR_NAMES[a_idx % ACTOR_NAMES.len()]),
                    }],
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
                // Grounded human distribution: ~75% of governors are honest stewards;
                // ~25% of outer governors have modest ambition/greed (0.54..0.70) so occasional real skimming & BlindedByLie occur organically.
                let tempted = r_offset > 0 && rng.gen_bool(0.25);
                let (loyalty, greed, ambition) = if tempted {
                    (
                        rng.gen_range(0.42f64..0.54f64),
                        rng.gen_range(0.54f64..0.70f64),
                        rng.gen_range(0.54f64..0.70f64),
                    )
                } else {
                    (
                        rng.gen_range(0.60f64..0.88f64),
                        rng.gen_range(0.14f64..0.42f64),
                        rng.gen_range(0.18f64..0.56f64),
                    )
                };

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
                        loyalty,
                        greed,
                        ambition,
                        self_preservation: rng.gen_range(0.25..0.72),
                        honor: rng.gen_range(0.38..0.85),
                        audit_fear: 0.10,
                        plotting_coup: false,
                        secret_food_stash: 0,
                        secret_coin_stash: 0.0,
                        memories: Vec::new(),
                        person_id: None,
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
                    secret_food_stash: 0,
                    secret_coin_stash: 0.0,
                    memories: Vec::new(),
                    person_id: None,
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
                    biography: vec![ProvenanceEvent {
                        tick: 0,
                        actor: Some(aid),
                        action: "raised".into(),
                        detail: format!("Mustered at {cap_rname} for {}", ACTOR_NAMES[a_idx % ACTOR_NAMES.len()]),
                    }],
                },
            );
            world
                .graph
                .office_assignment
                .insert((army_id, OfficeKind::General), gen_id);

            // Seed dynastic Kin & Protege ties within the actor's starting court
            let actor_govs: Vec<CharacterId> = world
                .graph
                .characters
                .values()
                .filter(|c| c.home_actor_id == aid && c.office == OfficeKind::Governor)
                .map(|c| c.id)
                .collect();
            if let Some(&border_gov) = actor_govs.last() {
                world.graph.relationships.push(RelationshipEdge {
                    from: gen_id,
                    to: border_gov,
                    kind: RelationKind::Kin,
                    intensity: 0.85,
                    since_tick: 0,
                });
                world.graph.relationships.push(RelationshipEdge {
                    from: border_gov,
                    to: gen_id,
                    kind: RelationKind::Kin,
                    intensity: 0.85,
                    since_tick: 0,
                });
            }
            if actor_govs.len() >= 2 {
                world.graph.relationships.push(RelationshipEdge {
                    from: actor_govs[1],
                    to: actor_govs[0],
                    kind: RelationKind::Protege,
                    intensity: 0.65,
                    since_tick: 0,
                });
            }
        }

        // 6. Seed SiteMarkets and Multi-Creed x Multi-Profession POP cohorts at every region's primary settlement
        for &rid in &region_ids {
            let Some(primary_sid) = world.graph.region_primary_site(rid) else {
                continue;
            };
            world
                .markets
                .insert(primary_sid, SiteMarket::default_for(primary_sid, rid));

            let biome = world.graph.regions[&rid].biome_tag.as_str();
            let controller = world.graph.region_controller.get(&rid).copied().flatten();
            let maj_creed: &str = if let Some(aid) = controller {
                let tags = &world.graph.actors[&aid].doctrine_tags;
                if tags.iter().any(|t| t.contains("spore")) {
                    "spore_mystic"
                } else {
                    "cistern_orthodox"
                }
            } else {
                match biome {
                    "spore_fen" => "spore_mystic",
                    "dried_sea" | "glass_badlands" => "salt_ascetic",
                    _ => "cistern_orthodox",
                }
            };
            let min_creed: &str = match maj_creed {
                "cistern_orthodox" => {
                    if biome == "spore_fen" {
                        "spore_mystic"
                    } else {
                        "salt_ascetic"
                    }
                }
                "spore_mystic" => "salt_ascetic",
                _ => "cistern_orthodox",
            };

            let scale: f64 = rng.gen_range(0.85..1.20);
            let lit = world.region_literacy.get(&rid).copied().unwrap_or(0.35);
            let base_counts: [(Profession, i64, f64, f64); 7] = [
                (Profession::Farmers, (520.0 * scale) as i64, 14.0, (lit * 0.7).clamp(0.08, 0.9)),
                (Profession::WaterKeepers, (170.0 * scale) as i64, 24.0, (lit * 1.1).clamp(0.15, 0.95)),
                (Profession::Salvagers, (110.0 * scale) as i64, 22.0, (lit * 0.95).clamp(0.12, 0.9)),
                (Profession::SporeTenders, (90.0 * scale) as i64, 18.0, (lit * 0.85).clamp(0.10, 0.9)),
                (Profession::Scribes, (55.0 * scale) as i64, 34.0, (lit * 1.6).clamp(0.45, 0.98)),
                (Profession::Soldiers, (95.0 * scale) as i64, 20.0, (lit * 0.8).clamp(0.12, 0.85)),
                (Profession::Clergy, (60.0 * scale) as i64, 28.0, (lit * 1.4).clamp(0.35, 0.95)),
            ];

            let mut cohorts = Vec::new();
            for (prof, total_sz, wealth, prof_lit) in base_counts {
                let split_minority = matches!(
                    prof,
                    Profession::Farmers | Profession::WaterKeepers | Profession::SporeTenders
                );
                if split_minority {
                    let min_frac = rng.gen_range(0.18..0.28);
                    let min_sz = ((total_sz as f64) * min_frac).round().max(15.0) as i64;
                    let maj_sz = (total_sz - min_sz).max(20);
                    cohorts.push(PopCohort {
                        site_id: primary_sid,
                        region_id: rid,
                        profession: prof,
                        creed: maj_creed.to_string(),
                        size: maj_sz,
                        wealth,
                        literacy: prof_lit,
                        health: rng.gen_range(0.76..0.90),
                        need_survival: rng.gen_range(0.72..0.88),
                        need_everyday: rng.gen_range(0.55..0.75),
                        need_status: rng.gen_range(0.35..0.60),
                        militancy: rng.gen_range(0.06..0.16),
                    });
                    cohorts.push(PopCohort {
                        site_id: primary_sid,
                        region_id: rid,
                        profession: prof,
                        creed: min_creed.to_string(),
                        size: min_sz,
                        wealth: wealth * 0.88,
                        literacy: prof_lit,
                        health: rng.gen_range(0.72..0.86),
                        need_survival: rng.gen_range(0.66..0.82),
                        need_everyday: rng.gen_range(0.48..0.68),
                        need_status: rng.gen_range(0.28..0.50),
                        militancy: rng.gen_range(0.10..0.22),
                    });
                } else {
                    cohorts.push(PopCohort {
                        site_id: primary_sid,
                        region_id: rid,
                        profession: prof,
                        creed: maj_creed.to_string(),
                        size: total_sz.max(15),
                        wealth,
                        literacy: prof_lit,
                        health: rng.gen_range(0.78..0.92),
                        need_survival: rng.gen_range(0.74..0.90),
                        need_everyday: rng.gen_range(0.58..0.78),
                        need_status: rng.gen_range(0.42..0.68),
                        militancy: rng.gen_range(0.05..0.15),
                    });
                }
            }
            cohorts.sort_by(|a, b| a.profession.cmp(&b.profession).then_with(|| a.creed.cmp(&b.creed)));
            world.pops.insert(primary_sid, cohorts);

            // Seed persistent 16x16 SimCity-style DistrictGrid for this region
            let charter = if rid.0 % 2 == 0 {
                UrbanCharter::OrganicSprawl
            } else {
                UrbanCharter::PlannedGrid
            };
            let mut grid = DistrictGrid::new(rid, charter);
            // Central Hold + civic roads + main irrigation canal
            grid.set_cell(DistrictCell::completed(7, 7, DistrictTileKind::Hold, BuilderOrigin::LegendsAncient, None));
            for x in 3..=12 {
                if x != 7 {
                    grid.set_cell(DistrictCell::completed(x, 7, DistrictTileKind::Road, BuilderOrigin::LegendsAncient, Some(Profession::Salvagers)));
                }
            }
            for y in 4..=12 {
                if y != 7 {
                    grid.set_cell(DistrictCell::completed(7, y, DistrictTileKind::Road, BuilderOrigin::LegendsAncient, Some(Profession::Salvagers)));
                }
            }
            for x in 2..=13 {
                grid.set_cell(DistrictCell::completed(x, 10, DistrictTileKind::Canal, BuilderOrigin::LegendsAncient, Some(Profession::WaterKeepers)));
            }
            // Granaries, Bazaar, initial FarmTerraces, Tenements, Quarry
            grid.set_cell(DistrictCell::completed(6, 6, DistrictTileKind::Granary, BuilderOrigin::LegendsAncient, Some(Profession::Farmers)));
            grid.set_cell(DistrictCell::completed(8, 6, DistrictTileKind::Granary, BuilderOrigin::LegendsAncient, Some(Profession::Farmers)));
            grid.set_cell(DistrictCell::completed(8, 8, DistrictTileKind::Bazaar, BuilderOrigin::CivilianEnterprise, Some(Profession::Salvagers)));
            grid.set_cell(DistrictCell::completed(5, 8, DistrictTileKind::Tenement, BuilderOrigin::CivilianEnterprise, Some(Profession::Farmers)));
            grid.set_cell(DistrictCell::completed(6, 8, DistrictTileKind::Tenement, BuilderOrigin::CivilianEnterprise, Some(Profession::WaterKeepers)));
            grid.set_cell(DistrictCell::completed(11, 5, DistrictTileKind::Quarry, BuilderOrigin::CivilianEnterprise, Some(Profession::Salvagers)));
            for &(fx, fy) in &[(4, 9), (5, 9), (9, 9), (10, 9), (5, 11), (9, 11)] {
                grid.set_cell(DistrictCell::completed(fx, fy, DistrictTileKind::FarmTerrace, BuilderOrigin::CivilianEnterprise, Some(Profession::Farmers)));
            }
            // Place regional landmark sites (Sluice, Archive, Shrine, Ruin)
            for &sid in &world.graph.regions[&rid].site_ids {
                if let Some(site) = world.graph.sites.get(&sid) {
                    match site.site_kind {
                        SiteKind::Sluice => grid.set_cell(DistrictCell::completed(3, 10, DistrictTileKind::Sluice, BuilderOrigin::LegendsAncient, Some(Profession::WaterKeepers))),
                        SiteKind::Archive => grid.set_cell(DistrictCell::completed(6, 5, DistrictTileKind::Archive, BuilderOrigin::SovereignDecree, Some(Profession::Scribes))),
                        SiteKind::Shrine => grid.set_cell(DistrictCell::completed(9, 6, DistrictTileKind::Shrine, BuilderOrigin::LegendsAncient, Some(Profession::Clergy))),
                        SiteKind::Ruin => grid.set_cell(DistrictCell::completed(12, 4, DistrictTileKind::Ruin, BuilderOrigin::LegendsAncient, None)),
                        SiteKind::Vault => grid.set_cell(DistrictCell::completed(8, 5, DistrictTileKind::Vault, BuilderOrigin::SovereignDecree, None)),
                        _ => {}
                    }
                }
            }
            world.districts.insert(rid, grid);

            // Seed 32x32 Conway-style Cellular Biosphere Grid for this town
            let mut bio = BiosphereGrid::new(rid);
            for y in 0..32u8 {
                for x in 0..32u8 {
                    let is_canal_band = y == 20 || y == 21;
                    let dist_canal = (y as i16 - 20).abs() as u8;
                    let base_w: u8 = if is_canal_band {
                        235
                    } else {
                        165u8.saturating_sub(dist_canal.saturating_mul(11))
                    };
                    let biome_salt: u8 = match biome {
                        "dried_sea" => 85,
                        "alkali_steppe" => 70,
                        "glass_badlands" => 65,
                        "spore_fen" => 28,
                        _ => 42,
                    };
                    let base_s = biome_salt
                        .saturating_add(rng.gen_range(0..22))
                        .saturating_sub(if dist_canal <= 2 { 25 } else { 0 });
                    let base_o: u8 = match biome {
                        "spore_fen" => rng.gen_range(120..170),
                        "sluice_valley" => rng.gen_range(105..155),
                        _ => rng.gen_range(60..115),
                    };

                    let (org, biomass) = if is_canal_band {
                        (OrganismKind::None, 0)
                    } else if dist_canal == 2 && (x % 3 == 0) {
                        (OrganismKind::SaltReed, rng.gen_range(90..180))
                    } else if (y == 18 || y == 19 || y == 22 || y == 23) && (8..=21).contains(&x) {
                        (OrganismKind::GrainCrop, rng.gen_range(95..195))
                    } else if biome == "spore_fen" && rng.gen_bool(0.18) {
                        (OrganismKind::AmberMycelia, rng.gen_range(70..160))
                    } else if base_s > 75 && rng.gen_bool(0.14) {
                        (OrganismKind::AlkaliLichen, rng.gen_range(60..140))
                    } else {
                        (OrganismKind::None, 0)
                    };

                    let cell = bio.get_mut(x, y);
                    cell.water = base_w;
                    cell.salt = base_s;
                    cell.organic = base_o;
                    cell.organism = org;
                    cell.biomass = biomass;
                }
            }
            world.biospheres.insert(rid, bio);
        }

        // Seed 1 dormant endemic waterborne pathogen strain in an outer canal cell
        let strain_region = *region_ids.last().unwrap_or(&region_ids[0]);
        let s1_id = world.next_strain_id;
        world.next_strain_id += 1;
        world.pathogen_strains.insert(
            s1_id,
            PathogenStrain {
                id: s1_id,
                name: "Silt-Ague".into(),
                parent_strain: None,
                born_tick: 0,
                origin_region: strain_region,
                waterborne: 48,
                airborne: 22,
                severity: 26,
                incubation_ticks: 4,
                shedding_ticks: 10,
                salt_hardy: false,
                total_cases: 0,
                active_cases: 0,
            },
        );
        if let Some(bio) = world.biospheres.get_mut(&strain_region) {
            for &cx in &[6u8, 7u8, 8u8] {
                let c = bio.get_mut(cx, 20);
                c.pathogen_id = s1_id;
                c.pathogen_load = 55;
            }
        }

        // Seed Individual Named Human Beings (compact classical FSM citizens grouped in households!)
        // Compact Living Valley (<= 8 towns): 240 individuals/town; larger 16-region soak: 110/town.
        let people_per_town: usize = if region_count <= 8 { 240 } else { 110 };
        let citizen_first: &[&str] = &[
            "Maren", "Bram", "Tala", "Orrin", "Ilsa", "Pell", "Yara", "Daro", "Sable", "Kestrel",
            "Vane", "Nox", "Riven", "Harrow", "Cora", "Linden", "Sora", "Fenn", "Orla", "Bex",
            "Jora", "Thane", "Vela", "Garr", "Nira", "Dax", "Milo", "Asha", "Torin", "Edda",
        ];
        let citizen_last: &[&str] = &[
            "Saltborn", "Chalkhand", "Marl", "Sluicewright", "Ashfield", "Cisterner", "Reedweaver",
            "Kilnstone", "Sporewalker", "Dune", "Wadi", "Flint", "Silt", "Tally", "Ochre", "Lichen",
        ];
        let role_weights: &[(HumanRole, usize)] = &[
            (HumanRole::Farmer, 34),
            (HumanRole::WaterBearer, 14),
            (HumanRole::Stonecutter, 10),
            (HumanRole::Builder, 10),
            (HumanRole::Baker, 6),
            (HumanRole::SporeForager, 6),
            (HumanRole::Scribe, 5),
            (HumanRole::Healer, 5),
            (HumanRole::Guard, 5),
            (HumanRole::Trader, 3),
            (HumanRole::Elder, 2),
        ];
        let mut role_wheel = Vec::with_capacity(100);
        for &(r, w) in role_weights {
            for _ in 0..w {
                role_wheel.push(r);
            }
        }

        let mut next_household_id = 1u32;
        for &rid in &region_ids {
            let maj_creed = world
                .graph
                .region_primary_site(rid)
                .and_then(|sid| world.pops.get(&sid))
                .and_then(|v| v.first())
                .map(|c| c.creed.clone())
                .unwrap_or_else(|| "cistern_orthodox".into());
            let min_creed = if maj_creed == "cistern_orthodox" {
                "salt_ascetic".to_string()
            } else {
                "cistern_orthodox".to_string()
            };

            let mut spawned = 0usize;
            while spawned < people_per_town {
                let hh_id = next_household_id;
                next_household_id += 1;
                let hh_size = rng.gen_range(2..=5).min(people_per_town - spawned);
                let surname = citizen_last[rng.gen_range(0..citizen_last.len())];
                let hh_creed = if rng.gen_bool(0.78) {
                    maj_creed.clone()
                } else {
                    min_creed.clone()
                };
                // Place household near town tenements / inner roads (32x32 grid: around (10..21, 14..18))
                let home_x = rng.gen_range(9u8..=21u8);
                let home_y = rng.gen_range(14u8..=18u8);
                let hh_start_idx = world.people.len();

                let mut used_firsts: Vec<usize> = Vec::new();
                for member_i in 0..hh_size {
                    let pid = world.next_person_id;
                    world.next_person_id += 1;
                    let mut fidx = (pid as usize + rng.gen_range(0..citizen_first.len())) % citizen_first.len();
                    for _ in 0..citizen_first.len() {
                        if !used_firsts.contains(&fidx) {
                            break;
                        }
                        fidx = (fidx + 1) % citizen_first.len();
                    }
                    used_firsts.push(fidx);
                    let fname = citizen_first[fidx];
                    let role = role_wheel[rng.gen_range(0..role_wheel.len())];
                    let (work_x, work_y) = match role {
                        HumanRole::Farmer => (rng.gen_range(8u8..=21u8), if rng.gen_bool(0.5) { 18 } else { 22 }),
                        HumanRole::WaterBearer => (rng.gen_range(6u8..=24u8), 20),
                        HumanRole::Stonecutter => (22, 10),
                        HumanRole::Builder => (rng.gen_range(10u8..=22u8), 14),
                        HumanRole::Baker | HumanRole::Trader => (16, 16),
                        HumanRole::SporeForager => (rng.gen_range(4u8..=26u8), rng.gen_range(24u8..=28u8)),
                        HumanRole::Scribe => (12, 10),
                        HumanRole::Healer | HumanRole::Elder => (18, 12),
                        HumanRole::Guard => (14, 14),
                    };
                    let honesty: u8 = if rng.gen_bool(0.85) {
                        rng.gen_range(65..=96)
                    } else {
                        rng.gen_range(25..=64)
                    };
                    let age = if member_i == 0 {
                        rng.gen_range(90..220)
                    } else {
                        rng.gen_range(35..190)
                    };
                    world.people.push(Person {
                        id: pid,
                        name: format!("{fname} {surname}"),
                        age_seasons: age,
                        household_id: hh_id,
                        region_id: rid,
                        x: home_x,
                        y: home_y,
                        home_x,
                        home_y,
                        work_x,
                        work_y,
                        target_x: work_x,
                        target_y: work_y,
                        role,
                        creed: hh_creed.clone(),
                        fsm_state: HumanFsmState::RestingHome,
                        hunger: rng.gen_range(15..55),
                        thirst: rng.gen_range(15..55),
                        energy: rng.gen_range(170..235),
                        health: rng.gen_range(210..255),
                        mood: rng.gen_range(10..45),
                        stress: rng.gen_range(5..25),
                        honesty,
                        diligence: rng.gen_range(45..95),
                        sociability: rng.gen_range(35..92),
                        skill: rng.gen_range(20..70),
                        coin: rng.gen_range(18..65),
                        coin_savings: 12.0,
                        carrying: None,
                        infection_strain: 0,
                        infection_stage: InfectionStage::Healthy,
                        infection_timer: 0,
                        immune_strains: Vec::new(),
                        ties: Vec::new(),
                        journal: vec![format!("t0: Settled with family in {} as {}", world.graph.regions[&rid].name, role.as_str())],
                        alive: true,
                        aptitudes: Aptitudes::default(),
                        skills: Vec::new(),
                        workplace_id: None,
                        world_x: 0.0,
                        world_y: 0.0,
                        home_wx: 0,
                        home_wy: 0,
                        emergent_title: String::new(),
                        activity_label: String::new(),
                    });
                    spawned += 1;
                }

                // Wire real Family social ties inside household
                let hh_end_idx = world.people.len();
                let member_ids: Vec<u32> = world.people[hh_start_idx..hh_end_idx].iter().map(|p| p.id).collect();
                for idx in hh_start_idx..hh_end_idx {
                    let my_id = world.people[idx].id;
                    for &oid in &member_ids {
                        if oid != my_id {
                            world.people[idx].add_or_strengthen_tie(oid, TieKind::Family, 85);
                        }
                    }
                }
            }

            // Link this region's appointed Governor (if any) to an actual living resident in `world.people`!
            if let Some(&gov_id) = world.graph.office_assignment.get(&(rid, OfficeKind::Governor)) {
                if let Some(gov_ch) = world.graph.characters.get_mut(&gov_id) {
                    let pidx = world
                        .people
                        .iter()
                        .position(|p| p.region_id == rid && p.role == HumanRole::Elder)
                        .or_else(|| world.people.iter().position(|p| p.region_id == rid));
                    if let Some(idx) = pidx {
                        let person = &mut world.people[idx];
                        gov_ch.person_id = Some(person.id);
                        person.name = gov_ch.name.clone();
                        person.role = HumanRole::Elder;
                        person.log_event(0, format!("Appointed Governor of {}", world.graph.regions[&rid].name));
                    }
                }
            }
        }

        // 7. Generate contiguous 256x256 Far-Future Living Earth world map
        // (v2.1 pure AI-vs-AI world: no pre-seeded NPC Free Powers; all politics, trade,
        // guilds, and armies are driven strictly by the AI sovereign actors and their citizens.)
        crate::worldmap_gen::generate_contiguous_worldmap(&mut world);

        (world, bus)
    }

    /// Optional helper retained solely for legacy `NonStateV1` unit tests.
    /// Default v2.1 worlds contain strictly the AI sovereign actors.
    pub fn seed_legacy_free_powers(world: &mut WorldState) {
        let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
        if region_ids.is_empty() {
            return;
        }
        let frontier_rid = region_ids
            .iter()
            .copied()
            .find(|rid| world.graph.region_controller.get(rid).copied().flatten().is_none())
            .unwrap_or(region_ids[0]);
        let frontier_sid = world.graph.region_primary_site(frontier_rid);

        // Merchant Syndicate
        let synd_id = world.graph.alloc_id();
        world.graph.actors.insert(
            synd_id,
            Actor {
                id: synd_id,
                name: "Gilded Cistern Syndicate".into(),
                actor_kind: ActorKind::Syndicate,
                active: true,
                capital_site_id: None,
                doctrine_tags: vec!["free_trade".into(), "credit_ledger".into()],
            },
        );
        world.ledgers.insert(synd_id, EpistemicLedger::new(synd_id));
        let mut synd_cur = CurrencyState::new(synd_id, "GCS");
        synd_cur.treasury_coin = 950.0;
        synd_cur.salvage_reserves = 180.0;
        world.currencies.insert(synd_id, synd_cur);

        // Mercenary Free-Company
        let merc_id = world.graph.alloc_id();
        world.graph.actors.insert(
            merc_id,
            Actor {
                id: merc_id,
                name: "Ashen Spear Free-Company".into(),
                actor_kind: ActorKind::Mercenary,
                active: true,
                capital_site_id: None,
                doctrine_tags: vec!["coin_oath".into()],
            },
        );
        world.ledgers.insert(merc_id, EpistemicLedger::new(merc_id));
        let mut merc_cur = CurrencyState::new(merc_id, "ASH");
        merc_cur.treasury_coin = 350.0;
        world.currencies.insert(merc_id, merc_cur);

        let merc_army_id = world.graph.alloc_id();
        let merc_loc = match frontier_sid {
            Some(sid) => EntityLocation::AtSite {
                site_id: sid,
                region_id: frontier_rid,
            },
            None => EntityLocation::InRegion {
                region_id: frontier_rid,
            },
        };
        let frontier_name = world.graph.regions[&frontier_rid].name.clone();
        world.graph.armies.insert(
            merc_army_id,
            Army {
                id: merc_army_id,
                name: "Ashen Spear Banner".into(),
                owner_actor_id: merc_id,
                commander_char_id: None,
                location: merc_loc,
                path: Vec::new(),
                strength: 110,
                morale: 0.85,
                food_supply: 220,
                water_supply: 220,
                active: true,
                biography: vec![ProvenanceEvent {
                    tick: 0,
                    actor: Some(merc_id),
                    action: "chartered".into(),
                    detail: format!("Camped at {frontier_name} awaiting coin contracts"),
                }],
            },
        );

        // Wandering Cult
        let cult_id = world.graph.alloc_id();
        world.graph.actors.insert(
            cult_id,
            Actor {
                id: cult_id,
                name: "Order of the Weeping Spore".into(),
                actor_kind: ActorKind::Cult,
                active: true,
                capital_site_id: None,
                doctrine_tags: vec!["spore_mystic".into(), "wandering_pilgrims".into()],
            },
        );
        world.ledgers.insert(cult_id, EpistemicLedger::new(cult_id));
    }
}
