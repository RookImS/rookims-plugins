"""사용자가 승인하기 전의 구조는 정해 둔 이름의 디렉터리에 만든다. 거기에서는 훅이 아무것도 하지 않는지 확인한다.

무엇을 언제 검사하고 고칠지는 스킬이 단계마다 정하므로, 훅이 끼어들면 스킬과 다른 일을 시키게 된다.
"""

from __future__ import annotations

import unittest

from plugin import PLUGIN
from session_case import FEE, ORDER, SessionCase
from shop import Shop

DRAFTS = "boundary-check-draft"
COUPON = "app/coupon/_interface.toml"


class DraftTest(SessionCase):
    def setUp(self) -> None:
        super().setUp()
        self.draft = Shop(self.held / DRAFTS / "shop")

    def test_both_skills_make_drafts_in_a_directory_of_that_name(self) -> None:
        for skill in ("design", "adopt"):
            for name in ("SKILL.md", "SKILL.ko.md"):
                self.assertIn(f"`{DRAFTS}/`", (PLUGIN / "skills" / skill / name).read_text(encoding="utf-8"))

    def test_nothing_is_said_about_a_draft(self) -> None:
        directory = self.draft.directory
        for call in (self.claude.write(directory / COUPON, 'role = "takes a coupon"\n[public]\n"gone.py" = "x"\n'),
                     self.claude.edit(directory / ORDER, "from app", f"{FEE}\nfrom app"),
                     self.claude.shell(f"cd {directory} && echo '{FEE}' >> {directory}/app/app_main.py")):
            with self.subTest(tool=call.tool_name, given=call.tool_input):
                self.assert_silent(self.claude.use(call))
        for _ in range(2):  # 승인을 요청하는 응답을 멈추지 않고, 위반이 남았다고 사용자에게 알리지도 않는다
            self.assert_silent(self.claude.finish())

    def test_a_directory_whose_name_only_contains_the_name_holds_no_drafts(self) -> None:
        self.add_line("import os", shop=Shop(self.held / f"{DRAFTS}s/shop"))
        self.assert_only_asks(self.claude.finish())


if __name__ == "__main__":
    unittest.main()
