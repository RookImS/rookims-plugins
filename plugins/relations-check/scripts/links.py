"""한 파일과 묶인 상대, 그 파일의 경로를 글로 적은 파일, 함께 바뀌지 않은 상대를 찾는다.

무엇이 묶이는지(관계, 이름 쌍)와 scan, ignore의 뜻은 이 플러그인의 README.ko.md '관계 파일'이 정한다.
파일 시스템을 읽는 함수는 이름이 scan_으로 시작하고, 나머지는 받은 값만 다룬다.
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Iterator, Sequence

from patterns import covers_directory, expand, file_pattern, has_wildcard, match
from relations import Config

PAIR_WHY = ("Same document in another language or its guide (name pair); "
            "a change on one side usually needs the matching change on the other.")
MUST, RELATION, PAIR = "must", "relation", "pair"


@dataclass(frozen=True)
class Link:
    """한 파일과 묶인 상대 하나.

    target은 보여 줄 경로나 패턴(가리키는 부분이 있으면 그것까지), files는 target이 가리키는
    실제 파일이다(root 기준 상대 경로). via는 "must"(필수 관계), "relation"(그 밖의 관계), "pair"(이름 쌍) 가운데 하나다.
    """

    target: str
    files: tuple[str, ...]
    why: str
    via: str

    @property
    def must(self) -> bool:
        """상대가 함께 바뀌었어도 확인하게 할 필수 관계인지."""
        return self.via == MUST


@dataclass(frozen=True)
class Unmatched:
    """관계의 한쪽 끝이 실제 파일을 하나도 가리키지 않는 곳. place는 관계 파일에서 그 패턴이 적힌 자리다."""

    place: str
    pattern: str


@dataclass(frozen=True)
class Tied:
    """파일 하나와 묶인 상대, 그 파일의 경로를 글로 적은 파일을 root 하나에서 찾은 결과. 경로는 모두 root 기준이다."""

    root: Path
    name: str
    links: tuple[Link, ...]
    mentions: tuple[str, ...]


@dataclass(frozen=True)
class Pending:
    """바뀐 파일 하나와, 응답을 마치기 전에 확인할 상대들을 root 하나에서 찾은 결과. 경로는 모두 root 기준이다."""

    root: Path
    changed: str
    links: tuple[Link, ...]


def pair_names(rel_path: str, tags: tuple[str, ...]) -> list[str]:
    """rel_path가 바뀌면 이름 규칙에 따라 확인할 이름들을 돌려준다.

    `X.md`, `X.<tag>.md`, `X.guide.<tag>.md`가 한 묶음이다. `.md`가 아니면 빈 목록이다. 설명 문서(`X.guide.<tag>.md`)는
    원본을 설명하는 글이라 바뀌어도 나머지가 틀리게 되지 않으므로, 이때도 빈 목록이다.
    """
    if not rel_path.endswith(".md") or any(rel_path.endswith(f".guide.{tag}.md") for tag in tags):
        return []
    stem = rel_path[:-3]
    for tag in tags:
        if stem.endswith(f".{tag}"):
            stem = stem[:-len(tag) - 1]
            break
    names = [f"{stem}.md"]
    for tag in tags:
        names += [f"{stem}.{tag}.md", f"{stem}.guide.{tag}.md"]
    return [name for name in names if name != rel_path]


@dataclass(frozen=True)
class Check:
    """파일 하나가 바뀌었을 때 확인할 상대의 패턴과, 관계 파일에 적힌 설명."""

    pattern: str
    part: str
    why: str
    must: bool


def related_checks(config: Config, rel_path: str) -> list[Check]:
    """rel_path가 바뀌면 확인할 상대를 관계에서 찾는다. 필수 관계가 먼저 온다.

    상대 패턴의 {이름}은 rel_path에서 잡힌 값으로 채운다. 양방향(both) 관계는 check가 바뀌었을 때도 본다.
    """
    found: list[Check] = []
    for relation in config.relations:
        sides = [(relation.changed, relation.check, relation.part)]
        if relation.both:
            sides.append((relation.check, relation.changed, ""))
        for here, there, part in sides:
            bindings = match(here, rel_path)
            if bindings is not None:
                found.append(Check(expand(there, bindings), part, relation.why, relation.must))
    return sorted(found, key=lambda check: not check.must)


def display(pattern: str, part: str) -> str:
    return f"`{pattern}`" + (f" {part}" if part else "")


def is_ignored(config: Config, rel_path: str) -> bool:
    """rel_path가 ignore 패턴 가운데 하나에 맞는지 본다. 맞는 파일은 플러그인이 보는 어떤 목록에도 넣지 않는다."""
    return any(match(pattern, rel_path) is not None for pattern in config.ignore)


def _scan_entries(config: Config, rel_dir: str) -> Iterator[tuple[str, os.DirEntry[str]]]:
    """rel_dir 바로 아래에 있는 것들을 root 기준 상대 경로와 함께 찾는다. 열 수 없는 것(예: 자기 자신을 가리키는 링크)은 뺀다.

    ignore에 통째로 맞는 디렉터리도 뺀다. 빌드 결과처럼 파일이 많은 곳을 훑느라 셸 명령마다 도는 훅이 느려지지 않게 하기
    위해서다.
    """
    try:
        with os.scandir(config.root / rel_dir) as listing:
            entries = list(listing)
    except OSError:
        return
    for entry in entries:
        name = f"{rel_dir}/{entry.name}" if rel_dir else entry.name
        try:
            skipped = entry.is_dir() and any(covers_directory(pattern, name) for pattern in config.ignore)
        except OSError:
            continue
        if not skipped:
            yield name, entry


def _scan_directories(config: Config, rel_dir: str) -> Iterator[str]:
    """rel_dir과 그 아래의 모든 디렉터리. 심볼릭 링크로 이어진 디렉터리는 되돌아올 수 있어 넣지 않는다."""
    yield rel_dir
    for name, entry in _scan_entries(config, rel_dir):
        if entry.is_dir(follow_symlinks=False):
            yield from _scan_directories(config, name)


def _scan_along(config: Config, rel_dir: str, parts: Sequence[str]) -> Iterator[str]:
    """rel_dir에서 패턴의 칸 parts를 차례로 따라가 닿는 파일들의 root 기준 상대 경로. 같은 파일이 여러 번 나올 수 있다.

    심볼릭 링크로 이어진 디렉터리에는 `**` 칸으로는 들어가지 않고, 다른 칸으로는 들어간다(pathlib의 glob과 같다).
    칸의 일부만 `**`이면(예: `docs/a**`) 그 아래를 모두 찾으므로, 패턴에 맞는지는 부르는 쪽이 다시 본다.
    """
    part, rest = parts[0], parts[1:]
    if "**" in part:
        for directory in _scan_directories(config, rel_dir):
            yield from _scan_along(config, directory, rest or ["*"])
        return
    for name, entry in _scan_entries(config, rel_dir):
        if match(part, entry.name) is None:
            continue
        if rest and entry.is_dir():
            yield from _scan_along(config, name, rest)
        elif not rest and entry.is_file():
            yield name


def scan_matching_files(config: Config, pattern: str) -> tuple[str, ...]:
    """pattern이 가리키는 root 아래 실제 파일(상대 경로, 정렬) 가운데 ignore에 맞지 않는 것들을 찾는다."""
    if has_wildcard(pattern):
        parts = pattern.split("/")
        fixed = next(index for index, part in enumerate(parts) if has_wildcard(part))
        scanned = _scan_along(config, "/".join(parts[:fixed]), parts[fixed:])
        found = {name for name in scanned if match(pattern, name) is not None}
    elif (config.root / pattern).is_file():
        found = {pattern}
    else:
        return ()
    return tuple(sorted(name for name in found if not is_ignored(config, name)))


def scan_links(config: Config, rel_path: str) -> list[Link]:
    """rel_path가 바뀌면 확인할 상대들을 찾는다. 필수 관계, 그 밖의 관계, 이름 쌍의 차례이고, 같은 상대는 한 번만 넣는다.

    rel_path가 ignore에 맞으면 빈 목록이다.
    """
    if is_ignored(config, rel_path):
        return []
    links: list[Link] = []
    covered: set[str] = set()
    for check in related_checks(config, rel_path):
        files = tuple(f for f in scan_matching_files(config, check.pattern) if f != rel_path)
        if files and not set(files) <= covered:
            links.append(Link(display(check.pattern, check.part), files, check.why, MUST if check.must else RELATION))
            covered.update(files)
    for name in pair_names(rel_path, config.pair_tags):
        if name not in covered and not is_ignored(config, name) and (config.root / name).is_file():
            links.append(Link(display(name, ""), (name,), PAIR_WHY, PAIR))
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
        for side in (relation.changed, relation.check):
            if side not in sides:
                sides[side] = scan_matching_files(config, expand(side, {}))
    return sides


def unmatched_sides(config: Config, sides: dict[str, tuple[str, ...]]) -> list[Unmatched]:
    """sides(scan_sides의 결과)에서 아무 파일도 가리키지 않는 관계의 끝을 고른다.

    가리키던 파일이 지워지거나 옮겨져 관계가 더는 아무것도 검사하지 못하는 곳이다(README.ko.md '훅', '명령').
    """
    found: dict[tuple[str, str], Unmatched] = {}  # 한 목록의 관계는 고친 파일(키)이 같으므로, 같은 자리를 한 번만 넣는다
    for relation in config.relations:
        key = relation.place[:relation.place.rindex("[")]
        for place, side in ((key, relation.changed), (relation.place, relation.check)):
            if not sides.get(side):
                found.setdefault((place, side), Unmatched(place, side))
    return list(found.values())


def scan_related(config: Config, sides: dict[str, tuple[str, ...]]) -> tuple[str, ...]:
    """관계의 양쪽 끝이 가리키는 파일(sides)과 scan 대상을 합친다. 바뀐 파일을 모을 때 쓴다."""
    files = set(scan_watched(config))
    for found in sides.values():
        files.update(found)
    return tuple(sorted(files))


def is_related(config: Config, rel_path: str) -> bool:
    """rel_path가 scan_related에 들어갈 파일인지, 파일 시스템을 읽지 않고 경로만으로 본다."""
    patterns = [*config.scan, *(side for relation in config.relations for side in (relation.changed, relation.check))]
    return not is_ignored(config, rel_path) and any(match(pattern, rel_path) is not None for pattern in patterns)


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


def scan_mentions_of(config: Config, rel_paths: Iterable[str]) -> dict[str, list[str]]:
    """rel_paths마다, scan 대상 가운데 글에서 그 경로를 이름으로 적은 파일들을 찾는다.

    scan 대상은 경로가 여럿이어도 한 번씩만 읽는다. ignore에 맞는 경로는 빈 목록이다.
    """
    found: dict[str, list[str]] = {rel_path: [] for rel_path in rel_paths}
    needles = {rel_path: mention_regex(config.root, rel_path) for rel_path in found
               if not is_ignored(config, rel_path)}
    if not needles:
        return found
    for name in scan_watched(config):
        try:
            text = (config.root / name).read_text(encoding="utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        for rel_path, needle in needles.items():
            if name != rel_path and needle.search(text):
                found[rel_path].append(name)
    return found


def linked_files(root: Path, links: Iterable[Link]) -> set[Path]:
    """links가 가리키는 파일들의 절대 경로."""
    return {root / name for link in links for name in link.files}


def scan_links_by_root(configs: Sequence[Config], path: Path) -> list[tuple[Config, str, list[Link]]]:
    """path(절대 경로)를 담은 root마다 (Config, root 기준 상대 경로, 묶인 상대)를 찾는다.

    configs는 안쪽 root가 먼저 오게 받는다. 안쪽 root에서 찾은 상대는 바깥쪽 root에서 다시 넣지 않는다.
    이름 쌍처럼 두 관계 파일에서 모두 나오는 상대를 두 번 알리지 않기 위해서다.
    """
    found: list[tuple[Config, str, list[Link]]] = []
    covered: set[Path] = set()
    for config in configs:
        if not path.is_relative_to(config.root):
            continue
        name = path.relative_to(config.root).as_posix()
        links = [link for link in scan_links(config, name) if not linked_files(config.root, [link]) <= covered]
        covered |= linked_files(config.root, links)
        found.append((config, name, links))
    return found


def scan_tied(configs: Sequence[Config], paths: Sequence[Path]) -> list[Tied]:
    """paths(절대 경로)마다, 그 파일을 담은 root에서 묶인 상대와 그 경로를 글로 적은 파일을 찾는다.

    configs는 안쪽 root가 먼저 오게 받는다. 결과는 paths의 순서이고, 한 파일 안에서는 안쪽 root가 먼저 온다.
    한 파일에 같은 상대를 두 번 넣지 않는다. 묶인 상대와 경로를 적은 파일이 없는 root도 넣는다.
    """
    links_of = {path: scan_links_by_root(configs, path) for path in paths}
    shown = {path: {file for config, _, links in links_of[path] for file in linked_files(config.root, links)}
             for path in paths}
    mentions_of: dict[tuple[Path, Path], tuple[str, ...]] = {}
    for config in configs:
        inside = {path.relative_to(config.root).as_posix(): path for path in paths if path.is_relative_to(config.root)}
        for name, mentions in scan_mentions_of(config, inside).items():
            path = inside[name]
            mentions_of[config.root, path] = tuple(m for m in mentions if config.root / m not in shown[path])
            shown[path].update(config.root / mention for mention in mentions)
    return [Tied(config.root, name, tuple(links), mentions_of[config.root, path])
            for path in paths for config, name, links in links_of[path]]


def scan_pending(configs: Sequence[Config], changed: set[Path]) -> list[Pending]:
    """바뀐 파일(changed, 절대 경로)마다, 응답을 마치기 전에 확인할 상대만 남긴다.

    필수 관계의 상대는 함께 바뀌었어도 남긴다. 고치면서 일부를 빠뜨렸을 수 있기 때문이다. 나머지는 가리키는 파일이 하나도
    바뀌지 않았을 때만 남긴다.

    configs는 안쪽 root가 먼저 오게 받는다. 한 파일의 상대를 root마다 따로 담는다.
    """
    result: list[Pending] = []
    for path in sorted(changed):
        for config, name, links in scan_links_by_root(configs, path):
            left = tuple(link for link in links if link.must or not linked_files(config.root, [link]) & changed)
            if left:
                result.append(Pending(config.root, name, left))
    return result
