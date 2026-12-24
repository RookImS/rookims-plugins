"""PostToolUse 훅(Edit, Write, MultiEdit, NotebookEdit): 고친 파일을 호출 내역에 남기고, 묶인 파일을 안내한다.

막지 않고 안내만 한다. Write로 새로 만든 파일이면 적을 관계가 있는지 확인하라는 안내도 낸다. 관계가 가리키는 파일과
scan 범위 밖의 새 파일은 관계에 쓰이지 않으므로 뺀다. 같은 파일에 대한 안내는 세션에서 한 번만 낸다(session.claim_notice). 관계 파일을
찾지 못하면 호출 내역에만 남기고 끝낸다. 상태 파일은 쓰지 않는다.
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from calls import Edit, ledger_dir, record_edit  # noqa: E402
from links import scan_links, scan_mentions, scan_related, scan_sides  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import config_error_notice, edit_notice, new_files_notice, read_notice_text  # noqa: E402
from relations import RELATIONS_FILE, ConfigError, find_root, read_config  # noqa: E402
from session import claim_notice, edited_path, emit, python_ok, read_hook_input  # noqa: E402


def modified_time(path: Path) -> float | None:
    """고친 직후 파일의 수정 시각. 파일이 없으면 None."""
    try:
        return path.stat().st_mtime
    except OSError:
        return None


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    path = edited_path(hook_input)
    if path is None:
        return 0
    edit = Edit(str(path), modified_time(path), time.time())
    record_edit(ledger_dir(), hook_input.session_id, hook_input.tool_use_id, edit)
    message = None
    root = find_root(path)
    if root is not None and claim_notice(hook_input, path):
        rel_path = path.relative_to(root).as_posix()
        text = read_notice_text(messages_dir())
        try:
            config = read_config(root)
        except ConfigError as error:
            message = config_error_notice(text, str(root / RELATIONS_FILE), str(error))
        else:
            links = scan_links(config, rel_path)
            linked = {f for link in links for f in link.files}
            is_new = hook_input.created and rel_path in scan_related(config, scan_sides(config))
            notices = (edit_notice(text, rel_path, links, scan_mentions(config, rel_path, skip=linked)),
                       new_files_notice(text, [rel_path] if is_new else []))
            message = "\n".join(notice for notice in notices if notice)
    if message:
        emit({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": message}})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check post_edit: {error}", file=sys.stderr)
        sys.exit(0)
