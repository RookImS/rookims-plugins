"""git을 명령으로 불러 묻는다. git을 부르는 것은 이 파일뿐이다."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path
from typing import Optional

TIME_LIMIT = 20.0  # 초. 파일 목록은 만 개인 프로젝트에서도 0.05초 안에 나온다(2027-01-02)
# 이미 어느 저장소인지 정해 둔 환경(예: git의 훅)에서 실행되면, 묻는 디렉터리의 저장소가 아니라 그 저장소를 보게 된다. 검사기도
# 같은 변수를 지우므로(checker/src/project_files/repositories.rs), 둘이 같은 파일을 본다.
SET_REPOSITORY = ("GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE")


class GitFailed(Exception):
    """git이 답하지 못했다."""


def git_entries(directory: Path, *arguments: str) -> list[str]:
    """directory에서 git을 실행해, NUL로 나눠 출력한 것들을 돌려준다. 실패하면 GitFailed."""
    return [entry for entry in ask_git(directory, *arguments).split("\0") if entry]


def ask_git(directory: Path, *arguments: str, given: str = "") -> str:
    """directory에서 git을 실행해 출력한 것을 돌려준다. given은 표준 입력으로 준다. 실패하면 GitFailed."""
    environment = {name: value for name, value in os.environ.items() if name not in SET_REPOSITORY}
    try:
        done = subprocess.run(["git", "-C", str(directory), *arguments], input=given, capture_output=True,
                              encoding="utf-8", errors="surrogateescape", timeout=TIME_LIMIT, env=environment,
                              check=False)
    except (OSError, subprocess.TimeoutExpired) as error:
        raise GitFailed(str(error)) from error
    if done.returncode != 0:
        raise GitFailed(done.stderr.strip() or f"git {arguments[0]} ended with {done.returncode}")
    return done.stdout


def repository_of(directory: Path) -> Optional[Path]:
    """directory를 담은 저장소의 작업 디렉터리. git을 실행하지 않고 `.git`이 있는 가장 가까운 디렉터리를 찾는다."""
    return next((place for place in (directory, *directory.parents) if os.path.exists(place / ".git")), None)
