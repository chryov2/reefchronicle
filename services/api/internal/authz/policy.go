// Package authz decides what a Principal may see or change. It is the single place where
// ownership, organization roles, visibility levels and location precision are interpreted.
// Every read and write path in the API must go through it; clients are never trusted.
package authz

import (
	"math"

	"reefchronicle/services/api/internal/auth"
)

// Visibility levels (docs/architecture/privacy.md).
const (
	Private           = "PRIVATE"
	OrganizationOnly  = "ORGANIZATION_ONLY"
	ResearchOnly      = "RESEARCH_ONLY"
	PublicApproximate = "PUBLIC_APPROXIMATE_LOCATION"
	Public            = "PUBLIC"
)

// Visibilities is the ordered list of valid levels.
var Visibilities = []string{Private, OrganizationOnly, ResearchOnly, PublicApproximate, Public}

// ValidVisibility reports whether v is a known level.
func ValidVisibility(v string) bool {
	for _, x := range Visibilities {
		if x == v {
			return true
		}
	}
	return false
}

// Organization roles.
const (
	RoleOrgAdmin          = "ORG_ADMIN"
	RoleProfessionalDiver = "PROFESSIONAL_DIVER"
	RoleResearcher        = "RESEARCHER"
	RoleReviewer          = "REVIEWER"
	RoleContributor       = "CONTRIBUTOR"
	RoleMember            = "MEMBER"
)

// Roles is the list of valid membership roles.
var Roles = []string{RoleOrgAdmin, RoleProfessionalDiver, RoleResearcher, RoleReviewer, RoleContributor, RoleMember}

// ValidRole reports whether r is a known role.
func ValidRole(r string) bool {
	for _, x := range Roles {
		if x == r {
			return true
		}
	}
	return false
}

// Scope describes the access-relevant attributes of a record.
type Scope struct {
	OwnerUserID string
	OrgID       string // owning organization, "" for personal records
	Visibility  string
	// Sensitive marks reef/restoration locations that must never be published precisely.
	Sensitive bool
}

// Precision of coordinates a viewer may receive.
type Precision int

const (
	// PrecisionNone means coordinates are removed entirely.
	PrecisionNone Precision = iota
	// PrecisionApproximate means coordinates are rounded to roughly 10 km.
	PrecisionApproximate
	// PrecisionFull means exact coordinates.
	PrecisionFull
)

// researchRoles may read RESEARCH_ONLY records of their organization.
func isResearchRole(role string) bool {
	return role == RoleOrgAdmin || role == RoleResearcher || role == RoleReviewer || role == RoleProfessionalDiver
}

// IsOwner reports whether p owns the record.
func IsOwner(p *auth.Principal, s Scope) bool {
	return p != nil && s.OwnerUserID != "" && p.UserID == s.OwnerUserID
}

// IsOrgMember reports whether p is an active member of the record's organization.
func IsOrgMember(p *auth.Principal, s Scope) bool {
	return s.OrgID != "" && p.RoleIn(s.OrgID) != ""
}

// HasProjectAccess reports whether p may see research-grade detail of the record's org.
func HasProjectAccess(p *auth.Principal, s Scope) bool {
	return s.OrgID != "" && isResearchRole(p.RoleIn(s.OrgID))
}

// CanRead decides read access. Public levels are readable by anyone, including anonymous.
func CanRead(p *auth.Principal, s Scope) bool {
	if p.IsAdmin() || IsOwner(p, s) {
		return true
	}
	switch s.Visibility {
	case Public, PublicApproximate:
		return true
	case ResearchOnly:
		return HasProjectAccess(p, s)
	case OrganizationOnly:
		return IsOrgMember(p, s)
	default: // PRIVATE or unknown
		return false
	}
}

// CanWrite decides whether p may edit the record. Owners always may; organization
// administrators may edit organization-scoped records.
func CanWrite(p *auth.Principal, s Scope) bool {
	if p == nil {
		return false
	}
	if p.IsAdmin() || IsOwner(p, s) {
		return true
	}
	return s.OrgID != "" && p.RoleIn(s.OrgID) == RoleOrgAdmin
}

// CanManageOrg reports whether p administers the organization.
func CanManageOrg(p *auth.Principal, orgID string) bool {
	return p != nil && (p.IsAdmin() || p.RoleIn(orgID) == RoleOrgAdmin)
}

// CanContributeScience reports whether p may create surveys, observations and reef
// entities inside the organization's projects.
func CanContributeScience(p *auth.Principal, orgID string) bool {
	if p == nil {
		return false
	}
	if p.IsAdmin() {
		return true
	}
	switch p.RoleIn(orgID) {
	case RoleOrgAdmin, RoleProfessionalDiver, RoleResearcher, RoleReviewer, RoleContributor:
		return true
	}
	return false
}

// CanReview reports whether p may change verification states of records in the organization.
func CanReview(p *auth.Principal, orgID string) bool {
	if p == nil {
		return false
	}
	if p.IsAdmin() {
		return true
	}
	switch p.RoleIn(orgID) {
	case RoleOrgAdmin, RoleResearcher, RoleReviewer:
		return true
	}
	return false
}

// ReviewerRole returns the role label recorded on a review made by p in orgID.
func ReviewerRole(p *auth.Principal, orgID string) string {
	if p == nil {
		return ""
	}
	if p.IsAdmin() {
		return "ADMIN"
	}
	if r := p.RoleIn(orgID); r != "" {
		return r
	}
	return "OWNER"
}

// LocationPrecision decides how precisely p may see the record's coordinates.
//
//   - Owners, admins and members with project access: full precision.
//   - Sensitive sites/plots/entities without project access: no coordinates at all, even when
//     the record itself is public. Precise reef coordinates never leak automatically.
//   - PUBLIC_APPROXIMATE_LOCATION for everyone else: approximate (~10 km).
//   - PUBLIC: full precision for non-sensitive records.
//   - Organization members on ORGANIZATION_ONLY records: full precision.
func LocationPrecision(p *auth.Principal, s Scope) Precision {
	if p.IsAdmin() || IsOwner(p, s) || HasProjectAccess(p, s) {
		return PrecisionFull
	}
	if s.Sensitive {
		return PrecisionNone
	}
	switch s.Visibility {
	case Public:
		return PrecisionFull
	case PublicApproximate:
		return PrecisionApproximate
	case OrganizationOnly:
		if IsOrgMember(p, s) {
			return PrecisionFull
		}
	}
	if CanRead(p, s) {
		return PrecisionFull
	}
	return PrecisionNone
}

// approxCellDeg is the rounding grid for approximate coordinates: 0.1° ≈ 11 km at the
// equator, which hides the exact reef while still placing it on a regional map.
const approxCellDeg = 0.1

// Generalize applies precision to a coordinate pair. It returns nil pointers when the
// viewer may not see any location.
func Generalize(lat, lon *float64, prec Precision) (*float64, *float64) {
	if lat == nil || lon == nil {
		return nil, nil
	}
	switch prec {
	case PrecisionFull:
		a, b := *lat, *lon
		return &a, &b
	case PrecisionApproximate:
		a := roundTo(*lat, approxCellDeg)
		b := roundTo(*lon, approxCellDeg)
		return &a, &b
	default:
		return nil, nil
	}
}

func roundTo(v, cell float64) float64 {
	// Round to the center of the containing cell so repeated requests cannot triangulate.
	return math.Floor(v/cell)*cell + cell/2
}
