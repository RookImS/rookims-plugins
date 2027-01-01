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
    // `__init__.py`가 없는 폴더보다는 표준 라이브러리가 먼저다.
    let folder = [("app/logging/setup.py", ""), ("app/order.py", "import logging\nimport user"), ("app/user.py", "")];
    assert_eq!(libraries_of(&found(&folder), "app/order.py"), ["logging"]);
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
fn a_package_can_name_the_modules_it_loads() {
    let order = ("app/order/__init__.py", "def place(): ...\ndef _internal(): ...");
    let inside = "3 app/order/__init__.py _internal (hidden)";
    for (loading, first) in [
        ("from .order import *", vec![]),
        ("from .order import place", vec!["1 app/order/__init__.py place"]),
        ("from app.order import place", vec!["1 app/order/__init__.py place"]),
        ("import app.order", vec![]),
    ] {
        let code = format!("{loading}\ndef run():\n    order._internal()");
        let list = found(&[order, ("app/__init__.py", &code), ("app/main.py", "import app\napp.order._internal()")]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{loading}");
        assert_eq!(used_by(&list, "app/__init__.py"), [&first[..], &[inside]].concat(), "{loading}");
        assert_eq!(used_by(&list, "app/main.py"), ["2 app/order/__init__.py _internal (hidden)"], "{loading}");
    }
    let used = |file: &str, code: &str| used_by(&found(&[order, (file, code)]), file);
    assert_eq!(used("app/__init__.py", "import app.order\nrun(order)"), ["1 app/order/__init__.py"]);
    // 이름을 밝혀 묶은 것이 먼저다.
    assert_eq!(used("app/__init__.py", "def run(order): order._internal()"), Vec::<String>::new());
    assert_eq!(used("app/__init__.py", "order = load()\norder._internal()"), Vec::<String>::new());
    // 패키지가 아닌 모듈에는 옆에 있는 모듈의 이름이 묶이지 않는다.
    assert_eq!(used("app/main.py", "order._internal()"), Vec::<String>::new());
    // 라이브러리가 내보내는 이름은 알 수 없으므로, 프로젝트에 있는 것이 먼저다.
    let list = found(&[order, ("app/__init__.py", "from tkinter import *\norder.place()\nButton()")]);
    assert_eq!(used_by(&list, "app/__init__.py"), ["2 app/order/__init__.py place"]);
    assert_eq!(libraries_of(&list, "app/__init__.py"), ["tkinter", "tkinter.Button"]);
}

#[test]
fn a_name_taken_from_inside_a_submodule_replaces_the_submodule() {
    let modules = [
        ("app/fee.py", "def fee(): ...\ndef _rate(): ..."),
        ("app/calc/__init__.py", ""),
        ("app/calc/sums.py", "def calc(): ..."),
        ("app/other.py", "def fee(): ..."),
    ];
    let list = |files: &[(&str, &str)]| found(&[&modules, files].concat());
    for (code, name, expected) in [
        // 모듈을 불러와 묶은 다음, 거기에서 가져온 이름을 묶는다.
        ("from .fee import *", "fee", "2 app/fee.py fee"),
        ("from . import fee\nfrom .fee import *", "fee", "2 app/fee.py fee"),
        ("from .calc.sums import *", "calc", "2 app/calc/sums.py calc"),
        // 가져오지 않았으면 모듈이다.
        ("from .fee import _rate", "fee", "2 app/fee.py"),
        // 다른 모듈에서 가져온 것과는 어느 쪽을 나중에 묶는지 알 수 없다.
        ("from .other import *\nfrom .fee import _rate", "fee", "2 app/fee.py"),
    ] {
        let user = format!("import app\nrun(app.{name})");
        let list = list(&[("app/__init__.py", code), ("app/main.py", &user)]);
        assert_eq!(used_by(&list, "app/main.py"), [expected], "{code}");
    }
    for (code, expected) in [
        ("from .fee import *\nfee()", "2 app/fee.py fee"),
        // 모듈에 먼저 붙여 둔 다른 이름은 그대로 모듈을 가리킨다.
        ("from . import fee as _fee\nfrom .fee import *\n_fee._rate()", "3 app/fee.py _rate (hidden)"),
        // 다른 모듈에서 가져왔거나 패키지가 직접 묶은 이름이면 그것이다.
        ("from .other import fee as total\ntotal()", "1 app/other.py fee"),
        ("from .other import fee\nfrom . import fee as total\ntotal()", "1 app/other.py fee"),
    ] {
        assert_eq!(used_by(&list(&[("app/__init__.py", code)]), "app/__init__.py"), [expected], "{code}");
    }
}

#[test]
fn a_builtin_is_not_taken_for_a_module_of_the_same_name() {
    let filter = ("app/filter.py", "def keep(): ...\ndef _internal(): ...");
    let (rows, compat) = (("app/list/rows.py", ""), ("app/compat.py", "def input(): ..."));
    let used = |code: &str| {
        let list = found(&[filter, rows, compat, ("app/__init__.py", code)]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        used_by(&list, "app/__init__.py")
    };
    assert_eq!(used("def pick(names: list[str]): return list(filter(None, names))"), Vec::<String>::new());
    assert_eq!(used("filter.__name__\nlist.append\nfilter.missing"), Vec::<String>::new());
    // 그 모듈에 있는 이름을 가져가면 모듈이다.
    assert_eq!(used("from .filter import *\nfilter._internal()"), ["2 app/filter.py _internal (hidden)"]);
    // `import *`로 가져온 것은 내장된 것을 가린다.
    assert_eq!(used("from .compat import *\ninput()"), ["2 app/compat.py input"]);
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
    // `app/`이 패키지로 쓰이는 것은 다음 가운데 하나로 알 수 있다. 감싸는 폴더에 `__init__.py`가 있어도 없어도 같다.
    for shown in [
        ("app/__init__.py", ""),
        ("main.py", "from app.stripe.client import Charge"),
        ("main.py", "from app import stripe"),
        ("app/main.py", "from .stripe import client"),
    ] {
        for package in [None, Some(("app/stripe/__init__.py", ""))] {
            let list = found(&[listed, client, shown].into_iter().chain(package).collect::<Vec<_>>());
            assert_eq!(unresolved(&list), Vec::<String>::new(), "{shown:?} {package:?}");
            assert_eq!(
                libraries_of(&list, "app/stripe/client.py"),
                ["stripe", "stripe.Charge"],
                "{shown:?} {package:?}"
            );
        }
    }
    let list = found(&[listed, ("clients/stripe.py", "import stripe")]);
    assert_eq!(libraries_of(&list, "clients/stripe.py"), ["stripe"]);
    // 점으로 시작하는 임포트가 지나는 폴더도 패키지다.
    let user = ("app/main.py", "from .clients.stripe import pay");
    let files = [listed, user, ("app/clients/stripe.py", "def pay(): ..."), ("app/clients/refund.py", "import stripe")];
    assert_eq!(libraries_of(&found(&files), "app/clients/refund.py"), ["stripe"]);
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
fn a_missing_part_of_our_package_is_not_taken_for_a_library() {
    let code = "from app.generated.api import Client\nfrom app.order import f\nimport app.paymnet";
    let files = [
        (".gitignore", "app/generated/"),
        ("app/generated/api.py", "class Client: ..."),
        ("app/order.py", "def f(): ..."),
        ("app/main.py", code),
    ];
    // 프로젝트의 패키지 이름은 의존 목록 파일의 다른 설정에도 나온다.
    for setting in ["known-first-party = ['app']", "packages = [{ include = 'app' }]", "shop = 'app.main:run'"] {
        for package in [Some(("app/__init__.py", "")), None] {
            let listed = [Some(("pyproject.toml", setting)), package].into_iter().flatten();
            let list = found(&files.into_iter().chain(listed).collect::<Vec<_>>());
            assert_eq!(used_by(&list, "app/main.py"), ["1 app/generated/api.py Client", "2 app/order.py f"]);
            assert_eq!(libraries_of(&list, "app/main.py"), Vec::<String>::new(), "{setting}");
            assert_eq!(unresolved(&list), ["app/main.py:3 the module `app.paymnet` is not in the project"]);
        }
    }
    // 그 패키지를 쓰는 다른 곳이 없어도, 디스크에 있는 파일이면 그 파일이다.
    let alone =
        [files[0], files[1], ("pyproject.toml", "shop = 'app.main:run'"), ("app/main.py", "import app.generated.api")];
    assert_eq!(used_by(&found(&alone), "app/main.py"), ["1 app/generated/api.py"]);
    // 표준 라이브러리와 이름이 같은 패키지에서도 같다.
    let named =
        [("app/logging/__init__.py", ""), ("app/user.py", ""), ("app/main.py", "import logging.setup\nimport user")];
    assert_eq!(unresolved(&found(&named)), ["app/main.py:1 the module `logging.setup` is not in the project"]);
}

#[test]
fn a_library_is_taken_before_a_folder_of_the_same_name() {
    let listed = ("requirements.txt", "alembic\nacme-cloud-core");
    let list = found(&[listed, ("alembic/env.py", "from alembic import context"), ("tools/up.py", "import alembic")]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(libraries_of(&list, "alembic/env.py"), ["alembic", "alembic.context"]);
    assert_eq!(libraries_of(&list, "tools/up.py"), ["alembic"]);
    // `__init__.py`가 없는 패키지는 프로젝트와 라이브러리에 나눠 둘 수 있다.
    let cart = ("src/acme/cloud/cart.py", "def f(): ...");
    let main = "src/acme/cloud/main.py";
    for code in [
        "from acme.cloud.core.db import g",
        "from acme.cloud import core\ncore.db.g",
        "import acme.cloud.core\nacme.cloud.core.db.g",
    ] {
        let list = found(&[listed, cart, (main, &format!("from acme.cloud.cart import f\n{code}"))]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        assert_eq!(used_by(&list, main), ["1 src/acme/cloud/cart.py f"], "{code}");
        let libraries = ["acme", "acme.cloud", "acme.cloud.core", "acme.cloud.core.db", "acme.cloud.core.db.g"];
        assert_eq!(libraries_of(&list, main), libraries, "{code}");
    }
    let code = "import acme.cloud.cart\nimport acme.cloud.missing\nfrom acme.cloud import missing";
    let list = found(&[listed, cart, (main, code)]);
    assert_eq!(libraries_of(&list, main), Vec::<String>::new());
    let missing =
        ["2 the module `acme.cloud.missing` is not in the project", "3 `missing` is not defined in `src/acme/cloud`"];
    assert_eq!(unresolved(&list), missing.map(|one| format!("{main}:{one}")));
}

#[test]
fn types_written_for_a_library_are_not_our_code() {
    let list = found(&[
        ("requirements.txt", "stripe\npyyaml\nopencv-python"),
        ("stripe.pyi", "class Charge: ..."),
        ("typings/yaml/nodes.pyi", "class Node: ..."),
        ("typings/cv2/__init__.pyi", ""),
        ("app/pay.py", "from stripe import Charge\nfrom yaml.nodes import Node\nimport cv2"),
    ]);
    assert_eq!(used_by(&list, "app/pay.py"), Vec::<String>::new());
    assert_eq!(libraries_of(&list, "app/pay.py"), ["stripe", "stripe.Charge", "yaml", "yaml.nodes", "yaml.nodes.Node"]);
    // 의존 목록에서 찾지 못한 이름이면 타입을 적어 두었어도 알린다.
    let [unlisted] = &unresolved(&list)[..] else { panic!("{:?}", unresolved(&list)) };
    assert!(unlisted.starts_with("app/pay.py:3 `cv2` is not in the project"), "{unlisted}");
}

#[test]
fn a_file_does_not_import_itself() {
    let list = found(&[("app/clients/redis.py", "import redis")]);
    assert_eq!(list.unresolved.len(), 1);
    // 같은 디렉터리의 다른 파일이 그 파일을 불러와도 그렇다.
    let files = [("requirements.txt", "redis"), ("jobs/cache.py", "import redis"), ("jobs/redis.py", "import redis")];
    let list = found(&files);
    assert_eq!(used_by(&list, "jobs/cache.py"), ["1 jobs/redis.py"]);
    assert_eq!(libraries_of(&list, "jobs/redis.py"), ["redis"]);
}

#[test]
fn code_stands_for_the_stub_beside_it() {
    let list = found(&[
        ("app/a.py", "def f(): ..."),
        ("app/a.pyi", "def f() -> int: ..."),
        // 다른 언어로 만든 모듈은 타입만 적은 파일로 나타난다.
        ("app/b.pyi", "def g() -> int: ..."),
        ("native.pyi", "def h() -> int: ..."),
        ("app/main.py", "from app.a import f\nfrom app.b import g\nfrom native import h"),
    ]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/a.py f", "2 app/b.pyi g", "3 native.pyi h"]);
}

#[test]
fn a_script_without_a_console_is_code_too() {
    let list = found(&[
        ("app/window.pyw", "from app.fee import calc_fee\n"),
        ("app/fee.pyi", "def calc_fee() -> int: ..."),
        ("app/fee.pyw", "def calc_fee(): ...\n"),
    ]);
    assert_eq!(used_by(&list, "app/window.pyw"), ["1 app/fee.pyw calc_fee"]);
}

#[test]
fn a_name_that_is_nowhere_is_not_taken_for_a_library() {
    let users = [("app/a.py", "import shared.log"), ("app/b.py", "import shared, yaml, numpy")];
    let listed = ("pyproject.toml", "[project]\ndependencies = ['PyYAML>=6']  # import numpy");
    let list = found(&[users[0], users[1], listed]);
    assert_eq!(
        unresolved(&list),
        ["app/a.py:1 `shared` is not in the project, the standard library or a list of dependencies such as \
             `pyproject.toml` (if it is a library listed under another name, add the comment `# import shared` to the line that lists it)"]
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
