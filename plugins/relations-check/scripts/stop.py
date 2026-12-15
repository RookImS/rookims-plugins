"""Stop 훅: 이번 응답에서 바뀐 파일 가운데 묶인 상대가 함께 바뀌지 않은 것이 있으면, 한 번 막고 알린다.

바뀐 파일로는 이 세션이 고친 파일만 본다: Edit·Write로 고친 파일과, 이 세션의 셸 명령이 실행되는 동안
수정 시각이 바뀐 관련 파일이다. 다른 세션이 Edit·Write로 만든 버전과 이 세션의 도구 호출 밖에서 바뀐 파일은
빼고, 기록부(calls.py)로 가린다. 판단은 이 세션의 기록 가운데 아직 판단하지 않은 것으로 한다. 통과시키면
읽은 기록을 판단한 것으로 적고, 막으면 적지 않아 이어서 일한 부분과 함께 다음에 본다. 이미 한 번 막고 이어서
일하는 중이면(stop_hook_active) 통과시키고, 이미 알린 묶음은 바뀐 파일이 다시 고쳐지기 전까지 다시 막지 않는다.
판단을 마치면 기록부에서 보존 기간이 지난 기록을 지운다.
"""

from __future__ import annotations

import os
import sys
import time
from dataclasses import replace
from pathlib import Path

from calls import RETENTION_SECONDS, Ledger, ledger_dir, made_by_this_session, prune_ledger, read_ledger
from messages import messages_dir
from notices import read_notice_text, stop_reason
from relations import (RELATIONS_FILE, Config, ConfigError, Pending, Unmatched, find_root, pending_links,
                       read_config, scan_links, scan_related, scan_sides, unmatched_sides)
from session import (HookInput, emit, python_ok, read_hook_input, read_state, state_path, with_warning,
                     write_state)


def candidate_roots(ledger: Ledger, hook_input: HookInput) -> list[Path]:
    """검사할 root들을 찾는다: 고친 파일들의 root, 세션 프로젝트의 root, Claude 설정 디렉터리."""
    starts = [Path(edit.path) for edit in ledger.edits]
    starts.append(Path(os.environ.get("CLAUDE_PROJECT_DIR") or hook_input.cwd or os.getcwd()))
    starts.append(Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude"))
    roots: list[Path] = []
    for start in starts:
        root = find_root(start.resolve()) if start.exists() else None
        if root is not None and root not in roots:
            roots.append(root)
    return roots


def scan_changed(config: Config, ledger: Ledger, related: tuple[str, ...]) -> set[str]:
    """root 아래에서 이 세션이 판단 범위 안에 바꾼 파일들(상대 경로)을 찾는다. related는 scan_related의 결과다."""
    changed: set[str] = set()
    for edit in ledger.edits:
        path = Path(edit.path)
        if path.is_relative_to(config.root):
            changed.add(path.relative_to(config.root).as_posix())
    for name in related:
        path = config.root / name
        try:
            status = path.stat()
        except OSError:
            continue
        if made_by_this_session(ledger, str(path), status.st_mtime, status.st_ctime):
            changed.add(name)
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
    if hook_input.stop_hook_active:
        return 0
    state_file = state_path(hook_input)
    state = read_state(state_file)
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
    # 기록부에서 사라진 이름은 판단한 목록에서도 뺀다. 통과시킬 때만 이번에 읽은 기록을 판단한 것으로 적는다.
    judged = tuple(name for name in state.judged if name in ledger.present)
    state = replace(state, judged=judged + (() if reason else ledger.used))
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
