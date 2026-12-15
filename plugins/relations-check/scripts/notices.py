"""훅이 Claude에게 넘기는 안내문을 만든다. 받은 값만 다루고 파일을 읽지 않는다.

안내문은 에이전트가 읽으므로 영어로 쓴다. 목록이 전부가 아니라는 문장을 늘 넣어, 관계 파일에 없는
연결은 검색으로 찾고 검색으로 닿지 않는 연결만 관계 파일에 적게 한다(README.ko.md '놓침을 줄이는 장치').
"""

from __future__ import annotations

from relations import Link, Pending, Unmatched

MAX_ITEMS = 15  # 한 안내에 싣는 항목 수의 상한. 넘으면 개수만 적는다.
NOT_EXHAUSTIVE = ("This list holds only recorded relations and name pairs. Search for the names and "
                  "values you changed as well. When you find a file that had to change but that such "
                  "a search does not reach, record that link in the same change.")
SKILL_HINT = "The relations-check:relations skill covers how to handle this and how to record a relation."
UNMATCHED_HEAD = "relations-check: these relations point at no file, so they no longer check anything."
UNMATCHED_TAIL = ("A file they named was probably deleted, moved or renamed. Point each relation at the "
                  "file's new path, or remove it if the link no longer holds.")


def _link_lines(links: tuple[Link, ...] | list[Link]) -> list[str]:
    lines = [f"  - {link.target}: {link.why}" for link in links[:MAX_ITEMS]]
    if len(links) > MAX_ITEMS:
        lines.append(f"  - … and {len(links) - MAX_ITEMS} more")
    return lines


def edit_notice(rel_path: str, links: list[Link], mentions: list[str]) -> str | None:
    """파일을 고친 직후의 안내. 묶인 상대도 이름을 적은 파일도 없으면 None."""
    if not links and not mentions:
        return None
    lines = [f"relations-check: `{rel_path}` is tied to other files."]
    if links:
        lines.append("Tied by the relations file or the name-pair rule:")
        lines += _link_lines(links)
    if mentions:
        shown = ", ".join(f"`{m}`" for m in mentions[:MAX_ITEMS])
        more = f" and {len(mentions) - MAX_ITEMS} more" if len(mentions) > MAX_ITEMS else ""
        lines.append(f"Files that name this path: {shown}{more}.")
    lines.append("Check whether this change makes any of them wrong. " + NOT_EXHAUSTIVE + " " + SKILL_HINT)
    return "\n".join(lines)


def stop_reason(pending: list[tuple[str, Pending]], unmatched: list[tuple[str, Unmatched]]) -> str:
    """응답을 마치려 할 때 막는 이유. pending은 (root, Pending), unmatched는 (root, Unmatched)의 목록이다."""
    lines: list[str] = []
    if pending:
        lines.append("relations-check: these files changed in this session while files tied to them did not.")
        for root, item in pending[:MAX_ITEMS]:
            lines.append(f"- `{item.changed}` (under `{root}`)")
            lines += _link_lines(item.links)
        if len(pending) > MAX_ITEMS:
            lines.append(f"- … and {len(pending) - MAX_ITEMS} more changed files")
        lines.append("Read each tied file. Update it when this session's change makes it wrong; otherwise "
                     "say in your reply why it stays as it is. " + NOT_EXHAUSTIVE)
    if unmatched:
        lines.append(UNMATCHED_HEAD)
        for root, side in unmatched[:MAX_ITEMS]:
            lines.append(f"- relations[{side.index}].{side.key} `{side.pattern}` in `{root}/docs/relations.json`")
        if len(unmatched) > MAX_ITEMS:
            lines.append(f"- … and {len(unmatched) - MAX_ITEMS} more")
        lines.append(UNMATCHED_TAIL)
    lines.append(SKILL_HINT)
    return "\n".join(lines)
