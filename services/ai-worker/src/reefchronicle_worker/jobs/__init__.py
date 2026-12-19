"""Job kinds exposed through `job.start`."""

from __future__ import annotations

from reefchronicle_worker.jobs import analyze, tools
from reefchronicle_worker.jobs.manager import JobFn

JOB_KINDS: dict[str, JobFn] = {
    "analyze_video": analyze.run,
    "segment_point": tools.segment_point,
    "track_object": tools.track_object,
    "classify_track": tools.classify_track,
    "embed_track": tools.embed_track,
    "match_candidates": tools.match_candidates,
    "model_install": tools.model_install,
    "validate_matching": tools.validate_matching,
}

__all__ = ["JOB_KINDS"]
