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
        links = self.cli("links", "AGENTS.md")
        self.assertIn("  relation: `CLAUDE.md` — import\n      CLAUDE.md\n  names it: docs/notes.md", links.stdout)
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
