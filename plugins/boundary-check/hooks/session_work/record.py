"""훅이 세션 동안 이어서 쓰는 기록의 모양."""

from __future__ import annotations

from dataclasses import dataclass, field

from checker_answers.finding import Finding


MAIN_AGENT = ""  # 훅 입력의 agent_id는 하위 에이전트에만 있다


@dataclass
class Work:
    """달라진 파일과, 그 때문에 새로 어긋나 아직 남은 위반."""

    files: list[str] = field(default_factory=lambda: [])
    violations: list[Finding] = field(default_factory=lambda: [])


@dataclass
class ProjectRecord:
    listing: str  # 지난번에 검사한 때의 파일 목록(Listing.text)
    looked: int  # 지난번에 본 때(ns)
    commits: list[str]  # 그때 git이 쓰던 커밋들(other_commits.commits_now)
    # 이 세션의 일 때문에 생긴 것이 아닌 것. 이 세션의 일 때문에 생겼어도 한 번 알리면 끝나는 것(위반이 아닌 것)도 넣는다.
    # 없어져도 지우지 않는다. git으로 잠시 치웠던 변경처럼, 없어졌다가 돌아와도 전부터 있던 것이다.
    before: list[Finding] = field(default_factory=lambda: [])
    before_known: bool = False  # before에 빠진 것이 없는지. 선언을 읽을 수 없는 동안에는 전부터 있던 것을 다 알지 못한다
    old: list[Finding] = field(default_factory=lambda: [])  # before 가운데 지금 있는 것
    gone: list[Finding] = field(default_factory=lambda: [])  # 이 세션의 일 때문에 생겼다가 없어진 위반
    left: Work = field(default_factory=Work)  # 이 세션이 앞선 응답에서 남긴 위반과, 물어보지 못하고 끝난 응답에서 바꾼 파일
    own: Work = field(default_factory=Work)  # 이번 응답에서, 이 세션의 호출이 시작하고 끝나는 사이에 달라진 것
    background: Work = field(default_factory=Work)  # 이 세션의 백그라운드 명령만 실행 중일 때 달라진 것
    unanswered: bool = False  # 이 세션이 바꾼 것 가운데, 검사기가 프로젝트 전체를 판정한 답을 아직 받지 못한 것이 있는지
    failed: bool = False  # 지난번에 보려다 실패했는지. 그러면 적어 둔 것이 지금과 맞는지 알 수 없다


@dataclass
class SessionRecord:
    # 도구를 실행 중인 에이전트마다, 시작한 때(ns). 한 에이전트는 한꺼번에 부른 도구가 모두 끝나야 다음 도구를 부른다.
    running: dict[str, int] = field(default_factory=lambda: {})
    background: bool = False  # 이 세션의 백그라운드 명령이 실행 중인지
    projects: dict[str, ProjectRecord] = field(default_factory=lambda: {})  # 프로젝트의 절대 경로마다
    stopped: str = ""  # 마지막으로 멈춘 응답의 prompt_id
    told: list[str] = field(default_factory=lambda: [])  # 세션에 한 번만 알리는 것 가운데 이미 알린 것
    too_slow: list[str] = field(default_factory=lambda: [])  # 검사기가 제때 답하지 않아 더 보지 않는 프로젝트의 절대 경로
    # 앞의 기록을 읽을 수 없어 새로 시작했고, 아직 그렇다고 알리지 않았는지. 앞에서 한 일은 메인 에이전트가 직접 확인해야
    # 하므로, 메인 에이전트도 메시지를 볼 수 있는 때(부른 도구가 모두 끝난 뒤) 알린다.
    started_over: bool = False
