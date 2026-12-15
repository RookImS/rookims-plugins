"""플러그인이 출력하는 문구를 데이터 파일에서 읽는다.

문구는 플러그인 디렉터리의 messages/ 아래 JSON 파일에 키마다 하나씩 들어 있다. 문구 안의 {이름}은
그 문구를 쓰는 코드가 str.format으로 채운다. "$comment" 키는 파일을 설명하는 글이라 읽지 않는다.
"""

from __future__ import annotations

import json
from pathlib import Path

from json_values import json_object

COMMENT_KEY = "$comment"


def messages_dir() -> Path:
    """문구 파일을 둔 디렉터리. 이 모듈이 있는 scripts/와 나란히 있는 messages/다."""
    return Path(__file__).resolve().parent.parent / "messages"


def read_messages(path: Path, names: tuple[str, ...]) -> dict[str, str]:
    """path의 JSON 객체에서 names의 키마다 문구를 읽는다.

    키가 빠지거나, names와 "$comment" 밖의 키가 있거나, 값이 문자열이 아니면, 그런 문제를 모두 모아 ValueError로 알린다.
    """
    fields = json_object(json.loads(path.read_text(encoding="utf-8")))
    if fields is None:
        raise ValueError(f"{path}: the top level must be an object")
    problems = [f"unknown key {key!r}" for key in sorted(set(fields) - set(names) - {COMMENT_KEY})]
    texts: dict[str, str] = {}
    for name in names:
        value = fields.get(name)
        if isinstance(value, str):
            texts[name] = value
        else:
            problems.append(f"missing {name!r}" if value is None else f"{name!r} must be a string")
    if problems:
        raise ValueError(f"{path}: " + "; ".join(problems))
    return texts
