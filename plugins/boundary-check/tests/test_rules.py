"""기준 문서(docs/who-checks.ko.md)에서 검사기가 찾는 행마다, 규칙을 지킨 변경은 조용히 넘어가고 어긴 변경은 알려지는지 확인한다.

행마다 지키는 변경 하나와 어기는 변경을 둔다. 한 세션에서 지키는 변경을 먼저 하고 이어서 어기는 변경을 한다.
"""

from __future__ import annotations

import re
import tempfile
import unittest
from dataclasses import dataclass
from pathlib import Path
from typing import Literal, Optional

from claude_code import Call, ClaudeCode
from plugin import COMMAND
from session_case import DISCOUNT, FEE, HASH, ORDER, TEXTS, SessionCase
from shop import FILES, Shop

SETTINGS = "boundary-check.toml"
APP = "app/_interface.toml"
IN_ORDER = "app/order/_interface.toml"
PAYMENT = "app/order/payment/payment_service.py"
SHIPPING = "app/order/shipping/shipping_service.py"
REGENERATE = f"'{COMMAND}' record --write"


@dataclass(frozen=True)
class Edit:
    """파일 하나에서 바꿀 것. old가 없으면 new를 담은 파일을 새로 만든다."""

    file: str
    old: Optional[str]
    new: str


@dataclass(frozen=True)
class Row:
    """기준 문서의 행 하나."""

    rule: str
    keeps: list[Edit]
    breaks: list[Edit]
    code: str  # 정규 표현식
    kind: Literal["violation", "unjudged", "notice"] = "violation"
    regenerates: bool = False  # 지키는 변경 뒤에 구조 기록을 다시 만드는지


def first_line(file: str, line: str) -> Edit:
    """file의 맨 앞에 line을 더한다."""
    first = FILES[file].lstrip("\n").split("\n", 1)[0]
    return Edit(file, first, f"{line}\n{first}")


LISTED = f"""[[violations]]
user = "{ORDER}"
used = "app/order/payment/fee_calculator.py"
reason = "the payment does not offer the fee yet"
fix_when = "the payment changes"

[experiments]"""

ROWS = [
    # 막음 - 형식과 기록 확인
    Row("2.2 the form of an interface file",
        [Edit(IN_ORDER, '"places an order"', '"places and finds orders"')],
        [Edit(IN_ORDER, "hides = ", "hide = ")], "key_unknown"),
    Row("3.2 the form of a relation",
        [Edit(IN_ORDER, '"refund -> payment"', '"refund/** -> payment"')],
        [Edit(IN_ORDER, '"refund/** -> payment"', '"refund > payment"')], "relation_invalid"),
    Row("8 both sides of a hidden relation",
        [Edit(IN_ORDER, "[relations]", '[hidden_relations]\n"shipping <-> payment" = "the deploy order"\n[relations]')],
        [Edit(IN_ORDER, '"shipping <-> payment"', '"shipping <-> billing"')], "boundary_unknown"),
    Row("3.3 what is republished",
        [Edit(IN_ORDER, "[republished]", '[republished]\n"payment/payment_cancel.py" = "others cancel too"')],
        [Edit(IN_ORDER, '"payment/payment_cancel.py"', '"payment/fee_calculator.py"')], "republished_not_exposed"),
    Row("2.4 the settings",
        [Edit(SETTINGS, "[belongs_to]", '[belongs_to]\n"lab/new_order.py" = "app"')],
        [Edit(SETTINGS, '"lab/new_order.py"', '"lab/gone.py"')], "path_missing"),
    Row("2.2, 5.2 listed files exist",
        [Edit(IN_ORDER, "[republished]", '[public.planned]\n"order_history.py" = "past orders"\n[republished]')],
        [Edit(IN_ORDER, "[public.planned]", "[public.contracts]")], "file_missing"),
    Row("2.3 the structure record",
        [Edit(IN_ORDER, '"takes an order through payment, shipping and refund"', '"takes orders"')],
        [Edit(IN_ORDER, '"takes orders"', '"takes every order"')], "record_stale", regenerates=True),
    Row("2.3, 3.6 one owner",
        [Edit("app/user/_interface.toml", "[public]", '[owned_state]\n"table: orders_old" = "x"\n[public]'),
         first_line("app/user/user_profile.py", 'OLD = "SELECT * FROM orders_old"')],
        [Edit("app/user/_interface.toml", '"table: orders_old"', '"table: orders"')], "owned_twice", regenerates=True),
    # 막음 - 사용 확인
    Row("3.1 a file of a boundary above",
        [first_line(SHIPPING, "from app.logging.logger import log")],
        [first_line(SHIPPING, "from app.order.order_service import place_order")], "uses_above"),
    Row("3.1 a private file",
        [first_line(ORDER, "from app.order.payment.payment_cancel import cancel")],
        [first_line(ORDER, FEE)], "not_published"),
    Row("3.1 a file two levels below",
        [first_line("app/app_main.py", "from app.order.payment.payment_result import PaymentResult")],
        [first_line("app/app_main.py", "from app.order.payment.payment_cancel import cancel")], "not_republished"),
    Row("3.2 a sibling without a relation",
        [first_line("app/order/refund/refund_service.py", "from app.order.payment.payment_result import PaymentResult")],
        [first_line(SHIPPING, "from app.order.payment.payment_cancel import cancel")], "not_declared"),
    Row("3.2 a sibling no relation can open",
        [first_line("app/user/user_profile.py", "from app.logging.logger import log")],
        [first_line("app/user/user_profile.py", "from app.order.order_service import place_order")], "not_declarable"),
    Row("3.1 a hidden name of a public file",
        [first_line("app/user/user_profile.py", "def _load() -> None: ...")],
        [first_line(ORDER, "from app.user.user_profile import _load")], "hidden_name_used"),
    Row("3.6 a private library",
        [first_line("app/order/payment/gateway/retry_policy.py", "import acme_pay")],
        [first_line(PAYMENT, "import acme_pay")], "private_library_used"),
    Row("3.7 code that uses a test",
        [first_line("tests/order/test_order.py", "from tests.order import samples")],
        [first_line(ORDER, "from tests.order.samples import sample_order")], "uses_test"),
    Row("3.7 code that uses an experiment",
        [first_line("lab/new_order.py", FEE)],
        [first_line(ORDER, "from lab.new_order import draft")], "uses_experiment"),
    Row("3.7 what a test uses",
        [first_line("tests/events/test_events.py", FEE)],
        [first_line("tests/order/test_order.py", HASH)], "test_uses_private"),
    Row("9.2 a listed violation",
        [first_line(ORDER, FEE), Edit(SETTINGS, "[experiments]", LISTED)],
        [first_line("app/order/validators/amount_validator.py", FEE)], "not_published"),
    Row("3.4 an exposed type",
        [first_line(PAYMENT, "def last() -> PaymentResult: ...")],
        [first_line(PAYMENT, "from app.order.payment.fee_calculator import Fee\ndef fee() -> Fee: ...")],
        "type_not_usable"),
    Row("3.4 an exposed value without a type",
        [first_line(PAYMENT, "def totals() -> dict[str, int]: ...")],
        [first_line(PAYMENT, "def options() -> dict: ...")], "untyped_exposed"),
    Row("3.6 an exposed type of a private library",
        [first_line("app/order/payment/gateway/retry_policy.py", "import acme_pay\ndef one() -> acme_pay.Bank: ...")],
        [Edit("app/order/payment/gateway/gateway_client.py", "def send(amount: int) -> None:",
              "def send(amount: int) -> acme_pay.Bank:")], "private_library_exposed"),
    # 막음 - 순환 확인
    Row("3.5 a cycle of relations",
        [Edit(IN_ORDER, "[relations]", '[relations]\n"shipping -> payment" = "pays on delivery"')],
        [Edit(IN_ORDER, '"refund -> payment"', '"refund -> payment" = "r"\n"payment -> shipping"')], "cycle"),
    Row("3.5, 9.2 a cycle of listed violations",
        [first_line(ORDER, FEE), Edit(SETTINGS, "[experiments]", LISTED)],
        [first_line("app/user/user_profile.py", "from app.order.order_service import place_order"),
         Edit(SETTINGS, "[experiments]", LISTED.replace(ORDER, "app/user/user_profile.py").replace(
             "app/order/payment/fee_calculator.py", ORDER))], "listed_violation_cycle"),
    # 보고 - 어긋나거나 남은 것
    Row("9.2 a listed violation that is gone",
        [first_line(ORDER, FEE), Edit(SETTINGS, "[experiments]", LISTED)],
        [Edit(ORDER, FEE + "\n", "")], "listed_violation_gone", "notice"),
    # 판단
    Row("2.2 a planned file that exists",
        [Edit(IN_ORDER, "[republished]", '[public.planned]\n"order_history.py" = "past orders"\n[republished]')],
        [Edit("app/order/order_history.py", None, "def past() -> None: ...\n")], "planned_file_exists", "notice"),
    Row("3, 10 a use that the code does not tell",
        [first_line(ORDER, "import importlib")],
        [first_line(ORDER, "import importlib\nimportlib.import_module(input())")], "unresolved", "unjudged"),
    Row("3, 10 a file that is only named",
        [first_line(ORDER, 'CANCEL = "app.order.payment.payment_cancel"')],
        [first_line(ORDER, 'HASH = "app.user.password_hash"')], "named_file_not_usable", "unjudged"),
    Row("3, 10 a file the checker does not read",
        [Edit("app/order/notes.py", None, "")],
        # 검사기가 파일마다 알리는지, 여럿을 모아 알리는지는 훅과 상관없다.
        [Edit("app/order/page.ts", None, "export {}\n")], "files?_not_read", "unjudged"),
    Row("3.4 an error that a function raises",
        [first_line(PAYMENT, "def refuse() -> None:\n    raise ValueError()")],
        [Edit("app/order/payment/errors.py", None, "class Refused(Exception): ...\n"),
         first_line(PAYMENT, "from app.order.payment.errors import Refused\ndef stop() -> None:\n    raise Refused()")],
        "raised_type_not_usable", "unjudged"),
    Row("3.6 a state named elsewhere",
        [first_line("app/order/validators/amount_validator.py", 'FIND = "SELECT * FROM orders"')],
        [first_line(PAYMENT, 'FIND = "SELECT * FROM orders"')], "state_named_elsewhere", "unjudged"),
    Row("3.6 a state that no code names",
        [Edit("README.md", FILES["README.md"], "Another shop.\n")],
        [Edit(ORDER, "INSERT INTO orders VALUES", "INSERT INTO bills VALUES")], "state_not_found", "notice"),
]


class RowsTest(unittest.TestCase):
    def test_every_row(self) -> None:
        for row in ROWS:
            with self.subTest(rule=row.rule), tempfile.TemporaryDirectory() as held:
                place = Path(held).resolve()
                shop = Shop(place / "shop")
                claude = ClaudeCode(shop.directory, place)
                kept = claude.use(*self.calls(claude, shop, row.keeps),
                                  *[claude.shell(REGENERATE)] * row.regenerates)
                self.assertEqual((kept.context, kept.failures), ("", []))
                heading = {"violation": "new_violations", "unjudged": "new_unjudged", "notice": "new_notices"}[row.kind]
                broken = claude.use(*self.calls(claude, shop, row.breaks))
                self.assertIn(TEXTS[heading].split("`", 1)[0], broken.context)
                code = rf"  {row.code} \(rule "
                self.assertRegex(broken.context, code)
                # 위반만 응답을 멈추는 까닭이 된다. 나머지는 알린 것으로 끝난다.
                left = TEXTS["left"].split("{", 1)[0]
                reason = claude.finish().stop_reason
                self.assertEqual(left in reason, row.kind == "violation")
                self.assertEqual(re.search(code, reason) is not None, row.kind == "violation")

    def calls(self, claude: ClaudeCode, shop: Shop, edits: list[Edit]) -> list[Call]:
        return [claude.write(shop.directory / edit.file, edit.new) if edit.old is None
                else claude.edit(shop.directory / edit.file, edit.old, edit.new) for edit in edits]


class OtherRowsTest(SessionCase):
    def test_a_file_that_rust_code_includes_by_its_path(self) -> None:
        crate = self.held / "crate"
        files = {
            SETTINGS: 'top = "src"\n',
            "Cargo.toml": '[package]\nname = "shop"\nversion = "0.1.0"\nedition = "2024"\n',
            "src/_interface.toml": 'role = "r"\n[public.entry_points]\n"main.rs" = "the shell"\n',
            "src/main.rs": "mod user;\nfn main() { user::profile::find(); }\n",
            "src/hello.txt": "hello\n",
            "src/user/_interface.toml": 'role = "u"\n[public]\n"profile.rs" = "finds a member"\n',
            "src/user/mod.rs": "pub mod profile;\n",
            "src/user/profile.rs": "pub fn find() {}\n",
            "src/user/secret.txt": "secret\n",
        }
        for name, text in files.items():
            path = crate / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        claude = ClaudeCode(crate, self.held)
        claude.use(claude.shell(REGENERATE))
        main = crate / "src/main.rs"
        self.assert_silent(claude.use(claude.edit(main, "mod user;", 'mod user;\nconst HELLO: &str = include_str!("hello.txt");')))
        said = claude.use(claude.edit(main, "mod user;", 'mod user;\nconst KEY: &str = include_str!("user/secret.txt");'))
        self.assert_says(said.context, "new_violations", "src/main.rs:2", "not_published", "src/user/secret.txt")

    def test_a_listed_violation_cannot_grow_to_another_file(self) -> None:
        self.claude.use(self.claude.edit(self.file(SETTINGS), "[experiments]", LISTED))
        self.assert_silent(self.add_line(FEE))
        self.assert_silent(self.add_line(DISCOUNT))  # 같은 파일이 쓰기 시작한 이름은 검사기가 아직 찾지 못한다
        self.assert_says(self.add_line(FEE, "app/order/validators/amount_validator.py").context, "new_violations",
                         "amount_validator.py", "not_published")

    def test_what_claude_has_to_look_for_itself_is_asked_before_the_end(self) -> None:
        self.add_line("import os")
        reason = self.claude.finish().stop_reason
        for rules in ("rule 1.2", "rule 5.3", "rule 4.2", "rule 7.1", "rules 2.5 and 4.2", "rules 3.6 and 8"):
            self.assertIn(f"({rules})", reason)
        self.assert_says(reason, "answer", "what you compared by running it", "steps before a release")


if __name__ == "__main__":
    unittest.main()
