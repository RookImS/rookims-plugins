"""에이전트마다 무엇을 보았는지 적어 두는 기록의 모양.

에이전트마다 나누는 까닭은, 하위 에이전트는 메인 세션의 대화를 볼 수 없고 메인 세션도 하위 에이전트의 대화를 볼 수 없기 때문이다.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Optional

from required_reading.reading import FileNote, InterfaceFile, Reading, StructureRecord


@dataclass
class Seen:
    """에이전트 하나가 지금 대화에서 본 것과 직접 쓴 것."""

    # 인터페이스 파일의 절대 경로마다, 아는 내용의 해시. 고치는 동안에는 고치기 전과 뒤의 둘이다. 사용자가 거절할 수도 있어, 고쳤는지는
    # 도구가 끝나야 안다.
    interfaces: dict[str, list[str]] = field(default_factory=lambda: {})
    notes: list[str] = field(default_factory=lambda: [])  # 파일에 관해 알아야 할 것
    generated: list[str] = field(default_factory=lambda: [])  # 명령이 바꿨다고 알린, 직접 고치지 않는 코드
    rules: bool = False  # 짧은 규칙
    structures: dict[str, str] = field(default_factory=lambda: {})  # 구조 기록의 절대 경로마다, 본 내용의 해시
    # 보지 않았다고 수정을 거부한 까닭이 된 인터페이스 파일의 경로와 해시. 거부하는 메시지가 늘 전해지지는 않으므로(다른 훅도 거부하면
    # Claude는 한쪽의 까닭만 받는다) 본 것과는 따로 적는다.
    refused: list[str] = field(default_factory=lambda: [])

    def knows(self, interface: InterfaceFile) -> bool:
        """인터페이스 파일의 지금 내용을 아는지.

        같은 저장소를 다른 디렉터리에 가져온 것(예: worktree)과 승인받은 초안에는 이름과 내용이 같은 파일이 있다. 이 파일을 본 적이
        없어도 그런 파일을 보았으면 안다.
        """
        digest, known = _digest(interface.text), self.interfaces.get(str(interface.path))
        if known is not None:
            return digest in known
        return any(digest in one and file.endswith(f"/{interface.file}") for file, one in self.interfaces.items())

    def knows_structure(self, record: StructureRecord) -> bool:
        """구조 기록을 보았는지. 본 뒤에 바뀐 것도 본 것으로 친다. 대개 Claude가 인터페이스 파일을 고치고 다시 만든 것이라, 무엇이 바뀌었는지 안다."""
        return str(record.path) in self.structures or _digest(record.text) in self.structures.values()

    def refuses_for(self, interfaces: list[InterfaceFile]) -> bool:
        """interfaces를 보지 않았다고 거부할지. 같은 까닭으로는 한 번만 거부하며, 거부하면 적어 둔다."""
        new = [reason for reason in (f"{one.path} {_digest(one.text)}" for one in interfaces) if reason not in self.refused]
        self.refused += new
        return bool(new)

    def learn(self, file: Path, text: str) -> None:
        """file의 지금 내용인 text를 보았거나 썼다."""
        self.interfaces[str(file)] = [_digest(text)]

    def expect(self, file: Path, before: Optional[str], after: str) -> None:
        """file의 내용을 before에서 after로 고치려 한다. before가 None이면 새 파일이다. before를 모르면, 고친 뒤의 내용도 다 알지 못한다."""
        if before is None:
            self.learn(file, after)
        elif any(_digest(before) in known for known in self.interfaces.values()):
            self.interfaces[str(file)] = [_digest(before), _digest(after)]

    def settle(self) -> None:
        """부른 도구가 모두 끝났다. 고치던 파일은 지금 내용과 같은 것만 안다. 같은 것이 없으면 그사이에 다른 쪽이 고친 것이다."""
        for file in [file for file, known in self.interfaces.items() if len(known) > 1]:
            known, text = self.interfaces.pop(file), text_of(Path(file))
            if text is not None and _digest(text) in known:
                self.learn(Path(file), text)

    def saw(self, reading: Reading) -> None:
        for one in reading.interfaces:
            self.learn(one.path, one.text)
        self.notes += [mark(note) for note in reading.notes]
        self.generated += [mark(note) for note in reading.generated]
        self.rules = self.rules or reading.rules
        self.structures.update((str(one.path), _digest(one.text)) for one in reading.structures)


@dataclass
class Record:
    agents: dict[str, Seen] = field(default_factory=lambda: {})  # 에이전트의 id마다. 메인 세션은 빈 문자열이다


def mark(note: FileNote) -> str:
    """같은 안내인지 가리는 표시. 문장이 같아도 다른 것에 관한 것이면 다른 안내다."""
    return f"{note.project}: {note.about}: {note.message}"


def text_of(file: Path) -> Optional[str]:
    """인터페이스 파일의 지금 내용. 앞뒤 공백은 뺀다. 읽을 수 없으면 None."""
    try:
        return file.read_text(encoding="utf-8", errors="replace").strip()
    except OSError:
        return None


def _digest(text: str) -> str:
    import hashlib  # 불러오는 데 4ms가 걸려(2027-01-02), 볼 파일이 있을 때만 불러온다

    return hashlib.sha256(text.strip().encode("utf-8", errors="replace")).hexdigest()
