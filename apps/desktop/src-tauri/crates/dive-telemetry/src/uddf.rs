//! UDDF 3.x (Universal Dive Data Format) parser.
//!
//! Reads the first dive profile under `profiledata/repetitiongroup/dive/samples`. UDDF stores
//! depth in metres, `divetime` in seconds and temperature in **kelvin**; some exporters write
//! Celsius anyway, which is detected heuristically and reported as a warning.

use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::Event;

use crate::types::{
    DeviceSummary, TelemetryError, TelemetrySample, TelemetrySource, TelemetryStream,
};

const FORMAT: &str = "UDDF";
const KELVIN_OFFSET: f64 = 273.15;

/// Returns true when the text looks like a UDDF document.
pub fn looks_like_uddf(text: &str) -> bool {
    let head: String = text
        .chars()
        .take(4096)
        .collect::<String>()
        .to_ascii_lowercase();
    head.contains("<uddf")
}

#[derive(Default)]
struct Waypoint {
    depth: Option<f64>,
    divetime: Option<f64>,
    temperature: Option<f64>,
    heartrate: Option<f64>,
    lat: Option<f64>,
    lon: Option<f64>,
}

pub fn parse_uddf(text: &str) -> Result<TelemetryStream, TelemetryError> {
    if !looks_like_uddf(text) {
        return Err(TelemetryError::invalid(FORMAT, "no <uddf> root element"));
    }
    let mut reader = Reader::from_str(text);

    let mut stream = TelemetryStream::new(TelemetrySource::DiveComputerUddf);
    let mut path: Vec<String> = Vec::new();
    let mut text_buf = String::new();
    let mut waypoints: Vec<Waypoint> = Vec::new();
    let mut current: Option<Waypoint> = None;
    let mut dives_seen = 0usize;
    let mut in_first_dive = false;
    let mut datetime_text: Option<String> = None;
    let mut generator_name: Option<String> = None;
    let mut dc_manufacturer: Option<String> = None;
    let mut dc_model: Option<String> = None;
    let mut dc_name: Option<String> = None;
    let mut summary = DeviceSummary::default();
    let mut site_lat: Option<f64> = None;
    let mut site_lon: Option<f64> = None;

    loop {
        let event = reader
            .read_event()
            .map_err(|e| TelemetryError::invalid(FORMAT, format!("xml error: {e}")))?;
        match event {
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_ascii_lowercase();
                text_buf.clear();
                if name == "dive" && path.iter().any(|p| p == "profiledata") {
                    dives_seen += 1;
                    in_first_dive = dives_seen == 1;
                }
                if name == "waypoint" && in_first_dive {
                    current = Some(Waypoint::default());
                }
                path.push(name);
            }
            Event::Empty(e) => {
                let _ = e;
            }
            Event::Text(t) => {
                text_buf.push_str(&t.into_inner());
            }
            Event::CData(c) => {
                text_buf.push_str(&c.into_inner());
            }
            Event::GeneralRef(r) => {
                if let Ok(Some(ch)) = r.resolve_char_ref() {
                    text_buf.push(ch);
                } else if let Some(s) = resolve_predefined_entity(&r.into_inner()) {
                    text_buf.push_str(s);
                }
            }
            Event::End(_) => {
                let name = path.pop().unwrap_or_default();
                let value = text_buf.trim().to_string();
                let parent = path.last().map(String::as_str).unwrap_or("");
                let in_samples = path.iter().any(|p| p == "samples");

                if let Some(wp) = current.as_mut().filter(|_| in_samples) {
                    match name.as_str() {
                        "depth" => wp.depth = parse_num(&value),
                        "divetime" => wp.divetime = parse_num(&value),
                        "temperature" => wp.temperature = parse_num(&value),
                        "heartrate" | "heartbeat" => wp.heartrate = parse_num(&value),
                        "latitude" => wp.lat = parse_num(&value),
                        "longitude" => wp.lon = parse_num(&value),
                        _ => {}
                    }
                }
                match name.as_str() {
                    "waypoint" => {
                        if let Some(wp) = current.take() {
                            waypoints.push(wp);
                        }
                    }
                    "datetime" if in_first_dive && parent == "informationbeforedive" => {
                        datetime_text = Some(value.clone());
                    }
                    "greatestdepth" if in_first_dive && parent == "informationafterdive" => {
                        summary.max_depth_m = parse_num(&value);
                    }
                    "averagedepth" if in_first_dive && parent == "informationafterdive" => {
                        summary.avg_depth_m = parse_num(&value);
                    }
                    "diveduration" if in_first_dive && parent == "informationafterdive" => {
                        summary.duration_s = parse_num(&value);
                    }
                    "lowesttemperature" if in_first_dive && parent == "informationafterdive" => {
                        summary.min_temp_c = parse_num(&value).map(kelvin_or_celsius);
                    }
                    "divenumber" if in_first_dive && parent == "informationbeforedive" => {
                        summary.dive_number = parse_num(&value).map(|n| n as u32);
                    }
                    "name" if parent == "generator" => generator_name = Some(value.clone()),
                    "name" if parent == "divecomputer" => dc_name = Some(value.clone()),
                    "model" if parent == "divecomputer" => dc_model = Some(value.clone()),
                    "name"
                        if parent == "manufacturer" && path.iter().any(|p| p == "divecomputer") =>
                    {
                        dc_manufacturer = Some(value.clone());
                    }
                    "latitude" if parent == "geography" && site_lat.is_none() => {
                        site_lat = parse_num(&value);
                    }
                    "longitude" if parent == "geography" && site_lon.is_none() => {
                        site_lon = parse_num(&value);
                    }
                    _ => {}
                }
                text_buf.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }

    if dives_seen > 1 {
        stream.warnings.push(format!(
            "file contains {dives_seen} dives; only the first profile was imported"
        ));
    }
    if waypoints.is_empty() {
        return Err(TelemetryError::Empty);
    }

    // Temperature unit heuristic: UDDF mandates kelvin; values below 150 cannot be kelvin
    // water temperatures and are treated as Celsius.
    let temps: Vec<f64> = waypoints.iter().filter_map(|w| w.temperature).collect();
    let celsius_already = !temps.is_empty() && temps.iter().all(|t| *t < 150.0);
    if celsius_already {
        stream.warnings.push(
            "temperature values are below 150 and were interpreted as °C (UDDF specifies kelvin)"
                .into(),
        );
    }

    let mut missing_time = 0usize;
    let mut fallback_t = 0.0;
    for wp in &waypoints {
        let t = match wp.divetime {
            Some(t) => {
                fallback_t = t;
                t
            }
            None => {
                missing_time += 1;
                fallback_t += 1.0;
                fallback_t
            }
        };
        let mut s = TelemetrySample::at(t);
        s.depth_m = wp.depth;
        s.temp_c = wp.temperature.map(|v| {
            if celsius_already {
                v
            } else {
                v - KELVIN_OFFSET
            }
        });
        s.heart_rate = wp.heartrate.map(|v| v.clamp(0.0, 255.0) as u8);
        s.lat = wp.lat;
        s.lon = wp.lon;
        stream.samples.push(s);
    }
    if missing_time > 0 {
        stream.warnings.push(format!(
            "{missing_time} waypoints had no <divetime>; assumed 1 s spacing"
        ));
    }
    if stream.samples.iter().all(|s| s.lat.is_none())
        && let (Some(lat), Some(lon)) = (site_lat, site_lon)
        && let Some(first) = stream.samples.first_mut()
    {
        first.lat = Some(lat);
        first.lon = Some(lon);
        stream
            .warnings
            .push("surface position taken from the dive site record, not a GPS fix".into());
    }

    stream.started_at = datetime_text.as_deref().and_then(parse_datetime);
    if datetime_text.is_some() && stream.started_at.is_none() {
        stream.warnings.push(format!(
            "could not parse <datetime> {:?}",
            datetime_text.unwrap_or_default()
        ));
    }
    stream.device_make = dc_manufacturer;
    stream.device_model = dc_model.or(dc_name).or(generator_name);
    if !summary.is_empty() {
        stream.device_summary = Some(summary);
    }
    stream.normalize();
    if stream.samples.is_empty() {
        return Err(TelemetryError::Empty);
    }
    Ok(stream)
}

fn kelvin_or_celsius(v: f64) -> f64 {
    if v < 150.0 { v } else { v - KELVIN_OFFSET }
}

fn parse_num(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Parses ISO-8601 variants used in dive software. Naive timestamps are assumed to be UTC
/// (the caller may know the dive's timezone and correct later).
pub(crate) fn parse_datetime(s: &str) -> Option<DateTime<Utc>> {
    let s = s.trim();
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%dT%H:%M",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(s, fmt) {
            return Some(naive.and_utc());
        }
    }
    if let Ok(date) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return date.and_hms_opt(0, 0, 0).map(|n| n.and_utc());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uddf xmlns="http://www.streit.cc/uddf/3.2/" version="3.2.0">
  <generator><name>Subsurface</name><version>6.0</version></generator>
  <diver><owner id="o1"><equipment>
    <divecomputer id="dc1"><name>Perdix 2</name><model>Perdix 2</model>
      <manufacturer id="m1"><name>Shearwater &amp; Co</name></manufacturer></divecomputer>
  </equipment></owner></diver>
  <divesite><site id="s1"><name>Manta Point</name>
    <geography><latitude>-8.7920</latitude><longitude>115.5280</longitude></geography></site></divesite>
  <profiledata><repetitiongroup id="r1">
    <dive id="d1">
      <informationbeforedive><link ref="s1"/><divenumber>17</divenumber>
        <datetime>2027-07-14T09:30:00</datetime></informationbeforedive>
      <samples>
        <waypoint><depth>0.0</depth><divetime>0</divetime><temperature>302.15</temperature></waypoint>
        <waypoint><depth>6.5</depth><divetime>30</divetime><temperature>301.15</temperature><heartrate>88</heartrate></waypoint>
        <waypoint><depth>18.2</depth><divetime>60</divetime></waypoint>
        <waypoint><depth>0.3</depth><divetime>90</divetime><temperature>302.15</temperature></waypoint>
      </samples>
      <informationafterdive><greatestdepth>18.2</greatestdepth><diveduration>90</diveduration>
        <lowesttemperature>301.15</lowesttemperature></informationafterdive>
    </dive>
    <dive id="d2"><samples><waypoint><depth>1</depth><divetime>0</divetime></waypoint></samples></dive>
  </repetitiongroup></profiledata>
</uddf>"#;

    #[test]
    fn parses_first_dive_with_kelvin_conversion() {
        let s = parse_uddf(SAMPLE).unwrap();
        assert_eq!(s.source, TelemetrySource::DiveComputerUddf);
        assert_eq!(s.samples.len(), 4);
        assert_eq!(s.samples[0].t_s, 0.0);
        assert!((s.samples[0].temp_c.unwrap() - 29.0).abs() < 1e-9);
        assert_eq!(s.samples[1].heart_rate, Some(88));
        assert_eq!(s.samples[2].temp_c, None);
        assert_eq!(s.samples[2].depth_m, Some(18.2));
        assert_eq!(s.device_make.as_deref(), Some("Shearwater & Co"));
        assert_eq!(s.device_model.as_deref(), Some("Perdix 2"));
        assert_eq!(
            s.started_at.unwrap().to_rfc3339(),
            "2027-07-14T09:30:00+00:00"
        );
        let summary = s.device_summary.clone().unwrap();
        assert_eq!(summary.max_depth_m, Some(18.2));
        assert_eq!(summary.duration_s, Some(90.0));
        assert!((summary.min_temp_c.unwrap() - 28.0).abs() < 1e-9);
        assert_eq!(summary.dive_number, Some(17));
        assert!(s.warnings.iter().any(|w| w.contains("2 dives")));
        // Site position attached to the first sample as a surface approximation.
        assert_eq!(s.samples[0].lat, Some(-8.792));
        assert_eq!(s.surface_position(), Some((-8.792, 115.528)));
    }

    #[test]
    fn celsius_temperatures_are_detected() {
        let xml = r#"<uddf><profiledata><repetitiongroup><dive><samples>
            <waypoint><depth>1</depth><divetime>0</divetime><temperature>27.5</temperature></waypoint>
            <waypoint><depth>2</depth><divetime>10</divetime><temperature>27.0</temperature></waypoint>
        </samples></dive></repetitiongroup></profiledata></uddf>"#;
        let s = parse_uddf(xml).unwrap();
        assert_eq!(s.samples[0].temp_c, Some(27.5));
        assert!(s.warnings.iter().any(|w| w.contains("°C")));
    }

    #[test]
    fn missing_divetime_falls_back_to_one_second_spacing() {
        let xml = r#"<uddf><profiledata><repetitiongroup><dive><samples>
            <waypoint><depth>1</depth></waypoint><waypoint><depth>2</depth></waypoint>
            <waypoint><depth>3</depth><divetime>10</divetime></waypoint>
        </samples></dive></repetitiongroup></profiledata></uddf>"#;
        let s = parse_uddf(xml).unwrap();
        let t: Vec<f64> = s.samples.iter().map(|x| x.t_s).collect();
        assert_eq!(t, vec![1.0, 2.0, 10.0]);
        assert!(s.warnings.iter().any(|w| w.contains("divetime")));
    }

    #[test]
    fn rejects_non_uddf_and_empty_profiles() {
        assert!(matches!(
            parse_uddf("<html></html>"),
            Err(TelemetryError::InvalidFormat { .. })
        ));
        assert!(matches!(
            parse_uddf("<uddf><profiledata></profiledata></uddf>"),
            Err(TelemetryError::Empty)
        ));
        // Malformed XML is an error, not a panic.
        assert!(parse_uddf("<uddf><profiledata><dive><samples><waypoint><depth>1").is_err());
    }

    #[test]
    fn datetime_variants() {
        assert!(parse_datetime("2027-07-14T09:30:00Z").is_some());
        assert!(parse_datetime("2027-07-14T09:30:00+08:00").is_some());
        assert!(parse_datetime("2027-07-14 09:30:00").is_some());
        assert!(parse_datetime("2027-07-14").is_some());
        assert!(parse_datetime("yesterday").is_none());
        assert_eq!(
            parse_datetime("2027-07-14T09:30:00+08:00")
                .unwrap()
                .to_rfc3339(),
            "2027-07-14T01:30:00+00:00"
        );
    }
}
