# 0007. S3-compatible object storage (MinIO-compatible in dev)

- Status: Accepted
- Date: 2026-11-16

## Context

The backend needs blob storage for consented thumbnails, images, clips and public assets. It
must not be locked to a cloud vendor.

The original plan was the official MinIO image for local development. Upstream MinIO's
repository was **archived in April 2026**, and the official `minio/minio` and `minio/mc` images
are **no longer publicly pullable** (verified 2026-11-16 against Docker Hub and Quay).

## Decision

- Code talks to storage only through the **S3 API** (endpoint, region, bucket, path-style
  flag, credentials via `S3_*` env vars). No provider-specific features.
- Local development uses **`pgsty/minio:RELEASE.2026-08-04T00-00-00Z`**, a community-maintained
  build of MinIO, pinned to an exact release. The `minio-init` service creates the private
  `reefchronicle-dev` bucket with the `mc` client **bundled in the same pinned image**, so no
  unpinned `latest` tag is needed.
- Ports bind to `127.0.0.1` only. Credentials are dev-only defaults.
- Production: any S3-compatible service (cloud object storage or self-hosted).

## Consequences

- Swapping the dev server is a one-line image change. The fork's newer releases are rebranded
  "Silo", so re-evaluate before bumping.
- Fallback options if the fork stalls: **RustFS** (Apache-2.0, MinIO-like), **SeaweedFS**
  (`weed server -s3`), **Garage**.
- AGPL licensing of MinIO-derived servers is irrelevant for unmodified local dev use, but must
  be reviewed before any production self-hosting choice.

## Alternatives considered

- **Vendor SDK features (presigned POST policies, events) beyond the common S3 subset:** avoided
  to keep portability.
- **Filesystem storage in the API:** doesn't scale horizontally and complicates backups.
