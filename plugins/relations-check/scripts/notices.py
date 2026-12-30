"""훅이 Claude에게 넘기는 안내문을 만든다.

문구는 messages/notices.json에 있고 read_notice_text가 읽는다. 나머지 함수는 받은 값만 다루고 파일을 읽지 않는다.
목록이 전부가 아니라는 문장(search_too)을 늘 넣어, 관계 파일에 없는 곳은 검색으로 찾게 한다(README.ko.md '훅').
"""

from __future__ import annotations

from dataclasses import dataclass, fields, replace
from pathlib import Path
from typing import Sequence

from asked import Asked
from links import Link, Pending, Tied, Unmatched
from messages import read_messages

NOTICE_FILE = "notices.json"
MAX_ITEMS = 15  # 한 안내에 싣는 항목 수의 상한. 넘으면 개수만 적는다.


@dataclass(frozen=True)
class NoticeText:
    """messages/notices.json의 문구. 필드 이름이 그 파일의 키다."""

    edit_head: str
    edit_links_head: str
    edit_mentions: str
    edit_tail: str
    must_head: str
    must_tail: str
    pending_head: str
    pending_tail: str
    unopened_head: str
    unopened_line: str
    unopened_tail: str
    reply_tail: str
    file_line: str
    more_changed: str
    unmatched_head: str
    unmatched_line: str
    more_unmatched: str
    unmatched_tail: str
    link_line: str
    must_line: str
    more_links: str
    more_names: str
    names_under_root: str
    search_too: str
    skill_hint: str
    config_error: str
    shell_head: str
    shell_mentions: str
    new_files: str


def read_notice_text(directory: Path) -> NoticeText:
    """directory의 notices.json을 읽는다. 형식이 맞지 않으면 ValueError."""
    names = tuple(field.name for field in fields(NoticeText))
    return NoticeText(**read_messages(directory / NOTICE_FILE, names))


def _link_lines(text: NoticeText, links: Sequence[Link]) -> list[str]:
    lines = [(text.must_line if link.must else text.link_line).format(target=link.target, why=link.why)
             for link in links[:MAX_ITEMS]]
    if len(links) > MAX_ITEMS:
        lines.append(text.more_links.format(count=len(links) - MAX_ITEMS))
    return lines


def _names(text: NoticeText, mentions: Sequence[str]) -> str:
    names = ", ".join(f"`{m}`" for m in mentions[:MAX_ITEMS])
    if len(mentions) > MAX_ITEMS:
        names += text.more_names.format(count=len(mentions) - MAX_ITEMS)
    return names


def edit_notice(text: NoticeText, tied: Sequence[Tied]) -> str | None:
    """파일 하나를 고친 직후의 안내. tied는 그 파일을 root마다 찾은 결과다.

    묶인 상대도 경로를 적은 파일도 없는 root는 싣지 않고, 실을 것이 없으면 None.
    """
    lines: list[str] = []
    for item in _with_partners(tied):
        lines.append(text.edit_head.format(name=item.name, root=item.root))
        if item.links:
            lines.append(text.edit_links_head)
            lines += _link_lines(text, item.links)
        if item.mentions:
            lines.append(text.edit_mentions.format(names=_names(text, item.mentions)))
    if not lines:
        return None
    lines.append(" ".join((text.edit_tail, text.search_too, text.skill_hint)))
    return "\n".join(lines)


def shell_notice(text: NoticeText, tied: Sequence[Tied]) -> str | None:
    """셸 명령이 끝난 직후의 안내. tied는 바뀐 파일들을 root마다 찾은 결과다.

    묶인 상대도 경로를 적은 파일도 없는 것은 싣지 않고, 실을 것이 없으면 None.
    """
    shown = _with_partners(tied)
    if not shown:
        return None
    lines = [text.shell_head]
    for item in shown[:MAX_ITEMS]:
        lines.append(text.file_line.format(name=item.name, root=item.root))
        lines += _link_lines(text, item.links)
        if item.mentions:
            lines.append(text.shell_mentions.format(names=_names(text, item.mentions)))
    if len(shown) > MAX_ITEMS:
        lines.append(text.more_changed.format(count=len(shown) - MAX_ITEMS))
    lines.append(" ".join((text.edit_tail, text.search_too, text.skill_hint)))
    return "\n".join(lines)


def _with_partners(tied: Sequence[Tied]) -> list[Tied]:
    """묶인 상대나 경로를 적은 파일이 있는 것만 남긴다."""
    return [item for item in tied if item.links or item.mentions]


def new_files_notice(text: NoticeText, files: Sequence[tuple[Path, str]]) -> str | None:
    """새로 만든 파일(root, root 기준 상대 경로)에 적을 관계가 있는지 확인하라는 안내. files가 비었으면 None."""
    if not files:
        return None
    groups = [text.names_under_root.format(names=_names(text, [name for at, name in files if at == root]), root=root)
              for root in dict.fromkeys(root for root, _ in files)]
    return text.new_files.format(names="; ".join(groups))


def _pending_lines(text: NoticeText, pending: Sequence[Pending], must: bool) -> list[str]:
    """확인할 상대 가운데 필수 관계(must)이거나 아닌 것만, 바뀐 파일마다 모아 적는다. 없으면 빈 목록이다."""
    chosen = [replace(item, links=tuple(link for link in item.links if link.must == must)) for item in pending]
    chosen = [item for item in chosen if item.links]
    if not chosen:
        return []
    lines = [text.must_head if must else text.pending_head]
    for item in chosen[:MAX_ITEMS]:
        lines.append(text.file_line.format(name=item.changed, root=item.root))
        lines += _link_lines(text, item.links)
    if len(chosen) > MAX_ITEMS:
        lines.append(text.more_changed.format(count=len(chosen) - MAX_ITEMS))
    lines.append(text.must_tail if must else text.pending_tail)
    return lines


def stop_reason(text: NoticeText, pending: Sequence[Pending], unmatched: Sequence[tuple[str, Unmatched]]) -> str:
    """응답을 마치려 할 때 막는 이유. unmatched는 (관계 파일 경로, Unmatched)의 목록이다."""
    lines = [*_pending_lines(text, pending, must=True), *_pending_lines(text, pending, must=False)]
    if pending:
        lines.append(" ".join((text.reply_tail, text.search_too)))
    if unmatched:
        lines.append(text.unmatched_head)
        lines += [text.unmatched_line.format(place=side.place, pattern=side.pattern, path=path)
                  for path, side in unmatched[:MAX_ITEMS]]
        if len(unmatched) > MAX_ITEMS:
            lines.append(text.more_unmatched.format(count=len(unmatched) - MAX_ITEMS))
        lines.append(text.unmatched_tail)
    lines.append(text.skill_hint)
    return "\n".join(lines)


def unopened_reason(text: NoticeText, left: Sequence[Asked]) -> str:
    """막은 뒤에도 열지 않은 필수 관계의 상대(left)를 다시 알리는 이유."""
    lines = [text.unopened_head]
    lines += [text.unopened_line.format(target=item.target, changed=item.changed, root=item.root, why=item.why)
              for item in left[:MAX_ITEMS]]
    if len(left) > MAX_ITEMS:
        lines.append(text.more_unmatched.format(count=len(left) - MAX_ITEMS))
    lines.append(" ".join((text.unopened_tail, text.reply_tail)))
    return "\n".join(lines)


def config_error_notice(text: NoticeText, path: str, error: str) -> str:
    """관계 파일(path)이 형식에 맞지 않아 거기에 적힌 관계를 검사하지 못했다는 안내."""
    return text.config_error.format(path=path, error=error)
