# Privacy and visibility

Status: **enforced in the API** (`internal/authz`); see [docs/api/README.md](../api/README.md#authorization-and-locations).

## Defaults

- Original full-resolution video stays on the diver's computer. Uploading it requires an
  explicit user action, per item.
- Thumbnails, images and clips sync only with explicit permission.
- New records default to `PRIVATE` (`DEFAULT_VISIBILITY` in `@reefchronicle/shared-types`).

## Visibility levels

| Level                         | Who can see it                                                         |
| ----------------------------- | ---------------------------------------------------------------------- |
| `PRIVATE`                     | The owner (and delegated reviewers explicitly granted access)          |
| `ORGANIZATION_ONLY`           | Members of the owning organization (dive shop, NGO, project team)      |
| `RESEARCH_ONLY`               | Approved researchers/reviewers of the associated project               |
| `PUBLIC_APPROXIMATE_LOCATION` | Everyone, with coordinates generalized (for example to site or region) |
| `PUBLIC`                      | Everyone, with full detail                                             |

## Sensitive locations

Reef, restoration and species locations can enable harm (poaching, overvisitation, vandalism of
restoration structures).

- Precise coordinates of reef sites, monitoring plots, restoration structures and Persistent
  Reef Entities **never become public automatically**, including through derived data such as
  tiles, exports, EXIF or embedded video metadata.
- Publishing at `PUBLIC` precision requires an explicit decision by someone with authority over
  the site or project.
- Location generalization happens server-side before data leaves the API: `PUBLIC_APPROXIMATE_LOCATION`
  rounds to the centre of a 0.1° cell (≈11 km); monitoring plots, reef entities and `sensitive` sites
  return no coordinates at all without project access, whatever their visibility. Every response with
  coordinates states its `location_precision`.

## Enforcement

- Authorization is enforced **server-side** in the Go API, on every read path including
  search, list, export and aggregated dashboards. Clients only reflect visibility; they are
  never trusted to enforce it.
- Authentication uses OAuth2/OIDC with PKCE (see [system.md](system.md#authentication-boundary)).
- Visibility changes are recorded with actor and time, like any other edit
  ([ADR-0010](../adr/0010-provenance-and-verification.md)).

## Personal data

- Divers' identities, dive logs and locations are personal data. Collect the minimum, and keep
  deletion and export possible.
- Footage may show other divers. Sharing UI should make that visible before publication.
