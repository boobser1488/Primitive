"""A drag becomes the numbers that move the element as far as the hand did,
and undo gives the file back to the byte.

    python -m unittest discover -s tools/ui_editor
"""

import shutil
import tempfile
import unittest
from pathlib import Path

import model
from model import Document, Element, Screen, drag_corner, drag_offset, live_rect

SHEET = model.REPO / "assets" / "ui" / "style.toml"


def a_screen(grow=1.0, height=1080):
    # What `--dump` writes: units_per_px = 2 / height / grow.
    return Screen(
        "main", "main menu", "en", 1920, height, False, grow,
        2.0 / height / grow, height / 2.0 * grow, 0.0,
        [Element("main.play", [100.0, 400.0, 486.0, 56.7], [100.0, 400.0, 486.0, 56.7], False, False)],
    )


class Drags(unittest.TestCase):
    def test_a_drag_of_n_pixels_moves_the_element_n_pixels(self):
        for grow in (1.0, 1.37, 2.0):
            screen = a_screen(grow)
            el = screen.elements[0]
            for dx, dy in [(10, 0), (0, 7), (-33, 21), (1, -1)]:
                offset = drag_offset(screen, [0.0, 0.0], dx, dy)
                moved = live_rect(screen, el, {"offset": offset})
                # Four decimals of a unit is a fraction of a pixel.
                self.assertAlmostEqual(moved[0] - el.base[0], dx, delta=0.06 * grow)
                self.assertAlmostEqual(moved[1] - el.base[1], dy, delta=0.06 * grow)

    def test_a_drag_starts_from_the_offset_already_there(self):
        screen = a_screen()
        offset = drag_offset(screen, [0.1, -0.05], 0, 0)
        self.assertEqual(offset, [0.1, -0.05])

    def test_a_corner_dragged_out_stays_under_the_hand(self):
        screen = a_screen(1.5)
        el = screen.elements[0]
        # The bottom right corner, 20 right and 10 down.
        size = drag_corner(screen, el, [0.0, 0.0], (1, 1), 20, 10)
        r = live_rect(screen, el, {"size": size})
        self.assertAlmostEqual(r[0] + r[2], el.base[0] + el.base[2] + 20, delta=0.2)
        self.assertAlmostEqual(r[1] + r[3], el.base[1] + el.base[3] + 10, delta=0.2)

    def test_a_corner_cannot_squeeze_an_element_to_nothing(self):
        screen = a_screen()
        el = screen.elements[0]
        size = drag_corner(screen, el, [0.0, 0.0], (1, 1), -5000, -5000)
        r = live_rect(screen, el, {"size": size})
        self.assertGreater(r[2], 0)
        self.assertGreater(r[3], 0)


class History(unittest.TestCase):
    def setUp(self):
        self.dir = Path(tempfile.mkdtemp())
        self.path = self.dir / "style.toml"
        shutil.copyfile(SHEET, self.path)
        self.original = self.path.read_bytes()

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_undo_restores_the_file_byte_for_byte(self):
        doc = Document(self.path)
        doc.set_element("main.play", "offset", [0.0123, -0.02])
        doc.set_element("main.play", "colour", "#ffffff")
        doc.set_global(["type"], "title", 1.3)
        doc.set_global(["colour", "on_light"], "text", "#000000")
        doc.save()
        self.assertNotEqual(self.path.read_bytes(), self.original)
        while doc.undo():
            pass
        doc.save()
        self.assertEqual(self.path.read_bytes(), self.original)
        # And forward again to the edited file.
        while doc.redo():
            pass
        self.assertEqual(doc.values()["type"]["title"], 1.3)

    def test_a_reset_element_leaves_nothing_of_it(self):
        doc = Document(self.path)
        doc.set_element_fields("main.quit", {"offset": [0.1, 0.1], "size": [0.05, 0.0], "hidden": True})
        self.assertEqual(doc.element("main.quit"), {"offset": [0.1, 0.1], "size": [0.05, 0.0], "hidden": True})
        doc.reset_element("main.quit")
        self.assertEqual(doc.text, self.original.decode("utf-8"))

    def test_the_value_that_means_nothing_takes_the_key_out(self):
        doc = Document(self.path)
        doc.set_element("main.quit", "offset", [0.1, 0.0])
        doc.set_element("main.quit", "offset", [0.0, 0.0])
        self.assertEqual(doc.text, self.original.decode("utf-8"))

    def test_a_change_the_game_would_refuse_is_refused(self):
        doc = Document(self.path)
        with self.assertRaises(Exception):
            doc.edit(lambda s: setattr(s, "text", s.text + "\n[type\n"))
        self.assertEqual(doc.text, self.original.decode("utf-8"))


if __name__ == "__main__":
    unittest.main()
