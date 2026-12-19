# dive-telemetry

Parsers for dive-computer exports (Garmin FIT, UDDF 3.x, CSV) and GoPro GPMF camera metadata,
plus video alignment and dive-log summaries with provenance. Standalone library crate used by
the ReefChronicle desktop host. See [`docs/architecture/telemetry.md`](../../../../../docs/architecture/telemetry.md).

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

```rust
use dive_telemetry::{parse_any, estimate_offset, AlignedTelemetry, DiveSummary};

let stream = parse_any(&bytes, "dive.fit")?;
let offset = estimate_offset(video_recorded_at, &stream).unwrap_or(0.0);
let aligned = AlignedTelemetry::new(stream.clone(), offset);
let depth_now = aligned.at_video_time(512.3).and_then(|s| s.depth_m);
let summary = DiveSummary::from_stream(&stream); // every field carries a FieldSource
```
