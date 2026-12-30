"""relations.py(관계 파일을 읽고 검사하는 코드)의 테스트."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from support import PLUGIN, config_data, relation, write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from relations import ConfigError, find_roots, find_roots_above, parse_config, read_config, read_valid_configs


class ConfigTest(unittest.TestCase):
    def test_collects_every_problem(self) -> None:
        bad = config_data(relation("a.md", "/b", why="", must="yes", part=1), ("../c.md", {"check": "b.md", "kind": "x"}),
                          ("d.md", {"why": "because"}), extra=1, version=1)
        with self.assertRaises(ConfigError) as caught:
            parse_config(Path("."), bad)
        message = str(caught.exception)
        for fragment in ("unknown key 'extra'", "version must be 2", 'relations["a.md"][0]: check: \'/b\' must be relative',
                         "why must say", "part must be a string", "must must be true or false",
                         'relations["../c.md"]: \'../c.md\' must not climb', 'relations["../c.md"][0]: unknown key \'kind\'',
                         'relations["d.md"][0]: missing \'check\''):
            self.assertIn(fragment, message)

    def test_valid(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.py"), relation("a.md", "c.py", must=True)))
        self.assertEqual([(r.changed, r.check, r.must, r.both) for r in config.relations],
                         [("a.md", "b.py", False, False), ("a.md", "c.py", True, False)])

    def test_relations_must_be_lists_by_changed_file(self) -> None:
        shapes: list[object] = [[], {"a.md": []}, {"a.md": {"check": "b.md"}}, {"a.md": ["b.md"]}, None]
        for relations in shapes:
            with self.assertRaises(ConfigError):
                parse_config(Path("."), config_data(relations=relations))

    def test_a_repeated_key_is_refused(self) -> None:
        # JSON을 그대로 읽으면 같은 파일의 목록이 둘일 때 앞의 것이 알림 없이 사라진다.
        with tempfile.TemporaryDirectory() as tmp:
            item = '[{"check": "b.md", "why": "because"}]'
            write(Path(tmp), "docs/relations.json", f'{{"version": 2, "relations": {{"a.md": {item}, "a.md": {item}}}}}')
            with self.assertRaisesRegex(ConfigError, "duplicate key 'a.md'"):
                read_config(Path(tmp))

    def test_template_passes(self) -> None:
        # 템플릿은 다른 코드가 읽지 않으므로, 형식이 바뀌면 이 테스트만 알아챈다.
        data = json.loads((PLUGIN / "templates" / "relations.template.json").read_text(encoding="utf-8"))
        self.assertTrue(parse_config(Path("."), data).relations)


class RootTest(unittest.TestCase):
    """저장소에 관계 파일이 최상위와 plugins/x에 하나씩 있을 때."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.outer = Path(self.tmp.name).resolve()
        self.inner = self.outer / "plugins" / "x"
        for root in (self.outer, self.inner):
            write(root, "docs/relations.json", json.dumps(config_data()))
        write(self.inner, "a.md")

    def test_every_root_above_a_path_is_found_nearest_first(self) -> None:
        self.assertEqual(find_roots_above(self.inner / "a.md"), [self.inner, self.outer])
        self.assertEqual(find_roots_above(self.outer / "plugins"), [self.outer])

    def test_roots_of_several_starts_come_inner_first_without_repeats(self) -> None:
        self.assertEqual(find_roots([self.outer, self.inner, self.inner / "a.md"]), [self.inner, self.outer])

    def test_a_broken_relations_file_does_not_hide_the_others(self) -> None:
        write(self.inner, "docs/relations.json", "{")
        self.assertEqual([config.root for config in read_valid_configs([self.inner, self.outer])], [self.outer])
