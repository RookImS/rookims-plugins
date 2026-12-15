"""PreToolUse 훅(Bash, PowerShell): 셸 명령이 시작한 시각을 호출 내역에 남긴다.

Stop 훅은 시작과 끝이 모두 남은 명령이 실행되는 동안 수정 시각이 바뀐 파일을 이 세션이 고친 파일로 본다(calls.py).
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from calls import ledger_dir, record_call_start  # noqa: E402
from session import python_ok, read_hook_input  # noqa: E402


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    record_call_start(ledger_dir(), hook_input.session_id, hook_input.tool_use_id, time.time())
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check call_start: {error}", file=sys.stderr)
        sys.exit(0)
