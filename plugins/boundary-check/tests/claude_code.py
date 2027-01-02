"""모의 세션: Claude Code가 훅을 부르는 차례와 입력을 시뮬레이션한다.

hooks.json에 적힌 명령을 그대로 셸에서 실행하므로, 설정이나 경로가 틀려도 여기에서 드러난다. 입력의 모양과 부르는 차례는
https://code.claude.com/docs/en/hooks.md 를 따른다. 문서에 없는 것은 실제 세션에서만 확인할 수 있다.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import uuid
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Callable

from plugin import PLUGIN


@dataclass
class Call:
    """도구 호출 하나와, 그 도구가 실제로 하는 일."""

    tool_name: str
    tool_input: dict[str, object]
    work: Callable[[], object]  # 돌려주는 것은 도구의 결과다


@dataclass
class Said:
    """한 이벤트에서 훅들이 전한 메시지."""

    context: str = ""  # Claude에게 덧붙여 알린 메시지
    stop_reason: str = ""  # 응답을 마치지 못하게 하며 보인 메시지
    message: str = ""  # 사용자에게 바로 보인 메시지
    failures: list[str] = field(default_factory=lambda: [])  # 실패한 훅의 표준 오류

    def add(self, other: Said) -> None:
        self.context += other.context
        self.stop_reason += other.stop_reason
        self.message += other.message
        self.failures += other.failures


class ClaudeCode:
    """세션 하나. held는 세션이 임시로 쓰는 것을 두는 디렉터리이고, 세션끼리 함께 쓴다."""

    def __init__(self, cwd: Path, held: Path, **environment: str) -> None:
        self.cwd: Path = cwd
        self.session: str = str(uuid.uuid4())
        self.prompt: str = str(uuid.uuid4())
        self.continued: bool = False  # 어느 훅이 멈춰 이어진 응답인지
        self.background: list[dict[str, object]] = []  # 실행 중인 백그라운드 작업
        self.scratchpad: Path = held / self.session / "scratchpad"
        self.scratchpad.mkdir(parents=True)
        for name in ("tmp", "bin"):
            (held / name).mkdir(exist_ok=True)
        python = held / "bin" / "python3"  # 훅도 테스트를 실행하는 Python으로 실행한다
        if not python.exists():
            python.symlink_to(sys.executable)
        self._environment: dict[str, str] = {
            **os.environ, "PATH": f"{python.parent}:{os.environ['PATH']}", "TMPDIR": str(held / "tmp"),
            "CLAUDE_PLUGIN_ROOT": str(PLUGIN), "CLAUDE_PLUGIN_DATA": str(held / "data"), "CLAUDE_PROJECT_DIR": str(cwd),
            **environment}

    def send(self) -> None:
        """사용자가 새 메시지를 보낸다."""
        self.prompt = str(uuid.uuid4())
        self.continued = False

    def use(self, *calls: Call, agent: str = "", together: bool = False) -> Said:
        """도구를 한꺼번에 부른다. together가 참이면 모두 시작한 뒤에 실행하고, 거짓이면 하나씩 차례로 한다."""
        said, finished = Said(), list[dict[str, object]]()
        named = [(call, f"toolu_{uuid.uuid4().hex}") for call in calls]
        for call, use_id in named if together else []:
            said.add(self.start(call, use_id, agent))
        for call, use_id in named:
            if not together:
                said.add(self.start(call, use_id, agent))
            finished.append(_ended(call, use_id, call.work()))
        said.add(self._end_all(finished, agent))
        return said

    def start(self, call: Call, use_id: str, agent: str = "") -> Said:
        """도구를 실행하기 전의 훅만 실행한다."""
        return self._event("PreToolUse", call.tool_name, agent, tool_name=call.tool_name, tool_input=call.tool_input,
                           tool_use_id=use_id)

    def end(self, call: Call, use_id: str, agent: str = "") -> Said:
        """start로 시작한 도구 하나가 끝난 뒤의 훅만 실행한다. 도구가 그사이에 한 일은 테스트가 따로 한다."""
        return self._end_all([_ended(call, use_id, "ok")], agent)

    def finish(self) -> Said:
        """응답을 마치려 한다. 멈추면 다음에 부를 때는 이어진 응답이다."""
        said = self._event("Stop", "", "", stop_hook_active=self.continued, last_assistant_message="Done.",
                           background_tasks=self.background, session_crons=[])
        self.continued = bool(said.stop_reason)
        return said

    def interrupt(self) -> Said:
        """사용자가 응답을 중단하거나 도구를 거절한다. 실행 중이던 도구는 끝난 것을 알리지 못한다."""
        return self._event("Interrupt", "user", "", source="user", reason="stop", via="terminal")

    def fail(self) -> Said:
        """API 오류로 응답이 끝난다."""
        return self._event("StopFailure", "rate_limit", "", error="rate_limit")

    def edit(self, file: Path, old: str, new: str) -> Call:
        def work() -> str:
            text = file.read_text(encoding="utf-8")
            assert old in text, f"{old!r} is not in {file}"
            file.write_text(text.replace(old, new, 1), encoding="utf-8")
            return f"The file {file} has been updated successfully."
        return Call("Edit", {"file_path": str(file), "old_string": old, "new_string": new}, work)

    def write(self, file: Path, text: str) -> Call:
        def work() -> str:
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(text, encoding="utf-8")
            return f"File created successfully at: {file}"
        return Call("Write", {"file_path": str(file), "content": text}, work)

    def shell(self, command: str) -> Call:
        def work() -> str:
            done = subprocess.run(["sh", "-c", command], cwd=self.cwd, env=self._environment, capture_output=True,
                                  encoding="utf-8", check=False)
            return done.stdout + done.stderr
        return Call("Bash", {"command": command, "description": "Run a command"}, work)

    def background_shell(self, command: str) -> Call:
        """백그라운드에서 실행하는 명령. 실제로 하는 일은 테스트가 따로 한다."""
        def work() -> str:
            self.background.append({"id": "b1", "type": "shell", "status": "running", "description": command,
                                    "command": command})
            return "Command running in background with ID: b1. Output is being written to: b1.output."
        return Call("Bash", {"command": command, "run_in_background": True}, work)

    def _end_all(self, finished: list[dict[str, object]], agent: str) -> Said:
        return self._event("PostToolBatch", "", agent, tool_calls=finished)

    def _event(self, event: str, matched: str, agent: str, **fields: object) -> Said:
        """event에 건 훅들을 실행한다. matched는 matcher와 비교할 값이다."""
        common = {"session_id": self.session, "transcript_path": str(self.scratchpad.parent / "transcript.jsonl"),
                  "cwd": str(self.cwd), "scratchpad_dir": str(self.scratchpad), "permission_mode": "default",
                  "prompt_id": self.prompt, "hook_event_name": event}
        if agent:
            common.update(agent_id=agent, agent_type="general-purpose")
        said = Said()
        for group in _read_hooks().get(event, []):
            if _matches(group.get("matcher", ""), matched):
                for hook in group["hooks"]:
                    said.add(self._run(hook, event, json.dumps({**common, **fields}, ensure_ascii=False)))
        return said

    def _run(self, hook: dict[str, Any], event: str, hook_input: str) -> Said:
        command = hook["command"].replace("${CLAUDE_PLUGIN_ROOT}", self._environment["CLAUDE_PLUGIN_ROOT"])
        done = subprocess.run(["sh", "-c", command], input=hook_input, cwd=self.cwd, env=self._environment,
                              capture_output=True, encoding="utf-8", timeout=hook["timeout"], check=False)
        if done.returncode != 0:
            return Said(failures=[f"exit {done.returncode}: {done.stderr}"])
        output: dict[str, Any] = json.loads(done.stdout) if done.stdout.strip() else {}
        specific: dict[str, str] = output.get("hookSpecificOutput", {"hookEventName": event})
        assert specific["hookEventName"] == event, "Claude Code rejects the output of another event"
        said = Said(specific.get("additionalContext", ""),
                    output.get("reason", "") if output.get("decision") == "block" else "", output.get("systemMessage", ""))
        for text in (said.context, said.stop_reason, said.message):
            assert len(text) <= 10_000, "Claude Code cuts longer texts off"
        return said


def _ended(call: Call, use_id: str, response: object) -> dict[str, object]:
    return {"tool_name": call.tool_name, "tool_input": call.tool_input, "tool_use_id": use_id, "tool_response": response}


def _read_hooks() -> dict[str, list[dict[str, Any]]]:
    return json.loads((PLUGIN / "hooks" / "hooks.json").read_text(encoding="utf-8"))["hooks"]


def _matches(matcher: str, tool: str) -> bool:
    """matcher가 도구의 이름에 맞는지. 이름만 나열한 것이면 그대로 비교하고, 그 밖의 문자가 있으면 정규 표현식이다."""
    if matcher in ("", "*"):
        return True
    if re.fullmatch(r"[\w\-, |]+", matcher):
        return tool in re.split(r"[|,]\s*", matcher)
    return re.search(matcher, tool) is not None
