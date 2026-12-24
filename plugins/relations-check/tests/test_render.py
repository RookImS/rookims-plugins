"""render.py의 테스트."""

from __future__ import annotations

import unittest
from pathlib import Path

from support import config_data, relation  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from relations import parse_config
from render import replace_tables


class RenderTest(unittest.TestCase):
    def test_tables_go_between_markers_and_missing_kinds_are_reported(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md"),
                                                     relation("c.py", "d.py", "code-code")))
        text = "intro\n<!-- relations:doc-doc -->\nold\n<!-- /relations:doc-doc -->\nend\n"
        new_text, missing = replace_tables(text, config)
        self.assertIn("| `a.md` | `b.md` | because |", new_text)
        self.assertNotIn("old", new_text)
        self.assertTrue(new_text.startswith("intro\n") and new_text.endswith("end\n"))
        self.assertEqual(missing, ["code-code"])

    def test_empty_markers_are_filled_and_render_is_stable(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.md")))
        text = "<!-- relations:doc-doc -->\n<!-- /relations:doc-doc -->\n"
        once, missing = replace_tables(text, config)
        self.assertIn("| `a.md` | `b.md` | because |\n<!-- /relations:doc-doc -->", once)
        self.assertEqual(missing, [])
        self.assertEqual(replace_tables(once, config)[0], once)
