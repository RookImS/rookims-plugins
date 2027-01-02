"""훅 진입점이 함께 쓰는 것: 입력을 읽고, 세션의 기록을 둘 곳을 정하고, 결과를 내보낸다.

입력과 출력의 형식은 https://code.claude.com/docs/en/hooks.md 가 정한다.
"""

from __future__ import annotations

import os
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

from project_files.edit_log import EditLog
from session_work.session_work import SessionWork
from typed_json.typed_json import from_json, to_json


@dataclass(frozen=True)
class ToolCall:
    """도구 호출 하나."""

    tool_name: str = ""
    tool_use_id: str = ""
    tool_input: dict[str, object] = field(default_factory=lambda: {})  # 도구마다 모양이 다르다
    tool_response: object = None


@dataclass(frozen=True)
class BackgroundTask:
    type: str = ""


@dataclass(frozen=True)
class HookInput(ToolCall):
    """훅 입력 가운데 쓰는 것. PreToolUse의 입력에는 호출 하나가 펼쳐져 있다."""

    hook_event_name: str = ""
    session_id: str = ""
    cwd: str = ""
    scratchpad_dir: str = ""
    prompt_id: str = ""
    agent_id: str = ""  # 하위 에이전트에서 실행될 때만 있다
    agent_type: str = ""  # 하위 에이전트의 종류. 에이전트를 골라 시작한 메인 세션에도 있다
    source: str = ""  # SessionStart
    reason: str = ""  # Interrupt
    tool_calls: list[ToolCall] = field(default_factory=lambda: [])  # PostToolBatch
    stop_hook_active: bool = False  # Stop
    background_tasks: list[BackgroundTask] = field(default_factory=lambda: [])  # Stop


@dataclass(frozen=True)
class HookOutput:
    """훅이 전할 메시지. 모두 비었으면 아무것도 내보내지 않는다."""

    context: str = ""  # Claude에게 덧붙여 알릴 메시지
    refusal: str = ""  # 도구를 실행하지 못하게 하고 Claude에게 보일 메시지(PreToolUse)
    stop_reason: str = ""  # 응답을 마치지 못하게 하고 Claude에게 보일 메시지
    message: str = ""  # 사용자에게 바로 보일 메시지


def record_directory(hook: HookInput) -> Path:
    """이 세션의 기록을 두는 디렉터리."""
    return Path(hook.scratchpad_dir or tempfile.gettempdir()) / f"boundary-check-{hook.session_id}"


def run_hook(answer: Callable[[HookInput, SessionWork], HookOutput]) -> None:
    """표준 입력의 훅 입력에 answer로 답한다. 실패하면 작업을 막지 않는 종료 코드로 끝나고 까닭을 표준 오류에 적는다."""
    try:
        hook = from_json(HookInput, sys.stdin.buffer.read().decode("utf-8"))  # 로캘의 인코딩과 상관없이 UTF-8로 온다
        own = record_directory(hook)
        # 모든 세션이 함께 보는 것은 Claude Code가 이 플러그인에 준 디렉터리에 둔다. 주지 않았으면 다른 세션의 편집을 가려내지 못한다.
        shared = Path(os.environ.get("CLAUDE_PLUGIN_DATA") or own)
        output = answer(hook, SessionWork(own, EditLog(shared, hook.session_id)))
        fields: dict[str, object] = {}
        if output.context:
            fields["hookSpecificOutput"] = {"hookEventName": hook.hook_event_name, "additionalContext": output.context}
        if output.refusal:
            fields["hookSpecificOutput"] = {"hookEventName": hook.hook_event_name, "permissionDecision": "deny",
                                            "permissionDecisionReason": output.refusal}
        if output.stop_reason:
            fields.update(decision="block", reason=output.stop_reason)
        if output.message:
            fields["systemMessage"] = output.message
        if fields:
            print(to_json(fields))
    except Exception as error:  # 어떤 까닭으로 실패하든 작업을 막지 않는다. 2로 끝나면 막게 된다
        print(f"boundary-check: {type(error).__name__}: {error}", file=sys.stderr)
        sys.exit(1)
