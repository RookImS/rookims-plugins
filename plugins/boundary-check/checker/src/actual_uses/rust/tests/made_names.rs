//! 매크로가 만드는 이름을 맞게 짐작하는지. 만드는 코드는 펼쳐야 알 수 있으므로, 매크로를 부르거나 붙인 곳에 적힌 것으로 짐작한다.

use crate::actual_uses::rust::tests::support::{found, libraries_of, unresolved, used_by};

/// `src/user.rs`에 `code`를 적은 프로젝트에서, 그 파일이 쓰는 것과 알아내지 못한 곳.
fn uses_of(code: &str) -> (Vec<String>, Vec<String>) {
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        ("src/shape.rs", "pub struct Size;\npub const LIMIT: u8 = 3;\n"),
        ("src/user.rs", code),
    ]);
    (used_by(&list, "src/user.rs"), unresolved(&list))
}

#[test]
fn names_defined_through_a_macro_belong_to_the_file_that_calls_it() {
    let names = |made: &str, name: &str| {
        let list = found(&[
            ("src/lib.rs", "mod made;\nmod user;\n"),
            ("src/made.rs", made),
            ("src/part.rs", "pub fn part() {}\n"),
            ("src/user.rs", &format!("use crate::made::{name};\n")),
        ]);
        (used_by(&list, "src/user.rs"), unresolved(&list))
    };
    for (made, name) in [
        ("acme_pay::id_type!(OrderId);", "OrderId"),
        ("acme_pay::lazy! { pub static ref OrderId: u8 = 1; }", "OrderId"),
        ("thread_local! { pub static OrderId: u8 = const { 1 }; }", "OrderId"),
        ("thread_local!(pub static OrderId: u8 = 1);", "OrderId"),
        ("acme_pay::if_any! { if #[cfg(unix)] { pub struct OrderId; } else { pub struct Other; } }", "OrderId"),
        ("#[derive(acme_pay::Builder)]\npub struct Order;", "OrderBuilder"),
        ("#[acme_pay::mock]\npub trait Order {}", "MockOrder"),
        ("#[derive(acme_pay::Module)]\npub struct Order;", "order"),
        ("#[derive(acme_pay::Parser)]\npub struct Order;", "Rule"),
        ("#[derive(acme_pay::Errors)]\npub enum Failure { NotPaid }", "NotPaid"),
        ("pub struct Order;\n#[acme_pay::extend]\nimpl Order {}", "Anything"),
        ("acme_pay::include_schema!();", "Anything"),
        ("acme_pay::pin! { pub struct Order; }", "Anything"),
        ("#[acme_pay::bridge]\npub mod order { extern \"C\" {} }", "order::Anything"),
    ] {
        let short = name.rsplit("::").next().unwrap();
        assert_eq!(names(made, name), (vec![format!("1 src/made.rs {short}")], vec![]), "{made}");
    }
    for (made, name) in [
        ("#[derive(Debug, Clone)]\npub struct Order;", "OrderBuilder"),
        ("macro_rules! order { () => {}; }", "order_id"),
        ("#[cfg(windows)]\ncompile_error!(\"no\");", "Anything"),
    ] {
        let (used, reported) = names(made, name);
        assert_eq!((used, reported.len()), (vec!["1 src/made.rs".to_owned()], 1), "{made}");
    }
    // 매크로가 만든 모듈의 이름을 모두 가져오면, 다른 데에 없는 이름은 거기에서 온 것으로 본다.
    let list = found(&[
        ("src/lib.rs", "mod made;\nmod user;\n"),
        ("src/made.rs", "acme_pay::schema!(table);\npub mod kind {}\n"),
        ("src/user.rs", "use crate::made::table::*;\nuse crate::made::kind::*;\nfn f(_: Row, _: Vec<u8>) {}\n"),
    ]);
    let expected = ["1 src/made.rs table", "3 src/made.rs Row"].map(str::to_owned).to_vec();
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (expected, vec![]));
    // 빌드할 때 만드는 파일을 넣은 모듈에 없는 이름은 그 파일에 있을 것이다. 알리는 것은 넣는 곳에서 한 번이면 된다.
    let made = "include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));";
    assert_eq!(names(made, "Anything").0, ["1 src/made.rs Anything"]);
    assert_eq!(names(made, "Anything").1, ["src/made.rs:1 the file it loads is made while the package is built"]);
    // `cfg_if!` 안의 `use`와 `mod`도 이 파일의 것이다.
    let list = found(&[
        ("src/lib.rs", "acme_pay::if_any! { if #[cfg(unix)] { mod part; pub use part::part; } }\nmod user;\n"),
        ("src/part.rs", "pub fn part() {}\n"),
        ("src/user.rs", "use crate::part::part;\nuse crate::part as whole;\n"),
    ]);
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (vec!["1 src/part.rs part".to_owned()], vec![]));
}

#[test]
fn a_word_a_macro_receives_is_not_taken_for_a_name_another_macro_may_make() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod shape;\nmod user;\n"),
            ("src/shape/mod.rs", "mod made;\nmod kind;\npub use kind::*;\npub use made::*;\n"),
            ("src/shape/kind.rs", "#[derive(acme_pay::Row)]\npub struct Argument;\n"),
            (
                "src/shape/made.rs",
                "acme_pay::made!();\nacme_pay::lazy! { pub static ref LIMIT: u8 = 1; }\nacme_pay::all! { => acme_pay::lazy!(COUNT) }\n",
            ),
            ("src/user.rs", &format!("use crate::shape::*;\n{code}\n")),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        used_by(&list, "src/user.rs")
    };
    // 낱말 하나는 경로가 아닐 수 있다. 정의한 곳도 모르면서 매크로가 만들었으리라고 볼 까닭이 없다.
    for code in [
        "#[derive(serde::Serialize)]\n#[serde(rename = \"argument\")]\nstruct A;",
        "fn f() { acme_pay::ask!(x if word => 1); }",
        "fn f() { assert!(matches!(1, argument if argument > 0)); }",
    ] {
        assert_eq!(used(code), ["1 src/shape/mod.rs"], "{code}");
    }
    // 매크로가 받은 것에 그 이름이 적혀 있거나, 코드에 적힌 이름이면 센다.
    assert_eq!(used("fn f() { println!(\"{}\", LIMIT); }"), ["2 src/shape/made.rs LIMIT"]);
    assert_eq!(used("fn f() { println!(\"{}\", COUNT); }"), ["2 src/shape/made.rs COUNT"]);
    assert_eq!(used("fn f(_: ArgumentRow) {}"), ["2 src/shape/kind.rs ArgumentRow"]);
}

#[test]
fn a_word_is_not_taken_for_a_name_of_a_library_whose_names_are_all_brought_in() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "#[macro_use]\nextern crate acme_pay;\nmod prelude;\nmod user;\n"),
            ("src/prelude.rs", "pub use serde::prelude::*;\n"),
            ("src/user.rs", &format!("use crate::prelude::*;\n{code}\n")),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        libraries_of(&list, "src/user.rs").last().cloned()
    };
    for (code, expected) in [
        ("fn f(_: Client) {}", Some("serde::prelude::Client")),
        ("fn f() { word!(); }", Some("serde::prelude::word")),
        ("fn f() { vec![word!()]; }", Some("serde::prelude::word")),
        ("#[route(\"/\")]\nfn f() {}", Some("serde::prelude::route")),
        ("struct A;\nimpl A {\n    #[route]\n    fn f() {}\n}", Some("serde::prelude::route")),
        // 매크로가 받은 낱말과, `derive`나 다른 매크로가 읽고 없앨 수 있는 속성.
        ("fn f() { vec![word]; }", None),
        ("#[derive(Debug)]\n#[note(rename = \"word\")]\nstruct A;", None),
        ("struct A {\n    #[note]\n    b: u8,\n}", None),
        ("#[serde::plan]\n#[note]\nfn f() {}", Some("serde::plan")),
        ("#[serde::plan]\nmod inner {\n    #[note]\n    fn f() {}\n}", Some("serde::plan")),
        ("struct A;\nimpl A {\n    #[serde::plan]\n    fn f() { #[note] fn g() {} }\n}", Some("serde::plan")),
        ("serde::plan! {\n    #[note]\n    fn f() {}\n}", Some("serde::plan")),
        ("fn f() {\n    let _ = serde::plan!({ #[note] fn g() {} });\n}", Some("serde::plan")),
    ] {
        assert_eq!(used(code).as_deref(), expected, "{code}");
    }
}

#[test]
fn names_made_by_a_macro_in_a_function_are_not_reported() {
    for code in [
        "fn f() { acme_pay::take! { let area = 1; } area; }",
        "fn f() { acme_pay::define!(pay(x)); pay(); }",
        "fn f() { thread_local!(static COUNT: u8 = 1); COUNT.with(|_| ()); }",
        "fn f() { acme_pay::ask!(pay); let _ = pay; }",
    ] {
        assert_eq!(uses_of(code), (vec![], vec![]), "{code}");
    }
    // 표준 매크로는 이름을 정의하지 않고, 함수 안에서 만든 이름은 다른 함수에서 보이지 않는다.
    assert_eq!(uses_of("fn f() { println!(\"{}\", 1); pay(); }").1.len(), 1);
    assert_eq!(uses_of("fn f() { acme_pay::define!(pay(x)); }\nfn g() { pay(); }").1.len(), 1);
}

#[test]
fn calling_a_macro_is_not_enough_to_take_a_name_for_a_module() {
    let called = "acme_pay::schema!(table, \"a b\");";
    let derived = "#[derive(acme_pay::Row)]\nstruct Order;";
    // 뒤에 이름이 이어지는 첫 이름은, `Cargo.toml`에 적은 것과 이름이 다른 라이브러리일 수 있다.
    for made in [called, derived] {
        for code in ["fn f() { ini::load(); }", "use ini::Ini;", "use ini;", "use ini::*;", "fn f(_: ini::Ini) {}"] {
            let (used, reported) = uses_of(&format!("{made}\n{code}"));
            assert_eq!((used, reported.len()), (vec![], 1), "{made} {code}");
            assert!(reported[0].contains("`ini` is not in the project"), "{reported:?}");
        }
        for code in ["fn f() { Made::load(); }", "fn f(_: Made) {}", "fn f() { made(); }"] {
            assert_eq!(uses_of(&format!("{made}\n{code}")), (vec![], vec![]), "{made} {code}");
        }
    }
    // 매크로가 받은 이름이거나, 받은 정의에서 만든 이름이면 근거가 있다.
    assert_eq!(uses_of(&format!("{called}\nfn f() {{ table::load(); }}")), (vec![], vec![]));
    assert_eq!(uses_of(&format!("{derived}\nfn f() {{ order_fields::load(); }}")), (vec![], vec![]));
    // 다른 파일의 모듈을 이어 주는 파일에 없는 이름은, 없어진 모듈일 수 있다.
    for (made, code, expected) in [
        (called, "fn f() { crate::order::gone::load(); }", (vec![], 1)),
        (derived, "use crate::order::gone;", (vec![], 1)),
        (derived, "use crate::order::Made;", (vec!["1 src/order/mod.rs Made".to_owned()], 0)),
    ] {
        let list = found(&[
            ("src/lib.rs", "mod order;\nmod user;\n"),
            ("src/order/mod.rs", &format!("mod part;\n{made}\n")),
            ("src/order/part.rs", ""),
            ("src/user.rs", code),
        ]);
        assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list).len()), expected, "{made} {code}");
    }
}

#[test]
fn a_name_that_macros_of_several_files_may_make_is_reported() {
    let names = |other: &str| {
        let list = found(&[
            ("src/lib.rs", "mod one;\nmod other;\nmod user;\n"),
            ("src/one.rs", "#[derive(acme_pay::Row)]\npub struct One;\n"),
            ("src/other.rs", other),
            ("src/user.rs", "use crate::one::*;\nuse crate::other::*;\nfn f(_: One, _: Other, _: Made) {}\n"),
        ]);
        (used_by(&list, "src/user.rs"), unresolved(&list))
    };
    let seen = ["3 src/one.rs One", "3 src/other.rs Other"].map(str::to_owned);
    let (used, reported) = names("#[derive(acme_pay::Row)]\npub struct Other;\n");
    assert_eq!(used, seen);
    let reason = "`Made` is not defined where this code can see it, and macros called in several files may make it";
    assert_eq!(reported, [format!("src/user.rs:3 {reason}")]);
    let (used, reported) = names("pub struct Other;\n");
    assert_eq!((used, reported), (vec!["3 src/one.rs Made".to_owned(), seen[0].clone(), seen[1].clone()], vec![]));
}

#[test]
fn a_macro_put_on_a_function_may_make_a_type_of_the_same_name() {
    let uses = |made: &str, code: &str| {
        let list = found(&[("src/lib.rs", "mod made;\nmod user;\n"), ("src/made.rs", made), ("src/user.rs", code)]);
        (used_by(&list, "src/user.rs"), unresolved(&list).len())
    };
    let made = "#[acme_pay::component]\npub fn page() {}\n";
    let used = |line: usize| vec![format!("{line} src/made.rs page")];
    assert_eq!(uses(made, "use crate::made::page;\nfn f(_: page) {}\n"), (used(1), 0));
    assert_eq!(uses(made, "use crate::made::*;\nfn f(_: page) {}\n"), (used(2), 0));
    assert_eq!(uses("pub fn page() {}\n", "use crate::made::page;\nfn f(_: page) {}\n"), (used(1), 1));
    // 다른 모듈이 자기만 쓰려고 가져온 것은 `*`로 따라오지 않는다.
    let list = found(&[
        ("src/lib.rs", "mod made;\nmod middle;\nmod user;\n"),
        ("src/made.rs", made),
        ("src/middle.rs", "use crate::made::page;\n"),
        ("src/user.rs", "use crate::middle::*;\nfn f(_: page) {}\n"),
    ]);
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list).len()), (vec!["1 src/middle.rs".to_owned()], 1));
    // 함수를 부르는 쪽은 매크로가 만든 타입을 쓰는 것이 아니다.
    assert_eq!(uses(made, "use crate::made::page;\nfn f() { page(); }\n"), (used(1), 0));
}

#[test]
fn a_macro_in_a_pattern_may_make_variables() {
    let code = "fn f(x: u8) -> u8 { match x { acme_pay::key!(digit @ 1) => digit, _ => LIMIT } }";
    assert_eq!(uses_of(&format!("use crate::shape::*;\n{code}")), (vec!["2 src/shape.rs LIMIT".to_owned()], vec![]));
    let (used, reported) = uses_of("fn f(x: u8) -> u8 { match x { acme_pay::key!(digit @ 1) => 1, _ => digit } }");
    assert_eq!((used, reported.len()), (vec![], 1));
}

#[test]
fn super_in_what_a_macro_receives_may_start_from_a_module_the_macro_makes() {
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        ("src/shape.rs", "pub struct Size;\n"),
        (
            "src/user.rs",
            "mod kinds { pub struct Kind; }\nacme_pay::table! {\n    use super::kinds::Kind;\n    \
             use super::super::shape::Size;\n    orders (id) {}\n}\nacme_pay::row!(a => super::shape::Size);\n",
        ),
    ]);
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (vec!["4 src/shape.rs Size".to_owned()], vec![]));
    assert_eq!(uses_of("acme_pay::table! { use super::shape::gone; orders (id) {} }").1.len(), 1);
    // 코드에 바로 적은 `super`는 언제나 바깥 모듈이다.
    for code in ["use super::kinds::Kind;", "fn f(_: super::kinds::Kind) {}"] {
        assert_eq!(uses_of(&format!("mod kinds {{ pub struct Kind; }}\n{code}")).1.len(), 1, "{code}");
    }
}
