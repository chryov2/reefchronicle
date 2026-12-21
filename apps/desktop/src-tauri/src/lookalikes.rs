//! Look-alike encounters. After a person names one animal, the same name is offered for
//! unreviewed encounters in the same video whose appearance embedding (the DINOv2 vector the
//! worker stores per track) is close. Nothing is named without the person's click: each applied
//! name is their own confirmation, and the review and provenance record which encounter it came
//! from and how similar the two were.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use serde_json::json;

use crate::analysis::{confirmed_state, is_expert, record_review};
use crate::db::Db;
use crate::db::analysis::{self as repo, Encounter, NewIdentification};
use crate::error::{AppError, AppResult};

/// Cosine similarity from which an encounter is offered as a look-alike. On the bannerfish clip
/// (ADR 0018), other bannerfish scored 0.84–0.94 against a named one, except one partly hidden
/// encounter (0.61); corals and other fish scored at most 0.64.
pub const MIN_SIMILARITY: f64 = 0.8;

#[derive(Debug, Clone, Serialize)]
pub struct LookAlike {
    pub encounter: Encounter,
    pub similarity: f64,
}

/// Reads a little-endian float32 `.npy` array (any shape, C order) as a flat vector.
pub fn read_npy_f32(path: &Path) -> AppResult<Vec<f32>> {
    let bytes = std::fs::read(path)?;
    let invalid = |why: &str| AppError::Invalid(format!("{}: {why}", path.display()));
    if bytes.len() < 10 || &bytes[..6] != b"\x93NUMPY" {
        return Err(invalid("not a .npy file"));
    }
    let (header_len, start) = match bytes[6] {
        1 => (u16::from_le_bytes([bytes[8], bytes[9]]) as usize, 10),
        2 | 3 if bytes.len() >= 12 => (
            u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize,
            12,
        ),
        _ => return Err(invalid("unsupported .npy version")),
    };
    let header = bytes
        .get(start..start + header_len)
        .and_then(|h| std::str::from_utf8(h).ok())
        .ok_or_else(|| invalid("truncated header"))?;
    if !header.contains("'descr': '<f4'") || !header.contains("'fortran_order': False") {
        return Err(invalid("expected a C-order float32 array"));
    }
    let (values, _) = bytes[start + header_len..].as_chunks::<4>();
    Ok(values.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

fn unit(v: Vec<f32>) -> Option<Vec<f32>> {
    let norm = v.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt();
    (norm > 1e-9).then(|| {
        v.into_iter()
            .map(|x| (f64::from(x) / norm) as f32)
            .collect()
    })
}

fn similarity(a: &[f32], b: &[f32]) -> Option<f64> {
    (a.len() == b.len()).then(|| {
        a.iter()
            .zip(b)
            .map(|(x, y)| f64::from(*x) * f64::from(*y))
            .sum()
    })
}

/// Unit-length embedding per encounter of a video, from its tracks' `.npy` files. Encounters
/// without a readable, non-zero embedding are left out.
fn embeddings_for_media(db: &Db, media_asset_id: &str) -> AppResult<HashMap<String, Vec<f32>>> {
    let mut out = HashMap::new();
    for track in repo::tracks_for_media(db, media_asset_id)? {
        let (Some(enc), Some(path)) = (track.encounter_id, track.embedding_path) else {
            continue;
        };
        if out.contains_key(&enc) {
            continue;
        }
        match read_npy_f32(Path::new(&path)) {
            Ok(v) => {
                if let Some(u) = unit(v) {
                    out.insert(enc, u);
                }
            }
            Err(e) => log::debug!("no embedding for encounter {enc}: {e}"),
        }
    }
    Ok(out)
}

/// Unreviewed, non-demonstration encounters of the same video that look like `encounter_id`,
/// most similar first.
pub fn find_lookalikes(db: &Db, encounter_id: &str) -> AppResult<Vec<LookAlike>> {
    let source = repo::get_encounter(db, encounter_id)?;
    if source.mock {
        return Ok(vec![]);
    }
    let embeddings = embeddings_for_media(db, &source.media_asset_id)?;
    let Some(query) = embeddings.get(&source.id) else {
        return Ok(vec![]);
    };
    let mut out: Vec<LookAlike> = repo::encounters_for_media(db, &source.media_asset_id)?
        .into_iter()
        .filter(|e| e.id != source.id && !e.mock && e.verification_state == "AI_UNVERIFIED")
        .filter_map(|e| {
            let s = similarity(query, embeddings.get(&e.id)?)?;
            (s >= MIN_SIMILARITY).then_some(LookAlike {
                encounter: e,
                similarity: s,
            })
        })
        .collect();
    out.sort_by(|a, b| b.similarity.total_cmp(&a.similarity));
    Ok(out)
}

/// Gives each target the identification a person entered or confirmed on `from_id`. Each target
/// gets a new identification and review of its own (append-only, the AI proposal is kept).
pub fn apply_identification(
    db: &Db,
    from_id: &str,
    to_ids: &[String],
    reviewer_role: Option<&str>,
) -> AppResult<Vec<Encounter>> {
    let source = repo::get_encounter(db, from_id)?;
    let ident = source
        .identification
        .clone()
        .filter(|i| i.source != "AI")
        .ok_or_else(|| {
            AppError::Invalid("confirm or correct this encounter's identification first".into())
        })?;
    let expert = is_expert(reviewer_role);
    let to_state = confirmed_state(expert);
    let embeddings = embeddings_for_media(db, &source.media_asset_id)?;
    let mut updated = Vec::with_capacity(to_ids.len());
    for id in to_ids {
        let target = repo::get_encounter(db, id)?;
        if target.id == source.id || target.media_asset_id != source.media_asset_id || target.mock {
            return Err(AppError::Invalid(format!(
                "encounter {id} is not another real encounter of the same video"
            )));
        }
        let sim = embeddings
            .get(&source.id)
            .zip(embeddings.get(&target.id))
            .and_then(|(a, b)| similarity(a, b))
            .map(|s| (s * 1000.0).round() / 1000.0);
        let rationale = format!(
            "Same as {} identified at {:.1} s{}",
            ident.display_name,
            source.start_s,
            sim.map(|s| format!(" (look-alike, similarity {s:.2})"))
                .unwrap_or_default()
        );
        repo::add_identification(
            db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: target.id.clone(),
                taxon_id: ident.taxon_id.clone(),
                ranks: ident.ranks.clone(),
                display_name: ident.display_name.clone(),
                display_rank: ident.display_rank.clone(),
                common_name: ident.common_name.clone(),
                aphia_id: ident.aphia_id,
                alternatives: json!([]),
                source: if expert { "REVIEWER" } else { "USER" }.into(),
                model_family: None,
                model_version: None,
                calibrated: ident.calibrated,
                verification_state: to_state.into(),
                rationale: Some(rationale.clone()),
            },
        )?;
        record_review(
            db,
            &target.id,
            &target.verification_state,
            to_state,
            Some(&rationale),
            reviewer_role,
            json!({
                "action": "apply_lookalike", "from": target.verification_state, "to": to_state,
                "source_encounter_id": source.id, "source_identification_id": ident.id,
                "similarity": sim,
            }),
        )?;
        updated.push(repo::get_encounter(db, &target.id)?);
    }
    Ok(updated)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{ReviewAction, ReviewRequest, review_identification};
    use crate::db::analysis::{NewEncounter, NewTrack};
    use crate::db::provenance;

    fn write_npy(path: &Path, v: &[f32]) {
        let mut header = format!(
            "{{'descr': '<f4', 'fortran_order': False, 'shape': ({},), }}",
            v.len()
        );
        while (10 + header.len() + 1) % 64 != 0 {
            header.push(' ');
        }
        header.push('\n');
        let mut bytes = b"\x93NUMPY\x01\x00".to_vec();
        bytes.extend_from_slice(&(header.len() as u16).to_le_bytes());
        bytes.extend_from_slice(header.as_bytes());
        for x in v {
            bytes.extend_from_slice(&x.to_le_bytes());
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn encounter(
        db: &Db,
        dir: &Path,
        media: &str,
        t: f64,
        emb: Option<&[f32]>,
        mock: bool,
    ) -> String {
        let enc = repo::insert_encounter(
            db,
            &NewEncounter {
                id: None,
                dive_id: None,
                media_asset_id: media.into(),
                analysis_run_id: None,
                kind: "ANIMAL_SIGHTING".into(),
                category: "fish".into(),
                start_s: t,
                end_s: t + 1.0,
                confidence: Some(0.6),
                primary_track_id: None,
                thumbnail_path: None,
                seed_box: None,
                mock,
                condition_suggestion: None,
            },
        )
        .unwrap();
        let embedding_path = emb.map(|v| {
            let p = dir.join(format!("{}.npy", enc.id));
            write_npy(&p, v);
            p.to_string_lossy().into_owned()
        });
        repo::insert_track(
            db,
            &NewTrack {
                id: None,
                media_asset_id: media.into(),
                analysis_run_id: None,
                encounter_id: Some(enc.id.clone()),
                category: "fish".into(),
                start_s: t,
                end_s: t + 1.0,
                frame_count: 1,
                confidence: Some(0.6),
                tracking_quality: None,
                origin: "AUTO".into(),
                geometry_path: dir.join("t.json").to_string_lossy().into_owned(),
                embedding_path,
                shape_descriptor: None,
                thumbnail_path: None,
                bbox_first: None,
                provenance: None,
                mock,
            },
        )
        .unwrap();
        repo::add_identification(
            db,
            &NewIdentification {
                subject_type: "ENCOUNTER".into(),
                subject_id: enc.id.clone(),
                taxon_id: None,
                ranks: json!({ "class": { "name": "Teleostei", "confidence": 0.4 } }),
                display_name: "Teleostei".into(),
                display_rank: Some("class".into()),
                common_name: None,
                aphia_id: None,
                alternatives: json!([]),
                source: "AI".into(),
                model_family: Some("BioCLIP 2".into()),
                model_version: None,
                calibrated: false,
                verification_state: "AI_UNVERIFIED".into(),
                rationale: None,
            },
        )
        .unwrap();
        enc.id
    }

    fn seed() -> (Db, tempfile::TempDir) {
        let db = Db::open_in_memory().unwrap();
        for m in ["m1", "m2"] {
            db.lock().execute(
                "INSERT INTO media_assets (id, kind, file_name, file_size_bytes, original_path, imported_at, created_at, updated_at)
                 VALUES (?1, 'VIDEO', 'a.mp4', 1, '/a.mp4', 'x', 'x', 'x')",
                [m],
            ).unwrap();
        }
        (db, tempfile::tempdir().unwrap())
    }

    #[test]
    fn reads_numpy_float32_vectors() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("v.npy");
        write_npy(&p, &[1.5, -2.0, 0.25]);
        assert_eq!(read_npy_f32(&p).unwrap(), vec![1.5, -2.0, 0.25]);
        std::fs::write(&p, b"not numpy").unwrap();
        assert!(read_npy_f32(&p).is_err());
    }

    #[test]
    fn offers_only_unreviewed_lookalikes_of_the_same_video() {
        let (db, tmp) = seed();
        let d = tmp.path();
        let named = encounter(&db, d, "m1", 0.0, Some(&[1.0, 0.0, 0.0]), false);
        let close = encounter(&db, d, "m1", 1.0, Some(&[0.95, 0.3, 0.0]), false);
        let closest = encounter(&db, d, "m1", 2.0, Some(&[2.0, 0.1, 0.0]), false);
        let _different = encounter(&db, d, "m1", 3.0, Some(&[0.5, 0.8, 0.3]), false);
        let _no_embedding = encounter(&db, d, "m1", 4.0, None, false);
        let _demo = encounter(&db, d, "m1", 5.0, Some(&[1.0, 0.0, 0.0]), true);
        let _other_video = encounter(&db, d, "m2", 0.0, Some(&[1.0, 0.0, 0.0]), false);
        let reviewed = encounter(&db, d, "m1", 6.0, Some(&[1.0, 0.01, 0.0]), false);
        let confirm = |id: &str| ReviewRequest {
            encounter_id: id.into(),
            action: ReviewAction::Confirm,
            display_name: None,
            display_rank: None,
            ranks: None,
            common_name: None,
            aphia_id: None,
            rationale: None,
            reviewer_role: None,
        };
        review_identification(&db, &confirm(&reviewed)).unwrap();

        let found = find_lookalikes(&db, &named).unwrap();
        let ids: Vec<&str> = found.iter().map(|l| l.encounter.id.as_str()).collect();
        assert_eq!(ids, vec![closest.as_str(), close.as_str()]);
        assert!(found[0].similarity > found[1].similarity && found[1].similarity >= MIN_SIMILARITY);
    }

    #[test]
    fn applying_a_name_records_the_persons_review_with_its_source() {
        let (db, tmp) = seed();
        let d = tmp.path();
        let named = encounter(&db, d, "m1", 3.0, Some(&[1.0, 0.0]), false);
        let other = encounter(&db, d, "m1", 7.0, Some(&[0.9, 0.1]), false);
        let correct = ReviewRequest {
            encounter_id: named.clone(),
            action: ReviewAction::Correct,
            display_name: Some("Heniochus diphreutes".into()),
            display_rank: Some("species".into()),
            ranks: None,
            common_name: Some("Schooling bannerfish".into()),
            aphia_id: Some(218766),
            rationale: None,
            reviewer_role: None,
        };
        // Only a name a person entered or confirmed can be applied.
        assert!(apply_identification(&db, &named, std::slice::from_ref(&other), None).is_err());
        review_identification(&db, &correct).unwrap();

        let updated =
            apply_identification(&db, &named, std::slice::from_ref(&other), None).unwrap();
        let enc = &updated[0];
        assert_eq!(enc.verification_state, "USER_CONFIRMED");
        let ident = enc.identification.as_ref().unwrap();
        assert_eq!(ident.display_name, "Heniochus diphreutes");
        assert_eq!(ident.common_name.as_deref(), Some("Schooling bannerfish"));
        assert_eq!(ident.aphia_id, Some(218766));
        assert_eq!(ident.source, "USER");
        assert!(ident.rationale.as_deref().unwrap().contains("3.0 s"));
        // The AI proposal stays in the history.
        let history = repo::identification_history(&db, "ENCOUNTER", &other).unwrap();
        assert!(
            history
                .iter()
                .any(|i| i.source == "AI" && i.display_name == "Teleostei")
        );
        let events = provenance::for_subject(&db, "ENCOUNTER", &other).unwrap();
        let ev = events.iter().find(|e| e.event_type == "REVIEWED").unwrap();
        let details = ev.details.as_ref().unwrap();
        assert_eq!(details["action"], json!("apply_lookalike"));
        assert_eq!(details["source_encounter_id"], json!(named));
        assert!(details["similarity"].as_f64().unwrap() > 0.99);
        // Applied encounters are no longer offered.
        assert!(find_lookalikes(&db, &named).unwrap().is_empty());
        // Demonstration data and other videos are refused.
        let other_video = encounter(&db, d, "m2", 0.0, Some(&[1.0, 0.0]), false);
        assert!(apply_identification(&db, &named, &[other_video], None).is_err());
    }
}
