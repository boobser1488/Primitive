"""Primitive's interface editor: `assets/ui/style.toml`, by pointing at it.

    tools\\ui_editor\\ui-editor.bat              (double-click)
    python ui_editor.py [--sheet style.toml] [--screen main] [--preset 0]
                        [--lang ru] [--select main.quit] [--shot out.png]

## Why Python, and why the pictures still come from Rust

The owner asked for an editor that does not cost a Rust build to change:
the editor before this one (`primitive_ui_editor`, Rust) was a link of the
whole client every time a panel or a shortcut was added to it. The
candidates were:

* **Keep the Rust editor.** Faithful, and slow to change -- which is the
  complaint.
* **Draw the screens in Python.** A second description of every screen's
  layout beside the one the game draws with, and the first time the two
  disagreed the owner would be moving a button that is not where the game
  puts it. That is the failure `style::place` exists to make impossible.
* **The game draws, Python edits** (chosen). `primitive_ui_editor --dump`
  writes each screen as a PNG and a JSON of every element it placed --
  the rectangles `style::while_recording_places` answered while the game's
  own code built it -- and this program only shows them and writes the
  sheet. The Rust half changes when the game's screens change, which is
  when the client is being built anyway.

## Why Qt (PySide6) and not tkinter

The owner asked for "an advanced GUI library". What the editor needs is a
canvas that zooms and pans a 2400-pixel picture smoothly (QGraphicsView),
a tree that filters as you type (QSortFilterProxyModel), dockable panels,
an undo stack that merges a spin box's many small steps into one
(QUndoStack), and a real colour picker. tkinter has the last of those and
none of the rest. PySide6 is Qt's own binding (LGPL), installed into
`tools/ui_editor/.venv` only, never globally.

## What a change does

Every edit replaces one value's characters in the sheet's text
(`tomlpatch.py`), so comments, order and CRLF survive and a save is a
diff of exactly what was changed. The outline follows at once (the
element's base rectangle moved by the override -- `model.live_rect`, the
same sum as `style::placed`); the picture follows a moment later, when
the game has drawn it again from the unsaved text. Saving writes the file
a running game re-reads within half a second.
"""

from __future__ import annotations

import argparse
import json
import locale
import os
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from PySide6.QtCore import (  # noqa: E402
    QFileSystemWatcher, QModelIndex, QObject, QPointF, QProcess, QRectF, QSortFilterProxyModel, Qt, QTimer, Signal,
)
from PySide6.QtGui import (  # noqa: E402
    QAction, QBrush, QColor, QFont, QKeySequence, QPainter, QPalette, QPen, QPixmap, QStandardItem,
    QStandardItemModel, QUndoCommand, QUndoStack,
)
from PySide6.QtWidgets import (  # noqa: E402
    QApplication, QCheckBox, QColorDialog, QComboBox, QDockWidget, QDoubleSpinBox, QFormLayout, QGraphicsPixmapItem,
    QGraphicsScene, QGraphicsView, QHBoxLayout, QLabel, QLineEdit, QMainWindow, QMessageBox, QProgressBar,
    QPushButton, QScrollArea, QStyleFactory, QTabWidget, QToolButton, QTreeView, QVBoxLayout, QWidget,
)

import model  # noqa: E402
from model import Document, Screen  # noqa: E402

# ---- words ---------------------------------------------------------------

WORDS = {
    "title": ("Primitive — редактор интерфейса", "Primitive — interface editor"),
    "screens": ("Экраны и элементы", "Screens and elements"),
    "search": ("поиск: экран или id…", "search: screen or id…"),
    "element": ("Элемент", "Element"),
    "sheet": ("Лист стиля", "Style sheet"),
    "none_selected": ("Ничего не выбрано — щёлкните элемент на экране.", "Nothing selected — click an element."),
    "offset": ("Сдвиг x / y", "Offset x / y"),
    "size": ("Рост ш / в", "Grow w / h"),
    "scale": ("Масштаб текста", "Text scale"),
    "colour": ("Цвет текста", "Text colour"),
    "hidden": ("Скрыт", "Hidden"),
    "reset": ("Сбросить элемент", "Reset element"),
    "default": ("—", "—"),
    "too_small": ("меньше пальца на телефоне!", "smaller than a finger on a phone!"),
    "undo": ("Отменить", "Undo"),
    "redo": ("Вернуть", "Redo"),
    "save": ("Сохранить", "Save"),
    "reload": ("С диска", "Reload"),
    "render": ("Перерисовать", "Re-render"),
    "render_all": ("Перерисовать все", "Re-render all"),
    "fit": ("Вписать", "Fit"),
    "one": ("1:1", "1:1"),
    "finger": ("Пальцы", "Fingers"),
    "type": ("Шрифт", "Type"),
    "rhythm": ("Ритм и отступы", "Rhythm and space"),
    "colours": ("Цвета", "Colours"),
    "materials": ("Материалы", "Materials"),
    "on_dark": ("на тёмном", "on dark"),
    "on_light": ("на бумаге", "on paper"),
    "saved": ("Сохранено. Запущенная игра подхватит за полсекунды.", "Saved. A running game picks it up within half a second."),
    "reloaded": ("Перечитано с диска.", "Reloaded from disk."),
    "changed_on_disk": ("Файл изменён на диске, а здесь есть несохранённое — «С диска» заберёт его.",
                        "The file changed on disk and there are unsaved edits here — Reload takes the disk's."),
    "no_renderer": ("Не найдена программа primitive_ui_editor.exe, которая рисует экраны. "
                    "Запустите tools\\ui_editor\\ui-editor.bat — он соберёт её один раз.",
                    "primitive_ui_editor.exe, which draws the screens, was not found. "
                    "Run tools\\ui_editor\\ui-editor.bat — it builds it once."),
    "drawing": ("рисую…", "drawing…"),
    "stale": ("картинка старее листа", "picture older than the sheet"),
    "render_failed": ("Не нарисовалось", "Drawing failed"),
    "unsaved_q": ("Есть несохранённые изменения. Сохранить?", "There are unsaved changes. Save them?"),
    "pick": ("Выбрать…", "Pick…"),
    "clear": ("Снять", "Clear"),
    "not_drawn": ("ещё не нарисован", "not drawn yet"),
}

LANG = 0


def T(key: str) -> str:
    pair = WORDS.get(key)
    if pair is None:
        return key
    return pair[LANG] or pair[1]


def pick_language() -> int:
    env = os.environ.get("PRIMITIVE_UI_LANG", "")
    if env:
        return 0 if env.startswith("ru") else 1
    try:
        code = locale.getlocale()[0] or ""
    except Exception:
        code = ""
    from PySide6.QtCore import QLocale
    if QLocale.system().language() == QLocale.Language.Russian or code.lower().startswith("ru"):
        return 0
    return 1


PRESETS = [("1920x1080", "1920×1080 мышь"), ("1280x720_touch", "1280×720 палец"), ("2400x1080_touch", "2400×1080 палец")]
LANGS = ["ru", "en"]

# ---- the renderer ----------------------------------------------------------


class Renderer(QObject):
    """Runs `primitive_ui_editor --dump` and knows which pictures are of
    which text.

    **A picture is of a text, not of a file.** Each job draws from a copy of
    the sheet as it is in the editor (saved or not), and the cache remembers
    the copy's digest beside each picture (`stamps.json`). A picture whose
    digest is not the editor's is shown anyway -- a screen that is a moment
    old is more use than a blank one -- and drawn again behind it.
    """

    rendered = Signal(str)  # a stem
    busy = Signal(bool)
    failed = Signal(str)

    PARALLEL = 3

    def __init__(self, exe: Path | None, cache: Path):
        super().__init__()
        self.exe = exe
        self.cache = cache
        cache.mkdir(parents=True, exist_ok=True)
        self.stamps_path = cache / "stamps.json"
        try:
            self.stamps = json.loads(self.stamps_path.read_text(encoding="utf-8"))
        except Exception:
            self.stamps = {}
        self.queue: list[tuple] = []  # (stems, args, digest, text, first)
        self.running: dict[QProcess, tuple] = {}  # (stems, digest, sheet copy, args, first)

    def fresh(self, stem: str, digest: str) -> bool:
        return self.stamps.get(stem) == digest and (self.cache / f"{stem}.png").is_file()

    def _stems(self, args: dict) -> list[str]:
        screens = [args["screen"]] if "screen" in args else None
        presets = [PRESETS[args["preset"]][0]] if "preset" in args else [p[0] for p in PRESETS]
        langs = [args["lang"]] if "lang" in args else LANGS
        if screens is None:
            screens = [s["key"] for s in read_index(self.cache).get("screens", [])]
        return [model.stem(s, p, lang) for s in screens for p in presets for lang in langs]

    def request(self, args: dict, digest: str, text: str, first: bool = True) -> None:
        """Asks for pictures. `first`: the one on screen, which jumps the
        queue and has a slot of its own -- the owner waiting a minute for
        the button he just moved, behind a background fill of every other
        screen, would be the editor at its worst."""
        if self.exe is None:
            return
        stems = self._stems(args)
        for running, d, _, _, _ in self.running.values():
            if d == digest and stems and set(stems) <= set(running):
                return
        self.queue = [q for q in self.queue if not (set(q[0]) <= set(stems) and stems)]
        job = (stems, args, digest, text, first)
        if first:
            self.queue.insert(0, job)
        else:
            self.queue.append(job)
        self._pump()

    def _pump(self) -> None:
        while self.queue:
            stems, args, digest, text, first = self.queue[0]
            background = sum(1 for r in self.running.values() if not r[4])
            if first and len(self.running) >= self.PARALLEL + 1:
                break
            if not first and background >= self.PARALLEL - 1:
                break
            self.queue.pop(0)
            sheet = self.cache / f"_sheet_{digest}.toml"
            if not sheet.is_file():
                with open(sheet, "w", encoding="utf-8", newline="") as f:
                    f.write(text)
            cmd = ["--dump", str(self.cache)]
            if "screen" in args:
                cmd += ["--screen", args["screen"]]
            if "preset" in args:
                cmd += ["--preset", str(args["preset"])]
            if "lang" in args:
                cmd += ["--lang", args["lang"]]
            cmd.append(str(sheet))
            proc = QProcess(self)
            proc.setProcessChannelMode(QProcess.ProcessChannelMode.MergedChannels)
            proc.finished.connect(lambda code, status, p=proc: self._done(p, code))
            self.running[proc] = (stems, digest, sheet, args, first)
            proc.start(str(self.exe), cmd)
        self.busy.emit(bool(self.running) or bool(self.queue))

    def stop(self) -> None:
        """Ends every drawing under way: the window is closing, and a
        program left drawing into the cache would outlive it."""
        self.queue.clear()
        for proc, (_, _, sheet, _, _) in list(self.running.items()):
            proc.finished.disconnect()
            proc.kill()
            proc.waitForFinished(2000)
            try:
                sheet.unlink()
            except OSError:
                pass
        self.running.clear()

    def _done(self, proc: QProcess, code: int) -> None:
        if proc not in self.running:
            return
        stems, digest, sheet, args, _ = self.running.pop(proc)
        if not stems:
            # Asked before there was an index to name the screens by.
            stems = self._stems(args)
        out = bytes(proc.readAll()).decode("utf-8", "replace")
        proc.deleteLater()
        if code != 0:
            self.failed.emit(out.strip()[-600:] or f"exit code {code}")
        else:
            for s in stems:
                if (self.cache / f"{s}.png").is_file():
                    self.stamps[s] = digest
            try:
                self.stamps_path.write_text(json.dumps(self.stamps, indent=0), encoding="utf-8")
            except OSError:
                pass
            for s in stems:
                self.rendered.emit(s)
        if not any(r[1] == digest for r in self.running.values()) and not any(q[2] == digest for q in self.queue):
            try:
                sheet.unlink()
            except OSError:
                pass
        self._pump()


def screen_of(stem: str) -> str | None:
    """`settings_light_1280x720_touch_ru` -> `settings_light`."""
    for preset, _ in PRESETS:
        marker = f"_{preset}_"
        if marker in stem:
            return stem[: stem.index(marker)]
    return None


def read_index(cache: Path) -> dict:
    try:
        return json.loads((cache / "index.json").read_text(encoding="utf-8"))
    except Exception:
        return {}


# ---- undo ------------------------------------------------------------------


class TextChange(QUndoCommand):
    """One step: the sheet's whole text before and after. Steps with the
    same `merge` key in a row (a spin box held down, one slider dragged)
    become one, so Ctrl+Z undoes the gesture and not each of its ticks."""

    def __init__(self, editor: "Editor", before: str, after: str, label: str, merge: str | None):
        super().__init__(label)
        self.editor, self.before, self.after, self.merge = editor, before, after, merge
        self.first = True

    def id(self) -> int:
        return -1 if self.merge is None else (hash(self.merge) & 0x7FFFFFFF)

    def mergeWith(self, other) -> bool:
        if not isinstance(other, TextChange) or other.merge != self.merge or self.merge is None:
            return False
        self.after = other.after
        return True

    def redo(self) -> None:
        if self.first:
            self.first = False  # the change is already in force
            return
        self.editor.set_text(self.after)

    def undo(self) -> None:
        self.editor.set_text(self.before)


# ---- the canvas ------------------------------------------------------------

HANDLE = 7.0  # half a corner handle, in window pixels


class Canvas(QGraphicsView):
    """The screen as the game drew it, the outlines over it, and the hand."""

    def __init__(self, editor: "Editor"):
        super().__init__()
        self.editor = editor
        self.setScene(QGraphicsScene(self))
        self.picture = QGraphicsPixmapItem()
        self.picture.setTransformationMode(Qt.TransformationMode.FastTransformation)
        self.scene().addItem(self.picture)
        self.setRenderHint(QPainter.RenderHint.Antialiasing, False)
        self.setTransformationAnchor(QGraphicsView.ViewportAnchor.AnchorUnderMouse)
        self.setViewportUpdateMode(QGraphicsView.ViewportUpdateMode.FullViewportUpdate)
        self.setBackgroundBrush(QColor(28, 30, 34))
        self.setMouseTracking(True)
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.drag = None  # ("move"|"resize"|"pan", ...)
        self.hovered: str | None = None
        self.fitted = True

    # ---- geometry ----

    def set_picture(self, pixmap: QPixmap | None, w: int, h: int) -> None:
        if pixmap is None or pixmap.isNull():
            pixmap = QPixmap(w, h)
            pixmap.fill(QColor(70, 78, 92))
        self.picture.setPixmap(pixmap)
        self.scene().setSceneRect(QRectF(-40, -40, w + 80, h + 80))
        if self.fitted:
            self.fit()
        self.viewport().update()

    def fit(self) -> None:
        self.fitted = True
        self.fitInView(self.picture, Qt.AspectRatioMode.KeepAspectRatio)

    def one_to_one(self) -> None:
        self.fitted = False
        self.resetTransform()

    def resizeEvent(self, e) -> None:
        super().resizeEvent(e)
        if self.fitted:
            self.fit()

    def wheelEvent(self, e) -> None:
        self.fitted = False
        factor = 1.15 if e.angleDelta().y() > 0 else 1 / 1.15
        self.scale(factor, factor)
        self.editor.show_zoom()

    def zoom(self) -> float:
        return self.transform().m11()

    def handles(self) -> list[tuple[tuple[int, int], QRectF]]:
        r = self.editor.selected_rect()
        if r is None:
            return []
        s = HANDLE / max(self.zoom(), 1e-6)
        out = []
        for cx in (-1, 1):
            for cy in (-1, 1):
                x = r[0] if cx < 0 else r[0] + r[2]
                y = r[1] if cy < 0 else r[1] + r[3]
                out.append(((cx, cy), QRectF(x - s, y - s, 2 * s, 2 * s)))
        return out

    # ---- the hand ----

    def mousePressEvent(self, e) -> None:
        p = self.mapToScene(e.position().toPoint())
        if e.button() in (Qt.MouseButton.MiddleButton, Qt.MouseButton.RightButton):
            self.drag = ("pan", e.position())
            self.setCursor(Qt.CursorShape.ClosedHandCursor)
            return
        if e.button() != Qt.MouseButton.LeftButton:
            return
        for corner, box in self.handles():
            if box.contains(p):
                self.drag = ("resize", corner, p, list(self.editor.current_size()))
                return
        eid = self.editor.pick(p.x(), p.y())
        self.editor.select(eid)
        if eid is not None:
            self.drag = ("move", eid, p, list(self.editor.current_offset()))

    def mouseMoveEvent(self, e) -> None:
        p = self.mapToScene(e.position().toPoint())
        self.editor.show_pointer(p)
        if self.drag is None:
            eid = self.editor.pick(p.x(), p.y())
            over_handle = any(box.contains(p) for _, box in self.handles())
            self.setCursor(Qt.CursorShape.SizeFDiagCursor if over_handle else Qt.CursorShape.ArrowCursor)
            if eid != self.hovered:
                self.hovered = eid
                self.viewport().update()
            return
        kind = self.drag[0]
        if kind == "pan":
            last = self.drag[1]
            d = e.position() - last
            self.drag = ("pan", e.position())
            self.horizontalScrollBar().setValue(self.horizontalScrollBar().value() - int(d.x()))
            self.verticalScrollBar().setValue(self.verticalScrollBar().value() - int(d.y()))
            return
        if kind == "move":
            _, eid, start, offset = self.drag
            self.editor.preview_override({"offset": model.drag_offset(self.editor.shown, offset, p.x() - start.x(), p.y() - start.y())})
        elif kind == "resize":
            _, corner, start, size = self.drag
            el = self.editor.selected_element()
            if el is not None:
                self.editor.preview_override(
                    {"size": model.drag_corner(self.editor.shown, el, size, corner, p.x() - start.x(), p.y() - start.y())}
                )
        self.viewport().update()

    def mouseReleaseEvent(self, e) -> None:
        drag, self.drag = self.drag, None
        self.setCursor(Qt.CursorShape.ArrowCursor)
        if drag is None or drag[0] == "pan":
            return
        self.editor.commit_preview("сдвиг" if drag[0] == "move" else "размер")

    def keyPressEvent(self, e) -> None:
        step = 10 if e.modifiers() & Qt.KeyboardModifier.ShiftModifier else 1
        k = e.key()
        moves = {Qt.Key.Key_Left: (-step, 0), Qt.Key.Key_Right: (step, 0), Qt.Key.Key_Up: (0, -step), Qt.Key.Key_Down: (0, step)}
        if k in moves and self.editor.selected:
            self.editor.nudge(*moves[k])
            return
        if k in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace) and self.editor.selected:
            self.editor.reset_element()
            return
        if k == Qt.Key.Key_H and self.editor.selected:
            self.editor.toggle_hidden()
            return
        if k == Qt.Key.Key_Escape:
            self.editor.select(None)
            return
        super().keyPressEvent(e)

    # ---- the outlines ----

    def drawForeground(self, painter: QPainter, rect: QRectF) -> None:
        ed = self.editor
        if ed.shown is None:
            return
        z = max(self.zoom(), 1e-6)

        def pen(colour, width, style=Qt.PenStyle.SolidLine):
            p = QPen(QColor(*colour), width / z)
            p.setStyle(style)
            return p

        painter.setBrush(Qt.BrushStyle.NoBrush)
        if ed.finger_overlay and ed.shown.touch:
            painter.setPen(pen((235, 50, 40), 2))
            for el in ed.shown.elements:
                r = ed.rect_of(el)
                if not ed.is_hidden(el.id) and model.too_small_for_a_finger(ed.shown, el, r):
                    painter.drawRect(QRectF(*r))
        if ed.show_all:
            painter.setPen(pen((120, 200, 255, 70), 1))
            for el in ed.shown.elements:
                painter.drawRect(QRectF(*ed.rect_of(el)))
        if self.hovered and self.hovered != ed.selected:
            el = ed.shown.find(self.hovered)
            if el is not None:
                painter.setPen(pen((120, 200, 255, 200), 1.5))
                painter.drawRect(QRectF(*ed.rect_of(el)))
        r = ed.selected_rect()
        if r is not None:
            hidden = ed.is_hidden(ed.selected)
            painter.setPen(pen((255, 210, 60), 2, Qt.PenStyle.DashLine if hidden else Qt.PenStyle.SolidLine))
            painter.drawRect(QRectF(*r))
            # Where it was drawn on the picture, if the picture is behind.
            el = ed.selected_element()
            if el is not None and [round(v, 1) for v in el.rect] != [round(v, 1) for v in r]:
                painter.setPen(pen((255, 210, 60, 90), 1, Qt.PenStyle.DotLine))
                painter.drawRect(QRectF(*el.rect))
            painter.setBrush(QBrush(QColor(255, 210, 60)))
            painter.setPen(pen((40, 30, 0), 1))
            for _, box in self.handles():
                painter.drawRect(box)
            # The id, on a dark tab above the outline.
            painter.save()
            painter.resetTransform()
            top_left = self.mapFromScene(QPointF(r[0], r[1]))
            label = ed.selected + ("  (скрыт)" if hidden else "")
            f = QFont(self.font())
            f.setPointSizeF(9.5)
            painter.setFont(f)
            w = painter.fontMetrics().horizontalAdvance(label) + 10
            box = QRectF(top_left.x(), top_left.y() - 20, w, 18)
            painter.fillRect(box, QColor(20, 20, 20, 220))
            painter.setPen(QColor(255, 220, 100))
            painter.drawText(box, Qt.AlignmentFlag.AlignCenter, label)
            painter.restore()


# ---- small widgets ---------------------------------------------------------


def spin(lo, hi, step, decimals, on_change, special=None) -> QDoubleSpinBox:
    s = QDoubleSpinBox()
    s.setRange(lo, hi)
    s.setSingleStep(step)
    s.setDecimals(decimals)
    s.setKeyboardTracking(False)
    s.setAccelerated(True)
    if special:
        s.setSpecialValueText(special)
    s.valueChanged.connect(on_change)
    return s


class ColourField(QWidget):
    """A swatch that opens the picker, and the hex beside it."""

    changed = Signal(object)  # "#rrggbb" or None

    def __init__(self, clearable: bool):
        super().__init__()
        lay = QHBoxLayout(self)
        lay.setContentsMargins(0, 0, 0, 0)
        self.swatch = QPushButton()
        self.swatch.setFixedSize(44, 22)
        self.swatch.clicked.connect(self.pick)
        self.hex = QLineEdit()
        self.hex.setPlaceholderText("#rrggbb")
        self.hex.setMaximumWidth(96)
        self.hex.editingFinished.connect(self.typed)
        lay.addWidget(self.swatch)
        lay.addWidget(self.hex)
        if clearable:
            b = QToolButton()
            b.setText("×")
            b.setToolTip(T("clear"))
            b.clicked.connect(lambda: self.changed.emit(None))
            lay.addWidget(b)
        lay.addStretch(1)
        self.value: str | None = None

    def show_value(self, hex_: str | None) -> None:
        self.value = hex_
        self.hex.blockSignals(True)
        self.hex.setText(hex_ or "")
        self.hex.blockSignals(False)
        colour = QColor(hex_[:7]) if hex_ and model.valid_hex(hex_) else None
        if colour is None:
            self.swatch.setStyleSheet("background: transparent; border: 1px dashed #777;")
        else:
            self.swatch.setStyleSheet(f"background: {colour.name()}; border: 1px solid #111;")

    def pick(self) -> None:
        start = QColor(self.value[:7]) if self.value and model.valid_hex(self.value) else QColor("#ffffff")
        if self.value and len(self.value) == 9:
            start.setAlpha(int(self.value[7:9], 16))
        c = QColorDialog.getColor(start, self, "", QColorDialog.ColorDialogOption.ShowAlphaChannel)
        if c.isValid():
            hex_ = c.name() if c.alpha() == 255 else c.name() + f"{c.alpha():02x}"
            self.changed.emit(hex_)

    def typed(self) -> None:
        t = self.hex.text().strip().lower()
        if t and not t.startswith("#"):
            t = "#" + t
        if model.valid_hex(t) and t != self.value:
            self.changed.emit(t)
        elif not model.valid_hex(t):
            self.show_value(self.value)


# ---- the window -------------------------------------------------------------


class Editor(QMainWindow):
    def __init__(self, sheet: Path, exe: Path | None, cache: Path, quiet: bool = False):
        super().__init__()
        self.doc = Document(sheet)
        self.stack = QUndoStack(self)
        self.stack.cleanChanged.connect(self.show_title)
        self.renderer = Renderer(exe, cache)
        self.renderer.rendered.connect(self.on_rendered)
        self.renderer.busy.connect(self.on_busy)
        self.renderer.failed.connect(self.on_failed)
        self.cache = cache
        self.index = read_index(cache)
        self.screen_key = "main"
        self.preset = 0
        self.lang = "ru"
        self.shown: Screen | None = None
        self.selected: str | None = None
        self.preview: dict | None = None  # the override a drag is showing, not yet written
        self.finger_overlay = True
        self.show_all = False
        self.render_timer = QTimer(self, singleShot=True, interval=300)
        self.render_timer.timeout.connect(self.render_current)

        self.canvas = Canvas(self)
        self.setCentralWidget(self.canvas)
        self.build_toolbar()
        self.build_tree()
        self.build_element_panel()
        self.build_sheet_panel()
        self.pointer = QLabel()
        self.zoom_label = QLabel()
        self.statusBar().addPermanentWidget(self.pointer)
        self.statusBar().addPermanentWidget(self.zoom_label)

        self.watcher = QFileSystemWatcher([str(sheet)], self)
        self.watcher.fileChanged.connect(self.on_disk_changed)

        self.resize(1600, 900)
        self.show_title()
        self.refresh_sheet_panel()
        self.load_screen()
        if exe is None and not quiet:
            QTimer.singleShot(200, lambda: QMessageBox.warning(self, T("title"), T("no_renderer")))
        elif exe is not None:
            self.prefill()

    # ---- building the window ----

    def build_toolbar(self) -> None:
        tb = self.addToolBar("main")
        tb.setMovable(False)

        def act(text, slot, shortcut=None, checkable=False):
            a = QAction(text, self)
            if shortcut:
                a.setShortcuts(shortcut if isinstance(shortcut, list) else [shortcut])
            a.setCheckable(checkable)
            a.triggered.connect(slot)
            tb.addAction(a)
            return a

        undo = self.stack.createUndoAction(self, T("undo"))
        undo.setShortcuts([QKeySequence.StandardKey.Undo])
        redo = self.stack.createRedoAction(self, T("redo"))
        redo.setShortcuts([QKeySequence("Ctrl+Y"), QKeySequence("Ctrl+Shift+Z")])
        tb.addAction(undo)
        tb.addAction(redo)
        act(T("save"), self.save, QKeySequence.StandardKey.Save)
        act(T("reload"), self.reload)
        tb.addSeparator()
        self.preset_box = QComboBox()
        for _, label in PRESETS:
            self.preset_box.addItem(label if LANG == 0 else label.replace("мышь", "mouse").replace("палец", "touch"))
        self.preset_box.currentIndexChanged.connect(self.set_preset)
        tb.addWidget(self.preset_box)
        self.lang_box = QComboBox()
        self.lang_box.addItems(LANGS)
        self.lang_box.currentTextChanged.connect(self.set_lang)
        tb.addWidget(self.lang_box)
        tb.addSeparator()
        act(T("fit"), lambda: (self.canvas.fit(), self.show_zoom()), QKeySequence("Ctrl+0"))
        act(T("one"), lambda: (self.canvas.one_to_one(), self.show_zoom()), QKeySequence("Ctrl+1"))
        f = act(T("finger"), self.toggle_finger, None, True)
        f.setChecked(True)
        a = act("Все рамки" if LANG == 0 else "All outlines", self.toggle_all, None, True)
        a.setChecked(False)
        tb.addSeparator()
        act(T("render"), lambda: self.render_current(force=True), QKeySequence("F5"))
        act(T("render_all"), lambda: self.prefill(force=True))
        self.spinner = QProgressBar()
        self.spinner.setRange(0, 0)
        self.spinner.setFixedWidth(90)
        self.spinner.setFixedHeight(14)
        self.spinner.setTextVisible(False)
        # A widget on a tool bar is shown and hidden through its action.
        self.spinner_action = tb.addWidget(self.spinner)
        self.spinner_action.setVisible(False)
        self.picture_state = QLabel()
        tb.addWidget(self.picture_state)

        prev_screen = QAction(self)
        prev_screen.setShortcut(QKeySequence("PgUp"))
        prev_screen.triggered.connect(lambda: self.step_screen(-1))
        next_screen = QAction(self)
        next_screen.setShortcut(QKeySequence("PgDown"))
        next_screen.triggered.connect(lambda: self.step_screen(1))
        self.addAction(prev_screen)
        self.addAction(next_screen)

    def build_tree(self) -> None:
        dock = QDockWidget(T("screens"), self)
        dock.setObjectName("screens")
        w = QWidget()
        lay = QVBoxLayout(w)
        lay.setContentsMargins(4, 4, 4, 4)
        self.search = QLineEdit()
        self.search.setPlaceholderText(T("search"))
        self.search.setClearButtonEnabled(True)
        lay.addWidget(self.search)
        self.tree_model = QStandardItemModel()
        self.proxy = QSortFilterProxyModel()
        self.proxy.setSourceModel(self.tree_model)
        self.proxy.setRecursiveFilteringEnabled(True)
        self.proxy.setFilterCaseSensitivity(Qt.CaseSensitivity.CaseInsensitive)
        self.search.textChanged.connect(self.on_search)
        self.tree = QTreeView()
        self.tree.setModel(self.proxy)
        self.tree.setHeaderHidden(True)
        self.tree.setUniformRowHeights(True)
        self.tree.clicked.connect(self.on_tree_clicked)
        self.tree.activated.connect(self.on_tree_clicked)
        lay.addWidget(self.tree)
        dock.setWidget(w)
        dock.setMinimumWidth(270)
        self.addDockWidget(Qt.DockWidgetArea.LeftDockWidgetArea, dock)
        self.fill_tree()

    def screens(self) -> list[dict]:
        listed = self.index.get("screens")
        if listed:
            return listed
        # No dump yet: the screens the game has, by the keys `Shot::key` gives.
        keys = ["main", "worlds", "new_world", "settings", "settings_graphics", "settings_light", "settings_detail",
                "settings_sound", "settings_controls", "controls", "touch_layout", "orbit", "pause", "servers",
                "server_form", "server_window", "connecting", "credits", "inventory", "chest", "station", "chat",
                "death", "hud"]
        return [{"key": k, "name": k} for k in keys]

    def fill_tree(self) -> None:
        self.tree_model.clear()
        self.screen_items = {}
        bold = QFont()
        bold.setBold(True)
        for s in self.screens():
            item = QStandardItem(f"{s['key']}  —  {s['name']}")
            item.setData(("screen", s["key"]), Qt.ItemDataRole.UserRole)
            item.setEditable(False)
            item.setFont(bold)
            self.tree_model.appendRow(item)
            self.screen_items[s["key"]] = item
            self.fill_screen_children(s["key"])

    def screen_json(self, key: str, any_view: bool = False) -> Path | None:
        p = self.cache / f"{model.stem(key, PRESETS[self.preset][0], self.lang)}.json"
        if p.is_file() or not any_view:
            return p if p.is_file() else None
        for preset, _ in PRESETS:
            for lang in LANGS:
                q = self.cache / f"{model.stem(key, preset, lang)}.json"
                if q.is_file():
                    return q
        return None

    def fill_screen_children(self, key: str) -> None:
        item = self.screen_items.get(key)
        if item is None:
            return
        item.removeRows(0, item.rowCount())
        path = self.screen_json(key, any_view=True)
        if path is None:
            child = QStandardItem(f"({T('not_drawn')})")
            child.setEditable(False)
            child.setForeground(QColor(140, 140, 140))
            item.appendRow(child)
            return
        try:
            screen = Screen.load(path)
        except Exception:
            return
        overrides = self.doc.values().get("element", {})
        for el in screen.elements:
            child = QStandardItem(el.id)
            child.setData(("element", key, el.id), Qt.ItemDataRole.UserRole)
            child.setEditable(False)
            o = overrides.get(el.id)
            if o:
                child.setForeground(QColor(255, 214, 110))
                if o.get("hidden"):
                    f = QFont()
                    f.setItalic(True)
                    child.setFont(f)
                    child.setForeground(QColor(150, 150, 150))
            item.appendRow(child)

    def build_element_panel(self) -> None:
        dock = QDockWidget(T("element"), self)
        dock.setObjectName("element")
        w = QWidget()
        form = QFormLayout(w)
        self.el_id = QLabel(T("none_selected"))
        self.el_id.setWordWrap(True)
        self.el_id.setTextInteractionFlags(Qt.TextInteractionFlag.TextSelectableByMouse)
        form.addRow(self.el_id)
        self.el_px = QLabel()
        self.el_px.setStyleSheet("color: #9aa;")
        form.addRow(self.el_px)

        def pair(key):
            row = QHBoxLayout()
            a = spin(-4, 4, 0.001, 4, lambda _: self.edit_pair(key))
            b = spin(-4, 4, 0.001, 4, lambda _: self.edit_pair(key))
            row.addWidget(a)
            row.addWidget(b)
            return row, a, b

        row, self.off_x, self.off_y = pair("offset")
        form.addRow(T("offset"), row)
        row, self.size_w, self.size_h = pair("size")
        form.addRow(T("size"), row)
        self.scale = spin(0.25, 4.0, 0.05, 2, self.edit_scale, special=T("default"))
        form.addRow(T("scale"), self.scale)
        self.el_colour = ColourField(clearable=True)
        self.el_colour.changed.connect(lambda v: self.change_element({"colour": v}, "цвет"))
        form.addRow(T("colour"), self.el_colour)
        self.hidden_box = QCheckBox()
        self.hidden_box.toggled.connect(lambda on: self.change_element({"hidden": on}, "скрыть"))
        form.addRow(T("hidden"), self.hidden_box)
        self.reset_button = QPushButton(T("reset"))
        self.reset_button.clicked.connect(self.reset_element)
        form.addRow(self.reset_button)
        self.finger_warning = QLabel(T("too_small"))
        self.finger_warning.setStyleSheet("color: #ff6a50; font-weight: bold;")
        form.addRow(self.finger_warning)
        self.finger_warning.hide()
        hint = QLabel(
            "Тащить — сдвиг, углы — размер, стрелки — 1 px (Shift — 10), Del — сброс, H — скрыть, "
            "колесо — масштаб, правая/средняя кнопка — панорама, PgUp/PgDn — экраны."
            if LANG == 0 else
            "Drag to move, corners to resize, arrows nudge 1 px (Shift 10), Del resets, H hides, "
            "wheel zooms, right/middle button pans, PgUp/PgDn switch screens."
        )
        hint.setWordWrap(True)
        hint.setStyleSheet("color: #8a8f98;")
        form.addRow(hint)
        dock.setWidget(w)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, dock)
        self.element_widgets = [self.off_x, self.off_y, self.size_w, self.size_h, self.scale, self.el_colour, self.hidden_box, self.reset_button]

    def build_sheet_panel(self) -> None:
        dock = QDockWidget(T("sheet"), self)
        dock.setObjectName("sheet")
        tabs = QTabWidget()
        self.global_spins: dict[tuple, QDoubleSpinBox] = {}
        self.global_colours: dict[tuple, ColourField] = {}
        self.global_materials: dict[str, QComboBox] = {}

        def page(rows):
            w = QWidget()
            form = QFormLayout(w)
            for r in rows:
                form.addRow(*r)
            area = QScrollArea()
            area.setWidgetResizable(True)
            area.setWidget(w)
            return area

        def number(table, key, lo, hi, step, decimals):
            s = spin(lo, hi, step, decimals, lambda v, t=table, k=key: self.edit_global(t, k, v))
            self.global_spins[(table, key)] = s
            return (key, s)

        tabs.addTab(page([number("type", k, 0.3, 6.0, 0.05, 2) for k in model.TYPE_ROLES]), T("type"))
        tabs.addTab(
            page(
                [number("rhythm", k, 0.0, 40.0, 0.5, 2) for k in model.RHYTHM]
                + [number("space", k, 0.0, 0.3, 0.001, 4) for k in model.SPACE]
            ),
            T("rhythm"),
        )
        rows = [(QLabel(f"<b>{T('on_dark')}</b>"),)]
        for k in model.ROLES:
            c = ColourField(clearable=False)
            c.changed.connect(lambda v, key=k: v and self.edit_global_colour(("colour",), key, v))
            self.global_colours[(("colour",), k)] = c
            rows.append((k, c))
        rows.append((QLabel(f"<b>{T('on_light')}</b>"),))
        for k in model.LIGHT_ROLES:
            c = ColourField(clearable=False)
            c.changed.connect(lambda v, key=k: v and self.edit_global_colour(("colour", "on_light"), key, v))
            self.global_colours[(("colour", "on_light"), k)] = c
            rows.append((k, c))
        tabs.addTab(page(rows), T("colours"))
        mats = []
        for surface in model.SURFACES:
            box = QComboBox()
            box.addItems(model.MATERIALS)
            box.currentTextChanged.connect(lambda m, s=surface: self.change(lambda d: d.set_global(["material"], s, m), "материал"))
            self.global_materials[surface] = box
            mats.append((surface, box))
        tabs.addTab(page(mats), T("materials"))
        dock.setWidget(tabs)
        self.addDockWidget(Qt.DockWidgetArea.RightDockWidgetArea, dock)

    # ---- the text ----

    def change(self, fn, label: str, merge: str | None = None) -> None:
        """Runs `fn(doc)` as one step on the undo stack."""
        before = self.doc.text
        try:
            fn(self.doc)
        except Exception as e:  # a value the sheet would refuse
            self.statusBar().showMessage(str(e), 5000)
            self.doc.sheet.text = before
            return
        after = self.doc.text
        self.doc.undo_stack.clear()
        self.doc.redo_stack.clear()
        if after == before:
            return
        self.stack.push(TextChange(self, before, after, label, merge))
        self.text_changed()

    def set_text(self, text: str) -> None:
        self.doc.sheet.text = text
        self.text_changed()

    def text_changed(self) -> None:
        self.show_title()
        self.refresh_element_panel()
        self.refresh_sheet_panel()
        self.fill_screen_children(self.screen_key)
        self.select_in_tree()
        self.show_picture_state()
        self.canvas.viewport().update()
        self.render_timer.start()

    def show_title(self, *_) -> None:
        self.setWindowTitle(f"{T('title')} — {self.doc.path}" + ("  *" if self.doc.dirty() else ""))

    def save(self) -> None:
        self.doc.save()
        self.stack.setClean()
        self.show_title()
        self.statusBar().showMessage(T("saved"), 6000)

    def reload(self) -> None:
        disk = Path(self.doc.path).read_bytes().decode("utf-8")
        self.doc.saved = disk
        self.change(lambda d: setattr(d.sheet, "text", disk), "с диска")
        self.show_title()
        self.statusBar().showMessage(T("reloaded"), 4000)

    def on_disk_changed(self, path: str) -> None:
        # Editors that save by replacing the file drop it from the watch.
        if path not in self.watcher.files():
            self.watcher.addPath(path)
        try:
            disk = Path(path).read_bytes().decode("utf-8")
        except OSError:
            return
        if disk == self.doc.saved:
            return
        if not self.doc.dirty():
            self.reload()
        else:
            self.statusBar().showMessage(T("changed_on_disk"), 10000)

    def closeEvent(self, e) -> None:
        if self.doc.dirty():
            answer = QMessageBox.question(
                self, T("title"), T("unsaved_q"),
                QMessageBox.StandardButton.Save | QMessageBox.StandardButton.Discard | QMessageBox.StandardButton.Cancel,
            )
            if answer == QMessageBox.StandardButton.Cancel:
                e.ignore()
                return
            if answer == QMessageBox.StandardButton.Save:
                self.save()
        self.renderer.stop()
        self.stack.cleanChanged.disconnect()
        e.accept()

    # ---- screens ----

    def step_screen(self, by: int) -> None:
        keys = [s["key"] for s in self.screens()]
        i = keys.index(self.screen_key) if self.screen_key in keys else 0
        self.show_screen(keys[(i + by) % len(keys)])

    def show_screen(self, key: str, select: str | None = None) -> None:
        if key != self.screen_key:
            self.screen_key = key
            self.selected = None
        if select is not None:
            self.selected = select
        self.load_screen()

    def set_preset(self, i: int) -> None:
        self.preset = i
        self.load_screen()

    def set_lang(self, lang: str) -> None:
        self.lang = lang
        self.load_screen()

    def stem(self) -> str:
        return model.stem(self.screen_key, PRESETS[self.preset][0], self.lang)

    def load_screen(self) -> None:
        stem = self.stem()
        json_path = self.cache / f"{stem}.json"
        png = self.cache / f"{stem}.png"
        try:
            self.shown = Screen.load(json_path) if json_path.is_file() else None
        except Exception:
            self.shown = None
        w, h = (int(v) for v in PRESETS[self.preset][0].split("_")[0].split("x"))
        self.canvas.set_picture(QPixmap(str(png)) if png.is_file() else None, w, h)
        if self.selected and (self.shown is None or self.shown.find(self.selected) is None):
            self.selected = None
        self.refresh_element_panel()
        self.show_picture_state()
        self.select_in_tree()
        self.show_zoom()
        if not self.renderer.fresh(stem, self.doc.digest()):
            self.render_current()

    def render_current(self, force: bool = False) -> None:
        if force:
            self.renderer.stamps.pop(self.stem(), None)
        if self.renderer.fresh(self.stem(), self.doc.digest()):
            return
        self.renderer.request({"screen": self.screen_key, "preset": self.preset, "lang": self.lang}, self.doc.digest(), self.doc.text)

    def prefill(self, force: bool = False) -> None:
        """Every screen drawn once in the background, so switching to one is
        instant: three programs, one a preset, behind whatever is asked for."""
        digest = self.doc.digest()
        if force:
            self.renderer.stamps.clear()
        stale = not self.index or any(
            not self.renderer.fresh(model.stem(s["key"], p, lang), digest)
            for s in self.screens() for p, _ in PRESETS for lang in LANGS
        )
        if stale:
            for i in range(len(PRESETS)):
                self.renderer.request({"preset": i}, digest, self.doc.text, first=False)

    def on_rendered(self, stem: str) -> None:
        if not self.index:
            self.index = read_index(self.cache)
            if self.index:
                self.fill_tree()
        key = screen_of(stem)
        item = self.screen_items.get(key) if key else None
        if item is not None and item.rowCount() == 1 and item.child(0).data(Qt.ItemDataRole.UserRole) is None:
            self.fill_screen_children(key)
        if stem == self.stem():
            keep = self.selected
            self.load_screen()
            self.selected = keep if self.shown and self.shown.find(keep or "") else None
            self.refresh_element_panel()
            self.canvas.viewport().update()

    def on_busy(self, busy: bool) -> None:
        self.spinner_action.setVisible(busy)
        self.show_picture_state()

    def on_failed(self, message: str) -> None:
        self.statusBar().showMessage(f"{T('render_failed')}: {message}", 15000)

    def show_picture_state(self) -> None:
        fresh = self.renderer.fresh(self.stem(), self.doc.digest())
        if self.renderer.exe is None:
            self.picture_state.setText("  " + T("no_renderer")[:60] + "…")
        elif not fresh:
            self.picture_state.setText("  " + (T("drawing") if self.renderer.running else T("stale")))
        else:
            self.picture_state.setText("")

    def show_zoom(self) -> None:
        self.zoom_label.setText(f"{self.canvas.zoom() * 100:.0f}%")

    def show_pointer(self, p) -> None:
        text = f"x {p.x():.0f}  y {p.y():.0f}"
        if self.canvas.hovered:
            text = f"{self.canvas.hovered}   " + text
        self.pointer.setText(text)

    def toggle_finger(self, on: bool) -> None:
        self.finger_overlay = on
        self.canvas.viewport().update()

    def toggle_all(self, on: bool) -> None:
        self.show_all = on
        self.canvas.viewport().update()

    # ---- the tree ----

    def on_search(self, text: str) -> None:
        self.proxy.setFilterFixedString(text)
        if text:
            self.tree.expandAll()

    def on_tree_clicked(self, index: QModelIndex) -> None:
        data = self.proxy.mapToSource(index).data(Qt.ItemDataRole.UserRole)
        if not data:
            return
        if data[0] == "screen":
            self.show_screen(data[1])
        else:
            self.show_screen(data[1], select=data[2])
            self.canvas.viewport().update()

    def select_in_tree(self) -> None:
        item = self.screen_items.get(self.screen_key)
        if item is None:
            return
        target = item
        if self.selected:
            for r in range(item.rowCount()):
                c = item.child(r)
                if c.data(Qt.ItemDataRole.UserRole) and c.data(Qt.ItemDataRole.UserRole)[-1] == self.selected:
                    target = c
                    break
        index = self.proxy.mapFromSource(target.index())
        if index.isValid():
            self.tree.blockSignals(True)
            self.tree.setCurrentIndex(index)
            self.tree.scrollTo(index)
            self.tree.blockSignals(False)

    # ---- elements ----

    def pick(self, x: float, y: float) -> str | None:
        """The element under a point: the smallest one there, so a title
        inside a panel is picked rather than the panel."""
        if self.shown is None:
            return None
        best, area = None, None
        for el in self.shown.elements:
            r = self.rect_of(el)
            if r[0] <= x <= r[0] + r[2] and r[1] <= y <= r[1] + r[3]:
                a = r[2] * r[3]
                if area is None or a < area:
                    best, area = el.id, a
        return best

    def select(self, eid: str | None) -> None:
        self.selected = eid
        self.refresh_element_panel()
        self.select_in_tree()
        self.canvas.viewport().update()

    def selected_element(self):
        if self.shown is None or self.selected is None:
            return None
        return self.shown.find(self.selected)

    def override_of(self, eid: str) -> dict:
        o = self.doc.element(eid)
        if self.preview is not None and eid == self.selected:
            o.update(self.preview)
        return o

    def rect_of(self, el) -> list:
        return model.live_rect(self.shown, el, self.override_of(el.id))

    def is_hidden(self, eid: str | None) -> bool:
        return bool(eid and self.override_of(eid).get("hidden"))

    def selected_rect(self):
        el = self.selected_element()
        return None if el is None else self.rect_of(el)

    def current_offset(self) -> list:
        return list(self.doc.element(self.selected or "").get("offset", [0.0, 0.0]))

    def current_size(self) -> list:
        return list(self.doc.element(self.selected or "").get("size", [0.0, 0.0]))

    def preview_override(self, fields: dict) -> None:
        self.preview = fields
        self.canvas.viewport().update()

    def commit_preview(self, label: str) -> None:
        fields, self.preview = self.preview, None
        if fields and self.selected:
            self.change_element(fields, label)
        self.canvas.viewport().update()

    def change_element(self, fields: dict, label: str, merge: str | None = None) -> None:
        eid = self.selected
        if not eid:
            return
        self.change(lambda d: d.set_element_fields(eid, fields), f"{label} {eid}", merge)

    def nudge(self, dx: int, dy: int) -> None:
        if self.shown is None:
            return
        offset = model.drag_offset(self.shown, self.current_offset(), dx, dy)
        self.change_element({"offset": offset}, "стрелка", merge=f"nudge {self.selected}")

    def reset_element(self) -> None:
        eid = self.selected
        if eid:
            self.change(lambda d: d.reset_element(eid), f"сброс {eid}")

    def toggle_hidden(self) -> None:
        if self.selected:
            self.change_element({"hidden": not self.is_hidden(self.selected)}, "скрыть")

    def edit_pair(self, key: str) -> None:
        if key == "offset":
            value = [self.off_x.value(), self.off_y.value()]
        else:
            value = [self.size_w.value(), self.size_h.value()]
        self.change_element({key: value}, key, merge=f"{key} {self.selected}")

    def edit_scale(self, v: float) -> None:
        self.change_element({"scale": None if v <= 0.25 else v}, "масштаб", merge=f"scale {self.selected}")

    def edit_global(self, table: str, key: str, v: float) -> None:
        self.change(lambda d: d.set_global([table], key, v), f"{table}.{key}", merge=f"{table}.{key}")

    def edit_global_colour(self, table: tuple, key: str, v: str) -> None:
        self.change(lambda d: d.set_global(list(table), key, v), f"{'.'.join(table)}.{key}")

    # ---- panels ----

    def refresh_element_panel(self) -> None:
        el = self.selected_element()
        for w in self.element_widgets:
            w.setEnabled(el is not None)
        self.finger_warning.hide()
        if el is None:
            self.el_id.setText(T("none_selected"))
            self.el_px.setText("")
            return
        o = self.doc.element(el.id)
        r = self.rect_of(el)
        self.el_id.setText(f"<b>{el.id}</b>")
        self.el_px.setText(f"{r[0]:.0f}, {r[1]:.0f}   {r[2]:.0f} × {r[3]:.0f} px   (1 px = {self.shown.units_per_px:.5f})")
        step = self.shown.units_per_px
        for s, v in ((self.off_x, o.get("offset", [0, 0])[0]), (self.off_y, o.get("offset", [0, 0])[1]),
                     (self.size_w, o.get("size", [0, 0])[0]), (self.size_h, o.get("size", [0, 0])[1])):
            s.blockSignals(True)
            s.setSingleStep(step)
            s.setValue(v)
            s.blockSignals(False)
        self.scale.blockSignals(True)
        self.scale.setValue(o.get("scale", 0.25))
        self.scale.blockSignals(False)
        self.el_colour.show_value(o.get("colour"))
        self.hidden_box.blockSignals(True)
        self.hidden_box.setChecked(bool(o.get("hidden")))
        self.hidden_box.blockSignals(False)
        if self.shown.touch and model.too_small_for_a_finger(self.shown, el, r):
            self.finger_warning.show()

    def refresh_sheet_panel(self) -> None:
        v = self.doc.values()
        for (table, key), s in self.global_spins.items():
            s.blockSignals(True)
            s.setValue(float(v.get(table, {}).get(key, 0.0)))
            s.blockSignals(False)
        for (table, key), c in self.global_colours.items():
            node = v
            for part in table:
                node = node.get(part, {})
            c.show_value(node.get(key))
        for surface, box in self.global_materials.items():
            box.blockSignals(True)
            box.setCurrentText(v.get("material", {}).get(surface, ""))
            box.blockSignals(False)


def dark(app: QApplication) -> None:
    app.setStyle(QStyleFactory.create("Fusion"))
    p = QPalette()
    base, window, text = QColor(32, 34, 38), QColor(44, 47, 52), QColor(225, 225, 225)
    p.setColor(QPalette.ColorRole.Window, window)
    p.setColor(QPalette.ColorRole.WindowText, text)
    p.setColor(QPalette.ColorRole.Base, base)
    p.setColor(QPalette.ColorRole.AlternateBase, window)
    p.setColor(QPalette.ColorRole.ToolTipBase, window)
    p.setColor(QPalette.ColorRole.ToolTipText, text)
    p.setColor(QPalette.ColorRole.Text, text)
    p.setColor(QPalette.ColorRole.Button, window)
    p.setColor(QPalette.ColorRole.ButtonText, text)
    p.setColor(QPalette.ColorRole.Highlight, QColor(200, 150, 40))
    p.setColor(QPalette.ColorRole.HighlightedText, QColor(20, 20, 20))
    p.setColor(QPalette.ColorRole.PlaceholderText, QColor(130, 130, 130))
    for role in (QPalette.ColorRole.Text, QPalette.ColorRole.ButtonText, QPalette.ColorRole.WindowText):
        p.setColor(QPalette.ColorGroup.Disabled, role, QColor(110, 110, 110))
    app.setPalette(p)


def install_excepthook() -> None:
    """A mistake in the editor is a message, not a window that vanishes.

    Started by `pythonw` (no console, so the owner does not see a black
    window behind it) an exception would otherwise go nowhere at all.
    Written to `.cache/editor.log` too, which is what to send back."""
    import traceback

    def hook(kind, value, tb):
        text = "".join(traceback.format_exception(kind, value, tb))
        try:
            log = model.cache_dir() / "editor.log"
            log.parent.mkdir(parents=True, exist_ok=True)
            with open(log, "a", encoding="utf-8") as f:
                f.write(text + "\n")
        except OSError:
            pass
        sys.__stderr__ and sys.__stderr__.write(text)
        if QApplication.instance() is not None and os.environ.get("QT_QPA_PLATFORM") != "offscreen":
            QMessageBox.critical(None, "Primitive", text[-2000:])

    sys.excepthook = hook


def main(argv=None) -> int:
    global LANG
    ap = argparse.ArgumentParser(description="Primitive interface editor")
    ap.add_argument("--sheet", type=Path, default=None, help="style.toml to edit (default: the repository's)")
    ap.add_argument("--renderer", type=Path, default=None, help="primitive_ui_editor.exe")
    ap.add_argument("--cache", type=Path, default=None)
    ap.add_argument("--screen", default=None)
    ap.add_argument("--preset", type=int, default=None)
    ap.add_argument("--lang", default=None)
    ap.add_argument("--select", default=None)
    ap.add_argument("--shot", type=Path, default=None, help="write a picture of the window and quit")
    ap.add_argument("--wait", type=float, default=2.0, help="seconds before --shot")
    args = ap.parse_args(argv)

    app = QApplication(sys.argv[:1])
    install_excepthook()
    LANG = pick_language()
    dark(app)
    sheet = args.sheet or model.default_sheet()
    exe = args.renderer or model.find_renderer()
    w = Editor(sheet, exe, args.cache or model.cache_dir())
    if args.preset is not None:
        w.preset_box.setCurrentIndex(args.preset)
    if args.lang:
        w.lang_box.setCurrentText(args.lang)
    if args.screen:
        w.show_screen(args.screen, select=args.select)
    elif args.select:
        w.select(args.select)
    w.show()
    if args.shot:
        def shoot():
            args.shot.parent.mkdir(parents=True, exist_ok=True)
            w.grab().save(str(args.shot))
            print(f"[ui-editor] wrote {args.shot}")
            w.renderer.stop()
            app.quit()
        QTimer.singleShot(int(args.wait * 1000), shoot)
    return app.exec()


if __name__ == "__main__":
    sys.exit(main())
