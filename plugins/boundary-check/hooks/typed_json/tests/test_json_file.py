"""여러 프로세스가 함께 쓰는 파일이 어긋나지 않는지 확인한다."""

from __future__ import annotations

import tempfile
import threading
import time
import unittest
from dataclasses import dataclass
from pathlib import Path

from typed_json.json_file import locked, read_json_file, read_record, write_json_file


@dataclass(frozen=True)
class Count:
    number: int = 0


class JsonFileTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.path = Path(held.name) / "made/count.json"

    def test_changes_made_at_the_same_time_are_all_kept(self) -> None:
        # 잠금은 여는 파일마다 걸리므로, 스레드에서 따로 열어도 프로세스 여럿이 쓸 때와 같다.
        def add_one() -> None:
            for _ in range(5):
                with locked(self.path):
                    count = read_json_file(Count, self.path) or Count()
                    time.sleep(0.002)
                    write_json_file(self.path, Count(count.number + 1))
        threads = [threading.Thread(target=add_one) for _ in range(6)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(read_json_file(Count, self.path), Count(30))

    def test_leaves_only_the_file_and_its_lock(self) -> None:
        with locked(self.path):
            write_json_file(self.path, Count(1))
        self.assertEqual({path.name for path in self.path.parent.iterdir()}, {"count.json", "count.json.lock"})
        self.assertEqual(self.path.parent.stat().st_mode & 0o777, 0o700)

    def test_a_missing_file_has_no_value(self) -> None:
        self.assertIsNone(read_json_file(Count, self.path))

    def test_a_record_that_cannot_be_read_has_no_value(self) -> None:
        self.assertIsNone(read_record(Count, self.path))
        with locked(self.path):
            write_json_file(self.path, Count(3))
        self.assertEqual(read_record(Count, self.path), Count(3))
        for text in ("[]", '{"number":"3"}', "{", "\udcff"):
            self.path.write_text(text, encoding="utf-8", errors="surrogateescape")
            self.assertIsNone(read_record(Count, self.path), text)

    def test_keeps_file_names_that_are_not_utf_8(self) -> None:
        names = {b"caf\xe9.py".decode("utf-8", "surrogateescape"): "카페.py"}
        with locked(self.path):
            write_json_file(self.path, names)
        self.assertEqual(read_json_file(dict[str, str], self.path), names)
