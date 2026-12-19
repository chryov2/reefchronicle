use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::models::json_value;
use super::{Db, new_id, not_found, now};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Taxon {
    pub id: String,
    pub aphia_id: Option<i64>,
    pub scientific_name: String,
    pub rank: Option<String>,
    pub kingdom: Option<String>,
    pub phylum: Option<String>,
    pub class: Option<String>,
    pub order: Option<String>,
    pub family: Option<String>,
    pub genus: Option<String>,
    pub species: Option<String>,
    pub authority: Option<String>,
    pub status: Option<String>,
    pub common_names: Vec<CommonName>,
    pub source_provider: Option<String>,
    pub source_record_id: Option<String>,
    pub source_url: Option<String>,
    pub citation: Option<String>,
    pub valid_aphia_id: Option<i64>,
    pub valid_name: Option<String>,
    pub retrieved_at: Option<String>,
    pub facts_retrieved_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CommonName {
    pub name: String,
    pub language: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BiologicalFact {
    pub id: String,
    pub taxon_id: String,
    pub field: String,
    pub value_text: Option<String>,
    pub value_json: Option<Value>,
    pub source_provider: String,
    pub source_record_id: Option<String>,
    pub source_url: Option<String>,
    pub license: Option<String>,
    pub retrieved_at: String,
}

const COLS: &str = "id, aphia_id, scientific_name, rank, kingdom, phylum, class, \"order\", family, genus, species,
    authority, status, common_names, source_provider, source_record_id, source_url, citation, valid_aphia_id,
    valid_name, retrieved_at, facts_retrieved_at";

fn map(r: &Row<'_>) -> rusqlite::Result<Taxon> {
    let names: Option<String> = r.get(13)?;
    Ok(Taxon {
        id: r.get(0)?,
        aphia_id: r.get(1)?,
        scientific_name: r.get(2)?,
        rank: r.get(3)?,
        kingdom: r.get(4)?,
        phylum: r.get(5)?,
        class: r.get(6)?,
        order: r.get(7)?,
        family: r.get(8)?,
        genus: r.get(9)?,
        species: r.get(10)?,
        authority: r.get(11)?,
        status: r.get(12)?,
        common_names: names
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
        source_provider: r.get(14)?,
        source_record_id: r.get(15)?,
        source_url: r.get(16)?,
        citation: r.get(17)?,
        valid_aphia_id: r.get(18)?,
        valid_name: r.get(19)?,
        retrieved_at: r.get(20)?,
        facts_retrieved_at: r.get(21)?,
    })
}

/// Inserts or refreshes a taxon keyed by AphiaID (or by name when there is none).
pub fn upsert(db: &Db, t: &Taxon) -> AppResult<Taxon> {
    let existing = match t.aphia_id {
        Some(a) => by_aphia(db, a)?,
        None => by_name(db, &t.scientific_name)?,
    };
    let id = existing.map(|e| e.id).unwrap_or_else(new_id);
    let ts = now();
    db.lock().execute(
        "INSERT INTO taxa (id, aphia_id, scientific_name, rank, kingdom, phylum, class, \"order\", family, genus,
            species, authority, status, common_names, source_provider, source_record_id, source_url, citation,
            valid_aphia_id, valid_name, retrieved_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?22)
         ON CONFLICT(id) DO UPDATE SET aphia_id = excluded.aphia_id, scientific_name = excluded.scientific_name,
            rank = excluded.rank, kingdom = excluded.kingdom, phylum = excluded.phylum, class = excluded.class,
            \"order\" = excluded.\"order\", family = excluded.family, genus = excluded.genus, species = excluded.species,
            authority = excluded.authority, status = excluded.status, common_names = excluded.common_names,
            source_provider = excluded.source_provider, source_record_id = excluded.source_record_id,
            source_url = excluded.source_url, citation = excluded.citation, valid_aphia_id = excluded.valid_aphia_id,
            valid_name = excluded.valid_name, retrieved_at = excluded.retrieved_at, updated_at = excluded.updated_at",
        params![
            id,
            t.aphia_id,
            t.scientific_name,
            t.rank,
            t.kingdom,
            t.phylum,
            t.class,
            t.order,
            t.family,
            t.genus,
            t.species,
            t.authority,
            t.status,
            serde_json::to_string(&t.common_names)?,
            t.source_provider,
            t.source_record_id,
            t.source_url,
            t.citation,
            t.valid_aphia_id,
            t.valid_name,
            t.retrieved_at.clone().unwrap_or_else(|| ts.clone()),
            ts
        ],
    )?;
    get(db, &id)
}

pub fn get(db: &Db, id: &str) -> AppResult<Taxon> {
    db.lock()
        .query_row(&format!("SELECT {COLS} FROM taxa WHERE id = ?1"), [id], map)
        .map_err(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => not_found("taxon", id),
            other => other.into(),
        })
}

pub fn by_aphia(db: &Db, aphia_id: i64) -> AppResult<Option<Taxon>> {
    Ok(db
        .lock()
        .query_row(
            &format!("SELECT {COLS} FROM taxa WHERE aphia_id = ?1"),
            [aphia_id],
            map,
        )
        .optional()?)
}

pub fn by_name(db: &Db, name: &str) -> AppResult<Option<Taxon>> {
    Ok(db
        .lock()
        .query_row(
            &format!("SELECT {COLS} FROM taxa WHERE lower(scientific_name) = lower(?1) ORDER BY aphia_id DESC LIMIT 1"),
            [name],
            map,
        )
        .optional()?)
}

pub fn search_local(db: &Db, query: &str, limit: i64) -> AppResult<Vec<Taxon>> {
    let conn = db.lock();
    let like = format!("%{}%", query.trim().to_lowercase());
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLS} FROM taxa WHERE lower(scientific_name) LIKE ?1 OR lower(common_names) LIKE ?1
         ORDER BY scientific_name LIMIT ?2"
    ))?;
    let rows = stmt.query_map(params![like, limit], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn all(db: &Db) -> AppResult<Vec<Taxon>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(&format!("SELECT {COLS} FROM taxa ORDER BY scientific_name"))?;
    let rows = stmt.query_map([], map)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn mark_facts_retrieved(db: &Db, id: &str) -> AppResult<()> {
    db.lock().execute(
        "UPDATE taxa SET facts_retrieved_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now(), id],
    )?;
    Ok(())
}

// ── Lookup cache ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Lookup {
    pub query: String,
    pub taxon_id: Option<String>,
    pub provider: String,
    pub status: String,
    pub message: Option<String>,
    pub looked_up_at: String,
}

pub fn lookup(db: &Db, query: &str) -> AppResult<Option<Lookup>> {
    Ok(db
        .lock()
        .query_row(
            "SELECT query, taxon_id, provider, status, message, looked_up_at FROM taxon_lookups WHERE query = ?1",
            [query.trim().to_lowercase()],
            |r| {
                Ok(Lookup {
                    query: r.get(0)?,
                    taxon_id: r.get(1)?,
                    provider: r.get(2)?,
                    status: r.get(3)?,
                    message: r.get(4)?,
                    looked_up_at: r.get(5)?,
                })
            },
        )
        .optional()?)
}

pub fn remember_lookup(
    db: &Db,
    query: &str,
    taxon_id: Option<&str>,
    provider: &str,
    status: &str,
    message: Option<&str>,
) -> AppResult<()> {
    db.lock().execute(
        "INSERT INTO taxon_lookups (query, taxon_id, provider, status, message, looked_up_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(query) DO UPDATE SET taxon_id = excluded.taxon_id, provider = excluded.provider,
            status = excluded.status, message = excluded.message, looked_up_at = excluded.looked_up_at",
        params![query.trim().to_lowercase(), taxon_id, provider, status, message, now()],
    )?;
    Ok(())
}

// ── Facts ────────────────────────────────────────────────────────────────────

pub fn replace_facts(
    db: &Db,
    taxon_id: &str,
    provider: &str,
    facts: &[BiologicalFact],
) -> AppResult<()> {
    let mut conn = db.lock();
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM biological_facts WHERE taxon_id = ?1 AND source_provider = ?2",
        params![taxon_id, provider],
    )?;
    for f in facts {
        tx.execute(
            "INSERT INTO biological_facts (id, taxon_id, field, value_text, value_json, source_provider,
                source_record_id, source_url, license, retrieved_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                new_id(),
                taxon_id,
                f.field,
                f.value_text,
                f.value_json.as_ref().map(|v| v.to_string()),
                f.source_provider,
                f.source_record_id,
                f.source_url,
                f.license,
                f.retrieved_at
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn facts(db: &Db, taxon_id: &str) -> AppResult<Vec<BiologicalFact>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT id, taxon_id, field, value_text, value_json, source_provider, source_record_id, source_url,
                license, retrieved_at
         FROM biological_facts WHERE taxon_id = ?1 ORDER BY field, source_provider",
    )?;
    let rows = stmt.query_map([taxon_id], |r| {
        Ok(BiologicalFact {
            id: r.get(0)?,
            taxon_id: r.get(1)?,
            field: r.get(2)?,
            value_text: r.get(3)?,
            value_json: json_value(r.get(4)?),
            source_provider: r.get(5)?,
            source_record_id: r.get(6)?,
            source_url: r.get(7)?,
            license: r.get(8)?,
            retrieved_at: r.get(9)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ── Bucket list ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BucketItem {
    pub id: String,
    pub taxon_id: Option<String>,
    pub label: String,
    pub added_at: String,
    pub achieved_encounter_id: Option<String>,
    pub achieved_at: Option<String>,
}

pub fn bucket_list(db: &Db) -> AppResult<Vec<BucketItem>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT id, taxon_id, label, added_at, achieved_encounter_id, achieved_at FROM bucket_list_items
         WHERE deleted_at IS NULL ORDER BY achieved_at IS NOT NULL, added_at",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(BucketItem {
            id: r.get(0)?,
            taxon_id: r.get(1)?,
            label: r.get(2)?,
            added_at: r.get(3)?,
            achieved_encounter_id: r.get(4)?,
            achieved_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn bucket_add(db: &Db, label: &str, taxon_id: Option<&str>) -> AppResult<BucketItem> {
    let id = new_id();
    let ts = now();
    db.lock().execute(
        "INSERT INTO bucket_list_items (id, taxon_id, label, added_at, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4, ?4)",
        params![id, taxon_id, label.trim(), ts],
    )?;
    Ok(BucketItem {
        id,
        taxon_id: taxon_id.map(str::to_string),
        label: label.trim().into(),
        added_at: ts,
        achieved_encounter_id: None,
        achieved_at: None,
    })
}

pub fn bucket_achieve(db: &Db, id: &str, encounter_id: Option<&str>) -> AppResult<()> {
    let ts = now();
    db.lock().execute(
        "UPDATE bucket_list_items SET achieved_encounter_id = ?1, achieved_at = CASE WHEN ?1 IS NULL THEN NULL ELSE ?2 END,
            updated_at = ?2, version = version + 1 WHERE id = ?3",
        params![encounter_id, ts, id],
    )?;
    Ok(())
}

pub fn bucket_remove(db: &Db, id: &str) -> AppResult<()> {
    db.lock().execute(
        "UPDATE bucket_list_items SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now(), id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_by_aphia_and_lookup_cache() {
        let db = Db::open_in_memory().unwrap();
        let t = Taxon {
            id: String::new(),
            aphia_id: Some(137206),
            scientific_name: "Chelonia mydas".into(),
            rank: Some("Species".into()),
            kingdom: Some("Animalia".into()),
            phylum: Some("Chordata".into()),
            class: None,
            order: Some("Testudines".into()),
            family: Some("Cheloniidae".into()),
            genus: Some("Chelonia".into()),
            species: Some("Chelonia mydas".into()),
            authority: Some("(Linnaeus, 1758)".into()),
            status: Some("accepted".into()),
            common_names: vec![CommonName {
                name: "green sea turtle".into(),
                language: Some("eng".into()),
                source: "WoRMS".into(),
            }],
            source_provider: Some("WoRMS".into()),
            source_record_id: Some("137206".into()),
            source_url: None,
            citation: None,
            valid_aphia_id: Some(137206),
            valid_name: Some("Chelonia mydas".into()),
            retrieved_at: None,
            facts_retrieved_at: None,
        };
        let a = upsert(&db, &t).unwrap();
        let b = upsert(&db, &t).unwrap();
        assert_eq!(a.id, b.id);
        assert_eq!(
            by_aphia(&db, 137206).unwrap().unwrap().common_names[0].name,
            "green sea turtle"
        );
        assert_eq!(search_local(&db, "green", 5).unwrap().len(), 1);
        remember_lookup(&db, "Chelonia Mydas ", Some(&a.id), "WoRMS", "FOUND", None).unwrap();
        assert_eq!(
            lookup(&db, "chelonia mydas").unwrap().unwrap().taxon_id,
            Some(a.id.clone())
        );

        let facts_in = vec![BiologicalFact {
            id: String::new(),
            taxon_id: a.id.clone(),
            field: "conservation_status".into(),
            value_text: Some("Endangered".into()),
            value_json: None,
            source_provider: "WoRMS".into(),
            source_record_id: Some("127093".into()),
            source_url: None,
            license: Some("CC BY 4.0".into()),
            retrieved_at: now(),
        }];
        replace_facts(&db, &a.id, "WoRMS", &facts_in).unwrap();
        replace_facts(&db, &a.id, "WoRMS", &facts_in).unwrap();
        assert_eq!(facts(&db, &a.id).unwrap().len(), 1);

        let item = bucket_add(&db, "Manta ray", None).unwrap();
        assert_eq!(bucket_list(&db).unwrap().len(), 1);
        bucket_achieve(&db, &item.id, None).unwrap();
        bucket_remove(&db, &item.id).unwrap();
        assert!(bucket_list(&db).unwrap().is_empty());
    }
}
