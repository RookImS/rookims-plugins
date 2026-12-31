"""Stop 훅: 이번 응답에서 바뀐 파일마다 확인할 상대가 있으면, 막고 알린다.

상대가 함께 바뀌었으면 확인한 것으로 보고 넘어가되, 필수 관계는 함께 바뀌었어도 막는다. 필수 관계는 막은 뒤에 상대를
열지 않고 마치려 하면 한 번 더 막는다(asked.py). 그 밖에는 한 응답에서 한 번만 막는다.

바뀐 파일로는 이 세션이 고친 파일만 본다: Edit·Write로 고친 파일과, 이 세션의 셸 명령이 실행되는 동안
수정 시각이 바뀐 관련 파일이다. 다른 세션이 Edit·Write로 만든 버전과 이 세션의 도구 호출 밖에서 바뀐 파일은
빼고, 호출 내역(calls.py)으로 가려낸다. 판단은 이 세션의 내역 가운데 앞선 응답에서 판단하지 않은 것으로 한다.
막은 뒤에 이어서 한 일은 아직 판단하지 않았으므로, 막힌 응답의 내역은 다음 응답을 마칠 때 한 번 더 본다. 그때 두 응답의
변경을 섞지 않는다(scan_unchecked).

stop_hook_active는 어느 Stop 훅이 막았든 참이다. 그래서 이 값만으로 통과시키지 않고, 직전 판단에서 이 훅이
막았을 때만 통과시킨다. 다른 훅이 막아 이어진 응답이면, 앞서 통과시킨 내역까지 함께 다시 판단한다. 이미 알린
상대는 바뀐 파일이 다시 고쳐지기 전까지 다시 알리지 않는다. 판단을 마치면 호출 내역에서 보존 기간이 지난 파일을 지운다.
"""

from __future__ import annotations

import sys
import time
from dataclasses import dataclass, replace
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from asked import Asked, unopened, write_asked  # noqa: E402
from calls import (RETENTION_SECONDS, Ledger, ledger_dir, prune_ledger, read_ledger, scan_shell_changes,  # noqa: E402
                   without_other_sessions)
from links import Link, Pending, Unmatched, scan_pending, unmatched_sides  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import read_notice_text, stop_reason, unopened_reason  # noqa: E402
from relations import RELATIONS_FILE, find_roots, read_valid_configs  # noqa: E402
from scopes import Scope, scan_scopes  # noqa: E402
from session import (HookInput, emit, python_ok, read_hook_input, read_state, root_starts, state_path,  # noqa: E402
                     with_pass_settled, with_warning, write_state)
from watched_roots import read_watched_roots, watch_start  # noqa: E402


@dataclass(frozen=True)
class Watch:
    """바뀐 파일을 찾을 관계 파일 하나."""

    scope: Scope
    since: float  # 이때부터 시작한 명령만 본다(watched_roots.py)
    named: bool   # 셸 명령에 나와서 보는 곳인지. 거짓이면 고친 파일이나 세션의 기본 위치에서 찾은 곳이다


def scan_watches(ledger: Ledger, hook_input: HookInput) -> list[Watch]:
    """고친 파일들과 세션의 기본 위치(session.root_starts), 그리고 이 세션의 셸 명령에 나온 root에서 찾은 관계 파일."""
    watched = read_watched_roots(hook_input)
    scopes = scan_scopes([Path(edit.path) for edit in ledger.edits] + root_starts(hook_input))
    roots = {scope.config.root for scope in scopes}
    scopes += [scope for scope in scan_scopes(watched.keys() - roots) if scope.config.root not in roots]
    return [Watch(scope, watch_start(scope.config.root, watched), scope.config.root not in roots) for scope in scopes]


def scan_changed(watches: list[Watch], ledger: Ledger) -> set[Path]:
    """이 세션이 판단 범위 안에 바꾼 파일들(절대 경로)을 찾는다."""
    changed = {Path(edit.path) for edit in ledger.edits}
    for watch in watches:
        root = watch.scope.config.root
        spans = [span for span in ledger.spans if span.start >= watch.since]
        shell = scan_shell_changes(root, watch.scope.related, spans)
        changed.update(root / change.name for change in without_other_sessions(root, shell, ledger.others))
    return changed


@dataclass(frozen=True)
class Work:
    """응답 하나에서 지켜본 관계 파일들과, 바뀐 파일들(절대 경로)."""

    watches: list[Watch]
    changed: set[Path]


def scan_work(ledger: Ledger, hook_input: HookInput) -> Work:
    watches = scan_watches(ledger, hook_input)
    return Work(watches, scan_changed(watches, ledger))


def scan_unchecked(now: set[Path], earlier: set[Path]) -> list[Pending]:
    """확인할 상대가 남은 파일들. now는 이번 응답에서, earlier는 이 훅이 막은 앞선 응답에서 바뀐 파일이다.

    이번에 바뀐 파일은 이번에 함께 바뀐 상대만 확인한 것으로 본다. 앞선 응답에서만 바뀐 파일은 그 뒤에 바뀐 상대도 확인한 것으로 본다.
    """
    both = earlier | now
    left = scan_pending(read_valid_configs(find_roots(both)), both) if earlier - now else []
    return (scan_pending(read_valid_configs(find_roots(now)), now)
            + [item for item in left if item.root / item.changed not in now])


def has_work(watch: Watch, changed: set[Path]) -> bool:
    """이 세션이 일하는 곳인지. 셸 명령에 나오기만 하고 고친 파일이 없는 곳의 끊긴 관계는 알리지 않는다."""
    return not watch.named or any(path.is_relative_to(watch.scope.config.root) for path in changed)


def signature(item: Pending, link: Link) -> str:
    """알린 상대를 다시 알아보기 위한 서명. 바뀐 파일의 수정 시각이 바뀌면 달라진다."""
    try:
        mtime = (item.root / item.changed).stat().st_mtime
    except OSError:
        mtime = 0.0
    return f"{item.root}::{item.changed}@{mtime}::{link.target}"


def asked_checks(pending: list[Pending]) -> list[Asked]:
    """알리는 것 가운데, 막은 뒤에 열어 보았는지 볼 필수 관계."""
    return [Asked(str(item.root), item.changed, link.target, link.why,
                  tuple(str(item.root / name) for name in link.files))
            for item in pending for link in item.links if link.must]


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    state_file = state_path(hook_input)
    state = read_state(state_file)
    if hook_input.stop_hook_active:
        if state.blocked:
            left = unopened(hook_input)
            write_asked(hook_input, ())  # 한 번만 더 묻는다. 다음에 마치려 할 때는 통과시킨다
            if left:
                emit({"decision": "block", "reason": unopened_reason(read_notice_text(messages_dir()), left)})
            # 막은 뒤에 이어서 한 일까지 이 응답의 내역으로 적는다. 여기에서 실패해도 막는 출력은 남게 뒤에 둔다.
            done = read_ledger(ledger_dir(), hook_input.session_id, frozenset(state.judged))
            write_state(state_file, replace(state, earlier=done.used))
            return 0
    else:  # 새 응답의 첫 판단이므로, 직전에 통과시킨 응답은 끝났다
        state = with_pass_settled(state)
    now = time.time()
    directory = ledger_dir()
    ledger = read_ledger(directory, hook_input.session_id, frozenset(state.judged + state.earlier))
    work = scan_work(ledger, hook_input)
    earlier = Work([], set())
    if state.earlier:
        others = ledger.present - set(state.earlier)
        earlier = scan_work(read_ledger(directory, hook_input.session_id, others), hook_input)
    pending: list[Pending] = []
    for item in scan_unchecked(work.changed, earlier.changed):
        links = tuple(link for link in item.links if signature(item, link) not in state.warned)
        if links:
            pending.append(replace(item, links=links))
        for link in links:
            state = with_warning(state, signature(item, link))
    unmatched: list[tuple[str, Unmatched]] = []
    changed = work.changed | earlier.changed
    for scope in (watch.scope for watch in work.watches + earlier.watches if has_work(watch, changed)):
        for side in unmatched_sides(scope.config, scope.sides):
            # 끊긴 관계는 세션마다 한 번 알린다. 같은 패턴을 쓰는 관계가 여럿일 수 있어 적힌 자리까지 서명에 넣는다.
            mark = f"{scope.config.root}::unmatched::{side.place}::{side.pattern}"
            if mark not in state.warned:
                unmatched.append((str(scope.config.root / RELATIONS_FILE), side))
                state = with_warning(state, mark)
    # 문구를 읽은 뒤에 상태를 쓴다. 문구 파일을 읽지 못하면 알린 것으로 남기지 않아 다음에 다시 알린다.
    reason = stop_reason(read_notice_text(messages_dir()), pending, unmatched) if pending or unmatched else ""
    # 호출 내역에서 사라진 이름은 판단한 목록에서도 뺀다. 이번에 읽은 내역은 통과시켰는지 막았는지에 따라 나눠 적는다.
    judged = tuple(name for name in state.judged + state.earlier if name in ledger.present)
    state = replace(state, judged=judged, passed=() if reason else ledger.used, blocked=bool(reason),
                    earlier=ledger.used if reason else ())
    write_state(state_file, state)
    write_asked(hook_input, asked_checks(pending))
    if reason:
        emit({"decision": "block", "reason": reason})
    prune_ledger(directory, before=now - RETENTION_SECONDS)  # 실패해도 막는 출력은 남게 뒤에 둔다
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check stop: {error}", file=sys.stderr)
        sys.exit(0)
