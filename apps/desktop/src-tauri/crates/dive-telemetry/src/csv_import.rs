//! CSV dive-profile parser with header auto-detection.
//!
//! Handles the common exports (Subsurface, Shearwater Cloud, Suunto DM5, Garmin, generic
//! spreadsheets): comma/semicolon/tab delimiters, decimal commas, metadata preambles before the
//! header row, time as seconds, minutes, `mm:ss`, `h:mm:ss` or ISO timestamps, depth in metres
//! or feet, temperature in °C or °F. Every unit decision is reported in `warnings`.

use chrono::{DateTime, Utc};

use crate::types::{TelemetryError, TelemetrySample, TelemetrySource, TelemetryStream};
use crate::uddf::parse_datetime;

const FORMAT: &str = "CSV";
const FEET_TO_METRES: f64 = 0.3048;

#[derive(Debug, Clone, Copy, PartialEq)]
enum TimeKind {
    Seconds,
    Minutes,
    Clock,
    Timestamp,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum DepthUnit {
    Metres,
    Feet,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum TempUnit {
    Celsius,
    Fahrenheit,
    Unknown,
}

/// `(t_s, depth, temp, lat, lon, pressure_bar, heart_rate)` before unit conversion.
type RawRow = (
    f64,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<f64>,
    Option<u8>,
);

#[derive(Debug, Clone)]
struct Mapping {
    time: Option<(usize, TimeKind)>,
    timestamp: Option<usize>,
    depth: Option<(usize, DepthUnit)>,
    temp: Option<(usize, TempUnit)>,
    lat: Option<usize>,
    lon: Option<usize>,
    pressure: Option<(usize, f64)>,
    heart_rate: Option<usize>,
}

impl Mapping {
    fn usable(&self) -> bool {
        self.depth.is_some() && (self.time.is_some() || self.timestamp.is_some())
    }
}

/// Cheap sniff used by format detection: text with a delimiter and a depth-like header.
pub fn looks_like_csv(text: &str) -> bool {
    find_header(text).is_some()
}

pub fn parse_csv(text: &str) -> Result<TelemetryStream, TelemetryError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let (header_line_index, delimiter, mapping) = find_header(text).ok_or_else(|| {
        TelemetryError::invalid(
            FORMAT,
            "no header row with a depth column and a time or timestamp column",
        )
    })?;

    let body: String = text
        .lines()
        .skip(header_line_index + 1)
        .filter(|l| !l.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");

    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(body.as_bytes());

    let mut stream = TelemetryStream::new(TelemetrySource::Csv);
    let decimal_comma = delimiter != b',';
    let mut time_kind = mapping.time.map(|(_, k)| k).unwrap_or(TimeKind::Unknown);
    let mut depth_unit = mapping.depth.map(|(_, u)| u).unwrap_or(DepthUnit::Unknown);
    let mut temp_unit = mapping.temp.map(|(_, u)| u).unwrap_or(TempUnit::Unknown);
    let mut first_timestamp: Option<DateTime<Utc>> = None;
    let mut skipped_rows = 0usize;
    let mut raw_rows: Vec<RawRow> = Vec::new();

    for record in reader.records() {
        let Ok(record) = record else {
            skipped_rows += 1;
            continue;
        };
        let cell = |i: usize| record.get(i).map(str::trim).filter(|s| !s.is_empty());
        let num = |i: usize| cell(i).and_then(|s| parse_number(s, decimal_comma));

        // Time: prefer a relative time column; fall back to timestamps.
        let mut t: Option<f64> = None;
        if let Some((idx, _)) = mapping.time
            && let Some(raw) = cell(idx)
        {
            if time_kind == TimeKind::Unknown {
                time_kind = sniff_time_kind(raw);
            }
            t = parse_time(raw, time_kind, decimal_comma);
        }
        if t.is_none()
            && let Some(idx) = mapping.timestamp
            && let Some(raw) = cell(idx)
            && let Some(ts) = parse_datetime(raw)
        {
            let first = *first_timestamp.get_or_insert(ts);
            t = Some((ts - first).num_milliseconds() as f64 / 1000.0);
        }
        if first_timestamp.is_none()
            && let Some(idx) = mapping.timestamp
            && let Some(raw) = cell(idx)
            && let Some(ts) = parse_datetime(raw)
        {
            first_timestamp = Some(ts);
        }
        let Some(t) = t else {
            skipped_rows += 1;
            continue;
        };

        let depth = mapping.depth.and_then(|(i, _)| num(i));
        let temp = mapping.temp.and_then(|(i, _)| num(i));
        let lat = mapping.lat.and_then(num);
        let lon = mapping.lon.and_then(num);
        let pressure = mapping
            .pressure
            .and_then(|(i, scale)| num(i).map(|v| v * scale));
        let hr = mapping
            .heart_rate
            .and_then(num)
            .map(|v| v.clamp(0.0, 255.0) as u8);
        raw_rows.push((t, depth, temp, lat, lon, pressure, hr));
    }

    if raw_rows.is_empty() {
        return Err(TelemetryError::Empty);
    }

    // Unit heuristics when the header did not say.
    if depth_unit == DepthUnit::Unknown {
        depth_unit = DepthUnit::Metres;
        stream
            .warnings
            .push("depth column has no unit; assumed metres".into());
    }
    if temp_unit == TempUnit::Unknown && mapping.temp.is_some() {
        let max_temp = raw_rows
            .iter()
            .filter_map(|r| r.2)
            .fold(f64::NEG_INFINITY, f64::max);
        if max_temp.is_finite() && max_temp > 45.0 {
            temp_unit = TempUnit::Fahrenheit;
            stream.warnings.push(format!(
                "temperature column has no unit; values up to {max_temp:.1} are implausible for °C, assumed °F"
            ));
        } else {
            temp_unit = TempUnit::Celsius;
            stream
                .warnings
                .push("temperature column has no unit; assumed °C".into());
        }
    }
    match depth_unit {
        DepthUnit::Feet => stream
            .warnings
            .push("depth converted from feet to metres".into()),
        DepthUnit::Metres | DepthUnit::Unknown => {}
    }
    if temp_unit == TempUnit::Fahrenheit {
        stream
            .warnings
            .push("temperature converted from °F to °C".into());
    }
    match time_kind {
        TimeKind::Minutes => stream
            .warnings
            .push("time column interpreted as minutes".into()),
        TimeKind::Clock => stream
            .warnings
            .push("time column interpreted as mm:ss".into()),
        TimeKind::Timestamp => stream
            .warnings
            .push("time derived from absolute timestamps".into()),
        TimeKind::Seconds | TimeKind::Unknown => {}
    }
    if skipped_rows > 0 {
        stream.warnings.push(format!(
            "skipped {skipped_rows} rows without a usable time value"
        ));
    }

    for (t, depth, temp, lat, lon, pressure, hr) in raw_rows {
        let mut s = TelemetrySample::at(t);
        s.depth_m = depth.map(|d| match depth_unit {
            DepthUnit::Feet => d * FEET_TO_METRES,
            _ => d,
        });
        s.temp_c = temp.map(|v| match temp_unit {
            TempUnit::Fahrenheit => (v - 32.0) * 5.0 / 9.0,
            _ => v,
        });
        s.lat = lat.filter(|v| v.abs() <= 90.0);
        s.lon = lon.filter(|v| v.abs() <= 180.0);
        s.pressure_bar = pressure;
        s.heart_rate = hr;
        stream.samples.push(s);
    }

    // Relative times may not start at zero (e.g. the export starts mid-descent); keep them
    // as recorded because the dive computer's clock is the reference for alignment.
    stream.started_at = first_timestamp;
    stream.normalize();
    if stream.samples.is_empty() {
        return Err(TelemetryError::Empty);
    }
    Ok(stream)
}

/// Finds the header row: scans the first 80 lines for one whose columns map to a depth column
/// plus a time or timestamp column. Returns `(line index, delimiter, mapping)`.
fn find_header(text: &str) -> Option<(usize, u8, Mapping)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (i, line) in text.lines().enumerate().take(80) {
        if line.trim().is_empty() {
            continue;
        }
        let delimiter = detect_delimiter(line);
        let columns: Vec<String> = split_line(line, delimiter)
            .into_iter()
            .map(|c| normalize_header(&c))
            .collect();
        if columns.len() < 2 {
            continue;
        }
        let mapping = map_columns(&columns);
        if mapping.usable() {
            return Some((i, delimiter, mapping));
        }
    }
    None
}

fn detect_delimiter(line: &str) -> u8 {
    let counts = [
        (b'\t', line.matches('\t').count()),
        (b';', line.matches(';').count()),
        (b',', line.matches(',').count()),
    ];
    counts
        .iter()
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n > 0)
        .map(|(d, _)| *d)
        .unwrap_or(b',')
}

fn split_line(line: &str, delimiter: u8) -> Vec<String> {
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(line.as_bytes());
    reader
        .records()
        .next()
        .and_then(Result::ok)
        .map(|r| r.iter().map(|s| s.to_string()).collect())
        .unwrap_or_default()
}

fn normalize_header(raw: &str) -> String {
    let lower = raw.trim().trim_matches('"').to_lowercase();
    let mut out = String::with_capacity(lower.len());
    for ch in lower.chars() {
        match ch {
            '_' | '-' | '/' => out.push(' '),
            '(' | ')' | '[' | ']' => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn has_word(header: &str, word: &str) -> bool {
    header.split(' ').any(|w| w == word)
}

fn map_columns(columns: &[String]) -> Mapping {
    let mut m = Mapping {
        time: None,
        timestamp: None,
        depth: None,
        temp: None,
        lat: None,
        lon: None,
        pressure: None,
        heart_rate: None,
    };
    for (i, h) in columns.iter().enumerate() {
        let h = h.as_str();
        if h.is_empty() {
            continue;
        }
        // Depth (ignore aggregate columns such as "max depth").
        if m.depth.is_none()
            && has_word(h, "depth")
            && !has_word(h, "max")
            && !has_word(h, "maximum")
            && !has_word(h, "avg")
            && !has_word(h, "average")
            && !has_word(h, "mean")
            && !h.contains("stop")
            && !h.contains("ceiling")
        {
            let unit = if has_word(h, "ft") || has_word(h, "feet") || has_word(h, "foot") {
                DepthUnit::Feet
            } else if has_word(h, "m")
                || has_word(h, "meter")
                || has_word(h, "meters")
                || has_word(h, "metres")
                || has_word(h, "metre")
            {
                DepthUnit::Metres
            } else {
                DepthUnit::Unknown
            };
            m.depth = Some((i, unit));
            continue;
        }
        // Temperature (water, not air/tank). Prefer columns mentioning water.
        if h.contains("temp") && !h.contains("air") && !h.contains("cpu") && !h.contains("battery")
        {
            let unit = if has_word(h, "f") || has_word(h, "°f") || h.contains("fahrenheit") {
                TempUnit::Fahrenheit
            } else if has_word(h, "c")
                || has_word(h, "°c")
                || h.contains("celsius")
                || has_word(h, "deg c")
            {
                TempUnit::Celsius
            } else {
                TempUnit::Unknown
            };
            let better = m.temp.is_none()
                || (h.contains("water") && !columns[m.temp.unwrap().0].contains("water"));
            if better {
                m.temp = Some((i, unit));
            }
            continue;
        }
        if m.lat.is_none() && (has_word(h, "lat") || h.contains("latitude")) {
            m.lat = Some(i);
            continue;
        }
        if m.lon.is_none() && (has_word(h, "lon") || has_word(h, "lng") || h.contains("longitude"))
        {
            m.lon = Some(i);
            continue;
        }
        if m.heart_rate.is_none() && (has_word(h, "hr") || h.contains("heart")) {
            m.heart_rate = Some(i);
            continue;
        }
        if m.pressure.is_none()
            && h.contains("pressure")
            && (h.contains("ambient") || h.contains("abs"))
        {
            let scale = if has_word(h, "mbar") {
                0.001
            } else if has_word(h, "pa") {
                1e-5
            } else if has_word(h, "psi") {
                0.0689476
            } else {
                1.0
            };
            m.pressure = Some((i, scale));
            continue;
        }
        // Timestamps (absolute) vs relative times.
        let is_timestamp = h.contains("timestamp")
            || h.contains("datetime")
            || h.contains("date time")
            || (has_word(h, "date") && has_word(h, "time"))
            || h == "utc";
        if is_timestamp {
            if m.timestamp.is_none() {
                m.timestamp = Some(i);
            }
            continue;
        }
        let is_time = h.contains("time")
            || has_word(h, "elapsed")
            || has_word(h, "runtime")
            || has_word(h, "seconds")
            || has_word(h, "sec")
            || h == "t"
            || h == "duration";
        if is_time && !has_word(h, "date") {
            let kind = if has_word(h, "s") || has_word(h, "sec") || has_word(h, "seconds") {
                TimeKind::Seconds
            } else if has_word(h, "min") || has_word(h, "minutes") || has_word(h, "mins") {
                TimeKind::Minutes
            } else if has_word(h, "mm:ss") || has_word(h, "hh:mm:ss") {
                TimeKind::Clock
            } else {
                TimeKind::Unknown
            };
            // Prefer explicit sample/elapsed time columns over a bare "time" (often the
            // wall-clock time of day next to a "date" column).
            let score = time_column_score(h, kind);
            let current = m
                .time
                .map(|(j, k)| time_column_score(&columns[j], k))
                .unwrap_or(-1);
            if score > current {
                m.time = Some((i, kind));
            }
        }
    }
    m
}

fn time_column_score(h: &str, kind: TimeKind) -> i32 {
    let mut score = 1;
    if h.contains("sample")
        || h.contains("elapsed")
        || h.contains("runtime")
        || h.contains("run time")
        || h.contains("divetime")
        || h.contains("dive time")
    {
        score += 3;
    }
    if kind != TimeKind::Unknown {
        score += 2;
    }
    score
}

fn sniff_time_kind(raw: &str) -> TimeKind {
    let raw = raw.trim();
    if raw.contains('T') && raw.contains('-') || parse_datetime(raw).is_some() && raw.len() >= 10 {
        return TimeKind::Timestamp;
    }
    if raw.contains(':') {
        return TimeKind::Clock;
    }
    TimeKind::Seconds
}

fn parse_time(raw: &str, kind: TimeKind, decimal_comma: bool) -> Option<f64> {
    let raw = raw.trim();
    match kind {
        TimeKind::Seconds => parse_number(strip_unit(raw), decimal_comma),
        TimeKind::Minutes => {
            if raw.contains(':') {
                parse_clock(raw)
            } else {
                parse_number(strip_unit(raw), decimal_comma).map(|m| m * 60.0)
            }
        }
        TimeKind::Clock => parse_clock(raw),
        TimeKind::Timestamp | TimeKind::Unknown => None,
    }
}

/// Strips a trailing textual unit such as `"0:10 min"` → `"0:10"` or `"12 s"` → `"12"`.
fn strip_unit(raw: &str) -> &str {
    raw.trim()
        .trim_end_matches(|c: char| c.is_ascii_alphabetic() || c == '°')
        .trim()
}

/// `mm:ss`, `mm:ss.fff` or `h:mm:ss`.
fn parse_clock(raw: &str) -> Option<f64> {
    let raw = strip_unit(raw);
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for p in &parts {
        let v: f64 = p.trim().replace(',', ".").parse().ok()?;
        total = total * 60.0 + v;
    }
    total.is_finite().then_some(total)
}

fn parse_number(raw: &str, decimal_comma: bool) -> Option<f64> {
    let mut s = raw.trim().trim_matches('"').to_string();
    if s.is_empty() || s == "-" || s.eq_ignore_ascii_case("nan") || s.eq_ignore_ascii_case("null") {
        return None;
    }
    if decimal_comma && s.contains(',') && !s.contains('.') {
        s = s.replace(',', ".");
    }
    // Tolerate trailing units like "18.2 m".
    let s = strip_unit(&s);
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_seconds_metres_celsius() {
        let csv = "Time (s),Depth (m),Temperature (C),Latitude,Longitude\n0,0.0,29,-8.1,115.2\n10,5.5,28.5,,\n20,12.0,27.9,,\n";
        let s = parse_csv(csv).unwrap();
        assert_eq!(s.source, TelemetrySource::Csv);
        assert_eq!(s.samples.len(), 3);
        assert_eq!(s.samples[1].t_s, 10.0);
        assert_eq!(s.samples[1].depth_m, Some(5.5));
        assert_eq!(s.samples[1].temp_c, Some(28.5));
        assert_eq!(s.samples[0].lat, Some(-8.1));
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    }

    #[test]
    fn feet_and_fahrenheit_with_preamble() {
        let csv = "Shearwater Cloud Export\nSerial,ABC123\nStart,2027-07-14 09:30\n\nTime (sec),Depth (ft),Water Temp (F),Average PPO2\n0,0,84.2,0.21\n30,33,82.4,0.21\n60,66,80.6,0.4\n";
        let s = parse_csv(csv).unwrap();
        assert_eq!(s.samples.len(), 3);
        assert!((s.samples[1].depth_m.unwrap() - 10.0584).abs() < 1e-6);
        assert!((s.samples[1].temp_c.unwrap() - 28.0).abs() < 1e-9);
        assert!(s.warnings.iter().any(|w| w.contains("feet")));
        assert!(s.warnings.iter().any(|w| w.contains("°F")));
    }

    #[test]
    fn semicolon_decimal_comma_and_minutes() {
        let csv = "Sample time (min);Sample depth (m);Sample temperature (°C)\n0,0;0,0;28,5\n0,5;6,2;28,1\n1,0;12,4;27,8\n";
        let s = parse_csv(csv).unwrap();
        let t: Vec<f64> = s.samples.iter().map(|x| x.t_s).collect();
        assert_eq!(t, vec![0.0, 30.0, 60.0]);
        assert_eq!(s.samples[1].depth_m, Some(6.2));
        assert_eq!(s.samples[2].temp_c, Some(27.8));
        assert!(s.warnings.iter().any(|w| w.contains("minutes")));
    }

    #[test]
    fn subsurface_style_clock_times_with_unit_suffix() {
        let csv = "\"dive number\",\"date\",\"time\",\"sample time (min)\",\"sample depth (m)\",\"sample temperature (C)\"\n17,2027-07-14,09:30:00,\"0:00 min\",0.0,28.9\n17,2027-07-14,09:30:00,\"0:30 min\",8.4,28.1\n17,2027-07-14,09:30:00,\"1:15 min\",15.2,27.6\n";
        let s = parse_csv(csv).unwrap();
        let t: Vec<f64> = s.samples.iter().map(|x| x.t_s).collect();
        assert_eq!(t, vec![0.0, 30.0, 75.0]);
        assert_eq!(s.samples[2].depth_m, Some(15.2));
    }

    #[test]
    fn iso_timestamps_become_relative_time_and_start() {
        let csv = "timestamp\tdepth\ttemp\n2027-07-14T09:30:00Z\t0\t29\n2027-07-14T09:30:05Z\t2.5\t29\n2027-07-14T09:31:00Z\t10\t28\n";
        let s = parse_csv(csv).unwrap();
        let t: Vec<f64> = s.samples.iter().map(|x| x.t_s).collect();
        assert_eq!(t, vec![0.0, 5.0, 60.0]);
        assert_eq!(
            s.started_at.unwrap().to_rfc3339(),
            "2027-07-14T09:30:00+00:00"
        );
        assert!(s.warnings.iter().any(|w| w.contains("assumed metres")));
        assert!(s.warnings.iter().any(|w| w.contains("assumed °C")));
    }

    #[test]
    fn unitless_hot_temperatures_are_treated_as_fahrenheit() {
        let csv = "time,depth,temperature\n0,0,84\n10,3,83\n";
        let s = parse_csv(csv).unwrap();
        assert!((s.samples[0].temp_c.unwrap() - 28.888).abs() < 1e-2);
        assert!(s.warnings.iter().any(|w| w.contains("assumed °F")));
    }

    #[test]
    fn ignores_aggregate_depth_columns_and_bad_rows() {
        let csv = "Max Depth (m),Time (s),Depth (m)\n30,0,0\n30,abc,5\n30,20,10\n30,30,\n";
        let s = parse_csv(csv).unwrap();
        assert_eq!(s.samples.len(), 2, "{:?}", s.samples);
        assert_eq!(s.samples[1].depth_m, Some(10.0));
        assert!(s.warnings.iter().any(|w| w.contains("skipped 1")));
    }

    #[test]
    fn rejects_unrelated_csv_and_empty_bodies() {
        assert!(matches!(
            parse_csv("name,age\nbob,3\n"),
            Err(TelemetryError::InvalidFormat { .. })
        ));
        assert!(matches!(
            parse_csv("time,depth\n"),
            Err(TelemetryError::Empty)
        ));
        assert!(parse_csv("").is_err());
        assert!(parse_csv("\u{feff}time (s),depth (m)\n0,1\n").is_ok());
    }

    #[test]
    fn clock_parsing() {
        assert_eq!(parse_clock("1:30"), Some(90.0));
        assert_eq!(parse_clock("1:02:03"), Some(3723.0));
        assert_eq!(parse_clock("0:10.5 min"), Some(10.5));
        assert_eq!(parse_clock("1:2:3:4"), None);
        assert_eq!(parse_clock("x:y"), None);
    }
}
