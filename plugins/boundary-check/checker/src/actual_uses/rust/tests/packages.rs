//! `Cargo.toml`에 적은 것에 따라 크레이트의 이름이 무엇을 가리키는지. 모양은 Cargo 책의 것이다.

use crate::actual_uses::rust::tests::support::{found, libraries_of, unresolved, used_by};

const UNLISTED: &str = "is not in the project, the standard library or the dependencies in `Cargo.toml` (if a package provides it under another name, list it as";

#[test]
fn a_dependency_is_called_by_the_name_the_manifest_gives_it() {
    for (dependencies, name) in [
        ("[dependencies]\nacme-pay = '1'", "acme_pay"),
        ("[dependencies]\nacme-pay = { version = '1', features = ['x'] }", "acme_pay"),
        ("[dependencies.acme-pay]\nversion = '1'", "acme_pay"),
        ("[dependencies]\npay = { package = 'acme-pay', version = '1' }", "pay"),
        ("[dev-dependencies]\nacme-pay = '1'", "acme_pay"),
        ("[dev_dependencies]\nacme-pay = '1'", "acme_pay"),
        ("[target.'cfg(unix)'.dependencies]\nacme-pay = '1'", "acme_pay"),
        ("[target.x86_64-pc-windows-gnu.dev-dependencies]\nacme-pay = '1'", "acme_pay"),
        ("[dependencies]\nacme-pay = { workspace = true }\n[workspace.dependencies]\nacme-pay = '1'", "acme_pay"),
        (
            "[dependencies]\npay.workspace = true\n[workspace.dependencies]\npay = { package = 'acme-pay', version = '1' }",
            "pay",
        ),
        ("[dependencies]\nacme-pay = { path = '../outside' }", "acme_pay"),
    ] {
        let manifest = format!("[package]\nname = 'shop'\nedition = '2024'\n{dependencies}\n");
        let list = found(&[("Cargo.toml", &manifest), ("src/lib.rs", &format!("use {name}::Client;\n"))]);
        assert_eq!(
            (libraries_of(&list, "src/lib.rs"), unresolved(&list)),
            (vec![name.to_owned(), format!("{name}::Client")], vec![]),
            "{dependencies}"
        );
    }
    // 빌드 스크립트의 의존은 빌드 스크립트에서만 부를 수 있다.
    for (dependencies, code_can, script_can) in [
        ("[build-dependencies]\nacme-pay = '1'", false, true),
        ("[target.'cfg(unix)'.build-dependencies]\nacme-pay = '1'", false, true),
        ("[dependencies]\nacme-pay = '1'", true, false),
    ] {
        let manifest = format!("[package]\nname = 'shop'\nedition = '2024'\nbuild = 'make/build.rs'\n{dependencies}\n");
        let code = "fn main() { acme_pay::pay(); }\n";
        let list = found(&[("Cargo.toml", &manifest), ("src/main.rs", code), ("make/build.rs", code)]);
        let can = |file: &str| !libraries_of(&list, file).is_empty();
        assert_eq!((can("src/main.rs"), can("make/build.rs")), (code_can, script_can), "{dependencies}");
        assert_eq!(list.unresolved.len(), 1, "{dependencies}");
    }
}

#[test]
fn a_package_of_the_project_is_followed_into_its_files() {
    let pay = "[package]\nname = 'acme-pay'\nedition = '2024'\n";
    for (root, pay, name) in [
        ("[dependencies]\nacme-pay = { path = 'pay' }", pay.to_owned(), "acme_pay"),
        ("[dependencies]\nacme-pay = { path = './pay/' }", pay.to_owned(), "acme_pay"),
        ("[dependencies]\nacme-pay = { path = '.\\pay' }", pay.to_owned(), "acme_pay"),
        ("[dependencies]\npay = { path = 'pay', package = 'acme-pay' }", pay.to_owned(), "pay"),
        ("[dependencies]\nacme-pay = { path = 'pay' }", format!("{pay}[lib]\nname = 'paylib'\n"), "paylib"),
        (
            "[dependencies]\nacme-pay.workspace = true\n[workspace.dependencies]\nacme-pay = { path = 'pay' }",
            pay.to_owned(),
            "acme_pay",
        ),
        (
            "[dependencies]\nacme-pay = '1'\n[workspace]\n[patch.crates-io]\nacme-pay = { path = 'pay' }",
            pay.to_owned(),
            "acme_pay",
        ),
        (
            "[dependencies]\npay = { package = 'acme-pay', version = '1' }\n[workspace]\n[patch.crates-io]\nother = { package = 'acme-pay', path = 'pay' }",
            pay.to_owned(),
            "pay",
        ),
        (
            "[dependencies]\nacme-pay = '1'\n[workspace]\n[replace]\n'acme-pay:1.0.0' = { path = 'pay' }",
            pay.to_owned(),
            "acme_pay",
        ),
    ] {
        let manifest = format!("[package]\nname = 'shop'\nedition = '2024'\n{root}\n");
        let list = found(&[
            ("Cargo.toml", &manifest),
            ("src/lib.rs", &format!("use {name}::client::Client;\n")),
            ("pay/Cargo.toml", &pay),
            ("pay/src/lib.rs", "pub mod client;\n"),
            ("pay/src/client.rs", "pub struct Client;\n"),
        ]);
        assert_eq!(
            (used_by(&list, "src/lib.rs"), unresolved(&list)),
            (vec!["1 pay/src/client.rs Client".to_owned()], vec![]),
            "{root}"
        );
    }
}

#[test]
fn members_of_a_workspace_use_what_the_workspace_sets() {
    let list = found(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = ['app', 'pay']\n[workspace.package]\nedition = '2015'\n[workspace.dependencies]\nacme-pay = { path = 'pay' }\n",
        ),
        (
            "app/Cargo.toml",
            "[package]\nname = 'app'\nedition.workspace = true\n[dependencies]\nacme-pay.workspace = true\n",
        ),
        ("app/src/lib.rs", "extern crate acme_pay;\nmod order;\nmod user;\n"),
        (
            "app/src/user.rs",
            "use order::place;\nuse ::order::cancel;\nuse acme_pay::pay;\nfn f() { ::order::place(); ::acme_pay::pay(); }\n",
        ),
        ("app/src/order.rs", "pub fn place() {}\npub fn cancel() {}\n"),
        ("pay/Cargo.toml", "[package]\nname = 'acme-pay'\nedition = '2024'\nworkspace = '..'\n"),
        ("pay/src/lib.rs", "pub fn pay() {}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(
        used_by(&list, "app/src/user.rs"),
        ["1 app/src/order.rs place", "2 app/src/order.rs cancel", "3 pay/src/lib.rs pay"]
    );
}

#[test]
fn a_member_follows_the_workspace_it_names() {
    // 위의 디렉터리에 없는 워크스페이스도 가리킬 수 있다.
    let used = |edition: &str, place: &str| {
        let root = format!(
            "[workspace]\nmembers = ['../app']\n[workspace.package]\nedition = '{edition}'\n[workspace.dependencies]\nacme-pay = {{ path = '../pay' }}\n"
        );
        let list = found(&[
            ("root/Cargo.toml", &root),
            (
                "app/Cargo.toml",
                &format!(
                    "[package]\nname = 'app'\nedition.workspace = true\nworkspace = '{place}'\n[dependencies]\nacme-pay.workspace = true\n"
                ),
            ),
            ("app/src/lib.rs", "extern crate acme_pay;\nmod order;\nmod user;\n"),
            ("app/src/order.rs", "pub fn place() {}\n"),
            ("app/src/user.rs", "use acme_pay::pay;\nmod order;\nuse order::place;\n"),
            ("app/src/user/order.rs", "pub fn place() {}\n"),
            ("pay/Cargo.toml", "[package]\nname = 'acme-pay'\n"),
            ("pay/src/lib.rs", "pub fn pay() {}\n"),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new());
        used_by(&list, "app/src/user.rs")
    };
    for place in ["../root", "..\\root"] {
        assert_eq!(used("2015", place), ["1 pay/src/lib.rs pay", "3 app/src/order.rs place"], "{place}");
        assert_eq!(used("2021", place), ["1 pay/src/lib.rs pay", "3 app/src/user/order.rs place"], "{place}");
    }
}

#[test]
fn crates_start_where_the_manifest_says() {
    let list = found(&[
        (
            "Cargo.toml",
            "[package]\nname = 'shop-app'\nedition = '2024'\n[lib]\nname = 'shop'\npath = 'code/start.rs'\n[[bin]]\nname = 'run'\npath = 'tools/run.rs'\n",
        ),
        ("code/start.rs", "pub mod order;\n"),
        ("code/order.rs", "pub fn place() {}\n"),
        ("tools/run.rs", "mod help;\nfn main() { shop::order::place(); help::show(); }\n"),
        ("tools/help.rs", "pub fn show() { crate::main(); }\n"),
        ("src/bin/check.rs", "fn main() {}\n"),
        ("src/bin/serve/main.rs", "fn main() {}\n"),
        (
            "tests/programs.rs",
            "#[test]\nfn f() {\n    env!(\"CARGO_BIN_EXE_run\");\n    env!(\"CARGO_BIN_EXE_check\");\n    env!(\"CARGO_BIN_EXE_serve\");\n    \
             env!(\"CARGO_BIN_EXE_none\");\n    env!(\"HOME\");\n}\n",
        ),
    ]);
    assert_eq!(used_by(&list, "tools/run.rs"), ["2 code/order.rs place", "2 tools/help.rs show"]);
    assert_eq!(used_by(&list, "tools/help.rs"), ["1 tools/run.rs main"]);
    assert_eq!(
        used_by(&list, "tests/programs.rs"),
        ["3 tools/run.rs (test)", "4 src/bin/check.rs (test)", "5 src/bin/serve/main.rs (test)"]
    );
    assert_eq!(unresolved(&list), ["tests/programs.rs:6 the package has no program named `none`"]);
}

/// `src/lib.rs`의 `order::place`를 `crate`로 부르는 `file`이, `package`를 적은 패키지에서 크레이트의 시작인지. 시작이 아니면
/// 이어지는 `mod`가 없다고 알린다.
fn is_start(package: &str, file: &str) -> bool {
    let manifest = format!("[package]\nname = 'shop'\n{package}\n");
    let list = found(&[("Cargo.toml", &manifest), (file, "fn f() { crate::missing(); }\n")]);
    let [reported] = &unresolved(&list)[..] else { panic!("{package}, {file}: {:?}", unresolved(&list)) };
    !reported.contains("no `mod` in the project leads to this file")
}

#[test]
fn crates_start_where_cargo_looks_for_them() {
    let latest = "edition = '2024'";
    for file in [
        "src/lib.rs",
        "src/main.rs",
        "src/bin/a.rs",
        "src/bin/a/main.rs",
        "tests/a.rs",
        "tests/a/main.rs",
        "examples/a.rs",
        "examples/a/main.rs",
        "benches/a.rs",
        "benches/a/main.rs",
        "build.rs",
    ] {
        assert!(is_start(latest, file), "{file}");
    }
    for file in ["src/a.rs", "tests/a/b.rs", "src/bin/a/b.rs", "examples/a/mod.rs", "other/lib.rs"] {
        assert!(!is_start(latest, file), "{file}");
    }
    // 스스로 찾지 않게 하면 적은 것만 시작이고, 경로를 적지 않은 것은 이름으로 찾는다.
    for (off, kind, folder) in [
        ("autobins", "bin", "src/bin"),
        ("autotests", "test", "tests"),
        ("autoexamples", "example", "examples"),
        ("autobenches", "bench", "benches"),
    ] {
        let package = format!("{latest}\n{off} = false");
        let file = format!("{folder}/a.rs");
        assert!(!is_start(&package, &file), "{off}");
        assert!(is_start(&format!("{package}\n[[{kind}]]\nname = 'a'"), &file), "{off}");
        assert!(is_start(&format!("{package}\n[[{kind}]]\nname = 'b'\npath = 'other/b.rs'"), "other/b.rs"), "{off}");
        // 첫 에디션에서는 하나라도 적으면 나머지를 찾지 않는다.
        assert!(is_start("", &file), "{off}");
        assert!(!is_start(&format!("[[{kind}]]\nname = 'b'"), &file), "{off}");
        assert!(is_start(&format!("{latest}\n[[{kind}]]\nname = 'b'"), &file), "{off}");
    }
    assert!(!is_start(&format!("{latest}\nbuild = false"), "build.rs"));
    assert!(!is_start(&format!("{latest}\nautolib = false"), "src/lib.rs"));
    assert!(is_start(&format!("{latest}\nautolib = false\n[lib]\nname = 'shop'"), "src/lib.rs"));
}

#[test]
fn the_first_edition_reads_a_use_from_the_start_of_the_crate() {
    // `edition`을 적지 않으면 첫 에디션이다.
    let list = found(&[
        ("Cargo.toml", "[package]\nname = 'shop'\n"),
        ("src/lib.rs", "mod order;\nmod user;\n"),
        ("src/order.rs", "pub mod refund;\npub fn place() {}\n"),
        ("src/order/refund.rs", "pub fn pay() {}\n"),
        (
            "src/user.rs",
            "use order::place;\nuse order::*;\nfn f() { place(); refund::pay(); }\npub(in order) fn g() {}\n",
        ),
    ]);
    assert_eq!(
        (used_by(&list, "src/user.rs"), unresolved(&list)),
        (vec!["1 src/order.rs place".to_owned(), "3 src/order/refund.rs pay".to_owned()], vec![])
    );
}

#[test]
fn an_unknown_crate_is_reported_once_for_the_project() {
    let list = found(&[
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", "\nuse crypto::digest;\nuse crypto::mac::Mac;\nfn f() { digest(); crypto::other(); }\n"),
        ("src/b.rs", "use crypto::digest;\n"),
    ]);
    assert_eq!(unresolved(&list), [format!("src/a.rs:2 `crypto` {UNLISTED} `crypto = {{ package = \"...\" }}`)")]);
    // `::`로 시작하는 경로는 모듈이 아니라 크레이트의 이름이다. 첫 에디션에서만 모듈의 이름이기도 하다.
    let list =
        found(&[("src/lib.rs", "mod order;\nfn f() { ::order::place(); }\n"), ("src/order.rs", "pub fn place() {}\n")]);
    assert_eq!(unresolved(&list), [format!("src/lib.rs:2 `order` {UNLISTED} `order = {{ package = \"...\" }}`)")]);
}

#[test]
fn a_file_of_a_package_that_is_not_in_the_project_is_reported() {
    let load = "const A: &str = include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/rates.json\"));\n";
    let list = found(&[
        ("pay/Cargo.toml", "[package]\nname = 'pay'\n"),
        ("pay/src/lib.rs", load),
        ("pay/rates.json", ""),
        ("src/lib.rs", load),
        ("rates.json", ""),
    ]);
    assert_eq!(used_by(&list, "pay/src/lib.rs"), ["1 pay/rates.json"]);
    assert_eq!(used_by(&list, "src/lib.rs"), Vec::<String>::new());
    let reason = "the file it loads is found from the package, but no `Cargo.toml` in the project is above it";
    assert_eq!(unresolved(&list), [format!("src/lib.rs:1 {reason}")]);
}

#[test]
fn a_member_may_depend_on_the_package_of_the_workspace() {
    let list = found(&[
        (
            "Cargo.toml",
            "[package]\nname = 'shop'\nedition = '2024'\n[workspace]\n[workspace.dependencies]\nshop = { path = '' }\n",
        ),
        ("src/lib.rs", "pub mod order;\n"),
        ("src/order.rs", "pub fn place() {}\n"),
        ("tool/Cargo.toml", "[package]\nname = 'tool'\nedition = '2024'\n[dependencies]\nshop.workspace = true\n"),
        ("tool/src/main.rs", "fn main() { shop::order::place(); }\n"),
    ]);
    assert_eq!(
        (used_by(&list, "tool/src/main.rs"), unresolved(&list)),
        (vec!["1 src/order.rs place".to_owned()], vec![])
    );
}

#[test]
fn a_dependency_that_is_not_where_the_manifest_says_is_reported() {
    let reported = |dependencies: &str| {
        let manifest = format!("[package]\nname = 'shop'\nedition = '2024'\n{dependencies}\n");
        let program = ("tool/src/main.rs", "fn main() {}\n");
        unresolved(&found(&[
            ("Cargo.toml", &manifest),
            ("src/lib.rs", "use pay::Client;\n"),
            ("tool/Cargo.toml", "[package]\nname = 'tool'\n"),
            program,
        ]))
    };
    let lost = |place: &str| {
        [format!("Cargo.toml the dependency `pay` is in `{place}`, where the project has no library crate")]
    };
    assert_eq!(reported("[dependencies]\npay = { path = 'vendor/pay' }"), lost("vendor/pay"));
    assert_eq!(reported("[target.'cfg(unix)'.dev-dependencies]\npay = { path = 'tool' }"), lost("tool"));
    assert_eq!(
        reported("[build-dependencies]\npay = { path = 'vendor/pay' }\n[dependencies]\npay = '1'"),
        lost("vendor/pay")
    );
    // 프로젝트 밖의 것은 외부 라이브러리와 같다.
    for outside in ["{ path = '../pay' }", "{ path = '/pay' }", "'1'"] {
        assert_eq!(reported(&format!("[dependencies]\npay = {outside}")), Vec::<String>::new(), "{outside}");
    }
}

#[test]
fn what_a_member_takes_from_a_workspace_outside_the_project_is_reported() {
    let member = "[package]\nname = 'app'\nedition.workspace = true\n";
    let reason = |names: &str| {
        [format!(
            "app/Cargo.toml no workspace in the project lists these dependencies, so what they are is unknown: {names}"
        )]
    };
    let check = |root: &[(&str, &str)], manifest: &str, expected: &[String]| {
        let list = found(
            &[
                root,
                &[
                    ("app/Cargo.toml", manifest),
                    ("app/src/lib.rs", "mod order;\nmod user;\n"),
                    ("app/src/order.rs", "pub fn place() {}\n"),
                    // 첫 에디션이면 크레이트의 시작에 있는 `order`를 가리킨다.
                    ("app/src/user.rs", "mod order;\nuse order::place;\n"),
                    ("app/src/user/order.rs", "pub fn place() {}\n"),
                ],
            ]
            .concat(),
        );
        assert_eq!(unresolved(&list), expected, "{manifest}");
        assert_eq!(used_by(&list, "app/src/user.rs"), ["2 app/src/user/order.rs place"], "{manifest}");
    };
    let inherits = "[dependencies]\npay.workspace = true\nserde = '1'\n[dev-dependencies]\nacme = { workspace = true }\npay = { workspace = true }\n";
    check(&[], &format!("{member}{inherits}"), &reason("`acme`, `pay`"));
    // 프로젝트에 있어도 그 의존을 적지 않았으면 같다.
    let root = ("Cargo.toml", "[workspace]\n[workspace.dependencies]\nacme = '1'\n");
    check(&[root], &format!("{member}{inherits}"), &reason("`pay`"));
    check(&[root], &format!("{member}workspace = '../../root'\n{inherits}"), &reason("`acme`, `pay`"));
    // 물려받은 의존이 없으면 알릴 것이 없다.
    check(&[], &format!("{member}[dependencies]\nserde = '1'\n"), &[]);
}

#[test]
fn a_manifest_that_cannot_be_read_is_reported() {
    let list = found(&[
        ("Cargo.toml", "[package\n"),
        ("src/lib.rs", "mod a;\nfn f() { a::g(); }\n"),
        ("src/a.rs", "pub fn g() {}\n"),
    ]);
    assert_eq!(used_by(&list, "src/lib.rs"), ["2 src/a.rs g"]);
    let reported = unresolved(&list);
    assert!(reported.len() == 1 && reported[0].starts_with("Cargo.toml the package cannot be read ("), "{reported:?}");
}
