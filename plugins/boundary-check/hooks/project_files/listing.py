"""프로젝트에 어떤 파일이 있고, 지난번에 본 뒤 무엇이 달라졌는지 본다.

파일의 내용은 읽지 않는다. 내용이 바뀌면 상태가 바뀐 시각, 수정 시각, 크기, inode 가운데 하나는 달라지므로 그것만 비교한다.
"""

from __future__ import annotations

import os
import stat
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Iterator, Optional

from project_files.git import GitFailed, git_entries, repository_of
from project_files.projects import SETTINGS_FILE, is_project

SEPARATOR = "\0"  # 경로에 나올 수 없는 문자


class NotListed(Exception):
    """프로젝트의 파일 목록을 얻지 못했다."""


@dataclass(frozen=True)
class Changes:
    """두 때 사이에 달라진 파일들. 경로는 프로젝트 기준이다."""

    present: dict[str, str] = field(default_factory=lambda: {})  # 지금 있는 파일마다 지금의 상태
    absent: frozenset[str] = frozenset()  # 없어진 파일

    def names(self) -> set[str]:
        return {*self.present, *self.absent}


@dataclass(frozen=True)
class Listing:
    """어느 때의 파일 목록. 경로와 그 파일의 상태를 번갈아 이은 문자열이라, 이것만 비교해도 달라진 것이 있는지 안다."""

    text: str

    def changes_from(self, earlier: Listing) -> Changes:
        """earlier 뒤로 달라진 것."""
        if self.text == earlier.text:
            return Changes()
        old, now = earlier._states(), self._states()
        return Changes({name: state for name, state in now.items() if old.get(name) != state},
                       frozenset(name for name in old if name not in now))

    def changes_since(self, moment: int) -> Changes:
        """앞선 목록이 없을 때, 파일에 남은 시각으로 본 moment(ns) 뒤로 달라진 것. 없어진 파일은 알 수 없다."""
        return Changes({name: state for name, state in self._states().items() if changed_at(state) >= moment})

    def _states(self) -> dict[str, str]:
        parts = self.text.split(SEPARATOR)
        return dict(zip(parts[::2], parts[1::2]))


def list_files(project: Path) -> Listing:
    """지금 project에 있는 파일의 목록. 검사기처럼 git이 관리하는 파일과, 관리하지 않지만 무시하지도 않는 파일을 본다.

    안에 다른 프로젝트가 있으면 그 파일은 넣지 않는다. 파일은 가장 가까운 프로젝트에서 보기 때문이다(projects.project_of).
    git이 답하지 못하면 NotListed.
    """
    try:
        states = dict(_file_states(project))
    except GitFailed as failure:
        raise NotListed(str(failure)) from failure
    return Listing(SEPARATOR.join(part for entry in states.items() for part in entry))


def file_state(path: str) -> Optional[str]:
    """path에 지금 있는 파일의 상태. 파일이 없으면 None."""
    try:
        return _state_of(os.lstat(path))
    except OSError:
        return None


def _state_of(found: os.stat_result) -> str:
    return f"{found.st_ctime_ns} {found.st_mtime_ns} {found.st_size} {found.st_ino}"


def changed_at(state: str) -> int:
    """상태가 바뀐 시각(ns). 수정 시각은 명령이 마음대로 정할 수 있어 쓰지 않는다."""
    return int(state.split(" ", 1)[0])


def _file_states(project: Path) -> Iterator[tuple[str, str]]:
    if repository_of(project) is not None:
        yield from _states_in_repository(project, "")
        return
    with tempfile.TemporaryDirectory() as lent:
        # 저장소가 아니어도 `.gitignore`는 적용된다. 그 뜻을 아는 git에 묻도록 빈 저장소를 잠시 빌려준다.
        git_entries(Path(lent), "init", "--quiet", "--bare", "--template=")
        yield from _states_in_repository(project, "", f"--git-dir={lent}", f"--work-tree={project}")


def _states_in_repository(project: Path, inside: str, *repository: str) -> Iterator[tuple[str, str]]:
    """project의 inside 디렉터리를 담은 저장소에서, 그 디렉터리에 있는 파일의 경로(프로젝트 기준)와 상태."""
    names = git_entries(project / inside, *repository, "ls-files", "-z", "--cached", "--others", "--exclude-standard")
    above_settings = (name[:-len(SETTINGS_FILE)] for name in names if name.endswith(f"/{SETTINGS_FILE}"))
    other_projects = tuple(above for above in above_settings if is_project(project / inside / above))
    for name in names:
        if name.startswith(other_projects):
            continue
        path = inside + name
        try:
            found = os.lstat(f"{project}/{path}")
        except OSError:  # 지웠지만 git에는 아직 있는 파일
            continue
        if not stat.S_ISDIR(found.st_mode):
            yield path, _state_of(found)
        elif os.path.exists(f"{project}/{path}/.git") and not is_project(project / path):
            # 안에 있는 다른 저장소는 이름 하나로 나온다. 안의 파일은 그 저장소에 묻는다.
            yield from _states_in_repository(project, path.rstrip("/") + "/")
