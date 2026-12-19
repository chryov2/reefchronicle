package taxonomy

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"time"

	"golang.org/x/time/rate"

	"reefchronicle/services/api/internal/platform/postgres"
)

// httpFetcher performs cached, rate-limited GETs against one provider.
type httpFetcher struct {
	provider  string
	client    *http.Client
	cache     *Cache
	limiter   *rate.Limiter
	userAgent string
}

func (f *httpFetcher) getJSON(ctx context.Context, u string, dst any) (int, error) {
	if body, status, ok := f.cache.Get(ctx, f.provider, u); ok {
		if status == http.StatusNoContent || status == http.StatusNotFound {
			return status, nil
		}
		return status, json.Unmarshal(body, dst)
	}
	if err := f.limiter.Wait(ctx); err != nil {
		return 0, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, u, nil)
	if err != nil {
		return 0, err
	}
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", f.userAgent)
	resp, err := f.client.Do(req)
	if err != nil {
		return 0, fmt.Errorf("%s: %w", f.provider, err)
	}
	defer resp.Body.Close()
	body, err := io.ReadAll(io.LimitReader(resp.Body, 4<<20))
	if err != nil {
		return 0, err
	}
	switch resp.StatusCode {
	case http.StatusOK:
		f.cache.Put(ctx, f.provider, u, body, resp.StatusCode)
		return resp.StatusCode, json.Unmarshal(body, dst)
	case http.StatusNoContent, http.StatusNotFound:
		f.cache.Put(ctx, f.provider, u, []byte("null"), resp.StatusCode)
		return resp.StatusCode, nil
	default:
		return resp.StatusCode, fmt.Errorf("%s: HTTP %d", f.provider, resp.StatusCode)
	}
}

// ── WoRMS ────────────────────────────────────────────────────────────────────

// WoRMS is the World Register of Marine Species REST adapter (names, classification,
// vernaculars, selected attributes). Data: CC BY 4.0, attribution required.
type WoRMS struct {
	f       *httpFetcher
	baseURL string
}

// NewWoRMS builds the adapter. The limiter keeps well under WoRMS' fair-use guidance.
func NewWoRMS(baseURL, userAgent string, cache *Cache, client *http.Client) *WoRMS {
	if client == nil {
		client = &http.Client{Timeout: 15 * time.Second}
	}
	return &WoRMS{baseURL: strings.TrimSuffix(baseURL, "/"), f: &httpFetcher{
		provider: "WoRMS", client: client, cache: cache, userAgent: userAgent, limiter: rate.NewLimiter(rate.Every(300*time.Millisecond), 3)}}
}

// Name implements Provider.
func (w *WoRMS) Name() string { return "WoRMS" }

type aphiaRecord struct {
	AphiaID        int     `json:"AphiaID"`
	URL            string  `json:"url"`
	ScientificName string  `json:"scientificname"`
	Authority      *string `json:"authority"`
	Status         *string `json:"status"`
	Rank           *string `json:"rank"`
	ValidAphiaID   *int    `json:"valid_AphiaID"`
	ValidName      *string `json:"valid_name"`
	Kingdom        *string `json:"kingdom"`
	Phylum         *string `json:"phylum"`
	Class          *string `json:"class"`
	Order          *string `json:"order"`
	Family         *string `json:"family"`
	Genus          *string `json:"genus"`
	Citation       *string `json:"citation"`
	IsMarine       *int    `json:"isMarine"`
}

// Lookup implements Provider.
func (w *WoRMS) Lookup(ctx context.Context, name string) (*Record, error) {
	u := fmt.Sprintf("%s/AphiaRecordsByName/%s?like=false&marine_only=true", w.baseURL, url.PathEscape(name))
	var recs []aphiaRecord
	status, err := w.f.getJSON(ctx, u, &recs)
	if err != nil {
		return nil, err
	}
	if status == http.StatusNoContent || len(recs) == 0 {
		return nil, postgres.ErrNotFound
	}
	// Prefer the accepted record; otherwise follow valid_AphiaID.
	rec := recs[0]
	for _, r := range recs {
		if r.Status != nil && *r.Status == "accepted" {
			rec = r
			break
		}
	}
	if (rec.Status == nil || *rec.Status != "accepted") && rec.ValidAphiaID != nil && *rec.ValidAphiaID != rec.AphiaID {
		var valid aphiaRecord
		if st, err := w.f.getJSON(ctx, fmt.Sprintf("%s/AphiaRecordByAphiaID/%d", w.baseURL, *rec.ValidAphiaID), &valid); err == nil && st == http.StatusOK && valid.AphiaID != 0 {
			rec = valid
		}
	}
	aphia := rec.AphiaID
	t := Taxon{
		AphiaID: &aphia, ScientificName: rec.ScientificName, Rank: lower(rec.Rank), Kingdom: rec.Kingdom, Phylum: rec.Phylum,
		Class: rec.Class, Order: rec.Order, Family: rec.Family, Genus: rec.Genus, Authority: rec.Authority, Status: rec.Status,
		SourceProvider: "WoRMS", SourceRecordID: strPtr(strconv.Itoa(aphia)),
	}
	if t.Rank != nil && *t.Rank == "species" {
		s := rec.ScientificName
		t.Species = &s
	}
	// Vernacular names.
	var vern []struct {
		Vernacular   string `json:"vernacular"`
		LanguageCode string `json:"language_code"`
		Language     string `json:"language"`
	}
	names := []CommonName{}
	if st, err := w.f.getJSON(ctx, fmt.Sprintf("%s/AphiaVernacularsByAphiaID/%d", w.baseURL, aphia), &vern); err == nil && st == http.StatusOK {
		for _, v := range vern {
			names = append(names, CommonName{Name: v.Vernacular, Language: v.LanguageCode, Source: "WoRMS"})
		}
	}
	raw, _ := json.Marshal(names)
	t.CommonNames = raw
	return &Record{Taxon: t}, nil
}

type aphiaAttribute struct {
	MeasurementType  string           `json:"measurementType"`
	MeasurementValue string           `json:"measurementValue"`
	SourceID         *int             `json:"source_id"`
	Reference        *string          `json:"reference"`
	Children         []aphiaAttribute `json:"children"`
}

// Enrich implements Provider: selected WoRMS attributes become sourced facts.
func (w *WoRMS) Enrich(ctx context.Context, t *Taxon) ([]Fact, error) {
	if t.AphiaID == nil {
		return nil, nil
	}
	var attrs []aphiaAttribute
	u := fmt.Sprintf("%s/AphiaAttributesByAphiaID/%d?include_inherited=true", w.baseURL, *t.AphiaID)
	if st, err := w.f.getJSON(ctx, u, &attrs); err != nil || st != http.StatusOK {
		return nil, err
	}
	src := fmt.Sprintf("https://www.marinespecies.org/aphia.php?p=taxdetails&id=%d", *t.AphiaID)
	lic := "CC BY 4.0"
	rec := strconv.Itoa(*t.AphiaID)
	var facts []Fact
	seen := map[string]bool{}
	var walk func(a aphiaAttribute, parent string)
	walk = func(a aphiaAttribute, parent string) {
		key := a.MeasurementType + "=" + a.MeasurementValue
		if !seen[key] {
			seen[key] = true
			switch a.MeasurementType {
			case "IUCN Red List Category":
				facts = append(facts, fact(t.ID, "conservation_status", "IUCN Red List: "+a.MeasurementValue, a, src, rec, lic))
			case "Functional group":
				facts = append(facts, fact(t.ID, "behavior", "Functional group: "+a.MeasurementValue, a, src, rec, lic))
			case "Body size (qualitative)":
				facts = append(facts, fact(t.ID, "description", "Body size: "+a.MeasurementValue, a, src, rec, lic))
			case "Environment", "Habitat", "Substrate":
				facts = append(facts, fact(t.ID, "habitat", a.MeasurementType+": "+a.MeasurementValue, a, src, rec, lic))
			case "Depth range (m)", "Depth range":
				facts = append(facts, fact(t.ID, "depth_range", a.MeasurementValue, a, src, rec, lic))
			case "Species importance to society":
				if a.MeasurementValue == "CITES" || a.MeasurementValue == "Habitats Directive" {
					facts = append(facts, fact(t.ID, "conservation_status", "Listed under: "+a.MeasurementValue, a, src, rec, lic))
				}
			}
		}
		for _, c := range a.Children {
			walk(c, a.MeasurementType)
		}
	}
	for _, a := range attrs {
		walk(a, "")
	}
	return facts, nil
}

func fact(taxonID, field, text string, a aphiaAttribute, src, rec, lic string) Fact {
	raw, _ := json.Marshal(map[string]any{"measurementType": a.MeasurementType, "measurementValue": a.MeasurementValue, "reference": a.Reference})
	return Fact{TaxonID: taxonID, Field: field, ValueText: strPtr(text), ValueJSON: raw, SourceProvider: "WoRMS", SourceRecordID: &rec, SourceURL: &src, License: &lic}
}

// ── OBIS ─────────────────────────────────────────────────────────────────────

// OBIS adds occurrence-based distribution context from the Ocean Biodiversity Information
// System. It never asserts range statements beyond what occurrence records support.
type OBIS struct {
	f       *httpFetcher
	baseURL string
}

// NewOBIS builds the adapter.
func NewOBIS(baseURL, userAgent string, cache *Cache, client *http.Client) *OBIS {
	if client == nil {
		client = &http.Client{Timeout: 20 * time.Second}
	}
	return &OBIS{baseURL: strings.TrimSuffix(baseURL, "/"), f: &httpFetcher{
		provider: "OBIS", client: client, cache: cache, userAgent: userAgent, limiter: rate.NewLimiter(rate.Every(500*time.Millisecond), 2)}}
}

// Name implements Provider.
func (o *OBIS) Name() string { return "OBIS" }

// Lookup implements Provider via the OBIS taxon endpoint (name search).
func (o *OBIS) Lookup(ctx context.Context, name string) (*Record, error) {
	var resp struct {
		Results []struct {
			TaxonID        int     `json:"taxonID"`
			ScientificName string  `json:"scientificName"`
			Authorship     *string `json:"scientificNameAuthorship"`
			Rank           *string `json:"taxonRank"`
			Status         *string `json:"taxonomicStatus"`
			Kingdom        *string `json:"kingdom"`
			Phylum         *string `json:"phylum"`
			Class          *string `json:"class"`
			Order          *string `json:"order"`
			Family         *string `json:"family"`
			Genus          *string `json:"genus"`
		} `json:"results"`
	}
	st, err := o.f.getJSON(ctx, fmt.Sprintf("%s/taxon/%s", o.baseURL, url.PathEscape(name)), &resp)
	if err != nil {
		return nil, err
	}
	if st != http.StatusOK || len(resp.Results) == 0 {
		return nil, postgres.ErrNotFound
	}
	r := resp.Results[0]
	aphia := r.TaxonID
	t := Taxon{AphiaID: &aphia, ScientificName: r.ScientificName, Rank: lower(r.Rank), Kingdom: r.Kingdom, Phylum: r.Phylum, Class: r.Class,
		Order: r.Order, Family: r.Family, Genus: r.Genus, Authority: r.Authorship, Status: r.Status, SourceProvider: "OBIS",
		SourceRecordID: strPtr(strconv.Itoa(aphia)), CommonNames: json.RawMessage(`[]`)}
	if t.Rank != nil && *t.Rank == "species" {
		s := r.ScientificName
		t.Species = &s
	}
	return &Record{Taxon: t}, nil
}

// Enrich implements Provider: occurrence statistics as a distribution fact.
func (o *OBIS) Enrich(ctx context.Context, t *Taxon) ([]Fact, error) {
	if t.AphiaID == nil {
		return nil, nil
	}
	var stats struct {
		Records   int    `json:"records"`
		Datasets  int    `json:"datasets"`
		YearRange []int  `json:"yearrange"`
		Raw       []byte `json:"-"`
	}
	st, err := o.f.getJSON(ctx, fmt.Sprintf("%s/statistics?taxonid=%d", o.baseURL, *t.AphiaID), &stats)
	if err != nil || st != http.StatusOK || stats.Records == 0 {
		return nil, err
	}
	text := fmt.Sprintf("%d occurrence records in %d datasets", stats.Records, stats.Datasets)
	if len(stats.YearRange) == 2 {
		text += fmt.Sprintf(" (%d–%d)", stats.YearRange[0], stats.YearRange[1])
	}
	text += ". Occurrence records indicate where the taxon has been reported, not its full range."
	raw, _ := json.Marshal(stats)
	src := fmt.Sprintf("https://obis.org/taxon/%d", *t.AphiaID)
	rec := strconv.Itoa(*t.AphiaID)
	lic := "CC0 / CC BY (per dataset)"
	return []Fact{{TaxonID: t.ID, Field: "distribution", ValueText: &text, ValueJSON: raw, SourceProvider: "OBIS", SourceRecordID: &rec, SourceURL: &src, License: &lic}}, nil
}

func lower(s *string) *string {
	if s == nil {
		return nil
	}
	l := strings.ToLower(*s)
	return &l
}

func strPtr(s string) *string { return &s }
