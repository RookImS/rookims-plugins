"""bin/boundary-check가 검사기를 찾아, 넘겨받은 것과 돌려받은 것을 그대로 잇는지 확인한다."""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from plugin import COMMAND


class CommandTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve()
        self.plugin = self.root / "a plugin"
        self.command = self.plugin / "bin/boundary-check"
        self.command.parent.mkdir(parents=True)
        shutil.copy(COMMAND, self.command)
        (self.plugin / "checker").mkdir()

    def checker_in(self, target: Path, name: str) -> None:
        """인자와 표준 입력을 그대로 내보내고 7로 끝나는 검사기를 target에 둔다."""
        checker = target / "release/boundary-check"
        checker.parent.mkdir(parents=True)
        checker.write_text(f'#!/bin/sh\necho {name}\nprintf "<%s>" "$@"\ncat\necho wrong >&2\nexit 7\n', encoding="utf-8")
        checker.chmod(0o755)

    def run_command(self, command: Path, *arguments: str, target: str = "") -> subprocess.CompletedProcess[str]:
        return subprocess.run([str(command), *arguments], input="from stdin", cwd=self.root, capture_output=True,
                              env={**os.environ, "CARGO_TARGET_DIR": target}, encoding="utf-8", check=False)

    def test_passes_everything_through(self) -> None:
        self.checker_in(self.plugin / "checker/target", "built")
        done = self.run_command(self.command, "check", "two words", "")
        self.assertEqual((done.returncode, done.stdout, done.stderr),
                         (7, "built\n<check><two words><>from stdin", "wrong\n"))

    def test_prefers_the_directory_cargo_was_told_to_build_in(self) -> None:
        self.checker_in(self.plugin / "checker/target", "built")
        self.checker_in(self.root / "elsewhere", "elsewhere")
        self.assertIn("elsewhere", self.run_command(self.command, target=str(self.root / "elsewhere")).stdout)
        self.assertIn("built", self.run_command(self.command, target=str(self.root / "empty")).stdout)

    def test_finds_the_checker_from_a_link(self) -> None:
        self.checker_in(self.plugin / "checker/target", "built")
        (self.root / "links").mkdir()
        (self.root / "links/absolute").symlink_to(self.command)
        (self.root / "links/relative").symlink_to("absolute")
        for name in ("absolute", "relative"):
            self.assertIn("built", self.run_command(self.root / "links" / name).stdout)

    def test_says_how_to_build_when_there_is_no_checker(self) -> None:
        done = self.run_command(self.command, "check")
        self.assertEqual((done.returncode, done.stdout), (127, ""))
        self.assertIn(f"Run `cargo build --release` in {self.plugin}/checker", done.stderr)


if __name__ == "__main__":
    unittest.main()
