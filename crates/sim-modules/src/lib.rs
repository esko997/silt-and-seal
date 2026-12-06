pub mod archives_v1;
pub mod ecology_v1;
pub mod epistemic_v1;
pub mod logistics_v1;
pub mod politics_v1;

use sim_core::SimModule;

/// Convenience constructor registering the complete default v1 module stack.
pub fn default_v1_modules() -> Vec<Box<dyn SimModule>> {
    vec![
        Box::new(ecology_v1::EcologyV1::default()),
        Box::new(logistics_v1::LogisticsV1::default()),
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

        let mut store = SqliteStore::open_in_memory().unwrap();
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
}
