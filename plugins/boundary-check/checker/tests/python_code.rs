//! Python으로 만든 프로젝트를 실행 파일로 검사해, 규칙을 지키는 코드는 통과하고 어기는 코드는 걸리는지 본다. 구조는 규칙 문서
//! 2.1절의 예시를 따르고, 거기에 3.7절에서 따로 다루는 코드를 더했다.

use support::run;
use support::sample_project::SampleProject;

mod support;

const SETTINGS: &str = r#"
top = "app"
[belongs_to]
"tests/payment/" = "app/order/payment"
"tests/events/" = "app"
[tests]
"tests/" = "pytest"
[hidden_relation_tests]
"tests/events/" = "compares both sides of the event"
[experiments]
"app/lab/" = "not adopted yet"
"#;

const INTERFACES: [(&str, &str); 8] = [
    (
        "app",
        "[public.entry_points]\n'app_main.py' = 'the server starts it'\n[relations]\n'* -> logging' = 'r'\n'order -> user' = 'r'",
    ),
    ("app/logging", "[public]\n'logger.py' = 'd'"),
    ("app/user", "[public]\n'user_profile.py' = 'd'"),
    (
        "app/order",
        "[public]\n'order_service.py' = 'd'\n[republished]\n'payment/payment_result.py' = 'r'\n\
         [relations]\n'refund -> payment' = 'r'\n[owned_state]\n'table: orders' = 'd'",
    ),
    ("app/order/payment", "[public]\n'payment_service.py' = 'd'\n'payment_cancel.py' = 'd'\n'payment_result.py' = 'd'"),
    ("app/order/payment/gateway", "[public]\n'gateway_client.py' = 'd'\n[private_libraries]\nacme-pay = 'd'"),
    ("app/order/refund", "[public]\n'refund_service.py' = 'd'"),
    ("app/order/shipping", "[public]\n'shipping_service.py' = 'd'"),
];

/// 규칙을 지키는 코드. 3.1절의 표에 있는 사용과, 정리용 폴더, `*`로 연 관계, 전용 라이브러리, 테스트와 실험용 코드의 사용이 있다.
const CODE: [(&str, &str); 22] = [
    ("requirements.txt", "acme-pay\npytest\n"),
    (
        "app/app_main.py",
        "from app.logging.logger import log\nfrom app.order.order_service import place_order\n\
         from app.order.payment.payment_result import PaymentResult\n",
    ),
    ("app/logging/logger.py", "import logging\ndef log(text: str) -> None: logging.info(text)\n"),
    (
        "app/user/user_profile.py",
        "from app.user.password_hash import matches\ndef find_user(number: int) -> str: ...\n",
    ),
    ("app/user/password_hash.py", "def matches(one: str, other: str) -> bool: ...\n"),
    (
        "app/order/order_service.py",
        "from app.order.payment.payment_service import pay\nfrom app.order.validators.amount_validator import check_amount\n\
         from app.user.user_profile import find_user\ndef place_order(number: int) -> None: run('SELECT id FROM orders')\n",
    ),
    ("app/order/validators/amount_validator.py", "def check_amount(amount: int) -> None: ...\n"),
    (
        "app/order/payment/payment_service.py",
        "from app.logging.logger import log\nfrom app.order.payment.fee_calculator import calc_fee\n\
         from app.order.payment.gateway.gateway_client import charge\nfrom app.order.payment.payment_result import PaymentResult\n\
         def pay(amount: int) -> PaymentResult: ...\ndef _retry() -> None: ...\n",
    ),
    ("app/order/payment/payment_cancel.py", "def cancel(number: int) -> None: ...\n"),
    ("app/order/payment/payment_result.py", "class PaymentResult: ...\n"),
    ("app/order/payment/fee_calculator.py", "class Fee: ...\ndef calc_fee(amount: int) -> int: ...\n"),
    (
        "app/order/payment/gateway/gateway_client.py",
        "import acme_pay\nfrom .retry_policy import attempts\ndef charge(amount: int) -> None: ...\n",
    ),
    ("app/order/payment/gateway/retry_policy.py", "def attempts() -> int: ...\n"),
    (
        "app/order/refund/refund_service.py",
        "from app.order.payment.payment_cancel import cancel\nfrom app.order.refund.refund_calculator import calc_refund\n\
         def refund() -> None: ...\n",
    ),
    ("app/order/refund/refund_calculator.py", "def calc_refund() -> int: ...\n"),
    ("app/order/shipping/shipping_service.py", "from app.order.shipping.address_parser import parse\n"),
    ("app/order/shipping/address_parser.py", "def parse(text: str) -> str: ...\n"),
    ("app/lab/new_order.py", "from app.order.payment.fee_calculator import calc_fee\ndef draft() -> None: ...\n"),
    ("tests/payment/samples.py", "def sample() -> int: ...\n"),
    (
        "tests/payment/test_payment.py",
        "from app.order.payment.fee_calculator import calc_fee\nfrom app.user.user_profile import find_user\n\
         from tests.payment.samples import sample\n",
    ),
    ("tests/events/test_events.py", "from app.user.password_hash import matches\n"),
    ("scripts/run.py", "import sys\n"),
];

/// 규칙을 지키는 프로젝트. 구조 기록도 만들어 둔다.
fn shop() -> SampleProject {
    let project = SampleProject::new(&CODE);
    project.write("boundary-check.toml", SETTINGS);
    for (boundary, text) in INTERFACES {
        project.write(&format!("{boundary}/_interface.toml"), &format!("role = 'r'\n{text}\n"));
    }
    assert_eq!(run(project.path(), &["record", "--write"], "").0, 0);
    project
}

/// 검사의 종료 코드와, 찾은 것마다 `종류 파일:줄`로 줄인 것.
fn check(project: &SampleProject) -> (i32, Vec<String>) {
    let (code, text) = run(project.path(), &["--format", "json", "check"], "");
    let found: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let short = |one: &serde_json::Value| {
        let line = one["line"].as_u64().map_or_else(String::new, |line| format!(":{line}"));
        format!("{} {}{line}", one["code"].as_str().unwrap(), one["file"].as_str().unwrap())
    };
    (code, found.iter().map(short).collect())
}

/// 규칙을 지키던 `file`의 앞에 `code`를 더했을 때 찾은 것.
fn after_adding(file: &str, code: &str) -> (i32, Vec<String>) {
    let project = shop();
    let before = CODE.iter().find(|(name, _)| *name == file).unwrap().1;
    project.write(file, &format!("{code}\n{before}"));
    check(&project)
}

#[test]
fn code_that_follows_the_rules_passes() {
    assert_eq!(check(&shop()), (0, vec![]));
}

#[test]
fn a_file_that_may_not_be_used_is_found_whatever_the_code_looks_like() {
    let order = "app/order/order_service.py";
    for (code, line) in [
        ("from app.order.payment.fee_calculator import calc_fee", 1),
        ("from .payment.fee_calculator import calc_fee", 1),
        ("import app.order.payment.fee_calculator as fees", 1),
        // 임포트 문에는 공개 파일만 나온다.
        ("from app.order.payment.payment_service import calc_fee", 1),
        ("from app.order.payment import payment_service\npayment_service.calc_fee(1)", 2),
        (
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.order.payment.fee_calculator import calc_fee",
            3,
        ),
        ("import importlib\nimportlib.import_module('app.order.payment.fee_calculator')", 2),
        ("HANDLER = 'app.order.payment.fee_calculator.calc_fee'", 1),
    ] {
        assert_eq!(after_adding(order, code), (1, vec![format!("not_published {order}:{line}")]), "{code}");
    }
}

#[test]
fn each_kind_of_forbidden_use_is_told_apart() {
    let payment = "from app.order.payment.payment_service import pay";
    let order = "from app.order.order_service import place_order";
    for (file, code, expected) in [
        ("app/order/payment/payment_service.py", order, "uses_above"),
        (
            "app/order/order_service.py",
            "from app.order.payment.gateway.gateway_client import charge",
            "not_republished",
        ),
        ("app/order/shipping/shipping_service.py", payment, "not_declared"),
        ("app/user/user_profile.py", order, "not_declarable"),
        (
            "app/order/payment/payment_service.py",
            "from app.order.refund.refund_service import refund",
            "not_declarable",
        ),
        ("app/logging/logger.py", "from app.user.user_profile import find_user", "not_declarable"),
        ("app/order/order_service.py", "from app.order.payment.payment_service import _retry", "hidden_name_used"),
        ("app/order/order_service.py", "import acme_pay", "private_library_used"),
        ("app/order/payment/payment_service.py", "from acme_pay.client import Client", "private_library_used"),
        ("app/order/order_service.py", "from tests.payment.samples import sample", "uses_test"),
        ("app/order/order_service.py", "from app.lab.new_order import draft", "uses_experiment"),
        ("tests/payment/test_payment.py", "from app.lab.new_order import draft", "uses_experiment"),
        ("tests/payment/test_payment.py", "from app.user.password_hash import matches", "test_uses_private"),
    ] {
        assert_eq!(after_adding(file, code), (1, vec![format!("{expected} {file}:1")]), "{file}: {code}");
    }
}

#[test]
fn a_type_shown_by_a_published_file_must_be_usable_too() {
    let service = "app/order/payment/payment_service.py";
    let fee = "from app.order.payment.fee_calculator import Fee\n";
    for (file, code, expected) in [
        (service, format!("{fee}def f() -> list[Fee]: ..."), Some("type_not_usable")),
        (service, format!("{fee}class Paid:\n    fee: 'Fee | None' = None"), Some("type_not_usable")),
        (service, format!("{fee}class Paid:\n    _fee: 'Fee | None' = None"), None),
        (service, "class _Secret: ...\ndef f() -> _Secret: ...".to_owned(), Some("hidden_type_exposed")),
        (service, "def f(rows: dict) -> None: ...".to_owned(), Some("untyped_exposed")),
        (service, "def f(rows: 'Rows') -> None: ...\nRows = dict[str, list]".to_owned(), Some("untyped_exposed")),
        (
            "app/order/payment/gateway/gateway_client.py",
            "def f() -> acme_pay.Client: ...".to_owned(),
            Some("private_library_exposed"),
        ),
        // 공개하지 않은 파일에는 무엇이 드러나도 되고, 프로젝트 안에서 쓰지 않는 진입점도 같다.
        (
            "app/order/payment/gateway/retry_policy.py",
            "import acme_pay\ndef f() -> acme_pay.Client: ...".to_owned(),
            None,
        ),
        ("app/app_main.py", "def handle(body: dict): ...".to_owned(), None),
        // 어긋났는지 알 수 없는 것이다.
        (service, "def f(rows) -> None: ...".to_owned(), Some("type_not_written")),
        (service, format!("{fee}def f() -> None: raise Fee()"), Some("raised_type_not_usable")),
    ] {
        let line = code.lines().count();
        let exit = match expected {
            None => 0,
            Some("type_not_written" | "raised_type_not_usable") => 3,
            Some(_) => 1,
        };
        let expected = expected.map(|kind| format!("{kind} {file}:{line}"));
        assert_eq!(after_adding(file, &code), (exit, Vec::from_iter(expected)), "{code}");
    }
}

#[test]
fn a_relation_opens_a_file_to_the_code_it_names() {
    let users = [
        "app/order/order_service.py",
        "app/order/payment/payment_service.py",
        "app/order/payment/gateway/gateway_client.py",
    ];
    for (relation, opened) in [
        ("order -> user", &[0][..]),
        ("order/payment -> user", &[1]),
        ("order/** -> user", &[0, 1, 2]),
        ("* -> user", &[0, 1, 2]),
    ] {
        let project = shop();
        for user in users {
            let before = CODE.iter().find(|(name, _)| *name == user).unwrap().1;
            project.write(user, &format!("from app.user.user_profile import find_user\n{before}"));
        }
        let interface = INTERFACES[0].1.replace("order -> user", relation);
        project.write("app/_interface.toml", &format!("role = 'r'\n{interface}\n"));
        let closed = users.iter().enumerate().filter(|(index, _)| !opened.contains(index));
        let mut expected: Vec<String> = closed.map(|(_, user)| format!("not_declared {user}:1")).collect();
        expected.sort();
        assert_eq!(check(&project), (i32::from(!expected.is_empty()), expected), "{relation}");
    }
}

#[test]
fn what_cannot_be_judged_is_not_a_pass() {
    for (file, code, expected) in [
        ("app/order/order_service.py", "import importlib\nimportlib.import_module(name)", "unresolved"),
        (
            "app/order/order_service.py",
            "from app.order.payment import payment_service\ngetattr(payment_service, name)",
            "unresolved",
        ),
        ("app/order/order_service.py", "\nimport acme_paid", "unresolved"),
        ("scripts/run.py", "\nfrom app.order.order_service import place_order", "owner_unknown"),
        ("app/order/refund/refund_service.py", "\nrun('DELETE FROM orders')", "state_named_elsewhere"),
        ("app/order/order_service.py", "\ninclude('app.order.payment.fee_calculator')", "named_file_not_usable"),
    ] {
        assert_eq!(after_adding(file, code), (3, vec![format!("{expected} {file}:2")]), "{file}: {code}");
    }
    let (code, found) = after_adding("app/order/shipping/shipping_service.py", "def broken(:");
    assert_eq!((code, found), (3, vec!["unresolved app/order/shipping/shipping_service.py:1".to_owned()]));

    let project = shop();
    project.remove("app/order/refund/refund_calculator.py");
    assert_eq!(check(&project), (3, vec!["unresolved app/order/refund/refund_service.py:2".to_owned()]));
}

#[test]
fn an_example_in_a_docstring_is_to_be_looked_at_when_a_test_could_not_use_the_file() {
    let shipping = "app/order/shipping/shipping_service.py";
    for (example, found) in [
        ("from app.order.payment.fee_calculator import calc_fee", true),
        // 테스트는 다른 경계가 공개한 파일을 선언 없이 쓴다.
        ("from app.order.payment.payment_service import pay", false),
        ("from app.order.shipping.address_parser import parse", false),
        ("from app.order.payment.fee_calculator import calc_fee  # doctest: +SKIP", false),
    ] {
        let expected = found.then(|| format!("named_file_not_usable {shipping}:2"));
        let code = format!("\"\"\"\n>>> {example}\n\"\"\"");
        assert_eq!(after_adding(shipping, &code), (if found { 3 } else { 0 }, Vec::from_iter(expected)), "{example}");
    }
}

#[test]
fn a_listed_violation_passes_until_the_code_no_longer_has_it() {
    let project = shop();
    let listed = "[[violations]]\nuser = 'app/order/order_service.py'\nused = 'app/order/payment/fee_calculator.py'\n\
                  reason = 'r'\nfix_when = 'f'\n";
    project.write("boundary-check.toml", &format!("{SETTINGS}{listed}"));
    assert_eq!(check(&project), (0, vec!["listed_violation_gone boundary-check.toml".to_owned()]));
    let import =
        "from app.order.payment.fee_calculator import calc_fee\ndef place_order() -> None: 'orders' in names\n";
    project.write("app/order/order_service.py", import);
    assert_eq!(check(&project), (0, vec![]));
    project.write("app/order/validators/amount_validator.py", import);
    assert_eq!(check(&project), (1, vec!["not_published app/order/validators/amount_validator.py:1".to_owned()]));
}

#[test]
fn a_declaration_the_code_does_not_bear_out_is_mentioned() {
    let project = shop();
    project.write("app/order/order_service.py", "def place_order() -> None: ...\n");
    project.write("app/order/payment/gateway/gateway_client.py", "def charge(amount: int) -> None: ...\n");
    let expected = [
        "state_not_found app/order/_interface.toml",
        "private_library_unused app/order/payment/gateway/_interface.toml",
    ];
    assert_eq!(check(&project), (0, expected.map(str::to_owned).to_vec()));
}
