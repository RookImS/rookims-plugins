//! 사용을 판정하기 전에 갖춰야 할 것이 없을 때, 그 사실을 알리는지 본다.

use std::num::NonZeroU32;

use crate::actual_uses::use_list::uses::{FileUse, UseList};
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::check::{CheckedUses, check};

/// `app/main.py`가 `app/user`의 비공개 파일을 쓰는 프로젝트에서 찾은 것의 코드.
fn codes(user_interface: &str, uses: for<'a> fn(&'a UseList) -> CheckedUses<'a>) -> Vec<String> {
    let directory = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(directory.path().join("app/user")).unwrap();
    for (file, text) in [
        (SETTINGS_FILE, "top = 'app'"),
        ("app/main.py", ""),
        ("app/user/password_hash.py", ""),
        ("app/user/_interface.toml", user_interface),
        ("app/_structure.toml", ""),
    ] {
        std::fs::write(directory.path().join(file), text).unwrap();
    }
    let files = ProjectFiles::scan(directory.path(), SETTINGS_FILE).unwrap();
    let path = |text: &str| ProjectPath::parse(text).unwrap();
    let (main, hash) = (path("app/main.py"), path("app/user/password_hash.py"));
    let one = FileUse { user: main.clone(), line: NonZeroU32::MIN, used: hash.clone(), item: None };
    let list = UseList { read_files: [main, hash].into(), uses: [one].into(), ..UseList::default() };
    let found = check(&files, &Declarations::read(&files).unwrap(), uses(&list)).unwrap();
    found.into_iter().map(|finding| finding.code).collect()
}

#[test]
fn uses_are_judged_only_when_every_declaration_can_be_read() {
    assert_eq!(codes("role = 'r'", |uses| CheckedUses::Listed(uses)), ["record_stale", "not_published"]);
    assert_eq!(codes("role = ", |uses| CheckedUses::Listed(uses)), ["toml_invalid"]);
}

#[test]
fn leaving_out_the_uses_is_said_unless_it_was_asked_for() {
    assert_eq!(codes("role = 'r'", |_| CheckedUses::Missing), ["record_stale", "uses_not_checked"]);
    assert_eq!(codes("role = 'r'", |_| CheckedUses::NotAsked), ["record_stale"]);
}
