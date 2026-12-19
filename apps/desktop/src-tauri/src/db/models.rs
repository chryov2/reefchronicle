//! Row types shared by repositories and Tauri commands. Serialized to the frontend as JSON.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Dive {
    pub id: String,
    pub owner_user_id: Option<String>,
    pub dive_number: Option<i64>,
    pub started_at: Option<String>,
    pub timezone: Option<String>,
    pub site_id: Option<String>,
    pub site_name: Option<String>,
    pub surface_latitude: Option<f64>,
    pub surface_longitude: Option<f64>,
    pub location_source: Option<String>,
    pub duration_s: Option<f64>,
    pub max_depth_m: Option<f64>,
    pub avg_depth_m: Option<f64>,
    pub water_temp_c: Option<f64>,
    pub visibility_m: Option<f64>,
    pub current: Option<String>,
    pub buddies: Vec<String>,
    pub divemaster: Option<String>,
    pub operator_name: Option<String>,
    pub operator_org_id: Option<String>,
    pub equipment: Vec<String>,
    pub notes: Option<String>,
    pub visibility: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
    /// Derived: number of media assets attached.
    #[serde(default)]
    pub media_count: i64,
}

/// Editable dive fields. `None` leaves a field unchanged; `Some(None)` clears it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DivePatch {
    #[serde(default, with = "double_option")]
    pub dive_number: Option<Option<i64>>,
    #[serde(default, with = "double_option")]
    pub started_at: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub timezone: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub site_id: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub site_name: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub surface_latitude: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub surface_longitude: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub location_source: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub duration_s: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub max_depth_m: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub avg_depth_m: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub water_temp_c: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub visibility_m: Option<Option<f64>>,
    #[serde(default, with = "double_option")]
    pub current: Option<Option<String>>,
    #[serde(default)]
    pub buddies: Option<Vec<String>>,
    #[serde(default, with = "double_option")]
    pub divemaster: Option<Option<String>>,
    #[serde(default, with = "double_option")]
    pub operator_name: Option<Option<String>>,
    #[serde(default)]
    pub equipment: Option<Vec<String>>,
    #[serde(default, with = "double_option")]
    pub notes: Option<Option<String>>,
    #[serde(default)]
    pub visibility: Option<String>,
    /// Source recorded for every field touched by this patch (default MANUAL).
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub source_ref: Option<String>,
}

/// serde helper: distinguish "absent" from "null" for optional patch fields.
pub mod double_option {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<T: Serialize, S: Serializer>(
        v: &Option<Option<T>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match v {
            Some(inner) => inner.serialize(s),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<Option<T>>, D::Error> {
        Option::<T>::deserialize(d).map(Some)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FieldProvenance {
    pub field: String,
    pub source: String,
    pub source_ref: Option<String>,
    pub recorded_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MediaAsset {
    pub id: String,
    pub owner_user_id: Option<String>,
    pub dive_id: Option<String>,
    pub kind: String,
    pub sha256: Option<String>,
    pub file_name: String,
    pub file_size_bytes: i64,
    pub container: Option<String>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub fps_num: Option<i64>,
    pub fps_den: Option<i64>,
    pub duration_s: Option<f64>,
    pub recorded_at: Option<String>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub has_gpmf: bool,
    pub gps_latitude: Option<f64>,
    pub gps_longitude: Option<f64>,
    pub source: String,
    pub source_ref: Option<String>,
    pub visibility: String,
    pub share_thumbnail: bool,
    pub share_clips: bool,
    pub original_path: String,
    /// OK | MISSING
    pub file_status: String,
    /// IMPORTING | HASHING | READY | DUPLICATE | FAILED
    pub import_status: String,
    pub duplicate_of: Option<String>,
    pub thumbnail_path: Option<String>,
    pub filmstrip_path: Option<String>,
    pub proxy_path: Option<String>,
    /// PENDING | RUNNING | READY | FAILED | SKIPPED
    pub proxy_status: String,
    pub imported_at: String,
    pub created_at: String,
    pub updated_at: String,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub subject_type: Option<String>,
    pub subject_id: Option<String>,
    /// QUEUED | RUNNING | SUCCEEDED | FAILED | CANCELLED
    pub status: String,
    pub stage: Option<String>,
    pub progress: f64,
    pub message: Option<String>,
    pub params: Value,
    pub result: Option<Value>,
    pub error: Option<String>,
    pub attempts: i64,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub updated_at: String,
}

impl Job {
    pub fn is_terminal(&self) -> bool {
        matches!(self.status.as_str(), "SUCCEEDED" | "FAILED" | "CANCELLED")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProvenanceEvent {
    pub id: String,
    pub subject_type: String,
    pub subject_id: String,
    pub event_type: String,
    pub actor_type: String,
    pub actor_id: Option<String>,
    pub model_family: Option<String>,
    pub model_version: Option<String>,
    pub parameters: Option<Value>,
    pub source_media_asset_id: Option<String>,
    pub source_time_s: Option<f64>,
    pub source_frame_index: Option<i64>,
    pub confidence: Option<f64>,
    pub details: Option<Value>,
    pub created_at: String,
}

pub fn json_vec(raw: Option<String>) -> Vec<String> {
    raw.and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn json_value(raw: Option<String>) -> Option<Value> {
    raw.and_then(|s| serde_json::from_str(&s).ok())
}
