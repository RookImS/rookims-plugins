//! 선언이 서로 맞는지와 실제 파일과 맞는지를, 디스크에 만든 프로젝트에서 본다.

use std::collections::BTreeSet;

use strum::IntoEnumIterator as _;

use super::support::{Project, code};
use crate::declared_structure::declaration_problem::ProblemKind;

const SETTINGS: &str = "boundary-check.toml";
const TOP: &str = "app/_interface.toml";
const USER: &str = "app/user/_interface.toml";
const ORDER: &str = "app/order/_interface.toml";
const PAYMENT: &str = "app/order/payment/_interface.toml";
const RECORD: &str = "app/_structure.toml";

/// 문제가 없는 프로젝트.
const SOUND: [(&str, &str); 14] = [
    (SETTINGS, "top = 'app'\n[belongs_to]\n'tests/order/' = 'app/order'\n[tests]\n'tests/' = 'pytest'\n"),
    (TOP, "role = 'shop'\n[relations]\n'order -> user' = 'r'\n'* -> logging' = 'r'\n"),
    ("app/logging/_interface.toml", "role = 'logs'\n[public]\n'logger.py' = 'd'\n"),
    ("app/logging/logger.py", ""),
    (USER, "role = 'members'\n[public]\n'user_profile.py' = 'd'\n[private_libraries]\nbcrypt = 'd'\n"),
    ("app/user/user_profile.py", ""),
    (ORDER, "role = 'orders'\n[public]\n'order_service.py' = 'd'\n[relations]\n'refund -> payment' = 'r'\n"),
    ("app/order/order_service.py", ""),
    (PAYMENT, "role = 'payments'\n[public]\n'payment_service.py' = 'd'\n"),
    ("app/order/payment/payment_service.py", ""),
    ("app/order/refund/_interface.toml", "role = 'refunds'\n[public]\n'refund_service.py' = 'd'\n"),
    ("app/order/refund/refund_service.py", ""),
    ("tests/order/test_order.py", ""),
    ("scripts/run.py", ""),
];

/// 문제가 없는 프로젝트의 파일 `file` 끝에 `added`를 더한 글.
fn with(file: &str, added: &str) -> String {
    let (_, text) = SOUND.iter().find(|(name, _)| *name == file).unwrap();
    format!("{text}{added}\n")
}

/// 바꾼 파일과 그 글들, 그때 찾아야 하는 문제의 (파일, 코드).
type Mistake = (Vec<(&'static str, String)>, Vec<(&'static str, &'static str)>);

/// 문제가 없는 프로젝트를 여러 가지로 잘못 바꾼 것. 여기에 모든 종류의 문제가 한 번은 나와야 한다.
fn mistakes() -> Vec<Mistake> {
    let one =
        |file: &'static str, added: &str, code: &'static str| (vec![(file, with(file, added))], vec![(file, code)]);
    let new = |file: &'static str, text: &str, code: &'static str| (vec![(file, text.to_owned())], vec![(file, code)]);
    let violation = "[[violations]]\nreason = 'r'\nfix_when = 'w'\nuser = 'app/user/user_profile.py'\n";
    vec![
        new(USER, "role = ", "toml_invalid"),
        one(ORDER, "[publik]\n'a' = 'd'", "key_unknown"),
        new(ORDER, "[public]\n'order_service.py' = 'd'", "key_missing"),
        one(ORDER, "[owned_state]\n'table: orders' = ''", "value_not_text"),
        (vec![(ORDER, format!("republished = 'x'\n{}", with(ORDER, "")))], vec![(ORDER, "table_expected")]),
        one(ORDER, "[public.planned]\n'/a.py' = 'd'", "path_invalid"),
        one(ORDER, "[public.planned]\n'*.py' = 'd'", "wildcard_not_allowed"),
        one(ORDER, "[public.contracts]\n'order_service.py' = 'd'", "listed_twice"),
        one(TOP, "'order->user' = 'r'", "relation_invalid"),
        one(TOP, "[hidden_relations]\n'order -> user' = 'r'", "hidden_relation_invalid"),
        one(USER, "[public.x]", "key_unknown"),
        one(USER, "[public.contracts]\n'port.py' = 'd'", "file_missing"),
        one(USER, "[public.entry_points]\n'routes/' = 'd'", "file_missing"),
        (
            vec![(USER, with(USER, "[public.contracts]\nhelpers = 'd'")), ("app/user/helpers/a.py", String::new())],
            vec![(USER, "directory_not_allowed")],
        ),
        (
            // 하위가 폴더로 적은 진입점이라도 재공개는 파일마다 한다.
            vec![
                (PAYMENT, with(PAYMENT, "[public.entry_points]\n'routes/' = 'd'")),
                ("app/order/payment/routes/pay.py", String::new()),
                (ORDER, with(ORDER, "[republished]\n'payment/routes' = 'r'")),
            ],
            vec![(ORDER, "directory_not_allowed")],
        ),
        (
            // 폴더로 적은 진입점 아래의 파일은 이미 진입점으로 적은 것이다.
            vec![
                (USER, with(USER, "[public.entry_points]\n'routes/' = 'd'\n[public.planned]\n'routes/new.py' = 'd'")),
                ("app/user/routes/home.py", String::new()),
            ],
            vec![(USER, "listed_twice")],
        ),
        one(ORDER, "[public.contracts]\n'payment/payment_service.py' = 'd'", "file_of_other_boundary"),
        one(ORDER, "[public.entry_points]\n'payment/' = 'd'", "file_of_other_boundary"),
        one(ORDER, "[public.contracts]\n'../../scripts/run.py' = 'd'", "file_of_no_boundary"),
        one(TOP, "'order -> users' = 'r'", "boundary_unknown"),
        one(TOP, "'users -> order' = 'r'", "boundary_unknown"),
        one(TOP, "[hidden_relations]\n'users <-> order' = 'r'", "boundary_unknown"),
        one(SETTINGS, "[split_later]\n'app/users' = 'd'", "boundary_unknown"),
        one(TOP, "'user -> order/payment' = 'r'", "relation_target_not_child"),
        one(ORDER, "'../user -> payment' = 'r'", "relation_user_misplaced"),
        one(ORDER, "'payment -> payment' = 'r'", "relation_user_misplaced"),
        one(TOP, "[hidden_relations]\n'order <-> order/payment' = 'r'", "hidden_relation_nested"),
        one(TOP, "[hidden_relations]\n'order/refund <-> order/payment' = 'r'", "hidden_relation_misplaced"),
        one(USER, "[hidden_relations]\n'../order <-> billing:app/invoice' = 'r'", "hidden_relation_misplaced"),
        one(ORDER, "[republished]\n'payment/fee.py' = 'r'", "republished_not_exposed"),
        one(TOP, "'user -> order' = 'r'", "cycle"),
        (vec![(PAYMENT, with(PAYMENT, "[private_libraries]\nBcrypt = 'd'"))], vec![(USER, "owned_twice")]),
        new("app/user/_Interface.yml", "", "interface_name_wrong"),
        new("scripts/_interface.toml", "role = 'r'", "interface_outside_top"),
        new("app/legacy/boundary-check.toml", "", "nested_settings"),
        (vec![(SETTINGS, with(SETTINGS, "").replace("tests/order/", "tests/none/"))], vec![(SETTINGS, "path_missing")]),
        (
            vec![(SETTINGS, with(SETTINGS, "").replace("tests/order/", "app/user/"))],
            vec![(SETTINGS, "boundary_assigned")],
        ),
        one(SETTINGS, violation, "violation_target_unclear"),
        // 없는 파일을 적은 위반은 그것만 알린다. 순환이 되는지는 파일을 맞게 적은 뒤에 본다.
        one(SETTINGS, &format!("{violation}used = 'app/order/none.py'"), "path_missing"),
        one(SETTINGS, &format!("{violation}used = 'app/order'"), "path_missing"),
        one(SETTINGS, &format!("{}library = 'x'", violation.replace("user_profile", "none")), "path_missing"),
        one(SETTINGS, &format!("{violation}used = 'app/order/order_service.py'"), "listed_violation_cycle"),
        one(ORDER, "[public.planned]\n'../order/draft.py' = 'd'", "planned_file_exists"),
        (
            vec![
                (ORDER, with(ORDER, "[public.planned]\n'routes/' = 'd'")),
                ("app/order/routes/page.py", String::new()),
            ],
            vec![(ORDER, "planned_file_exists")],
        ),
        one(SETTINGS, "[do_not_edit]\n'gen/' = 'd'", "pattern_unmatched"),
    ]
}

#[test]
fn a_planned_file_or_entry_point_directory_may_not_exist_yet() {
    let project = Project::new(&SOUND);
    project.write(ORDER, &with(ORDER, "[public.planned]\n'refund_api.py' = 'd'\n'routes/' = 'd'"));
    project.write_record();
    assert_eq!(project.problems(), []);
}

#[test]
fn every_kind_of_mistake_is_found_where_it_was_made() {
    let mut seen: BTreeSet<String> = BTreeSet::from(["record_missing".to_owned(), "record_stale".to_owned()]);
    for (changes, expected) in mistakes() {
        let project = Project::new(&SOUND);
        project.write("app/order/draft.py", "");
        for (file, text) in &changes {
            project.write(file, text);
        }
        project.write_record();
        let expected: Vec<_> = expected.iter().map(|(file, code)| ((*file).to_owned(), (*code).to_owned())).collect();
        assert_eq!(project.problems(), expected, "{changes:?}");
        seen.extend(expected.into_iter().map(|(_, code)| code));
    }
    let all: BTreeSet<String> = ProblemKind::iter().map(|kind| code(&kind)).collect();
    assert_eq!(seen, all, "모든 종류의 문제를 한 번은 만들어 보아야 한다");
}

#[test]
fn the_structure_record_must_match_the_interface_files() {
    let project = Project::new(&SOUND);
    let at_record = |code: &str| vec![(RECORD.to_owned(), code.to_owned())];
    assert_eq!(project.problems(), at_record("record_missing"));
    project.write_record();
    assert_eq!(project.problems(), []);
    project.write(USER, &with(USER, "[owned_state]\n'table: users' = 'd'"));
    assert_eq!(project.problems(), at_record("record_stale"));
    project.write_record();
    assert_eq!(project.problems(), []);
}

#[test]
fn only_the_unreadable_interface_file_is_reported_until_it_can_be_read() {
    let project = Project::new(&SOUND);
    project.write(ORDER, &with(ORDER, "[republished]\n'payment/payment_service.py' = 'r'"));
    project.write_record();
    assert_eq!(project.problems(), []);
    project.write(PAYMENT, "role = ");
    assert_eq!(project.problems(), [(PAYMENT.to_owned(), "toml_invalid".to_owned())]);
}

#[test]
fn a_deleted_file_is_reported_by_the_boundary_that_lists_it() {
    let project = Project::new(&SOUND);
    project.write_record();
    project.remove("app/order/payment/payment_service.py");
    assert_eq!(project.problems(), [(PAYMENT.to_owned(), "file_missing".to_owned())]);
}

#[test]
fn declarations_inside_experiments_are_left_alone() {
    let project = Project::new(&SOUND);
    project.write(SETTINGS, &with(SETTINGS, "[experiments]\n'**/archive/' = 'kept only'"));
    for file in ["_interface.toml", "old/_interface.yml", "sample/boundary-check.toml"] {
        project.write(&format!("app/archive/{file}"), "role = ");
    }
    project.write_record();
    assert_eq!(project.problems(), []);
}

#[test]
fn only_names_meant_as_an_interface_file_are_reported() {
    let names = [
        ("_Interface.toml", true),
        ("interface.toml", true),
        ("_interfaces.toml", true),
        ("_intreface.toml", false),
        ("_inteface.toml", true),
        ("_interface.json", true),
        ("_interface.py", false),
        ("_interface.d.ts", false),
        ("user_interface.toml", false),
    ];
    for (name, reported) in names {
        let project = Project::new(&SOUND);
        // 대소문자를 구분하지 않는 디스크에서도 이름이 겹치지 않게 새 디렉터리에 둔다.
        project.write(&format!("app/user/helpers/{name}"), "");
        project.write_record();
        assert_eq!(!project.problems().is_empty(), reported, "{name}");
    }
}

#[test]
fn the_content_of_an_interface_file_is_reported_under_any_name() {
    let interface = "role = 'r'\n[public]\n'a.py' = 'p'";
    for (file, content, reported) in [
        ("app/user/helpers/_intreface.toml", interface, true),
        ("app/user/helpers/notes.toml", "role = 'r'", true),
        ("app/user/helpers/notes.toml", "role = 'r'\ndebug = true", false),
        ("app/user/helpers/notes.toml", "[public]\n'a.py' = 'p'", false),
        ("app/user/helpers/notes.toml", "role = ", false),
        ("app/user/helpers/notes.md", interface, false),
        ("docs/example.toml", interface, false),
    ] {
        let project = Project::new(&SOUND);
        project.write(file, content);
        project.write_record();
        assert_eq!(!project.problems().is_empty(), reported, "{file}: {content}");
    }
}

#[test]
fn a_file_of_another_tool_may_have_a_similar_name() {
    let contents =
        [("baud = 9600\n[pins]\ntx = 1", false), ("baud = 9600\nrole = 'r'", true), ("[public]", true), ("a: 1", true)];
    for (content, reported) in contents {
        let project = Project::new(&SOUND);
        project.write("app/user/helpers/interface.toml", content);
        project.write_record();
        assert_eq!(!project.problems().is_empty(), reported, "{content}");
    }
}
