"""What the editor knows, without a window: the sheet being edited, the
screens the game described, and the sums that turn a drag into numbers.

Nothing here imports Qt, so every rule the editor follows can be checked
by `python -m unittest` on a machine with no display.
"""

from __future__ import annotations

import hashlib
import json
import os
from dataclasses import dataclass, field
from pathlib import Path

from tomlpatch import Sheet

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent

# ---- the sheet's global values, as the panel shows them -------------------

TYPE_ROLES = ["display", "title", "heading", "body", "caption", "note", "count", "overlay"]
RHYTHM = ["leading", "title_air", "title_to_body"]
SPACE = ["pad", "gap", "button_text"]
ROLES = ["text", "faded", "accent", "danger", "good", "gold", "system"]
LIGHT_ROLES = ["text", "faded", "accent", "danger", "good"]
SURFACES = ["menu", "world", "reading", "bag", "system"]
MATERIALS = ["stone", "dark", "paper", "leather", "metal"]

# What an element's override may say (`style::Override`, which refuses
# anything else -- a key the game does not know is a sheet it will not load).
ELEMENT_KEYS = ["offset", "size", "scale", "colour", "hidden"]


def tidy(v: float) -> float:
    """Four decimals, as the sheet writes them (`sheet::tidy` in Rust)."""
    v = round(float(v), 4)
    return 0.0 if v == 0 else v


def valid_hex(text: str) -> bool:
    t = text.strip()
    if not t.startswith("#") or len(t) not in (7, 9):
        return False
    try:
        int(t[1:], 16)
    except ValueError:
        return False
    return True


# ---- the document ---------------------------------------------------------


class Document:
    """The sheet's text as it is being edited, and as it is on disk.

    **Undo keeps text, not operations** (as the Rust editor's `sheet.rs`):
    every step back is the whole text as it was, so "undo puts the file
    back to the byte" is true by construction rather than by care.
    """

    def __init__(self, path: Path):
        self.path = Path(path)
        self.saved = self._read()
        self.sheet = Sheet(self.saved)
        self.undo_stack: list[str] = []
        self.redo_stack: list[str] = []

    def _read(self) -> str:
        # newline="" -- the text exactly as it is, `\r\n` and all.
        with open(self.path, encoding="utf-8", newline="") as f:
            return f.read()

    @property
    def text(self) -> str:
        return self.sheet.text

    def dirty(self) -> bool:
        return self.text != self.saved

    def values(self) -> dict:
        return self.sheet.values()

    def digest(self) -> str:
        return hashlib.sha1(self.text.encode("utf-8")).hexdigest()[:16]

    # ---- history ----

    def replace(self, text: str) -> bool:
        """Puts `text` in force as one step that can be undone."""
        if text == self.text:
            return False
        self.undo_stack.append(self.text)
        self.redo_stack.clear()
        self.sheet.text = text
        return True

    def edit(self, change) -> bool:
        """Runs `change(sheet)` as one step; refused whole if the result
        does not parse, so the file on disk can never be one the game
        rejects."""
        before = self.text
        trial = Sheet(before)
        change(trial)
        trial.values()  # raises on a sheet that does not parse
        return self.replace(trial.text)

    def undo(self) -> bool:
        if not self.undo_stack:
            return False
        self.redo_stack.append(self.text)
        self.sheet.text = self.undo_stack.pop()
        return True

    def redo(self) -> bool:
        if not self.redo_stack:
            return False
        self.undo_stack.append(self.text)
        self.sheet.text = self.redo_stack.pop()
        return True

    # ---- disk ----

    def save(self) -> None:
        # Written beside and renamed over, so a game reading the file
        # within its half-second never reads half of it.
        part = self.path.with_suffix(self.path.suffix + ".part")
        with open(part, "w", encoding="utf-8", newline="") as f:
            f.write(self.text)
        os.replace(part, self.path)
        self.saved = self.text

    def reload(self) -> bool:
        """The file as it is on disk now, as a step that can be undone."""
        self.saved = self._read()
        return self.replace(self.saved)

    # ---- an element ----

    def element(self, eid: str) -> dict:
        return dict(self.values().get("element", {}).get(eid, {}))

    def set_element(self, eid: str, key: str, value) -> bool:
        """One field of one element's override; `None` (or the value that
        means nothing: no offset, no growth, scale 1, not hidden) takes the
        key out, and the table with it when it is empty."""
        assert key in ELEMENT_KEYS, key
        if key in ("offset", "size") and value is not None:
            value = [tidy(value[0]), tidy(value[1])]
            if value == [0.0, 0.0]:
                value = None
        if key == "scale" and value is not None:
            value = tidy(value)
            if value == 1.0:
                value = None
        if key == "hidden" and not value:
            value = None
        table = ("element", eid)

        def change(s: Sheet):
            if value is None:
                s.remove(table, key)
            else:
                s.set(table, key, value)

        return self.edit(change)

    def set_element_fields(self, eid: str, fields: dict) -> bool:
        """Several fields as one step (a drag of a corner moves and grows)."""
        before = self.text
        trial = Document.__new__(Document)
        trial.sheet = Sheet(before)
        trial.undo_stack, trial.redo_stack = [], []
        trial.path, trial.saved = self.path, self.saved
        for k, v in fields.items():
            trial.set_element(eid, k, v)
        return self.replace(trial.text)

    def reset_element(self, eid: str) -> bool:
        return self.edit(lambda s: s.remove_table(("element", eid)))

    def set_global(self, table, key: str, value) -> bool:
        if isinstance(value, float):
            value = tidy(value)
        return self.edit(lambda s: s.set(tuple(table), key, value))


# ---- what the game described ----------------------------------------------


@dataclass
class Element:
    id: str
    rect: list  # [x, y, w, h] in picture pixels, as the dump was drawn
    base: list  # the same with no override
    hidden: bool
    small_for_finger: bool


@dataclass
class Screen:
    key: str
    name: str
    language: str
    width: int
    height: int
    touch: bool
    grow: float
    units_per_px: float
    px_per_unit: float
    finger_px: float
    elements: list = field(default_factory=list)

    @staticmethod
    def load(path: Path) -> "Screen":
        with open(path, encoding="utf-8") as f:
            d = json.load(f)
        els = [
            Element(e["id"], e["rect"], e["base"], e["hidden"], e["small_for_finger"]) for e in d["elements"]
        ]
        return Screen(
            d["screen"], d["name"], d["language"], d["width"], d["height"], d["touch"], d["grow"],
            d["units_per_px"], d["px_per_unit"], d["finger_px"], els,
        )

    def find(self, eid: str):
        return next((e for e in self.elements if e.id == eid), None)


def live_rect(screen: Screen, el: Element, override: dict) -> list:
    """Where an element stands with `override` in force, in picture pixels
    -- `style::placed` done again from the element's base, so an outline
    follows a change before the game has drawn the picture again."""
    x, y, w, h = el.base
    ox, oy = override.get("offset", [0.0, 0.0])
    sw, sh = override.get("size", [0.0, 0.0])
    k = screen.px_per_unit
    # y up in the sheet, down in a picture.
    x += ox * k
    y -= oy * k
    return [x - sw * k / 2, y - sh * k / 2, w + sw * k, h + sh * k]


def drag_offset(screen: Screen, start_offset, dx_px: float, dy_px: float) -> list:
    """The offset after a drag of (dx, dy) picture pixels (y down)."""
    u = screen.units_per_px
    return [tidy(start_offset[0] + dx_px * u), tidy(start_offset[1] - dy_px * u)]


def drag_corner(screen: Screen, el: Element, start_size, corner, dx_px: float, dy_px: float) -> list:
    """The size after a corner was dragged (dx, dy) pixels. `corner` is
    (-1 or 1, -1 or 1): left/right, top/bottom. The size grows about the
    centre, so the corner under the hand moves half of it -- twice the
    drag keeps it under the hand. Never smaller than a hundredth of a
    unit: an element of no size cannot be found again to make it bigger."""
    u = screen.units_per_px
    cx, cy = corner
    w = start_size[0] + 2 * dx_px * cx * u
    h = start_size[1] + 2 * dy_px * cy * u
    floor_w = -el.base[2] * u + 0.01
    floor_h = -el.base[3] * u + 0.01
    return [tidy(max(w, floor_w)), tidy(max(h, floor_h))]


def too_small_for_a_finger(screen: Screen, el: Element, rect) -> bool:
    if screen.finger_px <= 0 or el.id.endswith(".title"):
        return False
    return min(rect[2], rect[3]) < screen.finger_px - 0.05


# ---- where things are -----------------------------------------------------


def default_sheet() -> Path:
    """The sheet the game run from this repository reads: the game's own
    rule (`resolve_assets_dir`) is an `assets` folder beside the program,
    else the repository's -- and `cargo run` has no folder beside it."""
    return REPO / "assets" / "ui" / "style.toml"


def speaks_dump(exe: Path) -> bool:
    """Whether `exe` is a `primitive_ui_editor` that knows `--dump`.

    **Asked, not assumed from the name.** An editor built before `--dump`
    took every word it did not know for the sheet's path -- handed
    `--dump`, it opened its own window over this one. `--protocol` is a
    word such a program fails on (no such file) and a new one answers."""
    import subprocess

    try:
        out = subprocess.run(
            [str(exe), "--protocol"], capture_output=True, timeout=20,
            creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
        )
    except (OSError, subprocess.SubprocessError):
        return False
    return out.returncode == 0 and b"dump 1" in out.stdout


def find_renderer() -> Path | None:
    """The `primitive_ui_editor` program that draws the pictures.

    In order: `PRIMITIVE_UI_EDITOR_EXE`; then beside the repository and in
    its build folders (`target*/release`, `target*/debug`), newest first --
    the first that answers `--protocol`."""
    name = "primitive_ui_editor.exe" if os.name == "nt" else "primitive_ui_editor"
    env = os.environ.get("PRIMITIVE_UI_EDITOR_EXE")
    if env and Path(env).is_file():
        return Path(env)
    found = []
    roots = [REPO]
    # A git worktree under `.claude/worktrees/` builds into its own folder,
    # but the main checkout's builds are as good.
    if REPO.parent.name == "worktrees":
        roots.append(REPO.parent.parent.parent)
    for root in roots:
        if (root / name).is_file():
            found.append(root / name)
        for target in root.glob("target*"):
            for profile in ("release", "debug"):
                exe = target / profile / name
                if exe.is_file():
                    found.append(exe)
    for exe in sorted(found, key=lambda p: p.stat().st_mtime, reverse=True):
        if speaks_dump(exe):
            return exe
    return None


def cache_dir() -> Path:
    return HERE / ".cache"


def stem(screen: str, preset: str, lang: str) -> str:
    return f"{screen}_{preset}_{lang}"
