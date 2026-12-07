use crate::engine::SimEngine;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use protocol::WorldEvent;
use rusqlite::types::{Type, ValueRef};
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

fn compress_json(json: &str) -> rusqlite::Result<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(json.as_bytes())
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    encoder
        .finish()
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))
}

fn decompress_value(col_idx: usize, val: ValueRef<'_>) -> rusqlite::Result<String> {
    match val {
        ValueRef::Text(bytes) => String::from_utf8(bytes.to_vec()).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(col_idx, Type::Text, Box::new(e))
        }),
        ValueRef::Blob(bytes) => {
            if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
                let mut decoder = GzDecoder::new(bytes);
                let mut out = String::new();
                decoder.read_to_string(&mut out).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(col_idx, Type::Blob, Box::new(e))
                })?;
                Ok(out)
            } else {
                String::from_utf8(bytes.to_vec()).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(col_idx, Type::Blob, Box::new(e))
                })
            }
        }
        other => Err(rusqlite::Error::InvalidColumnType(
            col_idx,
            "snapshot_json".into(),
            other.data_type(),
        )),
    }
}

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl SqliteStore {
    pub fn open(path: impl AsRef<Path>) -> rusqlite::Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.init_schema()?;
        Ok(store)
    }

    fn init_schema(&self) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS world_meta (
                world_id TEXT PRIMARY KEY,
                seed INTEGER NOT NULL,
                current_tick INTEGER NOT NULL,
                state_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS snapshots (
                tick INTEGER PRIMARY KEY,
                world_json TEXT NOT NULL,
                modules_json TEXT NOT NULL,
                state_hash TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS events (
                seq INTEGER PRIMARY KEY,
                tick INTEGER NOT NULL,
                source_module TEXT NOT NULL,
                kind TEXT NOT NULL,
                chronicle_tier TEXT NOT NULL,
                primary_entity INTEGER NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_events_tick ON events(tick);
            CREATE TABLE IF NOT EXISTS agent_thoughts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tick INTEGER NOT NULL,
                actor_id INTEGER NOT NULL,
                body TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS gm_actions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tick INTEGER NOT NULL,
                action TEXT NOT NULL,
                payload_json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS chronicle_dispatches (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                from_tick INTEGER NOT NULL,
                to_tick INTEGER NOT NULL,
                model TEXT NOT NULL,
                headline TEXT NOT NULL,
                body TEXT NOT NULL,
                bullets_json TEXT NOT NULL,
                spotlight_region INTEGER,
                tags_json TEXT NOT NULL,
                created_at_epoch INTEGER NOT NULL
            );
            "#,
        )?;
        Ok(())
    }

    pub fn save_snapshot(&self, engine: &SimEngine) -> rusqlite::Result<()> {
        let mstates = engine.module_states();
        let hash = engine.world.canonical_hash(&mstates);
        let world_json = serde_json::to_string(&engine.world)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let modules_json = serde_json::to_string(&mstates)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        let world_blob = compress_json(&world_json)?;
        let modules_blob = compress_json(&modules_json)?;

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO world_meta (world_id, seed, current_tick, state_hash) VALUES (?1, ?2, ?3, ?4)",
            params![engine.world.world_id, engine.world.seed as i64, engine.world.tick as i64, hash],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO snapshots (tick, world_json, modules_json, state_hash) VALUES (?1, ?2, ?3, ?4)",
            params![engine.world.tick as i64, world_blob, modules_blob, hash],
        )?;
        Ok(())
    }

    pub fn append_events(&self, events: &[WorldEvent]) -> rusqlite::Result<()> {
        let mut conn = self.conn.lock().unwrap();
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR IGNORE INTO events (seq, tick, source_module, kind, chronicle_tier, primary_entity, payload_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for ev in events {
                stmt.execute(params![
                    ev.seq as i64,
                    ev.tick as i64,
                    ev.source_module,
                    serde_json::to_string(&ev.kind).unwrap(),
                    serde_json::to_string(&ev.chronicle_tier).unwrap(),
                    ev.primary_entity.0 as i64,
                    ev.payload.to_string(),
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn event_count(&self) -> rusqlite::Result<i64> {
        let conn = self.conn.lock().unwrap();
        conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
    }

    pub fn record_thought(&self, tick: u64, actor_id: protocol::ActorId, body: &str) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO agent_thoughts (tick, actor_id, body) VALUES (?1, ?2, ?3)",
            params![tick as i64, actor_id.0 as i64, body],
        )?;
        Ok(())
    }

    pub fn list_thoughts(&self, limit: usize) -> rusqlite::Result<Vec<protocol::ThoughtRecord>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT tick, actor_id, body FROM agent_thoughts ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(protocol::ThoughtRecord {
                tick: r.get::<_, i64>(0)? as u64,
                actor_id: protocol::EntityId(r.get::<_, i64>(1)? as u64),
                body: r.get(2)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        out.reverse();
        Ok(out)
    }

    pub fn record_gm_action(&self, tick: u64, action: &str, payload: &serde_json::Value) -> rusqlite::Result<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO gm_actions (tick, action, payload_json) VALUES (?1, ?2, ?3)",
            params![tick as i64, action, payload.to_string()],
        )?;
        Ok(())
    }

    pub fn record_chronicle_dispatch(
        &self,
        req: &protocol::ChronicleDispatchRequest,
    ) -> rusqlite::Result<protocol::ChronicleDispatch> {
        let now_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let bullets_json = serde_json::to_string(&req.bullets).unwrap_or_else(|_| "[]".into());
        let tags_json = serde_json::to_string(&req.tags).unwrap_or_else(|_| "[]".into());
        let spot = req.spotlight_region.map(|r| r.0 as i64);
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO chronicle_dispatches (from_tick, to_tick, model, headline, body, bullets_json, spotlight_region, tags_json, created_at_epoch)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                req.from_tick as i64,
                req.to_tick as i64,
                req.model,
                req.headline,
                req.body,
                bullets_json,
                spot,
                tags_json,
                now_epoch as i64,
            ],
        )?;
        let id = conn.last_insert_rowid() as u64;
        Ok(protocol::ChronicleDispatch {
            id,
            from_tick: req.from_tick,
            to_tick: req.to_tick,
            model: req.model.clone(),
            headline: req.headline.clone(),
            body: req.body.clone(),
            bullets: req.bullets.clone(),
            spotlight_region: req.spotlight_region,
            tags: req.tags.clone(),
            created_at_epoch: now_epoch,
        })
    }

    pub fn list_chronicle_dispatches(&self, limit: usize) -> rusqlite::Result<Vec<protocol::ChronicleDispatch>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, from_tick, to_tick, model, headline, body, bullets_json, spotlight_region, tags_json, created_at_epoch
             FROM chronicle_dispatches ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let bullets_s: String = r.get(6)?;
            let spot: Option<i64> = r.get(7)?;
            let tags_s: String = r.get(8)?;
            Ok(protocol::ChronicleDispatch {
                id: r.get::<_, i64>(0)? as u64,
                from_tick: r.get::<_, i64>(1)? as u64,
                to_tick: r.get::<_, i64>(2)? as u64,
                model: r.get(3)?,
                headline: r.get(4)?,
                body: r.get(5)?,
                bullets: serde_json::from_str(&bullets_s).unwrap_or_default(),
                spotlight_region: spot.map(|v| protocol::EntityId(v as u64)),
                tags: serde_json::from_str(&tags_s).unwrap_or_default(),
                created_at_epoch: r.get::<_, i64>(9)? as u64,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_snapshot_ticks(&self) -> rusqlite::Result<Vec<u64>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT tick FROM snapshots ORDER BY tick ASC")?;
        let rows = stmt.query_map([], |r| Ok(r.get::<_, i64>(0)? as u64))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn load_world_snapshot(&self, tick: u64) -> rusqlite::Result<Option<crate::world::WorldState>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT world_json FROM snapshots WHERE tick = ?1")?;
        let mut rows = stmt.query(params![tick as i64])?;
        if let Some(row) = rows.next()? {
            let json = decompress_value(0, row.get_ref(0)?)?;
            let world: crate::world::WorldState = serde_json::from_str(&json).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e))
            })?;
            Ok(Some(world))
        } else {
            Ok(None)
        }
    }

    pub fn load_snapshot_at(
        &self,
        tick: u64,
    ) -> rusqlite::Result<Option<(crate::world::WorldState, BTreeMap<String, serde_json::Value>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT world_json, modules_json FROM snapshots WHERE tick = ?1")?;
        let mut rows = stmt.query(params![tick as i64])?;
        if let Some(row) = rows.next()? {
            let world_json = decompress_value(0, row.get_ref(0)?)?;
            let modules_json = decompress_value(1, row.get_ref(1)?)?;
            let world: crate::world::WorldState =
                serde_json::from_str(&world_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e))
                })?;
            let modules: BTreeMap<String, serde_json::Value> = serde_json::from_str(&modules_json)
                .map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(e))
                })?;
            Ok(Some((world, modules)))
        } else {
            Ok(None)
        }
    }

    pub fn load_latest_snapshot(
        &self,
    ) -> rusqlite::Result<Option<(crate::world::WorldState, BTreeMap<String, serde_json::Value>)>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT world_json, modules_json FROM snapshots ORDER BY tick DESC LIMIT 1",
        )?;
        let mut rows = stmt.query([])?;
        if let Some(row) = rows.next()? {
            let world_json = decompress_value(0, row.get_ref(0)?)?;
            let modules_json = decompress_value(1, row.get_ref(1)?)?;
            let world: crate::world::WorldState =
                serde_json::from_str(&world_json).map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(0, Type::Text, Box::new(e))
                })?;
            let modules: BTreeMap<String, serde_json::Value> = serde_json::from_str(&modules_json)
                .map_err(|e| {
                    rusqlite::Error::FromSqlConversionFailure(1, Type::Text, Box::new(e))
                })?;
            Ok(Some((world, modules)))
        } else {
            Ok(None)
        }
    }

    pub fn snapshot_blob_bytes(&self, tick: u64) -> rusqlite::Result<Option<usize>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT LENGTH(CAST(world_json AS BLOB)) + LENGTH(CAST(modules_json AS BLOB)) FROM snapshots WHERE tick = ?1",
        )?;
        let mut rows = stmt.query(params![tick as i64])?;
        if let Some(row) = rows.next()? {
            let total: i64 = row.get(0)?;
            Ok(Some(total.max(0) as usize))
        } else {
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legends::{LegendsConfig, LegendsGenerator};

    #[test]
    fn gzip_snapshot_roundtrip_and_compression_ratio() {
        let cfg = LegendsConfig {
            region_count: 6,
            actor_count: 3,
            prehistory_years: 50,
        };
        let (world, bus) = LegendsGenerator::generate("gzip_roundtrip", 1337, &cfg);
        let mut engine = SimEngine::new(world, bus, Vec::new());
        engine.world.tick = 42;

        let mstates = engine.module_states();
        let raw_bytes = serde_json::to_string(&engine.world).unwrap().len()
            + serde_json::to_string(&mstates).unwrap().len();

        let store = SqliteStore::open_in_memory().expect("open in-memory store");
        store.save_snapshot(&engine).expect("save gzipped snapshot");

        let blob_bytes = store
            .snapshot_blob_bytes(42)
            .expect("query snapshot bytes")
            .expect("snapshot row must exist");
        assert!(
            blob_bytes * 100 < raw_bytes * 40,
            "expected gzip snapshot (<40% of raw): blob_bytes={blob_bytes}, raw_bytes={raw_bytes}"
        );

        let (loaded, loaded_modules) = store
            .load_latest_snapshot()
            .expect("load latest snapshot")
            .expect("latest snapshot must exist");
        assert_eq!(loaded.tick, engine.world.tick);
        assert_eq!(loaded.seed, engine.world.seed);
        assert_eq!(loaded.world_id, engine.world.world_id);
        assert_eq!(loaded.graph.regions.len(), engine.world.graph.regions.len());
        assert_eq!(loaded.graph.actors.len(), engine.world.graph.actors.len());
        assert_eq!(loaded.people.len(), engine.world.people.len());
        assert_eq!(loaded.biospheres.len(), engine.world.biospheres.len());
        assert_eq!(loaded_modules, mstates);

        let loaded_at = store
            .load_world_snapshot(42)
            .expect("load world snapshot at 42")
            .expect("snapshot at 42 must exist");
        assert_eq!(loaded_at.tick, 42);
        assert_eq!(loaded_at.people.len(), engine.world.people.len());
    }

    #[test]
    fn legacy_uncompressed_text_snapshot_still_loads() {
        let cfg = LegendsConfig {
            region_count: 4,
            actor_count: 2,
            prehistory_years: 20,
        };
        let (mut world, _bus) = LegendsGenerator::generate("legacy_text", 9001, &cfg);
        world.tick = 7;

        let world_json = serde_json::to_string(&world).unwrap();
        let modules_json = "{}".to_string();

        let store = SqliteStore::open_in_memory().expect("open in-memory store");
        {
            let conn = store.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO snapshots (tick, world_json, modules_json, state_hash) VALUES (?1, ?2, ?3, ?4)",
                params![7i64, world_json, modules_json, "legacy_hash"],
            )
            .expect("insert legacy uncompressed TEXT snapshot");
        }

        let loaded_world = store
            .load_world_snapshot(7)
            .expect("load legacy world snapshot")
            .expect("legacy snapshot at tick 7 must exist");
        assert_eq!(loaded_world.tick, 7);
        assert_eq!(loaded_world.seed, 9001);
        assert_eq!(loaded_world.world_id, "legacy_text");
        assert_eq!(loaded_world.graph.regions.len(), world.graph.regions.len());
        assert_eq!(loaded_world.people.len(), world.people.len());

        let (latest_world, latest_modules) = store
            .load_latest_snapshot()
            .expect("load latest legacy snapshot")
            .expect("latest legacy snapshot must exist");
        assert_eq!(latest_world.tick, 7);
        assert_eq!(latest_world.seed, 9001);
        assert_eq!(latest_world.people.len(), world.people.len());
        assert!(latest_modules.is_empty());
    }
}
