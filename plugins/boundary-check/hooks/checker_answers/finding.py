"""검사기가 찾은 것 하나와, 두 번 찾은 것이 같은 것인지 가리는 방법.

검사기의 답에는 찾은 것을 알아볼 표시가 없다. 줄은 위의 코드만 고쳐도 달라지므로, 무엇을 어디에서 찾았는지로 가린다.
"""

from __future__ import annotations

import re
from collections import defaultdict
from dataclasses import dataclass
from typing import Literal, Optional, Sequence


@dataclass(frozen=True)
class Finding:
    """`boundary-check --format json check`가 내보내는 것 하나. 항목의 뜻은 README.ko.md의 '명령'에 있다."""

    kind: Literal["violation", "unjudged", "notice"]
    file: str  # 프로젝트 디렉터리를 기준으로 한 경로
    line: Optional[int]
    code: str
    rule: str
    message: str
    fix: str


def named_in(finding: Finding) -> frozenset[str]:
    """찾은 것이 이름을 댄 것들(쓴 이름, 파일, 경계 등). 검사기는 이런 이름을 백틱으로 묶는다."""
    return frozenset(re.findall(r"`([^`]+)`", finding.message))


def pair_same(found: Sequence[Finding], known: Sequence[Finding]) -> dict[int, int]:
    """found의 자리마다, 그것과 같은 known의 자리를 하나씩 짝지어 돌려준다. 짝이 없으면 처음 보는 것이다.

    known 하나는 한 번만 짝이 된다. 그래서 메시지가 같은 것이 하나 더 생기면 그것은 짝이 없다.
    """
    pairs: dict[int, int] = {}
    left: dict[tuple[str, str, str], list[int]] = defaultdict(list)
    for place, old in enumerate(known):
        left[old.kind, old.code, old.file].append(place)
    # 더 확실한 짝부터 정한다. 그래야 확실한 짝이 있는 것을 다른 것이 먼저 가져가지 않는다.
    for same in (_equal, _equal_but_line, adds_nothing):
        for place, new in enumerate(found):
            if place not in pairs:
                rest = left[new.kind, new.code, new.file]
                match = next((old for old in rest if same(new, known[old])), None)
                if match is not None:
                    pairs[place] = match
                    rest.remove(match)
    return pairs


def adds_nothing(new: Finding, old: Finding) -> bool:
    """new가 old와 같은 것을 말하면서, old가 대지 않은 이름은 대지 않는지.

    검사기는 한 파일이 다른 파일에서 쓰는 이름처럼 여럿을 메시지 하나에 모아 적는다. 그 가운데 몇을 고쳐 줄어든 것은 전부터
    있던 것이고, 하나라도 늘어난 것은 새것이다. 길면 앞의 몇만 적고 나머지는 수로 줄이므로, 그런 메시지에서는 수로 가린다.
    """
    if (new.kind, new.code, new.file, _wording(new)) != (old.kind, old.code, old.file, _wording(old)):
        return False
    named, named_before = named_in(new), named_in(old)
    if _unnamed(old):
        return len(named) + _unnamed(new) <= len(named_before) + _unnamed(old)
    return named <= named_before and not _unnamed(new)


def _equal(new: Finding, old: Finding) -> bool:
    return new == old


def _equal_but_line(new: Finding, old: Finding) -> bool:
    return new.message == old.message


def _unnamed(finding: Finding) -> int:
    """이름을 대지 않고 수로 줄여 적은 것의 수. 검사기는 긴 목록의 끝을 'and 3 more'로 적는다."""
    counted = re.search(r"\band (\d+) more\b", finding.message)
    return int(counted.group(1)) if counted else 0


def _wording(finding: Finding) -> tuple[str, ...]:
    """메시지에서 이름, 수, 목록을 잇는 말을 뺀 나머지. 이름을 몇 개 적었든 같은 종류의 메시지면 같다."""
    text = re.sub(r"`[^`]+`|\d+|\band\b|\bmore\b", " ", finding.message)
    return tuple(re.findall(r"\w+", text))
