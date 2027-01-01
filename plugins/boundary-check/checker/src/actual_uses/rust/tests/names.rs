//! 이름공간, 접근 범위, `impl`처럼 이름만으로는 어느 파일인지 바로 알 수 없는 것.

use crate::actual_uses::rust::tests::support::{found, unresolved, used_by};

#[test]
fn only_the_meaning_that_is_used_counts() {
    // 같은 이름이 타입으로는 `kind.rs`의 것이고, 값으로는 `make.rs`의 것이다.
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod kind;\nmod make;\nmod both;\nmod user;\n"),
            ("src/kind.rs", "pub struct Thing { pub a: u8 }\n"),
            ("src/make.rs", "#[allow(non_snake_case)]\npub fn Thing() {}\n"),
            ("src/both.rs", "pub use crate::kind::Thing;\npub use crate::make::Thing;\n"),
            ("src/user.rs", code),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        used_by(&list, "src/user.rs")
    };
    for (code, expected) in [
        ("fn f(_: crate::both::Thing) {}", &["1 src/kind.rs Thing"][..]),
        ("fn f() { crate::both::Thing(); }", &["1 src/make.rs Thing"]),
        ("use crate::both::Thing;\nfn f(_: Thing) {}", &["1 src/kind.rs Thing"]),
        ("use crate::both::Thing;\nfn f() { Thing(); }", &["1 src/make.rs Thing"]),
        ("use crate::both::*;\nfn f() { Thing(); }", &["2 src/make.rs Thing"]),
        // 어느 쪽을 쓰는지 보이지 않거나 다시 내보내면, 둘 다 쓰는 것으로 본다.
        ("use crate::both::Thing;", &["1 src/kind.rs Thing", "1 src/make.rs Thing"]),
        ("pub use crate::both::Thing;\nfn f() { Thing(); }", &["1 src/kind.rs Thing", "1 src/make.rs Thing"]),
        ("use crate::both::Thing::{self as Kind};", &["1 src/kind.rs Thing"]),
    ] {
        assert_eq!(used(code), expected, "{code}");
    }
}

#[test]
fn a_written_name_hides_one_brought_by_a_star() {
    let list = found(&[
        ("src/lib.rs", "mod a;\nmod b;\nmod user;\n"),
        ("src/a.rs", "pub fn run() {}\npub fn stop() {}\nfn own() {}\n"),
        ("src/b.rs", "pub fn run() {}\n"),
        (
            "src/user.rs",
            "use crate::a::*;\nuse crate::b::run;\nfn stop() {}\nfn f() {\n    run();\n    stop();\n    fn run() {}\n}\n\
             fn g() {\n    run();\n}\nfn own() {}\nfn h() { own(); }\n",
        ),
    ]);
    assert_eq!(
        (used_by(&list, "src/user.rs"), unresolved(&list)),
        (vec!["1 src/a.rs".to_owned(), "2 src/b.rs run".to_owned()], vec![])
    );
    // 두 모듈이 같은 것을 다시 내보내도, 이름을 적어 가져온 쪽만 거친 것이다.
    let list = found(&[
        ("src/lib.rs", "mod a;\nmod b;\nmod run;\nmod user;\n"),
        ("src/a.rs", "pub use crate::run::run;\n"),
        ("src/b.rs", "pub use crate::run::run;\n"),
        ("src/run.rs", "pub fn run() {}\n"),
        ("src/user.rs", "use crate::a::*;\nuse crate::b::run;\nfn f() { run(); }\n"),
    ]);
    assert_eq!(used_by(&list, "src/user.rs"), ["1 src/a.rs", "2 src/run.rs run"]);
}

#[test]
fn a_module_named_like_a_type_of_the_language_keeps_the_type_in_reach() {
    let list = found(&[
        ("src/lib.rs", "mod str;\nfn f() {\n    str::from_utf8(b\"a\");\n    str::own();\n}\n"),
        ("src/str.rs", "pub fn own() {}\n"),
    ]);
    assert_eq!((used_by(&list, "src/lib.rs"), unresolved(&list)), (vec!["4 src/str.rs own".to_owned()], vec![]));
}

#[test]
fn modules_that_bring_each_other_in_are_followed() {
    let list = found(&[
        ("src/lib.rs", "mod a;\nmod b;\nmod user;\n"),
        ("src/a.rs", "pub use crate::b::*;\npub fn first() {}\n"),
        ("src/b.rs", "pub use crate::a::*;\npub fn second() {}\npub use self::Loop as Loop;\npub type Ring = Ring;\n"),
        (
            "src/user.rs",
            "use crate::a::*;\nfn f() {\n    first();\n    second();\n    crate::b::first();\n    crate::b::Ring::new();\n}\n",
        ),
    ]);
    assert_eq!(used_by(&list, "src/user.rs"), ["3 src/a.rs first", "4 src/b.rs second", "6 src/b.rs Ring"]);
    assert_eq!(unresolved(&list), ["src/b.rs:3 `Loop` is not defined in `src/b.rs`"]);
}

#[test]
fn a_name_passed_on_from_the_module_that_brings_it_in_is_followed() {
    // `net`은 `socket`의 이름을 모두 가져오고, `socket`은 `net`의 이름을 다시 내보낸다.
    for (types, name) in
        [("pub struct Flags;\n", "Flags"), ("acme_pay::flags! { pub struct Flags: u8 { const A = 1; } }\n", "Flags")]
    {
        for first in ["socket", "types"] {
            let second = if first == "socket" { "types" } else { "socket" };
            let list = found(&[
                ("src/lib.rs", "mod net;\nmod user;\n"),
                (
                    "src/net/mod.rs",
                    &format!(
                        "mod socket;\nmod types;\npub use {first}::*;\npub use {second}::*;\nuse crate::net::Flags as Own;\n"
                    ),
                ),
                ("src/net/socket.rs", "pub use crate::net::Flags;\npub fn open(_: Flags) {}\n"),
                ("src/net/types.rs", types),
                ("src/user.rs", "use crate::net::Flags;\nuse crate::net::open;\n"),
            ]);
            assert_eq!(unresolved(&list), Vec::<String>::new(), "{first}: {types}");
            let expected = ["1 src/net/types.rs Flags", "2 src/net/socket.rs open"].map(str::to_owned);
            let mut used = used_by(&list, "src/user.rs");
            used.sort();
            assert_eq!(used, expected, "{first}: {types}");
            assert_eq!(used_by(&list, "src/net/socket.rs"), [format!("1 src/net/types.rs {name}")], "{first}: {types}");
        }
    }
}

#[test]
fn an_import_is_not_followed_through_the_name_it_brings() {
    // `made::kind::made`를 `made`라는 이름으로 가져와도, 그 `use`에 적은 첫 `made`는 크레이트다. 가져온 이름을 먼저 찾아본 뒤에도
    // 그렇다.
    let list = found(&[
        ("Cargo.toml", "[package]\nname = 'shop'\nedition = '2024'\n[dependencies]\nmade = { path = 'made' }\n"),
        ("src/lib.rs", "mod user;\nmod every;\n"),
        ("src/user.rs", "use made::kind::made;\ntrait Own { fn f(); }\nimpl Own for made::Thing { fn f() {} }\n"),
        ("src/every.rs", "use made::*;\ntrait Own { fn f(); }\nimpl Own for kind::made::Thing { fn f() {} }\n"),
        ("made/Cargo.toml", "[package]\nname = 'made'\nedition = '2024'\n"),
        ("made/src/lib.rs", "pub mod kind;\npub mod made {}\n"),
        ("made/src/kind.rs", "pub mod made { pub struct Thing; }\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/user.rs"), ["3 made/src/kind.rs Thing"]);
    assert_eq!(used_by(&list, "src/every.rs"), ["3 made/src/kind.rs Thing"]);
}

#[test]
fn a_visibility_names_the_module_the_code_is_in() {
    // 이름이 같은 모듈 가운데, 코드가 있는 쪽까지만 보인다.
    let sides = |folder: &str| {
        (
            format!("src/{folder}/mod.rs"),
            "mod arch;\npub mod io;\n",
            format!("src/{folder}/arch.rs"),
            format!("src/{folder}/io.rs"),
        )
    };
    let (unix, windows) = (sides("unix"), sides("windows"));
    let arch = "pub(in crate::sys) fn call() {}\n";
    let io = "pub(in crate::sys) use crate::sys::arch::call;\npub fn read() { crate::sys::arch::call(); }\n";
    let list = found(&[
        (
            "src/lib.rs",
            "#[cfg(unix)]\n#[path = \"unix/mod.rs\"]\nmod sys;\n#[cfg(windows)]\n#[path = \"windows/mod.rs\"]\nmod sys;\n",
        ),
        (&unix.0, unix.1),
        (&unix.2, arch),
        (&unix.3, io),
        (&windows.0, windows.1),
        (&windows.2, arch),
        (&windows.3, io),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/unix/io.rs"), ["1 src/unix/arch.rs call"]);
    assert_eq!(used_by(&list, "src/windows/io.rs"), ["1 src/windows/arch.rs call"]);
}

#[test]
fn both_sides_of_a_condition_are_used() {
    let list = found(&[
        (
            "src/lib.rs",
            "mod unix;\nmod windows;\nmod user;\n#[cfg(unix)]\nmod sys;\n#[cfg(windows)]\n#[path = \"sys_windows.rs\"]\nmod sys;\n",
        ),
        ("src/unix.rs", "pub fn open() {}\n"),
        ("src/windows.rs", "pub fn open() {}\n"),
        ("src/sys.rs", "pub fn close() {}\npub fn only_here() {}\nfn f() { crate::sys::close(); }\n"),
        ("src/sys_windows.rs", "pub fn close() {}\nfn f() { crate::sys::close(); }\n"),
        (
            "src/user.rs",
            "#[cfg(unix)]\nuse crate::unix::open;\n#[cfg(windows)]\nuse crate::windows::open;\n\
             fn f() {\n    crate::sys::close();\n    crate::sys::only_here();\n}\n",
        ),
    ]);
    let expected = [
        "2 src/unix.rs open",
        "4 src/windows.rs open",
        "6 src/sys.rs close",
        "6 src/sys_windows.rs close",
        "7 src/sys.rs only_here",
    ];
    assert_eq!((used_by(&list, "src/user.rs"), unresolved(&list)), (expected.map(str::to_owned).to_vec(), vec![]));
    // 한쪽 모듈에 적은 코드는 다른 쪽과 함께 컴파일되지 않는다.
    assert_eq!((used_by(&list, "src/sys.rs"), used_by(&list, "src/sys_windows.rs")), (vec![], vec![]));
}

#[test]
fn a_side_that_only_may_define_the_name_is_left_out() {
    let used = |windows: &str| {
        let list = found(&[
            (
                "src/lib.rs",
                "mod user;\n#[cfg(unix)]\nmod sys;\n#[cfg(windows)]\n#[path = \"sys_windows.rs\"]\nmod sys;\n",
            ),
            ("src/sys.rs", "pub fn open() {}\n"),
            ("src/sys_windows.rs", windows),
            ("src/user.rs", "fn f() { crate::sys::open(); }\n"),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{windows}");
        used_by(&list, "src/user.rs")
    };
    let both = ["1 src/sys.rs open", "1 src/sys_windows.rs open"];
    assert_eq!(used("acme_pay::made! { pub fn open() }"), both);
    assert_eq!(used("acme_pay::made! { pub fn close() }"), both[..1]);
}

#[test]
fn a_function_added_to_a_type_in_another_file_is_that_files() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod order;\nmod pay;\nmod text;\nmod every;\nmod user;\n"),
            // 타입 인자의 이름은 가져온 타입의 이름과 같아도 다른 것이다.
            (
                "src/every.rs",
                "use crate::order::Order;\npub trait Every { fn every() {} }\nimpl<Order> Every for Order { fn every() {} }\n",
            ),
            (
                "src/order.rs",
                "pub struct Order;\nimpl Order { pub fn new() -> Self { Order } }\npub type Request = Order;\npub enum State { Paid }\n",
            ),
            (
                "src/pay.rs",
                "use crate::order::Order;\nimpl Order { pub fn pay() {} pub const FEE: u8 = 1; }\nimpl From<u8> for Order { fn from(_: u8) -> Self { Order } }\npub type Progress = crate::order::State;\n",
            ),
            (
                "src/text.rs",
                "impl From<&str> for crate::order::Order { fn from(_: &str) -> Self { todo!() } }\nimpl std::str::FromStr for crate::order::Order { fn from_str(_: &str) {} }\n",
            ),
            ("src/user.rs", code),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
        used_by(&list, "src/user.rs")
    };
    for (code, expected) in [
        ("fn f() { crate::order::Order::new(); }", &["1 src/order.rs Order"][..]),
        ("fn f() { crate::order::Order::pay(); }", &["1 src/order.rs Order", "1 src/pay.rs Order::pay"]),
        ("fn f() { crate::order::Order::FEE; }", &["1 src/order.rs Order", "1 src/pay.rs Order::FEE"]),
        ("fn f() { crate::order::Request::pay(); }", &["1 src/order.rs Request", "1 src/pay.rs Order::pay"]),
        (
            "type Own = crate::order::Order;\nfn f() { Own::new(); }",
            &["1 src/order.rs Order", "2 src/order.rs Order::new"],
        ),
        ("fn f() { crate::pay::Progress::Paid; }", &["1 src/order.rs State", "1 src/pay.rs Progress"]),
        ("fn f() { crate::order::Order::from_str(\"\"); }", &["1 src/order.rs Order", "1 src/text.rs Order::from_str"]),
        ("fn f() { crate::order::Order::every(); }", &["1 src/order.rs Order"]),
        // 두 파일이 같은 이름을 더하면 어느 것인지 알 수 없다.
        ("fn f() { crate::order::Order::from(1); }", &["1 src/order.rs Order"]),
        // 값의 메서드는 값의 타입을 알아야 하므로 적지 않는다.
        ("fn f(order: crate::order::Order) { order.pay(); }", &["1 src/order.rs Order"]),
    ] {
        assert_eq!(used(code), expected, "{code}");
    }
}

#[test]
fn a_trait_brought_by_a_star_is_used_through_its_methods() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod shown;\nmod draw;\nmod prelude;\nmod user;\n"),
            ("src/shown.rs", "pub trait Show { fn show(&self) {} fn both(&self) {} }\n"),
            (
                "src/draw.rs",
                "pub trait Draw { fn draw(&self) {} fn both(&self) {} }\ntrait Own { fn own(&self) {} }\npub struct Pen;\n",
            ),
            ("src/prelude.rs", "pub use crate::draw::*;\npub use crate::shown::Show as _;\n"),
            ("src/user.rs", code),
        ]);
        used_by(&list, "src/user.rs")
    };
    for (code, expected) in [
        (
            "use crate::prelude::*;\nfn f() {\n    1.draw();\n    1.show();\n}",
            &["3 src/draw.rs Draw", "4 src/shown.rs Show"][..],
        ),
        ("use crate::draw::*;\nfn f(_: Pen) {\n    1.draw();\n}", &["2 src/draw.rs Pen", "3 src/draw.rs Draw"]),
        ("use crate::prelude::*;\nfn f() { 1.other(); }", &["1 src/prelude.rs"]),
        // 두 `trait`에 같은 이름이 있으면 어느 것인지 알 수 없다.
        ("use crate::prelude::*;\nfn f() { 1.both(); }", &["1 src/prelude.rs"]),
        ("use crate::draw::*;\nfn f() { 1.own(); }", &["1 src/draw.rs"]),
    ] {
        assert_eq!(used(code), expected, "{code}");
    }
}

#[test]
fn a_name_the_language_or_the_documentation_hides_is_marked() {
    let used = |code: &str| {
        let list = found(&[
            ("src/lib.rs", "mod order;\nmod user;\n"),
            (
                "src/order/mod.rs",
                "pub mod service;\nmod inside { pub(super) fn up() {} }\nfn own() { self::inside::up(); crate::order::service::near(); }\n",
            ),
            (
                "src/order/service.rs",
                "pub fn open() {}\nfn own() {}\npub(crate) fn wide() {}\npub(super) fn near() {}\npub(in crate::order) fn within() {}\n\
                 #[doc(hidden)]\npub fn unlisted() {}\n#[macro_export]\nmacro_rules! shown { () => {}; }\n#[doc(hidden)]\n#[macro_export]\nmacro_rules! unshown { () => {}; }\n",
            ),
            ("src/user.rs", code),
        ]);
        assert_eq!(used_by(&list, "src/order/mod.rs"), ["3 src/order/service.rs near"]);
        used_by(&list, "src/user.rs")
    };
    for (code, expected) in [
        ("use crate::order::service::open;", "1 src/order/service.rs open"),
        ("use crate::order::service::own;", "1 src/order/service.rs own (hidden)"),
        ("use crate::order::service::wide;", "1 src/order/service.rs wide"),
        ("use crate::order::service::near;", "1 src/order/service.rs near (hidden)"),
        ("use crate::order::service::within;", "1 src/order/service.rs within (hidden)"),
        ("use crate::order::service::unlisted;", "1 src/order/service.rs unlisted (hidden)"),
        ("use crate::shown;", "1 src/order/service.rs shown"),
        ("use crate::unshown;", "1 src/order/service.rs unshown (hidden)"),
    ] {
        assert_eq!(used(code), [expected], "{code}");
    }
}

#[test]
fn what_is_offered_to_other_languages_is_found_by_its_symbol() {
    let used = |offer: &str, wanted: &str| {
        let list = found(&[
            ("src/lib.rs", "mod offer;\nmod user;\n"),
            ("src/offer.rs", &format!("pub struct Shop;\npub trait Close {{ fn close(); }}\n{offer}\n")),
            ("src/user.rs", &format!("unsafe extern \"C\" {{\n    fn malloc();\n    {wanted}\n}}\n")),
        ]);
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{offer}");
        used_by(&list, "src/user.rs")
    };
    // 두 속성을 붙일 수 있는 자리는 Rust Reference의 'Application binary interface'에 있다.
    for (offer, wanted, expected) in [
        ("#[unsafe(no_mangle)]\npub extern \"C\" fn shop_pay() {}", "fn shop_pay();", "shop_pay"),
        ("#[unsafe(export_name = \"shop_stop\")]\nfn stop() {}", "#[link_name = \"shop_stop\"] fn halt();", "stop"),
        ("#[no_mangle]\npub static LIMIT: u8 = 1;", "static LIMIT: u8;", "LIMIT"),
        ("#[export_name = \"shop_limit\"]\nstatic LIMIT: u8 = 1;", "static shop_limit: u8;", "LIMIT"),
        ("impl Shop {\n    #[no_mangle]\n    pub fn shop_open() {}\n}", "fn shop_open();", "Shop::shop_open"),
        (
            "impl Close for Shop {\n    #[export_name = \"shop_close\"]\n    fn close() {}\n}",
            "fn shop_close();",
            "Shop::close",
        ),
        // 둘을 함께 붙이면 이름을 적은 쪽을 따른다.
        ("#[export_name = \"shop_a\"]\n#[no_mangle]\nfn a() {}", "fn shop_a();", "a"),
        ("#[no_mangle]\n#[export_name = \"shop_a\"]\nfn a() {}", "fn shop_a();", "a"),
    ] {
        assert_eq!(used(offer, wanted), [format!("3 src/offer.rs {expected}")], "{offer}");
    }
    assert_eq!(used("#[export_name = \"shop_a\"]\n#[no_mangle]\nfn a() {}", "fn a();"), Vec::<String>::new());
}
