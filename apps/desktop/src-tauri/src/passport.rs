//! Marine Life Passport: the diver's personal species collection, derived from encounters.
//! Groups by the current identification's display name, splitting reviewed sightings from
//! AI-unverified ones so the two are never conflated.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::db::Db;
use crate::db::analysis::{self as repo, Encounter};
use crate::db::{dives, media};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PassportEntry {
    /// Display name of the current identification (e.g. "Chelonia mydas", "Acropora sp.").
    pub name: String,
    pub display_rank: Option<String>,
    pub common_name: Option<String>,
    pub aphia_id: Option<i64>,
    pub category: String,
    pub kind: String,
    pub first_seen_at: Option<String>,
    pub last_seen_at: Option<String>,
    pub encounter_count: i64,
    pub dive_count: i64,
    pub locations: Vec<String>,
    pub thumbnail_path: Option<String>,
    pub representative_encounter_id: String,
    pub representative_media_id: String,
    /// Best verification reached by any encounter of this entry.
    pub best_state: String,
    /// True when every encounter is still AI_UNVERIFIED.
    pub unverified_only: bool,
    pub in_passport: bool,
    pub encounter_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Passport {
    pub entries: Vec<PassportEntry>,
    pub species_count: i64,
    pub genus_or_higher_count: i64,
    pub unverified_count: i64,
    pub dive_count: i64,
    pub encounter_count: i64,
}

fn state_rank(s: &str) -> u8 {
    match s {
        "EXPERT_VERIFIED" => 4,
        "COMMUNITY_REVIEWED" => 3,
        "USER_CONFIRMED" => 2,
        "AI_UNVERIFIED" => 1,
        _ => 0,
    }
}

/// Builds the passport from all non-rejected encounters. `only_added` restricts to encounters
/// the diver explicitly added; otherwise every sighting counts (unverified ones flagged).
pub fn build(db: &Db, only_added: bool) -> AppResult<Passport> {
    let encounters: Vec<Encounter> = repo::all_encounters(db)?
        .into_iter()
        .filter(|e| e.verification_state != "REJECTED")
        .filter(|e| !only_added || e.passport_added_at.is_some())
        .collect();
    let dive_list = dives::list(db)?;
    let dive_by_id: BTreeMap<String, _> =
        dive_list.into_iter().map(|d| (d.id.clone(), d)).collect();
    let media_list = media::list(db, None)?;
    let media_by_id: BTreeMap<String, _> =
        media_list.into_iter().map(|m| (m.id.clone(), m)).collect();

    let mut groups: BTreeMap<String, Vec<&Encounter>> = BTreeMap::new();
    for e in &encounters {
        let key = e
            .identification
            .as_ref()
            .map(|i| i.display_name.clone())
            .unwrap_or_else(|| format!("Unidentified {}", e.category));
        groups.entry(key).or_default().push(e);
    }

    let mut entries = Vec::new();
    for (name, group) in groups {
        let mut sorted = group.clone();
        sorted.sort_by(|a, b| {
            let ta = seen_at(a, &media_by_id, &dive_by_id);
            let tb = seen_at(b, &media_by_id, &dive_by_id);
            ta.cmp(&tb)
        });
        let times: Vec<String> = sorted
            .iter()
            .filter_map(|e| seen_at(e, &media_by_id, &dive_by_id))
            .collect();
        let dive_ids: std::collections::BTreeSet<String> =
            sorted.iter().filter_map(|e| e.dive_id.clone()).collect();
        let mut locations: Vec<String> = dive_ids
            .iter()
            .filter_map(|d| dive_by_id.get(d).and_then(|d| d.site_name.clone()))
            .collect();
        locations.sort();
        locations.dedup();
        let best = sorted
            .iter()
            .max_by_key(|e| {
                (
                    state_rank(&e.verification_state),
                    e.thumbnail_path.is_some(),
                )
            })
            .copied()
            .unwrap_or(sorted[0]);
        let ident = best.identification.as_ref();
        entries.push(PassportEntry {
            name,
            display_rank: ident.and_then(|i| i.display_rank.clone()),
            common_name: ident.and_then(|i| i.common_name.clone()),
            aphia_id: ident.and_then(|i| i.aphia_id),
            category: best.category.clone(),
            kind: best.kind.clone(),
            first_seen_at: times.first().cloned(),
            last_seen_at: times.last().cloned(),
            encounter_count: sorted.len() as i64,
            dive_count: dive_ids.len() as i64,
            locations,
            thumbnail_path: best.thumbnail_path.clone(),
            representative_encounter_id: best.id.clone(),
            representative_media_id: best.media_asset_id.clone(),
            best_state: best.verification_state.clone(),
            unverified_only: sorted
                .iter()
                .all(|e| e.verification_state == "AI_UNVERIFIED"),
            in_passport: sorted.iter().any(|e| e.passport_added_at.is_some()),
            encounter_ids: sorted.iter().map(|e| e.id.clone()).collect(),
        });
    }
    entries.sort_by(|a, b| {
        (a.unverified_only, b.last_seen_at.clone())
            .cmp(&(b.unverified_only, a.last_seen_at.clone()))
    });

    let species_count = entries
        .iter()
        .filter(|e| !e.unverified_only && e.display_rank.as_deref() == Some("species"))
        .count() as i64;
    let genus_or_higher_count = entries
        .iter()
        .filter(|e| !e.unverified_only && e.display_rank.as_deref() != Some("species"))
        .count() as i64;
    let unverified_count = entries.iter().filter(|e| e.unverified_only).count() as i64;
    let dive_count = encounters
        .iter()
        .filter_map(|e| e.dive_id.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .len() as i64;
    Ok(Passport {
        encounter_count: encounters.len() as i64,
        entries,
        species_count,
        genus_or_higher_count,
        unverified_count,
        dive_count,
    })
}

/// When the sighting happened: media recording time + offset, else dive start, else import.
fn seen_at(
    e: &Encounter,
    media: &BTreeMap<String, crate::db::models::MediaAsset>,
    dives: &BTreeMap<String, crate::db::models::Dive>,
) -> Option<String> {
    if let Some(m) = media.get(&e.media_asset_id) {
        if let Some(rec) = &m.recorded_at
            && let Ok(t) = chrono::DateTime::parse_from_rfc3339(rec)
        {
            let at = t + chrono::Duration::milliseconds((e.start_s * 1000.0) as i64);
            return Some(
                at.with_timezone(&chrono::Utc)
                    .to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            );
        }
        if let Some(d) = e.dive_id.as_ref().and_then(|d| dives.get(d))
            && let Some(s) = &d.started_at
        {
            return Some(s.clone());
        }
        return Some(m.imported_at.clone());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::analysis::{NewEncounter, NewIdentification};
    use crate::db::media::NewMediaAsset;
    use crate::db::models::DivePatch;
    use serde_json::json;

    #[test]
    fn groups_by_identification_and_separates_unverified() {
        let db = Db::open_in_memory().unwrap();
        let dive = dives::create(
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
            "m1",
            &NewMediaAsset {
                dive_id: Some(dive.id.clone()),
                kind: "VIDEO".into(),
                file_name: "a.mp4".into(),
                file_size_bytes: 1,
                recorded_at: Some("2027-07-14T03:21:09.000Z".into()),
                source: "LOCAL_FILE".into(),
                original_path: "/a.mp4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        for (id, t, state) in [
            ("e1", 10.0, "USER_CONFIRMED"),
            ("e2", 50.0, "AI_UNVERIFIED"),
        ] {
            repo::insert_encounter(
                &db,
                &NewEncounter {
                    id: Some(id.into()),
                    dive_id: Some(dive.id.clone()),
                    media_asset_id: "m1".into(),
                    kind: "ANIMAL_SIGHTING".into(),
                    category: "turtle".into(),
                    start_s: t,
                    end_s: t + 5.0,
                    ..Default::default()
                },
            )
            .unwrap();
            repo::add_identification(
                &db,
                &NewIdentification {
                    subject_type: "ENCOUNTER".into(),
                    subject_id: id.into(),
                    ranks: json!({}),
                    display_name: "Chelonia mydas".into(),
                    display_rank: Some("species".into()),
                    source: "USER".into(),
                    verification_state: state.into(),
                    alternatives: json!([]),
                    ..Default::default()
                },
            )
            .unwrap();
            repo::set_encounter_state(&db, id, state).unwrap();
        }
        repo::insert_encounter(
            &db,
            &NewEncounter {
                id: Some("e3".into()),
                dive_id: Some(dive.id.clone()),
                media_asset_id: "m1".into(),
                kind: "REEF_FEATURE".into(),
                category: "hard coral".into(),
                start_s: 70.0,
                end_s: 80.0,
                ..Default::default()
            },
        )
        .unwrap();

        let p = build(&db, false).unwrap();
        assert_eq!(p.entries.len(), 2);
        let turtle = p
            .entries
            .iter()
            .find(|e| e.name == "Chelonia mydas")
            .unwrap();
        assert_eq!(turtle.encounter_count, 2);
        assert_eq!(turtle.dive_count, 1);
        assert_eq!(turtle.locations, vec!["Crystal Bay"]);
        assert_eq!(turtle.best_state, "USER_CONFIRMED");
        assert!(!turtle.unverified_only);
        assert_eq!(
            turtle.first_seen_at.as_deref(),
            Some("2027-07-14T03:21:19Z")
        );
        assert_eq!(turtle.last_seen_at.as_deref(), Some("2027-07-14T03:21:59Z"));
        let coral = p
            .entries
            .iter()
            .find(|e| e.name.starts_with("Unidentified"))
            .unwrap();
        assert!(coral.unverified_only);
        assert_eq!(p.species_count, 1);
        assert_eq!(p.unverified_count, 1);
        assert_eq!(p.dive_count, 1);

        assert!(build(&db, true).unwrap().entries.is_empty());
        repo::set_encounter_passport(&db, "e1", true).unwrap();
        assert_eq!(build(&db, true).unwrap().entries.len(), 1);
    }
}
