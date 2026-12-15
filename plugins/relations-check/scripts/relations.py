"""관계 파일을 읽고, 한 파일과 묶인 파일을 찾는다.

관계 파일(`docs/relations.json`)의 형식과 뜻은 이 플러그인의 README.ko.md '관계 파일'이 정한다.
파일 시스템을 읽는 함수는 이름이 find_, read_, scan_으로 시작하고, 나머지는 받은 값만 다룬다.
"""

from __future__ import annotations

import json
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, cast

from json_values import json_list, json_object, string_tuple

# README.ko.md '관계 파일'이 정한 위치. docs/를 가진 디렉터리가 관계의 경로 기준(root)이다.
RELATIONS_FILE = Path("docs") / "relations.json"
KINDS = ("doc-doc", "doc-code", "code-code")
TOP_KEYS = {"$comment", "version", "relations", "pair_tags", "scan", "ignore"}
RELATION_KEYS = {"from", "to", "kind", "why", "from_part", "to_part"}
PLACEHOLDER_NAME = re.compile(r"[a-z][a-z0-9_]*\Z")
PAIR_WHY = ("Same document in another language or its guide (name pair); "
            "a change on one side usually needs the matching change on the other.")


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


@dataclass(frozen=True)
class Link:
    """한 파일과 묶인 상대 하나.

    target은 보여 줄 경로나 패턴(가리키는 부분이 있으면 그것까지), files는 target이 가리키는
    실제 파일이다(root 기준 상대 경로). via는 "relation"이나 "pair"다.
    """

    target: str
    files: tuple[str, ...]
    why: str
    via: str


@dataclass(frozen=True)
class Unmatched:
    """관계의 한쪽 끝이 실제 파일을 하나도 가리키지 않는 곳. key는 "from"이나 "to"다."""

    index: int
    key: str
    pattern: str


@dataclass(frozen=True)
class Pending:
    """바뀐 파일 하나와, 함께 바뀌지 않은 상대들."""

    changed: str
    links: tuple[Link, ...]


# ---------------------------------------------------------------- 패턴

def pattern_problems(pattern: object) -> list[str]:
    """경로 패턴이 README.ko.md '경로 패턴'에 맞지 않는 까닭들을 돌려준다. 맞으면 빈 목록이다."""
    if not isinstance(pattern, str) or not pattern:
        return ["must be a non-empty string"]
    problems: list[str] = []
    if pattern.startswith("/") or pattern.startswith("~"):
        problems.append(f"{pattern!r} must be relative to the directory holding docs/relations.json")
    if ".." in pattern.split("/"):
        problems.append(f"{pattern!r} must not climb with '..'")
    rest = pattern
    while "{" in rest or "}" in rest:
        start, end = rest.find("{"), rest.find("}")
        if start == -1 or end < start:
            problems.append(f"{pattern!r} has an unmatched brace")
            break
        if not PLACEHOLDER_NAME.match(rest[start + 1:end]):
            problems.append(f"{pattern!r} has a placeholder that is not lower_snake_case")
        rest = rest[end + 1:]
    return problems


def _normalized(pattern: str) -> str:
    """끝이 '/'인 패턴(디렉터리)을 그 아래 모든 파일로 바꾼다."""
    return pattern + "**" if pattern.endswith("/") else pattern


def pattern_regex(pattern: str) -> re.Pattern[str]:
    """패턴을 경로 전체에 맞는 정규식으로 바꾼다. {이름}은 같은 이름의 그룹으로 값을 잡는다."""
    pattern = _normalized(pattern)
    parts: list[str] = []
    seen: set[str] = set()
    index = 0
    while index < len(pattern):
        if pattern.startswith("**/", index):
            parts.append("(?:.*/)?")
            index += 3
        elif pattern.startswith("**", index):
            parts.append(".*")
            index += 2
        elif pattern[index] == "*":
            parts.append("[^/]*")
            index += 1
        elif pattern[index] == "{":
            end = pattern.index("}", index)
            name = pattern[index + 1:end]
            parts.append(f"(?P={name})" if name in seen else f"(?P<{name}>[^/]+)")
            seen.add(name)
            index = end + 1
        else:
            parts.append(re.escape(pattern[index]))
            index += 1
    return re.compile("".join(parts) + r"\Z")


def match(pattern: str, rel_path: str) -> dict[str, str] | None:
    """rel_path가 pattern에 맞으면 {이름} 자리에 잡힌 값을, 맞지 않으면 None을 돌려준다."""
    found = pattern_regex(pattern).match(rel_path)
    return None if found is None else found.groupdict()


def expand(pattern: str, bindings: dict[str, str]) -> str:
    """{이름}을 잡힌 값으로 채운다. 값이 없는 {이름}은 '*'(한 칸 아무 이름)로 둔다."""
    return re.sub(r"\{([a-z][a-z0-9_]*)\}", lambda m: bindings.get(m.group(1), "*"),
                  _normalized(pattern))


def has_wildcard(pattern: str) -> bool:
    return "*" in pattern


# ---------------------------------------------------------------- 관계 파일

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
    # 모르는 키는 막았고, 남은 키의 값은 모두 위에서 문자열임을 확인했다. 형식 검사기는 그 확인을 따라가지 못해 cast로 적는다.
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


def find_root(path: Path) -> Path | None:
    """path에서 위로 올라가며 관계 파일을 가진 첫 디렉터리를 찾는다. 없으면 None."""
    start = path if path.is_dir() else path.parent
    for directory in (start, *start.parents):
        if (directory / RELATIONS_FILE).is_file():
            return directory
    return None


def find_roots(starts: Iterable[Path]) -> list[Path]:
    """starts마다 관계 파일을 가진 root를 찾아, 겹치지 않게 처음 나온 순서로 돌려준다. 없는 경로는 건너뛴다."""
    roots: list[Path] = []
    for start in starts:
        root = find_root(start.resolve()) if start.exists() else None
        if root is not None and root not in roots:
            roots.append(root)
    return roots


def read_config(root: Path) -> Config:
    """root의 관계 파일을 읽어 검사한다. JSON이 아니거나 형식이 틀리면 ConfigError."""
    path = root / RELATIONS_FILE
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        raise ConfigError(f"{path}: not JSON ({error})") from None
    return parse_config(root, data)


# ---------------------------------------------------------------- 묶인 상대

def pair_names(rel_path: str, tags: tuple[str, ...]) -> list[str]:
    """이름 규칙으로 rel_path와 쌍을 이루는 이름들(자신 제외)을 돌려준다.

    `X.md`, `X.<tag>.md`, `X.guide.<tag>.md`가 한 묶음이다. `.md`가 아니면 빈 목록이다.
    """
    if not rel_path.endswith(".md"):
        return []
    stem = rel_path[:-3]
    for tag in tags:
        for suffix in (f".guide.{tag}", f".{tag}"):
            if stem.endswith(suffix):
                stem = stem[:-len(suffix)]
                break
        else:
            continue
        break
    names = [f"{stem}.md"]
    for tag in tags:
        names += [f"{stem}.{tag}.md", f"{stem}.guide.{tag}.md"]
    return [name for name in names if name != rel_path]


def related_patterns(config: Config, rel_path: str) -> list[tuple[str, str, str]]:
    """rel_path가 한쪽 끝에 맞는 관계마다 (다른 쪽 패턴, 그쪽이 가리키는 부분, why)를 돌려준다.

    다른 쪽 패턴의 {이름}은 rel_path에서 잡힌 값으로 채운다. 관계는 양쪽 방향으로 본다.
    """
    found: list[tuple[str, str, str]] = []
    for relation in config.relations:
        sides = ((relation.source, relation.target, relation.target_part),
                 (relation.target, relation.source, relation.source_part))
        for here, there, part in sides:
            bindings = match(here, rel_path)
            if bindings is not None:
                found.append((expand(there, bindings), part, relation.why))
    return found


def display(pattern: str, part: str) -> str:
    return f"`{pattern}`" + (f" {part}" if part else "")


def _glob_pattern(pattern: str) -> str:
    # Python 3.12까지 끝이 '**'인 glob은 디렉터리만 돌려준다. 파일까지 얻으려고 '/*'를 붙인다.
    return pattern + "/*" if pattern.endswith("**") else pattern


def scan_files(root: Path, pattern: str) -> tuple[str, ...]:
    """pattern이 가리키는 root 아래 실제 파일들(상대 경로, 정렬)을 찾는다. ignore는 보지 않는다."""
    if not has_wildcard(pattern):
        return (pattern,) if (root / pattern).is_file() else ()
    return tuple(sorted(p.relative_to(root).as_posix()
                        for p in root.glob(_glob_pattern(pattern)) if p.is_file()))


def is_ignored(config: Config, rel_path: str) -> bool:
    """rel_path가 ignore 패턴 가운데 하나에 맞는지 본다. 맞는 파일은 플러그인이 보는 어떤 목록에도 들지 않는다."""
    return any(match(pattern, rel_path) is not None for pattern in config.ignore)


def scan_matching_files(config: Config, pattern: str) -> tuple[str, ...]:
    """pattern이 가리키는 root 아래 실제 파일 가운데 ignore에 맞지 않는 것들을 찾는다."""
    return tuple(f for f in scan_files(config.root, pattern) if not is_ignored(config, f))


def scan_links(config: Config, rel_path: str) -> list[Link]:
    """rel_path와 묶인 상대들을 찾는다. 관계로 묶인 것이 먼저이고, 같은 상대는 한 번만 넣는다.

    rel_path가 ignore에 맞으면 빈 목록이다.
    """
    if is_ignored(config, rel_path):
        return []
    links: list[Link] = []
    covered: set[str] = set()
    for pattern, part, why in related_patterns(config, rel_path):
        files = tuple(f for f in scan_matching_files(config, pattern) if f != rel_path)
        if files and not set(files) <= covered:
            links.append(Link(display(pattern, part), files, why, "relation"))
            covered.update(files)
    for name in pair_names(rel_path, config.pair_tags):
        if name not in covered and not is_ignored(config, name) and (config.root / name).is_file():
            links.append(Link(display(name, ""), (name,), PAIR_WHY, "pair"))
            covered.add(name)
    return links


def scan_watched(config: Config) -> tuple[str, ...]:
    """scan 패턴에 맞고 ignore 패턴에 맞지 않는 파일들을 찾는다."""
    files: set[str] = set()
    for pattern in config.scan:
        files.update(scan_matching_files(config, _normalized(pattern)))
    return tuple(sorted(files))


def scan_sides(config: Config) -> dict[str, tuple[str, ...]]:
    """관계의 양쪽 끝 패턴마다 가리키는 실제 파일들을 찾는다. {이름}은 '*'로 두고, ignore에 맞는 파일은 뺀다."""
    sides: dict[str, tuple[str, ...]] = {}
    for relation in config.relations:
        for side in (relation.source, relation.target):
            if side not in sides:
                sides[side] = scan_matching_files(config, expand(side, {}))
    return sides


def unmatched_sides(config: Config, sides: dict[str, tuple[str, ...]]) -> list[Unmatched]:
    """sides(scan_sides의 결과)에서 아무 파일도 가리키지 않는 관계의 끝을 고른다.

    가리키던 파일이 지워지거나 옮겨져 관계가 더는 아무것도 검사하지 못하는 곳이다(README.ko.md '훅', '명령').
    """
    found: list[Unmatched] = []
    for index, relation in enumerate(config.relations):
        for key, side in (("from", relation.source), ("to", relation.target)):
            if not sides.get(side):
                found.append(Unmatched(index, key, side))
    return found


def scan_related(config: Config, sides: dict[str, tuple[str, ...]]) -> tuple[str, ...]:
    """관계의 양쪽 끝이 가리키는 파일(sides)과 scan 대상을 합친다. 바뀐 파일을 모을 때 쓴다."""
    files = set(scan_watched(config))
    for found in sides.values():
        files.update(found)
    return tuple(sorted(files))


def mention_regex(root: Path, rel_path: str) -> re.Pattern[str]:
    """글 안에서 rel_path를 가리키는 표기를 찾는 정규식. root의 절대 경로나 `~/…` 접두는 있어도 된다.

    경로가 이어지는 글자는 ASCII 영문자, 숫자, '_', '-'로 본다(re.ASCII). 한국어 조사처럼
    경로 바로 뒤에 붙는 다른 글자는 경로를 끝낸다.
    """
    prefixes = [re.escape(root.as_posix() + "/")]
    try:
        prefixes.append(re.escape("~/" + root.relative_to(Path.home()).as_posix() + "/"))
    except ValueError:
        pass
    return re.compile(r"(?<![\w/.-])(?:" + "|".join(prefixes) + r")?" + re.escape(rel_path) + r"(?![\w-])",
                      re.ASCII)


def scan_mentions_of(config: Config, skips: dict[str, set[str]]) -> dict[str, list[str]]:
    """skips의 경로마다, scan 대상 가운데 글에서 그 경로를 이름으로 적은 파일들을 찾는다.

    skips는 찾을 경로와 그 경로에서 뺄 파일들이다. scan 대상은 경로가 여럿이어도 한 번씩만 읽는다.
    ignore에 맞는 경로는 빈 목록이다.
    """
    found: dict[str, list[str]] = {rel_path: [] for rel_path in skips}
    needles = {rel_path: mention_regex(config.root, rel_path) for rel_path in skips
               if not is_ignored(config, rel_path)}
    if not needles:
        return found
    for name in scan_watched(config):
        try:
            text = (config.root / name).read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        for rel_path, needle in needles.items():
            if name != rel_path and name not in skips[rel_path] and needle.search(text):
                found[rel_path].append(name)
    return found


def scan_mentions(config: Config, rel_path: str, skip: set[str]) -> list[str]:
    """scan 대상 가운데 글에서 rel_path를 이름으로 적은 파일들을 찾는다. skip에 든 파일은 뺀다."""
    return scan_mentions_of(config, {rel_path: skip})[rel_path]


def pending_links(changed: set[str], links_by_file: dict[str, list[Link]]) -> list[Pending]:
    """바뀐 파일마다, 가리키는 파일이 하나도 바뀌지 않은 상대만 남긴다."""
    result: list[Pending] = []
    for name in sorted(links_by_file):
        if name not in changed:
            continue
        left = tuple(link for link in links_by_file[name]
                     if link.files and not set(link.files) & changed)
        if left:
            result.append(Pending(name, left))
    return result
