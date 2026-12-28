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
KINDS = ("doc-doc", "doc-code", "code-code")
TOP_KEYS = {"$comment", "version", "relations", "pair_tags", "scan", "ignore"}
RELATION_KEYS = {"from", "to", "kind", "why", "from_part", "to_part"}


class ConfigError(ValueError):
    """관계 파일이 형식에 맞지 않을 때. 메시지는 문제마다 한 줄이다."""


@dataclass(frozen=True)
class Relation:
    source: str
    target: str
    kind: str
    why: str
    source_part: str = ""
    target_part: str = ""


@dataclass(frozen=True)
class Config:
    root: Path
    relations: tuple[Relation, ...]
    pair_tags: tuple[str, ...]
    scan: tuple[str, ...]
    ignore: tuple[str, ...]


def _relation(value: object) -> tuple[Relation | None, list[str]]:
    item = json_object(value)
    if item is None:
        return None, ["must be an object"]
    problems = [f"unknown key {key!r}" for key in sorted(set(item) - RELATION_KEYS)]
    for key in ("from", "to", "kind", "why"):
        if key not in item:
            problems.append(f"missing {key!r}")
    if problems:
        return None, problems
    for key in ("from", "to"):
        problems.extend(f"{key}: {p}" for p in pattern_problems(item[key]))
    if item["kind"] not in KINDS:
        problems.append(f"kind must be one of {', '.join(KINDS)}")
    if not isinstance(item["why"], str) or not item["why"].strip():
        problems.append("why must say what goes wrong on one side when the other changes")
    for key in ("from_part", "to_part"):
        if not isinstance(item.get(key, ""), str):
            problems.append(f"{key} must be a string")
    if problems:
        return None, problems
    # 모르는 키는 막았고, 남은 키의 값은 모두 위에서 문자열임을 확인했다. 타입 검사기는 그 확인을 따라가지 못하므로, 확인한 타입을 cast로 알려 준다.
    text = cast("dict[str, str]", item)
    return Relation(text["from"], text["to"], text["kind"], text["why"].strip(),
                    text.get("from_part", ""), text.get("to_part", "")), []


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
    if fields.get("version") != 1:
        problems.append("version must be 1")
    items = json_list(fields.get("relations"))
    if items is None:
        problems.append("relations must be a list")
        items = []
    relations: list[Relation] = []
    for index, item in enumerate(items):
        relation, found = _relation(item)
        problems.extend(f"relations[{index}]: {p}" for p in found)
        if relation is not None:
            relations.append(relation)
    lists: dict[str, tuple[str, ...]] = {}
    for key in ("pair_tags", "scan", "ignore"):
        lists[key], found = _strings(fields, key)
        problems.extend(found)
    for pattern in lists["scan"] + lists["ignore"]:
        problems.extend(f"scan/ignore: {p}" for p in pattern_problems(pattern))
    if problems:
        raise ConfigError("\n".join(problems))
    return Config(root, tuple(relations), lists["pair_tags"], lists["scan"], lists["ignore"])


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


def read_config(root: Path) -> Config:
    """root의 관계 파일을 읽어 검사한다. JSON이 아니거나 형식이 틀리면 ConfigError.

    오류의 글에는 어느 파일인지 적지 않는다. 부르는 쪽이 root의 경로와 함께 알린다.
    """
    try:
        data = json.loads((root / RELATIONS_FILE).read_text(encoding="utf-8"))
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
