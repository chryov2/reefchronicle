use rusqlite::{Row, params};

use super::models::{Dive, DivePatch, FieldProvenance, json_vec};
use super::{Db, new_id, not_found, now};
use crate::error::{AppError, AppResult};

const COLUMNS: &str = "d.id, d.owner_user_id, d.dive_number, d.started_at, d.timezone, d.site_id, d.site_name,
    d.surface_latitude, d.surface_longitude, d.location_source, d.duration_s, d.max_depth_m, d.avg_depth_m,
    d.water_temp_c, d.visibility_m, d.current, d.buddies, d.divemaster, d.operator_name, d.operator_org_id,
    d.equipment, d.notes, d.visibility, d.created_at, d.updated_at, d.version,
    (SELECT COUNT(*) FROM media_assets m WHERE m.dive_id = d.id AND m.deleted_at IS NULL) AS media_count";

fn map(r: &Row<'_>) -> rusqlite::Result<Dive> {
    Ok(Dive {
        id: r.get(0)?,
        owner_user_id: r.get(1)?,
        dive_number: r.get(2)?,
        started_at: r.get(3)?,
        timezone: r.get(4)?,
        site_id: r.get(5)?,
        site_name: r.get(6)?,
        surface_latitude: r.get(7)?,
        surface_longitude: r.get(8)?,
        location_source: r.get(9)?,
        duration_s: r.get(10)?,
        max_depth_m: r.get(11)?,
        avg_depth_m: r.get(12)?,
        water_temp_c: r.get(13)?,
        visibility_m: r.get(14)?,
        current: r.get(15)?,
        buddies: json_vec(r.get(16)?),
        divemaster: r.get(17)?,
        operator_name: r.get(18)?,
        operator_org_id: r.get(19)?,
        equipment: json_vec(r.get(20)?),
        notes: r.get(21)?,
        visibility: r.get(22)?,
        created_at: r.get(23)?,
        updated_at: r.get(24)?,
        version: r.get(25)?,
        media_count: r.get(26)?,
    })
}

pub fn list(db: &Db) -> AppResult<Vec<Dive>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM dives d WHERE d.deleted_at IS NULL
         ORDER BY COALESCE(d.started_at, d.created_at) DESC, d.dive_number DESC"
    ))?;
    let rows = stmt.query_map([], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn get(db: &Db, id: &str) -> AppResult<Dive> {
    let conn = db.lock();
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM dives d WHERE d.id = ?1 AND d.deleted_at IS NULL"),
        [id],
        map,
    )
    .map_err(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => not_found("dive", id),
        other => other.into(),
    })
}

pub fn next_dive_number(db: &Db) -> AppResult<i64> {
    let conn = db.lock();
    let max: Option<i64> = conn.query_row(
        "SELECT MAX(dive_number) FROM dives WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    Ok(max.unwrap_or(0) + 1)
}

pub fn create(db: &Db, patch: DivePatch) -> AppResult<Dive> {
    let id = new_id();
    let ts = now();
    let dive_number = match patch.dive_number {
        Some(n) => n,
        None => Some(next_dive_number(db)?),
    };
    {
        let conn = db.lock();
        conn.execute(
            "INSERT INTO dives (id, dive_number, visibility, created_at, updated_at)
             VALUES (?1, ?2, 'PRIVATE', ?3, ?3)",
            params![id, dive_number, ts],
        )?;
    }
    let patch = DivePatch {
        dive_number: None,
        ..patch
    };
    update(db, &id, patch)
}

/// Applies a patch, bumps `version`, and records field provenance for each touched field.
pub fn update(db: &Db, id: &str, patch: DivePatch) -> AppResult<Dive> {
    let source = patch.source.clone().unwrap_or_else(|| "MANUAL".to_string());
    let source_ref = patch.source_ref.clone();
    let ts = now();
    let mut sets: Vec<String> = Vec::new();
    let mut values: Vec<Box<dyn rusqlite::ToSql>> = Vec::new();
    let mut touched: Vec<&'static str> = Vec::new();

    macro_rules! field {
        ($name:ident, $col:literal) => {
            if let Some(v) = patch.$name {
                sets.push(format!("{} = ?{}", $col, values.len() + 1));
                values.push(Box::new(v));
                touched.push($col);
            }
        };
    }
    field!(dive_number, "dive_number");
    field!(started_at, "started_at");
    field!(timezone, "timezone");
    field!(site_id, "site_id");
    field!(site_name, "site_name");
    field!(surface_latitude, "surface_latitude");
    field!(surface_longitude, "surface_longitude");
    field!(location_source, "location_source");
    field!(duration_s, "duration_s");
    field!(max_depth_m, "max_depth_m");
    field!(avg_depth_m, "avg_depth_m");
    field!(water_temp_c, "water_temp_c");
    field!(visibility_m, "visibility_m");
    field!(current, "current");
    field!(divemaster, "divemaster");
    field!(operator_name, "operator_name");
    field!(notes, "notes");
    if let Some(v) = patch.buddies {
        sets.push(format!("buddies = ?{}", values.len() + 1));
        values.push(Box::new(serde_json::to_string(&v)?));
        touched.push("buddies");
    }
    if let Some(v) = patch.equipment {
        sets.push(format!("equipment = ?{}", values.len() + 1));
        values.push(Box::new(serde_json::to_string(&v)?));
        touched.push("equipment");
    }
    if let Some(v) = patch.visibility {
        if !crate::VISIBILITY_LEVELS.contains(&v.as_str()) {
            return Err(AppError::Invalid(format!("unknown visibility {v}")));
        }
        sets.push(format!("visibility = ?{}", values.len() + 1));
        values.push(Box::new(v));
        touched.push("visibility");
    }

    if !sets.is_empty() {
        let mut conn = db.lock();
        let tx = conn.transaction()?;
        sets.push(format!("updated_at = ?{}", values.len() + 1));
        values.push(Box::new(ts.clone()));
        sets.push("version = version + 1".to_string());
        values.push(Box::new(id.to_string()));
        let sql = format!(
            "UPDATE dives SET {} WHERE id = ?{} AND deleted_at IS NULL",
            sets.join(", "),
            values.len()
        );
        let changed = tx.execute(&sql, rusqlite::params_from_iter(values.iter()))?;
        if changed == 0 {
            return Err(not_found("dive", id));
        }
        for field in touched {
            tx.execute(
                "INSERT INTO dive_field_provenance (dive_id, field, source, source_ref, recorded_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(dive_id, field) DO UPDATE SET source = excluded.source,
                   source_ref = excluded.source_ref, recorded_at = excluded.recorded_at",
                params![id, field, source, source_ref, ts],
            )?;
        }
        tx.commit()?;
    }
    get(db, id)
}

pub fn provenance(db: &Db, id: &str) -> AppResult<Vec<FieldProvenance>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT field, source, source_ref, recorded_at FROM dive_field_provenance
         WHERE dive_id = ?1 ORDER BY field",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(FieldProvenance {
            field: r.get(0)?,
            source: r.get(1)?,
            source_ref: r.get(2)?,
            recorded_at: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Soft delete. Media records stay (detached) so originals are never forgotten.
pub fn delete(db: &Db, id: &str) -> AppResult<()> {
    let conn = db.lock();
    let ts = now();
    let changed = conn.execute(
        "UPDATE dives SET deleted_at = ?1, updated_at = ?1, version = version + 1
         WHERE id = ?2 AND deleted_at IS NULL",
        params![ts, id],
    )?;
    if changed == 0 {
        return Err(not_found("dive", id));
    }
    conn.execute(
        "UPDATE media_assets SET dive_id = NULL, updated_at = ?1 WHERE dive_id = ?2",
        params![ts, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_update_and_provenance() {
        let db = Db::open_in_memory().unwrap();
        let d = create(
            &db,
            DivePatch {
                site_name: Some(Some("Blue Corner".into())),
                max_depth_m: Some(Some(28.4)),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d.dive_number, Some(1));
        assert_eq!(d.site_name.as_deref(), Some("Blue Corner"));
        assert_eq!(d.version, 2);

        let d2 = update(
            &db,
            &d.id,
            DivePatch {
                max_depth_m: Some(Some(30.0)),
                source: Some("DIVE_COMPUTER_FIT".into()),
                source_ref: Some("dive.fit".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(d2.max_depth_m, Some(30.0));
        assert_eq!(d2.version, 3);

        let prov = provenance(&db, &d.id).unwrap();
        let depth = prov.iter().find(|p| p.field == "max_depth_m").unwrap();
        assert_eq!(depth.source, "DIVE_COMPUTER_FIT");
        let site = prov.iter().find(|p| p.field == "site_name").unwrap();
        assert_eq!(site.source, "MANUAL");

        let second = create(&db, DivePatch::default()).unwrap();
        assert_eq!(second.dive_number, Some(2));
        assert_eq!(list(&db).unwrap().len(), 2);

        delete(&db, &d.id).unwrap();
        assert!(get(&db, &d.id).is_err());
        assert_eq!(list(&db).unwrap().len(), 1);
    }

    #[test]
    fn clearing_a_field_with_null() {
        let db = Db::open_in_memory().unwrap();
        let d = create(
            &db,
            DivePatch {
                notes: Some(Some("x".into())),
                ..Default::default()
            },
        )
        .unwrap();
        let patch: DivePatch = serde_json::from_str(r#"{"notes": null}"#).unwrap();
        assert_eq!(patch.notes, Some(None));
        let d = update(&db, &d.id, patch).unwrap();
        assert_eq!(d.notes, None);
        let untouched: DivePatch = serde_json::from_str("{}").unwrap();
        assert_eq!(untouched.notes, None);
    }

    #[test]
    fn rejects_unknown_visibility() {
        let db = Db::open_in_memory().unwrap();
        let d = create(&db, DivePatch::default()).unwrap();
        let err = update(
            &db,
            &d.id,
            DivePatch {
                visibility: Some("EVERYONE".into()),
                ..Default::default()
            },
        )
        .unwrap_err();
        assert_eq!(err.code(), "invalid");
    }
}
