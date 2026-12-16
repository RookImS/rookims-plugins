"""한 파일과 묶인 상대, 그 파일의 경로를 글로 적은 파일, 함께 바뀌지 않은 상대를 찾는다.

무엇이 묶이는지(관계, 이름 쌍)와 scan, ignore의 뜻은 이 플러그인의 README.ko.md '관계 파일'이 정한다.
파일 시스템을 읽는 함수는 이름이 scan_으로 시작하고, 나머지는 받은 값만 다룬다.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

from patterns import expand, file_pattern, has_wildcard, match
from relations import Config

PAIR_WHY = ("Same document in another language or its guide (name pair); "
            "a change on one side usually needs the matching change on the other.")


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
        files.update(scan_matching_files(config, file_pattern(pattern)))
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
