"""The window, played by a hand that is a test -- with no display
(`QT_QPA_PLATFORM=offscreen`) and no Rust: the screen is a description
written here, the way `--dump` writes one.

Skipped where PySide6 is not installed (the plain `python` without the
editor's `.venv`); the rules underneath are in `test_model.py` either way.
"""

import json
import os
import shutil
import tempfile
import unittest
from pathlib import Path

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

try:
    from PySide6.QtCore import QPoint, Qt
    from PySide6.QtTest import QTest
    from PySide6.QtWidgets import QApplication
except ImportError:  # pragma: no cover
    QApplication = None

import model

SHEET = model.REPO / "assets" / "ui" / "style.toml"


def a_dump(cache: Path):
    """main at 1920x1080 in Russian: two buttons and a title."""
    els = [
        ("main.title", [95.0, 205.0, 446.0, 76.0]),
        ("main.open_worlds", [75.6, 403.65, 486.0, 56.7]),
        ("main.quit", [75.6, 695.25, 486.0, 56.7]),
    ]
    d = {
        "screen": "main", "name": "main menu", "language": "ru", "width": 1920, "height": 1080, "touch": False,
        "aspect": 1.7778, "grow": 1, "units_per_px": 2 / 1080, "px_per_unit": 540, "finger_units": 0, "finger_px": 0,
        "elements": [
            {"id": i, "rect": r, "base": r, "hidden": False, "small_for_finger": False, "offset": None, "size": None,
             "scale": None, "colour": None}
            for i, r in els
        ],
    }
    (cache / "main_1920x1080_ru.json").write_text(json.dumps(d), encoding="utf-8")
    (cache / "index.json").write_text(json.dumps({"screens": [{"key": "main", "name": "main menu"}]}), encoding="utf-8")


@unittest.skipIf(QApplication is None, "PySide6 is not installed here")
class TheWindow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        import ui_editor

        self.dir = Path(tempfile.mkdtemp())
        self.sheet = self.dir / "style.toml"
        shutil.copyfile(SHEET, self.sheet)
        self.original = self.sheet.read_bytes()
        cache = self.dir / "cache"
        cache.mkdir()
        a_dump(cache)
        self.w = ui_editor.Editor(self.sheet, None, cache, quiet=True)
        self.w.resize(1600, 900)
        self.w.show()
        self.w.canvas.one_to_one()
        QTest.qWait(50)

    def tearDown(self):
        self.w.doc.saved = self.w.doc.text  # no question on close
        self.w.close()
        shutil.rmtree(self.dir, ignore_errors=True)

    def at(self, x, y) -> QPoint:
        """A point of the picture, in the canvas's window pixels."""
        return self.w.canvas.mapFromScene(x, y)

    def test_a_drag_of_forty_pixels_writes_the_offset_that_moves_the_button_forty_pixels(self):
        c = self.w.canvas.viewport()
        QTest.mousePress(c, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, self.at(300, 430))
        self.assertEqual(self.w.selected, "main.open_worlds")
        for step in range(1, 11):
            QTest.mouseMove(c, self.at(300 + 4 * step, 430 - 2 * step))
        QTest.mouseRelease(c, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, self.at(340, 410))
        offset = self.w.doc.element("main.open_worlds")["offset"]
        self.assertAlmostEqual(offset[0], 40 * 2 / 1080, places=3)
        self.assertAlmostEqual(offset[1], 20 * 2 / 1080, places=3)
        r = self.w.selected_rect()
        self.assertAlmostEqual(r[0], 75.6 + 40, delta=0.1)
        self.assertAlmostEqual(r[1], 403.65 - 20, delta=0.1)

    def test_undo_after_save_puts_the_file_back_byte_for_byte(self):
        c = self.w.canvas.viewport()
        QTest.mouseClick(c, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, self.at(300, 720))
        self.assertEqual(self.w.selected, "main.quit")
        QTest.keyClick(c, Qt.Key.Key_Right, Qt.KeyboardModifier.ShiftModifier)
        QTest.keyClick(c, Qt.Key.Key_Up)
        self.w.edit_global("type", "title", 1.4)
        self.w.save()
        self.assertNotEqual(self.sheet.read_bytes(), self.original)
        while self.w.stack.canUndo():
            self.w.stack.undo()
        self.w.save()
        self.assertEqual(self.sheet.read_bytes(), self.original)

    def test_arrows_held_down_are_one_step_of_undo(self):
        c = self.w.canvas.viewport()
        QTest.mouseClick(c, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier, self.at(300, 720))
        for _ in range(5):
            QTest.keyClick(c, Qt.Key.Key_Left)
        self.assertAlmostEqual(self.w.doc.element("main.quit")["offset"][0], -5 * 2 / 1080, places=3)
        self.w.stack.undo()
        self.assertEqual(self.w.doc.text, self.original.decode("utf-8"))

    def test_the_search_keeps_the_matching_element_and_its_screen(self):
        self.w.search.setText("quit")
        proxy = self.w.proxy
        self.assertEqual(proxy.rowCount(), 1)
        screen = proxy.index(0, 0)
        self.assertEqual(proxy.rowCount(screen), 1)
        self.assertEqual(proxy.index(0, 0, screen).data(), "main.quit")


if __name__ == "__main__":
    unittest.main()
