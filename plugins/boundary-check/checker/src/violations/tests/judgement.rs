//! 규칙 문서 2.1절의 구조에서, 코드가 쓰는 것을 규칙대로 판정하는지 본다.

use crate::actual_uses::use_list::uses::{ExposedType, FileMention, FileUse, TypeSource, UseList};
use crate::violations::finding::FindingKind;
use crate::violations::tests::example_project::{
    at, codes, file_mention, file_use, findings, library, mention, path, sound, unresolved,
};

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
        let uses = UseList { uses: [file_use(user, 1, Some("name"), used)].into(), ..sound() };
        assert_eq!(codes(&findings(&uses, "")), expected.as_slice(), "{user} -> {used}");
    }
}

#[test]
fn a_test_written_inside_a_code_file_follows_the_rules_for_tests() {
    let (shipping, payment) = ("app/order/shipping/shipping_service.py", "app/order/payment/payment_service.py");
    let fee = "app/order/payment/fee_calculator.py";
    let code = |used: &str| file_use(shipping, 4, Some("pay"), used);
    let test = |used: &str| FileUse { user_is_test: true, ..file_use(shipping, 9, Some("pay"), used) };
    let in_test = |one: FileUse| FileUse { used_is_test: true, ..one };
    for (uses, expected) in [
        (vec![code(payment)], vec![(4, "not_declared")]),
        (vec![test(payment)], vec![]),
        (vec![test(fee)], vec![(9, "test_uses_private")]),
        (vec![test("app/lab/new_order.py")], vec![(9, "uses_experiment")]),
        // 비공개 파일에 있어도, 쓰는 것이 테스트에 정의된 것이면 테스트끼리 쓰는 것이다.
        (vec![in_test(test(fee))], vec![]),
        (vec![in_test(code(payment))], vec![(4, "uses_test")]),
        // 같은 파일의 나머지 코드는 그대로 판정한다.
        (vec![code(payment), test(payment)], vec![(4, "not_declared")]),
        (vec![code(fee), test(fee), in_test(test(fee))], vec![(4, "not_published"), (9, "test_uses_private")]),
    ] {
        let found = findings(&UseList { uses: uses.iter().cloned().collect(), ..sound() }, "");
        let found: Vec<(u32, &str)> = found.iter().map(|one| (one.line.unwrap(), one.code.as_str())).collect();
        assert_eq!(found, expected, "{uses:?}");
    }
    // 검사 설정에 테스트로 적은 파일이면 표시가 있든 없든 같으므로, 한 번만 알린다.
    let listed = "tests/payment/test_payment.py";
    let plain = file_use(listed, 3, Some("f"), "app/user/password_hash.py");
    let marked = FileUse { user_is_test: true, line: at(7), ..plain.clone() };
    let found = findings(&UseList { uses: [plain, marked].into(), ..sound() }, "");
    assert_eq!((codes(&found), found[0].line), (vec!["test_uses_private"], Some(3)));
}

#[test]
fn uses_of_one_file_are_reported_together() {
    let (order, fee) = ("app/order/order_service.py", "app/order/payment/fee_calculator.py");
    let mut uses = sound();
    uses.uses.extend([
        file_use(order, 9, Some("round_up"), fee),
        file_use(order, 4, Some("calc_fee"), fee),
        file_use(order, 7, Some("calc_fee"), fee),
    ]);
    let found = findings(&uses, "");
    assert_eq!((codes(&found), found[0].line), (vec!["not_published"], Some(4)));
    assert!(found[0].message.contains(&format!("`calc_fee`, `round_up` in `{fee}`")), "{}", found[0].message);

    uses.uses.insert(file_use(order, 2, None, fee));
    let found = findings(&uses, "");
    assert!(found[0].message.starts_with(&format!("Uses `{fee}`")), "{}", found[0].message);
}

#[test]
fn a_file_that_is_only_named_is_reported_when_loading_it_would_break_a_rule() {
    let (order, shipping) = ("app/order/order_service.py", "app/order/shipping/shipping_service.py");
    let (payment, fee) = ("app/order/payment/payment_service.py", "app/order/payment/fee_calculator.py");
    for (file, mentioned, rule, problem, fix) in [
        (order, fee, "3.1", "a private file of `app/order/payment`", "Connect the two"),
        // 관계를 선언하면 되는 것이면, 무엇을 적을지까지 알린다.
        (shipping, payment, "3.2", "no relation lets this boundary use it", "`\"shipping -> payment\" = \"<reason>\"`"),
        (payment, order, "3.1", "which contains this boundary", "Connect the two"),
        (order, "app/order/payment/gateway/gateway_client.py", "3.3", "has not republished it", "Go through a file"),
        ("app/user/user_profile.py", order, "3.5", "would make a cycle", "in another way"),
        (order, "app/order/order_test.py", "3.7", "which is test code", "Move the code"),
        (order, "app/lab/new_order.py", "3.7", "experimental or archived code", "Adopt the code first"),
        ("tests/payment/test_payment.py", "app/user/password_hash.py", "3.7", "a private file", "publishes"),
        ("scripts/run.py", order, "2.4", "`scripts/run.py` belongs to no boundary", "`[belongs_to]`"),
    ] {
        let list = UseList { mentioned_files: [file_mention(file, 7, mentioned)].into(), ..sound() };
        let found = findings(&list, "");
        assert_eq!(codes(&found), ["named_file_not_usable"], "{file} {mentioned}");
        assert_eq!((found[0].kind, found[0].line), (FindingKind::Unjudged, Some(7)));
        let (message, advice) = (&found[0].message, &found[0].fix);
        assert!(message.starts_with(&format!("The text here names `{mentioned}`.")), "{message}");
        assert!(message.contains(&format!("If it does, see rule {rule}: ")) && message.contains(problem), "{message}");
        assert!(advice.starts_with("Find out what the text is for.") && advice.contains(fix), "{advice}");
    }
    for (file, mentioned) in
        [(order, payment), (payment, fee), ("tests/payment/test_payment.py", order), ("app/lab/new_order.py", fee)]
    {
        let list = UseList { mentioned_files: [file_mention(file, 7, mentioned)].into(), ..sound() };
        assert_eq!(findings(&list, ""), [], "{file} {mentioned}");
    }
}

#[test]
fn a_file_that_is_used_for_certain_is_not_reported_again_for_its_name() {
    let (order, fee) = ("app/order/order_service.py", "app/order/payment/fee_calculator.py");
    let list = UseList {
        uses: [file_use(order, 9, Some("calc_fee"), fee)].into(),
        mentioned_files: [file_mention(order, 2, fee)].into(),
        ..sound()
    };
    let found = findings(&list, "");
    assert_eq!((codes(&found), found[0].line), (vec!["not_published"], Some(9)));
}

#[test]
fn a_file_named_by_a_test_is_judged_as_if_the_test_loads_it() {
    let (shipping, payment) = ("app/order/shipping/shipping_service.py", "app/order/payment/payment_service.py");
    let fee = "app/order/payment/fee_calculator.py";
    let named = |used: &str, user_is_test| FileMention { user_is_test, ..file_mention(shipping, 4, used) };
    let used = |used: &str, user_is_test| FileUse { user_is_test, ..file_use(shipping, 9, Some("pay"), used) };
    for (mentioned, uses, expected) in [
        (named(payment, false), vec![], vec![(4, "named_file_not_usable")]),
        (named(payment, true), vec![], vec![]),
        (named(fee, true), vec![], vec![(4, "named_file_not_usable")]),
        // 테스트가 쓰는 것이 확실해도, 일반 코드가 적은 이름은 따로 판정한다.
        (named(payment, false), vec![used(payment, true)], vec![(4, "named_file_not_usable")]),
        (named(fee, true), vec![used(fee, true)], vec![(9, "test_uses_private")]),
        // 일반 코드가 쓰는 것이 확실하면, 테스트가 적은 이름은 더 볼 것이 없다.
        (named(fee, true), vec![used(fee, false)], vec![(9, "not_published")]),
    ] {
        let list = UseList { mentioned_files: [mentioned].into(), uses: uses.into_iter().collect(), ..sound() };
        let found = findings(&list, "");
        let found: Vec<_> = found.iter().map(|one| (one.line.unwrap(), one.code.as_str())).collect();
        assert_eq!(found, expected, "{list:?}");
    }
}

#[test]
fn a_hidden_name_is_private_even_in_an_open_file() {
    let (order, refund) = ("app/order/order_service.py", "app/order/refund/refund_service.py");
    let payment = "app/order/payment/payment_service.py";
    for user in [order, refund, "app/order/order_test.py"] {
        let uses = [file_use(user, 1, Some("pay"), payment), file_use(user, 2, Some("_retry"), payment)].into();
        let found = findings(&UseList { uses, ..sound() }, "");
        assert_eq!((codes(&found), found[0].line), (vec!["hidden_name_used"], Some(2)), "{user}");
        assert!(!found[0].message.contains("`pay`"), "{}", found[0].message);
    }
    let inside = [file_use("app/order/payment/webhook.py", 1, Some("_retry"), payment)].into();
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
    let unused = UseList { libraries: [library(order, "requests")].into(), ..sound() };
    assert_eq!(codes(&findings(&unused, "")), ["private_library_unused"; 3]);
}

#[test]
fn a_type_in_a_public_file_must_be_usable_by_its_users() {
    let service = "app/order/payment/payment_service.py";
    let result = "app/order/payment/payment_result.py";
    let file = |file: &str| TypeSource::File { path: path(file), hidden: false };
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
        // 전용 라이브러리로 만든 값은 그 라이브러리의 타입인지 알 수 없다.
        (service, TypeSource::LibraryValue("acme_pay".to_owned()), None, Some("private_library_value_exposed")),
        (service, TypeSource::LibraryValue("acme.pay".to_owned()), None, None),
        (profile, TypeSource::LibraryValue("web_kit".to_owned()), None, None),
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
        (service, TypeSource::NotWritten, None, Some("type_not_written")),
        (webhook, TypeSource::NotWritten, None, None),
        (webhook, TypeSource::NotWritten, Some("app/order/order_service.py"), Some("type_not_written")),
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
        let list = UseList { uses, exposed_types: [exposed].into(), ..sound() };
        assert_eq!(codes(&findings(&list, "")), expected.as_slice(), "{case}");
    }
    // 구현 파일 안의 테스트는 드러난 타입을 받는 쪽으로 세지 않는다.
    let test = FileUse { user_is_test: true, ..file_use("app/order/order_service.py", 1, Some("pay"), webhook) };
    let exposed_types = [exposed_type(webhook, file(fee))].into();
    assert_eq!(findings(&UseList { uses: [test].into(), exposed_types, ..sound() }, ""), []);
}

#[test]
fn an_entry_point_shows_only_the_types_of_what_is_used() {
    let (order, webhook) = ("app/order/order_service.py", "app/order/payment/webhook.py");
    let fee = TypeSource::File { path: path("app/order/payment/fee_calculator.py"), hidden: false };
    for (used, name, expected) in [
        (Some("pay"), "pay", Some("type_not_usable")),
        (Some("pay"), "pay.total", Some("type_not_usable")),
        (Some("pay"), "pay::total", Some("type_not_usable")),
        (None, "pay", Some("type_not_usable")),
        // 시작 코드가 등록하려고 가져온 것이다.
        (Some("router"), "pay", None),
        (Some("pay"), "pay_all", None),
        (Some("pay"), "payment", None),
    ] {
        let exposed = ExposedType { name: name.to_owned(), ..exposed_type(webhook, fee.clone()) };
        let uses = [file_use(order, 1, used, webhook)].into();
        let list = UseList { uses, exposed_types: [exposed].into(), ..sound() };
        assert_eq!(codes(&findings(&list, "")), expected.as_slice(), "{used:?} {name}");
    }
    // 공개 파일은 파일마다 본다.
    let (refund, result) = ("app/order/refund/form_generated.py", "app/order/payment/payment_result.py");
    let profile = TypeSource::File { path: path("app/user/user_profile.py"), hidden: false };
    let uses = [file_use(refund, 1, Some("other"), result)].into();
    let list = UseList { uses, exposed_types: [exposed_type(result, profile)].into(), ..sound() };
    assert_eq!(codes(&findings(&list, "")), ["type_not_usable"]);
}

#[test]
fn a_boundary_that_must_not_use_the_file_is_not_asked_to_use_its_types() {
    let (shipping, service) = ("app/order/shipping/shipping_service.py", "app/order/payment/payment_service.py");
    let defined = TypeSource::File { path: path("app/order/payment/payment_result.py"), hidden: false };
    let uses = [file_use(shipping, 1, Some("pay"), service)].into();
    let list = UseList { uses, exposed_types: [exposed_type(service, defined)].into(), ..sound() };
    assert_eq!(codes(&findings(&list, "")), ["not_declared"]);
    // 목록에 적어 통과시킨 위반이어도 같다.
    let listed = format!("[[violations]]\nuser = '{shipping}'\nused = '{service}'\nreason = 'r'\nfix_when = 'f'\n");
    assert_eq!(findings(&list, &listed), []);
}

fn exposed_type(exposing: &str, defined: TypeSource) -> ExposedType {
    ExposedType { file: path(exposing), line: at(5), name: "pay".to_owned(), defined, raised: false }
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
        let exposed = exposed_type(exposing, TypeSource::File { path: path(defined_in), hidden: true });
        let list = UseList { exposed_types: [exposed].into(), ..sound() };
        assert_eq!(codes(&findings(&list, "")), expected.as_slice(), "{exposing} {defined_in}");
    }
}

#[test]
fn an_error_raised_inside_is_left_to_judgement() {
    let service = "app/order/payment/payment_service.py";
    let file = |file: &str, hidden: bool| TypeSource::File { path: path(file), hidden };
    for (defined, expected) in [
        (file("app/order/payment/payment_result.py", false), None),
        (file("app/order/payment/payment_result.py", true), Some("raised_type_not_usable")),
        (file("app/order/payment/fee_calculator.py", false), Some("raised_type_not_usable")),
        (TypeSource::Library("acme_pay".to_owned()), Some("raised_type_not_usable")),
        (TypeSource::Library("requests".to_owned()), None),
    ] {
        let exposed = ExposedType { raised: true, ..exposed_type(service, defined) };
        let case = format!("{exposed:?}");
        let found = findings(&UseList { exposed_types: [exposed].into(), ..sound() }, "");
        assert_eq!(codes(&found), expected.as_slice(), "{case}");
        assert!(found.iter().all(|one| one.kind == FindingKind::Unjudged), "{case}");
    }
}

#[test]
fn a_listed_violation_passes_until_it_is_gone() {
    let (order, fee) = ("app/order/order_service.py", "app/order/payment/fee_calculator.py");
    let listed = |used: &str| format!("[[violations]]\nuser = '{order}'\n{used}\nreason = 'r'\nfix_when = 'w'\n");
    let by_file = listed(&format!("used = '{fee}'"));
    let using = UseList { uses: [file_use(order, 1, Some("calc_fee"), fee)].into(), ..sound() };
    assert_eq!(findings(&using, &by_file), []);
    assert_eq!(findings(&using, &by_file.repeat(2)), [], "같은 위반을 두 번 적었어도 없어진 것이 아니다");
    assert_eq!(codes(&findings(&sound(), &by_file)), ["listed_violation_gone"]);

    let other = UseList { uses: [file_use("app/app_main.py", 1, Some("calc_fee"), fee)].into(), ..sound() };
    assert_eq!(codes(&findings(&other, &by_file)), ["not_published", "listed_violation_gone"]);

    // 글로 이름만 적은 것도, 불러오는 것이 맞아 목록에 적었으면 통과한다.
    let named = UseList { mentioned_files: [file_mention(order, 1, fee)].into(), ..sound() };
    assert_eq!(findings(&named, &by_file), []);

    let mut library_use = sound();
    library_use.libraries.insert(library(order, "acme_pay"));
    assert_eq!(findings(&library_use, &listed("library = 'Acme-Pay'")), []);
    for defined in [TypeSource::Library("acme_pay".to_owned()), TypeSource::LibraryValue("acme_pay".to_owned())] {
        library_use.exposed_types = [exposed_type(order, defined)].into();
        assert_eq!(findings(&library_use, &listed("library = 'Acme-Pay'")), []);
    }

    // 쓰는 파일을 읽지 않았거나 그 안에 알아내지 못한 곳이 있으면, 없어졌는지 알 수 없다.
    let mut unread = sound();
    unread.read_files.remove(&path(order));
    assert_eq!(codes(&findings(&unread, &by_file)), ["files_not_read"]);
    let mut unclear = sound();
    unclear.unresolved.insert(unresolved(order, 8));
    assert_eq!(codes(&findings(&unclear, &by_file)), ["unresolved"]);
}

#[test]
fn a_listed_violation_may_not_make_a_cycle_unless_only_tests_cause_it() {
    let (profile, validator) = ("app/user/user_profile.py", "app/order/validators/amount_validator.py");
    let listed =
        |user: &str| format!("[[violations]]\nuser = '{user}'\nused = '{validator}'\nreason = 'r'\nfix_when = 'w'\n");
    let used = |user_is_test| FileUse { user_is_test, ..file_use(profile, 1, Some("check"), validator) };
    let named = |user_is_test| FileMention { user_is_test, ..file_mention(profile, 2, validator) };
    for (uses, mentioned_files, makes_cycle) in [
        (vec![used(false)], vec![], true),
        (vec![used(true)], vec![], false),
        (vec![used(false), used(true)], vec![], true),
        (vec![], vec![named(true)], false),
        (vec![], vec![named(false)], true),
        (vec![used(true)], vec![named(false)], true),
    ] {
        let (uses, mentioned_files) = (uses.into_iter().collect(), mentioned_files.into_iter().collect());
        let list = UseList { uses, mentioned_files, ..sound() };
        let expected: &[&str] = if makes_cycle { &["listed_violation_cycle"] } else { &[] };
        assert_eq!(codes(&findings(&list, &listed(profile))), expected, "{list:?}");
    }
    // 쓰는 곳을 찾지 못했으면 테스트인지 알 수 없어, 일반 코드의 위반으로 본다.
    let found = findings(&sound(), &listed(profile));
    assert_eq!(codes(&found), ["listed_violation_cycle", "listed_violation_gone"]);

    let test = "tests/payment/test_payment.py";
    let list = UseList { uses: [file_use(test, 1, Some("check"), validator)].into(), ..sound() };
    assert_eq!(findings(&list, &listed(test)), []);
}

#[test]
fn a_state_is_handled_only_by_the_code_of_its_owner() {
    for (file, state, expected) in [
        ("app/order/validators/amount_validator.py", "table: orders", None),
        // 하위도 소유한 경계에 속한 코드가 아니다.
        ("app/order/payment/payment_service.py", "table: orders", Some("state_named_elsewhere")),
        ("app/app_main.py", "table: orders", Some("state_named_elsewhere")),
        ("tests/payment/test_payment.py", "table: orders", Some("state_named_elsewhere")),
        ("scripts/run.py", "table: orders", Some("state_named_elsewhere")),
        ("app/lab/new_order.py", "table: orders", None),
        ("app/user/user_profile.py", "table: members", Some("state_not_owned")),
    ] {
        let mut list = sound();
        list.states.extend([mention(file, 9, state), mention(file, 7, state)]);
        let found = findings(&list, "");
        assert_eq!(codes(&found), expected.as_slice(), "{file} {state}");
        assert!(found.iter().all(|one| (one.kind, one.line) == (FindingKind::Unjudged, Some(7))), "{file} {state}");
    }
    let unnamed = UseList { states: [].into(), ..sound() };
    assert_eq!(codes(&findings(&unnamed, "")), ["state_not_found"]);
}
