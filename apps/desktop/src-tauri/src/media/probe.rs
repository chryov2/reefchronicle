//! ffprobe JSON → a compact, camera-neutral summary. Nothing here assumes a camera recorded
//! GPS, depth or temperature; every optional field stays `None` unless the file says otherwise.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ProbeSummary {
    pub container: Option<String>,
    pub duration_s: Option<f64>,
    pub size_bytes: Option<i64>,
    pub bit_rate: Option<i64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    /// Display dimensions (rotation applied).
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub rotation: Option<i64>,
    pub fps_num: Option<i64>,
    pub fps_den: Option<i64>,
    pub nb_frames: Option<i64>,
    pub recorded_at: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub has_gpmf: bool,
    pub gps_latitude: Option<f64>,
    pub gps_longitude: Option<f64>,
    pub gps_altitude_m: Option<f64>,
    /// Data streams (e.g. GoPro MET) by stream index and handler name.
    pub data_streams: Vec<(i64, String)>,
}

#[derive(Debug, Deserialize)]
struct Raw {
    #[serde(default)]
    format: RawFormat,
    #[serde(default)]
    streams: Vec<RawStream>,
}

#[derive(Debug, Default, Deserialize)]
struct RawFormat {
    format_name: Option<String>,
    duration: Option<String>,
    size: Option<String>,
    bit_rate: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawStream {
    index: Option<i64>,
    codec_type: Option<String>,
    codec_name: Option<String>,
    codec_tag_string: Option<String>,
    width: Option<i64>,
    height: Option<i64>,
    r_frame_rate: Option<String>,
    avg_frame_rate: Option<String>,
    duration: Option<String>,
    nb_frames: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
    #[serde(default)]
    side_data_list: Vec<BTreeMap<String, Value>>,
}

pub fn summarize(json: &str) -> Result<ProbeSummary, String> {
    let raw: Raw = serde_json::from_str(json).map_err(|e| format!("ffprobe output: {e}"))?;
    let mut s = ProbeSummary {
        container: raw.format.format_name.clone(),
        duration_s: raw.format.duration.as_deref().and_then(parse_f64),
        size_bytes: raw.format.size.as_deref().and_then(parse_i64),
        bit_rate: raw.format.bit_rate.as_deref().and_then(parse_i64),
        ..Default::default()
    };

    let mut tags = raw.format.tags.clone();
    let video = raw
        .streams
        .iter()
        .find(|st| st.codec_type.as_deref() == Some("video"));
    if let Some(v) = video {
        s.video_codec = v.codec_name.clone();
        s.nb_frames = v.nb_frames.as_deref().and_then(parse_i64);
        if s.duration_s.is_none() {
            s.duration_s = v.duration.as_deref().and_then(parse_f64);
        }
        let rate = [v.avg_frame_rate.as_deref(), v.r_frame_rate.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(parse_ratio)
            .find(|(n, d)| *n > 0 && *d > 0);
        if let Some((n, d)) = rate {
            s.fps_num = Some(n);
            s.fps_den = Some(d);
        }
        let rotation = v
            .side_data_list
            .iter()
            .find_map(|sd| sd.get("rotation").and_then(Value::as_f64))
            .or_else(|| v.tags.get("rotate").and_then(|r| r.parse::<f64>().ok()))
            .map(|r| r.round() as i64);
        s.rotation = rotation;
        let swap = matches!(rotation.map(|r| r.rem_euclid(360)), Some(90) | Some(270));
        s.width = if swap { v.height } else { v.width };
        s.height = if swap { v.width } else { v.height };
        for (k, val) in &v.tags {
            tags.entry(format!("video.{k}"))
                .or_insert_with(|| val.clone());
        }
    }
    if let Some(a) = raw
        .streams
        .iter()
        .find(|st| st.codec_type.as_deref() == Some("audio"))
    {
        s.audio_codec = a.codec_name.clone();
    }
    for st in raw
        .streams
        .iter()
        .filter(|st| st.codec_type.as_deref() == Some("data"))
    {
        let handler = st.tags.get("handler_name").cloned().unwrap_or_default();
        let tag = st.codec_tag_string.clone().unwrap_or_default();
        if tag == "gpmd" || handler.contains("GoPro MET") {
            s.has_gpmf = true;
        }
        s.data_streams.push((
            st.index.unwrap_or(-1),
            if handler.is_empty() { tag } else { handler },
        ));
    }

    s.recorded_at = recorded_at(&tags);
    let (make, model) = camera(&tags, &raw.streams);
    s.camera_make = make;
    s.camera_model = model;
    if let Some(loc) = tags
        .get("com.apple.quicktime.location.ISO6709")
        .or_else(|| tags.get("location"))
        .or_else(|| tags.get("location-eng"))
        && let Some((lat, lon, alt)) = parse_iso6709(loc)
    {
        s.gps_latitude = Some(lat);
        s.gps_longitude = Some(lon);
        s.gps_altitude_m = alt;
    }
    Ok(s)
}

fn parse_f64(v: &str) -> Option<f64> {
    v.trim().parse().ok().filter(|f: &f64| f.is_finite())
}

fn parse_i64(v: &str) -> Option<i64> {
    v.trim().parse().ok()
}

fn parse_ratio(v: &str) -> Option<(i64, i64)> {
    let (n, d) = v.split_once('/')?;
    Some((n.trim().parse().ok()?, d.trim().parse().ok()?))
}

/// Prefers the Apple creation date (carries a UTC offset) over `creation_time` (UTC).
fn recorded_at(tags: &BTreeMap<String, String>) -> Option<String> {
    let candidates = [
        "com.apple.quicktime.creationdate",
        "creation_time",
        "video.creation_time",
        "date",
    ];
    for key in candidates {
        if let Some(v) = tags.get(key)
            && let Some(norm) = normalize_time(v)
        {
            return Some(norm);
        }
    }
    None
}

/// Normalizes ffprobe time strings to RFC 3339. Returns None for placeholder dates.
pub fn normalize_time(v: &str) -> Option<String> {
    let v = v.trim();
    if v.is_empty() || v.starts_with("1904") || v.starts_with("1970-01-01T00:00:00") {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(v) {
        return Some(
            dt.with_timezone(&chrono::Utc)
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        );
    }
    // Apple writes offsets without a colon ("+0800"); chrono's RFC 3339 parser rejects that.
    for fmt in ["%Y-%m-%dT%H:%M:%S%.f%z", "%Y-%m-%dT%H:%M:%S%z"] {
        if let Ok(dt) = chrono::DateTime::parse_from_str(v, fmt) {
            return Some(
                dt.with_timezone(&chrono::Utc)
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            );
        }
    }
    for fmt in [
        "%Y-%m-%dT%H:%M:%S%.fZ",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S%.f",
    ] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(v, fmt) {
            return Some(
                naive
                    .and_utc()
                    .to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
            );
        }
    }
    None
}

fn camera(
    tags: &BTreeMap<String, String>,
    streams: &[RawStream],
) -> (Option<String>, Option<String>) {
    if let Some(make) = tags
        .get("com.apple.quicktime.make")
        .or_else(|| tags.get("make"))
        .or_else(|| tags.get("manufacturer"))
    {
        let model = tags
            .get("com.apple.quicktime.model")
            .or_else(|| tags.get("model"))
            .cloned();
        return (Some(make.clone()), model);
    }
    let handlers: Vec<&String> = streams
        .iter()
        .filter_map(|s| s.tags.get("handler_name"))
        .collect();
    let gopro = tags.get("firmware").is_some()
        || handlers.iter().any(|h| h.contains("GoPro"))
        || tags
            .get("encoder")
            .is_some_and(|e| e.to_ascii_lowercase().contains("gopro"));
    if gopro {
        let model = tags.get("firmware").map(|fw| gopro_model(fw));
        return (Some("GoPro".into()), model);
    }
    if let Some(enc) = tags.get("encoder") {
        let lower = enc.to_ascii_lowercase();
        for brand in [
            "dji",
            "insta360",
            "sony",
            "canon",
            "nikon",
            "panasonic",
            "olympus",
            "paralenz",
        ] {
            if lower.contains(brand) {
                let mut chars = brand.chars();
                let cap = chars
                    .next()
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_default()
                    + chars.as_str();
                return (
                    Some(if brand == "dji" { "DJI".into() } else { cap }),
                    Some(enc.clone()),
                );
            }
        }
    }
    (None, None)
}

/// Maps GoPro firmware prefixes to product names; unknown prefixes keep the raw firmware.
fn gopro_model(firmware: &str) -> String {
    let prefix: String = firmware.chars().take(4).collect();
    let name = match prefix.as_str() {
        "HD5." => "HERO5",
        "HD6." => "HERO6",
        "HD7." => "HERO7",
        "HD8." => "HERO8",
        "HD9." => "HERO9",
        "H21." => "HERO10",
        "H22." => "HERO11",
        "H23." => "HERO12",
        "H24." => "HERO13",
        "H19." => "MAX",
        "FS1." => "Fusion",
        _ => return format!("GoPro (firmware {firmware})"),
    };
    format!("{name} (firmware {firmware})")
}

/// Parses ISO 6709 strings like `+22.3193+114.1694+010.000/` or `-08.6705+115.2126/`.
pub fn parse_iso6709(v: &str) -> Option<(f64, f64, Option<f64>)> {
    let v = v.trim().trim_end_matches('/');
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in v.chars() {
        if (ch == '+' || ch == '-') && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        current.push(ch);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.len() < 2 {
        return None;
    }
    let lat: f64 = parts[0].parse().ok()?;
    let lon: f64 = parts[1].parse().ok()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    let alt = parts.get(2).and_then(|a| a.parse().ok());
    Some((lat, lon, alt))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOPRO: &str = r#"{
      "streams": [
        {"index":0,"codec_type":"video","codec_name":"hevc","width":3840,"height":2160,
         "r_frame_rate":"60000/1001","avg_frame_rate":"60000/1001","nb_frames":"3598",
         "tags":{"creation_time":"2027-07-14T03:21:09.000000Z","handler_name":"GoPro H.265"}},
        {"index":1,"codec_type":"audio","codec_name":"aac","tags":{"handler_name":"GoPro AAC"}},
        {"index":3,"codec_type":"data","codec_tag_string":"gpmd","tags":{"handler_name":"GoPro MET"}}
      ],
      "format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"60.027","size":"1073741824",
        "bit_rate":"143000000","tags":{"creation_time":"2027-07-14T03:21:09.000000Z","firmware":"H22.01.02.32.00"}}
    }"#;

    const IPHONE: &str = r#"{
      "streams": [
        {"index":0,"codec_type":"video","codec_name":"hevc","width":1920,"height":1080,
         "r_frame_rate":"30/1","avg_frame_rate":"30/1",
         "side_data_list":[{"side_data_type":"Display Matrix","rotation":-90}],"tags":{}}
      ],
      "format":{"format_name":"mov,mp4,m4a,3gp,3g2,mj2","duration":"12.5","size":"100",
        "tags":{"com.apple.quicktime.make":"Apple","com.apple.quicktime.model":"iPhone 15 Pro",
                "com.apple.quicktime.creationdate":"2027-07-14T11:21:09+0800",
                "com.apple.quicktime.location.ISO6709":"-08.6705+115.2126+003.100/"}}
    }"#;

    #[test]
    fn summarizes_gopro_footage() {
        let s = summarize(GOPRO).unwrap();
        assert_eq!(s.video_codec.as_deref(), Some("hevc"));
        assert_eq!((s.width, s.height), (Some(3840), Some(2160)));
        assert_eq!((s.fps_num, s.fps_den), (Some(60000), Some(1001)));
        assert_eq!(s.duration_s, Some(60.027));
        assert!(s.has_gpmf);
        assert_eq!(s.camera_make.as_deref(), Some("GoPro"));
        assert_eq!(
            s.camera_model.as_deref(),
            Some("HERO11 (firmware H22.01.02.32.00)")
        );
        assert_eq!(s.recorded_at.as_deref(), Some("2027-07-14T03:21:09.000Z"));
        assert_eq!(s.gps_latitude, None);
        assert_eq!(s.data_streams, vec![(3, "GoPro MET".to_string())]);
    }

    #[test]
    fn summarizes_rotated_iphone_footage_with_location() {
        let s = summarize(IPHONE).unwrap();
        assert_eq!((s.width, s.height), (Some(1080), Some(1920)));
        assert_eq!(s.rotation, Some(-90));
        assert_eq!(s.camera_make.as_deref(), Some("Apple"));
        assert_eq!(s.camera_model.as_deref(), Some("iPhone 15 Pro"));
        assert_eq!(s.recorded_at.as_deref(), Some("2027-07-14T03:21:09.000Z"));
        assert_eq!(s.gps_latitude, Some(-8.6705));
        assert_eq!(s.gps_longitude, Some(115.2126));
        assert_eq!(s.gps_altitude_m, Some(3.1));
        assert!(!s.has_gpmf);
    }

    #[test]
    fn tolerates_minimal_output_and_placeholder_dates() {
        let s = summarize(r#"{"format":{"tags":{"creation_time":"1904-01-01T00:00:00.000000Z"}}}"#)
            .unwrap();
        assert_eq!(s, ProbeSummary::default());
        assert!(summarize("nope").is_err());
    }

    #[test]
    fn iso6709_variants() {
        assert_eq!(
            parse_iso6709("+22.3193+114.1694/"),
            Some((22.3193, 114.1694, None))
        );
        assert_eq!(
            parse_iso6709("+22.3193+114.1694+010.000/"),
            Some((22.3193, 114.1694, Some(10.0)))
        );
        assert_eq!(parse_iso6709("+99+10/"), None);
        assert_eq!(parse_iso6709("garbage"), None);
    }
}
