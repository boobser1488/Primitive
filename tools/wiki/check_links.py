#!/usr/bin/env python
"""Does every page of the wiki open from a folder?

    python -I tools/wiki/check_links.py

The wiki is read from a folder as often as from a server (its links end in
`.html` for exactly that), so the check is the same as opening it: every
relative `href` and `src` must name a file that exists, every `#fragment`
must be an `id` on the page it points at, and every page must have its
twin in the other three languages. External links are not followed.

Also reported: a page whose tags do not close, because a card spliced into
the middle of a paragraph breaks the layout of everything after it and
looks fine in the editor.
"""
import sys
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urldefrag, urlparse

WIKI = Path(__file__).resolve().parents[2] / "wiki"
LANGS = ["ru", "en", "es", "pl"]
VOID = {"meta", "link", "img", "br", "hr", "input", "source", "col", "area", "base", "wbr"}


class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids, self.refs, self.stack, self.errors = set(), [], [], []

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        if "id" in a:
            self.ids.add(a["id"])
        for key in ("href", "src"):
            if key in a and a[key] is not None:
                self.refs.append((key, a[key], self.getpos()[0]))
        if tag not in VOID:
            self.stack.append((tag, self.getpos()[0]))

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        if not self.stack or self.stack[-1][0] != tag:
            self.errors.append(f"line {self.getpos()[0]}: </{tag}> does not match "
                               f"{self.stack[-1] if self.stack else 'nothing open'}")
            # recover: pop up to the matching open tag, if there is one
            for i in range(len(self.stack) - 1, -1, -1):
                if self.stack[i][0] == tag:
                    del self.stack[i:]
                    break
        else:
            self.stack.pop()


def main() -> int:
    pages = {}
    for path in sorted(WIKI.rglob("*.html")):
        p = Page()
        p.feed(path.read_text(encoding="utf-8"))
        for tag, line in p.stack:
            p.errors.append(f"line {line}: <{tag}> is never closed")
        pages[path] = p
    problems = []
    for path, page in pages.items():
        rel = path.relative_to(WIKI)
        problems += [f"{rel}: {e}" for e in page.errors]
        for key, ref, line in page.refs:
            if urlparse(ref).scheme in ("http", "https", "mailto", "data", "javascript") or ref.startswith("//"):
                continue
            target, frag = urldefrag(ref)
            dest = path if not target else (path.parent / unquote(target)).resolve()
            if not dest.exists():
                problems.append(f"{rel}:{line}: {key}={ref!r} -> no such file")
            elif frag and dest.suffix == ".html":
                other = pages.get(dest)
                if other is not None and frag not in other.ids:
                    problems.append(f"{rel}:{line}: {key}={ref!r} -> no id '{frag}' in {dest.name}")
    names = {p.name for lang in LANGS for p in (WIKI / lang).glob("*.html")}
    for lang in LANGS:
        for name in sorted(names):
            if not (WIKI / lang / name).exists():
                problems.append(f"{lang}/{name}: missing, the other languages have it")
    print(f"{len(pages)} pages, {sum(len(p.refs) for p in pages.values())} links and pictures checked")
    for line in problems:
        print("PROBLEM", line)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
