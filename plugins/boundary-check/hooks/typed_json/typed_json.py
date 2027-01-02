"""JSON을 읽어 dataclass에 적은 타입의 값으로 바꾸고, 그런 값을 JSON으로 적는다.

json.loads가 돌려주는 값은 타입을 알 수 없다. 그래서 밖에서 온 JSON(훅 입력, 검사기의 출력, 앞선 훅이 적어 둔 자료)은
모두 이 함수로 읽어, 적힌 타입과 다르면 쓰기 전에 드러나게 한다.
"""

from __future__ import annotations

import json
from dataclasses import MISSING, asdict, fields, is_dataclass
from functools import lru_cache
from typing import Any, Literal, TypeVar, Union, cast, get_args, get_origin, get_type_hints

Value = TypeVar("Value")


def from_json(shape: type[Value], text: str) -> Value:
    """text를 shape의 값으로 바꾼다. JSON이 아니거나 적힌 타입과 다르면 ValueError.

    shape에는 dataclass, list[...], dict[str, ...], Optional[...], Literal[...]과 기본 타입을 쓸 수 있다.
    dataclass에 없는 항목은 읽지 않는다. 훅 입력이나 검사기의 출력에 항목이 늘어나도 그대로 쓰기 위해서다.
    빠졌거나 null인 항목은 기본값으로 두고, 기본값이 없으면 ValueError다.
    """
    return cast(Value, _converted(shape, json.loads(text), "the top level"))


def to_json(value: object) -> str:
    """dataclass나 JSON으로 적을 수 있는 값을 한 줄의 JSON으로 적는다.

    ASCII로만 적는다. 그래야 UTF-8로 적을 수 없는 문자가 든 파일 이름도 그대로 오간다.
    """
    plain = asdict(value) if is_dataclass(value) and not isinstance(value, type) else value
    return json.dumps(plain, separators=(",", ":"))


@lru_cache(maxsize=None)  # 같은 타입의 값을 수백 개 읽을 때마다 타입을 다시 풀지 않는다. 타입은 실행 중에 바뀌지 않는다.
def _fields(shape: Any) -> tuple[tuple[str, object, bool], ...]:
    """dataclass의 필드마다 (이름, 타입, 기본값이 있는지)."""
    types = get_type_hints(shape)
    return tuple((field.name, types[field.name], field.default is not MISSING or field.default_factory is not MISSING)
                 for field in fields(shape))


def _converted(shape: object, value: object, place: str) -> object:
    origin, arguments = get_origin(shape), get_args(shape)
    if isinstance(shape, type) and is_dataclass(shape):
        return _converted_fields(shape, _expected(dict, value, place), place)
    if origin is list:
        items = cast("list[object]", _expected(list, value, place))
        return [_converted(arguments[0], item, f"{place}[{position}]") for position, item in enumerate(items)]
    if origin is dict:
        entries = cast("dict[str, object]", _expected(dict, value, place))
        return {key: _converted(arguments[1], item, f"{place}.{key}") for key, item in entries.items()}
    if origin is Union and type(None) in arguments and len(arguments) == 2:
        wanted = next(argument for argument in arguments if argument is not type(None))
        return None if value is None else _converted(wanted, value, place)
    if origin is Literal:
        if value not in arguments:
            raise ValueError(f"{place}: {value!r} is not one of {arguments}")
        return value
    if isinstance(shape, type):
        return _expected(shape, value, place)
    raise TypeError(f"{place}: from_json cannot read the type {shape}")


def _converted_fields(shape: type[object], value: object, place: str) -> object:
    entries = cast("dict[str, object]", value)
    found: dict[str, object] = {}
    for name, wanted, has_default in _fields(shape):
        if entries.get(name) is not None or not has_default:
            found[name] = _converted(wanted, entries.get(name), f"{place}.{name}")
    return shape(**found)


def _expected(wanted: type[object], value: object, place: str) -> object:
    """value가 wanted면 그대로 돌려준다. True와 1처럼 비교하면 같은 값도 타입이 다르면 받지 않는다."""
    if wanted is object or type(value) is wanted:
        return value
    raise ValueError(f"{place}: expected {wanted.__name__}, found {type(value).__name__}")
