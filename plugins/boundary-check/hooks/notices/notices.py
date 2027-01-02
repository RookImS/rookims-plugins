"""알릴 것을 Claude와 사용자가 읽을 메시지로 만든다. 템플릿은 같은 디렉터리의 texts.json에, 짧은 규칙은 short-rules.md에 있다.

훅이 돌려준 메시지가 한도를 넘으면 Claude에게는 잘린 것만 보이므로, 긴 목록은 여기에서 줄이고 모두 보는 방법을 적는다.
"""

from __future__ import annotations

import re
import shlex
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Iterable, Iterator, Optional, Sequence, Union

from checker_answers.finding import Finding
from required_reading.reading import FileNote, InterfaceFile, Reading, StructureRecord
from session_work.report import NewFindings, NotChecked, Report, Unfinished
from typed_json.json_file import read_json_file

TEXTS = Path(__file__).with_name("texts.json")
SHORT_RULES = Path(__file__).with_name("short-rules.md")
RULES = Path(__file__).resolve().parents[2] / "docs" / "directory-boundary-rules.ko.md"
LIMIT = 9_500  # 문자의 수. Claude Code가 훅의 메시지를 자르는 한도는 10,000자다(hooks reference, 2027-01-02에 확인)
SHOWN_FILES = 10
STRUCTURE_LIMIT = 4_700  # 구조 기록에 쓸 문자의 수. 인터페이스 파일과 한 메시지에 들어가게 반으로 잡았다. 경계가 50개면 4,500자쯤이다


@dataclass(frozen=True)
class _Items:
    """길면 줄여 적을 목록."""

    texts: list[str]
    rest: Callable[[Sequence[int]], str]  # texts에서 이 자리에 있는 것을 적지 못했을 때, 그것을 어떻게 볼지 알리는 문장

    def whole(self) -> str:
        return "\n".join(self.texts)

    def least(self) -> str:
        """하나도 적지 못했을 때의 모습."""
        return self.rest(range(len(self.texts)))


@dataclass(frozen=True)
class _Whole:
    """나누면 쓸모가 없어, 통째로 들어갈 자리가 있을 때만 적을 글."""

    text: str
    yields: bool = False  # 참이면 다른 것을 하나도 줄이지 않고도 들어갈 때만 적는다


_Part = Union[str, _Items, _Whole]


class Notices:
    """texts.json의 템플릿으로 메시지를 만든다."""

    def __init__(self) -> None:
        self._texts: dict[str, str] = read_json_file(dict[str, str], TEXTS) or {}

    def rules(self) -> str:
        """짧은 규칙. 파일의 맨 앞에 있는 번역에 관한 주석은 뺀다."""
        text = re.sub(r"\A\s*<!--.*?-->\s*", "", SHORT_RULES.read_text(encoding="utf-8"), flags=re.DOTALL)
        return text.replace("{rules}", str(RULES)).rstrip()

    def while_working(self, report: Report, reading: Optional[Reading] = None) -> str:
        """호출 사이에 Claude에게 알릴 메시지. reading은 고치기 전에 알아야 할 것이다. 알릴 것이 없으면 빈 문자열이다."""
        parts: list[_Part] = []
        if report.started_over:
            parts += [self._texts["started_over"], self._texts["started_over_tail"], self._texts["user_knows"]]
        for failure in report.not_checked:
            parts += self._not_checked(failure)
        for new in report.new:
            parts += self._new_findings(new)
        if report.new:
            parts.append(self._text("rules", rules=str(RULES)))
        if reading is not None:
            parts += self._changed_by_command(reading.generated)
            parts += self._unseen("interfaces", reading)
        return _joined(parts)

    def included(self, reading: Reading, message: str) -> Reading:
        """reading 가운데 내용이 message에 들어간 것. 자리가 없어 이름만 들어갔거나 빠진 것은 없다."""
        return Reading([one for one in reading.interfaces if self._interface(one) in message],
                       [note for note in reading.notes if self._note("note", note) in message],
                       [note for notes in _by_source(reading.generated) if self._generated(notes) in message for note in notes],
                       reading.rules and self.rules() in message,
                       [one for one in reading.structures if self._structure(one) in message])

    def refusal(self, reading: Reading) -> str:
        """Claude가 고치지 못하게 하고 보일 메시지. 막을 까닭이 없으면 빈 문자열이다."""
        if reading.generated:
            return "\n".join(self._note("refused_generated", note) for note in reading.generated)
        return _joined(list(self._unseen("refused_unread", reading)))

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
        return _joined(parts)

    def for_user(self, report: Report) -> str:
        """사용자에게 바로 보일 메시지. 기록을 새로 시작한 것과 검사하지 못한 것, 위반을 남긴 채 마친다는 것을 알린다."""
        lines = [self._texts["started_over"]] if report.started_over else []
        lines += [self._failure(failure) for failure in report.not_checked]
        lines += [self._text("left_behind", project=str(one.project), places=self._named(map(_place, one.violations)))
                  for one in report.left_behind]
        return "\n".join(lines)[:LIMIT]

    def _text(self, name: str, **values: str) -> str:
        return self._texts[name].format(**values)

    def _unseen(self, head: str, reading: Reading) -> Iterator[_Part]:
        """인터페이스 파일의 내용, 파일에 관해 알아야 할 것, 짧은 규칙, 구조 기록 가운데 아직 보지 못한 것."""
        if reading.interfaces:
            yield self._texts[head]
            yield _Items([self._interface(one) for one in reading.interfaces],
                         lambda left: self._text("interfaces_left", files=self._named(str(reading.interfaces[place].path) for place in left)))
        for project in dict.fromkeys(note.project for note in reading.notes):
            notes = [note for note in reading.notes if note.project == project]
            yield _Items([self._note("note", note) for note in notes],
                         lambda left, project=project, notes=notes: self._text(
                             "notes_left", project=shlex.quote(str(project)), files=self._named(notes[place].file for place in left)))
        if reading.rules:
            yield _Whole(self.rules())
        yield from (_Whole(self._structure(one), yields=True) for one in reading.structures)

    def _interface(self, interface: InterfaceFile) -> str:
        return self._text("interface", file=str(interface.path), text=interface.text)

    def _structure(self, record: StructureRecord) -> str:
        """구조 기록의 내용. 길면 앞의 줄만 적고 나머지는 파일에서 보게 한다."""
        lines, room = record.text.splitlines(), STRUCTURE_LIMIT
        shown = list[str]()
        for line in lines:
            room -= len(line) + 1
            if room < 0:
                break
            shown.append(line)
        left = len(lines) - len(shown)
        rest = "\n" + self._text("structure_left", count=str(left), file=str(record.path)) if left else ""
        return self._text("structure", project=str(record.project), file=str(record.path), text="\n".join(shown)) + rest

    def _note(self, name: str, note: FileNote) -> str:
        return self._text(name, file=str(note.path), about=note.about, message=note.message, rule=note.rule)

    def _changed_by_command(self, notes: list[FileNote]) -> Iterator[_Part]:
        """직접 고치지 않는 코드를 명령이 바꿨다는 것. 검사 설정의 항목마다 모아 적는다."""
        if notes:
            sources = _by_source(notes)
            yield self._texts["generated"]
            yield _Items([self._generated(source) for source in sources],
                         lambda left: self._text("generated_left", files=self._named(note.file for place in left for note in sources[place])))
            yield self._texts["generated_tail"]

    def _generated(self, notes: list[FileNote]) -> str:
        one = notes[0]
        return self._text("generated_item", about=one.about, project=str(one.project), files=self._named(note.file for note in notes),
                          message=one.message, rule=one.rule)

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
            yield _Items([self._finding(finding) for finding in findings],
                         lambda left: self._text("more", count=str(len(left)), project=shlex.quote(str(project))))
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
        """names를 한 번씩 한 줄에 잇는다. 많으면 앞의 몇 개만 적고 남은 수를 적는다."""
        every = list(dict.fromkeys(names))
        shown = [self._text("file", file=name) for name in every[:SHOWN_FILES]]
        hidden = len(every) - len(shown)
        return ", ".join(shown) + (" " + self._text("more_files", count=str(hidden)) if hidden else "")


def _by_source(notes: list[FileNote]) -> list[list[FileNote]]:
    """notes를 프로젝트와, 검사 설정의 항목마다 모은 것."""
    sources: dict[tuple[Path, str, str], list[FileNote]] = {}
    for note in notes:
        sources.setdefault((note.project, note.about, note.message), []).append(note)
    return list(sources.values())


def _place(finding: Finding) -> str:
    return finding.file if finding.line is None else f"{finding.file}:{finding.line}"


def _joined(parts: list[_Part]) -> str:
    """parts를 잇는다. 꼭 적을 것을 뺀 자리를 목록끼리 나눠 쓰고, 짧은 목록이 남긴 자리는 긴 목록이 쓴다. 통째로 적을 글은 맨 뒤에 온다."""
    def spare(texts: Iterable[str]) -> int:
        return LIMIT - sum(len(text) + 1 for text in texts)

    kept: list[_Part] = [part for part in parts if not isinstance(part, _Whole)]
    for yields in (False, True):
        room = spare(_form(part, shortened=not yields) for part in kept)
        for whole in parts:
            if isinstance(whole, _Whole) and whole.yields == yields and len(whole.text) < room:
                kept.append(whole)
                room -= len(whole.text) + 1
    texts = [_form(part, shortened=True) for part in kept]
    lists = sorted((len(part.whole()), place, part) for place, part in enumerate(kept) if isinstance(part, _Items))
    for written, (_, place, items) in enumerate(lists):
        texts[place] = _shortened(items, len(texts[place]) + spare(texts) // (len(lists) - written))
    return "\n".join(texts)


def _form(part: _Part, *, shortened: bool) -> str:
    """part를 적은 모습. 목록은 모두 적거나, 하나도 적지 못하고 나머지를 어떻게 볼지만 알린다."""
    if isinstance(part, _Items):
        return part.least() if shortened else part.whole()
    return part if isinstance(part, str) else part.text


def _shortened(items: _Items, room: int) -> str:
    """items를 앞에서부터 room자 안에 드는 것만 적고, 나머지를 알리는 문장을 덧붙인다."""
    whole = items.whole()
    if len(whole) < room:
        return whole
    shown, left, spare = list[str](), list[int](), room - len(items.least())
    for place, text in enumerate(items.texts):
        if len(text) < spare:
            shown.append(text)
            spare -= len(text) + 1
        else:
            left.append(place)
    return "\n".join([*shown, items.rest(left)])
