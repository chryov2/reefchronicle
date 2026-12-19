//! Conservation hierarchy, persistent reef entities, match proposals and contributions.
//!
//! Rows are mapped generically by column name (JSON columns parsed, integer flags → bool) so
//! the record structs stay the single source of truth for field names (see domain model).

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{Db, new_id, not_found, now};
use crate::error::{AppError, AppResult};

// ── Generic row mapping ─────────────────────────────────────────────────────

const JSON_COLS: &[&str] = &[
    "landmarks",
    "condition",
    "components",
    "taxon_ranks",
    "observation_ids",
    "provenance",
];
const BOOL_COLS: &[&str] = &["sensitive", "accepts_contributions", "mock"];

fn row_to_json(row: &Row<'_>) -> rusqlite::Result<Value> {
    let mut obj = Map::new();
    for (i, name) in row.as_ref().column_names().enumerate() {
        let v = match row.get_ref(i)? {
            ValueRef::Null => Value::Null,
            ValueRef::Integer(n) => {
                if BOOL_COLS.contains(&name) {
                    Value::Bool(n != 0)
                } else {
                    json!(n)
                }
            }
            ValueRef::Real(f) => json!(f),
            ValueRef::Text(t) => {
                let s = String::from_utf8_lossy(t).into_owned();
                if JSON_COLS.contains(&name) {
                    serde_json::from_str(&s).unwrap_or(Value::String(s))
                } else {
                    Value::String(s)
                }
            }
            ValueRef::Blob(_) => Value::Null,
        };
        obj.insert(name.to_string(), v);
    }
    Ok(Value::Object(obj))
}

fn fetch_all<T: DeserializeOwned>(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
) -> AppResult<Vec<T>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_from_iter(params.iter()), row_to_json)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(serde_json::from_value(r?)?);
    }
    Ok(out)
}

fn fetch_one<T: DeserializeOwned>(
    conn: &Connection,
    sql: &str,
    params: &[&dyn rusqlite::ToSql],
    what: &str,
    id: &str,
) -> AppResult<T> {
    let v = conn
        .query_row(sql, params_from_iter(params.iter()), row_to_json)
        .optional()?;
    match v {
        Some(v) => Ok(serde_json::from_value(v)?),
        None => Err(not_found(what, id)),
    }
}

fn to_sql_value(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as S;
    match v {
        Value::Null => S::Null,
        Value::Bool(b) => S::Integer(*b as i64),
        Value::Number(n) => n
            .as_i64()
            .map(S::Integer)
            .unwrap_or_else(|| S::Real(n.as_f64().unwrap_or(0.0))),
        Value::String(s) => S::Text(s.clone()),
        other => S::Text(other.to_string()),
    }
}

/// Inserts a JSON object as a row (keys = columns). Adds id/created_at/updated_at when absent.
fn insert_json(conn: &Connection, table: &str, mut obj: Map<String, Value>) -> AppResult<String> {
    let ts = now();
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(new_id);
    obj.insert("id".into(), json!(id));
    obj.entry("created_at").or_insert(json!(ts));
    obj.entry("updated_at").or_insert(json!(ts));
    let cols: Vec<&String> = obj.keys().collect();
    let sql = format!(
        "INSERT INTO {table} ({}) VALUES ({})",
        cols.iter()
            .map(|c| format!("\"{c}\""))
            .collect::<Vec<_>>()
            .join(", "),
        (1..=cols.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let values: Vec<rusqlite::types::Value> = obj.values().map(to_sql_value).collect();
    conn.execute(&sql, params_from_iter(values.iter()))?;
    Ok(id)
}

/// Applies a JSON patch to a row, bumping `version` and `updated_at`.
fn update_json(
    conn: &Connection,
    table: &str,
    id: &str,
    patch: &Map<String, Value>,
) -> AppResult<()> {
    let mut sets = Vec::new();
    let mut values: Vec<rusqlite::types::Value> = Vec::new();
    for (k, v) in patch {
        if matches!(k.as_str(), "id" | "created_at" | "version") {
            continue;
        }
        values.push(to_sql_value(v));
        sets.push(format!("\"{k}\" = ?{}", values.len()));
    }
    values.push(rusqlite::types::Value::Text(now()));
    sets.push(format!("updated_at = ?{}", values.len()));
    values.push(rusqlite::types::Value::Text(id.to_string()));
    let sql = format!(
        "UPDATE {table} SET {}, version = version + 1 WHERE id = ?{} AND deleted_at IS NULL",
        sets.join(", "),
        values.len()
    );
    let n = conn.execute(&sql, params_from_iter(values.iter()))?;
    if n == 0 {
        return Err(not_found(table, id));
    }
    Ok(())
}

fn soft_delete(conn: &Connection, table: &str, id: &str) -> AppResult<()> {
    let n = conn.execute(
        &format!("UPDATE {table} SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL"),
        rusqlite::params![now(), id],
    )?;
    if n == 0 {
        return Err(not_found(table, id));
    }
    Ok(())
}

fn obj(v: Value) -> AppResult<Map<String, Value>> {
    match v {
        Value::Object(m) => Ok(m),
        _ => Err(AppError::Invalid("expected a JSON object".into())),
    }
}

// ── Records ─────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[allow(dead_code)]
pub struct Organization {
    pub id: String,
    pub slug: Option<String>,
    pub name: String,
    pub kind: String,
    pub description: Option<String>,
    pub website_url: Option<String>,
    pub donation_url: Option<String>,
    pub country_code: Option<String>,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub id: String,
    pub org_id: Option<String>,
    pub slug: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub status: String,
    pub started_on: Option<String>,
    pub ended_on: Option<String>,
    pub visibility: String,
    pub location_visibility: String,
    pub accepts_contributions: bool,
    pub entity_code_prefix: String,
    pub next_entity_number: i64,
    pub next_plot_number: i64,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DiveSite {
    pub id: String,
    pub org_id: Option<String>,
    pub name: String,
    pub country_code: Option<String>,
    pub region: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub location_precision_m: Option<f64>,
    pub description: Option<String>,
    pub depth_min_m: Option<f64>,
    pub depth_max_m: Option<f64>,
    pub sensitive: bool,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Plot {
    pub id: String,
    pub project_id: String,
    pub site_id: Option<String>,
    pub code: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub depth_min_m: Option<f64>,
    pub depth_max_m: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub radius_m: Option<f64>,
    pub landmarks: Value,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Survey {
    pub id: String,
    pub project_id: String,
    pub plot_id: Option<String>,
    pub dive_id: Option<String>,
    pub surveyed_at: Option<String>,
    pub surveyor_user_id: Option<String>,
    pub method: String,
    pub notes: Option<String>,
    pub status: String,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ReefEntity {
    pub id: String,
    pub project_id: String,
    pub plot_id: Option<String>,
    pub code: String,
    pub kind: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub taxon_id: Option<String>,
    pub taxon_name: Option<String>,
    pub taxon_ranks: Option<Value>,
    pub depth_m: Option<f64>,
    pub landmarks: Value,
    pub first_observed_at: Option<String>,
    pub last_observed_at: Option<String>,
    pub reference_media_asset_id: Option<String>,
    pub reference_observation_id: Option<String>,
    pub status: String,
    pub merged_into_entity_id: Option<String>,
    pub created_by_user_id: Option<String>,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
    /// Derived: number of linked observations.
    #[serde(default)]
    pub observation_count: i64,
    /// Derived: thumbnail of the most recent observation.
    #[serde(default)]
    pub thumbnail_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Observation {
    pub id: String,
    pub survey_id: Option<String>,
    pub project_id: Option<String>,
    pub plot_id: Option<String>,
    pub dive_id: Option<String>,
    pub media_asset_id: Option<String>,
    pub encounter_id: Option<String>,
    pub video_track_id: Option<String>,
    pub entity_id: Option<String>,
    pub observed_at: Option<String>,
    pub time_s: Option<f64>,
    pub depth_m: Option<f64>,
    pub depth_source: Option<String>,
    pub taxon_name: Option<String>,
    pub taxon_ranks: Option<Value>,
    pub condition: Value,
    pub coverage_note: Option<String>,
    pub notes: Option<String>,
    pub landmarks: Value,
    pub thumbnail_path: Option<String>,
    pub embedding_path: Option<String>,
    pub shape_descriptor: Option<String>,
    /// UNMATCHED | PROPOSED | MATCHED | NEW_ENTITY
    pub match_status: String,
    pub verification_state: String,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MatchProposal {
    pub id: String,
    pub observation_id: String,
    pub candidate_entity_id: String,
    pub rank: i64,
    pub overall_score: i64,
    pub components: Value,
    pub method: String,
    /// UNVERIFIED | CONFIRMED | REJECTED | SUPERSEDED
    pub status: String,
    pub decided_by_user_id: Option<String>,
    pub decided_at: Option<String>,
    pub decision_note: Option<String>,
    pub provenance: Option<Value>,
    pub mock: bool,
    pub job_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    /// Derived: candidate code and name.
    #[serde(default)]
    pub candidate_code: Option<String>,
    #[serde(default)]
    pub candidate_thumbnail_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Contribution {
    pub id: String,
    pub dive_id: String,
    pub project_id: String,
    pub plot_id: Option<String>,
    pub site_id: Option<String>,
    pub user_id: Option<String>,
    /// OFFERED | ACCEPTED | DECLINED | UNDER_REVIEW | REVIEWED | USED
    pub status: String,
    pub reason: Option<String>,
    pub distance_m: Option<f64>,
    pub consented_at: Option<String>,
    pub declined_at: Option<String>,
    pub observation_ids: Value,
    pub review_note: Option<String>,
    pub usage_note: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
    #[serde(default)]
    pub project_name: Option<String>,
}

// ── Generic CRUD helpers exposed per table ───────────────────────────────────

macro_rules! table_crud {
    ($t:ty, $table:literal, $what:literal, $list:ident, $get:ident, $create:ident, $update:ident, $delete:ident, $order:literal) => {
        #[allow(dead_code)]
        pub fn $list(db: &Db) -> AppResult<Vec<$t>> {
            fetch_all(
                &db.lock(),
                concat!(
                    "SELECT * FROM ",
                    $table,
                    " WHERE deleted_at IS NULL ORDER BY ",
                    $order
                ),
                &[],
            )
        }
        #[allow(dead_code)]
        pub fn $get(db: &Db, id: &str) -> AppResult<$t> {
            fetch_one(
                &db.lock(),
                concat!(
                    "SELECT * FROM ",
                    $table,
                    " WHERE id = ?1 AND deleted_at IS NULL"
                ),
                &[&id],
                $what,
                id,
            )
        }
        #[allow(dead_code)]
        pub fn $create(db: &Db, fields: Value) -> AppResult<$t> {
            let id = insert_json(&db.lock(), $table, obj(fields)?)?;
            $get(db, &id)
        }
        #[allow(dead_code)]
        pub fn $update(db: &Db, id: &str, patch: Value) -> AppResult<$t> {
            update_json(&db.lock(), $table, id, &obj(patch)?)?;
            $get(db, id)
        }
        #[allow(dead_code)]
        pub fn $delete(db: &Db, id: &str) -> AppResult<()> {
            soft_delete(&db.lock(), $table, id)
        }
    };
}

table_crud!(
    Organization,
    "organizations",
    "organization",
    list_organizations,
    get_organization,
    create_organization,
    update_organization,
    delete_organization,
    "name"
);
table_crud!(
    Project,
    "conservation_projects",
    "project",
    list_projects,
    get_project,
    create_project,
    update_project,
    delete_project,
    "name"
);
table_crud!(
    DiveSite,
    "dive_sites",
    "dive site",
    list_sites,
    get_site,
    create_site,
    update_site,
    delete_site,
    "name"
);
table_crud!(
    Plot,
    "monitoring_plots",
    "monitoring plot",
    list_all_plots,
    get_plot,
    create_plot_raw,
    update_plot,
    delete_plot,
    "project_id, code"
);
table_crud!(
    Survey,
    "surveys",
    "survey",
    list_all_surveys,
    get_survey,
    create_survey,
    update_survey,
    delete_survey,
    "COALESCE(surveyed_at, created_at) DESC"
);

pub fn plots_for_project(db: &Db, project_id: &str) -> AppResult<Vec<Plot>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM monitoring_plots WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY code",
        &[&project_id],
    )
}

pub fn plots_for_site(db: &Db, site_id: &str) -> AppResult<Vec<Plot>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM monitoring_plots WHERE site_id = ?1 AND deleted_at IS NULL ORDER BY code",
        &[&site_id],
    )
}

/// Allocates the next plot code (`P01`, `P02`, …) for a project and inserts the plot.
pub fn create_plot(db: &Db, project_id: &str, mut fields: Map<String, Value>) -> AppResult<Plot> {
    let mut conn = db.lock();
    let tx = conn.transaction()?;
    let n: i64 = tx.query_row(
        "SELECT next_plot_number FROM conservation_projects WHERE id = ?1 AND deleted_at IS NULL",
        [project_id],
        |r| r.get(0),
    )?;
    let code = fields
        .get("code")
        .and_then(Value::as_str)
        .filter(|c| !c.trim().is_empty())
        .map(|c| c.trim().to_string())
        .unwrap_or_else(|| format!("P{n:02}"));
    fields.insert("code".into(), json!(code));
    fields.insert("project_id".into(), json!(project_id));
    let id = insert_json(&tx, "monitoring_plots", fields)?;
    tx.execute(
        "UPDATE conservation_projects SET next_plot_number = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![n + 1, now(), project_id],
    )?;
    tx.commit()?;
    drop(conn);
    get_plot(db, &id)
}

pub fn surveys_for_project(db: &Db, project_id: &str) -> AppResult<Vec<Survey>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM surveys WHERE project_id = ?1 AND deleted_at IS NULL ORDER BY COALESCE(surveyed_at, created_at) DESC",
        &[&project_id],
    )
}

pub fn surveys_for_dive(db: &Db, dive_id: &str) -> AppResult<Vec<Survey>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM surveys WHERE dive_id = ?1 AND deleted_at IS NULL ORDER BY created_at",
        &[&dive_id],
    )
}

// ── Entities ─────────────────────────────────────────────────────────────────

const ENTITY_SELECT: &str = "SELECT e.*,
    (SELECT COUNT(*) FROM observations o WHERE o.entity_id = e.id AND o.deleted_at IS NULL) AS observation_count,
    (SELECT o.thumbnail_path FROM observations o WHERE o.entity_id = e.id AND o.deleted_at IS NULL
        AND o.thumbnail_path IS NOT NULL ORDER BY COALESCE(o.observed_at, o.created_at) DESC LIMIT 1) AS thumbnail_path
    FROM persistent_reef_entities e";

pub fn list_entities(
    db: &Db,
    project_id: Option<&str>,
    plot_id: Option<&str>,
) -> AppResult<Vec<ReefEntity>> {
    let conn = db.lock();
    match (project_id, plot_id) {
        (_, Some(p)) => fetch_all(
            &conn,
            &format!(
                "{ENTITY_SELECT} WHERE e.deleted_at IS NULL AND e.plot_id = ?1 ORDER BY e.code"
            ),
            &[&p],
        ),
        (Some(pr), None) => fetch_all(
            &conn,
            &format!(
                "{ENTITY_SELECT} WHERE e.deleted_at IS NULL AND e.project_id = ?1 ORDER BY e.code"
            ),
            &[&pr],
        ),
        (None, None) => fetch_all(
            &conn,
            &format!("{ENTITY_SELECT} WHERE e.deleted_at IS NULL ORDER BY e.project_id, e.code"),
            &[],
        ),
    }
}

pub fn get_entity(db: &Db, id: &str) -> AppResult<ReefEntity> {
    fetch_one(
        &db.lock(),
        &format!("{ENTITY_SELECT} WHERE e.id = ?1 AND e.deleted_at IS NULL"),
        &[&id],
        "reef entity",
        id,
    )
}

/// Creates an entity with the next readable code of its project (`COR-0001`, …). The code is
/// unique per project; the UUID is the immutable identity.
pub fn create_entity(
    db: &Db,
    project_id: &str,
    mut fields: Map<String, Value>,
) -> AppResult<ReefEntity> {
    let mut conn = db.lock();
    let tx = conn.transaction()?;
    let (prefix, n): (String, i64) = tx.query_row(
        "SELECT entity_code_prefix, next_entity_number FROM conservation_projects WHERE id = ?1 AND deleted_at IS NULL",
        [project_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let code = format!("{prefix}-{n:04}");
    fields.insert("code".into(), json!(code));
    fields.insert("project_id".into(), json!(project_id));
    let id = insert_json(&tx, "persistent_reef_entities", fields)?;
    tx.execute(
        "UPDATE conservation_projects SET next_entity_number = ?1, updated_at = ?2 WHERE id = ?3",
        rusqlite::params![n + 1, now(), project_id],
    )?;
    tx.commit()?;
    drop(conn);
    get_entity(db, &id)
}

pub fn update_entity(db: &Db, id: &str, patch: Value) -> AppResult<ReefEntity> {
    update_json(&db.lock(), "persistent_reef_entities", id, &obj(patch)?)?;
    get_entity(db, id)
}

// ── Observations ─────────────────────────────────────────────────────────────

pub fn create_observation(db: &Db, fields: Value) -> AppResult<Observation> {
    let id = insert_json(&db.lock(), "observations", obj(fields)?)?;
    get_observation(db, &id)
}

pub fn get_observation(db: &Db, id: &str) -> AppResult<Observation> {
    fetch_one(
        &db.lock(),
        "SELECT * FROM observations WHERE id = ?1 AND deleted_at IS NULL",
        &[&id],
        "observation",
        id,
    )
}

pub fn update_observation(db: &Db, id: &str, patch: Value) -> AppResult<Observation> {
    update_json(&db.lock(), "observations", id, &obj(patch)?)?;
    get_observation(db, id)
}

pub fn delete_observation(db: &Db, id: &str) -> AppResult<()> {
    soft_delete(&db.lock(), "observations", id)
}

pub fn observation_for_encounter(db: &Db, encounter_id: &str) -> AppResult<Option<Observation>> {
    let v: Option<Value> = db
        .lock()
        .query_row(
            "SELECT * FROM observations WHERE encounter_id = ?1 AND deleted_at IS NULL ORDER BY created_at DESC LIMIT 1",
            [encounter_id],
            row_to_json,
        )
        .optional()?;
    Ok(v.map(serde_json::from_value).transpose()?)
}

pub fn observations_for_entity(db: &Db, entity_id: &str) -> AppResult<Vec<Observation>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM observations WHERE entity_id = ?1 AND deleted_at IS NULL
         ORDER BY COALESCE(observed_at, created_at)",
        &[&entity_id],
    )
}

pub fn observations_for_plot(db: &Db, plot_id: &str) -> AppResult<Vec<Observation>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM observations WHERE plot_id = ?1 AND deleted_at IS NULL ORDER BY COALESCE(observed_at, created_at) DESC",
        &[&plot_id],
    )
}

pub fn observations_for_dive(db: &Db, dive_id: &str) -> AppResult<Vec<Observation>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM observations WHERE dive_id = ?1 AND deleted_at IS NULL ORDER BY time_s",
        &[&dive_id],
    )
}

pub fn unmatched_observations(db: &Db) -> AppResult<Vec<Observation>> {
    fetch_all(
        &db.lock(),
        "SELECT * FROM observations WHERE deleted_at IS NULL AND match_status IN ('UNMATCHED', 'PROPOSED')
         ORDER BY created_at DESC",
        &[],
    )
}

// ── Match proposals ──────────────────────────────────────────────────────────

const PROPOSAL_SELECT: &str = "SELECT p.*, e.code AS candidate_code,
    (SELECT o.thumbnail_path FROM observations o WHERE o.entity_id = e.id AND o.deleted_at IS NULL
        AND o.thumbnail_path IS NOT NULL ORDER BY COALESCE(o.observed_at, o.created_at) DESC LIMIT 1) AS candidate_thumbnail_path
    FROM match_proposals p JOIN persistent_reef_entities e ON e.id = p.candidate_entity_id";

pub fn insert_proposal(db: &Db, fields: Value) -> AppResult<String> {
    insert_json(&db.lock(), "match_proposals", obj(fields)?)
}

pub fn proposals_for_observation(db: &Db, observation_id: &str) -> AppResult<Vec<MatchProposal>> {
    fetch_all(
        &db.lock(),
        &format!("{PROPOSAL_SELECT} WHERE p.observation_id = ?1 ORDER BY p.method, p.rank"),
        &[&observation_id],
    )
}

pub fn get_proposal(db: &Db, id: &str) -> AppResult<MatchProposal> {
    fetch_one(
        &db.lock(),
        &format!("{PROPOSAL_SELECT} WHERE p.id = ?1"),
        &[&id],
        "match proposal",
        id,
    )
}

pub fn unverified_proposals(db: &Db) -> AppResult<Vec<MatchProposal>> {
    fetch_all(
        &db.lock(),
        &format!(
            "{PROPOSAL_SELECT} WHERE p.status = 'UNVERIFIED' AND p.method = 'COMBINED' AND p.rank = 1
             ORDER BY p.created_at DESC"
        ),
        &[],
    )
}

/// Marks an older UNVERIFIED generation as superseded when a new run replaces it.
pub fn supersede_proposals(
    db: &Db,
    observation_id: &str,
    except_job_id: Option<&str>,
) -> AppResult<usize> {
    Ok(db.lock().execute(
        "UPDATE match_proposals SET status = 'SUPERSEDED', updated_at = ?1
         WHERE observation_id = ?2 AND status = 'UNVERIFIED' AND (?3 IS NULL OR job_id IS NOT ?3)",
        rusqlite::params![now(), observation_id, except_job_id],
    )?)
}

pub fn set_proposal_status(db: &Db, id: &str, status: &str, note: Option<&str>) -> AppResult<()> {
    db.lock().execute(
        "UPDATE match_proposals SET status = ?1, decided_at = ?2, decision_note = ?3, updated_at = ?2 WHERE id = ?4",
        rusqlite::params![status, now(), note, id],
    )?;
    Ok(())
}

// ── Contributions ────────────────────────────────────────────────────────────

const CONTRIB_SELECT: &str = "SELECT c.*, pr.name AS project_name FROM contributions c
    JOIN conservation_projects pr ON pr.id = c.project_id";

pub fn upsert_offer(db: &Db, fields: Map<String, Value>) -> AppResult<Contribution> {
    let dive_id = fields
        .get("dive_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let project_id = fields
        .get("project_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let existing: Option<String> = db
        .lock()
        .query_row(
            "SELECT id FROM contributions WHERE dive_id = ?1 AND project_id = ?2",
            [&dive_id, &project_id],
            |r| r.get(0),
        )
        .optional()?;
    let id = match existing {
        Some(id) => id,
        None => insert_json(&db.lock(), "contributions", fields)?,
    };
    get_contribution(db, &id)
}

pub fn get_contribution(db: &Db, id: &str) -> AppResult<Contribution> {
    fetch_one(
        &db.lock(),
        &format!("{CONTRIB_SELECT} WHERE c.id = ?1 AND c.deleted_at IS NULL"),
        &[&id],
        "contribution",
        id,
    )
}

pub fn contributions_for_dive(db: &Db, dive_id: &str) -> AppResult<Vec<Contribution>> {
    fetch_all(
        &db.lock(),
        &format!(
            "{CONTRIB_SELECT} WHERE c.dive_id = ?1 AND c.deleted_at IS NULL ORDER BY c.created_at"
        ),
        &[&dive_id],
    )
}

pub fn list_contributions(db: &Db) -> AppResult<Vec<Contribution>> {
    fetch_all(
        &db.lock(),
        &format!("{CONTRIB_SELECT} WHERE c.deleted_at IS NULL ORDER BY c.created_at DESC"),
        &[],
    )
}

pub fn update_contribution(db: &Db, id: &str, patch: Value) -> AppResult<Contribution> {
    update_json(&db.lock(), "contributions", id, &obj(patch)?)?;
    get_contribution(db, id)
}

/// Impact counts for a project, computed from local data only (never inflated).
pub fn project_impact(db: &Db, project_id: &str) -> AppResult<Value> {
    let conn = db.lock();
    let q = |sql: &str| -> AppResult<i64> { Ok(conn.query_row(sql, [project_id], |r| r.get(0))?) };
    Ok(json!({
        "plots": q("SELECT COUNT(*) FROM monitoring_plots WHERE project_id = ?1 AND deleted_at IS NULL")?,
        "surveys": q("SELECT COUNT(*) FROM surveys WHERE project_id = ?1 AND deleted_at IS NULL")?,
        "entities": q("SELECT COUNT(*) FROM persistent_reef_entities WHERE project_id = ?1 AND deleted_at IS NULL")?,
        "observations": q("SELECT COUNT(*) FROM observations WHERE project_id = ?1 AND deleted_at IS NULL")?,
        "repeat_observations": q(
            "SELECT COUNT(*) FROM observations o WHERE o.project_id = ?1 AND o.deleted_at IS NULL AND o.entity_id IS NOT NULL
             AND EXISTS (SELECT 1 FROM observations p WHERE p.entity_id = o.entity_id AND p.id != o.id AND p.deleted_at IS NULL)"
        )?,
        "reviewed_observations": q(
            "SELECT COUNT(*) FROM observations WHERE project_id = ?1 AND deleted_at IS NULL AND verification_state != 'AI_UNVERIFIED'"
        )?,
        "contributed_dives": q(
            "SELECT COUNT(*) FROM contributions WHERE project_id = ?1 AND deleted_at IS NULL AND status IN ('ACCEPTED','UNDER_REVIEW','REVIEWED','USED')"
        )?,
        "plots_documented": q(
            "SELECT COUNT(DISTINCT plot_id) FROM observations WHERE project_id = ?1 AND deleted_at IS NULL AND plot_id IS NOT NULL"
        )?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_allocated_per_project_and_crud_round_trips() {
        let db = Db::open_in_memory().unwrap();
        let p1 = create_project(&db, json!({"name": "Reef A"})).unwrap();
        let p2 =
            create_project(&db, json!({"name": "Reef B", "entity_code_prefix": "RST"})).unwrap();
        assert!(p1.accepts_contributions);
        let a = create_entity(&db, &p1.id, Map::new()).unwrap();
        let b = create_entity(&db, &p1.id, Map::new()).unwrap();
        let c = create_entity(&db, &p2.id, Map::new()).unwrap();
        assert_eq!(
            (a.code.as_str(), b.code.as_str(), c.code.as_str()),
            ("COR-0001", "COR-0002", "RST-0001")
        );
        assert_eq!(get_project(&db, &p1.id).unwrap().next_entity_number, 3);
        let plot = create_plot(&db, &p1.id, Map::new()).unwrap();
        let plot2 = create_plot(
            &db,
            &p1.id,
            Map::from_iter([("code".to_string(), json!("T-north"))]),
        )
        .unwrap();
        assert_eq!(
            (plot.code.as_str(), plot2.code.as_str()),
            ("P01", "T-north")
        );
        let site = create_site(&db, json!({"name": "Crystal Bay", "latitude": -8.67, "longitude": 115.21, "sensitive": true})).unwrap();
        assert!(site.sensitive);
        let site = update_site(
            &db,
            &site.id,
            json!({"sensitive": false, "region": "Nusa Penida"}),
        )
        .unwrap();
        assert!(!site.sensitive);
        assert_eq!(site.version, 2);
        delete_site(&db, &site.id).unwrap();
        assert!(get_site(&db, &site.id).is_err());
        let e = update_entity(
            &db,
            &a.id,
            json!({"landmarks": ["big rock"], "taxon_ranks": {"genus": "Acropora"}}),
        )
        .unwrap();
        assert_eq!(e.landmarks, json!(["big rock"]));
        assert_eq!(e.taxon_ranks, Some(json!({"genus": "Acropora"})));
        assert_eq!(list_entities(&db, Some(&p1.id), None).unwrap().len(), 2);
    }
}
