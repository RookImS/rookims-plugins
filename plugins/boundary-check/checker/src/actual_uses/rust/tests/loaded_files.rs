//! 컴파일할 때 파일을 불러오는 매크로와 속성에서, 불러오는 파일과 그 안의 코드가 보는 이름을 찾는지.

use crate::actual_uses::rust::tests::support::{exposed_by, found, unresolved, used_by};

#[test]
fn a_file_loaded_by_a_macro_is_used_whole() {
    let list = found(&[
        ("Cargo.toml", "[package]\nname = 'shop'\nedition = '2024'\nbuild = false\n[dependencies]\nacme-pay = '1'\n"),
        ("src/lib.rs", "#![doc = include_str!(\"../README.md\")]\nmod user;\n"),
        ("README.md", ""),
        ("data/rates.json", ""),
        ("src/words.txt", ""),
        ("src/shown.natvis", ""),
        ("src/v1.txt", ""),
        ("src/value.rs", "[1, crate::missing()]\n"),
        (
            "src/user.rs",
            "const A: &str = include_str!(\"words.txt\");\nconst B: &[u8] = include_bytes!(\"../data/rates.json\");\n\
             const C: &str = include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/data/\", \"rates.json\"));\n\
             const D: [u8; 2] = include!(\"value.rs\");\n#[debugger_visualizer(natvis_file = \"shown.natvis\")]\nmod e {}\n\
             const F: &str = include_str!(\"/etc/hosts\");\nconst G: &str = include_str!(\"../../outside.txt\");\n\
             const H: &str = include_str!(\"none.txt\");\nconst I: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\n\
             const J: &str = include_str!(env!(\"RATES\"));\nconst K: &str = include_str!(name!());\n\
             const L: &str = include_str!(concat!('v', 1, \".txt\"));\n",
        ),
    ]);
    assert_eq!(used_by(&list, "src/lib.rs"), ["1 README.md"]);
    assert_eq!(
        used_by(&list, "src/user.rs"),
        ["1 src/words.txt", "2 data/rates.json", "4 src/value.rs", "5 src/shown.natvis", "13 src/v1.txt"]
    );
    let expected = [
        "src/user.rs:9 `src/none.txt`, which it loads, is not in the project",
        "src/user.rs:10 the file it loads is made while the package is built",
        "src/user.rs:11 the path of the file it loads depends on an environment variable",
        "src/user.rs:12 the path of the file it loads is computed",
        "src/value.rs:1 `missing` is not defined in `src/lib.rs`",
    ];
    assert_eq!(unresolved(&list), expected);
}

#[test]
fn a_path_written_for_windows_is_read() {
    for (code, expected) in [
        (r#"const A: &str = include_str!("..\\data\\rates.json");"#, "1 data/rates.json"),
        (r#"const A: &str = include_str!(r"..\data\rates.json");"#, "1 data/rates.json"),
        (
            r#"const A: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "\\data\\rates.json"));"#,
            "1 data/rates.json",
        ),
        (r#"include!("..\\code\\pay.rs");"#, "1 code/pay.rs"),
        (r#"#[path = "..\\code\\pay.rs"] mod pay;"#, "1 code/pay.rs"),
        (r#"#[path = "..\\code"] mod own { mod pay; }"#, "1 code/pay.rs"),
        (r#"#[debugger_visualizer(natvis_file = "..\\data\\shown.natvis")] mod own {}"#, "1 data/shown.natvis"),
    ] {
        let list =
            found(&[("src/lib.rs", code), ("data/rates.json", ""), ("data/shown.natvis", ""), ("code/pay.rs", "")]);
        assert_eq!((used_by(&list, "src/lib.rs"), unresolved(&list)), (vec![expected.to_owned()], vec![]), "{code}");
    }
}

#[test]
fn an_expression_in_an_included_file_sees_the_names_around_the_call() {
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        ("src/shape.rs", "pub const PI: u8 = 3;\npub fn area() -> u8 { 1 }\n"),
        (
            "src/user.rs",
            "use crate::shape::PI;\nconst A: [u8; 2] = include!(\"table.rs\");\n\
             fn f() {\n    use crate::shape::area;\n    fn own() {}\n    include!(\"value.rs\");\n}\n\
             const B: &str = include_str!(\"text.rs\");\n",
        ),
        ("src/table.rs", "[PI, crate::shape::PI]\n"),
        ("src/value.rs", "{ own(); area() + local }\n"),
        ("src/text.rs", "[PI]\n"),
    ]);
    assert_eq!(used_by(&list, "src/table.rs"), ["1 src/shape.rs PI"]);
    assert_eq!(used_by(&list, "src/value.rs"), ["1 src/shape.rs area", "1 src/user.rs own"]);
    // 넣은 자리의 변수일 수 있는 이름은 알리지 않고, 글로 읽는 파일은 넣은 자리의 코드가 되지 않는다.
    assert_eq!((used_by(&list, "src/text.rs"), unresolved(&list)), (vec![], vec![]));
}

#[test]
fn a_macro_of_an_included_file_is_found() {
    let list = found(&[
        ("src/lib.rs", "include!(\"part.rs\");\nfn f() { made!(); }\n"),
        // 넣은 파일에서 매크로가 나오는 차례는, 넣는 파일에서 부르는 차례보다 뒤다.
        ("src/part.rs", "fn a() {}\nfn b() {}\nfn c() {}\nfn d() {}\nfn e() {}\nmacro_rules! made { () => {}; }\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/lib.rs"), ["1 src/part.rs", "2 src/part.rs made"]);
}

#[test]
fn a_file_loaded_inside_what_another_macro_receives_is_found() {
    let used = |file: &str, code: &str| {
        let list = found(&[
            ("src/lib.rs", if file == "src/user.rs" { "mod user;\n" } else { "" }),
            ("src/main.rs", "fn main() {}\n"),
            ("src/words.txt", ""),
            ("data/rates.json", ""),
            (file, code),
        ]);
        (used_by(&list, file), unresolved(&list))
    };
    for (file, code, expected) in [
        ("src/user.rs", "acme_pay::list! { x => include_str!(\"words.txt\") }", "1 src/words.txt"),
        (
            "src/user.rs",
            "acme_pay::list! { x => [acme_pay::ask!(y => include_str!(\"words.txt\"))] }",
            "1 src/words.txt",
        ),
        ("src/user.rs", "#[acme_pay::plan(about = include_str!(\"words.txt\"))]\nstruct A;", "1 src/words.txt"),
        ("src/user.rs", "#[acme_pay::plan(about(text = [include_str!(\"words.txt\")]))]\nstruct A;", "1 src/words.txt"),
        ("tests/run.rs", "acme_pay::list! { x => env!(\"CARGO_BIN_EXE_shop\") }", "1 src/main.rs"),
        // 패키지에서부터 적은 경로는 매크로를 어디에서 부르든 같다.
        (
            "src/user.rs",
            "macro_rules! rates { () => { include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/data/rates.json\")) }; }",
            "1 data/rates.json",
        ),
    ] {
        assert_eq!(used(file, code), (vec![expected.to_owned()], vec![]), "{code}");
    }
    // 그 밖의 경로는 매크로를 부른 파일에서부터 찾는다.
    let reason = "the file it loads depends on where the macro is called and what it receives";
    for code in [
        "macro_rules! words { () => { include_str!(\"words.txt\") }; }",
        "macro_rules! words { ($name:literal) => { include_str!(concat!($name, \".txt\")) }; }",
        "macro_rules! words { ($name:literal) => { println!(\"{}\", include_str!($name)) }; }",
    ] {
        assert_eq!(used("src/user.rs", code), (vec![], vec![format!("src/user.rs:1 {reason}")]), "{code}");
    }
    let made = "macro_rules! made { () => { include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\")); }; }";
    assert_eq!(used("src/user.rs", made).1, ["src/user.rs:1 the file it loads is made while the package is built"]);
}

#[test]
fn code_brought_in_is_read_whatever_its_extension() {
    let list = found(&[
        ("Cargo.toml", "[package]\nname = 'shop'\nedition = '2024'\n[[bin]]\nname = 'tool'\npath = 'tool.rs.in'\n"),
        ("tool.rs.in", "fn main() { shop::run(); }\n"),
        (
            "src/lib.rs",
            "mod order;\n#[path = \"helpers.rs.raw\"]\nmod helpers;\ninclude!(\"more.inc\");\npub fn run() {\n    helpers::help();\n    more();\n}\n",
        ),
        ("src/order.rs", "pub fn place() {}\n"),
        // 넣은 파일이 다른 파일을 또 넣을 수 있다.
        ("src/helpers.rs.raw", "include!(\"deep.inc\");\npub fn help() { crate::order::place(); deep(); }\n"),
        ("src/deep.inc", "fn deep() { crate::order::place(); }\n"),
        ("src/more.inc", "fn more() { crate::order::place(); }\n"),
        ("src/other.inc", "fn other() {}\n"),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(used_by(&list, "src/lib.rs"), ["4 src/more.inc", "6 src/helpers.rs.raw help", "7 src/more.inc more"]);
    assert_eq!(used_by(&list, "src/helpers.rs.raw"), ["1 src/deep.inc", "2 src/deep.inc deep", "2 src/order.rs place"]);
    assert_eq!(used_by(&list, "src/deep.inc"), ["1 src/order.rs place"]);
    assert_eq!(used_by(&list, "src/more.inc"), ["1 src/order.rs place"]);
    assert_eq!(used_by(&list, "tool.rs.in"), ["1 src/lib.rs run"]);
    let read: Vec<String> = list.read_files.iter().map(ToString::to_string).collect();
    let expected = ["src/deep.inc", "src/helpers.rs.raw", "src/lib.rs", "src/more.inc", "src/order.rs", "tool.rs.in"];
    assert_eq!(read, expected);
}

#[test]
fn a_file_left_out_of_version_control_holds_the_names_looked_for_in_it() {
    let list = found(&[
        (".gitignore", "made.rs\npart.rs\n"),
        ("src/lib.rs", "pub mod made;\npub mod shape { include!(\"part.rs\"); }\nmod user;\nmod whole;\n"),
        ("src/whole.rs", "pub use crate::made;\n"),
        ("src/made.rs", ""),
        ("src/part.rs", ""),
        (
            "src/user.rs",
            "use crate::made::pay;\nuse crate::made::kind::*;\npub fn f(_: crate::made::Fee) {\n    pay();\n    crate::shape::area();\n    Round::new();\n}\n",
        ),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    let expected =
        ["1 src/made.rs pay", "2 src/made.rs kind", "3 src/made.rs Fee", "5 src/part.rs area", "6 src/made.rs Round"];
    let mut used = used_by(&list, "src/user.rs");
    used.sort();
    assert_eq!(used, expected);
    assert_eq!(exposed_by(&list, "src/user.rs"), ["3 f -> src/made.rs"]);
    assert_eq!(used_by(&list, "src/whole.rs"), ["1 src/made.rs"]);
}

#[test]
fn names_of_an_included_file_that_was_not_read_are_not_taken_for_missing() {
    let reported = |files: &[(&str, &str)]| {
        let code = ("src/lib.rs", "include!(\"part.rs\");\nfn f() { part(); crate::other(); }\n");
        unresolved(&found(&[&[code], files].concat()))
    };
    // 넣는 곳에서 이미 알렸다.
    assert_eq!(reported(&[]), ["src/lib.rs:1 `src/part.rs`, which it loads, is not in the project"]);
    let broken = reported(&[("src/part.rs", "fn part(:\n")]);
    let reason =
        |name: &str| format!("src/lib.rs:2 `src/part.rs` could not be read, so where `{name}` is defined is unknown");
    assert_eq!(broken[..2], [reason("other"), reason("part")]);
    assert!(broken[2].starts_with("src/part.rs:1 the file is not valid Rust ("), "{broken:?}");
    // 식의 자리에 넣은 파일은 이름을 더하지 않는다.
    let list = found(&[("src/lib.rs", "const A: u8 = include!(\"none.rs\");\nfn f() { part(); }\n")]);
    let expected = [
        "src/lib.rs:1 `src/none.rs`, which it loads, is not in the project",
        "src/lib.rs:2 `part` is not defined where this code can see it",
    ];
    assert_eq!(unresolved(&list), expected);
}
