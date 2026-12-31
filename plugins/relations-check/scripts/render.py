"""관계 파일의 관계를 읽기용 색인(`docs/REFERENCES.md`)의 표로 만든다.

표는 `<!-- relations -->`와 `<!-- /relations -->` 줄 사이에 들어가고, 그 밖의 글은 사람이 쓴 그대로 둔다.
표시 규칙은 README.ko.md '읽기용 색인'이 정한다.
"""

from __future__ import annotations

import re

from links import display
from relations import Config, Relation

# 표 머리와 표시. 이 모듈에서만 쓰고, 색인 문서의 언어와 상관없이 고정이다.
TABLE_HEAD = "| When this changes | Check this | Setting | Why |\n| --- | --- | --- | --- |"
# 표 자리. 두 표시 줄 사이는 비어 있어도 된다.
MARKERS = re.compile(r"(<!-- relations -->\n)(?:.*?\n)?(<!-- /relations -->)", re.S)


def cell(text: str) -> str:
    """표의 칸 하나에 넣을 글. 칸은 줄이 바뀌거나 세로줄이 나오면 끝나므로(GFM의 'Tables'), 줄바꿈과 세로줄을 바꿔 적는다."""
    return " ".join(text.splitlines()).replace("|", "\\|")


def setting(relation: Relation) -> str:
    """관계 파일에서 참으로 적은 설정(must, both)을 이름 그대로 적는다."""
    return ", ".join(f"`{name}`" for name, on in (("must", relation.must), ("both", relation.both)) if on)


def table(config: Config) -> str:
    """관계의 표. 관계 파일에 적힌 순서를 따른다."""
    rows = [(display(r.changed, ""), display(r.check, r.part), setting(r), r.why) for r in config.relations]
    return "\n".join([TABLE_HEAD, *(f"| {' | '.join(map(cell, row))} |" for row in rows)])


def replace_table(text: str, config: Config) -> str | None:
    """text의 표 자리에 새 표를 넣은 글. 표 자리가 없으면 None."""
    if not MARKERS.search(text):
        return None
    return MARKERS.sub(lambda m: m.group(1) + table(config) + "\n" + m.group(2), text)
