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

MIN_PYTHON = (3, 9)  # 표준 라이브러리만 쓰고 3.9 문법 안에서 쓴다. 이보다 낮으면 훅은 아무것도 하지 않는다.
STATE_NAME = "relations-check-state.json"


@dataclass(frozen=True)
class State:
    started_at: float
    edited: tuple[str, ...] = ()    # Claude가 Edit·Write로 고친 파일(절대 경로)
    notified: tuple[str, ...] = ()  # 고친 직후 안내를 이미 낸 파일(절대 경로)
    warned: tuple[str, ...] = ()    # 응답을 마칠 때 이미 알린 묶음의 서명


def python_ok() -> bool:
    return sys.version_info[:2] >= MIN_PYTHON


def read_hook_input() -> dict:
    """표준 입력의 훅 JSON을 읽는다. 비었거나 JSON이 아니면 빈 dict."""
    try:
        data = json.load(sys.stdin)
    except (json.JSONDecodeError, ValueError):
        return {}
    return data if isinstance(data, dict) else {}


def state_path(hook_input: dict) -> Path:
    directory = hook_input.get("scratchpad_dir")
    if not directory:
        session = str(hook_input.get("session_id") or "unknown").replace("/", "-")
        directory = os.path.join(tempfile.gettempdir(), "relations-check", session)
    return Path(directory) / STATE_NAME


def read_state(path: Path, now: float) -> State:
    """상태 파일을 읽는다. 없거나 깨졌으면 지금 시작한 상태를 돌려준다."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return State(float(data["started_at"]), tuple(data.get("edited", ())),
                     tuple(data.get("notified", ())), tuple(data.get("warned", ())))
    except (OSError, ValueError, KeyError, TypeError):
        return State(started_at=now)


def write_state(path: Path, state: State) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    data = asdict(state)
    path.write_text(json.dumps(data, ensure_ascii=False, indent=1), encoding="utf-8")


def with_item(state: State, field: str, item: str) -> State:
    """state의 field 목록에 item을 더한 새 상태. 이미 있으면 그대로 돌려준다."""
    current = getattr(state, field)
    return state if item in current else replace(state, **{field: current + (item,)})


def edited_path(hook_input: dict) -> Path | None:
    """도구 입력에서 고친 파일의 경로를 꺼낸다. Edit·Write는 file_path, NotebookEdit는 notebook_path."""
    tool_input = hook_input.get("tool_input") or {}
    value = tool_input.get("file_path") or tool_input.get("notebook_path")
    return Path(value).resolve() if isinstance(value, str) and value else None


def emit(payload: dict) -> None:
    print(json.dumps(payload, ensure_ascii=False))
