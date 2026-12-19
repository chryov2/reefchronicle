# Dive telemetry

Implementation: [`apps/desktop/src-tauri/crates/dive-telemetry`](../../apps/desktop/src-tauri/crates/dive-telemetry)
(standalone Rust library, no Tauri dependency). It parses dive-computer exports and GoPro camera
metadata into one `TelemetryStream` shape, aligns that stream with a video timeline, and
summarises it into dive-log fields with per-field provenance.

## Principles

1. **Nothing is assumed.** Every measurement in a sample is `Option`. A GoPro stream has GPS and
   no depth; a dive computer has depth and usually no GPS. The UI shows what exists.
2. **Units are normalised**: metres, °C, decimal degrees (WGS84), bar, seconds. Every unit
   decision that was not explicit in the file is recorded in `TelemetryStream::warnings`
   (e.g. "depth column has no unit; assumed metres").
3. **Relative time inside a stream** (`t_s` from the stream's first sample); the absolute clock
   is `started_at` when the file records one. Video alignment is a separate, adjustable offset.
4. **Malformed input is an error, never a panic.** Parsers are fuzz-style tested with truncated
   inputs. CRC mismatches are warnings.
5. **Provenance**: `DiveSummary` carries a `FieldSource { source, derivation }` per field so
   `dive_field_provenance` can record `DIVE_COMPUTER_FIT / DEVICE_REPORTED` versus
   `CSV / COMPUTED_FROM_SAMPLES`.

## Types

```text
TelemetrySample { t_s, depth_m?, temp_c?, lat?, lon?, pressure_bar?, heart_rate?, camera_temp_c? }
TelemetryStream { source, device_make?, device_model?, started_at?, samples[], warnings[], device_summary? }
TelemetrySource  = DIVE_COMPUTER_FIT | DIVE_COMPUTER_UDDF | CSV | GPMF | MANUAL
TelemetryFormat  = FIT | UDDF | CSV | GPMF
```

Stream helpers: `duration_s`, `max_depth_m`, `avg_depth_m` (time-weighted), `temperature_range`,
`sample_at(t_s)` (linear interpolation; ≤ 5 s outside the span returns the edge sample),
`downsample(max_hz)`, `gps_track`, `surface_position` (median of fixes at ≤ 1.5 m depth, falling
back to all fixes).

`device_summary` holds values the device reported itself (FIT `dive_summary`, UDDF
`informationafterdive`) so they can be distinguished from values computed from samples.

## Formats

| Format     | Entry point                                                 | What is read                                                                                                                                                                                                                                                                                                                                                    | Units in file                                                                            | Notes                                                                                                                                                                                                                                                                                                                                                                                                                                     |
| ---------- | ----------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Garmin FIT | `parse_fit(bytes)`                                          | `record` (20): timestamp 253, position 0/1, heart rate 3, temperature 13, absolute pressure 91, depth 92; `file_id` (0) and `device_info` (23) for make/model; `dive_summary` (268) avg/max depth, dive number, bottom time                                                                                                                                     | depth mm, temperature °C, pressure Pa, position semicircles, FIT epoch 1989‑12‑31        | Little/big endian per definition, compressed timestamp headers with 32 s rollover, developer fields skipped, base-type invalid values dropped, header/file CRC verified (warning).                                                                                                                                                                                                                                                        |
| UDDF 3.x   | `parse_uddf(text)`                                          | first `profiledata/repetitiongroup/dive`: `samples/waypoint/{depth, divetime, temperature, heartrate, latitude, longitude}`, `informationbeforedive/{datetime, divenumber}`, `informationafterdive/{greatestdepth, averagedepth, diveduration, lowesttemperature}`, `generator/name`, `divecomputer/{name, model, manufacturer/name}`, `divesite/.../geography` | depth m, divetime s, temperature **kelvin**                                              | Temperatures below 150 are treated as °C (warning). Additional dives in the file are reported, not imported. Site coordinates are attached to the first sample as a surface approximation (warning).                                                                                                                                                                                                                                      |
| CSV        | `parse_csv(text)`                                           | header auto-detected within the first 80 lines (metadata preambles are skipped); columns: time, timestamp, depth, temperature, lat, lon, ambient pressure, heart rate                                                                                                                                                                                           | time s / min / `mm:ss` / `h:mm:ss` / ISO timestamps; depth m or ft; temperature °C or °F | Delimiter detection (`,` `;` tab), decimal commas, quoted units such as `"0:30 min"`. Unit-less temperatures above 45 are assumed °F. Aggregate columns (`max depth`) and stop/ceiling depths are ignored. Tank pressure is ignored (only ambient/absolute pressure is read).                                                                                                                                                             |
| GoPro GPMF | `parse_gpmf(bytes)`, `extract_gpmf_from_mp4(ffmpeg, video)` | `DEVC → STRM`: `GPS5` (+`SCAL`, `GPSU`, `GPSF`, `GPSP`) or `GPS9` (per-sample time, DOP, fix via `TYPE`), `TMPC`, `DVNM`                                                                                                                                                                                                                                        | lat/lon ×1e7, GPS time UTC                                                               | Samples inside a payload are spread evenly between consecutive `GPSU` times. `GPSF = 0` samples are dropped; DOP > 10 is flagged. **No depth.** `TMPC` is the camera's own temperature and is stored as `camera_temp_c`, never as water temperature. Extraction uses `ffprobe` (next to `ffmpeg`, else on PATH) to find the stream tagged `gpmd`, then `ffmpeg -map 0:<idx> -c copy -f rawvideo -`; `Ok(None)` when the file has no GPMF. |

`detect_format(bytes, file_name)` checks content first (FIT magic, `DEVC`, `<uddf`), then the
extension (`.fit`, `.uddf`/`.xml`, `.gpmf`/`.gpmd`), and finally sniffs CSV headers.
`parse_any` combines detection and parsing.

## Alignment with video

```text
telemetry_t = video_t + offset_s
```

- `estimate_offset(video_recorded_at, &stream)` derives a starting offset from the two absolute
  clocks (camera `creation_time`/GPMF `GPSU` vs the dive computer's start). Clocks drift and are
  frequently set to different time zones, so this is only a proposal
  (`media_telemetry_alignments.method = AUTO_CLOCK`); the diver adjusts it manually
  (`MANUAL`), and the UI should make the offset visible.
- `AlignedTelemetry::new(stream, offset_s)` provides `at_video_time(t)`, `covered_video_range()`
  and `video_timeline()` (samples re-timed to the video clock for drawing depth/temperature
  profiles under the player timeline).

## Dive summary with provenance

`DiveSummary::from_stream(&stream)` fills `started_at`, `duration_s`, `max_depth_m`,
`avg_depth_m`, `min_temp_c`, `max_temp_c`, `surface_latitude/longitude` and `dive_number`, each
wrapped in `Sourced { value, source: FieldSource { source, derivation } }`. Device-reported
values win over computed ones; fields that cannot be derived stay `None` and must be shown as
unknown, never guessed.

## Limitations

- FIT: only the messages listed above; multi-dive files are read as one timeline; manufacturer
  IDs beyond a short list are reported as `manufacturer_<id>`; product IDs as `product_<id>`
  unless `device_info.product_name` is present.
- UDDF: only the first dive per file; no gas/deco data; `tankpressure` is not read.
- CSV: heuristics can misread exotic exports; always surface `warnings` to the user and allow
  manual unit override at import time.
- GPMF: GPS only. GoPro records no depth, so dive-computer data remains necessary. Alignment
  between the `gpmd` track and video uses `GPSU` (same clock as the camera) which is accurate to
  ~1 s; sub-second alignment is a future refinement. FFmpeg cannot synthesise a `gpmd` track, so
  the end-to-end extraction test is `#[ignore]` and runs against a real file given in
  `REEFCHRONICLE_GOPRO_SAMPLE`.
- Naive timestamps (no zone) are treated as UTC; the dive's IANA timezone is stored on the dive
  record and applied in the UI.

## Commands

```sh
cd apps/desktop/src-tauri/crates/dive-telemetry
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
REEFCHRONICLE_GOPRO_SAMPLE=/path/GX010001.MP4 cargo test -- --ignored   # real GoPro extraction
```
