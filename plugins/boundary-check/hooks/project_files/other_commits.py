"""git이 다른 커밋에서 가져온 파일을 가려낸다(예: 브랜치를 바꾸거나 pull한 때, 병합하다가 충돌로 멈춘 때).

그 파일은 git을 실행한 쪽이 만든 것이 아니라, 전에 커밋한 쪽이 만든 것이다. 그래서 지금 내용이 전에 만든 커밋에 있던 것과 같으면
가져온 것으로 본다.
"""

from __future__ import annotations

import os
from functools import partial
from pathlib import Path
from typing import Iterable, Optional, Sequence

from project_files.git import GitFailed, ask_git, git_entries, repository_of
from project_files.listing import Changes

# git이 지금 하는 일에 쓰는 커밋. HEAD가 아닌 것은 충돌로 멈춘 동안에만 있고, 가져오는 중인 커밋을 가리킨다.
POINTERS = ("HEAD", "MERGE_HEAD", "CHERRY_PICK_HEAD", "REBASE_HEAD")
LOG = ("-c", "log.showSignature=false", "log", "-z", "--ignore-missing")


def commits_now(repository: Path) -> list[str]:
    """git이 지금 하는 일에 쓰는 커밋들. 첫째가 HEAD다. 저장소가 아니거나 아직 커밋이 없으면 비어 있다."""
    try:
        return git_entries(repository, *LOG, "--no-walk=unsorted", "--format=%H", *POINTERS)
    except GitFailed:
        return []


def from_other_commits(project: Path, changes: Changes, seen: Sequence[str], since: int) -> set[str]:
    """changes 가운데 since(ns)보다 먼저 만든 커밋에서 온 것. 경로는 프로젝트 기준이다.

    seen은 since에 git이 쓰던 커밋들이다(commits_now). 그때의 HEAD에 그대로 있으면서 그 커밋의 내용으로 되돌린 것(예: git restore)은
    커밋하지 않은 변경을 없앤 것이지 가져온 것이 아니라서 넣지 않는다. 처음 보는 프로젝트이면 seen은 비어 있다.
    git이 답하지 못하면 가져온 것이 없다고 본다.
    """
    brought = set[str]()
    for inside, names in _by_repository(project, changes.names()).items():
        repository = project / inside if inside else repository_of(project)
        if repository is None:
            continue
        above = "" if inside or repository == project else f"{project.relative_to(repository)}/"
        # 프로젝트를 담은 저장소의 커밋만 적어 둔다. 안에 있는 다른 저장소는 처음 보는 것과 같게 다룬다.
        known = () if inside else seen
        try:
            found = _from_old_commits(repository, {above + name[len(inside):]: name in changes.present for name in names},
                                      known, since)
        except GitFailed:
            continue
        brought |= {inside + name[len(above):] for name in found}
    return brought


def _from_old_commits(repository: Path, files: dict[str, bool], seen: Sequence[str], since: int) -> set[str]:
    """files(저장소 기준의 경로마다 지금 있는지) 가운데 옛 커밋에서 온 것."""
    now = commits_now(repository)
    moved = now[:1] != list(seen[:1])
    if not moved and not now[1:]:
        return set()
    # git이 적는 시각은 초 단위라, since와 같은 초에 만든 커밋은 그 뒤에 만든 것으로 본다.
    made = [line.split() for line in
            git_entries(repository, *LOG, f"--since={since // 1_000_000_000}", "--format=%H %P", *POINTERS)]
    new = {commit for commit, *_ in made}
    old = {*seen, *now, *(parent for _, *parents in made for parent in parents)} - new
    here = {} if moved else _tree(repository, now[0]) or {}
    trees = [tree for tree in map(partial(_tree, repository), old) if tree is not None]
    hashes = _hashes(repository, (name for name, present in files.items() if present))
    brought = {name for name, written in hashes.items()
               if written != here.get(name) and any(tree.get(name) == written for tree in trees)}
    gone = [name for name, present in files.items() if not present]
    if gone and seen:  # 없어진 파일은, 그때의 HEAD에 있었고 옛 커밋 가운데 그 파일이 없는 것이 있으면 git이 지운 것이다
        before = _tree(repository, seen[0]) or {}
        brought |= {name for name in gone if name in before and any(name not in tree for tree in trees)}
    return brought


def _tree(repository: Path, commit: str) -> Optional[dict[str, str]]:
    """commit에 있는 파일마다 내용의 해시. 커밋이 없어졌으면 None."""
    try:
        entries = (entry.split("\t", 1) for entry in git_entries(repository, "ls-tree", "-r", "-z", commit))
        return {name: described.rsplit(" ", 1)[1] for described, name in entries}
    except GitFailed:
        return None


def _hashes(repository: Path, names: Iterable[str]) -> dict[str, str]:
    """names마다, 지금 내용을 git이 커밋에 적을 때의 해시."""
    # 이름을 한 줄에 하나씩 넘기므로 다르게 읽힐 이름은 뺀다. 심볼릭 링크는 가리키는 파일을 읽으므로 뺀다.
    asked = [name for name in names
             if "\n" not in name and not name.startswith('"') and not os.path.islink(repository / name)]
    if not asked:
        return {}
    return dict(zip(asked, ask_git(repository, "hash-object", "--stdin-paths", given="\n".join(asked)).split("\n")))


def _by_repository(project: Path, names: Iterable[str]) -> dict[str, list[str]]:
    """names를 담은 저장소마다 모은다. 키는 저장소의 자리(프로젝트 기준)이고, 프로젝트를 담은 저장소는 빈 문자열이다."""
    places: dict[str, str] = {"": ""}

    def place_of(directory: str) -> str:
        if directory not in places:
            places[directory] = (f"{directory}/" if os.path.exists(f"{project}/{directory}/.git")
                                 else place_of(os.path.dirname(directory)))
        return places[directory]

    grouped: dict[str, list[str]] = {}
    for name in names:
        grouped.setdefault(place_of(os.path.dirname(name)), []).append(name)
    return grouped
