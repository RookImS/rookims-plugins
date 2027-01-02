"""훅을 시험할 프로젝트. 규칙 문서 2.1절의 구조를 Python으로 만든 것이고, 규칙을 모두 지킨 상태로 시작한다."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

from plugin import COMMAND

FILES: dict[str, str] = {
    "boundary-check.toml": """
top = "app"
[belongs_to]
"tests/order/" = "app/order"
"tests/events/" = "app"
[tests]
"tests/" = "automatic tests"
[hidden_relation_tests]
"tests/events/" = "compares both sides of an event"
[experiments]
"lab/" = "not adopted yet"
""",
    "app/_interface.toml": """
role = "runs the shop"
[public.entry_points]
"app_main.py" = "the shell starts it"
[relations]
"* -> logging" = "every boundary writes logs"
"order -> user" = "an order reads the member"
""",
    "app/app_main.py": """
from app.logging.logger import log
from app.order.order_service import place_order


def main() -> None:
    log("start")
    place_order(1)
""",
    "app/logging/_interface.toml": """
role = "writes logs"
[public]
"logger.py" = "writes one line"
""",
    "app/logging/logger.py": """
def log(text: str) -> None:
    print(text)
""",
    "app/user/_interface.toml": """
role = "keeps the members"
hides = "how passwords are stored"
[public]
"user_profile.py" = "finds a member"
""",
    "app/user/user_profile.py": """
def find(member: int) -> str:
    return str(member)
""",
    "app/user/password_hash.py": """
def hash_password(text: str) -> str:
    return text
""",
    "app/order/_interface.toml": """
role = "takes an order through payment, shipping and refund"
hides = "the order of the steps"
[public]
"order_service.py" = "places an order"
[republished]
"payment/payment_result.py" = "order_service returns this type"
[relations]
"refund -> payment" = "a refund cancels the payment"
[owned_state]
"table: orders" = "the orders"
""",
    "app/order/order_service.py": """
from app.order.payment.payment_result import PaymentResult
from app.order.payment.payment_service import pay
from app.order.validators.amount_validator import validate
from app.user.user_profile import find

INSERT = "INSERT INTO orders VALUES (?)"


def place_order(amount: int) -> PaymentResult:
    validate(amount)
    find(amount)
    return pay(amount)
""",
    "app/order/validators/amount_validator.py": """
def validate(amount: int) -> None:
    assert amount
""",
    "app/order/payment/_interface.toml": """
role = "charges and cancels payments"
hides = "how the fee is calculated"
[public]
"payment_service.py" = "charges the amount and the fee"
"payment_cancel.py" = "cancels a payment"
"payment_result.py" = "the result of a payment"
""",
    "app/order/payment/payment_service.py": """
from app.order.payment.fee_calculator import calc_fee
from app.order.payment.gateway.gateway_client import send
from app.order.payment.payment_result import PaymentResult


def pay(amount: int) -> PaymentResult:
    send(amount + calc_fee(amount))
    return PaymentResult(amount)
""",
    "app/order/payment/payment_cancel.py": """
def cancel(payment: int) -> None:
    print(payment)
""",
    "app/order/payment/payment_result.py": """
class PaymentResult:
    def __init__(self, amount: int) -> None:
        self.amount: int = amount
""",
    "app/order/payment/fee_calculator.py": """
class Fee:
    pass


def calc_fee(amount: int) -> int:
    return amount // 100


def calc_discount(amount: int) -> int:
    return amount // 10
""",
    "app/order/payment/gateway/_interface.toml": """
role = "talks to the payment company"
hides = "which company it is"
[public]
"gateway_client.py" = "sends a payment"
[private_libraries]
acme_pay = "the library of the company"
""",
    "app/order/payment/gateway/gateway_client.py": """
import acme_pay


def send(amount: int) -> None:
    acme_pay.send(amount)
""",
    "app/order/payment/gateway/retry_policy.py": """
def attempts() -> int:
    return 3
""",
    "app/order/refund/_interface.toml": """
role = "refunds an order"
hides = "how the amount is calculated"
[public]
"refund_service.py" = "refunds an order"
""",
    "app/order/refund/refund_service.py": """
from app.order.payment.payment_cancel import cancel
from app.order.refund.refund_calculator import amount_of


def refund(order: int) -> None:
    cancel(amount_of(order))
""",
    "app/order/refund/refund_calculator.py": """
def amount_of(order: int) -> int:
    return order
""",
    "app/order/shipping/_interface.toml": """
role = "ships an order"
hides = "how an address is read"
[public]
"shipping_service.py" = "ships an order"
""",
    "app/order/shipping/shipping_service.py": """
from app.order.shipping.address_parser import parse


def ship(address: str) -> None:
    parse(address)
""",
    "app/order/shipping/address_parser.py": """
def parse(text: str) -> str:
    return text
""",
    "lab/new_order.py": """
def draft() -> None:
    pass
""",
    "tests/order/samples.py": """
def sample_order() -> int:
    return 1
""",
    "tests/order/test_order.py": """
from app.order.order_service import place_order
from tests.order.samples import sample_order


def test_place() -> None:
    assert place_order(sample_order())
""",
    "tests/events/test_events.py": """
from app.user.password_hash import hash_password


def test_hash() -> None:
    assert hash_password("a")
""",
    "README.md": "A shop.\n",
    "requirements.txt": "acme_pay\n",
}


class Shop:
    """directory에 만든 프로젝트 하나."""

    def __init__(self, directory: Path, *, repository: bool = True) -> None:
        self.directory: Path = directory
        for name, text in FILES.items():
            self.write(name, text.lstrip("\n"))
        self.record()
        if repository:
            self.git("init", "--quiet")
            self.commit()

    def write(self, name: str, text: str) -> None:
        path = self.directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def read(self, name: str) -> str:
        return (self.directory / name).read_text(encoding="utf-8")

    def replace(self, name: str, old: str, new: str) -> None:
        text = self.read(name)
        assert old in text, f"{old!r} is not in {name}"
        self.write(name, text.replace(old, new))

    def add(self, name: str, line: str) -> None:
        """파일의 맨 앞에 line을 더한다."""
        self.write(name, f"{line}\n{self.read(name)}")

    def record(self) -> None:
        """구조 기록을 다시 만든다."""
        subprocess.run([str(COMMAND), "--project", str(self.directory), "record", "--write"], check=True,
                       capture_output=True)

    def git(self, *arguments: str) -> None:
        environment = {**os.environ, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1"}
        named = ("-c", "user.name=Test", "-c", "user.email=test@example.com")
        subprocess.run(["git", *named, *arguments], cwd=self.directory, env=environment, check=True,
                       capture_output=True)

    def commit(self) -> None:
        self.git("add", "--all")
        self.git("commit", "--quiet", "--message", "change")
