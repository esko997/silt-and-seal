use crate::engine::SimEngine;
use protocol::WorldEvent;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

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
        let world_json = serde_json::to_string(&engine.world).unwrap();
        let modules_json = serde_json::to_string(&mstates).unwrap();

        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO world_meta (world_id, seed, current_tick, state_hash) VALUES (?1, ?2, ?3, ?4)",
            params![engine.world.world_id, engine.world.seed as i64, engine.world.tick as i64, hash],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO snapshots (tick, world_json, modules_json, state_hash) VALUES (?1, ?2, ?3, ?4)",
            params![engine.world.tick as i64, world_json, modules_json, hash],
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
            let json: String = row.get(0)?;
            let world: crate::world::WorldState =
                serde_json::from_str(&json).map_err(|_| rusqlite::Error::InvalidQuery)?;
            Ok(Some(world))
        } else {
            Ok(None)
        }
    }
}
