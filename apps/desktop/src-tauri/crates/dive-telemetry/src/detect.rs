//! Format detection and the `parse_any` convenience entry point.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::csv_import::{looks_like_csv, parse_csv};
use crate::fit::{looks_like_fit, parse_fit};
use crate::gpmf::{looks_like_gpmf, parse_gpmf};
use crate::types::{TelemetryError, TelemetryStream};
use crate::uddf::{looks_like_uddf, parse_uddf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TelemetryFormat {
    Fit,
    Uddf,
    Csv,
    Gpmf,
}

/// Detects the telemetry format from content first, then from the file extension.
pub fn detect_format(bytes: &[u8], file_name: &str) -> Option<TelemetryFormat> {
    if looks_like_fit(bytes) {
        return Some(TelemetryFormat::Fit);
    }
    if looks_like_gpmf(bytes) {
        return Some(TelemetryFormat::Gpmf);
    }
    let text = text_prefix(bytes);
    if let Some(text) = &text
        && looks_like_uddf(text)
    {
        return Some(TelemetryFormat::Uddf);
    }
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "fit" => return Some(TelemetryFormat::Fit),
        "uddf" | "xml" => return Some(TelemetryFormat::Uddf),
        "gpmf" | "gpmd" => return Some(TelemetryFormat::Gpmf),
        _ => {}
    }
    if let Some(text) = &text
        && (ext == "csv" || ext == "txt" || ext == "tsv" || ext.is_empty())
        && looks_like_csv(text)
    {
        return Some(TelemetryFormat::Csv);
    }
    None
}

/// Detects the format and parses accordingly.
pub fn parse_any(bytes: &[u8], file_name: &str) -> Result<TelemetryStream, TelemetryError> {
    match detect_format(bytes, file_name).ok_or(TelemetryError::UnknownFormat)? {
        TelemetryFormat::Fit => parse_fit(bytes),
        TelemetryFormat::Gpmf => parse_gpmf(bytes),
        TelemetryFormat::Uddf => parse_uddf(&as_text(bytes)?),
        TelemetryFormat::Csv => parse_csv(&as_text(bytes)?),
    }
}

fn text_prefix(bytes: &[u8]) -> Option<String> {
    let head = &bytes[..bytes.len().min(16 * 1024)];
    let text = String::from_utf8_lossy(head);
    // Binary files produce replacement characters or control bytes.
    let control = text
        .chars()
        .filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        .count();
    (control == 0).then(|| text.into_owned())
}

fn as_text(bytes: &[u8]) -> Result<String, TelemetryError> {
    String::from_utf8(bytes.to_vec())
        .map_err(|_| TelemetryError::invalid("text", "file is not valid UTF-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_by_content_and_extension() {
        let mut fit = vec![14u8, 0x20, 0, 0, 0, 0, 0, 0];
        fit.extend_from_slice(b".FIT");
        assert_eq!(detect_format(&fit, "dive.bin"), Some(TelemetryFormat::Fit));
        assert_eq!(
            detect_format(b"DEVC\0\x01\0\x08", "x"),
            Some(TelemetryFormat::Gpmf)
        );
        assert_eq!(
            detect_format(b"<uddf version='3.2'></uddf>", "a.txt"),
            Some(TelemetryFormat::Uddf)
        );
        assert_eq!(
            detect_format(b"time (s),depth (m)\n0,1\n", "log.csv"),
            Some(TelemetryFormat::Csv)
        );
        assert_eq!(
            detect_format(b"time (s),depth (m)\n0,1\n", "log"),
            Some(TelemetryFormat::Csv)
        );
        assert_eq!(detect_format(b"name,age\n", "people.csv"), None);
        assert_eq!(detect_format(b"", "dive.fit"), Some(TelemetryFormat::Fit));
        assert_eq!(detect_format(b"", "dive.uddf"), Some(TelemetryFormat::Uddf));
        assert_eq!(
            detect_format(&[0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9], "blob"),
            None
        );
    }

    #[test]
    fn parse_any_routes_and_reports_unknown() {
        assert!(matches!(
            parse_any(b"\x00\x01\x02", "x.dat"),
            Err(TelemetryError::UnknownFormat)
        ));
        let csv = b"Time (s),Depth (m)\n0,0\n5,3\n";
        let s = parse_any(csv, "dive.csv").unwrap();
        assert_eq!(s.samples.len(), 2);
        // Declared .fit but empty content is an invalid FIT, not a panic.
        assert!(parse_any(b"", "dive.fit").is_err());
        assert!(parse_any(&[0xFF, 0xFE, b'<'], "x.uddf").is_err());
    }

    #[test]
    fn format_serializes_screaming_snake() {
        assert_eq!(
            serde_json::to_string(&TelemetryFormat::Gpmf).unwrap(),
            "\"GPMF\""
        );
    }
}
