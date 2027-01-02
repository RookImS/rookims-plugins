"""도구 호출의 입력에 적힌 파일과 디렉터리를 찾고, 그 호출이 바꿀 수 있는 프로젝트를 찾는다."""

from __future__ import annotations

import os
import re
from pathlib import Path
from typing import Iterable, Iterator, Optional, cast

from hook_run import ToolCall
from project_files.projects import project_of, projects_below

# 셸이 한 단어로 읽는 것: 특별한 뜻이 없는 문자와 역슬래시로 그 뜻을 없앤 문자를 이은 것, 따옴표로 묶은 것
WORDS = (r"(?:\\.|[^\s\\'\"`;|&<>(){}\[\]$=,:*?!#])+", r"(?<=')[^'\n]+(?=')", r'(?<=")[^"\n]+(?=")')
EDITED_FILE_FIELDS = {"Edit": "file_path", "Write": "file_path", "NotebookEdit": "notebook_path"}


def edited_file(call: ToolCall, cwd: Path) -> Optional[Path]:
    """파일 하나만 고치는 도구이면 그 파일."""
    name = call.tool_input.get(EDITED_FILE_FIELDS.get(call.tool_name, ""))
    return _path(name, cwd) if isinstance(name, str) else None


def text_after_edit(call: ToolCall, file: Path) -> Optional[str]:
    """Write나 Edit이 file을 고친 뒤의 내용. 다른 도구이거나 file을 읽을 수 없으면 None."""
    given = call.tool_input
    whole, old, new = given.get("content"), given.get("old_string"), given.get("new_string")
    if isinstance(whole, str):
        return whole
    if not isinstance(old, str) or not isinstance(new, str):
        return None
    try:
        text = file.read_text(encoding="utf-8")
    except FileNotFoundError:
        text = ""
    except (OSError, ValueError):
        return None
    return text.replace(old, new)  # 여러 곳에 있으면, 모두 바꾸라고 한 것이 아닌 한 Edit이 실패한다


def projects_touched(calls: Iterable[ToolCall], cwd: Path) -> Iterator[Path]:
    """calls가 바꿀 수 있는 프로젝트들. 명령은 작업 디렉터리와 입력에 적힌 곳, 그리고 그 아래를 바꿀 수 있다고 본다.

    읽어 갈 때 찾으므로, 볼 것이 없어 읽지 않으면 git에도 묻지 않는다. 같은 프로젝트가 여러 번 나올 수 있다.
    """
    places: set[Path] = set()
    for call in calls:
        edited = edited_file(call, cwd)
        if edited is None:
            places |= {cwd, *given_places(call.tool_input, cwd)}
            places.update(place for text in strings_in(call.tool_input) for place in named_places(text, cwd))
        else:
            places.add(edited)
    yield from (project for project in map(project_of, places) if project is not None)
    yield from projects_below(place for place in places if os.path.isdir(place))


def given_places(value: object, cwd: Path) -> list[Path]:
    """도구에 넘긴 value의 문자열 가운데, 전체가 있는 파일이나 디렉터리의 경로인 것. 이름에는 공백이나 괄호도 들어갈 수 있어 나누지 않는다."""
    return _existing(strings_in(value), cwd)


def named_places(text: str, cwd: Path) -> list[Path]:
    """text에 적힌 단어와 따옴표로 묶인 문자열 가운데, 있는 파일이나 디렉터리의 경로로 읽히는 것."""
    texts = {text, os.path.expandvars(text)}
    words = {word for one in texts for pattern in WORDS for word in re.findall(pattern, one)}
    words |= {re.sub(r"\\(.)", r"\1", word) for word in words}
    return _existing(sorted(words), cwd)


def strings_in(value: object) -> Iterator[str]:
    """JSON 값 안에 있는 문자열들."""
    if isinstance(value, str):
        yield value
    elif isinstance(value, dict):
        for one in cast("dict[str, object]", value).values():
            yield from strings_in(one)
    elif isinstance(value, list):
        for one in cast("list[object]", value):
            yield from strings_in(one)


def _existing(names: Iterable[str], cwd: Path) -> list[Path]:
    return [path for path in (_path(name, cwd) for name in names) if os.path.lexists(path)]


def _path(name: str, cwd: Path) -> Path:
    return Path(os.path.normpath(cwd / os.path.expanduser(name)))
