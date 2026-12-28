"""세션에서 볼 관계 파일을 모으고, 관계 파일마다 지켜볼 파일을 찾는다.

관계 파일이 여럿일 때 무엇을 보는지는 이 플러그인의 README.ko.md '관계 파일이 여럿일 때'가 정한다.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import Iterable

from links import is_related, scan_related, scan_sides
from relations import RELATIONS_FILE, Config, find_roots_above, inner_first, read_valid_configs


@dataclass(frozen=True)
class Scope:
    """관계 파일 하나와, 그 관계 파일이 보는 파일들."""

    config: Config
    sides: dict[str, tuple[str, ...]]  # 관계의 끝마다 가리키는 파일(scan_sides의 결과)
    related: tuple[str, ...]           # 관계가 가리키는 파일과 scan 범위의 파일(scan_related의 결과)


def nested_roots(scope: Scope) -> list[Path]:
    """scope가 보는 파일 가운데 있는 다른 관계 파일들의 root."""
    suffix = f"/{RELATIONS_FILE.as_posix()}"
    return [scope.config.root / name[:-len(suffix)] for name in scope.related if name.endswith(suffix)]


def find_watching_roots(root: Path) -> list[Path]:
    """root의 위쪽에 있는 관계 파일 가운데, root의 관계 파일을 보는 것들의 root를 찾는다."""
    file = root / RELATIONS_FILE
    return [config.root for config in read_valid_configs(find_roots_above(root.parent))
            if is_related(config, file.relative_to(config.root).as_posix())]


def scan_scopes(starts: Iterable[Path]) -> list[Scope]:
    """starts마다 가장 가까운 관계 파일과, 그 관계 파일에 이어진 안쪽·바깥쪽 관계 파일을 모두 읽는다.

    안쪽 관계 파일이 바깥쪽 관계 파일이 보는 범위 안에 있으면 둘은 이어져 있다. 저장소 안에 만든 다른 작업 사본(git
    worktree)처럼 바깥쪽이 보지 않는 곳의 관계 파일은 이어지지 않아, 그 사본에서 일하는 동안 바깥쪽 파일을 지켜보지 않는다.
    결과는 안쪽 root가 먼저 온다. 없는 경로와 형식에 맞지 않는 관계 파일은 건너뛴다.
    """
    waiting = [root for start in starts if start.exists() for root in find_roots_above(start.resolve())[:1]]
    seen: set[Path] = set()
    scopes: list[Scope] = []
    while waiting:
        root = waiting.pop()
        if root in seen:
            continue
        seen.add(root)
        for config in read_valid_configs([root]):
            sides = scan_sides(config)
            scope = Scope(config, sides, scan_related(config, sides))
            scopes.append(scope)
            waiting += nested_roots(scope)
        waiting += find_watching_roots(root)
    return sorted(scopes, key=lambda scope: inner_first(scope.config.root))
