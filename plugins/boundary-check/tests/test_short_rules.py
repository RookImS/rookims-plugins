"""세션을 시작할 때와 압축된 뒤에, 프로젝트에서 작업하는 Claude에게 짧은 규칙을 한 번 보여 주는지 확인한다."""

from __future__ import annotations

import re
import unittest

from claude_code import ClaudeCode, Said
from plugin import PLUGIN
from session_case import ORDER, RULES_END, SHORT_RULES, SessionCase
from shop import Shop

RULES = PLUGIN / "docs/directory-boundary-rules.ko.md"
LIMIT = 9_500


class ShortRulesTest(SessionCase):
    def session_in(self, directory: str) -> ClaudeCode:
        (self.held / directory).mkdir(parents=True, exist_ok=True)
        return ClaudeCode(self.held / directory, self.held, reads_first=False)

    def assert_rules(self, said: Said) -> None:
        """짧은 규칙이 한 번, 끝까지 나왔고 도구나 응답을 막지 않았는지 본다."""
        self.assertTrue(said.context.startswith("boundary-check: "))
        self.assertEqual(said.context.count(RULES_END), 1)
        self.assertEqual((said.refusal, said.stop_reason, said.message, said.failures), ("", "", "", []))

    def test_a_session_in_a_project_starts_with_the_rules(self) -> None:
        for directory in ("shop", "shop/app/order/payment"):
            with self.subTest(directory=directory):
                claude = self.session_in(directory)
                said = claude.begin()
                self.assert_rules(said)
                said = claude.use(claude.read(self.file(ORDER)))
                self.assertNotIn(RULES_END, said.context)

    def test_the_rules_name_where_to_find_the_rest(self) -> None:
        text = self.session_in("shop").begin().context
        self.assertTrue(RULES.is_file())
        for part in (str(RULES), "`boundary-check:design`", "`boundary-check:adopt`", "`_structure.toml`", "`_interface.toml`"):
            self.assertIn(part, text)
        for skill in ("design", "adopt"):
            self.assertTrue((PLUGIN / "skills" / skill / "SKILL.md").is_file())
        self.assertNotRegex(text, r"\{[a-z_]+\}")
        self.assertNotIn("<!--", text)

    def test_the_rules_fit_with_room_for_interface_files(self) -> None:
        shown = self.session_in("shop").begin().context.replace(str(RULES), "")  # 길이가 플러그인을 둔 경로에 따라 달라지지 않게 한다
        self.assertLess(len(shown), LIMIT * 4 // 5)

    def test_every_section_it_names_is_in_the_rules(self) -> None:
        sections = set(re.findall(r"^#+ (\d+(?:\.\d+)?)[. ]", RULES.read_text(encoding="utf-8"), re.MULTILINE))
        named = set(re.findall(r"\b\d\.\d\b", SHORT_RULES))
        self.assertTrue(named)
        self.assertLessEqual(named, sections)

    def test_a_session_outside_every_project_gets_them_with_the_first_file(self) -> None:
        claude = self.session_in("elsewhere")
        self.assertEqual(claude.begin(), Said())
        self.assertEqual(claude.use(claude.shell("ls")), Said())
        said = claude.use(claude.read(self.file(ORDER)))
        self.assert_rules(said)
        self.assert_says(said.context, "interfaces", "app/order/_interface.toml")
        said = claude.use(claude.read(self.file("app/user/user_profile.py")))
        self.assertNotIn(RULES_END, said.context)

    def test_a_session_above_the_projects_gets_them_with_the_first_file(self) -> None:
        claude = self.session_in(".")
        self.assertEqual(claude.begin(), Said())
        self.assert_rules(claude.use(claude.shell(f"cat shop/{ORDER}")))

    def test_a_first_file_written_without_reading_brings_them_with_the_refusal(self) -> None:
        claude = self.session_in("elsewhere")
        claude.begin()
        said = claude.use(claude.write(self.file("app/order/coupon.py"), ""))
        self.assertEqual((RULES_END in said.refusal, RULES_END in said.context), (True, False))
        said = claude.use(claude.write(self.file("app/order/coupon.py"), ""))
        self.assertEqual((said.refusal, RULES_END in said.context), ("", False))

    def test_a_file_of_no_boundary_does_not_bring_them(self) -> None:
        claude = self.session_in("elsewhere")
        self.assertEqual(claude.use(claude.read(self.file("README.md"))), Said())

    def test_a_top_boundary_without_an_interface_file_still_brings_them(self) -> None:
        self.file("app/_interface.toml").unlink()
        claude = self.session_in("elsewhere")
        self.assert_rules(claude.use(claude.read(self.file("app/app_main.py"))))

    def test_they_come_again_after_a_compaction_but_not_when_a_session_is_resumed(self) -> None:
        claude = self.session_in("shop")
        self.assert_rules(claude.begin("startup"))
        self.assertEqual(claude.begin("resume"), Said())
        self.assert_rules(claude.begin("compact"))
        self.assert_rules(claude.begin("clear"))
        self.assert_rules(claude.begin("compact", agent="a1"))
        self.assert_rules(self.session_in("shop").begin("fork"))

    def test_a_session_of_an_agent_that_cannot_edit_does_not_get_them(self) -> None:
        self.assertEqual(self.session_in("shop").begin(agent_type="Plan"), Said())
        self.assert_rules(self.session_in("shop").begin(agent_type="general-purpose"))

    def test_a_session_in_a_draft_does_not_get_them(self) -> None:
        draft = Shop(self.held / "boundary-check-draft/shop")
        claude = self.session_in("boundary-check-draft/shop")
        self.assertEqual(claude.begin(), Said())
        self.assertEqual(claude.use(claude.read(draft.directory / ORDER)), Said())


if __name__ == "__main__":
    unittest.main()
