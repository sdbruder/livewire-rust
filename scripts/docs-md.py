#!/usr/bin/env python3
"""Regenerate the agent-facing Markdown guide from the documentation site.

Run after any `docs/*.html` change:

    uv run --with markdownify --with beautifulsoup4 python scripts/docs-md.py

Each page's `<article class="prose">` becomes `docs/<name>.md`, with the nav,
sidebar, copy buttons and code-kind labels stripped, so the crate ships a
version-matched guide that cannot drift from the site by hand.

`--check` writes nothing and fails when a page is stale; `scripts/check.sh` runs it.
"""

import re
import sys
from pathlib import Path

from bs4 import BeautifulSoup
from markdownify import markdownify

ROOT = Path(__file__).resolve().parent.parent / "docs"


def page_markdown(article: BeautifulSoup) -> str:
    for button in article.select(".code-copy"):
        button.decompose()
    for kind in article.select(".kind"):
        kind.decompose()

    markdown = markdownify(str(article), heading_style="ATX", bullets="-")
    return re.sub(r"\n{3,}", "\n\n", markdown).strip() + "\n"


def main() -> int:
    check = "--check" in sys.argv[1:]
    written = 0
    stale = []

    for page in sorted(ROOT.glob("*.html")):
        soup = BeautifulSoup(page.read_text(), "html.parser")
        article = soup.select_one("article.prose")
        if article is None:
            continue

        markdown = page_markdown(article)
        target = ROOT / (page.stem + ".md")

        if check:
            if not target.exists() or target.read_text() != markdown:
                stale.append(target.name)
        else:
            target.write_text(markdown)

        written += 1

    if check:
        if stale:
            print(
                "stale Markdown: "
                + ", ".join(stale)
                + "; run `uv run --with markdownify --with beautifulsoup4 python scripts/docs-md.py`"
            )
            return 1
        print(f"{written} Markdown pages are up to date")
        return 0

    print(f"{written} pages written to {ROOT}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
