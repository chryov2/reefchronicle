//! Offline-first synchronization with the shared backend (`/sync/push`, `/sync/pull`).
//!
//! - Nothing syncs unless the user selected the dive it belongs to (`sync_selection`).
//! - Original video never uploads. Media records carry metadata only; a thumbnail uploads only
//!   when the user ticked "allow thumbnail to sync" for that file.
//! - Mock (demonstration) analysis results never sync.
//! - Each pending change keeps its `change_id` across retries, so pushes are idempotent.
//! - Version conflicts are stored for explicit resolution; nothing is overwritten silently.

pub mod auth;
pub mod merge;

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::db::analysis as arepo;
use crate::db::telemetry as trepo;
use crate::db::{Db, dives, media, new_id, now, settings};
use crate::error::{AppError, AppResult};
use crate::paths::LibraryPaths;

pub const API_URL_ENV: &str = "REEFCHRONICLE_API_URL";
pub const DEFAULT_API_URL: &str = "http://localhost:8080";
const BATCH: usize = 200;
const TELEMETRY_SYNC_HZ: f64 = 0.5;

/// Dependency order: parents first so server foreign keys resolve.
pub const ENTITY_ORDER: &[&str] = &[
    "dive",
    "media_asset",
    "telemetry_stream",
    "encounter",
    "video_track",
    "taxonomic_identification",
    "review",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub api_url: String,
    pub issuer: String,
    pub client_id: String,
}

pub fn config(db: &Db) -> AppResult<SyncConfig> {
    let api_url = settings::get(db, "sync.api_url")?
        .and_then(|v| v.as_str().map(str::to_string))
        .or_else(|| {
            std::env::var(API_URL_ENV)
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| DEFAULT_API_URL.into());
    let api_url = api_url.trim_end_matches('/').to_string();
    let issuer = settings::get(db, "sync.issuer")?
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{api_url}/dev/oidc"));
    let client_id = settings::get(db, "sync.client_id")?
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| auth::DEFAULT_CLIENT_ID.into());
    Ok(SyncConfig {
        api_url,
        issuer,
        client_id,
    })
}

// ── Selection ────────────────────────────────────────────────────────────────

pub fn select_dive(db: &Db, dive_id: &str, selected: bool) -> AppResult<()> {
    dives::get(db, dive_id)?;
    let conn = db.lock();
    if selected {
        conn.execute(
            "INSERT OR IGNORE INTO sync_selection (entity_type, entity_id, selected_at) VALUES ('dive', ?1, ?2)",
            params![dive_id, now()],
        )?;
    } else {
        conn.execute(
            "DELETE FROM sync_selection WHERE entity_type = 'dive' AND entity_id = ?1",
            [dive_id],
        )?;
        // Unsent changes for an unselected dive are dropped; anything already on the server stays
        // until the user deletes it there (sync never deletes remote data implicitly).
        conn.execute(
            "DELETE FROM sync_outbox WHERE status = 'PENDING' AND entity_type = 'dive' AND entity_id = ?1",
            [dive_id],
        )?;
    }
    Ok(())
}

/// Shares a selected dive with one of the user's organizations (or none). The server checks
/// membership; the organization's reviewers can then see and review the dive's results at
/// the dive's visibility level.
pub fn set_dive_share_org(db: &Db, dive_id: &str, org_id: Option<&str>) -> AppResult<()> {
    let org = org_id.map(str::trim).filter(|o| !o.is_empty());
    let changed = db.lock().execute(
        "UPDATE sync_selection SET org_id = ?1 WHERE entity_type = 'dive' AND entity_id = ?2",
        params![org, dive_id],
    )?;
    if changed == 0 {
        return Err(AppError::Invalid(
            "share the dive before choosing an organization".into(),
        ));
    }
    Ok(())
}

pub fn dive_share_org(db: &Db, dive_id: &str) -> AppResult<Option<String>> {
    Ok(db
        .lock()
        .query_row(
            "SELECT org_id FROM sync_selection WHERE entity_type = 'dive' AND entity_id = ?1",
            [dive_id],
            |r| r.get(0),
        )
        .optional()?
        .flatten())
}

pub fn selected_dives(db: &Db) -> AppResult<Vec<String>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT entity_id FROM sync_selection WHERE entity_type = 'dive' ORDER BY selected_at",
    )?;
    let rows = stmt.query_map([], |r| r.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ── Payloads (only fields the server accepts; it rejects unknown fields) ─────

fn opt<T: Serialize>(map: &mut serde_json::Map<String, Value>, key: &str, v: Option<T>) {
    if let Some(v) = v {
        map.insert(key.into(), json!(v));
    }
}

pub fn dive_payload(db: &Db, dive_id: &str) -> AppResult<Value> {
    let d = dives::get(db, dive_id)?;
    let started_at = d.started_at.clone().ok_or_else(|| {
        AppError::Invalid(format!(
            "dive #{} has no date; set the date and time before sharing it",
            d.dive_number.unwrap_or(0)
        ))
    })?;
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(d.id));
    m.insert("started_at".into(), json!(started_at));
    m.insert(
        "timezone".into(),
        json!(d.timezone.clone().unwrap_or_else(|| "UTC".into())),
    );
    opt(&mut m, "dive_number", d.dive_number);
    opt(&mut m, "site_name", d.site_name);
    opt(&mut m, "surface_latitude", d.surface_latitude);
    opt(&mut m, "surface_longitude", d.surface_longitude);
    opt(&mut m, "location_source", d.location_source);
    opt(&mut m, "duration_s", d.duration_s);
    opt(&mut m, "max_depth_m", d.max_depth_m);
    opt(&mut m, "avg_depth_m", d.avg_depth_m);
    opt(&mut m, "water_temp_c", d.water_temp_c);
    opt(&mut m, "visibility_m", d.visibility_m);
    opt(&mut m, "current", d.current);
    opt(&mut m, "divemaster", d.divemaster);
    opt(&mut m, "operator_name", d.operator_name);
    m.insert("buddies".into(), json!(d.buddies));
    m.insert("equipment".into(), json!(d.equipment));
    m.insert("notes".into(), json!(d.notes.unwrap_or_default()));
    m.insert("visibility".into(), json!(d.visibility));
    let prov: BTreeMap<String, Value> = dives::provenance(db, dive_id)?
        .into_iter()
        .map(|p| {
            (
                p.field,
                json!({ "source": p.source, "source_ref": p.source_ref, "recorded_at": p.recorded_at }),
            )
        })
        .collect();
    if !prov.is_empty() {
        m.insert("field_provenance".into(), json!(prov));
    }
    Ok(Value::Object(m))
}

/// Metadata only. The local path of the original never leaves this computer.
pub fn media_payload(asset: &crate::db::models::MediaAsset, dive_visibility: &str) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(asset.id));
    m.insert("dive_id".into(), json!(asset.dive_id));
    m.insert("kind".into(), json!(asset.kind));
    m.insert(
        "sha256".into(),
        json!(asset.sha256.clone().unwrap_or_default()),
    );
    m.insert("file_name".into(), json!(asset.file_name));
    m.insert("file_size_bytes".into(), json!(asset.file_size_bytes));
    opt(&mut m, "container", asset.container.clone());
    opt(&mut m, "video_codec", asset.video_codec.clone());
    opt(&mut m, "audio_codec", asset.audio_codec.clone());
    opt(&mut m, "width", asset.width);
    opt(&mut m, "height", asset.height);
    opt(&mut m, "fps_num", asset.fps_num);
    opt(&mut m, "fps_den", asset.fps_den);
    opt(&mut m, "duration_s", asset.duration_s);
    opt(&mut m, "recorded_at", asset.recorded_at.clone());
    opt(&mut m, "camera_make", asset.camera_make.clone());
    opt(&mut m, "camera_model", asset.camera_model.clone());
    m.insert("source".into(), json!("LOCAL_FILE"));
    m.insert(
        "visibility".into(),
        json!(most_private(&asset.visibility, dive_visibility)),
    );
    m.insert("share_thumbnail".into(), json!(asset.share_thumbnail));
    m.insert("share_clips".into(), json!(asset.share_clips));
    Value::Object(m)
}

/// The more restrictive of two visibility levels.
pub fn most_private<'a>(a: &'a str, b: &'a str) -> &'a str {
    let rank = |v: &str| {
        crate::VISIBILITY_LEVELS
            .iter()
            .position(|x| *x == v)
            .unwrap_or(0)
    };
    if rank(a) <= rank(b) { a } else { b }
}

fn telemetry_payload(rec: &trepo::TelemetryStreamRecord, visibility: &str) -> AppResult<Value> {
    let stream = crate::telemetry::load_stream(rec)?.downsample(TELEMETRY_SYNC_HZ);
    // Depth/temperature only; GPS fixes stay local (the dive carries the approximate position).
    let samples: Vec<Value> = stream
        .samples
        .iter()
        .map(|s| {
            let mut o = serde_json::Map::new();
            o.insert("t_s".into(), json!(s.t_s));
            opt(&mut o, "depth_m", s.depth_m);
            opt(&mut o, "temp_c", s.temp_c);
            Value::Object(o)
        })
        .collect();
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(rec.id));
    m.insert("dive_id".into(), json!(rec.dive_id));
    m.insert("source".into(), json!(rec.source));
    opt(&mut m, "device_make", rec.device_make.clone());
    opt(&mut m, "device_model", rec.device_model.clone());
    opt(&mut m, "file_name", rec.file_name.clone());
    m.insert("sample_count".into(), json!(samples.len()));
    opt(&mut m, "started_at", rec.started_at.clone());
    m.insert("samples".into(), Value::Array(samples));
    m.insert("visibility".into(), json!(visibility));
    Ok(Value::Object(m))
}

fn encounter_payload(e: &arepo::Encounter, visibility: &str) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(e.id));
    m.insert("dive_id".into(), json!(e.dive_id));
    m.insert("media_asset_id".into(), json!(e.media_asset_id));
    m.insert("kind".into(), json!(e.kind));
    m.insert("start_s".into(), json!(e.start_s));
    m.insert("end_s".into(), json!(e.end_s));
    m.insert("category".into(), json!(e.category));
    m.insert("notes".into(), json!(e.notes.clone().unwrap_or_default()));
    m.insert("verification_state".into(), json!(e.verification_state));
    // Encounters follow the sharing level the user chose for the dive (as tracks do); there
    // is no per-encounter visibility control, so the local column is not consulted.
    m.insert("visibility".into(), json!(visibility));
    opt(&mut m, "passport_added_at", e.passport_added_at.clone());
    Value::Object(m)
}

fn track_payload(t: &arepo::VideoTrack, visibility: &str) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(t.id));
    m.insert("media_asset_id".into(), json!(t.media_asset_id));
    m.insert("encounter_id".into(), json!(t.encounter_id));
    m.insert("category".into(), json!(t.category));
    m.insert("start_s".into(), json!(t.start_s));
    m.insert("end_s".into(), json!(t.end_s));
    m.insert("frame_count".into(), json!(t.frame_count));
    opt(&mut m, "confidence", t.confidence);
    opt(&mut m, "tracking_quality", t.tracking_quality.clone());
    m.insert("origin".into(), json!(t.origin));
    opt(&mut m, "bbox_first", t.bbox_first.clone());
    opt(&mut m, "keyframes", track_keyframes(&t.geometry_path));
    opt(&mut m, "shape_descriptor", t.shape_descriptor.clone());
    opt(&mut m, "model_manifest", t.provenance.clone());
    m.insert("mock".into(), json!(false));
    m.insert("verification_state".into(), json!(t.verification_state));
    m.insert("visibility".into(), json!(visibility));
    Value::Object(m)
}

/// Server limits for synced track geometry (see `validateKeyframes` in the API).
const MAX_KEYFRAMES: usize = 1200;
const MAX_KEYFRAME_VERTICES: usize = 64;
const MAX_KEYFRAMES_BYTES: usize = 480 * 1024; // below the API's 512 KiB, leaving headroom

/// Downsampled per-frame geometry for remote overlays, from the local track file. Keeps at
/// most ~10 keyframes per second plus every visibility change and the last frame, then
/// thins further until the list fits the server limits. Masks (RLE) never leave the
/// desktop. Returns None when the file is missing or has no usable frames.
pub(crate) fn track_keyframes(geometry_path: &str) -> Option<Value> {
    let raw = std::fs::read(geometry_path).ok()?;
    let doc: Value = serde_json::from_slice(&raw).ok()?;
    let frames: Vec<Keyframe> = doc
        .get("frames")?
        .as_array()?
        .iter()
        .filter_map(Keyframe::from_frame)
        .collect();
    if frames.is_empty() {
        return None;
    }
    let mut min_dt = 0.1;
    for _ in 0..12 {
        let kept = thin_keyframes(&frames, min_dt);
        if kept.len() <= MAX_KEYFRAMES {
            let value = Value::Array(kept.iter().map(Keyframe::to_json).collect());
            if value.to_string().len() <= MAX_KEYFRAMES_BYTES {
                return Some(value);
            }
        }
        min_dt *= 2.0;
    }
    None
}

#[derive(Clone, Debug)]
struct Keyframe {
    t_s: f64,
    bbox: [f64; 4],
    polygon: Vec<[f64; 2]>,
    visible: bool,
}

impl Keyframe {
    fn from_frame(f: &Value) -> Option<Keyframe> {
        let t_s = f.get("t_s")?.as_f64()?;
        let b = f.get("bbox")?.as_array()?;
        if b.len() != 4 || !t_s.is_finite() {
            return None;
        }
        let mut bbox = [0.0; 4];
        for (i, v) in b.iter().enumerate() {
            bbox[i] = clamp01(v.as_f64()?);
        }
        let mut polygon: Vec<[f64; 2]> = f
            .get("polygon")
            .and_then(Value::as_array)
            .map(|pts| {
                pts.iter()
                    .filter_map(|p| {
                        let p = p.as_array()?;
                        Some([clamp01(p.first()?.as_f64()?), clamp01(p.get(1)?.as_f64()?)])
                    })
                    .collect()
            })
            .unwrap_or_default();
        if polygon.len() > MAX_KEYFRAME_VERTICES {
            let n = polygon.len();
            polygon = (0..MAX_KEYFRAME_VERTICES)
                .map(|i| polygon[i * n / MAX_KEYFRAME_VERTICES])
                .collect();
        }
        if polygon.len() < 3 {
            polygon.clear();
        }
        let visible = f.get("visible").and_then(Value::as_bool).unwrap_or(true);
        Some(Keyframe {
            t_s,
            bbox,
            polygon,
            visible,
        })
    }

    fn to_json(&self) -> Value {
        let r = |v: f64| (v * 10_000.0).round() / 10_000.0;
        let mut m = serde_json::Map::new();
        m.insert("t_s".into(), json!((self.t_s * 1000.0).round() / 1000.0));
        m.insert("bbox".into(), json!(self.bbox.map(r)));
        if !self.polygon.is_empty() {
            let poly: Vec<[f64; 2]> = self.polygon.iter().map(|p| [r(p[0]), r(p[1])]).collect();
            m.insert("polygon".into(), json!(poly));
        }
        if !self.visible {
            m.insert("visible".into(), json!(false));
        }
        Value::Object(m)
    }
}

fn clamp01(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// Frames at least `min_dt` apart, always keeping visibility changes and the last frame.
fn thin_keyframes(frames: &[Keyframe], min_dt: f64) -> Vec<Keyframe> {
    let mut kept: Vec<Keyframe> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let last = i + 1 == frames.len();
        let keep = match kept.last() {
            None => true,
            Some(prev) => last || prev.visible != f.visible || f.t_s - prev.t_s >= min_dt - 1e-9,
        };
        if keep && kept.last().is_none_or(|p| f.t_s >= p.t_s) {
            kept.push(f.clone());
        }
    }
    kept
}

fn identification_payload(i: &arepo::Identification) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("id".into(), json!(i.id));
    m.insert("subject_type".into(), json!(i.subject_type));
    m.insert("subject_id".into(), json!(i.subject_id));
    m.insert("ranks".into(), i.ranks.clone());
    m.insert("display_name".into(), json!(i.display_name));
    opt(&mut m, "display_rank", i.display_rank.clone());
    m.insert("alternatives".into(), i.alternatives.clone());
    m.insert("source".into(), json!(i.source));
    m.insert("verification_state".into(), json!(i.verification_state));
    opt(&mut m, "supersedes_id", i.supersedes_id.clone());
    Value::Object(m)
}

fn review_payload(r: &arepo::Review) -> Value {
    json!({
        "subject_type": r.subject_type,
        "subject_id": r.subject_id,
        "reviewer_role": r.reviewer_role.clone().unwrap_or_default(),
        "from_state": r.from_state.clone().unwrap_or_default(),
        "to_state": r.to_state,
        "rationale": r.rationale.clone().unwrap_or_default(),
        "created_at": r.created_at,
    })
}

/// (entity_type, entity_id, payload)
pub type Payload = (String, String, Value);

/// Everything that belongs to the selected dives, in dependency order.
pub fn collect_payloads(db: &Db) -> AppResult<(Vec<Payload>, Vec<String>)> {
    let mut out: Vec<Payload> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for dive_id in selected_dives(db)? {
        let dive = match dives::get(db, &dive_id) {
            Ok(d) => d,
            Err(_) => continue,
        };
        let payload = match dive_payload(db, &dive_id) {
            Ok(p) => p,
            Err(e) => {
                skipped.push(e.to_string());
                continue;
            }
        };
        let vis = dive.visibility.clone();
        let first = out.len();
        out.push(("dive".into(), dive_id.clone(), payload));
        let assets = media::list(db, Some(&dive_id))?;
        let mut asset_ids: HashSet<String> = HashSet::new();
        for a in &assets {
            if a.import_status == "DUPLICATE" || a.sha256.is_none() {
                continue;
            }
            asset_ids.insert(a.id.clone());
            out.push(("media_asset".into(), a.id.clone(), media_payload(a, &vis)));
        }
        for s in trepo::list_for_dive(db, &dive_id)? {
            match telemetry_payload(&s, &vis) {
                Ok(p) => out.push(("telemetry_stream".into(), s.id.clone(), p)),
                Err(e) => skipped.push(format!("telemetry {}: {e}", s.id)),
            }
        }
        let encounters: Vec<arepo::Encounter> = arepo::encounters_for_dive(db, &dive_id)?
            .into_iter()
            .filter(|e| !e.mock && asset_ids.contains(&e.media_asset_id))
            .collect();
        for e in &encounters {
            out.push(("encounter".into(), e.id.clone(), encounter_payload(e, &vis)));
        }
        let enc_ids: HashSet<&str> = encounters.iter().map(|e| e.id.as_str()).collect();
        for a in &assets {
            for t in arepo::tracks_for_media(db, &a.id)? {
                if t.mock
                    || !t
                        .encounter_id
                        .as_deref()
                        .is_some_and(|e| enc_ids.contains(e))
                {
                    continue;
                }
                out.push(("video_track".into(), t.id.clone(), track_payload(&t, &vis)));
            }
        }
        for e in &encounters {
            let mut history = arepo::identification_history(db, "ENCOUNTER", &e.id)?;
            history.reverse(); // oldest first so supersedes_id targets exist
            for i in history {
                out.push((
                    "taxonomic_identification".into(),
                    i.id.clone(),
                    identification_payload(&i),
                ));
            }
            // Reviews with a reviewer_user_id came from the server (others' reviews).
            for r in arepo::reviews_for(db, "ENCOUNTER", &e.id)?
                .into_iter()
                .filter(|r| r.reviewer_user_id.is_none())
            {
                out.push(("review".into(), r.id.clone(), review_payload(&r)));
            }
        }
        // Organization sharing applies to every record of the dive except reviews (whose
        // organization the server derives from the reviewer).
        if let Some(org) = dive_share_org(db, &dive_id)? {
            for (ty, _, payload) in &mut out[first..] {
                if ty != "review"
                    && let Some(obj) = payload.as_object_mut()
                {
                    obj.insert("org_id".into(), json!(org));
                }
            }
        }
    }
    Ok((out, skipped))
}

pub(crate) fn hash(v: &Value) -> String {
    let digest = Sha256::digest(v.to_string().as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

// ── Outbox ───────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct OutboxRow {
    pub id: String,
    pub seq: i64,
    pub entity_type: String,
    pub entity_id: String,
    pub operation: String,
    pub base_version: i64,
    pub payload: Value,
    pub payload_hash: String,
    pub status: String,
    pub attempts: i64,
    pub last_error: Option<String>,
}

fn remote_version(db: &Db, ty: &str, id: &str) -> AppResult<(i64, Option<String>)> {
    Ok(db
        .lock()
        .query_row(
            "SELECT remote_version, payload_hash FROM sync_records WHERE entity_type = ?1 AND entity_id = ?2",
            params![ty, id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((0, None)))
}

/// Diffs selected records against what the server last acknowledged and queues changes.
/// Returns (queued, skipped-with-reason).
pub fn enqueue_changes(db: &Db) -> AppResult<(usize, Vec<String>)> {
    let (payloads, skipped) = collect_payloads(db)?;
    let mut queued = 0;
    let mut seq: i64 =
        db.lock()
            .query_row("SELECT COALESCE(MAX(seq), 0) FROM sync_outbox", [], |r| {
                r.get(0)
            })?;
    for (ty, id, payload) in payloads {
        let h = hash(&payload);
        let (version, synced_hash) = remote_version(db, &ty, &id)?;
        if synced_hash.as_deref() == Some(h.as_str()) {
            continue;
        }
        // Append-only types are sent once; later local edits do not exist for them.
        if ty == "review" && version > 0 {
            continue;
        }
        let conn = db.lock();
        let pending: Option<(String, String, String)> = conn
            .query_row(
                "SELECT id, status, payload_hash FROM sync_outbox WHERE entity_type = ?1 AND entity_id = ?2",
                params![ty, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        match pending {
            Some((_, status, _)) if status == "CONFLICT" => continue, // waits for the user
            // A rejected change stays failed until its content changes or the user retries.
            Some((_, status, old_hash)) if status == "FAILED" && old_hash == h => continue,
            Some((outbox_id, _, _)) => {
                // Refresh the payload of a not-yet-sent change; keep its change_id.
                conn.execute(
                    "UPDATE sync_outbox SET payload = ?1, payload_hash = ?2, base_version = ?3, status = 'PENDING', updated_at = ?4 WHERE id = ?5",
                    params![payload.to_string(), h, version, now(), outbox_id],
                )?;
            }
            None => {
                seq += 1;
                conn.execute(
                    "INSERT INTO sync_outbox (id, seq, entity_type, entity_id, operation, base_version, payload, payload_hash, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, 'UPSERT', ?5, ?6, ?7, ?8, ?8)",
                    params![new_id(), seq, ty, id, version, payload.to_string(), h, now()],
                )?;
                queued += 1;
            }
        }
    }
    Ok((queued, skipped))
}

pub fn pending(db: &Db, statuses: &[&str]) -> AppResult<Vec<OutboxRow>> {
    let conn = db.lock();
    let placeholders = statuses.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let order = ENTITY_ORDER
        .iter()
        .enumerate()
        .map(|(i, t)| format!("WHEN '{t}' THEN {i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let mut stmt = conn.prepare(&format!(
        "SELECT id, seq, entity_type, entity_id, operation, base_version, payload, payload_hash, status, attempts, last_error
         FROM sync_outbox WHERE status IN ({placeholders})
         ORDER BY CASE entity_type {order} ELSE 99 END, seq"
    ))?;
    let rows = stmt.query_map(rusqlite::params_from_iter(statuses.iter()), |r| {
        Ok(OutboxRow {
            id: r.get(0)?,
            seq: r.get(1)?,
            entity_type: r.get(2)?,
            entity_id: r.get(3)?,
            operation: r.get(4)?,
            base_version: r.get(5)?,
            payload: serde_json::from_str(&r.get::<_, String>(6)?).unwrap_or(Value::Null),
            payload_hash: r.get(7)?,
            status: r.get(8)?,
            attempts: r.get(9)?,
            last_error: r.get(10)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, Deserialize)]
pub struct PushResult {
    pub change_id: String,
    pub status: String,
    #[serde(default)]
    pub version: Option<i64>,
    #[serde(default)]
    pub current: Option<Value>,
    #[serde(default)]
    pub error: Option<Value>,
}

/// Applies one server answer to local state. Separated from I/O for testing.
pub fn apply_result(db: &Db, row: &OutboxRow, res: &PushResult) -> AppResult<()> {
    let ts = now();
    let conn = db.lock();
    match res.status.as_str() {
        "applied" => {
            conn.execute(
                "INSERT INTO sync_records (entity_type, entity_id, remote_version, payload_hash, last_synced_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT(entity_type, entity_id) DO UPDATE SET remote_version = excluded.remote_version,
                    payload_hash = excluded.payload_hash, last_synced_at = excluded.last_synced_at",
                params![row.entity_type, row.entity_id, res.version.unwrap_or(row.base_version + 1), row.payload_hash, ts],
            )?;
            conn.execute("DELETE FROM sync_outbox WHERE id = ?1", [&row.id])?;
        }
        "conflict" => {
            let remote_v = res
                .current
                .as_ref()
                .and_then(|c| c.get("version"))
                .and_then(Value::as_i64);
            conn.execute(
                "INSERT INTO sync_conflicts (id, outbox_id, entity_type, entity_id, local_payload, remote_payload, remote_version, detected_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    new_id(),
                    row.id,
                    row.entity_type,
                    row.entity_id,
                    row.payload.to_string(),
                    res.current.as_ref().map(|c| c.to_string()),
                    remote_v,
                    ts
                ],
            )?;
            conn.execute(
                "UPDATE sync_outbox SET status = 'CONFLICT', attempts = attempts + 1, last_error = ?1, updated_at = ?2 WHERE id = ?3",
                params![res.error.as_ref().map(|e| e.to_string()).unwrap_or_else(|| "version conflict".into()), ts, row.id],
            )?;
        }
        _ => {
            let msg = res
                .error
                .as_ref()
                .map(|e| {
                    e.get("detail")
                        .or_else(|| e.get("title"))
                        .map(|v| {
                            v.as_str()
                                .map(str::to_string)
                                .unwrap_or_else(|| v.to_string())
                        })
                        .unwrap_or_else(|| e.to_string())
                })
                .unwrap_or_else(|| "rejected by server".into());
            conn.execute(
                "UPDATE sync_outbox SET status = 'FAILED', attempts = attempts + 1, last_error = ?1, updated_at = ?2 WHERE id = ?3",
                params![msg, ts, row.id],
            )?;
        }
    }
    Ok(())
}

// ── HTTP ─────────────────────────────────────────────────────────────────────

pub struct ApiClient {
    pub base: String,
    token: String,
    http: reqwest::Client,
}

impl ApiClient {
    pub fn new(base: &str, token: &str) -> AppResult<Self> {
        Ok(Self {
            base: base.trim_end_matches('/').to_string(),
            token: token.to_string(),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .map_err(|e| AppError::internal(format!("http client: {e}")))?,
        })
    }

    async fn send(&self, req: reqwest::RequestBuilder) -> AppResult<Value> {
        let resp = req
            .bearer_auth(&self.token)
            .send()
            .await
            .map_err(|e| AppError::Worker(format!("cannot reach {}: {e}", self.base)))?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or(Value::Null);
        if status.as_u16() == 401 {
            return Err(AppError::Invalid("not signed in or session expired".into()));
        }
        if !status.is_success() {
            let detail = body
                .get("detail")
                .or_else(|| body.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("request failed");
            return Err(AppError::Invalid(format!(
                "server returned {status}: {detail}"
            )));
        }
        Ok(body)
    }

    pub async fn get(&self, path: &str) -> AppResult<Value> {
        self.send(self.http.get(format!("{}{path}", self.base)))
            .await
    }

    pub async fn post(&self, path: &str, body: &Value) -> AppResult<Value> {
        self.send(self.http.post(format!("{}{path}", self.base)).json(body))
            .await
    }

    pub async fn put_bytes(&self, url: &str, headers: &Value, bytes: Vec<u8>) -> AppResult<()> {
        let mut req = self.http.put(url).body(bytes);
        if let Some(h) = headers.as_object() {
            for (k, v) in h {
                if let Some(s) = v.as_str() {
                    req = req.header(k, s);
                }
            }
        }
        let resp = req
            .send()
            .await
            .map_err(|e| AppError::Worker(format!("upload failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(AppError::Worker(format!(
                "upload failed: {}",
                resp.status()
            )));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncReport {
    pub queued: usize,
    pub applied: usize,
    pub conflicts: usize,
    pub rejected: usize,
    pub pulled: usize,
    /// Pulled records applied locally (others' reviews, server-side edits).
    #[serde(default)]
    pub merged: usize,
    pub thumbnails_uploaded: usize,
    pub skipped: Vec<String>,
    pub errors: Vec<String>,
    pub finished_at: String,
}

pub async fn push(db: &Db, api: &ApiClient, report: &mut SyncReport) -> AppResult<()> {
    let rows = pending(db, &["PENDING"])?;
    for chunk in rows.chunks(BATCH) {
        let changes: Vec<Value> = chunk
            .iter()
            .map(|r| {
                json!({
                    "change_id": r.id, "entity_type": r.entity_type, "entity_id": r.entity_id,
                    "operation": r.operation, "base_version": r.base_version, "payload": r.payload,
                })
            })
            .collect();
        let resp = match api.post("/sync/push", &json!({ "changes": changes })).await {
            Ok(v) => v,
            Err(e) => {
                // Network/auth failure: keep everything pending with the same change_ids.
                let conn = db.lock();
                for r in chunk {
                    conn.execute(
                        "UPDATE sync_outbox SET attempts = attempts + 1, last_error = ?1, updated_at = ?2 WHERE id = ?3",
                        params![e.to_string(), now(), r.id],
                    )?;
                }
                return Err(e);
            }
        };
        let results: Vec<PushResult> =
            serde_json::from_value(resp.get("results").cloned().unwrap_or(Value::Array(vec![])))
                .map_err(|e| AppError::internal(format!("unexpected push response: {e}")))?;
        let by_id: BTreeMap<&str, &PushResult> =
            results.iter().map(|r| (r.change_id.as_str(), r)).collect();
        for row in chunk {
            match by_id.get(row.id.as_str()) {
                Some(res) => {
                    match res.status.as_str() {
                        "applied" => report.applied += 1,
                        "conflict" => report.conflicts += 1,
                        _ => {
                            report.rejected += 1;
                            report.errors.push(format!(
                                "{} {}: {}",
                                row.entity_type,
                                &row.entity_id[..8.min(row.entity_id.len())],
                                res.error
                                    .as_ref()
                                    .map(|e| e.to_string())
                                    .unwrap_or_default()
                            ));
                        }
                    }
                    apply_result(db, row, res)?;
                }
                None => report
                    .errors
                    .push(format!("no result for change {}", row.id)),
            }
        }
    }
    Ok(())
}

pub async fn pull(db: &Db, api: &ApiClient, report: &mut SyncReport) -> AppResult<()> {
    let mut cursor = settings::get(db, "sync.cursor")?
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    loop {
        let page = api
            .get(&format!("/sync/pull?cursor={cursor}&limit=500"))
            .await?;
        let changes = page
            .get("changes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        {
            let conn = db.lock();
            for c in &changes {
                let ty = c["entity_type"].as_str().unwrap_or_default();
                let id = c["entity_id"].as_str().unwrap_or_default();
                let version = c["version"].as_i64().unwrap_or(0);
                conn.execute(
                    "INSERT INTO remote_records (entity_type, entity_id, version, operation, payload, received_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                     ON CONFLICT(entity_type, entity_id) DO UPDATE SET version = excluded.version,
                        operation = excluded.operation, payload = excluded.payload, received_at = excluded.received_at,
                        merged_at = NULL, merge_outcome = NULL
                     WHERE excluded.version > remote_records.version",
                    params![ty, id, version, c["operation"].as_str().unwrap_or("UPSERT"), c.get("payload").map(|p| p.to_string()), now()],
                )?;
            }
        }
        report.pulled += changes.len();
        // The API sends the cursor as a decimal string (64-bit safe in JavaScript clients).
        let next = page
            .get("next_cursor")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(cursor);
        cursor = next;
        settings::set(db, "sync.cursor", &json!(cursor))?;
        if !page
            .get("has_more")
            .and_then(Value::as_bool)
            .unwrap_or(false)
            || changes.is_empty()
        {
            break;
        }
    }
    Ok(())
}

/// Uploads thumbnails the user consented to share (per media asset), once per content hash.
pub async fn upload_thumbnails(db: &Db, api: &ApiClient, report: &mut SyncReport) -> AppResult<()> {
    for dive_id in selected_dives(db)? {
        for a in media::list(db, Some(&dive_id))? {
            if !a.share_thumbnail {
                continue;
            }
            let (remote_v, _) = remote_version(db, "media_asset", &a.id)?;
            if remote_v == 0 {
                continue; // metadata not on the server yet
            }
            let Some(thumb) = a.thumbnail_path.clone() else {
                continue;
            };
            let bytes = match std::fs::read(&thumb) {
                Ok(b) => b,
                Err(_) => continue,
            };
            let file_hash = hash(&json!(Sha256::digest(&bytes).to_vec()));
            let already: Option<String> = db
                .lock()
                .query_row(
                    "SELECT file_hash FROM media_uploads WHERE media_asset_id = ?1 AND derivative = 'THUMBNAIL' AND uploaded_at IS NOT NULL",
                    [&a.id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            if already.as_deref() == Some(file_hash.as_str()) {
                continue;
            }
            let created = api
                .post(
                    &format!("/media-assets/{}/uploads", a.id),
                    &json!({ "derivative": "THUMBNAIL", "content_type": "image/jpeg", "size_bytes": bytes.len(), "consent": true }),
                )
                .await;
            let created = match created {
                Ok(c) => c,
                Err(e) => {
                    report
                        .errors
                        .push(format!("thumbnail {}: {e}", a.file_name));
                    continue;
                }
            };
            let upload_id = created["upload"]["id"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let url = created["upload_url"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            api.put_bytes(&url, &created["headers"], bytes).await?;
            api.post(
                &format!("/media-assets/{}/uploads/{upload_id}/complete", a.id),
                &json!({}),
            )
            .await?;
            db.lock().execute(
                "INSERT INTO media_uploads (media_asset_id, derivative, upload_id, object_key, file_hash, consented_at, uploaded_at)
                 VALUES (?1, 'THUMBNAIL', ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(media_asset_id, derivative) DO UPDATE SET upload_id = excluded.upload_id,
                    object_key = excluded.object_key, file_hash = excluded.file_hash, uploaded_at = excluded.uploaded_at",
                params![a.id, upload_id, created["upload"]["object_key"].as_str(), file_hash, now()],
            )?;
            report.thumbnails_uploaded += 1;
        }
    }
    Ok(())
}

/// Full cycle: queue → push → upload consented thumbnails → pull.
pub async fn run(db: &Db, api: &ApiClient) -> AppResult<SyncReport> {
    let mut report = SyncReport::default();
    let (queued, skipped) = enqueue_changes(db)?;
    report.queued = queued;
    report.skipped = skipped;
    push(db, api, &mut report).await?;
    if let Err(e) = upload_thumbnails(db, api, &mut report).await {
        report.errors.push(e.to_string());
    }
    if let Err(e) = pull(db, api, &mut report).await {
        report.errors.push(format!("pull: {e}"));
    }
    match merge::merge_remote(db) {
        Ok(m) => report.merged = m.merged,
        Err(e) => report.errors.push(format!("merge: {e}")),
    }
    report.finished_at = now();
    settings::set(db, "sync.last_report", &serde_json::to_value(&report)?)?;
    Ok(report)
}

// ── Status and conflicts ─────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Conflict {
    pub id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub local_payload: Value,
    pub remote_payload: Option<Value>,
    pub remote_version: Option<i64>,
    pub detected_at: String,
}

pub fn conflicts(db: &Db) -> AppResult<Vec<Conflict>> {
    let conn = db.lock();
    let mut stmt = conn.prepare(
        "SELECT id, entity_type, entity_id, local_payload, remote_payload, remote_version, detected_at
         FROM sync_conflicts WHERE resolution IS NULL ORDER BY detected_at",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(Conflict {
            id: r.get(0)?,
            entity_type: r.get(1)?,
            entity_id: r.get(2)?,
            local_payload: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(Value::Null),
            remote_payload: r
                .get::<_, Option<String>>(4)?
                .and_then(|s| serde_json::from_str(&s).ok()),
            remote_version: r.get(5)?,
            detected_at: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Explicit resolution. KEEP_LOCAL re-sends the local record on top of the server version
/// (new change_id); KEEP_REMOTE accepts the server record (dive fields are copied locally with
/// provenance `SYNC`; scientific records keep both histories, only the cached state changes).
pub fn resolve_conflict(db: &Db, conflict_id: &str, resolution: &str) -> AppResult<()> {
    let (outbox_id, ty, id, remote_payload, remote_version): (String, String, String, Option<String>, Option<i64>) = db
        .lock()
        .query_row(
            "SELECT outbox_id, entity_type, entity_id, remote_payload, remote_version FROM sync_conflicts WHERE id = ?1 AND resolution IS NULL",
            [conflict_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .map_err(|_| AppError::NotFound(format!("conflict {conflict_id} not found")))?;
    let remote_v = remote_version.unwrap_or(0);
    let ts = now();
    match resolution {
        "KEEP_LOCAL" => {
            let conn = db.lock();
            conn.execute(
                "UPDATE sync_outbox SET id = ?1, base_version = ?2, status = 'PENDING', last_error = NULL, updated_at = ?3 WHERE id = ?4",
                params![new_id(), remote_v, ts, outbox_id],
            )?;
        }
        "KEEP_REMOTE" => {
            let remote: Value = remote_payload
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(Value::Null);
            if ty == "dive" && remote.is_object() {
                apply_remote_dive(db, &id, &remote)?;
            }
            if ty == "encounter"
                && let Some(state) = remote.get("verification_state").and_then(Value::as_str)
            {
                arepo::set_encounter_state(db, &id, state)?;
            }
            let conn = db.lock();
            conn.execute("DELETE FROM sync_outbox WHERE id = ?1", [&outbox_id])?;
            conn.execute(
                "INSERT INTO sync_records (entity_type, entity_id, remote_version, payload_hash, last_synced_at)
                 VALUES (?1, ?2, ?3, NULL, ?4)
                 ON CONFLICT(entity_type, entity_id) DO UPDATE SET remote_version = excluded.remote_version,
                    payload_hash = NULL, last_synced_at = excluded.last_synced_at",
                params![ty, id, remote_v, ts],
            )?;
        }
        other => return Err(AppError::Invalid(format!("unknown resolution {other}"))),
    }
    db.lock().execute(
        "UPDATE sync_conflicts SET resolution = ?1, resolved_at = ?2 WHERE id = ?3",
        params![resolution, ts, conflict_id],
    )?;
    crate::db::provenance::record(
        db,
        crate::db::provenance::NewEvent::user(&ty.to_uppercase(), &id, "SYNC_CONFLICT_RESOLVED")
            .details(json!({ "resolution": resolution, "remote_version": remote_v })),
    )?;
    Ok(())
}

pub(crate) fn apply_remote_dive(db: &Db, id: &str, remote: &Value) -> AppResult<()> {
    let s = |k: &str| remote.get(k).and_then(Value::as_str).map(str::to_string);
    let f = |k: &str| remote.get(k).and_then(Value::as_f64);
    let list = |k: &str| {
        remote.get(k).and_then(Value::as_array).map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
    };
    let patch = crate::db::models::DivePatch {
        site_name: Some(s("site_name")),
        started_at: s("started_at").map(Some),
        timezone: s("timezone").map(Some),
        duration_s: Some(f("duration_s")),
        max_depth_m: Some(f("max_depth_m")),
        avg_depth_m: Some(f("avg_depth_m")),
        water_temp_c: Some(f("water_temp_c")),
        visibility_m: Some(f("visibility_m")),
        current: Some(s("current")),
        divemaster: Some(s("divemaster")),
        operator_name: Some(s("operator_name")),
        notes: Some(s("notes")),
        buddies: list("buddies"),
        equipment: list("equipment"),
        source: Some("SYNC".into()),
        ..Default::default()
    };
    dives::update(db, id, patch)?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatus {
    pub config: SyncConfig,
    pub signed_in: bool,
    pub user: Option<Value>,
    pub selected_dives: Vec<String>,
    pub pending: usize,
    pub failed: Vec<OutboxRow>,
    pub conflicts: usize,
    pub synced_records: i64,
    pub last_report: Option<Value>,
    pub cursor: i64,
}

pub fn status(db: &Db, paths: &LibraryPaths) -> AppResult<SyncStatus> {
    let tokens = auth::load(&paths.root);
    let synced: i64 = db
        .lock()
        .query_row("SELECT COUNT(*) FROM sync_records", [], |r| r.get(0))?;
    Ok(SyncStatus {
        config: config(db)?,
        signed_in: tokens.is_some(),
        user: tokens.and_then(|t| t.user),
        selected_dives: selected_dives(db)?,
        pending: pending(db, &["PENDING"])?.len(),
        failed: pending(db, &["FAILED"])?,
        conflicts: conflicts(db)?.len(),
        synced_records: synced,
        last_report: settings::get(db, "sync.last_report")?,
        cursor: settings::get(db, "sync.cursor")?
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
    })
}

/// Requeues failed changes (after the user fixed the cause), keeping their change_ids.
pub fn retry_failed(db: &Db) -> AppResult<usize> {
    Ok(db.lock().execute(
        "UPDATE sync_outbox SET status = 'PENDING', last_error = NULL, updated_at = ?1 WHERE status = 'FAILED'",
        [now()],
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::analysis::{NewEncounter, NewIdentification};
    use crate::db::media::NewMediaAsset;
    use crate::db::models::DivePatch;

    fn setup() -> (Db, String) {
        let db = Db::open_in_memory().unwrap();
        let d = dives::create(
            &db,
            DivePatch {
                site_name: Some(Some("Crystal Bay".into())),
                started_at: Some(Some("2027-07-14T03:00:00.000Z".into())),
                ..Default::default()
            },
        )
        .unwrap();
        media::insert(
            &db,
            "11111111-1111-7111-8111-111111111111",
            &NewMediaAsset {
                dive_id: Some(d.id.clone()),
                kind: "VIDEO".into(),
                file_name: "GX010001.MP4".into(),
                file_size_bytes: 10,
                source: "LOCAL_FILE".into(),
                original_path: "/Volumes/GoPro/DCIM/GX010001.MP4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        media::set_hash(&db, "11111111-1111-7111-8111-111111111111", "abc").unwrap();
        for (id, mock) in [
            ("22222222-2222-7222-8222-222222222222", false),
            ("33333333-3333-7333-8333-333333333333", true),
        ] {
            arepo::insert_encounter(
                &db,
                &NewEncounter {
                    id: Some(id.into()),
                    dive_id: Some(d.id.clone()),
                    media_asset_id: "11111111-1111-7111-8111-111111111111".into(),
                    kind: "ANIMAL_SIGHTING".into(),
                    category: "turtle".into(),
                    start_s: 1.0,
                    end_s: 2.0,
                    mock,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        arepo::add_identification(
            &db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: "22222222-2222-7222-8222-222222222222".into(),
                ranks: json!({}),
                display_name: "Chelonia mydas".into(),
                source: "AI".into(),
                verification_state: "AI_UNVERIFIED".into(),
                alternatives: json!([]),
                ..Default::default()
            },
        )
        .unwrap();
        (db, d.id)
    }

    #[test]
    fn nothing_syncs_until_a_dive_is_selected_and_originals_never_leave() {
        let (db, dive_id) = setup();
        assert_eq!(enqueue_changes(&db).unwrap().0, 0);
        select_dive(&db, &dive_id, true).unwrap();
        let (queued, skipped) = enqueue_changes(&db).unwrap();
        assert!(skipped.is_empty());
        // dive + media + 1 real encounter + 1 identification; the mock encounter is excluded.
        assert_eq!(queued, 4);
        let rows = pending(&db, &["PENDING"]).unwrap();
        let types: Vec<&str> = rows.iter().map(|r| r.entity_type.as_str()).collect();
        assert_eq!(
            types,
            vec![
                "dive",
                "media_asset",
                "encounter",
                "taxonomic_identification"
            ]
        );
        let all = serde_json::to_string(&rows).unwrap();
        assert!(
            !all.contains("/Volumes/GoPro"),
            "original path must never be sent"
        );
        assert!(!all.contains("33333333"), "mock encounters must never sync");
        assert!(rows[1].payload.get("original_path").is_none());
        // Idempotent: re-enqueue without changes adds nothing and keeps change ids.
        let ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        assert_eq!(enqueue_changes(&db).unwrap().0, 0);
        let again: Vec<String> = pending(&db, &["PENDING"])
            .unwrap()
            .into_iter()
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, again);
    }

    #[test]
    fn applied_conflict_and_rejected_results_update_local_state() {
        let (db, dive_id) = setup();
        select_dive(&db, &dive_id, true).unwrap();
        enqueue_changes(&db).unwrap();
        let rows = pending(&db, &["PENDING"]).unwrap();
        let ok = |r: &OutboxRow| PushResult {
            change_id: r.id.clone(),
            status: "applied".into(),
            version: Some(1),
            current: None,
            error: None,
        };
        apply_result(&db, &rows[0], &ok(&rows[0])).unwrap();
        apply_result(
            &db,
            &rows[1],
            &PushResult {
                change_id: rows[1].id.clone(),
                status: "conflict".into(),
                version: None,
                current: Some(json!({"version": 3, "file_name": "other.mp4"})),
                error: None,
            },
        )
        .unwrap();
        apply_result(
            &db,
            &rows[2],
            &PushResult {
                change_id: rows[2].id.clone(),
                status: "rejected".into(),
                version: None,
                current: None,
                error: Some(json!({"title": "forbidden", "detail": "not your dive"})),
            },
        )
        .unwrap();
        assert_eq!(remote_version(&db, "dive", &dive_id).unwrap().0, 1);
        assert_eq!(
            pending(&db, &["FAILED"]).unwrap()[0].last_error.as_deref(),
            Some("not your dive")
        );
        let c = conflicts(&db).unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].remote_version, Some(3));

        // Editing the dive queues a new change on top of version 1.
        dives::update(
            &db,
            &dive_id,
            DivePatch {
                notes: Some(Some("great vis".into())),
                ..Default::default()
            },
        )
        .unwrap();
        enqueue_changes(&db).unwrap();
        let dive_row = pending(&db, &["PENDING"])
            .unwrap()
            .into_iter()
            .find(|r| r.entity_type == "dive")
            .unwrap();
        assert_eq!(dive_row.base_version, 1);

        // Keep local: re-sent with base version 3 and a fresh change id.
        let conflict_outbox = rows[1].id.clone();
        resolve_conflict(&db, &c[0].id, "KEEP_LOCAL").unwrap();
        let media_row = pending(&db, &["PENDING"])
            .unwrap()
            .into_iter()
            .find(|r| r.entity_type == "media_asset")
            .unwrap();
        assert_eq!(media_row.base_version, 3);
        assert_ne!(media_row.id, conflict_outbox);
        assert!(conflicts(&db).unwrap().is_empty());
        assert_eq!(retry_failed(&db).unwrap(), 1);
    }

    #[test]
    fn keep_remote_copies_dive_fields_with_sync_provenance() {
        let (db, dive_id) = setup();
        select_dive(&db, &dive_id, true).unwrap();
        enqueue_changes(&db).unwrap();
        let row = pending(&db, &["PENDING"]).unwrap().remove(0);
        apply_result(&db, &row, &PushResult {
            change_id: row.id.clone(), status: "conflict".into(), version: None,
            current: Some(json!({"version": 4, "site_name": "Manta Point", "started_at": "2027-07-14T03:00:00Z"})), error: None,
        }).unwrap();
        let c = conflicts(&db).unwrap().remove(0);
        resolve_conflict(&db, &c.id, "KEEP_REMOTE").unwrap();
        assert_eq!(
            dives::get(&db, &dive_id).unwrap().site_name.as_deref(),
            Some("Manta Point")
        );
        let prov = dives::provenance(&db, &dive_id).unwrap();
        assert_eq!(
            prov.iter().find(|p| p.field == "site_name").unwrap().source,
            "SYNC"
        );
        assert_eq!(remote_version(&db, "dive", &dive_id).unwrap().0, 4);
    }

    #[test]
    fn undated_dives_are_skipped_with_a_reason_and_visibility_is_most_private() {
        let db = Db::open_in_memory().unwrap();
        let d = dives::create(&db, DivePatch::default()).unwrap();
        select_dive(&db, &d.id, true).unwrap();
        let (q, skipped) = enqueue_changes(&db).unwrap();
        assert_eq!(q, 0);
        assert!(skipped[0].contains("no date"));
        assert_eq!(most_private("PUBLIC", "PRIVATE"), "PRIVATE");
        assert_eq!(
            most_private("ORGANIZATION_ONLY", "PUBLIC"),
            "ORGANIZATION_ONLY"
        );
    }

    /// Full round trip against a running API (`pnpm dev:infra`, seed, `go run ./cmd/api`):
    /// PKCE login through the dev issuer, push, idempotent replay, edit, pull.
    /// Run with `cargo test -- --ignored live_sync`.
    #[tokio::test]
    #[ignore = "needs the Go API on localhost:8080"]
    async fn live_sync_round_trip_against_local_api() {
        let api_url = std::env::var(API_URL_ENV).unwrap_or_else(|_| DEFAULT_API_URL.into());
        if reqwest::get(format!("{api_url}/health")).await.is_err() {
            eprintln!("skipping: API not running at {api_url}");
            return;
        }
        let login = auth::start_login(
            &format!("{api_url}/dev/oidc"),
            auth::DEFAULT_CLIENT_ID,
            Some("dev-diver"),
        )
        .await
        .unwrap();
        let url = login.authorize_url.clone();
        let finish = tokio::spawn(login.finish());
        // The dev issuer redirects straight to the loopback listener for a given persona.
        let _ = reqwest::get(&url).await;
        let tokens = finish.await.unwrap().unwrap();
        assert!(!tokens.access_token.is_empty());
        let api = ApiClient::new(&api_url, &tokens.access_token).unwrap();
        let me = api.get("/me").await.unwrap();
        assert!(me.get("id").is_some());

        // Fresh UUIDs so the test can run repeatedly against the same database.
        let db = Db::open_in_memory().unwrap();
        let d = dives::create(
            &db,
            DivePatch {
                site_name: Some(Some("Sync test reef".into())),
                started_at: Some(Some("2027-07-14T03:00:00.000Z".into())),
                max_depth_m: Some(Some(18.2)),
                ..Default::default()
            },
        )
        .unwrap();
        let mid = new_id();
        media::insert(
            &db,
            &mid,
            &NewMediaAsset {
                dive_id: Some(d.id.clone()),
                kind: "VIDEO".into(),
                file_name: "GX010042.MP4".into(),
                file_size_bytes: 1234,
                source: "LOCAL_FILE".into(),
                original_path: "/Users/someone/private/GX010042.MP4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        media::set_hash(&db, &mid, &"ab".repeat(32)).unwrap();
        let eid = new_id();
        arepo::insert_encounter(
            &db,
            &NewEncounter {
                id: Some(eid.clone()),
                dive_id: Some(d.id.clone()),
                media_asset_id: mid.clone(),
                kind: "ANIMAL_SIGHTING".into(),
                category: "turtle".into(),
                start_s: 8.0,
                end_s: 12.0,
                ..Default::default()
            },
        )
        .unwrap();
        arepo::add_identification(
            &db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: eid.clone(),
                ranks: json!({"genus": {"name": "Chelonia", "confidence": 0.8}}),
                display_name: "Chelonia sp.".into(),
                display_rank: Some("genus".into()),
                source: "AI".into(),
                verification_state: "AI_UNVERIFIED".into(),
                alternatives: json!([]),
                ..Default::default()
            },
        )
        .unwrap();
        select_dive(&db, &d.id, true).unwrap();

        let report = run(&db, &api).await.unwrap();
        assert_eq!(report.rejected, 0, "{:?}", report.errors);
        assert_eq!(report.applied, 4, "{report:?}");
        assert_eq!(
            pending(&db, &["PENDING", "FAILED", "CONFLICT"])
                .unwrap()
                .len(),
            0
        );

        // Server has the dive; the private original path is not anywhere in it.
        let remote = api.get(&format!("/dives/{}", d.id)).await.unwrap();
        assert_eq!(remote["site_name"], "Sync test reef");
        let remote_media = api.get(&format!("/media-assets/{mid}")).await.unwrap();
        assert!(!remote_media.to_string().contains("/Users/someone/private"));

        // Nothing changed → nothing sent.
        let again = run(&db, &api).await.unwrap();
        assert_eq!(again.queued, 0);
        assert_eq!(again.applied, 0);

        // Local edit → versioned update applied on top of the server version.
        dives::update(
            &db,
            &d.id,
            DivePatch {
                notes: Some(Some("Turtle at the cleaning station".into())),
                ..Default::default()
            },
        )
        .unwrap();
        let edit = run(&db, &api).await.unwrap();
        assert_eq!(edit.applied, 1, "{edit:?}");
        let remote = api.get(&format!("/dives/{}", d.id)).await.unwrap();
        assert_eq!(remote["notes"], "Turtle at the cleaning station");
        assert!(edit.pulled > 0 || again.pulled > 0 || report.pulled > 0);
    }

    fn write_track_file(dir: &std::path::Path, frames: Vec<Value>) -> String {
        let path = dir.join("track.json");
        std::fs::write(&path, json!({ "frames": frames }).to_string()).unwrap();
        path.to_string_lossy().into()
    }

    #[test]
    fn keyframes_are_thinned_bounded_and_keep_visibility_changes() {
        let dir = tempfile::tempdir().unwrap();
        // 30 fps for 4 s; the object is lost between 2.0 s and 2.5 s; 100-point polygons.
        let poly: Vec<Value> = (0..100)
            .map(|i| {
                let a = i as f64 / 100.0 * std::f64::consts::TAU;
                json!([0.5 + 0.1 * a.cos(), 0.5 + 0.1 * a.sin()])
            })
            .collect();
        let frames: Vec<Value> = (0..120)
            .map(|i| {
                let t = i as f64 / 30.0;
                let visible = !(2.0..2.5).contains(&t);
                json!({ "t_s": t, "frame_index": i, "bbox": [0.1 + t / 10.0, 0.2, 0.3, 0.4],
                        "polygon": if visible { Value::Array(poly.clone()) } else { json!([]) },
                        "rle": { "counts": "secret-mask" }, "score": 0.9, "visible": visible })
            })
            .collect();
        let path = write_track_file(dir.path(), frames);
        let kfs = track_keyframes(&path).expect("keyframes");
        let kfs = kfs.as_array().unwrap();
        // ~10 per second plus visibility edges and the last frame, not every frame.
        assert!(
            kfs.len() >= 38 && kfs.len() <= 46,
            "{} keyframes",
            kfs.len()
        );
        let times: Vec<f64> = kfs.iter().map(|k| k["t_s"].as_f64().unwrap()).collect();
        assert!(times.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(
            *times.last().unwrap(),
            (119.0f64 / 30.0 * 1000.0).round() / 1000.0
        );
        let first_lost = kfs
            .iter()
            .position(|k| k["visible"] == json!(false))
            .unwrap();
        assert!((times[first_lost] - 2.0).abs() < 0.04);
        let regained = first_lost
            + kfs[first_lost..]
                .iter()
                .position(|k| k.get("visible").is_none())
                .unwrap();
        assert!((times[regained] - 2.5).abs() < 0.04);
        for k in kfs {
            assert!(k.get("rle").is_none(), "masks must not sync");
            if let Some(p) = k.get("polygon") {
                assert!(p.as_array().unwrap().len() <= MAX_KEYFRAME_VERTICES);
            }
        }
    }

    #[test]
    fn long_tracks_fit_the_server_limits_and_missing_files_yield_none() {
        let dir = tempfile::tempdir().unwrap();
        let poly: Vec<Value> = (0..64).map(|i| json!([i as f64 / 64.0, 0.5])).collect();
        // 40 minutes at 30 fps.
        let frames: Vec<Value> = (0..72_000)
            .map(|i| json!({ "t_s": i as f64 / 30.0, "bbox": [0.1, 0.1, 0.2, 0.2], "polygon": poly, "visible": true }))
            .collect();
        let path = write_track_file(dir.path(), frames);
        let kfs = track_keyframes(&path).expect("keyframes");
        assert!(kfs.as_array().unwrap().len() <= MAX_KEYFRAMES);
        assert!(kfs.to_string().len() <= MAX_KEYFRAMES_BYTES);
        assert!(track_keyframes(dir.path().join("missing.json").to_str().unwrap()).is_none());
    }

    fn remote(db: &Db, ty: &str, id: &str, version: i64, op: &str, payload: Value) {
        db.lock()
            .execute(
                "INSERT INTO remote_records (entity_type, entity_id, version, operation, payload, received_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![ty, id, version, op, payload.to_string(), now()],
            )
            .unwrap();
    }

    #[test]
    fn pulled_records_merge_without_overwriting_local_work() {
        let (db, dive_id) = setup();
        let enc = "22222222-2222-7222-8222-222222222222";
        select_dive(&db, &dive_id, true).unwrap();
        enqueue_changes(&db).unwrap();
        for r in pending(&db, &["PENDING"]).unwrap() {
            let res = PushResult {
                change_id: r.id.clone(),
                status: "applied".into(),
                version: Some(1),
                current: None,
                error: None,
            };
            apply_result(&db, &r, &res).unwrap();
        }
        assert!(pending(&db, &["PENDING"]).unwrap().is_empty());

        // A local dive edit is waiting to be pushed when the pull brings a web edit.
        dives::update(
            &db,
            &dive_id,
            DivePatch {
                notes: Some(Some("local note".into())),
                ..Default::default()
            },
        )
        .unwrap();
        enqueue_changes(&db).unwrap();

        remote(
            &db,
            "dive",
            &dive_id,
            2,
            "UPSERT",
            json!({ "id": dive_id, "site_name": "Elsewhere" }),
        );
        remote(
            &db,
            "encounter",
            enc,
            2,
            "UPSERT",
            json!({ "id": enc, "verification_state": "COMMUNITY_REVIEWED", "notes": "checked by the reef team" }),
        );
        remote(
            &db,
            "media_asset",
            "11111111-1111-7111-8111-111111111111",
            1,
            "UPSERT",
            json!({}),
        );
        remote(
            &db,
            "review",
            "rev-remote-1",
            1,
            "UPSERT",
            json!({
            "id": "rev-remote-1", "subject_type": "encounter", "subject_id": enc,
            "reviewer_user_id": "user-reviewer", "reviewer_role": "REVIEWER",
            "from_state": "AI_UNVERIFIED", "to_state": "COMMUNITY_REVIEWED", "rationale": "carapace scutes",
            "created_at": "2027-07-20T10:00:00Z" }),
        );
        remote(
            &db,
            "review",
            "rev-unknown",
            1,
            "UPSERT",
            json!({
            "subject_type": "encounter", "subject_id": "not-local", "to_state": "REJECTED" }),
        );
        remote(
            &db,
            "persistent_reef_entity",
            "ent-other",
            3,
            "UPSERT",
            json!({
            "id": "ent-other", "code": "COR-0042", "kind": "CORAL_COLONY", "status": "ACTIVE",
            "project_id": "proj-1", "owner_user_id": "user-2" }),
        );
        remote(
            &db,
            "observation",
            "obs-other",
            1,
            "UPSERT",
            json!({ "id": "obs-other", "entity_id": "ent-other", "observed_at": "2027-06-01T02:00:00Z" }),
        );
        remote(
            &db,
            "encounter",
            "not-local-enc",
            1,
            "DELETE",
            json!({ "id": "not-local-enc", "deleted": true }),
        );

        let report = merge::merge_remote(&db).unwrap();
        assert_eq!(report.merged, 2, "{report:?}"); // encounter fast-forward + review appended
        assert_eq!(report.deferred, 1); // dive: local change pending

        // Encounter fast-forwarded, with provenance, and not queued back as a local edit.
        let e = arepo::get_encounter(&db, enc).unwrap();
        assert_eq!(e.verification_state, "COMMUNITY_REVIEWED");
        assert_eq!(e.notes.as_deref(), Some("checked by the reef team"));
        assert_eq!(remote_version(&db, "encounter", enc).unwrap().0, 2);
        enqueue_changes(&db).unwrap();
        let queued: Vec<String> = pending(&db, &["PENDING"])
            .unwrap()
            .into_iter()
            .map(|r| r.entity_type)
            .collect();
        assert_eq!(
            queued,
            vec!["dive".to_string()],
            "only the local dive edit is pending"
        );
        let events = crate::db::provenance::for_subject(&db, "ENCOUNTER", enc).unwrap();
        assert!(events.iter().any(|ev| ev.event_type == "SYNC_MERGED"));

        // The dive keeps the local value until the user resolves the push conflict.
        assert_eq!(
            dives::get(&db, &dive_id).unwrap().site_name.as_deref(),
            Some("Crystal Bay")
        );

        // The reviewer's review is appended to local history and never pushed back.
        let reviews = arepo::reviews_for(&db, "ENCOUNTER", enc).unwrap();
        let remote_review = reviews.iter().find(|r| r.id == "rev-remote-1").unwrap();
        assert_eq!(
            remote_review.reviewer_user_id.as_deref(),
            Some("user-reviewer")
        );
        let (payloads, _) = collect_payloads(&db).unwrap();
        assert!(!payloads.iter().any(|(_, id, _)| id == "rev-remote-1"));

        // Others' reef entities are listed read-only, not copied into local reef tables.
        let shared = merge::shared_reef_entities(&db).unwrap();
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].code.as_deref(), Some("COR-0042"));
        assert_eq!(shared[0].observation_count, 1);
        let local_entities: i64 = db
            .lock()
            .query_row("SELECT COUNT(*) FROM persistent_reef_entities", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(local_entities, 0);

        // Idempotent: a second pass only revisits the deferred dive.
        let again = merge::merge_remote(&db).unwrap();
        assert_eq!((again.merged, again.deferred, again.unchanged), (0, 1, 0));
    }

    #[test]
    fn web_edits_fast_forward_a_dive_with_no_local_changes() {
        let (db, dive_id) = setup();
        select_dive(&db, &dive_id, true).unwrap();
        enqueue_changes(&db).unwrap();
        for r in pending(&db, &["PENDING"]).unwrap() {
            let res = PushResult {
                change_id: r.id.clone(),
                status: "applied".into(),
                version: Some(1),
                current: None,
                error: None,
            };
            apply_result(&db, &r, &res).unwrap();
        }
        let mut remote_dive = dive_payload(&db, &dive_id).unwrap();
        remote_dive["notes"] = json!("edited on the web");
        remote(&db, "dive", &dive_id, 2, "UPSERT", remote_dive);
        assert_eq!(merge::merge_remote(&db).unwrap().merged, 1);
        assert_eq!(
            dives::get(&db, &dive_id).unwrap().notes.as_deref(),
            Some("edited on the web")
        );
        assert_eq!(remote_version(&db, "dive", &dive_id).unwrap().0, 2);
        assert_eq!(
            enqueue_changes(&db).unwrap().0,
            0,
            "merged content is not pushed back"
        );
    }

    async fn dev_client(api_url: &str, persona: &str) -> ApiClient {
        let login = auth::start_login(
            &format!("{api_url}/dev/oidc"),
            auth::DEFAULT_CLIENT_ID,
            Some(persona),
        )
        .await
        .unwrap();
        let url = login.authorize_url.clone();
        let finish = tokio::spawn(login.finish());
        let _ = reqwest::get(&url).await;
        let tokens = finish.await.unwrap().unwrap();
        ApiClient::new(api_url, &tokens.access_token).unwrap()
    }

    /// A dive shared with an organization is reviewed there by another user; the owner's next
    /// sync appends that review locally and fast-forwards the encounter state. A user outside
    /// the organization cannot attach records to it.
    #[tokio::test]
    #[ignore = "needs the Go API on localhost:8080"]
    async fn live_org_review_reaches_the_owner_desktop() {
        let api_url = std::env::var(API_URL_ENV).unwrap_or_else(|_| DEFAULT_API_URL.into());
        let diver = dev_client(&api_url, "dev-diver").await;
        let reviewer = dev_client(&api_url, "dev-reviewer").await;
        let me = diver.get("/me").await.unwrap();
        let org = me["memberships"][0]["org_id"]
            .as_str()
            .expect("dev-diver has an organization")
            .to_string();

        let db = Db::open_in_memory().unwrap();
        let d = dives::create(
            &db,
            DivePatch {
                site_name: Some(Some("Org review reef".into())),
                started_at: Some(Some("2027-08-02T01:00:00.000Z".into())),
                visibility: Some("ORGANIZATION_ONLY".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let mid = new_id();
        media::insert(
            &db,
            &mid,
            &NewMediaAsset {
                dive_id: Some(d.id.clone()),
                kind: "VIDEO".into(),
                file_name: "GX010077.MP4".into(),
                file_size_bytes: 99,
                source: "LOCAL_FILE".into(),
                original_path: "/private/GX010077.MP4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        media::set_hash(&db, &mid, &"cd".repeat(32)).unwrap();
        let eid = new_id();
        arepo::insert_encounter(
            &db,
            &NewEncounter {
                id: Some(eid.clone()),
                dive_id: Some(d.id.clone()),
                media_asset_id: mid.clone(),
                kind: "ANIMAL_SIGHTING".into(),
                category: "turtle".into(),
                start_s: 3.0,
                end_s: 9.0,
                ..Default::default()
            },
        )
        .unwrap();
        select_dive(&db, &d.id, true).unwrap();
        set_dive_share_org(&db, &d.id, Some(&org)).unwrap();
        let first = run(&db, &diver).await.unwrap();
        assert_eq!(first.rejected, 0, "{:?}", first.errors);
        let remote_enc = diver.get(&format!("/encounters/{eid}")).await.unwrap();
        assert_eq!(remote_enc["org_id"], json!(org));
        assert_eq!(remote_enc["visibility"], "ORGANIZATION_ONLY");

        // Another member reviews the encounter on the server.
        reviewer
            .post(&format!("/encounters/{eid}/reviews"),
                &json!({ "to_state": "COMMUNITY_REVIEWED", "rationale": "Scute pattern visible at 00:05" }))
            .await
            .unwrap();

        let cursor = |db: &Db| {
            settings::get(db, "sync.cursor")
                .unwrap()
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
        };
        let cursor_after_first = cursor(&db);
        assert!(
            cursor_after_first > 0,
            "the pull cursor advances (the API sends it as a string)"
        );
        let second = run(&db, &diver).await.unwrap();
        assert!(cursor(&db) > cursor_after_first);
        assert_eq!(second.rejected, 0, "{:?}", second.errors);
        assert!(second.merged >= 2, "{second:?}");
        assert_eq!(
            arepo::get_encounter(&db, &eid).unwrap().verification_state,
            "COMMUNITY_REVIEWED"
        );
        let reviews = arepo::reviews_for(&db, "ENCOUNTER", &eid).unwrap();
        let r = reviews
            .iter()
            .find(|r| r.reviewer_user_id.is_some())
            .expect("remote review merged");
        assert_eq!(
            r.rationale.as_deref(),
            Some("Scute pattern visible at 00:05")
        );
        assert_eq!(r.to_state, "COMMUNITY_REVIEWED");

        // Nothing is pushed back and no conflict appears.
        let third = run(&db, &diver).await.unwrap();
        assert_eq!(
            (third.queued, third.applied, third.conflicts),
            (0, 0, 0),
            "{third:?}"
        );
        assert!(conflicts(&db).unwrap().is_empty());

        // A user outside the organization cannot attach records to it.
        let outsider = dev_client(&api_url, "dev-diver-2").await;
        let db2 = Db::open_in_memory().unwrap();
        let d2 = dives::create(
            &db2,
            DivePatch {
                started_at: Some(Some("2027-08-03T01:00:00.000Z".into())),
                ..Default::default()
            },
        )
        .unwrap();
        select_dive(&db2, &d2.id, true).unwrap();
        set_dive_share_org(&db2, &d2.id, Some(&org)).unwrap();
        let refused = run(&db2, &outsider).await.unwrap();
        assert_eq!(refused.applied, 0, "{refused:?}");
        assert_eq!(refused.rejected, 1, "{refused:?}");
    }
}
