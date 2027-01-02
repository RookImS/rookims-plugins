"""사용자가 승인하기 전의 구조는 정해 둔 이름의 디렉터리에 만든다. 거기에서는 훅이 아무것도 하지 않는지 확인한다.

무엇을 언제 검사하고 고칠지는 스킬이 단계마다 정하므로, 훅이 끼어들면 스킬과 다른 일을 시키게 된다.
"""

from __future__ import annotations

import unittest

from claude_code import ClaudeCode
from plugin import PLUGIN
from session_case import FEE, ORDER, SessionCase
from shop import FILES, Shop

DRAFTS = "boundary-check-draft"
APP = "app/_interface.toml"
COUPON = "app/coupon/_interface.toml"
COUPON_TEXT = 'role = "takes a coupon"\n[public]\n"coupon.py" = "x"\n'
TAKE = "def take() -> None:\n    pass\n"


class DraftTest(SessionCase):
    """무엇을 읽어야 하는지 아직 모르는 Claude가 초안을 만든다."""

    def setUp(self) -> None:
        super().setUp()
        self.draft = Shop(self.held / DRAFTS / "shop")
        self.claude = ClaudeCode(self.shop.directory, self.held, reads_first=False)
        self.claude.begin()

    def test_both_skills_make_drafts_in_a_directory_of_that_name(self) -> None:
        for skill in ("design", "adopt"):
            for name in ("SKILL.md", "SKILL.ko.md"):
                self.assertIn(f"`{DRAFTS}/`", (PLUGIN / "skills" / skill / name).read_text(encoding="utf-8"))

    def test_nothing_is_said_about_a_draft(self) -> None:
        settings = "boundary-check.toml"
        self.draft.write(settings, f'{self.draft.read(settings)}[do_not_edit]\n"app/user/generated/" = "made from schema.json"\n')
        directory = self.draft.directory
        generated = directory / "app/user/generated/schema.py"
        for call in (self.claude.read(directory / ORDER),
                     self.claude.write(directory / COUPON, COUPON_TEXT.replace("coupon.py", "gone.py")),
                     self.claude.edit(directory / ORDER, "from app", f"{FEE}\nfrom app"),
                     self.claude.write(generated, "MEMBER = 1\n"),
                     self.claude.shell(f"cd {directory} && echo 'AGE = 2' >> {generated} && echo '{FEE}' >> {directory}/app/app_main.py")):
            with self.subTest(tool=call.tool_name, given=call.tool_input):
                self.assert_silent(self.claude.use(call))
        for _ in range(2):  # 승인을 요청하는 응답을 멈추지 않고, 위반이 남았다고 사용자에게 알리지도 않는다
            self.assert_silent(self.claude.finish())

    def test_what_was_written_in_a_draft_is_known_after_the_approval(self) -> None:
        self.claude.use(self.claude.read(self.file("app/app_main.py")))
        self.claude.use(self.claude.write(self.draft.directory / COUPON, COUPON_TEXT),
                        self.claude.write(self.draft.directory / "app/coupon/coupon.py", TAKE))
        self.claude.send()
        self.claude.use(self.claude.shell(f"mkdir app/coupon && cp {self.draft.directory / COUPON} {COUPON}"))
        said = self.claude.use(self.claude.write(self.file("app/coupon/coupon.py"), TAKE))
        self.assertEqual((said.refusal, "takes a coupon" in said.context), ("", False))
        self.assertIn("app/coupon/coupon.py", self.claude.finish().stop_reason)  # 프로젝트에 적은 것은 다른 파일과 같다

    def test_what_an_approved_draft_did_not_hold_has_to_be_read(self) -> None:
        self.claude.use(self.claude.write(self.draft.directory / COUPON, COUPON_TEXT))
        self.assertIn(self.shop.read(APP).rstrip(), self.claude.use(self.claude.write(self.file(COUPON), COUPON_TEXT)).refusal)

    def test_a_directory_whose_name_only_contains_the_name_holds_no_drafts(self) -> None:
        other = Shop(self.held / f"{DRAFTS}s/shop")
        said = self.claude.use(self.claude.read(other.directory / ORDER))
        for name in ("app/order/_interface.toml", APP):
            self.assertIn(FILES[name].strip(), said.context)
        self.add_line("import os", shop=other)
        self.assert_only_asks(self.claude.finish())


if __name__ == "__main__":
    unittest.main()
