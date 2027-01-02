"""세션마다 Edit이나 Write로 만든 파일의 상태를, 모든 세션이 함께 보는 곳에 적어 둔다.

같은 프로젝트에서 일하는 세션이 둘이면, 한 세션의 명령이 실행되는 동안 다른 세션이 고친 파일도 바뀐다. 지금 파일의 상태가
다른 세션이 만들어 둔 것과 같으면 그 세션이 고친 것이다. 그 세션이 스스로 확인하므로 이 세션에서는 따지지 않는다.
"""

from __future__ import annotations

import os
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable

from project_files.listing import changed_at, file_state
from typed_json.json_file import locked, read_json_file, write_json_file

FILE_NAME = "edits.json"
KEPT_SECONDS = 24 * 60 * 60  # 한 명령이 실행되는 동안 생긴 것만 보면 되므로 넉넉하다


@dataclass(frozen=True)
class Edit:
    """한 세션이 만든 파일의 상태."""

    session: str
    state: str
    at: float


@dataclass(frozen=True)
class Edits:
    files: dict[str, Edit] = field(default_factory=lambda: {})  # 절대 경로마다 마지막으로 만든 것


class EditLog:
    """모든 세션이 함께 쓰는 directory의 목록을, session이 쓰고 읽는다."""

    def __init__(self, directory: Path, session: str) -> None:
        self._path: Path = directory / FILE_NAME
        self._session: str = session

    def record(self, files: Iterable[Path], since: int) -> None:
        """이 세션이 since(ns)부터 고친 files의 지금 상태를 적는다. 그 뒤로 바뀌지 않은 파일은 고치지 못한 것이라 적지 않는다.

        심볼릭 링크를 거쳐 고쳤어도 같은 파일로 찾을 수 있게, 링크를 모두 따라간 경로로 적는다.
        """
        now = time.time()
        states = {file: file_state(file) for file in map(os.path.realpath, files)}
        made = {file: Edit(self._session, state, now) for file, state in states.items()
                if state is not None and changed_at(state) >= since}
        if not made:
            return
        with locked(self._path):
            kept = {file: edit for file, edit in self._read().items() if edit.at > now - KEPT_SECONDS}
            write_json_file(self._path, Edits({**kept, **made}))

    def made_elsewhere(self, states: dict[str, str]) -> set[str]:
        """states(절대 경로마다 지금의 상태) 가운데 다른 세션이 만든 파일들."""
        edits = self._read()
        return {file for file, state in states.items()
                if file in edits and edits[file].session != self._session and edits[file].state == state}

    def _read(self) -> dict[str, Edit]:
        """적어 둔 것. 다른 버전의 플러그인이 다른 모양으로 적어 읽을 수 없으면 빈 것으로 본다. 하루가 지나면 버릴 것이라 알리지 않는다."""
        try:
            return (read_json_file(Edits, self._path) or Edits()).files
        except ValueError:
            return {}
