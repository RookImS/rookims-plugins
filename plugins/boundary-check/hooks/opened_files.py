"""도구 호출이 어떤 파일을 열었고, 그 입력과 결과에서 Claude가 무엇을 보았는지 찾는다."""

from __future__ import annotations

import os
import re
from pathlib import Path
from typing import Iterable

from call_places import given_places, named_places, strings_in
from hook_run import ToolCall

COMMAND_FIELD = "command"  # 도구의 입력 가운데 셸 명령을 받는 항목
MOVES = re.compile(r"""\bcd\s+(?:"([^"\n]+)"|'([^'\n]+)'|((?:\\.|[^\s\\;|&()"'])+))""")


def opened_files(calls: Iterable[ToolCall], cwd: Path) -> list[Path]:
    """calls가 읽거나 고친 파일 가운데 지금 있는 것.

    셸 명령에서는 단어마다 경로인지 보고, 다른 입력에서는 값 전체가 경로인지만 본다. 글 속에 적힌 경로는 이야기한 것일 뿐이기
    때문이다(예: 에이전트에게 맡기는 말).
    """
    found = dict[Path, None]()
    for call in calls:
        for name, value in call.tool_input.items():
            if name == COMMAND_FIELD and isinstance(value, str):
                places = [place for directory in _working_directories(value, cwd) for place in named_places(value, directory)]
            else:
                places = given_places(value, cwd)
            found.update(dict.fromkeys(places))
    return [path for path in found if os.path.isfile(path)]


def texts_of(calls: Iterable[ToolCall]) -> str:
    """calls의 입력과 결과에 있는 문자열을 모두 이은 것. 여기에 있는 것은 Claude가 이미 보았다."""
    return "\n".join(text for call in calls for text in (*strings_in(call.tool_input), *strings_in(call.tool_response)))


def _working_directories(command: str, cwd: Path) -> list[Path]:
    """명령을 실행하는 동안의 작업 디렉터리들. 시작한 곳과, 명령 안에서 `cd`로 옮긴 곳이다."""
    places = [cwd]
    for double, single, bare in MOVES.findall(os.path.expandvars(command)):
        name = double or single or re.sub(r"\\(.)", r"\1", bare)
        places.append(Path(os.path.normpath(places[-1] / os.path.expanduser(name))))
    return places
