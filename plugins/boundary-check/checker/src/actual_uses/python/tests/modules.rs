//! 모듈의 이름을 어느 파일로 바꾸는지.

use crate::actual_uses::python::tests::support::{found, libraries_of, unresolved, used_by};

#[test]
fn a_module_is_found_from_whichever_directory_fits_the_whole_name() {
    for (user, code, target) in [
        // 프로젝트 디렉터리, `src/`, 실행하는 스크립트의 디렉터리가 기준일 때.
        ("app/main.py", "from app.order.service import f", "app/order/service.py"),
        ("tests/test_shop.py", "from shop.cart import f", "src/shop/cart.py"),
        ("tools/run.py", "from helper import f", "tools/helper.py"),
    ] {
        let list = found(&[(target, "def f(): ..."), (user, code)]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        assert_eq!(used_by(&list, user), [format!("1 {target} f")], "{code}");
    }
}

#[test]
fn the_closest_of_the_same_names_is_taken() {
    let service =
        |root: &str| (format!("{root}/app/db.py"), format!("{root}/app/main.py"), format!("{root}/tests/t.py"));
    let ((db_a, main_a, test_a), (db_b, main_b, _)) = (service("a"), service("b"));
    let files = [
        (&*db_a, "def f(): ..."),
        (&*db_b, "def f(): ..."),
        (&*main_a, "from app.db import f"),
        (&*main_b, "from app.db import f"),
        (&*test_a, "from app.db import f"),
    ];
    let list = found(&files);
    assert_eq!(used_by(&list, "a/app/main.py"), ["1 a/app/db.py f"]);
    assert_eq!(used_by(&list, "b/app/main.py"), ["1 b/app/db.py f"]);
    assert_eq!(used_by(&list, "a/tests/t.py"), ["1 a/app/db.py f"]);
    // 똑같이 알맞은 곳이 둘이면 고르지 않는다.
    let list =
        found(&[("x/tool.py", "def f(): ..."), ("y/tool.py", "def f(): ..."), ("main.py", "from tool import f")]);
    assert_eq!(unresolved(&list), ["main.py:1 `tool` can be any of `x/tool.py`, `y/tool.py`"]);
}

#[test]
fn a_module_named_like_the_standard_library_is_ours_only_where_we_import_from() {
    let ours = ("app/logging/__init__.py", "def f(): ...");
    let list = found(&[ours, ("app/order.py", "import logging\nlogging.info('x')")]);
    assert_eq!(used_by(&list, "app/order.py"), Vec::<String>::new());
    assert_eq!(libraries_of(&list, "app/order.py"), ["logging", "logging.info"]);
    // `app/`을 기준으로 다른 모듈도 불러오면, `logging`도 거기에서 찾는다.
    let list = found(&[ours, ("app/order.py", "import logging\nlogging.f()\nimport user"), ("app/user.py", "")]);
    assert_eq!(used_by(&list, "app/order.py"), ["2 app/logging/__init__.py f", "3 app/user.py"]);
}

#[test]
fn a_package_offers_its_names_before_its_modules() {
    let list = found(&[
        // `calc`는 하위 모듈의 이름이기도 하지만, 패키지가 다른 것으로 묶었다.
        ("app/calc/__init__.py", "from .sums import calc\nfrom . import table"),
        ("app/calc/calc.py", ""),
        ("app/calc/sums.py", "def calc(): ..."),
        ("app/calc/table.py", "ROWS = 1"),
        ("app/main.py", "from app.calc import calc, table\ntable.ROWS\ncalc()"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/calc/sums.py calc", "2 app/calc/table.py ROWS"]);
}

#[test]
fn a_file_is_taken_before_a_folder_of_the_same_name() {
    let files = [("tool.py", "def f(): ..."), ("tool/data.py", ""), ("main.py", "from tool import f")];
    assert_eq!(used_by(&found(&files), "main.py"), ["1 tool.py f"]);
    // `__init__.py`가 있으면 폴더가 패키지라 먼저다.
    let package = ("tool/__init__.py", "def f(): ...");
    assert_eq!(used_by(&found(&[&files[..], &[package]].concat()), "main.py"), ["1 tool/__init__.py f"]);
}

#[test]
fn code_named_after_the_library_it_wraps_uses_that_library() {
    let listed = ("requirements.txt", "stripe");
    let client = ("app/stripe/client.py", "import stripe\nfrom stripe import Charge");
    // `app/`이 패키지로 쓰이는 것은 다음 가운데 하나로 알 수 있다.
    for shown in [
        ("app/__init__.py", ""),
        ("main.py", "from app.stripe.client import Charge"),
        ("main.py", "from app import stripe"),
        ("app/main.py", "from .stripe import client"),
    ] {
        let list = found(&[listed, client, shown]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{shown:?}");
        assert_eq!(libraries_of(&list, "app/stripe/client.py"), ["stripe", "stripe.Charge"], "{shown:?}");
    }
    let list = found(&[listed, ("clients/stripe.py", "import stripe")]);
    assert_eq!(libraries_of(&list, "clients/stripe.py"), ["stripe"]);
    // 감싸는 쪽의 파일이 라이브러리의 모듈과 이름이 같을 때도 있다.
    let client = ("app/stripe/client.py", "from app.stripe.types import Card\nfrom stripe.types import Charge");
    let list = found(&[listed, client, ("app/stripe/types.py", "class Card: ...")]);
    assert_eq!(used_by(&list, "app/stripe/client.py"), ["1 app/stripe/types.py Card"]);
    assert_eq!(libraries_of(&list, "app/stripe/client.py"), ["stripe", "stripe.types", "stripe.types.Charge"]);
}

#[test]
fn a_project_finds_its_own_code_though_the_name_is_listed() {
    let listed = ("web/requirements.txt", "shop");
    for root in ["packages/shop/src/shop", "packages/shop/shop"] {
        let (package, cart) = (format!("{root}/__init__.py"), format!("{root}/cart.py"));
        let code = ("web/main.py", "from shop import cart\ncart.f()");
        let list = found(&[listed, (&package, ""), (&cart, "def f(): ..."), code]);
        assert_eq!(used_by(&list, "web/main.py"), [format!("2 {cart} f")]);
    }
    // `app/`이 패키지로 쓰여도, 그곳을 기준으로 다른 이름도 불러오면 거기에서 찾는다.
    let code = "from app.user.login import f\nfrom user.login import f\nfrom shop import f";
    let (shop, login) = (("app/shop/__init__.py", "def f(): ..."), ("app/user/login.py", "def f(): ..."));
    let list = found(&[listed, shop, login, ("app/main.py", code)]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/user/login.py f", "3 app/shop/__init__.py f"]);
    // 프로젝트가 자기 이름을 밝혔으면, `src/`가 패키지로 쓰여도 라이브러리와 헷갈리지 않는다.
    let code = "from src.shop.cart import f\nfrom shop.cart import f";
    for named in [("pyproject.toml", "[project]\nname = \"shop\""), ("setup.py", "setup(name='shop')")] {
        let list = found(&[listed, named, ("src/shop/cart.py", "def f(): ..."), ("tests/test_cart.py", code)]);
        assert_eq!(used_by(&list, "tests/test_cart.py"), ["1 src/shop/cart.py f"], "{named:?}");
        assert_eq!(libraries_of(&list, "tests/test_cart.py"), Vec::<String>::new(), "{named:?}");
    }
}

#[test]
fn a_file_does_not_import_itself() {
    let list = found(&[("app/clients/redis.py", "import redis")]);
    assert_eq!(list.unresolved.len(), 1);
}

#[test]
fn code_stands_for_the_stub_beside_it() {
    let list = found(&[
        ("app/a.py", "def f(): ..."),
        ("app/a.pyi", "def f() -> int: ..."),
        ("app/b.pyi", "def g() -> int: ..."),
        ("app/main.py", "from app.a import f\nfrom app.b import g"),
    ]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/a.py f", "2 app/b.pyi g"]);
}

#[test]
fn a_name_that_is_nowhere_is_not_taken_for_a_library() {
    let users = [("app/a.py", "import shared.log"), ("app/b.py", "import shared, yaml, numpy")];
    let listed = ("pyproject.toml", "dependencies = ['PyYAML>=6']  # numpy");
    let list = found(&[users[0], users[1], listed]);
    assert_eq!(
        unresolved(&list),
        ["app/a.py:1 `shared` is not in the project, the standard library or a list of dependencies such as \
             `pyproject.toml` (a library installed under another name can be named there in a comment)"]
    );
    assert_eq!(libraries_of(&list, "app/b.py"), ["numpy", "yaml"]);
}

#[test]
fn code_that_is_not_ours_is_not_read() {
    let list = found(&[
        (".gitignore", "generated/\n"),
        ("generated/api.py", "class Client: ..."),
        (".venv/pyvenv.cfg", ""),
        (".venv/lib/site-packages/requests/__init__.py", ""),
        ("requirements.txt", "requests"),
        ("main.py", "import requests\nfrom generated.api import Client"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(list.read_files.iter().map(ToString::to_string).collect::<Vec<_>>(), ["main.py"]);
    assert_eq!(used_by(&list, "main.py"), ["2 generated/api.py Client"]);
    assert_eq!(libraries_of(&list, "main.py"), ["requests"]);
}
