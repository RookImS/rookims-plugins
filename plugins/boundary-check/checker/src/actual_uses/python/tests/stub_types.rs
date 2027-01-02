//! 타입만 따로 적은 파일(`.pyi`)에 적은 것을 그 모듈의 것으로 보는지(규칙 3.4절).

use crate::actual_uses::python::tests::support::{exposed_by, found};

const PAY: &str = "app/order/pay.py";
const MONEY: &str = "app/order/money.py";

#[test]
fn types_written_beside_the_code_are_shown_by_the_code() {
    let code =
        "from app.order import money as m\n\n\ndef f(a): raise m.NotEnough\nclass A:\n    def g(self): return 1\n";
    let stub = "from app.order.money import Money\nclass B: ...\ndef f(a: Money) -> B: ...\nclass A(Money):\n    def g(self) -> Money: ...\n    def h(self) -> Money: ...\nC: Money\n";
    let money = "class Money: ...\nclass NotEnough(Exception): ...\n";
    let list = found(&[
        (MONEY, money),
        (PAY, code),
        ("app/order/pay.pyi", stub),
        ("app/only.py", ""),
        ("app/order/only.pyi", "from app.order.money import Money\nA: Money\n"),
    ]);
    let expected = [
        "1 C -> MONEY",
        "4 f -> MONEY",
        "4 f -> MONEY raised",
        "4 f -> PAY",
        "5 A -> MONEY",
        "5 A.h -> MONEY",
        "6 A.g -> MONEY",
    ];
    assert_eq!(exposed_by(&list, PAY), expected.map(|one| one.replace("MONEY", MONEY).replace("PAY", PAY)));
    assert_eq!(exposed_by(&list, "app/order/pay.pyi"), Vec::<String>::new());
    assert_eq!(exposed_by(&list, "app/order/only.pyi"), [format!("2 A -> {MONEY}")]);
}

#[test]
fn types_written_beside_the_code_are_read_from_other_files() {
    let code = "class _Fast: ...\ndef count(): return _Fast()\ndef build(): return 1\ndef only(): return _Fast()\n";
    let stub = "class Fast: ...\ndef count() -> int: ...\ndef build() -> Fast: ...\n";
    let user = "from app.order.money import build, count, only\ndef f(): return count()\ndef g(): return build()\ndef h(): return only()\n";
    let list = found(&[(MONEY, code), ("app/order/money.pyi", stub), (PAY, user)]);
    assert_eq!(exposed_by(&list, PAY), [format!("3 g -> {MONEY}"), format!("4 h -> {MONEY} (hidden)")]);
}
