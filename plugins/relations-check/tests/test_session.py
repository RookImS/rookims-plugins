"""session.py의 테스트."""

from __future__ import annotations

import unittest

import support  # pyright: ignore[reportUnusedImport]  scripts/를 import 경로에 넣으므로 아래 import보다 먼저 둔다
from session import HookInput, State, parse_hook_input, parse_state


class SessionTest(unittest.TestCase):
    def test_hook_input_takes_the_values_it_uses(self) -> None:
        parsed = parse_hook_input({"session_id": "s1", "cwd": "/p", "stop_hook_active": True, "tool_use_id": "t1",
                                   "tool_input": {"file_path": "/p/a.md"}, "tool_response": {"type": "create"},
                                   "other": 1})
        self.assertEqual(parsed, HookInput(session_id="s1", cwd="/p", stop_hook_active=True, tool_use_id="t1",
                                           tool_file="/p/a.md", created=True))
        notebook = parse_hook_input({"tool_input": {"notebook_path": "/p/n.ipynb"}})
        self.assertEqual(notebook.tool_file, "/p/n.ipynb")
        self.assertEqual(parse_hook_input({"tool_input": {"path": "docs", "pattern": "x"}}).search_path, "docs")
        self.assertEqual(parse_hook_input({"tool_input": {"command": "cat a.md"}}).command, "cat a.md")

    def test_changed_files_of_another_shape_are_left_out(self) -> None:
        def changed(response: object) -> tuple[str, ...]:
            return parse_hook_input({"tool_response": response}).changed_files

        self.assertEqual(changed({"bashEditDiff": {"changedFiles": ["/p/a.md", "/p/b.md"], "files": []}}), ("/p/a.md", "/p/b.md"))
        shapes: list[object] = ["text", {}, {"bashEditDiff": None}, {"bashEditDiff": {"unavailable": True}},
                                {"bashEditDiff": {"changedFiles": "/p/a.md"}}, {"bashEditDiff": {"changedFiles": [{"path": "/p/a.md"}]}}]
        for response in shapes:
            self.assertEqual(changed(response), ())

    def test_absent_and_null_values_are_defaults(self) -> None:
        self.assertEqual(parse_hook_input({}), HookInput())
        self.assertEqual(parse_hook_input({"scratchpad_dir": None, "stop_hook_active": None,
                                           "tool_input": None}), HookInput())

    def test_hook_input_of_another_shape_is_refused(self) -> None:
        shapes: list[object] = [[], {"cwd": 1}, {"stop_hook_active": "yes"}, {"tool_input": []},
                                {"tool_input": {"file_path": 3}}]
        for data in shapes:
            with self.assertRaises(ValueError):
                parse_hook_input(data)

    def test_state_file_of_another_shape_is_not_read(self) -> None:
        self.assertEqual(parse_state({"warned": ["m"], "judged": ["n"], "passed": ["p"], "blocked": True}),
                         State(("m",), ("n",), ("p",), True))
        # 예전 형식의 상태 파일(started_at, edited, notified)도 쓰는 키만 읽는다.
        self.assertEqual(parse_state({"started_at": 5, "edited": ["/b"], "notified": ["/a"], "warned": ["m"]}),
                         State(("m",)))
        shapes: list[object] = [[], {"warned": "m"}, {"judged": [1]}, {"passed": "p"}, {"blocked": "yes"}]
        for data in shapes:
            self.assertIsNone(parse_state(data))
