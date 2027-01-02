"""검사기의 종료 코드와 출력마다 맞는 답을 내는지, 검사기 대신 실행하는 스크립트로 확인한다."""

from __future__ import annotations

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from typing import Callable
from unittest import mock

from checker_answers.checker import Answer, Guide, NoAnswer, Note, belong_to_boundary, check, guides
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
        self.checker_that("""case "$*" in *usable*) echo '[{}]';; *) echo '[]';; esac""")
        for written, limit in (("", 10.0), ("0.5", 0.5), ("45", 45.0), ("90", 45.0)):
            with mock.patch.dict(os.environ, {"BOUNDARY_CHECK_TIME_LIMIT": written}), \
                    mock.patch("checker_answers.checker.subprocess.run", wraps=subprocess.run) as run:
                check(self.root)
                self.assertEqual(run.call_args.kwargs["timeout"], limit)
                guides(self.root, ["a.py"])  # 한 훅에서 check에 이어 묻기도 하므로, 제한을 늘려도 더 기다리지 않는다
                self.assertEqual(run.call_args.kwargs["timeout"], min(limit, 10.0))
        for written in ("30s", "0", "-1", "nan"):
            with mock.patch.dict(os.environ, {"BOUNDARY_CHECK_TIME_LIMIT": written}):
                self.assert_no_answer("failed", f"but it is '{written}'", lambda: check(self.root))

    def test_asks_about_the_project_it_is_given(self) -> None:
        self.checker_that(f"echo \"$@\" > {self.root}/asked; echo '[]'")
        options = f"--project {self.root / 'shop'} --format json"
        check(self.root / "shop")
        self.assertEqual((self.root / "asked").read_text(encoding="utf-8"), f"{options} check\n")
        self.checker_that(f"echo \"$@\" > {self.root}/asked; echo '[{{}}, {{}}]'")
        guides(self.root / "shop", ["--odd name.py", "b.py"])
        self.assertEqual((self.root / "asked").read_text(encoding="utf-8"), f"{options} usable -- --odd name.py b.py\n")

    def test_asks_about_many_files_in_several_commands(self) -> None:
        self.checker_that("""shift 6; printf '['; for file; do printf '%s{"boundary": "%s"}' "$comma" "$file"; comma=,; done; echo ']'""")
        with mock.patch("checker_answers.checker.ASKED_AT_ONCE", 2), \
                mock.patch("checker_answers.checker.subprocess.run", wraps=subprocess.run) as run:
            found = guides(self.root, ["a", "b", "c", "a", "d", "e"])
        self.assertEqual(found, {name: Guide(name) for name in "abcde"})
        asked = [call.args[0] for call in run.call_args_list]
        self.assertEqual([command[command.index("--") + 1:] for command in asked], [["a", "b"], ["c", "d"], ["e"]])

    def test_asks_nothing_about_no_file(self) -> None:
        self.checker_that("exit 101")
        self.assertEqual(guides(self.root, []), {})

    def test_tells_whether_a_file_belongs_to_a_boundary(self) -> None:
        for script, belong in (("echo '[{\"boundary\": null}, {\"boundary\": \"app\"}]'", True),
                               ("echo '[{\"boundary\": null}, {\"boundary\": null}]'", False),
                               (f"echo '{FOUND % 'toml_invalid'}'; exit 2", True)):
            self.checker_that(script)
            self.assertIs(belong_to_boundary(self.root, ["a.py", "b.py"]), belong)
        self.checker_that("echo 'it broke' >&2; exit 101")
        self.assert_no_answer("failed", "it broke", lambda: belong_to_boundary(self.root, ["a.py"]))

    def test_tells_what_to_know_about_a_file(self) -> None:
        answer = """[{"file": "a.py", "exists": true, "boundary": "app", "files": null, "read_first": ["_interface.toml"], "notes": [
            {"code": "tests", "rule": "3.7", "about": "tests/", "message": "t"},
            {"code": "do_not_edit", "rule": "3.7", "about": "*.py", "message": "m"}]},
            {"file": "../b.py", "exists": false, "boundary": null, "files": null, "read_first": [], "notes": []}]"""
        made = Note("do_not_edit", "3.7", "*.py", "m")
        self.checker_that(f"echo '{answer}'")
        found = guides(self.root, ["a.py", "../b.py"])
        known = Guide("app", [Note("tests", "3.7", "tests/", "t"), made], ["_interface.toml"])
        self.assertEqual(found, {"a.py": known, "../b.py": Guide()})
        self.assertEqual((known.made_from(), Guide().made_from()), ([made], []))

    def test_knows_nothing_while_the_declarations_cannot_be_read(self) -> None:
        self.checker_that(f"echo '{FOUND % 'toml_invalid'}'; exit 2")
        self.assertIsNone(guides(self.root, ["a.py"]))
        for script in ("echo '{}'", "echo '[]'", "exit 1", "echo 'it broke' >&2; exit 2"):  # 물은 것보다 적게 답한 것도 답이 아니다
            self.checker_that(script)
            self.assert_no_answer("failed", "", lambda: guides(self.root, ["a.py"]))
