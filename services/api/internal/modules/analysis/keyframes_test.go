package analysis

import (
	"encoding/json"
	"fmt"
	"strings"
	"testing"
)

func TestValidateKeyframes(t *testing.T) {
	ok := []string{
		``,
		`null`,
		`[]`,
		`[{"t_s":0.5,"bbox":[0.1,0.2,0.3,0.4]}]`,
		`[{"t_s":0,"bbox":[0,0,1,1],"polygon":[[0.1,0.1],[0.5,0.1],[0.3,0.6]],"visible":true},` +
			`{"t_s":0,"bbox":[0,0,1,1],"visible":false}]`,
	}
	for _, raw := range ok {
		if msg := validateKeyframes(json.RawMessage(raw)); msg != "" {
			t.Errorf("%s: unexpected error %q", raw, msg)
		}
	}
	bad := map[string]string{
		`{"t_s":1}`:            "must be an array",
		`[{"bbox":[0,0,1,1]}]`: "t_s missing",
		`[{"t_s":2,"bbox":[0,0,1,1]},{"t_s":1,"bbox":[0,0,1,1]}]`: "not ascending",
		`[{"t_s":0,"bbox":[0,0,1]}]`:                              "bbox must be",
		`[{"t_s":0,"bbox":[0,0,640,480]}]`:                        "normalized",
		`[{"t_s":0,"bbox":[0,0,1,1],"polygon":[[0.1]]}]`:          "polygon points",
	}
	for raw, want := range bad {
		if msg := validateKeyframes(json.RawMessage(raw)); !strings.Contains(msg, want) {
			t.Errorf("%s: got %q, want it to contain %q", raw, msg, want)
		}
	}

	var b strings.Builder
	b.WriteString("[")
	for i := 0; i <= MaxKeyframes; i++ {
		if i > 0 {
			b.WriteString(",")
		}
		fmt.Fprintf(&b, `{"t_s":%d,"bbox":[0,0,1,1]}`, i)
	}
	b.WriteString("]")
	if msg := validateKeyframes(json.RawMessage(b.String())); !strings.Contains(msg, "at most") {
		t.Errorf("too many keyframes: got %q", msg)
	}

	poly := make([]string, MaxKeyframeVertices+1)
	for i := range poly {
		poly[i] = "[0.5,0.5]"
	}
	raw := `[{"t_s":0,"bbox":[0,0,1,1],"polygon":[` + strings.Join(poly, ",") + `]}]`
	if msg := validateKeyframes(json.RawMessage(raw)); !strings.Contains(msg, "vertices") {
		t.Errorf("too many vertices: got %q", msg)
	}
}
