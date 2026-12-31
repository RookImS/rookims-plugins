"""막으면서 열어 보게 한 필수 관계와, 그 뒤에 상대를 열었는지를 세션 자료에 남긴다.

언제 묻고 무엇을 연 것으로 보는지는 이 플러그인의 README.ko.md '훅'이 정한다. 동시에 실행되는 훅이 서로의 변경을
덮어쓰지 않게, 물은 목록은 Stop 훅만 쓰고, 상대를 연 도구의 훅은 관계마다 표시 파일 하나를 만든다.
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Callable, Iterable, Sequence

from command_paths import CommandPath, names_any
from json_values import json_list, json_object, string_tuple
from session import HookInput, session_dir

ASKED_NAME = "relations-check-asked.json"
OPENED_DIR = "relations-check-opened"


@dataclass(frozen=True)
class Asked:
    """열어 보게 한 필수 관계 하나. changed는 root 기준 경로, target은 보여 줄 상대, files는 상대 파일의 절대 경로다."""

    root: str
    changed: str
    target: str
    why: str
    files: tuple[str, ...]


def write_asked(hook_input: HookInput, asked: Sequence[Asked]) -> None:
    """이번에 물은 목록으로 바꾸고, 앞서 연 표시를 지운다. 물은 것이 없으면 목록도 지운다."""
    directory = session_dir(hook_input)
    shutil.rmtree(directory / OPENED_DIR, ignore_errors=True)
    path = directory / ASKED_NAME
    if not asked:
        path.unlink(missing_ok=True)
        return
    directory.mkdir(parents=True, exist_ok=True)
    temp = path.with_name(f".{path.name}.tmp")
    temp.write_text(json.dumps([asdict(item) for item in asked], ensure_ascii=False), encoding="utf-8")
    os.replace(temp, path)


def parse_asked(data: object) -> tuple[Asked, ...]:
    """물은 목록의 내용을 Asked로 만든다. 형식이 다르면 ValueError."""
    asked: list[Asked] = []
    for item in json_list(data) or []:
        fields = json_object(item) or {}
        files = string_tuple(fields.get("files"))
        texts = string_tuple([fields.get(key) for key in ("root", "changed", "target", "why")])
        if files is None or texts is None:
            raise ValueError(f"{ASKED_NAME}: each item must hold root, changed, target, why and files")
        root, changed, target, why = texts
        asked.append(Asked(root, changed, target, why, files))
    return tuple(asked)


def read_asked(hook_input: HookInput) -> tuple[Asked, ...]:
    """물은 목록을 읽는다. 물은 것이 없으면 빈 튜플이다."""
    try:
        return parse_asked(json.loads((session_dir(hook_input) / ASKED_NAME).read_text(encoding="utf-8")))
    except FileNotFoundError:
        return ()


def _marker(hook_input: HookInput, item: Asked) -> Path:
    name = hashlib.sha256(f"{item.root}::{item.changed}::{item.target}".encode("utf-8")).hexdigest()
    return session_dir(hook_input) / OPENED_DIR / name


def mark_opened(hook_input: HookInput, opened: Callable[[Asked], bool]) -> None:
    """물은 관계 가운데 아직 열지 않은 것에서, opened가 참인 것에 연 표시를 남긴다."""
    for item in unopened(hook_input):
        if opened(item):
            marker = _marker(hook_input, item)
            marker.parent.mkdir(parents=True, exist_ok=True)
            marker.touch()


def unopened(hook_input: HookInput) -> tuple[Asked, ...]:
    """물은 뒤에 상대를 열지 않은 관계."""
    return tuple(item for item in read_asked(hook_input) if not _marker(hook_input, item).exists())


def includes(place: Path, item: Asked) -> bool:
    """place가 item의 상대 파일이거나, 그 파일을 담은 디렉터리인지."""
    return any(Path(file).is_relative_to(place) for file in item.files)


def names_file(paths: Iterable[CommandPath], item: Asked) -> bool:
    """셸 명령에 적힌 paths에 item의 상대 파일이 있는지. 상대가 여럿이면 그 파일들을 함께 담은 디렉터리를 적은 것도 본다.

    root를 적은 것은 보지 않는다. 그 안의 어느 파일을 다루든 명령에 적히는 곳이라, 상대를 열었다는 뜻이 되지 않는다.
    """
    targets = [Path(file) for file in item.files]
    if len(targets) > 1:
        shared = Path(os.path.commonpath(targets))
        if shared != Path(item.root):
            targets.append(shared)
    return names_any(paths, targets)
