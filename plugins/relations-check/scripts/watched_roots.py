"""이 세션이 지켜보는 root와, root마다 언제 시작한 명령부터 보는지를 세션 자료에 남긴다.

셸 명령에 한 번 나온 root는 세션이 끝날 때까지 지켜본다(README.ko.md '훅'). root에서는 관계 파일이 생긴 뒤에 시작한 명령만
본다. 그래서 저장소를 새로 만드는 명령(예: `git clone`)이 만든 파일은 바뀐 파일로 보지 않는다. 관계 파일은 세션 동안 고쳐질
수 있으므로, root를 처음 볼 때 관계 파일이 마지막으로 바뀐 시각을 남겨 생긴 때로 쓴다.

root마다 표시 파일 하나를 '없을 때만 만들기'로 남긴다. 동시에 시작한 명령이 서로 덮어쓰지 않는다.
"""

from __future__ import annotations

import hashlib
from pathlib import Path
from typing import Iterable, Mapping

from calls import changed_at
from relations import RELATIONS_FILE
from session import HookInput, session_dir

ROOTS_DIR = "relations-check-watched-roots"


def _appeared_at(root: Path) -> float:
    """처음 보는 root의 관계 파일이 생긴 때. 관계 파일이 마지막으로 바뀐 때로 본다."""
    return changed_at((root / RELATIONS_FILE).stat())


def watch_start(root: Path, watched: Mapping[Path, float]) -> float:
    """root에서는 이때부터 시작한 명령만 본다. watched는 read_watched_roots의 결과이고, 거기 없는 root는 지금 처음 본다."""
    return watched[root] if root in watched else _appeared_at(root)


def record_watched_roots(hook_input: HookInput, roots: Iterable[Path]) -> None:
    """처음 보는 roots를 남긴다. 다른 명령이 먼저 남긴 root는 그대로 둔다."""
    directory = session_dir(hook_input) / ROOTS_DIR
    for root in roots:
        since = _appeared_at(root)
        directory.mkdir(parents=True, exist_ok=True)
        try:
            with open(directory / hashlib.sha256(str(root).encode("utf-8")).hexdigest(), "x", encoding="utf-8") as marker:
                marker.write(f"{since}\n{root}")
        except FileExistsError:
            continue


def read_watched_roots(hook_input: HookInput) -> dict[Path, float]:
    """남긴 root마다 관계 파일이 생긴 때. 다른 명령이 지금 쓰고 있어 아직 빈 표시는 건너뛴다."""
    watched: dict[Path, float] = {}
    for marker in (session_dir(hook_input) / ROOTS_DIR).glob("*"):
        since, _, root = marker.read_text(encoding="utf-8").partition("\n")
        if root:
            watched[Path(root)] = float(since)
    return watched
