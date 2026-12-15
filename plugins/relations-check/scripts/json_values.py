"""JSON에서 읽은 값의 타입을 확인하고, 맞으면 그 타입의 값으로 돌려준다.

json.load가 돌려주는 값은 타입을 알 수 없으므로, 값을 받은 곳에서 이 함수들로 확인한 뒤에 쓴다.
타입이 다르면 None을 돌려주고, 그때 무엇을 할지(문제로 모으기, 멈추기)는 부르는 쪽이 정한다.
"""

from __future__ import annotations

from typing import cast


def json_object(value: object) -> dict[str, object] | None:
    """value가 JSON 객체(dict)면 그대로, 아니면 None. JSON 객체의 키는 늘 문자열이다."""
    if not isinstance(value, dict):
        return None
    return cast("dict[str, object]", value)


def json_list(value: object) -> list[object] | None:
    """value가 JSON 배열(list)이면 그대로, 아니면 None."""
    if not isinstance(value, list):
        return None
    return cast("list[object]", value)


def string_tuple(value: object) -> tuple[str, ...] | None:
    """value가 문자열만 담은 JSON 배열이면 그 문자열들의 튜플, 아니면 None."""
    items = json_list(value)
    if items is None:
        return None
    strings = tuple(item for item in items if isinstance(item, str))
    return strings if len(strings) == len(items) else None
