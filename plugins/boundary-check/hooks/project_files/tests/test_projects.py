"""파일이나 디렉터리에서 프로젝트를 찾는지 확인한다."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from project_files.projects import is_project, project_of, projects_below
from project_files.tests.repository import commit, git, new_repository, write

SETTINGS = "boundary-check.toml"


class ProjectsTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve()

    def test_finds_the_closest_project_above_a_file(self) -> None:
        write(self.root, SETTINGS)
        write(self.root, f"tools/{SETTINGS}")
        self.assertEqual(project_of(self.root / "app/new/file.py"), self.root)
        self.assertEqual(project_of(self.root / "tools/a.py"), self.root / "tools")
        self.assertEqual(project_of(self.root), self.root)

    def test_finds_no_project_where_no_settings_are_above(self) -> None:
        write(self.root, f"tools/{SETTINGS}")
        self.assertIsNone(project_of(self.root / "app/file.py"))
        self.assertFalse(is_project(self.root))

    def test_finds_projects_below_that_git_tracks(self) -> None:
        new_repository(self.root)
        write(self.root, f"one/{SETTINGS}")
        write(self.root, f"deep/two/{SETTINGS}")
        commit(self.root)
        write(self.root, f"untracked/{SETTINGS}")
        self.assertEqual(sorted(projects_below([self.root])), [self.root / "deep/two", self.root / "one"])
        self.assertEqual(projects_below([self.root / "deep"]), [self.root / "deep/two"])

    def test_asks_each_repository_once_about_the_same_place(self) -> None:
        outer = new_repository(self.root / "outer")
        inner = new_repository(outer / "vendor/inner")
        for repository in (inner, outer):
            write(repository, f"one/{SETTINGS}")
            commit(repository)
        # 저장소 밖의 위쪽 디렉터리를 함께 물어도, 저장소마다 한 번씩 찾는다.
        places = [self.root, outer, outer / "one", inner, inner / "one"]
        self.assertEqual(projects_below(places), [outer / "one", inner / "one"])

    def test_leaves_out_projects_whose_settings_are_gone(self) -> None:
        new_repository(self.root)
        write(self.root, f"one/{SETTINGS}")
        commit(self.root)
        (self.root / "one" / SETTINGS).unlink()
        self.assertEqual(projects_below([self.root]), [])

    def test_finds_none_below_outside_a_repository(self) -> None:
        write(self.root, f"one/{SETTINGS}")
        self.assertEqual(projects_below([self.root]), [])

    def test_a_draft_is_no_project_even_inside_one(self) -> None:
        new_repository(self.root)
        write(self.root, SETTINGS)
        for name in ("boundary-check-draft", "boundary-check-draft/shop", "boundary-check-drafts/shop"):
            write(self.root, f"{name}/{SETTINGS}")
        commit(self.root)
        self.assertIsNone(project_of(self.root / "boundary-check-draft/app/file.py"))
        self.assertIsNone(project_of(self.root / "boundary-check-draft/shop/app/file.py"))
        kept = self.root / "boundary-check-drafts/shop"
        self.assertEqual(project_of(kept / "app/file.py"), kept)
        self.assertEqual(sorted(projects_below([self.root])), [self.root, kept])

    def test_gives_the_real_path_of_a_project_reached_through_a_link(self) -> None:
        write(self.root, f"one/{SETTINGS}")
        (self.root / "link").symlink_to(self.root / "one")
        self.assertEqual(project_of(self.root / "link/app/file.py"), self.root / "one")
        new_repository(self.root / "one")
        write(self.root, f"one/two/{SETTINGS}")
        commit(self.root / "one")
        self.assertEqual(projects_below([self.root / "link"]), [self.root / "one", self.root / "one/two"])

    def test_looks_below_from_a_linked_worktree(self) -> None:
        origin = new_repository(self.root / "origin")
        write(origin, f"one/{SETTINGS}")
        commit(origin)
        git(origin, "worktree", "add", "--quiet", str(self.root / "linked"))
        self.assertEqual(projects_below([self.root / "linked"]), [self.root / "linked/one"])
