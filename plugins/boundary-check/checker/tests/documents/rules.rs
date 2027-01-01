//! 규칙 문서에 적힌 예와 표를 그대로 읽어, 검사기가 문서와 같게 판정하는지 본다.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use boundary_check::declared_structure::access::structure::{Refusal, Scope, Structure};
use boundary_check::declared_structure::declaration_files::interface::Interface;
use boundary_check::declared_structure::declaration_files::settings::Settings;
use boundary_check::declared_structure::declaration_problem::ProblemKind;
use boundary_check::declared_structure::overview::structure_record;
use boundary_check::project_files::project_path::ProjectPath;

const RULES: &str = include_str!("../../../docs/directory-boundary-rules.ko.md");

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

/// 형식이 맞는 인터페이스 파일을 읽는다.
fn interface(directory: &str, text: &str) -> Interface {
    let (interface, problems) = Interface::parse(&path(directory), text).unwrap();
    assert_eq!(problems, [], "{directory}");
    interface
}

/// `user` 파일에서 `used` 파일을 쓸 수 있는지.
fn allows(structure: &Structure, user: &ProjectPath, used: &ProjectPath) -> bool {
    structure.refusal(structure.owner(user).unwrap(), used).is_none()
}

/// 문서의 구조 그림 하나. 파일은 이름만으로 찾는다. 그림에 이름이 같은 파일은 없다.
struct Drawing {
    interfaces: BTreeMap<String, String>,
    files: BTreeMap<String, ProjectPath>,
}

impl Drawing {
    /// 옆에 내용이 적힌 디렉터리가 경계다. 글은 인터페이스 파일의 글로 바꿔 담는다.
    fn read(lines: &[&str]) -> Self {
        let (top, note) = lines[0].split_once('/').unwrap();
        let mut drawing = Self { interfaces: BTreeMap::new(), files: BTreeMap::new() };
        drawing.add_note(top, note);
        let mut directories = vec![top.to_owned()];
        for line in &lines[1..] {
            let marker = line.chars().position(|letter| letter == '├' || letter == '└');
            let Some(marker) = marker else {
                drawing.add_note(&directories.join("/"), line.trim_start_matches(['│', ' ']));
                continue;
            };
            let entry: String = line.chars().skip(marker + 3).collect();
            let (name, note) = entry.split_once(' ').unwrap_or((&entry, ""));
            directories.truncate(marker / 3 + 1);
            if let Some(directory) = name.strip_suffix('/') {
                directories.push(directory.to_owned());
                if !note.trim().is_empty() {
                    drawing.add_note(&directories.join("/"), note);
                }
            } else {
                drawing.files.insert(name.to_owned(), path(&format!("{}/{name}", directories.join("/"))));
            }
        }
        drawing
    }

    fn add_note(&mut self, directory: &str, note: &str) {
        let text = self.interfaces.entry(directory.to_owned()).or_insert_with(|| "role = \"r\"\n".to_owned());
        let Some((label, items)) = note.trim().split_once(": ") else { return };
        let key = match label {
            "공개" => "public",
            "계약" => "public.contracts",
            "재공개" => "republished",
            "관계" => "relations",
            "진입점" => "public.entry_points",
            "전용 라이브러리" => "private_libraries",
            other => panic!("모르는 항목: {other}"),
        };
        writeln!(text, "[{key}]").unwrap();
        items.split(", ").for_each(|item| writeln!(text, "\"{item}\" = \"d\"").unwrap());
    }

    fn structure(&self) -> Structure {
        self.with_relations("app", None)
    }

    /// `directory`의 관계 선언을 `relations`로 바꾼 구조.
    fn with_relations(&self, directory: &str, relations: Option<&[&str]>) -> Structure {
        let read = self.interfaces.iter().map(|(place, text)| {
            let mut found = interface(place, text);
            if let (true, Some(relations)) = (place == directory, relations) {
                let lines: String =
                    relations.iter().fold(String::new(), |all, one| format!("{all}\"{one}\" = \"d\"\n"));
                found.relations = interface(place, &format!("role = \"r\"\n[relations]\n{lines}")).relations;
            }
            (path(place), found)
        });
        Structure::new(path("app"), read.collect(), BTreeMap::new())
    }

    fn allows(&self, structure: &Structure, user: &str, used: &str) -> bool {
        allows(structure, &self.files[user], &self.files[used])
    }
}

/// 문서에 그려진 구조. 2.1절의 예시와 7절의 예시 차례다.
fn drawings() -> [Drawing; 2] {
    let blocks = RULES.split("```\n").filter(|block| block.starts_with("app/"));
    let found: Vec<Drawing> = blocks.map(|block| Drawing::read(&block.lines().collect::<Vec<_>>())).collect();
    found.try_into().unwrap_or_else(|_| panic!("구조 그림은 둘이어야 한다"))
}

/// 문서에 TOML로 적힌 예 가운데, 첫 줄의 주석에 적힌 이름이 `file`인 것.
fn toml_example(file: &str) -> &'static str {
    let (_, after) = RULES.split_once(&format!("```toml\n# {file}\n")).unwrap();
    after.split_once("```").unwrap().0
}

/// `section`에서 `next` 앞까지의 표에 적힌 키. `[public]`처럼 괄호까지 적힌 그대로다.
fn keys_in_table(section: &str, next: &str) -> Vec<&'static str> {
    let (_, after) = RULES.split_once(section).unwrap();
    let rows = after.split_once(next).unwrap().0.lines().filter(|line| line.starts_with("| "));
    rows.filter_map(|row| row.split(" | ").nth(1)?.strip_prefix('`')?.strip_suffix('`')).collect()
}

#[test]
fn the_examples_of_the_files_are_read_as_written() {
    let interface = Interface::parse(&path("app/order"), toml_example("app/order/_interface.toml")).unwrap();
    assert_eq!(interface.1, []);
    let (settings, problems) = Settings::parse(toml_example("boundary-check.toml")).unwrap();
    assert_eq!((settings.violations.len(), problems), (1, Vec::new()));
    let [drawing, _] = drawings();
    let record = structure_record::render(&drawing.structure()).unwrap();
    let library = toml_example("app/_structure.toml").lines().last().unwrap();
    assert!(record.lines().any(|line| line == library), "{library}: {record}");
}

#[test]
fn every_key_in_the_tables_is_known() {
    let written = |key: &str| if key.starts_with('[') { format!("{key}\n") } else { format!("{key} = 'r'\n") };
    let known = |problems: &[ProblemKind]| !problems.iter().any(|one| matches!(one, ProblemKind::KeyUnknown { .. }));
    let interface_keys = keys_in_table("### 2.2 ", "### 2.3 ");
    assert_eq!(interface_keys.len(), 11, "2.2절의 표");
    for key in interface_keys {
        let (_, problems) = Interface::parse(&path("app"), &written(key)).unwrap();
        assert!(known(&problems), "{key}");
    }
    let settings_keys = keys_in_table("### 2.4 ", "### 2.5 ");
    assert_eq!(settings_keys.len(), 8, "2.4절의 표");
    for key in settings_keys {
        let problems = Settings::parse(&written(key)).map_or_else(|problems| problems, |(_, problems)| problems);
        assert!(known(&problems), "{key}");
    }
}

#[test]
fn the_table_of_uses_is_judged_as_written() {
    let [example, _] = drawings();
    let structure = example.structure();
    let rows: Vec<&str> = RULES.lines().filter(|line| line.starts_with("| `") && line.contains("` → `")).collect();
    assert_eq!(rows.len(), 4, "3.1절의 표");
    for row in rows {
        let cells: Vec<&str> = row.split('`').collect();
        let expected = row.contains("| 가능 |");
        assert_eq!(example.allows(&structure, cells[1], cells[3]), expected, "{row}");
    }
}

#[test]
fn uses_outside_the_table_follow_the_same_rule() {
    let [example, contract] = drawings();
    let structure = example.structure();
    for (user, used, expected) in [
        ("order_service", "amount_validator", true),
        ("order_service", "payment_service", true),
        ("payment_service", "refund_service", false),
        ("shipping_service", "user_profile", false),
        ("shipping_service", "logger", true),
        ("payment_service", "order_service", false),
    ] {
        assert_eq!(example.allows(&structure, user, used), expected, "{user} -> {used}");
    }
    let structure = contract.structure();
    for (user, used, expected) in [
        ("web_page", "analysis_service", true),
        ("upload_source", "record_source", true),
        ("nightly_job", "upload_source", false),
        ("analysis_service", "upload_source", false),
    ] {
        assert_eq!(contract.allows(&structure, user, used), expected, "{user} -> {used}");
    }
}

#[test]
fn a_refusal_names_what_is_missing() {
    let [example, _] = drawings();
    let structure = example.structure();
    let refusal = |user: &str, used: &str| structure.refusal(&path(user), &example.files[used]);
    assert_eq!(refusal("app/order/payment", "order_service"), Some(Refusal::BelongsAbove));
    assert_eq!(refusal("app/order", "fee_calculator"), Some(Refusal::NotPublished));
    let by = path("app/order/payment");
    assert_eq!(refusal("app/order", "gateway_client"), Some(Refusal::NotRepublished { by }));
    let not_declared = |opens: &str, relation: &str| {
        Some(Refusal::NotDeclared { declare_in: path("app"), opens: path(opens), relation: relation.to_owned() })
    };
    assert_eq!(refusal("app/order/shipping", "user_profile"), not_declared("app/user", "order/shipping -> user"));
    // 재공개한 파일은 재공개한 경계로 가는 관계로 연다.
    assert_eq!(refusal("app/user", "payment_result"), not_declared("app/order", "user -> order"));
    assert_eq!(refusal("app/order/refund", "payment_cancel"), None);
}

#[test]
fn the_four_ways_to_write_the_user_open_what_the_table_says() {
    let [example, _] = drawings();
    let users = ["order_service", "payment_service", "gateway_client", "shipping_service", "logger"];
    for (user, opened) in [
        ("order", &users[..1]),
        ("order/shipping", &users[3..4]),
        ("order/payment/gateway", &users[2..3]),
        ("order/**", &users[..4]),
        ("*", &users[..4]),
    ] {
        let relations = ["* -> logging".to_owned(), format!("{user} -> user")];
        let structure = example.with_relations("app", Some(&relations.each_ref().map(String::as_str)));
        let found: Vec<&str> =
            users.into_iter().filter(|file| example.allows(&structure, file, "user_profile")).collect();
        assert_eq!(found, opened, "{user} -> user");
    }
}

#[test]
fn a_cycle_through_a_descendant_is_found() {
    let [example, _] = drawings();
    assert_eq!(example.with_relations("app", Some(&["order/shipping -> user"])).cycles(), []);
    let circular = example.with_relations("app", Some(&["order/shipping -> user", "user -> order"]));
    let found = circular.cycles();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0], (&path("app"), vec![path("app/order"), path("app/user"), path("app/order")]));
}

#[test]
fn the_scope_reaches_the_parent_of_the_highest_boundary_that_opens_the_file() {
    let [example, _] = drawings();
    let structure = example.structure();
    for (file, boundary, includes_descendants) in [
        ("payment_service", "app/order", true),
        ("payment_result", "app", true),
        ("fee_calculator", "app/order/payment", false),
    ] {
        let expected = Scope { boundary: path(boundary), includes_descendants };
        assert_eq!(structure.scope(&example.files[file]), Some(expected), "{file}");
    }
}
