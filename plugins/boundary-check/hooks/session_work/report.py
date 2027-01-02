"""이 세션이 한 일을 보고 에이전트나 사용자에게 알릴 것."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Literal

from checker_answers.finding import Finding


@dataclass(frozen=True)
class NewFindings:
    """한 프로젝트에서 처음 본 것들."""

    project: Path
    findings: list[Finding]
    # 이 세션의 호출이 한 일인지. 거짓이면 백그라운드 명령만 실행 중일 때 나타나, 다른 쪽이 한 일일 수도 있다.
    certain: bool


@dataclass(frozen=True)
class NotChecked:
    """프로젝트를 검사하지 못했다."""

    project: Path
    # 검사기를 빌드하지 않음, 제때 답하지 않음, 실행하지 못함, 이 세션보다 먼저 깨져 있던 선언 때문에 판정하지 못함
    reason: Literal["not_built", "too_slow", "failed", "unreadable"]
    detail: str


@dataclass(frozen=True)
class Unfinished:
    """한 프로젝트에서 응답을 마치기 전에 볼 것."""

    project: Path
    left: list[Finding]  # 이 세션의 일 때문에 생겨 남은 위반
    old: list[Finding]  # files에 있지만, 이 세션의 일 때문에 생긴 것으로 확인되지는 않은 위반
    files: list[str]  # 이번 응답에서 바꾼 파일과, 앞에서 중단된 응답에서 바꾼 파일


@dataclass(frozen=True)
class LeftBehind:
    """한 프로젝트에서, 이 세션의 일 때문에 생긴 위반을 남긴 채 응답을 마친다."""

    project: Path
    violations: list[Finding]


@dataclass
class Report:
    heard: bool = True  # 훅이 내보낸 메시지를 Claude나 사용자가 보는지. 아니면 알린 것으로 치지 않아 다음에 알린다
    started_over: bool = False  # 이 세션이 앞에서 한 일의 기록을 읽을 수 없어 새로 시작했는지
    new: list[NewFindings] = field(default_factory=lambda: [])
    not_checked: list[NotChecked] = field(default_factory=lambda: [])
    unfinished: list[Unfinished] = field(default_factory=lambda: [])
    # 지난번에 본 뒤로 달라진 파일의 절대 경로. 지운 것도 있고, 다른 세션이 고치거나 git이 가져온 것은 없다
    changed: list[Path] = field(default_factory=lambda: [])
    left_behind: list[LeftBehind] = field(default_factory=lambda: [])
