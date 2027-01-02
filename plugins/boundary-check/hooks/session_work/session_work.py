"""이 세션이 한 일과, 그 때문에 새로 어긋난 것을 기억한다.

규칙은 하나다. 이 세션의 도구 호출이 시작하고 끝나는 사이에 달라진 것이 이 세션의 일이고, 나머지는 전부터 있던 것으로 본다.
그래서 호출이 시작할 때 그때까지 달라진 것을 먼저 검사해 두고, 끝날 때 다시 검사해 처음 보는 것을 알린다.

백그라운드 명령은 시작하자마자 호출이 끝난 것으로 나온다. 그 명령만 실행 중일 때 달라진 것은 그 명령이 바꿨을 수도 있고,
사용자가 손으로 고쳤을 수도 있다(예: 개발 서버를 켜 둔 동안). 그래서 확실하지 않다고 한 번 알리고, 응답을 마칠 때 명령이
끝나 있으면 이 세션의 일로 넣는다.

응답이 도중에 끝나면(중단, 거절, API 오류) 실행 중이던 호출은 끝났다고 알리지 못한다. 그래서 그때 여기까지 달라진 것을 이
세션의 일로 적어, 그 뒤에 사용자가 고칠 것과 나눈다.
"""

from __future__ import annotations

import os
import time
from contextlib import contextmanager
from pathlib import Path
from typing import Generator, Iterable, Optional

from checker_answers.checker import NoAnswer, belongs_to_boundary
from project_files.edit_log import EditLog
from project_files.listing import NotListed
from session_work.look import Cause, first_look, look_again
from session_work.record import MAIN_AGENT, ProjectRecord, SessionRecord, Work
from session_work.report import LeftBehind, NotChecked, Report, Unfinished
from typed_json.json_file import locked, read_json_file, write_json_file

RECORD_NAME = "session.json"
# 바꾼 파일이 경계에 속하는지 검사기에 묻는 파일의 수. 파일마다 명령을 한 번 실행하므로, 더 많으면 묻지 않고 속한다고 본다.
ASKED_FILES = 20


class SessionWork:
    """directory에 기록을 둔 세션 하나. 메서드마다 기록을 잠그고 고쳐 쓰므로, 함께 실행되는 훅은 차례를 기다린다."""

    def __init__(self, directory: Path, edits: EditLog) -> None:
        self._record_file: Path = directory / RECORD_NAME
        self._edits: EditLog = edits

    def call_starts(self, agent: str, projects: Iterable[Path]) -> Report:
        """agent가 projects를 바꿀 수 있는 호출을 시작하기 전에, 여기까지 달라진 것을 그 호출이 바꿀 것과 나눈다."""
        report = Report()
        with self._opened(report) as record:
            looked = _known_and(record, projects)
            if record.running:  # 다른 호출이 이미 바꾸고 있어 나눌 수 없다. 처음 보는 프로젝트만 지금 상태를 적어 둔다
                looked = [project for project in looked if str(project) not in record.projects]
            for project in looked:
                self._look(record, project, "background" if record.background else None, report)
            record.running.setdefault(agent, time.time_ns())
        return report

    def calls_end(self, agent: str, edited: Iterable[Path], projects: Iterable[Path], in_background: bool) -> Report:
        """agent가 한꺼번에 부른 호출이 모두 끝난 뒤에, 그사이에 달라진 것을 이 세션의 일로 적는다.

        edited는 이 호출들이 Edit이나 Write로 고친 파일이고, in_background는 백그라운드에서 계속 실행되는 명령이 있는지다.
        """
        report = Report()
        with self._opened(report) as record:
            if agent in record.running:  # 없으면 파일을 읽기만 하는 도구만 불렀다
                self._edits.record(edited, since=record.running[agent])
                for project in _known_and(record, projects):
                    self._look(record, project, "own", report)
                del record.running[agent]
                record.background = record.background or in_background
        return report

    def response_cut_off(self) -> None:
        """응답이 도중에 끝났을 때, 여기까지 한 일을 적어 둔다. 아무것도 알리지 못하고, 마치기 전에 묻지도 못했으므로 다음으로 넘긴다."""
        report = Report(heard=False)
        with self._opened(report) as record:
            if MAIN_AGENT in record.running:
                for project in _known_and(record, ()):
                    self._look(record, project, "own", report)
                del record.running[MAIN_AGENT]
            for known in record.projects.values():
                known.left = Work(_together(known.left.files, known.own.files),
                                  [*known.left.violations, *known.own.violations])
                known.own = Work()

    def response_ends(self, prompt: str, continued: bool, commands_running: bool, agents_running: bool) -> Report:
        """응답을 마치려 할 때, 마치기 전에 볼 것을 돌려준다. 한 응답(prompt)에서는 한 번만 돌려준다.

        continued는 어느 훅이 멈춰 이어진 응답인지, commands_running과 agents_running은 백그라운드에서 실행 중인 명령과
        에이전트가 있는지다.
        """
        report = Report()
        with self._opened(report) as record:
            if not commands_running:  # 실행 중이면 그사이에 달라진 것이 누구의 일인지 아직 모르므로, 나중에 본다
                for project in _known_and(record, ()):
                    self._look(record, project, "own" if record.running or record.background else None, report)
            already_stopped = record.stopped == prompt if prompt else continued
            for name, known in record.projects.items():
                _settle_background(known, ended=not commands_running)
                with _failure_told_once(record, Path(name), report):
                    left = [*known.own.violations, *known.left.violations]
                    if known.failed:
                        pass  # 적어 둔 것이 지금과 맞는지 알 수 없다
                    elif already_stopped:
                        if left:
                            report.left_behind.append(LeftBehind(Path(name), left))
                    elif _has_to_stop(Path(name), known.own):
                        files = _together(known.left.files, known.own.files)
                        old = [one for one in known.old if one.kind == "violation" and one.file in files]
                        report.unfinished.append(Unfinished(Path(name), left, old, files))
                        known.left.files = []
                known.left.violations += known.own.violations
                known.own = Work()
            if report.unfinished:
                record.stopped = prompt
            record.background = commands_running
            if not agents_running:  # 하위 에이전트까지 모두 끝났으면, 남은 호출은 중단되어 끝난 것을 알리지 못한 것이다
                record.running.clear()
        return report

    @contextmanager
    def _opened(self, report: Report) -> Generator[SessionRecord, None, None]:
        """기록을 읽어 주고, 고친 기록을 다시 적는다. 도중에 실패하면 적지 않는다.

        세션 도중에 플러그인을 다른 버전으로 바꾸면 기록의 모양이 달라질 수 있다. 읽을 수 없는 기록은 버리고 새로 시작하며, 그렇게
        했다고 report에 한 번 적는다.
        """
        with locked(self._record_file):
            try:
                record = read_json_file(SessionRecord, self._record_file) or SessionRecord()
            except ValueError:
                record = SessionRecord(started_over=True)
            if record.started_over and report.heard:
                report.started_over, record.started_over = True, False
            yield record
            write_json_file(self._record_file, record)

    def _look(self, record: SessionRecord, project: Path, cause: Optional[Cause], report: Report) -> None:
        """project에서 달라진 것을 본다. 검사기가 제때 답하지 않은 프로젝트는 다시 보지 않는다."""
        if str(project) in record.too_slow:
            return
        if not os.path.isdir(project):
            record.projects.pop(str(project), None)
            return
        known = record.projects.get(str(project))
        with _failure_told_once(record, project, report):
            if known is None:
                running_since = min(record.running.values(), default=None)
                record.projects[str(project)] = first_look(project, running_since, self._edits, report)
            else:
                known.failed = True
                look_again(project, known, cause, self._edits, report)
                known.failed = False


def _has_to_stop(project: Path, work: Work) -> bool:
    """이번 응답에서 project에 work를 한 채로 마치려 할 때 멈출지. 다섯 가지를 언제 물을지 바꾸려면 이 함수만 고친다.

    새로 어긋난 것이 남았거나, 경계에 속한 파일을 바꿨으면 멈춘다. 앞선 응답에서 남긴 위반은 이렇게 멈출 때만 다시 알린다.
    검사기가 답하지 않으면 NoAnswer.
    """
    if work.violations or len(work.files) > ASKED_FILES:
        return True
    return any(belongs_to_boundary(project, file) for file in work.files)


def _known_and(record: SessionRecord, projects: Iterable[Path]) -> list[Path]:
    """세션에서 본 적이 있는 프로젝트와 projects."""
    return list(dict.fromkeys([*map(Path, record.projects), *projects]))


def _together(*files: list[str]) -> list[str]:
    """파일 목록들을 차례를 지켜 하나로 모은다. 같은 파일은 한 번만 적는다."""
    return list(dict.fromkeys(file for some in files for file in some))


def _settle_background(project: ProjectRecord, ended: bool) -> None:
    """백그라운드 명령만 실행 중일 때 달라진 것을 누구의 일로 볼지 정한다."""
    if ended:
        project.own.files = _together(project.own.files, project.background.files)
        project.own.violations += project.background.violations
    else:  # 아직 알 수 없고 이미 한 번 알렸으므로, 전부터 있던 것과 같게 둔다
        project.old += project.background.violations
        project.before += project.background.violations
    project.background = Work()


@contextmanager
def _failure_told_once(record: SessionRecord, project: Path, report: Report) -> Generator[None, None, None]:
    """project를 보다가 git이나 검사기가 답하지 못하면, 세션에서 아직 알리지 않은 까닭일 때 report에 더하고 넘어간다."""
    try:
        yield
        return
    except NotListed as failure:
        not_checked = NotChecked(project, "failed", str(failure))
    except NoAnswer as failure:
        not_checked = NotChecked(project, failure.reason, failure.detail)
        if failure.reason == "too_slow":
            record.too_slow.append(str(project))
    # 검사기를 빌드하지 않은 것은 어느 프로젝트에서나 같다.
    mark = not_checked.reason if not_checked.reason == "not_built" else f"{not_checked.reason} {project}"
    if report.heard and mark not in record.told:
        record.told.append(mark)
        report.not_checked.append(not_checked)
