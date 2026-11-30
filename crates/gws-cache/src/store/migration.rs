use crate::{Error, Result};
use chrono::{DateTime, Utc};
use rusqlite::{
    Connection, OptionalExtension, Transaction, params,
    types::{FromSql, ValueRef},
};

const VERSION: u32 = 2;

/// Opens a Go cache, the first Rust schema or a new file. Saved searches,
/// messages and topic memberships keep the Go columns, so the Go application
/// can still read a cache this version has opened.
pub(super) fn initialize(connection: &mut Connection) -> Result<()> {
    let version: u32 = connection.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > VERSION {
        return Err(Error::Invalid(format!(
            "unsupported cache schema version {version}"
        )));
    }
    connection.execute_batch("PRAGMA foreign_keys=OFF;")?;
    let tx = connection.transaction()?;
    let legacy = version == 0 && has_column(&tx, "calendar_events", "id")?;
    if legacy {
        tx.execute_batch("ALTER TABLE calendar_events RENAME TO legacy_events;")?;
    }
    if version == 1 {
        tx.execute_batch(
            "ALTER TABLE threads ADD COLUMN topic_id INTEGER REFERENCES topics(id) ON DELETE SET NULL;
             ALTER TABLE messages ADD COLUMN topic_id INTEGER REFERENCES topics(id) ON DELETE SET NULL;",
        )?;
    }
    tx.execute_batch(include_str!("schema.sql"))?;
    if version == 1 {
        assign_missing_topics(&tx)?;
    }
    if legacy {
        tx.execute_batch("INSERT INTO calendar_events(id,calendar_id,topic_id,summary,description,location,organizer_email,start_time,end_time,status,is_deleted,attendees_json,html_link,i_cal_uid,created_at,updated_at)
            SELECT id,calendar_id,topic_id,summary,description,location,organizer_email,start_time,end_time,status,is_deleted,attendees_json,html_link,i_cal_uid,created_at,updated_at FROM legacy_events;
            DROP TABLE legacy_events;")?;
        for (table, columns) in [
            (
                "topics",
                &["last_synced_at", "created_at", "updated_at"][..],
            ),
            ("threads", &["last_synced_at"]),
            ("messages", &["created_at"]),
            (
                "calendar_events",
                &["start_time", "end_time", "created_at", "updated_at"],
            ),
            ("sync_runs", &["started_at", "completed_at"]),
        ] {
            normalize(&tx, table, columns)?;
        }
        // Index names belonged to the renamed table until its deletion.
        tx.execute_batch(include_str!("schema.sql"))?;
    }
    // The Go application may have written since the previous open.
    normalize(
        &tx,
        "calendar_sync_state",
        &["last_synced_at", "window_start", "window_end"],
    )?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO thread_topics SELECT id,topic_id FROM threads WHERE topic_id IS NOT NULL;
         INSERT OR IGNORE INTO thread_topics SELECT DISTINCT thread_id,topic_id FROM messages WHERE topic_id IS NOT NULL;",
    )?;
    let violation = tx
        .query_row("PRAGMA foreign_key_check", [], |r| r.get::<_, String>(0))
        .optional()?;
    if let Some(table) = violation {
        return Err(Error::Invalid(format!(
            "cache migration encountered invalid foreign keys in {table}"
        )));
    }
    tx.execute_batch(&format!("PRAGMA user_version={VERSION};"))?;
    tx.commit()?;
    Ok(())
}

/// Fills the Go topic columns of records that belong to some topic.
pub(super) fn assign_missing_topics(tx: &Transaction<'_>) -> Result<()> {
    tx.execute_batch(
        "UPDATE threads SET topic_id=(SELECT MAX(topic_id) FROM thread_topics WHERE thread_id=threads.id) WHERE topic_id IS NULL;
         UPDATE messages SET topic_id=(SELECT MAX(topic_id) FROM thread_topics WHERE thread_id=messages.thread_id) WHERE topic_id IS NULL;",
    )?;
    Ok(())
}

fn has_column(tx: &Transaction<'_>, table: &str, column: &str) -> Result<bool> {
    Ok(tx
        .query_row(
            "SELECT 1 FROM pragma_table_info(?1) WHERE name=?2",
            [table, column],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// The Go SQLite driver's default time.Time.String format includes a zone
/// abbreviation and sometimes a monotonic suffix. Rewrite persisted timestamps
/// before native Chrono decoding and SQL date comparisons.
fn normalize(tx: &Transaction<'_>, table: &str, columns: &[&str]) -> Result<()> {
    for column in columns {
        let rows = tx
            .prepare(&format!(
                "SELECT rowid,{column} FROM {table} WHERE {column} IS NOT NULL"
            ))?
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (rowid, raw) in rows {
            if let Some(value) = go_timestamp(&raw)? {
                tx.execute(
                    &format!("UPDATE {table} SET {column}=?1 WHERE rowid=?2"),
                    params![value, rowid],
                )?;
            }
        }
    }
    Ok(())
}

/// Decodes a Go timestamp, or None when SQLite already stores a native one.
fn go_timestamp(raw: &str) -> Result<Option<DateTime<Utc>>> {
    if DateTime::<Utc>::column_result(ValueRef::Text(raw.as_bytes())).is_ok() {
        return Ok(None);
    }
    let without_monotonic = raw.split(" m=").next().unwrap_or(raw);
    DateTime::parse_from_str(without_monotonic, "%Y-%m-%d %H:%M:%S%.f %z %Z")
        .map(|t| Some(t.with_timezone(&Utc)))
        .map_err(|_| Error::Invalid(format!("unrecognized persisted cache timestamp {raw:?}")))
}
