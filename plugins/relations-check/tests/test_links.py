"""links.py의 테스트."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from support import config_data, relation, write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from links import (Unmatched, pair_names, pending_links, scan_links, scan_mentions, scan_mentions_of,
                   scan_sides, unmatched_sides)
from relations import parse_config


class PairTest(unittest.TestCase):
    def test_every_member_names_the_other_two(self) -> None:
        self.assertEqual(pair_names("AGENTS.md", ("ko",)), ["AGENTS.ko.md", "AGENTS.guide.ko.md"])
        self.assertEqual(pair_names("AGENTS.ko.md", ("ko",)), ["AGENTS.md", "AGENTS.guide.ko.md"])
        self.assertEqual(pair_names("d/X.guide.ko.md", ("ko",)), ["d/X.md", "d/X.ko.md"])

    def test_non_markdown_and_other_suffixes(self) -> None:
        self.assertEqual(pair_names("a.py", ("ko",)), [])
        self.assertEqual(pair_names("AGENTS.ko.copy.md", ("ko",)),
                         ["AGENTS.ko.copy.ko.md", "AGENTS.ko.copy.guide.ko.md"])


class LinkTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for name in ("AGENTS.md", "AGENTS.ko.md", "AGENTS.guide.ko.md", "CLAUDE.md",
                     "skills/a/SKILL.md", "skills/a/agent-reference/x.md", "skills/b/SKILL.md"):
            write(self.root, name)
        write(self.root, "docs/notes.md", "see `AGENTS.md` and skills/AGENTS.md\n")
        self.config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "AGENTS.md", why="import"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path")))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_relation_both_ways_and_pairs(self) -> None:
        links = scan_links(self.config, "AGENTS.md")
        self.assertEqual([(l.via, l.files) for l in links],
                         [("relation", ("CLAUDE.md",)), ("pair", ("AGENTS.ko.md",)),
                          ("pair", ("AGENTS.guide.ko.md",))])

    def test_placeholder_keeps_the_same_skill(self) -> None:
        links = scan_links(self.config, "skills/a/SKILL.md")
        self.assertEqual(links[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(self.config, "skills/b/SKILL.md"), [])

    def test_mentions_need_a_path_boundary(self) -> None:
        self.assertEqual(scan_mentions(self.config, "AGENTS.md", skip=set()), ["docs/notes.md"])
        self.assertEqual(scan_mentions(self.config, "SKILL.md", skip=set()), [])

    def test_mentions_of_several_paths_in_one_pass(self) -> None:
        found = scan_mentions_of(self.config, {"AGENTS.md": set(), "SKILL.md": set(), "CLAUDE.md": {"docs/notes.md"}})
        self.assertEqual(found, {"AGENTS.md": ["docs/notes.md"], "SKILL.md": [], "CLAUDE.md": []})

    def test_mention_followed_by_a_korean_particle(self) -> None:
        write(self.root, "docs/ko.md", "설치 방법은 AGENTS.md가 정한다. AGENTS.mdx는 다른 파일이다.\n")
        self.assertIn("docs/ko.md", scan_mentions(self.config, "AGENTS.md", skip=set()))
        write(self.root, "docs/ko.md", "AGENTS.mdx는 다른 파일이다.\n")
        self.assertNotIn("docs/ko.md", scan_mentions(self.config, "AGENTS.md", skip=set()))

    def test_ignored_files_drop_out_of_every_list(self) -> None:
        write(self.root, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc")
        config = parse_config(self.root, config_data(
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path"),
            ignore=["**/__pycache__/**"]))
        self.assertEqual(scan_links(config, "skills/a/SKILL.md")[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(config, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc"), [])

    def test_unmatched_sides_are_the_ones_pointing_at_no_file(self) -> None:
        config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "AGENTS.md"),
            relation("CLAUDE.md", "gone.md"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/missing/")))
        found = unmatched_sides(config, scan_sides(config))
        self.assertEqual(found, [Unmatched(1, "to", "gone.md"),
                                 Unmatched(2, "to", "skills/{skill}/missing/")])

    def test_pending_keeps_only_untouched_partners(self) -> None:
        changed = {"AGENTS.ko.md", "AGENTS.md"}
        links = {name: scan_links(self.config, name) for name in changed}
        pending = pending_links(changed, links)
        self.assertEqual([p.changed for p in pending], ["AGENTS.ko.md", "AGENTS.md"])
        self.assertEqual([l.files for l in pending[0].links], [("AGENTS.guide.ko.md",)])
