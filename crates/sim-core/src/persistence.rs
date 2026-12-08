use crate::engine::SimEngine;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use protocol::WorldEvent;
use rusqlite::types::{Type, ValueRef};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiltLangProgramRecord {
    pub id: i64,
    pub world_id: String,
    pub seed: u64,
    pub tick: u64,
    pub timestamp_ms: i64,
    pub actor_id: u64,
    pub actor_name: String,
    pub model: String,
    pub kind: String,
    pub name: String,
    pub source: String,
    pub stmt_count: i64,
    pub ok_count: i64,
    pub err_count: i64,
    pub first_error: String,
    pub verbs_used: Vec<String>,
    pub collections_used: Vec<String>,
    pub trigger_count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiltLangLibraryFilter {
    pub world_id: Option<String>,
    pub kind: Option<String>,
    pub model: Option<String>,
    pub only_errors: bool,
    pub query: Option<String>,
    pub limit: usize,
}

impl Default for SiltLangLibraryFilter {
    fn default() -> Self {
        Self {
            world_id: None,
            kind: None,
            model: None,
            only_errors: false,
            query: None,
            limit: 200,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelLangStats {
    pub model: String,
    pub total: i64,
    pub ok_programs: i64,
    pub err_programs: i64,
    pub error_rate_pct: f64,
    pub fsm_count: i64,
    pub policy_count: i64,
    pub total_triggers: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountItem {
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SiltLangLibraryResponse {
    pub scope: String,
    pub total_recorded: i64,
    pub total_worlds: i64,
    pub total_ok: i64,
    pub total_errors: i64,
    pub by_model: Vec<ModelLangStats>,
    pub top_errors: Vec<CountItem>,
    pub top_verbs: Vec<CountItem>,
    pub top_collections: Vec<CountItem>,
    pub programs: Vec<SiltLangProgramRecord>,
}

const SILTLANG_SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS siltlang_programs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    world_id TEXT NOT NULL,
    seed INTEGER NOT NULL,
    tick INTEGER NOT NULL,
    timestamp_ms INTEGER NOT NULL,
    actor_id INTEGER NOT NULL,
    actor_name TEXT NOT NULL,
    model TEXT NOT NULL,
    kind TEXT NOT NULL,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    stmt_count INTEGER NOT NULL,
    ok_count INTEGER NOT NULL,
    err_count INTEGER NOT NULL,
    first_error TEXT NOT NULL,
    verbs_json TEXT NOT NULL,
    collections_json TEXT NOT NULL,
    trigger_count INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_siltlang_world ON siltlang_programs(world_id);
CREATE INDEX IF NOT EXISTS idx_siltlang_kind ON siltlang_programs(kind);
CREATE INDEX IF NOT EXISTS idx_siltlang_model ON siltlang_programs(model);
CREATE INDEX IF NOT EXISTS idx_siltlang_actor_kind_name ON siltlang_programs(world_id, actor_id, kind, name);
"#;

fn init_siltlang_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(SILTLANG_SCHEMA_SQL)
}

fn normalize_error_label(raw: &str) -> String {
    let cleaned = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    cleaned.chars().take(120).collect()
}

fn record_program_conn(conn: &Connection, rec: &SiltLangProgramRecord) -> Result<i64, String> {
    let verbs_json = serde_json::to_string(&rec.verbs_used).unwrap_or_else(|_| "[]".into());
    let cols_json = serde_json::to_string(&rec.collections_used).unwrap_or_else(|_| "[]".into());
    let model = if rec.model.trim().is_empty() {
        "unknown"
    } else {
        rec.model.trim()
    };
    conn.execute(
        "INSERT INTO siltlang_programs (
            world_id, seed, tick, timestamp_ms, actor_id, actor_name, model,
            kind, name, source, stmt_count, ok_count, err_count, first_error,
            verbs_json, collections_json, trigger_count
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        params![
            rec.world_id,
            rec.seed as i64,
            rec.tick as i64,
            rec.timestamp_ms,
            rec.actor_id as i64,
            rec.actor_name,
            model,
            rec.kind,
            rec.name,
            rec.source,
            rec.stmt_count,
            rec.ok_count,
            rec.err_count,
            rec.first_error,
            verbs_json,
            cols_json,
            rec.trigger_count,
        ],
    )
    .map_err(|e| format!("failed to insert siltlang program: {e}"))?;
    Ok(conn.last_insert_rowid())
}

fn update_trigger_count_conn(
    conn: &Connection,
    world_id: &str,
    actor_id: u64,
    kind: &str,
    name: &str,
    triggers: i64,
) -> Result<(), String> {
    conn.execute(
        "UPDATE siltlang_programs
         SET trigger_count = MAX(trigger_count, ?1)
         WHERE id = (
             SELECT id FROM siltlang_programs
             WHERE world_id = ?2 AND actor_id = ?3 AND kind = ?4 AND name = ?5
             ORDER BY id DESC LIMIT 1
         )",
        params![triggers, world_id, actor_id as i64, kind, name],
    )
    .map_err(|e| format!("failed to update siltlang trigger_count: {e}"))?;
    Ok(())
}

fn query_library_conn(
    conn: &Connection,
    filter: &SiltLangLibraryFilter,
    scope: &str,
) -> Result<SiltLangLibraryResponse, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, world_id, seed, tick, timestamp_ms, actor_id, actor_name, model,
                    kind, name, source, stmt_count, ok_count, err_count, first_error,
                    verbs_json, collections_json, trigger_count
             FROM siltlang_programs
             ORDER BY id DESC",
        )
        .map_err(|e| format!("failed to prepare siltlang library query: {e}"))?;

    let rows = stmt
        .query_map([], |r| {
            let verbs_s: String = r.get(15)?;
            let cols_s: String = r.get(16)?;
            Ok(SiltLangProgramRecord {
                id: r.get(0)?,
                world_id: r.get(1)?,
                seed: r.get::<_, i64>(2)? as u64,
                tick: r.get::<_, i64>(3)? as u64,
                timestamp_ms: r.get(4)?,
                actor_id: r.get::<_, i64>(5)? as u64,
                actor_name: r.get(6)?,
                model: r.get(7)?,
                kind: r.get(8)?,
                name: r.get(9)?,
                source: r.get(10)?,
                stmt_count: r.get(11)?,
                ok_count: r.get(12)?,
                err_count: r.get(13)?,
                first_error: r.get(14)?,
                verbs_used: serde_json::from_str(&verbs_s).unwrap_or_default(),
                collections_used: serde_json::from_str(&cols_s).unwrap_or_default(),
                trigger_count: r.get(17)?,
            })
        })
        .map_err(|e| format!("failed to query siltlang library: {e}"))?;

    let world_filter = filter
        .world_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let kind_filter = filter
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let model_filter = filter
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let query_filter = filter
        .query
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let limit = if filter.limit == 0 {
        200
    } else {
        filter.limit.clamp(1, 2000)
    };

    let mut total_recorded: i64 = 0;
    let mut worlds: BTreeSet<String> = BTreeSet::new();
    let mut total_ok: i64 = 0;
    let mut total_errors: i64 = 0;

    let mut model_acc: BTreeMap<String, ModelLangStats> = BTreeMap::new();
    let mut error_counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut verb_counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut col_counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut programs: Vec<SiltLangProgramRecord> = Vec::new();

    for row in rows {
        let rec = row.map_err(|e| format!("failed to read siltlang program row: {e}"))?;
        if let Some(wf) = world_filter {
            if rec.world_id != wf {
                continue;
            }
        }
        if let Some(kf) = kind_filter {
            let matches_kind = if kf.eq_ignore_ascii_case("exec")
                || kf.eq_ignore_ascii_case("exec_batch")
            {
                rec.kind.eq_ignore_ascii_case("exec")
                    || rec.kind.eq_ignore_ascii_case("exec_batch")
            } else {
                rec.kind.eq_ignore_ascii_case(kf)
            };
            if !matches_kind {
                continue;
            }
        }
        if let Some(mf) = model_filter {
            if !rec.model.eq_ignore_ascii_case(mf) {
                continue;
            }
        }
        if filter.only_errors && rec.err_count <= 0 {
            continue;
        }
        if let Some(ref q) = query_filter {
            let matched = rec.source.to_ascii_lowercase().contains(q)
                || rec.name.to_ascii_lowercase().contains(q)
                || rec.actor_name.to_ascii_lowercase().contains(q)
                || rec.model.to_ascii_lowercase().contains(q)
                || rec.world_id.to_ascii_lowercase().contains(q)
                || rec.first_error.to_ascii_lowercase().contains(q)
                || rec
                    .verbs_used
                    .iter()
                    .any(|v| v.to_ascii_lowercase().contains(q))
                || rec
                    .collections_used
                    .iter()
                    .any(|c| c.to_ascii_lowercase().contains(q));
            if !matched {
                continue;
            }
        }

        total_recorded += 1;
        worlds.insert(rec.world_id.clone());
        total_ok += rec.ok_count;
        total_errors += rec.err_count;

        let model_key = if rec.model.trim().is_empty() {
            "unknown".to_string()
        } else {
            rec.model.trim().to_string()
        };
        let ms = model_acc.entry(model_key.clone()).or_insert_with(|| ModelLangStats {
            model: model_key,
            total: 0,
            ok_programs: 0,
            err_programs: 0,
            error_rate_pct: 0.0,
            fsm_count: 0,
            policy_count: 0,
            total_triggers: 0,
        });
        ms.total += 1;
        if rec.err_count > 0 {
            ms.err_programs += 1;
        } else {
            ms.ok_programs += 1;
        }
        if rec.kind.eq_ignore_ascii_case("policy") {
            ms.policy_count += 1;
        } else if rec.kind.eq_ignore_ascii_case("fsm") {
            ms.fsm_count += 1;
        }
        ms.total_triggers += rec.trigger_count;

        if rec.err_count > 0 && !rec.first_error.trim().is_empty() {
            let label = normalize_error_label(&rec.first_error);
            if !label.is_empty() {
                *error_counts.entry(label).or_insert(0) += 1;
            }
        }
        for v in &rec.verbs_used {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                *verb_counts.entry(trimmed.to_string()).or_insert(0) += 1;
            }
        }
        for c in &rec.collections_used {
            let trimmed = c.trim();
            if !trimmed.is_empty() {
                *col_counts.entry(trimmed.to_string()).or_insert(0) += 1;
            }
        }

        if programs.len() < limit {
            programs.push(rec);
        }
    }

    let mut by_model: Vec<ModelLangStats> = model_acc
        .into_values()
        .map(|mut ms| {
            if ms.total > 0 {
                ms.error_rate_pct =
                    (((ms.err_programs as f64) * 100.0 / (ms.total as f64)) * 10.0).round() / 10.0;
            }
            ms
        })
        .collect();
    by_model.sort_by(|a, b| b.total.cmp(&a.total).then_with(|| a.model.cmp(&b.model)));

    let to_top_items = |map: BTreeMap<String, i64>, cap: usize| -> Vec<CountItem> {
        let mut items: Vec<CountItem> = map
            .into_iter()
            .map(|(label, count)| CountItem { label, count })
            .collect();
        items.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.label.cmp(&b.label)));
        items.truncate(cap);
        items
    };

    Ok(SiltLangLibraryResponse {
        scope: scope.to_string(),
        total_recorded,
        total_worlds: worlds.len() as i64,
        total_ok,
        total_errors,
        by_model,
        top_errors: to_top_items(error_counts, 20),
        top_verbs: to_top_items(verb_counts, 25),
        top_collections: to_top_items(col_counts, 25),
        programs,
    })
}

pub struct SiltLangLibraryStore {
    conn: Mutex<Connection>,
}

impl SiltLangLibraryStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
        let p = path.as_ref();
        if let Some(parent) = p.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create siltlang library dir: {e}"))?;
            }
        }
        let conn = Connection::open(p)
            .map_err(|e| format!("failed to open siltlang library sqlite: {e}"))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| format!("failed to set WAL mode on siltlang library: {e}"))?;
        let _ = conn.busy_timeout(std::time::Duration::from_millis(5000));
        init_siltlang_schema(&conn)
            .map_err(|e| format!("failed to init siltlang library schema: {e}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> Result<Self, String> {
        let conn = Connection::open_in_memory()
            .map_err(|e| format!("failed to open in-memory siltlang library: {e}"))?;
        init_siltlang_schema(&conn)
            .map_err(|e| format!("failed to init in-memory siltlang library schema: {e}"))?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn record_program(&self, rec: &SiltLangProgramRecord) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap();
        record_program_conn(&conn, rec)
    }

    pub fn update_trigger_count(
        &self,
        world_id: &str,
        actor_id: u64,
        kind: &str,
        name: &str,
        triggers: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        update_trigger_count_conn(&conn, world_id, actor_id, kind, name, triggers)
    }

    pub fn query_library(
        &self,
        filter: &SiltLangLibraryFilter,
        scope: &str,
    ) -> Result<SiltLangLibraryResponse, String> {
        let conn = self.conn.lock().unwrap();
        query_library_conn(&conn, filter, scope)
    }
}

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
        init_siltlang_schema(&conn)?;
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

    pub fn record_program(&self, rec: &SiltLangProgramRecord) -> Result<i64, String> {
        let conn = self.conn.lock().unwrap();
        record_program_conn(&conn, rec)
    }

    pub fn update_trigger_count(
        &self,
        world_id: &str,
        actor_id: u64,
        kind: &str,
        name: &str,
        triggers: i64,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        update_trigger_count_conn(&conn, world_id, actor_id, kind, name, triggers)
    }

    pub fn query_library(
        &self,
        filter: &SiltLangLibraryFilter,
        scope: &str,
    ) -> Result<SiltLangLibraryResponse, String> {
        let conn = self.conn.lock().unwrap();
        query_library_conn(&conn, filter, scope)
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

    #[test]
    fn siltlang_library_records_cross_world_programs_and_error_analytics() {
        let lib = SiltLangLibraryStore::open_in_memory().expect("open in-memory siltlang library");

        // World 1: batch with 1 ok + 1 error, plus an installed FSM
        let id1 = lib
            .record_program(&SiltLangProgramRecord {
                id: 0,
                world_id: "exp_alpha".into(),
                seed: 1001,
                tick: 10,
                timestamp_ms: 1_700_000_000_001,
                actor_id: 1,
                actor_name: "Salt-Lords".into(),
                model: "qwen3:30b".into(),
                kind: "exec_batch".into(),
                name: String::new(),
                source: "@r[own]{id,food_d}; ! bogus_verb(e1)".into(),
                stmt_count: 2,
                ok_count: 1,
                err_count: 1,
                first_error: "unknown SiltLang action 'bogus_verb'".into(),
                verbs_used: vec!["bogus_verb".into()],
                collections_used: vec!["@r".into()],
                trigger_count: 0,
            })
            .expect("record world 1 batch");
        assert!(id1 > 0);

        lib.record_program(&SiltLangProgramRecord {
            id: 0,
            world_id: "exp_alpha".into(),
            seed: 1001,
            tick: 12,
            timestamp_ms: 1_700_000_000_002,
            actor_id: 1,
            actor_name: "Salt-Lords".into(),
            model: "qwen3:30b".into(),
            kind: "fsm".into(),
            name: "granary_guard".into(),
            source: "fsm:granary_guard @r[own] init=CALM :: CALM: food_d<20 -> ration(.75) => ALERT"
                .into(),
            stmt_count: 1,
            ok_count: 1,
            err_count: 0,
            first_error: String::new(),
            verbs_used: vec!["set_ration".into()],
            collections_used: vec!["@r".into()],
            trigger_count: 0,
        })
        .expect("record world 1 fsm");

        // World 2: same error from a different model + a standing policy
        lib.record_program(&SiltLangProgramRecord {
            id: 0,
            world_id: "exp_beta".into(),
            seed: 2002,
            tick: 5,
            timestamp_ms: 1_700_000_000_003,
            actor_id: 2,
            actor_name: "Reed-Keepers".into(),
            model: "gemma3:27b".into(),
            kind: "exec_batch".into(),
            name: String::new(),
            source: "@scout; ! scout(e1, se); ! bogus_verb(e2)".into(),
            stmt_count: 3,
            ok_count: 2,
            err_count: 1,
            first_error: "unknown SiltLang action 'bogus_verb'".into(),
            verbs_used: vec!["scout".into(), "bogus_verb".into()],
            collections_used: vec!["@scout".into()],
            trigger_count: 0,
        })
        .expect("record world 2 batch");

        lib.record_program(&SiltLangProgramRecord {
            id: 0,
            world_id: "exp_beta".into(),
            seed: 2002,
            tick: 8,
            timestamp_ms: 1_700_000_000_004,
            actor_id: 2,
            actor_name: "Reed-Keepers".into(),
            model: "gemma3:27b".into(),
            kind: "policy".into(),
            name: "drought_watch".into(),
            source: "p:drought_watch @r[own & food_d<18] -> ration(.7)".into(),
            stmt_count: 1,
            ok_count: 1,
            err_count: 0,
            first_error: String::new(),
            verbs_used: vec!["set_ration".into()],
            collections_used: vec!["@r".into()],
            trigger_count: 0,
        })
        .expect("record world 2 policy");

        // Update live trigger counts for FSM & policy
        lib.update_trigger_count("exp_alpha", 1, "fsm", "granary_guard", 7)
            .expect("update fsm trigger count");
        lib.update_trigger_count("exp_beta", 2, "policy", "drought_watch", 4)
            .expect("update policy trigger count");

        // Global cross-world query
        let global = lib
            .query_library(&SiltLangLibraryFilter::default(), "global")
            .expect("query global library");
        assert_eq!(global.scope, "global");
        assert_eq!(global.total_recorded, 4);
        assert_eq!(global.total_worlds, 2);
        assert_eq!(global.total_ok, 5);
        assert_eq!(global.total_errors, 2);
        assert_eq!(global.by_model.len(), 2);

        let qwen = global
            .by_model
            .iter()
            .find(|m| m.model == "qwen3:30b")
            .expect("qwen model stats");
        assert_eq!(qwen.total, 2);
        assert_eq!(qwen.ok_programs, 1);
        assert_eq!(qwen.err_programs, 1);
        assert!((qwen.error_rate_pct - 50.0).abs() < 1e-6);
        assert_eq!(qwen.fsm_count, 1);
        assert_eq!(qwen.total_triggers, 7);

        let gemma = global
            .by_model
            .iter()
            .find(|m| m.model == "gemma3:27b")
            .expect("gemma model stats");
        assert_eq!(gemma.total, 2);
        assert_eq!(gemma.ok_programs, 1);
        assert_eq!(gemma.err_programs, 1);
        assert_eq!(gemma.policy_count, 1);
        assert_eq!(gemma.total_triggers, 4);

        // Verify `kind="exec"` alias matches `"exec_batch"`
        let exec_only = lib
            .query_library(
                &SiltLangLibraryFilter {
                    kind: Some("exec".into()),
                    ..Default::default()
                },
                "global",
            )
            .expect("query exec alias");
        assert_eq!(exec_only.total_recorded, 2);

        assert_eq!(global.top_errors.len(), 1);
        assert_eq!(
            global.top_errors[0].label,
            "unknown SiltLang action 'bogus_verb'"
        );
        assert_eq!(global.top_errors[0].count, 2);
        assert!(global
            .top_verbs
            .iter()
            .any(|v| v.label == "set_ration" && v.count == 2));
        assert!(global
            .top_collections
            .iter()
            .any(|c| c.label == "@r" && c.count == 3));

        // Filtered query: only_errors + world_id
        let errs = lib
            .query_library(
                &SiltLangLibraryFilter {
                    world_id: Some("exp_beta".into()),
                    only_errors: true,
                    ..Default::default()
                },
                "world",
            )
            .expect("query filtered errors");
        assert_eq!(errs.total_recorded, 1);
        assert_eq!(errs.total_worlds, 1);
        assert_eq!(errs.programs.len(), 1);
        assert_eq!(errs.programs[0].actor_name, "Reed-Keepers");
    }
}
