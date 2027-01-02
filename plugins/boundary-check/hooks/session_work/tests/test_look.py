"""검사기의 답이 차례로 바뀔 때, 무엇을 새것으로 알리고 무엇을 기억하는지 확인한다. 검사기와 git 대신 정해 둔 답을 쓴다."""

from __future__ import annotations

import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from typing import Optional
from unittest import mock

from checker_answers.checker import Answer
from checker_answers.finding import Finding
from project_files.edit_log import EditLog
from project_files.listing import Listing
from session_work.look import Cause, look_again
from session_work.record import ProjectRecord
from session_work.report import Report

USE = Finding("violation", "a.py", 3, "not_published", "3.1", "Uses `pay` in `b.py`.", "Connect the two.")
OTHER_USE = replace(USE, file="c.py")
BROKEN = Finding("violation", "_interface.toml", 1, "toml_invalid", "2.2", "Cannot be read.", "Correct it.")


class LookAgainTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.project = Path(held.name)
        self.record = ProjectRecord("", 0, [], before_known=True)
        self.times = 0

    def look(self, *found: Finding, cause: Optional[Cause] = "own", complete: bool = True) -> list[Finding]:
        """파일 하나가 달라졌고 검사기가 found를 찾았을 때, 새것으로 알린 것."""
        self.times += 1
        report = Report()
        with mock.patch("session_work.look.list_files", return_value=Listing(f"a.py\0{self.times}")), \
                mock.patch("session_work.look.check", return_value=Answer(list(found), complete)), \
                mock.patch("session_work.look.commits_now", return_value=[]):
            look_again(self.project, self.record, cause, EditLog(self.project, "s1"), report)
        return [finding for new in report.new for finding in new.findings]

    def test_what_this_session_caused_is_new_each_time_it_comes_back(self) -> None:
        for _ in range(2):
            self.assertEqual(self.look(USE), [USE])
            self.assertEqual(self.look(USE), [])
            self.assertEqual(self.record.own.violations, [USE])
            self.assertEqual(self.look(), [])
            self.assertEqual(self.record.own.violations, [])

    def test_it_is_still_this_sessions_work_when_something_else_brings_it_back(self) -> None:
        self.look(USE)
        self.look()
        self.assertEqual(self.look(USE, cause=None), [])
        self.assertEqual((self.record.left.violations, self.record.old), ([USE], []))

    def test_one_that_came_back_does_not_stand_for_another(self) -> None:
        self.look(USE)
        self.look()
        self.look(USE)
        self.assertEqual(self.look(USE, USE, cause=None), [])
        self.assertEqual((self.record.left.violations, self.record.old), ([], [USE]))

    def test_what_was_there_before_never_becomes_new(self) -> None:
        self.assertEqual(self.look(USE, cause=None), [])
        self.assertEqual(self.record.old, [USE])
        self.look()
        self.assertEqual(self.record.old, [])
        moved = replace(USE, line=9)
        self.assertEqual(self.look(moved), [])
        self.assertEqual((self.record.old, self.record.own.violations), ([moved], []))

    def test_an_answer_about_a_part_takes_nothing_away(self) -> None:
        self.look(OTHER_USE, cause=None)
        self.look(USE, OTHER_USE)
        self.assertEqual(self.look(BROKEN, complete=False), [BROKEN])
        self.assertEqual((self.record.own.violations, self.record.old), ([USE, BROKEN], [OTHER_USE]))
        self.assertEqual(self.look(USE, OTHER_USE), [])
        self.assertEqual((self.record.own.violations, self.record.old), ([USE], [OTHER_USE]))
        # USE는 없어진 적이 없으므로, 같은 것이 하나 더 나타나면 처음 보는 것이다.
        self.look(USE, USE, OTHER_USE, cause=None)
        self.assertEqual((self.record.left.violations, self.record.old), ([], [OTHER_USE, USE]))

    def test_what_a_background_command_may_have_caused_is_followed_too(self) -> None:
        self.assertEqual(self.look(USE, cause="background"), [USE])
        self.assertEqual(self.look(USE), [])
        self.assertEqual(self.record.background.violations, [USE])
        self.look()
        self.assertEqual(self.record.background.violations, [])


if __name__ == "__main__":
    unittest.main()
