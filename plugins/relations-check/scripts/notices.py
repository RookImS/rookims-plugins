"""훅이 Claude에게 넘기는 안내문을 만든다.

문구는 messages/notices.json에 있고 read_notice_text가 읽는다. 나머지 함수는 받은 값만 다루고 파일을 읽지 않는다.
목록이 전부가 아니라는 문장(not_exhaustive)을 늘 넣어, 관계 파일에 없는 연결은 검색으로 찾고 검색으로
닿지 않는 연결만 관계 파일에 적게 한다(README.ko.md '놓침을 줄이는 장치').
"""

from __future__ import annotations

from dataclasses import dataclass, fields
from pathlib import Path
from typing import Sequence

from links import Link, Pending, Unmatched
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
    pending_head: str
    changed_line: str
    more_changed: str
    pending_tail: str
    unmatched_head: str
    unmatched_line: str
    more_unmatched: str
    unmatched_tail: str
    link_line: str
    more_links: str
    more_names: str
    not_exhaustive: str
    skill_hint: str
    config_error: str
    shell_head: str
    shell_file: str
    shell_mentions: str
    new_files: str


def read_notice_text(directory: Path) -> NoticeText:
    """directory의 notices.json을 읽는다. 형식이 맞지 않으면 ValueError."""
    names = tuple(field.name for field in fields(NoticeText))
    return NoticeText(**read_messages(directory / NOTICE_FILE, names))


def _link_lines(text: NoticeText, links: Sequence[Link]) -> list[str]:
    lines = [text.link_line.format(target=link.target, why=link.why) for link in links[:MAX_ITEMS]]
    if len(links) > MAX_ITEMS:
        lines.append(text.more_links.format(count=len(links) - MAX_ITEMS))
    return lines


def _names(text: NoticeText, mentions: Sequence[str]) -> str:
    names = ", ".join(f"`{m}`" for m in mentions[:MAX_ITEMS])
    if len(mentions) > MAX_ITEMS:
        names += text.more_names.format(count=len(mentions) - MAX_ITEMS)
    return names


def edit_notice(text: NoticeText, rel_path: str, links: list[Link], mentions: list[str]) -> str | None:
    """파일을 고친 직후의 안내. 묶인 상대도 이름을 적은 파일도 없으면 None."""
    if not links and not mentions:
        return None
    lines = [text.edit_head.format(rel_path=rel_path)]
    if links:
        lines.append(text.edit_links_head)
        lines += _link_lines(text, links)
    if mentions:
        lines.append(text.edit_mentions.format(names=_names(text, mentions)))
    lines.append(" ".join((text.edit_tail, text.not_exhaustive, text.skill_hint)))
    return "\n".join(lines)


def shell_notice(text: NoticeText, files: Sequence[tuple[str, list[Link], list[str]]]) -> str | None:
    """셸 명령이 끝난 직후의 안내. files는 (바뀐 파일, 묶인 상대, 그 경로를 적은 파일)이다.

    묶인 상대도 경로를 적은 파일도 없는 파일은 싣지 않고, 실을 것이 없으면 None.
    """
    shown = [(rel_path, links, mentions) for rel_path, links, mentions in files if links or mentions]
    if not shown:
        return None
    lines = [text.shell_head]
    for rel_path, links, mentions in shown[:MAX_ITEMS]:
        lines.append(text.shell_file.format(rel_path=rel_path))
        lines += _link_lines(text, links)
        if mentions:
            lines.append(text.shell_mentions.format(names=_names(text, mentions)))
    if len(shown) > MAX_ITEMS:
        lines.append(text.more_changed.format(count=len(shown) - MAX_ITEMS))
    lines.append(" ".join((text.edit_tail, text.not_exhaustive, text.skill_hint)))
    return "\n".join(lines)


def new_files_notice(text: NoticeText, names: Sequence[str]) -> str | None:
    """새로 만든 파일(names)에 적을 관계가 있는지 확인하라는 안내. names가 비었으면 None."""
    return text.new_files.format(names=_names(text, names)) if names else None


def stop_reason(text: NoticeText, pending: list[tuple[str, Pending]],
                unmatched: list[tuple[str, Unmatched]]) -> str:
    """응답을 마치려 할 때 막는 이유. pending은 (root, Pending), unmatched는 (관계 파일 경로, Unmatched)의 목록이다."""
    lines: list[str] = []
    if pending:
        lines.append(text.pending_head)
        for root, item in pending[:MAX_ITEMS]:
            lines.append(text.changed_line.format(changed=item.changed, root=root))
            lines += _link_lines(text, item.links)
        if len(pending) > MAX_ITEMS:
            lines.append(text.more_changed.format(count=len(pending) - MAX_ITEMS))
        lines.append(" ".join((text.pending_tail, text.not_exhaustive)))
    if unmatched:
        lines.append(text.unmatched_head)
        for path, side in unmatched[:MAX_ITEMS]:
            lines.append(text.unmatched_line.format(index=side.index, key=side.key, pattern=side.pattern, path=path))
        if len(unmatched) > MAX_ITEMS:
            lines.append(text.more_unmatched.format(count=len(unmatched) - MAX_ITEMS))
        lines.append(text.unmatched_tail)
    lines.append(text.skill_hint)
    return "\n".join(lines)


def config_error_notice(text: NoticeText, path: str, error: str) -> str:
    """관계 파일(path)이 형식에 맞지 않아 아무것도 검사하지 못했다는 안내."""
    return text.config_error.format(path=path, error=error)
