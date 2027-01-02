"""파일을 고치기 전에 알아야 하는데 Claude가 아직 보지 못해, 보여 줄 것."""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path


@dataclass(frozen=True)
class _InProject:
    """프로젝트의 파일 하나."""

    project: Path
    file: str  # project를 기준으로 한 경로

    @property
    def path(self) -> Path:
        return self.project / self.file


@dataclass(frozen=True)
class InterfaceFile(_InProject):
    text: str  # 지금 내용. 앞뒤 공백은 뺀다


@dataclass(frozen=True)
class StructureRecord(_InProject):
    """구조 기록. 무엇이든 새로 만들기 전에, 이미 맡은 경계가 있는지 찾아보는 파일이다(규칙 2.5절)."""

    text: str  # 지금 내용. 앞뒤 공백은 뺀다


@dataclass(frozen=True)
class FileNote(_InProject):
    """파일 하나에 관해 알아야 할 것."""

    about: str  # 무엇에 관한 것인지. 검사 설정에 적은 패턴이나 경계다
    message: str
    rule: str


@dataclass(frozen=True)
class Reading:
    interfaces: list[InterfaceFile] = field(default_factory=lambda: [])  # 파일마다 가까운 경계의 것부터
    notes: list[FileNote] = field(default_factory=lambda: [])
    generated: list[FileNote] = field(default_factory=lambda: [])  # 직접 고치지 않는 코드인데 고치려 하거나, 명령이 실행되는 동안 바뀐 것
    rules: bool = False  # 짧은 규칙을 보여 줄지
    structures: list[StructureRecord] = field(default_factory=lambda: [])  # 프로젝트마다 하나

    def without(self, other: Reading) -> Reading:
        """other에 없는 것."""
        return Reading([one for one in self.interfaces if one not in other.interfaces], [one for one in self.notes if one not in other.notes],
                       [one for one in self.generated if one not in other.generated], self.rules and not other.rules,
                       [one for one in self.structures if one not in other.structures])
