"""검사기의 종료 코드와 출력마다 맞는 답을 내는지, 검사기 대신 실행하는 스크립트로 확인한다."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from typing import Callable
from unittest import mock

from checker_answers.checker import Answer, NoAnswer, belongs_to_boundary, check
from checker_answers.finding import Finding

FOUND = '[{"kind": "violation", "file": "a.py", "line": 1, "code": "%s", "rule": "3.1", "message": "m", "fix": "f"}]'


class CheckerTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve()
        self.checker = self.root / "release/boundary-check"
        self.checker.parent.mkdir()
        environment = mock.patch.dict(os.environ, {"CARGO_TARGET_DIR": str(self.root)})
        environment.start()
        self.addCleanup(environment.stop)

    def checker_that(self, script: str) -> None:
        self.checker.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
        self.checker.chmod(0o755)

    def assert_no_answer(self, reason: str, detail: str, ask: Callable[[], object]) -> None:
        with self.assertRaises(NoAnswer) as caught:
            ask()
        self.assertEqual(caught.exception.reason, reason)
        self.assertIn(detail, caught.exception.detail)

    def test_reads_what_was_found_whatever_the_exit_code(self) -> None:
        for code in (0, 1, 3):
            self.checker_that(f"echo '{FOUND % 'not_published'}'; exit {code}")
            finding = Finding("violation", "a.py", 1, "not_published", "3.1", "m", "f")
            self.assertEqual(check(self.root), Answer([finding], complete=True))

    def test_an_answer_about_unreadable_declarations_is_not_complete(self) -> None:
        self.checker_that(f"echo '{FOUND % 'toml_invalid'}'; exit 1")
        self.assertFalse(check(self.root).complete)
        self.checker_that(f"echo '{FOUND % 'key_missing'}'; exit 2")
        self.assertFalse(check(self.root).complete)

    def test_says_why_there_is_no_answer(self) -> None:
        for script, detail in (("echo 'no such project' >&2; exit 2", "no such project"), ("exit 101", "exit code 101"),
                               ("echo 'not json'", "its output could not be read")):
            self.checker_that(script)
            self.assert_no_answer("failed", detail, lambda: check(self.root))

    def test_gives_up_when_the_time_is_over(self) -> None:
        self.checker_that("exec sleep 5")
        with mock.patch.dict(os.environ, {"BOUNDARY_CHECK_TIME_LIMIT": "0.2"}):
            self.assert_no_answer("too_slow", "0.2", lambda: check(self.root))

    def test_waits_as_long_as_it_is_told_but_not_until_the_hook_is_cancelled(self) -> None:
        self.checker_that("echo '[]'")
        for written, limit in (("", 10.0), ("0.5", 0.5), ("50", 50.0), ("90", 50.0)):
            with mock.patch.dict(os.environ, {"BOUNDARY_CHECK_TIME_LIMIT": written}), \
                    mock.patch("checker_answers.checker.subprocess.run", wraps=subprocess.run) as run:
                check(self.root)
                self.assertEqual(run.call_args.kwargs["timeout"], limit)
        for written in ("30s", "0", "-1", "nan"):
            with mock.patch.dict(os.environ, {"BOUNDARY_CHECK_TIME_LIMIT": written}):
                self.assert_no_answer("failed", f"but it is '{written}'", lambda: check(self.root))

    def test_asks_about_the_project_it_is_given(self) -> None:
        self.checker_that(f"echo \"$@\" > {self.root}/asked; echo '[]'")
        options = f"--project {self.root / 'shop'} --format json"
        check(self.root / "shop")
        self.assertEqual((self.root / "asked").read_text(encoding="utf-8"), f"{options} check\n")
        self.checker_that(f"echo \"$@\" > {self.root}/asked; echo '{{}}'")
        belongs_to_boundary(self.root / "shop", "--odd name.py")
        self.assertEqual((self.root / "asked").read_text(encoding="utf-8"), f"{options} usable -- --odd name.py\n")

    def test_tells_whether_a_file_belongs_to_a_boundary(self) -> None:
        for script, belongs in (("echo '{\"boundary\": \"app\"}'", True), ("echo '{\"boundary\": null}'", False),
                                (f"echo '{FOUND % 'toml_invalid'}'; exit 2", True),
                                ("echo 'a.py: not a file of this project' >&2; exit 2", False)):
            self.checker_that(script)
            self.assertIs(belongs_to_boundary(self.root, "a.py"), belongs)
        self.checker_that("echo 'it broke' >&2; exit 101")
        self.assert_no_answer("failed", "it broke", lambda: belongs_to_boundary(self.root, "a.py"))
