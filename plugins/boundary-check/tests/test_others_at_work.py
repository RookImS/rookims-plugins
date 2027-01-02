"""이 세션의 호출 말고도 파일을 바꾸는 것이 있을 때를 확인한다: 백그라운드 명령, 다른 세션, 하위 에이전트, 다른 커밋, 여러 프로젝트."""

from __future__ import annotations

import unittest

from claude_code import Call, ClaudeCode
from session_case import DISCOUNT, FEE, HASH, ORDER, SessionCase
from shop import Shop

USER = "app/user/user_profile.py"


class BackgroundCommandTest(SessionCase):
    def test_a_violation_made_after_the_response_stops_the_next_one(self) -> None:
        self.assert_silent(self.claude.use(self.claude.background_shell("make code")))
        self.assert_silent(self.claude.finish())
        self.shop.add(ORDER, FEE)  # 명령이 한 일
        self.claude.background.clear()
        self.claude.send()  # 명령이 끝나면 새 응답이 시작된다
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_violation_made_while_claude_goes_on_is_told_and_stops_the_response(self) -> None:
        self.claude.use(self.claude.background_shell("make code"))
        self.shop.add(ORDER, FEE)
        said = self.claude.use(self.claude.shell("ls"))
        self.assert_says(said.context, "doubtful", "not_published")
        self.assert_does_not_say(said.context, "new_violations")
        self.claude.background.clear()
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "left", "not_published")
        self.assert_says(said.stop_reason, "questions", ORDER)

    def test_every_way_to_run_a_command_in_the_background_counts(self) -> None:
        moved = "Command was moved to the background (ID: b1) so that a message can reach you."
        slow = "Command did not complete within its 120s timeout and was moved to the background (ID: b1)."
        running = {"stdout": "Command running in background with ID: b1. Output is being written to: /tmp/b1", "stderr": ""}
        for call, task in ((Call("Bash", {"command": "make code", "run_in_background": True}, lambda: "ID: b1"), "shell"),
                           (Call("Bash", {"command": "make code"}, lambda: moved), "shell"),
                           (Call("Bash", {"command": "make code"}, lambda: slow), "shell"),
                           (Call("Bash", {"command": "make code"}, lambda: running), "shell"),
                           (Call("Monitor", {"command": "make code", "description": "x"}, lambda: "ID: m1"), "monitor")):
            with self.subTest(tool=call.tool_name, result=call.work()):
                claude = ClaudeCode(self.shop.directory, self.held)
                claude.use(call)
                self.shop.add(ORDER, FEE)
                self.assert_says(claude.use(claude.shell("ls")).context, "doubtful", "not_published")
                claude.background.append({"id": "b1", "type": task, "status": "running", "description": "x"})
                self.assert_silent(claude.finish())
                self.shop.git("restore", ".")

    def test_a_result_that_only_contains_the_word_does_not_count(self) -> None:
        for text in ("a { background-color: red }\n#ID: x", "nohup runs it in the background"):
            with self.subTest(text=text):
                self.claude.use(Call("Bash", {"command": "cat notes"}, lambda: text))
                self.shop.add(ORDER, FEE)
                self.assert_silent(self.claude.use(self.claude.shell("ls")))
                self.assert_silent(self.claude.finish())
                self.shop.git("restore", ".")

    def test_a_violation_found_after_the_response_was_stopped_is_told_to_the_user(self) -> None:
        self.claude.use(self.claude.background_shell("make code"))
        self.add_line("import os", USER)
        self.assert_only_asks(self.claude.finish())
        self.shop.add(ORDER, FEE)
        self.claude.background.clear()
        said = self.claude.finish()
        self.assert_says(said.message, "left_behind", str(self.shop.directory), f"{ORDER}:1")
        self.assertEqual((said.context, said.stop_reason, said.failures), ("", "", []))

    def test_what_it_may_have_caused_is_named_while_it_still_runs(self) -> None:
        self.claude.use(self.claude.background_shell("make code"))
        self.shop.add(ORDER, FEE)
        self.claude.use(self.claude.shell("ls"))
        self.add_line("import os")
        self.assert_says(self.claude.finish().stop_reason, "old", "not_published")

    def test_what_the_user_changes_while_a_server_runs_does_not_stop_a_response(self) -> None:
        self.claude.use(self.claude.background_shell("npm run dev"))
        self.assert_silent(self.claude.finish())
        self.shop.add(ORDER, FEE)
        self.claude.send()
        self.assert_silent(self.claude.finish())
        self.claude.send()
        self.assert_says(self.claude.use(self.claude.shell("ls")).context, "doubtful", "not_published")
        self.assert_silent(self.claude.finish())
        self.shop.add(USER, "import os")
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))  # 한 번 알린 것은 다시 알리지 않는다
        self.assert_silent(self.claude.finish())
        self.claude.background.clear()  # 서버를 끈 뒤에도 사용자가 고친 것이 Claude의 일이 되지 않는다
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())
        self.shop.add("app/app_main.py", HASH)
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())


class OtherSessionCase(SessionCase):
    def setUp(self) -> None:
        super().setUp()
        self.other = ClaudeCode(self.shop.directory, self.held)

    def test_each_session_is_told_only_about_its_own_work(self) -> None:
        self.claude.use(self.claude.shell("ls"))
        self.assert_says(self.add_line(FEE, claude=self.other).context, "new_violations", "calc_fee")
        said = self.add_line(HASH, "app/app_main.py")
        self.assert_says(said.context, "new_violations", "hash_password")
        self.assertNotIn("calc_fee", said.context)
        said = self.claude.finish()
        self.assertNotIn("calc_fee", said.stop_reason)
        said = self.other.finish()
        self.assert_says(said.stop_reason, "left", "calc_fee")
        self.assertNotIn("hash_password", said.stop_reason)

    def test_an_edit_of_another_session_during_a_command_is_not_ours(self) -> None:
        notebook = self.file("app/order/sales.ipynb")
        for edit in (self.other.edit(self.file(ORDER), "from app", f"{FEE}\nfrom app"),
                     self.other.write(self.file(USER), f"{FEE}\n{self.shop.read(USER)}"),
                     Call("NotebookEdit", {"notebook_path": str(notebook)}, lambda: str(notebook.write_text("{}")))):
            with self.subTest(tool=edit.tool_name):
                tests = self.claude.shell("make test")
                self.claude.start(tests, "toolu_1")
                self.other.use(edit)
                self.assert_silent(self.claude.end(tests, "toolu_1"))
                self.assert_silent(self.claude.finish())

    def test_every_edit_that_they_made_at_once_is_theirs(self) -> None:
        tests = self.claude.shell("make test")
        self.claude.start(tests, "toolu_1")
        self.other.use(self.other.edit(self.file(ORDER), "from app", f"{FEE}\nfrom app"),
                       self.other.edit(self.file("app/app_main.py"), "from app", f"{HASH}\nfrom app"))
        self.assert_silent(self.claude.end(tests, "toolu_1"))

    def test_what_their_edit_breaks_in_another_file_is_not_ours(self) -> None:
        tests = self.claude.shell("make test")
        self.claude.start(tests, "toolu_1")
        hidden = self.other.edit(self.file("app/user/_interface.toml"), '"user_profile.py" = "finds a member"\n', "")
        self.assert_says(self.other.use(hidden).context, "new_violations", ORDER, "not_published")
        self.assert_silent(self.claude.end(tests, "toolu_1"))
        self.assert_silent(self.claude.finish())

    def test_an_edit_of_theirs_that_failed_does_not_take_over_our_change(self) -> None:
        command = self.claude.shell("make code")
        self.claude.start(command, "toolu_1")
        self.shop.add(ORDER, FEE)
        failed = Call("Edit", {"file_path": str(self.file(ORDER))}, lambda: "File has been modified since read.")
        self.assert_silent(self.other.use(failed))
        self.assert_says(self.claude.end(command, "toolu_1").context, "new_violations", "calc_fee")

    def test_our_own_change_during_their_edit_is_still_ours(self) -> None:
        command = self.claude.shell("make code")
        self.claude.start(command, "toolu_1")
        self.add_line(FEE, claude=self.other)
        self.shop.add("app/app_main.py", HASH)
        said = self.claude.end(command, "toolu_1")
        self.assert_says(said.context, "new_violations", "hash_password")
        self.assertNotIn("calc_fee", said.context)


class SubagentTest(SessionCase):
    def test_a_violation_of_a_subagent_is_told_to_it_and_stops_the_main_response(self) -> None:
        said = self.add_line(FEE, agent="a1")
        self.assert_says(said.context, "new_violations", "not_published")
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_running_command_of_one_subagent_is_not_taken_as_old_by_another(self) -> None:
        slow = self.claude.shell("make code")
        self.claude.start(slow, "toolu_1", agent="a1")
        self.shop.add(ORDER, FEE)  # a1의 명령이 지금까지 한 일
        started = self.claude.shell("ls")
        self.assert_silent(self.claude.start(started, "toolu_2", agent="a2"))
        said = self.claude.end(slow, "toolu_1", agent="a1")
        self.assert_says(said.context, "new_violations", "not_published")
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_project_that_one_subagent_names_first_while_another_works_is_checked(self) -> None:
        second = Shop(self.held / "second")
        second.add("app/app_main.py", HASH)
        self.claude.start(self.claude.shell("make test"), "toolu_1", agent="a1")
        said = self.add_line(FEE, shop=second, agent="a2")
        self.assert_says(said.context, "new_violations", "calc_fee")
        self.assertNotIn("hash_password", said.context)

    def test_a_subagent_that_goes_on_after_the_main_response_is_still_followed(self) -> None:
        slow = self.claude.shell("make code")
        self.claude.start(slow, "toolu_1", agent="a1")
        self.claude.background.append({"id": "a1", "type": "subagent", "status": "running", "description": "work"})
        self.assert_silent(self.claude.finish())
        self.shop.add(ORDER, FEE)  # a1의 명령이 한 일
        self.claude.send()
        # 누가 바꾸는 중인지는 가리지 않는다. 먼저 끝난 호출의 에이전트가 알림을 받는다.
        said = self.claude.use(self.claude.shell("true"), agent="a2")
        self.assert_says(said.context, "new_violations", "not_published")
        self.claude.end(slow, "toolu_1", agent="a1")
        self.claude.background.clear()
        self.assert_says(self.claude.finish().stop_reason, "left", "not_published")

    def test_a_call_of_a_subagent_that_was_stopped_is_forgotten_when_a_response_ends(self) -> None:
        self.claude.start(self.claude.shell("make test"), "toolu_1", agent="a1")
        self.assert_silent(self.claude.finish())
        self.shop.add(ORDER, FEE)
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())

    def test_a_call_that_was_interrupted_is_forgotten_when_a_response_ends(self) -> None:
        self.claude.start(self.claude.shell("make test"), "toolu_1")  # 사용자가 중단해 끝을 알리지 못했다
        self.claude.send()
        self.claude.use(self.claude.shell("ls"))
        self.assert_silent(self.claude.finish())
        self.shop.add(ORDER, FEE)
        self.claude.send()
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        self.assert_silent(self.claude.finish())


class SeveralProjectsTest(SessionCase):
    def setUp(self) -> None:
        super().setUp()
        self.second = Shop(self.held / "second")
        self.claude = ClaudeCode(self.shop.directory, self.held, HOME=str(self.held))

    def test_edits_in_two_projects_are_each_checked_in_their_own(self) -> None:
        said = self.add_line(FEE)
        self.assertIn(f"`{self.shop.directory}`", said.context)
        said = self.add_line(DISCOUNT, shop=self.second)
        self.assertIn(f"`{self.second.directory}`", said.context)
        self.assertNotIn(f"`{self.shop.directory}`", said.context)
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "calc_fee", "calc_discount")
        self.assert_says(reason, "questions", str(self.shop.directory / ORDER), str(self.second.directory / ORDER))

    def test_a_project_reached_through_a_link_is_the_same_project(self) -> None:
        link = self.held / "link"
        link.symlink_to(self.shop.directory)
        claude = ClaudeCode(link, self.held)
        self.assert_silent(claude.use(claude.shell("ls")))
        said = self.add_line(FEE, claude=claude)
        self.assertEqual(said.context.count("  not_published"), 1)
        text = self.shop.read("app/app_main.py")
        claude.use(claude.write(link / "app/app_main.py", f"{HASH}\n{text}"))
        self.assertEqual(claude.finish().stop_reason.count("  not_published"), 2)

    def test_a_command_that_names_another_project_is_checked_there(self) -> None:
        spaced = Shop(self.held / "with space")
        for written in (f"'{spaced.directory}'", str(spaced.directory).replace(" ", "\\ ")):
            claude = ClaudeCode(self.shop.directory, self.held)
            said = claude.use(claude.shell(f"cd {written} && printf '{FEE}\\n' >> {USER}"))
            self.assertIn(f"`{spaced.directory}`", said.context)
            spaced.git("restore", ".")
        claude = ClaudeCode(self.shop.directory, self.held)  # 도구가 경로로 받은 값은 공백이 있어도 경로 하나다
        written = Call("mcp__files__write_all", {"files": [{"path": str(spaced.directory / USER), "lines": [FEE]}]},
                       lambda: spaced.add(USER, FEE))
        self.assertIn(f"`{spaced.directory}`", claude.use(written).context)
        for command in (f"cd {self.second.directory} && printf '{FEE}\\n' >> {USER}",
                        f'cd "$HOME/second" && printf \'{HASH}\\n\' >> {ORDER}',
                        f"printf '{HASH}\\n' >> ../second/app/app_main.py",
                        f"printf '{DISCOUNT}\\n' >> ~/second/{ORDER}"):
            with self.subTest(command=command):
                claude = ClaudeCode(self.shop.directory, self.held, HOME=str(self.held))  # 그 프로젝트를 처음 보는 세션
                said = claude.use(claude.shell(command))
                self.assertIn(f"`{self.second.directory}`", said.context)

    def test_a_place_that_cannot_be_read_hides_nothing(self) -> None:
        locked = self.held / "locked"
        locked.mkdir()
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o700)
        said = self.claude.use(self.claude.shell(f"ls {locked}; printf '{FEE}\\n' >> {ORDER}"))
        self.assert_says(said.context, "new_violations", "calc_fee")

    def test_a_worktree_that_claude_made_brings_nothing_new(self) -> None:
        self.shop.add(ORDER, FEE)
        self.shop.commit()
        self.wait_until_commits_are_in_the_past()
        linked = self.held / "linked"
        self.assert_silent(self.claude.use(self.claude.shell(f"git worktree add --quiet {linked}")))
        self.assert_silent(self.claude.finish())
        self.claude.send()
        text = (linked / "app/app_main.py").read_text(encoding="utf-8")
        said = self.claude.use(self.claude.write(linked / "app/app_main.py", f"{HASH}\n{text}"))
        self.assert_says(said.context, "new_violations", "hash_password")
        self.assertNotIn("calc_fee", said.context)

    def test_what_the_command_that_made_a_worktree_changed_there_is_this_sessions_work(self) -> None:
        self.shop.add(ORDER, FEE)
        self.shop.commit()
        self.wait_until_commits_are_in_the_past()
        linked = self.held / "linked"
        change = f"printf '{HASH}\\n' >> {linked}/app/app_main.py"
        self.assert_silent(self.claude.use(self.claude.shell(f"git worktree add --quiet {linked} && {change}")))
        reason = self.claude.finish().stop_reason
        # 바꾸기 전을 보지 못했으므로, 바꾼 파일에 있는 위반이 이번에 생긴 것인지는 알 수 없다.
        self.assert_says(reason, "old", "hash_password")
        self.assert_says(reason, "questions", "(`app/app_main.py`)")
        self.assertNotIn("calc_fee", reason)

    def test_a_worktree_inside_the_project_is_a_project_of_its_own(self) -> None:
        self.add_line(HASH, "app/app_main.py")
        self.claude.finish()
        self.claude.finish()
        self.claude.send()
        self.wait_until_commits_are_in_the_past()
        # 프로젝트 안에 파일이 많이 생기지만, 이 프로젝트에서 바꾼 것은 없다.
        self.assert_silent(self.claude.use(self.claude.shell("git worktree add --quiet .trees/fix")))
        self.assert_silent(self.claude.finish())
        self.claude.send()
        said = self.add_line(FEE, f".trees/fix/{ORDER}")
        self.assertIn(f"`{self.file('.trees/fix')}`", said.context)
        self.assert_says(said.context, "new_violations", "calc_fee")
        reason = self.claude.finish().stop_reason
        self.assert_says(reason, "left", "calc_fee")
        self.assertNotIn("hash_password", reason)
        inside = ClaudeCode(self.file(".trees/fix"), self.held)
        said = inside.use(inside.shell(f"printf '{DISCOUNT}\n' >> {USER}"))
        self.assert_says(said.context, "new_violations", "calc_discount")

    def test_a_command_in_a_project_is_checked_in_the_projects_inside_too(self) -> None:
        inner = Shop(self.file("tools/shop"), repository=False)
        self.shop.commit()
        script = self.held / "fix_all.sh"
        script.write_text(f"for name in $(git ls-files '*/order_service.py'); do printf '{FEE}\n' >> $name; done\n",
                          encoding="utf-8")
        said = self.claude.use(self.claude.shell(f"sh {script}"))
        self.assertIn(f"`{self.shop.directory}`", said.context)
        self.assertIn(f"`{inner.directory}`", said.context)

    def test_a_session_outside_every_project_is_checked_by_the_file(self) -> None:
        outside = self.held / "elsewhere"
        outside.mkdir()
        claude = ClaudeCode(outside, self.held)
        self.assert_says(self.add_line(FEE, claude=claude).context, "new_violations", "not_published")
        self.assert_silent(claude.use(claude.write(outside / "notes.txt", "x\n"), claude.shell("echo x > more.txt")))

    def test_a_command_at_the_top_of_a_repository_is_checked_in_the_projects_below(self) -> None:
        top = self.held / "packages"
        one, two = Shop(top / "one", repository=False), Shop(top / "two", repository=False)
        one.git("init", "--quiet", str(top))
        Shop.git(one, "-C", str(top), "add", "--all")
        Shop.git(one, "-C", str(top), "commit", "--quiet", "--message", "all")
        claude = ClaudeCode(top, self.held)
        script = top / "fix_all.sh"
        script.write_text(f"for name in */{ORDER}; do printf '{FEE}\\n' >> $name; done\n", encoding="utf-8")
        said = claude.use(claude.shell("ls .. && sh fix_all.sh"))
        self.assertIn(f"`{one.directory}`", said.context)
        self.assertIn(f"`{two.directory}`", said.context)


if __name__ == "__main__":
    unittest.main()
