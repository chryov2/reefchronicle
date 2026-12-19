# 0003. Local Python AI worker over versioned NDJSON

- Status: Accepted
- Date: 2026-11-16

## Context

Detection, segmentation, tracking, classification, embeddings and re-identification rely on
the Python ML ecosystem (PyTorch, OpenCV, SAM-family models, FFmpeg bindings). This must run
locally, offline, on the diver's machine, and the models must be swappable.

## Decision

- `services/ai-worker` is a Python package managed with **uv**, targeting Python 3.13 for broad
  ML wheel availability. Phase 0 has **no runtime dependencies**.
- The Rust host spawns it and communicates over **versioned newline-delimited JSON on
  stdin/stdout** ([spec](../ai/worker-protocol.md)). stdout is protocol-only, and logs go to
  stderr. The worker redirects fd 1 to stderr so native libraries can't corrupt the stream.
- **Large binary data never passes through stdout.** It is exchanged by local file path.
- Models sit behind adapter interfaces (Detector, Segmenter, Tracker, TaxonomyClassifier,
  EmbeddingExtractor, ReIdentifier). The interfaces are documented in
  [ai.md](../architecture/ai.md) and will be coded in Phase 1 together with the frame/mask data
  types. Domain logic never couples to a specific model.

## Consequences

- Simple, debuggable boundary (`echo '{...}' | reefchronicle-worker`), language-agnostic and
  testable on both sides. A Rust↔Python round-trip test runs in CI.
- Process isolation: a crashing model doesn't take down the UI, and the host can kill and
  restart workers.
- Python packaging for end users (a relocatable environment shipped as a sidecar) is unsolved
  and planned.
- CI and tests must never download model weights.

## Alternatives considered

- **gRPC/HTTP on localhost:** port management, firewall prompts and more moving parts for one
  local client.
- **Embedding Python in Rust (PyO3):** couples crash domains and complicates packaging and
  versioning.
- **ONNX-only inference in Rust:** too restrictive for research-grade models and their
  pre/post-processing.
