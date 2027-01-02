"""선언이 깨졌거나 검사기가 답하지 못하거나 앞의 기록을 읽을 수 없을 때, 한 번만 알리고 작업을 막지 않는지 확인한다."""

from __future__ import annotations

import os
import shutil
import unittest
from pathlib import Path

from claude_code import Call, ClaudeCode, Said
from plugin import PLUGIN
from session_case import DISCOUNT, FEE, HASH, ORDER, TEXTS, SessionCase
from shop import Shop

SETTINGS = "boundary-check.toml"
PAYMENT = "app/order/payment/_interface.toml"


class BrokenDeclarationsTest(SessionCase):
    def test_settings_that_claude_broke_are_told_and_stop_the_response(self) -> None:
        said = self.claude.use(self.claude.edit(self.file(SETTINGS), 'top = "app"', "top = app"))
        self.assert_says(said.context, "new_violations", SETTINGS, "toml_invalid")
        self.assertEqual(said.message, "")
        self.assert_says(self.claude.finish().stop_reason, "left", "toml_invalid")

    def test_repairing_them_brings_back_neither_old_nor_known_violations_as_new(self) -> None:
        self.shop.add("app/app_main.py", HASH)
        self.add_line(FEE)
        for file, old, new in ((SETTINGS, 'top = "app"', "top = app"), (PAYMENT, "[public]", "[public")):
            with self.subTest(file=file):
                self.claude.use(self.claude.edit(self.file(file), old, new))
                self.assert_silent(self.claude.use(self.claude.edit(self.file(file), new, old)))
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "calc_fee")
        self.assertNotIn("hash_password", reason)

    def test_a_violation_made_while_they_were_broken_is_told_after_the_repair(self) -> None:
        self.claude.use(self.claude.edit(self.file(PAYMENT), "[public]", "[public"))
        self.assertNotIn("calc_fee", self.add_line(FEE).context)
        self.shop.replace(PAYMENT, "[public", "[public]")  # 사용자가 고쳐 주었다
        self.claude.send()
        said = self.claude.use(self.claude.shell("ls"))
        self.assert_says(said.context, "new_violations", "calc_fee")

    def test_settings_broken_before_the_session_are_told_once_to_both(self) -> None:
        self.shop.add(ORDER, FEE)
        self.shop.replace(SETTINGS, 'top = "app"', "top = app")
        said = self.claude.use(self.claude.shell("ls"))
        self.assert_says(said.context, "unreadable", str(self.shop.directory), SETTINGS)
        self.assert_says(said.message, "unreadable", SETTINGS)
        self.assertEqual(self.add_line(HASH, "app/app_main.py"), Said())
        # 고치고 나면 전부터 있던 위반이 처음 나온다. 어느 것이 새것인지 알 수 없으므로 새것이라고 하지 않는다.
        self.assert_silent(self.claude.use(self.claude.edit(self.file(SETTINGS), "top = app", 'top = "app"')))


class NoAnswerTest(SessionCase):
    def claude_with_checker(self, script: str, **environment: str) -> ClaudeCode:
        """검사기 대신 script를 실행하는 세션."""
        checker = self.held / "target/release/boundary-check"
        checker.parent.mkdir(parents=True, exist_ok=True)
        checker.write_text(f"#!/bin/sh\n{script}\n", encoding="utf-8")
        checker.chmod(0o755)
        return ClaudeCode(self.shop.directory, self.held, reads_first=True, CARGO_TARGET_DIR=str(self.held / "target"),
                          **environment)

    def assert_told_once(self, claude: ClaudeCode, heading: str, *parts: str) -> None:
        """검사하지 못한다고 Claude와 사용자에게 한 번만 알리고, 응답을 멈추지 않는지 본다."""
        said = self.add_line(FEE, claude=claude)
        self.assert_says(said.context, heading, *parts)
        self.assert_says(said.message, heading, *parts)
        self.assertEqual((said.stop_reason, said.failures), ("", []))
        self.assert_silent(self.add_line(HASH, "app/app_main.py", claude=claude))
        self.assert_silent(claude.finish())

    def test_a_missing_checker_is_told_once(self) -> None:
        plugin = self.held / "plugin"  # 검사기를 빌드하지 않은 플러그인
        for name in ("bin", "hooks"):
            shutil.copytree(PLUGIN / name, plugin / name)
        claude = ClaudeCode(self.shop.directory, self.held, CARGO_TARGET_DIR="", CLAUDE_PLUGIN_ROOT=str(plugin))
        self.assert_told_once(claude, "not_built", f"the checker is not built. Run `cargo build --release` in {plugin}/checker. Until")
        self.assert_silent(self.add_line(FEE, shop=Shop(self.held / "second"), claude=claude))

    def test_a_crashing_checker_is_told_once(self) -> None:
        claude = self.claude_with_checker("echo 'it broke' >&2; exit 101")
        self.assert_told_once(claude, "failed", str(self.shop.directory), "it broke")
        second = Shop(self.held / "second")
        self.assert_says(self.add_line(FEE, shop=second, claude=claude).context, "failed", str(second.directory))

    def test_an_answer_that_cannot_be_read_is_told_once(self) -> None:
        self.assert_told_once(self.claude_with_checker("echo '{}'"), "failed", "its output could not be read")

    def test_a_repository_that_git_cannot_read_is_told_once(self) -> None:
        self.file(".git/HEAD").unlink()
        self.assert_told_once(self.claude, "failed", str(self.shop.directory), "not a git repository")

    def test_a_checker_that_does_not_answer_is_told_once_and_not_called_again(self) -> None:
        called = self.held / "called"
        claude = self.claude_with_checker(f"echo $5 >> {called}; exec sleep 20", BOUNDARY_CHECK_TIME_LIMIT="0.5")
        self.assert_told_once(claude, "too_slow", "0.5 seconds", str(self.shop.directory))
        self.assertEqual(called.read_text(encoding="utf-8").count("check"), 1)

    def claude_with_trouble(self, trouble: str, **environment: str) -> tuple[ClaudeCode, Path]:
        """파일이 있는 동안만 검사기 대신 trouble을 실행하는 세션과, 그 파일."""
        real = Path(os.environ.get("CARGO_TARGET_DIR") or PLUGIN / "checker/target") / "release/boundary-check"
        broken = self.held / "broken"
        return self.claude_with_checker(f"[ -f {broken} ] && {trouble}; exec {real} \"$@\"", **environment), broken

    def test_a_checker_that_stops_answering_does_not_stop_the_response(self) -> None:
        called = self.held / "called"
        for trouble, heading, while_command_runs, calls in (("exit 101", "failed", False, 2), ("exit 101", "failed", True, 1),
                                                            ("exec sleep 20", "too_slow", False, 1),
                                                            ("exec sleep 20", "too_slow", True, 1)):
            with self.subTest(trouble=trouble, while_command_runs=while_command_runs):
                claude, broken = self.claude_with_trouble(f"echo $5 >> {called} && {trouble}",
                                                          BOUNDARY_CHECK_TIME_LIMIT="2")
                if while_command_runs:
                    claude.use(claude.background_shell("npm run dev"))
                self.assert_says(self.add_line(FEE, claude=claude).context, "new_violations")
                broken.touch()
                said = self.add_line(HASH, claude=claude)
                self.assert_says(said.context, heading)
                self.assert_says(said.message, heading)
                self.assert_silent(claude.finish())
                self.assertEqual(called.read_text(encoding="utf-8").count("check"), calls)
                called.unlink()
                broken.unlink()
                self.shop.git("restore", ".")

    def test_a_checker_that_stops_answering_when_the_response_is_cut_off_is_told_later(self) -> None:
        claude, broken = self.claude_with_trouble("exit 101")
        claude.start(claude.shell("make code"), "toolu_1")
        self.shop.add(ORDER, FEE)
        broken.touch()
        self.assert_silent(claude.interrupt())
        claude.send()
        self.assert_says(claude.use(claude.shell("ls")).context, "failed")

    def test_a_checker_that_stops_answering_right_before_the_end_is_told_to_the_user_once(self) -> None:
        claude, broken = self.claude_with_trouble("exit 101")
        self.add_line("import os", claude=claude)
        broken.touch()
        said = claude.finish()
        self.assert_says(said.message, "failed", str(self.shop.directory))
        self.assertEqual((said.stop_reason, said.failures), ("", []))
        claude.send()
        self.assert_silent(self.add_line("import sys", claude=claude))
        self.assert_silent(claude.finish())

    def test_trouble_found_when_the_response_ends_is_told_to_the_user(self) -> None:
        claude, broken = self.claude_with_trouble("exit 101")
        claude.use(claude.background_shell("make code"))
        self.shop.add(ORDER, FEE)
        broken.touch()
        claude.background.clear()
        said = claude.finish()
        self.assert_says(said.message, "failed", str(self.shop.directory))
        self.assertEqual((said.context, said.stop_reason), ("", ""))

    def test_a_violation_made_while_the_checker_crashed_is_told_later(self) -> None:
        claude, broken = self.claude_with_trouble("exit 101")
        claude.use(claude.shell("ls"))
        broken.touch()
        self.assert_says(self.add_line(FEE, claude=claude).context, "failed")
        broken.unlink()
        said = claude.use(claude.shell("ls"))
        self.assert_says(said.context, "new_violations", "not_published")
        self.assert_says(claude.finish().stop_reason, "left", "not_published")


class UnreadableRecordTest(SessionCase):
    """세션 도중에 플러그인을 다른 버전으로 바꿔, 앞의 기록을 읽을 수 없을 때."""

    def setUp(self) -> None:
        super().setUp()
        self.add_line(FEE)
        self.make_records_unreadable()

    def make_records_unreadable(self) -> None:
        records = list(self.claude.scratchpad.rglob("*.json"))
        self.assertTrue(records)
        for record in records:
            record.write_text("[]", encoding="utf-8")

    def test_it_is_told_once_to_both_and_started_over(self) -> None:
        said = self.claude.use(self.claude.shell("ls"))
        self.assert_says(said.context, "started_over", "before you finish", "The user has seen this message")
        self.assertEqual(said.message, TEXTS["started_over"])
        self.assertEqual((said.stop_reason, said.failures), ("", []))
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_says(self.add_line(DISCOUNT).context, "new_violations", "calc_discount")
        self.assert_says(self.claude.finish().stop_reason, "left", "calc_discount")

    def test_it_waits_for_a_call_so_that_claude_hears_it_too(self) -> None:
        for end in (self.claude.finish, self.claude.interrupt):
            self.assert_silent(end())
            self.claude.send()
        self.assert_does_not_say(self.claude.use(self.claude.shell("ls"), agent="helper").context, "started_over")
        said = self.claude.use(self.claude.shell("ls"))
        self.assert_says(said.context, "started_over")
        self.assertEqual(said.message, TEXTS["started_over"])

    def test_it_is_told_after_the_calls_that_were_running(self) -> None:
        call = self.claude.shell("ls")
        self.claude.use(call)
        self.make_records_unreadable()
        self.assert_says(self.claude.end(call, "toolu_1").context, "started_over")


class ProjectsComeAndGoTest(SessionCase):
    def test_settings_that_claude_writes_are_checked_at_once(self) -> None:
        new = self.held / "new"
        new.mkdir()
        said = self.claude.use(self.claude.write(new / SETTINGS, 'top = "app"\n'))
        self.assert_says(said.context, "new_violations", "path_missing", "record_missing")
        self.claude.use(self.claude.write(new / "app/a.py", ""))
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "record_missing")
        self.assertNotIn("path_missing", reason)

    def test_settings_that_claude_deleted_are_told(self) -> None:
        self.claude.use(self.claude.shell("ls"))
        said = self.claude.use(self.claude.shell(f"rm {SETTINGS}"))
        self.assert_says(said.context, "failed", SETTINGS)

    def test_a_project_that_is_gone_is_forgotten(self) -> None:
        second = Shop(self.held / "second")
        self.add_line(FEE, shop=second)
        self.assert_silent(self.claude.use(self.claude.shell(f"rm -r {second.directory}")))
        self.assert_silent(self.claude.finish())

    def test_a_project_outside_a_repository_is_checked_too(self) -> None:
        plain = Shop(self.held / "plain", repository=False)
        self.assert_says(self.add_line(FEE, shop=plain).context, "new_violations", "not_published")

    def test_an_unknown_tool_may_change_files(self) -> None:
        def work() -> str:
            self.shop.add(ORDER, FEE)
            return "written"
        said = self.claude.use(Call("mcp__files__write", {"path": str(self.file(ORDER)), "lines": [FEE]}, work))
        self.assert_says(said.context, "new_violations", "not_published")


if __name__ == "__main__":
    unittest.main()
