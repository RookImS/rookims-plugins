"""links.py의 테스트."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from support import config_data, relation, write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from links import (Unmatched, is_related, pair_names, scan_links, scan_matching_files, scan_mentions_of,
                   scan_pending, scan_related, scan_sides, scan_tied, unmatched_sides)
from patterns import match
from relations import Config, parse_config


class PairTest(unittest.TestCase):
    def test_either_language_names_the_other_and_the_guide(self) -> None:
        self.assertEqual(pair_names("AGENTS.md", ("ko",)), ["AGENTS.ko.md", "AGENTS.guide.ko.md"])
        self.assertEqual(pair_names("d/X.ko.md", ("ko",)), ["d/X.md", "d/X.guide.ko.md"])

    def test_a_guide_names_nothing(self) -> None:
        self.assertEqual(pair_names("d/X.guide.ko.md", ("ko",)), [])

    def test_non_markdown_and_other_suffixes(self) -> None:
        self.assertEqual(pair_names("a.py", ("ko",)), [])
        self.assertEqual(pair_names("AGENTS.ko.copy.md", ("ko",)),
                         ["AGENTS.ko.copy.ko.md", "AGENTS.ko.copy.guide.ko.md"])


class MatchingFilesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()

    def config(self, *ignore: str) -> Config:
        return parse_config(self.root, config_data(ignore=list(ignore)))

    def test_a_pattern_finds_every_file_it_matches(self) -> None:
        names = ("a.md", ".b.md", "docs/a.md", "docs/deep/er/a.md", "docs/deep/b.txt", "src/x/run.py", "src/x/y/run.py")
        for name in names:
            write(self.root, name)
        for pattern in ("*.md", "**", "docs/**", "**/a.md", "docs/**/a.md", "src/*/run.py", "src/**/*.py", "docs/d**", "a.md", "none/**"):
            with self.subTest(pattern):
                self.assertEqual(scan_matching_files(self.config(), pattern),
                                 tuple(sorted(name for name in names if match(pattern, name) is not None)))

    def test_a_directory_that_is_ignored_whole_is_not_entered(self) -> None:
        for name in ("src/a.py", "src/target/debug/a.py", "build/a.py", "docs/a.pyc", "docs/a.py"):
            write(self.root, name)
        entered: list[str] = []
        real = os.scandir

        def recording(directory: Path) -> object:
            entered.append(Path(directory).relative_to(self.root).as_posix())
            return real(directory)

        with mock.patch("links.os.scandir", recording):
            found = scan_matching_files(self.config("**/target/**", "build/", "**/*.pyc"), "**")
        self.assertEqual(found, ("docs/a.py", "src/a.py"))
        self.assertEqual(set(entered), {".", "docs", "src"})

    def test_a_linked_directory_is_entered_by_every_part_but_the_double_star(self) -> None:
        write(self.root, "skills/own/docs/a.md")
        write(self.root, "store/docs/b.md")
        (self.root / "skills" / "linked").symlink_to(self.root / "store", target_is_directory=True)
        (self.root / "skills" / "own" / "back").symlink_to(self.root, target_is_directory=True)
        for pattern, found in {"skills/*/docs/*.md": ("skills/linked/docs/b.md", "skills/own/docs/a.md"),
                               "skills/*/docs/**": ("skills/linked/docs/b.md", "skills/own/docs/a.md"),
                               "**/linked/**": ("skills/linked/docs/b.md",),
                               "skills/**": ("skills/own/docs/a.md",)}.items():
            with self.subTest(pattern):
                self.assertEqual(scan_matching_files(self.config(), pattern), found)

    def test_a_link_that_leads_nowhere_is_passed_over(self) -> None:
        write(self.root, "docs/a.md")
        (self.root / "docs" / "self").symlink_to(self.root / "docs" / "self")
        (self.root / "docs" / "gone").symlink_to(self.root / "gone")
        self.assertEqual(scan_matching_files(self.config(), "docs/**"), ("docs/a.md",))


class LinkTest(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for name in ("AGENTS.md", "AGENTS.ko.md", "AGENTS.guide.ko.md", "CLAUDE.md",
                     "skills/a/SKILL.md", "skills/a/agent-reference/x.md", "skills/b/SKILL.md"):
            write(self.root, name)
        write(self.root, "docs/notes.md", "see `AGENTS.md` and skills/AGENTS.md\n")
        self.config = parse_config(self.root, config_data(
            relation("AGENTS.md", "CLAUDE.md", why="import"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path")))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def test_a_relation_holds_one_way(self) -> None:
        links = scan_links(self.config, "AGENTS.md")
        self.assertEqual([(l.via, l.files) for l in links],
                         [("relation", ("CLAUDE.md",)), ("pair", ("AGENTS.ko.md",)),
                          ("pair", ("AGENTS.guide.ko.md",))])
        self.assertEqual(scan_links(self.config, "CLAUDE.md"), [])

    def test_both_holds_the_other_way_too_without_the_part(self) -> None:
        config = parse_config(self.root, config_data(relation("AGENTS.md", "CLAUDE.md", part="`first line`", both=True)))
        self.assertEqual(scan_links(config, "AGENTS.md")[0].target, "`CLAUDE.md` `first line`")
        self.assertEqual([l.target for l in scan_links(config, "CLAUDE.md")], ["`AGENTS.md`"])

    def test_must_comes_first(self) -> None:
        config = parse_config(self.root, config_data(relation("AGENTS.md", "docs/notes.md"),
                                                     relation("AGENTS.md", "CLAUDE.md", must=True)))
        self.assertEqual([(l.via, l.files) for l in scan_links(config, "AGENTS.md")[:2]],
                         [("must", ("CLAUDE.md",)), ("relation", ("docs/notes.md",))])

    def test_placeholder_keeps_the_same_skill(self) -> None:
        links = scan_links(self.config, "skills/a/SKILL.md")
        self.assertEqual(links[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(self.config, "skills/b/SKILL.md"), [])

    def test_mentions_need_a_path_boundary(self) -> None:
        self.assertEqual(scan_mentions_of(self.config, ["AGENTS.md", "SKILL.md"]),
                         {"AGENTS.md": ["docs/notes.md"], "SKILL.md": []})

    def test_a_tied_file_is_not_listed_again_as_a_mention(self) -> None:
        config = parse_config(self.root, config_data(relation("AGENTS.md", "docs/notes.md")))
        tied = scan_tied([config], [self.root / "AGENTS.md"])
        self.assertEqual((tied[0].links[0].files, tied[0].mentions), (("docs/notes.md",), ()))

    def test_mention_followed_by_a_korean_particle(self) -> None:
        def mentions() -> list[str]:
            return scan_mentions_of(self.config, ["AGENTS.md"])["AGENTS.md"]
        write(self.root, "docs/ko.md", "설치 방법은 AGENTS.md가 정한다. AGENTS.mdx는 다른 파일이다.\n")
        self.assertIn("docs/ko.md", mentions())
        write(self.root, "docs/ko.md", "AGENTS.mdx는 다른 파일이다.\n")
        self.assertNotIn("docs/ko.md", mentions())

    def test_ignored_files_drop_out_of_every_list(self) -> None:
        write(self.root, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc")
        config = parse_config(self.root, config_data(
            relation("skills/{skill}/SKILL.md", "skills/{skill}/agent-reference/", why="by path"),
            ignore=["**/__pycache__/**"]))
        self.assertEqual(scan_links(config, "skills/a/SKILL.md")[0].files, ("skills/a/agent-reference/x.md",))
        self.assertEqual(scan_links(config, "skills/a/agent-reference/__pycache__/x.cpython-314.pyc"), [])

    def test_a_path_alone_tells_whether_a_file_is_watched(self) -> None:
        config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "skills/{skill}/agent-reference/"), scan=["docs/"], ignore=["docs/old/**"]))
        write(self.root, "docs/old/a.md")
        files = [p.relative_to(self.root).as_posix() for p in self.root.rglob("*") if p.is_file()]
        self.assertEqual(sorted(f for f in files if is_related(config, f)),
                         list(scan_related(config, scan_sides(config))))

    def test_unmatched_sides_are_the_ones_pointing_at_no_file(self) -> None:
        config = parse_config(self.root, config_data(
            relation("CLAUDE.md", "AGENTS.md"),
            relation("CLAUDE.md", "gone.md"),
            relation("skills/{skill}/SKILL.md", "skills/{skill}/missing/")))
        found = unmatched_sides(config, scan_sides(config))
        self.assertEqual(found, [Unmatched('relations["CLAUDE.md"][1]', "gone.md"),
                                 Unmatched('relations["skills/{skill}/SKILL.md"][0]', "skills/{skill}/missing/")])

    def test_a_changed_side_pointing_at_no_file_is_named_once(self) -> None:
        config = parse_config(self.root, config_data(relation("gone.md", "AGENTS.md"), relation("gone.md", "CLAUDE.md")))
        self.assertEqual(unmatched_sides(config, scan_sides(config)), [Unmatched('relations["gone.md"]', "gone.md")])

    def test_pending_keeps_only_untouched_partners(self) -> None:
        pending = scan_pending([self.config], {self.root / "AGENTS.ko.md", self.root / "AGENTS.md"})
        self.assertEqual([p.changed for p in pending], ["AGENTS.ko.md", "AGENTS.md"])
        self.assertEqual([l.files for l in pending[0].links], [("AGENTS.guide.ko.md",)])

    def test_pending_keeps_a_must_partner_that_changed_too(self) -> None:
        config = parse_config(self.root, config_data(relation("CLAUDE.md", "docs/notes.md", must=True)))
        pending = scan_pending([config], {self.root / "CLAUDE.md", self.root / "docs" / "notes.md"})
        self.assertEqual([(p.changed, [l.files for l in p.links]) for p in pending], [("CLAUDE.md", [("docs/notes.md",)])])


class NestedRootTest(unittest.TestCase):
    """저장소 전체의 관계 파일과 그 안의 디렉터리(plugins/x)의 관계 파일이 함께 있을 때."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.outer = Path(self.tmp.name)
        self.inner = self.outer / "plugins" / "x"
        for name in ("list.json", "plugins/x/plugin.json", "plugins/x/schema.py", "plugins/x/README.md",
                     "plugins/x/README.ko.md"):
            write(self.outer, name)
        write(self.outer, "docs/notes.md", "plugins/x/README.md와 plugins/x/schema.py를 적은 글\n")
        write(self.inner, "docs/usage.md", "README.md와 schema.py, plugins/x/README.md를 적은 글\n")
        self.configs: list[Config] = [
            parse_config(self.inner, config_data(relation("plugin.json", "schema.py", why="inner"))),
            parse_config(self.outer, config_data(relation("plugins/x/plugin.json", "list.json", why="outer"),
                                                 scan=["*.md", "docs/**", "plugins/**"]))]

    def test_every_root_above_a_file_gives_its_own_links(self) -> None:
        tied = scan_tied(self.configs, [self.inner / "plugin.json"])
        self.assertEqual([(t.root, t.name, [(l.files, l.why) for l in t.links]) for t in tied],
                         [(self.inner, "plugin.json", [(("schema.py",), "inner")]),
                          (self.outer, "plugins/x/plugin.json", [(("list.json",), "outer")])])

    def test_a_partner_or_a_mention_found_inside_is_not_repeated_outside(self) -> None:
        inner, outer = scan_tied(self.configs, [self.inner / "README.md"])
        self.assertEqual([l.files for l in inner.links], [("README.ko.md",)])
        self.assertEqual(outer.links, ())
        self.assertEqual((inner.mentions, outer.mentions), (("docs/usage.md",), ("docs/notes.md",)))

    def test_a_file_outside_the_inner_root_has_only_the_outer_one(self) -> None:
        self.assertEqual([t.root for t in scan_tied(self.configs, [self.outer / "list.json"])], [self.outer])

    def test_pending_is_judged_across_roots(self) -> None:
        changed = {self.inner / "plugin.json", self.inner / "README.md"}
        pending = scan_pending(self.configs, changed)
        self.assertEqual([(p.root, p.changed, [l.files for l in p.links]) for p in pending],
                         [(self.inner, "README.md", [("README.ko.md",)]),
                          (self.inner, "plugin.json", [("schema.py",)]),
                          (self.outer, "plugins/x/plugin.json", [("list.json",)])])
        self.assertEqual(scan_pending(self.configs, changed | {self.inner / "README.ko.md", self.inner / "schema.py",
                                                               self.outer / "list.json"}), [])
