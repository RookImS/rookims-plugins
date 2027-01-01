"""JSON을 타입이 정해진 값으로 읽는지, 타입이 다르면 알리는지 확인한다."""

from __future__ import annotations

import unittest
from dataclasses import dataclass, field
from typing import Literal, Optional

from typed_json.typed_json import from_json, to_json


@dataclass(frozen=True)
class Line:
    number: int
    kind: Literal["code", "comment"] = "code"


@dataclass(frozen=True)
class Page:
    name: str
    lines: list[Line] = field(default_factory=lambda: [])
    note: Optional[str] = None
    marks: dict[str, list[int]] = field(default_factory=lambda: {})
    open: bool = False


class FromJsonTest(unittest.TestCase):
    def test_reads_nested_values(self) -> None:
        text = '{"name": "a", "lines": [{"number": 3, "kind": "comment"}], "note": "n", "marks": {"x": [1]}, "open": true}'
        self.assertEqual(from_json(Page, text), Page("a", [Line(3, "comment")], "n", {"x": [1]}, True))

    def test_leaves_missing_and_null_entries_at_their_defaults(self) -> None:
        self.assertEqual(from_json(Page, '{"name": "a", "lines": null, "note": null}'), Page("a"))

    def test_ignores_entries_the_type_does_not_have(self) -> None:
        self.assertEqual(from_json(Page, '{"name": "a", "added_later": 1}'), Page("a"))

    def test_reads_a_list_at_the_top(self) -> None:
        self.assertEqual(from_json(list[Line], '[{"number": 1}, {"number": 2}]'), [Line(1), Line(2)])

    def test_rejects_values_of_another_type(self) -> None:
        for text, place in (
            ("[]", "the top level"),
            ("{}", "the top level.name"),
            ('{"name": null}', "the top level.name"),
            ('{"name": "a", "open": 1}', "the top level.open"),
            ('{"name": "a", "lines": {}}', "the top level.lines"),
            ('{"name": "a", "lines": [{"number": true}]}', "the top level.lines[0].number"),
            ('{"name": "a", "lines": [{"number": 1, "kind": "blank"}]}', "the top level.lines[0].kind"),
            ('{"name": "a", "marks": {"x": ["1"]}}', "the top level.marks.x[0]"),
            ('{"name": "a", "note": 1}', "the top level.note"),
        ):
            with self.subTest(text=text), self.assertRaises(ValueError) as caught:
                from_json(Page, text)
            self.assertTrue(str(caught.exception).startswith(f"{place}:"), str(caught.exception))

    def test_rejects_text_that_is_not_json(self) -> None:
        with self.assertRaises(ValueError):
            from_json(Page, "")


class ToJsonTest(unittest.TestCase):
    def test_writes_what_from_json_reads_back(self) -> None:
        page = Page("가", [Line(3, "comment")], "n", {"x": [1]}, True)
        text = to_json(page)
        self.assertTrue(text.isascii())
        self.assertNotIn("\n", text)
        self.assertEqual(from_json(Page, text), page)

    def test_writes_plain_values(self) -> None:
        self.assertEqual(to_json({"a": [1, None]}), '{"a":[1,null]}')
