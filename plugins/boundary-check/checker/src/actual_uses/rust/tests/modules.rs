//! `mod`가 가리키는 파일을 찾는 방법. 자리마다의 답은 Rust Reference의 'Modules'에 있는 표와, 표에 없는 것은 컴파일러로 확인한
//! 결과다.

use crate::actual_uses::rust::tests::support::{found, unresolved, used_by};
use crate::actual_uses::use_list::uses::UseList;

/// `files`의 `mod`를 따라가 `path`로 부르면 `file`의 것인지.
fn assert_leads(files: &[(&str, &str)], path: &str, file: &str) {
    let user = format!("fn use_it() {{ {path}::made(); }}\n");
    let list = found(&[files, &[(file, "pub fn made() {}\n"), ("src/user.rs", &user)]].concat());
    assert_eq!(used_by(&list, "src/user.rs"), [format!("1 {file} made")], "{files:?}");
    assert_eq!(unresolved(&list), Vec::<String>::new(), "{files:?}");
}

#[test]
fn a_module_is_found_where_the_compiler_looks_for_it() {
    for (files, path, file) in [
        (&[("src/lib.rs", "mod a;\nmod user;\n")][..], "crate::a", "src/a.rs"),
        (&[("src/lib.rs", "mod a;\nmod user;\n")], "crate::a", "src/a/mod.rs"),
        (&[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "pub mod b;\n")], "crate::a::b", "src/a/b.rs"),
        (&[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a/mod.rs", "pub mod b;\n")], "crate::a::b", "src/a/b.rs"),
        (&[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "pub mod b;\n")], "crate::a::b", "src/a/b/mod.rs"),
        (&[("src/lib.rs", "mod a { pub mod b; }\nmod user;\n")], "crate::a::b", "src/a/b.rs"),
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "pub mod b { pub mod c; }\n")],
            "crate::a::b::c",
            "src/a/b/c.rs",
        ),
        // `#[path]`는 파일이 있는 디렉터리에서부터 찾는다.
        (&[("src/lib.rs", "#[path = \"x/y.rs\"]\nmod a;\nmod user;\n")], "crate::a", "src/x/y.rs"),
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "#[path = \"y.rs\"]\npub mod b;\n")],
            "crate::a::b",
            "src/y.rs",
        ),
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a/mod.rs", "#[path = \"y.rs\"]\npub mod b;\n")],
            "crate::a::b",
            "src/a/y.rs",
        ),
        // 같은 파일에 적은 모듈 안에서는, 그 모듈의 디렉터리에서부터 찾는다.
        (&[("src/lib.rs", "mod a { #[path = \"y.rs\"] pub mod b; }\nmod user;\n")], "crate::a::b", "src/a/y.rs"),
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "pub mod b { #[path = \"y.rs\"] pub mod c; }\n")],
            "crate::a::b::c",
            "src/a/b/y.rs",
        ),
        (&[("src/lib.rs", "#[path = \"x\"]\nmod a { pub mod b; }\nmod user;\n")], "crate::a::b", "src/x/b.rs"),
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "#[path = \"x\"]\npub mod b { pub mod c; }\n")],
            "crate::a::b::c",
            "src/x/c.rs",
        ),
        // `#[path]`로 불러온 파일의 하위 모듈은 그 파일 옆에 있다.
        (
            &[("src/lib.rs", "#[path = \"x/y.rs\"]\nmod a;\nmod user;\n"), ("src/x/y.rs", "pub mod b;\n")],
            "crate::a::b",
            "src/x/b.rs",
        ),
        (&[("src/lib.rs", "#[cfg_attr(unix, path = \"unix.rs\")]\nmod a;\nmod user;\n")], "crate::a", "src/unix.rs"),
        (&[("src/lib.rs", "#[cfg_attr(unix, path = \"unix.rs\")]\nmod a;\nmod user;\n")], "crate::a", "src/a.rs"),
        (&[("src/lib.rs", "mod r#type;\nmod user;\n")], "crate::r#type", "src/type.rs"),
        // `include!`로 넣은 파일의 정의는 넣은 자리의 것이고, 하위 모듈은 넣은 파일 옆에서 찾는다.
        (
            &[("src/lib.rs", "mod a;\nmod user;\n"), ("src/a.rs", "include!(\"part/b.rs\");\n")],
            "crate::a",
            "src/part/b.rs",
        ),
        (
            &[("src/lib.rs", "mod a { include!(\"part/b.rs\"); }\nmod user;\n"), ("src/part/b.rs", "pub mod c;\n")],
            "crate::a::c",
            "src/part/c.rs",
        ),
    ] {
        assert_leads(files, path, file);
    }
}

#[test]
fn a_module_in_a_function_is_found_beside_the_file() {
    let list = found(&[
        ("src/lib.rs", "mod a;\n"),
        (
            "src/a.rs",
            "fn f() {\n    #[path = \"y.rs\"]\n    mod b;\n    b::made();\n    mod c {\n        #[path = \"z.rs\"]\n        pub mod d;\n        pub fn g() { super::top::f(); }\n    }\n    c::d::made();\n}\nmod top { pub fn f() {} }\n",
        ),
        ("src/y.rs", "pub fn made() {}\n"),
        ("src/c/z.rs", "pub fn made() {}\n"),
    ]);
    assert_eq!(used_by(&list, "src/a.rs"), ["4 src/y.rs made", "10 src/c/z.rs made"]);
}

fn reported(files: &[(&str, &str)]) -> (UseList, Vec<String>) {
    let list = found(files);
    let reported = unresolved(&list);
    (list, reported)
}

#[test]
fn loading_a_file_a_plain_mod_would_not_reach_is_a_use() {
    for (user, code, expected) in [
        ("src/order.rs", "#[path = \"pay/fee.rs\"]\nmod fee;\n", &["2 src/pay/fee.rs"][..]),
        // 그 안의 이름을 쓰는 곳이 따로 있어도, 불러온 줄을 적는다.
        (
            "src/order.rs",
            "#[path = \"pay/fee.rs\"]\nmod fee;\nfn f() { fee::pay(); }\n",
            &["2 src/pay/fee.rs", "3 src/pay/fee.rs pay"],
        ),
        (
            "src/order.rs",
            "include!(\"pay/fee.rs\");\nfn f() { pay(); }\n",
            &["1 src/pay/fee.rs", "2 src/pay/fee.rs pay"],
        ),
        ("src/pay.rs", "#[path = \"pay/fee.rs\"]\nmod cost;\n", &[]),
        ("src/pay/mod.rs", "#[path = \"fee.rs\"]\nmod cost;\n", &[]),
        ("src/pay.rs", "#[path = \"pay/tax/mod.rs\"]\nmod cost;\n", &[]),
        // 바깥의 모듈에 붙인 `#[path]` 때문에 다른 자리로 간 것도 같다.
        ("src/order.rs", "#[path = \"pay\"]\nmod own { mod fee; }\n", &["2 src/pay/fee.rs"]),
        ("src/order.rs", "#[path = \"pay\"]\nmod own { #[path = \"fee.rs\"] mod cost; }\n", &["2 src/pay/fee.rs"]),
        ("src/order.rs", "#[path = \".\"]\nmod own { mod pay { mod fee; } }\n", &["2 src/pay/fee.rs"]),
        ("src/pay.rs", "#[path = \"pay/tax\"]\nmod tax { #[path = \"mod.rs\"] mod cost; }\n", &[]),
    ] {
        let module = if user == "src/order.rs" { "mod order;\n" } else { "mod pay;\n" };
        let (list, reported) = reported(&[
            ("src/lib.rs", module),
            (user, code),
            ("src/pay/fee.rs", "pub fn pay() {}\n"),
            ("src/pay/tax/mod.rs", ""),
        ]);
        assert_eq!(
            (used_by(&list, user), reported),
            (expected.iter().map(ToString::to_string).collect(), vec![]),
            "{user}"
        );
    }
    // 다른 자리로 간 파일에서 이름대로 이어지는 파일은, 그 파일에게는 보통의 `mod`가 찾는 자리에 있다.
    let (list, _) = reported(&[
        ("src/lib.rs", "#[path = \"pay\"]\nmod own { mod fee; }\n"),
        ("src/pay/fee.rs", "mod rate;\n"),
        ("src/pay/fee/rate.rs", ""),
    ]);
    assert_eq!(used_by(&list, "src/lib.rs"), ["2 src/pay/fee.rs"]);
    assert_eq!(used_by(&list, "src/pay/fee.rs"), Vec::<String>::new());
}

#[test]
fn a_module_that_cannot_be_read_is_reported_once() {
    let (list, reported) = reported(&[
        ("src/lib.rs", "mod missing;\nmod broken;\n#[path = \"other.rs\"]\nmod elsewhere;\nmod user;\n"),
        ("src/broken.rs", "\nfn broken(:\n"),
        (
            "src/user.rs",
            "use crate::missing::f;\nuse crate::broken::g;\nfn h() { f(); g(); crate::missing::i(); }\nmod inner {\n    use crate::broken::*;\n    fn j() { k(); }\n}\n",
        ),
    ]);
    let expected = [
        "src/broken.rs:2 the file is not valid Rust (expected one of: identifier, `::`, `<`, `_`, literal, `const`, `ref`, `mut`, `&`, parentheses, square brackets, `..`, `const`)",
        "src/lib.rs:1 `mod missing;` leads to no file in the project (tried `src/missing.rs`, `src/missing/mod.rs`)",
        "src/lib.rs:4 `mod elsewhere;` leads to no file in the project (tried `src/other.rs`)",
        "src/user.rs:2 `src/broken.rs` could not be read, so where `g` is defined is unknown",
    ];
    assert_eq!(reported[1..], expected[1..]);
    assert!(reported[0].starts_with("src/broken.rs:2 the file is not valid Rust ("), "{}", reported[0]);
    assert_eq!(used_by(&list, "src/user.rs"), ["2 src/broken.rs"]);
    assert!(!list.read_files.iter().any(|file| file.to_string() == "src/broken.rs"));
}

#[test]
fn a_module_outside_the_project_is_reported() {
    let (list, reported) = reported(&[
        (
            "src/lib.rs",
            "#[path = \"../../shared/own.rs\"]\nmod own;\n#[path = \"../../shared\"]\nmod more {\n    mod fee;\n    mod deep { mod fee; }\n}\n",
        ),
        // 이름이 같은 파일이 프로젝트에 있어도, 밖의 파일을 부른 것이다.
        ("src/fee.rs", ""),
        ("src/more/fee.rs", ""),
        ("src/more/deep/fee.rs", ""),
    ]);
    let outside = "`mod fee;` leads to no file in the project (its directory is outside the project)";
    let expected = [
        "src/lib.rs:2 `mod own;` leads to no file in the project (tried `../../shared/own.rs`)".to_owned(),
        format!("src/lib.rs:5 {outside}"),
        format!("src/lib.rs:6 {outside}"),
    ];
    assert_eq!((used_by(&list, "src/lib.rs"), reported), (vec![], expected.to_vec()));
}

#[test]
fn a_file_of_two_crates_is_read_in_both() {
    let (list, reported) = reported(&[
        ("src/lib.rs", "pub mod order;\nmod shared;\nmod own;\n"),
        ("src/main.rs", "mod shared;\nmod own;\nuse shop::order::place;\nfn main() { place(); own::run(); }\n"),
        ("src/order.rs", "pub fn place() {}\n"),
        ("src/shared.rs", "pub fn f() { crate::own::run(); }\n"),
        ("src/own.rs", "pub fn run() {}\n"),
        ("tests/first.rs", "mod common;\nfn f() { common::setup(); }\n"),
        ("tests/second.rs", "mod common;\nuse shop::order;\nfn f() { common::setup(); order::place(); }\n"),
        ("tests/common/mod.rs", "pub fn setup() { crate::f(); shop::order::place(); }\n"),
    ]);
    assert_eq!(reported, Vec::<String>::new());
    assert_eq!(used_by(&list, "src/main.rs"), ["3 src/order.rs place", "4 src/own.rs run"]);
    assert_eq!(used_by(&list, "src/shared.rs"), ["1 src/own.rs run"]);
    assert_eq!(used_by(&list, "tests/second.rs"), ["3 src/order.rs place", "3 tests/common/mod.rs setup"]);
    let expected = ["1 src/order.rs place", "1 tests/first.rs f (hidden)", "1 tests/second.rs f (hidden)"];
    assert_eq!(used_by(&list, "tests/common/mod.rs"), expected.map(|one| one.replace(" (hidden)", "")));
}

#[test]
fn a_file_no_mod_leads_to_is_read_alone() {
    let (list, reported) = reported(&[
        ("src/lib.rs", "pub mod order;\n"),
        ("src/order.rs", "pub fn place() {}\n"),
        ("examples/show.rs", "fn main() { shop::order::place(); }\n"),
        (
            "src/left.rs",
            "mod inside;\nfn f() {\n    crate::order::place();\n    super::order::place();\n    inside::g();\n}\n",
        ),
        ("src/left/inside.rs", "pub fn g() {}\n"),
        ("src/inside.rs", "pub fn g() { super::f(); }\n"),
    ]);
    assert_eq!(used_by(&list, "examples/show.rs"), ["1 src/order.rs place"]);
    // 앞에서 혼자 읽었더라도, 뒤에 읽은 파일의 모듈이면 그 모듈로 읽는다.
    assert_eq!(used_by(&list, "src/left.rs"), ["5 src/inside.rs g"]);
    assert_eq!(used_by(&list, "src/inside.rs"), ["1 src/left.rs f"]);
    let reason = "no `mod` in the project leads to this file, so what `crate` and `super` mean in it is unknown";
    assert_eq!(reported, [format!("src/left.rs:3 {reason}")]);
    // 무엇을 만드는지 모르는 매크로를 부르거나 라이브러리의 이름을 모두 가져와도, `crate`의 이름이 거기에서 왔다고 보지 않는다.
    for code in ["acme_pay::made!();", "use acme_pay::*;"] {
        let code = format!("{code}\nfn f() {{ crate::order::place(); }}\n");
        let list = found(&[("src/lib.rs", ""), ("src/left.rs", &code)]);
        assert_eq!(unresolved(&list), [format!("src/left.rs:2 {reason}")], "{code}");
        assert_eq!(used_by(&list, "src/left.rs"), Vec::<String>::new(), "{code}");
    }
}
