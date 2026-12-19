//! Core telemetry types shared by every parser.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Where a telemetry stream came from. Serialized in SCREAMING_SNAKE_CASE to match the
/// `telemetry_streams.source` values of the domain model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TelemetrySource {
    DiveComputerFit,
    DiveComputerUddf,
    Csv,
    Gpmf,
    Manual,
}

impl TelemetrySource {
    pub fn as_str(self) -> &'static str {
        match self {
            TelemetrySource::DiveComputerFit => "DIVE_COMPUTER_FIT",
            TelemetrySource::DiveComputerUddf => "DIVE_COMPUTER_UDDF",
            TelemetrySource::Csv => "CSV",
            TelemetrySource::Gpmf => "GPMF",
            TelemetrySource::Manual => "MANUAL",
        }
    }
}

/// One telemetry sample. `t_s` is seconds since the start of the stream (not the video).
/// Every measurement is optional: no device records all of them.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub t_s: f64,
    /// Depth below the surface in metres (positive down).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth_m: Option<f64>,
    /// Water temperature in degrees Celsius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_c: Option<f64>,
    /// WGS84 latitude in degrees (surface GPS fix).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    /// WGS84 longitude in degrees (surface GPS fix).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
    /// Ambient (absolute) pressure in bar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pressure_bar: Option<f64>,
    /// Heart rate in beats per minute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heart_rate: Option<u8>,
    /// Camera housing/sensor temperature (GoPro `TMPC`). This is **not** water temperature,
    /// which is why it is kept separate from `temp_c`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_temp_c: Option<f64>,
}

impl TelemetrySample {
    pub fn at(t_s: f64) -> Self {
        Self {
            t_s,
            ..Default::default()
        }
    }

    fn has_measurement(&self) -> bool {
        self.depth_m.is_some()
            || self.temp_c.is_some()
            || self.lat.is_some()
            || self.lon.is_some()
            || self.pressure_bar.is_some()
            || self.heart_rate.is_some()
            || self.camera_temp_c.is_some()
    }
}

/// Values a dive computer reports itself (as opposed to values computed from samples).
/// Kept separate so provenance can say "device reported" vs "computed".
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeviceSummary {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avg_depth_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_temp_c: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dive_number: Option<u32>,
}

impl DeviceSummary {
    pub fn is_empty(&self) -> bool {
        self == &DeviceSummary::default()
    }
}

/// A parsed telemetry stream: ordered samples plus what is known about their origin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetryStream {
    pub source: TelemetrySource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_make: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_model: Option<String>,
    /// Absolute wall-clock time of `t_s == 0`, when the file records it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    pub samples: Vec<TelemetrySample>,
    /// Non-fatal observations made while parsing (unit guesses, dropped rows, ...).
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Summary values reported by the device itself, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_summary: Option<DeviceSummary>,
}

impl TelemetryStream {
    pub fn new(source: TelemetrySource) -> Self {
        Self {
            source,
            device_make: None,
            device_model: None,
            started_at: None,
            samples: Vec::new(),
            warnings: Vec::new(),
            device_summary: None,
        }
    }

    /// Sorts samples by time, drops samples without any measurement and non-finite times.
    /// Parsers call this before returning.
    pub fn normalize(&mut self) {
        let before = self.samples.len();
        self.samples
            .retain(|s| s.t_s.is_finite() && s.has_measurement());
        let dropped = before - self.samples.len();
        if dropped > 0 {
            self.warnings
                .push(format!("dropped {dropped} samples without measurements"));
        }
        self.samples.sort_by(|a, b| {
            a.t_s
                .partial_cmp(&b.t_s)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    pub fn duration_s(&self) -> Option<f64> {
        let first = self.samples.first()?.t_s;
        let last = self.samples.last()?.t_s;
        Some(last - first)
    }

    pub fn max_depth_m(&self) -> Option<f64> {
        self.samples
            .iter()
            .filter_map(|s| s.depth_m)
            .fold(None, |acc, d| Some(acc.map_or(d, |m: f64| m.max(d))))
    }

    /// Time-weighted mean depth (trapezoidal integration over samples that have depth).
    pub fn avg_depth_m(&self) -> Option<f64> {
        let pts: Vec<(f64, f64)> = self
            .samples
            .iter()
            .filter_map(|s| s.depth_m.map(|d| (s.t_s, d)))
            .collect();
        match pts.len() {
            0 => None,
            1 => Some(pts[0].1),
            _ => {
                let mut area = 0.0;
                let mut span = 0.0;
                for w in pts.windows(2) {
                    let dt = w[1].0 - w[0].0;
                    if dt > 0.0 {
                        area += dt * (w[0].1 + w[1].1) / 2.0;
                        span += dt;
                    }
                }
                if span > 0.0 {
                    Some(area / span)
                } else {
                    Some(pts.iter().map(|p| p.1).sum::<f64>() / pts.len() as f64)
                }
            }
        }
    }

    /// `(min, max)` water temperature.
    pub fn temperature_range(&self) -> Option<(f64, f64)> {
        self.samples
            .iter()
            .filter_map(|s| s.temp_c)
            .fold(None, |acc, t| match acc {
                None => Some((t, t)),
                Some((lo, hi)) => Some((lo.min(t), hi.max(t))),
            })
    }

    /// Linear interpolation between the two surrounding samples. Outside the recorded span the
    /// nearest sample is returned only if it is within `EDGE_TOLERANCE_S`; otherwise `None`.
    pub fn sample_at(&self, t_s: f64) -> Option<TelemetrySample> {
        const EDGE_TOLERANCE_S: f64 = 5.0;
        if self.samples.is_empty() || !t_s.is_finite() {
            return None;
        }
        let first = &self.samples[0];
        let last = &self.samples[self.samples.len() - 1];
        if t_s <= first.t_s {
            return (first.t_s - t_s <= EDGE_TOLERANCE_S)
                .then_some(TelemetrySample { t_s, ..*first });
        }
        if t_s >= last.t_s {
            return (t_s - last.t_s <= EDGE_TOLERANCE_S)
                .then_some(TelemetrySample { t_s, ..*last });
        }
        // First sample with time > t_s.
        let idx = self.samples.partition_point(|s| s.t_s <= t_s);
        let a = &self.samples[idx - 1];
        let b = &self.samples[idx];
        let span = b.t_s - a.t_s;
        let f = if span > 0.0 {
            (t_s - a.t_s) / span
        } else {
            0.0
        };
        Some(TelemetrySample {
            t_s,
            depth_m: lerp_opt(a.depth_m, b.depth_m, f),
            temp_c: lerp_opt(a.temp_c, b.temp_c, f),
            lat: lerp_opt(a.lat, b.lat, f),
            lon: lerp_opt(a.lon, b.lon, f),
            pressure_bar: lerp_opt(a.pressure_bar, b.pressure_bar, f),
            heart_rate: nearest_opt(a.heart_rate, b.heart_rate, f),
            camera_temp_c: lerp_opt(a.camera_temp_c, b.camera_temp_c, f),
        })
    }

    /// Keeps at most `max_hz` samples per second (always keeps the first and last sample).
    pub fn downsample(&self, max_hz: f64) -> TelemetryStream {
        let mut out = self.clone();
        if max_hz <= 0.0 || self.samples.len() < 3 {
            return out;
        }
        let min_dt = 1.0 / max_hz - 1e-9;
        let mut kept = Vec::with_capacity(self.samples.len());
        let mut last_t = f64::NEG_INFINITY;
        let last_index = self.samples.len() - 1;
        for (i, s) in self.samples.iter().enumerate() {
            if i == 0 || i == last_index || s.t_s - last_t >= min_dt {
                kept.push(*s);
                last_t = s.t_s;
            }
        }
        out.samples = kept;
        out
    }

    /// `(t_s, lat, lon)` for every sample with a complete fix.
    pub fn gps_track(&self) -> Vec<(f64, f64, f64)> {
        self.samples
            .iter()
            .filter_map(|s| Some((s.t_s, s.lat?, s.lon?)))
            .collect()
    }

    /// Representative surface position: the component-wise median of fixes taken at the
    /// surface (depth unknown or ≤ 1.5 m), falling back to all fixes. Surface GPS is only an
    /// approximation of where the dive happened, never an underwater position.
    pub fn surface_position(&self) -> Option<(f64, f64)> {
        let mut surface: Vec<(f64, f64)> = self
            .samples
            .iter()
            .filter(|s| s.depth_m.is_none_or(|d| d <= 1.5))
            .filter_map(|s| Some((s.lat?, s.lon?)))
            .collect();
        if surface.is_empty() {
            surface = self
                .gps_track()
                .into_iter()
                .map(|(_, a, b)| (a, b))
                .collect();
        }
        if surface.is_empty() {
            return None;
        }
        let mut lats: Vec<f64> = surface.iter().map(|p| p.0).collect();
        let mut lons: Vec<f64> = surface.iter().map(|p| p.1).collect();
        Some((median(&mut lats), median(&mut lons)))
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    }
}

fn lerp_opt(a: Option<f64>, b: Option<f64>, f: f64) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x + (y - x) * f),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

fn nearest_opt<T: Copy>(a: Option<T>, b: Option<T>, f: f64) -> Option<T> {
    match (a, b) {
        (Some(x), Some(y)) => Some(if f < 0.5 { x } else { y }),
        (Some(x), None) => Some(x),
        (None, Some(y)) => Some(y),
        (None, None) => None,
    }
}

/// Errors returned by the parsers. Malformed input is reported, never panicked on.
#[derive(Debug, thiserror::Error)]
pub enum TelemetryError {
    #[error("invalid {format} data: {reason}")]
    InvalidFormat {
        format: &'static str,
        reason: String,
    },
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("no telemetry samples found")]
    Empty,
    #[error("could not detect telemetry format")]
    UnknownFormat,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

impl TelemetryError {
    pub(crate) fn invalid(format: &'static str, reason: impl Into<String>) -> Self {
        TelemetryError::InvalidFormat {
            format,
            reason: reason.into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(samples: Vec<TelemetrySample>) -> TelemetryStream {
        let mut s = TelemetryStream::new(TelemetrySource::Manual);
        s.samples = samples;
        s.normalize();
        s
    }

    fn sample(t: f64, depth: f64, temp: f64) -> TelemetrySample {
        TelemetrySample {
            t_s: t,
            depth_m: Some(depth),
            temp_c: Some(temp),
            ..Default::default()
        }
    }

    #[test]
    fn empty_stream_has_no_statistics() {
        let s = stream(vec![]);
        assert!(s.is_empty());
        assert_eq!(s.duration_s(), None);
        assert_eq!(s.max_depth_m(), None);
        assert_eq!(s.avg_depth_m(), None);
        assert_eq!(s.temperature_range(), None);
        assert_eq!(s.sample_at(3.0), None);
        assert_eq!(s.surface_position(), None);
    }

    #[test]
    fn statistics_are_time_weighted() {
        let s = stream(vec![
            sample(0.0, 0.0, 28.0),
            sample(10.0, 10.0, 27.0),
            sample(30.0, 10.0, 26.0),
        ]);
        assert_eq!(s.duration_s(), Some(30.0));
        assert_eq!(s.max_depth_m(), Some(10.0));
        // 0..10 s averages 5 m, 10..30 s is 10 m: (50 + 200) / 30
        let avg = s.avg_depth_m().unwrap();
        assert!((avg - 250.0 / 30.0).abs() < 1e-9, "{avg}");
        assert_eq!(s.temperature_range(), Some((26.0, 28.0)));
    }

    #[test]
    fn interpolates_between_samples_and_tolerates_edges() {
        let s = stream(vec![sample(0.0, 0.0, 28.0), sample(10.0, 20.0, 26.0)]);
        let mid = s.sample_at(2.5).unwrap();
        assert!((mid.depth_m.unwrap() - 5.0).abs() < 1e-9);
        assert!((mid.temp_c.unwrap() - 27.5).abs() < 1e-9);
        assert_eq!(s.sample_at(-1.0).unwrap().depth_m, Some(0.0));
        assert_eq!(s.sample_at(12.0).unwrap().depth_m, Some(20.0));
        assert_eq!(s.sample_at(100.0), None);
        assert_eq!(s.sample_at(f64::NAN), None);
    }

    #[test]
    fn interpolation_uses_available_side_when_one_is_missing() {
        let a = TelemetrySample {
            t_s: 0.0,
            depth_m: Some(1.0),
            ..Default::default()
        };
        let b = TelemetrySample {
            t_s: 10.0,
            depth_m: Some(3.0),
            temp_c: Some(25.0),
            heart_rate: Some(80),
            ..Default::default()
        };
        let s = stream(vec![a, b]);
        let mid = s.sample_at(5.0).unwrap();
        assert_eq!(mid.depth_m, Some(2.0));
        assert_eq!(mid.temp_c, Some(25.0));
        assert_eq!(mid.heart_rate, Some(80));
    }

    #[test]
    fn normalize_sorts_and_drops_empty_samples() {
        let s = stream(vec![
            sample(5.0, 2.0, 1.0),
            TelemetrySample::at(1.0),
            sample(1.0, 1.0, 1.0),
        ]);
        assert_eq!(s.samples.len(), 2);
        assert_eq!(s.samples[0].t_s, 1.0);
        assert!(s.warnings.iter().any(|w| w.contains("dropped 1")));
    }

    #[test]
    fn downsample_keeps_first_last_and_rate() {
        let samples: Vec<_> = (0..100).map(|i| sample(i as f64 * 0.1, 1.0, 1.0)).collect();
        let s = stream(samples);
        let d = s.downsample(2.0);
        assert_eq!(d.samples.first().unwrap().t_s, 0.0);
        assert!((d.samples.last().unwrap().t_s - 9.9).abs() < 1e-9);
        assert!(d.samples.len() <= 22, "{}", d.samples.len());
        assert!(d.samples.len() >= 20);
        assert_eq!(s.downsample(0.0).samples.len(), 100);
    }

    #[test]
    fn surface_position_prefers_shallow_fixes() {
        let mut deep = sample(10.0, 15.0, 27.0);
        deep.lat = Some(-8.0);
        deep.lon = Some(115.0);
        let mut surf1 = sample(0.0, 0.0, 28.0);
        surf1.lat = Some(-8.5);
        surf1.lon = Some(115.5);
        let mut surf2 = sample(1.0, 0.5, 28.0);
        surf2.lat = Some(-8.6);
        surf2.lon = Some(115.6);
        let s = stream(vec![deep, surf1, surf2]);
        let (lat, lon) = s.surface_position().unwrap();
        assert!((lat - -8.55).abs() < 1e-9);
        assert!((lon - 115.55).abs() < 1e-9);
        assert_eq!(s.gps_track().len(), 3);
    }

    #[test]
    fn source_serializes_as_screaming_snake_case() {
        assert_eq!(
            serde_json::to_string(&TelemetrySource::DiveComputerFit).unwrap(),
            "\"DIVE_COMPUTER_FIT\""
        );
        let s: TelemetrySource = serde_json::from_str("\"GPMF\"").unwrap();
        assert_eq!(s, TelemetrySource::Gpmf);
    }
}
