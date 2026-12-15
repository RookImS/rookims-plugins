"""PostToolUse 훅(Edit, Write, MultiEdit, NotebookEdit): 고친 파일을 상태에 쌓고, 묶인 파일을 안내한다.

막지 않고 안내만 한다. 같은 파일에 대한 안내는 세션에서 한 번만 낸다. 관계 파일을 찾지 못하면
고친 파일만 쌓고 끝낸다.
"""

from __future__ import annotations

import sys
import time

from messages import messages_dir
from notices import config_error_notice, edit_notice, read_notice_text
from relations import RELATIONS_FILE, ConfigError, find_root, read_config, scan_links, scan_mentions
from session import (edited_path, emit, python_ok, read_hook_input, read_state, state_path,
                     with_item, write_state)


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    path = edited_path(hook_input)
    if path is None:
        return 0
    state_file = state_path(hook_input)
    state = with_item(read_state(state_file, now=time.time()), "edited", str(path))
    message = None
    root = find_root(path)
    if root is not None and str(path) not in state.notified:
        rel_path = path.relative_to(root).as_posix()
        text = read_notice_text(messages_dir())
        try:
            config = read_config(root)
        except ConfigError as error:
            message = config_error_notice(text, str(root / RELATIONS_FILE), str(error))
        else:
            links = scan_links(config, rel_path)
            linked = {f for link in links for f in link.files}
            message = edit_notice(text, rel_path, links, scan_mentions(config, rel_path, skip=linked))
        state = with_item(state, "notified", str(path))
    write_state(state_file, state)
    if message:
        emit({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": message}})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check post_edit: {error}", file=sys.stderr)
        sys.exit(0)
