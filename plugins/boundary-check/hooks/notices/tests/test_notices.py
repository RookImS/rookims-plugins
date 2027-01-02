"""알릴 것이 빠짐없이 메시지에 들어가고, 길어도 한도를 넘지 않는지 확인한다."""

from __future__ import annotations

import re
import shlex
import unittest
from dataclasses import replace
from pathlib import Path

from checker_answers.finding import Finding
from notices.notices import LIMIT, RULES, STRUCTURE_LIMIT, Notices
from required_reading.reading import FileNote, InterfaceFile, Reading, StructureRecord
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
        report = Report(left_behind=[LeftBehind(SHOP, [USE, replace(USE, code="not_declared"), replace(USE, line=None)]),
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

    def test_a_short_list_leaves_its_room_to_a_long_one(self) -> None:
        many = [replace(USE, line=line) for line in range(1, 201)]
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [PLACE, NOTE, *many], certain=True)]))
        self.assertLessEqual(len(text), LIMIT)
        self.assertGreater(len(text), LIMIT - 500)


class ReadingTest(unittest.TestCase):
    """고치기 전에 알아야 할 것에 관한 메시지."""

    def setUp(self) -> None:
        self.notices = Notices()

    def assert_in_order(self, text: str, *parts: str) -> None:
        places = [text.index(part) for part in parts]
        self.assertEqual(places, sorted(places))

    def test_nothing_to_read_is_no_text(self) -> None:
        self.assertEqual((self.notices.while_working(Report(), Reading()), self.notices.refusal(Reading())), ("", ""))

    def test_the_rules_come_without_the_comment_about_their_translation(self) -> None:
        text = self.notices.rules()
        self.assertTrue(text.startswith("boundary-check: "))
        self.assertIn(f"`{RULES}`", text)
        self.assertEqual(text, text.rstrip())

    def test_shows_the_rules_the_interface_files_of_each_project_and_the_notes(self) -> None:
        reading = Reading([InterfaceFile(SHOP, "app/b/_interface.toml", 'role = "b"'),
                           InterfaceFile(OTHER, "app/_interface.toml", 'role = "other"'),
                           InterfaceFile(SHOP, "app/_interface.toml", 'role = "app"')],
                          [FileNote(SHOP, "app/b/b.py", "app/b", "Is tied to `app/c`.", "8")], rules=True)
        for text, head in ((self.notices.while_working(Report(), reading), "cover what you just opened"),
                           (self.notices.refusal(reading), "this edit was not made")):
            self.assert_in_order(text, head, '--- /work/shop/app/b/_interface.toml\nrole = "b"',
                                 '--- /work/other/app/_interface.toml\nrole = "other"', '--- /work/shop/app/_interface.toml\nrole = "app"',
                                 "boundary-check: what is written about `app/b` holds for `/work/shop/app/b/b.py`: Is tied to `app/c`. (rule 8)",
                                 self.notices.rules())
            self.assertEqual(text.count(head), 1)
            self.assertEqual(self.notices.included(reading, text), reading)
        self.assertTrue(text.startswith("boundary-check: this edit was not made."))

    def test_shows_the_structure_record_last_and_says_when_to_look_in_it(self) -> None:
        record = StructureRecord(SHOP, "app/_structure.toml", '[roles]\napp = "runs {the} shop"')
        reading = Reading([InterfaceFile(SHOP, "app/_interface.toml", 'role = "app"')], structures=[record])
        for text in (self.notices.while_working(Report(), reading), self.notices.refusal(reading)):
            self.assert_in_order(text, 'role = "app"', "the structure record of `/work/shop`", "when you change a feature as well as",
                                 '--- /work/shop/app/_structure.toml\n[roles]\napp = "runs {the} shop"')
            self.assertEqual(self.notices.included(reading, text), reading)

    def test_a_long_structure_record_is_cut_at_a_line(self) -> None:
        lines = [f'"app/{number:03}" = "{"x" * 40}"' for number in range(200)]
        record = StructureRecord(SHOP, "app/_structure.toml", "\n".join(lines))
        text = self.notices.while_working(Report(), Reading(structures=[record]))
        shown = [line for line in lines if line in text]
        self.assertEqual(shown, lines[:len(shown)])
        self.assertLess(STRUCTURE_LIMIT - 60, len("\n".join(shown)))
        self.assertLessEqual(len("\n".join(shown)), STRUCTURE_LIMIT)
        self.assertIn(f"\n… and {200 - len(shown)} more lines. ", text)
        self.assertIn("read the rest in `/work/shop/app/_structure.toml`", text)
        self.assertEqual(self.notices.included(Reading(structures=[record]), text).structures, [record])

    def test_the_structure_record_waits_when_it_would_shorten_the_rest(self) -> None:
        record = StructureRecord(SHOP, "app/_structure.toml", "r" * 4_000)
        for length, waits in ((2_000, False), (3_000, True)):
            files = [InterfaceFile(SHOP, f"app/{number}/_interface.toml", "x" * length) for number in range(2)]
            reading = Reading(interfaces=files, structures=[record])
            text = self.notices.while_working(Report(), reading)
            self.assertEqual(self.notices.included(reading, text), Reading(interfaces=files, structures=[] if waits else [record]))
        reading = Reading(rules=True, structures=[record])  # 짧은 규칙과 함께 들어가지 않으면 짧은 규칙이 먼저다
        self.assertEqual(self.notices.included(reading, self.notices.while_working(Report(), reading)), Reading(rules=True))

    def test_what_is_wrong_comes_before_what_to_read(self) -> None:
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [USE], certain=True)]),
                                          Reading(interfaces=[InterfaceFile(SHOP, "app/_interface.toml", 'role = "app"')]))
        self.assert_in_order(text, "app/a.py:3", str(RULES), 'role = "app"')

    def test_names_the_interface_files_that_do_not_fit(self) -> None:
        files = [InterfaceFile(SHOP, f"app/{number}/_interface.toml", "x" * 2_000) for number in range(16)]
        reading = Reading(interfaces=files)
        for text in (self.notices.while_working(Report(), reading), self.notices.refusal(reading)):
            self.assertLessEqual(len(text), LIMIT)
            self.assertEqual(text.count("x" * 2_000), 4)
            self.assertIn("Read them yourself before you change a file that they cover: `/work/shop/app/4/_interface.toml`, ", text)
            self.assertIn("`/work/shop/app/13/_interface.toml` and 2 more", text)
            self.assertEqual(self.notices.included(reading, text), Reading(interfaces=files[:4]))

    def test_one_that_does_not_fit_does_not_keep_the_shorter_ones_out(self) -> None:
        files = [InterfaceFile(SHOP, f"app/{number}/_interface.toml", "x" * length)
                 for number, length in enumerate((20, 12_000, 30, 9_300, 40))]
        reading = Reading(interfaces=files)
        text = self.notices.while_working(Report(), reading)
        self.assertEqual(self.notices.included(reading, text), Reading(interfaces=[files[0], files[2], files[4]]))
        self.assertIn(": `/work/shop/app/1/_interface.toml`, `/work/shop/app/3/_interface.toml`", text)

    def test_an_interface_file_of_another_project_is_not_taken_for_the_one_shown(self) -> None:
        shown = InterfaceFile(SHOP, "app/_interface.toml", 'role = "app"\n' + "x" * 8_500)
        left = [InterfaceFile(OTHER / str(number), "app/_interface.toml", 'role = "app"') for number in range(20)]
        reading = Reading(interfaces=[shown, *left])
        text = self.notices.while_working(Report(), reading)
        included = self.notices.included(reading, text).interfaces
        self.assertEqual(included, [one for one in reading.interfaces if f"--- {one.path}\n" in text])
        self.assertIn(shown, included)
        self.assertLess(len(included), len(reading.interfaces))

    def test_many_notes_are_shortened_and_the_command_that_shows_the_rest_runs_anywhere(self) -> None:
        shop = Path("/work/the user's shop")
        notes = [FileNote(project, f"app/{number}.py", "app", f"{text} {number} " + "x" * 600, "8")
                 for project in (shop, OTHER) for number in range(20) for text in ("first", "second")]
        reading = Reading(notes=notes, rules=True)
        text = self.notices.while_working(Report(), reading)
        self.assertLessEqual(len(text), LIMIT)
        included = self.notices.included(reading, text)
        self.assertEqual(len(included.notes), text.count("x" * 600))
        self.assertIn(notes[0], included.notes)
        commands = re.findall(r"`(boundary-check .*) FILE` shows it: (.*)", text)
        self.assertEqual([shlex.split(command) for command, _ in commands],
                         [["boundary-check", "--project", str(project), "usable"] for project in (shop, OTHER)])
        for _, files in commands:
            self.assertEqual(files.count("`app/5.py`"), 1)

    def test_an_edit_of_generated_code_is_refused_with_nothing_else(self) -> None:
        note = FileNote(SHOP, "app/generated/schema.py", "app/generated/", "Is made from schema.json.", "3.7")
        text = self.notices.refusal(Reading(generated=[note]))
        self.assertEqual(text, "boundary-check: this edit was not made. What is written about `app/generated/` holds for `/work/shop/app/generated/schema.py`: "
                               "Is made from schema.json. (rule 3.7)")

    def test_generated_files_that_a_command_changed_are_told_together(self) -> None:
        notes = [FileNote(SHOP, f"app/{number}.py", "app/*.py", "Is made from a.json.", "3.7") for number in range(12)]
        notes += [FileNote(SHOP, "app/b.py", "app/b.py", "Is made from b.json.", "3.7"),
                  FileNote(OTHER, "app/0.py", "app/*.py", "Is made from a.json.", "3.7")]
        reading = Reading(generated=notes)
        text = self.notices.while_working(Report(), reading)
        self.assert_in_order(text, "- `app/*.py` in `/work/shop`: `app/0.py`, ", "`app/9.py` and 2 more. Is made from a.json. (rule 3.7)",
                             "- `app/b.py` in `/work/shop`: `app/b.py`. Is made from b.json.", "- `app/*.py` in `/work/other`: `app/0.py`. ",
                             "change the source", "a commit that git brought in", "leave it and tell the user")
        for part in ("that are not edited by hand", "change the source", "leave it and tell the user"):
            self.assertEqual(text.count(part), 1)
        self.assertEqual(self.notices.included(reading, text), reading)

    def test_generated_files_of_many_sources_leave_room_for_the_rest(self) -> None:
        notes = [FileNote(SHOP, f"app/{number}.py", f"app/{number}.py", f"Is made from {number}.json. " + "x" * 20, "3.7")
                 for number in range(40)]
        reading = Reading([InterfaceFile(SHOP, "app/_interface.toml", 'role = "app"')], generated=notes, rules=True)
        text = self.notices.while_working(Report(new=[NewFindings(SHOP, [USE], certain=True)]), reading)
        self.assertLessEqual(len(text), LIMIT)
        for part in ("app/a.py:3", 'role = "app"', self.notices.rules()):
            self.assertIn(part, text)
        included = self.notices.included(reading, text).generated
        self.assertEqual(included, notes[:len(included)])
        self.assertGreater(len(included), 1)
        self.assertIn(f"`app/{len(included)}.py`, ", text)

    def test_everything_at_once_stays_within_the_limit(self) -> None:
        deep = Path("/work") / "/".join(["a directory with a long name"] * 5)
        failures = [NotChecked(deep / str(number), reason, "x" * 300)
                    for number, reason in enumerate(("not_built", "too_slow", "failed", "unreadable"))]
        findings = [replace(one, line=line) for line in range(1, 60) for one in (USE, PLACE, NOTE)]
        notes = [FileNote(deep, f"app/{number}.py", str(number), f"{number} " + "x" * 200, "8") for number in range(60)]
        interfaces = [InterfaceFile(deep, f"app/{number}/_interface.toml", "x" * 900) for number in range(60)]
        report = Report(started_over=True, not_checked=failures,
                        new=[NewFindings(deep, findings, certain=True), NewFindings(OTHER, findings, certain=False)])
        reading = Reading(interfaces, notes, notes, rules=True)
        text = self.notices.while_working(report, reading)
        self.assertLessEqual(len(text), 10_000)  # Claude Code가 메시지를 자르는 한도
        self.assertFalse(self.notices.included(reading, text).rules)  # 자리가 없으면 다음에 보여 준다
        reading = replace(reading, interfaces=interfaces[:3], notes=[], generated=[])
        self.assertTrue(self.notices.included(reading, self.notices.while_working(Report(), reading)).rules)
