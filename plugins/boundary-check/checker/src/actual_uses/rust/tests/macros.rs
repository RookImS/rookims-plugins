//! 매크로를 부르거나 정의하는 곳에서, 매크로가 받거나 만드는 글자에 적힌 것을 찾는지.

use crate::actual_uses::rust::tests::support::{found, libraries_of, unresolved, used_by};

/// `src/user.rs`에 `code`를 적은 프로젝트에서, 그 파일이 쓰는 것과 알아내지 못한 곳.
fn uses_of(code: &str) -> (Vec<String>, Vec<String>) {
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        (
            "src/shape.rs",
            "pub struct Circle;\npub enum Color { Red, Blue }\npub fn area() {}\npub const PI: u8 = 3;\npub mod format { pub fn show() {} }\n",
        ),
        ("src/user.rs", code),
    ]);
    (used_by(&list, "src/user.rs"), unresolved(&list))
}

#[test]
fn what_a_macro_receives_is_looked_through() {
    for (code, expected) in [
        ("fn f() { println!(\"{}\", crate::shape::area()); }", &["1 src/shape.rs area"][..]),
        (
            "fn f() { assert!(matches!(x(), crate::shape::Color::Red | crate::shape::Color::Blue if true)); }\nfn x() {}",
            &["1 src/shape.rs Color"],
        ),
        ("fn f() { vec![crate::shape::Circle; 3]; }", &["1 src/shape.rs Circle"]),
        ("use crate::shape::*;\nfn f() { println!(\"{PI}\"); }", &["2 src/shape.rs PI"]),
        ("use crate::shape::*;\nfn f() { println!(\"{:>PI$}\", 1); }", &["2 src/shape.rs PI"]),
        ("use crate::shape::*;\nfn f() { println!(\"{{{PI}}}\"); }", &["2 src/shape.rs PI"]),
        ("use crate::shape::*;\nfn f() { println!(\"{{PI}}\"); }", &["1 src/shape.rs"]),
        // 매크로에 넘기지 않은 문자열은 서식 문자열이 아니다.
        ("use crate::shape::*;\nfn f() { let _ = \"{PI}\"; }", &["1 src/shape.rs"]),
        (
            "fn f() { acme_pay::ask!({ \"key\": crate::shape::area(), other: [crate::shape::PI] }); }",
            &["1 src/shape.rs PI", "1 src/shape.rs area"],
        ),
        ("fn f() { acme_pay::ask!(a in list => crate::shape::area()); }", &["1 src/shape.rs area"]),
        (
            "fn f() { acme_pay::pick! { a = b => { let area = 1; area; use crate::shape::PI; PI; } } }",
            &["1 src/shape.rs PI"],
        ),
        ("acme_pay::list! { use crate::shape::{self, area as a, format::*}; }", &["1 src/shape.rs area"]),
        (
            "acme_pay::list! { x => <crate::shape::Circle>, y => crate::shape::format::show::<u8>() }",
            &["1 src/shape.rs Circle", "1 src/shape.rs show"],
        ),
        // 점 뒤의 이름, 필드의 이름, 수명, 접근 범위는 경로가 아니다.
        (
            "use crate::shape::*;\nacme_pay::list! { a.area, area: 1, 'area, pub(in crate::shape) fn area }",
            &["1 src/shape.rs"],
        ),
        ("use crate::shape::*;\nacme_pay::list! { 0..PI }", &["2 src/shape.rs PI"]),
        ("acme_pay::list! { x => pub(in crate::shape) y }", &[]),
        ("acme_pay::list! { x => crate::shape::{area, PI} }", &["1 src/shape.rs PI", "1 src/shape.rs area"]),
        ("struct A;\nimpl A { acme_pay::list! { x => crate::shape::area() } }", &["2 src/shape.rs area"]),
        ("trait A { acme_pay::list! { x => crate::shape::area() } }", &["1 src/shape.rs area"]),
        ("unsafe extern \"C\" { acme_pay::list! { x => crate::shape::area() } }", &["1 src/shape.rs area"]),
        ("use crate::shape::*;\nacme_pay::list! { x => PI != 1 }", &["2 src/shape.rs PI"]),
        ("use crate::shape::*;\nacme_pay::list! { x => PI + (1) }", &["2 src/shape.rs PI"]),
        // 식의 자리에 타입의 이름도 받는다.
        ("use crate::shape::*;\nfn f() { acme_pay::name!(Color); }", &["2 src/shape.rs Color"]),
        // 받은 것이 문장이면, 그 안에서 만든 변수는 다른 파일의 것이 아니다.
        ("use crate::shape::*;\nfn f() { acme_pay::run! { let area = 1; area; } }", &["1 src/shape.rs"]),
        // 받은 글자를 다른 곳에 넣을 코드로 돌려주는 매크로는 이 파일이 쓰는 것이 아니다.
        ("fn f() { quote::quote! { crate::shape::area() }; stringify!(crate::shape::missing); }", &[]),
    ] {
        let (used, reported) = uses_of(code);
        assert_eq!(used, expected, "{code}");
        assert!(reported.iter().all(|one| one.contains("`quote` is not in the project")), "{code}: {reported:?}");
    }
    assert_eq!(
        uses_of("acme_pay::list! { => crate::shape::missing }").1,
        ["src/user.rs:1 `missing` is not defined in `src/shape.rs`"]
    );
    // 매크로가 받은 이름은 경로가 아닐 수 있으므로, 모르는 이름이어도 알리지 않는다.
    assert_eq!(uses_of("acme_pay::list! { => missing::name, other }"), (vec![], vec![]));
    // 모듈의 이름 하나만으로는 값도 타입도 되지 않으므로, 그 모듈을 쓰는 것으로 보지 않는다.
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        ("src/shape/mod.rs", "pub mod kind;\n"),
        ("src/shape/kind.rs", ""),
        ("src/user.rs", "use crate::shape::*;\nfn f() { acme_pay::name!(kind); }\n"),
    ]);
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/shape/mod.rs"]);
}

#[test]
fn what_an_attribute_receives_is_looked_through() {
    for (code, expected) in [
        ("#[derive(serde::Serialize)]\n#[serde(with = \"crate::shape::format\")]\nstruct A;", &["2 src/shape.rs"][..]),
        (
            "#[derive(serde::Serialize)]\nstruct A { #[serde(default = \"crate::shape::area\")] b: u8 }",
            &["2 src/shape.rs area"],
        ),
        (
            "#[derive(serde::Serialize)]\n#[serde(into = \"Vec<crate::shape::Circle>\")]\nstruct A;",
            &["2 src/shape.rs Circle"],
        ),
        ("#[acme_pay::plan(size = crate::shape::PI)]\nfn f() {}", &["1 src/shape.rs PI"]),
        // 타입이 아니라 제약이나 식을 적은 글.
        (
            "#[derive(serde::Serialize)]\n#[serde(bound = \"T: crate::shape::Circle\")]\nstruct A<T>(T);",
            &["2 src/shape.rs Circle"],
        ),
        ("#[acme_pay::plan(size = \"|x| [crate::shape::area(x)]\")]\nfn f() {}", &["1 src/shape.rs area"]),
        // 보통 글에 나온 낱말은 가져온 이름과 같아도 그 이름으로 보지 않는다.
        ("use crate::shape::*;\n#[acme_pay::plan(text = \"Circle: not PI!\")]\nfn f() {}", &["1 src/shape.rs"]),
        ("#[cfg_attr(test, acme_pay::plan(crate::shape::PI))]\nfn f() {}", &["1 src/shape.rs PI"]),
        ("#[acme_pay::plan(size = acme_pay::ask!(crate::shape::PI))]\nfn f() {}", &["1 src/shape.rs PI"]),
        ("#[acme_pay::plan]\n#[note = \"crate::shape::area\"]\nfn f() {}", &["2 src/shape.rs area"]),
        ("#[acme_pay::plan]\n#[note = include_str!(\"shape.rs\")]\nfn f() {}", &["2 src/shape.rs"]),
        (
            "#[allow(crate::shape::PI)]\n#[rustfmt::skip]\n#[clippy::msrv = \"1\"]\n#[must_use = \"crate::shape::area\"]\nfn f() {}",
            &[],
        ),
        // 이름 하나만 적은 글은 보통 글일 수 있어, 모듈의 이름과 같아도 그 모듈로 보지 않는다.
        (
            "use crate::shape::*;\n#[derive(serde::Serialize)]\n#[serde(rename = \"format\")]\nstruct A;",
            &["1 src/shape.rs"],
        ),
    ] {
        assert_eq!(uses_of(code), (expected.iter().map(ToString::to_string).collect(), vec![]), "{code}");
    }
    for size in ["crate::size!()", "\"if a { crate::size!() }\"", "\"1 + x!(crate::size!())\""] {
        let list = found(&[
            ("src/lib.rs", "mod made;\nmod user;\n"),
            ("src/made.rs", "#[macro_export]\nmacro_rules! size { () => { 1 }; }\n"),
            ("src/user.rs", &format!("#[acme_pay::plan(size = {size})]\nfn f() {{}}\n")),
        ]);
        assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (vec!["1 src/made.rs size".to_owned()], vec![]));
    }
    assert_eq!(uses_of("#[acme::plan]\nfn f() {}").1.len(), 1);
    // 이름 하나만 적은 속성은 아직 안정되지 않은 언어의 속성일 수 있어, 찾지 못해도 알리지 않는다.
    assert_eq!(uses_of("#[plan]\nfn f() {}").1, Vec::<String>::new());
    // 앞에 매크로가 있으면, 그 매크로가 읽고 없애는 속성일 수 있다.
    assert_eq!(uses_of("#[acme_pay::plan]\n#[acme::note]\nfn f() {}").1, Vec::<String>::new());
}

#[test]
fn a_macro_is_found_by_where_it_is_written() {
    let list = found(&[
        (
            "src/lib.rs",
            "#[macro_use]\nmod tools;\nmod before;\nmacro_rules! late { () => {}; }\nmod after;\nmod paths;\npub(crate) use late;\n",
        ),
        (
            "src/tools.rs",
            "macro_rules! twice { () => {}; }\nmacro_rules! twice { ($a:expr) => {}; }\nmod deep { macro_rules! hidden { () => {}; } }\n#[macro_use]\nmod inner;\n",
        ),
        (
            "src/tools/inner.rs",
            "macro_rules! inner { () => {}; }\n#[macro_export]\nmacro_rules! shared { () => {}; }\n",
        ),
        ("src/before.rs", "fn f() {\n    twice!(1);\n    inner!();\n    late!();\n}\n"),
        (
            "src/after.rs",
            "fn f() {\n    late!();\n    hidden!();\n    { macro_rules! late { () => {}; } late!(); }\n}\n",
        ),
        (
            "src/paths.rs",
            "use crate::shared;\nfn f() { shared!(); crate::late!(); crate::twice!(); crate::tools::twice!(); }\n",
        ),
    ]);
    assert_eq!(used_by(&list, "src/before.rs"), ["2 src/tools.rs twice", "3 src/tools/inner.rs inner"]);
    assert_eq!(used_by(&list, "src/after.rs"), ["2 src/lib.rs late"]);
    assert_eq!(used_by(&list, "src/paths.rs"), ["1 src/tools/inner.rs shared", "2 src/lib.rs late"].map(str::to_owned));
    let expected = [
        "src/after.rs:3 `hidden` is not defined where this code can see it",
        "src/before.rs:4 `late` is not defined where this code can see it",
        "src/paths.rs:2 `twice` is not defined in `src/lib.rs`",
        "src/paths.rs:2 `twice` is not defined in `src/tools.rs`",
    ];
    assert_eq!(unresolved(&list), expected);
}

#[test]
fn a_macro_of_each_condition_is_found() {
    let macros = "macro_rules! open { () => {}; }\n";
    let list = found(&[
        (
            "src/lib.rs",
            "#[macro_use]\nmod every;\n#[cfg(unix)]\n#[macro_use]\nmod unix;\n#[cfg(windows)]\n#[macro_use]\nmod windows;\nmod user;\n",
        ),
        ("src/every.rs", macros),
        ("src/unix.rs", macros),
        ("src/windows.rs", macros),
        ("src/user.rs", "fn f() { open!(); }\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    // 조건이 모두 맞지 않으면 앞에서 조건 없이 정의한 것이 보인다.
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/every.rs open", "1 src/unix.rs open", "1 src/windows.rs open"]);
}

#[test]
fn macros_of_other_crates_are_found() {
    let list = found(&[
        (
            "Cargo.toml",
            "[package]\nname = 'shop'\nedition = '2024'\n[dependencies]\nmade = { path = 'made' }\nacme-pay = '1'\n",
        ),
        ("src/lib.rs", "#[macro_use]\nextern crate made;\n#[macro_use]\nextern crate acme_pay;\nmod user;\n"),
        (
            "src/user.rs",
            "#[derive(Order)]\nstruct A;\n#[made::route]\nfn f() {\n    from_made!();\n    from_acme!();\n    made::built!();\n}\n",
        ),
        ("made/Cargo.toml", "[package]\nname = 'made'\nedition = '2024'\n"),
        (
            "made/src/lib.rs",
            "mod rules;\n#[proc_macro_derive(Order, attributes(order))]\npub fn derive_order() {}\n#[proc_macro_attribute]\npub fn route() {}\n#[proc_macro]\npub fn built() {}\n",
        ),
        ("made/src/rules.rs", "#[macro_export]\nmacro_rules! from_made { () => {}; }\n"),
    ]);
    let expected = [
        "1 made/src/lib.rs Order",
        "3 made/src/lib.rs route",
        "5 made/src/rules.rs from_made",
        "7 made/src/lib.rs built",
    ];
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (expected.map(str::to_owned).to_vec(), vec![]));
    assert_eq!(libraries_of(&list, "src/user.rs"), ["acme_pay", "acme_pay::from_acme"]);
}

#[test]
fn what_a_macro_makes_is_used_by_the_file_that_writes_the_macro() {
    for (code, expected) in [
        ("macro_rules! m { ($a:expr) => { $crate::shape::area($a) }; }", &["1 src/shape.rs area"][..]),
        (
            "use crate::shape::area;\nmacro_rules! m { () => { area() }; (1) => { $crate::shape::PI }; }",
            &["1 src/shape.rs area", "2 src/shape.rs PI"],
        ),
        // 매크로가 받는 모양에 적힌 것과, 부르는 쪽에서 찾을 이름.
        ("macro_rules! m { (crate::shape::area $a:ident) => { missing($a, $a::b, super::other) }; }", &[]),
        ("macro_rules! m { ($a:ident) => { $crate::shape::Color::$a }; }", &["1 src/shape.rs Color"]),
        ("use crate::shape::*;\nmacro_rules! m { ($a:ident) => { $a::area() }; }", &["1 src/shape.rs"]),
    ] {
        assert_eq!(uses_of(code), (expected.iter().map(ToString::to_string).collect(), vec![]), "{code}");
    }
    let reason = "what follows `$crate::shape::` depends on what the macro receives";
    let (used, reported) = uses_of("macro_rules! m { ($a:ident) => { $crate::shape::$a() }; }");
    assert_eq!((used, reported), (vec!["1 src/shape.rs".to_owned()], vec![format!("src/user.rs:1 {reason}")]));
    assert_eq!(uses_of("macro_rules! m { () => { $crate::shape::missing() }; }").1.len(), 1);
}
