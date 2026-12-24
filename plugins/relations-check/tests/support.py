"""relations-check 테스트가 함께 쓰는 경로와, 테스트용 파일과 관계를 만드는 함수.

이 모듈을 import하면 scripts/가 import 경로에 들어간다. 테스트는 표준 라이브러리 unittest로 실행한다(저장소 루트 docs/development.ko.md '검사').
전체: plugins/relations-check에서 `python3 -m unittest discover -s tests`
파일 하나: 같은 디렉터리에서 `python3 -m unittest discover -s tests -p test_links.py`
"""

from __future__ import annotations

import sys
from pathlib import Path

PLUGIN = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(PLUGIN / "scripts"))


def write(root: Path, name: str, text: str = "x\n") -> Path:
    path = root / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
    return path


def relation(source: str, target: str, kind: str = "doc-doc", why: str = "because") -> dict[str, object]:
    return {"from": source, "to": target, "kind": kind, "why": why}


def config_data(*relations: dict[str, object], **extra: object) -> dict[str, object]:
    data: dict[str, object] = {"version": 1, "pair_tags": ["ko"], "scan": ["*.md", "docs/**"],
                               "relations": list(relations)}
    data.update(extra)
    return data
