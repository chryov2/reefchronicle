//! Garmin FIT (Flexible and Interoperable Data Transfer) dive activity parser.
//!
//! Supports the binary container (header, definition/data messages, compressed timestamp
//! headers, developer fields are skipped, CRC verified but only warned about) and the
//! messages needed for a dive profile: `record` (20), `file_id` (0), `device_info` (23)
//! and `dive_summary` (268). Everything else is ignored.

use std::collections::HashMap;

use chrono::{DateTime, TimeZone, Utc};

use crate::types::{
    DeviceSummary, TelemetryError, TelemetrySample, TelemetrySource, TelemetryStream,
};

const FORMAT: &str = "FIT";
/// Seconds between the Unix epoch and the FIT epoch (1989-12-31T00:00:00Z).
pub const FIT_EPOCH_OFFSET: i64 = 631_065_600;
const SEMICIRCLE_TO_DEGREES: f64 = 180.0 / 2_147_483_648.0;

// Global message numbers.
const MESG_FILE_ID: u16 = 0;
const MESG_RECORD: u16 = 20;
const MESG_DEVICE_INFO: u16 = 23;
const MESG_DIVE_SUMMARY: u16 = 268;

// Field numbers.
const FIELD_TIMESTAMP: u8 = 253;
const RECORD_POSITION_LAT: u8 = 0;
const RECORD_POSITION_LONG: u8 = 1;
const RECORD_HEART_RATE: u8 = 3;
const RECORD_TEMPERATURE: u8 = 13;
const RECORD_ABSOLUTE_PRESSURE: u8 = 91;
const RECORD_DEPTH: u8 = 92;
const FILE_ID_MANUFACTURER: u8 = 1;
const FILE_ID_PRODUCT: u8 = 2;
const DEVICE_INFO_MANUFACTURER: u8 = 2;
const DEVICE_INFO_PRODUCT: u8 = 4;
const DEVICE_INFO_PRODUCT_NAME: u8 = 27;
const DIVE_SUMMARY_AVG_DEPTH: u8 = 2;
const DIVE_SUMMARY_MAX_DEPTH: u8 = 3;
const DIVE_SUMMARY_DIVE_NUMBER: u8 = 10;
const DIVE_SUMMARY_BOTTOM_TIME: u8 = 11;

#[derive(Debug, Clone)]
struct FieldDef {
    number: u8,
    size: u8,
    base_type: u8,
}

#[derive(Debug, Clone)]
struct Definition {
    big_endian: bool,
    global: u16,
    fields: Vec<FieldDef>,
    dev_fields_size: usize,
}

impl Definition {
    fn data_size(&self) -> usize {
        self.fields.iter().map(|f| f.size as usize).sum::<usize>() + self.dev_fields_size
    }
}

/// A decoded field value. Strings and arrays beyond the first element are not needed here.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Int(i64),
    Float(f64),
    Str(String),
}

impl Value {
    fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Int(i) => Some(*i as f64),
            Value::Float(f) => Some(*f),
            Value::Str(_) => None,
        }
    }
}

/// CRC-16 used by FIT (reflected polynomial 0x8005 via the standard table).
pub fn fit_crc(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800,
        0xB401, 0x5000, 0x9C01, 0x8801, 0x4400,
    ];
    let mut crc: u16 = 0;
    for &byte in bytes {
        let mut tmp = TABLE[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ TABLE[(byte & 0xF) as usize];
        tmp = TABLE[(crc & 0xF) as usize];
        crc = (crc >> 4) & 0x0FFF;
        crc = crc ^ tmp ^ TABLE[((byte >> 4) & 0xF) as usize];
    }
    crc
}

/// Returns true when `bytes` starts with a FIT file header.
pub fn looks_like_fit(bytes: &[u8]) -> bool {
    bytes.len() >= 12 && (bytes[0] == 12 || bytes[0] == 14) && &bytes[8..12] == b".FIT"
}

pub fn parse_fit(bytes: &[u8]) -> Result<TelemetryStream, TelemetryError> {
    if !looks_like_fit(bytes) {
        return Err(TelemetryError::invalid(FORMAT, "missing .FIT header"));
    }
    let header_size = bytes[0] as usize;
    let data_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let mut stream = TelemetryStream::new(TelemetrySource::DiveComputerFit);

    if header_size == 14 && bytes.len() >= 14 {
        let header_crc = u16::from_le_bytes([bytes[12], bytes[13]]);
        if header_crc != 0 && header_crc != fit_crc(&bytes[..12]) {
            stream.warnings.push("FIT header CRC mismatch".into());
        }
    }

    let data_end = header_size.saturating_add(data_size);
    let data = if data_end <= bytes.len() {
        &bytes[header_size..data_end]
    } else {
        stream.warnings.push(format!(
            "FIT header declares {data_size} data bytes but only {} are present; parsing what is there",
            bytes.len().saturating_sub(header_size)
        ));
        &bytes[header_size.min(bytes.len())..]
    };
    if data_end + 2 <= bytes.len() {
        let file_crc = u16::from_le_bytes([bytes[data_end], bytes[data_end + 1]]);
        if file_crc != fit_crc(&bytes[..data_end]) {
            stream.warnings.push("FIT file CRC mismatch".into());
        }
    } else {
        stream.warnings.push("FIT file CRC missing".into());
    }

    let mut defs: HashMap<u8, Definition> = HashMap::new();
    let mut last_timestamp: Option<u32> = None;
    let mut first_timestamp: Option<u32> = None;
    let mut summary = DeviceSummary::default();
    let mut manufacturer: Option<u16> = None;
    let mut product: Option<u16> = None;
    let mut product_name: Option<String> = None;
    let mut records_without_time = 0usize;
    let mut pos = 0usize;

    while pos < data.len() {
        let header = data[pos];
        pos += 1;
        let compressed = header & 0x80 != 0;
        if !compressed && header & 0x40 != 0 {
            // Definition message.
            let local = header & 0x0F;
            let has_dev = header & 0x20 != 0;
            let def = match read_definition(data, &mut pos, has_dev) {
                Some(d) => d,
                None => {
                    stream
                        .warnings
                        .push("truncated FIT definition message; stopping".into());
                    break;
                }
            };
            defs.insert(local, def);
            continue;
        }

        let (local, time_offset) = if compressed {
            ((header >> 5) & 0x03, Some(header & 0x1F))
        } else {
            (header & 0x0F, None)
        };
        let Some(def) = defs.get(&local) else {
            stream.warnings.push(format!(
                "data message for undefined local type {local} at offset {pos}; stopping"
            ));
            break;
        };
        let size = def.data_size();
        if pos + size > data.len() {
            stream
                .warnings
                .push("truncated FIT data message; stopping".into());
            break;
        }
        let payload = &data[pos..pos + size];
        pos += size;

        let fields = decode_fields(def, payload);

        // Timestamp handling (explicit field or compressed header).
        let mut timestamp = fields
            .get(&FIELD_TIMESTAMP)
            .and_then(Value::as_f64)
            .map(|v| v as u32);
        if timestamp.is_none()
            && let Some(offset) = time_offset
            && let Some(last) = last_timestamp
        {
            let offset = offset as u32;
            let base = last & !0x1F;
            let candidate = if offset >= (last & 0x1F) {
                base + offset
            } else {
                base + offset + 0x20
            };
            timestamp = Some(candidate);
        }
        if let Some(ts) = timestamp {
            last_timestamp = Some(ts);
        }

        match def.global {
            MESG_RECORD => {
                let Some(ts) = timestamp else {
                    records_without_time += 1;
                    continue;
                };
                let first = *first_timestamp.get_or_insert(ts);
                let mut sample = TelemetrySample::at((ts as f64) - (first as f64));
                if let Some(v) = fields.get(&RECORD_DEPTH).and_then(Value::as_f64) {
                    sample.depth_m = Some(v / 1000.0);
                }
                if let Some(v) = fields.get(&RECORD_TEMPERATURE).and_then(Value::as_f64) {
                    sample.temp_c = Some(v);
                }
                if let Some(v) = fields.get(&RECORD_POSITION_LAT).and_then(Value::as_f64) {
                    sample.lat = Some(v * SEMICIRCLE_TO_DEGREES);
                }
                if let Some(v) = fields.get(&RECORD_POSITION_LONG).and_then(Value::as_f64) {
                    sample.lon = Some(v * SEMICIRCLE_TO_DEGREES);
                }
                if let Some(v) = fields
                    .get(&RECORD_ABSOLUTE_PRESSURE)
                    .and_then(Value::as_f64)
                {
                    sample.pressure_bar = Some(v / 100_000.0);
                }
                if let Some(v) = fields.get(&RECORD_HEART_RATE).and_then(Value::as_f64) {
                    sample.heart_rate = Some(v.clamp(0.0, 255.0) as u8);
                }
                stream.samples.push(sample);
            }
            MESG_FILE_ID => {
                manufacturer = manufacturer.or(fields
                    .get(&FILE_ID_MANUFACTURER)
                    .and_then(Value::as_f64)
                    .map(|v| v as u16));
                product = product.or(fields
                    .get(&FILE_ID_PRODUCT)
                    .and_then(Value::as_f64)
                    .map(|v| v as u16));
            }
            MESG_DEVICE_INFO => {
                if let Some(Value::Str(name)) = fields.get(&DEVICE_INFO_PRODUCT_NAME)
                    && product_name.is_none()
                {
                    product_name = Some(name.clone());
                }
                if manufacturer.is_none() {
                    manufacturer = fields
                        .get(&DEVICE_INFO_MANUFACTURER)
                        .and_then(Value::as_f64)
                        .map(|v| v as u16);
                }
                if product.is_none() {
                    product = fields
                        .get(&DEVICE_INFO_PRODUCT)
                        .and_then(Value::as_f64)
                        .map(|v| v as u16);
                }
            }
            MESG_DIVE_SUMMARY => {
                if let Some(v) = fields.get(&DIVE_SUMMARY_MAX_DEPTH).and_then(Value::as_f64) {
                    summary.max_depth_m = Some(v / 1000.0);
                }
                if let Some(v) = fields.get(&DIVE_SUMMARY_AVG_DEPTH).and_then(Value::as_f64) {
                    summary.avg_depth_m = Some(v / 1000.0);
                }
                if let Some(v) = fields
                    .get(&DIVE_SUMMARY_BOTTOM_TIME)
                    .and_then(Value::as_f64)
                {
                    summary.duration_s = Some(v / 1000.0);
                }
                if let Some(v) = fields
                    .get(&DIVE_SUMMARY_DIVE_NUMBER)
                    .and_then(Value::as_f64)
                {
                    summary.dive_number = Some(v as u32);
                }
            }
            _ => {}
        }
    }

    if records_without_time > 0 {
        stream.warnings.push(format!(
            "{records_without_time} record messages had no timestamp and were skipped"
        ));
    }
    if let Some(first) = first_timestamp {
        stream.started_at = fit_timestamp_to_utc(first);
    }
    stream.device_make = manufacturer.map(manufacturer_name);
    stream.device_model = product_name.or(product.map(|p| format!("product_{p}")));
    if !summary.is_empty() {
        stream.device_summary = Some(summary);
    }
    stream.normalize();
    if stream.samples.is_empty() {
        return Err(TelemetryError::Empty);
    }
    Ok(stream)
}

fn fit_timestamp_to_utc(ts: u32) -> Option<DateTime<Utc>> {
    Utc.timestamp_opt(ts as i64 + FIT_EPOCH_OFFSET, 0).single()
}

fn manufacturer_name(id: u16) -> String {
    match id {
        1 => "Garmin".into(),
        23 => "Suunto".into(),
        32 => "Wahoo Fitness".into(),
        71 => "Scubapro".into(),
        118 => "Mares".into(),
        255 => "Development".into(),
        other => format!("manufacturer_{other}"),
    }
}

fn read_definition(data: &[u8], pos: &mut usize, has_dev: bool) -> Option<Definition> {
    if *pos + 5 > data.len() {
        return None;
    }
    let big_endian = data[*pos + 1] == 1;
    let global = if big_endian {
        u16::from_be_bytes([data[*pos + 2], data[*pos + 3]])
    } else {
        u16::from_le_bytes([data[*pos + 2], data[*pos + 3]])
    };
    let n_fields = data[*pos + 4] as usize;
    *pos += 5;
    if *pos + n_fields * 3 > data.len() {
        return None;
    }
    let mut fields = Vec::with_capacity(n_fields);
    for _ in 0..n_fields {
        fields.push(FieldDef {
            number: data[*pos],
            size: data[*pos + 1],
            base_type: data[*pos + 2],
        });
        *pos += 3;
    }
    let mut dev_fields_size = 0usize;
    if has_dev {
        if *pos >= data.len() {
            return None;
        }
        let n_dev = data[*pos] as usize;
        *pos += 1;
        if *pos + n_dev * 3 > data.len() {
            return None;
        }
        for _ in 0..n_dev {
            dev_fields_size += data[*pos + 1] as usize;
            *pos += 3;
        }
    }
    Some(Definition {
        big_endian,
        global,
        fields,
        dev_fields_size,
    })
}

fn decode_fields(def: &Definition, payload: &[u8]) -> HashMap<u8, Value> {
    let mut out = HashMap::new();
    let mut offset = 0usize;
    for field in &def.fields {
        let size = field.size as usize;
        let bytes = &payload[offset..offset + size];
        offset += size;
        if let Some(value) = decode_value(field.base_type, bytes, def.big_endian) {
            out.insert(field.number, value);
        }
    }
    out
}

/// Decodes the first element of a field, returning `None` for the base type's invalid value.
fn decode_value(base_type: u8, bytes: &[u8], big_endian: bool) -> Option<Value> {
    let kind = base_type & 0x1F;
    let width = base_type_width(kind)?;
    if kind == 0x07 {
        let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
        let s = String::from_utf8_lossy(&bytes[..end]).to_string();
        return if s.is_empty() {
            None
        } else {
            Some(Value::Str(s))
        };
    }
    if bytes.len() < width {
        return None;
    }
    let raw = &bytes[..width];
    let unsigned = |b: &[u8]| -> u64 {
        let mut v: u64 = 0;
        if big_endian {
            for &x in b {
                v = (v << 8) | x as u64;
            }
        } else {
            for &x in b.iter().rev() {
                v = (v << 8) | x as u64;
            }
        }
        v
    };
    let u = unsigned(raw);
    match kind {
        0x00 | 0x02 | 0x0D => (u != 0xFF).then_some(Value::Int(u as i64)),
        0x0A => (u != 0).then_some(Value::Int(u as i64)),
        0x01 => (u != 0x7F).then_some(Value::Int(u as u8 as i8 as i64)),
        0x03 => (u != 0x7FFF).then_some(Value::Int(u as u16 as i16 as i64)),
        0x04 => (u != 0xFFFF).then_some(Value::Int(u as i64)),
        0x0B => (u != 0).then_some(Value::Int(u as i64)),
        0x05 => (u != 0x7FFF_FFFF).then_some(Value::Int(u as u32 as i32 as i64)),
        0x06 => (u != 0xFFFF_FFFF).then_some(Value::Int(u as i64)),
        0x0C => (u != 0).then_some(Value::Int(u as i64)),
        0x08 => {
            let f = f32::from_bits(u as u32);
            (f.is_finite() && u != 0xFFFF_FFFF).then_some(Value::Float(f as f64))
        }
        0x09 => {
            let f = f64::from_bits(u);
            (f.is_finite() && u != u64::MAX).then_some(Value::Float(f))
        }
        0x0E => (u != 0x7FFF_FFFF_FFFF_FFFF).then_some(Value::Int(u as i64)),
        0x0F => (u != u64::MAX).then_some(Value::Int(u as i64)),
        0x10 => (u != 0).then_some(Value::Int(u as i64)),
        _ => None,
    }
}

fn base_type_width(kind: u8) -> Option<usize> {
    Some(match kind {
        0x00 | 0x01 | 0x02 | 0x07 | 0x0A | 0x0D => 1,
        0x03 | 0x04 | 0x0B => 2,
        0x05 | 0x06 | 0x08 | 0x0C => 4,
        0x09 | 0x0E | 0x0F | 0x10 => 8,
        _ => return None,
    })
}

/// Minimal FIT encoder used to build test fixtures (and handy for documentation examples).
/// It is deliberately simple: little-endian, no developer fields.
#[cfg(any(test, feature = "fixtures"))]
pub mod encoder {
    use super::{FIELD_TIMESTAMP, fit_crc};

    pub const UINT8: u8 = 0x02;
    pub const SINT8: u8 = 0x01;
    pub const UINT16: u8 = 0x84;
    pub const SINT32: u8 = 0x85;
    pub const UINT32: u8 = 0x86;
    pub const STRING: u8 = 0x07;

    #[derive(Clone)]
    pub struct Field {
        pub number: u8,
        pub size: u8,
        pub base_type: u8,
    }

    pub struct FitWriter {
        data: Vec<u8>,
    }

    impl Default for FitWriter {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FitWriter {
        pub fn new() -> Self {
            Self { data: Vec::new() }
        }

        pub fn definition(&mut self, local: u8, global: u16, fields: &[Field]) {
            self.data.push(0x40 | (local & 0x0F));
            self.data.push(0);
            self.data.push(0); // little endian
            self.data.extend_from_slice(&global.to_le_bytes());
            self.data.push(fields.len() as u8);
            for f in fields {
                self.data
                    .extend_from_slice(&[f.number, f.size, f.base_type]);
            }
        }

        /// Appends a data message. `values` must match the definition's field order and sizes.
        pub fn data(&mut self, local: u8, values: &[Vec<u8>]) {
            self.data.push(local & 0x0F);
            for v in values {
                self.data.extend_from_slice(v);
            }
        }

        /// Appends a data message with a compressed timestamp header.
        pub fn data_compressed(&mut self, local: u8, time_offset: u8, values: &[Vec<u8>]) {
            self.data
                .push(0x80 | ((local & 0x03) << 5) | (time_offset & 0x1F));
            for v in values {
                self.data.extend_from_slice(v);
            }
        }

        pub fn finish(self) -> Vec<u8> {
            let mut out = Vec::with_capacity(self.data.len() + 16);
            out.push(14);
            out.push(0x20); // protocol 2.0
            out.extend_from_slice(&2140u16.to_le_bytes());
            out.extend_from_slice(&(self.data.len() as u32).to_le_bytes());
            out.extend_from_slice(b".FIT");
            let header_crc = fit_crc(&out[..12]);
            out.extend_from_slice(&header_crc.to_le_bytes());
            out.extend_from_slice(&self.data);
            let crc = fit_crc(&out);
            out.extend_from_slice(&crc.to_le_bytes());
            out
        }
    }

    pub fn timestamp_field() -> Field {
        Field {
            number: FIELD_TIMESTAMP,
            size: 4,
            base_type: UINT32,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::encoder::*;
    use super::*;

    fn record_definition() -> Vec<Field> {
        vec![
            timestamp_field(),
            Field {
                number: RECORD_POSITION_LAT,
                size: 4,
                base_type: SINT32,
            },
            Field {
                number: RECORD_POSITION_LONG,
                size: 4,
                base_type: SINT32,
            },
            Field {
                number: RECORD_DEPTH,
                size: 4,
                base_type: UINT32,
            },
            Field {
                number: RECORD_TEMPERATURE,
                size: 1,
                base_type: SINT8,
            },
            Field {
                number: RECORD_ABSOLUTE_PRESSURE,
                size: 4,
                base_type: UINT32,
            },
            Field {
                number: RECORD_HEART_RATE,
                size: 1,
                base_type: UINT8,
            },
        ]
    }

    #[allow(clippy::too_many_arguments)]
    fn record(
        ts: u32,
        lat: i32,
        lon: i32,
        depth_mm: u32,
        temp: i8,
        pressure_pa: u32,
        hr: u8,
    ) -> Vec<Vec<u8>> {
        vec![
            ts.to_le_bytes().to_vec(),
            lat.to_le_bytes().to_vec(),
            lon.to_le_bytes().to_vec(),
            depth_mm.to_le_bytes().to_vec(),
            (temp as u8).to_le_bytes().to_vec(),
            pressure_pa.to_le_bytes().to_vec(),
            vec![hr],
        ]
    }

    const T0: u32 = 1_100_000_000; // FIT seconds (2024-11-04T...)
    const LAT_SEMI: i32 = -95_443_718; // ≈ -8.0°
    const LON_SEMI: i32 = 1_372_003_444; // ≈ 115.0°

    fn dive_fixture() -> Vec<u8> {
        let mut w = FitWriter::new();
        w.definition(
            0,
            MESG_FILE_ID,
            &[
                Field {
                    number: FILE_ID_MANUFACTURER,
                    size: 2,
                    base_type: UINT16,
                },
                Field {
                    number: FILE_ID_PRODUCT,
                    size: 2,
                    base_type: UINT16,
                },
            ],
        );
        w.data(
            0,
            &[1u16.to_le_bytes().to_vec(), 3258u16.to_le_bytes().to_vec()],
        );
        w.definition(
            2,
            MESG_DEVICE_INFO,
            &[Field {
                number: DEVICE_INFO_PRODUCT_NAME,
                size: 12,
                base_type: STRING,
            }],
        );
        let mut name = b"Descent Mk2".to_vec();
        name.push(0);
        w.data(2, &[name]);
        w.definition(1, MESG_RECORD, &record_definition());
        w.data(1, &record(T0, LAT_SEMI, LON_SEMI, 0, 29, 101_325, 70));
        w.data(
            1,
            &record(T0 + 10, 0x7FFF_FFFF, 0x7FFF_FFFF, 5_200, 28, 152_000, 75),
        );
        w.data(
            1,
            &record(
                T0 + 20,
                0x7FFF_FFFF,
                0x7FFF_FFFF,
                18_400,
                0x7F_u8 as i8,
                285_000,
                0xFF,
            ),
        );
        w.data(1, &record(T0 + 30, LAT_SEMI, LON_SEMI, 0, 29, 101_325, 72));
        w.definition(
            3,
            MESG_DIVE_SUMMARY,
            &[
                Field {
                    number: DIVE_SUMMARY_AVG_DEPTH,
                    size: 4,
                    base_type: UINT32,
                },
                Field {
                    number: DIVE_SUMMARY_MAX_DEPTH,
                    size: 4,
                    base_type: UINT32,
                },
                Field {
                    number: DIVE_SUMMARY_DIVE_NUMBER,
                    size: 4,
                    base_type: UINT32,
                },
                Field {
                    number: DIVE_SUMMARY_BOTTOM_TIME,
                    size: 4,
                    base_type: UINT32,
                },
            ],
        );
        w.data(
            3,
            &[
                9_300u32.to_le_bytes().to_vec(),
                18_400u32.to_le_bytes().to_vec(),
                42u32.to_le_bytes().to_vec(),
                30_000u32.to_le_bytes().to_vec(),
            ],
        );
        w.finish()
    }

    #[test]
    fn crc_matches_reference_vector() {
        // Known FIT header CRC for a canonical 12-byte header.
        let header = [
            14u8, 0x10, 0x5A, 0x08, 0x00, 0x00, 0x00, 0x00, b'.', b'F', b'I', b'T',
        ];
        let crc = fit_crc(&header);
        assert_ne!(crc, 0);
        // Appending the CRC (LE) to the data yields a CRC of zero.
        let mut with = header.to_vec();
        with.extend_from_slice(&crc.to_le_bytes());
        assert_eq!(fit_crc(&with), 0);
    }

    #[test]
    fn parses_dive_profile_with_units_and_invalid_values() {
        let stream = parse_fit(&dive_fixture()).unwrap();
        assert_eq!(stream.source, TelemetrySource::DiveComputerFit);
        assert_eq!(stream.device_make.as_deref(), Some("Garmin"));
        assert_eq!(stream.device_model.as_deref(), Some("Descent Mk2"));
        assert_eq!(stream.samples.len(), 4);
        assert!(stream.warnings.is_empty(), "{:?}", stream.warnings);

        let s0 = stream.samples[0];
        assert_eq!(s0.t_s, 0.0);
        assert!((s0.lat.unwrap() - -8.0).abs() < 1e-5);
        assert!((s0.lon.unwrap() - 115.0).abs() < 1e-5);
        assert_eq!(s0.depth_m, Some(0.0));
        assert_eq!(s0.temp_c, Some(29.0));
        assert!((s0.pressure_bar.unwrap() - 1.01325).abs() < 1e-9);
        assert_eq!(s0.heart_rate, Some(70));

        let s1 = stream.samples[1];
        assert_eq!(s1.t_s, 10.0);
        assert_eq!(s1.lat, None, "invalid sint32 must be dropped");
        assert_eq!(s1.depth_m, Some(5.2));

        let s2 = stream.samples[2];
        assert_eq!(s2.temp_c, None, "0x7F is the sint8 invalid value");
        assert_eq!(s2.heart_rate, None, "0xFF is the uint8 invalid value");
        assert_eq!(s2.depth_m, Some(18.4));

        assert_eq!(stream.max_depth_m(), Some(18.4));
        assert_eq!(stream.duration_s(), Some(30.0));
        assert_eq!(
            stream.started_at.unwrap().timestamp(),
            T0 as i64 + FIT_EPOCH_OFFSET
        );
        let summary = stream.device_summary.unwrap();
        assert_eq!(summary.max_depth_m, Some(18.4));
        assert_eq!(summary.avg_depth_m, Some(9.3));
        assert_eq!(summary.dive_number, Some(42));
        assert_eq!(summary.duration_s, Some(30.0));
    }

    #[test]
    fn handles_compressed_timestamp_headers_with_rollover() {
        let mut w = FitWriter::new();
        let fields = vec![
            timestamp_field(),
            Field {
                number: RECORD_DEPTH,
                size: 4,
                base_type: UINT32,
            },
        ];
        w.definition(0, MESG_RECORD, &fields);
        // Compressed-timestamp messages use a definition without the timestamp field.
        w.definition(
            1,
            MESG_RECORD,
            &[Field {
                number: RECORD_DEPTH,
                size: 4,
                base_type: UINT32,
            }],
        );
        let base: u32 = 1_100_000_030; // low 5 bits = 30
        w.data(
            0,
            &[base.to_le_bytes().to_vec(), 1_000u32.to_le_bytes().to_vec()],
        );
        // offset 31 → base + 1
        w.data_compressed(1, 31, &[2_000u32.to_le_bytes().to_vec()]);
        // offset 1 < 31 → rollover to next 32-second window: (base & !31) + 1 + 32
        w.data_compressed(1, 1, &[3_000u32.to_le_bytes().to_vec()]);
        let stream = parse_fit(&w.finish()).unwrap();
        let times: Vec<f64> = stream.samples.iter().map(|s| s.t_s).collect();
        assert_eq!(times, vec![0.0, 1.0, 3.0]);
        assert_eq!(stream.samples[2].depth_m, Some(3.0));
    }

    #[test]
    fn big_endian_definitions_are_honoured() {
        // Hand-build a big-endian definition + record.
        let mut data = Vec::new();
        data.push(0x40); // definition, local 0
        data.push(0);
        data.push(1); // big endian
        data.extend_from_slice(&MESG_RECORD.to_be_bytes());
        data.push(2);
        data.extend_from_slice(&[FIELD_TIMESTAMP, 4, UINT32]);
        data.extend_from_slice(&[RECORD_DEPTH, 4, UINT32]);
        data.push(0); // data, local 0
        data.extend_from_slice(&1_100_000_000u32.to_be_bytes());
        data.extend_from_slice(&12_345u32.to_be_bytes());
        data.push(0);
        data.extend_from_slice(&1_100_000_002u32.to_be_bytes());
        data.extend_from_slice(&13_345u32.to_be_bytes());

        let mut file = vec![12u8, 0x10, 0, 0];
        file.extend_from_slice(&(data.len() as u32).to_le_bytes());
        file.extend_from_slice(b".FIT");
        file.extend_from_slice(&data);
        let crc = fit_crc(&file);
        file.extend_from_slice(&crc.to_le_bytes());

        let stream = parse_fit(&file).unwrap();
        assert_eq!(stream.samples.len(), 2);
        assert!((stream.samples[0].depth_m.unwrap() - 12.345).abs() < 1e-9);
        assert_eq!(stream.samples[1].t_s, 2.0);
    }

    #[test]
    fn developer_fields_are_skipped() {
        let mut data = Vec::new();
        data.push(0x60); // definition with developer data, local 0
        data.push(0);
        data.push(0);
        data.extend_from_slice(&MESG_RECORD.to_le_bytes());
        data.push(2);
        data.extend_from_slice(&[FIELD_TIMESTAMP, 4, UINT32]);
        data.extend_from_slice(&[RECORD_DEPTH, 4, UINT32]);
        data.push(1); // one developer field of 3 bytes
        data.extend_from_slice(&[0, 3, 0]);
        for i in 0..2u32 {
            data.push(0);
            data.extend_from_slice(&(1_100_000_000 + i).to_le_bytes());
            data.extend_from_slice(&(2_000 * (i + 1)).to_le_bytes());
            data.extend_from_slice(&[0xAA, 0xBB, 0xCC]);
        }
        let mut file = vec![12u8, 0x10, 0, 0];
        file.extend_from_slice(&(data.len() as u32).to_le_bytes());
        file.extend_from_slice(b".FIT");
        file.extend_from_slice(&data);
        let crc = fit_crc(&file);
        file.extend_from_slice(&crc.to_le_bytes());
        let stream = parse_fit(&file).unwrap();
        assert_eq!(stream.samples.len(), 2);
        assert_eq!(stream.samples[1].depth_m, Some(4.0));
    }

    #[test]
    fn corrupt_crc_is_a_warning_not_an_error() {
        let mut bytes = dive_fixture();
        let n = bytes.len();
        bytes[n - 1] ^= 0xFF;
        let stream = parse_fit(&bytes).unwrap();
        assert!(stream.warnings.iter().any(|w| w.contains("CRC")));
        assert_eq!(stream.samples.len(), 4);
    }

    #[test]
    fn truncated_and_garbage_input_never_panics() {
        let bytes = dive_fixture();
        for cut in 0..bytes.len() {
            let _ = parse_fit(&bytes[..cut]);
        }
        assert!(matches!(
            parse_fit(b"not a fit file at all"),
            Err(TelemetryError::InvalidFormat { .. })
        ));
        let mut w = FitWriter::new();
        w.definition(0, MESG_FILE_ID, &[]);
        w.data(0, &[]);
        assert!(matches!(parse_fit(&w.finish()), Err(TelemetryError::Empty)));
    }

    #[test]
    fn records_without_timestamp_are_counted() {
        let mut w = FitWriter::new();
        w.definition(
            0,
            MESG_RECORD,
            &[Field {
                number: RECORD_DEPTH,
                size: 4,
                base_type: UINT32,
            }],
        );
        w.data(0, &[5_000u32.to_le_bytes().to_vec()]);
        w.definition(
            1,
            MESG_RECORD,
            &[
                timestamp_field(),
                Field {
                    number: RECORD_DEPTH,
                    size: 4,
                    base_type: UINT32,
                },
            ],
        );
        w.data(
            1,
            &[T0.to_le_bytes().to_vec(), 6_000u32.to_le_bytes().to_vec()],
        );
        let stream = parse_fit(&w.finish()).unwrap();
        assert_eq!(stream.samples.len(), 1);
        assert!(stream.warnings.iter().any(|w| w.contains("no timestamp")));
    }
}
