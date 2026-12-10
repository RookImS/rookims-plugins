"""SessionStart 훅: 세션이 시작된 시각을 상태 파일에 남긴다.

응답을 마칠 때의 훅(stop.py)은 이 시각 뒤에 바뀐 파일을, 누가 고쳤든 바뀐 파일로 본다.
상태 파일이 이미 있으면(재개, compact 뒤) 처음 시각을 그대로 둔다.
"""

from __future__ import annotations

import sys
import time

from session import python_ok, read_hook_input, read_state, state_path, write_state


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    path = state_path(hook_input)
    if not path.exists():
        write_state(path, read_state(path, now=time.time()))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check session_start: {error}", file=sys.stderr)
        sys.exit(0)
