//! 선언 파일의 형식을 읽고, 틀린 곳을 하나도 빠뜨리지 않고 알리는지.

use super::support::{code, interface, path};
use crate::declared_structure::declaration_files::interface::{HiddenSide, Interface, PublicList, RelationUser};
use crate::declared_structure::declaration_files::settings::{Settings, UsedThing};
use crate::declared_structure::declaration_problem::ProblemKind;

fn problems_of(text: &str) -> Vec<String> {
    let problems = match Interface::parse(&path("app/order"), text) {
        Ok((_, problems)) => problems,
        Err(problem) => vec![problem],
    };
    codes(&problems)
}

fn codes(problems: &[ProblemKind]) -> Vec<String> {
    problems.iter().map(code).collect()
}

#[test]
fn paths_are_read_from_the_directory_of_the_interface_file() {
    let read = interface(
        "app/order",
        r#"
        role = "주문을 받는다"
        hides = "진행하는 순서"
        [public]
        "order_service.py" = "주문"
        "../order.rs" = "디렉터리 밖에 둔 본문"
        [public.entry_points]
        "routes/" = "프레임워크가 연다"
        [public.contracts]
        "record_source.py" = "기록을 읽는 계약"
        [public.planned]
        "order_history.py" = "지난 주문"
        "admin/" = "나중에 열 진입점"
        [relations]
        "refund -> payment" = "취소"
        "refund/** -> shipping" = "반송"
        "* -> order_store" = "저장"
        [hidden_relations]
        "shipping <-> billing-server:app/invoice" = "이벤트 이름"
        "#,
    );
    let public: Vec<(String, PublicList)> =
        read.public.iter().map(|(file, entry)| (file.to_string(), entry.list)).collect();
    let expected = [
        ("app/order.rs", PublicList::Files),
        ("app/order/admin", PublicList::Planned),
        ("app/order/order_history.py", PublicList::Planned),
        ("app/order/order_service.py", PublicList::Files),
        ("app/order/record_source.py", PublicList::Contracts),
        ("app/order/routes", PublicList::EntryPoints),
    ];
    assert_eq!(public, expected.map(|(file, list)| (file.to_owned(), list)));
    let users: Vec<&RelationUser> = read.relations.iter().map(|relation| &relation.user).collect();
    let refund = path("app/order/refund");
    let expected = [RelationUser::Everyone, RelationUser::Boundary(refund.clone()), RelationUser::Subtree(refund)];
    assert_eq!(users, expected.iter().collect::<Vec<_>>());
    assert_eq!(read.hidden_relations[0].sides[1], HiddenSide::OtherRepository("billing-server:app/invoice".into()));
}

#[test]
fn every_mistake_in_an_interface_file_is_reported() {
    for (text, expected) in [
        ("role = ", "toml_invalid"),
        ("", "key_missing"),
        ("role = ' '", "value_not_text"),
        ("role = 3", "value_not_text"),
        ("role = 'r'\npublik = 'x'", "key_unknown"),
        ("role = 'r'\npublic = 'a.py'", "table_expected"),
        ("role = 'r'\n[public]\n'a.py' = ''", "value_not_text"),
        ("role = 'r'\n[public]\n'validators/*' = 'd'", "wildcard_not_allowed"),
        ("role = 'r'\n[public]\n'/a.py' = 'd'", "path_invalid"),
        ("role = 'r'\n[public]\n'validators/' = 'd'", "directory_not_allowed"),
        ("role = 'r'\n[public]\n'a.py' = 'd'\n[public.planned]\n'./a.py' = 'd'", "listed_twice"),
        ("role = 'r'\n[public.entry_points]\n'a.py' = 'd'\n[public.contracts]\n'a.py' = 'd'", "listed_twice"),
        ("role = 'r'\n[public.others]\n'a.py' = 'd'", "key_unknown"),
        ("role = 'r'\n[public]\nplanned = 'd'", "table_expected"),
        ("role = 'r'\n[planned]\n'a.py' = 'd'", "key_unknown"),
        ("role = 'r'\n[public.contracts]\n'ports/' = 'd'", "directory_not_allowed"),
        ("role = 'r'\n[republished]\n'payment/routes/' = 'd'", "directory_not_allowed"),
        ("role = 'r'\n[relations.others]\n'a -> b' = 'd'", "key_unknown"),
        ("role = 'r'\n[relations]\n'refund->payment' = 'd'", "relation_invalid"),
        ("role = 'r'\n[relations]\n'a -> b -> c' = 'd'", "relation_invalid"),
        ("role = 'r'\n[relations]\n'refund/* -> payment' = 'd'", "relation_invalid"),
        ("role = 'r'\n[relations]\n'refund -> *' = 'd'", "relation_invalid"),
        ("role = 'r'\n[hidden_relations]\n'a -> b' = 'd'", "hidden_relation_invalid"),
        ("role = 'r'\n[hidden_relations]\n'a <-> :b' = 'd'", "hidden_relation_invalid"),
        ("role = 'r'\n[hidden_relations]\n'a <-> b <-> c' = 'd'", "hidden_relation_invalid"),
        ("role = 'r'\n[hidden_relations]\n'a <-> b:c <-> d' = 'd'", "hidden_relation_invalid"),
        ("role = 'r'\n[hidden_relations]\n'a:b <-> c:d' = 'd'", "hidden_relation_invalid"),
    ] {
        assert_eq!(problems_of(text), [expected], "{text}");
    }
}

#[test]
fn a_problem_names_the_key_as_it_is_written() {
    let text = "role = 'r'\n[public]\n'a.py' = 3\n[public.planned]\n'b.py' = ''\n'c*.py' = 'd'\n[public.others]";
    let (_, problems) = Interface::parse(&path("app/order"), text).unwrap();
    let mut keys: Vec<String> =
        problems.iter().map(|one| serde_json::to_value(one).unwrap()["key"].as_str().unwrap().to_owned()).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["public.\"a.py\"", "public.others", "public.planned", "public.planned.\"b.py\""]);
}

#[test]
fn an_entry_that_lacks_only_its_description_still_counts() {
    let text = "role = 'r'\n[public]\n'a.py' = ''\n[relations]\n'b -> c' = ' '";
    let (interface, problems) = Interface::parse(&path("app/order"), text).unwrap();
    assert_eq!(codes(&problems), ["value_not_text", "value_not_text"]);
    assert!(interface.public.contains_key(&path("app/order/a.py")));
    assert_eq!(interface.relations.len(), 1);

    let text = "top = 'app'\n[belongs_to]\n'x' = ''\n[tests]\n'tests/' = ''\n[[violations]]\nuser = 'a'\nused = 'b'";
    let (settings, problems) = Settings::parse(text).unwrap();
    assert_eq!(codes(&problems), ["value_not_text", "key_missing", "key_missing", "value_not_text"]);
    assert!(settings.belongs_to.is_empty(), "소속은 값이 경계이므로, 비어 있으면 어디에 속하는지 알 수 없다");
    assert!(settings.is_test(&path("tests/a.py")));
    assert_eq!(settings.violations.len(), 1);
}

/// `pattern`에 맞는 파일.
fn matching<'f>(pattern: &str, files: &[&'f str]) -> Vec<&'f str> {
    let (settings, problems) = Settings::parse(&format!("top = 'app'\n[tests]\n'{pattern}' = 'pytest'")).unwrap();
    assert_eq!(problems, [], "{pattern}");
    files.iter().copied().filter(|file| settings.is_test(&path(file))).collect()
}

#[test]
fn a_pattern_crosses_directories_wherever_two_stars_stand() {
    let files = ["a_test.py", "app/b_test.py", "app/order/c_test.py", "app/order/deep/d_test.py", "app/order/test.py"];
    for (pattern, expected) in [
        ("app/*_test.py", &files[1..2]),
        ("app/**_test.py", &files[1..4]),
        ("app/**/*_test.py", &files[1..4]),
        ("**_test.py", &files[..4]),
        ("app/**e**/*_test.py", &files[2..4]),
        ("app/order**", &files[2..]),
        ("**/order/*.py", &[files[2], files[4]]),
    ] {
        assert_eq!(matching(pattern, &files), expected, "{pattern}");
    }
}

#[test]
fn settings_sort_files_and_keep_known_violations() {
    let (settings, problems) = Settings::parse(
        r#"
        top = "app"
        [belongs_to]
        "tests/order/" = "app/order"
        [tests]
        "tests/" = "pytest"
        "app/[id]/*_test.ts" = "대괄호는 글자 그대로"
        [hidden_relation_tests]
        "tests/names.py" = "화면과 서버가 함께 쓰는 이름"
        [experiments]
        "**/archive/**" = "보관"
        [do_not_edit]
        "app/web/client.ts" = "openapi.yaml에서 만든다"
        [[violations]]
        user = "app/a.py"
        library = "acme-pay"
        reason = "까닭"
        fix_when = "조건"
        "#,
    )
    .unwrap();
    assert_eq!(problems, []);
    assert_eq!(settings.belongs_to[&path("tests/order")], path("app/order"));
    // 실험용 코드, 테스트, 드러나지 않는 관계를 확인하는 테스트인지.
    for (file, expected) in [
        ("tests/order/fee.py", [false, true, false]),
        ("tests/names.py", [false, true, true]),
        ("app/[id]/page_test.ts", [false, true, false]),
        ("app/i/page_test.ts", [false, false, false]),
        ("tests/archive/old.py", [true, true, false]),
        ("app/web/client.ts", [false, false, false]),
        ("app/tests.py", [false, false, false]),
    ] {
        let file = path(file);
        let found = [settings.is_experiment(&file), settings.is_test(&file), settings.is_hidden_relation_test(&file)];
        assert_eq!(found, expected, "{file}");
    }
    assert_eq!(settings.violations[0].used, UsedThing::Library("acme-pay".into()));
}

#[test]
fn every_mistake_in_the_settings_is_reported() {
    let one = "top = 'app'\n[[violations]]\nuser = 'a.py'\nreason = 'r'\n";
    for (text, expected) in [
        ("top = 'app'\ntests = 'x'".to_owned(), vec!["table_expected"]),
        ("top = 'app'\n[tests]\n'/x' = 'd'".to_owned(), vec!["path_invalid"]),
        ("top = 'app'\n[belongs_to]\n'x' = '../y'".to_owned(), vec!["path_invalid"]),
        ("top = 'app'\n[belongs_to]\n'x' = 'y'\n'x/' = 'z'".to_owned(), vec!["listed_twice"]),
        (format!("{one}used = 'b.py'\n"), vec!["key_missing"]),
        (format!("{one}fix_when = 'w'\n"), vec!["violation_target_unclear"]),
        (format!("{one}fix_when = 'w'\nused = 'b.py'\nlibrary = 'c'\n"), vec!["violation_target_unclear"]),
        (format!("{one}fix_when = 'w'\nused = 'b.py'\nwhy = 'c'\n"), vec!["key_unknown"]),
    ] {
        let (_, problems) = Settings::parse(&text).unwrap();
        assert_eq!(codes(&problems), expected, "{text}");
    }
    for (text, expected) in [("top = ", "toml_invalid"), ("", "key_missing"), ("top = '/app'", "path_invalid")] {
        assert_eq!(codes(&Settings::parse(text).unwrap_err()), [expected], "{text}");
    }
}
