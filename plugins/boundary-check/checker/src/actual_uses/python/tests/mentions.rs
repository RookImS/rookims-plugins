//! 프로젝트의 모듈까지만 적은 글을, 파일의 이름이 나온 곳으로 적는지.

use crate::actual_uses::python::tests::support::{found, libraries_of, mentioned_by, unresolved, used_by};

const PACKAGE: (&str, &str) = ("app/payment/__init__.py", "");
const SERVICE: (&str, &str) = ("app/payment/service.py", "def pay(): ...\n");
const FEE: (&str, &str) = ("app/payment/fee.py", "def calc_fee(): ...\n");

/// `code`에 이름이 나오는 파일. 그 밖에 쓰는 것이나 알아내지 못한 곳은 없어야 한다.
fn mentions(code: &str) -> Vec<String> {
    let list = found(&[PACKAGE, SERVICE, FEE, ("app/folder/page.py", ""), ("app/main.py", code)]);
    assert_eq!((used_by(&list, "app/main.py"), unresolved(&list)), (vec![], vec![]), "{code}");
    mentioned_by(&list, "app/main.py")
}

#[test]
fn a_text_that_names_a_module_mentions_its_file() {
    for code in [
        "include('app.payment.service')",
        "include(module='app.payment.service')",
        "ROOT = 'app.payment.service'",
        "settings['app.payment.service'] = 1",
        "settings = {'app.payment.service': 1}",
        "settings = {'root': [('app.payment.service', 'payment')]}",
        "@lazy('app.payment.service')\ndef page(): ...",
        "def page(module='app.payment.service'): ...",
        "def page():\n  return 'app.payment.service'",
        // 고르거나 묶은 것도 다른 곳에 넘어간다.
        "include('app.payment.service' if value else other)",
        "names = value or ['app.payment.service', *others]",
        // 비교하는 곳 안에서도, 함수에 넘긴 것은 그 함수가 불러올 수 있다.
        "assert include('app.payment.service') == value",
    ] {
        let line = code.lines().position(|line| line.contains("payment")).unwrap() + 1;
        assert_eq!(mentions(code), [format!("{line} app/payment/service.py")], "{code}");
    }
    assert_eq!(mentions("INSTALLED_APPS = ['app.payment']"), ["1 app/payment/__init__.py"]);
    // 같은 파일의 이름이 여러 번 나오면 곳마다 적는다.
    let twice = "a = 'app.payment.service'\nb = 'app.payment.fee'\nc = 'app.payment.service'";
    assert_eq!(mentions(twice), ["1 app/payment/service.py", "2 app/payment/fee.py", "3 app/payment/service.py"]);
}

#[test]
fn a_text_that_is_only_looked_at_or_names_a_logger_mentions_nothing() {
    for code in [
        "value = name == 'app.payment.service'",
        "assert name in ('app.payment.service', 'app.payment.fee')",
        "if 'app.payment.service': ...",
        "match name:\n  case 'app.payment.service': ...",
        "print('app.payment.service')",
        "'app.payment.service'",
        "import logging\nlog = logging.getLogger('app.payment.service')",
        "from logging import getLogger as get\nget(name='app.payment.service')",
        "class Case:\n  def test(self):\n    with self.assertLogs('app.payment.service', level='INFO'): ...",
        "class Case:\n  def test(self):\n    with self.assertNoLogs(logger='app.payment.service'): ...",
        "def test(caplog):\n  caplog.set_level('INFO', 'app.payment.service')",
        "def test(caplog):\n  with caplog.at_level('INFO', logger='app.payment.service'): ...",
    ] {
        assert_eq!(mentions(code), Vec::<String>::new(), "{code}");
    }
    // 이름이 같아도 메서드가 아니면, 무엇을 하는 함수인지 모른다.
    for code in ["set_level('INFO', 'app.payment.service')", "make().set_level('app.payment.service')"] {
        assert_eq!(mentions(code), ["1 app/payment/service.py"], "{code}");
    }
    let helper = ("app/helper.py", "def set_level(name): include(name)\n");
    let code = "from app import helper\nhelper.set_level('app.payment.service')\n";
    let list = found(&[PACKAGE, SERVICE, helper, ("app/main.py", code)]);
    assert_eq!(mentioned_by(&list, "app/main.py"), ["2 app/payment/service.py"]);
}

#[test]
fn a_text_that_names_no_file_of_the_project_mentions_nothing() {
    for text in [
        "app.payment.gone",
        "app.gone",
        "requests.api",
        "see app.payment.service",
        "app.payment.service.",
        "app/payment/service",
        // 쌍점의 뒤는 모듈 안의 이름인데, 그런 이름은 없다.
        "app.payment:service",
        // 이름 하나는 보통 낱말일 수도 있다.
        "app",
        // `__init__.py`가 없는 폴더는 불러와도 실행되는 파일이 없다.
        "app.folder",
        // 자기 자신은 쓰는 것이 아니다.
        "app.main",
    ] {
        assert_eq!(mentions(&format!("name = '{text}'")), Vec::<String>::new(), "{text}");
    }
}

#[test]
fn a_text_that_names_code_inside_a_module_is_a_use() {
    let package = ("app/payment/__init__.py", "import json\nfrom app.payment import fee as fees\n");
    for (text, expected) in [
        ("app.payment.service.pay", "1 app/payment/service.py pay"),
        // 다른 모듈에 붙인 이름이면, 그 모듈을 쓰는 것이다.
        ("app.payment.fees", "1 app/payment/fee.py"),
    ] {
        let list = found(&[package, SERVICE, FEE, ("app/main.py", &format!("HANDLER = '{text}'\n"))]);
        assert_eq!(used_by(&list, "app/main.py"), [expected], "{text}");
        assert_eq!(mentioned_by(&list, "app/main.py"), Vec::<String>::new(), "{text}");
    }
    // 모듈이 불러온 라이브러리의 이름은, 뒤에 적은 것이 있는지 확인할 수 없어 보통 글과 구분되지 않는다.
    let list = found(&[package, FEE, ("app/main.py", "PERMISSION = 'payment.json.general:write'\n")]);
    assert_eq!((used_by(&list, "app/main.py"), libraries_of(&list, "app/main.py")), (vec![], vec![]));
}
