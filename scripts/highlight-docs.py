#!/usr/bin/env python3
"""Highlight every code block in the documentation site, once, in place.

The site ships static HTML with no JavaScript, so the spans are generated here. Each block is
detected from its content, then wrapped in a `language-<lexer>` code tag. Running it again is safe:
a block that already holds spans is left alone.

    uv run --with pygments python scripts/highlight-docs.py
"""

import html
import re
from pathlib import Path

from pygments import highlight
from pygments.formatters import HtmlFormatter
from pygments.lexers import TextLexer, get_lexer_by_name

ROOT = Path(__file__).resolve().parent.parent / "docs"
FORMAT = HtmlFormatter(nowrap=True)
BLOCK = re.compile(r'<pre><code(?: class="[^"]*")?>(.*?)</code></pre>', re.S)


def language(code: str) -> str:
    text = code.strip()
    if not text:
        return "text"
    if re.match(r"^\[[A-Za-z][\w.-]*\]", text) and "{" not in text:
        return "toml"
    if text[0] in "[{" and (":" in text or text[0] == "{"):
        return "json"
    if text[0] == '"' and ":" in text:
        return "json"
    if re.search(r"^(cargo|npm|npx|git|curl|ssh|uv|bash|make|\./)\b", text, re.M):
        return "bash"
    if re.search(r"#\[|\bpub (struct|fn|enum|async)|^use [a-z_]+(::|;)|^fn |\bimpl\b|^\s*let |components\.register|\.register::<|\.persistent\(|providers\.add|route\.get\(", text, re.M):
        return "rust"
    if "{%" in text or "{{" in text:
        return "html+jinja"
    if "<" in text:
        return "html"
    return "text"


def convert(match: re.Match) -> str:
    inner = match.group(1)
    if "<span" in inner:
        return match.group(0)
    code = html.unescape(inner)
    name = language(code)
    if name == "text":
        return f'<pre><code class="language-text">{html.escape(code)}</code></pre>'
    try:
        lexer = get_lexer_by_name(name, stripnl=False)
    except Exception:
        lexer = TextLexer()
        name = "text"
    body = highlight(code, lexer, FORMAT)
    if not code.endswith("\n"):
        body = body.rstrip("\n")
    return f'<pre><code class="language-{name}">{body}</code></pre>'


def main() -> None:
    for page in sorted(ROOT.glob("*.html")):
        source = page.read_text()
        updated = BLOCK.sub(convert, source)
        if updated != source:
            page.write_text(updated)
            print(page.name, "highlighted")


if __name__ == "__main__":
    main()
