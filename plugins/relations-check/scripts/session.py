"""훅 사이에 공유하는 세션 상태와 훅 입출력.

세션 자료를 두는 곳, 이미 알린 것을 다시 알리지 않는 방식, 검사하는 root는 이 플러그인의 README.ko.md '훅'이 정한다.

세션의 자료는 훅 입력의 `scratchpad_dir` 아래에 둔다. 없으면 임시 디렉터리 아래 세션 id 이름으로 둔다.
동시에 실행되는 훅이 서로의 변경을 덮어쓰지 않게, 파일마다 쓰는 쪽을 하나로 정한다.

- 상태 파일: Stop 훅만 쓴다. 한 세션의 Stop 훅은 동시에 둘이 실행되지 않는다. 쓸 때는 한 번에 바꿔 넣는다.
- 안내 표시: 고친 직후 안내를 낸 파일마다 표시 파일 하나를 '없을 때만 만들기'로 만든다. 동시에 실행돼도
  먼저 만든 훅 하나만 안내한다.
- 명령을 시작한 때의 자료(작업 디렉터리, 있던 파일의 목록): 셸 명령마다 파일 하나다. 시작 훅이 쓰고, 끝 훅이 읽은 뒤 지운다.
- 열어 보게 한 필수 관계와 연 표시: asked.py가 맡는다.
- 지켜보는 root: watched_roots.py가 맡는다.

도구 호출은 모든 세션이 함께 쓰는 호출 내역(calls.py)에 남긴다. 상태가 무엇을 담는지는 State가 정한다.
"""

from __future__ import annotations

import hashlib
import json
import os
import sys
import tempfile
from dataclasses import asdict, dataclass, replace
from pathlib import Path
from typing import Mapping, Sequence

from json_values import json_object, string_tuple

MIN_PYTHON = (3, 9)  # 표준 라이브러리만 쓰고 3.9 문법 안에서 쓴다. 이보다 낮으면 훅은 아무것도 하지 않는다.
STATE_NAME = "relations-check-state.json"
NOTIFIED_DIR = "relations-check-notified"
BEFORE_DIR = "relations-check-before"
CREATED = "create"  # Write가 새 파일을 만들었을 때 tool_response의 type. 있던 파일이면 "update"다.


@dataclass(frozen=True)
class State:
    """Stop 훅이 세션 동안 쌓는 상태. 바뀐 파일은 상태가 아니라 호출 내역(calls.py)에서 정한다."""

    warned: tuple[str, ...] = ()  # 응답을 마칠 때 이미 알린 묶음의 서명
    judged: tuple[str, ...] = ()  # 앞선 응답에서 판단을 마친 이 세션의 내역 파일 이름. 여기 없는 파일은 나타난 때와 상관없이 판단한다.
    passed: tuple[str, ...] = ()  # 직전 판단에서 통과시키며 읽은 내역 파일 이름. 그 응답이 정말 끝났을 때 judged에 더한다.
    blocked: bool = False  # 직전 판단에서 이 훅이 막았는지
    earlier: tuple[str, ...] = ()  # 이 훅이 막은 앞선 응답의 내역 파일 이름. 다음 응답을 마칠 때 그 응답의 내역과 따로 판단한다.


@dataclass(frozen=True)
class HookInput:
    """훅 입력 JSON 가운데 이 플러그인이 쓰는 값. 입력에 없거나 null인 값은 빈 문자열이나 False다."""

    event: str = ""  # hook_event_name
    session_id: str = ""
    cwd: str = ""
    scratchpad_dir: str = ""
    stop_hook_active: bool = False
    tool_use_id: str = ""  # 도구 호출 하나의 시작·끝·실패 훅이 같은 값을 받는다
    tool_file: str = ""  # tool_input의 file_path(Edit·Write·MultiEdit·Read)나 notebook_path(NotebookEdit)
    search_path: str = ""  # Grep이 찾는 곳. 적지 않으면 작업 디렉터리에서 찾는다.
    command: str = ""  # 셸 명령의 글
    created: bool = False  # Write가 새 파일을 만들었는지
    changed_files: tuple[str, ...] = ()  # 셸 명령이 바꾼 파일로 Claude Code가 알려 준 것(tool_response.bashEditDiff)


def python_ok() -> bool:
    return sys.version_info[:2] >= MIN_PYTHON


def _text(fields: dict[str, object], key: str) -> str:
    """fields[key]의 문자열. 없거나 null이면 빈 문자열, 다른 타입이면 ValueError."""
    value = fields.get(key)
    if value is None:
        return ""
    if not isinstance(value, str):
        raise ValueError(f"hook input {key} must be a string")
    return value


def _changed_files(response: dict[str, object] | None) -> tuple[str, ...]:
    """셸 명령의 결과에 적힌 바뀐 파일들. Claude Code가 적지 않았거나 모양이 다르면 빈 튜플이다.

    공개 베타라 모양이 바뀔 수 있고 없어도 명령의 글에서 찾으므로, 모양이 달라도 오류로 보지 않는다.
    """
    diff = json_object((response or {}).get("bashEditDiff"))
    return string_tuple((diff or {}).get("changedFiles")) or ()


def parse_hook_input(data: object) -> HookInput:
    """훅 입력 JSON에서 쓰는 값을 꺼낸다. 없거나 null인 값은 기본값으로 둔다.

    입력이 객체가 아니거나 쓰는 값의 타입이 다르면 ValueError.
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
    response = json_object(fields.get("tool_response"))  # 도구마다 형식이 달라, 객체가 아니면 보지 않는다
    return HookInput(_text(fields, "hook_event_name"), _text(fields, "session_id"), _text(fields, "cwd"),
                     _text(fields, "scratchpad_dir"),
                     bool(active), _text(fields, "tool_use_id"),
                     _text(tool_input, "file_path") or _text(tool_input, "notebook_path"),
                     _text(tool_input, "path"), _text(tool_input, "command"),
                     response is not None and response.get("type") == CREATED, _changed_files(response))


def read_hook_input() -> HookInput:
    """표준 입력의 훅 JSON을 읽는다. JSON이 아니거나 형식이 다르면 ValueError."""
    return parse_hook_input(json.load(sys.stdin))


def root_starts(hook_input: HookInput) -> list[Path]:
    """세션과 걸린 기본 위치: 세션 프로젝트 디렉터리, 지금 작업 디렉터리, Claude 설정 디렉터리.

    Claude가 cd로 다른 저장소에서 일하면 작업 디렉터리가 프로젝트 디렉터리와 다르므로 둘 다 본다.
    """
    starts = [Path(value) for value in (os.environ.get("CLAUDE_PROJECT_DIR", ""), hook_input.cwd) if value]
    starts = starts or [Path(os.getcwd())]
    starts.append(Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude"))
    return starts


def session_dir(hook_input: HookInput) -> Path:
    """세션의 상태 파일과 안내 표시를 두는 디렉터리."""
    directory = hook_input.scratchpad_dir
    if not directory:
        session = (hook_input.session_id or "unknown").replace("/", "-")
        directory = os.path.join(tempfile.gettempdir(), "relations-check", session)
    return Path(directory)


def state_path(hook_input: HookInput) -> Path:
    return session_dir(hook_input) / STATE_NAME


def parse_state(data: object) -> State | None:
    """상태 파일의 내용을 State로 만든다. 형식이 다르면 None."""
    fields = json_object(data)
    if fields is None:
        return None
    warned, judged, passed, earlier = (string_tuple(fields.get(key, []))
                                       for key in ("warned", "judged", "passed", "earlier"))
    blocked = fields.get("blocked", False)
    if warned is None or judged is None or passed is None or earlier is None or not isinstance(blocked, bool):
        return None
    return State(warned, judged, passed, blocked, earlier)


def read_state(path: Path) -> State:
    """상태 파일을 읽는다. 없거나 깨졌으면 빈 상태를 돌려준다."""
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return State()
    return parse_state(data) or State()


def write_state(path: Path, state: State) -> None:
    """상태 파일을 쓴다. 임시 파일에 쓴 뒤 이름을 바꿔, 읽는 쪽이 반쯤 쓴 파일을 보지 않게 한다."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f".{path.name}.tmp")
    temp.write_text(json.dumps(asdict(state), ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(temp, path)


def with_warning(state: State, mark: str) -> State:
    """이미 알린 묶음에 mark를 더한 새 상태. 이미 있으면 그대로 돌려준다."""
    return state if mark in state.warned else replace(state, warned=state.warned + (mark,))


def with_pass_settled(state: State) -> State:
    """직전 판단에서 통과시킨 내역을 판단을 마친 것으로 바꾼 새 상태. 통과시킨 응답이 끝난 뒤에 쓴다."""
    return replace(state, judged=state.judged + state.passed, passed=())


def claim_notice(hook_input: HookInput, path: Path) -> bool:
    """path의 안내 표시를 만든다. 이 호출이 처음 만들었으면 True, 이미 있었으면 False.

    '없을 때만 만들기'는 운영 체제가 한 번에 처리하므로, 같은 파일의 훅이 동시에 실행돼도 하나만 True를 받는다.
    """
    directory = session_dir(hook_input) / NOTIFIED_DIR
    directory.mkdir(parents=True, exist_ok=True)
    marker = directory / hashlib.sha256(str(path).encode("utf-8")).hexdigest()
    try:
        descriptor = os.open(marker, os.O_CREAT | os.O_EXCL | os.O_WRONLY)
    except FileExistsError:
        return False
    with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
        handle.write(str(path))
    return True


@dataclass(frozen=True)
class Before:
    """셸 명령을 시작한 때의 자료."""

    cwd: Path  # 명령을 시작한 디렉터리. 끝 훅이 받는 cwd는 명령이 `cd`로 옮겨 간 뒤의 것일 수 있다
    names: dict[Path, frozenset[str]]  # 그때 있던 파일. root마다 상대 경로로 적는다


def working_directory(hook_input: HookInput) -> Path:
    return Path(hook_input.cwd or os.getcwd())


def _before_path(hook_input: HookInput) -> Path:
    name = hashlib.sha256(hook_input.tool_use_id.encode("utf-8")).hexdigest()
    return session_dir(hook_input) / BEFORE_DIR / f"{name}.json"


def save_before(hook_input: HookInput, names: Mapping[Path, Sequence[str]]) -> None:
    """셸 명령을 시작한 디렉터리와 그때 있던 파일(names)을 남긴다. tool_use_id가 없으면 남기지 않는다."""
    if not hook_input.tool_use_id:
        return
    path = _before_path(hook_input)
    path.parent.mkdir(parents=True, exist_ok=True)
    data = {"cwd": str(working_directory(hook_input)), "names": {str(root): list(found) for root, found in names.items()}}
    path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")


def take_before(hook_input: HookInput) -> Before:
    """save_before가 남긴 자료를 읽고 지운다. 남긴 것이 없으면 이 훅이 받은 디렉터리와 빈 목록, 형식이 다르면 ValueError."""
    path = _before_path(hook_input)
    try:
        fields = json_object(json.loads(path.read_text(encoding="utf-8"))) or {}
    except FileNotFoundError:
        return Before(working_directory(hook_input), {})
    path.unlink()
    cwd, lists = fields.get("cwd"), json_object(fields.get("names"))
    if not isinstance(cwd, str) or lists is None:
        raise ValueError(f"{path}: must hold cwd and names")
    names: dict[Path, frozenset[str]] = {}
    for root, value in lists.items():
        found = string_tuple(value)
        if found is None:
            raise ValueError(f"{path}: {root} must be a list of strings")
        names[Path(root)] = frozenset(found)
    return Before(Path(cwd), names)


def edited_path(hook_input: HookInput) -> Path | None:
    """고친 파일의 절대 경로. 도구 입력에 파일 경로가 없으면 None."""
    return Path(hook_input.tool_file).resolve() if hook_input.tool_file else None


def read_place(hook_input: HookInput) -> Path:
    """Read가 읽은 파일이나 Grep이 찾은 곳의 절대 경로."""
    return Path(hook_input.tool_file or hook_input.search_path or hook_input.cwd).resolve()


def emit(payload: dict[str, object]) -> None:
    print(json.dumps(payload, ensure_ascii=False))
