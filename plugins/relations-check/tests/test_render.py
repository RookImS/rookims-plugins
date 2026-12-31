"""render.py의 테스트."""

from __future__ import annotations

import unittest
from pathlib import Path

from support import config_data, relation  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from relations import parse_config
from render import replace_table


class RenderTest(unittest.TestCase):
    def test_the_table_goes_between_the_markers(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md", part="'Rules'"),
                                                     relation("c.py", "d.py", must=True, both=True)))
        new_text = replace_table("intro\n<!-- relations -->\nold\n<!-- /relations -->\nend\n", config) or ""
        self.assertIn("| `a.md` | `b.md` 'Rules' |  | because |\n| `c.py` | `d.py` | `must`, `both` | because |\n", new_text)
        self.assertNotIn("old", new_text)
        self.assertTrue(new_text.startswith("intro\n") and new_text.endswith("end\n"))

    def test_empty_markers_are_filled_and_render_is_stable(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md")))
        once = replace_table("<!-- relations -->\n<!-- /relations -->\n", config) or ""
        self.assertIn("| `a.md` | `b.md` |  | because |\n<!-- /relations -->", once)
        self.assertEqual(replace_table(once, config), once)

    def test_a_text_that_would_end_the_cell_stays_in_it(self) -> None:
        config = parse_config(Path("."), config_data(relation("a|b.md", "c.md", part="'x | y'", why="`a | b` is\none value")))
        self.assertIn("| `a\\|b.md` | `c.md` 'x \\| y' |  | `a \\| b` is one value |\n",
                      replace_table("<!-- relations -->\n<!-- /relations -->\n", config) or "")

    def test_a_text_without_markers_has_no_place_for_the_table(self) -> None:
        self.assertIsNone(replace_table("intro\n", parse_config(Path("."), config_data(relation("a.md", "b.md")))))


if __name__ == "__main__":
    unittest.main()
