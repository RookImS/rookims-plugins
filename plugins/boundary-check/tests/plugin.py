"""테스트할 플러그인과 그 명령의 위치."""

from __future__ import annotations

from pathlib import Path

PLUGIN = Path(__file__).resolve().parent.parent
COMMAND = PLUGIN / "bin" / "boundary-check"
