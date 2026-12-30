"""PostToolUse 훅(Edit, Write, MultiEdit, NotebookEdit): 고친 파일을 호출 내역에 남기고, 묶인 파일을 안내한다.

막지 않고 안내만 한다. 고친 파일의 위쪽에 있는 관계 파일을 모두 본다. Write로 새로 만든 파일이면 적을 관계가 있는지
확인하라는 안내도 낸다. 관계가 가리키는 파일과 scan 범위 밖의 새 파일은 관계에 쓰이지 않으므로 뺀다. 같은 파일에 대한
안내는 세션에서 한 번만 낸다(session.claim_notice). 관계 파일을 찾지 못하면 호출 내역에만 남기고 끝낸다. 상태 파일은
쓰지 않는다. 열어 보게 한 필수 관계의 상대를 고쳤으면 연 표시를 남긴다(asked.py).
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from asked import includes, mark_opened  # noqa: E402
from calls import Edit, ledger_dir, record_edit  # noqa: E402
from links import is_related, scan_tied  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import config_error_notice, edit_notice, new_files_notice, read_notice_text  # noqa: E402
from relations import RELATIONS_FILE, Config, ConfigError, find_roots_above, read_config  # noqa: E402
from session import claim_notice, edited_path, emit, python_ok, read_hook_input  # noqa: E402


def modified_time(path: Path) -> float | None:
    """고친 직후 파일의 수정 시각. 파일이 없으면 None."""
    try:
        return path.stat().st_mtime
    except OSError:
        return None


def new_file(configs: list[Config], path: Path) -> list[tuple[Path, str]]:
    """새로 만든 path를 보는 root 가운데 가장 안쪽 것과, 그 root 기준 상대 경로. 보는 root가 없으면 빈 목록."""
    names = [(config, path.relative_to(config.root).as_posix()) for config in configs]
    return [(config.root, name) for config, name in names if is_related(config, name)][:1]


def notice_for(path: Path, roots: list[Path], created: bool) -> str:
    """고친 파일 path의 안내문을 만든다. roots는 path 위쪽의 root들이다. 알릴 것이 없으면 빈 문자열."""
    text = read_notice_text(messages_dir())
    configs: list[Config] = []
    notices: list[str | None] = []
    for root in roots:
        try:
            configs.append(read_config(root))
        except ConfigError as error:
            notices.append(config_error_notice(text, str(root / RELATIONS_FILE), str(error)))
    notices.append(edit_notice(text, scan_tied(configs, [path])))
    notices.append(new_files_notice(text, new_file(configs, path) if created else []))
    return "\n".join(notice for notice in notices if notice)


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    path = edited_path(hook_input)
    if path is None:
        return 0
    edit = Edit(str(path), modified_time(path), time.time())
    record_edit(ledger_dir(), hook_input.session_id, hook_input.tool_use_id, edit)
    mark_opened(hook_input, lambda item: includes(path, item))
    roots = find_roots_above(path)
    message = notice_for(path, roots, hook_input.created) if roots and claim_notice(hook_input, path) else ""
    if message:
        emit({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": message}})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check post_edit: {error}", file=sys.stderr)
        sys.exit(0)
