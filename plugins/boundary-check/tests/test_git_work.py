"""git이 파일을 바꿨을 때, 다른 커밋에서 온 것과 전부터 있던 것을 이 세션의 일로 보지 않는지 확인한다."""

from __future__ import annotations

import unittest

from claude_code import ClaudeCode
from session_case import FEE, HASH, ORDER, SessionCase

COMMIT = "git -c user.name=T -c user.email=t@example.com commit --quiet --all --message x"


class OtherCommitsTest(SessionCase):
    """`theirs` 브랜치의 커밋에는 위반이 하나 있다. 그 커밋에서 온 것은 이 세션이 한 일이 아니다."""

    def setUp(self) -> None:
        super().setUp()
        self.shop.git("branch", "--move", "main")
        self.shop.git("switch", "--quiet", "--create", "theirs")
        self.shop.add(ORDER, FEE)
        self.shop.write("app/order/new_order.py", "")
        self.shop.git("rm", "--quiet", "app/order/payment/gateway/retry_policy.py")
        self.shop.commit()
        self.shop.git("switch", "--quiet", "main")
        self.wait_until_commits_are_in_the_past()

    def test_another_branch_brings_nothing_new(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell("git switch --quiet theirs")))
        self.assert_silent(self.claude.finish())
        self.claude.send()
        self.assert_silent(self.add_line("import os"))
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "old", "calc_fee")
        self.assert_does_not_say(said.stop_reason, "left")

    def test_what_the_same_command_changed_besides_is_this_sessions_work(self) -> None:
        change = f"git merge --quiet --ff-only theirs && printf '{HASH}\\n' >> app/app_main.py"
        for command in (change, f"{change} && git -c user.name=T -c user.email=t@example.com commit --quiet --all --message x"):
            with self.subTest(command=command):
                claude = ClaudeCode(self.shop.directory, self.held)
                said = claude.use(claude.shell(command))
                self.assert_says(said.context, "new_violations", "hash_password")
                self.assertNotIn("calc_fee", said.context)
                reason = claude.finish().stop_reason
                self.assert_says(reason, "questions", "(`app/app_main.py`)")
                self.assertNotIn("calc_fee", reason)
                self.shop.git("switch", "--quiet", "--discard-changes", "--force-create", "main", "theirs~1")
                self.wait_until_commits_are_in_the_past()

    def test_a_merge_that_stops_at_a_conflict_brings_nothing_new(self) -> None:
        for branch in ("theirs", "main"):
            self.shop.git("switch", "--quiet", branch)
            self.shop.write("README.md", f"{branch}\n")
            self.shop.commit()
        self.wait_until_commits_are_in_the_past()
        for begin in ("git merge theirs", "git cherry-pick theirs~1 theirs"):
            with self.subTest(begin=begin):
                claude = ClaudeCode(self.shop.directory, self.held)
                self.assert_silent(claude.use(claude.shell(begin)))
                self.assertIn("<<<<", self.shop.read("README.md"))
                self.assert_silent(claude.use(claude.shell(f"echo both > README.md && git add --all && {COMMIT}")))
                self.assert_silent(claude.finish())
                self.shop.git("reset", "--quiet", "--hard", "main@{1}" if "merge" in begin else "main@{2}")
                self.wait_until_commits_are_in_the_past()

    def test_what_the_user_pulled_while_a_server_ran_is_not_doubtful(self) -> None:
        self.claude.use(self.claude.background_shell("npm run dev"))
        self.shop.git("merge", "--quiet", "--ff-only", "theirs")
        self.assert_silent(self.claude.use(self.claude.shell("ls")))

    def test_files_of_a_repository_cloned_inside_come_from_its_commits(self) -> None:
        self.assert_silent(self.claude.use(self.claude.shell("git clone --quiet . app/copy && rm app/copy/boundary-check.toml")))
        self.assert_silent(self.claude.finish())


class ComingBackTest(SessionCase):
    """git은 커밋하지 않은 변경이나 내 커밋을 잠시 치웠다가 되돌려 놓기도 한다."""

    def setUp(self) -> None:
        super().setUp()
        self.shop.git("branch", "--move", "main")

    def test_an_old_violation_that_comes_back_is_still_old(self) -> None:
        self.shop.add(ORDER, FEE)
        for command in ("ls", "git stash --quiet", "true", "git stash pop --quiet"):
            self.assert_silent(self.claude.use(self.claude.shell(command)))
        said = self.claude.finish()
        self.assert_says(said.stop_reason, "old", "calc_fee")
        self.assert_does_not_say(said.stop_reason, "left")

    def test_an_old_violation_that_a_rebase_applies_again_is_still_old(self) -> None:
        self.shop.git("switch", "--quiet", "--create", "mine")
        self.shop.write("README.md", "mine\n")
        self.shop.add(ORDER, FEE)
        self.shop.commit()
        self.shop.git("switch", "--quiet", "main")
        self.shop.write("README.md", "main\n")
        self.shop.commit()
        self.shop.git("switch", "--quiet", "mine")
        self.wait_until_commits_are_in_the_past()
        self.assert_silent(self.claude.use(self.claude.shell("git rebase main")))
        self.assertIn("<<<<", self.shop.read("README.md"))
        go_on = "git -c user.name=T -c user.email=t@example.com -c core.editor=true rebase --continue"
        self.assert_silent(self.claude.use(self.claude.shell(f"echo both > README.md && git add README.md && {go_on}")))
        self.assertIn("calc_fee", self.shop.read(ORDER))
        self.assert_silent(self.claude.finish())

    def test_commits_that_a_pull_applied_again_are_not_changes(self) -> None:
        self.shop.git("switch", "--quiet", "--create", "upstream")
        self.shop.add("app/user/user_profile.py", "import os")
        self.shop.commit()
        self.shop.git("switch", "--quiet", "main")
        self.shop.add(ORDER, FEE)
        self.shop.commit()
        self.wait_until_commits_are_in_the_past()
        pull = "git -c user.name=T -c user.email=t@example.com pull --quiet --rebase . upstream"
        self.assert_silent(self.claude.use(self.claude.shell(pull)))
        self.assertIn("import os", self.shop.read("app/user/user_profile.py"))
        self.assert_silent(self.claude.finish())

    def test_a_violation_of_this_session_is_not_forgotten_on_another_branch(self) -> None:
        self.add_line(FEE)
        self.claude.use(self.claude.shell(f"git switch --quiet --create mine && {COMMIT}"))
        self.claude.finish()
        self.claude.finish()
        self.wait_until_commits_are_in_the_past()
        for branch in ("main", "mine"):
            self.claude.send()
            self.assert_silent(self.claude.use(self.claude.shell(f"git switch --quiet {branch}")))
            self.assert_silent(self.claude.finish())
        self.claude.send()
        self.add_line("import os", "app/user/user_profile.py")
        self.assert_says(self.claude.finish().stop_reason, "left", "calc_fee")

    def test_undoing_what_the_user_had_corrected_is_this_sessions_work(self) -> None:
        self.shop.add(ORDER, FEE)
        self.shop.commit()
        self.wait_until_commits_are_in_the_past()
        self.shop.replace(ORDER, f"{FEE}\n", "")
        self.assert_silent(self.claude.use(self.claude.shell("ls")))
        said = self.claude.use(self.claude.shell("git restore ."))
        self.assert_says(said.context, "new_violations", "calc_fee")


if __name__ == "__main__":
    unittest.main()
