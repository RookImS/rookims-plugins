"""relations.py(관계 파일을 읽고 검사하는 코드)의 테스트."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from support import PLUGIN, config_data, relation, write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from relations import ConfigError, find_roots, find_roots_above, parse_config, read_valid_configs


class ConfigTest(unittest.TestCase):
    def test_collects_every_problem(self) -> None:
        bad = config_data({"from": "a.md", "to": "/b", "kind": "other", "why": ""}, {"from": "a.md"},
                          extra=1)
        with self.assertRaises(ConfigError) as caught:
            parse_config(Path("."), bad)
        message = str(caught.exception)
        for fragment in ("unknown key 'extra'", "kind must be", "why must", "missing 'to'", "relative"):
            self.assertIn(fragment, message)

    def test_valid(self) -> None:
        config = parse_config(Path("."), config_data(relation("a.md", "b.py", "doc-code")))
        self.assertEqual(len(config.relations), 1)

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
