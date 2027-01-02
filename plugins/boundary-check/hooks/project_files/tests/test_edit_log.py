"""다른 세션이 고친 파일을 이 세션이 고친 것과 가려내는지 확인한다."""

from __future__ import annotations

import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

from project_files.edit_log import KEPT_SECONDS, EditLog
from project_files.listing import file_state
from project_files.tests.repository import write


class EditLogTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve()
        self.ours = EditLog(self.root / "shared", "this session")
        self.theirs = EditLog(self.root / "shared", "another session")

    def made_elsewhere(self, *files: Path) -> set[str]:
        states = {str(file): file_state(str(file)) for file in files}
        return self.ours.made_elsewhere({file: state for file, state in states.items() if state is not None})

    def test_tells_files_another_session_edited(self) -> None:
        a, b, c = (write(self.root, name, name) for name in ("a.py", "b.py", "c.py"))
        self.assertEqual(self.made_elsewhere(a, b, c), set())
        self.theirs.record([a], since=0)
        self.ours.record([b], since=0)
        self.assertEqual(self.made_elsewhere(a, b, c), {str(a)})

    def test_tells_a_file_that_they_edited_through_a_link(self) -> None:
        a = write(self.root, "real/a.py")
        (self.root / "link").symlink_to(self.root / "real")
        self.theirs.record([self.root / "link/a.py"], since=0)
        self.assertEqual(self.made_elsewhere(a), {str(a)})

    def test_a_file_changed_again_after_their_edit_is_not_theirs(self) -> None:
        a = write(self.root, "a.py", "theirs\n")
        self.theirs.record([a], since=0)
        write(self.root, "a.py", "changed again\n")
        self.assertEqual(self.made_elsewhere(a), set())

    def test_a_file_that_did_not_change_since_their_call_started_is_not_theirs(self) -> None:
        a = write(self.root, "a.py")
        self.theirs.record([a], since=time.time_ns() + 1)
        self.assertEqual(self.made_elsewhere(a), set())

    def test_a_log_that_cannot_be_read_is_started_over(self) -> None:
        a = write(self.root, "a.py")
        write(self.root, "shared/edits.json", '{"files":[]}')
        self.assertEqual(self.made_elsewhere(a), set())
        self.theirs.record([a], since=0)
        self.assertEqual(self.made_elsewhere(a), {str(a)})

    def test_keeps_recent_edits_and_drops_old_ones(self) -> None:
        a, b = write(self.root, "a.py", "a\n"), write(self.root, "b.py", "b\n")
        with mock.patch("project_files.edit_log.time.time", return_value=time.time() - KEPT_SECONDS - 1):
            self.theirs.record([a], since=0)
        self.assertEqual(self.made_elsewhere(a, b), {str(a)})
        self.theirs.record([b, self.root / "gone.py"], since=0)
        self.assertEqual(self.made_elsewhere(a, b), {str(b)})
