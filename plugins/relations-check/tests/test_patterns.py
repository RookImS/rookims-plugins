"""patterns.py의 테스트."""

from __future__ import annotations

import unittest

import support  # pyright: ignore[reportUnusedImport]  scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from patterns import expand, match, pattern_problems


class PatternTest(unittest.TestCase):
    def test_placeholder_binds_and_fills_the_other_side(self) -> None:
        bindings = match("skills/{skill}/SKILL.md", "skills/a/SKILL.md")
        assert bindings is not None
        self.assertEqual(bindings, {"skill": "a"})
        self.assertEqual(expand("skills/{skill}/agent-reference/", bindings), "skills/a/agent-reference/**")

    def test_unbound_placeholder_becomes_one_segment_glob(self) -> None:
        self.assertEqual(expand("skills/{skill}/scripts/validate.py", {}), "skills/*/scripts/validate.py")

    def test_single_star_stays_in_one_segment_and_double_star_crosses(self) -> None:
        self.assertIsNotNone(match("t/*.tmpl", "t/a.tmpl"))
        self.assertIsNone(match("t/*.tmpl", "t/x/a.tmpl"))
        self.assertIsNotNone(match("t/**", "t/x/a.tmpl"))
        self.assertIsNotNone(match("docs/**/a.md", "docs/a.md"))

    def test_directory_pattern_covers_files_below(self) -> None:
        self.assertIsNotNone(match("skills/agents-md/", "skills/agents-md/scripts/validate.py"))

    def test_problems(self) -> None:
        self.assertEqual(pattern_problems("docs/a.md"), [])
        self.assertTrue(pattern_problems("/abs/a.md"))
        self.assertTrue(pattern_problems("../a.md"))
        self.assertTrue(pattern_problems("a/{Bad}/b"))
        self.assertTrue(pattern_problems("a/{x/b"))
