"""PostToolUse·PostToolUseFailure 훅(Bash, PowerShell): 셸 명령이 끝난 시각을 남기고, 그동안 바뀐 파일을 안내한다.

종료 상태가 0이 아닌 명령은 PostToolUse 없이 PostToolUseFailure만 오므로 두 이벤트 모두에 건다(calls.py).
명령이 실행되는 동안 바뀐 파일은 관계가 가리키는 파일과 scan 범위에서 찾고, 다른 세션이 Edit·Write로 만든 버전은
뺀다. 찾은 파일은 호출 내역에 경로로 남겨, 응답을 마칠 때 다른 세션이나 사람이 그 파일을 다시 고쳤어도 이 세션의 변경으로
판단하게 한다. 이 세션에서 처음 바뀐 파일이면 고친 직후 안내(post_edit.py)와 같은 안내를 내고, 명령 전 목록(call_start.py)에
없던 파일은 새로 만든 파일로 안내한다. 막지는 않는다.
"""

from __future__ import annotations

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from calls import (Edit, Span, ledger_dir, read_call_start, read_ledger, record_call_end,  # noqa: E402
                   record_shell_changes, scan_shell_changes, without_other_sessions)
from links import Link, scan_links, scan_mentions_of, scan_related, scan_sides  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import new_files_notice, read_notice_text, shell_notice  # noqa: E402
from relations import ConfigError, find_roots, read_config  # noqa: E402
from session import (HookInput, claim_notice, emit, python_ok, read_hook_input, root_starts,  # noqa: E402
                     take_names)


def shell_changes(hook_input: HookInput, directory: Path, span: Span) -> list[tuple[Path, str, float]]:
    """명령 구간 span 동안 바뀐 파일들을 (root, root 기준 상대 경로, 수정 시각)으로 찾는다.

    다른 세션의 Edit·Write 내역은 바뀐 파일이 있을 때만 읽는다. 명령 대부분은 파일을 바꾸지 않기 때문이다.
    """
    found: list[tuple[Path, str, float]] = []
    others: frozenset[tuple[str, float]] | None = None
    for root in find_roots(root_starts(hook_input)):
        try:
            config = read_config(root)
        except ConfigError:
            continue
        changes = scan_shell_changes(root, scan_related(config, scan_sides(config)), (span,))
        if not changes:
            continue
        if others is None:
            others = read_ledger(directory, hook_input.session_id, frozenset()).others
        found += [(root, change.name, change.mtime) for change in without_other_sessions(root, changes, others)]
    return found


def notice_for(hook_input: HookInput, changes: list[tuple[Path, str, float]],
               names_before: dict[Path, frozenset[str]]) -> str | None:
    """이 세션에서 처음 바뀐 파일마다 묶인 상대와 그 경로를 적은 파일을 모아 안내문을 만든다. 없으면 None.

    names_before는 명령 전에 있던 파일이다. 여기 있는 root에서, 목록에 없던 파일을 새로 만든 파일로 안내한다.
    """
    files: list[tuple[str, list[Link], list[str]]] = []
    new_files: list[str] = []
    for root in dict.fromkeys(root for root, _, _ in changes):
        claimed = [name for change_root, name, _ in changes
                   if change_root == root and claim_notice(hook_input, root / name)]
        if not claimed:
            continue
        config = read_config(root)
        links = {name: scan_links(config, name) for name in claimed}
        mentions = scan_mentions_of(config, {name: {f for link in links[name] for f in link.files}
                                             for name in claimed})
        files += [(name, links[name], mentions[name]) for name in claimed]
        if root in names_before:
            new_files += [name for name in claimed if name not in names_before[root]]
    if not files:
        return None
    text = read_notice_text(messages_dir())
    notices = (shell_notice(text, files), new_files_notice(text, new_files))
    return "\n".join(notice for notice in notices if notice) or None


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    end = time.time()
    directory = ledger_dir()
    record_call_end(directory, hook_input.session_id, hook_input.tool_use_id, end)
    names_before = take_names(hook_input)
    start = read_call_start(directory, hook_input.session_id, hook_input.tool_use_id)
    if start is None:
        return 0
    changes = shell_changes(hook_input, directory, Span(start, end))
    record_shell_changes(directory, hook_input.session_id, hook_input.tool_use_id,
                         [Edit(str(root / name), mtime, end) for root, name, mtime in changes])
    message = notice_for(hook_input, changes, names_before)
    if message:
        emit({"hookSpecificOutput": {"hookEventName": hook_input.event or "PostToolUse", "additionalContext": message}})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check call_end: {error}", file=sys.stderr)
        sys.exit(0)
