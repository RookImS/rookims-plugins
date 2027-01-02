"""여러 프로세스가 함께 쓰는 JSON 파일을 읽고 쓴다.

Claude Code는 훅을 동시에 여럿 실행하므로, 한 훅이 읽고 고쳐 쓰는 사이에 다른 훅이 끼어들 수 있다. 읽고 고쳐 쓰는 동안은
locked로 막고, 쓸 때는 다 쓴 파일로 한 번에 바꿔 넣어 반쯤 쓴 내용이 남지 않게 한다.
"""

from __future__ import annotations

import fcntl
import os
from contextlib import contextmanager
from pathlib import Path
from typing import Generator, Optional, TypeVar

from typed_json.typed_json import from_json, to_json

Value = TypeVar("Value")


@contextmanager
def locked(path: Path) -> Generator[None, None, None]:
    """path를 고쳐 쓰는 동안 같은 path를 잠그려는 다른 프로세스를 기다리게 한다. 디렉터리가 없으면 만든다."""
    path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with open(f"{path}.lock", "w", encoding="utf-8") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)  # 파일을 닫거나 프로세스가 끝나면 풀린다
        yield


def read_json_file(shape: type[Value], path: Path) -> Optional[Value]:
    """path에 적힌 값. 파일이 없으면 None, 적힌 타입과 다르면 ValueError."""
    try:
        text = path.read_text(encoding="utf-8")
    except FileNotFoundError:
        return None
    return from_json(shape, text)


def read_record(shape: type[Value], path: Path) -> Optional[Value]:
    """앞선 훅이 write_json_file로 path에 적어 둔 값. 파일이 없거나 읽을 수 없으면 None.

    세션 도중에 플러그인을 다른 버전으로 바꾸면 기록의 모양이 달라질 수 있다. 읽을 수 없는 기록 때문에 실패하면 다시 적지도 못해, 그 뒤의
    훅이 모두 실패한다.
    """
    try:
        return read_json_file(shape, path)
    except ValueError:
        return None


def write_json_file(path: Path, value: object) -> None:
    """path의 내용을 value로 한 번에 바꾼다."""
    written = Path(f"{path}.{os.getpid()}")
    written.write_text(to_json(value), encoding="utf-8")
    os.replace(written, path)
