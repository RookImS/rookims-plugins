"""hooks.json이 맞는 도구에서 훅을 부르고, 훅이 실패해도 작업을 막지 않는지 확인한다."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import unittest
from pathlib import Path

from claude_code import Call, ClaudeCode
from plugin import PLUGIN
from session_case import ORDER, SessionCase

HOOKS = json.loads((PLUGIN / "hooks/hooks.json").read_text(encoding="utf-8"))["hooks"]


class HookSettingsTest(SessionCase):
    def starts(self, tool: str) -> bool:
        """도구를 부르기 전에 훅이 실행되어 기록을 남기는지."""
        claude = ClaudeCode(self.shop.directory, self.held)
        said = claude.start(Call(tool, {}, lambda: ""), "toolu_1")
        self.assertEqual(said.failures, [])
        return any(claude.scratchpad.rglob("session.json"))

    def test_runs_before_every_tool_that_may_change_files(self) -> None:
        for tool in ("Edit", "Write", "NotebookEdit", "Bash", "PowerShell", "Monitor", "EnterWorktree",
                     "mcp__files__write_file", "ReadWrite", "NewTool"):
            self.assertTrue(self.starts(tool), tool)

    def test_does_not_run_before_tools_that_change_nothing_or_wait_for_others(self) -> None:
        for tool in ("Read", "Grep", "Glob", "AskUserQuestion", "Agent", "WebFetch"):
            self.assertFalse(self.starts(tool), tool)

    def test_a_hook_that_fails_does_not_block(self) -> None:
        broken = self.held / "moved"  # 훅 스크립트의 자리가 바뀐 채 세션이 이어질 때
        claude = ClaudeCode(self.shop.directory, self.held, CLAUDE_PLUGIN_ROOT=str(broken))
        said = claude.begin()
        said.add(claude.use(claude.edit(self.file(ORDER), "from app", "import os\nfrom app")))
        for end in (claude.finish, claude.interrupt, claude.fail):
            said.add(end())
        self.assertEqual((said.context, said.refusal, said.stop_reason, said.message), ("", "", "", ""))
        self.assertIn("import os", self.shop.read(ORDER))
        self.assertEqual(len(said.failures), 6)
        for failure in said.failures:
            self.assertTrue(failure.startswith("exit 1:"), failure)

    def test_runs_however_a_session_starts(self) -> None:
        for source in ("startup", "resume", "clear", "compact", "fork"):
            claude = ClaudeCode(self.shop.directory, self.held)
            self.assertTrue(claude.begin(source).context, source)

    def test_keeps_its_record_elsewhere_when_the_session_has_no_scratchpad(self) -> None:
        hook = {"session_id": "s1", "cwd": str(self.shop.directory), "hook_event_name": "PreToolUse", "tool_name": "Bash",
                "tool_use_id": "toolu_1", "tool_input": {"command": "ls"}}
        subprocess.run([sys.executable, str(PLUGIN / "hooks/before_call.py")], input=json.dumps(hook), encoding="utf-8",
                       env={**os.environ, "TMPDIR": str(self.held)}, check=True)
        self.assertTrue((self.held / "boundary-check-s1/session.json").is_file())

    def test_input_that_cannot_be_read_does_not_block(self) -> None:
        for event in HOOKS:
            for hook in HOOKS[event][0]["hooks"]:
                command = hook["command"].replace("${CLAUDE_PLUGIN_ROOT}", str(PLUGIN))
                for text in ("", "[]", '{"session_id": 1}'):
                    done = subprocess.run(["sh", "-c", command], input=text, capture_output=True, encoding="utf-8",
                                          cwd=Path("/"), check=False)
                    self.assertEqual((done.returncode, done.stdout), (1, ""), (event, text))
                    self.assertIn("boundary-check: ", done.stderr)


if __name__ == "__main__":
    unittest.main()
