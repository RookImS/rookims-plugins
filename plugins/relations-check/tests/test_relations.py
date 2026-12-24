"""relations.py(관계 파일을 읽고 검사하는 코드)의 테스트."""

from __future__ import annotations

import json
import unittest
from pathlib import Path

from support import PLUGIN, config_data, relation  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from relations import ConfigError, parse_config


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
