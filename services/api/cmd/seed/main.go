// Command seed loads an idempotent demonstration dataset into the development database:
// dev users (matching the embedded OIDC issuer), one organization with a project, a site,
// two plots, persistent reef entities observed on three dates with match proposals, and two
// dives with encounters and identifications.
//
//	DATABASE_URL=postgres://... go run ./cmd/seed
//
// The data is illustrative. Taxa inserted here are cached reference rows; biological facts
// are only added by the taxonomy providers at runtime, never invented by the seed.
package main

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"time"

	"github.com/jackc/pgx/v5/pgxpool"

	"reefchronicle/services/api/internal/auth"
	"reefchronicle/services/api/internal/authz"
	"reefchronicle/services/api/internal/config"
	"reefchronicle/services/api/internal/entity"
	"reefchronicle/services/api/internal/modules/analysis"
	"reefchronicle/services/api/internal/modules/contributions"
	"reefchronicle/services/api/internal/modules/dives"
	"reefchronicle/services/api/internal/modules/orgs"
	"reefchronicle/services/api/internal/modules/projects"
	"reefchronicle/services/api/internal/modules/reef"
	"reefchronicle/services/api/internal/platform/migrate"
	"reefchronicle/services/api/internal/platform/oidc"
	"reefchronicle/services/api/internal/platform/postgres"
	"reefchronicle/services/api/migrations"
)

// Fixed UUIDv7-shaped identifiers keep the seed idempotent across runs.
func id(n int) string { return fmt.Sprintf("0193a5ee-0000-7000-8000-%012d", n) }

const (
	userDiver      = 1
	userDiver2     = 2
	userAdmin      = 3
	userResearcher = 4
	userReviewer   = 5
	orgID          = 10
	projectID      = 20
	siteID         = 30
	plotP01        = 40
	plotP02        = 41
	taxonTurtle    = 50
	taxonAcropora  = 51
	taxonPorites   = 52
	taxonManta     = 53
	entityCor1     = 60
	entityCor2     = 61
	entityCor3     = 62
	dive1          = 70
	dive2          = 71
	media1         = 80
	media2         = 81
	encounter1     = 90
	encounter2     = 91
	encounter3     = 92
	survey1        = 100 // + date index
	observation1   = 120 // + sequence
	proposal1      = 150
	contribution1  = 170
)

func main() {
	if err := run(); err != nil {
		fmt.Fprintln(os.Stderr, "seed:", err)
		os.Exit(1)
	}
}

func run() error {
	cfg, err := config.Load(os.Getenv)
	if err != nil {
		return err
	}
	if cfg.DatabaseURL == "" {
		return errors.New("DATABASE_URL is required")
	}
	if cfg.Env == "production" {
		return errors.New("refusing to seed demonstration data in production")
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Minute)
	defer cancel()
	pool, err := postgres.NewPool(ctx, cfg.DatabaseURL)
	if err != nil {
		return err
	}
	defer pool.Close()
	if _, err := migrate.Up(ctx, pool, migrations.FS); err != nil {
		return err
	}
	s := &seeder{ctx: ctx, db: pool, issuer: cfg.PublicBaseURL + "/dev/oidc"}
	return s.run()
}

type seeder struct {
	ctx    context.Context
	db     *pgxpool.Pool
	issuer string
	admin  *auth.Principal
	diver  *auth.Principal
	diver2 *auth.Principal
	resear *auth.Principal
	revwr  *auth.Principal
}

func (s *seeder) run() error {
	if err := s.users(); err != nil {
		return err
	}
	if err := s.organization(); err != nil {
		return err
	}
	if err := s.taxa(); err != nil {
		return err
	}
	if err := s.reefHistory(); err != nil {
		return err
	}
	if err := s.divesAndEncounters(); err != nil {
		return err
	}
	fmt.Println("seed: demonstration data is in place")
	fmt.Printf("seed: sign in at %s/authorize (any dev persona); org 'reef-guardians', project 'coral-watch-nusa'\n", s.issuer)
	return nil
}

func (s *seeder) users() error {
	personas := map[int]oidc.DevUser{}
	for i, u := range oidc.DefaultDevUsers {
		personas[[]int{userDiver, userDiver2, userAdmin, userResearcher, userReviewer}[i]] = u
	}
	for n, u := range personas {
		if _, err := s.db.Exec(s.ctx, `INSERT INTO users (id, oidc_issuer, oidc_subject, email, display_name, global_role, profile_visibility)
			VALUES ($1, $2, $3, $4, $5, 'USER', 'PUBLIC') ON CONFLICT (oidc_issuer, oidc_subject) DO UPDATE SET email = EXCLUDED.email, display_name = EXCLUDED.display_name`,
			id(n), s.issuer, u.Subject, u.Email, u.Name); err != nil {
			return fmt.Errorf("user %s: %w", u.Subject, err)
		}
	}
	// The dev issuer may already have created a user row with a generated id; resolve the
	// real ids by subject so memberships point at the right rows.
	resolve := func(subject string) (string, error) {
		var uid string
		err := s.db.QueryRow(s.ctx, `SELECT id FROM users WHERE oidc_issuer = $1 AND oidc_subject = $2`, s.issuer, subject).Scan(&uid)
		return uid, err
	}
	ids := map[int]string{}
	for n, u := range personas {
		uid, err := resolve(u.Subject)
		if err != nil {
			return err
		}
		ids[n] = uid
	}
	member := func(uid, role string) []auth.Membership { return []auth.Membership{{OrgID: id(orgID), Role: role}} }
	s.admin = &auth.Principal{UserID: ids[userAdmin], GlobalRole: "USER", Members: member(ids[userAdmin], authz.RoleOrgAdmin)}
	s.resear = &auth.Principal{UserID: ids[userResearcher], GlobalRole: "USER", Members: member(ids[userResearcher], authz.RoleResearcher)}
	s.revwr = &auth.Principal{UserID: ids[userReviewer], GlobalRole: "USER", Members: member(ids[userReviewer], authz.RoleReviewer)}
	s.diver = &auth.Principal{UserID: ids[userDiver], GlobalRole: "USER", Members: member(ids[userDiver], authz.RoleContributor)}
	s.diver2 = &auth.Principal{UserID: ids[userDiver2], GlobalRole: "USER"}
	return nil
}

func (s *seeder) organization() error {
	org := &orgs.Organization{Slug: "reef-guardians", Name: "Reef Guardians", Kind: "CONSERVATION_ORG",
		Description: "Demonstration conservation organization monitoring restored coral in the Nusa islands.",
		WebsiteURL:  ptr("https://example.org/reef-guardians"), DonationURL: ptr("https://example.org/reef-guardians/donate"),
		CountryCode: ptr("ID"), Visibility: authz.Public}
	org.ID = id(orgID)
	if err := s.create(orgs.Store, s.admin, org); err != nil {
		return err
	}
	for i, m := range []struct {
		p    *auth.Principal
		role string
	}{{s.admin, authz.RoleOrgAdmin}, {s.resear, authz.RoleResearcher}, {s.revwr, authz.RoleReviewer}, {s.diver, authz.RoleContributor}} {
		mem := &orgs.Membership{OrgID: id(orgID), UserID: m.p.UserID, Role: m.role, Status: "ACTIVE"}
		mem.ID = id(11 + i)
		if _, err := s.db.Exec(s.ctx, `INSERT INTO memberships (id, org_id, user_id, role, status) VALUES ($1,$2,$3,$4,'ACTIVE')
			ON CONFLICT (org_id, user_id) DO UPDATE SET role = EXCLUDED.role, status = 'ACTIVE', deleted_at = NULL`, mem.ID, mem.OrgID, mem.UserID, mem.Role); err != nil {
			return err
		}
	}
	started := time.Date(2025, 1, 15, 0, 0, 0, 0, time.UTC)
	proj := &projects.Project{OrgID: id(orgID), Slug: "coral-watch-nusa", Name: "Coral Watch Nusa",
		Description: "Repeat video surveys of two restoration plots to follow individual coral colonies over time.",
		Status:      "ACTIVE", StartedOn: &started, Visibility: authz.Public, LocationVisibility: authz.PublicApproximate, AcceptsContributions: true}
	proj.ID = id(projectID)
	if err := s.create(projects.ProjectStore, s.admin, proj); err != nil {
		return err
	}
	site := &projects.Site{OrgID: ptr(id(orgID)), Name: "Crystal Bay", CountryCode: ptr("ID"), Region: ptr("Nusa Penida, Bali"),
		Latitude: ptr(-8.7147), Longitude: ptr(115.4573), LocationPrecisionM: ptr(250.0), Description: "Sheltered bay with a restoration nursery on the eastern slope.",
		DepthMinM: ptr(4.0), DepthMaxM: ptr(28.0), Sensitive: false, Visibility: authz.PublicApproximate}
	site.ID = id(siteID)
	if err := s.create(projects.SiteStore, s.admin, site); err != nil {
		return err
	}
	for i, pl := range []*projects.Plot{
		{Code: "P01", Name: "Nursery table north", Description: "Six restoration tables, 8–11 m.", DepthMinM: ptr(8.0), DepthMaxM: ptr(11.0),
			Latitude: ptr(-8.71402), Longitude: ptr(115.45801), RadiusM: ptr(25.0), Landmarks: json.RawMessage(`[{"id":"L1","name":"Mooring block","description":"Concrete block with yellow rope"},{"id":"L2","name":"Barrel sponge","description":"Large barrel sponge at the north edge"}]`)},
		{Code: "P02", Name: "Natural slope transect", Description: "20 m transect along the natural slope, 12–16 m.", DepthMinM: ptr(12.0), DepthMaxM: ptr(16.0),
			Latitude: ptr(-8.71455), Longitude: ptr(115.45880), RadiusM: ptr(40.0), Landmarks: json.RawMessage(`[{"id":"L3","name":"Overhang","description":"Small overhang with glassfish"}]`)},
	} {
		pl.OrgID, pl.ProjectID, pl.SiteID, pl.Visibility = id(orgID), id(projectID), id(siteID), authz.ResearchOnly
		pl.ID = id([]int{plotP01, plotP02}[i])
		if err := s.create(projects.PlotStore, s.admin, pl); err != nil {
			return err
		}
	}
	return nil
}

func (s *seeder) taxa() error {
	rows := []struct {
		n                int
		aphia            *int
		name             string
		rank             string
		k, p, c, o, f, g string
		species          *string
		common           string
	}{
		// AphiaID 137206 verified against WoRMS on 2026-12-19.
		{taxonTurtle, ptr(137206), "Chelonia mydas", "species", "Animalia", "Chordata", "", "Testudines", "Cheloniidae", "Chelonia", ptr("Chelonia mydas"), "green sea turtle"},
		{taxonAcropora, nil, "Acropora", "genus", "Animalia", "Cnidaria", "Hexacorallia", "Scleractinia", "Acroporidae", "Acropora", nil, "staghorn corals"},
		{taxonPorites, nil, "Porites", "genus", "Animalia", "Cnidaria", "Hexacorallia", "Scleractinia", "Poritidae", "Porites", nil, "finger / boulder corals"},
		{taxonManta, nil, "Mobula alfredi", "species", "Animalia", "Chordata", "Elasmobranchii", "Myliobatiformes", "Mobulidae", "Mobula", ptr("Mobula alfredi"), "reef manta ray"},
	}
	for _, t := range rows {
		common, _ := json.Marshal([]map[string]string{{"name": t.common, "language": "eng", "source": "seed"}})
		if _, err := s.db.Exec(s.ctx, `INSERT INTO taxa (id, aphia_id, scientific_name, rank, kingdom, phylum, class, "order", family, genus, species, common_names, source_provider, source_record_id, retrieved_at)
			VALUES ($1,$2,$3,$4,$5,$6,NULLIF($7,''),$8,$9,$10,$11,$12,'seed',NULL,NULL) ON CONFLICT (id) DO NOTHING`,
			id(t.n), t.aphia, t.name, t.rank, t.k, t.p, t.c, t.o, t.f, t.g, t.species, common); err != nil {
			return fmt.Errorf("taxon %s: %w", t.name, err)
		}
	}
	return nil
}

func (s *seeder) reefHistory() error {
	dates := []time.Time{
		time.Date(2025, 7, 12, 2, 30, 0, 0, time.UTC),
		time.Date(2026, 1, 18, 3, 10, 0, 0, time.UTC),
		time.Date(2026, 7, 9, 2, 45, 0, 0, time.UTC),
	}
	entities := []*reef.Entity{
		{Code: "COR-0001", Kind: "RESTORATION_COLONY", Name: ptr("Table A, fragment 3"), Description: "Acropora fragment on the north table.", TaxonID: ptr(id(taxonAcropora)), DepthM: ptr(9.2), PlotID: ptr(id(plotP01))},
		{Code: "COR-0002", Kind: "RESTORATION_COLONY", Name: ptr("Table B, fragment 1"), Description: "Acropora fragment, branching, next to the mooring block.", TaxonID: ptr(id(taxonAcropora)), DepthM: ptr(9.8), PlotID: ptr(id(plotP01))},
		{Code: "COR-0003", Kind: "CORAL_COLONY", Name: ptr("Porites boulder"), Description: "Natural Porites colony on the slope transect.", TaxonID: ptr(id(taxonPorites)), DepthM: ptr(13.5), PlotID: ptr(id(plotP02))},
	}
	for i, e := range entities {
		e.ID = id([]int{entityCor1, entityCor2, entityCor3}[i])
		e.OrgID, e.ProjectID, e.Status, e.Visibility = id(orgID), id(projectID), "ACTIVE", authz.ResearchOnly
		e.FirstObservedAt = &dates[0]
		if err := s.create(reef.EntityStore, s.resear, e); err != nil {
			return err
		}
	}
	conditions := map[int][]string{
		0: {`{}`, `{"apparent_growth":{"flag":true,"note":"Branches visibly longer than reference image"}}`, `{"possible_bleaching":{"flag":true,"note":"Pale tips on two branches; water 30.5 °C"}}`},
		1: {`{}`, `{}`, `{"fragmentation":{"flag":true,"note":"One branch broken, fragment lying on table"}}`},
		2: {`{}`, `{}`, `{}`},
	}
	seq := 0
	for di, date := range dates {
		plot := id(plotP01)
		for ei := range entities {
			if ei == 2 {
				plot = id(plotP02)
			}
			sv := &projects.Survey{OrgID: id(orgID), ProjectID: id(projectID), PlotID: plot, SurveyedAt: date, SurveyorUserID: s.resear.UserID,
				Method: "VIDEO_TRANSECT", Notes: "Seeded survey", Status: "SUBMITTED", Visibility: authz.ResearchOnly}
			sv.ID = id(survey1 + di*2 + boolInt(ei == 2))
			if err := s.create(projects.SurveyStore, s.resear, sv); err != nil {
				return err
			}
			obs := &reef.Observation{OwnerUserID: s.resear.UserID, OrgID: ptr(id(orgID)), SurveyID: ptr(sv.ID), ProjectID: ptr(id(projectID)), PlotID: ptr(plot),
				EntityID: ptr(entities[ei].ID), ObservedAt: date, DepthM: entities[ei].DepthM, DepthSource: ptr("DIVE_COMPUTER_FIT"),
				Condition: json.RawMessage(conditions[ei][di]), CoverageNote: "Full colony visible", Notes: "Seeded observation", VerificationState: "EXPERT_VERIFIED", Visibility: authz.ResearchOnly}
			if di == 2 {
				obs.VerificationState = "AI_UNVERIFIED"
			}
			obs.ID = id(observation1 + seq)
			if err := s.create(reef.ObservationStore, s.resear, obs); err != nil {
				return err
			}
			if di == 2 { // latest survey: ranked, unverified match proposals to illustrate review
				for rank, cand := range []int{ei, (ei + 1) % 3} {
					status := "UNVERIFIED"
					comps := `{"visual":0.89,"shape":0.76,"taxonomy":0.95,"plot":1.0,"depth":0.84,"landmark":null}`
					score := 82.0
					if rank == 1 {
						comps = `{"visual":0.61,"shape":0.58,"taxonomy":0.95,"plot":0.4,"depth":0.7,"landmark":null}`
						score = 54.0
					}
					mp := &reef.MatchProposal{OwnerUserID: s.resear.UserID, OrgID: ptr(id(orgID)), ObservationID: obs.ID, CandidateEntityID: entities[cand].ID,
						Rank: rank + 1, OverallScore: score, Components: json.RawMessage(comps), Method: "COMBINED", Status: status, Visibility: authz.ResearchOnly}
					mp.ID = id(proposal1 + seq*2 + rank)
					if err := s.create(reef.MatchStore, s.resear, mp); err != nil {
						return err
					}
				}
			}
			seq++
		}
	}
	return nil
}

func (s *seeder) divesAndEncounters() error {
	d1 := &dives.Dive{OwnerUserID: s.diver.UserID, DiveNumber: ptr(142), StartedAt: time.Date(2026, 7, 9, 1, 50, 0, 0, time.UTC), Timezone: "Asia/Makassar",
		SiteID: ptr(id(siteID)), SiteName: ptr("Crystal Bay"), SurfaceLatitude: ptr(-8.7143), SurfaceLongitude: ptr(115.4579), LocationSource: ptr("MANUAL"),
		DurationS: ptr(3120.0), MaxDepthM: ptr(18.4), AvgDepthM: ptr(11.2), WaterTempC: ptr(28.0), VisibilityM: ptr(20.0), Current: ptr("LIGHT"),
		Buddies: json.RawMessage(`["Sam Secondo"]`), Divemaster: ptr("Ketut"), OperatorName: ptr("Nusa Dive Co."), Equipment: json.RawMessage(`["GoPro HERO12","Shearwater Peregrine"]`),
		Notes: "Turtle at the nursery, manta cruising past the slope.", Visibility: authz.PublicApproximate}
	d1.ID = id(dive1)
	if err := s.create(dives.DiveStore, s.diver, d1); err != nil {
		return err
	}
	d2 := &dives.Dive{OwnerUserID: s.diver.UserID, DiveNumber: ptr(143), StartedAt: time.Date(2026, 7, 10, 2, 5, 0, 0, time.UTC), Timezone: "Asia/Makassar",
		SiteID: ptr(id(siteID)), SiteName: ptr("Crystal Bay"), SurfaceLatitude: ptr(-8.7145), SurfaceLongitude: ptr(115.4581), LocationSource: ptr("GPMF"),
		DurationS: ptr(2880.0), MaxDepthM: ptr(16.0), AvgDepthM: ptr(10.4), WaterTempC: ptr(27.5), Buddies: json.RawMessage(`[]`), Equipment: json.RawMessage(`[]`),
		Notes: "Second pass over the restoration tables.", Visibility: authz.Private}
	d2.ID = id(dive2)
	if err := s.create(dives.DiveStore, s.diver, d2); err != nil {
		return err
	}
	for i, m := range []*dives.MediaAsset{
		{DiveID: ptr(d1.ID), Kind: "VIDEO", SHA256: "3f2c9d7e2b6c0d2e1a4f8e9c7b6a5d4c3b2a1f0e9d8c7b6a5f4e3d2c1b0a9f8e", FileName: "GX010142.MP4", FileSizeBytes: ptr(int64(3_812_000_000)),
			Container: ptr("mov,mp4,m4a,3gp,3g2,mj2"), VideoCodec: ptr("hevc"), Width: ptr(3840), Height: ptr(2160), FpsNum: ptr(30000), FpsDen: ptr(1001), DurationS: ptr(1482.3),
			CameraMake: ptr("GoPro"), CameraModel: ptr("HERO12 Black"), Source: "LOCAL_FILE", Visibility: authz.PublicApproximate, ShareThumbnail: true},
		{DiveID: ptr(d2.ID), Kind: "VIDEO", SHA256: "a1b2c3d4e5f60718293a4b5c6d7e8f901a2b3c4d5e6f708192a3b4c5d6e7f809", FileName: "GX010143.MP4", FileSizeBytes: ptr(int64(2_510_000_000)),
			Container: ptr("mov,mp4,m4a,3gp,3g2,mj2"), VideoCodec: ptr("hevc"), Width: ptr(3840), Height: ptr(2160), FpsNum: ptr(30000), FpsDen: ptr(1001), DurationS: ptr(1120.0),
			CameraMake: ptr("GoPro"), CameraModel: ptr("HERO12 Black"), Source: "LOCAL_FILE", Visibility: authz.Private},
	} {
		m.OwnerUserID = s.diver.UserID
		m.ID = id([]int{media1, media2}[i])
		if err := s.create(dives.MediaStore, s.diver, m); err != nil {
			return err
		}
	}
	type enc struct {
		n        int
		dive     string
		media    string
		kind     string
		cat      string
		start    float64
		end      float64
		taxon    string
		display  string
		rank     string
		ranks    string
		state    string
		passport bool
	}
	encs := []enc{
		{encounter1, d1.ID, id(media1), "ANIMAL_SIGHTING", "turtle", 512.3, 548.9, id(taxonTurtle), "Chelonia mydas", "species",
			`{"kingdom":{"name":"Animalia","confidence":0.99},"phylum":{"name":"Chordata","confidence":0.98},"order":{"name":"Testudines","confidence":0.97},"family":{"name":"Cheloniidae","confidence":0.93},"genus":{"name":"Chelonia","confidence":0.88},"species":{"name":"Chelonia mydas","confidence":0.81}}`, "USER_CONFIRMED", true},
		{encounter2, d1.ID, id(media1), "ANIMAL_SIGHTING", "ray", 1210.0, 1236.5, id(taxonManta), "Mobula sp.", "genus",
			`{"kingdom":{"name":"Animalia","confidence":0.99},"class":{"name":"Elasmobranchii","confidence":0.95},"family":{"name":"Mobulidae","confidence":0.9},"genus":{"name":"Mobula","confidence":0.84},"species":{"name":"Mobula alfredi","confidence":0.42}}`, "AI_UNVERIFIED", true},
		{encounter3, d1.ID, id(media1), "REEF_FEATURE", "branching coral", 420.0, 455.0, id(taxonAcropora), "Acropora sp.", "genus",
			`{"kingdom":{"name":"Animalia","confidence":0.99},"phylum":{"name":"Cnidaria","confidence":0.97},"order":{"name":"Scleractinia","confidence":0.95},"family":{"name":"Acroporidae","confidence":0.9},"genus":{"name":"Acropora","confidence":0.86},"species":{"name":"Acropora millepora","confidence":0.39}}`, "AI_UNVERIFIED", false},
	}
	for _, e := range encs {
		rec := &analysis.Encounter{OwnerUserID: s.diver.UserID, DiveID: e.dive, MediaAssetID: ptr(e.media), Kind: e.kind, StartS: ptr(e.start), EndS: ptr(e.end),
			Category: ptr(e.cat), VerificationState: e.state, Visibility: authz.PublicApproximate}
		if e.passport {
			t := time.Date(2026, 7, 9, 12, 0, 0, 0, time.UTC)
			rec.PassportAddedAt = &t
		}
		rec.ID = id(e.n)
		if err := s.create(analysis.EncounterStore, s.diver, rec); err != nil {
			return err
		}
		ident := &analysis.Identification{OwnerUserID: s.diver.UserID, SubjectType: "ENCOUNTER", SubjectID: rec.ID, TaxonID: ptr(e.taxon),
			Ranks: json.RawMessage(e.ranks), DisplayName: e.display, DisplayRank: ptr(e.rank), Alternatives: json.RawMessage(`[]`), Source: "AI", VerificationState: "AI_UNVERIFIED"}
		ident.ID = id(e.n + 100)
		if err := s.create(analysis.IdentificationStore, s.diver, ident); err != nil {
			return err
		}
		if e.state == "USER_CONFIRMED" {
			conf := &analysis.Identification{OwnerUserID: s.diver.UserID, SubjectType: "ENCOUNTER", SubjectID: rec.ID, TaxonID: ptr(e.taxon),
				Ranks: json.RawMessage(e.ranks), DisplayName: e.display, DisplayRank: ptr(e.rank), Alternatives: json.RawMessage(`[]`), Source: "USER",
				VerificationState: "USER_CONFIRMED", SupersedesID: ptr(ident.ID)}
			conf.ID = id(e.n + 200)
			if err := s.create(analysis.IdentificationStore, s.diver, conf); err != nil {
				return err
			}
		}
	}
	now := time.Date(2026, 7, 9, 13, 0, 0, 0, time.UTC)
	c := &contributions.Contribution{OwnerUserID: s.diver.UserID, OrgID: id(orgID), DiveID: d1.ID, ProjectID: id(projectID), PlotID: ptr(id(plotP01)),
		Status: "UNDER_REVIEW", ConsentedAt: &now, ObservationIDs: json.RawMessage(`[]`), Visibility: authz.OrganizationOnly}
	c.ID = id(contribution1)
	return s.create(contributions.Store, s.diver, c)
}

// create inserts a record through its store (recording a sync change) unless it exists.
func (s *seeder) create(store interface{}, p *auth.Principal, rec any) error {
	switch st := store.(type) {
	case *entity.Store[orgs.Organization, *orgs.Organization]:
		return createOne(s, st, p, rec.(*orgs.Organization))
	case *entity.Store[projects.Project, *projects.Project]:
		return createOne(s, st, p, rec.(*projects.Project))
	case *entity.Store[projects.Site, *projects.Site]:
		return createOne(s, st, p, rec.(*projects.Site))
	case *entity.Store[projects.Plot, *projects.Plot]:
		return createOne(s, st, p, rec.(*projects.Plot))
	case *entity.Store[projects.Survey, *projects.Survey]:
		return createOne(s, st, p, rec.(*projects.Survey))
	case *entity.Store[reef.Entity, *reef.Entity]:
		return createOne(s, st, p, rec.(*reef.Entity))
	case *entity.Store[reef.Observation, *reef.Observation]:
		return createOne(s, st, p, rec.(*reef.Observation))
	case *entity.Store[reef.MatchProposal, *reef.MatchProposal]:
		return createOne(s, st, p, rec.(*reef.MatchProposal))
	case *entity.Store[dives.Dive, *dives.Dive]:
		return createOne(s, st, p, rec.(*dives.Dive))
	case *entity.Store[dives.MediaAsset, *dives.MediaAsset]:
		return createOne(s, st, p, rec.(*dives.MediaAsset))
	case *entity.Store[analysis.Encounter, *analysis.Encounter]:
		return createOne(s, st, p, rec.(*analysis.Encounter))
	case *entity.Store[analysis.Identification, *analysis.Identification]:
		return createOne(s, st, p, rec.(*analysis.Identification))
	case *entity.Store[contributions.Contribution, *contributions.Contribution]:
		return createOne(s, st, p, rec.(*contributions.Contribution))
	}
	return fmt.Errorf("seed: unsupported store %T", store)
}

func createOne[T any, PT interface {
	*T
	entity.Record
}](s *seeder, st *entity.Store[T, PT], p *auth.Principal, rec PT) error {
	exists, err := postgres.Exists(s.ctx, s.db, st.Table, rec.GetID())
	if err != nil {
		return err
	}
	if exists {
		return nil
	}
	if _, _, err := st.Apply(s.ctx, s.db, p, rec, 0, ""); err != nil {
		return fmt.Errorf("%s %s: %w", st.Type, rec.GetID(), err)
	}
	return nil
}

func ptr[T any](v T) *T { return &v }

func boolInt(b bool) int {
	if b {
		return 1
	}
	return 0
}
