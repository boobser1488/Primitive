"""The style sheet as text, changed in place.

`assets/ui/style.toml` is read by a person as much as by the game: every
number carries a comment saying what it is for. Reading it into a dict and
writing the dict back would throw every comment away and turn the file's
line endings over, and the first save from the editor would be a diff of
the whole file that nobody can review. So nothing here ever writes the
file out from values: a change replaces the *characters of one value* on
one line and leaves every other byte where it was.

Why our own and not a library: `tomllib` (standard) only reads, and
`tomlkit` (keeps comments) is a package to install for a sheet that uses
five shapes of TOML -- table headers, `key = value`, numbers, strings,
arrays of numbers. Those five are what this handles; anything else in the
file is left exactly as it is, because it is never touched.

Values are *read* with `tomllib`, which is the real parser; this module
only finds where a value's characters are.
"""

from __future__ import annotations

import re
import tomllib

# A table header: `[type]`, `[colour.on_light]`, `[element."main.play"]`.
_HEADER = re.compile(r'^\s*\[(?P<name>[^\[\]]+)\]\s*(#.*)?$')
# A key line: `name = ...` (bare keys only, which is all the sheet has).
_KEY = re.compile(r'^(?P<indent>\s*)(?P<key>[A-Za-z0-9_-]+)(?P<eq>\s*=\s*)')


def split_dotted(name: str) -> tuple[str, ...]:
    """`element."main.play"` -> ("element", "main.play")."""
    parts: list[str] = []
    i, n = 0, len(name)
    while i < n:
        c = name[i]
        if c.isspace() or c == ".":
            i += 1
            continue
        if c == '"':
            j = i + 1
            buf = []
            while j < n and name[j] != '"':
                if name[j] == "\\" and j + 1 < n:
                    buf.append(name[j + 1])
                    j += 2
                    continue
                buf.append(name[j])
                j += 1
            parts.append("".join(buf))
            i = j + 1
        else:
            j = i
            while j < n and name[j] not in '. "':
                j += 1
            parts.append(name[i:j])
            i = j
    return tuple(parts)


def header_for(table: tuple[str, ...]) -> str:
    """The header line for a table, quoting the parts that need it."""
    out = []
    for part in table:
        if re.fullmatch(r"[A-Za-z0-9_-]+", part):
            out.append(part)
        else:
            out.append('"' + part.replace("\\", "\\\\").replace('"', '\\"') + '"')
    return "[" + ".".join(out) + "]"


def _value_end(line: str, start: int) -> int:
    """Where the value that begins at `start` ends (exclusive)."""
    n = len(line)
    if start >= n:
        return start
    c = line[start]
    if c == '"':
        j = start + 1
        while j < n:
            if line[j] == "\\":
                j += 2
                continue
            if line[j] == '"':
                return j + 1
            j += 1
        return n
    if c == "[":
        depth, j, in_str = 0, start, False
        while j < n:
            ch = line[j]
            if in_str:
                if ch == "\\":
                    j += 2
                    continue
                if ch == '"':
                    in_str = False
            elif ch == '"':
                in_str = True
            elif ch == "[":
                depth += 1
            elif ch == "]":
                depth -= 1
                if depth == 0:
                    return j + 1
            j += 1
        return n
    j = start
    while j < n and not line[j].isspace() and line[j] != "#":
        j += 1
    return j


def format_number(v: float) -> str:
    """Four decimals at most -- a hundredth of an interface pixel at 1080
    lines -- and always with a point, so `1` stays a float to TOML."""
    v = round(float(v), 4)
    if v == 0:
        v = 0.0
    text = repr(v)
    if "e" in text or "E" in text:
        text = f"{v:.4f}".rstrip("0")
        if text.endswith("."):
            text += "0"
    if "." not in text:
        text += ".0"
    return text


def format_value(v) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return format_number(v)
    if isinstance(v, str):
        return '"' + v.replace("\\", "\\\\").replace('"', '\\"') + '"'
    if isinstance(v, (list, tuple)):
        return "[" + ", ".join(format_value(x) for x in v) + "]"
    raise TypeError(f"the sheet has no values like {v!r}")


class Sheet:
    """A TOML text and the places of its tables and keys."""

    def __init__(self, text: str):
        self.text = text

    # ---- reading ----

    @property
    def newline(self) -> str:
        return "\r\n" if "\r\n" in self.text else "\n"

    def values(self) -> dict:
        """The sheet read by the real parser. Remembered for the text it was
        read from: the canvas asks for every element's override on every
        movement of the mouse, and reading three kilobytes of TOML twenty
        times a frame is a drag that stutters. Callers must not change it."""
        cached = getattr(self, "_values", None)
        if cached is not None and cached[0] is self.text:
            return cached[1]
        parsed = tomllib.loads(self.text)
        self._values = (self.text, parsed)
        return parsed

    def _lines(self) -> list[str]:
        # keepends: every line keeps its own ending, so joining them back
        # is the text to the byte.
        return self.text.splitlines(keepends=True)

    def _scan(self):
        """(line index, table, key or None) for every header and key line."""
        table: tuple[str, ...] = ()
        for i, raw in enumerate(self._lines()):
            line = raw.rstrip("\r\n")
            stripped = line.lstrip()
            if not stripped or stripped.startswith("#"):
                continue
            m = _HEADER.match(line)
            if m and not stripped.startswith("[["):
                table = split_dotted(m.group("name"))
                yield i, table, None
                continue
            k = _KEY.match(line)
            if k:
                yield i, table, k.group("key")

    def has_table(self, table) -> bool:
        table = tuple(table)
        return any(t == table and k is None for _, t, k in self._scan())

    def get(self, table, key, default=None):
        node = self.values()
        for part in table:
            node = node.get(part) if isinstance(node, dict) else None
            if node is None:
                return default
        return node.get(key, default) if isinstance(node, dict) else default

    # ---- writing ----

    def set(self, table, key: str, value) -> None:
        """`[table] key = value`, written in place if the key is there,
        under the table's last key if it is not, and in a new table at the
        end of the file if the table is not there either."""
        table = tuple(table)
        lines = self._lines()
        nl = self.newline
        text_value = format_value(value)
        header_at = None
        last_key_at = None
        for i, t, k in self._scan():
            if t != table:
                continue
            if k is None:
                header_at = i
            elif k == key:
                raw = lines[i]
                body = raw.rstrip("\r\n")
                ending = raw[len(body):]
                m = _KEY.match(body)
                start = m.end()
                end = _value_end(body, start)
                old = body[start:end]
                tail = body[end:]
                # A comment lined up in a column stays in its column when
                # the value grows or shrinks, as far as the spaces allow.
                if tail.strip().startswith("#"):
                    spaces = len(tail) - len(tail.lstrip(" "))
                    spaces = max(1, spaces + len(old) - len(text_value))
                    tail = " " * spaces + tail.lstrip(" ")
                lines[i] = body[:start] + text_value + tail + ending
                self.text = "".join(lines)
                return
            else:
                last_key_at = i
        new_line = f"{key} = {text_value}{nl}"
        if header_at is not None:
            at = (last_key_at if last_key_at is not None else header_at) + 1
            if at > 0 and not lines[at - 1].endswith(("\n", "\r")):
                lines[at - 1] += nl
            lines.insert(at, new_line)
            self.text = "".join(lines)
            return
        # A new table, at the end, after one empty line.
        text = self.text
        if text and not text.endswith(("\n", "\r")):
            text += nl
        if text and not text.endswith(nl + nl):
            text += nl
        self.text = text + header_for(table) + nl + new_line

    def remove(self, table, key: str) -> None:
        """Takes `key` out of `table`; a table left with no keys goes too."""
        table = tuple(table)
        lines = self._lines()
        for i, t, k in self._scan():
            if t == table and k == key:
                del lines[i]
                self.text = "".join(lines)
                break
        else:
            return
        if not any(t == table and k is not None for _, t, k in self._scan()):
            self.remove_table(table)

    def remove_table(self, table) -> None:
        """Takes a table out: its header, its keys, and the one empty line
        that was put before it -- but no comment, which belongs to a person."""
        table = tuple(table)
        lines = self._lines()
        scan = list(self._scan())
        start = next((i for i, t, k in scan if t == table and k is None), None)
        if start is None:
            return
        end = start + 1
        while end < len(lines) and (_KEY.match(lines[end]) or lines[end].strip() == ""):
            end += 1
        # The empty lines after its last key belong to whatever follows.
        while end > start + 1 and lines[end - 1].strip() == "":
            end -= 1
        del lines[start:end]
        # It was put after one empty line; two empty lines in a row, or
        # one at the very end, are what is left of that and go with it.
        if start > 0 and lines[start - 1].strip() == "" and (start == len(lines) or lines[start].strip() == ""):
            del lines[start - 1]
        self.text = "".join(lines)
