"""셸 명령의 글에 적힌 경로를 찾는다.

명령을 실행하지 않고 글만 읽는다. 지켜볼 곳을 정할 때(hooks/call_start.py)와, 열어 보게 한 파일이 명령에 적혔는지 볼 때(asked.py)
쓴다. 명령이 무엇을 고치는지는 따지지 않고, 실제로 바뀐 파일은 지켜보는 곳에서 수정 시각으로 찾는다(calls.py). 무엇을 경로로
보는지는 README.ko.md '훅'이 정한다.
"""

from __future__ import annotations

import fnmatch
import glob
import os
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path, PurePath
from string import Template
from typing import Iterable, Iterator

# 셸이 낱말 하나로 읽는 글. 따옴표로 묶은 글, 역슬래시를 붙인 글자, 명령 치환은 앞뒤에 붙여 적은 글과 함께 한 낱말이 된다
# (POSIX 'Shell Command Language'의 2.3 Token Recognition).
SHELL_WORD = re.compile(r"""(?:\\.|'[^']*'|"(?:\\.|[^"\\])*"|\$\([^()]*\)|\$|[^\s\\'"`;&|<>()$]+)+""", re.S)
# 셸이 낱말에서 빼는 따옴표와 역슬래시(같은 문서의 2.6.7 Quote Removal).
QUOTING = re.compile(r"""\\(.)|'([^']*)'|"((?:\\.|[^"\\])*)\"""", re.S)
# 따옴표 안의 글만 뽑은 것. 명령에 함께 적은 다른 언어의 코드(예: `['/a b/x.md']`)는 셸과 다르게 나뉜다.
QUOTED = re.compile(r"""'([^'\n]+)'|"([^"\n]+)\"""")
# 낱말을 나누거나 값을 잇는 글자로 나눈 것(예: `--out=docs/x.md`의 뒤쪽). Windows의 드라이브 글자(`C:\…`)는 나누지 않는다.
WORD = re.compile(r"""(?:[A-Za-z]:(?=[\\/]))?[^\s'"`;&|<>()=,:]+""")
ASSIGNMENT = re.compile(r"([A-Za-z_]\w*)=(.*)", re.S)
# 실행해야 정해지는 부분: 값을 모르는 변수, 명령 치환, 중괄호로 묶은 여러 값(`{a,b}`).
UNKNOWN = re.compile(r"\$\{[^{}]*\}|\$\([^()]*\)|\$\w+|\{[^{}]*\}")
UNKNOWN_MARK = "\0"  # 경로에 쓸 수 없는 글자라, 적힌 글과 섞이지 않는다


@dataclass(frozen=True)
class CommandPath:
    """명령에 적힌 경로 하나. 실행해야 정해지는 부분은 `*`로 바꿔 적는다."""

    text: str  # 적힌 대로의 경로
    places: tuple[Path, ...]  # 가리킬 수 있는 곳. 기준이 될 수 있는 디렉터리마다 하나다
    unknown: bool  # 실행해야 정해지는 부분이 있는지


def _texts(word: str) -> Iterator[str]:
    """셸의 낱말 하나에서 경로로 읽어 볼 글들. 셸이 읽는 대로의 낱말이 먼저 온다."""
    yield QUOTING.sub(lambda match: match[1] or match[2] or match[3] or "", word)
    yield from (single or double for single, double in QUOTED.findall(word))
    yield from WORD.findall(word)


def _names_in(directory: Path) -> frozenset[str]:
    """directory에서 시작하는 상대 경로의 첫 칸이 될 수 있는 이름들."""
    try:
        return frozenset({".", "..", *os.listdir(directory)})
    except OSError:
        return frozenset({".", ".."})


def _read_path(text: str, bases: dict[Path, frozenset[str]]) -> CommandPath:
    """text를 경로로 읽는다. bases는 기준이 될 수 있는 디렉터리마다 그 안에 있는 이름들이다."""
    marked = UNKNOWN.sub(UNKNOWN_MARK, text)
    pattern, unknown = marked.replace(UNKNOWN_MARK, "*"), UNKNOWN_MARK in marked
    if os.path.isabs(pattern):
        return CommandPath(pattern, (Path(pattern),), unknown)
    head = re.split(r"[\\/]", marked, maxsplit=1)[0]  # 실행해야 정해지는 첫 칸은 어느 이름과도 맞지 않는다
    magic = glob.has_magic(head)
    places = (base / pattern for base, names in bases.items() if head in names or magic and fnmatch.filter(names, head))
    return CommandPath(pattern, tuple(places), unknown)


def command_paths(command: str, cwd: Path) -> Iterator[CommandPath]:
    """command의 글에서 경로로 읽을 수 있는 것을 적힌 차례대로 찾는다.

    변수는 그 앞에서 `이름=값`으로 정한 값이나 환경 변수의 값으로 바꾼다. 상대 경로는 cwd와 그 앞에 적힌 디렉터리를 모두
    기준으로 읽는다. 명령은 `cd`, `git -C`처럼 여러 방법으로 다른 디렉터리에서 일하기 때문이다. 첫 칸이 기준 디렉터리에 실제로
    없으면 그 기준에서는 경로로 보지 않는다.
    """
    bases = {cwd: _names_in(cwd)}
    values: dict[str, str] = {}
    for match in SHELL_WORD.finditer(command):
        texts = [os.path.expanduser(os.path.expandvars(Template(text).safe_substitute(values)))
                 for text in dict.fromkeys(_texts(match.group()))]
        for text in texts:
            path = _read_path(text, bases)
            yield path
            # 실제 경로로 바꿔 담는다. 그러지 않으면 `..`를 적을 때마다 같은 곳이 다른 기준으로 다시 더해져 끝없이 불어난다.
            # 맨 위 디렉터리(`/`)는 뺀다. 명령에 함께 적은 다른 언어의 코드에서는 경로가 아니라 연산자일 때가 많다.
            for base in {place.resolve() for place in filter(os.path.isdir, path.places)} - bases.keys():
                if base != base.parent:
                    bases[base] = _names_in(base)
        assignment = ASSIGNMENT.fullmatch(texts[0])
        if assignment:
            values[assignment[1]] = assignment[2]


def existing_places(command: str, cwd: Path) -> set[Path]:
    """command에 적힌 경로가 있는 곳들을 실제 경로로 돌려준다. 아직 없는 경로는 실제로 있는 가장 가까운 상위로 바꾼다."""
    found: set[Path] = set()
    for path in command_paths(command, cwd):
        for place in path.places:
            while not os.path.exists(place) and place != place.parent:
                place = place.parent
            found.add(place.resolve())
    return found


def names_any(paths: Iterable[CommandPath], targets: Iterable[Path]) -> bool:
    """명령에 적힌 차례대로의 paths에 targets 가운데 하나를 가리키는 것이 있는지.

    실행해야 정해지는 부분이 나온 뒤로는, 상대 경로가 모르는 디렉터리에서 시작할 수 있다. 그런 경로는 마지막 이름이 그대로 적혀 있고
    적힌 만큼이 target의 경로 끝과 맞으면 target을 가리키는 것으로 본다.
    """
    real = {PurePath(os.path.realpath(target)) for target in targets}
    by_name: defaultdict[str, list[PurePath]] = defaultdict(list)
    for target in real:
        by_name[target.name].append(target)
    unknown = False
    for path in paths:
        unknown = unknown or path.unknown
        places = {PurePath(os.path.realpath(place)) for place in path.places}
        patterns = [str(place) for place in places if glob.has_magic(str(place))]
        # 이름에 `[`처럼 패턴의 글자가 든 파일은 패턴으로 읽으면 맞지 않으므로, 글자 그대로 맞는지부터 본다.
        if places & real or any(target.match(pattern) for pattern in patterns for target in real):
            return True
        if any(any(glob.iglob(str(place))) for place in places):
            continue  # 다른 파일을 가리킨다
        if unknown and any(target.match(path.text) for target in by_name[PurePath(path.text).name]):
            return True
    return False
