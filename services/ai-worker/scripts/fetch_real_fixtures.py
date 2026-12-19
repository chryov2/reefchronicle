"""Download the CC BY 4.0 reef clips listed in fixtures/real/ATTRIBUTION.md.

The originals are WebM on Wikimedia Commons; they are transcoded to H.264 MP4 with the local
ffmpeg so OpenCV and the desktop player read them. Run: `uv run python scripts/fetch_real_fixtures.py`.
"""

from __future__ import annotations

import os
import subprocess
import sys
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "fixtures" / "real"
BASE = "https://upload.wikimedia.org/wikipedia/commons"
CLIPS = {
    "titan_triggerfish_chesterfield": (
        f"{BASE}/5/55/First_record_of_the_species_Balistoides_viridescens_at_the_"
        "Chesterfield-Bellona_reef_complex_in_the_Coral_Sea_Marine_Park_%28Ifremer_00675-78687%29.webm"
    ),
    "palette_surgeonfish_chesterfield": (
        f"{BASE}/0/0e/First_records_of_the_species_Paracanthurus_hepatus_at_the_"
        "Chesterfield-Bellona_reef_complex_in_the_Coral_Sea_Marine_Park_%28Ifremer_00675-78698%29.webm"
    ),
}


def main() -> int:
    ROOT.mkdir(parents=True, exist_ok=True)
    ffmpeg = os.environ.get("REEFCHRONICLE_FFMPEG", "ffmpeg")
    for name, url in CLIPS.items():
        target = ROOT / f"{name}.mp4"
        if target.exists():
            print(f"{target.name}: present", file=sys.stderr)
            continue
        webm = ROOT / f"{name}.webm"
        print(f"{name}: downloading", file=sys.stderr)
        req = urllib.request.Request(url, headers={"User-Agent": "ReefChronicle fixtures (dev)"})
        with urllib.request.urlopen(req, timeout=300) as resp, webm.open("wb") as fh:
            fh.write(resp.read())
        subprocess.run(
            [
                ffmpeg,
                "-y",
                "-loglevel",
                "error",
                "-i",
                str(webm),
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                "18",
                "-pix_fmt",
                "yuv420p",
                "-an",
                "-movflags",
                "+faststart",
                str(target),
            ],
            check=True,
        )
        webm.unlink()
        print(f"{name}: ok", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
