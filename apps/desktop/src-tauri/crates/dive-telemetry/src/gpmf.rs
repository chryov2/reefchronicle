//! GoPro GPMF (General Purpose Metadata Format) parser.
//!
//! GPMF is a KLV stream stored in the MP4 `gpmd` data track. `extract_gpmf_from_mp4` dumps
//! that track with FFmpeg (packets concatenated, each one a `DEVC` container, roughly one per
//! second) and `parse_gpmf` turns it into surface GPS fixes. GoPro cameras record **no depth**
//! and `TMPC` is the camera's own temperature, which is kept separate from water temperature.

use std::path::Path;
use std::process::{Command, Stdio};

use chrono::{DateTime, NaiveDate, TimeZone, Utc};

use crate::types::{TelemetryError, TelemetrySample, TelemetrySource, TelemetryStream};

const FORMAT: &str = "GPMF";

#[derive(Debug, Clone, Copy)]
struct Klv<'a> {
    key: [u8; 4],
    type_char: u8,
    struct_size: u8,
    repeat: u16,
    payload: &'a [u8],
}

impl Klv<'_> {
    fn key_str(&self) -> &str {
        std::str::from_utf8(&self.key).unwrap_or("????")
    }
    fn is_nested(&self) -> bool {
        self.type_char == 0
    }
}

/// Iterates KLV items in `buf`, stopping (not panicking) at the first malformed item.
fn iter_klv(buf: &[u8]) -> Vec<Klv<'_>> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let key = [buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]];
        if !key
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b' ' || *b == b'_')
        {
            break;
        }
        let type_char = buf[pos + 4];
        let struct_size = buf[pos + 5];
        let repeat = u16::from_be_bytes([buf[pos + 6], buf[pos + 7]]);
        let len = struct_size as usize * repeat as usize;
        let padded = len.div_ceil(4) * 4;
        let start = pos + 8;
        if start + len > buf.len() {
            break;
        }
        out.push(Klv {
            key,
            type_char,
            struct_size,
            repeat,
            payload: &buf[start..start + len],
        });
        pos = start + padded;
    }
    out
}

/// Returns true when the bytes start with a top-level GPMF container.
pub fn looks_like_gpmf(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && (&bytes[0..4] == b"DEVC" || &bytes[0..4] == b"STRM")
}

fn type_width(c: u8) -> Option<usize> {
    Some(match c {
        b'b' | b'B' | b'c' => 1,
        b's' | b'S' => 2,
        b'l' | b'L' | b'f' | b'F' => 4,
        b'd' | b'j' | b'J' | b'q' | b'Q' => 8,
        b'U' => 16,
        b'G' => 16,
        _ => return None,
    })
}

fn read_scalar(c: u8, b: &[u8]) -> Option<f64> {
    Some(match c {
        b'b' => b[0] as i8 as f64,
        b'B' => b[0] as f64,
        b's' => i16::from_be_bytes([b[0], b[1]]) as f64,
        b'S' => u16::from_be_bytes([b[0], b[1]]) as f64,
        b'l' => i32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        b'L' => u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        b'f' => f32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64,
        b'd' => f64::from_be_bytes(b[..8].try_into().ok()?),
        b'j' => i64::from_be_bytes(b[..8].try_into().ok()?) as f64,
        b'J' => u64::from_be_bytes(b[..8].try_into().ok()?) as f64,
        b'q' => i32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64 / 65536.0,
        b'Q' => i64::from_be_bytes(b[..8].try_into().ok()?) as f64 / 4_294_967_296.0,
        _ => return None,
    })
}

/// Decodes a numeric KLV into rows of `f64` (one row per repeat). Complex `?` types use the
/// `TYPE` string of the enclosing stream.
fn decode_numeric(klv: &Klv<'_>, complex_type: Option<&str>) -> Vec<Vec<f64>> {
    let element_types: Vec<u8> = if klv.type_char == b'?' {
        match complex_type {
            Some(t) => t.bytes().collect(),
            None => return Vec::new(),
        }
    } else {
        match type_width(klv.type_char) {
            Some(w)
                if w > 0
                    && klv.type_char != b'U'
                    && klv.type_char != b'G'
                    && klv.type_char != b'c' =>
            {
                let n = klv.struct_size as usize / w;
                vec![klv.type_char; n.max(1)]
            }
            _ => return Vec::new(),
        }
    };
    let row_size: usize = element_types
        .iter()
        .map(|c| type_width(*c).unwrap_or(0))
        .sum();
    if row_size == 0 || row_size > klv.struct_size as usize {
        return Vec::new();
    }
    let mut rows = Vec::with_capacity(klv.repeat as usize);
    for r in 0..klv.repeat as usize {
        let base = r * klv.struct_size as usize;
        let mut row = Vec::with_capacity(element_types.len());
        let mut off = base;
        for c in &element_types {
            let w = type_width(*c).unwrap_or(0);
            if off + w > klv.payload.len() {
                break;
            }
            match read_scalar(*c, &klv.payload[off..off + w]) {
                Some(v) => row.push(v),
                None => row.push(f64::NAN),
            }
            off += w;
        }
        rows.push(row);
    }
    rows
}

fn decode_string(klv: &Klv<'_>) -> String {
    let end = klv
        .payload
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(klv.payload.len());
    String::from_utf8_lossy(&klv.payload[..end])
        .trim()
        .to_string()
}

/// Parses GoPro's `U` type: `yymmddhhmmss.sss` (UTC).
fn parse_gpsu(payload: &[u8]) -> Option<DateTime<Utc>> {
    let s = std::str::from_utf8(payload).ok()?.trim_end_matches('\0');
    if s.len() < 12 {
        return None;
    }
    let num = |a: usize, b: usize| s.get(a..b)?.parse::<u32>().ok();
    let yy = num(0, 2)?;
    let mm = num(2, 4)?;
    let dd = num(4, 6)?;
    let hh = num(6, 8)?;
    let mi = num(8, 10)?;
    let ss = num(10, 12)?;
    let millis = s
        .get(13..)
        .and_then(|f| f.chars().take(3).collect::<String>().parse::<u32>().ok())
        .unwrap_or(0);
    let date = NaiveDate::from_ymd_opt(2000 + yy as i32, mm, dd)?;
    let dt = date.and_hms_milli_opt(hh, mi, ss, millis)?;
    Some(Utc.from_utc_datetime(&dt))
}

#[derive(Debug, Default)]
struct Payload {
    time: Option<DateTime<Utc>>,
    /// `(lat, lon, abs time if per-sample)`
    fixes: Vec<(f64, f64, Option<DateTime<Utc>>)>,
    fix_quality: Option<u32>,
    dop: Option<f64>,
    camera_temp_c: Option<f64>,
    stream_names: Vec<String>,
}

pub fn parse_gpmf(bytes: &[u8]) -> Result<TelemetryStream, TelemetryError> {
    if !looks_like_gpmf(bytes) {
        return Err(TelemetryError::invalid(
            FORMAT,
            "no DEVC/STRM container at start",
        ));
    }
    let mut stream = TelemetryStream::new(TelemetrySource::Gpmf);
    let mut payloads: Vec<Payload> = Vec::new();
    let mut device_name: Option<String> = None;

    let top = iter_klv(bytes);
    if top.is_empty() {
        return Err(TelemetryError::invalid(FORMAT, "malformed KLV header"));
    }
    for devc in &top {
        let streams: Vec<Klv<'_>> = if devc.key_str() == "DEVC" && devc.is_nested() {
            iter_klv(devc.payload)
        } else if devc.key_str() == "STRM" {
            vec![*devc]
        } else {
            continue;
        };
        let mut payload = Payload::default();
        for item in &streams {
            match item.key_str() {
                "DVNM" if device_name.is_none() => device_name = Some(decode_string(item)),
                "STRM" if item.is_nested() => parse_stream(item, &mut payload),
                _ => {}
            }
        }
        payloads.push(payload);
    }
    stream.device_make = Some("GoPro".into());
    stream.device_model = device_name;

    let any_time = payloads
        .iter()
        .any(|p| p.time.is_some() || p.fixes.iter().any(|f| f.2.is_some()));
    if !any_time && payloads.iter().any(|p| !p.fixes.is_empty()) {
        stream
            .warnings
            .push("no GPSU timestamps; sample times assume one DEVC payload per second".into());
    }

    // Assign absolute/relative times.
    let mut points: Vec<(f64, Option<DateTime<Utc>>, f64, f64)> = Vec::new(); // (rel_t, abs, lat, lon)
    let mut temps: Vec<(f64, Option<DateTime<Utc>>, f64)> = Vec::new();
    let mut origin: Option<DateTime<Utc>> = None;
    let mut no_fix = 0usize;
    let mut low_precision = 0usize;
    let n_payloads = payloads.len();
    for (i, p) in payloads.iter().enumerate() {
        let next_time = payloads
            .get(i + 1)
            .and_then(|n| n.time)
            .or_else(|| p.time.map(|t| t + chrono::Duration::seconds(1)));
        if p.fix_quality == Some(0) && !p.fixes.is_empty() {
            no_fix += p.fixes.len();
        }
        if p.dop.is_some_and(|d| d > 10.0) {
            low_precision += 1;
        }
        let n = p.fixes.len().max(1) as f64;
        for (j, (lat, lon, abs)) in p.fixes.iter().enumerate() {
            if p.fix_quality == Some(0) {
                continue;
            }
            let abs_time = abs.or_else(|| {
                let start = p.time?;
                let end = next_time?;
                let span = (end - start).num_milliseconds() as f64 / 1000.0;
                let frac = j as f64 / n;
                Some(start + chrono::Duration::milliseconds((span * frac * 1000.0) as i64))
            });
            let rel = match abs_time {
                Some(t) => {
                    let o = *origin.get_or_insert(t);
                    (t - o).num_milliseconds() as f64 / 1000.0
                }
                None => i as f64 + j as f64 / n,
            };
            points.push((rel, abs_time, *lat, *lon));
        }
        if let Some(tc) = p.camera_temp_c {
            let rel = match p.time {
                Some(t) => {
                    let o = *origin.get_or_insert(t);
                    (t - o).num_milliseconds() as f64 / 1000.0
                }
                None => i as f64,
            };
            temps.push((rel, p.time, tc));
        }
        let _ = n_payloads;
    }
    if no_fix > 0 {
        stream.warnings.push(format!(
            "{no_fix} GPS samples without a fix (GPSF=0) were dropped"
        ));
    }
    if low_precision > 0 {
        stream.warnings.push(format!(
            "{low_precision} payloads have GPS DOP above 10 (low precision)"
        ));
    }
    if !temps.is_empty() {
        stream.warnings.push(
            "TMPC is the camera's internal temperature, not water temperature; stored as camera_temp_c".into(),
        );
    }

    for (rel, _, lat, lon) in &points {
        let mut s = TelemetrySample::at(*rel);
        s.lat = Some(*lat);
        s.lon = Some(*lon);
        stream.samples.push(s);
    }
    for (rel, _, tc) in &temps {
        let mut s = TelemetrySample::at(*rel);
        s.camera_temp_c = Some(*tc);
        stream.samples.push(s);
    }
    stream.started_at = origin;
    stream.normalize();
    if stream.samples.is_empty() {
        return Err(TelemetryError::Empty);
    }
    Ok(stream)
}

fn parse_stream(strm: &Klv<'_>, payload: &mut Payload) {
    let items = iter_klv(strm.payload);
    let mut scale: Vec<f64> = Vec::new();
    let mut complex_type: Option<String> = None;
    let mut gps5: Option<Klv<'_>> = None;
    let mut gps9: Option<Klv<'_>> = None;
    for item in &items {
        match item.key_str() {
            "STNM" => payload.stream_names.push(decode_string(item)),
            "SCAL" => {
                scale = decode_numeric(item, None).into_iter().flatten().collect();
            }
            "TYPE" => complex_type = Some(decode_string(item)),
            "GPSU" => payload.time = payload.time.or_else(|| parse_gpsu(item.payload)),
            "GPSF" => {
                payload.fix_quality = decode_numeric(item, None)
                    .first()
                    .and_then(|r| r.first())
                    .map(|v| *v as u32);
            }
            "GPSP" => {
                payload.dop = decode_numeric(item, None)
                    .first()
                    .and_then(|r| r.first())
                    .map(|v| *v / 100.0);
            }
            "TMPC" => {
                payload.camera_temp_c = decode_numeric(item, None)
                    .first()
                    .and_then(|r| r.first())
                    .copied()
                    .filter(|v| v.is_finite());
            }
            "GPS5" => gps5 = Some(*item),
            "GPS9" => gps9 = Some(*item),
            _ => {}
        }
    }
    let scaled = |row: &[f64], idx: usize| -> Option<f64> {
        let v = *row.get(idx)?;
        let s = scale.get(idx).copied().unwrap_or(1.0);
        if s == 0.0 || !v.is_finite() {
            None
        } else {
            Some(v / s)
        }
    };
    if let Some(k) = gps9 {
        for row in decode_numeric(&k, complex_type.as_deref()) {
            let (Some(lat), Some(lon)) = (scaled(&row, 0), scaled(&row, 1)) else {
                continue;
            };
            let abs = match (row.get(5), row.get(6)) {
                (Some(days), Some(ms)) if days.is_finite() && ms.is_finite() => {
                    let days = scaled(&row, 5).unwrap_or(*days);
                    let ms = scaled(&row, 6).unwrap_or(*ms);
                    NaiveDate::from_ymd_opt(2000, 1, 1)
                        .and_then(|d| d.checked_add_signed(chrono::Duration::days(days as i64)))
                        .and_then(|d| d.and_hms_opt(0, 0, 0))
                        .map(|dt| {
                            Utc.from_utc_datetime(&dt) + chrono::Duration::milliseconds(ms as i64)
                        })
                }
                _ => None,
            };
            if let Some(fix) = row.get(8)
                && fix.is_finite()
                && payload.fix_quality.is_none()
            {
                payload.fix_quality = Some(*fix as u32);
            }
            if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
                payload.fixes.push((lat, lon, abs));
            }
        }
    } else if let Some(k) = gps5 {
        for row in decode_numeric(&k, None) {
            let (Some(lat), Some(lon)) = (scaled(&row, 0), scaled(&row, 1)) else {
                continue;
            };
            if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon) {
                payload.fixes.push((lat, lon, None));
            }
        }
    }
}

/// Extracts the raw `gpmd` track from an MP4/MOV using FFmpeg. Returns `Ok(None)` when the
/// file has no GPMF track. `ffmpeg` is the ffmpeg binary; `ffprobe` is looked up next to it
/// and falls back to `ffprobe` on PATH.
pub fn extract_gpmf_from_mp4(
    ffmpeg: &Path,
    video: &Path,
) -> Result<Option<Vec<u8>>, TelemetryError> {
    let Some(index) = find_gpmd_stream_index(ffmpeg, video)? else {
        return Ok(None);
    };
    let output = Command::new(ffmpeg)
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(video)
        .args([
            "-map",
            &format!("0:{index}"),
            "-c",
            "copy",
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()?;
    if !output.status.success() {
        return Err(TelemetryError::invalid(
            FORMAT,
            format!(
                "ffmpeg failed to extract the gpmd stream: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    if output.stdout.is_empty() {
        return Ok(None);
    }
    Ok(Some(output.stdout))
}

fn find_gpmd_stream_index(ffmpeg: &Path, video: &Path) -> Result<Option<usize>, TelemetryError> {
    let ffprobe = ffmpeg
        .parent()
        .map(|dir| {
            dir.join(if cfg!(windows) {
                "ffprobe.exe"
            } else {
                "ffprobe"
            })
        })
        .filter(|p| p.exists())
        .unwrap_or_else(|| Path::new("ffprobe").to_path_buf());
    let output = Command::new(&ffprobe)
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=index,codec_tag_string,codec_type,codec_name",
            "-of",
            "json",
        ])
        .arg(video)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(TelemetryError::invalid(
            FORMAT,
            format!(
                "ffprobe failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| TelemetryError::invalid(FORMAT, format!("ffprobe output: {e}")))?;
    let Some(streams) = json.get("streams").and_then(|s| s.as_array()) else {
        return Ok(None);
    };
    for s in streams {
        let tag = s
            .get("codec_tag_string")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let kind = s.get("codec_type").and_then(|v| v.as_str()).unwrap_or("");
        if tag == "gpmd"
            && kind == "data"
            && let Some(idx) = s.get("index").and_then(|v| v.as_u64())
        {
            return Ok(Some(idx as usize));
        }
    }
    Ok(None)
}

/// Builders for GPMF fixtures (tests and documentation).
#[cfg(any(test, feature = "fixtures"))]
pub mod encoder {
    pub fn klv(
        key: &[u8; 4],
        type_char: u8,
        struct_size: u8,
        repeat: u16,
        payload: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len() + 3);
        out.extend_from_slice(key);
        out.push(type_char);
        out.push(struct_size);
        out.extend_from_slice(&repeat.to_be_bytes());
        out.extend_from_slice(payload);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out
    }

    pub fn nested(key: &[u8; 4], children: &[Vec<u8>]) -> Vec<u8> {
        let body: Vec<u8> = children.concat();
        klv(key, 0, 1, body.len() as u16, &body)
    }

    pub fn string(key: &[u8; 4], s: &str) -> Vec<u8> {
        klv(key, b'c', 1, s.len() as u16, s.as_bytes())
    }

    pub fn i32s(key: &[u8; 4], values: &[i32]) -> Vec<u8> {
        let payload: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
        klv(key, b'l', 4, values.len() as u16, &payload)
    }

    pub fn f32s(key: &[u8; 4], values: &[f32]) -> Vec<u8> {
        let payload: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
        klv(key, b'f', 4, values.len() as u16, &payload)
    }

    pub fn u16s(key: &[u8; 4], values: &[u16]) -> Vec<u8> {
        let payload: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();
        klv(key, b'S', 2, values.len() as u16, &payload)
    }

    /// GPS5 rows (lat, lon, alt, speed2d, speed3d) already in raw scaled integers.
    pub fn gps5(rows: &[[i32; 5]]) -> Vec<u8> {
        let payload: Vec<u8> = rows
            .iter()
            .flatten()
            .flat_map(|v| v.to_be_bytes())
            .collect();
        klv(b"GPS5", b'l', 20, rows.len() as u16, &payload)
    }

    pub fn gpsu(text: &str) -> Vec<u8> {
        let mut bytes = text.as_bytes().to_vec();
        bytes.resize(16, 0);
        klv(b"GPSU", b'U', 16, 1, &bytes)
    }

    /// A DEVC payload with one GPS5 stream (`fix` = GPSF, `dop` = GPSP*100) and a TMPC stream.
    pub fn devc_gps5(
        time: Option<&str>,
        fix: u32,
        dop: u16,
        rows: &[[i32; 5]],
        camera_temp: f32,
    ) -> Vec<u8> {
        let mut gps_children = vec![
            string(b"STNM", "GPS (Lat., Long., Alt., 2D speed, 3D speed)"),
            i32s(b"SCAL", &[10_000_000, 10_000_000, 1000, 1000, 100]),
            klv(b"GPSF", b'L', 4, 1, &fix.to_be_bytes()),
            u16s(b"GPSP", &[dop]),
        ];
        if let Some(t) = time {
            gps_children.push(gpsu(t));
        }
        gps_children.push(gps5(rows));
        let temp_children = vec![
            string(b"STNM", "Camera temperature"),
            f32s(b"TMPC", &[camera_temp]),
        ];
        nested(
            b"DEVC",
            &[
                klv(b"DVID", b'L', 4, 1, &1u32.to_be_bytes()),
                string(b"DVNM", "HERO12 Black"),
                nested(b"STRM", &gps_children),
                nested(b"STRM", &temp_children),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::encoder::*;
    use super::*;

    const LAT: i32 = -80_123_456; // -8.0123456°
    const LON: i32 = 1_151_234_567; // 115.1234567°

    fn fixture() -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(devc_gps5(
            Some("270714093000.000"),
            3,
            150,
            &[[LAT, LON, 0, 0, 0], [LAT + 100, LON + 100, 0, 0, 0]],
            41.5,
        ));
        out.extend(devc_gps5(
            Some("270714093001.000"),
            3,
            150,
            &[
                [LAT + 200, LON + 200, 0, 0, 0],
                [LAT + 300, LON + 300, 0, 0, 0],
            ],
            42.0,
        ));
        out.extend(devc_gps5(
            Some("270714093002.000"),
            0,
            9999,
            &[[0, 0, 0, 0, 0]],
            42.5,
        ));
        out
    }

    #[test]
    fn parses_gps5_payloads_with_scaling_and_time() {
        let s = parse_gpmf(&fixture()).unwrap();
        assert_eq!(s.source, TelemetrySource::Gpmf);
        assert_eq!(s.device_make.as_deref(), Some("GoPro"));
        assert_eq!(s.device_model.as_deref(), Some("HERO12 Black"));
        assert_eq!(
            s.started_at.unwrap().to_rfc3339(),
            "2027-07-14T09:30:00+00:00"
        );
        let fixes = s.gps_track();
        assert_eq!(fixes.len(), 4, "{fixes:?}");
        assert!((fixes[0].1 - -8.0123456).abs() < 1e-7);
        assert!((fixes[0].2 - 115.1234567).abs() < 1e-7);
        assert_eq!(fixes[0].0, 0.0);
        assert_eq!(fixes[1].0, 0.5);
        assert_eq!(fixes[2].0, 1.0);
        assert!(s.warnings.iter().any(|w| w.contains("GPSF=0")));
        assert!(s.warnings.iter().any(|w| w.contains("DOP")));
        // Camera temperature is separate from water temperature.
        assert!(s.samples.iter().all(|x| x.temp_c.is_none()));
        let temps: Vec<f64> = s.samples.iter().filter_map(|x| x.camera_temp_c).collect();
        assert_eq!(temps, vec![41.5, 42.0, 42.5]);
        assert!(s.samples.iter().all(|x| x.depth_m.is_none()));
        assert!((s.surface_position().unwrap().0 - -8.0123).abs() < 1e-3);
    }

    #[test]
    fn missing_gpsu_falls_back_to_payload_index() {
        let bytes = devc_gps5(None, 3, 100, &[[LAT, LON, 0, 0, 0]], 40.0);
        let s = parse_gpmf(&bytes).unwrap();
        assert_eq!(s.started_at, None);
        assert_eq!(s.gps_track()[0].0, 0.0);
        assert!(s.warnings.iter().any(|w| w.contains("GPSU")));
    }

    #[test]
    fn gps9_complex_type_is_decoded() {
        // GPS9: lat, lon, alt, 2D, 3D, days since 2000, ms since midnight, DOP, fix
        let days: i32 = 10_056; // 2027-07-14
        let ms: i32 = 9 * 3_600_000 + 30 * 60_000;
        let mut row: Vec<u8> = Vec::new();
        for v in [LAT, LON, 0, 0, 0, days, ms] {
            row.extend_from_slice(&v.to_be_bytes());
        }
        row.extend_from_slice(&150u16.to_be_bytes());
        row.extend_from_slice(&3u16.to_be_bytes());
        let gps9 = klv(b"GPS9", b'?', row.len() as u8, 1, &row);
        let strm = nested(
            b"STRM",
            &[
                string(b"TYPE", "lllllllSS"),
                i32s(
                    b"SCAL",
                    &[10_000_000, 10_000_000, 1000, 1000, 100, 1, 1, 100, 1],
                ),
                gps9,
            ],
        );
        let devc = nested(b"DEVC", &[strm]);
        let s = parse_gpmf(&devc).unwrap();
        let fixes = s.gps_track();
        assert_eq!(fixes.len(), 1);
        assert!((fixes[0].1 - -8.0123456).abs() < 1e-7);
        assert_eq!(
            s.started_at.unwrap().to_rfc3339(),
            "2027-07-14T09:30:00+00:00"
        );
    }

    #[test]
    fn malformed_and_empty_input_is_an_error_not_a_panic() {
        assert!(matches!(
            parse_gpmf(b"RIFF"),
            Err(TelemetryError::InvalidFormat { .. })
        ));
        let bytes = fixture();
        for cut in 0..bytes.len() {
            let _ = parse_gpmf(&bytes[..cut]);
        }
        // A device container without GPS streams has no samples.
        let devc = nested(b"DEVC", &[string(b"DVNM", "HERO")]);
        assert!(matches!(parse_gpmf(&devc), Err(TelemetryError::Empty)));
        // Bogus repeat count larger than the buffer.
        let mut bad = b"DEVC".to_vec();
        bad.extend_from_slice(&[0, 1, 0xFF, 0xFF]);
        assert!(parse_gpmf(&bad).is_err());
    }

    #[test]
    fn gpsu_parsing() {
        assert_eq!(
            parse_gpsu(b"270714093000.250").unwrap().to_rfc3339(),
            "2027-07-14T09:30:00.250+00:00"
        );
        assert!(parse_gpsu(b"garbage").is_none());
        assert!(parse_gpsu(b"271399999999.000").is_none());
    }

    #[test]
    fn extract_from_video_without_gpmf_returns_none() {
        let Some(ffmpeg) = find_ffmpeg() else {
            eprintln!("ffmpeg not found; skipping");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("plain.mp4");
        let status = Command::new(&ffmpeg)
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "lavfi",
                "-i",
                "color=c=blue:s=64x64:d=1",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(&video)
            .status()
            .unwrap();
        assert!(status.success());
        let got = extract_gpmf_from_mp4(&ffmpeg, &video).unwrap();
        assert!(got.is_none());
        assert!(extract_gpmf_from_mp4(&ffmpeg, &dir.path().join("missing.mp4")).is_err());
    }

    /// FFmpeg cannot mux a synthetic `gpmd` track, so the positive path needs real footage:
    /// `REEFCHRONICLE_GOPRO_SAMPLE=/path/to/GX010001.MP4 cargo test -- --ignored`.
    #[test]
    #[ignore = "needs a real GoPro file in REEFCHRONICLE_GOPRO_SAMPLE"]
    fn extract_from_real_gopro_file() {
        let sample =
            std::env::var("REEFCHRONICLE_GOPRO_SAMPLE").expect("REEFCHRONICLE_GOPRO_SAMPLE");
        let ffmpeg = find_ffmpeg().expect("ffmpeg on PATH");
        let bytes = extract_gpmf_from_mp4(&ffmpeg, Path::new(&sample))
            .unwrap()
            .expect("file has a gpmd track");
        let s = parse_gpmf(&bytes).unwrap();
        eprintln!(
            "{} fixes, started {:?}, surface {:?}, warnings {:?}",
            s.gps_track().len(),
            s.started_at,
            s.surface_position(),
            s.warnings
        );
        assert!(!s.samples.is_empty());
    }

    fn find_ffmpeg() -> Option<std::path::PathBuf> {
        if let Ok(p) = std::env::var("REEFCHRONICLE_FFMPEG") {
            return Some(p.into());
        }
        let path = std::env::var_os("PATH")?;
        std::env::split_paths(&path)
            .map(|d| d.join("ffmpeg"))
            .find(|p| p.exists())
    }
}
