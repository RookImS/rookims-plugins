//! `use`가 무엇을 가져오는지. 이름공간마다 따로 가져오고, 쓰는 곳에서 보이는 것만 가져온다.

use crate::actual_uses::rust::tests::support::{found, libraries_of, unresolved, used_by};

#[test]
fn an_import_brings_only_the_meanings_it_can_see() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod shop;\nmod user;\n"),
            // `pay`는 공개한 모듈이면서 이 파일만 쓰는 함수다. `Fee`는 이 파일만 쓰는 타입이면서 `fee.rs`가 공개한 값이다.
            (
                "src/shop/mod.rs",
                "pub mod fee;\npub mod pay;\npub use fee::*;\nfn pay() {}\nstruct Fee { won: u8 }\nfn f(_: Fee) { pay(); }\n",
            ),
            ("src/shop/fee.rs", "#[allow(non_snake_case)]\npub fn Fee() {}\n"),
            ("src/shop/pay.rs", "pub fn all() {}\npub struct Cost;\n"),
            ("src/user.rs", code),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        used_by(&list, "src/user.rs")
    };
    for (code, expected) in [
        ("use crate::shop::pay;\nfn f() { pay::all(); }", &["2 src/shop/pay.rs all"][..]),
        ("pub use crate::shop::pay;", &["1 src/shop/pay.rs"]),
        (
            "use crate::shop::Fee as Cost;\nuse crate::shop::pay::*;\nfn f(_: Cost) {}",
            &["1 src/shop/fee.rs Fee", "3 src/shop/pay.rs Cost"],
        ),
        // 모듈을 뜻하는 낱말은 타입의 이름공간에서만 가져오므로, `*`로 가져온 같은 이름의 함수를 가리지 않는다.
        ("use crate::shop::pay::*;\nuse super as all;\nfn f() { all(); }", &["3 src/shop/pay.rs all"]),
        ("use crate::shop::pay::*;\nuse self as all;\nfn f() { all(); }", &["3 src/shop/pay.rs all"]),
        ("use crate::shop::pay::*;\nuse crate as all;\nfn f() { all(); }", &["3 src/shop/pay.rs all"]),
        // 보이는 것이 하나도 없으면 숨긴 이름을 쓰는 것이다.
        ("use crate::shop::Fee::{self as Cost};", &["1 src/shop/mod.rs Fee (hidden)"]),
    ] {
        assert_eq!(used(code), expected, "{code}");
    }
}

#[test]
fn passing_a_name_on_does_not_show_more_than_it_allows() {
    // `inner`가 `all`로 다시 내보내는 `pay`는 공개한 모듈이면서, `shop`에서만 보이는 함수다.
    let list = found(&[
        ("src/lib.rs", "mod shop;\nmod user;\n"),
        ("src/shop/mod.rs", "pub mod inner;\npub mod pay;\nfn pay() {}\n"),
        ("src/shop/inner.rs", "pub use super::pay as all;\nfn f() { all(); }\n"),
        ("src/shop/pay.rs", "pub fn cost() {}\n"),
        ("src/user.rs", "pub use crate::shop::inner::all;\nfn f() {}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/shop/pay.rs"]);
    assert_eq!(used_by(&list, "src/shop/inner.rs"), ["1 src/shop/mod.rs pay", "1 src/shop/pay.rs"]);
}

#[test]
fn a_star_passes_on_only_what_its_user_can_see() {
    // `inner`는 바깥의 비공개 이름까지 가져오지만, 밖으로는 공개한 것만 내보낸다.
    let list = found(&[
        ("src/lib.rs", "mod shop;\nmod user;\nmod other;\n"),
        ("src/shop/mod.rs", "pub mod inner;\nstruct Order;\npub struct Fee;\ntrait Pay { fn pay(&self) {} }\n"),
        ("src/shop/inner.rs", "pub(crate) use super::*;\nfn f(_: Order) {}\n"),
        ("src/other.rs", "pub struct Order;\npub trait Give { fn pay(&self) {} }\n"),
        (
            "src/user.rs",
            "use crate::shop::inner::*;\nuse crate::other::*;\nfn f(_: Order) {}\nfn g(_: Fee) {}\nfn h() {\n    1.pay();\n}\n",
        ),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    let expected = ["4 src/shop/mod.rs Fee", "6 src/other.rs Give", "3 src/other.rs Order"];
    let mut used = used_by(&list, "src/user.rs");
    used.sort();
    let mut expected = expected.map(str::to_owned);
    expected.sort();
    assert_eq!(used, expected);
    assert_eq!(used_by(&list, "src/shop/inner.rs"), ["2 src/shop/mod.rs Order"]);
}

#[test]
fn a_name_a_macro_makes_comes_before_one_the_module_does_not_show() {
    // `inner`가 비공개로 가져온 `other`의 `pay`는 밖에서 보이지 않으므로, 밖에서 쓰는 것은 매크로가 만든 쪽이다.
    let used = |inner: &str| {
        let list = found(&[
            ("src/lib.rs", "mod shop;\nmod other;\nmod user;\n"),
            ("src/shop.rs", &format!("mod inner {{\n    use crate::other::*;\n    {inner}\n}}\npub use inner::pay;\n")),
            ("src/other.rs", "pub fn pay() {}\n"),
            ("src/user.rs", "fn f() { crate::shop::pay(); }\n"),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{inner}");
        used_by(&list, "src/user.rs")
    };
    assert_eq!(used("acme_pay::made! { pub fn pay() }"), ["1 src/shop.rs pay"]);
    assert_eq!(used("acme_pay::made!();"), ["1 src/shop.rs pay"]);
    // 이름을 적은 것이 있으면 매크로가 같은 이름을 또 만들 수 없다.
    assert_eq!(used("acme_pay::made!();\n    fn pay() {}"), ["1 src/shop.rs pay (hidden)"]);
    assert_eq!(used(""), ["1 src/other.rs pay"]);
}

#[test]
fn an_import_of_a_name_from_its_own_module_finds_the_one_a_star_brings() {
    for path in ["self::Order", "super::user::Order", "crate::user::Order"] {
        let list = found(&[
            ("src/lib.rs", "mod order;\nmod user;\n"),
            ("src/order.rs", "pub struct Order;\nimpl Order { pub fn open() {} }\n"),
            ("src/user.rs", &format!("use crate::order::*;\npub use {path};\nfn f() {{ Order::open(); }}\n")),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{path}");
        assert_eq!(used_by(&list, "src/user.rs"), ["2 src/order.rs Order"], "{path}");
    }
}

#[test]
fn imports_that_only_lead_to_each_other_find_nothing() {
    let list = found(&[
        ("src/lib.rs", "mod a;\nmod b;\n"),
        ("src/a.rs", "use crate::b::Order;\npub use crate::b::*;\nfn f(_: Order) {}\n"),
        ("src/b.rs", "pub use crate::a::Order;\npub use crate::a::*;\n"),
    ]);
    // 하나가 틀려서 나머지도 틀리므로 한 번만 알린다.
    assert_eq!(unresolved(&list), ["src/a.rs:1 `Order` is not defined in `src/b.rs`"]);
}

#[test]
fn a_star_of_a_module_that_is_gone_is_reported() {
    // `gone`을 찾는 동안에도 이 `*`를 다시 보게 되지만, 거기에서 온 이름일지 모른다고 넘기지 않는다.
    let list = found(&[("src/lib.rs", "mod shop;\n"), ("src/shop.rs", "pub use crate::shop::gone::Kind::*;\n")]);
    assert_eq!(unresolved(&list), ["src/shop.rs:1 `gone` is not defined in `src/shop.rs`"]);
    let list = found(&[
        ("src/lib.rs", "mod shop;\n"),
        ("src/shop.rs", "pub use crate::shop::one::*;\npub use crate::shop::two::*;\n"),
    ]);
    let expected =
        ["src/shop.rs:1 `one` is not defined in `src/shop.rs`", "src/shop.rs:2 `two` is not defined in `src/shop.rs`"];
    assert_eq!(unresolved(&list), expected);
}

#[test]
fn a_name_looked_for_on_the_way_to_another_keeps_its_own_answer() {
    // `impl`에 적은 `second`를 찾으려면 `*`마다 어디인지 알아야 하고, 그러려면 `first`도 찾아야 한다.
    let list = found(&[
        ("src/lib.rs", "mod first;\nmod second;\nmod user;\n"),
        ("src/first.rs", "pub mod inner { pub struct Fee; }\n"),
        ("src/second.rs", "pub mod inner { pub struct Order; }\n"),
        (
            "src/user.rs",
            "use super::*;\nuse first::inner::*;\nuse second::inner::*;\nimpl second::inner::Order { fn f(_: first::inner::Fee) {} }\n",
        ),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["4 src/first.rs Fee", "4 src/second.rs Order"]);
}

#[test]
fn the_first_name_of_an_import_is_a_crate_before_what_a_star_brings() {
    let list = found(&[
        ("src/lib.rs", "pub mod test;\npub mod serde;\nmod user;\n"),
        ("src/test.rs", "pub fn helper() {}\n"),
        ("src/serde.rs", "pub fn helper() {}\n"),
        // `test`는 `extern crate`로 선언해야 하는 크레이트이므로, `*`로 가져온 모듈이다.
        ("src/user.rs", "use crate::*;\nuse test::helper;\nuse serde::Serialize;\nfn f() {\n    serde::helper();\n}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["2 src/test.rs helper", "5 src/serde.rs helper"]);
}

#[test]
fn a_module_written_here_comes_before_a_crate_of_the_same_name() {
    let list = found(&[
        ("src/lib.rs", "mod user;\n"),
        ("src/user.rs", "mod serde;\nuse serde::helper;\nfn f() {\n    use serde::other;\n    ::serde::de();\n}\n"),
        ("src/user/serde.rs", "pub fn helper() {}\npub fn other() {}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["2 src/user/serde.rs helper", "4 src/user/serde.rs other"]);
    assert_eq!(libraries_of(&list, "src/user.rs"), ["serde", "serde::de"]);
}

#[test]
fn a_name_given_to_a_crate_where_the_crate_starts_is_known_everywhere() {
    let list = found(&[
        ("src/lib.rs", "extern crate acme_pay as pay;\nextern crate self as own;\nmod order;\nmod user;\n"),
        ("src/order.rs", "pub fn place() {}\n"),
        ("src/user.rs", "use own::order::place;\nfn f() {\n    pay::pay();\n}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/order.rs place"]);
    assert_eq!(libraries_of(&list, "src/user.rs"), ["acme_pay", "acme_pay::pay"]);
}

#[test]
fn a_name_passed_on_many_times_is_followed() {
    let count = 2000;
    let module = |number: usize| format!("pub mod m{number} {{ pub use crate::m{}::Order; }}\n", number + 1);
    let modules = (0..count).map(module).collect::<Vec<_>>().concat();
    let list = found(&[
        ("src/lib.rs", &format!("mod order;\nmod user;\nuse order as m{count};\n{modules}")),
        ("src/order.rs", "pub struct Order;\n"),
        ("src/user.rs", "fn f(_: crate::m0::Order) {}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/order.rs Order"]);
}

#[test]
fn many_stars_that_start_with_the_same_name_are_followed() {
    // `types`는 `*`로만 가져온 이름이라, `*`마다 다른 `*`를 보아야 어디인지 안다.
    let count = 40;
    let module = |number: usize| format!("pub mod m{number} {{ pub struct S{number}; }}\n");
    let modules = (0..count).map(module).collect::<Vec<_>>().concat();
    let stars = (0..count).map(|number| format!("use types::m{number}::*;\n")).collect::<Vec<_>>().concat();
    let list = found(&[
        ("src/lib.rs", "mod ahead;\nmod types;\nmod user;\n"),
        ("src/ahead.rs", "use crate::user::types::m1::S1;\n"),
        ("src/types.rs", &modules),
        ("src/user.rs", &format!("{stars}pub use super::*;\nfn f(_: S0) {{ unknown(); }}\n")),
    ]);
    assert_eq!(used_by(&list, "src/ahead.rs"), ["1 src/types.rs S1"]);
    assert_eq!(used_by(&list, "src/user.rs"), [format!("{} src/types.rs S0", count + 2)]);
}
