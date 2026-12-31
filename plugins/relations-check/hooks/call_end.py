"""PostToolUse·PostToolUseFailure 훅(Bash, PowerShell): 셸 명령이 끝난 시각을 남기고, 그동안 바뀐 파일을 안내한다.

종료 상태가 0이 아닌 명령은 PostToolUse 없이 PostToolUseFailure만 오므로 두 이벤트 모두에 건다(calls.py).
명령이 실행되는 동안 바뀐 파일은 관계가 가리키는 파일과 scan 범위에서 찾고, 다른 세션이 Edit·Write로 만든 버전은
뺀다. 찾은 파일은 호출 내역에 경로로 남겨, 응답을 마칠 때 다른 세션이나 사람이 그 파일을 다시 고쳤어도 이 세션의 변경으로
판단하게 한다. 이 세션에서 처음 바뀐 파일이면 고친 직후 안내(post_edit.py)와 같은 안내를 내고, 명령 전 목록(call_start.py)에
없던 파일은 새로 만든 파일로 안내한다. 막지는 않는다. 열어 보게 한 필수 관계의 상대를 이 명령이 읽거나 고쳤으면
연 표시를 남긴다(asked.py).
"""

from __future__ import annotations

import sys
import time
from pathlib import Path
from typing import Iterable

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from asked import includes, mark_opened, names_file, unopened  # noqa: E402
from calls import (Edit, Span, ledger_dir, read_call_start, read_ledger, record_call_end,  # noqa: E402
                   record_shell_changes, scan_shell_changes, without_other_sessions)
from command_paths import command_paths  # noqa: E402
from links import scan_tied  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import new_files_notice, read_notice_text, shell_notice  # noqa: E402
from relations import find_roots, read_valid_configs  # noqa: E402
from scopes import scan_scopes  # noqa: E402
from session import (HookInput, claim_notice, emit, python_ok, read_hook_input, root_starts,  # noqa: E402
                     take_before)
from watched_roots import read_watched_roots, watch_start  # noqa: E402


def shell_changes(hook_input: HookInput, directory: Path, span: Span, roots_before: Iterable[Path]) -> list[tuple[Path, str, float]]:
    """명령 구간 span 동안 바뀐 파일들을 (root, root 기준 상대 경로, 수정 시각)으로 찾는다.

    세션의 기본 위치와, 명령을 시작할 때 보던 root(roots_before, 이 세션의 셸 명령에 나온 root를 포함한다)와, 이 명령이 바꿨다고
    Claude Code가 알려 준 파일이 있는 곳에서 찾는다. 이 명령이 새로 만든 저장소는 보지 않는다(watched_roots.py).

    안쪽 root가 먼저 오고, 여러 root가 함께 보는 파일은 root마다 하나씩 나온다. 다른 세션의 Edit·Write 내역은 바뀐
    파일이 있을 때만 읽는다. 명령 대부분은 파일을 바꾸지 않기 때문이다.
    """
    found: list[tuple[Path, str, float]] = []
    others: frozenset[tuple[str, float]] | None = None
    watched = read_watched_roots(hook_input)
    reported = {Path(name).parent for name in hook_input.changed_files}
    for scope in scan_scopes([*root_starts(hook_input), *roots_before, *reported]):
        root = scope.config.root
        if span.start < watch_start(root, watched):
            continue
        changes = scan_shell_changes(root, scope.related, (span,))
        if not changes:
            continue
        if others is None:
            others = read_ledger(directory, hook_input.session_id, frozenset()).others
        found += [(root, change.name, change.mtime) for change in without_other_sessions(root, changes, others)]
    return found


def created_files(changes: list[tuple[Path, str, float]], claimed: set[Path],
                  names_before: dict[Path, frozenset[str]]) -> list[tuple[Path, str]]:
    """claimed 가운데 명령 전에 없던 파일을, 그 파일을 보는 가장 안쪽 root와 그 root 기준 상대 경로로 돌려준다.

    names_before는 명령 전에 있던 파일이다. 명령 전에 목록을 남긴 root만 새로 만들었는지 판단할 수 있다.
    """
    before = {root / name for root, names in names_before.items() for name in names}
    created: dict[Path, tuple[Path, str]] = {}
    for root, name, _ in changes:
        path = root / name
        if root in names_before and path in claimed and path not in before:
            created.setdefault(path, (root, name))
    return list(created.values())


def notice_for(hook_input: HookInput, changes: list[tuple[Path, str, float]],
               names_before: dict[Path, frozenset[str]]) -> str | None:
    """이 세션에서 처음 바뀐 파일마다 묶인 상대와 그 경로를 적은 파일을 모아 안내문을 만든다. 없으면 None.

    바뀐 파일을 찾은 root뿐 아니라, 그 파일의 위쪽에 있는 관계 파일을 모두 본다.
    """
    paths = dict.fromkeys(root / name for root, name, _ in changes)
    claimed = [path for path in paths if claim_notice(hook_input, path)]
    if not claimed:
        return None
    text = read_notice_text(messages_dir())
    notices = (shell_notice(text, scan_tied(read_valid_configs(find_roots(claimed)), claimed)),
               new_files_notice(text, created_files(changes, set(claimed), names_before)))
    return "\n".join(notice for notice in notices if notice) or None


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    end = time.time()
    directory = ledger_dir()
    record_call_end(directory, hook_input.session_id, hook_input.tool_use_id, end)
    before = take_before(hook_input)
    if unopened(hook_input):  # 열었는지 볼 것이 있을 때만 명령을 읽는다
        paths = tuple(command_paths(hook_input.command, before.cwd))
        mark_opened(hook_input, lambda item: names_file(paths, item))
    start = read_call_start(directory, hook_input.session_id, hook_input.tool_use_id)
    if start is None:
        return 0
    changes = shell_changes(hook_input, directory, Span(start, end), before.names)
    mtimes = {str(root / name): mtime for root, name, mtime in changes}
    record_shell_changes(directory, hook_input.session_id, hook_input.tool_use_id,
                         [Edit(path, mtime, end) for path, mtime in mtimes.items()])
    mark_opened(hook_input, lambda item: any(includes(root / name, item) for root, name, _ in changes))
    message = notice_for(hook_input, changes, before.names)
    if message:
        emit({"hookSpecificOutput": {"hookEventName": hook_input.event or "PostToolUse", "additionalContext": message}})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check call_end: {error}", file=sys.stderr)
        sys.exit(0)
