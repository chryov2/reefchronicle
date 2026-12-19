//! Aligning telemetry with video time, and summarising a stream into dive-log fields with
//! per-field provenance.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::types::{TelemetrySample, TelemetrySource, TelemetryStream};

/// Estimates the offset such that `telemetry_t = video_t + offset_s`, from the two absolute
/// clocks. Returns `None` when either clock is unknown. Camera and dive-computer clocks drift
/// and are often set to different time zones, so this is a starting point that the diver can
/// adjust manually (`media_telemetry_alignments.method = MANUAL`).
pub fn estimate_offset(
    video_recorded_at: Option<DateTime<Utc>>,
    stream: &TelemetryStream,
) -> Option<f64> {
    let video = video_recorded_at?;
    let telemetry = stream.started_at?;
    Some((video - telemetry).num_milliseconds() as f64 / 1000.0)
}

/// A telemetry stream bound to a video timeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignedTelemetry {
    pub stream: TelemetryStream,
    /// `telemetry_t = video_t + offset_s`
    pub offset_s: f64,
}

impl AlignedTelemetry {
    pub fn new(stream: TelemetryStream, offset_s: f64) -> Self {
        Self { stream, offset_s }
    }

    pub fn at_video_time(&self, video_t_s: f64) -> Option<TelemetrySample> {
        self.stream
            .sample_at(video_t_s + self.offset_s)
            .map(|mut s| {
                s.t_s = video_t_s;
                s
            })
    }

    /// Video time range that has telemetry coverage.
    pub fn covered_video_range(&self) -> Option<(f64, f64)> {
        let first = self.stream.samples.first()?.t_s - self.offset_s;
        let last = self.stream.samples.last()?.t_s - self.offset_s;
        Some((first, last))
    }

    /// Samples re-timed to the video clock (useful for drawing depth/temperature profiles under
    /// a video timeline).
    pub fn video_timeline(&self) -> Vec<TelemetrySample> {
        self.stream
            .samples
            .iter()
            .map(|s| TelemetrySample {
                t_s: s.t_s - self.offset_s,
                ..*s
            })
            .collect()
    }
}

/// How a summary value was obtained, for `dive_field_provenance`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Derivation {
    /// The dive computer wrote the value itself (e.g. FIT `dive_summary`).
    DeviceReported,
    /// Computed from the sample series.
    ComputedFromSamples,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FieldSource {
    pub source: TelemetrySource,
    pub derivation: Derivation,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Sourced<T> {
    pub value: T,
    pub source: FieldSource,
}

/// Dive-log fields derivable from telemetry, each with provenance. Absent fields stay `None`:
/// nothing is guessed.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DiveSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<Sourced<DateTime<Utc>>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth_m: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_depth_m: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_temp_c: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_temp_c: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_latitude: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_longitude: Option<Sourced<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dive_number: Option<Sourced<u32>>,
}

impl DiveSummary {
    /// Device-reported values win over computed ones when both exist; computed values fill the
    /// gaps.
    pub fn from_stream(stream: &TelemetryStream) -> Self {
        let reported = FieldSource {
            source: stream.source,
            derivation: Derivation::DeviceReported,
        };
        let computed = FieldSource {
            source: stream.source,
            derivation: Derivation::ComputedFromSamples,
        };
        let device = stream.device_summary.clone().unwrap_or_default();
        let pick = |dev: Option<f64>, calc: Option<f64>| -> Option<Sourced<f64>> {
            dev.map(|value| Sourced {
                value,
                source: reported,
            })
            .or(calc.map(|value| Sourced {
                value,
                source: computed,
            }))
        };
        let temps = stream.temperature_range();
        let position = stream.surface_position();
        DiveSummary {
            started_at: stream.started_at.map(|value| Sourced {
                value,
                source: reported,
            }),
            duration_s: pick(device.duration_s, stream.duration_s().filter(|d| *d > 0.0)),
            max_depth_m: pick(device.max_depth_m, stream.max_depth_m()),
            avg_depth_m: pick(device.avg_depth_m, stream.avg_depth_m()),
            min_temp_c: pick(device.min_temp_c, temps.map(|t| t.0)),
            max_temp_c: temps.map(|t| Sourced {
                value: t.1,
                source: computed,
            }),
            surface_latitude: position.map(|p| Sourced {
                value: p.0,
                source: computed,
            }),
            surface_longitude: position.map(|p| Sourced {
                value: p.1,
                source: computed,
            }),
            dive_number: device.dive_number.map(|value| Sourced {
                value,
                source: reported,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DeviceSummary;
    use chrono::TimeZone;

    fn stream() -> TelemetryStream {
        let mut s = TelemetryStream::new(TelemetrySource::DiveComputerFit);
        s.started_at = Some(Utc.with_ymd_and_hms(2027, 7, 14, 9, 30, 0).unwrap());
        for i in 0..=60 {
            let t = i as f64;
            s.samples.push(TelemetrySample {
                t_s: t,
                depth_m: Some(if t <= 30.0 { t } else { 60.0 - t }),
                temp_c: Some(29.0 - t / 60.0),
                ..Default::default()
            });
        }
        s.samples[0].lat = Some(-8.0);
        s.samples[0].lon = Some(115.0);
        s.normalize();
        s
    }

    #[test]
    fn offset_from_clocks() {
        let s = stream();
        // Camera started 20 s after the dive computer.
        let video = Utc.with_ymd_and_hms(2027, 7, 14, 9, 30, 20).unwrap();
        assert_eq!(estimate_offset(Some(video), &s), Some(20.0));
        assert_eq!(estimate_offset(None, &s), None);
        let mut no_clock = s.clone();
        no_clock.started_at = None;
        assert_eq!(estimate_offset(Some(video), &no_clock), None);
    }

    #[test]
    fn aligned_lookup_uses_offset() {
        let aligned = AlignedTelemetry::new(stream(), 20.0);
        let s = aligned.at_video_time(5.0).unwrap();
        assert_eq!(s.t_s, 5.0);
        assert_eq!(s.depth_m, Some(25.0));
        assert_eq!(aligned.covered_video_range(), Some((-20.0, 40.0)));
        let tl = aligned.video_timeline();
        assert_eq!(tl[0].t_s, -20.0);
        assert_eq!(tl.len(), 61);
        assert!(aligned.at_video_time(200.0).is_none());
    }

    #[test]
    fn summary_prefers_device_values_and_records_provenance() {
        let mut s = stream();
        s.device_summary = Some(DeviceSummary {
            max_depth_m: Some(30.4),
            dive_number: Some(7),
            ..Default::default()
        });
        let summary = DiveSummary::from_stream(&s);
        let max = summary.max_depth_m.unwrap();
        assert_eq!(max.value, 30.4);
        assert_eq!(max.source.derivation, Derivation::DeviceReported);
        assert_eq!(max.source.source, TelemetrySource::DiveComputerFit);
        let dur = summary.duration_s.unwrap();
        assert_eq!(dur.value, 60.0);
        assert_eq!(dur.source.derivation, Derivation::ComputedFromSamples);
        assert!((summary.avg_depth_m.unwrap().value - 15.0).abs() < 1e-9);
        assert_eq!(summary.min_temp_c.unwrap().value, 28.0);
        assert_eq!(summary.max_temp_c.unwrap().value, 29.0);
        assert_eq!(summary.surface_latitude.unwrap().value, -8.0);
        assert_eq!(summary.dive_number.unwrap().value, 7);
        assert!(summary.started_at.is_some());
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(
            json["max_depth_m"]["source"]["derivation"],
            "DEVICE_REPORTED"
        );
    }

    #[test]
    fn empty_stream_yields_empty_summary() {
        let s = TelemetryStream::new(TelemetrySource::Csv);
        assert_eq!(DiveSummary::from_stream(&s), DiveSummary::default());
    }
}
