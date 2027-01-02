"""검사기를 명령으로 불러 답을 받는다.

부르는 방법, 출력의 형식, 종료 코드의 뜻은 README.ko.md의 '명령'이 정하며, 그것을 아는 것은 이 파일뿐이다.
"""

from __future__ import annotations

import os
import subprocess
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterable, Literal, Optional, TypeVar

from checker_answers.finding import Finding
from typed_json.typed_json import from_json

COMMAND = Path(__file__).resolve().parents[2] / "bin" / "boundary-check"
NOT_BUILT = 127  # bin/boundary-check가 검사기를 찾지 못했을 때의 종료 코드
JUDGED = (0, 1, 3)  # 찾은 것이 없거나 참고뿐, 위반이 있음, 판정하지 못한 곳만 있음
COULD_NOT_RUN = 2
DO_NOT_EDIT = "do_not_edit"  # 직접 고치지 않는 코드라고 알리는 code
TIME_LIMIT = 10.0  # 초. 파일을 바꿀 때마다 기다리는 시간이다. 파일이 만 개인 프로젝트도 3초 안에 답한다(2027-01-02)
TIME_LIMIT_VARIABLE = "BOUNDARY_CHECK_TIME_LIMIT"  # 아주 큰 프로젝트에서 `check`의 제한을 늘릴 때 쓰는 환경 변수
# 훅은 60초에 중단되므로(hooks.json의 timeout), 그 전에 느리다는 것을 기록할 수 있어야 한다. 한 훅에서 `usable`과 `check`를 이어서 기다리기도 한다.
LONGEST_LIMIT = 45.0
ASKED_AT_ONCE = 1_000  # 한 명령에 적는 파일의 수. 명령의 길이에는 운영 체제마다 한도가 있다. 900개를 묻는 데 0.12초가 걸린다(2027-01-02)

Shape = TypeVar("Shape")


@dataclass(frozen=True)
class Answer:
    """검사기가 찾은 것."""

    findings: list[Finding]
    # 프로젝트 전체를 판정했는지. 읽을 수 없는 선언이 있으면 검사기는 그것만 알리고 나머지는 판정하지 않는다.
    complete: bool


class NoAnswer(Exception):
    """검사기에게서 답을 받지 못했다."""

    def __init__(self, reason: Literal["not_built", "too_slow", "failed"], detail: str) -> None:
        super().__init__(detail)
        self.reason: Literal["not_built", "too_slow", "failed"] = reason
        self.detail: str = detail


@dataclass(frozen=True)
class Note:
    """파일을 고치기 전에 알아야 할 것 하나."""

    code: str
    rule: str
    about: str  # 무엇에 관한 것인지. 검사 설정에 적은 패턴이나 경계다
    message: str


@dataclass(frozen=True)
class Guide:
    """파일 하나에 관해 검사기가 아는 것. 프로젝트의 파일이 아니면 모두 비어 있다."""

    boundary: Optional[str] = None  # 속한 경계
    notes: list[Note] = field(default_factory=lambda: [])
    read_first: list[str] = field(default_factory=lambda: [])  # 속한 경계부터 최상위 경계까지의 인터페이스 파일
    structure_record: Optional[str] = None  # 이미 맡은 경계가 있는지 찾아볼 구조 기록

    def made_from(self) -> list[Note]:
        """직접 고치지 않는 코드이면, 무엇에서 만드는지."""
        return [note for note in self.notes if note.code == DO_NOT_EDIT]


def check(project: Path) -> Answer:
    """project의 선언과 코드를 모두 검사한다. 답을 받지 못하면 NoAnswer."""
    done = _run(project, _time_limit(), "check")
    if done.returncode not in JUDGED and not (done.returncode == COULD_NOT_RUN and done.stdout.strip()):
        raise NoAnswer("failed", _failure(done))
    findings = _read(list[Finding], done.stdout)
    unreadable = any(finding.code == "toml_invalid" for finding in findings)
    return Answer(findings, complete=done.returncode in JUDGED and not unreadable)


def guides(project: Path, files: Iterable[str]) -> Optional[dict[str, Guide]]:
    """project의 files마다 아는 것. 아직 없거나 지운 파일이면 그 자리에 있을 때를 기준으로 본다.

    읽을 수 없는 선언이 있어 알 수 없으면 None, 답을 받지 못하면 NoAnswer.
    """
    asked = list(dict.fromkeys(files))
    found: dict[str, Guide] = {}
    for start in range(0, len(asked), ASKED_AT_ONCE):
        names = asked[start:start + ASKED_AT_ONCE]
        done = _run(project, min(_time_limit(), TIME_LIMIT), "usable", "--", *names)
        if done.returncode == COULD_NOT_RUN and done.stdout.strip():  # 읽을 수 없는 선언이 있으면 그것을 출력한다
            return None
        if done.returncode != 0:
            raise NoAnswer("failed", _failure(done))
        answers = _read(list[Guide], done.stdout)
        if len(answers) != len(names):
            raise NoAnswer("failed", f"it answered for {len(answers)} of {len(names)} files")
        found.update(zip(names, answers))
    return found


def belong_to_boundary(project: Path, files: Iterable[str]) -> bool:
    """project의 files 가운데 경계에 속하는 것이 있는지. 알 수 없으면, 속한 것을 놓치지 않게 있다고 본다. 답을 받지 못하면 NoAnswer."""
    found = guides(project, files)
    return found is None or any(one.boundary is not None for one in found.values())


def _time_limit() -> float:
    """검사기를 기다릴 시간(초). 환경 변수에 적은 것이 0보다 큰 수가 아니면 NoAnswer."""
    written = os.environ.get(TIME_LIMIT_VARIABLE) or str(TIME_LIMIT)
    try:
        limit = float(written)
    except ValueError:
        limit = 0.0
    if not limit > 0:  # nan도 거른다
        raise NoAnswer("failed", f"{TIME_LIMIT_VARIABLE} has to be a number of seconds above 0, but it is {written!r}.")
    return min(limit, LONGEST_LIMIT)


def _run(project: Path, limit: float, *arguments: str) -> subprocess.CompletedProcess[str]:
    command = [str(COMMAND), "--project", str(project), "--format", "json", *arguments]
    try:
        done = subprocess.run(command, capture_output=True, encoding="utf-8", errors="replace", timeout=limit,
                              check=False)
    except subprocess.TimeoutExpired as slow:
        raise NoAnswer("too_slow", f"{limit:g}") from slow
    except OSError as error:
        raise NoAnswer("failed", str(error)) from error
    if done.returncode == NOT_BUILT:
        raise NoAnswer("not_built", done.stderr.strip())
    return done


def _read(shape: type[Shape], text: str) -> Shape:
    try:
        return from_json(shape, text)
    except ValueError as error:
        raise NoAnswer("failed", f"its output could not be read: {error}") from error


def _failure(done: subprocess.CompletedProcess[str]) -> str:
    return done.stderr.strip() or f"exit code {done.returncode}"
