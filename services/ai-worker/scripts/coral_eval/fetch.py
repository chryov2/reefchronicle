"""Download the coral photos listed in manifest.json from Wikimedia Commons (500 px thumbnails).

Usage: uv run --no-sync python scripts/coral_eval/fetch.py <out_dir>

Photos are CC/public domain (license and author per entry in the manifest) and are never
committed. Commons asks clients to identify themselves and to back off on HTTP 429.
"""

from __future__ import annotations

import json
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
UA = {"User-Agent": "ReefChronicle-coral-eval/0.1 (local model evaluation)"}


def get(url: str, as_json: bool = False):
    for attempt in range(6):
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=UA), timeout=60) as r:
                return json.load(r) if as_json else r.read()
        except urllib.error.HTTPError as e:
            if e.code != 429:
                raise
            time.sleep(int(e.headers.get("Retry-After") or 0) or 10 * (attempt + 1))
    raise RuntimeError(f"rate limited: {url}")


def main() -> int:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((HERE / "manifest.json").read_text())
    for entry in manifest:
        target = out / entry["file"]
        if target.exists():
            continue
        query = urllib.parse.urlencode(
            {
                "action": "query",
                "titles": entry["title"],
                "prop": "imageinfo",
                "iiprop": "url",
                "iiurlwidth": 500,  # a standard size Commons serves from cache
                "format": "json",
            }
        )
        pages = get(f"https://commons.wikimedia.org/w/api.php?{query}", True)["query"]["pages"]
        info = next(iter(pages.values())).get("imageinfo")
        if not info:
            print(f"missing on Commons: {entry['title']}")
            continue
        target.write_bytes(get(info[0]["thumburl"]))
        time.sleep(1.0)
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1, ensure_ascii=False))
    print(f"{len(manifest)} entries in {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
