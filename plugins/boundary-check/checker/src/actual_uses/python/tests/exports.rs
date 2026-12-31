//! `__all__`에서 어떤 이름을 숨긴 것으로 보는지. 읽는 모양은 typing 명세의 'Library interface' 절에 있는 것이다.

use crate::actual_uses::python::tests::support::{found, unresolved, used_by};

const BASE: (&str, &str) = ("app/payment/base.py", "def refund(): ...\n__all__ = ['refund']\n");
const DEFINED: &str = "from app.payment import base\ndef pay(): ...\ndef refund(): ...\ndef _fee(): ...\n";

/// `pay`, `refund`, `_fee`를 정의한 모듈에 `exports`를 적었을 때, 밖에서 숨긴 것으로 보는 이름과 알아내지 못한 곳.
fn hidden(exports: &str) -> (Vec<String>, Vec<String>) {
    let service = format!("{DEFINED}{exports}\n");
    let main = ("app/main.py", "from app.payment.service import pay, refund, _fee\n");
    let list = found(&[BASE, ("app/payment/service.py", &service), main]);
    let name = |used: &String| {
        let name = used.strip_prefix("1 app/payment/service.py ").unwrap();
        name.strip_suffix(" (hidden)").map(str::to_owned)
    };
    (used_by(&list, "app/main.py").iter().filter_map(name).collect(), unresolved(&list))
}

#[test]
fn a_name_is_public_when_the_module_says_so() {
    for (exports, expected) in [
        ("", vec!["_fee"]),
        ("__all__ = ['pay']", vec!["_fee", "refund"]),
        ("__all__ = ('pay', '_fee')", vec!["refund"]),
        ("__all__: list[str] = ['pay']", vec!["_fee", "refund"]),
        ("__all__ = ['pay']\n__all__ += ['refund']", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__ += base.__all__", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__.extend(['refund'])", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__.extend(base.__all__)", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__.append('refund')", vec!["_fee"]),
        ("__all__ = ['pay', 'refund']\n__all__.remove('pay')", vec!["_fee", "pay"]),
        ("__all__ = ['pay'] + base.__all__", vec!["_fee"]),
        ("__all__ = [*base.__all__, 'pay']", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__ = __all__ + ['refund']", vec!["_fee"]),
        ("__all__ = ['pay']\n__all__ = ['refund']", vec!["_fee", "pay"]),
        ("__all__ = ['refund', 'pay']\n__all__.sort()", vec!["_fee"]),
        ("from app.payment.base import __all__", vec!["_fee", "pay"]),
        ("from app.payment.base import __all__\n__all__ += ['pay']", vec!["_fee"]),
        ("import typing\n__all__ = ['pay'] + typing.__all__", vec!["_fee", "refund"]),
        // 조건에 따라 다르게 적으면, 어느 쪽에든 있는 이름은 공개한 것이다.
        ("if new:\n    __all__ = ['pay']\nelse:\n    __all__ = ['refund']", vec!["_fee"]),
        ("__all__ = ['pay', 'refund']\nif new:\n    __all__.remove('pay')", vec!["_fee"]),
        ("if new:\n    from app.payment.base import __all__\nelse:\n    __all__ = ['pay']", vec!["_fee"]),
        // 읽기만 하거나, 모듈의 것이 아닌 `__all__`이다.
        ("__all__ = ['pay']\nnames = sorted(__all__)", vec!["_fee", "refund"]),
        ("__all__ = ['pay']\ndef __dir__(): return sorted(__all__)", vec!["_fee", "refund"]),
        ("class Names:\n    __all__ = ['pay']", vec!["_fee"]),
    ] {
        assert_eq!(hidden(exports), (expected.into_iter().map(str::to_owned).collect(), Vec::new()), "{exports}");
    }
}

#[test]
fn a_name_the_language_defines_is_not_hidden() {
    let service = ("app/payment/service.py", "__all__ = ['pay']\n__version__ = '1'\ndef pay(): ...\n");
    let list = found(&[service, ("app/main.py", "from app.payment.service import __version__\n")]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/payment/service.py __version__"]);
}

#[test]
fn a_list_built_at_run_time_is_reported() {
    for (exports, line) in [
        ("__all__ = [name for name in dir()]", 5),
        ("__all__ = ['pay', NAME]", 5),
        ("NAMES = ['pay']\n__all__ = NAMES", 6),
        ("__all__ = base", 5),
        ("__all__ = ['pay']\n__all__.append(name)", 6),
        ("__all__ = ['pay']\n__all__.insert(0, 'refund')", 6),
        ("__all__ = ['pay']\n__all__ *= 2", 6),
        ("__all__ = ['pay']\n__all__[0] = 'refund'", 6),
        ("names, __all__ = 1, ['pay']", 5),
        ("__all__ = []\n[__all__.append(name) for name in dir()]", 6),
        ("__all__ = []\ndef export(one):\n    __all__.append(one.__name__)\n    return one", 7),
        ("__all__ = []\ndef load():\n    global __all__\n    __all__ = ['pay']", 7),
    ] {
        let reason = format!("app/payment/service.py:{line} which names `__all__` holds is decided at run time");
        assert_eq!(hidden(exports), (vec!["_fee".to_owned()], vec![reason]), "{exports}");
    }
}

#[test]
fn a_list_built_at_run_time_is_reported_once() {
    let base = ("app/payment/base.py", "__all__ = list(names)\n");
    let service = format!("{DEFINED}__all__ = ['pay'] + base.__all__\n");
    let list = found(&[base, ("app/payment/service.py", &service)]);
    assert_eq!(unresolved(&list), ["app/payment/base.py:1 which names `__all__` holds is decided at run time"]);
}

#[test]
fn a_star_takes_the_names_the_module_gives_out() {
    let service = "from app.payment.base import *\nfrom app.payment import base\ndef _fee(): ...\ndef pay(): ...\n__all__ = ['_fee'] + base.__all__\n";
    let main = "from app.payment.service import *\n_fee()\nrefund()\npay()\n";
    let list = found(&[BASE, ("app/payment/service.py", service), ("app/main.py", main)]);
    assert_eq!(used_by(&list, "app/main.py"), ["2 app/payment/service.py _fee", "3 app/payment/base.py refund"]);
}

#[test]
fn modules_that_add_the_lists_of_each_other_end() {
    let one = ("app/one.py", "from app import two\ndef pay(): ...\n__all__ = ['pay']\n__all__ += two.__all__\n");
    let two = ("app/two.py", "from app import one\n__all__ = one.__all__\n");
    let list = found(&[one, two, ("app/main.py", "from app.one import pay\n")]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/one.py pay"]);
}
