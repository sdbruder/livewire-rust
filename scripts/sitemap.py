#!/usr/bin/env python3
"""Regenerate docs/sitemap.xml from the documentation pages.

    python3 scripts/sitemap.py

Every `*.html` except `404.html` becomes a URL; its `<lastmod>` is the file's
modification date, so a page that changes is stamped without hand editing.

`--check` writes nothing and fails when the committed copy is stale;
`scripts/check.sh` runs it.
"""

import sys
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent / "docs"
BASE = "https://livewirerust.com"


def sitemap() -> str:
    pages = sorted(page for page in ROOT.glob("*.html") if page.name != "404.html")
    urls = "".join(
        f"  <url><loc>{BASE}/{'' if page.name == 'index.html' else page.name}</loc>"
        f"<lastmod>{datetime.fromtimestamp(page.stat().st_mtime).date().isoformat()}</lastmod></url>\n"
        for page in pages
    )
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
        + urls
        + "</urlset>\n"
    )


def main() -> int:
    target = ROOT / "sitemap.xml"
    expected = sitemap()

    if "--check" in sys.argv[1:]:
        if not target.exists() or target.read_text() != expected:
            print("sitemap.xml is stale; run `python3 scripts/sitemap.py`")
            return 1
        print("sitemap.xml is up to date")
        return 0

    target.write_text(expected)
    print(f"wrote {target} ({expected.count('<url>')} urls)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
