"""PostToolUse 훅(Read, Grep): 응답을 마치려다 막힌 뒤, 열어 보게 한 필수 관계의 상대를 읽었으면 표시를 남긴다.

물은 것이 없으면 아무것도 하지 않는다. 표시는 Stop 훅이 읽는다(asked.py).
"""

from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from asked import includes, mark_opened  # noqa: E402
from session import python_ok, read_hook_input, read_place  # noqa: E402


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    place = read_place(hook_input)
    mark_opened(hook_input, lambda item: includes(place, item))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check post_read: {error}", file=sys.stderr)
        sys.exit(0)
