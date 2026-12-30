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


def relation(changed: str, check: str, why: str = "because", **settings: object) -> tuple[str, dict[str, object]]:
    """changed를 고치면 check를 확인하게 하는 관계 하나. settings에는 part, must, both를 적는다."""
    return changed, {"check": check, "why": why, **settings}


def config_data(*relations: tuple[str, dict[str, object]], **extra: object) -> dict[str, object]:
    lists: dict[str, list[dict[str, object]]] = {}
    for changed, check in relations:
        lists.setdefault(changed, []).append(check)
    data: dict[str, object] = {"version": 2, "pair_tags": ["ko"], "scan": ["*.md", "docs/**"], "relations": lists}
    data.update(extra)
    return data
