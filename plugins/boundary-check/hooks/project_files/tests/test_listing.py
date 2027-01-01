"""파일 목록에 무엇이 들어가고, 달라진 것을 빠짐없이 찾는지 확인한다."""

from __future__ import annotations

import os
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from project_files.listing import Changes, Listing, NotListed, file_state, list_files
from project_files.tests.repository import commit, git, new_repository, write

SETTINGS = "boundary-check.toml"


class ListFilesTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve() / "project"

    def names(self, project: Path) -> set[str]:
        return list_files(project).changes_from(Listing("")).names()

    def test_lists_tracked_and_new_files_but_not_ignored_ones(self) -> None:
        new_repository(self.root)
        write(self.root, ".gitignore", "*.log\nbuilt/\n")
        write(self.root, "app/a.py")
        write(self.root, "kept.log")
        git(self.root, "add", "--force", "kept.log")
        write(self.root, "app/new.py")
        write(self.root, "other.log")
        write(self.root, "built/x.py")
        self.assertEqual(self.names(self.root), {".gitignore", "app/a.py", "app/new.py", "kept.log"})

    def test_lists_only_the_project_when_it_is_part_of_a_repository(self) -> None:
        new_repository(self.root)
        write(self.root, "app/a.py")
        write(self.root, "b.py")
        commit(self.root)
        self.assertEqual(self.names(self.root / "app"), {"a.py"})

    def test_follows_ignore_patterns_outside_a_repository_too(self) -> None:
        write(self.root, ".gitignore", "built/\n")
        write(self.root, "a.py")
        write(self.root, "built/x.py")
        self.assertEqual(self.names(self.root), {".gitignore", "a.py"})

    def test_lists_files_of_repositories_inside(self) -> None:
        new_repository(self.root)
        write(self.root, "a.py")
        inner = new_repository(self.root / "vendor/inner")
        write(inner, "tracked.py")
        commit(inner)
        write(inner, "sub/new.py")
        self.assertEqual(self.names(self.root), {"a.py", "vendor/inner/tracked.py", "vendor/inner/sub/new.py"})
        git(self.root, "add", "--all")  # 이제 서브모듈처럼 디렉터리 하나로 관리된다
        self.assertEqual(self.names(self.root), {"a.py", "vendor/inner/tracked.py", "vendor/inner/sub/new.py"})

    def test_leaves_out_the_files_of_other_projects_inside(self) -> None:
        new_repository(self.root)
        for name in (SETTINGS, "a.py", f"tools/{SETTINGS}", "tools/b.py"):
            write(self.root, name)
        commit(self.root)
        git(self.root, "worktree", "add", "--quiet", "trees/fix")
        self.assertEqual(self.names(self.root), {SETTINGS, "a.py"})
        self.assertEqual(self.names(self.root / "tools"), {SETTINGS, "b.py"})
        self.assertEqual(self.names(self.root / "trees/fix"), {SETTINGS, "a.py"})
        (self.root / "tools" / SETTINGS).unlink()
        self.assertEqual(self.names(self.root), {SETTINGS, "a.py", "tools/b.py"})

    def test_lists_names_git_would_quote(self) -> None:
        new_repository(self.root)
        write(self.root, "가 나\n다.py")
        self.assertEqual(self.names(self.root), {"가 나\n다.py"})

    def test_asks_the_repository_of_the_project_even_when_another_is_set(self) -> None:
        new_repository(self.root)
        write(self.root, "a.py")
        other = new_repository(self.root.parent / "other")
        with mock.patch.dict(os.environ, {"GIT_DIR": str(other / ".git"), "GIT_WORK_TREE": str(other)}):
            self.assertEqual(self.names(self.root), {"a.py"})

    def test_says_when_git_cannot_answer(self) -> None:
        write(self.root, ".git", "gitdir: nowhere\n")
        with self.assertRaises(NotListed):
            list_files(self.root)


class ChangesTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = new_repository(Path(held.name).resolve())
        for name in ("same.py", "edited.py", "deleted.py", "moved.py", "rewritten.py"):
            write(self.root, name, f"# {name}\n")
        commit(self.root)

    def test_finds_every_kind_of_change(self) -> None:
        before = list_files(self.root)
        rewritten = self.root / "rewritten.py"
        kept = rewritten.stat()
        rewritten.write_text("# REWRITTEN.py\n"[:kept.st_size], encoding="utf-8")
        os.utime(rewritten, ns=(kept.st_atime_ns, kept.st_mtime_ns))  # 크기와 수정 시각이 그대로다
        write(self.root, "edited.py", "changed\n")
        (self.root / "deleted.py").unlink()
        (self.root / "moved.py").rename(self.root / "here.py")
        write(self.root, "created.py")
        changes = list_files(self.root).changes_from(before)
        self.assertEqual(set(changes.present), {"rewritten.py", "edited.py", "here.py", "created.py"})
        self.assertEqual(changes.absent, {"deleted.py", "moved.py"})
        self.assertEqual(changes.names(), {*changes.present, *changes.absent})

    def test_finds_nothing_when_only_git_changed(self) -> None:
        write(self.root, "created.py")
        before = list_files(self.root)
        git(self.root, "add", "--all")
        self.assertEqual(list_files(self.root).changes_from(before), Changes())

    def test_gives_the_state_of_the_file_as_it_is_now(self) -> None:
        changes = list_files(self.root).changes_from(Listing(""))
        self.assertEqual(changes.present["same.py"], file_state(str(self.root / "same.py")))
        self.assertIsNone(file_state(str(self.root / "gone.py")))

    def test_finds_what_changed_after_a_moment_without_an_earlier_listing(self) -> None:
        time.sleep(0.01)
        moment = time.time_ns()
        time.sleep(0.01)
        edited = write(self.root, "edited.py", "changed\n")
        os.utime(edited, (1, 1))  # 내려받은 파일처럼 수정 시각이 옛날이다
        self.assertEqual(set(list_files(self.root).changes_since(moment).present), {"edited.py"})
