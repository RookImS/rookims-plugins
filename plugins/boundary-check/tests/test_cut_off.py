"""응답이 끝까지 가지 못했을 때(중단, 거절, API 오류), 여기까지 한 일과 그 뒤에 사용자가 한 일을 나누는지 확인한다."""

from __future__ import annotations

import unittest

from claude_code import ClaudeCode
from session_case import FEE, HASH, ORDER, SessionCase

USER = "app/user/user_profile.py"
MAIN = "app/app_main.py"


class CutOffTest(SessionCase):
    def test_what_the_user_changes_after_it_is_not_this_sessions_work(self) -> None:
        for how in (ClaudeCode.interrupt, ClaudeCode.fail):
            with self.subTest(how=how.__name__):
                claude = ClaudeCode(self.shop.directory, self.held)
                claude.start(claude.edit(self.file(ORDER), "", ""), "toolu_1")  # 사용자가 거절했다
                self.assert_silent(how(claude))
                self.shop.add(MAIN, HASH)
                claude.send()
                self.assert_silent(claude.use(claude.shell("ls")))
                self.assert_silent(claude.finish())
                self.shop.git("restore", ".")

    def test_what_the_command_had_done_by_then_is_not_lost(self) -> None:
        self.claude.start(self.claude.shell("make code"), "toolu_1")
        self.shop.add(ORDER, FEE)
        self.assert_silent(self.claude.interrupt())
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())  # 바꾼 것이 없는 응답은 멈추지 않는다
        self.claude.send()
        self.add_line("import os", USER)
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "calc_fee")
        self.assert_says(reason, "questions", f"`{ORDER}`", f"`{USER}`")

    def test_files_changed_before_it_are_asked_about_once_when_work_goes_on(self) -> None:
        self.add_line("import os")
        self.assert_silent(self.claude.interrupt())
        self.claude.send()
        self.assert_silent(self.claude.finish())  # 질문에만 답한 응답
        for asked in ((ORDER, USER), (MAIN,)):
            self.claude.send()
            self.add_line("import sys", asked[-1])
            said = self.claude.finish()
            self.assert_only_asks(said)
            for file in (ORDER, USER, MAIN):
                self.assertEqual(f"`{file}`" in said.stop_reason, file in asked, file)
            self.assert_silent(self.claude.finish())

    def test_what_several_of_them_left_is_told_together(self) -> None:
        for line, file, told in ((FEE, ORDER, "calc_fee"), (HASH, MAIN, "hash_password"), ("import os", ORDER, "")):
            context = self.add_line(line, file).context
            self.assertEqual([name for name in ("calc_fee", "hash_password") if name in context], [told] if told else [])
            self.assert_silent(self.claude.interrupt())
            self.claude.send()
        self.add_line("import sys", USER)
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "calc_fee", "hash_password")
        self.assert_says(reason, "questions", f"`{MAIN}`", f"`{USER}`")
        self.assertEqual(reason.count(f"`{ORDER}`"), 1)

    def test_what_could_not_be_told_then_is_told_later(self) -> None:
        self.claude.start(self.claude.shell("make code"), "toolu_1")
        self.shop.add(ORDER, "import importlib\nimportlib.import_module(input())")
        self.assert_silent(self.claude.interrupt())
        self.claude.send()
        self.assert_says(self.add_line("import os", USER).context, "new_unjudged", ORDER)

    def test_a_call_that_never_ended_is_over_when_the_next_ones_of_its_agent_are(self) -> None:
        # 대기시킨 메시지를 Ctrl+Enter로 보내 응답이 끝나면 아무 훅도 실행되지 않고, 거절된 호출은 끝난 도구에 없을 수도 있다.
        self.claude.start(self.claude.shell("make test"), "toolu_1")
        self.claude.send()
        self.claude.use(self.claude.shell("ls"))
        self.shop.add(ORDER, FEE)
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())

    def test_a_subagent_goes_on_after_it(self) -> None:
        slow = self.claude.shell("make code")
        self.claude.start(slow, "toolu_1", agent="a1")
        self.assert_silent(self.claude.interrupt())
        self.shop.add(ORDER, FEE)  # a1의 명령이 한 일
        self.assert_says(self.claude.end(slow, "toolu_1", agent="a1").context, "new_violations", "calc_fee")


if __name__ == "__main__":
    unittest.main()
