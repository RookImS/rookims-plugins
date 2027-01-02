"""두 번 찾은 것이 같은 것인지 맞게 가리는지 확인한다."""

from __future__ import annotations

import unittest
from dataclasses import replace

from checker_answers.finding import Finding, adds_nothing, pair_same

USE = Finding("violation", "app/a.py", 3, "not_published", "3.1", "Uses `pay` in `app/b/c.py`, a private file of `app/b`.", "f")
TWO = replace(USE, message="Uses `cancel`, `pay` in `app/b/c.py`, a private file of `app/b`.")
OTHER_FILE = replace(USE, message="Uses `pay` in `app/b/d.py`, a private file of `app/b`.")
UNREAD = Finding("unjudged", "boundary-check.toml", None, "files_not_read", "3",
                 "The code in these files was not read: `a.ts`, `b.ts` and 3 more. What they use was not checked.", "f")
KINDS = Finding("notice", "boundary-check.toml", None, "kinds_not_read", "3",
                "No file of these kinds was read: `.md` (2), `.png` (1). What they use was not checked.", "f")


class PairSameTest(unittest.TestCase):
    def test_a_finding_that_moved_is_the_same(self) -> None:
        self.assertEqual(pair_same([replace(USE, line=9)], [OTHER_FILE, USE]), {0: 1})

    def test_findings_of_another_file_code_or_kind_are_not_the_same(self) -> None:
        for other in (replace(USE, file="app/z.py"), replace(USE, code="not_declared"), replace(USE, kind="unjudged")):
            self.assertEqual(pair_same([USE], [other]), {})

    def test_a_list_that_shrank_is_the_same_and_one_that_grew_is_not(self) -> None:
        self.assertEqual(pair_same([USE], [TWO]), {0: 0})
        self.assertEqual(pair_same([TWO], [USE]), {})

    def test_the_same_name_of_another_file_is_not_the_same(self) -> None:
        self.assertEqual(pair_same([OTHER_FILE], [USE]), {})

    def test_one_known_finding_matches_only_one(self) -> None:
        place = replace(USE, message="What this code uses cannot be told by reading it: the name is built.")
        self.assertEqual(pair_same([place, replace(place, line=9)], [place]), {0: 0})
        self.assertEqual(pair_same([replace(place, line=9), place], [place]), {1: 0})

    def test_surer_matches_are_made_first(self) -> None:
        # 줄어든 메시지는 둘 모두와 짝이 될 수 있다. 메시지가 똑같은 것이 그 짝을 가져가야 한다.
        self.assertEqual(pair_same([USE, TWO], [TWO]), {1: 0})


class AddsNothingTest(unittest.TestCase):
    def changed(self, finding: Finding, old: str, new: str) -> Finding:
        self.assertIn(old, finding.message)
        return replace(finding, message=finding.message.replace(old, new))

    def test_counts_what_a_shortened_list_leaves_out(self) -> None:
        self.assertTrue(adds_nothing(UNREAD, UNREAD))
        self.assertTrue(adds_nothing(self.changed(UNREAD, "3 more", "2 more"), UNREAD))
        self.assertFalse(adds_nothing(self.changed(UNREAD, "3 more", "4 more"), UNREAD))
        # 앞에 적힌 파일이 없어지면 뒤에 있던 파일이 앞으로 나온다. 모두 세어 늘지 않았으면 새것이 아니다.
        self.assertTrue(adds_nothing(self.changed(UNREAD, "`b.ts` and 3 more", "`c.ts` and 2 more"), UNREAD))
        self.assertFalse(adds_nothing(UNREAD, self.changed(UNREAD, " and 3 more", "")))

    def test_ignores_other_numbers(self) -> None:
        self.assertTrue(adds_nothing(self.changed(KINDS, "(2)", "(3)"), KINDS))
        self.assertFalse(adds_nothing(self.changed(KINDS, "`.png` (1)", "`.png` (1), `.svg` (1)"), KINDS))

    def test_another_statement_is_not_the_same(self) -> None:
        self.assertFalse(adds_nothing(self.changed(USE, "a private file of", "test code of"), USE))
