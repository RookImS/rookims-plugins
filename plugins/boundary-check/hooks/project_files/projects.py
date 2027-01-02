"""어느 디렉터리가 이 플러그인이 볼 프로젝트인지 찾는다.

검사 설정이 있는 디렉터리가 프로젝트다(docs/directory-boundary-rules.ko.md의 2.4절). 설정의 내용은 검사기만 읽는다.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Iterable, Optional

from project_files.git import GitFailed, git_entries, repository_of

SETTINGS_FILE = "boundary-check.toml"
# 사용자의 승인을 받기 전에 구조를 만들어 보는 디렉터리의 이름. skills/design/SKILL.ko.md와 skills/adopt/SKILL.ko.md가 이 이름으로 만들게
# 한다. 거기에서 무엇을 언제 검사할지는 스킬이 단계마다 정하므로, 훅은 그 안의 프로젝트를 보지 않는다.
DRAFTS = "boundary-check-draft"


def project_of(place: Path) -> Optional[Path]:
    """place를 담은 가장 가까운 프로젝트. place가 아직 없어도 된다. 승인받기 전의 초안이면 없는 것으로 본다.

    심볼릭 링크를 거친 경로로도 같은 프로젝트를 가리킬 수 있으므로, 링크를 모두 따라간 경로로 찾아 하나로 본다.
    """
    real = Path(os.path.realpath(place))
    return None if _is_draft(real) else next((above for above in (real, *real.parents) if is_project(above)), None)


def is_project(directory: Path) -> bool:
    # Path.is_file()은 Python 3.14 전까지, 들어갈 권한이 없는 디렉터리에서 예외를 낸다.
    return os.path.isfile(directory / SETTINGS_FILE)


def _is_draft(place: Path) -> bool:
    return DRAFTS in place.parts


def projects_below(directories: Iterable[Path]) -> list[Path]:
    """directories 아래에서 git이 관리하는 프로젝트들. 저장소가 아닌 곳에서는 찾지 않는다.

    프로젝트 여럿을 담은 저장소의 맨 위에서 명령을 실행하면, 명령에 이름이 나오지 않은 프로젝트의 파일도 바뀐다.
    디스크를 훑지 않고 git이 이미 가진 목록만 보므로, 이 플러그인을 쓰지 않는 큰 저장소에서도 느려지지 않는다.
    """
    found: list[Path] = []
    asked: list[tuple[Path, Path]] = []  # 저장소와, 그 안에서 물어본 디렉터리
    for directory in sorted({Path(os.path.realpath(one)) for one in directories}, key=lambda one: len(one.parts)):
        repository = repository_of(directory)
        if repository is None or any(repository == one and directory.is_relative_to(top) for one, top in asked):
            continue
        asked.append((repository, directory))
        try:
            names = git_entries(directory, "ls-files", "-z", "--cached", "--", f":(glob)**/{SETTINGS_FILE}")
        except GitFailed:  # 검사할 프로젝트가 있는지도 모르는 곳이라 알릴 것이 없다
            continue
        places = [directory / Path(name).parent for name in names]
        found += [place for place in places if is_project(place) and not _is_draft(place)]
    return found

