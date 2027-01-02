"""세션 하나를 처음부터 끝까지 시뮬레이션해, 훅이 언제 무엇을 알리고 언제 멈추는지 확인한다."""

from __future__ import annotations

import unittest

from claude_code import ClaudeCode
from session_case import DISCOUNT, FEE, HASH, ORDER, SessionCase


class OneResponseTest(SessionCase):
    def test_a_violation_made_by_an_edit_is_told_and_stops_the_response_once(self) -> None:
        said = self.add_line(FEE)
        self.assert_says(said.context, "new_violations", f"{ORDER}:1", "not_published", "calc_fee", "Fix: ")
        self.assertEqual((said.message, said.failures), ("", []))
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "left", f"{ORDER}:1", "not_published")
        self.assert_says(said.stop_reason, "questions", ORDER)
        said = self.claude.finish()  # 고치지 않고 마친다
        self.assert_says(said.message, "left_behind", str(self.shop.directory), f"{ORDER}:1")
        self.assertEqual((said.context, said.stop_reason, said.failures), ("", "", []))

    def test_a_violation_made_by_a_shell_command_is_told_and_stops_the_response(self) -> None:
        said = self.claude.use(self.claude.shell(f"printf '%s\\n' '{FEE}' | cat - {ORDER} > new && mv new {ORDER}"))
        self.assert_says(said.context, "new_violations", "not_published")
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_violation_fixed_in_the_same_response_is_not_left(self) -> None:
        self.add_line(FEE)
        self.assert_silent(self.claude.use(self.claude.edit(self.file(ORDER), FEE + "\n", "")))
        self.assert_only_asks(self.claude.finish())

    def test_a_change_that_follows_the_rules_is_only_asked_about(self) -> None:
        self.assert_silent(self.add_line("from app.logging.logger import log"))
        said = self.claude.finish()
        self.assert_only_asks(said)
        self.assertIn(f"`{ORDER}`", said.stop_reason)
        self.assert_silent(self.claude.finish())

    def test_a_response_that_changes_nothing_is_not_stopped(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell("ls && cat README.md")))
        self.assert_silent(self.claude.finish())

    def test_a_response_that_changes_only_files_of_no_boundary_is_not_stopped(self) -> None:
        self.assert_silent(self.claude.use(self.claude.write(self.file("README.md"), "Another shop.\n")))
        self.assert_silent(self.claude.finish())

    def test_changing_an_installed_library_neither_stops_a_response_nor_hides_a_violation(self) -> None:
        self.shop.write("vendor/library/.cargo-checksum.json", "{}")  # cargo vendor가 남기는 파일
        self.assert_silent(self.claude.use(self.claude.write(self.file("vendor/library/a.py"), "")))
        self.assert_silent(self.claude.finish())
        self.claude.send()
        self.claude.use(self.claude.write(self.file("vendor/library/b.py"), ""))
        self.add_line(FEE)
        self.assert_says(self.claude.finish().stop_reason, "left", "calc_fee")

    def test_more_files_than_can_be_asked_about_one_by_one_count_as_belonging_to_a_boundary(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell("mkdir notes && touch $(seq -f notes/%g.md 20)")))
        self.assert_silent(self.claude.finish())
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("touch $(seq -f notes/more%g.md 21)")))
        self.assert_only_asks(self.claude.finish())

    def test_several_edits_at_once_are_checked_when_all_are_done(self) -> None:
        # 공개하기 전에 쓰는 코드부터 고친다. 사이에는 어긋나지만 다 고치면 맞는다.
        interface = self.file("app/order/payment/_interface.toml")
        said = self.claude.use(
            self.claude.edit(self.file(ORDER), "from app.order.payment.payment_result", f"{FEE}\nfrom app.order.payment.payment_result"),
            self.claude.edit(interface, "[public]\n", '[public]\n"fee_calculator.py" = "calculates the fee"\n'))
        self.assert_silent(said)

    def test_violations_that_were_there_before_are_named_only_in_changed_files(self) -> None:
        self.shop.add(ORDER, FEE)
        self.shop.add("app/app_main.py", HASH)
        self.assert_silent(self.add_line("from app.logging.logger import log"))
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "old", f"{ORDER}:2", "not_published")
        self.assertNotIn("app_main.py", said.stop_reason)
        self.assert_does_not_say(said.stop_reason, "left")

    def test_adding_to_an_old_violation_is_new_and_taking_it_back_is_not(self) -> None:
        self.shop.add(ORDER, FEE)
        said = self.add_line(DISCOUNT)
        self.assert_says(said.context, "new_violations", "calc_discount")
        self.assert_silent(self.claude.use(self.claude.edit(self.file(ORDER), DISCOUNT + "\n", "")))
        said = self.claude.finish()
        self.assert_does_not_say(said.stop_reason, "left")
        self.assert_says(said.stop_reason, "old", "calc_fee")

    def test_adding_to_a_violation_of_this_session_leaves_one(self) -> None:
        self.add_line(FEE)
        self.assert_says(self.add_line(DISCOUNT).context, "new_violations", "calc_discount")
        self.assertEqual(self.claude.finish().stop_reason.count("not_published"), 1)

    def test_what_the_checker_cannot_judge_is_told_once_and_stops_nothing(self) -> None:
        said = self.add_line("import importlib\nimportlib.import_module(input())")
        self.assert_says(said.context, "new_unjudged", f"{ORDER}:2", "unresolved")
        self.assert_silent(self.add_line("import os"))
        self.assert_only_asks(self.claude.finish())

    def test_what_could_not_be_judged_before_is_not_named_at_the_end(self) -> None:
        self.shop.add(ORDER, "import importlib\nimportlib.import_module(input())")
        self.add_line("import os")
        said = self.claude.finish()
        self.assert_only_asks(said)
        self.assert_does_not_say(said.stop_reason, "old")

    def test_a_violation_that_only_moved_is_not_new(self) -> None:
        self.shop.add(ORDER, FEE)
        self.assert_silent(self.add_line("import os"))

    def test_moved_and_deleted_files_are_checked(self) -> None:
        said = self.claude.use(self.claude.shell("git mv app/order/payment/payment_cancel.py app/order/refund/payment_cancel.py"))
        self.assert_says(said.context, "new_violations", "file_missing", "payment_cancel.py")
        said = self.claude.use(self.claude.shell("rm app/user/user_profile.py"))
        self.assert_says(said.context, "new_violations", "file_missing", "user_profile.py")
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "left", "payment_cancel.py", "user_profile.py")
        self.assert_says(said.stop_reason, "questions", "app/order/payment/payment_cancel.py",
                         "app/order/refund/payment_cancel.py", "app/user/user_profile.py")

    def test_a_file_name_that_is_not_ascii_can_be_told(self) -> None:
        for language in ("C", "ko_KR.eucKR"):
            with self.subTest(language=language):
                claude = ClaudeCode(self.shop.directory, self.held, LC_ALL=language)
                file = self.file(f"app/order/한글_{language}.py")  # 한글은 EUC-KR로 읽을 수 없는 바이트다
                said = claude.use(claude.write(file, FEE + "\n"))
                self.assert_says(said.context, "new_violations", f"app/order/{file.name}:1", "not_published")
                self.assert_says(claude.finish().stop_reason, "questions", f"`app/order/{file.name}`")

    def test_deleting_a_file_that_nothing_uses_is_asked_about(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell("rm app/order/payment/gateway/retry_policy.py")))
        self.assert_only_asks(self.claude.finish())


class SeveralResponsesTest(SessionCase):
    def test_a_violation_left_behind_stops_the_next_response_that_changes_code(self) -> None:
        self.add_line(FEE)
        self.claude.finish()
        self.claude.finish()
        self.claude.send()
        self.claude.use(self.claude.shell("ls"))
        self.assert_silent(self.claude.finish())  # 바꾼 것이 없는 응답은 멈추지 않는다
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.write(self.file("README.md"), "Another shop.\n")))
        self.assert_silent(self.claude.finish())  # 어느 경계에도 속하지 않는 파일만 바꾼 응답도 멈추지 않는다
        self.claude.send()
        self.assert_silent(self.add_line("import os", "app/user/user_profile.py"))
        self.assert_says(self.claude.finish().stop_reason, "left", f"{ORDER}:1", "not_published")
        self.assert_silent(self.claude.use(self.claude.edit(self.file(ORDER), FEE + "\n", "")))
        self.assert_silent(self.claude.finish())

    def test_what_the_user_changed_between_responses_is_not_new(self) -> None:
        self.add_line("import os")
        self.claude.finish()
        self.claude.finish()
        self.shop.add(ORDER, FEE)
        self.claude.send()
        self.assert_silent(self.add_line("import os", "app/user/user_profile.py"))
        self.assert_only_asks(self.claude.finish())

    def test_what_the_user_changed_does_not_stop_a_response_without_changes(self) -> None:
        self.claude.use(self.claude.shell("ls"))
        self.claude.finish()
        self.shop.add(ORDER, FEE)
        self.claude.send()
        self.assert_silent(self.claude.finish())
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())

    def test_a_compaction_forgets_nothing(self) -> None:
        # 압축은 대화만 줄인다. 세션의 id와 기록은 그대로이고, 훅은 압축 뒤에도 이어서 불린다.
        self.add_line(FEE)
        self.claude.finish()
        self.claude.finish()
        self.claude.send()
        self.add_line("import os", "app/user/user_profile.py")
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_message_during_a_response_does_not_stop_it_twice(self) -> None:
        # 응답 도중에 온 메시지는 같은 prompt_id로 이어진다.
        self.add_line(FEE)
        self.assertTrue(self.claude.finish().stop_reason)
        self.add_line("import os", "app/user/user_profile.py")
        self.assertEqual(self.claude.finish().stop_reason, "")

    def test_a_stop_by_another_hook_does_not_count_as_ours(self) -> None:
        self.claude.use(self.claude.shell("ls"))
        self.assert_silent(self.claude.finish())
        self.claude.continued = True  # 다른 플러그인의 훅이 멈춰 응답이 이어졌다
        self.add_line(FEE)
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")


if __name__ == "__main__":
    unittest.main()
