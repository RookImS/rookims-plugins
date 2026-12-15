"""관계 파일의 관계를 읽기용 색인(`docs/REFERENCES.md`)의 표로 만든다.

표는 종류마다 `<!-- relations:종류 -->`와 `<!-- /relations:종류 -->` 줄 사이에 들어가고, 그 밖의
글은 사람이 쓴 그대로 둔다. 표시 규칙은 README.ko.md '읽기용 색인'이 정한다.
"""

from __future__ import annotations

import re

from links import display
from relations import KINDS, Config

# 표 머리. 이 모듈에서만 쓰고, 색인 문서의 언어와 상관없이 고정이다.
TABLE_HEAD = "| From | To | Why the link exists |\n| --- | --- | --- |"


def table(config: Config, kind: str) -> str:
    """kind 종류 관계들의 표. 관계 파일에 적힌 순서를 따른다."""
    rows = [f"| {display(r.source, r.source_part)} | {display(r.target, r.target_part)} | {r.why} |"
            for r in config.relations if r.kind == kind]
    return "\n".join([TABLE_HEAD, *rows])


def marker_regex(kind: str) -> re.Pattern[str]:
    """표 자리. 두 표시 줄 사이는 비어 있어도 된다."""
    return re.compile(rf"(<!-- relations:{kind} -->\n)(?:.*?\n)?(<!-- /relations:{kind} -->)", re.S)


def replace_tables(text: str, config: Config) -> tuple[str, list[str]]:
    """text의 표 자리마다 새 표를 넣은 글과, 관계는 있는데 표 자리가 없는 종류들을 돌려준다."""
    missing: list[str] = []
    for kind in KINDS:
        regex = marker_regex(kind)
        if regex.search(text):
            text = regex.sub(lambda m: m.group(1) + table(config, kind) + "\n" + m.group(2), text)
        elif any(r.kind == kind for r in config.relations):
            missing.append(kind)
    return text, missing
