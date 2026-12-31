"""셸 명령의 글에서 경로로 읽히는 것을 찾는다.

지켜볼 곳을 정하는 데만 쓴다. 명령이 무엇을 고치는지는 따지지 않고, 실제로 바뀐 파일은 그곳에서 수정 시각으로 찾는다
(calls.py). 언제 어느 root를 보는지는 README.ko.md '훅'이 정한다.
"""

from __future__ import annotations

import os
import re
from pathlib import Path

# 셸에서 낱말을 나누거나 값을 잇는 글자로 나눈 것. Windows의 드라이브 글자(`C:\…`)는 나누지 않는다.
WORD = re.compile(r"""(?:[A-Za-z]:(?=[\\/]))?[^\s'"`;&|<>()=,:]+""")
# 빈칸이 든 경로는 따옴표로 묶인다.
QUOTED = re.compile(r"""'([^'\n]+)'|"([^"\n]+)\"""")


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
