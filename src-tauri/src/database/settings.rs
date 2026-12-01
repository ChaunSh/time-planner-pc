use std::collections::{BTreeSet, HashMap};

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;

use super::Database;
use crate::models::DeviceIdentity;

impl Database {
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut stmt = conn
            .prepare_cached("SELECT value FROM app_settings WHERE key = ?1")
            .map_err(|error| format!("Cannot prepare application setting read: {error}"))?;
        stmt.query_row(params![key], |row| row.get(0))
            .optional()
            .map_err(|error| format!("Cannot read application setting: {error}"))
    }

    #[cfg(target_os = "windows")]
    pub fn get_settings(&self, keys: &[&str]) -> Result<HashMap<String, String>, String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut stmt = conn
            .prepare_cached("SELECT value FROM app_settings WHERE key = ?1")
            .map_err(|error| format!("Cannot prepare application settings read: {error}"))?;
        let mut values = HashMap::with_capacity(keys.len());
        for &key in keys {
            if let Some(value) = stmt
                .query_row(params![key], |row| row.get::<_, String>(0))
                .optional()
                .map_err(|error| format!("Cannot read application setting: {error}"))?
            {
                values.insert(key.to_string(), value);
            }
        }
        Ok(values)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let mut stmt = conn
            .prepare_cached(
                "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            )
            .map_err(|error| format!("Cannot prepare application setting write: {error}"))?;
        stmt.execute(params![key, value, Utc::now().to_rfc3339()])
            .map_err(|error| format!("Cannot store application setting: {error}"))?;
        Ok(())
    }

    #[cfg(target_os = "windows")]
    pub fn set_settings(&self, pairs: &[(&str, &str)]) -> Result<(), String> {
        if pairs.is_empty() {
            return Ok(());
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start settings transaction: {error}"))?;
        let now = Utc::now().to_rfc3339();
        {
            let mut stmt = tx
                .prepare_cached(
                    "INSERT INTO app_settings (key, value, updated_at) VALUES (?1, ?2, ?3)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                )
                .map_err(|error| format!("Cannot prepare settings write: {error}"))?;
            for &(key, value) in pairs {
                stmt.execute(params![key, value, &now])
                    .map_err(|error| format!("Cannot store application setting: {error}"))?;
            }
        }
        tx.commit()
            .map_err(|error| format!("Cannot commit settings transaction: {error}"))
    }

    pub fn delete_setting(&self, key: &str) -> Result<(), String> {
        let conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute("DELETE FROM app_settings WHERE key = ?1", params![key])
            .map_err(|error| format!("Cannot remove application setting: {error}"))?;
        Ok(())
    }

    pub fn acknowledge_sync_conflicts(&self, acknowledged: &[String]) -> Result<Vec<String>, String> {
        let mut conn = self.conn.lock().map_err(|_| "Local database lock is unavailable".to_string())?;
        let tx = conn.transaction().map_err(|error| format!("Cannot start sync acknowledgement: {error}"))?;
        let raw: Option<String> = tx.query_row("SELECT value FROM app_settings WHERE key='sync_pending_conflicts'", [], |row| row.get(0))
            .optional().map_err(|error| format!("Cannot read sync conflicts: {error}"))?;
        let mut remaining: BTreeSet<String> = match raw {
            Some(raw) => serde_json::from_str(&raw).map_err(|_| "Stored sync conflicts are invalid".to_string())?,
            None => BTreeSet::new(),
        };
        for issue in acknowledged { remaining.remove(issue); }
        let json = serde_json::to_string(&remaining).map_err(|_| "Cannot encode sync conflicts".to_string())?;
        tx.execute("INSERT INTO app_settings(key,value,updated_at) VALUES('sync_pending_conflicts',?1,?2)
            ON CONFLICT(key) DO UPDATE SET value=excluded.value,updated_at=excluded.updated_at", params![json, Utc::now().to_rfc3339()])
            .map_err(|error| format!("Cannot acknowledge sync conflicts: {error}"))?;
        tx.commit().map_err(|error| format!("Cannot commit sync acknowledgement: {error}"))?;
        Ok(remaining.into_iter().collect())
    }

    pub fn device_identity(&self) -> Result<DeviceIdentity, String> {
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        read_or_init_device_identity(&mut conn)
    }

    pub fn set_device_name(&self, name: &str) -> Result<DeviceIdentity, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 {
            return Err("Device name must be between 1 and 80 characters".to_string());
        }
        let mut conn = self
            .conn
            .lock()
            .map_err(|_| "Local database lock is unavailable".to_string())?;
        conn.execute(
            "INSERT INTO app_settings (key, value, updated_at) VALUES ('device_name', ?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![name, Utc::now().to_rfc3339()],
        )
        .map_err(|error| format!("Cannot store device name: {error}"))?;
        read_or_init_device_identity(&mut conn)
    }
}

fn read_or_init_device_identity(conn: &mut Connection) -> Result<DeviceIdentity, String> {
    let mut id = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'device_id'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("Cannot read device identity: {error}"))?;
    let mut name = conn
        .query_row(
            "SELECT value FROM app_settings WHERE key = 'device_name'",
            [],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| format!("Cannot read device name: {error}"))?;

    if id.is_none() || name.is_none() {
        let tx = conn
            .transaction()
            .map_err(|error| format!("Cannot start device identity transaction: {error}"))?;
        let now = Utc::now().to_rfc3339();
        if id.is_none() {
            let generated = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('device_id', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![&generated, &now],
            )
            .map_err(|error| format!("Cannot store device identity: {error}"))?;
            id = Some(generated);
        }
        if name.is_none() {
            let generated = std::env::var("COMPUTERNAME")
                .ok()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or_else(|| "Course Planner".to_string());
            tx.execute(
                "INSERT INTO app_settings (key, value, updated_at) VALUES ('device_name', ?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
                params![&generated, &now],
            )
            .map_err(|error| format!("Cannot store device name: {error}"))?;
            name = Some(generated);
        }
        tx.commit()
            .map_err(|error| format!("Cannot commit device identity: {error}"))?;
    }

    Ok(DeviceIdentity {
        id: id.unwrap_or_default(),
        name: name.unwrap_or_else(|| "Course Planner".to_string()),
    })
}
