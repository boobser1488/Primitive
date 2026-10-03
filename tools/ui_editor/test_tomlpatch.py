"""The patcher changes one value and not one byte more.

    python -m unittest discover -s tools/ui_editor
"""

import tomllib
import unittest
from pathlib import Path

from tomlpatch import Sheet, format_number, split_dotted

SHEET = (Path(__file__).resolve().parent.parent.parent / "assets" / "ui" / "style.toml").read_bytes().decode("utf-8")

SMALL = (
    "# a comment that is the reason for everything\r\n"
    "[type]\r\n"
    "display = 3.0      # the game's name\r\n"
    "body = 0.90        # anything read as language\r\n"
    "\r\n"
    "[colour]\r\n"
    'text = "#f9f8f5"            # body text\r\n'
    "\r\n"
    "# [element.\"main.open_worlds\"]\r\n"
    "# offset = [0.0, -0.02]\r\n"
)


class ThePatcher(unittest.TestCase):
    def test_a_sheet_nobody_touched_is_the_same_bytes(self):
        for text in (SHEET, SMALL, SMALL.replace("\r\n", "\n")):
            self.assertEqual(Sheet(text).text, text)

    def test_one_number_changed_keeps_its_comment_its_column_and_the_crlf(self):
        s = Sheet(SMALL)
        s.set(("type",), "body", 1.25)
        want = SMALL.replace("body = 0.90        # anything", "body = 1.25        # anything")
        self.assertEqual(s.text, want)
        s.set(("type",), "body", 1.125)
        self.assertIn("body = 1.125       # anything read as language\r\n", s.text)
        self.assertNotIn("\n", s.text.replace("\r\n", ""))

    def test_a_string_is_replaced_whole_and_the_comment_stays(self):
        s = Sheet(SMALL)
        s.set(("colour",), "text", "#ffffff")
        self.assertIn('text = "#ffffff"            # body text\r\n', s.text)
        self.assertEqual(tomllib.loads(s.text)["colour"]["text"], "#ffffff")

    def test_a_commented_out_example_is_never_mistaken_for_a_table(self):
        s = Sheet(SMALL)
        s.set(("element", "main.open_worlds"), "offset", [0.1, -0.2])
        self.assertTrue(s.text.startswith(SMALL), "the file before the new table changed")
        self.assertTrue(s.text.endswith('[element."main.open_worlds"]\r\noffset = [0.1, -0.2]\r\n'))
        self.assertEqual(tomllib.loads(s.text)["element"]["main.open_worlds"]["offset"], [0.1, -0.2])

    def test_a_new_key_goes_under_its_table_and_removing_everything_gives_the_file_back(self):
        s = Sheet(SMALL)
        s.set(("element", "main.play"), "offset", [0.01, 0.0])
        s.set(("element", "main.quit"), "hidden", True)
        s.set(("element", "main.play"), "scale", 1.5)
        v = tomllib.loads(s.text)["element"]
        self.assertEqual(v["main.play"], {"offset": [0.01, 0.0], "scale": 1.5})
        self.assertEqual(v["main.quit"], {"hidden": True})
        s.remove(("element", "main.play"), "offset")
        s.remove(("element", "main.play"), "scale")
        s.remove(("element", "main.quit"), "hidden")
        self.assertEqual(s.text, SMALL)

    def test_the_real_sheet_round_trips_through_an_edit_and_its_undoing(self):
        s = Sheet(SHEET)
        s.set(("type",), "title", 1.2)
        s.set(("element", "inventory.recipes"), "size", [0.1, 0.0])
        s.set(("colour", "on_light"), "accent", "#123456")
        v = tomllib.loads(s.text)
        self.assertEqual(v["type"]["title"], 1.2)
        self.assertEqual(v["colour"]["on_light"]["accent"], "#123456")
        self.assertEqual(v["colour"]["accent"], "#ffe590", "the dark accent was changed for the light one")
        s.set(("type",), "title", 1.05)
        s.set(("colour", "on_light"), "accent", "#6f290d")
        s.remove(("element", "inventory.recipes"), "size")
        self.assertEqual(s.text, SHEET)

    def test_numbers_are_written_as_a_person_writes_them(self):
        self.assertEqual(format_number(0.03), "0.03")
        self.assertEqual(format_number(1), "1.0")
        self.assertEqual(format_number(-0.0), "0.0")
        self.assertEqual(format_number(0.0299999993), "0.03")
        self.assertEqual(format_number(0.00001), "0.0")

    def test_a_quoted_id_with_dots_is_one_part(self):
        self.assertEqual(split_dotted('element."main.open_worlds"'), ("element", "main.open_worlds"))
        self.assertEqual(split_dotted("colour.on_light"), ("colour", "on_light"))


if __name__ == "__main__":
    unittest.main()
