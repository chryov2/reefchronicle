package authz

import (
	"math"
	"testing"

	"reefchronicle/services/api/internal/auth"
)

var (
	owner      = &auth.Principal{UserID: "owner"}
	stranger   = &auth.Principal{UserID: "stranger"}
	member     = &auth.Principal{UserID: "member", Members: []auth.Membership{{OrgID: "org", Role: RoleMember}}}
	researcher = &auth.Principal{UserID: "researcher", Members: []auth.Membership{{OrgID: "org", Role: RoleResearcher}}}
	orgAdmin   = &auth.Principal{UserID: "admin", Members: []auth.Membership{{OrgID: "org", Role: RoleOrgAdmin}}}
	platform   = &auth.Principal{UserID: "root", GlobalRole: "ADMIN"}
	anonymous  *auth.Principal
)

func scope(vis string, sensitive bool) Scope {
	return Scope{OwnerUserID: "owner", OrgID: "org", Visibility: vis, Sensitive: sensitive}
}

func TestCanReadMatrix(t *testing.T) {
	cases := []struct {
		vis  string
		who  *auth.Principal
		want bool
	}{
		{Private, anonymous, false}, {Private, stranger, false}, {Private, member, false}, {Private, researcher, false}, {Private, owner, true}, {Private, platform, true},
		{OrganizationOnly, anonymous, false}, {OrganizationOnly, stranger, false}, {OrganizationOnly, member, true}, {OrganizationOnly, researcher, true}, {OrganizationOnly, owner, true},
		{ResearchOnly, member, false}, {ResearchOnly, researcher, true}, {ResearchOnly, orgAdmin, true}, {ResearchOnly, stranger, false},
		{PublicApproximate, anonymous, true}, {PublicApproximate, stranger, true},
		{Public, anonymous, true},
	}
	for _, c := range cases {
		name := "anon"
		if c.who != nil {
			name = c.who.UserID
		}
		if got := CanRead(c.who, scope(c.vis, false)); got != c.want {
			t.Errorf("CanRead(%s, %s) = %v, want %v", name, c.vis, got, c.want)
		}
	}
}

func TestCanWrite(t *testing.T) {
	s := scope(Private, false)
	if !CanWrite(owner, s) || !CanWrite(orgAdmin, s) || !CanWrite(platform, s) {
		t.Error("owner, org admin and platform admin must write")
	}
	if CanWrite(member, s) || CanWrite(researcher, s) || CanWrite(stranger, s) || CanWrite(anonymous, s) {
		t.Error("members, researchers, strangers and anonymous must not write")
	}
	personal := Scope{OwnerUserID: "owner", Visibility: Private}
	if CanWrite(orgAdmin, personal) {
		t.Error("org admins must not edit personal records outside their organization")
	}
}

func TestRolesAndReviewers(t *testing.T) {
	if !CanContributeScience(researcher, "org") || !CanContributeScience(orgAdmin, "org") || CanContributeScience(member, "org") || CanContributeScience(stranger, "org") {
		t.Error("science contribution rights wrong")
	}
	if !CanReview(researcher, "org") || CanReview(member, "org") || CanReview(owner, "org") {
		t.Error("review rights wrong")
	}
	if ReviewerRole(researcher, "org") != RoleResearcher || ReviewerRole(owner, "org") != "OWNER" || ReviewerRole(platform, "org") != "ADMIN" {
		t.Error("reviewer role labels wrong")
	}
}

func TestLocationPrecision(t *testing.T) {
	cases := []struct {
		name string
		who  *auth.Principal
		s    Scope
		want Precision
	}{
		{"owner sees full", owner, scope(Private, true), PrecisionFull},
		{"researcher sees sensitive full", researcher, scope(ResearchOnly, true), PrecisionFull},
		{"stranger: public approximate", stranger, scope(PublicApproximate, false), PrecisionApproximate},
		{"anonymous: public approximate", anonymous, scope(PublicApproximate, false), PrecisionApproximate},
		{"anonymous: public full", anonymous, scope(Public, false), PrecisionFull},
		{"sensitive public record hides coordinates", anonymous, scope(Public, true), PrecisionNone},
		{"sensitive public-approx hides coordinates", stranger, scope(PublicApproximate, true), PrecisionNone},
		{"member on sensitive org record: none", member, scope(OrganizationOnly, true), PrecisionNone},
		{"member on org record: full", member, scope(OrganizationOnly, false), PrecisionFull},
		{"stranger on private: none", stranger, scope(Private, false), PrecisionNone},
	}
	for _, c := range cases {
		if got := LocationPrecision(c.who, c.s); got != c.want {
			t.Errorf("%s: got %v want %v", c.name, got, c.want)
		}
	}
}

func TestGeneralizeRoundsToCellCenterAndNeverLeaksPrecise(t *testing.T) {
	lat, lon := -8.71402, 115.45801
	alat, alon := Generalize(&lat, &lon, PrecisionApproximate)
	if alat == nil || alon == nil {
		t.Fatal("approximate must return coordinates")
	}
	if math.Abs(*alat-(-8.75)) > 1e-9 || math.Abs(*alon-115.45) > 1e-9 {
		t.Errorf("rounded to %v,%v; want cell centers -8.75,115.45", *alat, *alon)
	}
	// Two nearby points in the same cell map to the same output (no triangulation).
	lat2, lon2 := -8.7199, 115.4001
	blat, blon := Generalize(&lat2, &lon2, PrecisionApproximate)
	if *blat != *alat || *blon != *alon {
		t.Errorf("points in the same cell must generalize identically: %v,%v vs %v,%v", *alat, *alon, *blat, *blon)
	}
	if nlat, nlon := Generalize(&lat, &lon, PrecisionNone); nlat != nil || nlon != nil {
		t.Error("none must drop coordinates")
	}
	flat, flon := Generalize(&lat, &lon, PrecisionFull)
	if *flat != lat || *flon != lon {
		t.Error("full must preserve coordinates")
	}
	if a, b := Generalize(nil, &lon, PrecisionFull); a != nil || b != nil {
		t.Error("missing input stays missing")
	}
}

func TestValidators(t *testing.T) {
	if !ValidVisibility(Public) || ValidVisibility("public") || !ValidRole(RoleReviewer) || ValidRole("boss") {
		t.Error("validators wrong")
	}
}
