"""Stop 훅: 이번 응답에서 바뀐 파일 가운데 묶인 상대가 함께 바뀌지 않은 것이 있으면, 한 번 막고 알린다.

바뀐 파일로는 이 세션이 고친 파일만 본다: Edit·Write로 고친 파일과, 이 세션의 셸 명령이 실행되는 동안
수정 시각이 바뀐 관련 파일이다. 다른 세션이 Edit·Write로 만든 버전과 이 세션의 도구 호출 밖에서 바뀐 파일은
빼고, 호출 내역(calls.py)으로 가려낸다. 판단은 이 세션의 내역 가운데 앞선 응답에서 판단하지 않은 것으로 한다.
막으면 읽은 내역을 판단한 것으로 적지 않아, 이어서 일한 부분과 함께 다음 응답에서 본다.

stop_hook_active는 어느 Stop 훅이 막았든 참이다. 그래서 이 값만으로 통과시키지 않고, 직전 판단에서 이 훅이
막았을 때만 통과시킨다. 다른 훅이 막아 이어진 응답이면, 앞서 통과시킨 내역까지 함께 다시 판단한다. 이미 알린
묶음은 바뀐 파일이 다시 고쳐지기 전까지 다시 막지 않는다. 판단을 마치면 호출 내역에서 보존 기간이 지난 파일을 지운다.
"""

from __future__ import annotations

import sys
import time
from dataclasses import replace
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "scripts"))

from calls import (RETENTION_SECONDS, Ledger, ledger_dir, prune_ledger, read_ledger, scan_shell_changes,  # noqa: E402
                   without_other_sessions)
from links import Pending, Unmatched, pending_links, scan_links, scan_related, scan_sides, unmatched_sides  # noqa: E402
from messages import messages_dir  # noqa: E402
from notices import read_notice_text, stop_reason  # noqa: E402
from relations import RELATIONS_FILE, Config, ConfigError, find_roots, read_config  # noqa: E402
from session import (HookInput, emit, python_ok, read_hook_input, read_state, root_starts, state_path,  # noqa: E402
                     with_pass_settled, with_warning, write_state)


def candidate_roots(ledger: Ledger, hook_input: HookInput) -> list[Path]:
    """검사할 root들을 찾는다: 고친 파일들의 root와, 세션 프로젝트·작업 디렉터리·Claude 설정 디렉터리의 root."""
    return find_roots([Path(edit.path) for edit in ledger.edits] + root_starts(hook_input))


def scan_changed(config: Config, ledger: Ledger, related: tuple[str, ...]) -> set[str]:
    """root 아래에서 이 세션이 판단 범위 안에 바꾼 파일들(상대 경로)을 찾는다. related는 scan_related의 결과다."""
    changed: set[str] = set()
    for edit in ledger.edits:
        path = Path(edit.path)
        if path.is_relative_to(config.root):
            changed.add(path.relative_to(config.root).as_posix())
    shell = scan_shell_changes(config.root, related, ledger.spans)
    changed.update(change.name for change in without_other_sessions(config.root, shell, ledger.others))
    return changed


def signature(root: Path, item: Pending) -> str:
    """알린 묶음을 다시 알아보기 위한 서명. 바뀐 파일의 수정 시각이 바뀌면 달라진다."""
    try:
        mtime = (root / item.changed).stat().st_mtime
    except OSError:
        mtime = 0.0
    return f"{root}::{item.changed}@{mtime}::" + "|".join(link.target for link in item.links)


def main() -> int:
    if not python_ok():
        return 0
    hook_input = read_hook_input()
    state_file = state_path(hook_input)
    state = read_state(state_file)
    if hook_input.stop_hook_active:
        if state.blocked:
            return 0
    else:  # 새 응답의 첫 판단이므로, 직전에 통과시킨 응답은 끝났다
        state = with_pass_settled(state)
    now = time.time()
    directory = ledger_dir()
    ledger = read_ledger(directory, hook_input.session_id, frozenset(state.judged))
    found: list[tuple[str, Pending]] = []
    unmatched: list[tuple[str, Unmatched]] = []
    for root in candidate_roots(ledger, hook_input):
        try:
            config = read_config(root)
        except ConfigError:
            continue
        sides = scan_sides(config)
        changed = scan_changed(config, ledger, scan_related(config, sides))
        links_by_file = {name: scan_links(config, name) for name in changed}
        for item in pending_links(changed, links_by_file):
            mark = signature(root, item)
            if mark not in state.warned:
                found.append((str(root), item))
                state = with_warning(state, mark)
        for side in unmatched_sides(config, sides):
            # 끊긴 관계는 세션마다 한 번 알린다. 같은 끝을 가진 관계가 여럿일 수 있어 번호까지 서명에 넣는다.
            mark = f"{root}::unmatched::{side.index}.{side.key}::{side.pattern}"
            if mark not in state.warned:
                unmatched.append((str(root / RELATIONS_FILE), side))
                state = with_warning(state, mark)
    # 문구를 읽은 뒤에 상태를 쓴다. 문구 파일을 읽지 못하면 알린 것으로 남기지 않아 다음에 다시 알린다.
    reason = stop_reason(read_notice_text(messages_dir()), found, unmatched) if found or unmatched else ""
    # 호출 내역에서 사라진 이름은 판단한 목록에서도 뺀다. 통과시킬 때만 이번에 읽은 내역을 통과시킨 것으로 적는다.
    judged = tuple(name for name in state.judged if name in ledger.present)
    state = replace(state, judged=judged, passed=() if reason else ledger.used, blocked=bool(reason))
    write_state(state_file, state)
    prune_ledger(directory, before=now - RETENTION_SECONDS)
    if reason:
        emit({"decision": "block", "reason": reason})
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except Exception as error:  # 훅의 고장이 작업을 막지 않게 한다
        print(f"relations-check stop: {error}", file=sys.stderr)
        sys.exit(0)
