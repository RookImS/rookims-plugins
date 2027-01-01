"""검사기를 명령으로 불러 답을 받는다.

부르는 방법, 출력의 형식, 종료 코드의 뜻은 README.ko.md의 '명령'이 정하며, 그것을 아는 것은 이 파일뿐이다.
"""

from __future__ import annotations

import os
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, Optional, TypeVar

from checker_answers.finding import Finding
from typed_json.typed_json import from_json

COMMAND = Path(__file__).resolve().parents[2] / "bin" / "boundary-check"
NOT_BUILT = 127  # bin/boundary-check가 검사기를 찾지 못했을 때의 종료 코드
JUDGED = (0, 1, 3)  # 찾은 것이 없거나 참고뿐, 위반이 있음, 판정하지 못한 곳만 있음
COULD_NOT_RUN = 2
TIME_LIMIT = 10.0  # 초. 파일을 바꿀 때마다 기다리는 시간이다. 파일이 만 개인 프로젝트도 3초 안에 답한다(2027-01-02)
TIME_LIMIT_VARIABLE = "BOUNDARY_CHECK_TIME_LIMIT"  # 아주 큰 프로젝트에서 제한을 늘릴 때 쓰는 환경 변수
LONGEST_LIMIT = 50.0  # 훅은 60초에 중단되므로(hooks.json의 timeout), 그 전에 느리다는 것을 기록할 수 있어야 한다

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
class _Usable:
    """`usable`의 답 가운데 쓰는 것."""

    boundary: Optional[str] = None


def check(project: Path) -> Answer:
    """project의 선언과 코드를 모두 검사한다. 답을 받지 못하면 NoAnswer."""
    done = _run(project, "check")
    if done.returncode not in JUDGED and not (done.returncode == COULD_NOT_RUN and done.stdout.strip()):
        raise NoAnswer("failed", _failure(done))
    findings = _read(list[Finding], done.stdout)
    unreadable = any(finding.code == "toml_invalid" for finding in findings)
    return Answer(findings, complete=done.returncode in JUDGED and not unreadable)


def belongs_to_boundary(project: Path, file: str) -> bool:
    """project의 file이 경계에 속하는지. 지운 파일이면 그 자리에 있을 때를 기준으로 본다. 답을 받지 못하면 NoAnswer.

    읽을 수 없는 선언이 있어 알 수 없으면, 속한 것을 놓치지 않게 속한다고 본다.
    """
    done = _run(project, "usable", "--", file)
    if done.returncode == COULD_NOT_RUN:  # 읽을 수 없는 선언이 있으면 그것을 출력한다. 출력이 없으면 프로젝트의 파일이 아니다
        return bool(done.stdout.strip())
    if done.returncode != 0:
        raise NoAnswer("failed", _failure(done))
    return _read(_Usable, done.stdout).boundary is not None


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


def _run(project: Path, *arguments: str) -> subprocess.CompletedProcess[str]:
    limit = _time_limit()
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
