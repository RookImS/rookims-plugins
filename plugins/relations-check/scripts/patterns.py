"""관계 파일의 경로 패턴을 검사하고, 경로와 맞춰 보고, {이름} 자리를 채운다.

패턴의 문법은 이 플러그인의 README.ko.md '경로 패턴'이 정한다. 이 모듈은 파일 시스템을 읽지 않고 받은 값만 다룬다.
"""

from __future__ import annotations

import re
from functools import lru_cache

PLACEHOLDER_NAME = re.compile(r"[a-z][a-z0-9_]*\Z")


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


def file_pattern(pattern: str) -> str:
    """끝이 '/'인 패턴(디렉터리)을 그 아래 모든 파일로 바꾼다."""
    return pattern + "**" if pattern.endswith("/") else pattern


@lru_cache(maxsize=None)  # 같은 패턴을 파일마다 다시 맞춰 보므로, 한 번 만든 정규식을 이 프로세스에서 함께 쓴다
def pattern_regex(pattern: str) -> re.Pattern[str]:
    """패턴을 경로 전체에 맞는 정규식으로 바꾼다. {이름}은 같은 이름의 그룹으로 값을 잡는다."""
    pattern = file_pattern(pattern)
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
                  file_pattern(pattern))


def has_wildcard(pattern: str) -> bool:
    return "*" in pattern


def covers_directory(pattern: str, rel_dir: str) -> bool:
    """pattern이 디렉터리 rel_dir 아래의 모든 파일에 맞는지."""
    pattern = file_pattern(pattern)
    return pattern == "**" or (pattern.endswith("/**") and match(pattern[:-3], rel_dir) is not None)
