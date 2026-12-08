use protocol::*;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use sim_core::*;
use sim_modules::default_v1_modules;
use std::collections::BTreeMap;
use std::time::Instant;

#[derive(Debug, Default)]
struct SeedReport {
    seed: u64,
    elapsed_ms: u128,
    final_hash: String,
    harvest_failed: usize,
    skims: usize,
    contradictions: usize,
    audits_caught: usize,
    caravans_raided: usize,
    tariffs_evaded: usize,
    heresies: usize,
    coups: usize,
    exiles: usize,
    experiments: usize,
    archives_written: usize,
    archives_decayed: usize,
    couriers_delivered: usize,
    couriers_intercepted: usize,
    regions_captured: usize,
    deceived_records_seen: usize,
    pop_end: i64,
    refugee_waves: usize,
    price_spikes: usize,
    arbitrage: usize,
    creed_schisms: usize,
    avg_food_price: f64,
}

impl SeedReport {
    fn pillars_active(&self) -> usize {
        let mut n = 0;
        if self.harvest_failed > 0 { n += 1; }
        if self.skims > 0 && (self.audits_caught > 0 || self.contradictions > 0) { n += 1; }
        if self.caravans_raided > 0 || self.tariffs_evaded > 0 || self.regions_captured > 0 { n += 1; }
        if self.heresies > 0 || self.archives_decayed > 0 { n += 1; }
        if self.coups > 0 { n += 1; }
        n
    }
}

fn install_bot_policies(engine: &mut SimEngine) {
    let actors: Vec<ActorId> = engine.world.graph.actors.keys().copied().collect();
    let base_policies = [
        r#"POLICY drought_ration PRIORITY 20 COOLDOWN 10
           SCOPE own.regions WHERE reported_food_days < 22 OR has_symptom("soil_crust_white")
           DO set_ration(0.65), alert(HIGH, "drought_ration")"#,
        r#"POLICY audit_watch PRIORITY 30 COOLDOWN 35
           SCOPE own.regions WHERE report_age > 24 OR manifest_gap > 0.15 OR is_contradicted("stocks.food")
           DO dispatch_auditor(), alert(HIGH, "audit_dispatched")"#,
        r#"POLICY heresy_watch PRIORITY 15 COOLDOWN 20
           SCOPE own.regions WHERE heresy_pressure > 0.50
           DO fund_estate(spore_clergy, 20), alert(MED, "heresy_surge")"#,
        r#"POLICY border_tariff PRIORITY 10 COOLDOWN 40
           SCOPE border.routes
           DO tariff(salvage, 0.25), inspect_couriers(0.35)"#,
        r#"POLICY sluice_upkeep PRIORITY 12 COOLDOWN 25
           SCOPE own.regions WHERE has_symptom("sluice_groan")
           DO repair_infra(10), alert(MED, "sluice_wear")"#,
    ];

    for aid in actors {
        for src in base_policies {
            let rep = engine.set_policy(aid, src).expect("bot policy should parse");
            assert!(rep.valid, "bot policy invalid: {:?}", rep.errors);
        }
    }
}

fn step_heuristic_bots(engine: &mut SimEngine, tick: u64, tried_remedies: &mut BTreeMap<ActorId, usize>) {
    let actors: Vec<ActorId> = engine
        .world
        .graph
        .actors
        .values()
        .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
        .map(|a| a.id)
        .collect();

    let candidate_treatments = ["mix_ash", "reed_fallow", "silt_leach", "gypsum_dust"];

    for (idx, &aid) in actors.iter().enumerate() {
        let own_regions = engine.world.graph.actor_regions(aid);
        if own_regions.is_empty() {
            continue;
        }
        let Some(cap_r) = engine.world.graph.actor_capital_region(aid) else {
            continue;
        };

        // 1. Periodic supply caravans between capital and outer provinces (enables manifest cross-checks!)
        if tick % 25 == ((idx as u64) * 5) % 25 && own_regions.len() >= 2 {
            let dest_r = own_regions[(tick as usize / 25 + idx) % own_regions.len()];
            if dest_r != cap_r {
                let mut params = BTreeMap::new();
                params.insert("from_region".into(), FieldValue::Entity(cap_r));
                params.insert("to_region".into(), FieldValue::Entity(dest_r));
                params.insert("food".into(), FieldValue::Int(45));
                params.insert("salvage".into(), FieldValue::Int(12));
                engine.submit_order(aid, "caravan", params);
            }
        }

        // 2. Empirical black-box discovery: if a province shows soil_crust_white, try next treatment
        if tick % 40 == ((idx as u64) * 7) % 40 {
            let affected = own_regions.iter().copied().find(|&rid| {
                engine
                    .world
                    .ledgers
                    .get(&aid)
                    .map(|l| l.has_symptom(rid, "sym:soil_crust_white"))
                    .unwrap_or(false)
            });
            if let Some(rid) = affected {
                let step = tried_remedies.entry(aid).or_insert(0);
                let act = candidate_treatments[*step % candidate_treatments.len()];
                *step += 1;
                let mut params = BTreeMap::new();
                params.insert("region".into(), FieldValue::Entity(rid));
                params.insert("action".into(), FieldValue::Text(act.into()));
                engine.submit_order(aid, "experiment", params);
            }
        }

        // 3. Check experiment log: if a remedy reduced salinity, codify in Archive + install policy!
        let found_remedy: Option<String> = engine.world.ledgers.get(&aid).and_then(|l| {
            l.experiment_log.iter().rev().find_map(|line| {
                if line.contains("sym:-soil_crust_white") {
                    line.split("act=").nth(1)?.split_whitespace().next().map(|s| s.to_string())
                } else {
                    None
                }
            })
        });
        if let Some(rem) = found_remedy {
            let policy_exists = engine
                .world
                .policies
                .get(&aid)
                .map(|v| v.iter().any(|p| p.ast.name == "learned_alkali_remedy"))
                .unwrap_or(false);
            if !policy_exists {
                let psrc = format!(
                    r#"POLICY learned_alkali_remedy PRIORITY 25 COOLDOWN 15
                       SCOPE own.regions WHERE has_symptom("soil_crust_white")
                       DO apply_treatment("{rem}")"#
                );
                let _ = engine.set_policy(aid, &psrc);
                if let Some(arc_site) = engine
                    .world
                    .graph
                    .archives
                    .values()
                    .find(|a| engine.world.graph.site_controller.get(&a.site_id).copied().flatten() == Some(aid))
                    .map(|a| a.site_id)
                {
                    let mut params = BTreeMap::new();
                    params.insert("site".into(), FieldValue::Entity(arc_site));
                    params.insert("entry_id".into(), FieldValue::Text(format!("tr_alkali_{}", aid.0)));
                    params.insert("title".into(), FieldValue::Text("Alkali Soil Remedy".into()));
                    params.insert("tags".into(), FieldValue::Text("soil,alkali,remedy".into()));
                    params.insert("body".into(), FieldValue::Text(format!("obs:alkali_remedy={rem} clears=sym:soil_crust_white")));
                    engine.submit_order(aid, "archive_write", params);
                }
            }
        }

        // 4. Periodic diplomatic couriers & spy deployment
        if tick == 30 + (idx as u64) * 5 && actors.len() >= 2 {
            let target_actor = actors[(idx + 1) % actors.len()];
            let mut params = BTreeMap::new();
            params.insert("to_actor".into(), FieldValue::Entity(target_actor));
            params.insert("subject".into(), FieldValue::Text("Basin Water Pact".into()));
            params.insert(
                "body".into(),
                FieldValue::Text("We propose sharing canal water through the Alkali Wind season.".into()),
            );
            engine.submit_order(aid, "send_courier", params);

            // Deploy a route-watching spy into a border region
            if let Some(border_r) = own_regions
                .iter()
                .flat_map(|&r| engine.world.graph.neighbor_regions(r))
                .find(|r| engine.world.graph.region_controller.get(r).copied().flatten() != Some(aid))
            {
                let mut sp = BTreeMap::new();
                sp.insert("region".into(), FieldValue::Entity(border_r));
                sp.insert("mode".into(), FieldValue::Text("watch_route".into()));
                engine.submit_order(aid, "spy", sp);
            }
        }

        // 5. React to audit discrepancy by purging caught official (triggers Tyrant's Dilemma!)
        let audit_region: Option<RegionId> = engine.world.ledgers.get(&aid).and_then(|l| {
            l.pending_alerts
                .iter()
                .rev()
                .find(|a| a.tag == "audit_discrepancy" && a.tick + 2 >= tick)
                .and_then(|a| a.entity_id)
        });
        if let Some(rid) = audit_region {
            if let Some(&gov_id) = engine.world.graph.office_assignment.get(&(rid, OfficeKind::Governor)) {
                let mut params = BTreeMap::new();
                params.insert("character".into(), FieldValue::Entity(gov_id));
                engine.submit_order(aid, "purge", params);
            }
        }

        // 6. Occasional opportunistic border army march
        if tick % 180 == 90 + (idx as u64) * 15 {
            if let Some(army_id) = engine
                .world
                .graph
                .armies
                .values()
                .find(|a| a.active && a.owner_actor_id == aid && a.path.is_empty() && a.strength >= 90)
                .map(|a| a.id)
            {
                if let Some(target_r) = own_regions
                    .iter()
                    .flat_map(|&r| engine.world.graph.neighbor_regions(r))
                    .find(|r| engine.world.graph.region_controller.get(r).copied().flatten() != Some(aid))
                {
                    let mut mp = BTreeMap::new();
                    mp.insert("army".into(), FieldValue::Entity(army_id));
                    mp.insert("to_region".into(), FieldValue::Entity(target_r));
                    engine.submit_order(aid, "army_march", mp);
                }
            }
        }
    }
}

fn run_seed(seed: u64, ticks: u64) -> SeedReport {
    let t0 = Instant::now();
    let cfg = LegendsConfig::default();
    let (world, bus) = LegendsGenerator::generate(format!("soak_{seed}"), seed, &cfg);
    let mut engine = SimEngine::new(world, bus, default_v1_modules());
    install_bot_policies(&mut engine);

    let mut tried = BTreeMap::new();
    let mut deceived_records_seen = 0usize;

    for t in 1..=ticks {
        step_heuristic_bots(&mut engine, t, &mut tried);
        engine.tick();

        // Sample epistemic diff every 100 ticks to verify zero unmotivated deception
        if t % 100 == 0 {
            let aids: Vec<ActorId> = engine.world.graph.actors.keys().copied().collect();
            for aid in aids {
                if let Some(diff) = engine.epistemic_diff(aid) {
                    for item in &diff.discrepancies {
                        if item.category == EpistemicDiffCategory::Deceived {
                            assert!(
                                item.deception.is_some(),
                                "seed {seed} tick {t}: Deceived record missing DeceptionTrace!"
                            );
                            deceived_records_seen += 1;
                        }
                    }
                }
            }
        }
    }

    let mut rep = SeedReport {
        seed,
        elapsed_ms: t0.elapsed().as_millis(),
        final_hash: engine.state_hash(),
        deceived_records_seen,
        ..Default::default()
    };

    for ev in &engine.bus.history {
        match ev.kind {
            EventKind::HarvestFailed => rep.harvest_failed += 1,
            EventKind::SkimCommitted => rep.skims += 1,
            EventKind::ContradictionDetected => rep.contradictions += 1,
            EventKind::AuditDiscrepancyFound => rep.audits_caught += 1,
            EventKind::CaravanRaided => rep.caravans_raided += 1,
            EventKind::TariffEvaded => rep.tariffs_evaded += 1,
            EventKind::HeresyEmerged => rep.heresies += 1,
            EventKind::CoupLaunched => rep.coups += 1,
            EventKind::SovereignExiled => rep.exiles += 1,
            EventKind::ExperimentResolved => rep.experiments += 1,
            EventKind::ArchiveEntryWritten => rep.archives_written += 1,
            EventKind::ArchiveEntryDecayed => rep.archives_decayed += 1,
            EventKind::CourierDelivered => rep.couriers_delivered += 1,
            EventKind::CourierIntercepted => rep.couriers_intercepted += 1,
            EventKind::RegionCaptured => rep.regions_captured += 1,
            EventKind::RefugeeWaveSpawned => rep.refugee_waves += 1,
            EventKind::PriceSpike => rep.price_spikes += 1,
            EventKind::MerchantArbitrageDispatched => rep.arbitrage += 1,
            EventKind::CreedSchism => rep.creed_schisms += 1,
            _ => {}
        }
    }

    let settled_pop: i64 = engine
        .world
        .pops
        .values()
        .flat_map(|v| v.iter())
        .map(|c| c.size.max(0))
        .sum();
    let transit_pop: i64 = engine
        .world
        .graph
        .refugees
        .values()
        .filter(|w| w.active)
        .map(|w| w.size.max(0))
        .sum();
    rep.pop_end = settled_pop + transit_pop;

    let mkt_count = engine.world.markets.len();
    if mkt_count > 0 {
        let food_sum: f64 = engine
            .world
            .markets
            .values()
            .map(|m| m.prices.get(&ResourceKind::Food).copied().unwrap_or(1.0))
            .sum();
        rep.avg_food_price = food_sum / mkt_count as f64;
    }

    // Verify SQLite snapshot + event persistence on first seed
    if seed == 1001 {
        let store = SqliteStore::open_in_memory().expect("sqlite in-memory");
        store.save_snapshot(&engine).expect("save snapshot");
        store.append_events(&engine.bus.history).expect("append events");
        let cnt = store.event_count().expect("event count") as usize;
        assert_eq!(cnt, engine.bus.history.len(), "SQLite event count mismatch");
    }

    rep
}

fn seed_extra_households_to_target(world: &mut WorldState, target_people: usize, seed: u64) {
    if world.people.len() >= target_people {
        return;
    }
    let region_ids: Vec<RegionId> = world.graph.regions.keys().copied().collect();
    if region_ids.is_empty() {
        return;
    }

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

    let mut next_household_id: u32 = world
        .people
        .iter()
        .map(|p| p.household_id)
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xB3EC_1000_0001);
    let mut region_cursor = 0usize;

    while world.people.len() < target_people {
        let rid = region_ids[region_cursor % region_ids.len()];
        region_cursor += 1;

        let rname = world
            .graph
            .regions
            .get(&rid)
            .map(|r| r.name.clone())
            .unwrap_or_else(|| rid.to_string());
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

        let hh_id = next_household_id;
        next_household_id = next_household_id.saturating_add(1);
        let remaining = target_people - world.people.len();
        let hh_size = rng.gen_range(2usize..=5usize).min(remaining);
        let surname = citizen_last[rng.gen_range(0..citizen_last.len())];
        let hh_creed = if rng.gen_bool(0.78) {
            maj_creed
        } else {
            min_creed
        };

        let home_x = rng.gen_range(8u8..=15u8);
        let home_y = rng.gen_range(12u8..=15u8);
        let hh_start_idx = world.people.len();
        let mut used_firsts: Vec<usize> = Vec::with_capacity(hh_size);

        for member_i in 0..hh_size {
            let pid = world.next_person_id;
            world.next_person_id = world.next_person_id.saturating_add(1);
            let mut fidx =
                (pid as usize + rng.gen_range(0..citizen_first.len())) % citizen_first.len();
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
                HumanRole::Farmer => (
                    rng.gen_range(8u8..=21u8),
                    if rng.gen_bool(0.5) { 18 } else { 22 },
                ),
                HumanRole::WaterBearer => (rng.gen_range(6u8..=24u8), 20),
                HumanRole::Stonecutter => (22, 10),
                HumanRole::Builder => (rng.gen_range(10u8..=22u8), 14),
                HumanRole::Baker | HumanRole::Trader => (16, 16),
                HumanRole::SporeForager => (
                    rng.gen_range(4u8..=26u8),
                    rng.gen_range(24u8..=28u8),
                ),
                HumanRole::Scribe => (12, 10),
                HumanRole::Healer | HumanRole::Elder => (18, 12),
                HumanRole::Guard => (14, 14),
            };
            let honesty: u8 = if rng.gen_bool(0.85) {
                rng.gen_range(65..=96)
            } else {
                rng.gen_range(25..=64)
            };
            let age: u16 = if member_i == 0 {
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
                journal: vec![format!(
                    "t0: Settled with family in {rname} as {}",
                    role.as_str()
                )],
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
        }

        let hh_end_idx = world.people.len();
        let member_ids: Vec<u32> = world.people[hh_start_idx..hh_end_idx]
            .iter()
            .map(|p| p.id)
            .collect();
        for idx in hh_start_idx..hh_end_idx {
            let my_id = world.people[idx].id;
            for &oid in &member_ids {
                if oid != my_id {
                    world.people[idx].add_or_strengthen_tie(oid, TieKind::Family, 85);
                }
            }
        }
    }
}

fn run_bench_10k(regions: usize, ticks: u64) {
    let seed = 2026u64;
    let cfg = LegendsConfig {
        region_count: regions,
        actor_count: 4,
        prehistory_years: 250,
    };
    let (mut world, bus) = LegendsGenerator::generate("bench_10k", seed, &cfg);
    seed_extra_households_to_target(&mut world, 10_000, seed);

    let mut engine = SimEngine::new(world, bus, default_v1_modules());
    install_bot_policies(&mut engine);

    let t0 = Instant::now();
    for _ in 0..ticks {
        engine.tick();
    }
    let elapsed = t0.elapsed();
    let total_ms = elapsed.as_secs_f64() * 1000.0;
    let ms_per_tick = if ticks > 0 {
        total_ms / (ticks as f64)
    } else {
        0.0
    };
    let ticks_per_sec = if elapsed.as_secs_f64() > 0.0 {
        (ticks as f64) / elapsed.as_secs_f64()
    } else {
        0.0
    };

    let actual_regions = engine.world.graph.regions.len();
    let living_people = engine.world.people.iter().filter(|p| p.alive).count();
    let bio_cells: usize = engine.world.biospheres.values().map(|b| b.cells.len()).sum();

    let mstates = engine.module_states();
    let raw_bytes = serde_json::to_string(&engine.world)
        .expect("serialize world")
        .len()
        + serde_json::to_string(&mstates)
            .expect("serialize module states")
            .len();

    let store = SqliteStore::open_in_memory().expect("sqlite in-memory");
    store.save_snapshot(&engine).expect("save gzipped snapshot");
    let gzip_bytes = store
        .snapshot_blob_bytes(engine.world.tick)
        .expect("query snapshot blob bytes")
        .expect("snapshot row must exist");

    let reloaded = store
        .load_world_snapshot(engine.world.tick)
        .expect("reload gzipped snapshot")
        .expect("reloaded world must exist");
    assert_eq!(reloaded.people.len(), engine.world.people.len());

    let raw_snapshot_kb = raw_bytes as f64 / 1024.0;
    let gzip_snapshot_kb = gzip_bytes as f64 / 1024.0;
    let compression_ratio_pct = if raw_bytes > 0 {
        (gzip_bytes as f64 / raw_bytes as f64) * 100.0
    } else {
        0.0
    };
    let final_state_hash = engine.state_hash();

    println!("=== 10K-CITIZEN STRESS BENCHMARK ===");
    println!("regions:               {actual_regions}");
    println!("living_people:         {living_people}");
    println!("bio_cells:             {bio_cells}");
    println!("ticks:                 {ticks}");
    println!("total_ms:              {total_ms:.2}");
    println!("ms_per_tick:           {ms_per_tick:.2}");
    println!("ticks_per_sec:         {ticks_per_sec:.2}");
    println!("raw_snapshot_kb:       {raw_snapshot_kb:.2}");
    println!("gzip_snapshot_kb:      {gzip_snapshot_kb:.2}");
    println!("compression_ratio_pct: {compression_ratio_pct:.2}%");
    println!("final_state_hash:      {final_state_hash}");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut bench_10k = false;
    let mut bench_regions: usize = 20;
    let mut bench_ticks: u64 = 100;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--bench-10k" => bench_10k = true,
            "--regions" => {
                if let Some(v) = args.get(i + 1) {
                    bench_regions = v.parse::<usize>().expect("--regions expects an integer");
                    i += 1;
                }
            }
            "--ticks" => {
                if let Some(v) = args.get(i + 1) {
                    bench_ticks = v.parse::<u64>().expect("--ticks expects an integer");
                    i += 1;
                }
            }
            arg if arg.starts_with("--regions=") => {
                bench_regions = arg["--regions=".len()..]
                    .parse::<usize>()
                    .expect("--regions expects an integer");
            }
            arg if arg.starts_with("--ticks=") => {
                bench_ticks = arg["--ticks=".len()..]
                    .parse::<u64>()
                    .expect("--ticks expects an integer");
            }
            _ => {}
        }
        i += 1;
    }

    if bench_10k {
        run_bench_10k(bench_regions, bench_ticks);
        return;
    }

    println!("=== Silt & Seal — Phase 1 Headless Soak & Determinism Gate ===\n");

    // 1. Deterministic replay hash check (200 ticks run twice)
    let r_a = run_seed(4242, 200);
    let r_b = run_seed(4242, 200);
    assert_eq!(
        r_a.final_hash, r_b.final_hash,
        "DETERMINISM FAILURE: {} != {}",
        r_a.final_hash, r_b.final_hash
    );
    println!(
        "[PASS] Determinism parity (200 ticks, seed 4242): sha256={}\n",
        &r_a.final_hash[..16]
    );

    // 2. Five-seed 1,000-tick soak test
    let seeds = [1001u64, 2002, 3003, 4004, 5005];
    let mut all_ok = true;
    for seed in seeds {
        let rep = run_seed(seed, 1000);
        let pillars = rep.pillars_active();
        println!(
            "Seed {} ({:>4} ms) | pillars={pillars}/5 | hash={} | \
             eco_fail={} skim={} contra={} audit_catch={} raid={} tariff_ev={} \
             heresy={} coup={} exile={} exp={} arc_w={} arc_dec={} cour_ok={} cour_int={} cap={} dec_diff={} | \
             pop={} ref={} spike={} arb={} schism={} avg_fp={:.2}",
            rep.seed,
            rep.elapsed_ms,
            &rep.final_hash[..12],
            rep.harvest_failed,
            rep.skims,
            rep.contradictions,
            rep.audits_caught,
            rep.caravans_raided,
            rep.tariffs_evaded,
            rep.heresies,
            rep.coups,
            rep.exiles,
            rep.experiments,
            rep.archives_written,
            rep.archives_decayed,
            rep.couriers_delivered,
            rep.couriers_intercepted,
            rep.regions_captured,
            rep.deceived_records_seen,
            rep.pop_end,
            rep.refugee_waves,
            rep.price_spikes,
            rep.arbitrage,
            rep.creed_schisms,
            rep.avg_food_price,
        );
        if pillars < 4 {
            eprintln!("  [FAIL] Seed {seed} only activated {pillars}/5 pillars (required >= 4)");
            all_ok = false;
        }
        if rep.pop_end <= 2000 {
            eprintln!("  [FAIL] Seed {seed} ended with degenerate pop_end={} (required > 2000)", rep.pop_end);
            all_ok = false;
        }
        if !rep.avg_food_price.is_finite() || rep.avg_food_price >= 11.5 || rep.avg_food_price <= 0.25 {
            eprintln!("  [FAIL] Seed {seed} ended with degenerate avg_food_price={:.2}", rep.avg_food_price);
            all_ok = false;
        }
    }

    assert!(all_ok, "One or more soak seeds failed the >=4/5 pillar emergence gate!");
    println!("\n[PASS] All 5 seeds x 1,000 ticks passed determinism, SQLite, epistemic integrity, and pillar emergence gates!");
}
