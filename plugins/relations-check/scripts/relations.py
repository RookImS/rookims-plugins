"""관계 파일을 찾아 읽고, 형식을 검사해 Config로 만든다.

관계 파일(`docs/relations.json`)의 형식과 뜻은 이 플러그인의 README.ko.md '관계 파일'이 정한다.
파일 시스템을 읽는 함수는 이름이 find_, read_로 시작하고, 나머지는 받은 값만 다룬다.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, cast

from json_values import json_list, json_object, string_tuple
from patterns import pattern_problems

# README.ko.md '관계 파일'이 정한 위치. docs/를 가진 디렉터리가 관계의 경로 기준(root)이다.
RELATIONS_FILE = Path("docs") / "relations.json"
VERSION = 2
TOP_KEYS = {"$comment", "version", "relations", "pair_tags", "scan", "ignore"}
CHECK_KEYS = {"check", "why", "part", "must", "both"}


class ConfigError(ValueError):
    """관계 파일이 형식에 맞지 않을 때. 메시지는 문제마다 한 줄이다."""


@dataclass(frozen=True)
class Relation:
    """changed가 바뀌면 check를 확인하게 하는 관계 하나. 두 값은 경로 패턴이다."""

    place: str  # 관계 파일에서 이 관계가 적힌 자리. 문제를 알릴 때 쓴다.
    changed: str
    check: str
    why: str
    part: str = ""  # check에서 볼 부분
    must: bool = False  # 필수 관계인지
    both: bool = False  # check가 바뀌었을 때도 changed를 확인하게 하는지


@dataclass(frozen=True)
class Config:
    root: Path
    relations: tuple[Relation, ...]
    pair_tags: tuple[str, ...]
    scan: tuple[str, ...]
    ignore: tuple[str, ...]


def _relation(place: str, changed: str, value: object) -> tuple[Relation | None, list[str]]:
    """목록의 항목 하나를 Relation으로 만든다. place는 그 항목의 자리, changed는 목록의 키다."""
    item = json_object(value)
    if item is None:
        return None, ["must be an object"]
    problems = [f"unknown key {key!r}" for key in sorted(set(item) - CHECK_KEYS)]
    problems += [f"missing {key!r}" for key in ("check", "why") if key not in item]
    if problems:
        return None, problems
    check, why, part = item["check"], item["why"], item.get("part", "")
    must, both = item.get("must", False), item.get("both", False)
    problems += [f"check: {p}" for p in pattern_problems(check)]
    if not isinstance(why, str) or not why.strip():
        problems.append("why must say what goes wrong in the checked file")
    if not isinstance(part, str):
        problems.append("part must be a string")
    problems += [f"{key} must be true or false" for key, flag in (("must", must), ("both", both))
                 if not isinstance(flag, bool)]
    if problems:
        return None, problems
    # 타입은 모두 위에서 확인했다. 타입 검사기는 목록에 모은 문제를 따라가지 못하므로, 확인한 타입을 cast로 알려 준다.
    return Relation(place, changed, cast(str, check), cast(str, why).strip(), cast(str, part),
                    cast(bool, must), cast(bool, both)), []


def _relations(value: object) -> tuple[tuple[Relation, ...], list[str]]:
    """relations의 값을 읽는다. 키는 고친 파일이고, 값은 그때 확인할 파일의 목록이다."""
    lists = json_object(value)
    if lists is None:
        return (), ["relations must be an object that lists, for each changed file, the files to check"]
    relations: list[Relation] = []
    problems: list[str] = []
    for changed, checks in lists.items():
        name = f"relations[{json.dumps(changed, ensure_ascii=False)}]"
        problems += [f"{name}: {p}" for p in pattern_problems(changed)]
        items = json_list(checks)
        if not items:
            problems.append(f"{name}: must be a non-empty list")
            continue
        for index, item in enumerate(items):
            place = f"{name}[{index}]"
            relation, found = _relation(place, changed, item)
            problems += [f"{place}: {p}" for p in found]
            if relation is not None:
                relations.append(relation)
    return tuple(relations), problems


def _strings(data: dict[str, object], key: str) -> tuple[tuple[str, ...], list[str]]:
    strings = string_tuple(data.get(key, []))
    if strings is None or not all(strings):
        return (), [f"{key} must be a list of non-empty strings"]
    return strings, []


def parse_config(root: Path, data: object) -> Config:
    """관계 파일의 내용을 검사해 Config로 만든다. 맞지 않는 곳이 있으면 모두 모아 ConfigError로 알린다."""
    fields = json_object(data)
    if fields is None:
        raise ConfigError("the top level must be an object")
    problems = [f"unknown key {key!r}" for key in sorted(set(fields) - TOP_KEYS)]
    if fields.get("version") != VERSION:
        problems.append(f"version must be {VERSION}")
    relations, found = _relations(fields.get("relations"))
    problems.extend(found)
    lists: dict[str, tuple[str, ...]] = {}
    for key in ("pair_tags", "scan", "ignore"):
        lists[key], found = _strings(fields, key)
        problems.extend(found)
    for pattern in lists["scan"] + lists["ignore"]:
        problems.extend(f"scan/ignore: {p}" for p in pattern_problems(pattern))
    if problems:
        raise ConfigError("\n".join(problems))
    return Config(root, relations, lists["pair_tags"], lists["scan"], lists["ignore"])


def find_roots_above(path: Path) -> list[Path]:
    """path에서 위로 올라가며 관계 파일을 가진 디렉터리를 모두 찾는다. 가까운 것이 먼저 온다."""
    start = path if path.is_dir() else path.parent
    return [directory for directory in (start, *start.parents) if (directory / RELATIONS_FILE).is_file()]


def find_roots(paths: Iterable[Path]) -> list[Path]:
    """paths마다 위쪽에 있는 root를 모두 찾아, 겹치지 않게 안쪽 것부터 돌려준다."""
    return sorted({root for path in paths for root in find_roots_above(path)}, key=inner_first)


def inner_first(root: Path) -> tuple[int, str]:
    """안쪽 디렉터리가 먼저 오게 하는 정렬 기준. 깊이가 같으면 이름 순서다."""
    return -len(root.parts), str(root)


def _unique_keys(pairs: list[tuple[str, object]]) -> dict[str, object]:
    """JSON 객체를 만든다. 같은 키가 두 번 나오면 ConfigError. 그대로 두면 앞의 값이 알림 없이 사라진다."""
    fields = dict(pairs)
    if len(fields) != len(pairs):
        names = [key for key, _ in pairs]
        raise ConfigError("\n".join(f"duplicate key {key!r}" for key in fields if names.count(key) > 1))
    return fields


def read_config(root: Path) -> Config:
    """root의 관계 파일을 읽어 검사한다. JSON이 아니거나 형식이 틀리면 ConfigError.

    오류의 글에는 어느 파일인지 적지 않는다. 부르는 쪽이 root의 경로와 함께 알린다.
    """
    try:
        data = json.loads((root / RELATIONS_FILE).read_text(encoding="utf-8"), object_pairs_hook=_unique_keys)
    except json.JSONDecodeError as error:
        raise ConfigError(f"not JSON ({error})") from None
    return parse_config(root, data)


def read_valid_configs(roots: Iterable[Path]) -> list[Config]:
    """roots의 관계 파일을 받은 순서대로 읽는다. 형식에 맞지 않는 것은 건너뛴다."""
    configs: list[Config] = []
    for root in roots:
        try:
            configs.append(read_config(root))
        except ConfigError:
            continue
    return configs
