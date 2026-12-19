//! Dive telemetry for ReefChronicle: parsers for dive-computer exports (Garmin FIT, UDDF,
//! CSV) and GoPro GPMF camera metadata, plus helpers to align telemetry with a video timeline
//! and to summarise a stream into dive-log fields with provenance.
//!
//! Design rules (see `docs/architecture/telemetry.md`):
//!
//! - Nothing is assumed. Depth, temperature and GPS are all optional per sample, and a source
//!   that lacks them simply leaves them `None`.
//! - Units are normalised to metres, °C, decimal degrees, bar and seconds. Every unit guess is
//!   reported in `TelemetryStream::warnings`.
//! - Malformed input returns `TelemetryError`; the parsers never panic.
//! - Time inside a stream is relative (`t_s`); the absolute clock lives in `started_at`. Video
//!   alignment is an explicit, adjustable offset.

pub mod align;
pub mod csv_import;
pub mod detect;
pub mod fit;
pub mod gpmf;
pub mod types;
pub mod uddf;

pub use align::{AlignedTelemetry, Derivation, DiveSummary, FieldSource, Sourced, estimate_offset};
pub use csv_import::parse_csv;
pub use detect::{TelemetryFormat, detect_format, parse_any};
pub use fit::parse_fit;
pub use gpmf::{extract_gpmf_from_mp4, parse_gpmf};
pub use types::{DeviceSummary, TelemetryError, TelemetrySample, TelemetrySource, TelemetryStream};
pub use uddf::parse_uddf;

#[cfg(test)]
mod integration_tests {
    use super::*;

    /// A full round trip: CSV → stream → align to a video that started 15 s later → summary.
    #[test]
    fn csv_to_aligned_summary() {
        let csv = "timestamp,depth (m),temp (C)\n2027-07-14T09:30:00Z,0,29\n2027-07-14T09:30:30Z,12,28\n2027-07-14T09:31:00Z,0,29\n";
        let stream = parse_any(csv.as_bytes(), "dive.csv").unwrap();
        let video_start = chrono::DateTime::parse_from_rfc3339("2027-07-14T09:30:15Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let offset = estimate_offset(Some(video_start), &stream).unwrap();
        assert_eq!(offset, 15.0);
        let aligned = AlignedTelemetry::new(stream.clone(), offset);
        // Video t=15 s → telemetry t=30 s → 12 m
        assert_eq!(aligned.at_video_time(15.0).unwrap().depth_m, Some(12.0));
        let summary = DiveSummary::from_stream(&stream);
        assert_eq!(summary.max_depth_m.unwrap().value, 12.0);
        assert_eq!(summary.duration_s.unwrap().value, 60.0);
        assert_eq!(summary.min_temp_c.unwrap().value, 28.0);
        assert!(summary.surface_latitude.is_none(), "no GPS → no position");
    }

    #[test]
    fn stream_json_round_trip() {
        let csv = "time (s),depth (m)\n0,0\n1,1\n";
        let stream = parse_csv(csv).unwrap();
        let json = serde_json::to_string(&stream).unwrap();
        assert!(json.contains("\"source\":\"CSV\""));
        let back: TelemetryStream = serde_json::from_str(&json).unwrap();
        assert_eq!(back, stream);
    }
}
