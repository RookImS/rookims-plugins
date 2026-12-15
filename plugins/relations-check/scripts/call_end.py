"""PostToolUse·PostToolUseFailure 훅(Bash, PowerShell): 셸 명령이 끝난 시각을 기록부에 남긴다.

종료 상태가 0이 아닌 명령은 PostToolUse 없이 PostToolUseFailure만 오므로 두 이벤트 모두에 건다(calls.py).
"""

from __future__ import annotations

import sys
import time

from calls import ledger_dir, record_call_end
from session import python_ok, read_hook_input


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    record_call_end(ledger_dir(), hook_input.session_id, hook_input.tool_use_id, time.time())
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check call_end: {error}", file=sys.stderr)
        sys.exit(0)
