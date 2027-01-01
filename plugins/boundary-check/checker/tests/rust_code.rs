//! Rust로 만든 프로젝트를 실행 파일로 검사해, 규칙을 지키는 코드는 통과하고 어기는 코드는 걸리는지 본다. 구조는 규칙 문서
//! 2.1절의 예시를 따르고, 거기에 3.7절에서 따로 다루는 코드를 더했다.

use support::run;
use support::sample_project::SampleProject;

mod support;

const SETTINGS: &str = r#"
top = "src"
[belongs_to]
"tests/payment/" = "src/order/payment"
"tests/events/" = "src"
[tests]
"tests/" = "cargo test"
[hidden_relation_tests]
"tests/events/" = "compares both sides of the event"
[experiments]
"src/lab/" = "not adopted yet"
"#;

const INTERFACES: [(&str, &str); 8] = [
    (
        "src",
        "[public.entry_points]\n'main.rs' = 'the shell runs it'\n[relations]\n'* -> logging' = 'r'\n'order -> user' = 'r'",
    ),
    ("src/logging", "[public]\n'logger.rs' = 'd'"),
    ("src/user", "[public]\n'user_profile.rs' = 'd'"),
    (
        "src/order",
        "[public]\n'order_service.rs' = 'd'\n[republished]\n'payment/payment_result.rs' = 'r'\n\
         [relations]\n'refund -> payment' = 'r'\n[owned_state]\n'table: orders' = 'd'",
    ),
    ("src/order/payment", "[public]\n'payment_service.rs' = 'd'\n'payment_cancel.rs' = 'd'\n'payment_result.rs' = 'd'"),
    ("src/order/payment/gateway", "[public]\n'gateway_client.rs' = 'd'\n[private_libraries]\nacme-pay = 'd'"),
    ("src/order/refund", "[public]\n'refund_service.rs' = 'd'"),
    ("src/order/shipping", "[public]\n'shipping_service.rs' = 'd'"),
];

/// 규칙을 지키는 코드. 3.1절의 표에 있는 사용과, 정리용 폴더, `*`로 연 관계, 전용 라이브러리, 테스트와 실험용 코드의 사용이 있다.
/// `mod`와 접근 범위에 적은 경로는 쓰는 것이 아니고, 접근 범위가 디렉터리 밖에 닿지 않는 함수에 드러난 타입은 공개한 것이 아니다.
const CODE: [(&str, &str); 32] = [
    ("Cargo.toml", "[package]\nname = 'shop'\nedition = '2024'\n[dependencies]\nacme-pay = '1'\n"),
    ("src/lib.rs", "pub mod lab;\npub mod logging;\npub mod order;\npub mod user;\n"),
    (
        "src/main.rs",
        "use shop::logging::logger::log;\nuse shop::order::order_service::place_order;\n\
         use shop::order::payment::payment_result::PaymentResult;\n\
         fn main() {\n    let result = PaymentResult { paid: place_order(1) };\n    log(&result.paid.to_string());\n}\n",
    ),
    ("src/logging/mod.rs", "pub mod logger;\n"),
    (
        "src/logging/logger.rs",
        "use std::io::Write as _;\npub fn log(text: &str) { let _ = std::io::stderr().write_all(text.as_bytes()); }\n",
    ),
    ("src/user/mod.rs", "pub mod password_hash;\npub mod user_profile;\n"),
    (
        "src/user/user_profile.rs",
        "use super::password_hash;\npub fn find_user(number: u32) -> Option<String> { password_hash::matches(\"\", \"\").then(|| number.to_string()) }\n",
    ),
    ("src/user/password_hash.rs", "pub fn matches(one: &str, other: &str) -> bool { one == other }\n"),
    (
        "src/order/mod.rs",
        "pub mod order_service;\npub mod payment;\npub mod refund;\npub mod shipping;\nmod validators;\n",
    ),
    (
        "src/order/order_service.rs",
        "use super::payment::payment_result::PaymentResult;\nuse super::payment::payment_service;\nuse super::validators::check_amount;\n\
         use crate::user::user_profile::find_user;\n\
         pub fn place_order(number: u32) -> u32 {\n    check_amount(number);\n    find_user(number);\n    run(\"SELECT id FROM orders\");\n    \
         let PaymentResult { paid } = payment_service::pay(number);\n    paid\n}\nfn run(_: &str) {}\n",
    ),
    (
        "src/order/validators/mod.rs",
        "mod amount_validator;\npub(in crate::order) use amount_validator::check_amount;\n",
    ),
    (
        "src/order/validators/amount_validator.rs",
        "pub(in crate::order) fn check_amount(amount: u32) { assert!(amount > 0); }\n",
    ),
    (
        "src/order/payment/mod.rs",
        "pub mod fee_calculator;\npub mod gateway;\npub mod payment_cancel;\npub mod payment_result;\npub mod payment_service;\n",
    ),
    (
        "src/order/payment/payment_service.rs",
        "use crate::logging::logger::log;\npub use super::fee_calculator::calc_fee;\nuse super::fee_calculator::Fee;\n\
         use super::gateway::gateway_client;\nuse super::payment_result::PaymentResult;\n\
         pub fn pay(amount: u32) -> PaymentResult {\n    log(\"pay\");\n    gateway_client::charge(retry(amount).0);\n    PaymentResult { paid: amount }\n}\n\
         fn retry(amount: u32) -> Fee { calc_fee(amount) }\npub(super) fn fee(amount: u32) -> Fee { calc_fee(amount) }\n",
    ),
    ("src/order/payment/payment_cancel.rs", "pub fn cancel(number: u32) -> bool { number > 0 }\n"),
    ("src/order/payment/payment_result.rs", "pub struct PaymentResult { pub paid: u32 }\n"),
    (
        "src/order/payment/fee_calculator.rs",
        "pub struct Fee(pub u32);\npub fn calc_fee(amount: u32) -> Fee { Fee(amount / 10) }\n\
         #[macro_export]\nmacro_rules! fee_rate { () => { 10 }; }\n",
    ),
    ("src/order/payment/gateway/mod.rs", "pub mod gateway_client;\nmod retry_policy;\n"),
    (
        "src/order/payment/gateway/gateway_client.rs",
        "use super::retry_policy::ATTEMPTS;\npub fn charge(amount: u32) { acme_pay::Client::new(ATTEMPTS).charge(amount); }\n",
    ),
    ("src/order/payment/gateway/retry_policy.rs", "pub(super) const ATTEMPTS: u32 = 3;\n"),
    ("src/order/refund/mod.rs", "mod refund_calculator;\npub mod refund_service;\n"),
    (
        "src/order/refund/refund_service.rs",
        "use super::refund_calculator::calc_refund;\nuse crate::order::payment::payment_cancel::cancel;\n\
         pub fn refund(number: u32) -> u32 { if cancel(number) { calc_refund(number) } else { 0 } }\n",
    ),
    ("src/order/refund/refund_calculator.rs", "pub fn calc_refund(amount: u32) -> u32 { amount }\n"),
    ("src/order/shipping/mod.rs", "mod address_parser;\npub mod shipping_service;\n"),
    (
        "src/order/shipping/shipping_service.rs",
        "use super::address_parser::parse;\npub fn ship(address: &str) -> String { parse(address) }\n",
    ),
    ("src/order/shipping/address_parser.rs", "pub fn parse(text: &str) -> String { text.trim().to_owned() }\n"),
    ("src/lab/mod.rs", "pub mod new_order;\n"),
    (
        "src/lab/new_order.rs",
        "use crate::order::payment::fee_calculator::calc_fee;\npub fn draft() -> u32 { calc_fee(1).0 }\n",
    ),
    ("tests/payment/samples.rs", "pub fn sample() -> u32 { 1 }\n"),
    (
        "tests/payment/main.rs",
        "use samples::sample;\nuse shop::order::payment::fee_calculator::calc_fee;\nuse shop::user::user_profile::find_user;\nmod samples;\n\
         #[test]\nfn pays() { assert!(calc_fee(sample()).0 == 0 && find_user(1).is_some()); }\n",
    ),
    (
        "tests/events/main.rs",
        "use shop::user::password_hash::matches;\n#[test]\nfn both_sides_match() { assert!(matches(\"\", \"\")); }\n",
    ),
    ("scripts/run.rs", "fn main() { println!(\"{}\", std::env::args().count()); }\n"),
];

/// 규칙을 지키는 프로젝트. 구조 기록도 만들어 둔다.
fn shop() -> SampleProject {
    let project = SampleProject::new(&CODE);
    project.write("boundary-check.toml", SETTINGS);
    for (boundary, text) in INTERFACES {
        project.write(&format!("{boundary}/_interface.toml"), &format!("role = 'r'\n{text}\n"));
    }
    assert_eq!(run(project.path(), &["record", "--write"], "").0, 0);
    project
}

/// 검사의 종료 코드와, 찾은 것마다 `종류 파일:줄`로 줄인 것. 코드가 아닌 `Cargo.toml`을 읽지 않았다는 참고 알림은 뺀다.
fn check(project: &SampleProject) -> (i32, Vec<String>) {
    let (code, text) = run(project.path(), &["--format", "json", "check"], "");
    let found: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let short = |one: &serde_json::Value| {
        let line = one["line"].as_u64().map_or_else(String::new, |line| format!(":{line}"));
        format!("{} {}{line}", one["code"].as_str().unwrap(), one["file"].as_str().unwrap())
    };
    (code, found.iter().map(short).filter(|one| !one.starts_with("kinds_not_read")).collect())
}

/// 규칙을 지키던 `file`의 앞에 `code`를 더했을 때 찾은 것.
fn after_adding(file: &str, code: &str) -> (i32, Vec<String>) {
    let project = shop();
    let before = CODE.iter().find(|(name, _)| *name == file).unwrap().1;
    project.write(file, &format!("{code}\n{before}"));
    check(&project)
}

#[test]
fn code_that_follows_the_rules_passes() {
    assert_eq!(check(&shop()), (0, vec![]));
}

#[test]
fn a_file_that_may_not_be_used_is_found_whatever_the_code_looks_like() {
    let order = "src/order/order_service.rs";
    for (code, line) in [
        ("use crate::order::payment::fee_calculator::calc_fee;", 1),
        ("use super::payment::{\n    fee_calculator::calc_fee as fee,\n};", 2),
        ("use super::payment::fee_calculator::*;", 1),
        ("use super::payment::fee_calculator as fees;\nfn f() { fees::calc_fee(1); }", 2),
        ("fn f(_: &crate::order::payment::fee_calculator::Fee) {}", 1),
        // `use`에는 공개 파일만 나온다.
        ("use super::payment::payment_service::calc_fee;", 1),
        ("fn f() { println!(\"{}\", super::payment::fee_calculator::calc_fee(1).0); }", 1),
        ("fn f() { crate::fee_rate!(); }", 1),
        ("#[serde(with = \"super::payment::fee_calculator\")]\nstruct Row;", 1),
        ("#[path = \"payment/fee_calculator.rs\"]\nmod fees;", 2),
        ("const TEXT: &str = include_str!(\"payment/fee_calculator.rs\");", 1),
        ("#[cfg(feature = \"fees\")]\nuse super::payment::fee_calculator::calc_fee;", 2),
    ] {
        assert_eq!(after_adding(order, code), (1, vec![format!("not_published {order}:{line}")]), "{code}");
    }
}

#[test]
fn each_kind_of_forbidden_use_is_told_apart() {
    let order = "use crate::order::order_service::place_order;";
    for (file, code, expected) in [
        ("src/order/payment/payment_service.rs", order, "uses_above"),
        ("src/order/order_service.rs", "use super::payment::gateway::gateway_client::charge;", "not_republished"),
        (
            "src/order/shipping/shipping_service.rs",
            "use crate::order::payment::payment_cancel::cancel;",
            "not_declared",
        ),
        ("src/user/user_profile.rs", order, "not_declarable"),
        ("src/order/payment/payment_service.rs", "use crate::order::refund::refund_service::refund;", "not_declarable"),
        ("src/logging/logger.rs", "use crate::user::user_profile::find_user;", "not_declarable"),
        ("src/order/order_service.rs", "use super::payment::payment_service::retry;", "hidden_name_used"),
        ("src/order/order_service.rs", "use acme_pay::Client;", "private_library_used"),
        ("src/order/payment/payment_service.rs", "fn f() { acme_pay::Client::new(1); }", "private_library_used"),
        ("src/main.rs", "#[path = \"../tests/payment/samples.rs\"] mod samples;", "uses_test"),
        ("src/order/order_service.rs", "use crate::lab::new_order::draft;", "uses_experiment"),
        ("tests/payment/main.rs", "use shop::lab::new_order::draft;", "uses_experiment"),
        ("tests/payment/main.rs", "use shop::user::password_hash::matches;", "test_uses_private"),
    ] {
        assert_eq!(after_adding(file, code), (1, vec![format!("{expected} {file}:1")]), "{file}: {code}");
    }
}

#[test]
fn a_test_written_in_a_code_file_is_judged_as_a_test() {
    let (shipping, hash) = ("src/order/shipping/shipping_service.rs", "src/user/password_hash.rs");
    let before = |file: &str| CODE.iter().find(|(name, _)| *name == file).unwrap().1;
    // 쓰는 것마다, 테스트에 적었을 때와 일반 코드에 적었을 때 찾을 것.
    for (used, in_test, in_code) in [
        // 자기 경계의 비공개 파일.
        ("super::address_parser::parse", None, None),
        // 다른 경계의 공개 파일.
        ("crate::user::user_profile::find_user", None, Some("not_declared")),
        ("crate::order::order_service::place_order", None, Some("uses_above")),
        // 다른 경계의 비공개 파일.
        ("crate::user::password_hash::matches", Some("test_uses_private"), Some("not_published")),
        // 다른 경계의 비공개 파일 안에 적은 테스트.
        ("crate::user::password_hash::samples::sample", None, None),
        ("crate::user::password_hash::Hash::sample", Some("test_uses_private"), Some("not_published")),
        ("crate::lab::new_order::draft", Some("uses_experiment"), Some("uses_experiment")),
    ] {
        for (attribute, expected) in [("#[cfg(test)]", in_test), ("#[cfg(unix)]", in_code)] {
            let project = shop();
            project.write(shipping, &format!("{attribute}\nuse {used};\n{}", before(shipping)));
            let samples = "pub struct Hash;\n#[cfg(test)]\npub mod samples {\n    pub fn sample() {}\n}\n\
                           #[cfg(test)]\nimpl Hash { pub fn sample() {} }\n";
            project.write(hash, &format!("{}{samples}", before(hash)));
            let expected: Vec<String> = expected.map(|kind| format!("{kind} {shipping}:2")).into_iter().collect();
            assert_eq!(check(&project), (i32::from(!expected.is_empty()), expected), "{attribute} {used}");
        }
    }
}

#[test]
fn a_type_shown_by_a_published_file_must_be_usable_too() {
    let service = "src/order/payment/payment_service.rs";
    for (file, code, expected) in [
        (service, "pub fn f() -> Vec<super::fee_calculator::Fee> { vec![] }", Some("type_not_usable")),
        (service, "pub struct Paid { pub fee: Option<super::fee_calculator::Fee> }", Some("type_not_usable")),
        (service, "pub struct Paid { fee: Option<super::fee_calculator::Fee> }", None),
        (service, "struct Secret;\npub fn f() -> Secret { Secret }", Some("hidden_type_exposed")),
        (service, "pub fn f(_: &dyn std::any::Any) {}", Some("untyped_exposed")),
        (
            "src/order/payment/gateway/gateway_client.rs",
            "pub fn f() -> acme_pay::Client { todo!() }",
            Some("private_library_exposed"),
        ),
        // 공개하지 않은 파일에는 무엇이 드러나도 된다.
        ("src/order/payment/gateway/retry_policy.rs", "pub fn f() -> acme_pay::Client { todo!() }", None),
    ] {
        let line = code.lines().count();
        let expected = expected.map(|kind| format!("{kind} {file}:{line}"));
        assert_eq!(after_adding(file, code), (i32::from(expected.is_some()), Vec::from_iter(expected)), "{code}");
    }
}

#[test]
fn a_relation_opens_a_file_to_the_code_it_names() {
    let users = [
        "src/order/order_service.rs",
        "src/order/payment/payment_service.rs",
        "src/order/payment/gateway/gateway_client.rs",
    ];
    for (relation, opened) in [
        ("order -> user", &[0][..]),
        ("order/payment -> user", &[1]),
        ("order/** -> user", &[0, 1, 2]),
        ("* -> user", &[0, 1, 2]),
    ] {
        let project = shop();
        for user in users {
            let before = CODE.iter().find(|(name, _)| *name == user).unwrap().1;
            project.write(user, &format!("use crate::user::user_profile::find_user;\n{before}"));
        }
        let interface = INTERFACES[0].1.replace("order -> user", relation);
        project.write("src/_interface.toml", &format!("role = 'r'\n{interface}\n"));
        let closed = users.iter().enumerate().filter(|(index, _)| !opened.contains(index));
        let mut expected: Vec<String> = closed.map(|(_, user)| format!("not_declared {user}:1")).collect();
        expected.sort();
        assert_eq!(check(&project), (i32::from(!expected.is_empty()), expected), "{relation}");
    }
}

#[test]
fn what_cannot_be_judged_is_not_a_pass() {
    for (file, code, expected) in [
        ("src/order/order_service.rs", "\nuse super::payment::payment_service::missing;", "unresolved"),
        ("src/order/order_service.rs", "\ninclude!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));", "unresolved"),
        ("src/order/order_service.rs", "\nuse acme_paid::Client;", "unresolved"),
        ("src/order/order_service.rs", "\nmod missing;", "unresolved"),
        ("scripts/run.rs", "\nuse shop::order::order_service::place_order;", "owner_unknown"),
        (
            "src/order/refund/refund_service.rs",
            "\nfn f() { run(\"DELETE FROM orders\"); }\nfn run(_: &str) {}",
            "state_named_elsewhere",
        ),
    ] {
        assert_eq!(after_adding(file, code), (3, vec![format!("{expected} {file}:2")]), "{file}: {code}");
    }
    let (code, found) = after_adding("src/order/shipping/shipping_service.rs", "fn broken(:");
    assert_eq!((code, found), (3, vec!["unresolved src/order/shipping/shipping_service.rs:1".to_owned()]));

    let project = shop();
    project.remove("src/order/refund/refund_calculator.rs");
    assert_eq!(check(&project), (3, vec!["unresolved src/order/refund/mod.rs:1".to_owned()]));

    // 어느 경계에도 속하지 않는 파일의 타입을 공개 파일이 드러낸다.
    let project = shop();
    project.write("scripts/shapes.rs", "pub struct Shape;\n");
    let cancel = "src/order/payment/payment_cancel.rs";
    let code =
        "#[path = \"../../../scripts/shapes.rs\"] mod shapes;\npub fn cancel(_: shapes::Shape) -> bool { true }\n";
    project.write(cancel, code);
    let expected = [format!("owner_unknown {cancel}:1"), format!("owner_unknown {cancel}:2")];
    assert_eq!(check(&project), (3, expected.to_vec()));
}

#[test]
fn a_listed_violation_passes_until_the_code_no_longer_has_it() {
    let project = shop();
    let listed = "[[violations]]\nuser = 'src/order/order_service.rs'\nused = 'src/order/payment/fee_calculator.rs'\n\
                  reason = 'r'\nfix_when = 'f'\n";
    project.write("boundary-check.toml", &format!("{SETTINGS}{listed}"));
    assert_eq!(check(&project), (0, vec!["listed_violation_gone boundary-check.toml".to_owned()]));
    let import = "use crate::order::payment::fee_calculator::calc_fee;\n";
    let before = CODE.iter().find(|(name, _)| *name == "src/order/order_service.rs").unwrap().1;
    project.write("src/order/order_service.rs", &format!("{import}{before}"));
    assert_eq!(check(&project), (0, vec![]));
    let validator = "src/order/validators/amount_validator.rs";
    let before = CODE.iter().find(|(name, _)| *name == validator).unwrap().1;
    project.write(validator, &format!("{import}{before}"));
    assert_eq!(check(&project), (1, vec![format!("not_published {validator}:1")]));
}

#[test]
fn a_declaration_the_code_does_not_bear_out_is_mentioned() {
    let project = shop();
    project.write("src/order/order_service.rs", "pub fn place_order(number: u32) -> u32 { number }\n");
    project.write("src/order/payment/gateway/gateway_client.rs", "pub fn charge(_: u32) {}\n");
    let expected = [
        "state_not_found src/order/_interface.toml",
        "private_library_unused src/order/payment/gateway/_interface.toml",
    ];
    assert_eq!(check(&project), (0, expected.map(str::to_owned).to_vec()));
}
