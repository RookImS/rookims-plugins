"""파일을 고치기 전에 알아야 할 것 가운데, Claude가 아직 보지 못한 것을 가린다.

무엇을 알아야 하는지는 그때마다 검사기에 묻고, 무엇을 보았는지는 세션의 기록에 적어 둔다. 인터페이스 파일은 Claude가 실제로 본 내용과
직접 쓴 내용만 적는다. 고쳤을 것이라고 짐작해 적으면, 그사이에 사용자나 다른 에이전트가 고친 것까지 안다고 보게 된다. 대화가 압축되면
앞서 보여 준 것도 사라지므로, 그때는 아무것도 보지 못한 것으로 되돌린다.
"""

from __future__ import annotations

import os
from contextlib import contextmanager
from dataclasses import dataclass
from pathlib import Path
from typing import Collection, Generator, Iterable, Optional

from checker_answers.checker import Guide, NoAnswer, Note, guides
from project_files.projects import project_of
from required_reading.reading import FileNote, InterfaceFile, Reading, StructureRecord
from required_reading.seen import Record, Seen, mark, text_of
from typed_json.json_file import locked, read_record, write_json_file

RECORD_NAME = "reading.json"
INTERFACE_FILE = "_interface.toml"  # 규칙 문서(docs/directory-boundary-rules.ko.md) 2.2절이 정한 이름
# 인터페이스 파일을 보지 않은 채 Edit이나 Write로 고치려 하면 한 번 거부하고, 거부하는 메시지에 그 내용을 담을지. 거짓이면 거부하지
# 않고, 고친 결과와 함께 보여 준다. 고치기 전에 메시지를 전하는 방법은 거부하는 것뿐이다(https://code.claude.com/docs/en/hooks.md).
REFUSES_UNREAD_EDITS = True


@dataclass(frozen=True)
class _File:
    """프로젝트의 파일 하나."""

    project: Path
    name: str  # project를 기준으로 한 경로

    @property
    def path(self) -> Path:
        return self.project / self.name


class RequiredReading:
    """directory에 기록을 둔 세션에서 agent가 본 것. 메서드마다 기록을 잠그고 고쳐 쓴다."""

    def __init__(self, directory: Path, agent: str) -> None:
        self._record_file: Path = directory / RECORD_NAME
        self._agent: str = agent

    def forget(self) -> None:
        """agent의 대화가 비었거나 요약되었다. 메인 세션이면 하위 에이전트가 본 것까지 모두 지운다.

        하위 에이전트의 대화가 압축되었는데 훅의 입력에 그 id가 없으면 메인 세션의 것으로 보이기 때문이다.
        """
        if not self._record_file.exists():
            return
        with self._opened() as record:
            if self._agent:
                record.agents.pop(self._agent, None)
            else:
                record.agents.clear()

    def shows_rules(self) -> bool:
        """짧은 규칙을 보여 줄지. 아직 보지 못했으면 참이고, 이제 본 것으로 적는다."""
        with self._opened() as record:
            seen = record.agents.setdefault(self._agent, Seen())
            unseen, seen.rules = not seen.rules, True
        return unseen

    def before_edit(self, path: Path, written: Optional[str], given_up: Collection[Path]) -> Reading:
        """path를 고치기 전에 보여 줄 것. 있으면 아직 고치지 못하게 해야 한다. 직접 고치지 않는 코드이면 늘 있고, generated만 담는다.

        written은 고친 뒤의 내용이고, 모르면 None이다. given_up은 검사기에 묻지 않을 프로젝트다. 돌려준 것이 전해졌는지는 도구가
        끝나야 알 수 있으므로, 본 것으로 적는 것은 after_calls와 showed가 한다.
        """
        real = Path(os.path.realpath(path))
        file = _in_project(real)
        if file is None and real.name != INTERFACE_FILE:
            return Reading()
        with self._opened() as record:
            seen = record.agents.setdefault(self._agent, Seen())
            answers = _ask([file] if file is not None else [], given_up)
            generated = [note for one, found in answers.items() for note in _notes(one, found.made_from())]
            unseen = _unseen(seen, answers)
            if generated:
                seen.saw(Reading(notes=generated))
                return Reading(generated=generated)
            if REFUSES_UNREAD_EDITS and seen.refuses_for(unseen.interfaces):
                return unseen
            if real.name == INTERFACE_FILE and written is not None:
                seen.expect(real, text_of(real), written)
        return Reading()

    def after_calls(self, opened: Iterable[Path], changed: Iterable[Path], texts: str, given_up: Collection[Path]) -> Reading:
        """도구를 쓴 뒤에 보여 줄 것. 이 가운데 실제로 보인 것을 showed로 알려야, 다음에 다시 돌려주지 않는다.

        opened는 방금 끝난 호출들이 열거나 고치려 한 파일, changed는 그 호출들이 실행되는 동안 바뀐 파일, texts는 그 호출들의 입력과 결과에 있던
        문자열이다. given_up은 검사기에 묻지 않을 프로젝트다.
        """
        real = [Path(os.path.realpath(path)) for path in opened]
        written = [path for path in real if path.name == INTERFACE_FILE]
        files = [file for file in map(_in_project, real) if file is not None]
        altered = [file for file in map(_in_project, changed) if file is not None and os.path.isfile(file.path)]
        if not (written or files or altered):
            return Reading()
        with self._opened() as record:
            seen = record.agents.setdefault(self._agent, Seen())
            seen.settle()
            answers = _ask([*files, *altered], given_up)
            needed = {file: answers[file] for file in files if file in answers}
            for path in {*written, *(file.project / name for file, found in needed.items() for name in found.read_first)}:
                text = text_of(path)
                if text is not None and _all_lines_in(text, texts):
                    seen.learn(path, text)
            seen.saw(Reading(structures=[one for one in _structures(seen, needed) if _all_lines_in(one.text, texts)]))
            unseen = _unseen(seen, needed)
            # 직접 고치지 않는 코드는 before_edit이 고치지 못하게 하므로, 그런 코드가 바뀌었으면 명령이 바꾼 것이다.
            generated = [note for file in dict.fromkeys(altered) if file in answers
                         for note in _notes(file, answers[file].made_from()) if mark(note) not in seen.generated]
        return Reading(unseen.interfaces, unseen.notes, generated, unseen.rules, unseen.structures)

    def showed(self, reading: Reading) -> None:
        """reading에 담긴 것의 내용을 agent에게 보였다."""
        if reading == Reading():
            return
        with self._opened() as record:
            record.agents.setdefault(self._agent, Seen()).saw(reading)

    @contextmanager
    def _opened(self) -> Generator[Record, None, None]:
        """기록을 읽어 주고, 고친 기록을 다시 적는다. 도중에 실패하면 적지 않는다."""
        with locked(self._record_file):
            record = read_record(Record, self._record_file) or Record()
            yield record
            write_json_file(self._record_file, record)


def _in_project(path: Path) -> Optional[_File]:
    """path가 프로젝트의 파일이면 어느 프로젝트의 무엇인지."""
    real = Path(os.path.realpath(path))
    project = project_of(real)
    return None if project is None else _File(project, real.relative_to(project).as_posix())


def _ask(files: Iterable[_File], given_up: Collection[Path]) -> dict[_File, Guide]:
    """파일마다 무엇을 알아야 하는지 검사기에 묻는다. 답을 받지 못한 파일은 빼며, 다음에 다시 묻는다.

    검사기가 답하지 못한다는 것은 파일을 고친 뒤에 검사하면서 알리므로 여기에서는 알리지 않는다.
    """
    asked: dict[Path, list[str]] = {}
    for file in files:
        if file.project not in given_up:
            asked.setdefault(file.project, []).append(file.name)
    answers: dict[_File, Guide] = {}
    for project, names in asked.items():
        try:
            found = guides(project, names) or {}
        except NoAnswer as failure:
            if failure.reason == "too_slow":  # 훅 하나가 기다릴 수 있는 시간에는 한도가 있어, 다른 프로젝트도 이번에는 묻지 않는다
                break
            continue
        answers.update({_File(project, name): guide for name, guide in found.items()})
    return answers


def _unseen(seen: Seen, answers: dict[_File, Guide]) -> Reading:
    """answers의 파일마다 알아야 할 것 가운데 아직 보지 못한 것. 여러 파일에 해당하는 것도 한 번만 담는다."""
    interfaces: dict[Path, InterfaceFile] = {}
    notes: dict[str, FileNote] = {}
    rules = False
    for file, found in answers.items():
        for note in _notes(file, found.made_from() or found.notes):
            if mark(note) not in seen.notes:
                notes.setdefault(mark(note), note)
        if found.made_from():  # 고치지 않는 코드이므로, 고치기 전에 읽을 것은 필요 없다
            continue
        for name in found.read_first:
            text = text_of(file.project / name)
            if text:
                one = InterfaceFile(file.project, name, text)
                if not seen.knows(one):
                    interfaces.setdefault(one.path, one)
        rules = rules or (found.boundary is not None and not seen.rules)
    return Reading(list(interfaces.values()), list(notes.values()), rules=rules, structures=_structures(seen, answers))


def _structures(seen: Seen, answers: dict[_File, Guide]) -> list[StructureRecord]:
    """answers의 파일이 있는 프로젝트의 구조 기록 가운데 아직 보지 못한 것."""
    places = dict.fromkeys((file.project, found.structure_record) for file, found in answers.items()
                           if found.structure_record is not None and not found.made_from())
    records = [StructureRecord(project, name, text_of(project / name) or "") for project, name in places]
    return [one for one in records if one.text and not seen.knows_structure(one)]


def _notes(file: _File, notes: list[Note]) -> list[FileNote]:
    return [FileNote(file.project, file.name, note.about, note.message, note.rule) for note in notes]


def _all_lines_in(text: str, texts: str) -> bool:
    """text가 한 줄도 빠짐없이 texts에 있는지. 도구마다 줄 앞에 번호 등을 붙이므로 줄마다 찾는다."""
    return all(line in texts for line in text.splitlines())
