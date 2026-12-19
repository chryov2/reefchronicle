package sync

import (
	"encoding/json"
	"strings"
	"testing"

	"reefchronicle/services/api/internal/httpx"
)

func TestPushRequestValidation(t *testing.T) {
	good := Change{ChangeID: "0193a5ee-2222-7000-8000-000000000001", EntityType: "dive", EntityID: "0193a5ee-1111-7000-8000-000000000001",
		Operation: "UPSERT", BaseVersion: 0, Payload: json.RawMessage(`{}`)}
	if err := (&PushRequest{Changes: []Change{good}}).Validate(); err != nil {
		t.Fatalf("valid request rejected: %v", err)
	}
	cases := map[string]PushRequest{
		"empty":            {},
		"bad change id":    {Changes: []Change{{ChangeID: "x", EntityType: "dive", EntityID: good.EntityID, Operation: "UPSERT", Payload: good.Payload}}},
		"bad entity id":    {Changes: []Change{{ChangeID: good.ChangeID, EntityType: "dive", EntityID: "nope", Operation: "UPSERT", Payload: good.Payload}}},
		"bad operation":    {Changes: []Change{{ChangeID: good.ChangeID, EntityType: "dive", EntityID: good.EntityID, Operation: "MERGE", Payload: good.Payload}}},
		"upsert no body":   {Changes: []Change{{ChangeID: good.ChangeID, EntityType: "dive", EntityID: good.EntityID, Operation: "UPSERT"}}},
		"negative version": {Changes: []Change{{ChangeID: good.ChangeID, EntityType: "dive", EntityID: good.EntityID, Operation: "DELETE", BaseVersion: -1}}},
	}
	for name, req := range cases {
		if err := req.Validate(); err == nil {
			t.Errorf("%s: expected validation error", name)
		}
	}
	big := PushRequest{Changes: make([]Change, 501)}
	for i := range big.Changes {
		big.Changes[i] = good
	}
	if err := big.Validate(); err == nil || !strings.Contains(err.Error(), "500") {
		t.Errorf("batch limit: %v", err)
	}
}

func TestToProblemMapsDomainErrors(t *testing.T) {
	if p := toProblem(httpx.ErrForbidden); p.Status != 403 {
		t.Errorf("forbidden → %d", p.Status)
	}
	if p := toProblem(httpx.ErrNotFound); p.Status != 404 {
		t.Errorf("not found → %d", p.Status)
	}
	if p := toProblem(httpx.Invalid("f", "bad")); p.Status != 400 || len(p.Errors) != 1 {
		t.Errorf("validation → %+v", p)
	}
}

func TestVersionOf(t *testing.T) {
	if v, ok := versionOf(map[string]any{"version": 3}); !ok || v != 3 {
		t.Errorf("got %d %v", v, ok)
	}
	if _, ok := versionOf(nil); ok {
		t.Error("nil has no version")
	}
}
