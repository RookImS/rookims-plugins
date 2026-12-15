"""훅 사이에 공유하는 세션 상태와 훅 입출력.

상태 파일은 세션마다 하나이고 훅 입력의 `scratchpad_dir` 아래에 둔다. 없으면 임시 디렉터리 아래
세션 id 이름으로 둔다. 상태가 무엇을 담는지는 README.ko.md '훅'이 정한다.
"""

from __future__ import annotations

import json
import os
import sys
import tempfile
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Literal

from json_values import json_object, string_tuple

MIN_PYTHON = (3, 9)  # 표준 라이브러리만 쓰고 3.9 문법 안에서 쓴다. 이보다 낮으면 훅은 아무것도 하지 않는다.
STATE_NAME = "relations-check-state.json"


@dataclass(frozen=True)
class State:
    started_at: float
    edited: tuple[str, ...] = ()    # Claude가 Edit·Write로 고친 파일(절대 경로)
    notified: tuple[str, ...] = ()  # 고친 직후 안내를 이미 낸 파일(절대 경로)
    warned: tuple[str, ...] = ()    # 응답을 마칠 때 이미 알린 묶음의 서명


StateList = Literal["edited", "notified", "warned"]


@dataclass(frozen=True)
class HookInput:
    """훅 입력 JSON 가운데 이 플러그인이 쓰는 값. 입력에 없거나 null인 값은 빈 문자열이나 False다."""

    session_id: str = ""
    cwd: str = ""
    scratchpad_dir: str = ""
    stop_hook_active: bool = False
    edited_file: str = ""  # tool_input의 file_path(Edit·Write·MultiEdit)나 notebook_path(NotebookEdit)


def python_ok() -> bool:
    return sys.version_info[:2] >= MIN_PYTHON


def _text(fields: dict[str, object], key: str) -> str:
    """fields[key]의 문자열. 없거나 null이면 빈 문자열, 다른 형식이면 ValueError."""
    value = fields.get(key)
    if value is None:
        return ""
    if not isinstance(value, str):
        raise ValueError(f"hook input {key} must be a string")
    return value


def parse_hook_input(data: object) -> HookInput:
    """훅 입력 JSON에서 쓰는 값을 꺼낸다. 없거나 null인 값은 기본값으로 둔다.

    입력이 객체가 아니거나 쓰는 값의 형식이 다르면 ValueError.
    """
    fields = json_object(data)
    if fields is None:
        raise ValueError("hook input must be a JSON object")
    raw_tool_input = fields.get("tool_input")
    tool_input = {} if raw_tool_input is None else json_object(raw_tool_input)
    if tool_input is None:
        raise ValueError("hook input tool_input must be an object")
    active = fields.get("stop_hook_active")
    if not isinstance(active, (bool, type(None))):
        raise ValueError("hook input stop_hook_active must be true or false")
    return HookInput(_text(fields, "session_id"), _text(fields, "cwd"), _text(fields, "scratchpad_dir"),
                     bool(active), _text(tool_input, "file_path") or _text(tool_input, "notebook_path"))


def read_hook_input() -> HookInput:
    """표준 입력의 훅 JSON을 읽는다. JSON이 아니거나 형식이 다르면 ValueError."""
    return parse_hook_input(json.load(sys.stdin))


def state_path(hook_input: HookInput) -> Path:
    directory = hook_input.scratchpad_dir
    if not directory:
        session = (hook_input.session_id or "unknown").replace("/", "-")
        directory = os.path.join(tempfile.gettempdir(), "relations-check", session)
    return Path(directory) / STATE_NAME


def parse_state(data: object) -> State | None:
    """상태 파일의 내용을 State로 만든다. 형식이 다르면 None."""
    fields = json_object(data)
    if fields is None:
        return None
    started_at = fields.get("started_at")
    edited, notified, warned = (string_tuple(fields.get(key, [])) for key in ("edited", "notified", "warned"))
    if not isinstance(started_at, (int, float)) or isinstance(started_at, bool):
        return None
    if edited is None or notified is None or warned is None:
        return None
    return State(float(started_at), edited, notified, warned)


def read_state(path: Path, now: float) -> State:
    """상태 파일을 읽는다. 없거나 깨졌으면 지금 시작한 상태를 돌려준다."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return State(started_at=now)
    return parse_state(data) or State(started_at=now)


def write_state(path: Path, state: State) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    data = asdict(state)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")


def with_item(state: State, field: StateList, item: str) -> State:
    """state의 field 목록에 item을 더한 새 상태. 이미 있으면 그대로 돌려준다."""
    current: tuple[str, ...] = getattr(state, field)
    return state if item in current else replace(state, **{field: current + (item,)})


def edited_path(hook_input: HookInput) -> Path | None:
    """고친 파일의 절대 경로. 도구 입력에 파일 경로가 없으면 None."""
    return Path(hook_input.edited_file).resolve() if hook_input.edited_file else None


def emit(payload: dict[str, object]) -> None:
    print(json.dumps(payload, ensure_ascii=False))
