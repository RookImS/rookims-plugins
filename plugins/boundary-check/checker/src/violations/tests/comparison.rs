//! 두 시점을 비교해, 새로 생긴 것만 남기는지 확인한다.

use crate::actual_uses::code_uses::uses_in_code;
use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::project_files::files::ProjectFiles;
use crate::project_files::tests::sample_project::SampleProject;
use crate::violations::check::{self, Snapshot, check};

const MAIN: &str = "\
from app.user.password import check

def total() -> int:
    rows = 5
    print('select * from users')
    return rows

def other() -> int:
    return 1

QUERIES: list[str] = [
    'a',
    'delete from users',
]
";

/// `app/cart/main.py`가 `app/user`의 비공개 파일을 쓰고, `app/user`가 소유하는 상태의 이름을 두 곳에서 적는 프로젝트.
const BASE: [(&str, &str); 8] = [
    (SETTINGS_FILE, "top = 'app'\n"),
    ("app/_interface.toml", "role = 'r'\n"),
    ("app/user/_interface.toml", USER),
    ("app/user/profile.py", "NAME: str = 'users'\n"),
    ("app/user/password.py", "def check() -> None: ...\ndef reset() -> None: ...\n"),
    ("app/log/_interface.toml", "role = 'r'\n"),
    ("app/cart/_interface.toml", "role = 'r'\n"),
    ("app/cart/main.py", MAIN),
];
const USER: &str = "role = 'r'\n[public]\n'profile.py' = 'd'\n[owned_state]\n'table: users' = 'd'\n";

/// 파일과, 바꾼 내용. 내용이 없으면 지운 것이다.
type Change<'a> = (&'a str, Option<&'a str>);

/// 한 시점의 프로젝트.
struct Time {
    _project: SampleProject,
    files: ProjectFiles,
    declarations: Declarations,
    uses: UseList,
}

impl Time {
    /// `BASE`에서 `changes`만 다른 프로젝트.
    fn new(changes: &[Change<'_>]) -> Self {
        let project = SampleProject::new(&BASE);
        for (file, text) in changes {
            text.map_or_else(|| project.remove(file), |text| project.write(file, text));
        }
        let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
        let declarations = Declarations::read(&files).unwrap();
        let states = declarations.structure.boundaries().flat_map(|(_, one)| one.owned_state.keys().cloned());
        let uses = uses_in_code(&files, &states.collect());
        Self { _project: project, files, declarations, uses }
    }

    fn snapshot(&self) -> Snapshot<'_> {
        Snapshot { files: &self.files, declarations: &self.declarations, uses: Some(&self.uses) }
    }
}

/// `before`에서 `now`로 바뀌면서 새로 생긴 것의 종류와 자리.
fn new_since(before: &[Change<'_>], now: &[Change<'_>]) -> Vec<String> {
    let (before, now) = (Time::new(before), Time::new(now));
    let found = check(&now.files, &now.declarations, Some(&now.uses)).unwrap();
    let new = check::new_since(found, now.snapshot(), before.snapshot()).unwrap();
    let place = |line: Option<u32>| line.map_or_default(|line| format!(":{line}"));
    new.iter().map(|one| format!("{} {}{}", one.code, one.file, place(one.line))).collect()
}

/// `MAIN`에서 `old`를 `new`로 바꾼 내용.
fn main_with(old: &str, new: &str) -> String {
    assert_eq!(MAIN.matches(old).count(), 1, "{old}");
    MAIN.replace(old, new)
}

#[test]
fn what_was_there_before_is_left_out_wherever_its_line_is_now() {
    assert_eq!(new_since(&[], &[]), [""; 0]);
    let lower = format!("import sys\n\n\n{MAIN}");
    assert_eq!(new_since(&[], &[("app/cart/main.py", Some(&lower))]), [""; 0]);
    // 판정하지 못한 곳은 코드까지 비교하지만, 공백만 바뀐 것은 같은 코드로 본다.
    let spaced = main_with("    print('select * from users')\n", "\n    print('select  *  from  users')  \n\n");
    assert_eq!(new_since(&[], &[("app/cart/main.py", Some(&spaced))]), [""; 0]);
}

#[test]
fn a_violation_is_new_when_it_names_something_more() {
    let both = main_with("import check", "import check, reset");
    let whole = main_with("from app.user.password import check", "import app.user.password");
    let [one, both, whole] = [MAIN, &both, &whole].map(|text| [("app/cart/main.py", Some(text))]);
    assert_eq!(new_since(&one, &both), ["not_published app/cart/main.py:1"]);
    assert_eq!(new_since(&both, &one), [""; 0], "몇을 고쳐 줄어든 것은 전부터 있던 것이다");
    assert_eq!(new_since(&one, &whole), ["not_published app/cart/main.py:1"], "이제는 파일을 통째로 쓴다");
    let other = [("app/log/new.py", Some("from app.user.password import check\n"))];
    assert_eq!(new_since(&[], &other), ["not_published app/log/new.py:1"]);
}

#[test]
fn a_name_that_is_new_is_pointed_at_where_it_first_comes() {
    let [check, reset] = ["check", "reset"].map(|name| format!("from app.user.password import {name}\n"));
    let both = format!("{check}{reset}");
    let since = |more: &str| new_since(&[], &[("app/cart/main.py", Some(&format!("{MAIN}{more}")))]);
    assert_eq!(since(&reset), ["not_published app/cart/main.py:15"]);
    assert_eq!(since(&both), ["not_published app/cart/main.py:16"], "전부터 쓰던 이름을 또 쓴 곳은 새것이 아니다");
    // 쓰이는 파일을 옮겨도, 그 파일에서 쓰던 이름은 전부터 있던 것이다.
    let main = format!("{MAIN}{reset}").replace("password", "secret");
    let now = [
        ("app/user/password.py", None),
        ("app/user/secret.py", Some("def check() -> None: ...\ndef reset() -> None: ...\n")),
        ("app/cart/main.py", Some(&*main)),
    ];
    assert_eq!(new_since(&[], &now), ["not_published app/cart/main.py:15"]);
    // 판정하지 못한 곳도 같다.
    let [one, two] = [&check, &both].map(|text| [("run.py", Some(&**text))]);
    assert_eq!(new_since(&one, &two), ["owner_unknown run.py:2"]);
}

#[test]
fn what_could_not_be_judged_is_new_when_the_code_around_it_changed() {
    let end = "    'delete from users',\n]\n";
    let list = &MAIN[MAIN.find("QUERIES").unwrap()..];
    let cases: [(&str, &str, &[u32]); 8] = [
        // 같은 함수의 다른 줄
        ("rows = 5", "rows = 6", &[5]),
        ("return rows", "return 0", &[5]),
        // 상관없는 함수
        ("return 1", "return 2", &[]),
        // 함수 밖에서 여러 줄에 걸친 문장의 다른 줄. 그대로인 앞의 곳이 아니라 바뀐 곳을 가리킨다.
        ("'a'", "'b'", &[13]),
        // 이름이 나오는 곳이 늘었다. 마지막은 똑같은 코드가 하나 더 생긴 것이다.
        ("return 1", "return len('users')", &[9]),
        (end, &format!("{end}LAST: str = 'users'\n"), &[15]),
        (end, &format!("{end}{list}"), &[17]),
        // 이름이 나오는 곳이 줄었다.
        ("    'delete from users',\n", "", &[]),
    ];
    for (old, new, lines) in cases {
        let changed = main_with(old, new);
        let expected: Vec<_> =
            lines.iter().map(|line| format!("state_named_elsewhere app/cart/main.py:{line}")).collect();
        assert_eq!(new_since(&[], &[("app/cart/main.py", Some(&changed))]), expected, "{old} -> {new}");
    }
    // 위에 줄이 더해져 모든 곳의 줄이 밀려도, 바뀐 곳을 가리킨다.
    let lower = format!("import sys\n{}", main_with("'a'", "'b'"));
    assert_eq!(new_since(&[], &[("app/cart/main.py", Some(&lower))]), ["state_named_elsewhere app/cart/main.py:14"]);
}

#[test]
fn what_is_new_comes_in_the_order_of_its_places() {
    // 상태의 이름은 5번째 줄에도 있지만 13번째 줄의 것만 새것이므로, 9번째 줄의 것보다 뒤에 온다.
    let changed = main_with("'a'", "'b'").replace("return 1", "return __import__(NAME)");
    let expected = ["unresolved app/cart/main.py:9", "state_named_elsewhere app/cart/main.py:13"];
    assert_eq!(new_since(&[], &[("app/cart/main.py", Some(&changed))]), expected);
}

#[test]
fn a_file_named_in_text_is_compared_at_every_place() {
    let text = |value: u32| {
        let function =
            |name: &str, value: u32| format!("def {name}():\n    a = {value}\n    add('app.user.password')\n");
        format!("from app.urls import add\n{}{}", function("one", 1), function("two", value))
    };
    let (old, new) = (text(1), text(2));
    let at = |text| [("app/urls.py", Some("def add(name: str) -> None: ...\n")), ("app/log/load.py", Some(text))];
    assert_eq!(new_since(&at(&old), &at(&new)), ["named_file_not_usable app/log/load.py:7"]);
}

#[test]
fn every_language_is_compared_by_its_statements() {
    let code =
        |rows: u32| format!("pub fn total() -> u32 {{\n    let rows = {rows};\n    print(\"users\");\n    rows\n}}\n");
    let (old, new) = (code(5), code(6));
    let crate_file = ("Cargo.toml", Some("[package]\nname = 'shop'\n[lib]\npath = 'app/lib.rs'\n"));
    let at = |text| [crate_file, ("app/lib.rs", Some(text))];
    assert_eq!(new_since(&at(&old), &at(&new)), ["state_named_elsewhere app/lib.rs:3"]);
}

#[test]
fn what_is_told_place_by_place_is_compared_by_its_code_too() {
    const LOAD: &str = "importlib.import_module(NAME)\n";
    let text = |between: &str, value: &str| {
        let function = format!("def one(a):\n    b = {value}\n    return importlib.import_module(b)\n");
        format!("import importlib\n{LOAD}{between}{LOAD}{function}")
    };
    let before = text("\n\n", "a");
    let since = |now: &str| new_since(&[("app/log/load.py", Some(&before))], &[("app/log/load.py", Some(now))]);
    assert_eq!(since(&text("\n\n\n", "a")), [""; 0]);
    assert_eq!(since(&text("\n\n", "a + ''")), ["unresolved app/log/load.py:8"]);
    // 줄까지 그대로인 둘은 전부터 있던 것이고, 그 사이에 하나 더 생긴 것만 새것이다.
    assert_eq!(since(&text(&format!("\n{LOAD}"), "a")), ["unresolved app/log/load.py:4"]);
}

#[test]
fn a_change_of_the_owner_is_new() {
    let owner = ("app/log/_interface.toml", Some("role = 'r'\n[owned_state]\n'table: users' = 'd'\n"));
    let user = USER.split_once("[owned_state]").unwrap().0;
    let now = [owner, ("app/user/_interface.toml", Some(user))];
    let expected = ["state_named_elsewhere app/cart/main.py:5", "state_named_elsewhere app/user/profile.py:1"];
    assert_eq!(new_since(&[], &now), expected);
}

#[test]
fn a_file_without_lines_is_compared_as_a_whole() {
    let (old, same, other) = (Some("let a = 1;\n"), Some("\nlet  a = 1;"), Some("let a = 2;\n"));
    let at = |text| [("app/cart/view.ts", text)];
    assert_eq!(new_since(&at(old), &at(same)), [""; 0]);
    assert_eq!(new_since(&at(old), &at(other)), ["file_not_read app/cart/view.ts"]);
    // 메시지에 적은 파일의 수만 달라졌으면 같은 것이다.
    let (one, two) = ([("app/a.md", Some(""))], [("app/a.md", Some("")), ("app/b.md", Some(""))]);
    assert_eq!(new_since(&one, &two), [""; 0]);
}

#[test]
fn a_moved_file_is_the_same_file_while_its_boundary_is_the_same() {
    let gone = ("app/cart/main.py", None);
    let edited = main_with("return 1", "return 2");
    let all_of = |file: &str| vec![format!("not_published {file}:1"), format!("state_named_elsewhere {file}:5")];
    for (file, text, expected) in [
        ("app/cart/start.py", MAIN, vec![]),
        ("app/cart/screens/main.py", &edited, vec![]),
        // 이름도 내용도 다르면 어느 파일이었는지 알 수 없다.
        ("app/cart/start.py", &edited, all_of("app/cart/start.py")),
        // 다른 경계로 옮기면 그 경계가 쓰는 것이 늘어난다.
        ("app/log/main.py", MAIN, all_of("app/log/main.py")),
    ] {
        assert_eq!(new_since(&[], &[gone, (file, Some(text))]), expected, "{file}");
    }
    // 메시지에 옮긴 파일의 이름이 나와도 같은 것이다.
    let user = main_with("app.user.password", "app.user.secret");
    let now = [
        ("app/user/password.py", None),
        ("app/user/secret.py", Some("def check() -> None: ...\ndef reset() -> None: ...\n")),
        ("app/cart/main.py", Some(&*user)),
    ];
    assert_eq!(new_since(&[], &now), [""; 0]);
}

#[test]
fn moved_files_are_paired_by_their_content_before_their_names() {
    const USE: &str = "from app.user.password import reset\n";
    let before = [("app/cart/old/start.py", Some(USE))];
    let edited = format!("{USE}\n");
    let now = [
        ("app/cart/main.py", None),
        // 내용이 같은 `main.py`였다.
        ("app/cart/start.py", Some(MAIN)),
        // 내용이 같은 것이 없으므로, 이름이 같은 `old/start.py`였다. `start.py`는 이미 짝이 있다.
        ("app/cart/new/start.py", Some(&*edited)),
        // 이름이 같은 `main.py`는 이미 짝이 있다.
        ("app/cart/new/main.py", Some("import app.user.password\n")),
    ];
    assert_eq!(new_since(&before, &now), ["not_published app/cart/new/main.py:1"]);
}

#[test]
fn a_file_that_may_have_come_from_several_places_is_not_paired() {
    let now = [("app/cart/main.py", None), ("app/cart/a/main.py", Some(MAIN)), ("app/cart/b/main.py", Some(MAIN))];
    let expected = [
        "not_published app/cart/a/main.py:1",
        "not_published app/cart/b/main.py:1",
        "state_named_elsewhere app/cart/a/main.py:5",
        "state_named_elsewhere app/cart/b/main.py:5",
    ];
    assert_eq!(new_since(&[], &now), expected);
}

#[test]
fn problems_in_the_declarations_are_compared_too() {
    let [one, two] = ["", "'lost.py' = 'd'\n"].map(|more| format!("role = 'r'\n[public]\n'gone.py' = 'd'\n{more}"));
    let [one, two] = [&one, &two].map(|text| [("app/log/_interface.toml", Some(&**text))]);
    assert_eq!(new_since(&one, &one), [""; 0]);
    assert_eq!(new_since(&one, &two), ["file_missing app/log/_interface.toml"]);
}

#[test]
fn nothing_is_left_out_while_the_old_declarations_cannot_be_read() {
    let unreadable = [("app/log/_interface.toml", Some("role = "))];
    let all = [
        "record_missing app/_structure.toml",
        "not_published app/cart/main.py:1",
        "state_named_elsewhere app/cart/main.py:5",
    ];
    assert_eq!(new_since(&unreadable, &[]), all);
    // 지금 읽을 수 없으면 그것만 알린다. 나머지는 읽을 수 있어야 판정한다. 전부터 읽을 수 없었어도, 빼면 모두 통과한 것처럼 보인다.
    for before in [&[][..], &unreadable] {
        assert_eq!(new_since(before, &unreadable), ["toml_invalid app/log/_interface.toml"]);
    }
}
