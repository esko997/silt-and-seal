pub mod archives_v1;
pub mod ecology_v1;
pub mod economy_v1;
pub mod epistemic_v1;
pub mod logistics_v1;
pub mod nonstate_v1;
pub mod politics_v1;
pub mod pops_v1;

use sim_core::SimModule;

/// Convenience constructor registering the complete default v1 module stack.
pub fn default_v1_modules() -> Vec<Box<dyn SimModule>> {
    vec![
        Box::new(ecology_v1::EcologyV1::default()),
        Box::new(logistics_v1::LogisticsV1::default()),
        Box::new(economy_v1::EconomyV1::default()),
        Box::new(pops_v1::PopsV1::default()),
        Box::new(nonstate_v1::NonStateV1::default()),
        Box::new(politics_v1::PoliticsV1::default()),
        Box::new(archives_v1::ArchivesV1::default()),
        Box::new(epistemic_v1::EpistemicV1::default()),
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
        let (w, b) = LegendsGenerator::generate("syndicate_test", 13579, &cfg);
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
        let (w, b) = LegendsGenerator::generate("merc_test", 24680, &cfg);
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
}
