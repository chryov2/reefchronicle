use rusqlite::{OptionalExtension, params};
use serde_json::Value;

use super::{Db, now};
use crate::error::AppResult;

#[allow(dead_code)]
pub fn get(db: &Db, key: &str) -> AppResult<Option<Value>> {
    let conn = db.lock();
    let raw: Option<String> = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
            r.get(0)
        })
        .optional()?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
}

pub fn set(db: &Db, key: &str, value: &Value) -> AppResult<()> {
    db.lock().execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value.to_string(), now()],
    )?;
    Ok(())
}

pub fn all(db: &Db) -> AppResult<serde_json::Map<String, Value>> {
    let conn = db.lock();
    let mut stmt = conn.prepare("SELECT key, value FROM settings")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let mut map = serde_json::Map::new();
    for row in rows {
        let (k, v) = row?;
        if let Ok(v) = serde_json::from_str(&v) {
            map.insert(k, v);
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roundtrip_and_overwrite() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(get(&db, "theme").unwrap(), None);
        set(&db, "theme", &json!("dark")).unwrap();
        set(&db, "theme", &json!("light")).unwrap();
        assert_eq!(get(&db, "theme").unwrap(), Some(json!("light")));
        assert_eq!(all(&db).unwrap().len(), 1);
    }
}
