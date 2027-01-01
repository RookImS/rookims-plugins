//! 선언을 읽을 수 있을 때만 사용을 판정하는지 본다.

use std::num::NonZeroU32;

use crate::actual_uses::use_list::uses::{FileUse, UseList};
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declarations::Declarations;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::tests::sample_project::SampleProject;
use crate::violations::check::check;

/// `app/main.py`가 `app/user`의 비공개 파일을 쓰는 프로젝트에서 찾은 것의 코드.
fn codes(user_interface: &str, looks_at_uses: bool) -> Vec<String> {
    let project = SampleProject::new(&[
        (SETTINGS_FILE, "top = 'app'"),
        ("app/main.py", ""),
        ("app/user/password_hash.py", ""),
        ("app/user/_interface.toml", user_interface),
        ("app/_structure.toml", ""),
    ]);
    let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
    let path = |text: &str| ProjectPath::parse(text).unwrap();
    let (main, hash) = (path("app/main.py"), path("app/user/password_hash.py"));
    let one = FileUse::new(main.clone(), NonZeroU32::MIN, hash.clone(), None);
    let list = UseList { read_files: [main, hash].into(), uses: [one].into(), ..UseList::default() };
    let found = check(&files, &Declarations::read(&files).unwrap(), looks_at_uses.then_some(&list)).unwrap();
    found.into_iter().map(|finding| finding.code).collect()
}

#[test]
fn a_listed_violation_is_looked_at_without_the_uses_when_its_files_exist() {
    for (used, expected) in [
        ("app/main.py", &["record_missing", "listed_violation_cycle"][..]),
        ("app/none.py", &["record_missing", "path_missing"]),
    ] {
        let listed = format!(
            "top = 'app'\n[[violations]]\nuser = 'app/user/profile.py'\nused = '{used}'\nreason = 'r'\nfix_when = 'w'\n"
        );
        let project = SampleProject::new(&[
            (SETTINGS_FILE, &listed),
            ("app/main.py", ""),
            ("app/user/profile.py", ""),
            ("app/user/_interface.toml", "role = 'r'"),
            ("app/_interface.toml", "role = 'r'"),
        ]);
        let files = ProjectFiles::scan(project.path(), SETTINGS_FILE).unwrap();
        let found = check(&files, &Declarations::read(&files).unwrap(), None).unwrap();
        let mut codes: Vec<&str> = found.iter().map(|finding| finding.code.as_str()).collect();
        codes.sort_unstable();
        let mut expected = expected.to_vec();
        expected.sort_unstable();
        assert_eq!(codes, expected, "{used}");
    }
}

#[test]
fn uses_are_judged_only_when_every_declaration_can_be_read() {
    assert_eq!(codes("role = 'r'", true), ["record_stale", "not_published"]);
    assert_eq!(codes("role = 'r'", false), ["record_stale"]);
    assert_eq!(codes("role = ", true), ["toml_invalid"]);
}
