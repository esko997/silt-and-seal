pub mod archives_v1;
pub mod biosphere_ca_v1;
pub mod city_v1;
pub mod cliodynamics_v1;
pub mod conflict_v2;
pub mod ecology_v1;
pub mod economy_v1;
pub mod epistemic_v1;
pub mod logistics_v1;
pub mod nonstate_v1;
pub mod people_v1;
pub mod policy_v1;
pub mod politics_v1;
pub mod pops_v1;
pub mod tech_v2;
pub mod trade_v2;
pub mod workplaces_v2;
pub mod worldmap_v2;

use sim_core::SimModule;

/// Convenience constructor registering the complete default v1 module stack.
pub fn default_v1_modules() -> Vec<Box<dyn SimModule>> {
    vec![
        Box::new(ecology_v1::EcologyV1::default()),
        Box::new(biosphere_ca_v1::BiosphereCaV1::default()),
        Box::new(worldmap_v2::WorldmapV2Module),
        Box::new(logistics_v1::LogisticsV1::default()),
        Box::new(economy_v1::EconomyV1::default()),
        Box::new(city_v1::CityV1::default()),
        Box::new(people_v1::PeopleV1::default()),
        Box::new(workplaces_v2::WorkplacesV2Module),
        Box::new(tech_v2::TechV2Module::new()),
        Box::new(trade_v2::TradeV2Module::new()),
        Box::new(conflict_v2::ConflictV2Module::new()),
        Box::new(pops_v1::PopsV1::default()),
        Box::new(nonstate_v1::NonStateV1::default()),
        Box::new(politics_v1::PoliticsV1::default()),
        Box::new(cliodynamics_v1::CliodynamicsV1Module::new()),
        Box::new(archives_v1::ArchivesV1::default()),
        Box::new(epistemic_v1::EpistemicV1::default()),
        Box::new(policy_v1::PolicyV1::default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use protocol::*;
    use sim_core::*;
    use std::collections::BTreeMap;

    #[test]
    fn deterministic_replay_and_sqlite_snapshot() {
        let cfg = LegendsConfig::default();
        let (w1, b1) = LegendsGenerator::generate("t1", 777, &cfg);
        let mut e1 = SimEngine::new(w1, b1, default_v1_modules());
        e1.step_n(60);

        let (w2, b2) = LegendsGenerator::generate("t1", 777, &cfg);
        let mut e2 = SimEngine::new(w2, b2, default_v1_modules());
        e2.step_n(60);

        assert_eq!(e1.state_hash(), e2.state_hash());

        let store = SqliteStore::open_in_memory().unwrap();
        store.save_snapshot(&e1).unwrap();
        store.append_events(&e1.bus.history).unwrap();
        assert_eq!(store.event_count().unwrap() as usize, e1.bus.history.len());
    }

    #[test]
    fn empirical_experiment_and_archive_blur() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("exp_test", 999, &cfg);
        let remedy = w.physics.alkali_remedy.clone();
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        let actor_id = *engine.world.graph.actors.keys().next().unwrap();
        let region_id = engine.world.graph.actor_regions(actor_id)[0];

        let mut params = BTreeMap::new();
        params.insert("region".into(), FieldValue::Entity(region_id));
        params.insert("action".into(), FieldValue::Text(remedy));
        engine.submit_order(actor_id, "experiment", params);
        engine.step_n(6);

        let log = &engine.world.ledgers[&actor_id].experiment_log;
        assert!(!log.is_empty(), "expected experiment result in actor ledger");
        assert!(log[0].contains("sym:-soil_crust_white"));

        let degraded = ArchiveEntry {
            entry_id: "frag_1".into(),
            kind: EntryKind::RuinFragment,
            tags: vec!["soil".into()],
            title: "Old Tablet".into(),
            body: "alkali crust yields drop sharply when canal water recedes".into(),
            authored_tick: 0,
            last_recopied_tick: 0,
            clarity: 0.35,
            provenance: EntryProvenance::ExcavatedRuin,
            biography: Vec::new(),
        };
        let rendered = degraded.rendered_body();
        assert!(rendered.contains("[...blurred...]"));
    }

    #[test]
    fn economy_debasement_and_debt_default() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("econ_test", 1234, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        let actor_id = *engine.world.graph.actors.keys().next().unwrap();
        let cap_r = engine.world.graph.actor_capital_region(actor_id).unwrap();

        let init_curr = engine.world.currencies[&actor_id].clone();

        // 1. Debase currency: lowers purity & FX, mints coin into treasury
        let mut debase_params = BTreeMap::new();
        debase_params.insert("rate".into(), FieldValue::Float(0.20));
        engine.submit_order(actor_id, "debase", debase_params);
        engine.step_n(1);

        let after_debase = engine.world.currencies[&actor_id].clone();
        assert!(after_debase.purity < init_curr.purity - 0.10, "expected purity drop after debase");
        assert!(after_debase.fx_vs_salvage < init_curr.fx_vs_salvage, "expected FX drop after debase");
        assert!(after_debase.treasury_coin > init_curr.treasury_coin + 40.0, "expected coin minting");
        assert_eq!(after_debase.debase_count, 1);
        assert!(
            engine.bus.history.iter().any(|e| e.kind == EventKind::CurrencyDebased && e.primary_entity == actor_id),
            "expected CurrencyDebased event"
        );

        // 2. Borrow coin: creates DebtRecord and boosts treasury
        let mut borrow_params = BTreeMap::new();
        borrow_params.insert("amount".into(), FieldValue::Float(400.0));
        borrow_params.insert("region".into(), FieldValue::Entity(cap_r));
        engine.submit_order(actor_id, "borrow", borrow_params);
        engine.step_n(1);

        let active_debts: Vec<&DebtRecord> = engine
            .world
            .debts
            .iter()
            .filter(|d| d.debtor_actor_id == actor_id && !d.defaulted)
            .collect();
        assert_eq!(active_debts.len(), 1, "expected 1 active debt record");
        assert!((active_debts[0].principal - 400.0).abs() < 1e-6);
        assert!(engine.world.currencies[&actor_id].treasury_coin > after_debase.treasury_coin + 350.0);
        assert!(
            engine.bus.history.iter().any(|e| e.kind == EventKind::DebtBorrowed && e.primary_entity == actor_id),
            "expected DebtBorrowed event"
        );

        // 3. Default on debt: freezes credit, slashes FX, lowers creditor estate loyalty
        let fx_before_default = engine.world.currencies[&actor_id].fx_vs_salvage;
        let loyalty_before: f64 = engine
            .world
            .graph
            .estates
            .values()
            .filter(|e| e.region_id == cap_r)
            .map(|e| e.loyalty)
            .sum();
        engine.submit_order(actor_id, "default", BTreeMap::new());
        engine.step_n(1);

        let after_default = engine.world.currencies[&actor_id].clone();
        assert!(
            after_default.credit_frozen_until > engine.world.tick,
            "expected credit freeze after default"
        );
        assert!(
            after_default.fx_vs_salvage < fx_before_default * 0.70,
            "expected sharp FX slash after default"
        );
        assert!(
            engine
                .world
                .debts
                .iter()
                .filter(|d| d.debtor_actor_id == actor_id)
                .all(|d| d.defaulted && d.principal == 0.0),
            "expected all debts marked defaulted with zero principal"
        );
        let loyalty_after: f64 = engine
            .world
            .graph
            .estates
            .values()
            .filter(|e| e.region_id == cap_r)
            .map(|e| e.loyalty)
            .sum();
        assert!(loyalty_after < loyalty_before - 0.50, "expected creditor estate loyalty drop");
        assert!(
            engine.bus.history.iter().any(|e| e.kind == EventKind::DebtDefaulted && e.primary_entity == actor_id),
            "expected DebtDefaulted event"
        );

        // Borrowing while credit is frozen must be rejected
        let mut blocked_borrow = BTreeMap::new();
        blocked_borrow.insert("amount".into(), FieldValue::Float(200.0));
        engine.submit_order(actor_id, "borrow", blocked_borrow);
        engine.step_n(1);
        assert!(
            engine
                .world
                .debts
                .iter()
                .filter(|d| d.debtor_actor_id == actor_id && !d.defaulted)
                .count()
                == 0,
            "expected borrow during credit freeze to be rejected"
        );
    }

    #[test]
    fn pops_refugee_migration_and_arrival() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("pop_test", 5678, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let origin_r = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| !engine.world.graph.neighbor_regions(rid).is_empty())
            .expect("expected region with neighbor");
        let origin_sid = engine.world.graph.region_primary_site(origin_r).unwrap();
        let neighbors = engine.world.graph.neighbor_regions(origin_r);

        // Advance to tick 24 so tick 25 triggers the 25-tick refugee spawn check
        engine.step_n(24);

        // Force severe food scarcity & militancy in origin, calm & cheap food in neighbors
        if let Some(cohorts) = engine.world.pops.get_mut(&origin_sid) {
            for c in cohorts.iter_mut() {
                c.need_survival = 0.20;
                c.militancy = 0.88;
                if c.size < 100 {
                    c.size = 120;
                }
            }
        }
        if let Some(mkt) = engine.world.markets.get_mut(&origin_sid) {
            mkt.prices.insert(ResourceKind::Food, 3.2);
        }
        for &nb in &neighbors {
            if let Some(ns) = engine.world.graph.region_primary_site(nb) {
                if let Some(mkt) = engine.world.markets.get_mut(&ns) {
                    mkt.prices.insert(ResourceKind::Food, 0.85);
                }
                if let Some(cohorts) = engine.world.pops.get_mut(&ns) {
                    for c in cohorts.iter_mut() {
                        c.need_survival = 0.90;
                        c.militancy = 0.08;
                    }
                }
            }
        }

        // Tick 15 spawns the RefugeeWave
        engine.step_n(1);
        let spawned_wave_id = engine
            .world
            .graph
            .refugees
            .values()
            .find(|w| w.origin_region == origin_r)
            .map(|w| w.id)
            .expect("expected a physical RefugeeWave to spawn from distressed origin");
        assert!(
            engine
                .bus
                .history
                .iter()
                .any(|e| e.kind == EventKind::RefugeeWaveSpawned && e.primary_entity == spawned_wave_id),
            "expected RefugeeWaveSpawned event"
        );

        // Step enough ticks for LogisticsV1 to move the wave along the route and PopsV1 to merge it
        engine.step_n(20);
        let wave = &engine.world.graph.refugees[&spawned_wave_id];
        assert!(!wave.active, "expected RefugeeWave to arrive and merge at destination");
        assert_eq!(wave.location.current_region(), wave.dest_region);
        assert!(
            engine
                .bus
                .history
                .iter()
                .any(|e| e.kind == EventKind::RefugeeArrived && e.primary_entity == spawned_wave_id),
            "expected RefugeeArrived event"
        );
    }

    #[test]
    fn bankruptcy_triggers_army_mutiny() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("mutiny_test", 2026, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (army_id, owner, army_rid) = engine
            .world
            .graph
            .armies
            .values()
            .find(|a| a.active && a.strength > 0)
            .map(|a| (a.id, a.owner_actor_id, a.location.current_region()))
            .expect("expected an active starting army");

        // Zero regional tax collection so treasury stays empty across the 15-tick pay cycle
        for rid in engine.world.graph.actor_regions(owner) {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        if let Some(curr) = engine.world.currencies.get_mut(&owner) {
            curr.treasury_coin = 0.0;
            curr.fx_vs_salvage = 0.30;
            curr.purity = 0.25;
            curr.money_supply = 12_000.0;
        }
        if let Some(army) = engine.world.graph.armies.get_mut(&army_id) {
            army.morale = 0.35;
        }

        engine.step_n(15);

        let army = &engine.world.graph.armies[&army_id];
        assert!(!army.active, "expected bankrupt unpaid army to mutiny and disband");
        assert_eq!(army.strength, 0);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ArmyMutinied
                    && e.primary_entity == army_id
                    && e.secondary_entities == vec![owner, army_rid]
                    && e.payload["reason"] == "unpaid_bankruptcy"
            }),
            "expected ArmyMutinied event to fire on bankruptcy"
        );
    }

    #[test]
    fn playable_exile_revolt_and_abdicate() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("exile_test", 4242, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_ids: Vec<ActorId> = engine.world.graph.actors.keys().copied().collect();
        let exile_id = actor_ids[0];
        let patron_id = actor_ids[1];
        let target_rid = engine.world.graph.actor_regions(exile_id)[0];

        // Transition exile_id into a landless active Exile
        for rid in engine.world.graph.actor_regions(exile_id) {
            engine.world.graph.region_controller.insert(rid, None);
        }
        for sid in engine.world.graph.actor_sites(exile_id) {
            engine.world.graph.site_controller.insert(sid, None);
        }
        if let Some(act) = engine.world.graph.actors.get_mut(&exile_id) {
            act.actor_kind = ActorKind::Exile;
            act.capital_site_id = None;
        }

        // 1. Petition a distinct active Sovereign for sanctuary/backing
        let mut pet_params = BTreeMap::new();
        pet_params.insert("to_actor".into(), FieldValue::Entity(patron_id));
        engine.submit_order(exile_id, "petition_sanctuary", pet_params);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ExileSanctuaryPetitioned
                    && e.primary_entity == exile_id
                    && e.payload["backing"].as_f64().unwrap_or(0.0) >= 0.34
            }),
            "expected ExileSanctuaryPetitioned event with backing increase"
        );

        // Wait out the 15-tick exile action cooldown, then prime high unrest on target_rid
        engine.step_n(15);
        for est in engine.world.graph.estates.values_mut() {
            if est.region_id == target_rid {
                est.unrest = 0.60;
            }
        }

        // 2. Incite loyalist revolt and reclaim sovereignty
        let mut rev_params = BTreeMap::new();
        rev_params.insert("region".into(), FieldValue::Entity(target_rid));
        engine.submit_order(exile_id, "incite_revolt", rev_params);
        engine.step_n(1);

        assert_eq!(
            engine.world.graph.actors[&exile_id].actor_kind,
            ActorKind::Sovereign,
            "expected successful revolt to restore Sovereign status"
        );
        assert_eq!(
            engine.world.graph.region_controller.get(&target_rid).copied().flatten(),
            Some(exile_id),
            "expected exile actor to reclaim target region"
        );
        assert_eq!(
            engine.world.graph.actors[&exile_id].capital_site_id,
            engine.world.graph.region_primary_site(target_rid)
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ExileRevoltIncited
                    && e.primary_entity == exile_id
                    && e.payload["reclaimed"] == true
                    && e.chronicle_tier == ChronicleTier::Historic
            }),
            "expected Historic ExileRevoltIncited event with reclaimed=true"
        );

        // 3. Abdicate permanently with custom epitaph
        let mut abd_params = BTreeMap::new();
        abd_params.insert("epitaph".into(), FieldValue::Text("Into the alkali dusk".into()));
        engine.submit_order(exile_id, "abdicate", abd_params);
        engine.step_n(1);

        let retired = &engine.world.graph.actors[&exile_id];
        assert!(!retired.active, "expected abdicated actor to become inactive");
        assert_eq!(retired.actor_kind, ActorKind::Exile);
        assert!(retired.capital_site_id.is_none());
        assert!(
            engine.world.graph.actor_regions(exile_id).is_empty(),
            "expected abdicated actor's regions to become unclaimed"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ActorAbdicated
                    && e.primary_entity == exile_id
                    && e.payload["reason"] == "abdicated"
                    && e.payload["epitaph"] == "Into the alkali dusk"
            }),
            "expected ActorAbdicated event"
        );
    }

    #[test]
    fn conservation_skim_hoard_seized_by_auditor() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("conservation_test", 31415, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (owner, prov_rid, prov_sid, gov_id) = engine
            .world
            .graph
            .office_assignment
            .iter()
            .find_map(|(&(rid, office), &cid)| {
                if office != OfficeKind::Governor {
                    return None;
                }
                let owner = engine.world.graph.region_controller.get(&rid).copied().flatten()?;
                let cap_r = engine.world.graph.actor_capital_region(owner)?;
                if rid == cap_r {
                    return None;
                }
                engine.world.graph.shortest_path(cap_r, rid)?;
                let sid = engine.world.graph.region_primary_site(rid)?;
                let ch = engine.world.graph.characters.get(&cid)?;
                if ch.alive && ch.home_actor_id == owner {
                    Some((owner, rid, sid, cid))
                } else {
                    None
                }
            })
            .expect("expected a reachable non-capital province with an alive governor");

        // Configure governor to skim on tick 15, then be deterred once audited
        if let Some(gov) = engine.world.graph.characters.get_mut(&gov_id) {
            gov.greed = 0.85;
            gov.loyalty = 0.55;
            gov.audit_fear = 0.05;
            gov.ambition = 0.10;
        }
        // Buffer granary food and halt food exports so conservation accounting is unperturbed
        engine
            .world
            .pending_stock_deltas
            .push((prov_sid, ResourceKind::Food, 200));
        engine
            .world
            .halted_exports
            .entry(prov_rid)
            .or_default()
            .push(ResourceKind::Food);

        // Advance to tick 14 and snapshot granary food prior to the tick-15 skim
        engine.step_n(14);
        let food_before_skim = engine
            .world
            .truth
            .get_measured(prov_rid, "stocks.food")
            .and_then(|v| v.as_i64())
            .expect("expected stocks.food truth on province");

        // Tick 15 triggers PoliticsV1 skim (+stash, -pending_stock_deltas); tick 16 drains delta into granary
        engine.step_n(2);
        let stash = engine.world.graph.characters[&gov_id].secret_food_stash;
        assert!(stash > 0, "expected greedy governor to accumulate secret_food_stash");
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::SkimCommitted
                    && e.primary_entity == prov_rid
                    && e.payload["amount"].as_i64() == Some(stash)
            }),
            "expected SkimCommitted event matching secret_food_stash"
        );
        let food_after_skim = engine
            .world
            .truth
            .get_measured(prov_rid, "stocks.food")
            .and_then(|v| v.as_i64())
            .expect("expected stocks.food truth after skim");
        assert!(
            food_after_skim <= food_before_skim - stash,
            "expected granary food ({food_after_skim}) to drop by at least skimmed stash ({stash}) from {food_before_skim}"
        );

        // Dispatch physical Auditor to the province and step until StashSeized fires
        let mut audit_params = BTreeMap::new();
        audit_params.insert("region".into(), FieldValue::Entity(prov_rid));
        engine.submit_order(owner, "audit", audit_params);

        let mut seized = false;
        for _ in 0..25 {
            engine.step_n(1);
            if engine.bus.history.iter().any(|e| {
                e.kind == EventKind::StashSeized
                    && e.primary_entity == prov_rid
                    && e.secondary_entities == vec![gov_id, owner]
                    && e.payload["food_seized"].as_i64() == Some(stash)
                    && e.chronicle_tier == ChronicleTier::Notable
            }) {
                seized = true;
                break;
            }
        }
        assert!(seized, "expected Auditor to emit Notable StashSeized event");
        assert_eq!(
            engine.world.graph.characters[&gov_id].secret_food_stash, 0,
            "expected governor secret_food_stash to be zeroed after seizure"
        );

        // Capture granary food right before LogisticsV1 drains the recovery delta on the next tick
        let food_before_recovery = engine
            .world
            .truth
            .get_measured(prov_rid, "stocks.food")
            .and_then(|v| v.as_i64())
            .expect("expected stocks.food before recovery drain");
        engine.step_n(1);
        let food_after_recovery = engine
            .world
            .truth
            .get_measured(prov_rid, "stocks.food")
            .and_then(|v| v.as_i64())
            .expect("expected stocks.food after recovery drain");
        assert!(
            food_after_recovery >= food_before_recovery + stash - 10,
            "expected seized stash ({stash}) to flow back into granary ({food_before_recovery} -> {food_after_recovery})"
        );
        assert_eq!(
            engine.world.graph.characters[&gov_id].secret_food_stash, 0,
            "expected secret_food_stash to remain zeroed"
        );
    }

    #[test]
    fn refugee_contagion_spreads_spore_cough() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("contagion_test", 6789, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let origin_r = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| !engine.world.graph.neighbor_regions(rid).is_empty())
            .expect("expected region with neighbor");
        let origin_sid = engine.world.graph.region_primary_site(origin_r).unwrap();
        let neighbors = engine.world.graph.neighbor_regions(origin_r);

        // Advance to tick 24 so tick 25 triggers the 25-tick refugee spawn check
        engine.step_n(24);

        // Seed active contagion and severe distress on origin, calm/cheap food on neighbors
        engine.world.region_contagion_ticks.insert(origin_r, 30);
        if let Some(cohorts) = engine.world.pops.get_mut(&origin_sid) {
            for c in cohorts.iter_mut() {
                c.need_survival = 0.20;
                c.militancy = 0.88;
                if c.size < 100 {
                    c.size = 120;
                }
            }
        }
        if let Some(mkt) = engine.world.markets.get_mut(&origin_sid) {
            mkt.prices.insert(ResourceKind::Food, 3.2);
        }
        for &nb in &neighbors {
            engine.world.region_contagion_ticks.remove(&nb);
            if let Some(ns) = engine.world.graph.region_primary_site(nb) {
                if let Some(mkt) = engine.world.markets.get_mut(&ns) {
                    mkt.prices.insert(ResourceKind::Food, 0.85);
                }
                if let Some(cohorts) = engine.world.pops.get_mut(&ns) {
                    for c in cohorts.iter_mut() {
                        c.need_survival = 0.90;
                        c.militancy = 0.08;
                    }
                }
            }
        }

        // Tick 25 spawns a contagious RefugeeWave
        engine.step_n(1);
        let (wave_id, dest_r) = engine
            .world
            .graph
            .refugees
            .values()
            .find(|w| w.origin_region == origin_r)
            .map(|w| (w.id, w.dest_region))
            .expect("expected a physical RefugeeWave to spawn from contagious origin");
        assert!(
            engine.world.graph.refugees[&wave_id].carries_spore_cough,
            "expected spawned RefugeeWave to carry spore cough"
        );

        // Step until the RefugeeWave arrives at destination
        for _ in 0..25 {
            if !engine.world.graph.refugees[&wave_id].active {
                break;
            }
            engine.step_n(1);
        }
        assert!(
            !engine.world.graph.refugees[&wave_id].active,
            "expected contagious RefugeeWave to arrive at destination"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::ContagionSpread
                    && e.primary_entity == dest_r
                    && e.secondary_entities == vec![wave_id, origin_r]
                    && e.payload["symptom"] == "sym:spore_cough"
                    && e.chronicle_tier == ChronicleTier::Notable
            }),
            "expected Notable ContagionSpread event on destination region"
        );
        assert!(
            engine
                .world
                .region_contagion_ticks
                .get(&dest_r)
                .copied()
                .unwrap_or(0)
                > 0,
            "expected active contagion timer on destination region"
        );
        assert!(
            engine
                .world
                .truth
                .entities
                .get(&dest_r)
                .map(|t| t.symptoms.contains("sym:spore_cough"))
                .unwrap_or(false),
            "expected sym:spore_cough symptom published on destination region"
        );
    }

    #[test]
    fn purge_creates_kin_vendetta_and_intel_leak() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("vendetta_test", 8080, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (owner, gov_id, kin_id) = engine
            .world
            .graph
            .relationships
            .iter()
            .find_map(|e| {
                if e.kind != RelationKind::Kin {
                    return None;
                }
                let from_ch = engine.world.graph.characters.get(&e.from)?;
                let to_ch = engine.world.graph.characters.get(&e.to)?;
                if from_ch.alive && to_ch.alive && from_ch.office == OfficeKind::Governor {
                    Some((from_ch.home_actor_id, from_ch.id, to_ch.id))
                } else if from_ch.alive && to_ch.alive && to_ch.office == OfficeKind::Governor {
                    Some((to_ch.home_actor_id, to_ch.id, from_ch.id))
                } else {
                    None
                }
            })
            .expect("expected Legends to seed an alive Governor with an alive Kin");

        // Purge the Governor with Kin ties and step 1 tick
        let mut purge_params = BTreeMap::new();
        purge_params.insert("character".into(), FieldValue::Entity(gov_id));
        engine.submit_order(owner, "purge", purge_params);
        engine.step_n(1);

        assert!(!engine.world.graph.characters[&gov_id].alive);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::SuccessionAppointed
                    && e.secondary_entities.first().copied() == Some(owner)
            }),
            "expected SuccessionAppointed event for replacement official"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::VendettaFormed
                    && e.primary_entity == kin_id
                    && e.secondary_entities == vec![owner, gov_id]
                    && e.chronicle_tier == ChronicleTier::Notable
            }),
            "expected Notable VendettaFormed event for grieving kin"
        );
        assert!(
            engine.world.graph.relationships.iter().any(|e| {
                e.from == kin_id && e.to == owner && e.kind == RelationKind::Vendetta
            }),
            "expected Vendetta relationship edge against sovereign"
        );
        assert!(
            engine.world.graph.characters[&kin_id]
                .memories
                .iter()
                .any(|m| m.kind == MemoryKind::LostKin && m.subject == Some(gov_id)),
            "expected LostKin memory recorded on grieving kin"
        );

        // Step to the next % 20 == 0 tick and verify Vendetta intel leak into a rival ledger
        let rem = 20 - (engine.world.tick % 20);
        engine.step_n(rem);

        let leak_ev = engine
            .bus
            .history
            .iter()
            .find(|e| e.kind == EventKind::IntelLeaked && e.primary_entity == kin_id)
            .expect("expected IntelLeaked event from vendetta-bearing kin");
        assert_eq!(leak_ev.chronicle_tier, ChronicleTier::Notable);
        let leaked_region = leak_ev.secondary_entities[0];
        let rival_id = leak_ev.secondary_entities[1];
        assert_ne!(rival_id, owner);

        let rival_ledger = engine
            .world
            .ledgers
            .get(&rival_id)
            .expect("expected rival EpistemicLedger to exist");
        for field in ["stocks.food", "unrest", "garrison_strength"] {
            let rec = rival_ledger
                .get_field(leaked_region, field)
                .unwrap_or_else(|| panic!("expected leaked field {field} in rival ledger"));
            assert_eq!(
                rec.source,
                InfoSource::SpyReport(kin_id),
                "expected {field} to arrive as SpyReport from leaker"
            );
        }
    }

    #[test]
    fn world_scar_and_archive_provenance_persist() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("scar_prov_test", 9001, &cfg);
        let aggravant = w.physics.alkali_aggravant.clone();
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = *engine.world.graph.actors.keys().next().unwrap();
        let region_id = engine.world.graph.actor_regions(actor_id)[0];

        // 1. Force extreme salinity via repeated alkali_aggravant experiments so salinity exceeds 0.72
        for _ in 0..5 {
            let mut params = BTreeMap::new();
            params.insert("region".into(), FieldValue::Entity(region_id));
            params.insert("action".into(), FieldValue::Text(aggravant.clone()));
            engine.submit_order(actor_id, "experiment", params);
        }
        engine.step_n(6);

        let region = &engine.world.graph.regions[&region_id];
        assert_eq!(
            region
                .scars
                .iter()
                .filter(|s| s.kind == WorldScarKind::SaltSinkhole)
                .count(),
            1,
            "expected exactly one permanent SaltSinkhole scar on region after extreme aggravant salinity"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::WorldScarFormed
                    && e.primary_entity == region_id
                    && e.payload["scar"] == "salt_sinkhole"
                    && e.chronicle_tier == ChronicleTier::Historic
            }),
            "expected Historic WorldScarFormed event for salt_sinkhole"
        );

        // 2. Write a new ArchiveEntry and recopy it via standing policy; verify provenance biography chain
        let (arc_id, arc_site_id) = engine
            .world
            .graph
            .archives
            .values()
            .find(|a| {
                engine
                    .world
                    .graph
                    .site_controller
                    .get(&a.site_id)
                    .copied()
                    .flatten()
                    == Some(actor_id)
            })
            .map(|a| (a.id, a.site_id))
            .expect("expected actor to control a capital archive");

        let mut write_params = BTreeMap::new();
        write_params.insert("site".into(), FieldValue::Entity(arc_site_id));
        write_params.insert("entry_id".into(), FieldValue::Text("treatise_salt_1".into()));
        write_params.insert("title".into(), FieldValue::Text("On Alkali Sinkholes".into()));
        write_params.insert(
            "body".into(),
            FieldValue::Text("Avoid aggravant dosing when white crust thickens.".into()),
        );
        write_params.insert("tags".into(), FieldValue::Text("soil,scar".into()));
        engine.submit_order(actor_id, "archive_write", write_params);
        engine.step_n(1);

        let after_write = engine.world.graph.archives[&arc_id]
            .entries
            .get("treatise_salt_1")
            .expect("expected treatise_salt_1 to exist after archive_write");
        assert_eq!(after_write.biography.len(), 1);
        assert_eq!(after_write.biography[0].action, "authored");
        assert_eq!(after_write.biography[0].actor, Some(actor_id));

        let rep = engine
            .set_policy(
                actor_id,
                "POLICY preserve_scrolls PRIORITY 10 COOLDOWN 5 SCOPE own.archives DO recopy_archive()",
            )
            .expect("recopy policy should parse");
        assert!(rep.valid, "recopy policy should validate: {:?}", rep.errors);
        engine.step_n(1);

        let after_recopy = engine.world.graph.archives[&arc_id]
            .entries
            .get("treatise_salt_1")
            .expect("expected treatise_salt_1 to persist after recopy");
        assert!(
            after_recopy.biography.len() >= 2,
            "expected authored + recopied provenance events, got {:?}",
            after_recopy.biography
        );
        assert_eq!(after_recopy.biography[0].action, "authored");
        assert_eq!(after_recopy.biography[1].action, "recopied");
        assert_eq!(after_recopy.biography[1].actor, Some(actor_id));
    }

    #[test]
    fn syndicate_seizes_customs_on_default() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("syndicate_test", 13579, &cfg);
        LegendsGenerator::seed_legacy_free_powers(&mut w);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereign_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active Sovereign actor");
        let synd_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Syndicate)
            .map(|a| a.id)
            .expect("expected active Syndicate actor");
        let sov_regions = engine.world.graph.actor_regions(sovereign_id);
        assert!(!sov_regions.is_empty());

        let mut borrow_params = BTreeMap::new();
        borrow_params.insert("amount".into(), FieldValue::Float(400.0));
        engine.submit_order(sovereign_id, "borrow", borrow_params);
        engine.step_n(1);

        engine.submit_order(sovereign_id, "default", BTreeMap::new());
        engine.step_n(1);

        let seized_ev = engine
            .bus
            .history
            .iter()
            .find(|e| {
                e.kind == EventKind::CustomsSeized
                    && e.secondary_entities == vec![synd_id, sovereign_id]
                    && e.chronicle_tier == ChronicleTier::Historic
            })
            .expect("expected Historic CustomsSeized event after sovereign default");
        let seized_rid = seized_ev.primary_entity;
        assert!(
            sov_regions.contains(&seized_rid),
            "expected seized region {seized_rid} to belong to defaulter {sovereign_id}"
        );
        assert_eq!(
            engine.world.seized_customs.get(&seized_rid).copied(),
            Some(synd_id),
            "expected world.seized_customs to record the Syndicate"
        );

        // Next tick must not double-seize another region from the same DebtDefaulted event
        let seized_count_before = engine.world.seized_customs.len();
        engine.step_n(1);
        assert_eq!(
            engine.world.seized_customs.len(),
            seized_count_before,
            "expected single DebtDefaulted event to seize customs only once"
        );
    }

    #[test]
    fn mercenary_hire_and_defection_on_outbid() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("merc_test", 24680, &cfg);
        LegendsGenerator::seed_legacy_free_powers(&mut w);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least two Sovereign actors");
        let sov_a = sovereigns[0];
        let sov_b = sovereigns[1];

        let merc_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Mercenary)
            .map(|a| a.id)
            .expect("expected active Mercenary actor");

        // Sovereign A hires Mercenary for 200 coin
        let mut hire_a = BTreeMap::new();
        hire_a.insert("merc_actor".into(), FieldValue::Entity(merc_id));
        hire_a.insert("payment".into(), FieldValue::Float(200.0));
        engine.submit_order(sov_a, "hire_mercs", hire_a);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::MercenaryContracted
                    && e.primary_entity == merc_id
                    && e.secondary_entities == vec![sov_a]
                    && e.chronicle_tier == ChronicleTier::Notable
            }),
            "expected MercenaryContracted event for Sovereign A"
        );
        assert_eq!(
            engine.world.merc_contracts[&merc_id].employer_actor_id,
            sov_a
        );

        // Lowball bid from Sovereign B (< 1.25x = 250) must be rejected
        let mut low_b = BTreeMap::new();
        low_b.insert("merc_actor".into(), FieldValue::Entity(merc_id));
        low_b.insert("payment".into(), FieldValue::Float(220.0));
        engine.submit_order(sov_b, "hire_mercs", low_b);
        engine.step_n(1);
        assert_eq!(
            engine.world.merc_contracts[&merc_id].employer_actor_id,
            sov_a,
            "expected lowball bid below 1.25x to leave contract with Sovereign A"
        );

        // Sovereign B outbids by > 1.25x (260 > 250) -> Mercenary defects to B
        let mut outbid_b = BTreeMap::new();
        outbid_b.insert("merc_actor".into(), FieldValue::Entity(merc_id));
        outbid_b.insert("payment".into(), FieldValue::Float(260.0));
        engine.submit_order(sov_b, "hire_mercs", outbid_b);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::MercenaryDefected
                    && e.primary_entity == merc_id
                    && e.secondary_entities == vec![sov_a, sov_b]
                    && e.payload["reason"] == "outbid"
                    && e.chronicle_tier == ChronicleTier::Historic
            }),
            "expected Historic MercenaryDefected event with reason=outbid"
        );
        let contract = &engine.world.merc_contracts[&merc_id];
        assert_eq!(contract.employer_actor_id, sov_b);
        assert!((contract.coin_per_season - 260.0).abs() < 1e-6);
    }

    #[test]
    fn living_city_civilian_sprawl_and_sovereign_zoning() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("city_test", 5511, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sprawl_rid = engine
            .world
            .districts
            .iter()
            .find(|(_, g)| g.charter == UrbanCharter::OrganicSprawl)
            .map(|(&rid, _)| rid)
            .expect("expected Legends to seed an OrganicSprawl district");
        let initial_cells = engine.world.districts[&sprawl_rid].cells.len();

        // Step 35 ticks so bottom-up civilian enterprise lays out new construction on the 16x16 grid
        engine.step_n(35);
        assert!(
            engine.world.districts[&sprawl_rid].cells.len() > initial_cells,
            "expected civilian enterprise to expand 16x16 DistrictGrid over 35 ticks"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::BuildingStarted
                    && e.primary_entity == sprawl_rid
                    && e.payload["builder"] == "civilian_enterprise"
            }),
            "expected civilian_enterprise BuildingStarted event on OrganicSprawl region"
        );

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active Sovereign actor");
        let owned_rid = engine.world.graph.actor_regions(actor_id)[0];

        // Switch urban charter to PlannedGrid
        let mut charter_params = BTreeMap::new();
        charter_params.insert("region".into(), FieldValue::Entity(owned_rid));
        charter_params.insert("charter".into(), FieldValue::Text("planned".into()));
        engine.submit_order(actor_id, "set_charter", charter_params);
        engine.step_n(1);
        assert_eq!(
            engine.world.districts[&owned_rid].charter,
            UrbanCharter::PlannedGrid,
            "expected set_charter to switch region to PlannedGrid"
        );

        // Zone a Granary and a Quarry via sovereign decree and step until completion
        if let Some(curr) = engine.world.currencies.get_mut(&actor_id) {
            curr.treasury_coin = curr.treasury_coin.max(200.0);
        }
        let granaries_before =
            engine.world.districts[&owned_rid].count_completed(DistrictTileKind::Granary);
        let quarries_before =
            engine.world.districts[&owned_rid].count_completed(DistrictTileKind::Quarry);

        let mut zone_granary = BTreeMap::new();
        zone_granary.insert("region".into(), FieldValue::Entity(owned_rid));
        zone_granary.insert("kind".into(), FieldValue::Text("granary".into()));
        engine.submit_order(actor_id, "zone_tile", zone_granary);

        let mut zone_quarry = BTreeMap::new();
        zone_quarry.insert("region".into(), FieldValue::Entity(owned_rid));
        zone_quarry.insert("kind".into(), FieldValue::Text("quarry".into()));
        engine.submit_order(actor_id, "zone_tile", zone_quarry);

        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::BuildingStarted
                    && e.primary_entity == owned_rid
                    && e.payload["kind"] == "granary"
                    && e.payload["builder"] == "sovereign_decree"
            }),
            "expected sovereign_decree BuildingStarted event for granary"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::BuildingStarted
                    && e.primary_entity == owned_rid
                    && e.payload["kind"] == "quarry"
                    && e.payload["builder"] == "sovereign_decree"
            }),
            "expected sovereign_decree BuildingStarted event for quarry"
        );

        engine.step_n(12);
        let granaries_after =
            engine.world.districts[&owned_rid].count_completed(DistrictTileKind::Granary);
        let quarries_after =
            engine.world.districts[&owned_rid].count_completed(DistrictTileKind::Quarry);
        assert!(
            granaries_after >= granaries_before + 1,
            "expected zoned Granary to complete ({granaries_before} -> {granaries_after})"
        );
        assert!(
            quarries_after >= quarries_before + 1,
            "expected zoned Quarry to complete ({quarries_before} -> {quarries_after})"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::BuildingCompleted
                    && e.primary_entity == owned_rid
                    && e.payload["kind"] == "granary"
            }),
            "expected BuildingCompleted event for granary"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::BuildingCompleted
                    && e.primary_entity == owned_rid
                    && e.payload["kind"] == "quarry"
            }),
            "expected BuildingCompleted event for quarry"
        );
    }

    #[test]
    fn mutating_sect_founded_with_mechanical_tenets() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("sect_test", 7722, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let rid = *engine.world.graph.regions.keys().next().unwrap();
        let sid = engine.world.graph.region_primary_site(rid).unwrap();

        // Advance to tick 34 so tick 35 hits the 35-tick CreedSchism window
        engine.step_n(34);
        if let Some(cohorts) = engine.world.pops.get_mut(&sid) {
            let state_creed = cohorts
                .iter()
                .find(|c| c.profession == Profession::Soldiers)
                .map(|c| c.creed.clone())
                .unwrap_or_else(|| "cistern_orthodox".to_string());
            for c in cohorts.iter_mut() {
                if c.creed != state_creed {
                    c.militancy = 0.90;
                    c.need_survival = 0.40;
                    c.size = c.size.max(80);
                } else {
                    c.size = c.size.max(120);
                }
            }
        }

        engine.step_n(1);

        assert!(
            !engine.world.sects.is_empty(),
            "expected world.sects to be populated after severe schism"
        );
        let sect = engine
            .world
            .sects
            .values()
            .find(|s| s.origin_region == rid)
            .expect("expected a procedural sect founded in primed region");
        assert!(
            !sect.tenets.is_empty() && sect.tenets.len() <= 2,
            "expected 1-2 mechanical tenets on founded sect, got {:?}",
            sect.tenets
        );
        let sect_id = sect.id.clone();
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::SectFounded
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["sect_id"] == sect_id
            }),
            "expected Historic SectFounded event for {sect_id}"
        );
        assert!(
            engine.world.pops[&sid].iter().any(|c| c.creed == sect_id),
            "expected schism cohort to convert its creed to {sect_id}"
        );
    }

    #[test]
    fn fsm_mini_ai_transitions_and_blinded_by_lie_and_codex_chip() {
        use policy_dsl::{
            ActionCall, Arg, BoolExpr, CompOp, CompiledFsm, FsmTransition, ScopeExpr, ValueLit,
        };

        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("fsm_test", 9944, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (actor_id, cap_rid, prov_rid) = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .find_map(|a| {
                let cap = engine.world.graph.actor_capital_region(a.id)?;
                let prov = engine
                    .world
                    .graph
                    .actor_regions(a.id)
                    .into_iter()
                    .find(|&r| r != cap)?;
                Some((a.id, cap, prov))
            })
            .expect("expected Sovereign with capital and at least one non-capital province");
        let cap_sid = engine.world.graph.region_primary_site(cap_rid).unwrap();
        let prov_sid = engine.world.graph.region_primary_site(prov_rid).unwrap();

        let fsm = CompiledFsm {
            name: "famine_watch".into(),
            source: "FSM famine_watch SCOPE own.regions INIT CALM ON CALM WHEN stocks.food < 100 => ALERT DO alert(HIGH, famine_watch)".into(),
            scope: ScopeExpr::OwnRegions,
            init_state: "CALM".into(),
            transitions: vec![FsmTransition {
                from_state: "CALM".into(),
                condition: BoolExpr::Compare {
                    metric: "stocks.food".into(),
                    op: CompOp::Lt,
                    value: ValueLit::Int(100),
                },
                actions: vec![ActionCall {
                    name: "alert".into(),
                    args: vec![
                        Arg {
                            name: None,
                            value: ValueLit::Ident("HIGH".into()),
                        },
                        Arg {
                            name: None,
                            value: ValueLit::Str("famine_watch".into()),
                        },
                    ],
                }],
                to_state: "ALERT".into(),
            }],
            entity_states: BTreeMap::new(),
            trigger_count: 0,
            last_fired_tick: 0,
            created_tick: 0,
        };
        engine.set_fsm(actor_id, fsm);

        // Verify automatic CodexChip inscription in Capital Archive
        let own_sites = engine.world.graph.actor_sites(actor_id);
        let cap_arc = engine
            .world
            .graph
            .archives
            .values()
            .find(|a| own_sites.contains(&a.site_id))
            .expect("expected actor to own a capital archive");
        let codex = cap_arc
            .entries
            .get("codex_fsm_famine_watch")
            .expect("expected set_fsm to auto-inscribe CodexChip in capital archive");
        assert_eq!(codex.kind, EntryKind::CodexChip);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CodexInscribed
                    && e.primary_entity == actor_id
                    && e.payload["entry_id"] == "codex_fsm_famine_watch"
            }),
            "expected CodexInscribed event when installing FSM"
        );

        // Drain true food below 100 in both capital and province, but falsify province ledger report
        engine
            .world
            .pending_stock_deltas
            .push((cap_sid, ResourceKind::Food, -1000));
        engine
            .world
            .pending_stock_deltas
            .push((prov_sid, ResourceKind::Food, -1000));

        let gov_id = engine
            .world
            .graph
            .office_assignment
            .get(&(prov_rid, OfficeKind::Governor))
            .copied()
            .unwrap_or(prov_rid);
        engine
            .world
            .ledgers
            .get_mut(&actor_id)
            .expect("expected actor ledger")
            .upsert_field(
                prov_rid,
                EntityKind::Region,
                "stocks.food",
                BeliefRecord {
                    value: FieldValue::Int(280),
                    observed_tick: 0,
                    received_tick: 0,
                    source: InfoSource::OfficialReport(gov_id),
                    audit_status: AuditStatus::Official,
                    deception_trace: Some(DeceptionTrace {
                        perpetrator: gov_id,
                        motive: DeceptionMotive::CoverEmbezzlement,
                        true_value_at_obs: FieldValue::Int(0),
                        reported_value: FieldValue::Int(280),
                        tick_committed: 0,
                        summary: "Governor falsified granary tally".into(),
                    }),
                },
            );

        engine.step_n(1);

        // Capital (direct truth) transitioned CALM => ALERT
        let installed = engine.world.actor_fsms[&actor_id]
            .iter()
            .find(|f| f.name == "famine_watch")
            .expect("expected famine_watch FSM");
        assert_eq!(
            installed.entity_states.get(&cap_rid).map(|s| s.as_str()),
            Some("ALERT"),
            "expected capital region to transition CALM => ALERT"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::FsmTransitioned
                    && e.primary_entity == actor_id
                    && e.payload["fsm"] == "famine_watch"
                    && e.payload["from"] == "CALM"
                    && e.payload["to"] == "ALERT"
            }),
            "expected FsmTransitioned event for CALM => ALERT"
        );

        // Province (falsified BeliefRecord with DeceptionTrace) stayed CALM and recorded blinded_by_lie
        assert_eq!(
            installed.entity_states.get(&prov_rid).map(|s| s.as_str()),
            Some("CALM"),
            "expected falsified province to remain stuck in CALM"
        );
        assert!(
            engine.world.policy_traces.iter().any(|t| {
                t.actor_id == actor_id
                    && t.is_fsm
                    && t.rule_name == "famine_watch"
                    && t.entity_id == prov_rid
                    && t.outcome == "blinded_by_lie"
                    && t.from_state.as_deref() == Some("CALM")
                    && t.to_state.as_deref() == Some("ALERT")
            }),
            "expected PolicyTraceEntry with outcome == blinded_by_lie for falsified province"
        );
    }

    #[test]
    fn cellular_biosphere_grows_crops_and_spreads_pathogen() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("bio_ca_test", 10101, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (strain_id, rid) = engine
            .world
            .pathogen_strains
            .values()
            .next()
            .map(|s| (s.id, s.origin_region))
            .expect("expected Legends to seed an endemic pathogen strain");

        {
            let bio = engine
                .world
                .biospheres
                .get_mut(&rid)
                .expect("expected BiosphereGrid for origin region");

            // Isolated GrainCrop cell outside farmer work band (8..=21)
            let crop = bio.get_mut(2, 18);
            crop.water = 150;
            crop.salt = 30;
            crop.organism = OrganismKind::GrainCrop;
            crop.biomass = 80;

            // SaltReed cell with high initial salt
            let reed = bio.get_mut(3, 22);
            reed.water = 150;
            reed.salt = 90;
            reed.organism = OrganismKind::SaltReed;
            reed.biomass = 100;

            // Seed canal cell (6, 20) and keep (4, 20) & (5, 20) clean to verify diffusion
            let src = bio.get_mut(6, 20);
            src.water = 230;
            src.pathogen_id = strain_id;
            src.pathogen_load = 55;
            for &cx in &[4u8, 5u8] {
                let c = bio.get_mut(cx, 20);
                c.water = 230;
                c.pathogen_id = 0;
                c.pathogen_load = 0;
            }
        }

        engine.step_n(20);

        let bio = &engine.world.biospheres[&rid];
        let crop_after = bio.get(2, 18);
        assert_eq!(crop_after.organism, OrganismKind::GrainCrop);
        assert!(
            crop_after.biomass > 80,
            "expected GrainCrop biomass to grow over 20 ticks, got {}",
            crop_after.biomass
        );

        let reed_after = bio.get(3, 22);
        assert_eq!(reed_after.organism, OrganismKind::SaltReed);
        assert!(
            reed_after.salt < 90,
            "expected SaltReed to actively lower local salt, got {}",
            reed_after.salt
        );

        let diffused = bio.get(5, 20);
        assert_eq!(
            diffused.pathogen_id, strain_id,
            "expected waterborne pathogen to diffuse into adjacent canal cell (5, 20)"
        );
        assert!(
            diffused.pathogen_load > 0,
            "expected positive pathogen_load in diffused canal cell (5, 20)"
        );

        assert!(
            engine
                .world
                .truth
                .get_measured(rid, "bio.pathogen_cells")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                > 0,
            "expected bio.pathogen_cells truth metric to be published"
        );
    }

    #[test]
    fn individual_humans_work_build_heal_and_catch_waterborne_disease() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("people_fsm_test", 20202, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let (strain_id, rid) = engine
            .world
            .pathogen_strains
            .values()
            .next()
            .map(|s| (s.id, s.origin_region))
            .expect("expected seeded pathogen strain");

        let region_indices: Vec<usize> = engine
            .world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && p.region_id == rid)
            .map(|(idx, _)| idx)
            .collect();
        assert!(region_indices.len() >= 4, "expected seeded citizens in region");

        let victim_idx = region_indices[0];
        let healer_idx = region_indices[1];
        let builder_idx = region_indices[2];
        let farmer_idx = region_indices[3];

        // Configure victim thirsty near infected canal cell (7, 20)
        {
            let v = &mut engine.world.people[victim_idx];
            v.role = HumanRole::Baker;
            v.x = 7;
            v.y = 18;
            v.home_x = 7;
            v.home_y = 16;
            v.work_x = 16;
            v.work_y = 16;
            v.thirst = 150;
            v.hunger = 20;
            v.energy = 200;
            v.health = 200;
            v.infection_stage = InfectionStage::Healthy;
            v.infection_strain = 0;
            v.immune_strains.clear();
        }
        {
            let bio = engine.world.biospheres.get_mut(&rid).unwrap();
            let canal = bio.get_mut(7, 20);
            canal.water = 230;
            canal.pathogen_id = strain_id;
            canal.pathogen_load = 60;

            let field = bio.get_mut(12, 18);
            field.water = 150;
            field.salt = 25;
            field.organism = OrganismKind::GrainCrop;
            field.biomass = 180;
        }

        // Configure Healer stationed near victim's home so treatment completes swiftly
        {
            let h = &mut engine.world.people[healer_idx];
            h.role = HumanRole::Healer;
            h.x = 7;
            h.y = 16;
            h.home_x = 7;
            h.home_y = 16;
            h.work_x = 7;
            h.work_y = 16;
            h.hunger = 10;
            h.thirst = 10;
            h.energy = 220;
            h.health = 240;
        }

        // Configure Builder next to an under-construction Workshop at district (4, 4) -> bio (8, 8)
        engine
            .world
            .districts
            .get_mut(&rid)
            .unwrap()
            .set_cell(DistrictCell::under_construction(
                4,
                4,
                DistrictTileKind::Workshop,
                BuilderOrigin::CivilianEnterprise,
                Some(Profession::Salvagers),
            ));
        {
            let bld = &mut engine.world.people[builder_idx];
            bld.role = HumanRole::Builder;
            bld.x = 8;
            bld.y = 8;
            bld.home_x = 8;
            bld.home_y = 14;
            bld.work_x = 8;
            bld.work_y = 8;
            bld.hunger = 10;
            bld.thirst = 10;
            bld.energy = 220;
            bld.health = 240;
            bld.carrying = None;
            bld.coin = 10;
        }

        // Configure Farmer right on ripe GrainCrop (12, 18)
        {
            let f = &mut engine.world.people[farmer_idx];
            f.role = HumanRole::Farmer;
            f.x = 12;
            f.y = 18;
            f.home_x = 12;
            f.home_y = 16;
            f.work_x = 12;
            f.work_y = 18;
            f.hunger = 10;
            f.thirst = 10;
            f.energy = 220;
            f.health = 240;
            f.carrying = None;
            f.coin = 20;
        }

        // Tick 1: victim drinks & catches waterborne pathogen, farmer harvests, builder advances Workshop
        engine.step_n(1);

        let victim_after_1 = &engine.world.people[victim_idx];
        assert_eq!(
            victim_after_1.fsm_state,
            HumanFsmState::FetchingWater,
            "expected thirsty citizen to fetch water at canal"
        );
        assert_eq!(
            victim_after_1.infection_strain, strain_id,
            "expected citizen drinking from infected canal to catch waterborne strain"
        );
        assert_eq!(victim_after_1.infection_stage, InfectionStage::Incubating);

        let farmer_after_1 = &engine.world.people[farmer_idx];
        assert_eq!(
            farmer_after_1.carrying,
            Some((CarryKind::Grain, 6)),
            "expected farmer to harvest ripe GrainCrop into carrying slot"
        );

        let builder_after_1 = &engine.world.people[builder_idx];
        assert_eq!(builder_after_1.fsm_state, HumanFsmState::BuildingTile);
        assert!(
            builder_after_1.coin >= 14,
            "expected builder to earn coin building tile"
        );

        // Step 12 more ticks: farmer hauls grain to granary, workshop completes, victim turns symptomatic & healer treats them
        engine.step_n(12);

        let farmer_after = &engine.world.people[farmer_idx];
        assert!(
            farmer_after.coin >= 25,
            "expected farmer to haul grain to granary and earn delivery coin (got {})",
            farmer_after.coin
        );

        let workshop = engine.world.districts[&rid]
            .get(4, 4)
            .expect("expected Workshop cell at (4,4)");
        assert!(
            workshop.is_complete(),
            "expected under-construction Workshop to complete with human builder work"
        );

        let victim_id = engine.world.people[victim_idx].id;
        let healer_id = engine.world.people[healer_idx].id;
        assert!(
            engine.world.people[victim_idx]
                .ties
                .iter()
                .any(|t| t.kind == TieKind::HealerSaved && t.other_id == healer_id),
            "expected treated patient to form TieKind::HealerSaved bond with Healer"
        );
        assert!(
            engine.world.people[healer_idx]
                .ties
                .iter()
                .any(|t| t.kind == TieKind::HealerSaved && t.other_id == victim_id),
            "expected Healer to form TieKind::HealerSaved bond with treated patient"
        );

        assert!(
            engine
                .world
                .truth
                .get_measured(rid, "people.count")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                > 0,
            "expected people.count truth metric to be published"
        );
    }

    #[test]
    fn steward_civic_orders_plant_reeds_and_commission_healers() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("steward_orders_test", 30303, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active Sovereign actor");
        let rid = engine.world.graph.actor_regions(actor_id)[0];
        if let Some(curr) = engine.world.currencies.get_mut(&actor_id) {
            curr.treasury_coin = curr.treasury_coin.max(500.0);
        }

        // 1. plant_reeds increases SaltReed cell count and emits Minor CitizenMilestone
        let reeds_before = engine.world.biospheres[&rid]
            .cells
            .iter()
            .filter(|c| c.organism == OrganismKind::SaltReed)
            .count();
        let mut p_reeds = BTreeMap::new();
        p_reeds.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "plant_reeds", p_reeds);
        engine.step_n(1);

        let reeds_after = engine.world.biospheres[&rid]
            .cells
            .iter()
            .filter(|c| c.organism == OrganismKind::SaltReed)
            .count();
        assert!(
            reeds_after > reeds_before,
            "expected plant_reeds to increase SaltReed cell count ({reeds_before} -> {reeds_after})"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Minor
                    && e.payload["summary"]
                        .as_str()
                        .map(|s| s.contains("Salt-Reeds"))
                        .unwrap_or(false)
            }),
            "expected Minor CitizenMilestone event for plant_reeds"
        );

        // 2. commission_healers promotes 3 healers, logs diary entry, halves canal pathogen load, and emits Notable HealerTreatedOutbreak
        let strain_id = engine
            .world
            .pathogen_strains
            .keys()
            .next()
            .copied()
            .unwrap_or(1);
        {
            let bio = engine.world.biospheres.get_mut(&rid).unwrap();
            for &cx in &[9u8, 11u8] {
                let nb = bio.get_mut(cx, 20);
                nb.pathogen_id = 0;
                nb.pathogen_load = 0;
            }
            let canal = bio.get_mut(10, 20);
            canal.water = 230;
            canal.pathogen_id = strain_id;
            canal.pathogen_load = 80;
        }
        let healers_before = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid && p.role == HumanRole::Healer)
            .count();

        let mut p_heal = BTreeMap::new();
        p_heal.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "commission_healers", p_heal);
        engine.step_n(1);

        let healers_after = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid && p.role == HumanRole::Healer)
            .count();
        assert!(
            healers_after >= healers_before + 3,
            "expected commission_healers to promote 3 healers ({healers_before} -> {healers_after})"
        );
        assert!(
            engine.world.people.iter().any(|p| {
                p.alive
                    && p.region_id == rid
                    && p.role == HumanRole::Healer
                    && p.journal
                        .iter()
                        .any(|j| j.contains("Commissioned as town healer"))
            }),
            "expected commissioned healers to record diary entry"
        );
        let load_after = engine.world.biospheres[&rid].get(10, 20).pathogen_load;
        assert!(
            load_after <= 45,
            "expected commission_healers to halve canal pathogen_load from 80 (got {load_after})"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::HealerTreatedOutbreak
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Notable
            }),
            "expected Notable HealerTreatedOutbreak event from commission_healers"
        );

        // 3. quarantine sets 20-tick quarantine, keeps Symptomatic citizens strictly SickAtHome with food delivered
        let sick_idx = engine
            .world
            .people
            .iter()
            .position(|p| p.alive && p.region_id == rid)
            .expect("expected alive citizen in region");
        {
            let p = &mut engine.world.people[sick_idx];
            p.infection_strain = strain_id;
            p.infection_stage = InfectionStage::Symptomatic;
            p.infection_timer = 10;
            p.health = 220;
            p.hunger = 170;
        }
        let mut p_quar = BTreeMap::new();
        p_quar.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "quarantine", p_quar);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["summary"]
                        .as_str()
                        .map(|s| s.contains("quarantine"))
                        .unwrap_or(false)
            }),
            "expected Notable CitizenMilestone event for quarantine"
        );
        assert_eq!(
            engine.world.people[sick_idx].fsm_state,
            HumanFsmState::SickAtHome,
            "expected active quarantine to keep high-health Symptomatic citizen strictly SickAtHome"
        );
        assert!(
            engine.world.people[sick_idx].hunger < 100,
            "expected quarantined sick citizen to receive food delivery"
        );

        // 4. sponsor_festival lifts citizen mood and emits Notable TownFestivalHeld
        for p in &mut engine.world.people {
            if p.alive && p.region_id == rid {
                p.mood = 20;
            }
        }
        let mood_before: i64 = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .map(|p| p.mood as i64)
            .sum();
        let mut p_fest = BTreeMap::new();
        p_fest.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "sponsor_festival", p_fest);
        engine.step_n(1);

        let mood_after: i64 = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .map(|p| p.mood as i64)
            .sum();
        assert!(
            mood_after > mood_before,
            "expected sponsor_festival to lift citizen mood ({mood_before} -> {mood_after})"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::TownFestivalHeld
                    && e.primary_entity == rid
                    && e.chronicle_tier == ChronicleTier::Notable
            }),
            "expected Notable TownFestivalHeld event from sponsor_festival"
        );
    }

    #[test]
    fn uncontracted_mercenary_does_not_starve_host_town() {
        let cfg = LegendsConfig::default();
        let (mut w, b) = LegendsGenerator::generate("merc_host_test", 40404, &cfg);
        LegendsGenerator::seed_legacy_free_powers(&mut w);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let merc_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Mercenary)
            .map(|a| a.id)
            .expect("expected active Mercenary actor");
        assert!(
            !engine.world.merc_contracts.contains_key(&merc_id),
            "expected mercenary to start uncontracted"
        );

        let (merc_army_id, host_rid) = engine
            .world
            .graph
            .armies
            .values()
            .find(|a| a.active && a.owner_actor_id == merc_id)
            .map(|a| (a.id, a.location.current_region()))
            .expect("expected active standing mercenary army");

        // Start with low food_supply so an unprotected mercenary would immediately strip-forage host_rid
        if let Some(army) = engine.world.graph.armies.get_mut(&merc_army_id) {
            army.food_supply = 10;
        }

        engine.step_n(60);

        let merc_foraged = engine.bus.history.iter().any(|e| {
            e.kind == EventKind::ArmyForaged
                && e.primary_entity == host_rid
                && e.secondary_entities.contains(&merc_army_id)
        });
        assert!(
            !merc_foraged,
            "expected uncontracted mercenary camp not to emit ArmyForaged against host town"
        );

        let host_food = engine
            .world
            .truth
            .get_measured(host_rid, "stocks.food")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        assert!(
            host_food > 0,
            "expected host region {host_rid} food not to be strip-foraged to zero (got {host_food})"
        );
        assert!(
            engine.world.graph.armies[&merc_army_id].food_supply >= 60,
            "expected uncontracted mercenary camp to self-sustain its own supply"
        );
    }

    #[test]
    fn settle_frontier_peaceful_incorporation_and_guards() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("settle_frontier_test", 50505, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let mut sovs = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id);
        let sov_a = sovs.next().expect("expected first sovereign");
        let sov_b = sovs.next().expect("expected second sovereign");

        let own_a = engine.world.graph.actor_regions(sov_a);
        let frontier_rid = own_a
            .iter()
            .flat_map(|&r| engine.world.graph.neighbor_regions(r))
            .find(|nb| {
                engine
                    .world
                    .graph
                    .region_controller
                    .get(nb)
                    .copied()
                    .flatten()
                    .is_none()
            })
            .unwrap_or_else(|| {
                let nb = engine.world.graph.neighbor_regions(own_a[0])[0];
                engine.world.graph.region_controller.insert(nb, None);
                nb
            });

        if let Some(curr) = engine.world.currencies.get_mut(&sov_a) {
            curr.treasury_coin = 250.0;
        }

        // 1. Hostile rival army stationed in frontier town must block peaceful chartering
        let rival_army_id = engine
            .world
            .graph
            .armies
            .values()
            .find(|a| a.active && a.owner_actor_id == sov_b)
            .map(|a| a.id)
            .expect("expected active rival army");
        let orig_loc = engine.world.graph.armies[&rival_army_id].location.clone();
        engine.world.graph.armies.get_mut(&rival_army_id).unwrap().location =
            EntityLocation::InRegion {
                region_id: frontier_rid,
            };

        let mut blocked_params = BTreeMap::new();
        blocked_params.insert("region".into(), FieldValue::Entity(frontier_rid));
        engine.submit_order(sov_a, "settle_frontier", blocked_params);
        engine.step_n(1);

        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&frontier_rid)
                .copied()
                .flatten(),
            None,
            "hostile army must block peaceful frontier settlement"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == sov_a
                    && e.payload["verb"] == "settle_frontier"
            }),
            "expected OrderRejected when hostile army occupies frontier town"
        );

        // 2. Once hostile army leaves, peaceful chartering succeeds, deducts 100 coin, and elevates a real citizen Governor
        engine.world.graph.armies.get_mut(&rival_army_id).unwrap().location = orig_loc;
        let treasury_before = engine.world.currencies[&sov_a].treasury_coin;

        let mut ok_params = BTreeMap::new();
        ok_params.insert("region".into(), FieldValue::Entity(frontier_rid));
        engine.submit_order(sov_a, "settle_frontier", ok_params);
        engine.step_n(1);

        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&frontier_rid)
                .copied()
                .flatten(),
            Some(sov_a),
            "expected frontier region {frontier_rid} to transfer peacefully to {sov_a}"
        );
        let treasury_after = engine.world.currencies[&sov_a].treasury_coin;
        assert!(
            treasury_after <= treasury_before - 50.0,
            "expected 100 coin charter cost deducted ({treasury_before:.1} -> {treasury_after:.1})"
        );
        let gov_id = engine
            .world
            .graph
            .office_assignment
            .get(&(frontier_rid, OfficeKind::Governor))
            .copied()
            .expect("expected elevated Governor in chartered frontier town");
        let gov = &engine.world.graph.characters[&gov_id];
        assert_eq!(gov.home_actor_id, sov_a);
        assert!(
            gov.person_id.is_some(),
            "expected frontier Governor to be linked to a real living citizen"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderExecuted
                    && e.primary_entity == sov_a
                    && e.payload["verb"] == "settle_frontier"
            }),
            "expected OrderExecuted for settle_frontier"
        );
    }

    #[test]
    fn sluice_tile_cap_rejects_fifth_sluice_and_repair_works() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("sluice_cap_test", 60606, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_regions(actor_id)[0];
        if let Some(curr) = engine.world.currencies.get_mut(&actor_id) {
            curr.treasury_coin = 800.0;
        }

        // Fill up to 4 Sluice tiles in the region
        let existing = engine
            .world
            .districts
            .get(&rid)
            .map(|g| {
                g.cells
                    .iter()
                    .filter(|c| c.kind == DistrictTileKind::Sluice)
                    .count()
            })
            .unwrap_or(0);
        for _ in existing..4 {
            let mut p = BTreeMap::new();
            p.insert("region".into(), FieldValue::Entity(rid));
            p.insert("kind".into(), FieldValue::Text("sluice".into()));
            engine.submit_order(actor_id, "zone_tile", p);
            engine.step_n(1);
        }
        let count_at_cap = engine.world.districts[&rid]
            .cells
            .iter()
            .filter(|c| c.kind == DistrictTileKind::Sluice)
            .count();
        assert_eq!(count_at_cap, 4, "expected exactly 4 sluice tiles at cap");

        // 5th sluice must be rejected with clear repair hint
        let mut extra = BTreeMap::new();
        extra.insert("region".into(), FieldValue::Entity(rid));
        extra.insert("kind".into(), FieldValue::Text("sluice".into()));
        engine.submit_order(actor_id, "zone_tile", extra);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_id
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("max sluice tiles (4)") && r.contains("! repair"))
                        .unwrap_or(false)
            }),
            "expected 5th sluice tile to be rejected with '! repair' hint"
        );

        // Direct `repair_infra` order must succeed cleanly
        let mut rep = BTreeMap::new();
        rep.insert("region".into(), FieldValue::Entity(rid));
        rep.insert("amount".into(), FieldValue::Int(2));
        engine.submit_order(actor_id, "repair_infra", rep);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderExecuted
                    && e.primary_entity == actor_id
                    && e.payload["verb"] == "repair_infra"
            }),
            "expected direct repair_infra order to execute cleanly"
        );
    }

    #[test]
    fn mood_equilibrium_regression_and_festival_cooldown() {
        let cfg = LegendsConfig {
            region_count: 6,
            actor_count: 2,
            prehistory_years: 100,
        };
        let (w, b) = LegendsGenerator::generate("mood_eq_test", 70707, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let rid = *engine.world.graph.regions.keys().next().unwrap();
        for p in &mut engine.world.people {
            if p.alive && p.region_id == rid {
                p.mood = 100;
            }
        }

        // Run 240 ticks and verify mood regresses naturally below 95 instead of pegging at +100
        engine.step_n(240);

        let alive: Vec<&Person> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .collect();
        assert!(!alive.is_empty());
        let avg_mood: f64 =
            alive.iter().map(|p| p.mood as f64).sum::<f64>() / (alive.len() as f64);
        assert!(
            avg_mood < 95.0,
            "expected natural mood regression away from +100 ceiling (got avg_mood={avg_mood:.2})"
        );
        assert!(
            avg_mood >= 20.0,
            "expected healthy baseline mood above 20 (got avg_mood={avg_mood:.2})"
        );

        // Verify per-region festival cooldown (>= 120 ticks between spontaneous TownFestivalHeld events)
        let mut last_by_region: BTreeMap<RegionId, u64> = BTreeMap::new();
        for ev in engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::TownFestivalHeld)
        {
            if let Some(prev) = last_by_region.insert(ev.primary_entity, ev.tick) {
                assert!(
                    ev.tick.saturating_sub(prev) >= 120,
                    "festival cooldown violated in {}: prev={} cur={}",
                    ev.primary_entity,
                    prev,
                    ev.tick
                );
            }
        }
    }

    #[test]
    fn ruin_tablets_include_spore_stabilizer_and_unknown_exp_gives_feedback() {
        for region_count in [4usize, 6usize] {
            let cfg = LegendsConfig {
                region_count,
                actor_count: 2,
                prehistory_years: 100,
            };
            let (w, _b) = LegendsGenerator::generate("ruin_clue_test", 80808, &cfg);
            let expected_clue = format!("obs:spore_stabilizer={}", w.physics.spore_stabilizer);
            let has_spore_tablet = w.graph.archives.values().any(|arc| {
                arc.entries.values().any(|entry| {
                    entry.kind == EntryKind::RuinFragment
                        && entry.body.contains(&expected_clue)
                        && entry.body.contains("sym:spore_amber_haze")
                })
            });
            assert!(
                has_spore_tablet,
                "expected at least one RuinFragment tablet hinting at spore_stabilizer in {region_count}-region world"
            );
        }

        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("exp_feedback_test", 90909, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected sovereign");
        let rid = engine.world.graph.actor_regions(actor_id)[0];

        let mut p = BTreeMap::new();
        p.insert("region".into(), FieldValue::Entity(rid));
        p.insert("action".into(), FieldValue::Text("mystery_tea".into()));
        engine.submit_order(actor_id, "experiment", p);
        engine.step_n(5);

        let log = &engine.world.ledgers[&actor_id].experiment_log;
        let line = log
            .last()
            .expect("expected resolved experiment entry in actor ledger");
        assert!(
            line.contains("soil salinity & white crust showed no shift"),
            "expected informative empirical feedback on unknown exp(), got: {line}"
        );
        assert!(
            !line.contains(&engine.world.physics.spore_stabilizer)
                && !line.contains(&engine.world.physics.alkali_remedy),
            "unknown exp() feedback must not leak exact hidden remedy tags: {line}"
        );
    }

    #[test]
    fn contiguous_worldmap_256x256_generates_multi_biome_seams_roads_and_herds() {
        let cfg = LegendsConfig::default();
        let (w, _b) = LegendsGenerator::generate("wm_gen_test", 4242, &cfg);
        let wm = &w.worldmap;

        assert!(wm.is_initialized(), "expected contiguous worldmap initialized");
        assert_eq!(wm.width, 256);
        assert_eq!(wm.height, 256);
        assert_eq!(wm.chunk_size, WORLD_CHUNK_SIZE);
        assert_eq!(wm.chunks_x, DEFAULT_WORLD_CHUNKS_X);
        assert_eq!(wm.chunks_y, DEFAULT_WORLD_CHUNKS_Y);
        assert_eq!(wm.chunks.len(), 256);

        let mut biome_counts = [0usize; 8];
        let mut road_or_bridge_tiles = 0usize;
        for ch in &wm.chunks {
            assert_eq!(ch.biome.len(), CHUNK_TILE_COUNT);
            assert_eq!(ch.owner_actor.len(), CHUNK_TILE_COUNT);
            for &b in &ch.biome {
                if (b as usize) < biome_counts.len() {
                    biome_counts[b as usize] += 1;
                }
            }
            for &st in &ch.structure {
                if matches!(
                    st,
                    STRUCT_PAVED_ROAD | STRUCT_DIRT_PATH | STRUCT_BRIDGE | STRUCT_CANAL
                ) {
                    road_or_bridge_tiles += 1;
                }
            }
        }

        let distinct_biomes = biome_counts.iter().filter(|&&c| c > 0).count();
        assert!(
            distinct_biomes >= 6,
            "expected multi-biome earth (>=6 biomes), got {distinct_biomes}: {biome_counts:?}"
        );
        assert!(
            biome_counts[BIOME_RIVER_WATER as usize] > 200,
            "expected meandering rivers"
        );
        assert!(
            biome_counts[BIOME_HIGHLAND_STONE as usize] > 400,
            "expected northern highlands"
        );
        assert!(
            biome_counts[BIOME_ARID_OIL_BASIN as usize] > 400,
            "expected SE arid oil basin"
        );
        assert!(
            biome_counts[BIOME_COASTAL_MARSH as usize] > 400,
            "expected southern coastal marsh"
        );

        assert!(
            (24..=36).contains(&wm.seams.len()),
            "expected 24..=36 resource seams, got {}",
            wm.seams.len()
        );
        assert!(wm
            .seams
            .iter()
            .all(|s| !s.name.is_empty() && s.tiles > 0 && s.nearest_region.is_some()));

        assert_eq!(wm.settlements.len(), w.graph.regions.len());
        for (i, s) in wm.settlements.iter().enumerate() {
            assert!((24..=232).contains(&s.x) && (24..=232).contains(&s.y));
            assert_ne!(wm.get_biome(s.x, s.y), BIOME_RIVER_WATER);
            assert_eq!(wm.get_structure(s.x, s.y), STRUCT_SETTLEMENT_HALL);
            for other in &wm.settlements[i + 1..] {
                let dx = s.x as i32 - other.x as i32;
                let dy = s.y as i32 - other.y as i32;
                assert!(
                    dx * dx + dy * dy >= 32 * 32,
                    "settlements {} and {} too close",
                    s.name,
                    other.name
                );
            }
        }

        // v2.1 / v2.4: Only intra-faction home-corner corridors are pre-built at Tick 0 (no inter-faction roads!)
        let has_multi_town_factions = w
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .any(|a| w.graph.actor_regions(a.id).len() >= 2);
        if has_multi_town_factions {
            assert!(
                wm.corridors.len() >= 4 && wm.corridors.len() < w.graph.routes.len(),
                "expected >=4 intra-faction corridors and strictly fewer than total routes ({} vs {})",
                wm.corridors.len(),
                w.graph.routes.len()
            );
            assert!(road_or_bridge_tiles > 200, "expected stamped road corridors");
        } else {
            assert!(
                wm.corridors.is_empty(),
                "expected 0 pre-built inter-faction corridors in single-capital world, got {}",
                wm.corridors.len()
            );
            assert!(
                road_or_bridge_tiles >= 40,
                "expected local settlement roads stamped ({road_or_bridge_tiles})"
            );
        }
        assert!(wm.corridors.iter().all(|c| {
            let oa = w.graph.region_controller.get(&c.from_region).copied().flatten();
            let ob = w.graph.region_controller.get(&c.to_region).copied().flatten();
            !c.tiles.is_empty() && c.length > 0 && oa.is_some() && oa == ob
        }));
        assert_eq!(w.built_corridors.len(), wm.corridors.len() * 2);

        assert!(
            (24..=32).contains(&wm.herds.len()),
            "expected 24..=32 livestock herds, got {}",
            wm.herds.len()
        );
        assert!(wm.herds.iter().any(|h| h.species == HERD_DRAFT_OXEN));
        assert!(wm.herds.iter().any(|h| h.species == HERD_WOOL_GOATS));
        assert!(wm.herds.iter().any(|h| h.species == HERD_MARSH_WATERFOWL));
    }

    #[test]
    fn contiguous_worldmap_tick_updates_herds_ecology_and_stays_deterministic() {
        let cfg = LegendsConfig::default();
        let (w1, b1) = LegendsGenerator::generate("wm_tick_test", 7331, &cfg);
        let init_herds: Vec<(u32, f32, f32)> = w1
            .worldmap
            .herds
            .iter()
            .map(|h| (h.id, h.x, h.y))
            .collect();
        let init_structs: usize = w1
            .worldmap
            .chunks
            .iter()
            .map(|c| c.structure.iter().filter(|&&s| s != STRUCT_NONE).count())
            .sum();

        let mut e1 = SimEngine::new(w1, b1, default_v1_modules());
        e1.step_n(64);

        let (w2, b2) = LegendsGenerator::generate("wm_tick_test", 7331, &cfg);
        let mut e2 = SimEngine::new(w2, b2, default_v1_modules());
        e2.step_n(64);

        assert_eq!(e1.state_hash(), e2.state_hash());
        assert_eq!(e1.world.worldmap, e2.world.worldmap);

        let moved_herds = e1
            .world
            .worldmap
            .herds
            .iter()
            .zip(init_herds.iter())
            .filter(|(now, prev)| {
                now.id == prev.0 && ((now.x - prev.1).abs() > 0.01 || (now.y - prev.2).abs() > 0.01)
            })
            .count();
        assert!(moved_herds >= 5, "expected roaming livestock herds to move, moved={moved_herds}");

        let after_structs: usize = e1
            .world
            .worldmap
            .chunks
            .iter()
            .map(|c| c.structure.iter().filter(|&&s| s != STRUCT_NONE).count())
            .sum();
        assert!(
            after_structs > init_structs,
            "expected organic settlement sprawl after 64 ticks ({init_structs} -> {after_structs})"
        );
        assert!(
            e1.world.worldmap.chunks.iter().any(|c| c.dirty),
            "expected strided ecology/sprawl to mark updated chunks dirty"
        );

        // Verify controller sync repaints territory when a region changes owner
        let target_rid = e1.world.worldmap.settlements[0].region_id;
        let new_actor = *e1.world.graph.actors.keys().last().unwrap();
        e1.world
            .graph
            .region_controller
            .insert(target_rid, Some(new_actor));
        e1.step_n(1);
        let anchor = e1
            .world
            .worldmap
            .settlement_anchor(target_rid)
            .expect("expected anchor");
        assert_eq!(anchor.controller_actor, Some(new_actor));
        assert_eq!(
            e1.world.worldmap.get_owner_actor(anchor.x, anchor.y),
            new_actor.0 as u16
        );
    }

    #[test]
    fn contiguous_worldmap_overview_and_person_world_pos() {
        let cfg = LegendsConfig::default();
        let (w, _b) = LegendsGenerator::generate("wm_overview_test", 9191, &cfg);
        let wm = &w.worldmap;

        let ov = wm.overview_downsampled(4);
        assert_eq!(ov.width, 256);
        assert_eq!(ov.height, 256);
        assert_eq!(ov.grid_w, 64);
        assert_eq!(ov.grid_h, 64);
        assert_eq!(ov.step, 4);
        assert_eq!(ov.biome.len(), 64 * 64);
        assert_eq!(ov.elevation.len(), 64 * 64);
        assert_eq!(ov.water.len(), 64 * 64);
        assert_eq!(ov.structure.len(), 64 * 64);
        assert_eq!(ov.deposit_kind.len(), 64 * 64);
        assert_eq!(ov.owner_actor.len(), 64 * 64);

        assert!(
            ov.biome.iter().any(|&b| b == BIOME_RIVER_WATER),
            "expected overview to preserve rivers"
        );
        assert!(
            ov.structure.iter().any(|&s| s == STRUCT_SETTLEMENT_HALL),
            "expected overview to prioritize settlement halls"
        );
        assert!(
            ov.deposit_kind.iter().any(|&d| d != DEPOSIT_NONE),
            "expected overview to surface resource seams"
        );
        assert!(
            ov.owner_actor.iter().any(|&a| a != 0),
            "expected overview to include actor territory"
        );

        let anchor = &wm.settlements[0];
        let p_center = wm.person_world_pos(anchor.region_id, 16, 16);
        assert_eq!(p_center, (anchor.x as f32, anchor.y as f32));
        let p_nw = wm.person_world_pos(anchor.region_id, 0, 0);
        assert_eq!(
            p_nw,
            (anchor.x.saturating_sub(8) as f32, anchor.y.saturating_sub(8) as f32)
        );
        let p_se = wm.person_world_pos(anchor.region_id, 31, 31);
        assert!(p_se.0 >= p_center.0 && p_se.0 <= 255.0);
        assert!(p_se.1 >= p_center.1 && p_se.1 <= 255.0);
    }

    #[test]
    fn workplaces_and_open_ended_skills_seed_and_produce_chains() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("wp_chains_test", 11223, &cfg);

        // 1. SkillRegistry seeded with all 14 base crafts
        assert!(
            w.skill_registry.skills.len() >= 14,
            "expected >= 14 base craft skills, got {}",
            w.skill_registry.skills.len()
        );
        for code in [
            "grain_farming",
            "baking_milling",
            "ore_mining",
            "metal_smelting",
            "herbal_apothecary",
            "scribe_archiving",
        ] {
            let def = w
                .skill_registry
                .find_by_code(code)
                .unwrap_or_else(|| panic!("missing base craft skill '{code}'"));
            assert_eq!(def.origin, SkillOrigin::BaseCraft);
        }

        // 2. New structure codes stamped on worldmap and workplaces populated with rosters
        let mut saw_bakery = false;
        let mut saw_apothecary = false;
        let mut saw_foundry = false;
        let mut saw_scribe_hall = false;
        for ch in &w.worldmap.chunks {
            for &st in &ch.structure {
                match st {
                    STRUCT_BAKERY => saw_bakery = true,
                    STRUCT_APOTHECARY => saw_apothecary = true,
                    STRUCT_FOUNDRY => saw_foundry = true,
                    STRUCT_SCRIBE_HALL => saw_scribe_hall = true,
                    _ => {}
                }
            }
        }
        assert!(saw_bakery, "expected STRUCT_BAKERY stamped on worldmap");
        assert!(saw_apothecary, "expected STRUCT_APOTHECARY stamped on worldmap");
        assert!(saw_foundry, "expected STRUCT_FOUNDRY stamped on worldmap");
        assert!(saw_scribe_hall, "expected STRUCT_SCRIBE_HALL stamped on worldmap");
        assert!(
            !w.workplaces.is_empty(),
            "expected world.workplaces populated at worldgen"
        );
        assert!(
            w.workplaces.iter().any(|wp| !wp.worker_ids.is_empty()),
            "expected workplaces to hold real citizen worker rosters"
        );
        assert!(
            w.people
                .iter()
                .filter(|p| p.alive)
                .all(|p| !p.skills.is_empty() && !p.emergent_title.is_empty() && p.home_wx > 0),
            "expected every living citizen initialized with skills, emergent_title, and home coords"
        );

        // 3. Verify FarmPlot -> Bakery and MineShaft -> Foundry local supply chains
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        let target_rid = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&rid| {
                let has = |k: WorkplaceKind| {
                    engine
                        .world
                        .workplaces
                        .iter()
                        .any(|wp| wp.region_id == rid && wp.kind == k)
                };
                let has_iron_mine = engine.world.workplaces.iter().any(|wp| {
                    wp.region_id == rid
                        && wp.kind == WorkplaceKind::MineShaft
                        && wp.output_item == "iron_ore"
                });
                has(WorkplaceKind::FarmPlot)
                    && has(WorkplaceKind::Bakery)
                    && has_iron_mine
                    && has(WorkplaceKind::Foundry)
            })
            .expect("expected a settlement containing FarmPlot, Bakery, iron MineShaft, and Foundry");

        // Ensure target_rid has coal fuel for smelting (v2.2 strict fuel conservation) and drain processor inputs to 0
        // so Bakery MUST pull grain from FarmPlot and Foundry MUST pull iron_ore from MineShaft.
        {
            let inv = engine.world.region_inventories.entry(target_rid).or_default();
            inv.stocks.remove(&CommodityKind::Grain);
            inv.stocks.remove(&CommodityKind::IronOre);
            if inv.get(CommodityKind::Coal) < 12 {
                inv.add(CommodityKind::Coal, 12);
            }
        }
        let mut region_people: Vec<usize> = engine
            .world
            .people
            .iter()
            .enumerate()
            .filter(|(_, p)| p.alive && p.region_id == target_rid)
            .map(|(i, _)| i)
            .collect();
        for (kind, expected_out) in [
            (WorkplaceKind::FarmPlot, "grain"),
            (WorkplaceKind::Bakery, "bread"),
            (WorkplaceKind::MineShaft, "iron_ore"),
            (WorkplaceKind::Foundry, "iron_ingot"),
        ] {
            let wp_idx = engine
                .world
                .workplaces
                .iter()
                .position(|wp| {
                    wp.region_id == target_rid
                        && wp.kind == kind
                        && wp.output_item == expected_out
                })
                .unwrap();
            if matches!(kind, WorkplaceKind::Bakery | WorkplaceKind::Foundry) {
                engine.world.workplaces[wp_idx].input_stock = 0;
            }
            if engine.world.workplaces[wp_idx].worker_ids.is_empty() {
                if let Some(pi) = region_people.pop() {
                    let pid = engine.world.people[pi].id;
                    if let Some(old_wid) = engine.world.people[pi].workplace_id {
                        if let Some(old_wp) = engine
                            .world
                            .workplaces
                            .iter_mut()
                            .find(|w| w.id == old_wid)
                        {
                            old_wp.worker_ids.retain(|&id| id != pid);
                        }
                    }
                    let wp_id = engine.world.workplaces[wp_idx].id;
                    engine.world.workplaces[wp_idx].worker_ids.push(pid);
                    engine.world.people[pi].workplace_id = Some(wp_id);
                }
            }
        }

        engine.step_n(24);

        for (kind, expected_out) in [
            (WorkplaceKind::FarmPlot, "grain"),
            (WorkplaceKind::Bakery, "bread"),
            (WorkplaceKind::MineShaft, "iron_ore"),
            (WorkplaceKind::Foundry, "iron_ingot"),
        ] {
            let wp = engine
                .world
                .workplaces
                .iter()
                .find(|wp| {
                    wp.region_id == target_rid
                        && wp.kind == kind
                        && wp.output_item == expected_out
                })
                .unwrap();
            assert_eq!(wp.output_item, expected_out);
            assert!(
                wp.total_produced > 0,
                "expected {:?} in {} to produce {} via local chain (total_produced={})",
                kind,
                target_rid,
                expected_out,
                wp.total_produced
            );
            assert!(
                !wp.recent_log.is_empty(),
                "expected {:?} to record production shift log",
                kind
            );
        }
    }

    #[test]
    fn emergent_role_specialization_shifts_workers_to_high_wage_need() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("wp_wage_shift_test", 22334, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let apoth_idx = engine
            .world
            .workplaces
            .iter()
            .position(|wp| wp.kind == WorkplaceKind::Apothecary)
            .expect("expected an Apothecary workplace");
        let rid = engine.world.workplaces[apoth_idx].region_id;
        let apoth_id = engine.world.workplaces[apoth_idx].id;
        let apoth_skill_id = engine.world.workplaces[apoth_idx].primary_skill_id;

        // Open generous capacity at Apothecary with a strong wage spike; soften competing town wages
        for wp in &mut engine.world.workplaces {
            if wp.region_id != rid {
                continue;
            }
            if wp.id == apoth_id {
                wp.max_workers = 10;
                wp.wage_offer = 45;
                wp.output_stock = 0;
            } else {
                wp.wage_offer = 8;
                wp.output_stock = 70;
            }
        }

        let before_workers = engine.world.workplaces[apoth_idx].worker_ids.clone();

        // Step 36 ticks: tick 24 triggers dynamic wage migration, tick 36 runs a production + skill-gain shift
        engine.step_n(36);

        let after_workers = &engine.world.workplaces[apoth_idx].worker_ids;
        assert!(
            after_workers.len() > before_workers.len(),
            "expected high-wage Apothecary to attract workers organically ({} -> {})",
            before_workers.len(),
            after_workers.len()
        );

        let migrated_pid = after_workers
            .iter()
            .copied()
            .find(|wid| !before_workers.contains(wid))
            .expect("expected at least one newly migrated worker");
        let worker = engine
            .world
            .people
            .iter()
            .find(|p| p.id == migrated_pid)
            .expect("expected migrated citizen in world.people");
        assert_eq!(worker.workplace_id, Some(apoth_id));
        assert!(
            worker.skill_level(apoth_skill_id) >= 2,
            "expected migrated worker to practice and grow apothecary skill (got {})",
            worker.skill_level(apoth_skill_id)
        );
        assert!(
            worker.emergent_title.contains("Apothecary"),
            "expected emergent_title to update to Apothecary craft (got '{}')",
            worker.emergent_title
        );
    }

    #[test]
    fn citizen_commutes_move_smoothly_and_carry_workplace_output() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("wp_commute_test", 33445, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        // Pick an alive citizen whose workplace and home are distinct tiles
        let (pid, wp_name, wp_output) = engine
            .world
            .people
            .iter()
            .find_map(|p| {
                if !p.alive {
                    return None;
                }
                let wid = p.workplace_id?;
                let wp = engine.world.workplaces.iter().find(|w| w.id == wid)?;
                if wp.x != p.home_wx || wp.y != p.home_wy {
                    Some((p.id, wp.name.clone(), wp.output_item.clone()))
                } else {
                    None
                }
            })
            .expect("expected an alive citizen commuting between distinct home and workplace tiles");

        let start_pos = engine
            .world
            .people
            .iter()
            .find(|p| p.id == pid)
            .map(|p| (p.world_x, p.world_y))
            .unwrap();

        let mut prev = start_pos;
        let mut moved = false;
        let mut max_step: f32 = 0.0;
        let mut saw_work = false;
        let mut saw_haul_with_cargo = false;
        let mut saw_rest = false;

        for _ in 0..12 {
            engine.step_n(1);
            let p = engine
                .world
                .people
                .iter()
                .find(|p| p.id == pid)
                .expect("expected citizen");
            let cur = (p.world_x, p.world_y);
            let step = ((cur.0 - prev.0).powi(2) + (cur.1 - prev.1).powi(2)).sqrt();
            if step > 0.01 {
                moved = true;
            }
            if step > max_step {
                max_step = step;
            }
            if p.activity_label.contains(&wp_name) {
                saw_work = true;
            }
            if p.activity_label == format!("Hauling {wp_output} to market")
                && p.carrying.is_some()
            {
                saw_haul_with_cargo = true;
            }
            if p.activity_label == "Resting at household" {
                saw_rest = true;
            }
            prev = cur;
        }

        assert!(moved, "expected citizen (world_x, world_y) to commute across map");
        assert!(
            max_step <= 0.80,
            "expected smooth per-tick commute step <= 0.7 tiles (plus quantization), got {max_step:.3}"
        );
        assert!(saw_work, "expected work shift activity_label referencing workplace '{wp_name}'");
        assert!(
            saw_haul_with_cargo,
            "expected market haul phase carrying workplace output '{wp_output}'"
        );
        assert!(saw_rest, "expected household rest phase");
    }

    #[test]
    fn found_guild_order_mints_custom_skill_doctrine_in_registry() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("wp_guild_test", 44556, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_regions(actor_id)[0];
        let skills_before = engine.world.skill_registry.skills.len();

        let mut params = BTreeMap::new();
        params.insert("code".into(), FieldValue::Text("alkali_glassblowing".into()));
        params.insert("name".into(), FieldValue::Text("Alkali Glassblowing".into()));
        params.insert("title_noun".into(), FieldValue::Text("Glassblower".into()));
        params.insert("aptitude".into(), FieldValue::Text("dexterity".into()));
        params.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "found_guild", params);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderExecuted
                    && e.primary_entity == actor_id
                    && e.payload["verb"] == "found_guild"
            }),
            "expected OrderExecuted for found_guild"
        );
        assert_eq!(
            engine.world.skill_registry.skills.len(),
            skills_before + 1,
            "expected found_guild to mint a brand-new skill in SkillRegistry"
        );

        let guild_skill = engine
            .world
            .skill_registry
            .find_by_code("alkali_glassblowing")
            .expect("expected 'alkali_glassblowing' in SkillRegistry")
            .clone();
        assert_eq!(
            guild_skill.origin,
            SkillOrigin::GuildDoctrine {
                actor_id,
                code: "alkali_glassblowing".into(),
            }
        );
        assert_eq!(guild_skill.primary_aptitude, APT_DEXTERITY);
        assert!(
            guild_skill.practitioners >= 1,
            "expected local apprentices counted as practitioners (got {})",
            guild_skill.practitioners
        );

        let guild_wp = engine
            .world
            .workplaces
            .iter()
            .find(|wp| wp.region_id == rid && wp.primary_skill_id == guild_skill.id)
            .expect("expected guild workplace specialized for the minted skill");
        assert!(!guild_wp.worker_ids.is_empty());

        let first_apprentice_id = guild_wp.worker_ids[0];
        let level_before = engine
            .world
            .people
            .iter()
            .find(|p| p.id == first_apprentice_id)
            .map(|p| {
                assert!(
                    p.emergent_title.contains("Glassblower"),
                    "expected apprentice title to include 'Glassblower', got '{}'",
                    p.emergent_title
                );
                p.skill_level(guild_skill.id)
            })
            .unwrap();
        assert!(level_before >= 18);

        // Step 12 more ticks and verify ongoing learning-by-doing in the custom guild skill
        engine.step_n(12);
        let level_after = engine
            .world
            .people
            .iter()
            .find(|p| p.id == first_apprentice_id)
            .map(|p| p.skill_level(guild_skill.id))
            .unwrap();
        assert!(
            level_after > level_before,
            "expected apprentice to keep leveling custom guild skill ({level_before} -> {level_after})"
        );
    }

    #[test]
    fn physics_evaluator_rejects_impossible_materials_and_proves_hydro_without_coal() {
        // 1. Empty blueprint rejected
        let empty = evaluate_blueprint(&[]);
        assert!(!empty.viable);
        assert!(empty.failure_reason.is_some());

        // 2. Coal inside a Wood HeatVessel melts/burns and must fail cleanly
        let wood_boiler = evaluate_blueprint(&[Coupler::HeatVessel {
            fuel: MaterialKind::Coal,
            vessel_mat: MaterialKind::Wood,
        }]);
        assert!(!wood_boiler.viable, "Coal in Wood vessel must be rejected");
        assert!(
            wood_boiler
                .failure_reason
                .as_deref()
                .unwrap_or("")
                .contains("melt_temp"),
            "expected melt_temp failure reason, got {:?}",
            wood_boiler.failure_reason
        );

        // 3. Wood steam chamber lacks pressure_seal (< 550)
        let wood_steam = evaluate_blueprint(&[
            Coupler::HeatVessel {
                fuel: MaterialKind::Coal,
                vessel_mat: MaterialKind::Iron,
            },
            Coupler::PressureToTorque {
                fluid: "steam".into(),
                chamber_mat: MaterialKind::Wood,
            },
        ]);
        assert!(!wood_steam.viable, "Wood steam chamber must fail pressure_seal check");
        assert!(
            wood_steam
                .failure_reason
                .as_deref()
                .unwrap_or("")
                .contains("pressure_seal"),
            "expected pressure_seal failure reason, got {:?}",
            wood_steam.failure_reason
        );

        // 4. Non-conductive Wood dynamo coil fails conductivity check (< 200)
        let wood_coil = evaluate_blueprint(&[
            Coupler::PressureToTorque {
                fluid: "water".into(),
                chamber_mat: MaterialKind::Wood,
            },
            Coupler::TorqueToCurrent {
                coil_mat: MaterialKind::Wood,
                core_mat: MaterialKind::Iron,
            },
        ]);
        assert!(!wood_coil.viable, "Wood coil must fail conductivity check");
        assert!(
            wood_coil
                .failure_reason
                .as_deref()
                .unwrap_or("")
                .contains("conductivity"),
            "expected conductivity failure reason, got {:?}",
            wood_coil.failure_reason
        );

        // 5. Hydro-Electric Dynamo produces electrical grid power with ZERO coal!
        let hydro_couplers = vec![
            parse_coupler_spec("pressure_to_torque:water:wood").expect("water rotor spec"),
            parse_coupler_spec("torque_to_current:copper:iron").expect("copper dynamo spec"),
        ];
        let hydro = evaluate_blueprint(&hydro_couplers);
        assert!(hydro.viable, "Hydro-Electric Dynamo must be viable: {:?}", hydro.failure_reason);
        assert_eq!(hydro.domain, TechDomain::ElectricalGrid);
        assert!(hydro.power_watts >= 1100, "expected >= 1100W hydro torque, got {}", hydro.power_watts);
        assert!(hydro.grid_watts >= 900, "expected >= 900W grid output, got {}", hydro.grid_watts);
        assert!(
            !hydro.required_materials.contains(&MaterialKind::Coal),
            "Hydro-Electric Dynamo must not require Coal"
        );
        assert_eq!(hydro.skill_name, "Dynamo-Winding");
        assert_eq!(hydro.skill_title_noun, "Electro-Wright");
    }

    fn grant_test_tech_prereqs(
        world: &mut WorldState,
        rid: RegionId,
        deposits: &[u8],
        skills: &[(&str, u8)],
    ) {
        let (ax, ay) = world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap_or((128, 128));
        {
            let inv = world.region_inventories.entry(rid).or_default();
            if inv.get(CommodityKind::Timber) < 20 {
                inv.add(CommodityKind::Timber, 20);
            }
            if inv.get(CommodityKind::Stone) < 12 {
                inv.add(CommodityKind::Stone, 12);
            }
        }
        for &dk in deposits {
            let next_id = world.worldmap.seams.iter().map(|s| s.id).max().unwrap_or(0) + 1;
            world.worldmap.seams.push(ResourceSeam {
                id: next_id,
                name: format!("Test Seam #{next_id}"),
                kind: dk,
                x: ax,
                y: ay,
                tiles: 8,
                richness_total: 1200,
                nearest_region: Some(rid),
                claimed_by_actor: None,
                claimed_region: None,
                deep_prospects: 0,
            });
            if let Some(c) = CommodityKind::from_deposit_kind(dk) {
                let inv = world.region_inventories.entry(rid).or_default();
                inv.add(c, 24);
                match dk {
                    DEPOSIT_IRON_ORE => inv.add(CommodityKind::IronIngot, 12),
                    DEPOSIT_COPPER_ORE => inv.add(CommodityKind::CopperWire, 12),
                    DEPOSIT_CRUDE_OIL_SEEP => inv.add(CommodityKind::RefinedFuel, 8),
                    _ => {}
                }
            }
        }
        for &(code, lvl) in skills {
            let sid = world.skill_registry.register_or_get(
                code,
                code,
                "Artisan",
                APT_WIT,
                SkillOrigin::BaseCraft,
                0,
            );
            if let Some(p) = world.people.iter_mut().find(|p| p.alive && p.region_id == rid) {
                if p.skill_level(sid) < lvl {
                    p.set_skill_level(sid, lvl);
                }
            }
        }
    }

    #[test]
    fn bottom_up_tinkering_invents_tech_mints_skills_and_codex_chips() {
        let cfg = LegendsConfig::default();
        let (w1, b1) = LegendsGenerator::generate("tech_tinker_test", 55667, &cfg);
        let mut e1 = SimEngine::new(w1, b1, default_v1_modules());
        e1.step_n(270);

        // Deterministic parity check
        let (w2, b2) = LegendsGenerator::generate("tech_tinker_test", 55667, &cfg);
        let mut e2 = SimEngine::new(w2, b2, default_v1_modules());
        e2.step_n(270);
        assert_eq!(
            e1.state_hash(),
            e2.state_hash(),
            "TechV2Module bottom-up tinkering must remain bit-for-bit deterministic"
        );

        assert!(
            e1.world.tech_blueprints.len() >= 2,
            "expected >= 2 organic inventions across 270 ticks, got {}",
            e1.world.tech_blueprints.len()
        );

        let bp = &e1.world.tech_blueprints[0];
        let skill = e1
            .world
            .skill_registry
            .get(bp.minted_skill_id)
            .expect("expected minted SkillDef in SkillRegistry");
        assert_eq!(
            skill.origin,
            SkillOrigin::TechBlueprint { blueprint_id: bp.id }
        );
        assert!(
            e1.world
                .people
                .iter()
                .any(|p| p.alive && p.skill_level(bp.minted_skill_id) >= 12),
            "expected local artisans trained in minted tech skill '{}'",
            bp.minted_skill_name
        );

        // Verify stealable Blueprint Codex-Chip was inscribed in archives
        assert!(
            bp.codex_archive_id.is_some(),
            "expected blueprint codex_archive_id to be populated"
        );
        let expected_entry_id = format!("codex_tech_{}", bp.code);
        let codex = e1
            .world
            .graph
            .archives
            .values()
            .find_map(|a| a.entries.get(&expected_entry_id))
            .expect("expected CodexChip entry inscribed in world.graph.archives");
        assert_eq!(codex.kind, EntryKind::CodexChip);
        assert!(codex.body.contains(&bp.name));

        // Verify Historic CitizenMilestone event emitted & truth published
        assert!(
            e1.bus.history.iter().any(|ev| {
                ev.kind == EventKind::CitizenMilestone
                    && ev.chronicle_tier == ChronicleTier::Historic
                    && ev.payload["blueprint_id"].as_u64() == Some(bp.id as u64)
            }),
            "expected Historic CitizenMilestone event for organic invention"
        );
        let truth_tech = e1
            .world
            .truth
            .get_measured(bp.origin_region_id, "tech.count")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        assert!(truth_tech >= 1, "expected tech.count >= 1 on origin region");
    }

    #[test]
    fn steward_prototype_and_adopt_blueprint_build_power_grid_with_i2r_loss() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("tech_grid_test", 66778, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let regions: Vec<RegionId> = engine.world.graph.regions.keys().copied().collect();
        assert!(regions.len() >= 3, "expected at least 3 regions");
        let r0 = regions[0];
        let r1 = regions[1];
        let r2 = regions[2];

        // 1. Physically impossible prototype order must be rejected
        let mut bad_params = BTreeMap::new();
        bad_params.insert("region".into(), FieldValue::Entity(r0));
        bad_params.insert(
            "couplers".into(),
            FieldValue::List(vec![
                "heat_vessel:coal:wood".into(),
                "pressure_to_torque:steam:wood".into(),
            ]),
        );
        engine.submit_order(actor_id, "prototype", bad_params);
        engine.step_n(1);

        assert!(
            engine.world.tech_blueprints.is_empty(),
            "impossible prototype must not register a blueprint"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_id
                    && e.payload["verb"] == "prototype"
            }),
            "expected OrderRejected for impossible prototype"
        );

        // 2. Prototype Copper Hydro-Dynamo in r0 (seed copper/iron & mastery prerequisites)
        grant_test_tech_prereqs(
            &mut engine.world,
            r0,
            &[DEPOSIT_COPPER_ORE, DEPOSIT_IRON_ORE],
            &[("metal_smelting", 60)],
        );
        let mut copper_params = BTreeMap::new();
        copper_params.insert("region".into(), FieldValue::Entity(r0));
        copper_params.insert("preset".into(), FieldValue::Text("hydro_dynamo".into()));
        engine.submit_order(actor_id, "prototype", copper_params);
        engine.step_n(1);

        assert_eq!(engine.world.tech_blueprints.len(), 1);
        let copper_bp_id = engine.world.tech_blueprints[0].id;
        assert!(engine.world.tech_blueprints[0].grid_watts > 0);
        let grid_r0 = engine
            .world
            .power_grids
            .get(&r0)
            .expect("expected PowerGridState in r0")
            .clone();
        assert_eq!(grid_r0.conductor_mat, MaterialKind::Copper);
        assert!(grid_r0.generated_watts > 0);
        assert!(grid_r0.line_loss_watts > 0);
        assert!(grid_r0.powered_workplaces > 0);
        assert!(!grid_r0.links.is_empty());
        assert!(!grid_r0.pole_tiles.is_empty());

        let mut saw_dynamo = false;
        let mut saw_pole = false;
        for ch in &engine.world.worldmap.chunks {
            for &st in &ch.structure {
                if st == STRUCT_DYNAMO {
                    saw_dynamo = true;
                }
                if st == STRUCT_POWER_POLE {
                    saw_pole = true;
                }
            }
        }
        assert!(saw_dynamo, "expected STRUCT_DYNAMO stamped onto worldmap");
        assert!(saw_pole, "expected STRUCT_POWER_POLE stamped onto worldmap");

        // 3. Prototype Iron-coil Dynamo in r1 and verify higher conductive I^2R loss ratio than Copper
        grant_test_tech_prereqs(
            &mut engine.world,
            r1,
            &[DEPOSIT_COPPER_ORE, DEPOSIT_IRON_ORE],
            &[("metal_smelting", 60)],
        );
        let mut iron_params = BTreeMap::new();
        iron_params.insert("region".into(), FieldValue::Entity(r1));
        iron_params.insert(
            "couplers".into(),
            FieldValue::List(vec![
                "pressure_to_torque:water:wood".into(),
                "torque_to_current:iron:iron".into(),
            ]),
        );
        engine.submit_order(actor_id, "prototype", iron_params);
        engine.step_n(1);

        let grid_r1 = engine
            .world
            .power_grids
            .get(&r1)
            .expect("expected PowerGridState in r1")
            .clone();
        assert_eq!(grid_r1.conductor_mat, MaterialKind::Iron);
        let copper_loss_ratio = (grid_r0.line_loss_watts as f64) / (grid_r0.generated_watts as f64);
        let iron_loss_ratio = (grid_r1.line_loss_watts as f64) / (grid_r1.generated_watts as f64);
        assert!(
            iron_loss_ratio > copper_loss_ratio * 2.0,
            "expected Iron conductor I^2R loss ratio ({iron_loss_ratio:.3}) to greatly exceed Copper ({copper_loss_ratio:.3})"
        );

        // 4. Adopt Copper Hydro-Dynamo blueprint into r2
        let adopted_before = engine.world.tech_blueprints[0].adopted_workplaces;
        let mut adopt_params = BTreeMap::new();
        adopt_params.insert("blueprint_id".into(), FieldValue::Int(copper_bp_id as i64));
        adopt_params.insert("region".into(), FieldValue::Entity(r2));
        engine.submit_order(actor_id, "adopt_blueprint", adopt_params);
        engine.step_n(1);

        let bp_after = engine
            .world
            .tech_blueprints
            .iter()
            .find(|b| b.id == copper_bp_id)
            .unwrap();
        assert!(
            bp_after.adopted_workplaces > adopted_before,
            "expected adopt_blueprint to increment adopted_workplaces"
        );
        assert!(
            bp_after.known_by_actors.contains(&actor_id),
            "expected actor_id recorded in known_by_actors"
        );
        assert!(
            engine
                .world
                .power_grids
                .get(&r2)
                .map(|g| g.generated_watts > 0)
                .unwrap_or(false),
            "expected adopting electrical blueprint in r2 to build a local PowerGridState"
        );
    }

    #[test]
    fn internal_combustion_and_freight_carts_emerge_from_coupler_physics() {
        // 1. Freight Cart rolling factor scales monotonically with material hardness & workability
        let wood_cart = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::Wood,
        }]);
        let iron_cart = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::Iron,
        }]);
        let alloy_cart = evaluate_blueprint(&[Coupler::RollingContact {
            mat: MaterialKind::SalvageAlloy,
        }]);
        assert!(wood_cart.viable && iron_cart.viable && alloy_cart.viable);
        assert_eq!(wood_cart.domain, TechDomain::Hauling);
        assert_eq!(wood_cart.skill_name, "Cartwrighting");
        assert!(
            wood_cart.rolling_factor_x10 >= 22
                && wood_cart.rolling_factor_x10 < iron_cart.rolling_factor_x10
                && iron_cart.rolling_factor_x10 < alloy_cart.rolling_factor_x10,
            "expected Wood ({}) < Iron ({}) < SalvageAlloy ({}) rolling factor",
            wood_cart.rolling_factor_x10,
            iron_cart.rolling_factor_x10,
            alloy_cart.rolling_factor_x10
        );

        // 2. Internal Combustion emerges from CrudeOil refining + high-seal combusted_gas chamber
        let ic_couplers = parse_prototype_preset("combustion_engine").expect("combustion_engine preset");
        let ic = evaluate_blueprint(&ic_couplers);
        assert!(ic.viable, "expected combustion_engine preset viable: {:?}", ic.failure_reason);
        assert_eq!(ic.domain, TechDomain::InternalCombustion);
        assert!(
            ic.power_watts >= 5200 && ic.power_watts <= 6800,
            "expected 5200..=6800W internal combustion power, got {}",
            ic.power_watts
        );
        assert_eq!(ic.skill_name, "Combustion-Tuning");
        assert_eq!(ic.skill_title_noun, "Enginewright");

        // Copper chamber seal (680) < 700 must fail combusted_gas, and combustion without oil must fail
        let copper_ic = evaluate_blueprint(&[
            Coupler::DistillRefine {
                fuel: MaterialKind::Coal,
                input: MaterialKind::CrudeOil,
            },
            Coupler::PressureToTorque {
                fluid: "combusted_gas".into(),
                chamber_mat: MaterialKind::Copper,
            },
        ]);
        assert!(!copper_ic.viable, "Copper chamber must fail combusted_gas pressure_seal check");

        let no_oil_ic = evaluate_blueprint(&[Coupler::PressureToTorque {
            fluid: "combusted_gas".into(),
            chamber_mat: MaterialKind::Iron,
        }]);
        assert!(!no_oil_ic.viable, "combusted_gas without refined CrudeOil must fail");

        // 3. Live prototyping stamps STRUCT_CARTWRIGHT and STRUCT_BOILER_HOUSE and boosts production
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("tech_ic_cart_test", 77889, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_regions(actor_id)[0];
        grant_test_tech_prereqs(
            &mut engine.world,
            rid,
            &[DEPOSIT_CRUDE_OIL_SEEP, DEPOSIT_COAL_SEAM, DEPOSIT_IRON_ORE],
            &[
                ("wood_carpentry", 35),
                ("metal_smelting", 65),
                ("fractional_refining", 55),
            ],
        );

        let mut cart_params = BTreeMap::new();
        cart_params.insert("region".into(), FieldValue::Entity(rid));
        cart_params.insert("preset".into(), FieldValue::Text("freight_cart".into()));
        engine.submit_order(actor_id, "prototype", cart_params);

        let mut ic_params = BTreeMap::new();
        ic_params.insert("region".into(), FieldValue::Entity(rid));
        ic_params.insert("preset".into(), FieldValue::Text("combustion_engine".into()));
        engine.submit_order(actor_id, "prototype", ic_params);

        engine.step_n(12);

        assert!(
            engine
                .world
                .tech_blueprints
                .iter()
                .any(|b| b.domain == TechDomain::Hauling),
            "expected Hauling freight cart blueprint"
        );
        assert!(
            engine
                .world
                .tech_blueprints
                .iter()
                .any(|b| b.domain == TechDomain::InternalCombustion),
            "expected InternalCombustion blueprint"
        );

        let mut saw_cartwright = false;
        let mut saw_boiler_house = false;
        for ch in &engine.world.worldmap.chunks {
            for &st in &ch.structure {
                if st == STRUCT_CARTWRIGHT {
                    saw_cartwright = true;
                }
                if st == STRUCT_BOILER_HOUSE {
                    saw_boiler_house = true;
                }
            }
        }
        assert!(saw_cartwright, "expected STRUCT_CARTWRIGHT stamped onto worldmap");
        assert!(saw_boiler_house, "expected STRUCT_BOILER_HOUSE stamped onto worldmap");
    }

    #[test]
    fn ideology_drifts_downstream_from_workplaces_tech_and_ecology() {
        let cfg = LegendsConfig::default();
        let (w1, b1) = LegendsGenerator::generate("m4_ideo_test", 11223, &cfg);
        let mut e1 = SimEngine::new(w1, b1, default_v1_modules());
        e1.step_n(25);

        let (w2, b2) = LegendsGenerator::generate("m4_ideo_test", 11223, &cfg);
        let mut e2 = SimEngine::new(w2, b2, default_v1_modules());
        e2.step_n(25);
        assert_eq!(
            e1.state_hash(),
            e2.state_hash(),
            "ConflictV2Module ideological seeding & drift must be bit-for-bit deterministic"
        );

        assert_eq!(
            e1.world.region_ideologies.len(),
            e1.world.graph.regions.len(),
            "expected every region to have a seeded RegionIdeologyState"
        );

        let sovereigns: Vec<ActorId> = e1
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let actor_ind = sovereigns[0];
        let r_ind = e1.world.graph.actor_regions(actor_ind)[0];
        let r_eco = e1
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&r| r != r_ind)
            .expect("expected distinct second region");

        // Push r_ind toward Industry & Secret via extra Foundries + exclusive Steam & Combustion blueprints
        let next_wp_id = e1
            .world
            .workplaces
            .iter()
            .map(|w| w.id)
            .max()
            .unwrap_or(0)
            + 1;
        let (ix, iy) = e1
            .world
            .worldmap
            .settlement_anchor(r_ind)
            .map(|a| (a.x, a.y))
            .unwrap_or((64, 64));
        for offset in 0..2u32 {
            e1.world.workplaces.push(Workplace {
                id: next_wp_id + offset,
                name: format!("Heavy Foundry #{}", offset + 1),
                kind: WorkplaceKind::Foundry,
                region_id: r_ind,
                x: ix,
                y: iy,
                owner_actor: Some(actor_ind),
                primary_skill_id: 1,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 24,
                input_item: Some("iron_ore".into()),
                input_stock: 20,
                output_item: "iron_ingot".into(),
                output_stock: 20,
                output_per_shift: 4,
                total_produced: 20,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
        }
        grant_test_tech_prereqs(
            &mut e1.world,
            r_ind,
            &[DEPOSIT_COAL_SEAM, DEPOSIT_IRON_ORE, DEPOSIT_CRUDE_OIL_SEEP],
            &[
                ("metal_smelting", 65),
                ("kiln_firing", 50),
                ("fractional_refining", 55),
            ],
        );
        let mut steam_p = BTreeMap::new();
        steam_p.insert("region".into(), FieldValue::Entity(r_ind));
        steam_p.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        e1.submit_order(actor_ind, "prototype", steam_p);

        let mut ic_p = BTreeMap::new();
        ic_p.insert("region".into(), FieldValue::Entity(r_ind));
        ic_p.insert("preset".into(), FieldValue::Text("combustion_engine".into()));
        e1.submit_order(actor_ind, "prototype", ic_p);

        // Push r_eco toward Ecology & Commons via Farms/Apothecaries and high local salinity / low fertility
        e1.world.workplaces.retain(|w| {
            w.region_id != r_eco
                || !matches!(
                    w.kind,
                    WorkplaceKind::Foundry | WorkplaceKind::MineShaft | WorkplaceKind::OilDerrick
                )
        });
        let (ex, ey) = e1
            .world
            .worldmap
            .settlement_anchor(r_eco)
            .map(|a| (a.x, a.y))
            .unwrap_or((180, 180));
        let eco_wp_base = next_wp_id + 10;
        for (idx, kind) in [
            WorkplaceKind::FarmPlot,
            WorkplaceKind::FarmPlot,
            WorkplaceKind::Apothecary,
        ]
        .into_iter()
        .enumerate()
        {
            let (inp, out) = kind.io_recipe();
            e1.world.workplaces.push(Workplace {
                id: eco_wp_base + idx as u32,
                name: format!("Commons {}", kind.label()),
                kind,
                region_id: r_eco,
                x: ex,
                y: ey,
                owner_actor: e1.world.graph.region_controller.get(&r_eco).copied().flatten(),
                primary_skill_id: 1,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 12,
                input_item: inp.map(|s| s.to_string()),
                input_stock: 4,
                output_item: out.to_string(),
                output_stock: 4,
                output_per_shift: 2,
                total_produced: 4,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
        }
        let max_x = e1.world.worldmap.width.saturating_sub(1) as i32;
        let max_y = e1.world.worldmap.height.saturating_sub(1) as i32;
        for ty in (ey as i32 - 10).clamp(0, max_y)..=(ey as i32 + 10).clamp(0, max_y) {
            for tx in (ex as i32 - 10).clamp(0, max_x)..=(ex as i32 + 10).clamp(0, max_x) {
                if e1.world.worldmap.get_biome(tx as u16, ty as u16) != BIOME_RIVER_WATER {
                    e1.world.worldmap.set_salinity(tx as u16, ty as u16, 195);
                    e1.world.worldmap.set_fertility(tx as u16, ty as u16, 40);
                }
            }
        }

        // Advance across six 24-tick ideological drift cycles so heavy industry overcomes NW alluvial baseline
        e1.step_n(144);

        let ind_state = e1
            .world
            .region_ideologies
            .get(&r_ind)
            .expect("expected ideology state for r_ind");
        let eco_state = e1
            .world
            .region_ideologies
            .get(&r_eco)
            .expect("expected ideology state for r_eco");

        assert!(
            ind_state.profile.ecology_vs_industry > 15,
            "expected industrial region to drift strongly +Industry, got {}",
            ind_state.profile.ecology_vs_industry
        );
        assert!(
            eco_state.profile.ecology_vs_industry < 0,
            "expected saline agrarian region to drift -Ecology, got {}",
            eco_state.profile.ecology_vs_industry
        );
        assert!(
            ind_state.profile.ecology_vs_industry > eco_state.profile.ecology_vs_industry + 25,
            "expected wide ecology_vs_industry divergence ({} vs {})",
            ind_state.profile.ecology_vs_industry,
            eco_state.profile.ecology_vs_industry
        );
        assert!(
            ind_state.profile.tension_with(&eco_state.profile) >= 15,
            "expected positive ideological tension between diverged regions, got {}",
            ind_state.profile.tension_with(&eco_state.profile)
        );
        assert!(!ind_state.drift_summary.is_empty());
        assert!(!eco_state.drift_summary.is_empty());
        assert!(!ind_state.dominant_ethos.is_empty());
        assert!(
            e1.world
                .truth
                .get_measured(r_ind, "ideology.tension")
                .is_some(),
            "expected ideology.tension published in TruthRegistry"
        );
    }

    #[test]
    fn real_conscription_pulls_workers_from_workplaces_and_demobilize_restores_them() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("m4_conscript_test", 22334, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        engine.step_n(1);

        let (actor_id, home_rid) = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .find_map(|a| {
                engine
                    .world
                    .graph
                    .actor_regions(a.id)
                    .into_iter()
                    .find(|&rid| {
                        engine.world.workplaces.iter().any(|wp| {
                            wp.region_id == rid
                                && matches!(wp.kind, WorkplaceKind::Workshop | WorkplaceKind::Foundry)
                                && wp.output_stock >= 4
                        }) && engine
                            .world
                            .people
                            .iter()
                            .filter(|p| p.alive && p.region_id == rid && p.workplace_id.is_some())
                            .count()
                            >= 8
                    })
                    .map(|rid| (a.id, rid))
            })
            .expect("expected sovereign region with Workshop/Foundry stock and >= 8 workers");

        let gear_stock_before: u32 = engine
            .world
            .workplaces
            .iter()
            .filter(|wp| {
                wp.region_id == home_rid
                    && matches!(wp.kind, WorkplaceKind::Workshop | WorkplaceKind::Foundry)
            })
            .map(|wp| wp.output_stock)
            .sum();
        let weariness_before = engine
            .world
            .region_ideologies
            .get(&home_rid)
            .map(|s| s.war_weariness)
            .unwrap_or(0);

        // Conscript 6 real workers
        let mut params = BTreeMap::new();
        params.insert("region".into(), FieldValue::Entity(home_rid));
        params.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(actor_id, "raise_levy", params);
        engine.step_n(1);

        assert_eq!(engine.world.levies.len(), 1, "expected 1 raised citizen levy");
        let levy = engine.world.levies[0].clone();
        assert_eq!(levy.member_person_ids.len(), 6);
        assert!(
            !levy.former_workplaces.is_empty(),
            "expected conscripts pulled from real workplaces"
        );
        assert!(
            levy.gear_units_crafted >= 4,
            "expected real crafted gear drawn from local Workshop/Foundry, got {}",
            levy.gear_units_crafted
        );
        assert!(
            levy.gear_tier >= GearTier::IronPikes,
            "expected upgraded gear tier from local stock, got {:?}",
            levy.gear_tier
        );

        let gear_stock_after: u32 = engine
            .world
            .workplaces
            .iter()
            .filter(|wp| {
                wp.region_id == home_rid
                    && matches!(wp.kind, WorkplaceKind::Workshop | WorkplaceKind::Foundry)
            })
            .map(|wp| wp.output_stock)
            .sum();
        assert!(
            gear_stock_after < gear_stock_before,
            "expected local Workshop/Foundry stock to decrease ({gear_stock_before} -> {gear_stock_after})"
        );

        for &pid in &levy.member_person_ids {
            let p = engine
                .world
                .people
                .iter()
                .find(|p| p.id == pid)
                .expect("expected conscripted citizen in world.people");
            assert_eq!(
                p.workplace_id, None,
                "conscripted citizen {} must be detached from workplace",
                p.name
            );
            assert!(
                p.journal.iter().any(|j| j.contains("Conscripted from")),
                "expected conscription diary entry for {}, got {:?}",
                p.name,
                p.journal
            );
            assert!(
                engine
                    .world
                    .workplaces
                    .iter()
                    .all(|wp| !wp.worker_ids.contains(&pid)),
                "conscripted citizen {pid} must be removed from all wp.worker_ids"
            );
        }

        let saw_barracks = engine
            .world
            .worldmap
            .chunks
            .iter()
            .any(|ch| ch.structure.contains(&STRUCT_BARRACKS));
        assert!(saw_barracks, "expected STRUCT_BARRACKS stamped onto worldmap");
        assert!(
            engine
                .world
                .supply_trains
                .iter()
                .any(|t| t.levy_id == levy.id),
            "expected accompanying physical SupplyTrain spawned"
        );
        assert!(
            engine.world.region_ideologies[&home_rid].war_weariness >= weariness_before + 10,
            "expected war_weariness to increase on conscription"
        );
        assert_eq!(
            engine
                .world
                .truth
                .get_measured(home_rid, "levies.active")
                .and_then(|v| v.as_i64()),
            Some(1)
        );

        // Step 24 ticks across WorkplacesV2 wage cycle; soldiers must stay detached & march in formation
        engine.step_n(24);
        let marched = engine.world.levies[0].clone();
        assert_ne!(marched.status, LevyStatus::Demobilized);
        assert!(marched.route_idx > 0, "expected levy to advance along route_tiles");
        for &pid in &marched.member_person_ids {
            let p = engine.world.people.iter().find(|p| p.id == pid).unwrap();
            assert_eq!(
                p.workplace_id, None,
                "active levy soldier must stay detached across 24-tick wage reallocation"
            );
            let dx = p.world_x - marched.x;
            let dy = p.world_y - marched.y;
            assert!(
                dx * dx + dy * dy <= 4.0,
                "expected soldier ({},{}) to move in formation around levy ({},{})",
                p.world_x,
                p.world_y,
                marched.x,
                marched.y
            );
        }

        // Demobilize and verify restoration to former workplaces & diary logging
        let mut demob_params = BTreeMap::new();
        demob_params.insert("levy_id".into(), FieldValue::Int(levy.id as i64));
        engine.submit_order(actor_id, "demobilize", demob_params);
        engine.step_n(1);

        assert_eq!(engine.world.levies[0].status, LevyStatus::Demobilized);
        assert_eq!(
            engine
                .world
                .truth
                .get_measured(home_rid, "levies.active")
                .and_then(|v| v.as_i64()),
            Some(0)
        );
        let mut restored_cnt = 0usize;
        for &(pid, former_wp_id) in &levy.former_workplaces {
            let p = engine.world.people.iter().find(|p| p.id == pid).unwrap();
            if p.alive {
                assert!(
                    p.journal.iter().any(|j| j.contains("Demobilized from")),
                    "expected demobilization diary entry for {}",
                    p.name
                );
                if p.workplace_id == Some(former_wp_id) {
                    let wp = engine
                        .world
                        .workplaces
                        .iter()
                        .find(|w| w.id == former_wp_id)
                        .unwrap();
                    assert!(
                        wp.worker_ids.contains(&pid),
                        "expected citizen {pid} back in wp.worker_ids"
                    );
                    restored_cnt += 1;
                }
            }
        }
        assert!(
            restored_cnt >= 3,
            "expected surviving conscripts restored to their former workplaces (restored={restored_cnt})"
        );
    }

    #[test]
    fn physical_supply_train_replenishes_levy_and_enemy_can_intercept() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("m4_supply_test", 33445, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        engine.step_n(1);

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let reg_a = engine.world.graph.actor_regions(actor_a)[0];
        let reg_b = engine.world.graph.actor_regions(actor_b)[0];

        // Raise levy A marching from reg_a toward reg_b
        let mut raise_a = BTreeMap::new();
        raise_a.insert("region".into(), FieldValue::Entity(reg_a));
        raise_a.insert("target".into(), FieldValue::Entity(reg_b));
        raise_a.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(actor_a, "raise_levy", raise_a);
        engine.step_n(1);

        let levy_a_id = engine.world.levies[0].id;
        assert!(
            engine.world.levies[0].route_tiles.len() >= 20,
            "expected contiguous inter-settlement route >= 20 tiles"
        );

        // Position levy A 18 tiles down its route with depleted rations, clear old trains, and dispatch supply
        let hold_idx = 18.min(engine.world.levies[0].route_tiles.len() - 1);
        let (hx, hy) = engine.world.levies[0].route_tiles[hold_idx];
        {
            let lv = &mut engine.world.levies[0];
            lv.route_idx = hold_idx;
            lv.x = hx as f32;
            lv.y = hy as f32;
            lv.status = LevyStatus::HoldingChokepoint;
            lv.supply_rations = 22;
        }
        engine.world.supply_trains.clear();

        let mut sup_p = BTreeMap::new();
        sup_p.insert("levy_id".into(), FieldValue::Int(levy_a_id as i64));
        engine.submit_order(actor_a, "dispatch_supply", sup_p);
        engine.step_n(1);

        assert_eq!(engine.world.supply_trains.len(), 1);
        let train_id = engine.world.supply_trains[0].id;
        assert!(!engine.world.supply_trains[0].intercepted);

        let mut replenished = false;
        for _ in 0..25 {
            engine.step_n(1);
            let tr = engine
                .world
                .supply_trains
                .iter()
                .find(|t| t.id == train_id)
                .unwrap();
            if tr.returning && engine.world.levies[0].supply_rations >= 45 {
                replenished = true;
                break;
            }
        }
        assert!(
            replenished,
            "expected physical SupplyTrain to reach levy A and replenish rations (rations={})",
            engine.world.levies[0].supply_rations
        );

        // Part 2: Raise enemy levy B and station it along levy A's supply line to intercept a fresh train
        let mut raise_b = BTreeMap::new();
        raise_b.insert("region".into(), FieldValue::Entity(reg_b));
        raise_b.insert("target".into(), FieldValue::Entity(reg_a));
        raise_b.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(actor_b, "raise_levy", raise_b);
        engine.step_n(1);

        let ambush_idx = 6.min(hold_idx.saturating_sub(8)).max(4);
        let (ax, ay) = engine.world.levies[0].route_tiles[ambush_idx];
        {
            let lvb = &mut engine.world.levies[1];
            lvb.route_tiles = vec![(ax, ay)];
            lvb.route_idx = 0;
            lvb.x = ax as f32;
            lvb.y = ay as f32;
            lvb.status = LevyStatus::HoldingChokepoint;
        }
        engine.world.supply_trains.clear();

        let mut sup_p2 = BTreeMap::new();
        sup_p2.insert("levy_id".into(), FieldValue::Int(levy_a_id as i64));
        engine.submit_order(actor_a, "dispatch_supply", sup_p2);
        engine.step_n(12);

        let ambushed_train = engine
            .world
            .supply_trains
            .last()
            .expect("expected dispatched supply train");
        assert!(
            ambushed_train.intercepted,
            "expected enemy levy stationed on corridor to intercept SupplyTrain"
        );
        assert_eq!(ambushed_train.cargo_rations, 0);
        assert!(
            engine.bus.history.iter().any(|ev| {
                ev.kind == EventKind::CitizenMilestone
                    && ev.payload["kind"] == "supply_intercepted"
                    && ev.chronicle_tier == ChronicleTier::Notable
            }),
            "expected Notable supply_intercepted CitizenMilestone event"
        );
    }

    #[test]
    fn chokepoint_skirmish_resolves_with_gear_supply_and_bridge_bonus() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("m4_skirmish_test", 44556, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        engine.step_n(1);

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let reg_a = engine.world.graph.actor_regions(actor_a)[0];
        let reg_b = engine.world.graph.actor_regions(actor_b)[0];

        // Give actor_a SteamPower + plenty of Workshop/Foundry stock -> PoweredKit (165%)
        grant_test_tech_prereqs(
            &mut engine.world,
            reg_a,
            &[DEPOSIT_COAL_SEAM, DEPOSIT_IRON_ORE],
            &[("metal_smelting", 55), ("kiln_firing", 48)],
        );
        let mut steam_p = BTreeMap::new();
        steam_p.insert("region".into(), FieldValue::Entity(reg_a));
        steam_p.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        engine.submit_order(actor_a, "prototype", steam_p);
        engine.step_n(1);

        let has_gear_wp_a = engine.world.workplaces.iter().any(|wp| {
            wp.region_id == reg_a
                && matches!(wp.kind, WorkplaceKind::Foundry | WorkplaceKind::Workshop)
        });
        if has_gear_wp_a {
            for wp in &mut engine.world.workplaces {
                if wp.region_id == reg_a
                    && matches!(wp.kind, WorkplaceKind::Foundry | WorkplaceKind::Workshop)
                {
                    wp.output_stock = wp.output_stock.max(16);
                }
            }
        } else {
            let next_id = engine.world.workplaces.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            engine.world.workplaces.push(Workplace {
                id: next_id,
                name: "Test Foundry".into(),
                kind: WorkplaceKind::Foundry,
                region_id: reg_a,
                x: 64,
                y: 64,
                owner_actor: Some(actor_a),
                primary_skill_id: 1,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 16,
                input_item: Some("iron_ore".into()),
                input_stock: 10,
                output_item: "iron_ingot".into(),
                output_stock: 16,
                output_per_shift: 4,
                total_produced: 16,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
        }
        // Drain reg_b Workshop/Foundry stock so levy_b gets Improvised (100%)
        for wp in &mut engine.world.workplaces {
            if wp.region_id == reg_b
                && matches!(wp.kind, WorkplaceKind::Foundry | WorkplaceKind::Workshop)
            {
                wp.output_stock = 0;
            }
        }

        let mut raise_a = BTreeMap::new();
        raise_a.insert("region".into(), FieldValue::Entity(reg_a));
        raise_a.insert("target".into(), FieldValue::Entity(reg_b));
        raise_a.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(actor_a, "raise_levy", raise_a);

        let mut raise_b = BTreeMap::new();
        raise_b.insert("region".into(), FieldValue::Entity(reg_b));
        raise_b.insert("target".into(), FieldValue::Entity(reg_a));
        raise_b.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(actor_b, "raise_levy", raise_b);
        engine.step_n(1);

        assert_eq!(engine.world.levies.len(), 2);
        assert_eq!(engine.world.levies[0].gear_tier, GearTier::PoweredKit);
        assert_eq!(engine.world.levies[1].gear_tier, GearTier::Improvised);

        // Stamp a river bridge chokepoint and bring both levies into contact
        engine.world.worldmap.set_biome(120, 120, BIOME_RIVER_WATER);
        engine.world.worldmap.set_structure(120, 120, STRUCT_BRIDGE);

        let initial_b_members = engine.world.levies[1].member_person_ids.clone();
        {
            let lva = &mut engine.world.levies[0];
            lva.route_tiles = vec![(118, 120), (119, 120), (120, 120)];
            lva.route_idx = 2;
            lva.x = 120.0;
            lva.y = 120.0;
            lva.status = LevyStatus::HoldingChokepoint;
            lva.chokepoint_tile = Some((120, 120));
            lva.supply_rations = 90;
            lva.morale = 85;
        }
        {
            let lvb = &mut engine.world.levies[1];
            lvb.route_tiles = vec![(125, 120), (124, 120), (123, 120), (122, 120), (121, 120), (120, 120)];
            lvb.route_idx = 2;
            lvb.x = 123.0;
            lvb.y = 120.0;
            lvb.status = LevyStatus::Marching;
            lvb.supply_rations = 15;
            lvb.morale = 70;
        }

        engine.step_n(1);

        assert_eq!(engine.world.skirmishes.len(), 1, "expected 1 chokepoint skirmish");
        let sk = engine.world.skirmishes[0].clone();
        assert!(
            sk.terrain_note.contains("Bridge"),
            "expected River Bridge terrain note, got '{}'",
            sk.terrain_note
        );
        assert_eq!(sk.winner_actor_id, actor_a);
        assert!(sk.casualties_attacker >= 1, "expected losing attacker casualties");
        assert_eq!(
            engine.world.levies[1].status,
            LevyStatus::Returning,
            "expected defeated levy to retreat toward home"
        );
        assert!(
            initial_b_members.iter().any(|&pid| {
                engine
                    .world
                    .people
                    .iter()
                    .find(|p| p.id == pid)
                    .map(|p| p.journal.iter().any(|j| j.contains("skirmish")))
                    .unwrap_or(false)
            }),
            "expected wounded/fallen citizen battle diary entry"
        );
        assert!(
            engine.bus.history.iter().any(|ev| {
                ev.kind == EventKind::CitizenMilestone
                    && ev.chronicle_tier == ChronicleTier::Historic
                    && ev.payload["kind"] == "chokepoint_skirmish"
            }),
            "expected Historic chokepoint_skirmish CitizenMilestone event"
        );

        // Part 2: Equal gear, supply, morale & strength — defender holding bridge wins via +25% bonus
        let (w2, b2) = LegendsGenerator::generate("m4_bridge_bonus_test", 44557, &cfg);
        let mut e2 = SimEngine::new(w2, b2, default_v1_modules());
        e2.step_n(1);
        let sovs2: Vec<ActorId> = e2
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let def_actor = sovs2[0];
        let att_actor = sovs2[1];
        let def_reg = e2.world.graph.actor_regions(def_actor)[0];
        let att_reg = e2.world.graph.actor_regions(att_actor)[0];

        let mut r1 = BTreeMap::new();
        r1.insert("region".into(), FieldValue::Entity(def_reg));
        r1.insert("target".into(), FieldValue::Entity(att_reg));
        r1.insert("count".into(), FieldValue::Int(6));
        e2.submit_order(def_actor, "raise_levy", r1);

        let mut r2 = BTreeMap::new();
        r2.insert("region".into(), FieldValue::Entity(att_reg));
        r2.insert("target".into(), FieldValue::Entity(def_reg));
        r2.insert("count".into(), FieldValue::Int(6));
        e2.submit_order(att_actor, "raise_levy", r2);
        e2.step_n(1);

        // Equalize member strength, gear, supply, and morale on both levies
        for lv in &mut e2.world.levies {
            lv.gear_tier = GearTier::IronPikes;
            lv.supply_rations = 80;
            lv.morale = 80;
            for &pid in &lv.member_person_ids {
                if let Some(p) = e2.world.people.iter_mut().find(|p| p.id == pid) {
                    p.aptitudes.strength = 60;
                }
            }
        }
        e2.world.worldmap.set_biome(120, 120, BIOME_RIVER_WATER);
        e2.world.worldmap.set_structure(120, 120, STRUCT_BRIDGE);

        {
            let def_lv = &mut e2.world.levies[0];
            def_lv.route_tiles = vec![(119, 120), (120, 120)];
            def_lv.route_idx = 1;
            def_lv.x = 120.0;
            def_lv.y = 120.0;
            def_lv.status = LevyStatus::HoldingChokepoint;
            def_lv.chokepoint_tile = Some((120, 120));
        }
        {
            let att_lv = &mut e2.world.levies[1];
            att_lv.route_tiles = vec![(124, 120), (123, 120), (122, 120), (121, 120), (120, 120)];
            att_lv.route_idx = 1;
            att_lv.x = 123.0;
            att_lv.y = 120.0;
            att_lv.status = LevyStatus::Marching;
        }

        e2.step_n(1);
        assert_eq!(e2.world.skirmishes.len(), 1);
        assert_eq!(
            e2.world.skirmishes[0].winner_actor_id, def_actor,
            "expected bridge defender to beat equal attacker via +25% chokepoint defense bonus"
        );
        assert!(e2.world.skirmishes[0].terrain_note.contains("Bridge"));
    }

    #[test]
    fn no_freehold_npcs_spawn_on_governor_coup() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v21_no_freehold_test", 88101, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actors_before = engine.world.graph.actors.len();

        let (gov_id, owner_id, rid) = engine
            .world
            .graph
            .office_assignment
            .iter()
            .find_map(|(&(rid, office), &cid)| {
                if office != OfficeKind::Governor {
                    return None;
                }
                let owner = engine.world.graph.region_controller.get(&rid).copied().flatten()?;
                let cap = engine.world.graph.actor_capital_region(owner);
                if Some(rid) == cap {
                    return None;
                }
                let ch = engine.world.graph.characters.get(&cid)?;
                if ch.alive && ch.home_actor_id == owner {
                    Some((cid, owner, rid))
                } else {
                    None
                }
            })
            .expect("expected a non-capital governor");

        if let Some(curr) = engine.world.currencies.get_mut(&owner_id) {
            curr.treasury_coin = 200.0;
        }
        let treasury_before = engine.world.currencies[&owner_id].treasury_coin;

        if let Some(ch) = engine.world.graph.characters.get_mut(&gov_id) {
            ch.loyalty = 0.08;
            ch.ambition = 0.92;
            ch.secret_food_stash = 40;
        }
        for est in engine.world.graph.estates.values_mut() {
            if est.region_id == rid {
                est.unrest = 0.85;
                est.loyalty = 0.25;
            }
        }

        // Step until CoupLaunched fires (progress builds ~0.0095/tick -> ~106 ticks)
        let mut fired = false;
        let mut treasury_dropped_on_crisis = false;
        for _ in 0..160 {
            if let Some(ch) = engine.world.graph.characters.get_mut(&gov_id) {
                ch.loyalty = 0.08;
                ch.ambition = 0.92;
            }
            for est in engine.world.graph.estates.values_mut() {
                if est.region_id == rid && est.unrest < 0.80 {
                    est.unrest = 0.82;
                }
            }
            let prev_treasury = engine.world.currencies[&owner_id].treasury_coin;
            engine.step_n(1);
            if engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CoupLaunched && e.primary_entity == rid
            }) {
                fired = true;
                let after_treasury = engine.world.currencies[&owner_id].treasury_coin;
                treasury_dropped_on_crisis = after_treasury < prev_treasury;
                break;
            }
        }

        assert!(fired, "expected domestic CoupLaunched palace crisis to fire");
        assert!(
            treasury_dropped_on_crisis,
            "expected sovereign treasury penalty on palace crisis tick (initial={treasury_before})"
        );
        assert_eq!(
            engine.world.graph.actors.len(),
            actors_before,
            "coup must NEVER allocate a new Freehold NPC actor"
        );
        assert!(
            engine
                .world
                .graph
                .actors
                .values()
                .all(|a| !a.name.contains("Freehold")),
            "expected zero Freehold NPC factions anywhere in world.graph.actors"
        );
        assert_eq!(
            engine
                .world
                .graph
                .region_controller
                .get(&rid)
                .copied()
                .flatten(),
            Some(owner_id),
            "domestic palace crisis must NEVER strip region_controller from old_owner"
        );
        let gov = &engine.world.graph.characters[&gov_id];
        assert!(
            gov.loyalty <= 0.16,
            "expected conspirator loyalty dropped to ~0.15, got {}",
            gov.loyalty
        );
        assert_eq!(gov.secret_food_stash, 0, "expected conspirator stash drained");
        assert!(
            gov.memories.iter().any(|m| m.kind == MemoryKind::LedCoup),
            "expected LedCoup memory recorded on conspirator"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CoupLaunched
                    && e.primary_entity == rid
                    && e.payload["kind"] == "palace_crisis"
                    && e.payload["treasury_loss"] == 45.0
            }),
            "expected palace_crisis CoupLaunched payload with treasury_loss=45.0"
        );
    }

    #[test]
    fn four_corners_start_unconnected_and_scout_triggers_first_contact() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v21_four_corners_test", 88102, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert_eq!(sovereigns.len(), 4, "expected 4 sovereign corner realms");

        let mut cap_coords = Vec::new();
        for &aid in &sovereigns {
            let cap_rid = engine
                .world
                .graph
                .actor_capital_region(aid)
                .expect("expected capital region");
            let anchor = engine
                .world
                .worldmap
                .settlement_anchor(cap_rid)
                .expect("expected settlement anchor");
            cap_coords.push((aid, cap_rid, anchor.x, anchor.y));
        }

        // Verify 4 distinct corners: NW, NE, SW, SE
        assert!(cap_coords[0].2 < 110 && cap_coords[0].3 < 110, "Actor 0 should be in NW corner: {:?}", cap_coords[0]);
        assert!(cap_coords[1].2 > 146 && cap_coords[1].3 < 110, "Actor 1 should be in NE corner: {:?}", cap_coords[1]);
        assert!(cap_coords[2].2 < 110 && cap_coords[2].3 > 146, "Actor 2 should be in SW corner: {:?}", cap_coords[2]);
        assert!(cap_coords[3].2 > 146 && cap_coords[3].3 > 146, "Actor 3 should be in SE corner: {:?}", cap_coords[3]);

        // Verify Fog of First Contact & zero pre-built inter-faction corridors at Tick 0
        assert!(engine.world.first_contacts.is_empty());
        assert!(!engine.world.actor_knows_actor(sovereigns[0], sovereigns[1]));
        assert!(!engine.world.actor_knows_region(sovereigns[0], cap_coords[1].1));
        assert!(engine.world.worldmap.corridors.iter().all(|c| {
            let oa = engine.world.graph.region_controller.get(&c.from_region).copied().flatten();
            let ob = engine.world.graph.region_controller.get(&c.to_region).copied().flatten();
            oa.is_some() && oa == ob
        }));

        // Step 1 tick: pre-contact tension_score must stay calm (5..=18)
        engine.step_n(1);
        let pre_tension = engine.world.region_ideologies[&cap_coords[0].1].tension_score;
        assert!(
            (5..=18).contains(&pre_tension),
            "expected calm pre-contact tension_score (5..=18), got {pre_tension}"
        );

        // Dispatch scout east from NW toward NE
        let mut scout_p = BTreeMap::new();
        scout_p.insert("region".into(), FieldValue::Entity(cap_coords[0].1));
        scout_p.insert("dir".into(), FieldValue::Text("e".into()));
        engine.submit_order(sovereigns[0], "scout", scout_p);

        engine.step_n(75);

        assert!(
            !engine.world.first_contacts.is_empty(),
            "expected eastbound NW scout to trigger First Contact with NE realm"
        );
        assert!(engine.world.actor_knows_actor(sovereigns[0], sovereigns[1]));
        assert!(engine.world.actor_knows_actor(sovereigns[1], sovereigns[0]));
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "first_contact"
            }),
            "expected Historic first_contact CitizenMilestone event"
        );

        // Advance to next 24-tick ideology refresh and verify post-contact tension escalates above calm
        engine.step_n(24);
        let post_tension = engine.world.region_ideologies[&cap_coords[0].1].tension_score;
        assert!(
            post_tension >= 30,
            "expected post-contact ideological & scarcity tension to rise >= 30 (got {post_tension})"
        );
    }

    #[test]
    fn organic_tech_pacing_requires_real_skill_mastery_and_material_access() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v21_tech_pacing_test", 88103, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let nw_actor = sovereigns[0];
        let ne_actor = sovereigns[1];
        let nw_cap = engine.world.graph.actor_capital_region(nw_actor).unwrap();
        let ne_cap = engine.world.graph.actor_capital_region(ne_actor).unwrap();

        // 1. NW Corner lacks local Copper, Coal, CrudeOil, and Iron
        let nw_mats = tech_v2::local_available_materials(&engine.world, nw_cap);
        assert!(!nw_mats.contains(&MaterialKind::Copper), "NW must lack local Copper: {nw_mats:?}");
        assert!(!nw_mats.contains(&MaterialKind::Coal), "NW must lack local Coal: {nw_mats:?}");
        assert!(!nw_mats.contains(&MaterialKind::CrudeOil), "NW must lack local CrudeOil: {nw_mats:?}");

        // Trying to prototype hydro_dynamo in NW must be rejected for missing material access
        let mut hydro_p = BTreeMap::new();
        hydro_p.insert("region".into(), FieldValue::Entity(nw_cap));
        hydro_p.insert("preset".into(), FieldValue::Text("hydro_dynamo".into()));
        engine.submit_order(nw_actor, "prototype", hydro_p);
        engine.step_n(1);

        assert!(engine.world.tech_blueprints.is_empty());
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == nw_actor
                    && e.payload["verb"] == "prototype"
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("Requires"))
                        .unwrap_or(false)
            }),
            "expected prototype rejected for missing material access in NW"
        );

        // 2. NE Corner has Iron + Coal, but lacks Tick-0 Metal Smelting mastery >= 52 for Steam Power
        let ne_mats = tech_v2::local_available_materials(&engine.world, ne_cap);
        assert!(ne_mats.contains(&MaterialKind::Iron), "NE must have local Iron: {ne_mats:?}");
        assert!(ne_mats.contains(&MaterialKind::Coal), "NE must have local Coal: {ne_mats:?}");

        let mut steam_fail = BTreeMap::new();
        steam_fail.insert("region".into(), FieldValue::Entity(ne_cap));
        steam_fail.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        engine.submit_order(ne_actor, "prototype", steam_fail);
        engine.step_n(1);

        assert!(engine.world.tech_blueprints.is_empty());
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == ne_actor
                    && e.payload["verb"] == "prototype"
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("Metal Smelting") || r.contains("Kiln Firing"))
                        .unwrap_or(false)
            }),
            "expected steam_piston rejected until citizens earn real Metal Smelting & Kiln Firing mastery"
        );

        // 3. Once NE artisans reach real mastery (smelting >= 52, kiln >= 45), steam_piston succeeds with adopted_workplaces = 1
        grant_test_tech_prereqs(
            &mut engine.world,
            ne_cap,
            &[],
            &[("metal_smelting", 56), ("kiln_firing", 48)],
        );
        let mut steam_ok = BTreeMap::new();
        steam_ok.insert("region".into(), FieldValue::Entity(ne_cap));
        steam_ok.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        engine.submit_order(ne_actor, "prototype", steam_ok);
        engine.step_n(1);

        assert_eq!(engine.world.tech_blueprints.len(), 1);
        assert_eq!(engine.world.tech_blueprints[0].domain, TechDomain::SteamPower);
        assert_eq!(engine.world.tech_blueprints[0].adopted_workplaces, 1);
    }

    #[test]
    fn build_corridor_stamps_real_road_and_bridges_after_first_contact() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v21_corridor_test", 88104, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let nw_actor = sovereigns[0];
        let ne_actor = sovereigns[1];
        let nw_cap = engine.world.graph.actor_capital_region(nw_actor).unwrap();
        let ne_cap = engine.world.graph.actor_capital_region(ne_actor).unwrap();
        let (ne_x, ne_y) = engine
            .world
            .worldmap
            .settlement_anchor(ne_cap)
            .map(|s| (s.x, s.y))
            .unwrap();

        // 1. Before First Contact, build_corridor to unexplored NE capital must be rejected
        let mut pre_corr = BTreeMap::new();
        pre_corr.insert("from".into(), FieldValue::Entity(nw_cap));
        pre_corr.insert("to".into(), FieldValue::Entity(ne_cap));
        engine.submit_order(nw_actor, "build_corridor", pre_corr);
        engine.step_n(1);

        assert!(
            !engine.world.built_corridors.contains(&(nw_cap, ne_cap)),
            "must not build corridor to unexplored region before scouting"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == nw_actor
                    && e.payload["verb"] == "build_corridor"
            }),
            "expected OrderRejected for build_corridor before First Contact"
        );

        // 2. Dispatch scout directly toward NE capital until discovered
        let mut scout_p = BTreeMap::new();
        scout_p.insert("region".into(), FieldValue::Entity(nw_cap));
        scout_p.insert("target_x".into(), FieldValue::Int(ne_x as i64));
        scout_p.insert("target_y".into(), FieldValue::Int(ne_y as i64));
        engine.submit_order(nw_actor, "scout", scout_p);
        engine.step_n(80);

        assert!(
            engine.world.actor_knows_region(nw_actor, ne_cap),
            "expected NW scout to discover NE capital"
        );
        assert!(
            engine.world.actor_knows_actor(nw_actor, ne_actor),
            "expected First Contact between NW and NE"
        );

        // 3. Build corridor after First Contact -> stamps road + river bridges and unlocks traded Iron & Coal
        let corridors_before = engine.world.worldmap.corridors.len();
        let mut ok_corr = BTreeMap::new();
        ok_corr.insert("from".into(), FieldValue::Entity(nw_cap));
        ok_corr.insert("to".into(), FieldValue::Entity(ne_cap));
        engine.submit_order(nw_actor, "build_corridor", ok_corr);
        engine.step_n(1);

        assert!(engine.world.built_corridors.contains(&(nw_cap, ne_cap)));
        assert_eq!(engine.world.worldmap.corridors.len(), corridors_before + 1);
        let new_corr = engine.world.worldmap.corridors.last().unwrap();
        assert!(new_corr.length >= 100, "expected long inter-corner corridor, got {}", new_corr.length);
        let has_bridge = new_corr
            .tiles
            .iter()
            .any(|&(x, y)| engine.world.worldmap.get_structure(x, y) == STRUCT_BRIDGE);
        assert!(has_bridge, "expected inter-corner corridor crossing rivers to stamp STRUCT_BRIDGE");
        assert!(
            engine.world.graph.route_between(nw_cap, ne_cap).is_some(),
            "expected Route registered in EntityGraph"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "corridor_built"
            }),
            "expected Notable corridor_built CitizenMilestone event"
        );

        // Verify traded materials physically flow across the built corridor (no thin-air teleportation!)
        engine.world.record_region_discovery(ne_actor, nw_cap);
        {
            let ne_inv = engine.world.region_inventories.entry(ne_cap).or_default();
            if ne_inv.get(CommodityKind::IronOre) < 12 {
                ne_inv.add(CommodityKind::IronOre, 12);
            }
            if ne_inv.get(CommodityKind::Coal) < 12 {
                ne_inv.add(CommodityKind::Coal, 12);
            }
        }
        let mut ship_iron = BTreeMap::new();
        ship_iron.insert("from".into(), FieldValue::Entity(ne_cap));
        ship_iron.insert("to".into(), FieldValue::Entity(nw_cap));
        ship_iron.insert("commodity".into(), FieldValue::Text("iron_ore".into()));
        ship_iron.insert("qty".into(), FieldValue::Int(8));
        engine.submit_order(ne_actor, "ship_good", ship_iron);

        let mut ship_coal = BTreeMap::new();
        ship_coal.insert("from".into(), FieldValue::Entity(ne_cap));
        ship_coal.insert("to".into(), FieldValue::Entity(nw_cap));
        ship_coal.insert("commodity".into(), FieldValue::Text("coal".into()));
        ship_coal.insert("qty".into(), FieldValue::Int(8));
        engine.submit_order(ne_actor, "ship_good", ship_coal);

        for _ in 0..220 {
            engine.step_n(1);
            let mats = tech_v2::local_available_materials(&engine.world, nw_cap);
            if mats.contains(&MaterialKind::Iron) && mats.contains(&MaterialKind::Coal) {
                break;
            }
        }
        let nw_mats_after = tech_v2::local_available_materials(&engine.world, nw_cap);
        assert!(
            nw_mats_after.contains(&MaterialKind::Iron) && nw_mats_after.contains(&MaterialKind::Coal),
            "expected physical shipment along built corridor from NE to deliver Iron & Coal in NW: {nw_mats_after:?}"
        );
    }

    #[test]
    fn strict_mass_conservation_extractors_deplete_seams_and_processors_consume_inputs() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v22_conservation_test", 91001, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        // Pick NE sovereign capital which has iron & coal seams and industrial workplaces
        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let ne_actor = sovereigns[1];
        let rid = engine.world.graph.actor_capital_region(ne_actor).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Ensure a staffed MineShaft (iron_ore) and staffed Foundry exist in `rid`
        let mut mine_idx = engine
            .world
            .workplaces
            .iter()
            .position(|wp| wp.region_id == rid && wp.kind == WorkplaceKind::MineShaft);
        if mine_idx.is_none() {
            let next_id = engine.world.workplaces.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            engine.world.workplaces.push(Workplace {
                id: next_id,
                name: "Test Iron Mine".into(),
                kind: WorkplaceKind::MineShaft,
                region_id: rid,
                x: ax,
                y: ay,
                owner_actor: Some(ne_actor),
                primary_skill_id: 1,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 20,
                input_item: None,
                input_stock: 0,
                output_item: "iron_ore".into(),
                output_stock: 0,
                output_per_shift: 0,
                total_produced: 0,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
            mine_idx = Some(engine.world.workplaces.len() - 1);
        }
        let mine_idx = mine_idx.unwrap();
        engine.world.workplaces[mine_idx].output_item = "iron_ore".into();
        let mine_id = engine.world.workplaces[mine_idx].id;

        let mut foundry_idx = engine
            .world
            .workplaces
            .iter()
            .position(|wp| wp.region_id == rid && wp.kind == WorkplaceKind::Foundry);
        if foundry_idx.is_none() {
            let next_id = engine.world.workplaces.iter().map(|w| w.id).max().unwrap_or(0) + 1;
            engine.world.workplaces.push(Workplace {
                id: next_id,
                name: "Test Smelter Foundry".into(),
                kind: WorkplaceKind::Foundry,
                region_id: rid,
                x: ax,
                y: ay,
                owner_actor: Some(ne_actor),
                primary_skill_id: 1,
                max_workers: 6,
                worker_ids: Vec::new(),
                wage_offer: 22,
                input_item: Some("iron_ore".into()),
                input_stock: 0,
                output_item: "iron_ingot".into(),
                output_stock: 0,
                output_per_shift: 0,
                total_produced: 0,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
            foundry_idx = Some(engine.world.workplaces.len() - 1);
        }
        let foundry_idx = foundry_idx.unwrap();
        let foundry_id = engine.world.workplaces[foundry_idx].id;
        engine.world.workplaces[mine_idx].wage_offer = 45;
        engine.world.workplaces[foundry_idx].wage_offer = 45;

        // Assign alive local citizens to both workplaces if needed
        let alive_pids: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .map(|p| p.id)
            .collect();
        assert!(alive_pids.len() >= 4, "expected at least 4 alive citizens in rid");
        for (slot, &pid) in alive_pids.iter().take(2).enumerate() {
            let target_wp = if slot == 0 { mine_id } else { foundry_id };
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                if let Some(old_wp) = p.workplace_id {
                    if let Some(owp) = engine.world.workplaces.iter_mut().find(|w| w.id == old_wp) {
                        owp.worker_ids.retain(|&w| w != pid);
                    }
                }
                p.workplace_id = Some(target_wp);
            }
            if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == target_wp) {
                if !wp.worker_ids.contains(&pid) {
                    wp.worker_ids.push(pid);
                }
            }
        }

        // Snapshot total richness of iron seams near `rid`
        let iron_richness_before: u32 = engine
            .world
            .worldmap
            .seams
            .iter()
            .filter(|s| {
                s.kind == DEPOSIT_IRON_ORE
                    && (s.x as i32 - ax as i32).pow(2) + (s.y as i32 - ay as i32).pow(2) <= 44 * 44
            })
            .map(|s| s.richness_total)
            .sum();
        assert!(iron_richness_before > 0, "expected active iron seam near NE capital");

        // 1. Step 12 ticks: MineShaft must physically deplete seam richness & increment conservation counters
        engine.step_n(12);
        let iron_richness_after: u32 = engine
            .world
            .worldmap
            .seams
            .iter()
            .filter(|s| {
                s.kind == DEPOSIT_IRON_ORE
                    && (s.x as i32 - ax as i32).pow(2) + (s.y as i32 - ay as i32).pow(2) <= 44 * 44
            })
            .map(|s| s.richness_total)
            .sum();
        assert!(
            iron_richness_after < iron_richness_before,
            "expected MineShaft extraction to physically deplete ResourceSeam richness ({iron_richness_before} -> {iron_richness_after})"
        );
        assert!(
            engine.world.global_conservation.extracted > 0,
            "expected global_conservation.extracted > 0"
        );
        assert!(
            engine.world.region_inventories[&rid].extracted_total > 0,
            "expected region extracted_total > 0"
        );

        // 2. Deplete iron seams & empty IronOre/IronIngot -> Foundry MUST stall with 0 output (never thin air!)
        for sm in &mut engine.world.worldmap.seams {
            if sm.kind == DEPOSIT_IRON_ORE
                && (sm.x as i32 - ax as i32).pow(2) + (sm.y as i32 - ay as i32).pow(2) <= 44 * 44
            {
                sm.richness_total = 0;
            }
        }
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.remove(&CommodityKind::IronOre);
            inv.stocks.remove(&CommodityKind::IronIngot);
        }
        engine.step_n(12);
        let foundry_stalled = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == foundry_id)
            .unwrap();
        assert_eq!(
            foundry_stalled.output_per_shift, 0,
            "expected Foundry without physical IronOre to produce 0 ingots"
        );
        assert_eq!(
            engine.world.region_inventories[&rid].get(CommodityKind::IronIngot),
            0,
            "expected 0 IronIngot fabricated from thin air"
        );
        assert!(
            engine.world.region_inventories[&rid]
                .stalled_workplaces
                .iter()
                .any(|s| s.contains("missing iron_ore")),
            "expected stalled_workplaces to record missing iron_ore: {:?}",
            engine.world.region_inventories[&rid].stalled_workplaces
        );

        // 3. Stock physical IronOre + Coal -> Foundry consumes BOTH inputs to smelt IronIngot
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::IronOre, 12);
            inv.stocks.insert(CommodityKind::Coal, 12);
            inv.stocks.remove(&CommodityKind::IronIngot);
        }
        // Prevent any local Workshop from eating our fresh IronIngot in the same cycle,
        // and ensure Foundry retains an alive worker even across tick-24 wage reallocation
        for wp in &mut engine.world.workplaces {
            if wp.region_id == rid && wp.kind == WorkplaceKind::Workshop {
                wp.worker_ids.clear();
            }
        }
        if engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == foundry_id)
            .unwrap()
            .worker_ids
            .is_empty()
        {
            let pid = alive_pids[1];
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                p.workplace_id = Some(foundry_id);
            }
            if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == foundry_id) {
                wp.worker_ids.push(pid);
            }
        }
        let proc_in_before = engine.world.global_conservation.processed_in;
        let proc_out_before = engine.world.global_conservation.processed_out;
        engine.step_n(12);

        let inv_after = &engine.world.region_inventories[&rid];
        let ingots = inv_after.get(CommodityKind::IronIngot);
        let ore_left = inv_after.get(CommodityKind::IronOre);
        let in_transit_ingots: u32 = engine
            .world
            .trade_convoys
            .iter()
            .filter(|c| c.origin_region_id == rid && c.commodity == CommodityKind::IronIngot)
            .map(|c| c.qty)
            .sum();
        assert!(
            ingots + in_transit_ingots > 0,
            "expected Foundry to smelt IronIngot when supplied with ore + coal"
        );
        assert_eq!(
            ore_left + ingots + in_transit_ingots,
            12,
            "expected strict mass conservation (warehouse + transit): IronOre consumed ({}) == IronIngot produced ({ingots} + {in_transit_ingots} in transit)",
            12 - ore_left
        );
        assert!(
            engine.world.global_conservation.processed_in > proc_in_before
                && engine.world.global_conservation.processed_out > proc_out_before,
            "expected global_conservation.processed_in and processed_out to increment"
        );
    }

    #[test]
    fn metal_backed_minting_requires_physical_metal_and_moves_fx() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v22_minting_test", 91002, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_rid = engine.world.graph.actor_capital_region(actor_id).unwrap();

        // 1. With 0 physical SalvageAlloy in warehouse, mint_coin MUST be rejected
        engine
            .world
            .region_inventories
            .entry(cap_rid)
            .or_default()
            .stocks
            .remove(&CommodityKind::SalvageAlloy);
        let mut bad_mint = BTreeMap::new();
        bad_mint.insert("region".into(), FieldValue::Entity(cap_rid));
        bad_mint.insert("metal".into(), FieldValue::Text("salvage_alloy".into()));
        bad_mint.insert("amount".into(), FieldValue::Int(5));
        engine.submit_order(actor_id, "mint_coin", bad_mint);
        engine.step_n(1);

        assert!(
            engine.world.minting_ledger.is_empty(),
            "expected no minting ledger entry when physical metal is absent"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_id
                    && e.payload["verb"] == "mint_coin"
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("Insufficient physical metal"))
                        .unwrap_or(false)
            }),
            "expected OrderRejected for insufficient physical metal"
        );

        // 2. Stock 10 SalvageAlloy, lower purity/FX slightly, then mint 6 units -> consumes 6 metal, mints 150 coin, boosts purity & FX
        engine
            .world
            .region_inventories
            .entry(cap_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 10);
        if let Some(curr) = engine.world.currencies.get_mut(&actor_id) {
            curr.purity = 0.72;
            curr.fx_vs_salvage = 0.68;
            curr.salvage_reserves = 100.0;
            curr.money_supply = 2400.0;
        }
        let curr_before = engine.world.currencies[&actor_id].clone();

        let mut ok_mint = BTreeMap::new();
        ok_mint.insert("region".into(), FieldValue::Entity(cap_rid));
        ok_mint.insert("metal".into(), FieldValue::Text("salvage_alloy".into()));
        ok_mint.insert("amount".into(), FieldValue::Int(6));
        engine.submit_order(actor_id, "mint_coin", ok_mint);
        engine.step_n(1);

        assert_eq!(
            engine.world.region_inventories[&cap_rid].get(CommodityKind::SalvageAlloy),
            4,
            "expected exactly 6 SalvageAlloy consumed from warehouse"
        );
        assert_eq!(engine.world.global_conservation.minted_metal, 6);
        assert_eq!(engine.world.minting_ledger.len(), 1);
        let entry = &engine.world.minting_ledger[0];
        assert_eq!(entry.metal, CommodityKind::SalvageAlloy);
        assert_eq!(entry.metal_consumed, 6);
        assert!((entry.coins_minted - 150.0).abs() < 1e-6);

        let curr_after = &engine.world.currencies[&actor_id];
        assert!(
            curr_after.treasury_coin >= curr_before.treasury_coin + 145.0,
            "expected treasury credited with ~150 minted coin"
        );
        assert!(
            curr_after.salvage_reserves > curr_before.salvage_reserves + 20.0,
            "expected salvage_reserves backed by physical minting"
        );
        assert!(curr_after.purity > curr_before.purity, "expected purity boost");
        assert!(
            curr_after.fx_vs_salvage > curr_before.fx_vs_salvage,
            "expected FX to strengthen after metal-backed minting ({} -> {})",
            curr_before.fx_vs_salvage,
            curr_after.fx_vs_salvage
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "metal_minted"
            }),
            "expected Notable metal_minted CitizenMilestone event"
        );
    }

    #[test]
    fn price_driven_import_export_convoys_settle_through_clearing_house_and_respect_embargoes() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v22_trade_clearing_test", 91003, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let reg_a = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let reg_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Establish First Contact and a physical road corridor between reg_a and reg_b
        engine.world.record_first_contact(
            actor_a,
            actor_b,
            0,
            128,
            64,
            reg_b,
            "Trade embassy contact".into(),
        );
        engine.world.record_region_discovery(actor_a, reg_b);
        engine.world.record_region_discovery(actor_b, reg_a);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            91003,
            reg_a,
            reg_b,
            RouteKind::Road,
        );
        engine.world.built_corridors.insert((reg_a, reg_b));
        engine.world.built_corridors.insert((reg_b, reg_a));

        // Give actor_b a 10% import tariff on SalvageAlloy and create a huge SalvageAlloy arbitrage (reg_a surplus -> reg_b shortage)
        let mut tariff_p = BTreeMap::new();
        tariff_p.insert("commodity".into(), FieldValue::Text("salvage_alloy".into()));
        tariff_p.insert("rate".into(), FieldValue::Float(0.10));
        engine.submit_order(actor_b, "tariff_good", tariff_p);

        {
            let inv_a = engine.world.region_inventories.entry(reg_a).or_default();
            inv_a.stocks.clear();
            inv_a.add(CommodityKind::SalvageAlloy, 80);
        }
        {
            let inv_b = engine.world.region_inventories.entry(reg_b).or_default();
            inv_b.stocks.clear();
        }

        // Step 12 ticks: market discovery + autonomous price-driven convoy dispatch
        engine.step_n(12);
        let spawned_cross = engine.world.trade_convoys.iter().any(|c| {
            c.origin_region_id == reg_a
                && c.dest_region_id == reg_b
                && c.seller_actor_id == actor_a
                && c.buyer_actor_id == actor_b
                && c.commodity == CommodityKind::SalvageAlloy
        });
        assert!(
            spawned_cross,
            "expected autonomous cross-faction SalvageAlloy convoy from reg_a to reg_b (convoys={:?})",
            engine.world.trade_convoys.len()
        );
        assert!(
            engine.world.global_conservation.in_transit > 0,
            "expected global_conservation.in_transit > 0 while convoy is on the road"
        );

        // Step until the taxed SalvageAlloy convoy arrives and settles through the bilateral ClearingHouseRecord
        let mut settled = false;
        for _ in 0..200 {
            engine.step_n(1);
            if engine.world.clearing_houses.values().any(|ch| {
                ((ch.actor_a == actor_a && ch.actor_b == actor_b)
                    || (ch.actor_a == actor_b && ch.actor_b == actor_a))
                    && ch.total_shipments >= 1
                    && ch.total_tariffs > 0.0
            }) {
                settled = true;
                break;
            }
        }
        assert!(
            settled,
            "expected cross-faction convoy to arrive and settle through bilateral clearing house"
        );
        let rec = engine
            .world
            .clearing_houses
            .values()
            .find(|ch| {
                (ch.actor_a == actor_a && ch.actor_b == actor_b)
                    || (ch.actor_a == actor_b && ch.actor_b == actor_a)
            })
            .unwrap()
            .clone();
        assert!(rec.gross_a_to_b + rec.gross_b_to_a > 0.0);
        assert!(rec.total_tariffs > 0.0, "expected customs tariffs recorded in clearing house");
        assert!(
            engine.world.region_inventories[&reg_b].imported_total > 0,
            "expected destination imported_total > 0"
        );
        let trade_vol = engine
            .world
            .truth
            .get_measured(reg_a, "trade.volume")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        assert!(trade_vol > 0.0, "expected published trade.volume > 0");

        // Part 2: Impose full embargo from actor_a on actor_b -> ZERO new convoys between them!
        let mut emb_p = BTreeMap::new();
        emb_p.insert("target".into(), FieldValue::Entity(actor_b));
        emb_p.insert("commodity".into(), FieldValue::Text("all".into()));
        engine.submit_order(actor_a, "embargo", emb_p);
        engine.step_n(1);

        // Clear any pre-existing convoys on that corridor, re-stock Coal arbitrage, and step 24 ticks
        let dropped_qty: u64 = engine
            .world
            .trade_convoys
            .iter()
            .filter(|c| {
                (c.seller_actor_id == actor_a && c.buyer_actor_id == actor_b)
                    || (c.seller_actor_id == actor_b && c.buyer_actor_id == actor_a)
            })
            .map(|c| c.qty as u64)
            .sum();
        engine.world.trade_convoys.retain(|c| {
            !((c.seller_actor_id == actor_a && c.buyer_actor_id == actor_b)
                || (c.seller_actor_id == actor_b && c.buyer_actor_id == actor_a))
        });
        engine.world.global_conservation.in_transit = engine
            .world
            .global_conservation
            .in_transit
            .saturating_sub(dropped_qty);

        engine
            .world
            .region_inventories
            .entry(reg_a)
            .or_default()
            .stocks
            .insert(CommodityKind::Coal, 90);
        engine
            .world
            .region_inventories
            .entry(reg_b)
            .or_default()
            .stocks
            .remove(&CommodityKind::Coal);

        engine.step_n(24);
        let embargo_violated = engine.world.trade_convoys.iter().any(|c| {
            (c.seller_actor_id == actor_a && c.buyer_actor_id == actor_b)
                || (c.seller_actor_id == actor_b && c.buyer_actor_id == actor_a)
        });
        assert!(
            !embargo_violated,
            "expected embargo to completely block autonomous cross-faction convoys"
        );
    }

    #[test]
    fn physical_fuel_and_tool_sinks_stall_machines_when_supply_cut_off() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v22_sinks_test", 91004, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_capital_region(actor_id).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Prototype steam_piston in rid so a local workplace gets active Steam tech
        grant_test_tech_prereqs(
            &mut engine.world,
            rid,
            &[DEPOSIT_COAL_SEAM, DEPOSIT_IRON_ORE],
            &[("metal_smelting", 56), ("kiln_firing", 48)],
        );
        let mut steam_p = BTreeMap::new();
        steam_p.insert("region".into(), FieldValue::Entity(rid));
        steam_p.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        engine.submit_order(actor_id, "prototype", steam_p);
        engine.step_n(1);

        let steam_wp_id = engine
            .world
            .workplaces
            .iter()
            .find(|wp| {
                wp.region_id == rid
                    && wp
                        .active_tech_name
                        .as_deref()
                        .map(|t| t.to_ascii_lowercase().contains("steam"))
                        .unwrap_or(false)
            })
            .map(|wp| wp.id)
            .expect("expected steam-upgraded workplace in rid");

        // Ensure the steam workplace has an alive worker
        if engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == steam_wp_id)
            .unwrap()
            .worker_ids
            .is_empty()
        {
            let pid = engine
                .world
                .people
                .iter()
                .find(|p| p.alive && p.region_id == rid)
                .map(|p| p.id)
                .expect("expected alive citizen");
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                p.workplace_id = Some(steam_wp_id);
            }
            if let Some(wp) = engine
                .world
                .workplaces
                .iter_mut()
                .find(|w| w.id == steam_wp_id)
            {
                wp.worker_ids.push(pid);
            }
        }

        // Prevent local Coal extraction / Timber logging from refilling fuel during our sink test
        for sm in &mut engine.world.worldmap.seams {
            if sm.kind == DEPOSIT_COAL_SEAM
                && (sm.x as i32 - ax as i32).pow(2) + (sm.y as i32 - ay as i32).pow(2) <= 44 * 44
            {
                sm.richness_total = 0;
            }
        }
        for wp in &mut engine.world.workplaces {
            if wp.region_id == rid
                && wp.id != steam_wp_id
                && matches!(wp.kind, WorkplaceKind::Sawmill | WorkplaceKind::Workshop)
            {
                wp.worker_ids.clear();
            }
        }

        // Part 1: Stock Coal + Tools (with 0 IronIngot/Timber so no Tools are crafted) ->
        // stepping to next 12-tick cycle physically burns Coal & wears Tools
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Coal, 10);
            inv.stocks.insert(CommodityKind::Tools, 10);
            inv.stocks.insert(CommodityKind::IronOre, 20);
            inv.stocks.remove(&CommodityKind::IronIngot);
            inv.stocks.remove(&CommodityKind::Timber);
        }
        let sunk_before = engine.world.global_conservation.sunk_consumed;
        let rem = 12 - (engine.world.tick % 12);
        engine.step_n(rem);

        assert!(
            engine.world.region_inventories[&rid].get(CommodityKind::Coal) < 10,
            "expected steam machine to physically burn Coal from warehouse"
        );
        assert!(
            engine.world.region_inventories[&rid].get(CommodityKind::Tools) < 10,
            "expected industrial workplaces to physically wear Tools from warehouse"
        );
        assert!(
            engine.world.global_conservation.sunk_consumed > sunk_before,
            "expected global_conservation.sunk_consumed to rise from real fuel & tool sinks"
        );

        // Part 2: Cut off Coal, Timber, and Tools completely (including sister towns/convoys so
        // no domestic merchant rescues the steam engine before the next 12-tick cycle)
        for inv in engine.world.region_inventories.values_mut() {
            inv.stocks.remove(&CommodityKind::Coal);
            inv.stocks.remove(&CommodityKind::Timber);
            inv.stocks.remove(&CommodityKind::Tools);
        }
        engine.world.trade_convoys.retain(|c| {
            !matches!(
                c.commodity,
                CommodityKind::Coal | CommodityKind::Timber | CommodityKind::Tools
            )
        });
        engine.step_n(12);

        let stalls = &engine.world.region_inventories[&rid].stalled_workplaces;
        assert!(
            stalls.iter().any(|s| s.contains("fuel starved")),
            "expected fuel-starved machine stall recorded in stalled_workplaces: {stalls:?}"
        );
        assert!(
            stalls.iter().any(|s| s.contains("0 tools")),
            "expected 0-tools regional penalty recorded in stalled_workplaces: {stalls:?}"
        );
        let steam_wp = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == steam_wp_id)
            .unwrap();
        assert!(
            steam_wp.recent_log.iter().any(|l| l.contains("fuel starved")),
            "expected fuel starved entry in steam workplace recent_log: {:?}",
            steam_wp.recent_log
        );
    }

    #[test]
    fn commodity_futures_settle_pnl_on_spot_price_squeeze() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v22_futures_test", 91005, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        engine.step_n(1);

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_capital_region(actor_id).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Seed abundant Coal so initial spot price is low, then refresh commodity markets
        engine
            .world
            .region_inventories
            .entry(rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Coal, 60);
        trade_v2::refresh_commodity_markets(&mut engine.world);
        let initial_spot = engine.world.commodity_markets[&rid][&CommodityKind::Coal].spot_price;
        let treasury_before = engine.world.currencies[&actor_id].treasury_coin;

        // Open a LONG futures contract on Coal (qty=50, maturity=24 ticks)
        let mut fut_p = BTreeMap::new();
        fut_p.insert("side".into(), FieldValue::Text("long".into()));
        fut_p.insert("region".into(), FieldValue::Entity(rid));
        fut_p.insert("commodity".into(), FieldValue::Text("coal".into()));
        fut_p.insert("qty".into(), FieldValue::Int(50));
        fut_p.insert("maturity".into(), FieldValue::Int(24));
        engine.submit_order(actor_id, "future", fut_p);
        engine.step_n(1);

        let contract_id = engine
            .world
            .futures_contracts
            .iter()
            .find(|f| f.actor_id == actor_id && !f.is_speculative_npc && !f.settled)
            .map(|f| f.id)
            .expect("expected active sovereign LONG Coal futures contract");

        // Trigger a physical Coal supply squeeze (drain warehouse to 1 & deplete local coal seams)
        for sm in &mut engine.world.worldmap.seams {
            if sm.kind == DEPOSIT_COAL_SEAM
                && (sm.x as i32 - ax as i32).pow(2) + (sm.y as i32 - ay as i32).pow(2) <= 44 * 44
            {
                sm.richness_total = 0;
            }
        }
        engine
            .world
            .region_inventories
            .entry(rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Coal, 1);

        // Step 24 ticks past market refresh and contract maturity
        engine.step_n(24);

        let squeezed_spot = engine.world.commodity_markets[&rid][&CommodityKind::Coal].spot_price;
        assert!(
            squeezed_spot > initial_spot * 2.0,
            "expected Coal spot price to surge on supply squeeze ({initial_spot:.2} -> {squeezed_spot:.2})"
        );

        let settled_fc = engine
            .world
            .futures_contracts
            .iter()
            .find(|f| f.id == contract_id)
            .expect("expected futures contract retained after settlement");
        assert!(settled_fc.settled, "expected futures contract to settle at maturity");
        assert!(
            settled_fc.settlement_pnl >= 75.0,
            "expected large positive LONG settlement PnL on Coal squeeze, got {:.2}",
            settled_fc.settlement_pnl
        );
        assert!(
            engine.world.currencies[&actor_id].treasury_coin > treasury_before + 70.0,
            "expected sovereign treasury credited with futures settlement profit"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "futures_settled"
            }),
            "expected Notable futures_settled CitizenMilestone event"
        );
    }

    #[test]
    fn v23_monetary_conservation_insolvent_buyer_cannot_mint_thin_air_coin() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v23_monetary_cons", 92301, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let seller_actor = sovereigns[0];
        let buyer_actor = sovereigns[1];
        let seller_reg = engine.world.graph.actor_capital_region(seller_actor).unwrap();
        let buyer_reg = engine.world.graph.actor_capital_region(buyer_actor).unwrap();

        // Establish contact & corridor between seller_reg and buyer_reg
        engine.world.record_first_contact(
            seller_actor,
            buyer_actor,
            0,
            128,
            64,
            buyer_reg,
            "Monetary conservation contact".into(),
        );
        engine.world.record_region_discovery(seller_actor, buyer_reg);
        engine.world.record_region_discovery(buyer_actor, seller_reg);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92301,
            seller_reg,
            buyer_reg,
            RouteKind::Road,
        );
        engine.world.built_corridors.insert((seller_reg, buyer_reg));
        engine.world.built_corridors.insert((buyer_reg, seller_reg));

        // Zero taxes & deactivate armies so only trade settlement moves treasuries
        for &rid in engine.world.graph.regions.keys().copied().collect::<Vec<_>>().iter() {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        for army in engine.world.graph.armies.values_mut() {
            army.active = false;
        }
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        // Part A: Buyer treasury < 25.0 blocks autonomous cross-faction convoy dispatch
        if let Some(c) = engine.world.currencies.get_mut(&buyer_actor) {
            c.treasury_coin = 10.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&seller_actor) {
            c.treasury_coin = 500.0;
        }
        for &rid in &engine.world.graph.actor_regions(seller_actor) {
            engine
                .world
                .region_inventories
                .entry(rid)
                .or_default()
                .stocks
                .remove(&CommodityKind::SalvageAlloy);
        }
        engine
            .world
            .region_inventories
            .entry(seller_reg)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 80);
        engine
            .world
            .region_inventories
            .entry(buyer_reg)
            .or_default()
            .stocks
            .clear();

        engine.step_n(12);
        let auto_to_insolvent = engine.world.trade_convoys.iter().any(|c| {
            !c.is_state_caravan
                && c.seller_actor_id == seller_actor
                && c.buyer_actor_id == buyer_actor
        });
        assert!(
            !auto_to_insolvent,
            "expected buyer solvency gate (< 25 coin) to skip autonomous cross-faction convoys"
        );

        // Part B: 3-arg state ship_good (omitting 'from') auto-picks seller_reg and strictly conserves coin on arrival
        let mut tariff_p = BTreeMap::new();
        tariff_p.insert("commodity".into(), FieldValue::Text("salvage_alloy".into()));
        tariff_p.insert("rate".into(), FieldValue::Float(0.20));
        engine.submit_order(buyer_actor, "tariff_good", tariff_p);

        if let Some(c) = engine.world.currencies.get_mut(&buyer_actor) {
            c.treasury_coin = 12.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&seller_actor) {
            c.treasury_coin = 500.0;
        }
        let mut ship_p = BTreeMap::new();
        ship_p.insert("to".into(), FieldValue::Entity(buyer_reg));
        ship_p.insert("commodity".into(), FieldValue::Text("salvage_alloy".into()));
        ship_p.insert("qty".into(), FieldValue::Int(10));
        engine.submit_order(seller_actor, "ship_good", ship_p);
        engine.step_n(1);

        assert!(
            engine.world.trade_convoys.iter().any(|c| {
                c.is_state_caravan
                    && c.origin_region_id == seller_reg
                    && c.dest_region_id == buyer_reg
                    && c.commodity == CommodityKind::SalvageAlloy
            }),
            "expected 3-arg ship_good to auto-pick owned region with highest SalvageAlloy stock"
        );

        // Advance until the state SalvageAlloy caravan is 1 step from arriving, then pin treasuries
        // to prove exact single-tick monetary conservation when the buyer is insolvent (< gross).
        let mut arrived = false;
        let mut buyer_before = 0.0;
        let mut seller_before = 0.0;
        for _ in 0..220 {
            let arriving_next = engine.world.trade_convoys.iter().any(|c| {
                c.is_state_caravan
                    && c.origin_region_id == seller_reg
                    && c.dest_region_id == buyer_reg
                    && c.route_idx + c.mode.tiles_per_tick().max(1)
                        >= c.route_tiles.len().saturating_sub(1)
            });
            if arriving_next {
                if let Some(c) = engine.world.currencies.get_mut(&buyer_actor) {
                    c.treasury_coin = 12.0;
                }
                if let Some(c) = engine.world.currencies.get_mut(&seller_actor) {
                    c.treasury_coin = 500.0;
                }
                buyer_before = engine.world.currencies[&buyer_actor].treasury_coin;
                seller_before = engine.world.currencies[&seller_actor].treasury_coin;
                engine.step_n(1);
                arrived = true;
                break;
            }
            engine.step_n(1);
        }
        assert!(arrived, "expected state SalvageAlloy caravan to arrive and settle");
        let sum_before = buyer_before + seller_before;

        let buyer_after = engine.world.currencies[&buyer_actor].treasury_coin;
        let seller_after = engine.world.currencies[&seller_actor].treasury_coin;
        let sum_after = buyer_after + seller_after;
        assert!(
            (sum_after - sum_before).abs() < 0.05,
            "expected strict monetary conservation across settlement: before={sum_before:.2}, after={sum_after:.2}"
        );
        assert!(
            seller_after <= seller_before + buyer_before + 0.05,
            "seller must never receive more coin than buyer held (seller {seller_before:.2} -> {seller_after:.2}, buyer_before={buyer_before:.2})"
        );
        let ch = engine
            .world
            .clearing_houses
            .values()
            .find(|c| {
                (c.actor_a == seller_actor && c.actor_b == buyer_actor)
                    || (c.actor_a == buyer_actor && c.actor_b == seller_actor)
            })
            .unwrap();
        assert!(
            ch.gross_a_to_b + ch.gross_b_to_a > 50.0,
            "expected full gross trade value recorded in clearing house for BoP FX arrears (got {:.2})",
            ch.gross_a_to_b + ch.gross_b_to_a
        );

        // Part C: Closed economy preserves metal-backed salvage_reserves and BoP FX > 2.0 without v1 snap-back
        if let Some(c) = engine.world.currencies.get_mut(&seller_actor) {
            c.salvage_reserves = 900.0;
            c.money_supply = 2400.0;
            c.purity = 1.0;
            c.fx_vs_salvage = 2.50;
        }
        engine.step_n(25);
        let c_after = &engine.world.currencies[&seller_actor];
        assert!(
            c_after.salvage_reserves >= 899.0,
            "expected closed-economy salvage_reserves preserved (got {:.2})",
            c_after.salvage_reserves
        );
        assert!(
            c_after.fx_vs_salvage > 2.0,
            "expected BoP FX > 2.0 without v1 2.0 cap snap-back (got {:.2})",
            c_after.fx_vs_salvage
        );
    }

    #[test]
    fn v23_bakery_grain_reserve_bread_cap_and_workshop_salvage_reclamation() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v23_proc_buffers", 92302, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let rid = engine
            .world
            .graph
            .regions
            .keys()
            .copied()
            .find(|&r| {
                engine
                    .world
                    .workplaces
                    .iter()
                    .any(|w| w.region_id == r && w.kind == WorkplaceKind::Bakery)
                    && engine
                        .world
                        .workplaces
                        .iter()
                        .any(|w| w.region_id == r && w.kind == WorkplaceKind::Workshop)
            })
            .expect("expected region with both Bakery and Workshop");

        // Isolate this region from convoys and competing workplaces
        engine.world.worldmap.corridors.clear();
        engine.world.built_corridors.clear();
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        let bakery_id = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.region_id == rid && w.kind == WorkplaceKind::Bakery)
            .unwrap()
            .id;
        let workshop_id = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.region_id == rid && w.kind == WorkplaceKind::Workshop)
            .unwrap()
            .id;

        for wp in &mut engine.world.workplaces {
            if wp.region_id == rid && wp.id != bakery_id && wp.id != workshop_id {
                wp.worker_ids.clear();
                wp.wage_offer = 8;
            }
        }
        let alive_pids: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .map(|p| p.id)
            .collect();
        assert!(alive_pids.len() >= 2);
        for (slot, target_wp) in [(0usize, bakery_id), (1usize, workshop_id)] {
            let pid = alive_pids[slot];
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                p.workplace_id = Some(target_wp);
            }
            if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == target_wp) {
                wp.worker_ids = vec![pid];
                wp.wage_offer = 45;
            }
        }

        // 1. Bakery preserves 20-unit Grain reserve whenever Bread >= 20
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.clear();
            inv.add(CommodityKind::Grain, 26);
            inv.add(CommodityKind::Bread, 25);
        }
        engine.step_n(12);
        assert!(
            engine.world.region_inventories[&rid].get(CommodityKind::Grain) >= 20,
            "expected Bakery to preserve >= 20 Grain reserve when Bread >= 20 (left={})",
            engine.world.region_inventories[&rid].get(CommodityKind::Grain)
        );

        // 2. Bakery skips baking once Bread >= 350
        let prod_before_cap = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == bakery_id)
            .unwrap()
            .total_produced;
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Grain, 100);
            inv.stocks.insert(CommodityKind::Bread, 360);
        }
        engine.step_n(12);
        let prod_after_cap = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == bakery_id)
            .unwrap()
            .total_produced;
        assert_eq!(
            prod_after_cap, prod_before_cap,
            "expected Bakery to stop baking when Bread >= 350"
        );
        assert_eq!(
            engine.world.region_inventories[&rid].get(CommodityKind::Grain),
            100,
            "expected zero Grain consumed while Bakery warehouse is capped at 350+ Bread"
        );

        // 3. Workshop reclaims SalvageAlloy -> IronIngot when IronIngot==0 && IronOre==0
        if let Some(wp) = engine
            .world
            .workplaces
            .iter_mut()
            .find(|w| w.id == workshop_id)
        {
            if wp.worker_ids.is_empty() {
                let pid = alive_pids[1];
                wp.worker_ids.push(pid);
                if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                    p.workplace_id = Some(workshop_id);
                }
            }
        }
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.remove(&CommodityKind::CopperOre);
            inv.stocks.remove(&CommodityKind::IronOre);
            inv.stocks.remove(&CommodityKind::IronIngot);
            inv.stocks.remove(&CommodityKind::Timber);
            inv.stocks.insert(CommodityKind::SalvageAlloy, 10);
            inv.stocks.insert(CommodityKind::Coal, 6);
            inv.stocks.insert(CommodityKind::Tools, 10);
        }
        let proc_in_before = engine.world.global_conservation.processed_in;
        let proc_out_before = engine.world.global_conservation.processed_out;
        engine.step_n(12);

        let inv_after = &engine.world.region_inventories[&rid];
        let ingots = inv_after.get(CommodityKind::IronIngot);
        let salvage_left = inv_after.get(CommodityKind::SalvageAlloy);
        assert!(
            ingots > 0,
            "expected Workshop to reclaim IronIngot from SalvageAlloy (ingots={ingots}, salvage_left={salvage_left})"
        );
        assert_eq!(
            salvage_left + ingots,
            10,
            "expected 1:1 mass conservation in salvage reclamation ({salvage_left} + {ingots} == 10)"
        );
        assert!(
            engine.world.global_conservation.processed_in > proc_in_before
                && engine.world.global_conservation.processed_out > proc_out_before,
            "expected conservation counters updated for salvage reclamation"
        );
    }

    #[test]
    fn v23_deep_prospect_diminishing_strata_and_cap() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v23_prospect", 92303, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_capital_region(actor_id).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Pick one seam within 44 tiles and drain it to 0 so `prospect` deterministically targets it
        let target_seam_id = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| {
                let dx = s.x as i32 - ax as i32;
                let dy = s.y as i32 - ay as i32;
                dx * dx + dy * dy <= 44 * 44
            })
            .map(|s| s.id)
            .expect("expected at least one seam within 44 tiles of capital");
        for sm in &mut engine.world.worldmap.seams {
            if sm.id == target_seam_id {
                sm.richness_total = 0;
                sm.deep_prospects = 0;
            }
        }
        // Clear local extractor workers so richness numbers remain exact across ticks
        for wp in &mut engine.world.workplaces {
            if wp.region_id == rid {
                wp.worker_ids.clear();
            }
        }
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Tools, 20);
            inv.stocks.insert(CommodityKind::Timber, 40);
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_id) {
            c.treasury_coin = 500.0;
        }

        let sunk_before = engine.world.global_conservation.sunk_consumed;
        for (expected_depth, expected_total) in [(1u8, 1800u32), (2u8, 3000u32), (3u8, 3800u32)] {
            let mut p = BTreeMap::new();
            p.insert("region".into(), FieldValue::Entity(rid));
            engine.submit_order(actor_id, "prospect", p);
            engine.step_n(1);

            let sm = engine
                .world
                .worldmap
                .seams
                .iter()
                .find(|s| s.id == target_seam_id)
                .unwrap();
            assert_eq!(sm.deep_prospects, expected_depth);
            assert_eq!(
                sm.richness_total, expected_total,
                "expected diminishing deep strata at depth {expected_depth}"
            );
        }
        assert!(
            engine.world.global_conservation.sunk_consumed >= sunk_before + 9,
            "expected physical Tools + Timber (3x [1 Tools + 2 Timber]) consumed in sunk_consumed"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "deep_strata_found"
            }),
            "expected Notable deep_strata_found milestone event"
        );

        // Cap all remaining seams within 44 tiles and verify 4th prospect is rejected
        for sm in &mut engine.world.worldmap.seams {
            let dx = sm.x as i32 - ax as i32;
            let dy = sm.y as i32 - ay as i32;
            if dx * dx + dy * dy <= 44 * 44 {
                sm.deep_prospects = 3;
            }
        }
        let mut p4 = BTreeMap::new();
        p4.insert("region".into(), FieldValue::Entity(rid));
        engine.submit_order(actor_id, "prospect", p4);
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_id
                    && e.payload["verb"] == "prospect"
                    && e.payload["reason"]
                        .as_str()
                        .map(|r| r.contains("max 3 deep shafts"))
                        .unwrap_or(false)
            }),
            "expected prospect rejected once nearby seams reach 3 deep shafts"
        );
    }

    #[test]
    fn v23_claim_wilderness_seam_extracts_and_rival_levy_seizes_control() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v23_claim_seam", 92304, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let reg_a = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let reg_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Pick a central wilderness seam far from corner capitals
        let (seam_id, sx, sy, seam_kind) = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| (95..=165).contains(&s.x) && (95..=165).contains(&s.y) && s.richness_total > 100)
            .map(|s| (s.id, s.x, s.y, s.kind))
            .expect("expected central wilderness seam");

        // Ensure actor_a can reach the seam via an active scout party and has Timber + Coin
        for &rid in &engine.world.graph.actor_regions(actor_a) {
            engine
                .world
                .region_inventories
                .entry(rid)
                .or_default()
                .stocks
                .insert(CommodityKind::Timber, 20);
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_a) {
            c.treasury_coin = 300.0;
        }
        engine.world.scout_parties.push(ScoutParty {
            id: 99,
            actor_id: actor_a,
            origin_region_id: reg_a,
            x: sx as f32,
            y: sy as f32,
            target_x: sx,
            target_y: sy,
            status: "exploring".into(),
            ticks_active: 1,
            discoveries: Vec::new(),
        });

        let mut claim_p = BTreeMap::new();
        claim_p.insert("seam_id".into(), FieldValue::Int(seam_id as i64));
        engine.submit_order(actor_a, "claim_seam", claim_p);
        engine.step_n(1);

        let claimed_sm = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == seam_id)
            .unwrap()
            .clone();
        assert_eq!(claimed_sm.claimed_by_actor, Some(actor_a));
        assert!(claimed_sm.claimed_region.is_some());
        let expected_struct = if seam_kind == DEPOSIT_CRUDE_OIL_SEEP {
            STRUCT_OIL_DERRICK
        } else {
            STRUCT_MINE_SHAFT
        };
        assert_eq!(engine.world.worldmap.get_structure(sx, sy), expected_struct);
        assert_eq!(engine.world.worldmap.get_owner_actor(sx, sy), actor_a.0 as u16);

        // Step to next 12-tick cycle: claimed seam extracts 4 units and depletes richness
        let richness_before = claimed_sm.richness_total;
        let extracted_before = engine.world.global_conservation.extracted;
        let rem = 12 - (engine.world.tick % 12);
        engine.step_n(rem);
        let richness_after = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == seam_id)
            .unwrap()
            .richness_total;
        assert!(
            richness_after < richness_before,
            "expected claimed wilderness seam to extract and deplete ({richness_before} -> {richness_after})"
        );
        assert!(engine.world.global_conservation.extracted > extracted_before);

        // Rival actor_b cannot claim_seam without a nearby CitizenLevy
        for &rid in &engine.world.graph.actor_regions(actor_b) {
            engine
                .world
                .region_inventories
                .entry(rid)
                .or_default()
                .stocks
                .insert(CommodityKind::Timber, 20);
        }
        let mut rival_claim = BTreeMap::new();
        rival_claim.insert("seam_id".into(), FieldValue::Int(seam_id as i64));
        engine.submit_order(actor_b, "claim_seam", rival_claim);
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_b
                    && e.payload["verb"] == "claim_seam"
            }),
            "expected rival claim_seam rejected without nearby CitizenLevy"
        );

        // Raise a CitizenLevy for actor_b and position it within 6 tiles of the seam -> automatic seizure!
        let mut levy_p = BTreeMap::new();
        levy_p.insert("region".into(), FieldValue::Entity(reg_b));
        levy_p.insert("count".into(), FieldValue::Int(4));
        engine.submit_order(actor_b, "raise_levy", levy_p);
        engine.step_n(1);

        let levy = engine
            .world
            .levies
            .iter_mut()
            .find(|lv| lv.actor_id == actor_b && lv.status != LevyStatus::Demobilized)
            .expect("expected active levy for actor_b");
        levy.x = sx as f32 + 2.0;
        levy.y = sy as f32;
        levy.status = LevyStatus::HoldingChokepoint;
        levy.route_tiles = vec![(sx.saturating_add(2), sy)];
        levy.route_idx = 0;

        engine.step_n(1);
        let seized_sm = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == seam_id)
            .unwrap();
        assert_eq!(
            seized_sm.claimed_by_actor,
            Some(actor_b),
            "expected rival CitizenLevy within 6 tiles to seize wilderness seam"
        );
        assert_eq!(engine.world.worldmap.get_owner_actor(sx, sy), actor_b.0 as u16);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "seam_seized"
            }),
            "expected Notable seam_seized milestone event"
        );
    }

    #[test]
    fn v23_archive_write_resolves_owned_region_or_archive_id_and_rejects_rival() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v23_archive_fix", 92305, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];

        let arc_a = engine
            .world
            .graph
            .archives
            .values()
            .find(|a| {
                engine
                    .world
                    .graph
                    .region_controller
                    .get(&a.region_id)
                    .copied()
                    .flatten()
                    == Some(actor_a)
            })
            .cloned()
            .expect("expected archive owned by actor_a");
        let arc_b = engine
            .world
            .graph
            .archives
            .values()
            .find(|a| {
                engine
                    .world
                    .graph
                    .region_controller
                    .get(&a.region_id)
                    .copied()
                    .flatten()
                    == Some(actor_b)
            })
            .cloned()
            .expect("expected archive owned by actor_b");

        // 1. Write by owned RegionId
        let mut p_reg = BTreeMap::new();
        p_reg.insert("site".into(), FieldValue::Entity(arc_a.region_id));
        p_reg.insert("entry_id".into(), FieldValue::Text("by_region".into()));
        p_reg.insert("title".into(), FieldValue::Text("Region Ledger".into()));
        p_reg.insert("body".into(), FieldValue::Text("Recorded via region id".into()));
        engine.submit_order(actor_a, "archive_write", p_reg);

        // 2. Write by owned ArchiveId
        let mut p_arc = BTreeMap::new();
        p_arc.insert("site".into(), FieldValue::Entity(arc_a.id));
        p_arc.insert("entry_id".into(), FieldValue::Text("by_archive".into()));
        p_arc.insert("title".into(), FieldValue::Text("Archive Ledger".into()));
        p_arc.insert("body".into(), FieldValue::Text("Recorded via archive id".into()));
        engine.submit_order(actor_a, "archive_write", p_arc);

        // 3. Write omitting site (auto-resolves to capital/owned archive)
        let mut p_def = BTreeMap::new();
        p_def.insert("entry_id".into(), FieldValue::Text("by_default".into()));
        p_def.insert("title".into(), FieldValue::Text("Capital Ledger".into()));
        p_def.insert("body".into(), FieldValue::Text("Recorded via default capital".into()));
        engine.submit_order(actor_a, "archive_write", p_def);

        engine.step_n(1);

        let stored_a = &engine.world.graph.archives[&arc_a.id];
        assert!(
            stored_a.entries.contains_key("by_region"),
            "expected archive_write with owned RegionId to succeed"
        );
        assert!(
            stored_a.entries.contains_key("by_archive"),
            "expected archive_write with owned ArchiveId to succeed"
        );
        assert!(
            engine
                .world
                .graph
                .archives
                .values()
                .any(|a| a.entries.contains_key("by_default")),
            "expected archive_write without site param to succeed on owned capital archive"
        );

        // 4. Reject rival RegionId, ArchiveId, and SiteId
        let hist_before = engine.bus.history.len();
        for (eid, label) in [
            (arc_b.region_id, "rival_reg"),
            (arc_b.id, "rival_arc"),
            (arc_b.site_id, "rival_site"),
        ] {
            let mut p_bad = BTreeMap::new();
            p_bad.insert("site".into(), FieldValue::Entity(eid));
            p_bad.insert("entry_id".into(), FieldValue::Text(label.into()));
            p_bad.insert("body".into(), FieldValue::Text("Unauthorized".into()));
            engine.submit_order(actor_a, "archive_write", p_bad);
        }
        engine.step_n(1);

        let rejected_cnt = engine.bus.history[hist_before..]
            .iter()
            .filter(|e| {
                e.kind == EventKind::OrderRejected
                    && e.primary_entity == actor_a
                    && e.payload["verb"] == "archive_write"
            })
            .count();
        assert_eq!(
            rejected_cnt, 3,
            "expected all 3 rival archive_write attempts (region/archive/site) to be rejected"
        );
        let stored_b = &engine.world.graph.archives[&arc_b.id];
        assert!(!stored_b.entries.contains_key("rival_reg"));
        assert!(!stored_b.entries.contains_key("rival_arc"));
        assert!(!stored_b.entries.contains_key("rival_site"));
    }

    #[test]
    fn v24a_land_claim_overlapping_border_dispute_and_levy_seizure() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24a_land_claim", 92401, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2);
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let cap_a = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let cap_b = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Give both actors coin and first contact so central wilderness claims are reachable
        if let Some(c) = engine.world.currencies.get_mut(&actor_a) {
            c.treasury_coin = 300.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_b) {
            c.treasury_coin = 300.0;
        }
        engine.world.record_first_contact(
            actor_a,
            actor_b,
            0,
            128,
            124,
            cap_b,
            "Frontier claim contact".into(),
        );
        // Clear any existing overlapping claims near center
        engine.world.land_claims.retain(|c| {
            let dx = c.x as i32 - 128;
            let dy = c.y as i32 - 124;
            dx * dx + dy * dy > 45 * 45
        });
        engine.world.border_disputes.clear();

        // 1. Actor A claims (124, 124) radius 16
        let mut claim_a = BTreeMap::new();
        claim_a.insert("x".into(), FieldValue::Int(124));
        claim_a.insert("y".into(), FieldValue::Int(124));
        claim_a.insert("radius".into(), FieldValue::Int(16));
        claim_a.insert("name".into(), FieldValue::Text("Ironfork Claim".into()));
        engine.submit_order(actor_a, "claim_land", claim_a);
        engine.step_n(1);

        let ca_id = engine
            .world
            .land_claims
            .iter()
            .find(|c| c.actor_id == actor_a && c.name == "Ironfork Claim")
            .map(|c| c.id)
            .expect("expected Ironfork Claim to be created");
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "land_claimed"
            }),
            "expected Notable land_claimed milestone"
        );

        // 2. Actor B claims overlapping (136, 124) radius 16 -> opens BorderDispute!
        let mut claim_b = BTreeMap::new();
        claim_b.insert("x".into(), FieldValue::Int(136));
        claim_b.insert("y".into(), FieldValue::Int(124));
        claim_b.insert("radius".into(), FieldValue::Int(16));
        claim_b.insert("name".into(), FieldValue::Text("Ashridge Claim".into()));
        engine.submit_order(actor_b, "claim_land", claim_b);
        engine.step_n(1);

        let dispute = engine
            .world
            .border_disputes
            .iter()
            .find(|d| {
                (d.actor_a == actor_a && d.actor_b == actor_b)
                    || (d.actor_a == actor_b && d.actor_b == actor_a)
            })
            .cloned()
            .expect("expected overlapping rival claims to open a BorderDispute");
        assert!(dispute.overlap_tiles > 0);
        assert_eq!(dispute.tension_bonus, 18);

        let ca = engine.world.land_claims.iter().find(|c| c.id == ca_id).unwrap();
        assert!(ca.is_contested);
        assert_eq!(ca.contested_by, Some(actor_b));
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "border_dispute_opened"
            }),
            "expected Notable border_dispute_opened milestone"
        );

        // Verify tension_score reflects border dispute (+18)
        let cur_tick = engine.world.tick;
        conflict_v2::update_ideologies(&mut engine.world, cur_tick);
        assert!(
            engine.world.region_ideologies[&cap_a].tension_score >= 18,
            "expected active border dispute to raise regional tension"
        );

        // 3. Actor B raises a levy and marches within 8 tiles of (124, 124) -> seizes Ironfork Claim!
        let mut levy_p = BTreeMap::new();
        levy_p.insert("region".into(), FieldValue::Entity(cap_b));
        levy_p.insert("count".into(), FieldValue::Int(4));
        engine.submit_order(actor_b, "raise_levy", levy_p);
        engine.step_n(1);

        let levy = engine
            .world
            .levies
            .iter_mut()
            .find(|lv| lv.actor_id == actor_b && lv.status != LevyStatus::Demobilized)
            .expect("expected active levy for actor_b");
        levy.x = 126.0;
        levy.y = 124.0;
        levy.status = LevyStatus::HoldingChokepoint;
        levy.route_tiles = vec![(126, 124)];
        levy.route_idx = 0;

        engine.step_n(1);

        let seized = engine.world.land_claims.iter().find(|c| c.id == ca_id).unwrap();
        assert_eq!(
            seized.actor_id, actor_b,
            "expected rival levy within 8 tiles to seize Ironfork Claim"
        );
        assert!(!seized.is_contested);
        assert_eq!(seized.contested_by, None);
        assert!(
            engine
                .world
                .border_disputes
                .iter()
                .all(|d| d.claim_a_id != ca_id && d.claim_b_id != ca_id),
            "expected border dispute resolved after claim seizure"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "claim_seized"
            }),
            "expected Notable claim_seized milestone"
        );
    }

    #[test]
    fn v24a_land_rights_tenure_updates_ideology_and_output() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24a_land_rights", 92402, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_a = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_a = engine.world.graph.actor_capital_region(actor_a).unwrap();

        // Step 1 tick to seed initial region_ideologies
        engine.step_n(1);
        let prof_before = engine.world.region_ideologies[&cap_a].profile;

        // 1. Enact GuildCharter -> commons_vs_guild +12, ecology_vs_industry +6
        let mut p_guild = BTreeMap::new();
        p_guild.insert("region".into(), FieldValue::Entity(cap_a));
        p_guild.insert("tenure".into(), FieldValue::Text("guild_charter".into()));
        engine.submit_order(actor_a, "land_rights", p_guild);
        engine.step_n(1);

        assert_eq!(
            engine.world.region_tenure.get(&cap_a).copied(),
            Some(LandTenure::GuildCharter)
        );
        let prof_guild = engine.world.region_ideologies[&cap_a].profile;
        assert_eq!(
            prof_guild.commons_vs_guild,
            (prof_before.commons_vs_guild as i32 + 12).clamp(-100, 100) as i8
        );
        assert_eq!(
            prof_guild.ecology_vs_industry,
            (prof_before.ecology_vs_industry as i32 + 6).clamp(-100, 100) as i8
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "land_rights_enacted"
            }),
            "expected Notable land_rights_enacted milestone"
        );

        // 2. Enact Commons -> commons_vs_guild -10, ecology_vs_industry -6
        let mut p_comm = BTreeMap::new();
        p_comm.insert("region".into(), FieldValue::Entity(cap_a));
        p_comm.insert("tenure".into(), FieldValue::Text("commons".into()));
        engine.submit_order(actor_a, "land_rights", p_comm);
        engine.step_n(1);

        assert_eq!(
            engine.world.region_tenure.get(&cap_a).copied(),
            Some(LandTenure::Commons)
        );
        let prof_comm = engine.world.region_ideologies[&cap_a].profile;
        assert_eq!(
            prof_comm.commons_vs_guild,
            (prof_guild.commons_vs_guild as i32 - 10).clamp(-100, 100) as i8
        );
        assert_eq!(
            prof_comm.ecology_vs_industry,
            (prof_guild.ecology_vs_industry as i32 - 6).clamp(-100, 100) as i8
        );

        // 3. Verify GuildCharter grants +1 processor throughput vs Freehold on an identical Bakery
        let setup_bakery_engine = |tenure: LandTenure| -> (SimEngine, u32) {
            let (w_i, b_i) = LegendsGenerator::generate("v24a_tenure_out", 92402, &cfg);
            let mut eng = SimEngine::new(w_i, b_i, default_v1_modules());
            let rid = eng
                .world
                .workplaces
                .iter()
                .find(|wp| wp.kind == WorkplaceKind::Bakery)
                .map(|wp| wp.region_id)
                .expect("expected a region with a Bakery");
            let bakery_id = eng
                .world
                .workplaces
                .iter()
                .find(|wp| wp.region_id == rid && wp.kind == WorkplaceKind::Bakery)
                .unwrap()
                .id;
            eng.world.worldmap.corridors.clear();
            eng.world.built_corridors.clear();
            eng.world.trade_convoys.clear();
            for wp in &mut eng.world.workplaces {
                if wp.region_id == rid && wp.id != bakery_id {
                    wp.worker_ids.clear();
                }
            }
            let pid = eng
                .world
                .people
                .iter()
                .find(|p| p.alive && p.region_id == rid)
                .unwrap()
                .id;
            for p in &mut eng.world.people {
                if p.region_id == rid {
                    p.workplace_id = if p.id == pid { Some(bakery_id) } else { None };
                }
            }
            if let Some(wp) = eng.world.workplaces.iter_mut().find(|w| w.id == bakery_id) {
                wp.worker_ids = vec![pid];
                wp.wage_offer = 45;
            }
            let inv = eng.world.region_inventories.entry(rid).or_default();
            inv.stocks.clear();
            inv.add(CommodityKind::Grain, 80);
            eng.world.region_tenure.insert(rid, tenure);
            eng.step_n(12);
            (eng, bakery_id)
        };

        let (e_free, b_id) = setup_bakery_engine(LandTenure::Freehold);
        let (e_guild, _) = setup_bakery_engine(LandTenure::GuildCharter);
        let prod_free = e_free
            .world
            .workplaces
            .iter()
            .find(|w| w.id == b_id)
            .unwrap()
            .total_produced;
        let prod_guild = e_guild
            .world
            .workplaces
            .iter()
            .find(|w| w.id == b_id)
            .unwrap()
            .total_produced;
        assert_eq!(
            prod_guild,
            prod_free + 1,
            "expected GuildCharter to grant +1 Bakery shift output over Freehold ({prod_free} vs {prod_guild})"
        );
    }

    #[test]
    fn v24a_found_city_and_fob_pioneer_convoy_strictly_conserves_people_and_goods() {
        let cfg = LegendsConfig {
            region_count: 8,
            actor_count: 4,
            prehistory_years: 250,
        };
        let (w, b) = LegendsGenerator::generate("v24a_pioneers", 92403, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_a = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let cap_a = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(cap_a)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Deterministically find two valid dry sites >= 26 tiles from all settlements and each other, within 100 tiles of cap_a
        let mut sites: Vec<(u16, u16)> = Vec::new();
        for sy in (24..=232).step_by(4) {
            for sx in (24..=232).step_by(4) {
                let dx = sx as i32 - ax as i32;
                let dy = sy as i32 - ay as i32;
                let d2 = dx * dx + dy * dy;
                if !(30 * 30..=96 * 96).contains(&d2) {
                    continue;
                }
                if engine.world.worldmap.get_biome(sx, sy) == BIOME_RIVER_WATER {
                    continue;
                }
                let far_existing = engine.world.worldmap.settlements.iter().all(|s| {
                    let sdx = s.x as i32 - sx as i32;
                    let sdy = s.y as i32 - sy as i32;
                    sdx * sdx + sdy * sdy >= 28 * 28
                });
                let far_picked = sites.iter().all(|&(px, py)| {
                    let pdx = px as i32 - sx as i32;
                    let pdy = py as i32 - sy as i32;
                    pdx * pdx + pdy * pdy >= 28 * 28
                });
                if far_existing && far_picked {
                    sites.push((sx, sy));
                    if sites.len() == 2 {
                        break;
                    }
                }
            }
            if sites.len() == 2 {
                break;
            }
        }
        assert_eq!(sites.len(), 2, "expected 2 valid pioneer founding sites near capital");
        let (city_x, city_y) = sites[0];
        let (fob_x, fob_y) = sites[1];

        // Stockpile construction materials, food, and coin in cap_a
        {
            let inv = engine.world.region_inventories.entry(cap_a).or_default();
            inv.stocks.insert(CommodityKind::Timber, 60);
            inv.stocks.insert(CommodityKind::Stone, 60);
            inv.stocks.insert(CommodityKind::Tools, 30);
            inv.stocks.insert(CommodityKind::Bread, 60);
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_a) {
            c.treasury_coin = 500.0;
        }

        // Step 1 tick so dispatch runs on tick 2 (away from tick-12 production shifts)
        engine.step_n(1);

        let regions_before = engine.world.graph.regions.len();
        let in_transit_before = engine.world.global_conservation.in_transit;
        let (t_before, s_before, tl_before, f_before) = {
            let inv = &engine.world.region_inventories[&cap_a];
            (
                inv.get(CommodityKind::Timber),
                inv.get(CommodityKind::Stone),
                inv.get(CommodityKind::Tools),
                inv.get(CommodityKind::Bread) + inv.get(CommodityKind::Grain),
            )
        };

        // 1. Dispatch City pioneer convoy
        let mut city_p = BTreeMap::new();
        city_p.insert("x".into(), FieldValue::Int(city_x as i64));
        city_p.insert("y".into(), FieldValue::Int(city_y as i64));
        city_p.insert("name".into(), FieldValue::Text("New Siltport".into()));
        city_p.insert("from".into(), FieldValue::Entity(cap_a));
        engine.submit_order(actor_a, "found_city", city_p);
        engine.step_n(1);

        let city_cv = engine
            .world
            .pioneer_convoys
            .iter()
            .find(|c| c.target_name == "New Siltport")
            .cloned()
            .expect("expected New Siltport PioneerConvoy dispatched");
        assert_eq!(city_cv.kind, PioneerKind::City);
        assert_eq!(city_cv.settler_person_ids.len(), 10);
        assert_eq!((city_cv.timber, city_cv.stone, city_cv.tools, city_cv.food), (12, 8, 4, 16));
        assert_eq!(
            engine.world.global_conservation.in_transit,
            in_transit_before + 40,
            "expected physical pioneer cargo added to global_conservation.in_transit"
        );
        {
            let inv = &engine.world.region_inventories[&cap_a];
            assert_eq!(inv.get(CommodityKind::Timber), t_before - 12);
            assert_eq!(inv.get(CommodityKind::Stone), s_before - 8);
            assert_eq!(inv.get(CommodityKind::Tools), tl_before - 4);
            assert_eq!(
                inv.get(CommodityKind::Bread) + inv.get(CommodityKind::Grain),
                f_before - 16
            );
        }

        // Step until New Siltport pioneer convoy arrives
        for _ in 0..120 {
            if !engine
                .world
                .pioneer_convoys
                .iter()
                .any(|c| c.target_name == "New Siltport")
            {
                break;
            }
            engine.step_n(1);
        }
        assert_eq!(engine.world.graph.regions.len(), regions_before + 1);
        let new_city_rid = engine
            .world
            .graph
            .regions
            .values()
            .find(|r| r.name == "New Siltport")
            .map(|r| r.id)
            .expect("expected New Siltport region created on arrival");
        let city_citizens: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == new_city_rid)
            .map(|p| p.id)
            .collect();
        assert!(
            city_citizens.len() >= 8
                && city_citizens
                    .iter()
                    .all(|pid| city_cv.settler_person_ids.contains(pid)),
            "expected ONLY real pioneer settlers relocated to New Siltport (got {:?})",
            city_citizens
        );
        assert!(
            engine.world.region_inventories[&new_city_rid].get(CommodityKind::Timber) > 0,
            "expected conserved timber delivered to New Siltport"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "city_founded"
            }),
            "expected Historic city_founded milestone"
        );

        // Top up cap_a stocks & coin before dispatching the second (FOB) expedition
        {
            let inv = engine.world.region_inventories.entry(cap_a).or_default();
            inv.stocks.insert(CommodityKind::Timber, 40);
            inv.stocks.insert(CommodityKind::Stone, 40);
            inv.stocks.insert(CommodityKind::Tools, 20);
            inv.stocks.insert(CommodityKind::Bread, 40);
        }
        if let Some(c) = engine.world.currencies.get_mut(&actor_a) {
            c.treasury_coin = 300.0;
        }

        // 2. Dispatch Forward Operating Base (FOB) pioneer convoy
        let mut fob_p = BTreeMap::new();
        fob_p.insert("x".into(), FieldValue::Int(fob_x as i64));
        fob_p.insert("y".into(), FieldValue::Int(fob_y as i64));
        fob_p.insert("name".into(), FieldValue::Text("Bastion North".into()));
        fob_p.insert("from".into(), FieldValue::Entity(cap_a));
        engine.submit_order(actor_a, "found_fob", fob_p);
        engine.step_n(1);

        let fob_cv = engine
            .world
            .pioneer_convoys
            .iter()
            .find(|c| c.target_name == "Bastion North")
            .cloned()
            .expect("expected Bastion North FOB PioneerConvoy dispatched");
        assert_eq!(fob_cv.kind, PioneerKind::ForwardBase);
        assert_eq!(fob_cv.settler_person_ids.len(), 6);
        assert_eq!((fob_cv.timber, fob_cv.stone, fob_cv.tools, fob_cv.food), (8, 8, 3, 12));

        for _ in 0..120 {
            if !engine
                .world
                .pioneer_convoys
                .iter()
                .any(|c| c.target_name == "Bastion North")
            {
                break;
            }
            engine.step_n(1);
        }
        assert_eq!(engine.world.graph.regions.len(), regions_before + 2);
        let new_fob_rid = engine
            .world
            .graph
            .regions
            .values()
            .find(|r| r.name == "Bastion North")
            .map(|r| r.id)
            .expect("expected Bastion North region created on arrival");
        assert_eq!(
            engine.world.region_tenure.get(&new_fob_rid).copied(),
            Some(LandTenure::CrownLease)
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Historic
                    && e.payload["kind"] == "fob_founded"
            }),
            "expected Historic fob_founded milestone"
        );
        let fob_citizens: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == new_fob_rid)
            .map(|p| p.id)
            .collect();
        assert!(
            fob_citizens.len() >= 4
                && fob_citizens
                    .iter()
                    .all(|pid| fob_cv.settler_person_ids.contains(pid)),
            "FOB founding must strictly conserve real pioneer settlers (got {:?})",
            fob_citizens
        );
    }

    #[test]
    fn v24a_connected_river_hydrology_propagates_upstream_effluent_downstream() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24a_hydrology", 92404, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        // Tick 1 seeds connected continental river hydrology
        engine.step_n(1);
        assert_eq!(
            engine.world.river_hydrology.len(),
            3,
            "expected 3 continental rivers in river_hydrology"
        );

        let river = engine
            .world
            .river_hydrology
            .iter()
            .find(|r| r.affected_regions.len() >= 2)
            .cloned()
            .expect("expected at least one river connecting upstream and downstream settlements");
        let up_rid = river.affected_regions[0];
        let down_rid = *river.affected_regions.last().unwrap();
        assert_ne!(up_rid, down_rid);
        assert!(
            engine.world.region_river_metrics[&up_rid].river_pos_pct
                < engine.world.region_river_metrics[&down_rid].river_pos_pct,
            "expected upstream settlement to have lower north-south river_pos_pct than downstream"
        );

        // Advance to tick 23, then seed heavy upstream foundries & symptomatic pathogen carriers
        engine.step_n(22);

        let up_anchor = engine
            .world
            .worldmap
            .settlement_anchor(up_rid)
            .cloned()
            .unwrap();
        let up_workers: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == up_rid)
            .take(8)
            .map(|p| p.id)
            .collect();
        assert!(up_workers.len() >= 8);

        let mut next_wp_id = engine
            .world
            .workplaces
            .iter()
            .map(|w| w.id)
            .max()
            .unwrap_or(0)
            + 1;
        for k in 0..3usize {
            engine.world.workplaces.push(Workplace {
                id: next_wp_id,
                name: format!("Upstream Foundry #{k}"),
                kind: WorkplaceKind::Foundry,
                region_id: up_rid,
                x: up_anchor.x,
                y: up_anchor.y,
                owner_actor: up_anchor.controller_actor,
                primary_skill_id: 1,
                max_workers: 4,
                worker_ids: vec![up_workers[k]],
                wage_offer: 20,
                input_item: Some("iron_ore".into()),
                input_stock: 10,
                output_item: "iron_ingot".into(),
                output_stock: 0,
                output_per_shift: 2,
                total_produced: 0,
                active_tech_name: None,
                recent_log: Vec::new(),
                striking_until_tick: 0,
            });
            next_wp_id += 1;
        }

        let strain_id = engine
            .world
            .pathogen_strains
            .keys()
            .next()
            .copied()
            .unwrap_or_else(|| {
                let id = 1u16;
                engine.world.pathogen_strains.insert(
                    id,
                    PathogenStrain {
                        id,
                        name: "Silt-Ague".into(),
                        parent_strain: None,
                        born_tick: 0,
                        origin_region: up_rid,
                        waterborne: 70,
                        airborne: 30,
                        severity: 25,
                        incubation_ticks: 4,
                        shedding_ticks: 10,
                        salt_hardy: false,
                        total_cases: 6,
                        active_cases: 6,
                    },
                );
                id
            });
        for &pid in &up_workers {
            if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                p.infection_stage = InfectionStage::Symptomatic;
                p.infection_strain = strain_id;
                p.infection_timer = 20;
            }
        }
        if let Some(bio) = engine.world.biospheres.get_mut(&down_rid) {
            for cell in &mut bio.cells {
                cell.pathogen_id = 0;
                cell.pathogen_load = 0;
            }
        }

        // Tick 24 runs refresh_river_hydrology and propagates upstream effluent & pathogens downstream
        engine.step_n(1);

        let up_m = &engine.world.region_river_metrics[&up_rid];
        let down_m = &engine.world.region_river_metrics[&down_rid];
        assert!(
            down_m.effluent > 0.22 && down_m.effluent > up_m.effluent,
            "expected upstream Foundry effluent to flow downstream (up={:.2}, down={:.2})",
            up_m.effluent,
            down_m.effluent
        );
        assert!(
            down_m.water_flow <= up_m.water_flow,
            "expected downstream water_flow ({:.2}) <= upstream ({:.2})",
            down_m.water_flow,
            up_m.water_flow
        );
        assert!(
            down_m.pathogen_inflow > 0.15,
            "expected upstream sick citizens to drive downstream pathogen_inflow > 0.15 (got {:.2})",
            down_m.pathogen_inflow
        );
        assert!(
            engine.world.biospheres[&down_rid]
                .cells
                .iter()
                .any(|c| c.pathogen_load > 0),
            "expected downstream BiosphereGrid canal to receive seeded pathogen load from river inflow"
        );
    }

    #[test]
    fn v24a_four_corners_single_capital_world_gen_and_transit_tolls() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24a_tolls", 92405, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert_eq!(sovereigns.len(), 4, "expected 4 corner sovereigns");
        assert!(
            !engine.world.land_claims.is_empty(),
            "expected initial home LandClaims seeded by worldmap_gen"
        );
        assert_eq!(
            engine.world.region_tenure.len(),
            engine.world.graph.regions.len(),
            "expected every region seeded with initial LandTenure"
        );

        let seller = sovereigns[0];
        let buyer = sovereigns[1];
        let third = sovereigns[2];
        let seller_cap = engine.world.graph.actor_capital_region(seller).unwrap();
        let buyer_cap = engine.world.graph.actor_capital_region(buyer).unwrap();

        // Establish contact & corridor between seller_cap and buyer_cap
        engine.world.record_first_contact(
            seller,
            buyer,
            0,
            128,
            44,
            buyer_cap,
            "Transit toll contact".into(),
        );
        engine.world.record_region_discovery(seller, buyer_cap);
        engine.world.record_region_discovery(buyer, seller_cap);
        let corr = sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92405,
            seller_cap,
            buyer_cap,
            RouteKind::Road,
        )
        .expect("expected stamped corridor");
        engine.world.built_corridors.insert((seller_cap, buyer_cap));
        engine.world.built_corridors.insert((buyer_cap, seller_cap));

        // Stamp a third-party owned river bridge in the middle of the corridor
        assert!(corr.tiles.len() >= 10);
        let mid_idx = corr.tiles.len() / 2;
        let third_u16 = third.0 as u16;
        let lo = mid_idx.saturating_sub(3);
        let hi = (mid_idx + 3).min(corr.tiles.len() - 1);
        for &(tx, ty) in &corr.tiles[lo..=hi] {
            engine.world.worldmap.set_owner_actor(tx, ty, third_u16);
        }
        let (bx, by) = corr.tiles[mid_idx];
        engine.world.worldmap.set_structure(bx, by, STRUCT_BRIDGE);
        engine.world.worldmap.set_owner_actor(bx, by, third_u16);

        // Zero taxes & armies and pin treasuries so only trade + transit tolls move coin
        for rid in engine.world.graph.regions.keys().copied().collect::<Vec<_>>() {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        for army in engine.world.graph.armies.values_mut() {
            army.active = false;
        }
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        if let Some(c) = engine.world.currencies.get_mut(&seller) {
            c.treasury_coin = 200.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&buyer) {
            c.treasury_coin = 200.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&third) {
            c.treasury_coin = 100.0;
        }
        engine
            .world
            .region_inventories
            .entry(seller_cap)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 60);

        let mut ship_p = BTreeMap::new();
        ship_p.insert("from".into(), FieldValue::Entity(seller_cap));
        ship_p.insert("to".into(), FieldValue::Entity(buyer_cap));
        ship_p.insert("commodity".into(), FieldValue::Text("salvage_alloy".into()));
        ship_p.insert("qty".into(), FieldValue::Int(10));
        engine.submit_order(seller, "ship_good", ship_p);

        // Step until state caravan arrives (stopping before next % 12 auto-dispatch skews coin sum)
        for _ in 0..220 {
            engine.step_n(1);
            if engine
                .world
                .trade_convoys
                .iter()
                .all(|c| !(c.is_state_caravan && c.seller_actor_id == seller && c.buyer_actor_id == buyer))
            {
                break;
            }
        }

        let collected = engine
            .world
            .transit_tolls_collected
            .get(&third)
            .copied()
            .unwrap_or(0.0);
        assert!(
            collected > 0.0,
            "expected third-party bridge/territory owner to collect transit tolls (got {collected:.2})"
        );
        assert!(
            engine.world.currencies[&third].treasury_coin >= 100.0 + collected - 0.05,
            "expected third-party treasury credited with transit toll"
        );

        // Part B: High-tariff smuggling (> 15% tariff) spawns smuggler convoy & increments smuggling_incidents
        let smuggle_comm = CommodityKind::all()
            .iter()
            .copied()
            .find(|&c| {
                c.base_price() >= 3.0 && ((seller_cap.0 + buyer_cap.0 + c as u64) % 4 == 0)
            })
            .expect("expected a commodity matching deterministic smuggling hash");

        // Isolate corridors so only seller_cap <-> buyer_cap trades
        engine.world.worldmap.corridors.retain(|c| {
            (c.from_region == seller_cap && c.to_region == buyer_cap)
                || (c.from_region == buyer_cap && c.to_region == seller_cap)
        });
        engine.world.built_corridors.clear();
        engine.world.built_corridors.insert((seller_cap, buyer_cap));
        engine.world.built_corridors.insert((buyer_cap, seller_cap));
        engine.world.trade_convoys.clear();

        let mut tariff_p = BTreeMap::new();
        tariff_p.insert("commodity".into(), FieldValue::Text(smuggle_comm.code().into()));
        tariff_p.insert("rate".into(), FieldValue::Float(0.35));
        engine.submit_order(buyer, "tariff_good", tariff_p);

        if let Some(c) = engine.world.currencies.get_mut(&buyer) {
            c.treasury_coin = 300.0;
        }
        for wp in &mut engine.world.workplaces {
            if wp.region_id == seller_cap {
                wp.worker_ids.clear();
            }
        }
        {
            let inv = engine.world.region_inventories.entry(seller_cap).or_default();
            inv.stocks.clear();
            inv.stocks.insert(smuggle_comm, 80);
        }
        {
            let inv = engine.world.region_inventories.entry(buyer_cap).or_default();
            inv.stocks.clear();
        }

        let rem = 12 - (engine.world.tick % 12);
        engine.step_n(rem);

        assert!(
            engine.world.smuggling_incidents > 0,
            "expected high tariff (>15%) to trigger deterministic smuggling_incidents"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Minor
                    && e.payload["kind"] == "smuggling_caravan"
            }),
            "expected Minor smuggling_caravan milestone event"
        );
    }

    #[test]
    fn v24b_clearing_house_bullion_settlement_convoy_reduces_net_balance() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24b_bullion", 92411, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let creditor = sovereigns[0];
        let debtor = sovereigns[1];
        let cred_cap = engine.world.graph.actor_capital_region(creditor).unwrap();
        let debt_cap = engine.world.graph.actor_capital_region(debtor).unwrap();

        engine.world.record_first_contact(
            creditor,
            debtor,
            0,
            128,
            64,
            debt_cap,
            "Bullion clearing contact".into(),
        );
        engine.world.record_region_discovery(creditor, debt_cap);
        engine.world.record_region_discovery(debtor, cred_cap);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92411,
            debt_cap,
            cred_cap,
            RouteKind::Road,
        );
        engine.world.built_corridors.insert((debt_cap, cred_cap));
        engine.world.built_corridors.insert((cred_cap, debt_cap));

        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        // Seed a 300-coin clearing-house trade imbalance owed by debtor to creditor
        let (actor_a, actor_b, pair_key) = if creditor <= debtor {
            (creditor, debtor, format!("{}:{}", creditor.0, debtor.0))
        } else {
            (debtor, creditor, format!("{}:{}", debtor.0, creditor.0))
        };
        let (region_a, region_b, gross_a_to_b, gross_b_to_a, net_balance_a) =
            if creditor == actor_a {
                (cred_cap, debt_cap, 300.0, 0.0, 300.0)
            } else {
                (debt_cap, cred_cap, 0.0, 300.0, -300.0)
            };
        engine.world.clearing_houses.insert(
            pair_key.clone(),
            ClearingHouseRecord {
                pair_key: pair_key.clone(),
                actor_a,
                actor_b,
                region_a,
                region_b,
                gross_a_to_b,
                gross_b_to_a,
                net_balance_a,
                fx_a_per_b: 1.0,
                total_shipments: 1,
                total_tariffs: 0.0,
                last_settlement_tick: 0,
            },
        );
        engine.world.bilateral_credits.push(BilateralCreditLine {
            id: 1,
            creditor_actor_id: creditor,
            debtor_actor_id: debtor,
            principal: 100.0,
            interest_rate_per_season: 0.06,
            credit_limit: 500.0,
            issued_tick: 0,
            due_tick: 180,
            frozen: false,
            defaulted: false,
        });

        // Stock debtor capital with SalvageAlloy bullion (25 coin/unit -> 12 units clears 300 coin)
        for &rid in &[debt_cap, cred_cap] {
            engine
                .world
                .region_inventories
                .entry(rid)
                .or_default()
                .stocks
                .clear();
        }
        engine
            .world
            .region_inventories
            .entry(debt_cap)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 20);
        // Prevent unrelated autonomous commercial convoys from distorting the clearing balance during transit
        engine
            .world
            .trade_policies
            .entry(creditor)
            .or_default()
            .embargo_all
            .insert(debtor);
        if let Some(c) = engine.world.currencies.get_mut(&creditor) {
            c.treasury_coin = 0.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&debtor) {
            c.treasury_coin = 0.0;
        }

        let mut settle_p = BTreeMap::new();
        settle_p.insert("partner".into(), FieldValue::Entity(creditor));
        engine.submit_order(debtor, "settle_clearing", settle_p);
        engine.step_n(1);

        let bullion_cv = engine
            .world
            .trade_convoys
            .iter()
            .find(|c| {
                c.is_bullion_settlement
                    && c.seller_actor_id == debtor
                    && c.buyer_actor_id == creditor
            })
            .cloned()
            .expect("expected physical bullion settlement convoy dispatched by settle_clearing");
        assert_eq!(bullion_cv.commodity, CommodityKind::SalvageAlloy);
        assert_eq!(bullion_cv.qty, 12);
        assert!(
            engine.world.global_conservation.in_transit >= 12,
            "expected global_conservation.in_transit incremented for bullion convoy"
        );

        let convoy_id = bullion_cv.id;
        for _ in 0..240 {
            if !engine.world.trade_convoys.iter().any(|c| c.id == convoy_id) {
                break;
            }
            engine.step_n(1);
        }
        assert!(
            !engine.world.trade_convoys.iter().any(|c| c.id == convoy_id),
            "expected bullion settlement convoy to arrive at creditor capital"
        );
        assert!(
            engine.world.bullion_settlements_total >= 1,
            "expected bullion_settlements_total >= 1"
        );
        assert!(
            engine.world.clearing_houses[&pair_key].net_balance_a.abs() < 1.0,
            "expected clearing house net_balance_a reduced to ~0 after 300-coin bullion arrival (got {:.2})",
            engine.world.clearing_houses[&pair_key].net_balance_a
        );
        assert!(
            engine.world.bilateral_credits[0].principal < 1.0,
            "expected matching bilateral credit principal reduced by bullion settlement"
        );
        assert!(
            engine.world.region_inventories[&cred_cap].imported_total >= 12,
            "expected creditor warehouse to receive physical SalvageAlloy bullion"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "bullion_settled"
            }),
            "expected Notable bullion_settled milestone event"
        );

        // Verify Reserve Currency Hegemony crowns strong sovereign on 24-tick FX refresh
        if let Some(c) = engine.world.currencies.get_mut(&creditor) {
            c.purity = 1.0;
            c.salvage_reserves = 2400.0;
            c.money_supply = 1200.0;
        }
        let rem = 24 - (engine.world.tick % 24);
        engine.step_n(rem);
        assert_eq!(
            engine.world.reserve_currency_actor,
            Some(creditor),
            "expected strong sovereign currency (fx >= 1.25, purity >= 0.90) crowned reserve_currency_actor"
        );
    }

    #[test]
    fn v24b_bilateral_credit_extend_call_loan_default_and_collateral_freeze() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24b_credit", 92412, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let creditor = sovereigns[0];
        let debtor = sovereigns[1];
        let cred_cap = engine.world.graph.actor_capital_region(creditor).unwrap();
        let debt_cap = engine.world.graph.actor_capital_region(debtor).unwrap();

        engine.world.record_first_contact(
            creditor,
            debtor,
            0,
            128,
            64,
            debt_cap,
            "Sovereign credit contact".into(),
        );
        engine.world.record_region_discovery(creditor, debt_cap);
        engine.world.record_region_discovery(debtor, cred_cap);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92412,
            cred_cap,
            debt_cap,
            RouteKind::Road,
        );
        engine.world.worldmap.corridors.retain(|c| {
            (c.from_region == cred_cap && c.to_region == debt_cap)
                || (c.from_region == debt_cap && c.to_region == cred_cap)
        });
        engine.world.built_corridors.clear();
        engine.world.built_corridors.insert((cred_cap, debt_cap));
        engine.world.built_corridors.insert((debt_cap, cred_cap));

        for rid in engine.world.graph.regions.keys().copied().collect::<Vec<_>>() {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        for army in engine.world.graph.armies.values_mut() {
            army.active = false;
        }
        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        // 1. Extend bilateral credit line from creditor to debtor
        let mut ext_p = BTreeMap::new();
        ext_p.insert("debtor".into(), FieldValue::Entity(debtor));
        ext_p.insert("limit".into(), FieldValue::Float(400.0));
        ext_p.insert("rate".into(), FieldValue::Float(0.08));
        engine.submit_order(creditor, "extend_credit", ext_p);
        engine.step_n(1);

        assert!(
            engine.world.bilateral_credits.iter().any(|cl| {
                cl.creditor_actor_id == creditor
                    && cl.debtor_actor_id == debtor
                    && (cl.credit_limit - 400.0).abs() < 1e-6
                    && !cl.frozen
                    && !cl.defaulted
            }),
            "expected active BilateralCreditLine created by extend_credit"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "credit_extended"
            }),
            "expected Notable credit_extended milestone event"
        );

        // 2. Credit line unlocks autonomous convoy dispatch even when debtor treasury < 25.0
        if let Some(c) = engine.world.currencies.get_mut(&debtor) {
            c.treasury_coin = 5.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&creditor) {
            c.treasury_coin = 300.0;
        }
        engine
            .world
            .region_inventories
            .entry(cred_cap)
            .or_default()
            .stocks
            .clear();
        engine
            .world
            .region_inventories
            .entry(cred_cap)
            .or_default()
            .stocks
            .insert(CommodityKind::SalvageAlloy, 80);
        engine
            .world
            .region_inventories
            .entry(debt_cap)
            .or_default()
            .stocks
            .clear();

        let rem12 = 12 - (engine.world.tick % 12);
        engine.step_n(rem12);
        let credit_convoy_id = engine
            .world
            .trade_convoys
            .iter()
            .find(|c| {
                !c.is_state_caravan
                    && !c.is_bullion_settlement
                    && c.seller_actor_id == creditor
                    && c.buyer_actor_id == debtor
            })
            .map(|c| c.id)
            .expect("expected active credit line to allow autonomous convoy to low-treasury buyer");

        for _ in 0..240 {
            if !engine.world.trade_convoys.iter().any(|c| c.id == credit_convoy_id) {
                break;
            }
            engine.step_n(1);
        }
        let booked_principal = engine
            .world
            .bilateral_credits
            .iter()
            .find(|cl| cl.creditor_actor_id == creditor && cl.debtor_actor_id == debtor)
            .map(|cl| cl.principal)
            .unwrap_or(0.0);
        assert!(
            booked_principal > 10.0,
            "expected unpaid convoy balance booked onto bilateral credit principal (got {booked_principal:.2})"
        );

        // 3. Call loan when debtor cannot cover principal -> default, freeze, FX drop, & seam seizure
        assert!(!engine.world.worldmap.seams.is_empty(), "expected worldmap seams");
        let (seam_id, seam_x, seam_y) = {
            let seam = &mut engine.world.worldmap.seams[0];
            seam.claimed_by_actor = Some(debtor);
            seam.claimed_region = Some(debt_cap);
            (seam.id, seam.x, seam.y)
        };
        engine
            .world
            .worldmap
            .set_owner_actor(seam_x, seam_y, debtor.0 as u16);

        engine.world.trade_convoys.clear();
        engine.world.global_conservation.in_transit = 0;

        if let Some(cl) = engine
            .world
            .bilateral_credits
            .iter_mut()
            .find(|cl| cl.creditor_actor_id == creditor && cl.debtor_actor_id == debtor)
        {
            cl.principal = cl.principal.max(150.0);
        }
        if let Some(c) = engine.world.currencies.get_mut(&debtor) {
            c.treasury_coin = 20.0;
            c.fx_vs_salvage = 1.0;
        }
        if let Some(c) = engine.world.currencies.get_mut(&creditor) {
            c.treasury_coin = 300.0;
        }
        let fx_before = engine.world.currencies[&debtor].fx_vs_salvage;
        let cred_before = engine.world.currencies[&creditor].treasury_coin;

        let mut call_p = BTreeMap::new();
        call_p.insert("debtor".into(), FieldValue::Entity(debtor));
        engine.submit_order(creditor, "call_loan", call_p);
        engine.step_n(1);

        let cl_after = engine
            .world
            .bilateral_credits
            .iter()
            .find(|cl| cl.creditor_actor_id == creditor && cl.debtor_actor_id == debtor)
            .unwrap();
        assert!(cl_after.defaulted, "expected credit line marked defaulted");
        assert!(cl_after.frozen, "expected credit line frozen on default");
        assert!(
            engine.world.currencies[&debtor].treasury_coin <= 0.01,
            "expected debtor treasury drained toward loan repayment"
        );
        assert!(
            engine.world.currencies[&creditor].treasury_coin >= cred_before + 19.9,
            "expected creditor treasury credited with strictly conserved partial repayment"
        );
        assert!(
            engine.world.currencies[&debtor].fx_vs_salvage < fx_before,
            "expected debtor FX depressed after sovereign credit default"
        );
        let seized_seam = engine
            .world
            .worldmap
            .seams
            .iter()
            .find(|s| s.id == seam_id)
            .unwrap();
        assert_eq!(
            seized_seam.claimed_by_actor,
            Some(creditor),
            "expected debtor's claimed wilderness seam seized as collateral by creditor"
        );
        assert_eq!(
            seized_seam.claimed_region,
            Some(cred_cap),
            "expected seized seam redirected to creditor capital"
        );
        assert_eq!(
            engine.world.worldmap.get_owner_actor(seam_x, seam_y),
            creditor.0 as u16,
            "expected worldmap tile owner_actor updated on collateral seizure"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "credit_defaulted"
            }),
            "expected Notable credit_defaulted milestone event"
        );
    }

    #[test]
    fn v24b_closed_household_coin_velocity_wages_bazaar_taxes_and_strikes() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24b_household", 92413, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let actor_id = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .expect("expected active sovereign");
        let rid = engine.world.graph.actor_capital_region(actor_id).unwrap();

        engine.world.region_taxes.insert(rid, 0.20);
        engine.world.region_tenure.insert(rid, LandTenure::CrownLease);
        engine.world.region_rations.insert(rid, 1.0);
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Tools, 25);
            inv.stocks.insert(CommodityKind::Bread, 40);
        }

        // Ensure an industrial/processor workplace in rid has at least 2 alive workers
        let target_wp_id = engine
            .world
            .workplaces
            .iter()
            .find(|wp| {
                wp.region_id == rid
                    && matches!(
                        wp.kind,
                        WorkplaceKind::Foundry
                            | WorkplaceKind::Workshop
                            | WorkplaceKind::MineShaft
                            | WorkplaceKind::Bakery
                    )
            })
            .map(|wp| wp.id)
            .expect("expected industrial/processor workplace in capital");

        let local_pids: Vec<u32> = engine
            .world
            .people
            .iter()
            .filter(|p| p.alive && p.region_id == rid)
            .take(3)
            .map(|p| p.id)
            .collect();
        assert!(local_pids.len() >= 2, "expected at least 2 alive local citizens");
        for wp in &mut engine.world.workplaces {
            if wp.id != target_wp_id {
                wp.worker_ids.retain(|wid| !local_pids.contains(wid));
            }
        }
        if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == target_wp_id) {
            for &pid in &local_pids {
                if !wp.worker_ids.contains(&pid) {
                    wp.worker_ids.push(pid);
                }
            }
            wp.max_workers = wp.max_workers.max(local_pids.len() as u8);
        }
        for p in &mut engine.world.people {
            if p.alive && p.region_id == rid {
                p.mood = 30;
                p.coin_savings = 12.0;
                if local_pids.contains(&p.id) {
                    p.workplace_id = Some(target_wp_id);
                }
            }
        }

        // Step 12 ticks: verify closed household coin-velocity loop populates HouseholdEconomySummary
        engine.step_n(12);
        let he = engine
            .world
            .household_economies
            .get(&rid)
            .cloned()
            .expect("expected HouseholdEconomySummary populated at tick 12");
        assert!(he.avg_wage > 0.0, "expected positive avg_wage");
        assert!(he.total_wages_paid > 0.0, "expected positive total_wages_paid");
        assert!(he.bazaar_spending > 0.0, "expected positive bazaar_spending");
        assert!(
            he.tax_collected > 0.0 && he.tax_collected <= he.bazaar_spending,
            "expected bounded positive tax_collected out of bazaar_spending (tax={:.2}, spend={:.2})",
            he.tax_collected,
            he.bazaar_spending
        );
        assert_eq!(he.striking_workplaces, 0, "expected no strikes while workers are happy");

        // Advance to tick 23, then trigger a CrownLease ration-cut & low-mood strike on tick 24
        engine.step_n(11);
        engine.world.region_rations.insert(rid, 0.60);
        if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == target_wp_id) {
            for &pid in &local_pids {
                if !wp.worker_ids.contains(&pid) {
                    wp.worker_ids.push(pid);
                }
            }
        }
        let target_worker_ids: std::collections::BTreeSet<u32> = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == target_wp_id)
            .map(|w| w.worker_ids.iter().copied().collect())
            .unwrap_or_default();
        for p in &mut engine.world.people {
            if p.alive && (p.workplace_id == Some(target_wp_id) || target_worker_ids.contains(&p.id))
            {
                p.mood = -45;
                p.hunger = 195;
                p.workplace_id = Some(target_wp_id);
            }
        }

        engine.step_n(1);

        let struck_wp = engine
            .world
            .workplaces
            .iter()
            .find(|w| w.id == target_wp_id)
            .unwrap();
        assert!(
            struck_wp.striking_until_tick > engine.world.tick,
            "expected industrial workplace to enter 24-tick strike"
        );
        assert_eq!(struck_wp.output_per_shift, 0, "expected striking workplace output halted");
        assert!(engine.world.strikes_total >= 1, "expected strikes_total >= 1");
        assert!(
            engine.world.household_economies[&rid].striking_workplaces >= 1,
            "expected household_economies striking_workplaces >= 1"
        );
        assert!(
            engine.world.region_inventories[&rid]
                .stalled_workplaces
                .iter()
                .any(|s| s.contains("ON STRIKE")),
            "expected ON STRIKE stall recorded in region inventory"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "workplace_strike"
            }),
            "expected Notable workplace_strike milestone event"
        );
    }

    #[test]
    fn v24b_master_artisan_brain_drain_emigrates_to_richer_freehold_rival() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24b_brain_drain", 92414, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 sovereigns");
        let poor_actor = sovereigns[0];
        let rich_actor = sovereigns[1];
        let poor_rid = engine.world.graph.actor_capital_region(poor_actor).unwrap();
        let rich_rid = engine.world.graph.actor_capital_region(rich_actor).unwrap();

        engine.world.record_first_contact(
            poor_actor,
            rich_actor,
            0,
            128,
            64,
            rich_rid,
            "Brain drain corridor contact".into(),
        );
        engine.world.record_region_discovery(poor_actor, rich_rid);
        engine.world.record_region_discovery(rich_actor, poor_rid);
        sim_core::stamp_road_corridor(
            &mut engine.world.worldmap,
            92414,
            poor_rid,
            rich_rid,
            RouteKind::Road,
        );
        engine.world.built_corridors.clear();
        engine.world.built_corridors.insert((poor_rid, rich_rid));
        engine.world.built_corridors.insert((rich_rid, poor_rid));

        // Advance to tick 47 so tick 48 runs the 48-tick Master-Artisan Brain Drain check cleanly
        engine.step_n(47);

        // Configure stark attractiveness gap: poor CrownLease vs rich Freehold with high wages & bread
        engine.world.region_tenure.insert(poor_rid, LandTenure::CrownLease);
        engine.world.region_tenure.insert(rich_rid, LandTenure::Freehold);
        for wp in &mut engine.world.workplaces {
            if wp.region_id == poor_rid {
                wp.wage_offer = 10;
            } else if wp.region_id == rich_rid {
                wp.wage_offer = 38;
            }
        }
        engine
            .world
            .region_inventories
            .entry(poor_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Bread, 2);
        engine
            .world
            .region_inventories
            .entry(rich_rid)
            .or_default()
            .stocks
            .insert(CommodityKind::Bread, 45);

        let skill_id = engine
            .world
            .workplaces
            .iter()
            .find(|wp| wp.region_id == rich_rid)
            .map(|wp| wp.primary_skill_id)
            .unwrap_or(1);

        // Prepare one unhappy, underpaid Master artisan in poor_rid (all others happy & well-saved)
        let mut chosen_master_id: Option<u32> = None;
        for p in &mut engine.world.people {
            if p.alive && p.region_id == poor_rid {
                if chosen_master_id.is_none() {
                    p.set_skill_level(skill_id, 95);
                    p.mood = -20;
                    p.coin_savings = 2.0;
                    p.hunger = 190;
                    chosen_master_id = Some(p.id);
                } else {
                    p.mood = 35;
                    p.coin_savings = 40.0;
                }
            }
        }
        let master_id = chosen_master_id.expect("expected alive citizen in poor_rid");

        // Tick 48 triggers Master-Artisan Brain Drain
        engine.step_n(1);

        let migrated = engine
            .world
            .people
            .iter()
            .find(|p| p.id == master_id)
            .expect("expected master citizen to exist");
        assert_eq!(
            migrated.region_id, rich_rid,
            "expected unhappy Master artisan to emigrate to richer Freehold rival region"
        );
        assert!(
            migrated.workplace_id.is_some(),
            "expected emigrated Master artisan to be assigned to a workplace in destination region"
        );
        let dest_wp_id = migrated.workplace_id.unwrap();
        assert!(
            engine
                .world
                .workplaces
                .iter()
                .any(|w| w.id == dest_wp_id && w.region_id == rich_rid && w.worker_ids.contains(&master_id)),
            "expected emigrated Master artisan listed in destination workplace roster"
        );
        assert!(
            engine.world.brain_drain_total >= 1,
            "expected brain_drain_total >= 1"
        );
        assert!(
            engine.world.household_economies[&poor_rid].brain_drain_out >= 1,
            "expected poor_rid brain_drain_out >= 1"
        );
        assert!(
            engine.world.household_economies[&rich_rid].brain_drain_in >= 1,
            "expected rich_rid brain_drain_in >= 1"
        );
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "master_brain_drain"
                    && e.payload["person_id"].as_u64() == Some(master_id as u64)
            }),
            "expected Notable master_brain_drain milestone event for emigrated master"
        );
    }

    #[test]
    fn v24c_economic_and_frontier_policy_fsm_triggers_prospect_and_levy() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24c_policy_fsm", 92421, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let actor_id = sovereigns[0];
        let rival_id = sovereigns[1];
        let rid = engine.world.graph.actor_capital_region(actor_id).unwrap();

        // Low coal triggers standing policy `prospect()` + `export_floor(coal, 15)`
        {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Coal, 2);
            inv.stocks.insert(CommodityKind::Tools, 12);
            inv.stocks.insert(CommodityKind::Timber, 20);
        }
        engine
            .world
            .currencies
            .entry(actor_id)
            .or_insert_with(|| CurrencyState::new(actor_id, format!("C{}", actor_id.0)))
            .treasury_coin = 300.0;

        // Ensure a prospectable seam lies within 44 tiles of rid's anchor
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap_or((64, 64));
        let has_local_seam = engine.world.worldmap.seams.iter().any(|s| {
            let dx = s.x as i32 - ax as i32;
            let dy = s.y as i32 - ay as i32;
            dx * dx + dy * dy <= 44 * 44 && s.deep_prospects < 3
        });
        if !has_local_seam {
            let next_id = engine
                .world
                .worldmap
                .seams
                .iter()
                .map(|s| s.id)
                .max()
                .unwrap_or(0)
                + 1;
            engine.world.worldmap.seams.push(ResourceSeam {
                id: next_id,
                name: "Policy Test Coal Seam".into(),
                kind: DEPOSIT_COAL_SEAM,
                x: ax,
                y: ay,
                tiles: 8,
                richness_total: 150,
                nearest_region: Some(rid),
                claimed_by_actor: Some(actor_id),
                claimed_region: Some(rid),
                deep_prospects: 0,
            });
        }
        let prospects_before: u32 = engine
            .world
            .worldmap
            .seams
            .iter()
            .map(|s| s.deep_prospects as u32)
            .sum();

        // Seed an active border dispute so FSM transitions PEACE => MOBILIZED and calls raise_levy()
        engine.world.border_disputes.push(BorderDispute {
            id: 901,
            claim_a_id: 1,
            claim_b_id: 2,
            actor_a: actor_id,
            actor_b: rival_id,
            x: ax,
            y: ay,
            overlap_tiles: 10,
            opened_tick: 0,
            tension_bonus: 20,
        });

        let pol_stmt = policy_dsl::parse_siltlang_stmt(
            "p:auto_prospect prio=25 cd=24 @r[own & coal<10] -> prospect(), export_floor(coal, 15)",
        )
        .expect("standing policy should parse");
        let policy_dsl::SiltStmt::PolicySet { canonical, .. } = pol_stmt else {
            panic!("expected PolicySet");
        };
        let rep = engine
            .set_policy(actor_id, &canonical)
            .expect("policy DSL should parse");
        assert!(
            rep.valid,
            "economic policy should validate cleanly: {:?}",
            rep.errors
        );

        let fsm_stmt = policy_dsl::parse_siltlang_stmt(
            "fsm:border_guard @r[own] init=PEACE :: PEACE: disputes>0 -> raise_levy() => MOBILIZED",
        )
        .expect("frontier FSM should parse");
        let policy_dsl::SiltStmt::FsmSet(fsm) = fsm_stmt else {
            panic!("expected FsmSet");
        };
        engine.set_fsm(actor_id, fsm);

        // Tick 1: PolicyV1 publishes economic/frontier metrics into actor ledger & Phase 7 enqueues orders
        engine.step_n(1);

        let ledger = &engine.world.ledgers[&actor_id];
        assert_eq!(
            ledger.get_field(rid, "stocks.coal").map(|r| &r.value),
            Some(&FieldValue::Int(2)),
            "expected stocks.coal published to controller epistemic ledger on tick 1"
        );
        assert_eq!(
            ledger
                .get_field(rid, "frontier.border_disputes")
                .map(|r| &r.value),
            Some(&FieldValue::Int(1)),
            "expected frontier.border_disputes published to controller epistemic ledger on tick 1"
        );
        assert!(
            engine
                .world
                .pending_orders
                .iter()
                .any(|o| o.actor_id == actor_id && o.verb == "prospect"),
            "expected standing policy to enqueue prospect order"
        );
        assert!(
            engine
                .world
                .pending_orders
                .iter()
                .any(|o| o.actor_id == actor_id && o.verb == "export_floor"),
            "expected standing policy to enqueue export_floor order"
        );
        assert!(
            engine
                .world
                .pending_orders
                .iter()
                .any(|o| o.actor_id == actor_id && o.verb == "raise_levy"),
            "expected frontier FSM to enqueue raise_levy order"
        );
        let fsm_state = engine.world.actor_fsms[&actor_id]
            .iter()
            .find(|f| f.name == "border_guard")
            .and_then(|f| f.entity_states.get(&rid))
            .map(String::as_str);
        assert_eq!(
            fsm_state,
            Some("MOBILIZED"),
            "expected border_guard FSM to transition PEACE => MOBILIZED"
        );

        // Tick 2: Phase 1 executes the policy/FSM-enqueued orders
        engine.step_n(1);

        let prospects_after: u32 = engine
            .world
            .worldmap
            .seams
            .iter()
            .map(|s| s.deep_prospects as u32)
            .sum();
        assert!(
            prospects_after > prospects_before,
            "expected deep_prospects count to increment after policy-triggered prospect order"
        );
        assert_eq!(
            engine
                .world
                .trade_policies
                .get(&actor_id)
                .and_then(|p| p.export_floors.get(&(rid, CommodityKind::Coal)))
                .copied(),
            Some(15),
            "expected policy-triggered export_floor(coal, 15) applied"
        );
        assert!(
            engine
                .world
                .levies
                .iter()
                .any(|lv| lv.actor_id == actor_id && lv.status != LevyStatus::Demobilized),
            "expected FSM-triggered raise_levy to mobilize an active citizen levy"
        );
    }

    #[test]
    fn v24c_blueprint_monopoly_licensing_transfers_coin_and_inscribes_codex() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v24c_bp_license", 92422, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        assert!(sovereigns.len() >= 2, "expected at least 2 active sovereigns");
        let licensor = sovereigns[0];
        let licensee = sovereigns[1];
        let r_a = engine.world.graph.actor_capital_region(licensor).unwrap();
        let r_b = engine.world.graph.actor_capital_region(licensee).unwrap();

        // Give licensor physical Iron + Coal stock and mastery to invent SteamPower blueprint
        {
            let inv_a = engine.world.region_inventories.entry(r_a).or_default();
            inv_a.stocks.insert(CommodityKind::IronIngot, 24);
            inv_a.stocks.insert(CommodityKind::Coal, 24);
        }
        let smelt_id = engine
            .world
            .skill_registry
            .find_by_code("metal_smelting")
            .map(|s| s.id)
            .expect("metal_smelting skill should exist");
        let kiln_id = engine
            .world
            .skill_registry
            .find_by_code("kiln_firing")
            .map(|s| s.id)
            .expect("kiln_firing skill should exist");
        if let Some(p) = engine
            .world
            .people
            .iter_mut()
            .find(|p| p.alive && p.region_id == r_a)
        {
            p.set_skill_level(smelt_id, 60);
            p.set_skill_level(kiln_id, 55);
        }

        let mut proto_p = BTreeMap::new();
        proto_p.insert("region".into(), FieldValue::Entity(r_a));
        proto_p.insert("preset".into(), FieldValue::Text("steam_piston".into()));
        engine.submit_order(licensor, "prototype", proto_p);
        engine.step_n(1);

        let bp = engine
            .world
            .tech_blueprints
            .iter()
            .find(|b| b.domain == TechDomain::SteamPower && b.origin_region_id == r_a)
            .cloned()
            .expect("expected SteamPower blueprint invented by licensor");

        // 1. Verify high-tier monopoly friction (+12 mastery penalty) on licensee's region r_b
        {
            let inv_b = engine.world.region_inventories.entry(r_b).or_default();
            inv_b.stocks.insert(CommodityKind::IronIngot, 24);
            inv_b.stocks.insert(CommodityKind::Coal, 24);
        }
        for p in &mut engine.world.people {
            if p.alive && p.region_id == r_b {
                p.set_skill_level(smelt_id, 54);
                p.set_skill_level(kiln_id, 48);
            }
        }
        let eval = evaluate_blueprint(&bp.couplers);
        assert!(
            tech_v2::check_mastery_prerequisites(&engine.world, r_b, &eval).is_ok(),
            "base SteamPower mastery (52/45) should pass at 54/48"
        );
        assert!(
            tech_v2::check_mastery_prerequisites_with_bonus(&engine.world, r_b, &eval, 12).is_err(),
            "high-tier monopoly +12 penalty (64/57) should block independent reinvention at 54/48"
        );

        // 2. Licensing must be rejected before first contact
        if let Some(known) = engine.world.known_actors_by_actor.get_mut(&licensor) {
            known.remove(&licensee);
        }
        let mut lic_p = BTreeMap::new();
        lic_p.insert("blueprint_id".into(), FieldValue::Int(bp.id as i64));
        lic_p.insert("to_actor".into(), FieldValue::Entity(licensee));
        lic_p.insert("price".into(), FieldValue::Float(180.0));
        engine.submit_order(licensor, "license_blueprint", lic_p.clone());
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.payload["verb"] == "license_blueprint"
                    && e.primary_entity == licensor
            }),
            "expected license_blueprint rejected before first contact"
        );

        // 3. Establish first contact, then verify insufficient treasury coin is rejected
        engine.world.record_first_contact(
            licensor,
            licensee,
            engine.world.tick,
            100,
            100,
            r_b,
            "Tech licensing envoy".into(),
        );
        engine
            .world
            .currencies
            .entry(licensee)
            .or_insert_with(|| CurrencyState::new(licensee, format!("C{}", licensee.0)))
            .treasury_coin = 50.0;
        let rej_before = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::OrderRejected && e.payload["verb"] == "license_blueprint")
            .count();
        engine.submit_order(licensor, "license_blueprint", lic_p.clone());
        engine.step_n(1);
        let rej_after = engine
            .bus
            .history
            .iter()
            .filter(|e| e.kind == EventKind::OrderRejected && e.payload["verb"] == "license_blueprint")
            .count();
        assert!(
            rej_after > rej_before,
            "expected license_blueprint rejected when licensee lacks coin"
        );

        // 4. Fund licensee and verify strict coin conservation, adoption, CodexChip, and Notable event
        for rid in engine
            .world
            .graph
            .actor_regions(licensor)
            .into_iter()
            .chain(engine.world.graph.actor_regions(licensee))
        {
            engine.world.region_taxes.insert(rid, 0.0);
        }
        engine.world.graph.armies.clear();
        engine.world.site_subsidies.clear();
        engine
            .world
            .currencies
            .entry(licensor)
            .or_insert_with(|| CurrencyState::new(licensor, format!("C{}", licensor.0)))
            .treasury_coin = 400.0;
        engine
            .world
            .currencies
            .entry(licensee)
            .or_insert_with(|| CurrencyState::new(licensee, format!("C{}", licensee.0)))
            .treasury_coin = 500.0;

        let licensee_sites: std::collections::BTreeSet<SiteId> = engine
            .world
            .graph
            .actor_sites(licensee)
            .into_iter()
            .collect();
        for arc in engine.world.graph.archives.values_mut() {
            if licensee_sites.contains(&arc.site_id) {
                arc.capacity_slots = arc.capacity_slots.max((arc.entries.len() + 4) as u16);
            }
        }

        engine.submit_order(licensor, "license_blueprint", lic_p);
        engine.step_n(1);

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderExecuted
                    && e.payload["verb"] == "license_blueprint"
                    && e.primary_entity == licensor
            }),
            "expected license_blueprint order accepted"
        );

        let licensor_coin = engine.world.currencies[&licensor].treasury_coin;
        let licensee_coin = engine.world.currencies[&licensee].treasury_coin;
        assert!(
            (licensor_coin - 580.0).abs() < 1e-3,
            "expected licensor treasury 400 + 180 = 580.0, got {licensor_coin}"
        );
        assert!(
            (licensee_coin - 320.0).abs() < 1e-3,
            "expected licensee treasury 500 - 180 = 320.0, got {licensee_coin}"
        );
        assert!(
            ((licensor_coin + licensee_coin) - 900.0).abs() < 1e-3,
            "expected strict coin conservation (sum == 900.0)"
        );

        let bp_after = engine
            .world
            .tech_blueprints
            .iter()
            .find(|b| b.id == bp.id)
            .unwrap();
        assert!(
            bp_after.known_by_actors.contains(&licensee),
            "expected licensee added to blueprint.known_by_actors"
        );
        assert!(
            engine
                .world
                .workplaces
                .iter()
                .any(|wp| wp.region_id == r_b && wp.active_tech_name.as_deref() == Some(bp.name.as_str())),
            "expected at least 1 workplace in licensee capital upgraded with licensed blueprint"
        );

        let expected_entry_id = format!("codex_tech_{}", bp.code);
        assert!(
            engine.world.graph.archives.values().any(|arc| {
                licensee_sites.contains(&arc.site_id)
                    && arc.entries.get(&expected_entry_id).is_some_and(|entry| {
                        entry.kind == EntryKind::CodexChip
                            && entry.provenance == EntryProvenance::ReceivedFrom(licensor)
                    })
            }),
            "expected licensed CodexChip copy inscribed in licensee's archive"
        );

        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::CitizenMilestone
                    && e.chronicle_tier == ChronicleTier::Notable
                    && e.payload["kind"] == "blueprint_licensed"
                    && e.payload["blueprint_id"].as_u64() == Some(bp.id as u64)
            }),
            "expected Notable blueprint_licensed CitizenMilestone event"
        );
    }

    #[test]
    fn v25_sculpted_worldmap_has_mountain_ranges_passes_valleys_and_sunken_basin() {
        let cfg = LegendsConfig {
            region_count: 8,
            actor_count: 4,
            prehistory_years: 120,
        };
        let (w, b) = LegendsGenerator::generate("v25_topo_test", 92501, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let wm = &engine.world.worldmap;
        assert!(wm.is_initialized());

        // 1. NE Ironspine Massif: twin ridges peaking 215..=250 + carved highland basin around (212, 48) (~135..=165)
        let mut ne_max = 0u8;
        for y in 12..108u16 {
            for x in 148..248u16 {
                let e = wm.get_elevation(x, y);
                if e > ne_max {
                    ne_max = e;
                }
            }
        }
        assert!(
            (215..=250).contains(&ne_max),
            "expected NE Ironspine Massif peaks in 215..=250, got {ne_max}"
        );
        let ne_basin_elev = wm.get_elevation(212, 48);
        assert!(
            (135..=165).contains(&ne_basin_elev),
            "expected carved NE highland basin at (212,48) in 135..=165, got {ne_basin_elev}"
        );

        // 2. Central Continental Escarpment & Mesas broken by 3 clean natural mountain passes (x ~ 66, 128, 188)
        let mut mesa_max = 0u8;
        for &(mx, my) in &[(96u16, 118u16), (158, 130), (34, 105), (220, 142)] {
            mesa_max = mesa_max.max(wm.get_elevation(mx, my));
        }
        assert!(
            mesa_max >= 155,
            "expected Central Escarpment mesas >= 155, got {mesa_max}"
        );
        for &px in &[66u16, 128, 188] {
            let py = (124 + (px as i32 - 128) / 5) as u16;
            let pass_elev = wm.get_elevation(px, py);
            assert!(
                pass_elev <= 90,
                "expected clean natural pass at ({px},{py}) <= 90, got {pass_elev}"
            );
        }

        // 3. SW Timber Foothills (elev 75..=140 away from river channel)
        let mut sw_foothill_samples = 0usize;
        for y in 156..204u16 {
            for x in 20..52u16 {
                let e = wm.get_elevation(x, y);
                if (75..=140).contains(&e) {
                    sw_foothill_samples += 1;
                }
            }
        }
        assert!(
            sw_foothill_samples >= 200,
            "expected broad SW terraced timber foothills (75..=140), got {sw_foothill_samples}"
        );

        // 4. SE Sunken Oil & Salt Basin (26..=72) ringed by wind-carved rimrocks (135..=178)
        let se_floor = wm.get_elevation(206, 198);
        assert!(
            (26..=72).contains(&se_floor),
            "expected SE sunken basin depression at (206,198) in 26..=72, got {se_floor}"
        );
        let mut rim_max = 0u8;
        for y in 146..212u16 {
            for x in 152..220u16 {
                let dx = x as i32 - 208;
                let dy = y as i32 - 198;
                let d2 = dx * dx + dy * dy;
                if (40 * 40..=54 * 54).contains(&d2) && (dx < 10 || dy < 10) {
                    rim_max = rim_max.max(wm.get_elevation(x, y));
                }
            }
        }
        assert!(
            (135..=210).contains(&rim_max),
            "expected SE perimeter rimrocks in 135..=210, got {rim_max}"
        );

        // 5. Carved river channels stay low (<= 42)
        let mut river_tiles = 0usize;
        for y in 20..240u16 {
            for x in 10..246u16 {
                if wm.get_biome(x, y) == BIOME_RIVER_WATER {
                    river_tiles += 1;
                    assert!(
                        wm.get_elevation(x, y) <= 42,
                        "expected carved river channel <= 42 at ({x},{y}), got {}",
                        wm.get_elevation(x, y)
                    );
                }
            }
        }
        assert!(river_tiles > 200);

        // 6. Pass-seeking road corridor bends around central mesa ridge toward lower elevation
        let mesa_peak_elev = wm.get_elevation(100, 118);
        let mut map_clone = wm.clone();
        let r0 = *engine.world.graph.regions.keys().next().unwrap();
        let r1 = *engine.world.graph.regions.keys().nth(1).unwrap();
        let corr = stamp_road_corridor_between(
            &mut map_clone,
            0xBEEF_2501,
            r0,
            (100, 94),
            r1,
            (100, 152),
            RouteKind::Road,
        );
        assert!(corr.tiles.len() >= 2 && corr.length > 0);
        let avg_corr_elev: u32 = corr
            .tiles
            .iter()
            .map(|&(tx, ty)| map_clone.get_elevation(tx, ty) as u32)
            .sum::<u32>()
            / (corr.tiles.len() as u32);
        assert!(
            avg_corr_elev < mesa_peak_elev as u32,
            "expected pass-seeking corridor avg elevation ({avg_corr_elev}) < mesa peak ({mesa_peak_elev})"
        );

        // 7. found_city rejects extreme impassable cliff peaks (>230)
        let actor_a = engine
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .unwrap();
        let cap_a = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let (ax, ay) = engine
            .world
            .worldmap
            .settlement_anchor(cap_a)
            .map(|a| (a.x, a.y))
            .unwrap();
        let peak_x = (ax + 34).min(230);
        let peak_y = (ay + 34).min(230);
        engine.world.worldmap.set_biome(peak_x, peak_y, BIOME_HIGHLAND_STONE);
        engine.world.worldmap.set_elevation(peak_x, peak_y, 242);

        let mut city_p = BTreeMap::new();
        city_p.insert("x".into(), FieldValue::Int(peak_x as i64));
        city_p.insert("y".into(), FieldValue::Int(peak_y as i64));
        city_p.insert("name".into(), FieldValue::Text("Needle Peak".into()));
        engine.submit_order(actor_a, "found_city", city_p);
        engine.step_n(1);
        assert!(
            engine.bus.history.iter().any(|e| {
                e.kind == EventKind::OrderRejected
                    && e.payload["verb"] == "found_city"
                    && e.payload["reason"]
                        .as_str()
                        .is_some_and(|r| r.contains("elevation too extreme for settlement (>230)"))
            }),
            "expected found_city on elev 242 cliff peak to be rejected"
        );
    }

    #[test]
    fn v25_hydro_head_scales_watermill_and_dynamo_watts_with_real_elevation_drop() {
        let cfg = LegendsConfig::default();
        let (w_flat, b_flat) = LegendsGenerator::generate("v25_hydro_flat", 92502, &cfg);
        let mut e_flat = SimEngine::new(w_flat, b_flat, default_v1_modules());
        let (w_gorge, b_gorge) = LegendsGenerator::generate("v25_hydro_gorge", 92502, &cfg);
        let mut e_gorge = SimEngine::new(w_gorge, b_gorge, default_v1_modules());

        let actor_a = e_flat
            .world
            .graph
            .actors
            .values()
            .find(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .unwrap();
        let rid = e_flat.world.graph.actor_capital_region(actor_a).unwrap();
        let (ax, ay) = e_flat
            .world
            .worldmap
            .settlement_anchor(rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Sculpt flat delta topography (drop = 8) on e_flat vs steep highland river gorge (drop = 182) on e_gorge
        let x0 = ax.saturating_sub(18);
        let x1 = (ax + 18).min(255);
        let y0 = ay.saturating_sub(18);
        let y1 = (ay + 18).min(255);
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                e_flat.world.worldmap.set_biome(tx, ty, BIOME_ALLUVIAL_PLAIN);
                e_flat.world.worldmap.set_elevation(tx, ty, 50);
                e_gorge.world.worldmap.set_biome(tx, ty, BIOME_HIGHLAND_STONE);
                e_gorge.world.worldmap.set_elevation(tx, ty, 120);
            }
        }
        e_flat.world.worldmap.set_biome(ax + 2, ay, BIOME_RIVER_WATER);
        e_flat.world.worldmap.set_elevation(ax + 2, ay, 42);
        e_gorge.world.worldmap.set_biome(ax + 2, ay, BIOME_RIVER_WATER);
        e_gorge.world.worldmap.set_elevation(ax + 2, ay, 28);
        e_gorge.world.worldmap.set_elevation(ax + 4, ay, 210);

        let mult_flat = tech_v2::local_hydro_head_multiplier(&e_flat.world, rid);
        let mult_gorge = tech_v2::local_hydro_head_multiplier(&e_gorge.world, rid);
        assert!(
            (0.85..=0.92).contains(&mult_flat),
            "expected flat delta hydro head ~0.88x, got {mult_flat:.3}"
        );
        assert!(
            (mult_gorge - 1.40).abs() < 1e-6,
            "expected steep gorge hydro head 1.40x, got {mult_gorge:.3}"
        );

        let deps = &[DEPOSIT_IRON_ORE, DEPOSIT_COPPER_ORE, DEPOSIT_COAL_SEAM];
        let skills = &[
            ("wood_carpentry", 40),
            ("millwrighting", 55),
            ("metal_smelting", 60),
            ("kiln_firing", 50),
        ];
        grant_test_tech_prereqs(&mut e_flat.world, rid, deps, skills);
        grant_test_tech_prereqs(&mut e_gorge.world, rid, deps, skills);

        for preset in ["watermill", "hydro_dynamo", "steam_piston"] {
            let mut p1 = BTreeMap::new();
            p1.insert("region".into(), FieldValue::Entity(rid));
            p1.insert("preset".into(), FieldValue::Text(preset.into()));
            e_flat.submit_order(actor_a, "prototype", p1.clone());
            e_gorge.submit_order(actor_a, "prototype", p1);
        }
        e_flat.step_n(1);
        e_gorge.step_n(1);

        let flat_wm = e_flat
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::HydroMechanical)
            .expect("expected flat watermill blueprint");
        let gorge_wm = e_gorge
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::HydroMechanical)
            .expect("expected gorge watermill blueprint");
        assert!(
            gorge_wm.power_watts > flat_wm.power_watts + 400,
            "expected gorge watermill ({}W) >> flat watermill ({}W)",
            gorge_wm.power_watts,
            flat_wm.power_watts
        );

        let flat_hd = e_flat
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::ElectricalGrid)
            .expect("expected flat hydro dynamo blueprint");
        let gorge_hd = e_gorge
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::ElectricalGrid)
            .expect("expected gorge hydro dynamo blueprint");
        assert!(
            gorge_hd.power_watts > flat_hd.power_watts + 400
                && gorge_hd.grid_watts > flat_hd.grid_watts + 350,
            "expected gorge hydro dynamo ({}W/{}W grid) >> flat ({}W/{}W grid)",
            gorge_hd.power_watts,
            gorge_hd.grid_watts,
            flat_hd.power_watts,
            flat_hd.grid_watts
        );
        assert!(
            e_gorge.world.power_grids[&rid].generated_watts
                > e_flat.world.power_grids[&rid].generated_watts,
            "expected gorge power grid watts > flat power grid watts"
        );

        // Steam power (thermal, non-hydro) must NOT be scaled by hydro head
        let flat_steam = e_flat
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::SteamPower)
            .expect("expected flat steam blueprint");
        let gorge_steam = e_gorge
            .world
            .tech_blueprints
            .iter()
            .find(|bp| bp.domain == TechDomain::SteamPower)
            .expect("expected gorge steam blueprint");
        assert_eq!(
            flat_steam.power_watts, gorge_steam.power_watts,
            "expected non-hydro steam blueprint watts unaffected by elevation drop"
        );
    }

    #[test]
    fn v25_high_ground_elevation_grants_skirmish_defense_bonus() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v25_high_ground_test", 92503, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());
        engine.step_n(1);

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let def_actor = sovereigns[0];
        let att_actor = sovereigns[1];
        let def_reg = engine.world.graph.actor_regions(def_actor)[0];
        let att_reg = engine.world.graph.actor_regions(att_actor)[0];

        let mut r1 = BTreeMap::new();
        r1.insert("region".into(), FieldValue::Entity(def_reg));
        r1.insert("target".into(), FieldValue::Entity(att_reg));
        r1.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(def_actor, "raise_levy", r1);

        let mut r2 = BTreeMap::new();
        r2.insert("region".into(), FieldValue::Entity(att_reg));
        r2.insert("target".into(), FieldValue::Entity(def_reg));
        r2.insert("count".into(), FieldValue::Int(6));
        engine.submit_order(att_actor, "raise_levy", r2);
        engine.step_n(1);

        // Equalize gear, supply, morale, and member strength across both levies
        for lv in &mut engine.world.levies {
            lv.gear_tier = GearTier::IronPikes;
            lv.supply_rations = 80;
            lv.morale = 80;
            for &pid in &lv.member_person_ids {
                if let Some(p) = engine.world.people.iter_mut().find(|p| p.id == pid) {
                    p.aptitudes.strength = 60;
                }
            }
        }

        // Open grassland patch (no river, bridge, or highland stone chokepoint) with pure elevation slope
        for ty in 74..=86u16 {
            for tx in 74..=88u16 {
                engine.world.worldmap.set_biome(tx, ty, BIOME_GRASSLAND_PASTURE);
                engine.world.worldmap.set_structure(tx, ty, STRUCT_NONE);
                engine.world.worldmap.set_elevation(tx, ty, 60);
            }
        }
        engine.world.worldmap.set_elevation(80, 80, 185); // +125 elevation advantage -> +22% defense

        {
            let def_lv = &mut engine.world.levies[0];
            def_lv.route_tiles = vec![(79, 80), (80, 80)];
            def_lv.route_idx = 1;
            def_lv.x = 80.0;
            def_lv.y = 80.0;
            def_lv.status = LevyStatus::HoldingChokepoint;
            def_lv.chokepoint_tile = None;
        }
        {
            let att_lv = &mut engine.world.levies[1];
            att_lv.route_tiles = vec![(84, 80), (83, 80), (82, 80), (81, 80), (80, 80)];
            att_lv.route_idx = 1;
            att_lv.x = 83.0;
            att_lv.y = 80.0;
            att_lv.status = LevyStatus::Marching;
            att_lv.chokepoint_tile = None;
        }

        engine.step_n(1);

        assert_eq!(engine.world.skirmishes.len(), 1, "expected 1 high-ground skirmish");
        let sk = &engine.world.skirmishes[0];
        assert_eq!(
            sk.winner_actor_id, def_actor,
            "expected equal defender on high ground to defeat uphill attacker"
        );
        assert!(
            sk.summary.contains("high-ground advantage"),
            "expected skirmish summary to mention high-ground advantage, got: {}",
            sk.summary
        );
        assert!(
            engine.bus.history.iter().any(|ev| {
                ev.kind == EventKind::CitizenMilestone
                    && ev.payload["kind"] == "chokepoint_skirmish"
                    && ev.payload["high_ground_advantage"].as_bool() == Some(true)
                    && ev.payload["high_ground_bonus_pct"].as_u64() == Some(22)
            }),
            "expected skirmish event payload to record +22% high-ground advantage"
        );

        // Also verify steep mountain ascent slows MotorizedEngine levy from 2 tiles/tick to 1 tile/tick
        let mut flat_route = Vec::new();
        let mut steep_route = Vec::new();
        for i in 0..8u16 {
            let fx = 40 + i;
            engine.world.worldmap.set_elevation(fx, 40, 50);
            flat_route.push((fx, 40));

            let sx = 40 + i;
            engine.world.worldmap.set_elevation(sx, 60, (50 + i * 20).min(240) as u8);
            steep_route.push((sx, 60));
        }
        {
            let lv0 = &mut engine.world.levies[0];
            lv0.gear_tier = GearTier::MotorizedEngine;
            lv0.supply_rations = 90;
            lv0.status = LevyStatus::Marching;
            lv0.chokepoint_tile = None;
            lv0.route_tiles = flat_route;
            lv0.route_idx = 0;
            lv0.x = 40.0;
            lv0.y = 40.0;
        }
        {
            let lv1 = &mut engine.world.levies[1];
            lv1.gear_tier = GearTier::MotorizedEngine;
            lv1.supply_rations = 90;
            lv1.status = LevyStatus::Marching;
            lv1.chokepoint_tile = None;
            lv1.route_tiles = steep_route;
            lv1.route_idx = 0;
            lv1.x = 40.0;
            lv1.y = 60.0;
        }
        engine.step_n(1);
        assert_eq!(engine.world.levies[0].route_idx, 2, "expected flat motorized levy to advance 2 tiles");
        assert_eq!(engine.world.levies[1].route_idx, 1, "expected steep ascent (+20/tile) to slow motorized levy to 1 tile");
    }

    #[test]
    fn v25_steep_slope_slows_convoy_and_altitude_increases_winter_heating() {
        let cfg = LegendsConfig::default();
        let (w, b) = LegendsGenerator::generate("v25_slope_climate_test", 92504, &cfg);
        let mut engine = SimEngine::new(w, b, default_v1_modules());

        let sovereigns: Vec<ActorId> = engine
            .world
            .graph
            .actors
            .values()
            .filter(|a| a.active && a.actor_kind == ActorKind::Sovereign)
            .map(|a| a.id)
            .collect();
        let actor_a = sovereigns[0];
        let actor_b = sovereigns[1];
        let low_rid = engine.world.graph.actor_capital_region(actor_a).unwrap();
        let high_rid = engine.world.graph.actor_capital_region(actor_b).unwrap();

        // Part A: Steep uphill climb (>=14 elev) slows SteamConvoy from 3 tiles/tick to 2 tiles/tick
        engine.world.levies.clear();
        engine.world.trade_convoys.clear();
        let mut flat_tiles = Vec::new();
        let mut steep_tiles = Vec::new();
        for i in 0..10u16 {
            let fx = 30 + i;
            engine.world.worldmap.set_elevation(fx, 90, 50);
            flat_tiles.push((fx, 90));

            let sx = 30 + i;
            engine.world.worldmap.set_elevation(sx, 110, (50 + i * 20).min(240) as u8);
            steep_tiles.push((sx, 110));
        }
        engine.world.trade_convoys.push(TradeConvoy {
            id: 901,
            origin_region_id: low_rid,
            dest_region_id: high_rid,
            seller_actor_id: actor_a,
            buyer_actor_id: actor_a,
            commodity: CommodityKind::Grain,
            qty: 10,
            unit_price: 2.0,
            tariff_paid: 0.0,
            mode: SupplyMode::SteamConvoy,
            x: 30.0,
            y: 90.0,
            route_tiles: flat_tiles,
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });
        engine.world.trade_convoys.push(TradeConvoy {
            id: 902,
            origin_region_id: low_rid,
            dest_region_id: high_rid,
            seller_actor_id: actor_a,
            buyer_actor_id: actor_a,
            commodity: CommodityKind::Grain,
            qty: 10,
            unit_price: 2.0,
            tariff_paid: 0.0,
            mode: SupplyMode::SteamConvoy,
            x: 30.0,
            y: 110.0,
            route_tiles: steep_tiles,
            route_idx: 0,
            is_state_caravan: false,
            intercepted: false,
            is_bullion_settlement: false,
        });

        engine.step_n(1);

        let flat_cv = engine.world.trade_convoys.iter().find(|c| c.id == 901).unwrap();
        let steep_cv = engine.world.trade_convoys.iter().find(|c| c.id == 902).unwrap();
        assert_eq!(flat_cv.route_idx, 3, "expected flat SteamConvoy to move 3 tiles/tick");
        assert_eq!(
            steep_cv.route_idx, 2,
            "expected steep uphill SteamConvoy to slow to 2 tiles/tick"
        );

        // Part B: Altitude microclimate — StaticCold winter heating (3 vs 2) and alpine FarmPlot 85% cap
        let (lx, ly) = engine
            .world
            .worldmap
            .settlement_anchor(low_rid)
            .map(|a| (a.x, a.y))
            .unwrap();
        let (hx, hy) = engine
            .world
            .worldmap
            .settlement_anchor(high_rid)
            .map(|a| (a.x, a.y))
            .unwrap();

        // Set identical high soil fertility (210 -> base cap 10, robust to ±5 ecology drift) around both anchors
        for (ax, ay, elev) in [(lx, ly, 55u8), (hx, hy, 190u8)] {
            let x0 = ax.saturating_sub(10);
            let x1 = (ax + 10).min(255);
            let y0 = ay.saturating_sub(10);
            let y1 = (ay + 10).min(255);
            for ty in y0..=y1 {
                for tx in x0..=x1 {
                    engine.world.worldmap.set_biome(tx, ty, BIOME_ALLUVIAL_PLAIN);
                    engine.world.worldmap.set_fertility(tx, ty, 210);
                    engine.world.worldmap.set_elevation(tx, ty, elev);
                }
            }
        }

        // Isolate heating & farm shift cleanly: pause non-farm workplaces, corridors, and seam auto-extraction
        engine.world.trade_convoys.clear();
        engine.world.built_corridors.clear();
        engine.world.worldmap.corridors.clear();
        for s in &mut engine.world.worldmap.seams {
            s.claimed_by_actor = None;
        }
        let farm_skill_id = engine
            .world
            .skill_registry
            .find_by_code("grain_farming")
            .map(|s| s.id)
            .unwrap_or(1);

        let mut low_farm_id = None;
        let mut high_farm_id = None;
        for wp in &mut engine.world.workplaces {
            if wp.region_id != low_rid && wp.region_id != high_rid {
                continue;
            }
            wp.active_tech_name = None;
            wp.striking_until_tick = 0;
            if wp.kind == WorkplaceKind::FarmPlot {
                if wp.region_id == low_rid && low_farm_id.is_none() {
                    low_farm_id = Some(wp.id);
                } else if wp.region_id == high_rid && high_farm_id.is_none() {
                    high_farm_id = Some(wp.id);
                } else {
                    wp.worker_ids.clear();
                }
            } else {
                wp.worker_ids.clear();
            }
        }

        // Ensure both regions have a staffed FarmPlot with strong workers (desired >= 10)
        for (rid, ax, ay, slot) in [
            (low_rid, lx, ly, &mut low_farm_id),
            (high_rid, hx, hy, &mut high_farm_id),
        ] {
            let fid = if let Some(existing) = *slot {
                existing
            } else {
                let next_id = engine.world.workplaces.iter().map(|w| w.id).max().unwrap_or(0) + 1;
                engine.world.workplaces.push(Workplace {
                    id: next_id,
                    name: format!("Test Farm {rid}"),
                    kind: WorkplaceKind::FarmPlot,
                    region_id: rid,
                    x: ax,
                    y: ay,
                    owner_actor: engine.world.graph.region_controller.get(&rid).copied().flatten(),
                    primary_skill_id: farm_skill_id,
                    max_workers: 6,
                    worker_ids: Vec::new(),
                    wage_offer: 14,
                    input_item: None,
                    input_stock: 0,
                    output_item: "grain".into(),
                    output_stock: 0,
                    output_per_shift: 0,
                    total_produced: 0,
                    active_tech_name: None,
                    recent_log: Vec::new(),
                    striking_until_tick: 0,
                });
                *slot = Some(next_id);
                next_id
            };
            let workers: Vec<u32> = engine
                .world
                .people
                .iter_mut()
                .filter(|p| p.alive && p.region_id == rid)
                .take(4)
                .map(|p| {
                    p.workplace_id = Some(fid);
                    p.mood = 40;
                    p.aptitudes.strength = 85;
                    p.aptitudes.wit = 85;
                    p.aptitudes.dexterity = 85;
                    p.aptitudes.attunement = 85;
                    p.set_skill_level(farm_skill_id, 85);
                    p.id
                })
                .collect();
            if let Some(wp) = engine.world.workplaces.iter_mut().find(|w| w.id == fid) {
                wp.worker_ids = workers;
            }
        }

        for rid in [low_rid, high_rid] {
            let inv = engine.world.region_inventories.entry(rid).or_default();
            inv.stocks.insert(CommodityKind::Coal, 10);
            inv.stocks.insert(CommodityKind::Timber, 0);
            inv.stocks.insert(CommodityKind::Bread, 20);
            inv.stocks.insert(CommodityKind::Tools, 20);
        }

        // Advance directly onto tick 96 (96 % 12 == 0 and Season::for_tick(96) == Season::StaticCold)
        engine.world.tick = 95;
        engine.step_n(1);
        assert_eq!(engine.world.season(), Season::StaticCold);

        let low_coal_after = engine.world.region_inventories[&low_rid].get(CommodityKind::Coal);
        let high_coal_after = engine.world.region_inventories[&high_rid].get(CommodityKind::Coal);
        assert_eq!(
            low_coal_after, 8,
            "expected lowland valley (elev 55) to burn 2 winter heating coal (10 -> 8), got {low_coal_after}"
        );
        assert_eq!(
            high_coal_after, 7,
            "expected alpine highland (elev 190) to burn 3 winter heating coal (10 -> 7), got {high_coal_after}"
        );

        let low_farm_out = engine
            .world
            .workplaces
            .iter()
            .find(|w| Some(w.id) == low_farm_id)
            .map(|w| w.output_per_shift)
            .unwrap();
        let high_farm_out = engine
            .world
            .workplaces
            .iter()
            .find(|w| Some(w.id) == high_farm_id)
            .map(|w| w.output_per_shift)
            .unwrap();
        assert_eq!(low_farm_out, 10, "expected lowland farm cap == 10, got {low_farm_out}");
        assert_eq!(
            high_farm_out, 8,
            "expected alpine highland (elev 190) farm cap scaled by 85% to 8, got {high_farm_out}"
        );
    }
}
