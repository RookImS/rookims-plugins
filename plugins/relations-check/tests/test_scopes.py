"""scopes.py의 테스트."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from support import config_data, write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from scopes import scan_scopes


class ScopeTest(unittest.TestCase):
    """최상위, plugins/x, plugins/x/parts/y에 관계 파일이 하나씩 있을 때."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.top = Path(self.tmp.name).resolve()
        self.x = self.top / "plugins" / "x"
        self.y = self.x / "parts" / "y"
        write(self.top, "docs/relations.json", json.dumps(config_data(scan=["plugins/**"])))
        write(self.x, "docs/relations.json", json.dumps(config_data(scan=["parts/**"])))
        write(self.y, "docs/relations.json", json.dumps(config_data(scan=["src/*.py"])))
        write(self.y, "src/a.py")

    def test_relations_files_in_the_watched_range_are_read_too(self) -> None:
        scopes = scan_scopes([self.top])
        self.assertEqual([scope.config.root for scope in scopes], [self.y, self.x, self.top])
        self.assertEqual(scopes[0].related, ("src/a.py",))

    def test_starting_inside_reaches_the_relations_files_that_watch_it(self) -> None:
        roots = [self.y, self.x, self.top]
        for start in (self.y / "src" / "a.py", self.x, self.top):
            self.assertEqual([scope.config.root for scope in scan_scopes([start, start])], roots)

    def test_a_relations_file_outside_the_watched_range_stands_alone(self) -> None:
        write(self.top, "docs/relations.json", json.dumps(config_data(scan=["*.md"])))
        self.assertEqual([scope.config.root for scope in scan_scopes([self.top])], [self.top])
        self.assertEqual([scope.config.root for scope in scan_scopes([self.x])], [self.y, self.x])

    def test_a_start_that_does_not_exist_is_skipped(self) -> None:
        self.assertEqual(scan_scopes([self.x / "gone.md"]), [])

    def test_a_broken_relations_file_is_left_out(self) -> None:
        write(self.x, "docs/relations.json", "{")
        self.assertEqual([scope.config.root for scope in scan_scopes([self.top])], [self.y, self.top])
