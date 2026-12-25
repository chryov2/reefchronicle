//! Keeps a re-run of the analysis from listing an animal twice. A re-run replaces the previous
//! run's untouched AI encounters, but keeps the ones a person reviewed, noted or added to the
//! passport, and manual tracks. Two kinds of new encounter are therefore not added:
//! - one that is the same animal or coral as a kept encounter;
//! - one whose outline was hidden because other encounters of the same run already outline it.
//!
//! When in doubt the new encounter is added: a duplicate is easier to put right than a sighting
//! that silently went missing. The run's `analysis.json` keeps every encounter either way.

use std::path::Path;

use serde_json::Value;

/// Box IoU from which two runs' outlines, at one moment, are on the same animal.
const SAME_BOX_IOU: f64 = 0.5;
/// Share of *both* outlines' visible frames that must agree. On four runs of the bannerfish clip
/// this paired 118 encounters correctly and none wrongly; one-sided shares mixed up neighbours.
const SAME_TRACK_SHARE: f64 = 0.5;
/// Reef features are tracked at 2 fps, animals at 5: the nearest frame is at most 0.25 s away.
const SAME_TRACK_GAP_S: f64 = 0.3;
/// Two runs that start from the same detection follow the same animal.
const SAME_SEED_IOU: f64 = 0.9;
const SAME_SEED_GAP_S: f64 = 0.05;
/// Same limit as the worker's `hide_duplicates`; frames of one run share their timestamps.
const DUPLICATE_IOU: f64 = 0.7;
const DUPLICATE_GAP_S: f64 = 0.12;

type Box4 = [f64; 4];

#[derive(Debug, Clone, Copy)]
struct Frame {
    t_s: f64,
    bbox: Box4,
    visible: bool,
}

/// What is needed to recognise an encounter: its category, seed detection and outline boxes.
#[derive(Debug, Clone)]
pub struct Trace {
    category: String,
    mock: bool,
    seed: Option<(f64, Box4)>,
    frames: Vec<Frame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchedBy {
    SeedDetection,
    OutlineOverlap,
}

impl MatchedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SeedDetection => "seed_detection",
            Self::OutlineOverlap => "outline_overlap",
        }
    }
}

fn parse_box(v: Option<&Value>) -> Option<Box4> {
    let a = v?.as_array()?;
    if a.len() != 4 {
        return None;
    }
    let mut out = [0.0; 4];
    for (o, x) in out.iter_mut().zip(a) {
        *o = x.as_f64()?;
    }
    Some(out)
}

fn iou(a: &Box4, b: &Box4) -> f64 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    let shared = w.max(0.0) * h.max(0.0);
    let all = a[2] * a[3] + b[2] * b[3] - shared;
    if all > 0.0 { shared / all } else { 0.0 }
}

impl Trace {
    /// `seed` is the encounter's `{t_s, box}`; `track_path` its track file. Either may be
    /// missing or unreadable, which only leaves less to match on.
    pub fn load(
        category: &str,
        mock: bool,
        seed: Option<&Value>,
        track_path: Option<&Path>,
    ) -> Self {
        let track: Option<Value> = track_path
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok());
        let frames = track
            .as_ref()
            .and_then(|t| t.get("frames"))
            .and_then(Value::as_array)
            .map(|fs| {
                fs.iter()
                    .filter_map(|f| {
                        Some(Frame {
                            t_s: f.get("t_s")?.as_f64()?,
                            bbox: parse_box(f.get("bbox"))?,
                            visible: f.get("visible").and_then(Value::as_bool).unwrap_or(true),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        Self {
            category: category.into(),
            mock,
            seed: seed.and_then(|s| Some((s.get("t_s")?.as_f64()?, parse_box(s.get("box"))?))),
            frames,
        }
    }

    fn visible(&self) -> impl Iterator<Item = &Frame> {
        self.frames.iter().filter(|f| f.visible)
    }

    /// Demonstration results never stand in for real ones, or the other way round.
    fn comparable(&self, other: &Self) -> bool {
        self.category == other.category && self.mock == other.mock
    }

    fn same_seed(&self, other: &Self) -> bool {
        matches!((&self.seed, &other.seed), (Some((ta, a)), Some((tb, b)))
            if (ta - tb).abs() <= SAME_SEED_GAP_S && iou(a, b) >= SAME_SEED_IOU)
    }

    /// Share of this outline's visible frames where `other` outlines the same place.
    fn share_on(&self, other: &Self) -> f64 {
        let (mut total, mut on) = (0usize, 0usize);
        for f in self.visible() {
            total += 1;
            let nearest = other
                .visible()
                .min_by(|a, b| (a.t_s - f.t_s).abs().total_cmp(&(b.t_s - f.t_s).abs()));
            on += usize::from(nearest.is_some_and(|o| {
                (o.t_s - f.t_s).abs() <= SAME_TRACK_GAP_S && iou(&o.bbox, &f.bbox) >= SAME_BOX_IOU
            }));
        }
        if total == 0 {
            0.0
        } else {
            on as f64 / total as f64
        }
    }
}

/// The new encounter that is the same animal as `kept`, if any: the one started from the same
/// detection, otherwise the one whose outline agrees for most of both tracks.
pub fn find_same(kept: &Trace, new: &[Trace]) -> Option<(usize, MatchedBy)> {
    let candidates = || new.iter().enumerate().filter(|(_, n)| n.comparable(kept));
    if let Some((i, _)) = candidates().find(|(_, n)| n.same_seed(kept)) {
        return Some((i, MatchedBy::SeedDetection));
    }
    candidates()
        .map(|(i, n)| (i, n.share_on(kept).min(kept.share_on(n))))
        .filter(|(_, share)| *share >= SAME_TRACK_SHARE)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| (i, MatchedBy::OutlineOverlap))
}

/// Whether encounter `i` has nothing to show (at most one visible frame) because the other
/// encounters of its run outline the same animals. An encounter whose animal the tracker simply
/// lost is not redundant: the detector did see something there.
pub fn is_redundant(i: usize, run: &[Trace]) -> bool {
    let e = &run[i];
    if e.frames.is_empty() || e.visible().count() > 1 {
        return false;
    }
    let outlined_elsewhere = e
        .frames
        .iter()
        .filter(|f| !f.visible)
        .filter(|f| {
            run.iter()
                .enumerate()
                .filter(|(j, o)| *j != i && o.comparable(e))
                .flat_map(|(_, o)| o.visible())
                .any(|o| {
                    (o.t_s - f.t_s).abs() <= DUPLICATE_GAP_S
                        && iou(&o.bbox, &f.bbox) >= DUPLICATE_IOU
                })
        })
        .count();
    outlined_elsewhere * 2 >= e.frames.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An animal moving right at `speed`, visible in `visible` out of 20 frames at 5 fps.
    fn trace(
        category: &str,
        seed_x: Option<f64>,
        x: f64,
        visible: std::ops::Range<usize>,
    ) -> Trace {
        Trace {
            category: category.into(),
            mock: false,
            seed: seed_x.map(|sx| (2.0, [sx, 0.4, 0.1, 0.1])),
            frames: (0..20)
                .map(|k| Frame {
                    t_s: k as f64 * 0.2,
                    bbox: [x + k as f64 * 0.01, 0.4, 0.1, 0.1],
                    visible: visible.contains(&k),
                })
                .collect(),
        }
    }

    #[test]
    fn same_detection_wins_over_a_neighbour_with_more_overlap() {
        let kept = trace("fish", Some(0.3), 0.1, 0..20);
        let neighbour = trace("fish", Some(0.6), 0.1, 0..20);
        let same = trace("fish", Some(0.3), 0.5, 0..20);
        assert_eq!(
            find_same(&kept, &[neighbour, same]),
            Some((1, MatchedBy::SeedDetection))
        );
    }

    #[test]
    fn outlines_match_only_when_they_agree_for_most_of_both_tracks() {
        // A manual track has no seed detection.
        let kept = trace("fish", None, 0.1, 0..20);
        let close = trace("fish", Some(0.3), 0.12, 0..18);
        let brief = trace("fish", Some(0.3), 0.1, 0..5);
        let elsewhere = trace("fish", Some(0.3), 0.6, 0..20);
        assert_eq!(
            find_same(&kept, &[brief.clone(), elsewhere, close]),
            Some((2, MatchedBy::OutlineOverlap))
        );
        assert_eq!(find_same(&kept, &[brief]), None);
    }

    #[test]
    fn other_categories_and_demo_data_never_match() {
        let kept = trace("fish", Some(0.3), 0.1, 0..20);
        let coral = trace("hard coral", Some(0.3), 0.1, 0..20);
        let mut demo = kept.clone();
        demo.mock = true;
        assert_eq!(find_same(&kept, &[coral, demo]), None);
    }

    #[test]
    fn only_hidden_duplicates_are_redundant() {
        let shown = trace("fish", None, 0.1, 0..20);
        let hidden_copy = trace("fish", None, 0.1, 0..0);
        let one_frame_copy = trace("fish", None, 0.1, 3..4);
        let part_copy = trace("fish", None, 0.1, 0..6);
        let lost_animal = trace("fish", None, 0.6, 0..0);
        let no_track = Trace::load("fish", false, None, None);
        let run = [
            shown,
            hidden_copy,
            one_frame_copy,
            part_copy,
            lost_animal,
            no_track,
        ];
        let redundant: Vec<bool> = (0..run.len()).map(|i| is_redundant(i, &run)).collect();
        assert_eq!(redundant, [false, true, true, false, false, false]);
    }
}
