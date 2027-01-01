//! 판정을 시험할 예시 프로젝트. 규칙 문서 2.1절의 구조에, 진입점과 테스트처럼 따로 다루는 코드를 더했다.

use std::num::NonZeroU32;

use crate::actual_uses::use_list::uses::{
    FileMention, FileUse, LibraryUse, StateMention, Unresolved, UseList, UsedItem,
};
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::tests::sample_project::SampleProject;
use crate::violations::check::check;
use crate::violations::finding::Finding;

const SETTINGS: &str = r#"
top = "app"
[belongs_to]
"tests/payment/" = "app/order/payment"
[tests]
"tests/" = "pytest"
"**/*_test.py" = "pytest"
[hidden_relation_tests]
"tests/payment/test_events.py" = "reads both sides of the event"
[experiments]
"app/lab/" = "not adopted yet"
"tests/lab/" = "not adopted yet"
[do_not_edit]
"**/*_generated.py" = "made from schema.json"
"#;

const INTERFACES: [(&str, &str); 9] = [
    (
        "app",
        "[public]\n'api.py' = 'd'\n[public.entry_points]\n'app_main.py' = 'the server starts it'\n\
         [relations]\n'* -> logging' = 'r'\n'order -> user' = 'r'\n[private_libraries]\nweb-kit = 'd'",
    ),
    ("app/logging", "[public]\n'logger.py' = 'd'"),
    ("app/user", "[public]\n'user_profile.py' = 'd'"),
    (
        "app/order",
        "[public]\n'order_service.py' = 'd'\n[republished]\n'payment/payment_result.py' = 'r'\n\
         [relations]\n'refund -> payment' = 'r'\n[owned_state]\n'table: orders' = 'd'",
    ),
    (
        "app/order/payment",
        "[public]\n'payment_service.py' = 'd'\n'payment_cancel.py' = 'd'\n'payment_result.py' = 'd'\n\
         'bank_generated.py' = 'd'\n[public.entry_points]\n'webhook.py' = 'the provider calls it'\n'routes/' = 'the framework reads it'\n\
         [republished]\n'gateway/bank_hook.py' = 'r'\n[private_libraries]\nledger = 'd'",
    ),
    (
        "app/order/payment/gateway",
        "[public]\n'gateway_client.py' = 'd'\n[public.entry_points]\n'bank_hook.py' = 'the bank calls it'\n\
         [private_libraries]\nacme-pay = 'd'",
    ),
    ("app/order/payment/routes/admin", "[public]\n'approval.py' = 'd'"),
    ("app/order/refund", "[public]\n'refund_service.py' = 'd'"),
    ("app/order/shipping", "[public]\n'shipping_service.py' = 'd'"),
];

const CODE: [&str; 29] = [
    "app/api.py",
    "app/app_main.py",
    "app/logging/logger.py",
    "app/user/user_profile.py",
    "app/user/password_hash.py",
    "app/order/order_service.py",
    "app/order/validators/amount_validator.py",
    "app/order/order_test.py",
    "app/order/payment/payment_service.py",
    "app/order/payment/payment_cancel.py",
    "app/order/payment/payment_result.py",
    "app/order/payment/fee_calculator.py",
    "app/order/payment/webhook.py",
    "app/order/payment/routes/card/pay_page.py",
    "app/order/payment/routes/admin/approval.py",
    "app/order/payment/routes/admin/rules.py",
    "app/order/payment/gateway/bank_hook.py",
    "app/order/payment/gateway/gateway_client.py",
    "app/order/payment/gateway/retry_policy.py",
    "app/order/payment/bank_generated.py",
    "app/order/refund/refund_service.py",
    "app/order/refund/form_generated.py",
    "app/order/shipping/shipping_service.py",
    "app/lab/new_order.py",
    "tests/payment/test_payment.py",
    "tests/payment/test_events.py",
    "tests/payment/samples_generated.py",
    "tests/lab/test_draft.py",
    "scripts/run.py",
];

pub(super) fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

/// 예시 구조에서 `uses`를 검사한다. `violations`는 검사 설정에 더할 글이다.
pub(super) fn findings(uses: &UseList, violations: &str) -> Vec<Finding> {
    let project = SampleProject::new(&[(SETTINGS_FILE, &format!("{SETTINGS}{violations}"))]);
    for (boundary, text) in INTERFACES {
        project.write(&format!("{boundary}/_interface.toml"), &format!("role = 'r'\n{text}\n"));
    }
    for file in CODE {
        project.write(file, "");
    }
    let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
    let structure = Declarations::read(&files).unwrap().structure;
    files.write_text(&structure_record::path(&structure), &structure_record::render(&structure).unwrap()).unwrap();
    let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    assert_eq!(declarations.problems, []);
    check(&files, &declarations, Some(uses)).unwrap()
}

/// 파일을 모두 읽었고, 전용 라이브러리와 소유하는 상태를 맡은 쪽만 쓰는 목록. 여기에 한 가지씩 더해 본다.
pub(super) fn sound() -> UseList {
    let gateway = "app/order/payment/gateway/gateway_client.py";
    UseList {
        read_files: CODE.map(path).into_iter().collect(),
        libraries: [library(gateway, "acme_pay"), library(gateway, "ledger"), library("app/api.py", "web_kit")].into(),
        states: [mention("app/order/order_service.py", 3, "table: orders")].into(),
        ..UseList::default()
    }
}

pub(super) fn at(line: u32) -> NonZeroU32 {
    NonZeroU32::new(line).unwrap()
}

pub(super) fn library(user: &str, name: &str) -> LibraryUse {
    LibraryUse { user: path(user), line: at(1), library: name.to_owned() }
}

pub(super) fn mention(file: &str, line: u32, state: &str) -> StateMention {
    StateMention { file: path(file), line: at(line), state: state.to_owned() }
}

pub(super) fn file_use(user: &str, line: u32, name: Option<&str>, used: &str) -> FileUse {
    let item = name.map(|name| UsedItem { name: name.to_owned(), hidden: name.starts_with('_') });
    FileUse::new(path(user), at(line), path(used), item)
}

pub(super) fn file_mention(file: &str, line: u32, mentioned: &str) -> FileMention {
    FileMention { file: path(file), line: at(line), mentioned: path(mentioned), user_is_test: false }
}

pub(super) fn codes(found: &[Finding]) -> Vec<&str> {
    found.iter().map(|finding| finding.code.as_str()).collect()
}

pub(super) fn unresolved(file: &str, line: u32) -> Unresolved {
    Unresolved { file: path(file), line: NonZeroU32::new(line), reason: "built at run time".to_owned() }
}
