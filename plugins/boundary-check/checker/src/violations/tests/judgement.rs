//! 규칙 문서 2.1절의 구조에서, 코드가 쓰는 것을 규칙대로 판정하는지 본다.

use crate::actual_uses::use_list::uses::{ExposedType, FileUse, LibraryUse, TypeSource, Unresolved, UseList};
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::check::{CheckedUses, check};
use crate::violations::finding::{Finding, FindingKind};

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
         [relations]\n'refund -> payment' = 'r'",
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

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

/// 예시 구조에서 `uses`를 검사한다. `violations`는 검사 설정에 더할 글이다.
fn findings(uses: &UseList, violations: &str) -> Vec<Finding> {
    let directory = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| {
        let place = directory.path().join(file);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, text).unwrap();
    };
    write(SETTINGS_FILE, &format!("{SETTINGS}{violations}"));
    for (boundary, text) in INTERFACES {
        write(&format!("{boundary}/_interface.toml"), &format!("role = 'r'\n{text}\n"));
    }
    for file in CODE {
        write(file, "");
    }
    let files = ProjectFiles::scan(directory.path(), SETTINGS_FILE).unwrap();
    let structure = Declarations::read(&files).unwrap().structure;
    files.write_text(&structure_record::path(&structure), &structure_record::render(&structure).unwrap()).unwrap();
    let files = ProjectFiles::scan(directory.path(), SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    assert_eq!(declarations.problems, []);
    check(&files, &declarations, CheckedUses::Listed(uses)).unwrap()
}

/// 전용 라이브러리를 맡은 경계와 그 하위가 실제로 쓰는, 규칙에 맞는 목록. 여기에 한 가지씩 더해 본다.
fn sound() -> UseList {
    let gateway = "app/order/payment/gateway/gateway_client.py";
    UseList {
        read_files: CODE.map(path).into_iter().collect(),
        libraries: vec![library(gateway, "acme_pay"), library(gateway, "ledger"), library("app/api.py", "web_kit")],
        ..UseList::default()
    }
}

fn library(user: &str, name: &str) -> LibraryUse {
    LibraryUse { user: path(user), line: 1, library: name.to_owned() }
}

fn file_use(user: &str, line: u32, name: Option<&str>, used: &str) -> FileUse {
    let hidden = name.is_some_and(|name| name.starts_with('_'));
    FileUse { user: path(user), line, name: name.map(str::to_owned), used: path(used), hidden }
}

fn codes(found: &[Finding]) -> Vec<&str> {
    found.iter().map(|finding| finding.code.as_str()).collect()
}

#[test]
fn each_use_is_judged_by_the_boundary_and_the_kind_of_code() {
    let order = "app/order/order_service.py";
    let payment = "app/order/payment/payment_service.py";
    let fee = "app/order/payment/fee_calculator.py";
    for (user, used, expected) in [
        (order, payment, None),
        (order, "app/user/user_profile.py", None),
        ("app/app_main.py", "app/order/payment/payment_result.py", None),
        (payment, order, Some("uses_above")),
        (order, fee, Some("not_published")),
        (order, "app/order/payment/gateway/gateway_client.py", Some("not_republished")),
        ("app/order/shipping/shipping_service.py", payment, Some("not_declared")),
        ("app/user/user_profile.py", order, Some("not_declarable")),
        // 재공개한 파일은 재공개한 경계로 가는 관계로 연다. `order -> user`가 있으므로 그 관계도 선언할 수 없다.
        ("app/user/user_profile.py", "app/order/payment/payment_result.py", Some("not_declarable")),
        ("app/order/shipping/shipping_service.py", "app/order/payment/payment_result.py", Some("not_declared")),
        ("tests/payment/test_payment.py", fee, None),
        ("tests/payment/test_payment.py", order, None),
        ("tests/payment/test_payment.py", "app/order/order_test.py", None),
        ("tests/payment/test_payment.py", "app/user/password_hash.py", Some("test_uses_private")),
        ("tests/payment/test_events.py", "app/user/password_hash.py", None),
        // 진입점도 공개한 것이라 공개 파일과 같게 판정한다. 폴더로 적었으면 그 경계에 속한 파일이 모두 해당한다.
        (order, "app/order/payment/webhook.py", None),
        (order, "app/order/payment/routes/card/pay_page.py", None),
        ("app/order/refund/refund_service.py", "app/order/payment/routes/card/pay_page.py", None),
        ("app/order/shipping/shipping_service.py", "app/order/payment/webhook.py", Some("not_declared")),
        ("app/app_main.py", "app/order/payment/routes/card/pay_page.py", Some("not_republished")),
        (order, "app/order/payment/routes/admin/approval.py", Some("not_republished")),
        (order, "app/order/payment/routes/admin/rules.py", Some("not_published")),
        ("app/order/order_test.py", "app/order/payment/webhook.py", None),
        ("tests/payment/test_payment.py", "app/order/payment/routes/admin/rules.py", Some("test_uses_private")),
        ("tests/payment/test_payment.py", "app/order/payment/gateway/retry_policy.py", Some("test_uses_private")),
        (order, "app/order/order_test.py", Some("uses_test")),
        (order, "app/lab/new_order.py", Some("uses_experiment")),
        ("app/order/order_test.py", "app/lab/new_order.py", Some("uses_experiment")),
        ("app/lab/new_order.py", fee, None),
        // 여러 분류에 해당하면 모두 적용한다. 실험용 테스트는 규칙을 따르지 않아도 되지만, 다른 테스트도 쓸 수 없다.
        ("tests/lab/test_draft.py", fee, None),
        ("tests/payment/test_payment.py", "tests/lab/test_draft.py", Some("uses_experiment")),
        ("tests/payment/samples_generated.py", order, None),
        (order, "tests/payment/samples_generated.py", Some("uses_test")),
        // 직접 고치지 않는 코드도 무엇을 쓰는지는 일반 코드와 같게 본다.
        ("app/order/refund/form_generated.py", payment, None),
        ("app/order/refund/form_generated.py", fee, Some("not_published")),
        ("scripts/run.py", order, Some("owner_unknown")),
        (order, "scripts/run.py", Some("owner_unknown")),
    ] {
        let uses = UseList { uses: vec![file_use(user, 1, Some("name"), used)], ..sound() };
        assert_eq!(codes(&findings(&uses, "")), expected.as_slice(), "{user} -> {used}");
    }
}

#[test]
fn uses_of_one_file_are_reported_together() {
    let (order, fee) = ("app/order/order_service.py", "app/order/payment/fee_calculator.py");
    let uses = vec![
        file_use(order, 9, Some("round_up"), fee),
        file_use(order, 4, Some("calc_fee"), fee),
        file_use(order, 7, Some("calc_fee"), fee),
    ];
    let found = findings(&UseList { uses: uses.clone(), ..sound() }, "");
    assert_eq!((codes(&found), found[0].line), (vec!["not_published"], Some(4)));
    assert!(found[0].message.contains(&format!("`calc_fee`, `round_up` in `{fee}`")), "{}", found[0].message);

    let whole = [uses, vec![file_use(order, 2, None, fee)]].concat();
    let found = findings(&UseList { uses: whole, ..sound() }, "");
    assert!(found[0].message.starts_with(&format!("Uses `{fee}`")), "{}", found[0].message);
}

#[test]
fn a_hidden_name_is_private_even_in_an_open_file() {
    let (order, refund) = ("app/order/order_service.py", "app/order/refund/refund_service.py");
    let payment = "app/order/payment/payment_service.py";
    for user in [order, refund, "app/order/order_test.py"] {
        let uses = vec![file_use(user, 1, Some("pay"), payment), file_use(user, 2, Some("_retry"), payment)];
        let found = findings(&UseList { uses, ..sound() }, "");
        assert_eq!(codes(&found), ["hidden_name_used"], "{user}");
        assert!(!found[0].message.contains("`pay`"), "{}", found[0].message);
    }
    let inside = vec![file_use("app/order/payment/webhook.py", 1, Some("_retry"), payment)];
    assert_eq!(findings(&UseList { uses: inside, ..sound() }, ""), []);
}

#[test]
fn a_private_library_stays_in_its_boundary() {
    let order = "app/order/order_service.py";
    for (user, expected) in [
        ("app/order/payment/gateway/retry_policy.py", None),
        ("app/order/payment/payment_service.py", Some("private_library_used")),
        (order, Some("private_library_used")),
        ("app/order/order_test.py", Some("private_library_used")),
        ("app/lab/new_order.py", None),
        ("scripts/run.py", Some("owner_unknown")),
    ] {
        let mut uses = sound();
        uses.libraries.extend([library(user, "Acme-Pay"), library(user, "requests")]);
        assert_eq!(codes(&findings(&uses, "")), expected.as_slice(), "{user}");
    }
    let unused = UseList { libraries: vec![library(order, "requests")], ..sound() };
    assert_eq!(codes(&findings(&unused, "")), ["private_library_unused"; 3]);
}

#[test]
fn a_type_in_a_public_file_must_be_usable_by_its_users() {
    let service = "app/order/payment/payment_service.py";
    let result = "app/order/payment/payment_result.py";
    let file = |file: &str| TypeSource::File(path(file));
    let gateway = "app/order/payment/gateway/gateway_client.py";
    let (webhook, fee) = ("app/order/payment/webhook.py", "app/order/payment/fee_calculator.py");
    let generated = "app/order/payment/bank_generated.py";
    let profile = "app/user/user_profile.py";
    let (api, main) = ("app/api.py", "app/app_main.py");
    let hook = "app/order/payment/gateway/bank_hook.py";
    for (exposing, defined, user, expected) in [
        (service, file(result), None, None),
        (service, file(service), None, None),
        // 바로 상위는 지금 쓰지 않아도 쓸 수 있으므로, 비공개 타입은 바로 드러난다.
        (service, file("app/order/payment/fee_calculator.py"), None, Some("type_not_usable")),
        (service, file(gateway), None, Some("type_not_usable")),
        // 재공개한 파일은 재공개한 경계의 바로 상위도 늘 쓸 수 있다. `payment_cancel`은 재공개되지 않아 `app`은 쓸 수 없다.
        (result, file("app/order/payment/payment_cancel.py"), None, Some("type_not_usable")),
        (result, file(result), Some(main), None),
        // 어느 경계에도 속하지 않는 파일의 타입이면, 쓸 수 있는지 알 수 없다.
        (service, file("scripts/run.py"), None, Some("owner_unknown")),
        (api, file("scripts/run.py"), None, None),
        (service, TypeSource::Library("acme.pay".to_owned()), None, None),
        (service, TypeSource::Library("acme_pay".to_owned()), None, Some("private_library_exposed")),
        // 최상위 경계의 전용 라이브러리는 하위도 모두 쓸 수 있지만, 최상위 경계의 공개 파일은 프로젝트 밖에서도 쓴다.
        (profile, TypeSource::Library("web_kit".to_owned()), None, None),
        (api, TypeSource::Library("web_kit".to_owned()), None, Some("private_library_exposed")),
        (main, TypeSource::Library("web_kit".to_owned()), None, None),
        (service, TypeSource::Untyped, None, Some("untyped_exposed")),
        // 진입점은 프로젝트 밖에서 부르는 것이라, 실제로 쓰는 경계만 본다.
        (webhook, file(fee), None, None),
        (webhook, TypeSource::Untyped, None, None),
        (hook, TypeSource::Library("ledger".to_owned()), Some(service), None),
        (
            hook,
            TypeSource::Library("ledger".to_owned()),
            Some("app/order/order_service.py"),
            Some("private_library_exposed"),
        ),
        (webhook, file(fee), Some("app/order/order_service.py"), Some("type_not_usable")),
        (webhook, TypeSource::Untyped, Some("app/order/order_service.py"), Some("untyped_exposed")),
        // 직접 고치지 않는 코드도 무엇을 드러내는지와, 다른 공개 파일을 쓰는 쪽인지는 본다.
        (generated, file(fee), None, Some("type_not_usable")),
        (generated, TypeSource::Untyped, None, Some("untyped_exposed")),
        (service, file(webhook), Some("app/order/refund/form_generated.py"), None),
        (result, file(profile), Some("app/order/refund/form_generated.py"), Some("type_not_usable")),
        (fee, TypeSource::Untyped, None, None),
        ("app/order/order_test.py", TypeSource::Untyped, None, None),
    ] {
        let exposed = exposed_type(exposing, defined);
        let uses = user.map(|user| file_use(user, 1, Some("pay"), exposing)).into_iter().collect();
        let case = format!("{exposed:?} {user:?}");
        let list = UseList { uses, exposed_types: vec![exposed], ..sound() };
        assert_eq!(codes(&findings(&list, "")), expected.as_slice(), "{case}");
    }
}

fn exposed_type(exposing: &str, defined: TypeSource) -> ExposedType {
    ExposedType { file: path(exposing), line: 5, name: "pay".to_owned(), defined, hidden: false, raised: false }
}

#[test]
fn a_hidden_type_is_private_even_in_an_open_file() {
    let (service, fee) = ("app/order/payment/payment_service.py", "app/order/payment/fee_calculator.py");
    for (exposing, defined_in, expected) in [
        (service, service, Some("hidden_type_exposed")),
        // 파일부터 쓸 수 없으면 그것만 알린다.
        (service, fee, Some("type_not_usable")),
        (fee, fee, None),
        ("app/order/payment/webhook.py", service, None),
        // 타입을 숨긴 경계 자신은 쓸 수 있다.
        (service, "app/order/order_service.py", None),
    ] {
        let exposed = ExposedType { hidden: true, ..exposed_type(exposing, TypeSource::File(path(defined_in))) };
        let list = UseList { exposed_types: vec![exposed], ..sound() };
        assert_eq!(codes(&findings(&list, "")), expected.as_slice(), "{exposing} {defined_in}");
    }
}

#[test]
fn an_error_raised_inside_is_left_to_judgement() {
    let service = "app/order/payment/payment_service.py";
    let file = |file: &str| TypeSource::File(path(file));
    for (defined, hidden, expected) in [
        (file("app/order/payment/payment_result.py"), false, None),
        (file("app/order/payment/payment_result.py"), true, Some("raised_type_not_usable")),
        (file("app/order/payment/fee_calculator.py"), false, Some("raised_type_not_usable")),
        (TypeSource::Library("acme_pay".to_owned()), false, Some("raised_type_not_usable")),
        (TypeSource::Library("requests".to_owned()), false, None),
    ] {
        let exposed = ExposedType { hidden, raised: true, ..exposed_type(service, defined) };
        let case = format!("{exposed:?}");
        let found = findings(&UseList { exposed_types: vec![exposed], ..sound() }, "");
        assert_eq!(codes(&found), expected.as_slice(), "{case}");
        assert!(found.iter().all(|one| one.kind == FindingKind::Unjudged), "{case}");
    }
}

#[test]
fn a_listed_violation_passes_until_it_is_gone() {
    let (order, fee) = ("app/order/order_service.py", "app/order/payment/fee_calculator.py");
    let listed = |used: &str| format!("[[violations]]\nuser = '{order}'\n{used}\nreason = 'r'\nfix_when = 'w'\n");
    let by_file = listed(&format!("used = '{fee}'"));
    let using = UseList { uses: vec![file_use(order, 1, Some("calc_fee"), fee)], ..sound() };
    assert_eq!(findings(&using, &by_file), []);
    assert_eq!(findings(&using, &by_file.repeat(2)), [], "같은 위반을 두 번 적었어도 없어진 것이 아니다");
    assert_eq!(codes(&findings(&sound(), &by_file)), ["listed_violation_gone"]);

    let other = UseList { uses: vec![file_use("app/app_main.py", 1, Some("calc_fee"), fee)], ..sound() };
    assert_eq!(codes(&findings(&other, &by_file)), ["not_published", "listed_violation_gone"]);

    let mut library_use = sound();
    library_use.libraries.push(library(order, "acme_pay"));
    assert_eq!(findings(&library_use, &listed("library = 'Acme-Pay'")), []);

    // 쓰는 파일을 읽지 않았으면 없어졌는지 알 수 없다.
    let mut unread = sound();
    unread.read_files.remove(&path(order));
    assert_eq!(findings(&unread, &by_file), []);
}

#[test]
fn what_cannot_be_judged_is_never_passed_silently() {
    let unresolved = |file: &str| Unresolved { file: path(file), line: 8, reason: "built at run time".to_owned() };
    let list = UseList {
        unresolved: vec![unresolved("app/order/order_service.py"), unresolved("app/lab/new_order.py")],
        ..sound()
    };
    let found = findings(&list, "");
    assert_eq!((codes(&found), found[0].line), (vec!["unresolved"], Some(8)));
}
