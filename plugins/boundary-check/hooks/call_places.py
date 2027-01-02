"""도구 호출이 바꿀 수 있는 프로젝트를 찾는다."""

from __future__ import annotations

import os
import re
from pathlib import Path
from typing import Iterable, Iterator, Optional

from hook_run import ToolCall
from project_files.projects import project_of, projects_below

# 셸이 한 단어로 읽는 것: 특별한 뜻이 없는 문자와 역슬래시로 그 뜻을 없앤 문자를 이은 것, 따옴표로 묶은 것
WORDS = (r"(?:\\.|[^\s\\'\"`;|&<>(){}\[\]$=,:*?!#])+", r"(?<=')[^'\n]+(?=')", r'(?<=")[^"\n]+(?=")')
EDITED_FILE_FIELDS = {"Edit": "file_path", "Write": "file_path", "NotebookEdit": "notebook_path"}


def edited_file(call: ToolCall, cwd: Path) -> Optional[Path]:
    """파일 하나만 고치는 도구이면 그 파일."""
    name = call.tool_input.get(EDITED_FILE_FIELDS.get(call.tool_name, ""))
    return _path(name, cwd) if isinstance(name, str) else None


def projects_touched(calls: Iterable[ToolCall], cwd: Path) -> Iterator[Path]:
    """calls가 바꿀 수 있는 프로젝트들. 명령은 작업 디렉터리와 명령에 이름이 나온 곳, 그리고 그 아래를 바꿀 수 있다고 본다.

    읽어 갈 때 찾으므로, 볼 것이 없어 읽지 않으면 git에도 묻지 않는다. 같은 프로젝트가 여러 번 나올 수 있다.
    """
    places: set[Path] = set()
    for call in calls:
        edited = edited_file(call, cwd)
        places |= {cwd, *_named_places(call, cwd)} if edited is None else {edited}
    yield from (project for project in map(project_of, places) if project is not None)
    yield from projects_below(place for place in places if os.path.isdir(place))


def _named_places(call: ToolCall, cwd: Path) -> set[Path]:
    """입력에 적힌 단어와 따옴표로 묶인 문자열 가운데, 있는 파일이나 디렉터리의 경로로 읽히는 것."""
    texts = [text for text in call.tool_input.values() if isinstance(text, str)]
    texts += [os.path.expandvars(text) for text in texts if "$" in text]
    words = {word for text in texts for pattern in WORDS for word in re.findall(pattern, text)}
    words |= {re.sub(r"\\(.)", r"\1", word) for word in words}
    return {path for path in (_path(word, cwd) for word in words) if os.path.lexists(path)}


def _path(name: str, cwd: Path) -> Path:
    return Path(os.path.normpath(cwd / os.path.expanduser(name)))
