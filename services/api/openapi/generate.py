#!/usr/bin/env python3
"""Generate services/api/openapi.yaml from a compact resource description.

The generated file is the HTTP contract; the Go router test checks every route is in it and
CI checks the TypeScript client is regenerated from it. Edit this script, then run:

    python3 services/api/openapi/generate.py && pnpm generate:api

Standard library only (no PyYAML); the emitter writes a strict YAML subset.
"""

from __future__ import annotations

import json
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "openapi.yaml"

VISIBILITY = ["PRIVATE", "ORGANIZATION_ONLY", "RESEARCH_ONLY", "PUBLIC_APPROXIMATE_LOCATION", "PUBLIC"]
VERIFICATION = ["AI_UNVERIFIED", "USER_CONFIRMED", "COMMUNITY_REVIEWED", "EXPERT_VERIFIED", "REJECTED"]
ROLES = ["ORG_ADMIN", "PROFESSIONAL_DIVER", "RESEARCHER", "REVIEWER", "CONTRIBUTOR", "MEMBER"]
PRECISION = ["FULL", "APPROXIMATE", "NONE"]


def s(desc=None, **kw):
    d = {"type": "string"}
    if desc:
        d["description"] = desc
    d.update(kw)
    return d


def n(desc=None, **kw):
    d = {"type": "number", "format": "double"}
    if desc:
        d["description"] = desc
    d.update(kw)
    return d


def i(desc=None, **kw):
    d = {"type": "integer"}
    if desc:
        d["description"] = desc
    d.update(kw)
    return d


def b(desc=None):
    d = {"type": "boolean"}
    if desc:
        d["description"] = desc
    return d


def ts(desc=None):
    return s(desc, format="date-time")


def enum(values, desc=None):
    return s(desc, enum=list(values))


def ref(name):
    return {"$ref": f"#/components/schemas/{name}"}


def arr(items, desc=None):
    d = {"type": "array", "items": items}
    if desc:
        d["description"] = desc
    return d


def obj(desc=None, props=None, required=None, additional=None):
    d = {"type": "object"}
    if desc:
        d["description"] = desc
    if props is not None:
        d["properties"] = props
    if required:
        d["required"] = required
    if additional is not None:
        d["additionalProperties"] = additional
    return d


AUDIT = {
    "id": s("UUIDv7. Clients may generate ids offline."),
    "created_at": ts(),
    "updated_at": ts(),
    "version": i("Optimistic-concurrency version; send the current value when updating."),
    "deleted_at": ts("Set when soft-deleted."),
}

SCHEMAS: dict[str, dict] = {
    "Health": obj(props={"status": s(enum=["ok"]), "version": s()}, required=["status", "version"]),
    "Readiness": obj(props={"status": enum(["ready", "not_ready"]), "checks": obj(additional=enum(["ok", "unavailable", "not_configured"]))}, required=["status", "checks"]),
    "FieldError": obj(props={"field": s(), "message": s()}, required=["field", "message"]),
    "Problem": obj(
        "RFC 9457 problem details.",
        {"type": s(), "title": s(), "status": i(), "detail": s(), "instance": s(), "errors": arr(ref("FieldError")),
         "current": obj("On 409 version conflicts: the server's current record, for explicit resolution.")},
        ["type", "title", "status"]),
    "CommonName": obj(props={"name": s(), "language": s("ISO 639 code"), "source": s()}, required=["name"]),
    "MembershipView": obj(props={"org_id": s(), "org_slug": s(), "org_name": s(), "role": enum(ROLES)}, required=["org_id", "org_slug", "org_name", "role"]),
    "User": obj(props={**AUDIT, "email": s(), "display_name": s(), "avatar_url": s(), "global_role": enum(["USER", "ADMIN"]), "profile_visibility": enum(VISIBILITY)},
                required=["id", "display_name", "global_role", "profile_visibility", "version"]),
    "Me": obj(props={**AUDIT, "email": s(), "display_name": s(), "avatar_url": s(), "global_role": enum(["USER", "ADMIN"]), "profile_visibility": enum(VISIBILITY),
                     "memberships": arr(ref("MembershipView"))}, required=["id", "display_name", "global_role", "profile_visibility", "memberships"]),
    "PatchMe": obj(props={"display_name": s(), "avatar_url": s(), "profile_visibility": enum(VISIBILITY), "version": i()}),
    "PublicProfile": obj(props={"id": s(), "display_name": s(), "avatar_url": s()}, required=["id", "display_name"]),
    "BucketListItem": obj(props={**AUDIT, "owner_user_id": s(), "taxon_id": s(), "label": s(), "added_at": ts(), "achieved_encounter_id": s(), "achieved_at": ts(), "visibility": enum(VISIBILITY)},
                          required=["id", "owner_user_id", "label", "visibility", "version"]),
    "Organization": obj(props={**AUDIT, "slug": s(pattern="^[a-z0-9]+(?:-[a-z0-9]+)*$"), "name": s(), "kind": enum(["CONSERVATION_ORG", "RESEARCH_INSTITUTION", "DIVE_SHOP", "DIVE_OPERATOR"]),
                               "description": s(), "website_url": s(), "donation_url": s("External donation page; the platform never processes payments."), "logo_url": s(),
                               "country_code": s(), "visibility": enum(VISIBILITY), "owner_user_id": s()},
                        required=["id", "slug", "name", "kind", "visibility", "version"]),
    "Membership": obj(props={**AUDIT, "org_id": s(), "user_id": s(), "role": enum(ROLES), "status": enum(["ACTIVE", "INVITED", "SUSPENDED"]), "invited_by_user_id": s()},
                      required=["id", "org_id", "user_id", "role", "status", "version"]),
    "Project": obj(props={**AUDIT, "org_id": s(), "slug": s(), "name": s(), "description": s(), "status": enum(["PLANNING", "ACTIVE", "PAUSED", "COMPLETED"]),
                          "started_on": ts(), "ended_on": ts(), "visibility": enum(VISIBILITY), "location_visibility": enum(VISIBILITY), "accepts_contributions": b("Explicit opt-in; defaults to false."), "owner_user_id": s()},
                   required=["id", "org_id", "slug", "name", "status", "visibility", "version"]),
    "Site": obj(props={**AUDIT, "org_id": s(), "owner_user_id": s(), "name": s(), "country_code": s(), "region": s(),
                       "latitude": n("Generalized per viewer; see location_precision."), "longitude": n(), "location_precision_m": n(), "description": s(),
                       "depth_min_m": n(), "depth_max_m": n(), "sensitive": b("Sensitive sites never expose coordinates publicly."), "visibility": enum(VISIBILITY),
                       "location_precision": enum(PRECISION, "How precise the returned coordinates are for this viewer.")},
                required=["id", "name", "visibility", "version"]),
    "Landmark": obj(props={"id": s(), "name": s(), "description": s()}, required=["id", "name"]),
    "Plot": obj(props={**AUDIT, "org_id": s(), "project_id": s(), "site_id": s(), "code": s("Readable code such as P03"), "name": s(), "description": s(),
                       "depth_min_m": n(), "depth_max_m": n(), "latitude": n("Only returned with project access."), "longitude": n(), "radius_m": n(),
                       "landmarks": arr(ref("Landmark")), "visibility": enum(VISIBILITY), "owner_user_id": s(), "location_precision": enum(PRECISION)},
                required=["id", "project_id", "site_id", "code", "name", "visibility", "version"]),
    "Survey": obj(props={**AUDIT, "org_id": s(), "project_id": s(), "plot_id": s(), "dive_id": s(), "surveyed_at": ts(), "surveyor_user_id": s(),
                         "method": enum(["VIDEO_TRANSECT", "ROVING", "FIXED_POINT", "OTHER"]), "notes": s(), "status": enum(["DRAFT", "SUBMITTED", "REVIEWED"]),
                         "visibility": enum(VISIBILITY), "owner_user_id": s()},
                  required=["id", "project_id", "plot_id", "surveyed_at", "method", "status", "visibility", "version"]),
    "FieldSource": obj(props={"source": enum(["MANUAL", "VIDEO_METADATA", "GPMF", "DIVE_COMPUTER_FIT", "DIVE_COMPUTER_UDDF", "CSV", "AI"]), "source_ref": s(), "recorded_at": ts()}, required=["source"]),
    "Dive": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "dive_number": i(), "started_at": ts(), "timezone": s("IANA name"), "site_id": s(), "site_name": s(),
                       "surface_latitude": n("Approximate surface position, generalized per viewer."), "surface_longitude": n(), "location_source": s(), "duration_s": n(),
                       "max_depth_m": n(), "avg_depth_m": n(), "water_temp_c": n(), "visibility_m": n(), "current": enum(["NONE", "LIGHT", "MODERATE", "STRONG"]),
                       "buddies": arr(s()), "divemaster": s(), "operator_name": s(), "operator_org_id": s(), "equipment": arr(s()), "notes": s(),
                       "visibility": enum(VISIBILITY), "field_provenance": obj(additional=ref("FieldSource")), "location_precision": enum(PRECISION)},
                required=["id", "owner_user_id", "started_at", "timezone", "visibility", "version"]),
    "MediaAsset": obj("Metadata only. Video bytes stay on the diver's computer; object keys refer to explicitly uploaded derivatives.",
                      {**AUDIT, "owner_user_id": s(), "org_id": s(), "dive_id": s(), "kind": enum(["VIDEO", "IMAGE"]), "sha256": s(), "file_name": s(), "file_size_bytes": i(format="int64"),
                       "container": s(), "video_codec": s(), "audio_codec": s(), "width": i(), "height": i(), "fps_num": i(), "fps_den": i(), "duration_s": n(), "recorded_at": ts(),
                       "camera_make": s(), "camera_model": s(), "source": enum(["LOCAL_FILE", "GOOGLE_DRIVE"]), "source_ref": s(), "visibility": enum(VISIBILITY),
                       "share_thumbnail": b(), "share_clips": b(), "thumbnail_key": s(), "preview_key": s(), "original_key": s()},
                      ["id", "owner_user_id", "kind", "sha256", "file_name", "source", "visibility", "version"]),
    "TelemetrySample": obj(props={"t_s": n(), "depth_m": n(), "temp_c": n(), "lat": n(), "lon": n()}, required=["t_s"]),
    "TelemetryStream": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "dive_id": s(), "source": enum(["DIVE_COMPUTER_FIT", "DIVE_COMPUTER_UDDF", "CSV", "GPMF", "MANUAL"]),
                                  "device_make": s(), "device_model": s(), "file_name": s(), "sample_count": i(), "started_at": ts(), "samples": arr(ref("TelemetrySample")), "visibility": enum(VISIBILITY)},
                           required=["id", "owner_user_id", "dive_id", "source", "samples", "visibility", "version"]),
    "Alignment": obj(props={"media_asset_id": s(), "telemetry_stream_id": s(), "offset_s": n("telemetry time = video time + offset_s"), "method": enum(["AUTO_CLOCK", "MANUAL"]), "set_by_user_id": s(), "updated_at": ts()},
                     required=["media_asset_id", "telemetry_stream_id", "offset_s", "method"]),
    "PutAlignment": obj(props={"offset_s": n(), "method": enum(["AUTO_CLOCK", "MANUAL"])}, required=["offset_s", "method"]),
    "Upload": obj(props={"id": s(), "media_asset_id": s(), "owner_user_id": s(), "derivative": enum(["THUMBNAIL", "PREVIEW_CLIP", "ORIGINAL"]), "object_key": s(), "content_type": s(),
                         "size_bytes": i(format="int64"), "consented_at": ts(), "uploaded_at": ts(), "created_at": ts()},
                  required=["id", "media_asset_id", "derivative", "object_key", "content_type", "size_bytes", "consented_at"]),
    "CreateUpload": obj(props={"derivative": enum(["THUMBNAIL", "PREVIEW_CLIP", "ORIGINAL"]), "content_type": s(), "size_bytes": i(format="int64"),
                               "consent": b("Must be true: sharing requires explicit consent."), "consent_original": b("Additionally required for ORIGINAL.")},
                        required=["derivative", "content_type", "size_bytes", "consent"]),
    "UploadTicket": obj(props={"upload": ref("Upload"), "upload_url": s("Pre-signed PUT URL"), "method": s(), "headers": obj(additional=s()), "expires_at": ts()},
                        required=["upload", "upload_url", "method", "headers", "expires_at"]),
    "SignedURL": obj(props={"url": s(), "expires_at": ts()}, required=["url", "expires_at"]),
    "Encounter": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "dive_id": s(), "media_asset_id": s(), "kind": enum(["ANIMAL_SIGHTING", "REEF_FEATURE", "DIVER", "DEBRIS", "OTHER"]),
                            "primary_track_id": s(), "start_s": n(), "end_s": n(), "category": s(), "thumbnail_key": s(), "notes": s(), "verification_state": enum(VERIFICATION),
                            "visibility": enum(VISIBILITY), "passport_added_at": ts()},
                     required=["id", "owner_user_id", "dive_id", "kind", "verification_state", "visibility", "version"]),
    "Track": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "media_asset_id": s(), "analysis_run_id": s(), "encounter_id": s(), "category": s(), "start_s": n(), "end_s": n(),
                        "frame_count": i(), "confidence": n("Uncalibrated detector score in [0,1]"), "tracking_quality": enum(["GOOD", "UNCERTAIN", "LOST"]), "origin": enum(["AUTO", "MANUAL", "CORRECTED"]),
                        "bbox_first": arr(n(), "[x, y, w, h] normalized"), "shape_descriptor": obj(), "model_manifest": obj("Adapter → family, checkpoint, version, params, device"),
                        "mock": b("True for demonstration data from mock adapters."), "verification_state": enum(VERIFICATION), "visibility": enum(VISIBILITY)},
                 required=["id", "owner_user_id", "media_asset_id", "origin", "mock", "verification_state", "visibility", "version"]),
    "RankConfidence": obj(props={"name": s(), "confidence": n()}, required=["name", "confidence"]),
    "Identification": obj("Append-only taxonomic claim.", {**AUDIT, "owner_user_id": s(), "org_id": s(), "subject_type": enum(["ENCOUNTER", "TRACK", "OBSERVATION"]), "subject_id": s(), "taxon_id": s(),
                           "ranks": obj("Per-rank name and confidence", additional=ref("RankConfidence")), "display_name": s('Most specific confident rank, e.g. "Acropora sp."'), "display_rank": s(),
                           "alternatives": arr(obj()), "source": enum(["AI", "USER", "REVIEWER"]), "provenance_event_id": s(), "verification_state": enum(VERIFICATION),
                           "created_by_user_id": s(), "supersedes_id": s()},
                          ["id", "subject_type", "subject_id", "display_name", "source", "verification_state", "version"]),
    "Taxon": obj(props={**AUDIT, "aphia_id": i(), "scientific_name": s(), "rank": s(), "kingdom": s(), "phylum": s(), "class": s(), "order": s(), "family": s(), "genus": s(), "species": s(),
                        "authority": s(), "status": s(), "common_names": arr(ref("CommonName")), "source_provider": s(), "source_record_id": s(), "retrieved_at": ts()},
                 required=["id", "scientific_name", "source_provider"]),
    "Fact": obj("One sourced biological statement. Fields absent for a taxon are UNKNOWN.",
                {**AUDIT, "taxon_id": s(), "field": enum(["description", "distribution", "habitat", "depth_range", "lifespan", "diet", "behavior", "ecological_importance", "conservation_status", "interesting_fact"]),
                 "value_text": s(), "value_json": obj(), "source_provider": s(), "source_record_id": s(), "source_url": s(), "license": s(), "retrieved_at": ts()},
                ["id", "taxon_id", "field", "source_provider", "retrieved_at"]),
    "Attribution": obj(props={"provider": s(), "credit": s(), "license": s()}, required=["provider"]),
    "TaxonWithFacts": obj(props={"taxon": ref("Taxon"), "facts": arr(ref("Fact")), "fields": arr(s()), "attribution": arr(ref("Attribution"))}, required=["taxon", "facts", "attribution"]),
    "ResolveTaxon": obj(props={"scientific_name": s(), "refresh": b()}, required=["scientific_name"]),
    "ReefEntity": obj("Persistent Reef Entity (COR-0027). Coordinates are never part of this record; location comes from the plot.",
                      {**AUDIT, "org_id": s(), "project_id": s(), "plot_id": s(), "code": s(pattern="^[A-Z]{2,5}-[0-9]{3,6}$"), "kind": enum(["CORAL_COLONY", "CORAL_PATCH", "RESTORATION_COLONY", "RESTORATION_STRUCTURE", "REEF_LANDMARK"]),
                       "name": s(), "description": s(), "taxon_id": s(), "depth_m": n(), "first_observed_at": ts(), "reference_media_asset_id": s(), "reference_observation_id": s(), "reference_image_key": s(),
                       "status": enum(["ACTIVE", "MERGED", "RETIRED"]), "merged_into_entity_id": s(), "created_by_user_id": s(), "owner_user_id": s(), "visibility": enum(VISIBILITY)},
                      ["id", "project_id", "code", "kind", "status", "visibility", "version"]),
    "ConditionFlag": obj(props={"flag": b(), "note": s()}, required=["flag"]),
    "Condition": obj("Observer-recorded condition notes (qualitative, never measurements).",
                     {k: ref("ConditionFlag") for k in ["apparent_growth", "possible_bleaching", "fragmentation", "partial_mortality", "possible_loss", "restoration_activity"]}),
    "Observation": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "survey_id": s(), "project_id": s(), "plot_id": s(), "dive_id": s(), "media_asset_id": s(), "encounter_id": s(),
                              "video_track_id": s(), "entity_id": s("Set once a match is confirmed"), "observed_at": ts(), "depth_m": n(), "depth_source": s(), "condition": ref("Condition"),
                              "coverage_note": s("What was and was not visible"), "notes": s(), "thumbnail_key": s(), "verification_state": enum(VERIFICATION), "visibility": enum(VISIBILITY)},
                       required=["id", "owner_user_id", "observed_at", "verification_state", "visibility", "version"]),
    "MatchComponents": obj(props={k: n() for k in ["visual", "shape", "taxonomy", "plot", "depth", "landmark"]}),
    "MatchProposal": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "observation_id": s(), "candidate_entity_id": s(), "rank": i(), "overall_score": n("0–100"),
                                "components": ref("MatchComponents"), "method": enum(["APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED"]), "status": enum(["UNVERIFIED", "CONFIRMED", "REJECTED", "SUPERSEDED"]),
                                "decided_by_user_id": s(), "decided_at": ts(), "provenance_event_id": s(), "visibility": enum(VISIBILITY)},
                         required=["id", "observation_id", "candidate_entity_id", "rank", "overall_score", "method", "status", "visibility", "version"]),
    "MatchDecision": obj(props={"decision": enum(["CONFIRM", "REJECT", "UNVERIFIED"]), "rationale": s()}, required=["decision"]),
    "Review": obj(props={"id": s(), "subject_type": s(), "subject_id": s(), "reviewer_user_id": s(), "reviewer_role": s(), "from_state": s(), "to_state": enum(VERIFICATION), "rationale": s(), "created_at": ts()},
                  required=["id", "subject_type", "subject_id", "reviewer_user_id", "from_state", "to_state", "created_at"]),
    "ReviewRequest": obj(props={"to_state": enum(VERIFICATION), "rationale": s()}, required=["to_state"]),
    "HistoryEntry": obj(props={"observation": ref("Observation"), "identification": ref("Identification"), "match": ref("MatchProposal"), "reviews": arr(ref("Review"))}, required=["observation", "reviews"]),
    "Coverage": obj(props={"observation_count": i(), "first_observed_at": ts(), "last_observed_at": ts(), "note": s()}, required=["observation_count", "note"]),
    "EntityHistory": obj(props={"entity": ref("ReefEntity"), "observations": arr(ref("HistoryEntry")), "taxonomy_history": arr(ref("Identification")), "entity_reviews": arr(ref("Review")), "coverage": ref("Coverage")},
                         required=["entity", "observations", "taxonomy_history", "entity_reviews", "coverage"]),
    "Contribution": obj(props={**AUDIT, "owner_user_id": s(), "org_id": s(), "dive_id": s(), "project_id": s(), "plot_id": s(), "status": enum(["OFFERED", "ACCEPTED", "DECLINED", "UNDER_REVIEW", "REVIEWED", "USED"]),
                               "consented_at": ts(), "observation_ids": arr(s()), "review_note": s(), "usage_note": s(), "visibility": enum(VISIBILITY)},
                        required=["id", "owner_user_id", "dive_id", "project_id", "status", "visibility", "version"]),
    "Consent": obj(props={"consent": b(), "observation_ids": arr(s())}, required=["consent"]),
    "ContributionOffer": obj(props={"project_id": s(), "project_name": s(), "org_id": s(), "org_name": s(), "plot_id": s(), "plot_code": s(), "plot_name": s(), "distance_m": n("Coarse (100 m classes)"), "message": s()},
                             required=["project_id", "project_name", "org_id", "plot_id", "plot_code", "message"]),
    "Impact": obj("Counts of actual records; never inflated.", {"contributed_dives": i(), "contributed_observations": i(), "plots_documented": i(), "repeat_observations": i(), "reviewed_observations": i(),
                                                                  "observations_used_by_partners": i(), "contributors": i()},
                  ["contributed_dives", "contributed_observations", "plots_documented", "repeat_observations", "reviewed_observations", "observations_used_by_partners"]),
    "PassportEntry": obj(props={"display_name": s(), "taxon_id": s(), "display_rank": s(), "encounters": i(), "dives": i(), "first_seen_at": ts(), "last_seen_at": ts(), "best_verification": enum(VERIFICATION),
                                "reviewed_encounters": i(), "site_names": arr(s()), "latest_encounter_id": s(), "thumbnail_key": s()},
                         required=["display_name", "encounters", "dives", "best_verification", "reviewed_encounters", "site_names", "latest_encounter_id"]),
    "Passport": obj(props={"items": arr(ref("PassportEntry")), "taxa": i(), "dives": i(), "encounters": i()}, required=["items", "taxa", "dives", "encounters"]),
    "ProvenanceEvent": obj(props={"id": s(), "subject_type": s(), "subject_id": s(), "event_type": enum(["CREATED", "IMPORTED", "AI_GENERATED", "EDITED", "REVIEWED", "VISIBILITY_CHANGED", "SYNCED", "MATCH_DECIDED"]),
                                  "actor_type": enum(["USER", "MODEL", "SYSTEM"]), "actor_id": s(), "model_family": s(), "model_version": s(), "parameters": obj(), "source_media_asset_id": s(),
                                  "source_time_s": n(), "source_frame_index": i(), "confidence": n(), "details": obj(), "created_at": ts()},
                           required=["id", "subject_type", "subject_id", "event_type", "actor_type", "created_at"]),
    "VisibilityPolicy": obj(props={"id": s(), "subject_type": s(), "subject_id": s(), "visibility": enum(VISIBILITY), "location_precision_m": n(), "set_by_user_id": s(), "created_at": ts()},
                            required=["id", "subject_type", "subject_id", "visibility", "created_at"]),
    "SyncChange": obj(props={"change_id": s("UUID; idempotency key"), "entity_type": s(), "entity_id": s(), "operation": enum(["UPSERT", "DELETE"]), "base_version": i("0 for create"), "payload": obj()},
                      required=["change_id", "entity_type", "entity_id", "operation", "base_version"]),
    "SyncPush": obj(props={"changes": arr(ref("SyncChange"))}, required=["changes"]),
    "SyncResult": obj(props={"change_id": s(), "status": enum(["applied", "conflict", "rejected"]), "version": i(), "current": obj("Server record on conflict"), "error": ref("Problem")}, required=["change_id", "status"]),
    "SyncPushResponse": obj(props={"results": arr(ref("SyncResult")), "server_cursor": s()}, required=["results", "server_cursor"]),
    "PulledChange": obj(props={"seq": i(format="int64"), "change_id": s(), "entity_type": s(), "entity_id": s(), "version": i(), "operation": enum(["UPSERT", "DELETE"]), "payload": obj(), "created_at": ts()},
                        required=["seq", "change_id", "entity_type", "entity_id", "version", "operation", "payload", "created_at"]),
    "SyncPullResponse": obj(props={"changes": arr(ref("PulledChange")), "next_cursor": s(), "has_more": b()}, required=["changes", "next_cursor", "has_more"]),
    "SyncStatus": obj(props={"server_cursor": s(), "entity_types": arr(s()), "server_time": ts()}, required=["server_cursor", "entity_types", "server_time"]),
}

# Shared parameter definitions.
PARAMS = {
    "limit": {"name": "limit", "in": "query", "schema": {"type": "integer", "minimum": 1, "maximum": 200, "default": 50}},
    "cursor": {"name": "cursor", "in": "query", "description": "Opaque cursor from next_cursor.", "schema": {"type": "string"}},
}


def q(name, desc=None, typ="string", enum_=None):
    p = {"name": name, "in": "query", "schema": {"type": typ}}
    if desc:
        p["description"] = desc
    if enum_:
        p["schema"]["enum"] = list(enum_)
    return p


def path_param(name, desc=None):
    return {"name": name, "in": "path", "required": True, "schema": {"type": "string"}, **({"description": desc} if desc else {})}


def resp(desc, schema=None, status="200"):
    r = {"description": desc}
    if schema is not None:
        r["content"] = {"application/json": {"schema": schema}}
    return {status: r}


PROBLEM = {"application/problem+json": {"schema": ref("Problem")}}
ERRORS = {
    "400": {"description": "Validation error", "content": PROBLEM},
    "401": {"description": "Authentication required", "content": PROBLEM},
    "403": {"description": "Forbidden", "content": PROBLEM},
    "404": {"description": "Not found or not visible", "content": PROBLEM},
    "409": {"description": "Version conflict or duplicate key; `current` carries the server record", "content": PROBLEM},
    "429": {"description": "Rate limited", "content": PROBLEM},
}


def errs(*codes):
    return {c: ERRORS[c] for c in codes}


def body(schema, required=True):
    return {"required": required, "content": {"application/json": {"schema": schema}}}


def list_schema(item):
    return obj(props={"items": arr(ref(item)), "next_cursor": s()}, required=["items"])


def items_schema(item):
    return obj(props={"items": arr(ref(item))}, required=["items"])


PATHS: dict[str, dict] = {}


def op(path, method, operation_id, summary, tag, *, params=None, request=None, responses=None, public=False, description=None):
    o = {"operationId": operation_id, "summary": summary, "tags": [tag]}
    if description:
        o["description"] = description
    if public:
        o["security"] = []
    if params:
        o["parameters"] = params
    if request is not None:
        o["requestBody"] = request
    o["responses"] = responses or {}
    PATHS.setdefault(path, {})[method] = o


def crud(path, tag, schema, singular, *, filters=(), public_read=True, create=True, update=True, delete=True, extra_list_desc=None):
    name = singular.replace(" ", "")
    op(path, "get", f"list{name}s", f"List {singular}s", tag, public=public_read,
       params=[PARAMS["limit"], PARAMS["cursor"], *filters],
       responses={**resp(f"Page of {singular}s visible to the caller.", list_schema(schema)), **errs("400", "429")},
       description=extra_list_desc)
    if create:
        op(path, "post", f"create{name}", f"Create a {singular}", tag, request=body(ref(schema)),
           responses={**resp("Created", ref(schema), "201"), **errs("400", "401", "403", "409")})
    item = path + "/{id}"
    op(item, "get", f"get{name}", f"Get a {singular}", tag, public=public_read, params=[path_param("id")],
       responses={**resp(singular.capitalize(), ref(schema)), **errs("404")})
    if update:
        op(item, "put", f"replace{name}", f"Replace a {singular}", tag, params=[path_param("id"), {"name": "If-Match", "in": "header", "schema": {"type": "string"}, "description": "Current version (alternative to body.version)."}],
           request=body(ref(schema)), responses={**resp("Updated", ref(schema)), **errs("400", "401", "403", "404", "409")})
        op(item, "patch", f"update{name}", f"Partially update a {singular}", tag, params=[path_param("id"), {"name": "If-Match", "in": "header", "schema": {"type": "string"}}],
           request=body(obj("Any subset of the record's fields; version is required (body or If-Match).")),
           responses={**resp("Updated", ref(schema)), **errs("400", "401", "403", "404", "409")})
    if delete:
        op(item, "delete", f"delete{name}", f"Soft-delete a {singular}", tag, params=[path_param("id")],
           responses={"204": {"description": "Deleted"}, **errs("401", "403", "404")})


# ── ops ──────────────────────────────────────────────────────────────────────
op("/health", "get", "getHealth", "Liveness probe", "ops", public=True, responses=resp("Alive", ref("Health")),
   description="Always succeeds while the process is serving. Does not check dependencies.")
op("/ready", "get", "getReadiness", "Readiness probe", "ops", public=True,
   responses={**resp("Ready", ref("Readiness")), "503": {"description": "Not ready; see checks.", "content": {"application/json": {"schema": ref("Readiness")}}}})

# ── users ────────────────────────────────────────────────────────────────────
op("/me", "get", "getMe", "Current user and memberships", "users", responses={**resp("Profile", ref("Me")), **errs("401")})
op("/me", "patch", "updateMe", "Update own profile", "users", request=body(ref("PatchMe")), responses={**resp("Updated", ref("User")), **errs("400", "401", "409")})
op("/users/{id}", "get", "getUser", "Public profile of a user", "users", params=[path_param("id")], responses={**resp("Profile", ref("PublicProfile")), **errs("404")})
crud("/me/bucket-list", "users", "BucketListItem", "bucket list item", public_read=False)
op("/me/passport", "get", "getPassport", "Marine Life Passport", "users", responses={**resp("Taxa the caller has encountered, with verification status.", ref("Passport")), **errs("401")},
   description="Aggregates the caller's animal-sighting encounters by their latest non-rejected identification. AI_UNVERIFIED entries are clearly distinguishable from reviewed ones.")
op("/me/impact", "get", "getMyImpact", "Own citizen-science impact", "contributions", responses={**resp("Impact", ref("Impact")), **errs("401")})

# ── organizations ────────────────────────────────────────────────────────────
crud("/organizations", "organizations", "Organization", "organization",
     filters=[q("kind", enum_=["CONSERVATION_ORG", "RESEARCH_INSTITUTION", "DIVE_SHOP", "DIVE_OPERATOR"]), q("q", "Name search"), q("mine", "Only organizations the caller belongs to", "boolean")])
op("/organizations/by-slug/{slug}", "get", "getOrganizationBySlug", "Get an organization by slug", "organizations", public=True, params=[path_param("slug")],
   responses={**resp("Organization", ref("Organization")), **errs("404")})
op("/organizations/{org_id}/members", "get", "listMembers", "List members", "organizations", params=[path_param("org_id"), PARAMS["limit"], PARAMS["cursor"]],
   responses={**resp("Members (organization only)", list_schema("Membership")), **errs("401")})
op("/organizations/{org_id}/members", "post", "addMember", "Add a member", "organizations", params=[path_param("org_id")], request=body(ref("Membership")),
   responses={**resp("Created", ref("Membership"), "201"), **errs("400", "401", "403", "409")})
op("/organizations/{org_id}/members/{id}", "get", "getMember", "Get a membership", "organizations", params=[path_param("org_id"), path_param("id")],
   responses={**resp("Membership", ref("Membership")), **errs("404")})
op("/organizations/{org_id}/members/{id}", "patch", "updateMember", "Change role or status", "organizations", params=[path_param("org_id"), path_param("id")],
   request=body(obj(props={"role": enum(ROLES), "status": enum(["ACTIVE", "INVITED", "SUSPENDED"]), "version": i()})),
   responses={**resp("Updated", ref("Membership")), **errs("400", "401", "403", "404", "409")})
op("/organizations/{org_id}/members/{id}", "delete", "removeMember", "Remove a member (admins, or yourself)", "organizations", params=[path_param("org_id"), path_param("id")],
   responses={"204": {"description": "Removed"}, **errs("400", "401", "403", "404")})

# ── projects, sites, plots, surveys ──────────────────────────────────────────
crud("/projects", "projects", "Project", "project", filters=[q("org_id"), q("status"), q("accepts_contributions", typ="boolean")])
op("/projects/{id}/plots", "get", "listProjectPlots", "Plots of a project", "projects", params=[path_param("id"), PARAMS["limit"], PARAMS["cursor"]],
   responses={**resp("Plots visible to the caller (coordinates only with project access)", list_schema("Plot")), **errs("404")})
op("/projects/{id}/impact", "get", "getProjectImpact", "Project contribution impact", "contributions", public=True, params=[path_param("id")],
   responses={**resp("Impact", ref("Impact")), **errs("404")})
crud("/sites", "projects", "Site", "dive site", filters=[q("org_id"), q("country_code"), q("q", "Name search"), q("bbox", "min_lon,min_lat,max_lon,max_lat")],
     extra_list_desc="Coordinates are generalized server-side per viewer and visibility; sensitive sites return none.")
crud("/plots", "projects", "Plot", "monitoring plot", filters=[q("project_id"), q("site_id")], public_read=False,
     extra_list_desc="Plot coordinates and landmarks are only returned to members with project access.")
crud("/surveys", "projects", "Survey", "survey", filters=[q("project_id"), q("plot_id"), q("dive_id"), q("status")], public_read=False)

# ── dives, media, telemetry ──────────────────────────────────────────────────
crud("/dives", "dives", "Dive", "dive", filters=[q("owner_user_id"), q("site_id"), q("mine", typ="boolean"), q("from", "RFC 3339"), q("to", "RFC 3339")])
op("/dives/{id}/field-provenance", "put", "putDiveFieldProvenance", "Replace per-field provenance", "dives", params=[path_param("id")],
   request=body(obj(additional=ref("FieldSource"))), responses={**resp("Stored provenance", obj(additional=ref("FieldSource"))), **errs("400", "401", "403", "404")})
op("/dives/{id}/media", "get", "listDiveMedia", "Media assets of a dive", "dives", public=True, params=[path_param("id"), PARAMS["limit"], PARAMS["cursor"]],
   responses={**resp("Media", list_schema("MediaAsset")), **errs("404")})
op("/dives/{id}/telemetry", "get", "listDiveTelemetry", "Telemetry streams of a dive", "dives", public=True, params=[path_param("id"), PARAMS["limit"], PARAMS["cursor"]],
   responses={**resp("Streams", list_schema("TelemetryStream")), **errs("404")})
op("/dives/{id}/contribution-offers", "get", "listContributionOffers", "Projects whose plots may overlap this dive", "contributions", params=[path_param("id")],
   responses={**resp("Offers (owner only). Plot coordinates are never returned.", items_schema("ContributionOffer")), **errs("401", "403", "404")})
crud("/media-assets", "media", "MediaAsset", "media asset", filters=[q("dive_id"), q("sha256"), q("mine", typ="boolean")])
op("/media-assets/{id}/alignments", "get", "listAlignments", "Telemetry alignments of a video", "media", public=True, params=[path_param("id")],
   responses={**resp("Alignments", items_schema("Alignment")), **errs("404")})
op("/media-assets/{id}/alignments/{stream_id}", "put", "putAlignment", "Set the telemetry offset for a video", "media", params=[path_param("id"), path_param("stream_id")],
   request=body(ref("PutAlignment")), responses={**resp("Alignment", ref("Alignment")), **errs("400", "401", "403", "404")})
op("/media-assets/{id}/uploads", "post", "createUpload", "Request a pre-signed upload for a consented derivative", "media", params=[path_param("id")], request=body(ref("CreateUpload")),
   responses={**resp("Upload ticket", ref("UploadTicket"), "201"), **errs("400", "401", "403", "404"), "502": {"description": "Object storage unavailable", "content": PROBLEM}},
   description="Owners only. Thumbnails and preview clips require consent=true; originals additionally require consent_original=true. The API never receives the bytes.")
op("/media-assets/{id}/uploads", "get", "listUploads", "Consented uploads of an asset", "media", params=[path_param("id")], responses={**resp("Uploads", items_schema("Upload")), **errs("401", "403", "404")})
op("/media-assets/{id}/uploads/{upload_id}/complete", "post", "completeUpload", "Confirm an upload and link the object", "media", params=[path_param("id"), path_param("upload_id")],
   responses={**resp("Upload", ref("Upload")), **errs("401", "403", "404"), "422": {"description": "Object missing or size mismatch", "content": PROBLEM}})
op("/media-assets/{id}/derivatives/{derivative}/url", "get", "getDerivativeURL", "Signed download URL for a shared derivative", "media", public=True,
   params=[path_param("id"), {"name": "derivative", "in": "path", "required": True, "schema": enum(["THUMBNAIL", "PREVIEW_CLIP", "ORIGINAL"])}],
   responses={**resp("Signed URL", ref("SignedURL")), **errs("403", "404")}, description="Originals are only ever returned to their owner.")
crud("/telemetry-streams", "dives", "TelemetryStream", "telemetry stream", filters=[q("dive_id")])

# ── analysis ─────────────────────────────────────────────────────────────────
crud("/encounters", "analysis", "Encounter", "encounter", filters=[q("dive_id"), q("media_asset_id"), q("kind"), q("verification_state"), q("category"), q("mine", typ="boolean"), q("in_passport", typ="boolean")])
op("/encounters/{id}/identifications", "get", "listEncounterIdentifications", "Identification history of an encounter", "analysis", public=True, params=[path_param("id")],
   responses={**resp("Newest first", items_schema("Identification")), **errs("404")})
op("/encounters/{id}/passport", "post", "addToPassport", "Add an encounter to the passport", "analysis", params=[path_param("id")], responses={**resp("Encounter", ref("Encounter")), **errs("401", "403", "404")})
op("/encounters/{id}/passport", "delete", "removeFromPassport", "Remove an encounter from the passport", "analysis", params=[path_param("id")], responses={**resp("Encounter", ref("Encounter")), **errs("401", "403", "404")})
op("/encounters/{id}/reviews", "get", "listEncounterReviews", "Reviews of an encounter", "reviews", public=True, params=[path_param("id")], responses={**resp("Reviews", items_schema("Review")), **errs("404")})
op("/encounters/{id}/reviews", "post", "reviewEncounter", "Append a verification decision", "reviews", params=[path_param("id")], request=body(ref("ReviewRequest")),
   responses={**resp("Review", ref("Review"), "201"), **errs("400", "401", "403", "404")})
crud("/video-tracks", "analysis", "Track", "video track", filters=[q("media_asset_id"), q("encounter_id"), q("analysis_run_id")])
op("/video-tracks/{id}/identifications", "get", "listTrackIdentifications", "Identification history of a track", "analysis", public=True, params=[path_param("id")],
   responses={**resp("Newest first", items_schema("Identification")), **errs("404")})
op("/identifications", "get", "listIdentifications", "List identifications", "analysis", params=[PARAMS["limit"], PARAMS["cursor"], q("subject_type"), q("subject_id"), q("taxon_id"), q("verification_state")],
   responses={**resp("Identifications", list_schema("Identification")), **errs("400")})
op("/identifications", "post", "createIdentification", "Append an identification (AI or human)", "analysis", request=body(ref("Identification")),
   responses={**resp("Created", ref("Identification"), "201"), **errs("400", "401", "403")},
   description="Identifications are append-only. A correction is a new record with supersedes_id. AI identifications must start AI_UNVERIFIED.")
op("/identifications/{id}", "get", "getIdentification", "Get an identification", "analysis", params=[path_param("id")], responses={**resp("Identification", ref("Identification")), **errs("404")})
op("/identifications/{id}/reviews", "get", "listIdentificationReviews", "Reviews of an identification", "reviews", params=[path_param("id")], responses={**resp("Reviews", items_schema("Review")), **errs("404")})
op("/identifications/{id}/reviews", "post", "reviewIdentification", "Append a verification decision", "reviews", params=[path_param("id")], request=body(ref("ReviewRequest")),
   responses={**resp("Review", ref("Review"), "201"), **errs("400", "401", "403", "404")})

# ── taxonomy ─────────────────────────────────────────────────────────────────
op("/taxa", "get", "searchTaxa", "Search cached taxa", "taxonomy", public=True, params=[PARAMS["limit"], PARAMS["cursor"], q("q", "Scientific or common name")],
   responses={**resp("Taxa", list_schema("Taxon")), **errs("400")})
op("/taxa/resolve", "post", "resolveTaxon", "Resolve a scientific name via WoRMS/OBIS (cached)", "taxonomy", request=body(ref("ResolveTaxon")),
   responses={**resp("Taxon with sourced facts", ref("TaxonWithFacts")), **errs("400", "401", "404"), "502": {"description": "Provider unavailable", "content": PROBLEM}},
   description="Every fact carries provider, record id, URL and license. Missing fields mean UNKNOWN; nothing is invented.")
op("/taxa/{id}", "get", "getTaxon", "Get a cached taxon", "taxonomy", public=True, params=[path_param("id")], responses={**resp("Taxon", ref("Taxon")), **errs("404")})
op("/taxa/{id}/facts", "get", "getTaxonFacts", "Sourced biological facts", "taxonomy", public=True, params=[path_param("id")], responses={**resp("Facts with attribution", ref("TaxonWithFacts")), **errs("404")})

# ── reef ─────────────────────────────────────────────────────────────────────
crud("/reef-entities", "reef", "ReefEntity", "reef entity", filters=[q("project_id"), q("plot_id"), q("kind"), q("status"), q("taxon_id"), q("code")], public_read=False,
     extra_list_desc="Codes (COR-0027) are unique per project; omit code on create to have the next one allocated.")
op("/reef-entities/{id}/history", "get", "getEntityHistory", "Longitudinal history of a reef entity", "reef", params=[path_param("id")],
   responses={**resp("Chronological observations, identifications, matches and reviews. Gaps are coverage gaps, not change.", ref("EntityHistory")), **errs("404")})
op("/reef-entities/{id}/reviews", "get", "listEntityReviews", "Reviews of a reef entity", "reviews", params=[path_param("id")], responses={**resp("Reviews", items_schema("Review")), **errs("404")})
crud("/observations", "reef", "Observation", "observation", filters=[q("survey_id"), q("project_id"), q("plot_id"), q("dive_id"), q("entity_id"), q("verification_state"), q("unmatched", typ="boolean")], public_read=False)
op("/observations/{id}/match-proposals", "get", "listObservationProposals", "Ranked match candidates for an observation", "reef", params=[path_param("id")],
   responses={**resp("Candidates with component scores", list_schema("MatchProposal")), **errs("404")})
op("/observations/{id}/reviews", "get", "listObservationReviews", "Reviews of an observation", "reviews", params=[path_param("id")], responses={**resp("Reviews", items_schema("Review")), **errs("404")})
op("/observations/{id}/reviews", "post", "reviewObservation", "Append a verification decision", "reviews", params=[path_param("id")], request=body(ref("ReviewRequest")),
   responses={**resp("Review", ref("Review"), "201"), **errs("400", "401", "403", "404")})
op("/match-proposals", "get", "listMatchProposals", "List match proposals", "reef", params=[PARAMS["limit"], PARAMS["cursor"], q("observation_id"), q("candidate_entity_id"), q("status"), q("method")],
   responses={**resp("Proposals", list_schema("MatchProposal")), **errs("400", "401")})
op("/match-proposals", "post", "createMatchProposal", "Record a ranked candidate match", "reef", request=body(ref("MatchProposal")),
   responses={**resp("Created", ref("MatchProposal"), "201"), **errs("400", "401", "403")})
op("/match-proposals/{id}", "get", "getMatchProposal", "Get a match proposal", "reef", params=[path_param("id")], responses={**resp("Proposal", ref("MatchProposal")), **errs("404")})
op("/match-proposals/{id}/decision", "post", "decideMatch", "Confirm, reject or leave a match unverified", "reef", params=[path_param("id")], request=body(ref("MatchDecision")),
   responses={**resp("Updated proposal", ref("MatchProposal")), **errs("400", "401", "403", "404")},
   description="Confirming links the observation to the entity and supersedes sibling proposals. Entities are never merged automatically.")

# ── contributions ────────────────────────────────────────────────────────────
op("/contributions", "get", "listContributions", "List contributions", "contributions", params=[PARAMS["limit"], PARAMS["cursor"], q("dive_id"), q("project_id"), q("plot_id"), q("status"), q("mine", typ="boolean")],
   responses={**resp("Contributions", list_schema("Contribution")), **errs("400", "401")})
op("/contributions", "post", "createContribution", "Offer a dive to a project", "contributions", request=body(ref("Contribution")),
   responses={**resp("Created (status OFFERED until consent)", ref("Contribution"), "201"), **errs("400", "401", "403", "409")})
op("/contributions/{id}", "get", "getContribution", "Get a contribution", "contributions", params=[path_param("id")], responses={**resp("Contribution", ref("Contribution")), **errs("404")})
op("/contributions/{id}", "patch", "updateContribution", "Review or annotate a contribution", "contributions", params=[path_param("id")],
   request=body(obj(props={"status": enum(["UNDER_REVIEW", "REVIEWED", "USED"]), "review_note": s(), "usage_note": s(), "version": i()})),
   responses={**resp("Updated", ref("Contribution")), **errs("400", "401", "403", "404", "409")})
op("/contributions/{id}/consent", "post", "consentContribution", "Give or withhold explicit consent", "contributions", params=[path_param("id")], request=body(ref("Consent")),
   responses={**resp("Updated", ref("Contribution")), **errs("400", "401", "403", "404")})

# ── provenance ───────────────────────────────────────────────────────────────
op("/provenance/{subject_type}/{subject_id}/events", "get", "listProvenanceEvents", "Provenance events of a record", "provenance", public=True,
   params=[path_param("subject_type"), path_param("subject_id")], responses={**resp("Events, oldest first", items_schema("ProvenanceEvent")), **errs("400", "404")})
op("/provenance/{subject_type}/{subject_id}/visibility", "get", "listVisibilityPolicies", "Visibility history of a record", "provenance", public=True,
   params=[path_param("subject_type"), path_param("subject_id")], responses={**resp("Policies, oldest first", items_schema("VisibilityPolicy")), **errs("400", "404")})
op("/provenance/events", "post", "createProvenanceEvent", "Append a provenance event", "provenance", request=body(ref("ProvenanceEvent")),
   responses={**resp("Created", ref("ProvenanceEvent"), "201"), **errs("400", "401", "404")})

# ── sync ─────────────────────────────────────────────────────────────────────
op("/sync/push", "post", "syncPush", "Push a batch of local changes", "sync", request=body(ref("SyncPush")),
   responses={**resp("Per-change results", ref("SyncPushResponse")), **errs("400", "401")},
   description="Idempotent by change_id. base_version must match the server version; otherwise the result is `conflict` with the current record for explicit resolution. Append-only types never conflict.")
op("/sync/pull", "get", "syncPull", "Pull changes visible to the caller", "sync",
   params=[q("cursor", "Sequence number to continue after (0 = from the beginning)"), q("limit", typ="integer"), {"name": "entity_type", "in": "query", "schema": arr(s()), "style": "form", "explode": True}],
   responses={**resp("Change feed", ref("SyncPullResponse")), **errs("400", "401")})
op("/sync/status", "get", "syncStatus", "Server cursor and synchronizable types", "sync", responses={**resp("Status", ref("SyncStatus")), **errs("401")})


DOC = {
    "openapi": "3.1.0",
    "info": {
        "title": "ReefChronicle API",
        "version": "0.2.0",
        "description": (
            "Shared backend for metadata synchronization, organizations, conservation projects, derived observations, "
            "shared media, taxonomy caching and collaboration.\n\n"
            "This API never accepts or processes video for AI analysis. Heavy processing runs locally on the desktop. "
            "Original video stays local by default; media derivatives are uploaded only with explicit per-item consent "
            "through pre-signed object-storage URLs.\n\n"
            "**Authentication:** OAuth2/OIDC bearer tokens (authorization code + PKCE) from any standards-compliant issuer. "
            "Local development uses the embedded issuer at `/dev/oidc` (ADR-0011).\n\n"
            "**Authorization** is enforced server-side on every path; missing or invisible records answer 404. Coordinates "
            "are generalized per viewer (`location_precision`).\n\n"
            "**Pagination:** `limit` (1–200) and an opaque `cursor`; responses carry `next_cursor` when more rows exist. "
            "Lists are newest-first by id (UUIDv7).\n\n"
            "**Concurrency:** editable records carry `version`; PUT/PATCH must send the current version (body or If-Match) "
            "and receive 409 with `current` on conflicts.\n\n"
            "**Errors** use RFC 9457 `application/problem+json`.\n\n"
            "This file is generated by `services/api/openapi/generate.py`; the TypeScript client in packages/api-client is "
            "generated from it (`pnpm generate:api`)."
        ),
    },
    "servers": [{"url": "http://localhost:8080", "description": "Local development"}],
    "security": [{"bearerAuth": []}],
    "tags": [{"name": t} for t in ["ops", "users", "organizations", "projects", "dives", "media", "analysis", "taxonomy", "reef", "reviews", "contributions", "provenance", "sync"]],
    "paths": PATHS,
    "components": {
        "securitySchemes": {
            "bearerAuth": {
                "type": "http", "scheme": "bearer", "bearerFormat": "JWT",
                "description": "Access token from the configured OIDC issuer (OIDC_ISSUER_URL / OIDC_AUDIENCE) or the embedded development issuer.",
            }
        },
        "schemas": SCHEMAS,
    },
}


# ── YAML emitter (strict subset: maps, lists, scalars) ───────────────────────

def scalar(v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if v is None:
        return "null"
    if isinstance(v, (int, float)):
        return json.dumps(v)
    if isinstance(v, str):
        if v == "" or v.strip() != v or v[0] in "!&*?|>'\"%@`#,[]{}-" or ":" in v or "#" in v or "\n" in v or v.lower() in ("true", "false", "null", "yes", "no", "on", "off", "~") or v[0].isdigit():
            return json.dumps(v, ensure_ascii=False)
        return v
    raise TypeError(type(v))


def key(k):
    if k.startswith("$") or ":" in k or k[0].isdigit() or k in ("on", "off", "yes", "no", "true", "false", "null"):
        return json.dumps(k)
    return k


def emit(v, indent=0, out=None):
    out = out if out is not None else []
    pad = "  " * indent
    if isinstance(v, dict):
        if not v:
            out.append(pad + "{}")
            return out
        for k, val in v.items():
            if isinstance(val, dict) and val:
                out.append(f"{pad}{key(k)}:")
                emit(val, indent + 1, out)
            elif isinstance(val, list) and val:
                out.append(f"{pad}{key(k)}:")
                emit(val, indent + 1, out)
            elif isinstance(val, dict):
                out.append(f"{pad}{key(k)}: {{}}")
            elif isinstance(val, list):
                out.append(f"{pad}{key(k)}: []")
            elif isinstance(val, str) and "\n" in val:
                out.append(f"{pad}{key(k)}: |")
                for line in val.split("\n"):
                    out.append(f"{pad}  {line}" if line else "")
            else:
                out.append(f"{pad}{key(k)}: {scalar(val)}")
    elif isinstance(v, list):
        for item in v:
            if isinstance(item, (dict, list)) and item:
                sub = emit(item, indent + 1)
                out.append(f"{pad}- {sub[0].lstrip()}")
                out.extend(sub[1:])
            else:
                out.append(f"{pad}- {scalar(item) if not isinstance(item, (dict, list)) else ('{}' if isinstance(item, dict) else '[]')}")
    else:
        out.append(pad + scalar(v))
    return out


def main():
    lines = emit(DOC)
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    ops = sum(len(m) for m in PATHS.values())
    print(f"wrote {OUT} ({len(PATHS)} paths, {ops} operations, {len(SCHEMAS)} schemas)")


if __name__ == "__main__":
    main()
