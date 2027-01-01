//! 프로젝트의 모듈과 라이브러리의 이름이 같을 때, 가져가는 이름까지 보고 어느 쪽인지 고르는지.

use crate::actual_uses::python::tests::support::{found, libraries_of, mentioned_by, unresolved, used_by};

const EMPTY: &str = "";

#[test]
fn a_name_our_module_does_not_have_comes_from_a_library() {
    let files = [
        ("app/__init__.py", EMPTY),
        ("app/backends/__init__.py", EMPTY),
        ("app/backends/redis.py", "class Backend: ..."),
        ("app/backends/json.py", "def to_text(): ..."),
        ("app/store.py", "from app.backends.redis import Backend"),
    ];
    for code in [
        "from redis import Redis",
        "import redis\nredis.Redis()",
        "import redis as client\nclient.Redis()",
        "from redis.client import Redis",
    ] {
        let code = format!("{code}\nimport json\njson.dumps(1)");
        let list = found(&[&files[..], &[("app/main.py", &code)]].concat());
        assert_eq!(used_by(&list, "app/main.py"), Vec::<String>::new(), "{code}");
        assert_eq!(libraries_of(&list, "app/main.py"), ["json", "json.dumps"], "{code}");
        // 의존 목록에 없는 라이브러리는 이름마다 한 번 알리고, 이름이 같은 모듈이 있으면 함께 적는다.
        let [unlisted] = &unresolved(&list)[..] else { panic!("{code}: {:?}", unresolved(&list)) };
        assert!(unlisted.contains("it is unclear whether it means `app/backends/redis.py`"), "{unlisted}");
    }
    // 패키지가 아닌 디렉터리에 있는 모듈도 같다.
    let wrapper = ("tools/redis.py", "class Backend: ...");
    let list = found(&[wrapper, ("app/main.py", "from redis import Redis")]);
    assert_eq!(used_by(&list, "app/main.py"), Vec::<String>::new());
    // 여러 낱말로 된 이름이 끝까지 맞으면, 그 모듈에 없는 이름을 가져온 것이다.
    let list = found(&[wrapper, ("app/main.py", "from tools.redis import Redis")]);
    assert_eq!(used_by(&list, "app/main.py"), ["1 tools/redis.py"]);
    assert_eq!(unresolved(&list), ["app/main.py:1 `Redis` is not defined in `tools/redis.py`"]);
}

#[test]
fn a_name_that_may_be_ours_is_reported_with_the_modules_it_may_mean() {
    let report = |files: &[(&str, &str)]| {
        let list = found(files);
        let [unlisted] = &unresolved(&list)[..] else { panic!("{:?}", unresolved(&list)) };
        unlisted.clone()
    };
    let code = "import redis\nredis.Redis()";
    let (far, near) = (("clients/redis.py", "class Backend: ..."), ("app/worker/redis.py", "class Backend: ..."));
    // 라이브러리를 감싸는 파일에서는 자기 자신을 적지 않는다.
    for wrapper in ["app/redis.py", "app/redis/__init__.py"] {
        let alone = report(&[(wrapper, code)]);
        assert!(alone.contains("`redis` is not in the project, the standard library"), "{alone}");
        let beside = report(&[(wrapper, code), far]);
        assert!(beside.contains("it is unclear whether it means `clients/redis.py` in the project"), "{beside}");
    }
    // 여럿이면, 프로젝트의 모듈로 볼 때 고를 것을 적는다.
    let closest = report(&[("app/worker/run.py", code), far, near]);
    assert!(closest.contains("it is unclear whether it means `app/worker/redis.py` in the project"), "{closest}");
    let equal = report(&[("run.py", code), ("a/redis.py", near.1), ("b/redis.py", near.1)]);
    assert!(
        equal.contains("it is unclear whether it means any of `a/redis.py`, `b/redis.py` in the project"),
        "{equal}"
    );
}

#[test]
fn a_package_is_a_base_when_it_has_what_is_taken() {
    // 스크립트를 직접 실행하면 그 디렉터리가 기준이 된다. 패키지로도 쓰이는 디렉터리에서도 그렇다.
    let files = [
        ("tools/__init__.py", EMPTY),
        ("tools/common.py", "def run(): ..."),
        ("tools/json.py", "def to_text(): ..."),
        ("tools/redis.py", "def connect(): ..."),
        ("tools/late.py", EMPTY),
        ("requirements.txt", "redis"),
        ("tests/test_common.py", "from tools.common import run"),
        ("app/main.py", "import json\nfrom redis import Redis\njson.dumps(1)"),
    ];
    let code = "from common import run\nimport json\njson.to_text()\nfrom redis import connect\nimport late";
    let list = found(&[&files[..], &[("tools/build.py", code)]].concat());
    let own = ["1 tools/common.py run", "3 tools/json.py to_text", "4 tools/redis.py connect", "5 tools/late.py"];
    assert_eq!(used_by(&list, "tools/build.py"), own);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    // 같은 이름이라도 가져가는 것이 다르면 라이브러리다.
    assert_eq!(used_by(&list, "app/main.py"), Vec::<String>::new());
    assert_eq!(libraries_of(&list, "app/main.py"), ["json", "redis", "redis.Redis", "json.dumps"]);
    // 그곳을 기준으로 불러오는 것이 확실한 이름이 없으면, 라이브러리의 이름은 가져가는 것이 있어도 라이브러리다.
    let list =
        found(&[&files[..], &[("tools/build.py", "import json\njson.to_text()\nfrom redis import connect")]].concat());
    assert_eq!(used_by(&list, "tools/build.py"), Vec::<String>::new());
}

#[test]
fn a_listed_name_is_ours_unless_what_is_taken_is_missing() {
    // 저장소 안의 다른 패키지도 의존 목록에 적힌다.
    let listed = ("requirements.txt", "shop");
    for (shop, code) in [
        ("def add(): ...", "from shop import add"),
        // 인자로 가려지거나 다른 모듈에도 붙인 이름의 속성은, 모듈에서 가져가는 것인지 알 수 없다.
        ("def add(): ...", "import shop\ndef total(shop): return shop.price"),
        (
            "def add(): ...",
            "def f():\n    import json as m\n    m.dumps(1)\ndef g():\n    import shop as m\n    m.add()",
        ),
        // 모든 모듈에 있는 이름이나 실행해야 정해지는 이름은, 라이브러리의 것이라는 근거가 아니다.
        ("def add(): ...", "import shop\nshop.__file__"),
        ("def __getattr__(name): ...", "from shop import Cart"),
        ("from outside import *", "from shop import Cart"),
    ] {
        let list = found(&[listed, ("packages/shop/src/shop.py", shop), ("app/main.py", code)]);
        assert!(!libraries_of(&list, "app/main.py").contains(&"shop".to_owned()), "{shop} {code}");
        let used = used_by(&list, "app/main.py");
        assert!(used.iter().any(|one| one.contains("packages/shop/src/shop.py")), "{shop} {code}: {used:?}");
    }
    for (shop, code) in [
        ("def add(): ...", "from shop import Cart"),
        ("def add(): ...", "import shop as s\ns.Cart()"),
        ("def add(): ...", "from shop import Cart, add"),
        ("from shop import Cart", "from shop import Cart"),
        ("from shop import *\ndef add(): ...", "from shop import Cart, add"),
    ] {
        let list = found(&[listed, ("examples/shop.py", shop), ("app/main.py", code)]);
        assert_eq!(used_by(&list, "app/main.py"), Vec::<String>::new(), "{shop} {code}");
        assert!(libraries_of(&list, "app/main.py").contains(&"shop".to_owned()), "{shop} {code}");
    }
    // 앞부분이 프로젝트의 패키지이면 라이브러리일 수 없으므로, 그 모듈에 없는 이름이라고 알린다.
    let shop = [("packages/shop/src/shop/__init__.py", EMPTY), ("packages/shop/src/shop/cart.py", "def add(): ...")];
    let list = found(&[&shop[..], &[listed, ("app/main.py", "from shop.cart import missing")]].concat());
    assert_eq!(
        unresolved(&list),
        ["app/main.py:1 the module `shop.cart` in the project does not have the names taken from it"]
    );
}

#[test]
fn a_listed_name_inside_a_package_is_ours_only_when_it_has_what_is_taken() {
    for (package, code, is_ours) in [
        ("from torch.ops import tensor", "from torch import tensor", true),
        (EMPTY, "from torch import ops\nops.tensor()", true),
        (EMPTY, "import torch", false),
    ] {
        let code = format!("from helper import run\n{code}");
        let list = found(&[
            ("requirements.txt", "torch"),
            ("lib/__init__.py", EMPTY),
            ("lib/helper.py", "def run(): ..."),
            ("lib/torch/__init__.py", package),
            ("lib/torch/ops.py", "def tensor(): ..."),
            ("lib/main.py", &code),
        ]);
        assert_eq!(libraries_of(&list, "lib/main.py").is_empty(), is_ours, "{code}");
    }
}

#[test]
fn what_a_module_takes_from_its_namesake_is_not_its_own() {
    for wrapper in
        ["from torch import tensor", "from torch import *", "from torch.ops import tensor", "import torch as tensor"]
    {
        for file in ["lib/torch.py", "lib/torch/__init__.py"] {
            let list =
                found(&[("lib/__init__.py", EMPTY), (file, wrapper), ("lib/main.py", "from torch import tensor")]);
            assert_eq!(used_by(&list, "lib/main.py"), Vec::<String>::new(), "{file} {wrapper}");
        }
    }
    // 같은 기준에서 찾을 수 있으면 그 패키지의 것이다.
    for package in
        ["from torch.ops import tensor", "from torch.ops import *", "from .ops import *", "from .ops import tensor"]
    {
        let files = [
            ("lib/__init__.py", EMPTY),
            ("lib/torch/__init__.py", package),
            ("lib/torch/ops.py", "def tensor(): ..."),
            ("lib/main.py", "from torch import tensor"),
        ];
        assert_eq!(used_by(&found(&files), "lib/main.py"), ["1 lib/torch/ops.py tensor"], "{package}");
    }
}

#[test]
fn what_cannot_be_told_from_the_code_is_no_evidence() {
    // 실행해야 정해지는 이름이나 모든 모듈에 있는 이름은, 그 모듈의 것이라는 근거도 아니라는 근거도 아니다.
    for (module, code) in [
        ("def __getattr__(name): ...", "from shop import Cart"),
        ("from outside import *", "from shop import Cart"),
        ("X = 1", "import shop\nshop.__version__"),
    ] {
        let files = [("lib/__init__.py", EMPTY), ("lib/shop.py", module), ("lib/main.py", code)];
        assert_eq!(used_by(&found(&files), "lib/main.py"), Vec::<String>::new(), "{module}");
        // 패키지가 아닌 디렉터리는 보통 기준이므로, 아니라는 근거가 없으면 그곳의 모듈이다.
        let used = used_by(&found(&files[1..]), "lib/main.py");
        assert!(used.iter().any(|one| one.contains("lib/shop.py")), "{module}: {used:?}");
    }
}

#[test]
fn a_module_that_climbs_above_the_base_cannot_be_imported_from_it() {
    let files = [("lib/__init__.py", EMPTY), ("lib/base.py", "X = 1"), ("lib/main.py", "from torch import tensor")];
    for (file, climbing) in [
        ("lib/torch.py", "from .base import X\n"),
        ("lib/torch/__init__.py", "from ..base import X\n"),
        ("lib/torch/__init__.py", "from ... import other\n"),
    ] {
        let list = found(&[&files[..], &[(file, &format!("{climbing}def tensor(): ..."))]].concat());
        assert_eq!(used_by(&list, "lib/main.py"), Vec::<String>::new(), "{file}");
    }
    // 불러오는 방법에 따라 다른 쪽을 고르는 코드는 어느 쪽으로도 불러올 수 있다.
    let either = "try:\n    from .base import X\nexcept ImportError:\n    from base import X\ndef tensor(): ...";
    let inside = "from .ops import X\ndef tensor(): ...";
    for (file, code) in [("lib/torch.py", either), ("lib/torch/__init__.py", inside)] {
        let list = found(&[&files[..], &[(file, code), ("lib/torch/ops.py", "X = 1")]].concat());
        assert_eq!(used_by(&list, "lib/main.py"), [format!("1 {file} tensor")]);
    }
}

#[test]
fn the_place_that_has_what_is_taken_comes_first() {
    let tools = [("x/tool.py", "def g(): ..."), ("y/tool.py", "def f(): ...")];
    let list = found(&[&tools[..], &[("main.py", "from tool import f")]].concat());
    assert_eq!(used_by(&list, "main.py"), ["1 y/tool.py f"]);
    // 모두 있으면 패키지의 안보다 밖을, 그다음으로 가까운 곳을 고른다.
    let code = "def f(): ...";
    let files = [
        ("app/__init__.py", EMPTY),
        ("app/tool.py", code),
        ("src/tool.py", code),
        ("app/main.py", "from tool import f"),
    ];
    assert_eq!(used_by(&found(&files), "app/main.py"), ["1 src/tool.py f"]);
    let files = [("a/src/tool.py", code), ("b/src/tool.py", code), ("a/tests/test_tool.py", "from tool import f")];
    assert_eq!(used_by(&found(&files), "a/tests/test_tool.py"), ["1 a/src/tool.py f"]);
    // 배포 단위의 폴더가 아니라, 그 안의 패키지다.
    let list = found(&[
        ("dev/tool/tests/test_cli.py", EMPTY),
        ("dev/tool/src/tool/__init__.py", "def f(): ..."),
        ("dev/run.py", "from tool import f"),
    ]);
    assert_eq!(used_by(&list, "dev/run.py"), ["1 dev/tool/src/tool/__init__.py f"]);
}

#[test]
fn our_own_name_is_not_a_library_though_a_similar_one_is_listed() {
    let list = found(&[
        ("pyproject.toml", "[project]\nname = 'shop'\ndependencies = ['shop-plugin']"),
        ("shop/__init__.py", "X = 1"),
        ("tool.py", "from shop import X"),
        ("main.py", "from shop import missing"),
    ]);
    assert_eq!(libraries_of(&list, "main.py"), Vec::<String>::new());
    assert_eq!(unresolved(&list), ["main.py:1 `missing` is not defined in `shop/__init__.py`"]);
}

#[test]
fn the_running_script_is_not_a_module_of_ours() {
    let list = found(&[("app/__main__.py", "X = 1"), ("app/reload.py", "import __main__\n__main__.__spec__")]);
    assert_eq!(used_by(&list, "app/reload.py"), Vec::<String>::new());
    assert_eq!(unresolved(&list), Vec::<String>::new());
}

#[test]
fn a_text_that_fits_only_inside_a_package_is_a_mention() {
    let files = [
        ("crawl/__init__.py", EMPTY),
        ("crawl/pipelines.py", "class Clean: ..."),
        ("crawl/run.py", "from crawl.pipelines import Clean"),
    ];
    let setting = "STEPS = ['pipelines.Clean']";
    let list = found(&[&files[..], &[("crawl/settings.py", setting)]].concat());
    assert_eq!(used_by(&list, "crawl/settings.py"), Vec::<String>::new());
    assert_eq!(mentioned_by(&list, "crawl/settings.py"), ["1 crawl/pipelines.py"]);
    let list = found(&[&files[..], &[("crawl/settings.py", "assert key == 'pipelines.Clean'")]].concat());
    assert_eq!(mentioned_by(&list, "crawl/settings.py"), Vec::<String>::new());
    // 그 디렉터리를 기준으로 불러오는 곳이 있으면, 글로 적은 이름도 그곳의 것이다.
    let list = found(
        &[&files[..], &[("crawl/settings.py", setting), ("crawl/go.py", "from pipelines import Clean")]].concat(),
    );
    assert_eq!(used_by(&list, "crawl/settings.py"), ["1 crawl/pipelines.py Clean"]);
}
