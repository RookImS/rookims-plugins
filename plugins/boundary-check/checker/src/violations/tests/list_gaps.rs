//! 목록이 알아내지 못했거나 빠뜨린 것을 조용히 통과시키지 않는지 본다.

use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::ProjectFiles;
use crate::project_files::tests::sample_project::SampleProject;
use crate::violations::check::check;
use crate::violations::tests::example_project::{codes, file_mention, findings, path, sound, unresolved};

#[test]
fn what_cannot_be_judged_is_never_passed_silently() {
    let mut list = sound();
    list.unresolved.extend([unresolved("app/order/order_service.py", 8), unresolved("app/lab/new_order.py", 8)]);
    let found = findings(&list, "");
    assert_eq!((codes(&found), found[0].line), (vec!["unresolved"], Some(8)));

    // 읽지 못한 파일은 읽은 파일에 넣지 않고, 줄 없이 까닭만 적는다. 읽지 않은 파일로 또 알리지 않는다.
    let mut broken = sound();
    broken.read_files.remove(&path("app/app_main.py"));
    broken.unresolved.insert(unresolved("app/app_main.py", 0));
    let found = findings(&broken, "");
    assert_eq!((codes(&found), found[0].line), (vec!["unresolved"], None));
}

#[test]
fn a_file_the_list_only_mentions_must_be_in_the_project_too() {
    let (order, gone) = ("app/order/order_service.py", "app/order/gone.py");
    for (file, mentioned) in [(order, gone), (gone, order)] {
        let list = UseList { mentioned_files: [file_mention(file, 1, mentioned)].into(), ..sound() };
        assert_eq!(codes(&findings(&list, "")), ["listed_files_missing"], "{file} {mentioned}");
    }
}

/// 경계 하나에 `files`가 있는데 목록은 `read`만 읽었을 때, 찾은 것의 코드와 처음 것의 글. 규칙을 적용하지 않는 실험용 파일도 하나
/// 있다.
fn when_only_read(files: &[&str], read: &[&str]) -> (String, String) {
    let project = SampleProject::new(&[(SETTINGS_FILE, "top = 'app'\n[experiments]\n'app/lab/' = 'd'\n")]);
    for file in files.iter().chain(&["app/lab/new.py"]) {
        project.write(file, "");
    }
    let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
    let structure = Declarations::read(&files).unwrap().structure;
    files.write_text(&structure_record::path(&structure), &structure_record::render(&structure).unwrap()).unwrap();
    let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
    let list = UseList { read_files: read.iter().map(|file| path(file)).collect(), ..UseList::default() };
    let found = check(&files, &Declarations::read(&files).unwrap(), Some(&list)).unwrap();
    (codes(&found).join(" "), found.first().map_or_else(String::new, |one| one.message.clone()))
}

#[test]
fn a_file_the_list_does_not_cover_is_reported() {
    let many = ["app/a.py", "app/b.py", "app/c.py", "app/d.py", "app/e.py", "app/f.py", "app/g.py"];
    let (code, message) = when_only_read(&many, &["app/a.py"]);
    assert_eq!(code, "files_not_read");
    assert!(message.contains("`app/b.py`, `app/c.py`") && message.contains(" and 1 more"), "{message}");

    for (files, read, expected) in [
        // 목록이 읽지 않는 언어의 코드도 통과로 보지 않는다.
        (vec!["app/a.py", "app/view.TS"], vec!["app/a.py"], "files_not_read"),
        (vec!["app/a.py"], vec![], "files_not_read"),
        // 코드인지 알 수 없는 종류라도, 같은 종류의 파일을 읽었으면 나머지도 읽어야 한다.
        (vec!["app/a.html", "app/b.html"], vec!["app/a.html"], "files_not_read"),
        (vec!["app/a.py", "app/a.html"], vec!["app/a.py"], "kinds_not_read"),
        (vec!["app/a.py", "app/a.html"], vec![], "files_not_read kinds_not_read"),
        // 코드로 보이는 것이 하나도 없으면, 모르는 언어의 코드일 수 있다.
        (vec!["app/a.unknown"], vec![], "uses_not_checked"),
        // 다른 디렉터리를 기준으로 적은 목록이면, 적힌 파일이 프로젝트에 없다.
        (vec!["app/a.py"], vec!["app/a.py", "src/app/a.py"], "listed_files_missing"),
        // 규칙을 적용하지 않는 파일은 읽지 않아도 되고, 파일이 없으면 읽을 것도 없다.
        (vec!["app/a.py", "scripts/run.py"], vec!["app/a.py"], ""),
        (vec!["app/_interface.toml"], vec![], "key_missing"),
    ] {
        assert_eq!(when_only_read(&files, &read).0, expected, "{files:?} {read:?}");
    }
}
