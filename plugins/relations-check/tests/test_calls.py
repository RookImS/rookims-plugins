"""calls.py의 테스트."""

from __future__ import annotations

import os
import tempfile
import time
import unittest
from pathlib import Path

from support import write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from calls import (Change, Edit, Span, prune_ledger, read_ledger, record_call_end, record_call_start,
                   record_edit, record_shell_changes, scan_shell_changes, without_other_sessions)


class CallsTest(unittest.TestCase):
    def test_own_records_since_the_last_pass_and_other_sessions_edits(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp) / "ledger"
            record_call_start(ledger, "s1", "t0", 1.0)   # 이미 판단한 명령: 보지 않는다
            record_call_end(ledger, "s1", "t0", 2.0)
            record_call_start(ledger, "s1", "t1", 10.0)
            record_call_end(ledger, "s1", "t1", 12.0)
            record_call_start(ledger, "s1", "t2", 20.0)  # 끝이 없는 호출: 치지 않는다
            record_call_end(ledger, "s1", "t3", 30.0)    # 시작이 없는 호출: 치지 않는다
            record_call_start(ledger, "s1", "", 40.0)    # tool_use_id가 없으면 남기지 않는다
            record_edit(ledger, "s1", "e0", Edit("/p/old.md", 1.0, 2.0))  # 이미 판단한 edit
            record_edit(ledger, "s1", "late", Edit("/p/late.md", 1.0, 0.5))  # 시각은 이르지만 판단하지 않은 edit
            record_edit(ledger, "s1", "e1", Edit("/p/a.md", 5.0, 11.0))
            record_edit(ledger, "s1", "", Edit("/p/b.md", None, 13.0))
            record_edit(ledger, "s2", "e2", Edit("/p/c.md", 15.0, 15.5))
            record_edit(ledger, "s2", "e3", Edit("/p/d.md", None, 16.0))  # 수정 시각이 없으면 가릴 수 없다
            record_call_start(ledger, "s2", "t4", 10.0)                    # 다른 세션의 명령은 쓰지 않는다
            record_call_end(ledger, "s2", "t4", 12.0)
            record_shell_changes(ledger, "s1", "t1", [Edit("/p/e.md", 7.0, 12.0)])
            record_shell_changes(ledger, "s2", "t4", [Edit("/p/f.md", 8.0, 12.0)])  # 추정이라 다른 세션은 쓰지 않는다
            judged = frozenset({"s1.t0.start.json", "s1.t0.end.json", "s1.e0.edit.json"})
            found = read_ledger(ledger, "s1", judged)
            self.assertEqual(found.spans, (Span(10.0, 12.0),))
            self.assertEqual(sorted(edit.path for edit in found.edits), ["/p/a.md", "/p/b.md", "/p/e.md", "/p/late.md"])
            self.assertEqual(found.others, frozenset({("/p/c.md", 15.0)}))
            self.assertIn("s1.t1.start.json", found.used)
            self.assertNotIn("s1.t2.start.json", found.used)  # 짝이 없는 내역은 다음 판단을 위해 남긴다
            self.assertTrue(judged <= found.present)
            self.assertEqual(read_ledger(Path(tmp) / "missing", "s1", frozenset()).present, frozenset())

    def test_a_record_removed_while_reading_is_skipped(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp)
            record_call_start(ledger, "s1", "t1", 1.0)
            # 목록에는 있지만 읽을 때는 없는 파일: 다른 세션의 Stop 훅이 그사이 지운 경우와 같다
            (ledger / "s2.gone.edit.json").symlink_to(ledger / "nowhere.json")
            found = read_ledger(ledger, "s1", frozenset())
            self.assertEqual(found.others, frozenset())
            self.assertEqual(found.present, frozenset({"s1.t1.start.json"}))

    def test_shell_changes_use_the_later_time_and_leave_out_other_sessions(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, mtime in (("a.md", 100.0), ("c.md", 200.0)):
                write(root, name)
                os.utime(root / name, (mtime, mtime))  # 수정 시각은 옛 값이어도 상태 변경 시각은 지금이 된다
            now = time.time()
            found = scan_shell_changes(root, ["a.md", "c.md", "missing.md"], [Span(now - 60, now + 60)])
            self.assertEqual(found, [Change("a.md", 100.0), Change("c.md", 200.0)])
            self.assertEqual(scan_shell_changes(root, ["a.md"], [Span(0.0, 1.0)]), [])
            others = frozenset({(str(root / "c.md"), 200.0)})
            self.assertEqual(without_other_sessions(root, found, others), [Change("a.md", 100.0)])

    def test_pruning_removes_only_old_records(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            ledger = Path(tmp)
            record_call_start(ledger, "s1", "old", 1.0)
            record_call_start(ledger, "s1", "new", 2.0)
            os.utime(ledger / "s1.old.start.json", (1000.0, 1000.0))
            prune_ledger(ledger, before=time.time() - 60)
            self.assertEqual([p.name for p in ledger.glob("*.json")], ["s1.new.start.json"])

    def test_a_record_of_another_shape_is_refused(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            shapes = (("s1.t1.start.json", '{"at": "x"}'), ("s1.t1.other.json", "{}"), ("s1.t1.edit.json", "[]"),
                      ("s1.t1.shell.json", '{"files": {}}'),
                      ("s2.t1.edit.json", '{"path": 1, "mtime": null, "at": 1}'), ("loose.json", "{}"))
            for name, text in shapes:
                ledger = Path(tmp) / name
                write(ledger, name, text)
                with self.assertRaises(ValueError):
                    read_ledger(ledger, "s1", frozenset())
