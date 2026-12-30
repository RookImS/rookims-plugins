"""문구 파일을 읽는 messages.py와, 그 문구로 알림을 만드는 notices.py의 테스트."""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from support import write  # scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from asked import Asked
from links import Link, Pending, Tied, Unmatched
from messages import messages_dir, read_messages
from notices import (MAX_ITEMS, config_error_notice, edit_notice, new_files_notice, read_notice_text, shell_notice,
                     stop_reason, unopened_reason)


class MessagesTest(unittest.TestCase):
    def test_every_problem_in_a_messages_file_is_reported(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = write(Path(tmp), "m.json", json.dumps({"$comment": "c", "a": "x", "b": 1, "extra": "y"}))
            with self.assertRaises(ValueError) as caught:
                read_messages(path, ("a", "b", "c"))
            for fragment in ("unknown key 'extra'", "'b' must be a string", "missing 'c'"):
                self.assertIn(fragment, str(caught.exception))
            ok = write(Path(tmp), "ok.json", json.dumps({"$comment": "c", "a": "x"}))
            self.assertEqual(read_messages(ok, ("a",)), {"a": "x"})

    def test_every_notice_fills_its_placeholders(self) -> None:
        # 문구의 {이름}이 코드가 넘기는 값과 어긋나면 str.format이 KeyError를 낸다. 상한을 넘는 목록까지 넣어 모든 문구를 한 번씩 써 본다.
        text = read_notice_text(messages_dir())
        many = MAX_ITEMS + 1
        links = tuple(Link(f"`f{i}.md`", (f"f{i}.md",), "why", via) for via in ("must", "relation") for i in range(many))
        tied = Tied(Path("/r"), "a.md", links, tuple(f"m{i}.md" for i in range(many)))
        self.assertIn("`a.md` (under `/r`)", edit_notice(text, [tied]) or "")
        self.assertIn("- `a.md` (under `/r`)", shell_notice(text, [tied] * many) or "")
        reason = stop_reason(text, [Pending(Path("/r"), "c.md", links)] * many,
                             [("/r/docs/relations.json", Unmatched('relations["a.md"][0]', "gone.md"))] * many)
        self.assertIn('relations["a.md"][0] `gone.md` in `/r/docs/relations.json`', reason)
        again = unopened_reason(text, [Asked("/r", "c.md", "`f0.md`", "why", ("/r/f0.md",))] * many)
        self.assertIn("- `f0.md`, tied to `c.md` (under `/r`): why", again)
        self.assertIn("/r/docs/relations.json is invalid", config_error_notice(text, "/r/docs/relations.json", "x"))

    def test_new_files_are_grouped_by_root(self) -> None:
        text = read_notice_text(messages_dir())
        files = [(Path("/r/x"), "a.md"), (Path("/r"), "b.md"), (Path("/r/x"), "c.md")]
        self.assertIn("new files: `a.md`, `c.md` (under `/r/x`); `b.md` (under `/r`).", new_files_notice(text, files) or "")
        self.assertIsNone(new_files_notice(text, []))
