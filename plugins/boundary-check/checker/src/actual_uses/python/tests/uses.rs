//! 코드의 모양마다 무엇을 쓰는 것으로 보는지.

use crate::actual_uses::python::tests::support::{found, libraries_of, unresolved, used_by};

const SERVICE: (&str, &str) = (
    "app/payment/service.py",
    "from app.payment.fee import calc_fee\nfrom app.payment import fee as fees\n\ndef pay(): ...\nclass Result: ...\nLIMIT = 3\n_secret = 1\nalias = calc_fee\nlimit_copy = fees.RATE\n",
);
const FEE: (&str, &str) = ("app/payment/fee.py", "def calc_fee(): ...\nRATE = 0.1\n");

/// `app/main.py`에 `code`를 적었을 때 쓰는 것.
fn main_uses(code: &str) -> Vec<String> {
    let list = found(&[SERVICE, FEE, ("app/main.py", code)]);
    assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
    used_by(&list, "app/main.py")
}

#[test]
fn an_import_uses_the_file_where_the_name_is_defined() {
    for (code, expected) in [
        ("from app.payment.service import pay", vec!["1 app/payment/service.py pay"]),
        (
            "from app.payment.service import Result as R, LIMIT",
            vec!["1 app/payment/service.py LIMIT", "1 app/payment/service.py Result"],
        ),
        ("from app.payment.service import _secret", vec!["1 app/payment/service.py _secret (hidden)"]),
        // 공개 파일이 다시 내보낸 비공개 이름이면, 비공개 파일을 쓴 것이다.
        ("from app.payment.service import calc_fee", vec!["1 app/payment/fee.py calc_fee"]),
        ("from app.payment.service import alias", vec!["1 app/payment/fee.py calc_fee"]),
        // 값을 옮겨 적은 것은 그 파일이 정의한 값이다.
        ("from app.payment.service import limit_copy", vec!["1 app/payment/service.py limit_copy"]),
        ("from app.payment import service", vec!["1 app/payment/service.py"]),
        ("import app.payment.service", vec!["1 app/payment/service.py"]),
        ("import app.payment.service as s\ns.pay()", vec!["2 app/payment/service.py pay"]),
        ("import app.payment.service\napp.payment.service.pay()", vec!["2 app/payment/service.py pay"]),
        // 임포트 문에는 공개 파일만 나오지만, 모듈을 거쳐 비공개 파일을 쓴다.
        ("from app.payment import service\nservice.calc_fee()", vec!["2 app/payment/fee.py calc_fee"]),
        ("from app.payment import service\nservice.fees.calc_fee()", vec!["2 app/payment/fee.py calc_fee"]),
        (
            "from app.payment.service import *\npay()\ncalc_fee()",
            vec!["2 app/payment/service.py pay", "3 app/payment/fee.py calc_fee"],
        ),
        (
            "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from app.payment.service import Result",
            vec!["3 app/payment/service.py Result"],
        ),
        ("def late():\n    from app.payment.service import pay\n    return pay", vec!["2 app/payment/service.py pay"]),
        ("from .payment.service import pay", vec!["1 app/payment/service.py pay"]),
        ("from .payment import service as s\nx = s.LIMIT", vec!["2 app/payment/service.py LIMIT"]),
    ] {
        assert_eq!(main_uses(code), expected, "{code}");
    }
}

#[test]
fn a_name_in_the_body_of_a_class_is_the_one_outside_until_the_class_binds_it() {
    let (pay, limit, result) = ("service.py pay", "service.py LIMIT", "service.py Result");
    for (body, expected) in [
        ("service = service._secret", vec!["3 service.py _secret (hidden)".to_owned()]),
        ("service = [service._secret]", vec!["3 service.py _secret (hidden)".to_owned()]),
        ("other = service.pay\n    service = 1", vec![format!("3 {pay}")]),
        ("other = Stack[service.Result]()\n    service = 1", vec![format!("3 {result}")]),
        ("service = [service.LIMIT]\n    other = service.pay", vec![format!("3 {limit}")]),
        ("@service.pay\n    def service(self): ...", vec![format!("3 {pay}")]),
        ("def service(self, a=service.LIMIT): ...", vec![format!("3 {limit}")]),
        ("class service(service.Result): ...", vec![format!("3 {result}")]),
        ("for service in service.pay(): other = service.LIMIT", vec![format!("3 {pay}")]),
        ("if service := service.pay():\n        other = service.LIMIT", vec![format!("3 {pay}")]),
        ("while service := service.pay():\n        other = service.LIMIT", vec![format!("3 {pay}")]),
        ("with service.pay() as service: other = service.LIMIT", vec![format!("3 {pay}")]),
        ("match service.pay():\n        case service: other = service.LIMIT", vec![format!("3 {pay}")]),
        // 앞의 분기를 실행하지 않았으면 아직 바인딩하지 않은 것이다.
        ("if 1:\n        service = 1\n        other = 2\n    elif service.pay(): ...", vec![format!("6 {pay}")]),
        // 클래스가 먼저 바인딩했으면 클래스의 것이라, 임포트 문만 남는다.
        ("service = 1\n    other = service.pay", vec!["1 service.py".to_owned()]),
        ("service = 1\n    other = service.pay\n    service = 2", vec!["1 service.py".to_owned()]),
        // 바깥의 것에 이름만 붙인 것은, 그 뒤에서도 바깥의 것이다.
        ("service = service\n    other = service.pay", vec![format!("4 {pay}")]),
        // 이름을 여러 번 바인딩했으면, 대입한 이름은 저마다 대입한 자리에서 찾는다.
        ("alias = None\n    service = 1\n    alias = service\n    other = alias.pay", vec!["1 service.py".to_owned()]),
        ("alias = None\n    alias = service\n    service = 1\n    other = alias.pay", vec![format!("6 {pay}")]),
        // 타입은 나중에 읽을 수 있으므로, 그 이름을 바인딩하는 문장에서만 바깥의 것이다.
        ("service: service.Result", vec![format!("3 {result}")]),
        ("service: service.Result = None", vec![format!("3 {result}")]),
        ("service: 'service.Result' = None", vec![format!("3 {result}")]),
        ("def service(self) -> service.Result: ...", vec![format!("3 {result}")]),
        ("other: 'service.Result'\n    class service:\n        class Result: ...", vec!["1 service.py".to_owned()]),
        // 메서드의 안에서는 클래스의 본문에서 바인딩한 이름이 보이지 않는다.
        ("service = 1\n    def other(self): return service.pay", vec![format!("4 {pay}")]),
    ] {
        let used = main_uses(&format!("from app.payment import service\nclass A:\n    {body}"));
        let used: Vec<String> = used.into_iter().map(|one| one.replace("app/payment/", "")).collect();
        assert_eq!(used, expected, "{body}");
    }
    let from_star = "from app.payment.service import *\nclass A:\n    pay = pay";
    assert_eq!(main_uses(from_star), ["3 app/payment/service.py pay"]);
}

#[test]
fn another_name_is_looked_up_where_it_was_given() {
    let pay = "app/payment/service.py pay";
    for (code, line) in [
        ("alias = service\ndef f():\n    service = 1\n    alias.pay()", 5),
        ("alias = service\ndef f(service): return alias.pay", 3),
        ("alias = service\nclass A:\n    service = 1\n    other = alias.pay", 5),
        ("def f():\n    alias = service\n    def g(service): alias.pay()", 4),
        // 붙인 뒤에 클래스가 바인딩한 것은, 붙인 이름과 상관없다.
        ("class A:\n    alias = service\n    service = 1\n    other = alias.pay", 5),
        ("class A:\n    alias = service\n    service = 1\n    def f(self) -> alias.pay: ...", 5),
    ] {
        assert_eq!(main_uses(&format!("from app.payment import service\n{code}")), [format!("{line} {pay}")], "{code}");
    }
}

/// 문장과 식의 자리마다 `USE`가 한 줄에 하나씩 있다.
const EVERY_PLACE: &str = "from app import service
if USE:
    USE
elif USE:
    USE
else:
    USE
while USE:
    USE
else:
    USE
assert USE, (
    USE
)
match USE:
    case USE if (
        USE
    ):
        USE
found = [
    USE
    for one in USE
    if USE
    for two in USE
    if USE
]
found = (
    USE
    if USE
    else USE
)
";

#[test]
fn a_use_is_found_in_every_part_of_a_statement() {
    let named = |(at, line): (usize, &str)| line.replace("USE", &format!("service.on_{}", at + 1));
    let code: Vec<String> = EVERY_PLACE.lines().enumerate().map(named).collect();
    let used: Vec<usize> = (1..=code.len()).filter(|at| code[at - 1].contains("service.on_")).collect();
    let service: Vec<String> = used.iter().map(|at| format!("on_{at} = 1")).collect();
    let list = found(&[("app/service.py", &service.join("\n")), ("app/main.py", &code.join("\n"))]);
    let expected: Vec<String> = used.iter().map(|at| format!("{at} app/service.py on_{at}")).collect();
    assert_eq!(used_by(&list, "app/main.py"), expected);
}

#[test]
fn a_module_that_only_leads_to_other_files_is_not_used_itself() {
    let package = ("app/payment/__init__.py", "from .service import pay\n");
    for (code, expected) in [
        ("from app import payment\npayment.pay()", vec!["2 app/payment/service.py pay"]),
        ("import app.payment\napp.payment.fee.RATE", vec!["2 app/payment/fee.py RATE"]),
        // 모듈을 값으로 넘기거나 임포트만 하면, 무엇을 쓰는지 더 나눌 수 없다.
        (
            "from app import payment\npayment.pay()\nrun(payment)",
            vec!["2 app/payment/service.py pay", "3 app/payment/__init__.py"],
        ),
        ("from app import payment", vec!["1 app/payment/__init__.py"]),
        ("def f(payment): return payment\nfrom app import payment", vec!["2 app/payment/__init__.py"]),
    ] {
        let list = found(&[SERVICE, FEE, package, ("app/main.py", code)]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        assert_eq!(used_by(&list, "app/main.py"), expected, "{code}");
    }
}

#[test]
fn a_name_hidden_by_a_closer_one_is_not_the_imported_module() {
    let import = "from app.payment import service\n";
    for code in [
        "def f(service): return service.calc_fee",
        "def f():\n    service = object()\n    return service.calc_fee",
        "x = [service.calc_fee for service in ()]",
        "f = lambda service: service.calc_fee",
    ] {
        assert_eq!(main_uses(&format!("{import}{code}")), ["1 app/payment/service.py"], "{code}");
    }
    // 클래스의 몸에서 묶은 이름은 메서드 안에서 보이지 않는다.
    let in_class = format!("{import}class A:\n    service = 1\n    def f(self): return service.calc_fee");
    assert_eq!(main_uses(&in_class), ["4 app/payment/fee.py calc_fee"]);
}

#[test]
fn names_written_as_text_are_used_too() {
    for (code, expected) in [
        ("import importlib\nimportlib.import_module('app.payment.fee')", "2 app/payment/fee.py"),
        ("from importlib import import_module as load\nload('app.payment.fee')", "2 app/payment/fee.py"),
        ("__import__('app.payment.fee')", "1 app/payment/fee.py"),
        ("from unittest import mock\nmock.patch('app.payment.service.calc_fee')", "2 app/payment/fee.py calc_fee"),
        (
            "from unittest.mock import patch\n@patch('app.payment.fee.RATE', 1)\ndef f(): ...",
            "2 app/payment/fee.py RATE",
        ),
        ("HANDLERS = ['app.payment.service.Result']", "1 app/payment/service.py Result"),
        ("run('app.payment.service:pay')", "1 app/payment/service.py pay"),
    ] {
        assert_eq!(main_uses(code), [expected], "{code}");
    }
    let import = "from app.payment import service\n";
    let typed = format!("{import}def f(x: 'service.Result', y: list['service.Result']): ...");
    assert_eq!(main_uses(&typed), ["2 app/payment/service.py Result"]);
    let picked = format!("{import}getattr(service, 'pay')");
    assert_eq!(main_uses(&picked), ["2 app/payment/service.py pay"]);
    let replaced = format!("from unittest.mock import patch\n{import}patch.object(service, '_secret')");
    assert_eq!(main_uses(&replaced), ["3 app/payment/service.py _secret (hidden)"]);
    for code in ["log = logger('app.payment.service')", "from typing import Literal\nx: Literal['app.x']", "x = 'a.b'"]
    {
        assert_eq!(main_uses(code), Vec::<String>::new(), "{code}");
    }
}

#[test]
fn what_cannot_be_told_is_said() {
    for (code, expected) in [
        ("import importlib\nimportlib.import_module(name)", ":2 the name of the code to load is built at run time"),
        (
            "from app.payment import service\ngetattr(service, name)",
            ":2 which name of `service` it uses is decided at run time",
        ),
        ("exec(code)", ":1 `exec` loads or runs code that is not named here"),
        (
            "from importlib.metadata import entry_points\nentry_points(group='x')",
            ":2 `importlib.metadata.entry_points` loads or runs code that is not named here",
        ),
        ("from app.payment.service import nothing", ":1 `nothing` is not defined in `app/payment/service.py`"),
        ("import app.payment.gone", ":1 the module `app.payment.gone` is not in the project"),
        ("from ...above import x", ":1 the module `...above` is not in the project"),
        ("def broken(:", ":1 the file is not valid Python (Expected a parameter or the end of the parameter list)"),
    ] {
        let list = found(&[SERVICE, FEE, ("app/main.py", code)]);
        assert_eq!(unresolved(&list), [format!("app/main.py{expected}")], "{code}");
    }
}

#[test]
fn a_named_file_is_used_even_when_the_name_is_not_found_in_it() {
    let lazy = ("app/lazy/__init__.py", "def __getattr__(name): ...");
    let package = ("app/shop/__init__.py", "");
    for (code, expected) in [
        ("from app.payment.service import nothing", vec!["1 app/payment/service.py"]),
        ("from app.payment import service\nservice.nothing()", vec!["2 app/payment/service.py"]),
        ("from app.lazy import Client", vec!["1 app/lazy/__init__.py"]),
        // 패키지에 없는 이름은 없어진 모듈일 수도 있다.
        ("from app.shop import cart", vec![]),
    ] {
        let list = found(&[SERVICE, FEE, lazy, package, ("app/main.py", code)]);
        assert_eq!(list.unresolved.len(), 1, "{code}");
        assert_eq!(used_by(&list, "app/main.py"), expected, "{code}");
    }
}

#[test]
fn libraries_are_named_as_they_are_imported() {
    let code = "from __future__ import annotations\nimport os.path\nfrom google.cloud import storage\nimport acme_pay as pay\npay.Client()\n";
    let list = found(&[("requirements.txt", "google-cloud-storage\nacme-pay>=1\n"), ("app/main.py", code)]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(
        libraries_of(&list, "app/main.py"),
        [
            "__future__",
            "__future__.annotations",
            "os",
            "os.path",
            "google",
            "google.cloud",
            "google.cloud.storage",
            "acme_pay",
            "acme_pay.Client"
        ]
    );
}

#[test]
fn a_fixture_is_used_from_the_closest_shared_file() {
    let conftest =
        "import pytest\n@pytest.fixture\ndef order(): ...\n@pytest.fixture(name='user')\ndef make_user(): ...\n";
    let list = found(&[
        ("tests/conftest.py", conftest),
        ("tests/shop/conftest.py", "import pytest\n@pytest.fixture\ndef order(): ...\n"),
        ("tests/shop/test_pay.py", "def test_pay(order, user, tmp_path): ...\ndef helper(order): ...\n"),
        ("tests/shop/samples.py", "import pytest\n@pytest.fixture\ndef paid(order): ...\n"),
        ("requirements.txt", "pytest"),
    ]);
    assert_eq!(
        used_by(&list, "tests/shop/test_pay.py"),
        ["1 tests/conftest.py make_user", "1 tests/shop/conftest.py order"]
    );
    assert_eq!(used_by(&list, "tests/shop/samples.py"), ["3 tests/shop/conftest.py order"]);
}
