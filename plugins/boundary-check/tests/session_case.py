"""세션 테스트가 함께 쓰는 준비와 확인."""

from __future__ import annotations

import json
import tempfile
import time
import unittest
from pathlib import Path
from typing import Optional

from claude_code import ClaudeCode, Said
from plugin import PLUGIN
from shop import Shop

TEXTS: dict[str, str] = json.loads((PLUGIN / "hooks/notices/texts.json").read_text(encoding="utf-8"))
SHORT_RULES: str = (PLUGIN / "hooks/notices/short-rules.md").read_text(encoding="utf-8")
RULES_END: str = SHORT_RULES.rstrip().rsplit("\n", 1)[1]  # 짧은 규칙의 마지막 줄. 이것이 있으면 끝까지 나온 것이다
ORDER = "app/order/order_service.py"
FEE = "from app.order.payment.fee_calculator import calc_fee"  # order_service가 쓰면 payment의 비공개 파일을 쓰는 것이다
DISCOUNT = "from app.order.payment.fee_calculator import calc_discount"
HASH = "from app.user.password_hash import hash_password"


class SessionCase(unittest.TestCase):
    """프로젝트 하나와 세션 하나를 준비한다."""

    def setUp(self) -> None:
        held = tempfile.TemporaryDirectory()
        self.addCleanup(held.cleanup)
        self.held = Path(held.name).resolve()
        self.shop = Shop(self.held / "shop")
        self.claude = ClaudeCode(self.shop.directory, self.held)

    def file(self, name: str) -> Path:
        return self.shop.directory / name

    def add_line(self, line: str, file: str = ORDER, *, shop: Optional[Shop] = None,
                 claude: Optional[ClaudeCode] = None, agent: str = "") -> Said:
        """Claude가 Edit으로 file의 맨 앞에 line을 더한다."""
        shop, claude = shop or self.shop, claude or self.claude
        first = shop.read(file).split("\n", 1)[0]
        return claude.use(claude.edit(shop.directory / file, first, f"{line}\n{first}"), agent=agent)

    def wait_until_commits_are_in_the_past(self) -> None:
        """git은 커밋한 때를 초까지만 적으므로, 다음 초가 되어야 앞서 커밋한 것인지 알 수 있다."""
        time.sleep(1.01 - time.time() % 1)

    def assert_says(self, text: str, heading: str, *parts: str) -> None:
        """text에 texts.json의 heading으로 시작하는 부분이 있고, 그 뒤에 parts가 모두 나오는지 본다."""
        start = TEXTS[heading].split("{", 1)[0]
        self.assertIn(start, text)
        for part in parts:
            self.assertIn(part, text[text.index(start):])

    def assert_silent(self, said: Said) -> None:
        self.assertEqual(said, Said())

    def assert_only_asks(self, said: Said) -> None:
        """남은 위반 없이 다섯 가지만 묻고 멈췄는지 본다."""
        self.assert_says(said.stop_reason, "questions")
        self.assert_does_not_say(said.stop_reason, "left")
        self.assertEqual((said.context, said.message, said.failures), ("", "", []))

    def assert_does_not_say(self, text: str, heading: str) -> None:
        self.assertNotIn(TEXTS[heading].split("{", 1)[0], text)
