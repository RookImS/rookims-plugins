//! 이름으로 코드를 불러오는 함수에서 무엇을 쓰는 것으로 보는지.

use crate::actual_uses::python::tests::support::{found, unresolved, used_by};

const SERVICE: (&str, &str) = ("app/payment/service.py", "def pay(): ...\nCONFIG = {}\n");
const FEE: (&str, &str) = ("app/payment/fee.py", "def calc_fee(): ...\n");
const LOADER: (&str, &str) = ("app/loader.py", "import importlib\nload = importlib.import_module\nother = 1\n");
const IMPORTS: &str = "import importlib, os, pkgutil, runpy, zipimport\nfrom unittest import mock\n";

/// `code`에서 쓰는 것과, 알아내지 못한 곳.
fn main_uses(code: &str) -> (Vec<String>, Vec<String>) {
    let list = found(&[SERVICE, FEE, LOADER, ("app/main.py", &format!("{IMPORTS}{code}"))]);
    (used_by(&list, "app/main.py"), unresolved(&list))
}

#[test]
fn the_named_code_is_used() {
    for (code, expected) in [
        ("importlib.import_module(name='app.payment.fee')", vec!["3 app/payment/fee.py"]),
        ("importlib.util.find_spec('app.payment.fee')", vec!["3 app/payment/fee.py"]),
        ("mock.patch(target='app.payment.fee.calc_fee')", vec!["3 app/payment/fee.py calc_fee"]),
        ("mock.patch.multiple('app.payment.service', pay=1)", vec!["3 app/payment/service.py"]),
        ("mock.patch.dict('app.payment.service.CONFIG', {})", vec!["3 app/payment/service.py CONFIG"]),
        ("from app.payment import service\nmock.patch.multiple(service, pay=1)", vec!["3 app/payment/service.py"]),
        (
            "from app.payment import service\nmock.patch.object(target=service, attribute='pay')",
            vec!["4 app/payment/service.py pay"],
        ),
        // 이름만 새로 붙인 함수는 다른 파일에서 가져와도 따라간다.
        ("load = importlib.import_module\nload('app.payment.fee')", vec!["4 app/payment/fee.py"]),
        ("from app.loader import load\nload('app.payment.fee')", vec!["3 app/loader.py load", "4 app/payment/fee.py"]),
        ("from app.loader import other\nother('app.payment.fee')", vec!["3 app/loader.py other"]),
        // 있는지만 알아보는 이름은 없어도 된다.
        ("importlib.util.find_spec('app.payment.gone') or importlib.util.find_spec('torch')", vec![]),
    ] {
        let expected = expected.into_iter().map(str::to_owned).collect();
        assert_eq!(main_uses(code), (expected, Vec::new()), "{code}");
    }
}

#[test]
fn a_name_built_at_run_time_is_reported() {
    for code in [
        "importlib.import_module(name=name)",
        "importlib.util.find_spec(name)",
        "mock.patch(name)",
        "mock.patch.multiple(f'app.{name}', pay=1)",
        "mock.patch.dict('app.' + name, {})",
    ] {
        let reason = "app/main.py:3 the name of the code to load is built at run time".to_owned();
        assert_eq!(main_uses(code), (Vec::new(), vec![reason]), "{code}");
    }
}

#[test]
fn what_loads_code_without_naming_it_is_reported() {
    for (code, function) in [
        ("importlib.util.spec_from_file_location('fee', path)", "importlib.util.spec_from_file_location"),
        ("importlib.machinery.PathFinder.find_spec('fee')", "importlib.machinery.PathFinder.find_spec"),
        ("importlib.a_function_of_a_later_version()", "importlib.a_function_of_a_later_version"),
        ("list(pkgutil.walk_packages())", "pkgutil.walk_packages"),
        ("runpy.run_path(path)", "runpy.run_path"),
        ("zipimport.zipimporter(path)", "zipimport.zipimporter"),
    ] {
        let reason = format!("app/main.py:3 `{function}` loads or runs code that is not named here");
        assert_eq!(main_uses(code), (Vec::new(), vec![reason]), "{code}");
    }
    for (code, function) in [
        ("map(importlib.import_module, names)", "importlib.import_module"),
        ("run(load=importlib.import_module)", "importlib.import_module"),
        ("actions = {'eval': eval}", "eval"),
        ("class Loader(importlib.abc.Loader): ...", "importlib.abc.Loader"),
        ("class Plugins:\n  load = importlib.import_module", "importlib.import_module"),
        // 비교하거나 조건으로 보는 식 안에서도, 함수에 넘기거나 이름을 붙이거나 고른 것은 다른 곳에서 부를 수 있다.
        ("setattr(value, 'load', importlib.import_module)", "importlib.import_module"),
        ("mock.patch.multiple(value, load=importlib.import_module)", "importlib.import_module"),
        ("make(importlib.import_module) == value", "importlib.import_module"),
        ("if (load := importlib.import_module): ...", "importlib.import_module"),
        ("isinstance(make(importlib.import_module), str)", "importlib.import_module"),
        ("actions[importlib.import_module if value else None]()", "importlib.import_module"),
        ("def loaders():\n  yield importlib.import_module", "importlib.import_module"),
    ] {
        let line = if code.contains('\n') { 4 } else { 3 };
        let what = "is passed on instead of being called, so what it loads is not named here";
        assert_eq!(main_uses(code), (Vec::new(), vec![format!("app/main.py:{line} `{function}` {what}")]), "{code}");
    }
}

#[test]
fn what_loads_no_code_is_not_reported() {
    for code in [
        "importlib.invalidate_caches()",
        "importlib.util.module_from_spec(spec)",
        "importlib.metadata.version('app')",
        "importlib.resources.files('app.payment')",
        "list(pkgutil.iter_modules())",
        "mock.patch.dict(os.environ, {'A': 'b'})",
        "mock.patch.stopall()",
        "run(importlib)",
        // 타입으로 적은 것은 부르지 않는다.
        "def f(loader: importlib.abc.Loader) -> 'importlib.machinery.SourceFileLoader': ...",
    ] {
        assert_eq!(main_uses(code), (Vec::new(), Vec::new()), "{code}");
    }
}

#[test]
fn a_loader_that_is_only_looked_at_is_not_passed_on() {
    let loader = "importlib.machinery.SourceFileLoader";
    for code in [
        // 비교
        "value is importlib.import_module",
        "value in (importlib.import_module, importlib.util.find_spec)",
        "value not in [importlib.import_module]",
        "value in {importlib.import_module, *[importlib.util.find_spec]}",
        // 타입을 확인하는 것
        &format!("isinstance(value, {loader})"),
        &format!("isinstance(value, ({loader}, zipimport.zipimporter))"),
        &format!("isinstance(value, {loader} | zipimport.zipimporter)"),
        "issubclass(value, importlib.abc.Loader)",
        &format!("match value:\n  case {loader}(): ..."),
        &format!("match value:\n  case {{'loader': {loader}()}} | [{loader}()]: ..."),
        // 참인지만 보는 것
        "if importlib.import_module: ...",
        "if value: ...\nelif importlib.import_module: ...",
        "while importlib.import_module and value: ...",
        "while importlib.import_module if value else importlib.util.find_spec: ...",
        "assert importlib.import_module, value",
        "found = 1 if importlib.import_module else 2",
        "found = not importlib.import_module",
        "found = [one for one in value if importlib.import_module]",
        "match value:\n  case _ if importlib.import_module: ...",
        // 글로 바꾸거나 값을 버리는 것
        "print(importlib.import_module, f'{importlib.import_module}')",
        "importlib.import_module",
    ] {
        assert_eq!(main_uses(code), (Vec::new(), Vec::new()), "{code}");
    }
}
