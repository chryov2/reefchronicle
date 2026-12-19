//! Headless walk-through of the MVP "definition of completion" using the real host code, the
//! real Python worker with real models (Apple MPS here), WoRMS/OBIS and the local Go API.
//!
//! Honest scope notes, also written into the report:
//! - The two "dives" are the two halves of one CC BY 4.0 survey clip (Ifremer, Coral Sea),
//!   imported as separate files. Matching between them exercises the pipeline; it is not
//!   evidence about real long-term re-identification.
//! - The dive-computer CSV is a small hand-written test file, labelled as such.
//! - The UI is not driven here; this exercises the same commands the UI calls.
//!
//! Requirements: `REEFCHRONICLE_ML_TESTS=1`, the `ml` extra and installed models, network for
//! WoRMS, and the API on localhost:8080 (`pnpm dev:infra`, seed, `go run ./cmd/api`).
//! Run: `REEFCHRONICLE_ML_TESTS=1 cargo test -- --ignored --nocapture definition_of_completion`

#![cfg(test)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::db::analysis as arepo;
use crate::db::models::DivePatch;
use crate::db::reef as rrepo;
use crate::db::{Db, dives, jobs as job_repo, media, provenance, telemetry as trepo};
use crate::jobs::{Emitter, JobManager, ingest, reef_jobs, worker_jobs};
use crate::media::ffmpeg::Ffmpeg;
use crate::paths::LibraryPaths;
use crate::reef::{self, DecisionRequest, MatchDecision, NewObservationRequest};
use crate::sync::{self, ApiClient, auth};
use crate::worker_manager::WorkerManager;
use crate::{passport, taxonomy, telemetry};

async fn wait(db: &Db, id: &str, secs: u64) -> crate::db::models::Job {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < deadline {
        let j = job_repo::get(db, id).unwrap();
        if j.is_terminal() {
            return j;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("job {id} did not finish in {secs}s");
}

async fn cut(ff: &Ffmpeg, src: &Path, out: &Path, start: f64, dur: f64, recorded: &str) {
    let status = tokio::process::Command::new(&ff.ffmpeg)
        .args([
            "-y",
            "-nostdin",
            "-loglevel",
            "error",
            "-ss",
            &start.to_string(),
            "-i",
        ])
        .arg(src)
        .args([
            "-t",
            &dur.to_string(),
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-pix_fmt",
            "yuv420p",
            "-an",
        ])
        .args(["-metadata", &format!("creation_time={recorded}")])
        .arg(out)
        .status()
        .await
        .unwrap();
    assert!(status.success());
}

#[tokio::test]
#[ignore = "real models + network + local API; minutes"]
async fn definition_of_completion() {
    if std::env::var("REEFCHRONICLE_ML_TESTS").ok().as_deref() != Some("1") {
        eprintln!("skipping: set REEFCHRONICLE_ML_TESTS=1");
        return;
    }
    let mut report = serde_json::Map::new();
    let mut step = |name: &str, v: Value| {
        eprintln!("✔ {name}: {v}");
        report.insert(name.to_string(), v);
    };
    let started = Instant::now();

    // 1. Launch: library + database + worker + job manager (what lib.rs does at startup).
    let fixture: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "..",
        "services",
        "ai-worker",
        "fixtures",
        "real",
        "titan_triggerfish_chesterfield.mp4",
    ]
    .iter()
    .collect();
    assert!(
        fixture.exists(),
        "run services/ai-worker/scripts/fetch_real_fixtures.py first"
    );
    let tmp = tempfile::tempdir().unwrap();
    let paths = LibraryPaths::new(tmp.path().join("library"));
    paths.ensure().unwrap();
    let home_models = PathBuf::from(std::env::var("HOME").unwrap())
        .join("Library/Application Support/org.reefchronicle.desktop/models");
    std::fs::remove_dir_all(paths.models_dir()).ok();
    std::os::unix::fs::symlink(&home_models, paths.models_dir()).unwrap();
    let db = Db::open(&paths.db_path()).unwrap();
    let ff = Ffmpeg::locate().await.unwrap();
    let worker = WorkerManager::new(paths.clone(), Arc::new(|_| {}));
    let health = worker.request("health", json!({})).await.unwrap();
    assert_eq!(health["mock"], false, "real adapters required: {health}");
    let emit: Emitter = Arc::new(|_, _| {});
    let manager = JobManager::new(db.clone(), paths.clone(), emit, 2);
    let ffmpeg = Arc::new(tokio::sync::RwLock::new(Some(ff.clone())));
    manager.register(ingest::KIND, Arc::new(ingest::IngestRunner { ffmpeg }));
    let runner = Arc::new(worker_jobs::WorkerJobRunner {
        worker: worker.clone(),
    });
    manager.register(worker_jobs::ANALYZE, runner.clone());
    manager.register(
        reef_jobs::KIND,
        Arc::new(reef_jobs::ReefMatchRunner {
            worker: worker.clone(),
        }),
    );
    step(
        "1_launch",
        json!({ "device": health["device"], "worker": health["worker_version"], "mock": health["mock"] }),
    );

    // 2. Create dives.
    let mk_dive = |date: &str| {
        dives::create(
            &db,
            DivePatch {
                site_name: Some(Some("Chesterfield-Bellona (demo)".into())),
                started_at: Some(Some(date.into())),
                timezone: Some(Some("Pacific/Noumea".into())),
                surface_latitude: Some(Some(-19.9)),
                surface_longitude: Some(Some(158.6)),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let dive_a = mk_dive("2027-07-14T01:00:00.000Z");
    let dive_b = mk_dive("2028-01-14T01:00:00.000Z");
    step(
        "2_create_dive",
        json!({ "dives": [dive_a.dive_number, dive_b.dive_number] }),
    );

    // 3. Import underwater video (two files: the two halves of the clip).
    let clip_a = tmp.path().join("DIVE_A_GX010001.mp4");
    let clip_b = tmp.path().join("DIVE_B_GX010002.mp4");
    cut(
        &ff,
        &fixture,
        &clip_a,
        0.0,
        9.0,
        "2027-07-14T01:10:00.000000Z",
    )
    .await;
    cut(
        &ff,
        &fixture,
        &clip_b,
        9.0,
        9.8,
        "2028-01-14T01:10:00.000000Z",
    )
    .await;
    let mut assets = Vec::new();
    for (dive, clip) in [(&dive_a, &clip_a), (&dive_b, &clip_b)] {
        let (summary, json_probe) = ff.probe(clip).await.unwrap();
        let id = crate::db::new_id();
        media::insert(
            &db,
            &id,
            &media::NewMediaAsset {
                dive_id: Some(dive.id.clone()),
                kind: "VIDEO".into(),
                file_name: clip.file_name().unwrap().to_string_lossy().into(),
                file_size_bytes: std::fs::metadata(clip).unwrap().len() as i64,
                container: summary.container.clone(),
                video_codec: summary.video_codec.clone(),
                width: summary.width,
                height: summary.height,
                fps_num: summary.fps_num,
                fps_den: summary.fps_den,
                duration_s: summary.duration_s,
                recorded_at: summary.recorded_at.clone(),
                source: "LOCAL_FILE".into(),
                original_path: clip.to_string_lossy().into(),
                probe_json: Some(json_probe),
                ..Default::default()
            },
        )
        .unwrap();
        let j = manager
            .enqueue(ingest::KIND, Some("MEDIA"), Some(&id), json!({}))
            .unwrap();
        assert_eq!(wait(&db, &j.id, 300).await.status, "SUCCEEDED");
        assets.push(media::get(&db, &id).unwrap());
    }
    let a = &assets[0];
    assert!(a.sha256.as_deref().map(|s| s.len() == 64).unwrap_or(false));
    assert_eq!(a.proxy_status, "READY");
    step(
        "3_import",
        json!({ "files": assets.iter().map(|m| &m.file_name).collect::<Vec<_>>(), "proxy": a.proxy_status, "sha256": a.sha256 }),
    );

    // 4. Metadata (ffprobe) + dive-computer telemetry (test CSV) aligned by clock.
    let csv = tmp.path().join("TEST_dive_computer.csv");
    std::fs::write(&csv, "timestamp,depth (m),temp (C)\n2027-07-14T01:09:30Z,8.0,27.4\n2027-07-14T01:10:00Z,12.5,27.1\n2027-07-14T01:10:30Z,14.0,26.9\n").unwrap();
    let t = telemetry::import_file(&db, &paths, &dive_a.id, &csv, false).unwrap();
    let profiles = telemetry::video_profiles(&db, &a.id, 1.0).unwrap();
    step(
        "4_metadata",
        json!({
            "resolution": format!("{}x{}", a.width.unwrap_or(0), a.height.unwrap_or(0)), "duration_s": a.duration_s,
            "recorded_at": a.recorded_at, "camera_gps": a.gps_latitude, "telemetry_fields_filled": t.applied_fields,
            "aligned_offset_s": profiles.first().map(|p| p.offset_s),
        }),
    );

    // 5. Play: playback source is the proxy file (what the webview loads).
    assert!(Path::new(a.proxy_path.as_ref().unwrap()).exists());
    step("5_play", json!({ "proxy_path_exists": true }));

    // 6–8. Real local detection, segmentation + tracking, encounter markers.
    let t0 = Instant::now();
    for m in &assets {
        let j = manager.enqueue(worker_jobs::ANALYZE, Some("MEDIA"), Some(&m.id), json!({
            "media_asset_id": m.id, "categories": ["fish", "hard coral", "soft coral", "sea fan"], "max_tracks": 4
        })).unwrap();
        let done = wait(&db, &j.id, 1500).await;
        assert_eq!(done.status, "SUCCEEDED", "{:?}", done.error);
    }
    let enc_a = arepo::encounters_for_media(&db, &assets[0].id).unwrap();
    let enc_b = arepo::encounters_for_media(&db, &assets[1].id).unwrap();
    assert!(!enc_a.is_empty() && !enc_b.is_empty());
    assert!(
        enc_a
            .iter()
            .chain(&enc_b)
            .all(|e| !e.mock && e.verification_state == "AI_UNVERIFIED")
    );
    let tracks = arepo::tracks_for_media(&db, &assets[0].id).unwrap();
    let frames: usize = tracks.iter().map(|t| t.frame_count as usize).sum();
    step(
        "6_8_analysis",
        json!({
            "seconds": t0.elapsed().as_secs(), "encounters": [enc_a.len(), enc_b.len()],
            "markers": enc_a.iter().map(|e| json!({ "t": e.start_s, "category": e.category })).collect::<Vec<_>>(),
            "track_keyframes_dive_a": frames,
        }),
    );

    // 9–11. Select an encounter: highlighted geometry at its timestamp, identification with uncertainty.
    let chosen = &enc_a[0];
    let track = tracks
        .iter()
        .find(|t| Some(&t.id) == chosen.primary_track_id.as_ref())
        .unwrap();
    let geom: Value =
        serde_json::from_slice(&std::fs::read(&track.geometry_path).unwrap()).unwrap();
    let first_frame = &geom["frames"][0];
    assert!(first_frame["bbox"].is_array());
    let ident = chosen.identification.clone().expect("identification");
    assert!(!ident.calibrated);
    step(
        "9_11_select_and_identify",
        json!({
            "encounter_t": chosen.start_s, "has_polygon": first_frame["polygon"].is_array(),
            "display_name": ident.display_name, "display_rank": ident.display_rank,
            "ranks": ident.ranks, "calibrated": ident.calibrated,
        }),
    );

    // 12. Sourced biological information (WoRMS/OBIS; unknown stays unknown).
    let bio = match taxonomy::resolve(&db, &ident.display_name, ident.aphia_id, true)
        .await
        .unwrap()
    {
        Some(tx) => {
            let p = taxonomy::profile(&db, &tx.id, true).await.unwrap();
            assert!(p.facts.iter().all(|f| f.source_url.is_some()));
            json!({ "taxon": tx.scientific_name, "aphia_id": tx.aphia_id, "facts": p.facts.len(),
                    "unknown_fields": p.fields.iter().filter(|f| !f.known).map(|f| f.field.clone()).collect::<Vec<_>>() })
        }
        None => {
            json!({ "taxon": null, "note": "no WoRMS record for this name; biology shown as unknown" })
        }
    };
    step("12_biology", bio);

    // 13. Confirm the sighting and add it to the Marine Life Passport.
    let confirmed = crate::analysis::review_identification(
        &db,
        &crate::analysis::ReviewRequest {
            encounter_id: chosen.id.clone(),
            action: crate::analysis::ReviewAction::Confirm,
            display_name: None,
            display_rank: None,
            ranks: None,
            common_name: None,
            aphia_id: None,
            rationale: Some("checked frame by frame (e2e run)".into()),
            reviewer_role: None,
        },
    )
    .unwrap();
    arepo::set_encounter_passport(&db, &confirmed.id, true).unwrap();
    let pp = passport::build(&db, true).unwrap();
    assert_eq!(pp.entries.len(), 1);
    step(
        "13_passport",
        json!({ "entry": pp.entries[0].name, "state": pp.entries[0].best_state }),
    );

    // 14. Assign a reef observation to a monitoring plot. Prefer a coral detection; otherwise
    //     use the first encounter and record that coral was not detected in this clip.
    // Animals are refused as reef observations; when the detector found no reef feature in
    // this clip, reclassify explicitly (a recorded user action) to exercise the reef pipeline.
    let animal = enc_a.iter().find(|e| e.kind != "REEF_FEATURE").cloned();
    let coral_detected = enc_a.iter().any(|e| e.kind == "REEF_FEATURE")
        && enc_b.iter().any(|e| e.kind == "REEF_FEATURE");
    let pick = |list: &[arepo::Encounter]| match list.iter().find(|e| e.kind == "REEF_FEATURE") {
        Some(e) => e.clone(),
        None => crate::analysis::reclassify_encounter(
            &db,
            &list[0].id,
            "REEF_FEATURE",
            Some("e2e: exercising the reef pipeline; no coral detected in this clip"),
        )
        .unwrap(),
    };
    let site = rrepo::create_site(
        &db,
        json!({"name": "Chesterfield demo site", "latitude": -19.9, "longitude": 158.6}),
    )
    .unwrap();
    let project = rrepo::create_project(&db, json!({"name": "Coral Sea demo monitoring"})).unwrap();
    let plot = rrepo::create_plot(
        &db,
        &project.id,
        serde_json::Map::from_iter([("site_id".to_string(), json!(site.id))]),
    )
    .unwrap();
    if let Some(a) = &animal {
        let refused = reef::observe_encounter(
            &db,
            &NewObservationRequest {
                encounter_id: a.id.clone(),
                project_id: project.id.clone(),
                plot_id: Some(plot.id.clone()),
                survey_id: None,
                depth_m: None,
                condition: None,
                coverage_note: None,
                notes: None,
                landmarks: None,
            },
        );
        assert!(
            refused.is_err(),
            "animal sightings must not become reef observations"
        );
    }
    let (reef_a, reef_b) = (pick(&enc_a), pick(&enc_b));
    let observe = |e: &arepo::Encounter| {
        reef::observe_encounter(
            &db,
            &NewObservationRequest {
                encounter_id: e.id.clone(),
                project_id: project.id.clone(),
                plot_id: Some(plot.id.clone()),
                survey_id: None,
                depth_m: None,
                condition: None,
                coverage_note: Some("Partial view; one side out of frame.".into()),
                notes: None,
                landmarks: Some(vec!["demo landmark".into()]),
            },
        )
        .unwrap()
    };
    let obs_a = observe(&reef_a);
    let obs_a = reef::decide(
        &db,
        &DecisionRequest {
            observation_id: obs_a.id,
            decision: MatchDecision::CreateNew,
            proposal_id: None,
            entity: None,
            note: Some("first survey".into()),
            reviewer_role: None,
        },
    )
    .unwrap();
    let entity_id = obs_a.entity_id.clone().unwrap();
    let entity = rrepo::get_entity(&db, &entity_id).unwrap();
    step(
        "14_observation",
        json!({ "plot": plot.code, "entity": entity.code, "depth_m": obs_a.depth_m,
        "coral_detected_in_clip": coral_detected, "reclassified_by_user": !coral_detected, "animal_refused": animal.is_some() }),
    );

    // 15. Candidate matches for the later survey (three methods, component scores).
    let obs_b = observe(&reef_b);
    let mj = manager
        .enqueue(
            reef_jobs::KIND,
            Some("OBSERVATION"),
            Some(&obs_b.id),
            json!({ "observation_id": obs_b.id }),
        )
        .unwrap();
    assert_eq!(wait(&db, &mj.id, 300).await.status, "SUCCEEDED");
    let proposals = rrepo::proposals_for_observation(&db, &obs_b.id).unwrap();
    assert!(!proposals.is_empty());
    let combined = proposals
        .iter()
        .find(|p| p.method == "COMBINED")
        .unwrap()
        .clone();
    step(
        "15_candidates",
        json!(
            proposals
                .iter()
                .map(
                    |p| json!({ "method": p.method, "entity": p.candidate_entity_id == entity_id,
        "score": p.overall_score, "components": p.components, "status": p.status })
                )
                .collect::<Vec<_>>()
        ),
    );

    // 16. Longitudinal comparison.
    reef::decide(
        &db,
        &DecisionRequest {
            observation_id: obs_b.id.clone(),
            decision: MatchDecision::Confirm,
            proposal_id: Some(combined.id.clone()),
            entity: None,
            note: None,
            reviewer_role: None,
        },
    )
    .unwrap();
    let history = reef::entity_history(&db, &entity_id).unwrap();
    assert_eq!(history.observations.len(), 2);
    step(
        "16_longitudinal",
        json!({ "entity": entity.code, "observations": history.observations.iter().map(|o| &o.observed_at).collect::<Vec<_>>() }),
    );

    // 17. Synchronize explicitly selected information.
    let api_url = std::env::var(sync::API_URL_ENV).unwrap_or_else(|_| sync::DEFAULT_API_URL.into());
    let login = auth::start_login(
        &format!("{api_url}/dev/oidc"),
        auth::DEFAULT_CLIENT_ID,
        Some("dev-diver"),
    )
    .await
    .unwrap();
    let url = login.authorize_url.clone();
    let finish = tokio::spawn(login.finish());
    let _ = reqwest::get(&url).await;
    let tokens = finish.await.unwrap().unwrap();
    let api = ApiClient::new(&api_url, &tokens.access_token).unwrap();
    sync::select_dive(&db, &dive_a.id, true).unwrap();
    let report_sync = sync::run(&db, &api).await.unwrap();
    assert_eq!(report_sync.rejected, 0, "{:?}", report_sync.errors);
    step(
        "17_sync",
        json!({ "applied": report_sync.applied, "conflicts": report_sync.conflicts, "pulled": report_sync.pulled,
        "dive_b_shared": false }),
    );

    // 18–19. What web and mobile read: the API returns the shared dive and its encounters.
    let remote_dive = api.get(&format!("/dives/{}", dive_a.id)).await.unwrap();
    let remote_enc = api
        .get(&format!("/encounters?dive_id={}", dive_a.id))
        .await
        .unwrap();
    let not_shared = api.get(&format!("/dives/{}", dive_b.id)).await;
    assert!(
        not_shared.is_err(),
        "unselected dive must not be on the server"
    );
    // Overlays on web/mobile follow the synced per-frame keyframes (masks stay local).
    let remote_tracks = api
        .get(&format!("/video-tracks?media_asset_id={}", a.id))
        .await
        .unwrap();
    let remote_tracks = remote_tracks["items"]
        .as_array()
        .or(remote_tracks.as_array())
        .cloned()
        .unwrap_or_default();
    let keyframe_counts: Vec<usize> = remote_tracks
        .iter()
        .map(|t| t["keyframes"].as_array().map_or(0, |k| k.len()))
        .collect();
    assert!(
        keyframe_counts.iter().any(|&n| n > 2),
        "synced tracks carry per-frame keyframes: {keyframe_counts:?}"
    );
    assert!(
        !serde_json::to_string(&remote_tracks)
            .unwrap()
            .contains("\"rle\"")
    );
    step(
        "18_19_web_mobile_data",
        json!({ "dive_site": remote_dive["site_name"],
        "encounters_on_server": remote_enc["items"].as_array().or(remote_enc.as_array()).map(|a| a.len()),
        "track_keyframes_on_server": keyframe_counts }),
    );
    std::fs::write(
        std::env::temp_dir().join("reefchronicle-e2e-dive-id.txt"),
        &dive_a.id,
    )
    .ok();

    // 20. Original video stayed local: no path, no original upload.
    let remote_media = api.get(&format!("/media-assets/{}", a.id)).await.unwrap();
    let text = remote_media.to_string();
    assert!(!text.contains(&*clip_a.to_string_lossy()));
    assert!(
        remote_media
            .get("original_key")
            .map(|k| k.is_null())
            .unwrap_or(true)
    );
    let uploads = api
        .get(&format!("/media-assets/{}/uploads", a.id))
        .await
        .unwrap();
    let originals = uploads
        .as_array()
        .or(uploads["items"].as_array())
        .map(|u| u.iter().filter(|x| x["derivative"] == "ORIGINAL").count())
        .unwrap_or(0);
    assert_eq!(originals, 0);
    assert!(clip_a.exists());
    let events = provenance::for_subject(&db, "MEDIA", &a.id).unwrap();
    step(
        "20_original_stays_local",
        json!({ "original_uploads": originals, "local_file_exists": true,
        "provenance_events": events.iter().map(|e| e.event_type.clone()).collect::<Vec<_>>() }),
    );

    report.insert("total_seconds".into(), json!(started.elapsed().as_secs()));
    report.insert("notes".into(), json!([
        "Dives A and B are two halves of one CC BY 4.0 clip (Dominique Pelletier / Ifremer, via Wikimedia Commons).",
        "The dive-computer CSV is a hand-written test file.",
        "Matching here exercises the pipeline; it is not evidence about long-term re-identification."
    ]));
    let out = std::env::temp_dir().join("reefchronicle-e2e-report.json");
    std::fs::write(
        &out,
        serde_json::to_vec_pretty(&Value::Object(report)).unwrap(),
    )
    .unwrap();
    eprintln!("report: {}", out.display());
    let _ = trepo::list_for_dive(&db, &dive_a.id);
    worker.shutdown().await;
}
