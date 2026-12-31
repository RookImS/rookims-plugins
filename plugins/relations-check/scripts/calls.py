"""호출 내역: 이 컴퓨터의 모든 세션이 도구 호출을 남기고, 바뀐 파일을 어느 세션이 고쳤는지 가려내는 데 쓴다.

호출 내역은 임시 디렉터리 아래 사용자마다 하나이고, 모든 세션이 함께 쓴다. 훅마다 파일 하나를 새로 쓰고, 쓴
파일은 고치지 않는다. 병렬로 실행되는 훅이 서로 남긴 것을 덮어쓰지 않게 하려는 것이다. 파일 이름은
`<세션 id>.<tool_use_id>.<종류>.json`이고 종류는 넷이다.

- start, end: 셸 명령(Bash, PowerShell)이 시작한 시각(PreToolUse)과 끝난 시각(PostToolUse,
  PostToolUseFailure). 한 호출의 훅은 같은 tool_use_id를 받으므로 그 값으로 짝을 짓는다.
- edit: Edit·Write로 고친 파일의 경로와, 고친 직후 그 파일의 수정 시각.
- shell: 셸 명령이 끝난 직후, 그 명령이 실행되는 동안 바뀐 것으로 찾은 파일들. 시각으로 추정한 것이라
  다른 세션이 동시에 고친 파일이 섞일 수 있으므로, 다른 세션은 이 내역을 쓰지 않는다.

Stop 훅은 자기 세션의 내역 가운데 앞선 응답에서 판단하지 않은 것으로 바뀐 파일을 정하고, 다른 세션의 edit 내역과
경로와 수정 시각이 같은 파일은 그 세션이 만든 것으로 보고 뺀다. 판단한 내역은 시각이 아니라 이름으로 가리므로,
판단한 뒤에 나타난 내역도 다음 판단에서 함께 본다. 오래된 내역은 Stop 훅이 지운다(README.ko.md '훅').
"""

from __future__ import annotations

import getpass
import json
import os
import re
import tempfile
import uuid
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Sequence

from json_values import json_list, json_object

LEDGER_PARTS = ("relations-check", "ledger")
RETENTION_SECONDS = 24 * 60 * 60  # 내역을 남기는 기간. 판단 범위가 이보다 길면 앞부분 내역 없이 판단한다.
UNSAFE_NAME = re.compile(r"[^A-Za-z0-9_-]")


@dataclass(frozen=True)
class Span:
    """끝난 셸 명령 하나가 실행된 시간(time.time() 초)."""

    start: float
    end: float


@dataclass(frozen=True)
class Edit:
    """Edit·Write로 고친 파일 하나. mtime은 고친 직후의 수정 시각이고, 읽지 못했으면 None이다."""

    path: str
    mtime: float | None
    at: float


@dataclass(frozen=True)
class Ledger:
    spans: tuple[Span, ...]               # 이 세션의 판단하지 않은 끝난 셸 명령. 끝이 없는 호출은 치지 않는다.
    edits: tuple[Edit, ...]               # 이 세션이 Edit·Write로 고친 파일 가운데 판단하지 않은 것
    others: frozenset[tuple[str, float]]  # 다른 세션이 Edit·Write로 만든 (경로, 수정 시각)
    used: tuple[str, ...]                 # spans와 edits를 만든 내역 파일의 이름. Stop 훅이 통과시킬 때 상태에 적는다.
    present: frozenset[str]               # 호출 내역에 아직 있는 이 세션의 내역 파일 이름


@dataclass(frozen=True)
class Change:
    """셸 명령이 실행되는 동안 바뀐 파일 하나. name은 root 기준 상대 경로, mtime은 지금 수정 시각이다."""

    name: str
    mtime: float


def _safe(name: str) -> str:
    return UNSAFE_NAME.sub("-", name) or "unknown"


def ledger_dir() -> Path:
    """모든 세션이 함께 쓰는 호출 내역 디렉터리. 임시 디렉터리 아래 사용자마다 하나다."""
    return Path(tempfile.gettempdir()) / LEDGER_PARTS[0] / _safe(getpass.getuser()) / LEDGER_PARTS[1]


def _write_record(directory: Path, session_id: str, call: str, kind: str, data: dict[str, object]) -> None:
    """내역 파일 하나를 쓴다. 임시 파일에 쓴 뒤 이름을 바꿔, 읽는 쪽이 반쯤 쓴 파일을 보지 않게 한다."""
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    name = f"{_safe(session_id)}.{_safe(call)}.{kind}"
    temp = directory / f".{name}.json.tmp"
    temp.write_text(json.dumps(data), encoding="utf-8")
    os.replace(temp, directory / f"{name}.json")


def record_call_start(directory: Path, session_id: str, tool_use_id: str, at: float) -> None:
    """셸 명령이 시작한 시각을 남긴다. tool_use_id가 없으면 끝과 짝을 지을 수 없으므로 남기지 않는다."""
    if tool_use_id:
        _write_record(directory, session_id, tool_use_id, "start", {"at": at})


def record_call_end(directory: Path, session_id: str, tool_use_id: str, at: float) -> None:
    """셸 명령이 끝난 시각을 남긴다. tool_use_id가 없으면 남기지 않는다."""
    if tool_use_id:
        _write_record(directory, session_id, tool_use_id, "end", {"at": at})


def record_edit(directory: Path, session_id: str, tool_use_id: str, edit: Edit) -> None:
    """Edit·Write로 고친 파일을 남긴다. tool_use_id가 없으면 겹치지 않는 이름을 새로 만든다."""
    _write_record(directory, session_id, tool_use_id or uuid.uuid4().hex, "edit",
                  {"path": edit.path, "mtime": edit.mtime, "at": edit.at})


def record_shell_changes(directory: Path, session_id: str, tool_use_id: str, edits: Sequence[Edit]) -> None:
    """셸 명령이 실행되는 동안 바뀐 것으로 찾은 파일들을 남긴다. 찾은 파일이나 tool_use_id가 없으면 남기지 않는다."""
    if tool_use_id and edits:
        _write_record(directory, session_id, tool_use_id, "shell",
                      {"files": [{"path": edit.path, "mtime": edit.mtime, "at": edit.at} for edit in edits]})


def read_call_start(directory: Path, session_id: str, tool_use_id: str) -> float | None:
    """이 세션의 셸 명령 tool_use_id가 시작한 시각. 시작 내역이 없으면 None."""
    if not tool_use_id:
        return None
    path = directory / f"{_safe(session_id)}.{_safe(tool_use_id)}.start.json"
    try:
        return _number(_read_fields(path), "at", path)
    except FileNotFoundError:
        return None


def _number(fields: dict[str, object], key: str, path: Path) -> float:
    value = fields.get(key)
    if not isinstance(value, (int, float)) or isinstance(value, bool):
        raise ValueError(f"{path}: {key} must be a number")
    return float(value)


def _read_fields(path: Path) -> dict[str, object]:
    """내역 파일 하나를 읽는다. 읽는 사이 지워졌으면 FileNotFoundError를 그대로 낸다."""
    fields = json_object(json.loads(path.read_text(encoding="utf-8")))
    if fields is None:
        raise ValueError(f"{path}: must be a JSON object")
    return fields


def _edit(fields: dict[str, object], path: Path) -> Edit:
    file_path, mtime = fields.get("path"), fields.get("mtime")
    if not isinstance(file_path, str):
        raise ValueError(f"{path}: path must be a string")
    if mtime is not None and (not isinstance(mtime, (int, float)) or isinstance(mtime, bool)):
        raise ValueError(f"{path}: mtime must be a number or null")
    return Edit(file_path, None if mtime is None else float(mtime), _number(fields, "at", path))


def _read_edit(path: Path) -> Edit:
    return _edit(_read_fields(path), path)


def _read_shell(path: Path) -> list[Edit]:
    files = json_list(_read_fields(path).get("files"))
    if files is None:
        raise ValueError(f"{path}: files must be a list")
    edits: list[Edit] = []
    for item in files:
        fields = json_object(item)
        if fields is None:
            raise ValueError(f"{path}: each file must be an object")
        edits.append(_edit(fields, path))
    return edits


def _record_parts(path: Path) -> tuple[str, str, str]:
    """내역 파일 이름에서 (세션, 호출, 종류)를 꺼낸다. 이름이 형식에 맞지 않으면 ValueError."""
    parts = path.name[:-len(".json")].split(".")
    if len(parts) != 3:
        raise ValueError(f"{path}: not a ledger record name")
    return parts[0], parts[1], parts[2]


def read_ledger(directory: Path, session_id: str, judged: frozenset[str]) -> Ledger:
    """호출 내역에서 이 세션이 남긴 내역 파일 가운데 judged에 없는 것과, 다른 세션의 edit 내역을 읽는다.

    디렉터리가 없으면 빈 내역이다. 목록을 얻은 뒤 읽기 전에 다른 세션의 Stop 훅이 지운 파일은 건너뛴다.
    내역 파일은 이 플러그인만 쓰고 이름을 바꿔 한 번에 내놓으므로, 형식이 다른 파일은 ValueError로 알린다.
    """
    me = _safe(session_id)
    starts: dict[str, tuple[str, float]] = {}
    ends: dict[str, tuple[str, float]] = {}
    edits: list[Edit] = []
    used: list[str] = []
    others: set[tuple[str, float]] = set()
    present: set[str] = set()
    paths = sorted(directory.glob("*.json")) if directory.is_dir() else []
    for path in paths:
        session, call, kind = _record_parts(path)
        if kind not in ("start", "end", "edit", "shell"):
            raise ValueError(f"{path}: unknown record kind {kind!r}")
        if session == me:
            present.add(path.name)
        if session == me and path.name in judged:
            continue
        try:
            if session != me:
                if kind == "edit":
                    edit = _read_edit(path)
                    if edit.mtime is not None:
                        others.add((edit.path, edit.mtime))
            elif kind in ("edit", "shell"):
                edits.extend([_read_edit(path)] if kind == "edit" else _read_shell(path))
                used.append(path.name)
            else:
                (starts if kind == "start" else ends)[call] = (path.name, _number(_read_fields(path), "at", path))
        except FileNotFoundError:
            present.discard(path.name)
            continue
    spans: list[Span] = []
    for call in sorted(set(starts) & set(ends)):
        (start_name, start), (end_name, end) = starts[call], ends[call]
        spans.append(Span(start, end))
        used += [start_name, end_name]
    return Ledger(tuple(spans), tuple(edits), frozenset(others), tuple(used), frozenset(present))


def prune_ledger(directory: Path, before: float) -> None:
    """내역 파일 가운데 before보다 먼저 쓰인 것을 지운다. 어느 세션의 것이든 지운다."""
    if not directory.is_dir():
        return
    for path in directory.iterdir():
        try:
            if path.stat().st_mtime < before:
                path.unlink()
        except FileNotFoundError:
            continue  # 다른 세션의 Stop 훅이 먼저 지웠다


def changed_at(status: os.stat_result) -> float:
    """파일이 바뀐 때. 수정 시각과 상태 변경 시각(ctime) 가운데 늦은 쪽으로 본다.

    수정 시각을 그대로 옮기는 복사·이동(cp -p, rsync -a, mv)도 상태 변경 시각은 그때로 바뀌기 때문이다.
    """
    return max(status.st_mtime, status.st_ctime)


def scan_shell_changes(root: Path, names: Iterable[str], spans: Sequence[Span]) -> list[Change]:
    """names(root 기준 상대 경로) 가운데 셸 명령 구간 spans 안에 바뀐 파일을 찾는다."""
    found: list[Change] = []
    if not spans:
        return found
    for name in names:
        try:
            status = (root / name).stat()
        except OSError:
            continue
        if any(span.start <= changed_at(status) <= span.end for span in spans):
            found.append(Change(name, status.st_mtime))
    return found


def without_other_sessions(root: Path, changes: Iterable[Change],
                           others: frozenset[tuple[str, float]]) -> list[Change]:
    """다른 세션이 Edit·Write로 만든 버전, 곧 경로와 지금 수정 시각이 그 세션의 내역과 같은 파일을 뺀다."""
    return [change for change in changes if (str(root / change.name), change.mtime) not in others]
