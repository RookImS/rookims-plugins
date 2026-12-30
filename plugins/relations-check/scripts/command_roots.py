"""이 세션의 셸 명령에 나온 root를 남겨, 명령이 작업 디렉터리 밖의 파일을 고쳐도 지켜보게 한다.

명령에 나온 root는 명령을 실행한 디렉터리나 명령에 적힌 경로에서 가장 가까운 root다. 명령이 무엇을 고치는지는 따지지
않고, 실제로 바뀐 파일은 그 root 안에서 수정 시각으로 찾는다(calls.py). 언제 어느 root를 보는지는 README.ko.md '훅'이
정한다.

root마다 표시 파일 하나를 '없을 때만 만들기'로 세션 자료에 남긴다. 동시에 시작한 명령이 서로 덮어쓰지 않는다.
"""

from __future__ import annotations

import hashlib
import os
import re
from dataclasses import dataclass
from pathlib import Path

from relations import find_roots_above
from session import HookInput, session_dir

ROOTS_DIR = "relations-check-command-roots"
# 셸에서 낱말을 나누거나 값을 잇는 글자로 나눈 것. Windows의 드라이브 글자(`C:\…`)는 나누지 않는다.
WORD = re.compile(r"""(?:[A-Za-z]:(?=[\\/]))?[^\s'"`;&|<>()=,:]+""")
# 빈칸이 든 경로는 따옴표로 묶인다.
QUOTED = re.compile(r"""'([^'\n]+)'|"([^"\n]+)\"""")


@dataclass(frozen=True)
class CommandRoot:
    """이 세션의 셸 명령에 나온 root와, 처음 나온 명령이 시작한 때."""

    root: Path
    since: float


def command_paths(command: str, cwd: Path) -> set[Path]:
    """command의 글에서 경로로 읽히는 것들을 실제 경로로 돌려준다. 아직 없는 경로는 가장 가까운 있는 상위로 바꾼다.

    절대 경로로 풀리는 낱말(`~`와 환경 변수 포함)과, 첫 칸이 cwd에 실제로 있거나 `.`, `..`인 낱말을 경로로 본다.
    """
    words = {single or double for single, double in QUOTED.findall(command)} | set(WORD.findall(command))
    try:
        here = {".", "..", *os.listdir(cwd)}
    except OSError:
        here = {".", ".."}
    found: set[Path] = set()
    for word in words:
        text = os.path.expanduser(os.path.expandvars(word))
        if os.path.isabs(text) or re.split(r"[\\/]", text, maxsplit=1)[0] in here:
            path = Path(cwd, text)
            while not os.path.exists(path) and path != path.parent:
                path = path.parent
            found.add(path.resolve())
    return found


def record_command_roots(hook_input: HookInput, started: float) -> None:
    """started에 시작하는 명령에 나온 root를 남긴다. 앞선 명령이 이미 남긴 root는 그대로 둔다.

    명령이 실행되기 전에 부른다. 그래야 그 명령이 만드는 저장소(`git clone`, `git worktree add`)는 남지 않아, 새로 생긴
    파일을 모두 이 세션이 고친 것으로 보지 않는다.
    """
    cwd = Path(hook_input.cwd or os.getcwd())
    roots = {root for path in command_paths(hook_input.command, cwd) | {cwd.resolve()} for root in find_roots_above(path)[:1]}
    directory = session_dir(hook_input) / ROOTS_DIR
    for root in roots:
        directory.mkdir(parents=True, exist_ok=True)
        try:
            with open(directory / hashlib.sha256(str(root).encode("utf-8")).hexdigest(), "x", encoding="utf-8") as marker:
                marker.write(f"{started}\n{root}")
        except FileExistsError:
            continue


def read_command_roots(hook_input: HookInput) -> list[CommandRoot]:
    """남긴 root를 먼저 나온 것부터 돌려준다. 다른 명령이 지금 쓰고 있어 아직 빈 표시는 건너뛴다."""
    found: list[CommandRoot] = []
    for marker in (session_dir(hook_input) / ROOTS_DIR).glob("*"):
        since, _, root = marker.read_text(encoding="utf-8").partition("\n")
        if root:
            found.append(CommandRoot(Path(root), float(since)))
    return sorted(found, key=lambda item: item.since)
