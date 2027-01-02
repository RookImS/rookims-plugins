//! `#[cfg(test)]`처럼 테스트할 때만 컴파일되는 코드를 가려, 거기에서 쓰는 것과 거기에 정의된 것을 표시하는지.

use crate::actual_uses::rust::tests::support::{exposed_by, found, found_with, unresolved, used_by};

const STATE: &str = "table: orders";
const USER: &str = "src/order.rs";

/// 테스트할 때만 컴파일되는 코드와 다른 파일의 관계가 모두 들어 있는 프로젝트.
const FILES: [(&str, &str); 7] = [
    ("src/lib.rs", "mod order;\nmod samples;\n"),
    (
        "src/samples.rs",
        "pub fn sample() {}\npub struct Sample;\npub trait Show { fn show(&self) {} }\n\
         #[unsafe(no_mangle)]\npub extern \"C\" fn shop_pay() {}\n",
    ),
    (
        USER,
        "#[cfg(test)]\nmod tests {\n    use crate::samples::sample;\n    #[test]\n    fn f() { sample(); }\n}\n\
         #[cfg(test)]\nmod checks;\n#[cfg(test)]\nmod gone;\n#[cfg(test)]\n#[path = \"../made/list.rs\"]\nmod list;\n\
         #[cfg(test)]\nunsafe extern \"C\" { fn shop_pay(); }\n\
         #[cfg(test)]\npub fn g(_: crate::samples::Sample) { let _ = \"SELECT id FROM orders\"; }\n\
         pub struct Order;\nimpl Order {\n    #[cfg(test)]\n    pub fn h() { include_str!(\"words.txt\"); }\n}\n\
         #[test]\nfn i() {\n    use crate::samples::*;\n    1.show();\n}\n",
    ),
    (
        "src/order/checks.rs",
        "use crate::samples::sample;\nfn f() { sample(); orders(); }\nfn orders() {}\n\
         unsafe extern \"C\" { fn shop_pay(); }\npub fn g(_: crate::samples::Sample) {}\n",
    ),
    ("src/words.txt", ""),
    ("made/list.rs", ""),
    ("tests/order.rs", "#![cfg(test)]\nuse shop::missing;\n"),
];

#[test]
fn what_code_only_for_tests_uses_is_marked() {
    let list = found_with(&FILES, &[STATE]);
    let expected = [
        "3 src/samples.rs sample (test)",
        "13 made/list.rs (test of test)",
        "15 src/samples.rs shop_pay (test)",
        "17 src/samples.rs Sample (test)",
        "21 src/words.txt (test)",
        "26 src/samples.rs Show (test)",
    ];
    assert_eq!(used_by(&list, USER), expected);
    let expected =
        ["1 src/samples.rs sample (test)", "4 src/samples.rs shop_pay (test)", "5 src/samples.rs Sample (test)"];
    assert_eq!(used_by(&list, "src/order/checks.rs"), expected);
    // 테스트에 드러나는 타입은 판정하지 않으므로 적지 않는다.
    for file in [USER, "src/order/checks.rs"] {
        assert_eq!(exposed_by(&list, file), Vec::<String>::new());
    }
    // 상태의 이름과 알아내지 못한 곳은 어디에 있든 적는다.
    let states: Vec<String> = list.states.iter().map(|one| format!("{}:{}", one.file, one.line)).collect();
    assert_eq!(states, ["src/order.rs:17", "src/order/checks.rs:2", "src/order/checks.rs:3"]);
    assert_eq!(unresolved(&list).len(), 2, "{:?}", unresolved(&list));
}

#[test]
fn a_file_loaded_by_its_path_is_used_by_a_test_only_where_a_test_loads_it() {
    let files = [
        ("src/lib.rs", "mod order;\n#[path = \"../made/list.rs\"]\nmod list;\n"),
        ("src/order.rs", "#[cfg(test)]\n#[path = \"../made/list.rs\"]\nmod list;\n#[cfg(test)]\nmod checks;\n"),
        ("src/order/checks.rs", "#[path = \"../../made/list.rs\"]\nmod list;\n"),
        ("made/list.rs", ""),
    ];
    let list = found(&files);
    assert_eq!(used_by(&list, "src/lib.rs"), ["3 made/list.rs"]);
    assert_eq!(used_by(&list, "src/order.rs"), ["3 made/list.rs (test)"]);
    assert_eq!(used_by(&list, "src/order/checks.rs"), ["2 made/list.rs (test)"]);
}

/// `src/order.rs`에 `code`를 적은 프로젝트에서, 그 파일이 쓰는 것.
fn used_by_order(code: &str) -> Vec<String> {
    let files = [
        ("src/lib.rs", "mod order;\nmod clock;\nmod zone;\n#[cfg(test)]\nmod fakes;\n"),
        (
            "src/clock.rs",
            "pub fn now() {}\npub trait Tick { fn tick(&self) {} }\n\
             #[cfg(test)]\npub mod samples {\n    pub fn noon() {}\n}\n\
             #[cfg(test)]\npub fn stop() {}\n#[cfg(not(test))]\npub fn stop() {}\npub struct Clock;\n",
        ),
        (
            "src/zone.rs",
            "use crate::clock::Clock;\nimpl Clock {\n    pub fn local() {}\n    #[cfg(test)]\n    pub fn fixed() {}\n    \
             #[cfg(test)]\n    pub fn zone() {}\n    #[cfg(not(test))]\n    pub fn zone() {}\n}\n\
             #[cfg(test)]\nimpl Clock { pub fn utc() {} pub fn summer() {} }\n\
             #[cfg(not(test))]\nimpl Clock { pub fn summer() {} }\n",
        ),
        ("src/fakes.rs", "pub fn now() {}\n"),
        ("src/order.rs", code),
    ];
    used_by(&found(&files), "src/order.rs")
}

#[test]
fn the_same_thing_is_listed_for_the_test_and_for_the_rest_of_the_file() {
    let code = "#[cfg(test)]\nmod tests {\n    use crate::clock::now;\n    fn f() { now(); }\n}\n\
                fn g() { crate::clock::now(); }\n";
    assert_eq!(used_by_order(code), ["3 src/clock.rs now (test)", "6 src/clock.rs now"]);
    // 모듈을 거쳐 쓴 것이 테스트뿐이면, 일반 코드의 `use`는 모듈을 통째로 쓰는 것이다.
    let code = "use crate::clock;\n#[cfg(test)]\nfn f() { clock::now(); }\n";
    assert_eq!(used_by_order(code), ["1 src/clock.rs", "3 src/clock.rs now (test)"]);
    // 일반 코드는 테스트만 가져온 `trait`을 쓰지 못하고, 테스트는 일반 코드가 가져온 것도 쓴다.
    let code = "#[cfg(test)]\nuse crate::clock::*;\nfn f() { 1.tick(); }\n";
    assert_eq!(used_by_order(code), ["2 src/clock.rs (test)"]);
    let code = "use crate::clock::*;\n#[test]\nfn f() { 1.tick(); }\n";
    assert_eq!(used_by_order(code), ["1 src/clock.rs", "3 src/clock.rs Tick (test)"]);
}

#[test]
fn what_is_defined_only_for_tests_is_marked() {
    let code = "#[cfg(test)]\nmod tests {\n    fn f() { crate::clock::samples::noon(); crate::fakes::now(); }\n}\n";
    assert_eq!(used_by_order(code), ["3 src/clock.rs noon (test of test)", "3 src/fakes.rs now (test of test)"]);
    // 테스트에만 있는 것을 쓰는 코드는, 어디에 적혀 있든 테스트할 때만 컴파일된다.
    let code = "fn f() {\n    #[cfg(test)]\n    crate::fakes::now();\n}\n";
    assert_eq!(used_by_order(code), ["3 src/fakes.rs now (test of test)"]);
    let code = "#[cfg(test)]\nuse crate::fakes::now;\n#[cfg(not(test))]\nuse crate::clock::now;\nfn f() { now(); }\n";
    assert_eq!(used_by_order(code), ["2 src/fakes.rs now (test of test)", "4 src/clock.rs now"]);
    assert_eq!(
        used_by_order("fn f() { crate::clock::stop(); }"),
        ["1 src/clock.rs stop", "1 src/clock.rs stop (test of test)"]
    );
    let code = "use crate::clock::Clock;\n#[test]\nfn f() {\n    Clock::local();\n    Clock::fixed();\n    Clock::utc();\n    \
                Clock::zone();\n    Clock::summer();\n}\n";
    let expected = [
        "1 src/clock.rs Clock",
        "4 src/clock.rs Clock (test)",
        "4 src/zone.rs Clock::local (test)",
        "5 src/zone.rs Clock::fixed (test of test)",
        "6 src/zone.rs Clock::utc (test of test)",
        "7 src/zone.rs Clock::zone (test)",
        "8 src/zone.rs Clock::summer (test)",
    ];
    assert_eq!(used_by_order(code), expected);
}

#[test]
fn a_condition_that_only_a_test_meets_is_told_apart() {
    for (attribute, is_test_only) in [
        ("#[cfg(test)]", true),
        ("#[cfg(all(unix, test))]", true),
        ("#[cfg(all(unix, any(test)))]", true),
        ("#[cfg(any(test, all(unix, test)))]", true),
        ("#[test]", true),
        ("#[acme_pay::test(threads = 1)]", true),
        ("#[cfg_attr(unix, cfg(test))]", true),
        ("", false),
        ("#[cfg(unix)]", false),
        ("#[cfg(not(test))]", false),
        ("#[cfg(any(test, unix))]", false),
        ("#[cfg(any())]", false),
        ("#[cfg(feature = \"test\")]", false),
        ("#[cfg_attr(test, inline)]", false),
        ("#[inline]", false),
    ] {
        let code = format!("mod samples;\n{attribute}\nfn f() {{ samples::sample(); }}\n");
        let files = [("src/lib.rs", code.as_str()), ("src/samples.rs", "pub fn sample() {}\n")];
        let uses: Vec<bool> = found(&files).uses.iter().map(|one| one.user_is_test).collect();
        assert_eq!(uses, [is_test_only], "{attribute}");
    }
}
