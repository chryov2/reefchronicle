"""Download the bleached and healthy coral photos listed in manifest.json.

Usage: uv run --no-sync python scripts/bleaching/fetch.py <out_dir>

Entries with ``title`` come from Wikimedia Commons (500 px thumbnails); entries with ``url``
come from their Openverse source (mostly Flickr). All are CC BY, CC BY-SA, CC0 or public
domain (license and creator per entry) and are never committed.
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
UA = {"User-Agent": "ReefChronicle-bleaching/0.1 (local model training)"}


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


def commons_thumb(title: str) -> str | None:
    query = urllib.parse.urlencode(
        {
            "action": "query",
            "titles": title,
            "prop": "imageinfo",
            "iiprop": "url",
            "iiurlwidth": 500,  # a standard size Commons serves from cache
            "format": "json",
        }
    )
    pages = get(f"https://commons.wikimedia.org/w/api.php?{query}", True)["query"]["pages"]
    info = next(iter(pages.values())).get("imageinfo")
    return info[0]["thumburl"] if info else None


def main() -> int:
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    manifest = json.loads((HERE / "manifest.json").read_text())
    failed = 0
    for entry in manifest:
        target = out / entry["file"]
        if target.exists() or entry.get("excluded"):
            continue
        try:
            url = entry.get("url") or commons_thumb(entry["title"])
            if not url:
                raise RuntimeError("missing on Commons")
            target.write_bytes(get(url))
        except Exception as exc:
            failed += 1
            print(f"could not fetch {entry['file']}: {exc}")
        time.sleep(1.0)
    print(f"{len(manifest)} entries, {failed} failed, photos in {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
