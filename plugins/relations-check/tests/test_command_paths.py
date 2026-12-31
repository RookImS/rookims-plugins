"""command_paths.py의 테스트."""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import support  # pyright: ignore[reportUnusedImport]  scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from command_paths import command_paths


class CommandPathsTest(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.base = Path(self.directory.name).resolve()
        for name in ("work/sub", "repo/docs", "with space/docs"):
            (self.base / name).mkdir(parents=True)

    def named(self, command: str) -> set[Path]:
        return command_paths(command, self.base / "work") - {self.base / "work"}

    def test_every_way_of_writing_a_path(self) -> None:
        repo = self.base / "repo"
        home = {"HOME": str(self.base), "USERPROFILE": str(self.base), "REPO": str(repo)}
        with mock.patch.dict(os.environ, home):
            for command in (f"cd {repo} && ls", f"R={repo}; sed -i s/a/b/ $R/docs/x.md", f"tool --out={repo}", f"echo x >{repo}/docs/new.md",
                            "git -C ~/repo status", "cat $HOME/repo/docs/x.md", "cat ${REPO}/docs/x.md", "cat ../repo/docs/x.md",
                            f"python3 - <<'EOF'\nopen('{repo}/docs/x.md', 'w')\nEOF"):
                with self.subTest(command):
                    self.assertTrue(any(path == repo or repo in path.parents for path in self.named(command)), self.named(command))

    def test_a_quoted_path_may_hold_a_space(self) -> None:
        self.assertIn(self.base / "with space" / "docs", self.named(f"cat '{self.base}/with space/docs/x.md'"))

    def test_a_word_is_a_relative_path_only_when_it_is_there(self) -> None:
        self.assertEqual(self.named("cd sub && make docs repo"), {self.base / "work" / "sub"})

    def test_other_words_lead_nowhere(self) -> None:
        self.assertEqual(self.named("curl https://example.com/a/b | grep -E 'x y' # note"), {Path("/")})


if __name__ == "__main__":
    unittest.main()
