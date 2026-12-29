"""명령줄 도구 bin/relations-check의 테스트."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from support import PLUGIN, config_data, relation, write


class CliTest(unittest.TestCase):
    """명령줄 도구를 실제 프로세스로 실행해, 문구 파일(messages/cli.json)의 문구를 쓰는 코드를 거치게 한다."""

    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)
        for name in ("AGENTS.md", "CLAUDE.md"):
            write(self.root, name)
        write(self.root, "docs/notes.md", "see AGENTS.md\n")
        write(self.root, "docs/REFERENCES.md", "<!-- relations:doc-doc -->\n<!-- /relations:doc-doc -->\n")
        write(self.root, "docs/relations.json", json.dumps(config_data(
            relation("CLAUDE.md", "AGENTS.md", why="import"), relation("CLAUDE.md", "gone/*.md"))))

    def tearDown(self) -> None:
        self.tmp.cleanup()

    def cli(self, *args: str) -> subprocess.CompletedProcess[str]:
        return subprocess.run([sys.executable, str(PLUGIN / "bin" / "relations-check"), *args], cwd=self.root,
                              capture_output=True, text=True)

    def test_commands_print_their_lines(self) -> None:
        self.assertIn("check that every relation", self.cli("--help").stdout)
        path = self.root.resolve() / "AGENTS.md"
        self.assertIn(f"{path}\n  relation: `CLAUDE.md` — import\n      CLAUDE.md\n  names it: docs/notes.md\n",
                      self.cli("links", "AGENTS.md").stdout)
        self.assertEqual(self.cli("pending", "AGENTS.md").stdout, f"{path}\n  relation: `CLAUDE.md` — import\n")
        audit = self.cli("audit")
        self.assertEqual(audit.returncode, 1)
        self.assertIn("relations[1].to `gone/*.md` matches no file", audit.stdout)
        self.assertIn("2 relations, 1 problems", audit.stdout)
        self.assertIn("REFERENCES.md: updated", self.cli("render", "--write").stdout)
        self.assertIn("REFERENCES.md: already up to date", self.cli("render", "--write").stdout)

    def test_errors_go_to_stderr(self) -> None:
        write(self.root, "docs/relations.json", "{}")
        invalid = self.cli("audit")
        self.assertEqual(invalid.returncode, 2)
        self.assertIn("invalid relations file:", invalid.stderr)
        outside = tempfile.TemporaryDirectory()
        self.addCleanup(outside.cleanup)
        self.assertIn("no docs/relations.json in this directory or any parent",
                      self.cli("audit", outside.name).stderr)

    def test_every_relations_file_above_a_file_is_used(self) -> None:
        inner = self.root / "plugins" / "x"
        for name in ("a.md", "b.md"):
            write(inner, name)
        write(inner, "docs/relations.json", json.dumps(config_data(relation("a.md", "b.md", why="inner"))))
        write(self.root, "docs/relations.json", json.dumps(config_data(relation("AGENTS.md", "plugins/x/a.md", why="outer"))))
        path = inner.resolve() / "a.md"
        links = self.cli("links", "plugins/x/a.md").stdout
        self.assertIn(f"{path} (paths relative to {inner.resolve()})\n  relation: `b.md` — inner\n", links)
        self.assertIn(f"{path} (paths relative to {self.root.resolve()})\n  relation: `AGENTS.md` — outer\n", links)
        pending = self.cli("pending", "plugins/x/a.md", "AGENTS.md")
        self.assertEqual((pending.returncode, pending.stdout),
                         (1, f"{path} (paths relative to {inner.resolve()})\n  relation: `b.md` — inner\n"))
        self.assertIn(f"{inner.resolve() / 'docs/relations.json'}: 1 relations", self.cli("audit", "plugins/x").stdout)
        write(inner, "docs/relations.json", "{}")
        self.assertIn(f"{inner.resolve() / 'docs/relations.json'}\n", self.cli("links", "plugins/x/a.md").stderr)
        self.assertEqual(self.cli("audit").returncode, 0)  # 안쪽 관계 파일이 깨져도 바깥쪽 점검은 된다
