"""알릴 것을 Claude와 사용자가 읽을 메시지로 만든다. 템플릿은 같은 디렉터리의 texts.json에 있다.

훅이 돌려준 메시지가 한도를 넘으면 Claude에게는 잘린 것만 보이므로, 긴 목록은 여기에서 줄이고 모두 보는 방법을 적는다.
"""

from __future__ import annotations

import shlex
from dataclasses import dataclass
from pathlib import Path
from typing import Iterable, Iterator, Union

from checker_answers.finding import Finding
from session_work.report import NewFindings, NotChecked, Report, Unfinished
from typed_json.json_file import read_json_file

TEXTS = Path(__file__).with_name("texts.json")
RULES = Path(__file__).resolve().parents[2] / "docs" / "directory-boundary-rules.ko.md"
LIMIT = 9_500  # 문자의 수. Claude Code가 훅의 메시지를 자르는 한도는 10,000자다(hooks reference, 2027-01-02에 확인)
SHOWN_FILES = 10


@dataclass(frozen=True)
class _Items:
    """길면 줄여 적을 목록."""

    texts: list[str]
    project: Path


_Part = Union[str, _Items]


class Notices:
    """texts.json의 템플릿으로 메시지를 만든다."""

    def __init__(self) -> None:
        self._texts: dict[str, str] = read_json_file(dict[str, str], TEXTS) or {}

    def while_working(self, report: Report) -> str:
        """호출 사이에 Claude에게 알릴 메시지. 알릴 것이 없으면 빈 문자열이다."""
        parts: list[_Part] = []
        if report.started_over:
            parts += [self._texts["started_over"], self._texts["started_over_tail"], self._texts["user_knows"]]
        for failure in report.not_checked:
            parts += self._not_checked(failure)
        for new in report.new:
            parts += self._new_findings(new)
        if report.new:
            parts.append(self._text("rules", rules=str(RULES)))
        return _joined(parts, self._texts["more"])

    def before_finishing(self, report: Report) -> str:
        """응답을 마치기 전에 Claude를 멈추고 보일 메시지. 멈출 까닭이 없으면 빈 문자열이다."""
        if not report.unfinished:
            return ""
        parts: list[_Part] = []
        for unfinished in report.unfinished:
            parts += self._unfinished(unfinished)
        for new in report.new:
            rest = [finding for finding in new.findings if finding.kind != "violation"]
            parts += self._new_findings(NewFindings(new.project, rest, new.certain))
        parts += [self._text("questions", files=self._files(report.unfinished)), self._texts["answer"],
                  self._text("rules", rules=str(RULES))]
        return _joined(parts, self._texts["more"])

    def for_user(self, report: Report) -> str:
        """사용자에게 바로 보일 메시지. 기록을 새로 시작한 것과 검사하지 못한 것, 위반을 남긴 채 마친다는 것을 알린다."""
        lines = [self._texts["started_over"]] if report.started_over else []
        lines += [self._failure(failure) for failure in report.not_checked]
        lines += [self._text("left_behind", project=str(one.project), places=self._named(map(_place, one.violations)))
                  for one in report.left_behind]
        return "\n".join(lines)[:LIMIT]

    def _text(self, name: str, **values: str) -> str:
        return self._texts[name].format(**values)

    def _not_checked(self, failure: NotChecked) -> Iterator[_Part]:
        yield self._failure(failure)
        if failure.reason == "unreadable":
            yield self._texts["unreadable_tail"]
        yield self._texts["user_knows"]

    def _failure(self, failure: NotChecked) -> str:
        return self._text(failure.reason, project=str(failure.project), detail=failure.detail)

    def _new_findings(self, new: NewFindings) -> Iterator[_Part]:
        if not new.certain:
            yield from self._list("doubtful", new.findings, new.project, "doubtful_tail")
            return
        for kind, head, tail in (("violation", "new_violations", "new_violations_tail"),
                                 ("unjudged", "new_unjudged", "new_unjudged_tail"), ("notice", "new_notices", "")):
            yield from self._list(head, [finding for finding in new.findings if finding.kind == kind], new.project, tail)

    def _unfinished(self, unfinished: Unfinished) -> Iterator[_Part]:
        yield from self._list("left", unfinished.left, unfinished.project, "left_tail")
        yield from self._list("old", unfinished.old, unfinished.project, "")

    def _list(self, head: str, findings: list[Finding], project: Path, tail: str) -> Iterator[_Part]:
        """findings가 있으면 머리말, 목록, 할 일을 차례로 낸다."""
        if findings:
            yield self._text(head, project=str(project))
            yield _Items([self._finding(finding) for finding in findings], project)
            if tail:
                yield self._texts[tail]

    def _finding(self, finding: Finding) -> str:
        return self._text("finding", place=_place(finding), code=finding.code, rule=finding.rule,
                          message=finding.message, fix=finding.fix)

    def _files(self, unfinished: list[Unfinished]) -> str:
        """바꾼 파일들. 프로젝트가 여럿이면 어느 것인지 알 수 있게 절대 경로로 적는다."""
        return self._named([str(one.project / file) for one in unfinished for file in one.files] if len(unfinished) > 1
                           else unfinished[0].files)

    def _named(self, names: Iterable[str]) -> str:
        """names를 한 줄에 잇는다. 많으면 앞의 몇 개만 적고 남은 수를 적는다."""
        every = list(names)
        shown = [self._text("file", file=name) for name in every[:SHOWN_FILES]]
        hidden = len(every) - len(shown)
        return ", ".join(shown) + (" " + self._text("more_files", count=str(hidden)) if hidden else "")


def _place(finding: Finding) -> str:
    return finding.file if finding.line is None else f"{finding.file}:{finding.line}"


def _joined(parts: list[_Part], more: str) -> str:
    """parts를 잇는다. 줄일 수 없는 부분을 뺀 자리를 목록끼리 똑같이 나눠 쓴다."""
    lists = sum(isinstance(part, _Items) for part in parts)
    fixed = sum(len(part) + 1 for part in parts if isinstance(part, str))
    room = (LIMIT - fixed) // max(lists, 1)
    return "\n".join(part if isinstance(part, str) else _shortened(part, room, more) for part in parts)


def _shortened(items: _Items, room: int, more: str) -> str:
    """items를 앞에서부터 room자 안에 드는 만큼 적고, 남은 것의 수를 적는다."""
    whole = "\n".join(items.texts)
    if len(whole) < room:
        return whole
    project = shlex.quote(str(items.project))
    shown: list[str] = []
    for text in items.texts:
        rest = more.format(count=len(items.texts) - len(shown), project=project)
        if sum(len(one) + 1 for one in [*shown, text, rest]) > room:
            break
        shown.append(text)
    return "\n".join([*shown, more.format(count=len(items.texts) - len(shown), project=project)])
