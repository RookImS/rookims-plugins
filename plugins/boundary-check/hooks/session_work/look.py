"""한 프로젝트에서 지난번에 본 뒤 달라진 것을 검사해, 처음 보는 것을 누구의 일로 볼지 정한다."""

from __future__ import annotations

import time
from pathlib import Path
from typing import Literal, Optional, Sequence

from checker_answers.checker import Answer, check
from checker_answers.finding import Finding, pair_same
from project_files.edit_log import EditLog
from project_files.listing import Changes, Listing, list_files
from project_files.other_commits import commits_now, from_other_commits
from project_files.projects import SETTINGS_FILE
from session_work.record import ProjectRecord, Work
from session_work.report import NewFindings, NotChecked, Report

Cause = Literal["own", "background"]  # 이 세션의 호출, 이 세션의 백그라운드 명령(사용자가 그사이에 고친 것일 수도 있다)


def first_look(project: Path, running_since: Optional[int], edits: EditLog, report: Report) -> ProjectRecord:
    """처음 보는 프로젝트의 기록을 만든다. running_since는 실행 중인 호출 가운데 가장 먼저 시작한 것의 때(ns)다.

    그 호출이 이미 바꾼 파일은 이 세션의 일로 적는다. 하지만 바꾸기 전을 보지 못해 무엇이 새로 어긋났는지는 알 수 없으므로, 지금
    있는 위반은 모두 전부터 있던 것으로 본다. 다만 그 호출이 검사 설정을 새로 만들었으면, 그전에는 적용할 규칙이 없어 어긋난
    것도 없었으므로 지금 있는 것이 모두 이 세션의 일이다.
    """
    looked, commits, listing = time.time_ns(), commits_now(project), list_files(project)
    changed = set[str]()
    if running_since is not None:
        changes = listing.changes_since(running_since)
        changed = changes.names() - _made_by_others(project, changes, (), running_since, edits)
        report.changed += [project / name for name in sorted(changed)]
    created = SETTINGS_FILE in changed
    record = ProjectRecord(listing.text, looked, commits, before_known=created, own=Work(sorted(changed)))
    _judge(project, record, "own" if created else None, changed, set(), report)
    return record


def look_again(project: Path, record: ProjectRecord, cause: Optional[Cause], edits: EditLog, report: Report) -> None:
    """record를 쓴 뒤로 달라진 것이 있으면 검사해, 처음 보는 것을 cause의 일로 적는다. None이면 이 세션의 일이 아니다."""
    looked, commits, listing = time.time_ns(), commits_now(project), list_files(project)
    changes = listing.changes_from(Listing(record.listing))
    if changes.names():
        others = _made_by_others(project, changes, record.commits, record.looked, edits)
        report.changed += [project / name for name in sorted(changes.names() - others)]
        _judge(project, record, "own" if record.unanswered else cause, changes.names() - others, others, report)
        record.listing = listing.text
    record.looked, record.commits = looked, commits


def _made_by_others(project: Path, changes: Changes, commits: Sequence[str], since: int, edits: EditLog) -> set[str]:
    """since(ns)부터 달라진 파일 가운데 다른 세션이 고쳤거나, git이 다른 커밋에서 가져온 것. commits는 그때 git이 쓰던 커밋들이다."""
    paths = {str(project / name): name for name in changes.present}
    edited = edits.made_elsewhere({path: changes.present[name] for path, name in paths.items()})
    return {paths[path] for path in edited} | from_other_commits(project, changes, commits, since)


def _judge(project: Path, record: ProjectRecord, cause: Optional[Cause], changed: set[str], others: set[str],
           report: Report) -> None:
    """검사해서 처음 보는 것을 cause의 일로 적고 report에 더한다.

    changed는 달라진 파일 가운데 다른 세션이 고쳤거나 다른 커밋에서 온 것(others)을 뺀 나머지다.
    """
    work = {"own": record.own, "background": record.background}[cause] if cause is not None and changed else None
    if work is not None:
        work.files = list(dict.fromkeys([*work.files, *sorted(changed)]))
        record.unanswered = record.unanswered or cause == "own"
    answer = check(project)
    fresh, returned = _unrecognized(record, answer)
    ours: list[Finding] = []
    if work is not None and (record.before_known or not answer.complete):
        ours = [*returned, *(finding for finding in fresh if finding.file not in others)]
        work.violations += [finding for finding in ours if finding.kind == "violation"]
        if ours:
            report.new.append(NewFindings(project, ours, certain=cause == "own"))
    else:
        record.left.violations += returned
        if not answer.complete and fresh:
            unreadable = "; ".join(f"{finding.file}: {finding.message}" for finding in fresh)
            report.not_checked.append(NotChecked(project, "unreadable", unreadable))
    theirs = [finding for finding in fresh if finding not in ours]
    record.old += theirs
    record.before += theirs
    if report.heard:
        record.before += [finding for finding in ours if finding.kind != "violation"]
    if answer.complete:
        record.before_known, record.unanswered = True, False


def _unrecognized(record: ProjectRecord, answer: Answer) -> tuple[list[Finding], list[Finding]]:
    """답에 있는 것을 기록의 것과 맞추고, 처음 보는 것과 이 세션의 일이었다가 없어졌던 것을 돌려준다.

    일부만 판정한 답에 없다고 고쳐진 것은 아니므로, 그런 답으로는 기록에 있는 것을 없어졌다고 하지 않는다.
    """
    there, missing, found = _matched(answer.findings, record.before)
    if answer.complete:
        record.old = there
    for work in (record.left, record.own, record.background):
        there, missing, found = _matched(found, work.violations)
        work.violations = there if answer.complete else there + missing
        if answer.complete:
            record.gone += missing
    returned, record.gone, fresh = _matched(found, record.gone)
    return fresh, returned


def _matched(found: list[Finding], known: list[Finding]) -> tuple[list[Finding], list[Finding], list[Finding]]:
    """found 가운데 known에 있는 것, known 가운데 found에 없는 것, found 가운데 known에 없는 것."""
    pairs = pair_same(found, known)
    paired = set(pairs.values())
    return ([new for place, new in enumerate(found) if place in pairs],
            [old for place, old in enumerate(known) if place not in paired],
            [new for place, new in enumerate(found) if place not in pairs])
