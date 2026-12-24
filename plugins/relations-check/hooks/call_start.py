"""PreToolUse 훅(Bash, PowerShell): 셸 명령이 시작한 시각을 호출 내역에, 그때 있던 파일의 목록을 세션 자료에 남긴다.

Stop 훅은 시작과 끝이 모두 남은 명령이 실행되는 동안 수정 시각이 바뀐 파일을 이 세션이 고친 파일로 본다(calls.py).
목록에 없던 파일이 명령 뒤에 나타나면 끝 훅이 새로 만든 파일로 본다. 파일의 생성 시각은 내용을 바꿔 쓰는 명령(sed -i 등)이
새로 정하기도 해서 쓰지 않는다.
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from calls import ledger_dir, record_call_start  # noqa: E402
from links import scan_related, scan_sides  # noqa: E402
from relations import ConfigError, find_roots, read_config  # noqa: E402
from session import HookInput, python_ok, read_hook_input, root_starts, save_names  # noqa: E402


def related_names(hook_input: HookInput) -> dict[Path, tuple[str, ...]]:
    """root마다 관계가 가리키는 파일과 scan 범위의 파일(상대 경로)을 모은다."""
    names: dict[Path, tuple[str, ...]] = {}
    for root in find_roots(root_starts(hook_input)):
        try:
            config = read_config(root)
        except ConfigError:
            continue
        names[root] = scan_related(config, scan_sides(config))
    return names


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    record_call_start(ledger_dir(), hook_input.session_id, hook_input.tool_use_id, time.time())
    names = related_names(hook_input)
    if names:
        save_names(hook_input, names)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check call_start: {error}", file=sys.stderr)
        sys.exit(0)
