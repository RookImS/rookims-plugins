"""고치기 전에 보여 줄 것을 에이전트마다 한 번씩만 돌려주는지, 검사기의 답을 정해 두고 확인한다."""

from __future__ import annotations

import shutil
import tempfile
import unittest
from pathlib import Path
from typing import Iterable, Optional, Union
from unittest import mock

from checker_answers.checker import Guide, NoAnswer, Note
from required_reading import required_reading
from required_reading.reading import FileNote, InterfaceFile, Reading, StructureRecord
from required_reading.required_reading import RequiredReading

TOP, ORDER, USER, STRUCTURE = "_interface.toml", "order/_interface.toml", "user/_interface.toml", "_structure.toml"
TIED = Note("hidden_relations", "8", "order", "Is tied to `user`.")
MADE = Note("do_not_edit", "3.7", "*.gen.py", "Is made from a.json.")


class RequiredReadingTest(unittest.TestCase):
    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.root = Path(held.name).resolve()
        self.shop = self.root / "shop"
        for name, text in (("boundary-check.toml", ""), (TOP, 'role = "shop"\n'), (ORDER, 'role = "order"\n')):
            self.write(name, text)
        self.asked: list[str] = []  # 검사기에 물은 파일
        self.answers: dict[str, Union[Guide, NoAnswer, None]] = {}  # 정해 둔 답. 없는 파일은 order에 속한다
        answering = mock.patch.object(required_reading, "guides", self.answer)
        answering.start()
        self.addCleanup(answering.stop)
        self.main = RequiredReading(self.root / "record", "")
        self.helper = RequiredReading(self.root / "record", "a1")

    def write(self, name: str, text: str) -> Path:
        path = self.shop / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def answer(self, project: Path, files: Iterable[str]) -> Optional[dict[str, Guide]]:
        names, found = list(files), dict[str, Guide]()
        self.asked += names
        for name in names:
            answer = self.answers.get(name, Guide("order", [], [ORDER, TOP]))
            if isinstance(answer, NoAnswer):
                raise answer
            if answer is None:
                return None
            found[name] = answer
        return found

    def finds(self, *names: str, changed: Iterable[str] = (), texts: str = "", agent: str = "") -> Reading:
        """agent의 도구가 names를 열고 changed를 바꾼 뒤에 보여 줄 것. texts는 그 도구의 입력과 결과에 있던 것이다."""
        reader = self.helper if agent else self.main
        return reader.after_calls([self.shop / name for name in names], [self.shop / name for name in changed], texts, ())

    def opens(self, *names: str, changed: Iterable[str] = (), texts: str = "", agent: str = "") -> Reading:
        """finds와 같고, 찾은 것을 모두 보인다."""
        found = self.finds(*names, changed=changed, texts=texts, agent=agent)
        (self.helper if agent else self.main).showed(found)
        return found

    def edits(self, name: str, written: Optional[str] = None) -> Reading:
        return self.main.before_edit(self.shop / name, written, ())

    def interface(self, *names: str) -> list[InterfaceFile]:
        return [InterfaceFile(self.shop, name, (self.shop / name).read_text(encoding="utf-8").strip()) for name in names]

    def note(self, file: str, note: Note) -> FileNote:
        return FileNote(self.shop, file, note.about, note.message, note.rule)

    def test_an_edit_waits_once_for_what_was_not_seen(self) -> None:
        self.answers["order/a.py"] = Guide("order", [TIED], [ORDER, TOP])
        expected = Reading(self.interface(ORDER, TOP), [self.note("order/a.py", TIED)], rules=True)
        self.assertEqual(self.edits("order/a.py"), expected)
        for name in ("order/a.py", "order/b.py"):
            self.assertEqual(self.edits(name), Reading())
        # 거부하는 메시지가 전해지지 않았을 수도 있으므로, 보인 것이 확실해질 때까지는 본 것으로 치지 않는다.
        for shown in (expected, Reading()):
            self.assertEqual(self.opens("order/a.py", "order/b.py"), shown)
        self.write(ORDER, 'role = "changed"\n')
        self.assertEqual(self.edits("order/a.py"), Reading(self.interface(ORDER)))

    def test_an_edit_can_be_let_through_and_its_result_brings_them(self) -> None:
        with mock.patch.object(required_reading, "REFUSES_UNREAD_EDITS", False):
            self.assertEqual(self.edits("order/a.py"), Reading())
            self.assertEqual(self.opens("order/a.py"), Reading(self.interface(ORDER, TOP), rules=True))
            self.answers["order/made.py"] = Guide("order", [MADE], [ORDER, TOP])
            self.assertTrue(self.edits("order/made.py").generated)

    def test_an_edit_of_generated_code_waits_every_time(self) -> None:
        self.answers["order/made.py"] = Guide("order", [TIED, MADE], [ORDER, TOP])
        for _ in range(2):
            self.assertEqual(self.edits("order/made.py"), Reading(generated=[self.note("order/made.py", MADE)]))
        self.assertEqual(self.opens("order/made.py"), Reading())
        self.assertEqual(self.opens("order/a.py"), Reading(self.interface(ORDER, TOP), rules=True))

    def test_code_that_is_not_edited_brings_only_what_it_is_made_from(self) -> None:
        self.answers["order/made.py"] = Guide("order", [TIED, MADE], [ORDER, TOP])
        self.assertEqual(self.opens("order/made.py"), Reading(notes=[self.note("order/made.py", MADE)]))

    def test_what_was_found_is_found_again_until_it_was_shown(self) -> None:
        self.answers["order/a.py"] = Guide("order", [TIED], [ORDER, TOP])
        every = Reading(self.interface(ORDER, TOP), [self.note("order/a.py", TIED)], rules=True)
        self.assertEqual(self.finds("order/a.py"), every)
        self.main.showed(Reading(self.interface(TOP)))
        self.assertEqual(self.finds("order/a.py"), Reading(self.interface(ORDER), every.notes, rules=True))
        self.main.showed(Reading(notes=every.notes, rules=True))
        self.assertEqual(self.finds("order/a.py"), Reading(self.interface(ORDER)))
        self.assertEqual(self.edits("order/a.py"), Reading(self.interface(ORDER)))
        for shown in (Reading(self.interface(ORDER)), Reading()):
            self.assertEqual(self.opens("order/a.py"), shown)

    def structure(self) -> list[StructureRecord]:
        return [StructureRecord(self.shop, STRUCTURE, (self.shop / STRUCTURE).read_text(encoding="utf-8").strip())]

    def test_the_structure_record_is_shown_once_in_a_conversation(self) -> None:
        for name in ("order/a.py", "order/b.py", "user/a.py"):
            self.answers[name] = Guide("order", [], [ORDER, TOP], STRUCTURE)
        self.assertEqual(self.opens("order/a.py").structures, [])  # 아직 만들지 않았거나 비었으면 보일 것이 없다
        self.write(STRUCTURE, '[roles]\norder = "takes orders"\n')
        for agent in ("", "a1"):
            self.assertEqual(self.opens("order/a.py", "order/b.py", agent=agent).structures, self.structure())
            self.write(STRUCTURE, f'[roles]\norder = "changed {agent}"\n')  # Claude가 구조를 고치고 다시 만든 것이다
            self.assertEqual(self.opens("user/a.py", agent=agent).structures, [])
        self.main.forget()
        self.assertEqual(self.finds("order/a.py", texts=(self.shop / STRUCTURE).read_text(encoding="utf-8")).structures, [])
        self.assertEqual(self.opens("order/b.py").structures, [])

    def test_the_structure_record_comes_with_an_edit_that_waits_but_is_no_reason_to_wait(self) -> None:
        self.write(STRUCTURE, '[roles]\norder = "takes orders"\n')
        self.answers["order/a.py"] = Guide("order", [], [ORDER, TOP], STRUCTURE)
        self.assertEqual(self.edits("order/a.py"), Reading(self.interface(ORDER, TOP), rules=True, structures=self.structure()))
        self.main.showed(Reading(self.interface(ORDER, TOP), rules=True))
        self.assertEqual(self.edits("order/a.py"), Reading())
        self.assertEqual(self.opens("order/a.py"), Reading(structures=self.structure()))

    def test_code_that_is_not_edited_does_not_bring_the_structure_record(self) -> None:
        self.write(STRUCTURE, '[roles]\norder = "takes orders"\n')
        self.answers["order/made.py"] = Guide("order", [MADE], [ORDER, TOP], STRUCTURE)
        self.assertEqual(self.opens("order/made.py").structures, [])

    def test_what_is_left_after_taking_out_what_was_told(self) -> None:
        self.write(STRUCTURE, '[roles]\norder = "takes orders"\n')
        [first, second], [tied, made] = self.interface(ORDER, TOP), [self.note("order/a.py", TIED), self.note("order/b.py", MADE)]
        every = Reading([first, second], [tied, made], [tied, made], True, self.structure())
        self.assertEqual(every.without(Reading()), every)
        self.assertEqual(every.without(every), Reading())
        self.assertEqual(every.without(Reading([first], [made], [tied], True)), Reading([second], [tied], [made], False, self.structure()))

    def test_a_boundary_that_was_made_around_an_opened_file_is_shown(self) -> None:
        self.opens("order/a.py")
        self.write("order/new/_interface.toml", 'role = "new"\n')
        self.answers["order/a.py"] = Guide("order/new", [], ["order/new/_interface.toml", ORDER, TOP])
        self.assertEqual(self.opens("order/a.py"), Reading(self.interface("order/new/_interface.toml")))

    def test_what_several_files_need_is_found_once(self) -> None:
        self.answers["order/a.py"] = Guide("order", [TIED], [ORDER, TOP])
        self.answers["order/b.py"] = Guide("order", [TIED], [ORDER, TOP])
        self.assertEqual(self.opens("order/a.py", "order/b.py"),
                         Reading(self.interface(ORDER, TOP), [self.note("order/a.py", TIED)], rules=True))

    def test_what_was_read_whole_is_not_shown(self) -> None:
        self.write(ORDER, 'role = "order"\n\nhides = "how"\n')
        self.assertEqual(self.opens("order/a.py", texts='1\trole = "order"\n2\t\n3\trole = "shop"\n').interfaces, self.interface(ORDER))
        self.main.forget()
        self.assertEqual(self.opens("order/a.py", texts='1\trole = "order"\n2\t\n3\thides = "how"\n').interfaces, self.interface(TOP))

    def test_an_empty_interface_file_has_nothing_to_show(self) -> None:
        self.write(ORDER, "\n")
        for shown in (self.edits, self.opens):
            self.main.forget()
            self.assertEqual(shown("order/a.py").interfaces, self.interface(TOP))

    def test_files_that_say_the_same_are_still_two(self) -> None:
        self.write(USER, 'role = "order"\n')
        self.answers["user/a.py"] = Guide("user", [], [USER, TOP])
        self.opens("order/a.py")
        self.assertEqual(self.opens("user/a.py").interfaces, self.interface(USER))
        self.main.forget()
        for name, own in (("order/a.py", ORDER), ("user/a.py", USER)):
            self.assertEqual(self.edits(name).interfaces, self.interface(own, TOP))

    def test_a_copy_of_the_project_is_known_until_it_differs_from_what_was_last_seen_there(self) -> None:
        copy = self.root / "copy"
        shutil.copytree(self.shop, copy)
        for name, text, shown in (("order/a.py", 'role = "order"\n', False), ("order/b.py", 'role = "changed here"\n', True)):
            (copy / ORDER).write_text(text, encoding="utf-8")
            self.opens("order/a.py")
            found = self.main.after_calls([copy / name], [], "", ())
            self.main.showed(found)
            self.assertEqual([one.path for one in found.interfaces], [copy / ORDER] if shown else [])
        # 여기에서 마지막으로 본 내용과 다르면, 다른 곳에서 본 내용과 같아도 바뀐 것을 모른다.
        (copy / ORDER).write_text('role = "order"\n', encoding="utf-8")
        found = self.main.after_calls([copy / "order/a.py"], [], "", ())
        self.assertEqual([one.path for one in found.interfaces], [copy / ORDER])

    def test_an_interface_file_is_known_only_as_it_was_or_as_the_edit_leaves_it(self) -> None:
        for after, shown in (("edited", False), ("declined", False), ("changed by the user", True)):
            with self.subTest(after=after):
                self.main.forget()
                self.write(ORDER, 'role = "declined"\n')
                self.opens("order/a.py")
                self.assertEqual(self.edits(ORDER, 'role = "edited"\n'), Reading())
                self.write(ORDER, f'role = "{after}"\n')
                self.assertEqual(self.opens("order/a.py").interfaces, self.interface(ORDER) if shown else [])
                # 끝난 뒤에는 그때의 내용만 안다. 고치기 전으로 되돌아가면 다시 보여 준다.
                self.write(ORDER, 'role = "edited again"\n')
                self.assertEqual(self.opens("order/a.py").interfaces, self.interface(ORDER))

    def test_a_change_that_undoes_an_edit_is_shown(self) -> None:
        self.opens("order/a.py")
        self.edits(ORDER, 'role = "edited"\n')
        self.write(ORDER, 'role = "edited"\n')
        self.assertEqual(self.opens(ORDER), Reading())
        self.write(ORDER, 'role = "order"\n')
        self.assertEqual(self.opens("order/a.py"), Reading(self.interface(ORDER)))

    def test_an_edit_of_what_was_never_seen_leaves_it_unknown(self) -> None:
        self.answers[ORDER] = None  # 읽을 수 없는 선언이 있는 동안에는 무엇을 읽어야 하는지 알 수 없어 막지 않는다
        self.assertEqual(self.edits(ORDER, 'role = "edited"\n'), Reading())
        self.write(ORDER, 'role = "edited"\n')
        self.assertEqual(self.opens("order/a.py").interfaces, self.interface(ORDER, TOP))

    def test_a_new_interface_file_is_known_as_claude_writes_it_before_the_calls_end(self) -> None:
        self.opens("order/a.py")
        new = "order/new/_interface.toml"
        self.answers["order/new/a.py"] = Guide("order/new", [], [new, ORDER, TOP])
        self.assertEqual(self.edits(new, 'role = "new"\n'), Reading())
        self.write(new, 'role = "new"\n')
        self.assertEqual(self.edits("order/new/a.py"), Reading())
        self.write(new, 'role = "written by the user"\n')
        self.assertEqual(self.edits("order/new/a.py"), Reading(self.interface(new)))

    def test_two_edits_sent_at_once_are_both_known(self) -> None:
        self.opens("order/a.py")
        for text in ('role = "first"\n', 'role = "second"\n'):
            self.edits(ORDER, text)
            self.write(ORDER, text)
        self.assertEqual(self.opens("order/a.py"), Reading())

    def test_what_a_command_changed_is_shown_unless_claude_saw_it_whole(self) -> None:
        self.opens("order/a.py")
        for texts, shown in (("sed -i s/order/orders/ order/_interface.toml", True), ('cat > f <<END\nrole = "users"\nEND', False)):
            with self.subTest(texts=texts):
                self.write(ORDER, 'role = "orders"\n' if shown else 'role = "users"\n')
                self.assertEqual(self.opens(ORDER, changed=[ORDER], texts=texts).interfaces, self.interface(ORDER) if shown else [])
                self.assertEqual(self.opens("order/a.py"), Reading())

    def test_each_agent_has_seen_its_own(self) -> None:
        for agent in ("", "a1"):
            self.assertEqual(self.opens("order/a.py", agent=agent), Reading(self.interface(ORDER, TOP), rules=True))
        self.helper.forget()
        self.assertEqual(self.opens("order/a.py"), Reading())
        self.assertEqual(self.opens("order/a.py", agent="a1"), Reading(self.interface(ORDER, TOP), rules=True))
        self.main.forget()
        for agent in ("", "a1"):
            self.assertEqual(self.opens("order/a.py", agent=agent), Reading(self.interface(ORDER, TOP), rules=True))

    def test_the_rules_are_shown_once(self) -> None:
        self.assertTrue(self.main.shows_rules())
        self.assertFalse(self.main.shows_rules())
        self.assertEqual(self.opens("order/a.py"), Reading(self.interface(ORDER, TOP)))
        self.assertTrue(self.helper.shows_rules())

    def test_a_file_of_no_boundary_brings_only_its_notes(self) -> None:
        self.answers["lab/a.py"] = Guide(None, [TIED], [])
        self.assertEqual(self.opens("lab/a.py"), Reading(notes=[self.note("lab/a.py", TIED)]))

    def test_a_note_about_something_else_is_another_note_even_in_the_same_words(self) -> None:
        other = Note(TIED.code, TIED.rule, "user", TIED.message)
        for name, note, shown in (("order/a.py", TIED, True), ("order/b.py", TIED, False), ("user/a.py", other, True)):
            self.answers[name] = Guide(None, [note], [])
            self.assertEqual(self.opens(name).notes, [self.note(name, note)] if shown else [])
        second = self.root / "second"
        second.mkdir()
        (second / "boundary-check.toml").write_text("", encoding="utf-8")
        found = self.main.after_calls([second / "order/a.py"], [], "", ())
        self.assertEqual([note.project for note in found.notes], [second])

    def test_no_more_is_asked_after_an_answer_that_did_not_come_in_time(self) -> None:
        second = self.root / "second"
        second.mkdir()
        (second / "boundary-check.toml").write_text("", encoding="utf-8")
        files = [self.shop / "order/a.py", second / "order/b.py"]
        self.answers["order/a.py"] = NoAnswer("too_slow", "10")
        self.assertEqual(self.main.after_calls(files, [], "", ()), Reading())
        self.assertEqual(self.asked, ["order/a.py"])
        del self.answers["order/a.py"]  # 다음에는 다시 묻는다
        self.assertEqual(self.opens("order/a.py"), Reading(self.interface(ORDER, TOP), rules=True))

    def test_a_project_that_was_given_up_is_not_asked_about(self) -> None:
        file = self.shop / "order/a.py"
        self.assertEqual(self.main.after_calls([file], [file], "", [self.shop]), Reading())
        self.assertEqual(self.main.before_edit(file, None, [self.shop]), Reading())
        self.assertEqual(self.asked, [])

    def test_after_any_other_failure_the_rest_is_still_asked_about(self) -> None:
        second = self.root / "second"
        second.mkdir()
        (second / "boundary-check.toml").write_text("", encoding="utf-8")
        self.answers["b.py"] = Guide(None, [TIED], [])
        for failure in (NoAnswer("failed", "it broke"), NoAnswer("not_built", "build it"), None):
            self.answers["order/a.py"] = failure
            self.assertEqual(self.edits("order/a.py"), Reading())
            found = self.main.after_calls([self.shop / "order/a.py", second / "b.py"], [], "", ())
            self.assertEqual(found, Reading(notes=[FileNote(second, "b.py", TIED.about, TIED.message, TIED.rule)]))

    def test_a_command_that_changed_generated_code_is_told_once_for_each_source(self) -> None:
        other = Note("do_not_edit", "3.7", "*.b.py", MADE.message)
        for name, made in (("made.py", MADE), ("made_too.py", MADE), ("other.py", other)):
            self.answers[name] = Guide("order", [made], [])
            self.write(name, "")
        self.answers["gone.py"] = Guide("order", [Note("do_not_edit", "3.7", "*.c.py", "Is made from c.json.")], [])
        files = ["made.py", "made_too.py", "gone.py", "order/a.py"]
        self.assertEqual(self.opens(changed=files), Reading(generated=[self.note("made.py", MADE), self.note("made_too.py", MADE)]))
        self.assertEqual(self.opens(changed=[*files, "other.py"]), Reading(generated=[self.note("other.py", other)]))
        self.assertEqual(len(self.opens(changed=files, agent="a1").generated), 2)

    def test_an_edit_that_was_refused_does_not_hide_what_a_command_does_next(self) -> None:
        self.answers["made.py"] = Guide("order", [MADE], [])
        self.write("made.py", "")
        self.edits("made.py")
        self.assertEqual(self.opens("made.py", changed=["made.py"]), Reading(generated=[self.note("made.py", MADE)]))

    def test_a_file_that_may_not_be_looked_at_is_passed_over(self) -> None:
        locked = self.write("locked/made.py", "").parent
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o755)
        self.assertEqual(self.opens(changed=["locked/made.py"]), Reading())

    def test_an_interface_file_that_cannot_be_read_is_passed_over(self) -> None:
        (self.shop / ORDER).chmod(0)
        self.addCleanup((self.shop / ORDER).chmod, 0o644)
        self.assertEqual(self.opens("order/a.py").interfaces, self.interface(TOP))
        self.assertEqual(self.edits("order/b.py"), Reading())

    def test_a_session_that_has_seen_nothing_has_no_record(self) -> None:
        self.main.forget()
        self.main.showed(Reading())
        self.assertFalse((self.root / "record").exists())

    def test_outside_a_project_and_in_a_draft_nothing_is_shown_or_kept(self) -> None:
        draft = self.root / "boundary-check-draft/shop"
        draft.mkdir(parents=True)
        (draft / "boundary-check.toml").write_text("", encoding="utf-8")
        for file in (self.root / "a.py", draft / "a.py"):
            self.assertEqual(self.main.before_edit(file, "", ()), Reading())
            self.assertEqual(self.main.after_calls([file], [file], "", ()), Reading())
        self.assertEqual((self.asked, (self.root / "record").exists()), ([], False))

    def test_an_interface_file_that_claude_wrote_in_a_draft_is_known_in_the_project(self) -> None:
        draft = self.root / "boundary-check-draft/shop" / USER
        draft.parent.mkdir(parents=True)
        first, second = 'role = "user"\n', 'role = "users"\n'
        draft.write_text(first, encoding="utf-8")
        self.main.after_calls([draft], [], first, ())
        self.main.before_edit(draft, second, ())
        draft.write_text(second, encoding="utf-8")
        self.main.after_calls([draft], [], "s", ())
        self.answers["user/a.py"] = Guide("user", [], [USER, TOP])
        self.write(USER, first)  # 승인받기 전에 고친 내용은 지금 아는 내용이 아니다
        self.assertEqual(self.finds("user/a.py").interfaces, self.interface(USER, TOP))
        self.write(USER, second)
        self.assertEqual(self.finds("user/a.py").interfaces, self.interface(TOP))


if __name__ == "__main__":
    unittest.main()
