package httpx

import (
	"net/http/httptest"
	"strings"
	"testing"
)

func TestParsePageAndCursorRoundTrip(t *testing.T) {
	r := httptest.NewRequest("GET", "/x?limit=10&cursor="+EncodeCursor("abc"), nil)
	p, err := ParsePage(r)
	if err != nil || p.Limit != 10 || p.After != "abc" {
		t.Fatalf("%+v %v", p, err)
	}
	for _, bad := range []string{"/x?limit=0", "/x?limit=201", "/x?limit=ten", "/x?cursor=!!!", "/x?cursor=" + EncodeCursor("")[:1]} {
		if _, err := ParsePage(httptest.NewRequest("GET", bad, nil)); err == nil {
			t.Errorf("%s should be rejected", bad)
		}
	}
	p, _ = ParsePage(httptest.NewRequest("GET", "/x", nil))
	if p.Limit != defaultLimit {
		t.Errorf("default limit %d", p.Limit)
	}
}

func TestNewListTrimsAndSetsCursor(t *testing.T) {
	items := []string{"c", "b", "a"}
	l := NewList(items, Page{Limit: 2}, func(s string) string { return s })
	if len(l.Items) != 2 || l.NextCursor != EncodeCursor("b") {
		t.Errorf("%+v", l)
	}
	l = NewList([]string{"a"}, Page{Limit: 2}, func(s string) string { return s })
	if l.NextCursor != "" || len(l.Items) != 1 {
		t.Errorf("%+v", l)
	}
	var none []string
	if l = NewList(none, Page{Limit: 2}, func(s string) string { return s }); l.Items == nil {
		t.Error("items must serialize as [] not null")
	}
}

type sample struct {
	Name string `json:"name"`
	Age  int    `json:"age"`
}

func TestDecodeRejectsUnknownFieldsAndWrongTypes(t *testing.T) {
	var v sample
	r := httptest.NewRequest("POST", "/", strings.NewReader(`{"name":"x","bogus":1}`))
	r.Header.Set("Content-Type", "application/json")
	err := Decode(r, &v)
	ve, ok := err.(*ValidationError)
	if !ok || ve.Fields[0].Field != "bogus" {
		t.Fatalf("unknown field: %v", err)
	}
	r = httptest.NewRequest("POST", "/", strings.NewReader(`{"age":"old"}`))
	if err := Decode(r, &v); err == nil || !strings.Contains(err.Error(), "age") {
		t.Errorf("wrong type: %v", err)
	}
	r = httptest.NewRequest("POST", "/", strings.NewReader(``))
	if err := Decode(r, &v); err == nil {
		t.Error("empty body must fail")
	}
	r = httptest.NewRequest("POST", "/", strings.NewReader(`{"name":"ok"}`))
	if err := Decode(r, &v); err != nil || v.Name != "ok" {
		t.Errorf("valid body: %v", err)
	}
}

func TestErrsHelpers(t *testing.T) {
	var e Errs
	e.Require("name", " ")
	e.OneOf("kind", "X", []string{"A", "B"}, false)
	e.OneOf("opt", "", []string{"A"}, true)
	v := 5.0
	e.Range("depth", &v, 0, 4)
	err := e.Err().(*ValidationError)
	if len(err.Fields) != 3 {
		t.Errorf("expected 3 field errors, got %+v", err.Fields)
	}
	var ok Errs
	if ok.Err() != nil {
		t.Error("no errors must return nil")
	}
}
