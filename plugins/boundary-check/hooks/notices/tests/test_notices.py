"""알릴 것이 빠짐없이 메시지에 들어가고, 길어도 한도를 넘지 않는지 확인한다."""

from __future__ import annotations

import re
import shlex
import unittest
from dataclasses import replace
from pathlib import Path

from checker_answers.finding import Finding
from notices.notices import LIMIT, RULES, Notices
from session_work.report import LeftBehind, NewFindings, NotChecked, Report, Unfinished

SHOP, OTHER = Path("/work/shop"), Path("/work/other")
USE = Finding("violation", "app/a.py", 3, "not_published", "3.1", "Uses `{pay}` in `app/b.py`.", "Connect the two.")
PLACE = Finding("unjudged", "app/a.py", None, "unresolved", "10", "Cannot be told.", "Look at it.")
NOTE = Finding("notice", "app/a.py", None, "state_not_found", "3.6", "No code names it.", "Correct it.")


class NoticesTest(unittest.TestCase):
    def setUp(self) -> None:
        self.notices = Notices()

    def test_nothing_to_tell_is_no_text(self) -> None:
        for text in (self.notices.while_working, self.notices.before_finishing, self.notices.for_user):
            self.assertEqual(text(Report()), "")

    def test_shows_each_kind_with_what_to_do(self) -> None:
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [NOTE, PLACE, USE], certain=True)]))
        places = [text.index(part) for part in (
            "breaks the directory boundary rules", "- app/a.py:3  not_published (rule 3.1)\n  Uses `{pay}` in `app/b.py`.\n"
            "  Fix: Connect the two.", "Fix what your work caused as part of it", "the checker cannot judge them",
            "- app/a.py  unresolved (rule 10)", "judge it by the rules yourself", "does not break a rule", "state_not_found",
            str(RULES))]
        self.assertEqual(places, sorted(places))
        self.assertTrue(RULES.is_file())

    def test_leaves_out_headings_without_findings(self) -> None:
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [PLACE], certain=True)]))
        self.assertNotIn("breaks the directory boundary rules", text)
        self.assertNotIn("does not break a rule", text)

    def test_says_when_the_cause_is_not_certain(self) -> None:
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [USE, PLACE], certain=False)]))
        self.assertIn("running in the background", text)
        self.assertNotIn("breaks the directory boundary rules", text)
        self.assertIn("not_published", text)
        self.assertIn("unresolved", text)

    def test_what_was_not_checked_is_told_to_both(self) -> None:
        for failure, part in ((NotChecked(SHOP, "not_built", "why"), "Until then, changes in this session are not checked"),
                              (NotChecked(SHOP, "too_slow", "why"), "within why seconds"),
                              (NotChecked(SHOP, "failed", "why"), "could not run"),
                              (NotChecked(SHOP, "unreadable", "why"), "cannot read the declarations")):
            report = Report(not_checked=[failure])
            for text in (self.notices.while_working(report), self.notices.for_user(report)):
                self.assertIn(part, text)
                self.assertIn("why", text)
            self.assertIn("The user has seen this message", self.notices.while_working(report))
            self.assertNotIn("The user has seen", self.notices.for_user(report))
        unreadable = Report(not_checked=[NotChecked(SHOP, "unreadable", "why")])
        self.assertIn("Do not correct the declarations unasked", self.notices.while_working(unreadable))
        self.assertNotIn("unasked", self.notices.for_user(unreadable))

    def test_before_the_end_it_shows_what_is_left_and_asks(self) -> None:
        old = replace(USE, file="app/old.py")
        text = self.notices.before_finishing(Report(
            new=[NewFindings(SHOP, [USE, PLACE], certain=True)], unfinished=[Unfinished(SHOP, [USE], [old], ["app/a.py"])]))
        places = [text.index(part) for part in ("still breaks", "app/a.py:3", "not known to have caused", "app/old.py:3",
                                                "cannot judge", "unresolved", "(`app/a.py`)", "1. ", "5. ", "do not repeat it")]
        self.assertEqual(places, sorted(places))
        self.assertEqual(text.count("app/a.py:3"), 1)

    def test_violations_that_stay_are_named_to_the_user_only(self) -> None:
        report = Report(left_behind=[LeftBehind(SHOP, [USE, replace(USE, line=None)]),
                                     LeftBehind(OTHER, [replace(USE, line=line) for line in range(1, 13)])])
        self.assertEqual((self.notices.while_working(report), self.notices.before_finishing(report)), ("", ""))
        first, second = self.notices.for_user(report).split("\n")
        self.assertTrue(first.endswith("in `/work/shop`: `app/a.py:3`, `app/a.py`"), first)
        self.assertTrue(second.endswith("`app/a.py:10` and 2 more"), second)

    def test_names_changed_files_so_that_their_project_can_be_told(self) -> None:
        files = [f"f{number}.py" for number in range(12)]
        text = self.notices.before_finishing(Report(unfinished=[Unfinished(SHOP, [], [], files)]))
        self.assertIn("`f9.py` and 2 more)", text)
        self.assertNotIn("still breaks", text)
        text = self.notices.before_finishing(Report(unfinished=[Unfinished(SHOP, [], [], ["a.py"]),
                                                                Unfinished(OTHER, [], [], ["b.py"])]))
        self.assertIn("(`/work/shop/a.py`, `/work/other/b.py`)", text)

    def test_shortens_long_lists_and_says_how_to_see_all(self) -> None:
        many = [replace(USE, line=line) for line in range(1, 201)]
        old = [replace(USE, file="app/old.py", line=line) for line in range(1, 201)]
        for text in (self.notices.while_working(Report(new=[NewFindings(SHOP, many, certain=True)])),
                     self.notices.before_finishing(Report(unfinished=[Unfinished(SHOP, many, old, ["app/a.py"])]))):
            self.assertLessEqual(len(text), LIMIT)
            self.assertGreater(len(text), LIMIT - 500)
            shown = text.count("- app/a.py:")
            self.assertIn(f"- … and {200 - shown} more. `boundary-check --project /work/shop --format json check` lists all of them.", text)
        self.assertIn("- app/old.py:1 ", text)
        self.assertIn("5. ", text)

    def test_the_command_that_shows_all_names_the_project_for_the_shell(self) -> None:
        project = Path("/work/the user's shop")
        text = self.notices.while_working(Report(new=[NewFindings(project, [USE] * 200, certain=True)]))
        command = re.search("`(boundary-check .*)` lists", text)
        assert command is not None
        self.assertEqual(shlex.split(command[1]), ["boundary-check", "--project", str(project), "--format", "json", "check"])

    def test_one_very_long_finding_does_not_pass_the_limit(self) -> None:
        long = replace(USE, message="Uses " + ", ".join(f"`name_{number}`" for number in range(3000)))
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [long], certain=True)]))
        self.assertLessEqual(len(text), LIMIT)
        self.assertIn("1 more", text)
