pub mod archives_v1;
pub mod ecology_v1;
pub mod economy_v1;
pub mod epistemic_v1;
pub mod logistics_v1;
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
}
