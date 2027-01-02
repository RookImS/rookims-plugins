"""git이 다른 커밋에서 가져온 것과 이 세션이 만든 것을 가려내는지 확인한다."""

from __future__ import annotations

import subprocess
import tempfile
import time
import unittest
from pathlib import Path
from typing import Callable

from project_files.listing import Changes, list_files
from project_files.other_commits import commits_now, from_other_commits
from project_files.tests.repository import commit, git, new_repository, write

THEIRS = {"edited.py", "새 파일.py", "deleted.py", "moved.py", "here.py"}


class FromOtherCommitsTest(unittest.TestCase):
    """`theirs` 브랜치에서는 파일을 하나씩 고치고, 더하고, 지우고, 옮겼다. `main`에서 시작한다."""

    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.held = Path(held.name).resolve()
        self.root = new_repository(self.held / "project")
        for name in ("edited.py", "deleted.py", "moved.py", "same.py", "ours.py"):
            write(self.root, name, f"# {name}\n")
        commit(self.root)
        git(self.root, "switch", "--quiet", "--create", "theirs")
        write(self.root, "edited.py", "theirs\n")
        write(self.root, "새 파일.py")
        (self.root / "deleted.py").unlink()
        git(self.root, "mv", "moved.py", "here.py")
        commit(self.root)
        git(self.root, "switch", "--quiet", "main")
        self.wait()

    def wait(self) -> None:
        """git은 때를 초까지만 적으므로, 다음 초가 되어야 앞서 한 일인지 알 수 있다."""
        time.sleep(1.01 - time.time() % 1)

    def brought(self, work: Callable[[], object], project: Path) -> set[str]:
        """project에서 work를 한 뒤, 달라진 것 가운데 다른 커밋에서 온 것."""
        before, seen, since = list_files(project), commits_now(project), time.time_ns()
        work()
        return from_other_commits(project, list_files(project).changes_from(before), seen, since)

    def switch(self) -> None:
        git(self.root, "switch", "--quiet", "theirs")

    def test_files_of_another_branch_come_from_its_commits(self) -> None:
        self.assertEqual(self.brought(self.switch, self.root), THEIRS)

    def test_what_was_changed_besides_does_not(self) -> None:
        def work() -> None:
            self.switch()
            write(self.root, "edited.py", "ours\n")
            write(self.root, "deleted.py", "ours\n")  # 다른 커밋이 지운 것을 다시 만들었다
            write(self.root, "created.py")
            (self.root / "same.py").unlink()
            (self.root / "새 파일.py").unlink()
        self.assertEqual(self.brought(work, self.root), {"moved.py", "here.py"})

    def test_a_change_that_was_staged_does_not(self) -> None:
        def work() -> None:
            self.switch()
            write(self.root, "edited.py", "ours\n")
            git(self.root, "add", "--all")
        self.assertEqual(self.brought(work, self.root), THEIRS - {"edited.py"})

    def test_a_commit_made_meanwhile_does_not(self) -> None:
        def work() -> None:
            git(self.root, "merge", "--quiet", "--no-ff", "--no-edit", "theirs")
            write(self.root, "ours.py", "ours\n")
            git(self.root, "mv", "same.py", "other.py")
            commit(self.root)
        self.assertEqual(self.brought(work, self.root), THEIRS)

    def test_a_conflict_settled_in_a_merge_does_not(self) -> None:
        write(self.root, "edited.py", "ours\n")
        commit(self.root)
        self.wait()
        def work() -> None:
            git(self.root, "merge", "--quiet", "--no-commit", "-X", "ours", "theirs")
            write(self.root, "edited.py", "ours and theirs\n")
            commit(self.root)
        self.assertEqual(self.brought(work, self.root), THEIRS - {"edited.py"})

    def test_a_commit_that_is_being_brought_in_counts_while_a_conflict_stops_git(self) -> None:
        write(self.root, "edited.py", "ours\n")
        commit(self.root)
        git(self.root, "switch", "--quiet", "theirs")
        self.wait()
        commit(self.root)  # 가져올 커밋이 지금 있는 커밋보다 나중에 만든 것일 때가 많다
        git(self.root, "switch", "--quiet", "main")
        self.wait()
        brought = THEIRS - {"edited.py"}
        for begin, abort in (("merge", "merge"), ("cherry-pick", "cherry-pick")):
            with self.subTest(begin=begin):
                write(self.root, "ours.py", "not committed\n")
                def work(begin: str = begin) -> None:
                    git(self.root, "restore", "ours.py")
                    with self.assertRaises(subprocess.CalledProcessError):
                        git(self.root, begin, "theirs" if begin == "merge" else "theirs~1")
                    write(self.root, "created.py")
                self.assertEqual(self.brought(work, self.root), brought)
                (self.root / "created.py").unlink()
                before, seen, since = list_files(self.root), commits_now(self.root), time.time_ns()
                write(self.root, "edited.py", "both\n")  # 충돌을 푼다
                changes = list_files(self.root).changes_from(before)
                self.assertEqual(from_other_commits(self.root, changes, seen, since), set())
                git(self.root, abort, "--abort")

    def test_commits_that_a_rebase_made_again_are_not_new(self) -> None:
        write(self.root, "ours.py", "ours\n")
        (self.root / "same.py").unlink()
        commit(self.root)
        self.wait()
        # git이 ours.py를 다시 적었지만, 내용은 rebase하기 전의 커밋에 있던 것과 같다.
        rebase = self.brought(lambda: git(self.root, "rebase", "--quiet", "theirs"), self.root)
        self.assertEqual(rebase, {*THEIRS, "ours.py"})
        self.assertFalse((self.root / "same.py").exists())

    def test_the_commit_that_a_rebase_is_applying_counts_too(self) -> None:
        for text in ("first\n", "second\n"):  # 첫 커밋을 옮기다 edited.py에서 충돌해 멈추면, ours.py는 첫 커밋의 것이다
            write(self.root, "ours.py", text)
            write(self.root, "edited.py", text)
            commit(self.root)
        self.wait()
        def rebase() -> None:
            with self.assertRaises(subprocess.CalledProcessError):
                git(self.root, "rebase", "--quiet", "theirs")
        self.assertEqual(self.brought(rebase, self.root), {*THEIRS - {"edited.py"}, "ours.py"})

    def test_names_that_git_reads_otherwise_are_left_out(self) -> None:
        git(self.root, "switch", "--quiet", "theirs")
        for name in ('"quoted".py', "two\nlines.py"):
            write(self.root, name)
        for name, target in (("file.py", "edited.py"), ("directory.py", ".git"), ("nothing.py", "gone")):
            (self.root / name).symlink_to(target)
        write(self.root, "plain name.py")
        commit(self.root)
        git(self.root, "switch", "--quiet", "main")
        self.wait()
        self.assertEqual(self.brought(self.switch, self.root), {*THEIRS, "plain name.py"})

    def test_a_commit_that_is_gone_is_passed_over(self) -> None:
        before, since = list_files(self.root), time.time_ns()
        self.switch()
        changes = list_files(self.root).changes_from(before)
        present = THEIRS - {"deleted.py", "moved.py"}
        self.assertEqual(from_other_commits(self.root, changes, ["0" * 40], since), present)

    def test_a_file_that_cannot_be_read_anymore_counts_as_our_work(self) -> None:
        seen, since = commits_now(self.root), time.time_ns()
        self.switch()
        self.assertEqual(from_other_commits(self.root, Changes({"edited.py": "", "missing.py": ""}), seen, since), set())

    def test_a_repository_inside_is_asked_about_its_own_files(self) -> None:
        for project in (self.root, self.held / "plain"):  # 프로젝트가 저장소가 아니어도 된다
            with self.subTest(project=project.name):
                write(project, "libs/a.py")
                def work(project: Path = project) -> None:
                    git(self.root, "clone", "--quiet", "--branch", "theirs", str(self.root), str(project / "libs/copy"))
                    write(project, "libs/copy/ours.py", "ours\n")
                    write(project, "libs/a.py", "ours\n")
                self.assertEqual(self.brought(work, project),
                                 {"libs/copy/edited.py", "libs/copy/새 파일.py", "libs/copy/same.py", "libs/copy/here.py"})

    def test_going_back_to_the_commit_we_are_on_is_our_work(self) -> None:
        write(self.root, "edited.py", "the user corrected it\n")
        self.assertEqual(self.brought(lambda: git(self.root, "restore", "edited.py"), self.root), set())

    def test_a_new_clone_and_a_new_worktree_come_from_commits(self) -> None:
        for name, arguments in (("clone", ("clone", "--quiet", str(self.root))), ("linked", ("worktree", "add", "--quiet"))):
            with self.subTest(name=name):
                since, new = time.time_ns(), self.held / name
                git(self.root, *arguments, str(new))
                write(new, "ours.py", "ours\n")
                changes = list_files(new).changes_since(since)
                self.assertEqual(from_other_commits(new, changes, (), since),
                                 {"edited.py", "deleted.py", "moved.py", "same.py"})

    def test_paths_are_those_of_a_project_inside_the_repository(self) -> None:
        for name in ("a.py", "ours.py"):
            write(self.root, f"app/{name}")
        commit(self.root)
        git(self.root, "switch", "--quiet", "--create", "more")
        write(self.root, "app/a.py", "theirs\n")
        write(self.root, "edited.py", "theirs\n")
        commit(self.root)
        git(self.root, "switch", "--quiet", "main")
        self.wait()
        def work() -> None:
            git(self.root, "switch", "--quiet", "more")
            write(self.root, "app/ours.py", "ours\n")
            commit(self.root)
        self.assertEqual(self.brought(work, self.root / "app"), {"a.py"})

    def test_nothing_comes_from_commits_where_there_are_none(self) -> None:
        for name in ("plain", "empty"):
            with self.subTest(name=name):
                project = self.held / name
                write(project, "a.py")
                if name == "empty":
                    new_repository(project)
                self.assertEqual(self.brought(lambda: write(project, "b.py"), project), set())


if __name__ == "__main__":
    unittest.main()
