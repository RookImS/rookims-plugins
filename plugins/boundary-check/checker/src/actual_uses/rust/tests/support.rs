//! 테스트에서 프로젝트를 만들어 쓰는 것을 뽑고, 비교하기 쉽게 줄이는 방법.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use crate::actual_uses::rust::rust_uses::uses;
use crate::actual_uses::use_list::uses::{TypeSource, UseList};
use crate::project_files::files::ProjectFiles;
use crate::project_files::tests::sample_project::SampleProject;

/// `Cargo.toml`을 따로 주지 않은 프로젝트가 쓰는 것.
const MANIFEST: (&str, &str) =
    ("Cargo.toml", "[package]\nname = 'shop'\nedition = '2024'\n[dependencies]\nserde = '1'\nacme-pay = '1'\n");

/// `files`로 만든 프로젝트에서 찾은 것.
pub(super) fn found(files: &[(&str, &str)]) -> UseList {
    found_with(files, &[])
}

/// `files`로 만든 프로젝트에서, `states`가 나오는 곳까지 찾은 것.
pub(super) fn found_with(files: &[(&str, &str)], states: &[&str]) -> UseList {
    let project = project(files);
    uses(&ProjectFiles::scan(project.path(), "boundary-check.toml").unwrap(), &names(states))
}

fn project(files: &[(&str, &str)]) -> SampleProject {
    let has_manifest = files.iter().any(|(file, _)| file.ends_with("Cargo.toml"));
    let manifest = if has_manifest { &[][..] } else { &[MANIFEST] };
    SampleProject::new(&[manifest, files].concat())
}

fn names(states: &[&str]) -> BTreeSet<String> {
    states.iter().map(ToString::to_string).collect()
}

/// `user`가 쓰는 것을 `줄 파일 이름`으로 줄인 것. 숨긴 이름에는 `(hidden)`을, 테스트가 쓰는 것에는 `(test)`를, 테스트가 테스트의
/// 것을 쓰면 `(test of test)`를 붙이고, 통째로 쓰면 이름을 적지 않는다.
pub(super) fn used_by(list: &UseList, user: &str) -> Vec<String> {
    let own = list.uses.iter().filter(|one| one.user.to_string() == user);
    own.map(|one| {
        let name = one
            .item
            .as_ref()
            .map_or_else(String::new, |item| format!(" {}{}", item.name, if item.hidden { " (hidden)" } else { "" }));
        let tests = match (one.user_is_test, one.used_is_test) {
            (false, false) => "",
            (true, false) => " (test)",
            (true, true) => " (test of test)",
            (false, true) => " (code of test)",
        };
        format!("{} {}{name}{tests}", one.line, one.used)
    })
    .collect()
}

/// `user`가 쓰는 라이브러리의 이름.
pub(super) fn libraries_of(list: &UseList, user: &str) -> Vec<String> {
    list.libraries.iter().filter(|one| one.user.to_string() == user).map(|one| one.library.clone()).collect()
}

/// `file`이 드러내는 타입을 `줄 드러내는 이름 -> 정의된 곳`으로 줄인 것.
pub(super) fn exposed_by(list: &UseList, file: &str) -> Vec<String> {
    let own = list.exposed_types.iter().filter(|one| one.file.to_string() == file);
    own.map(|one| {
        let defined = match &one.defined {
            TypeSource::File { path, hidden } => format!("{path}{}", if *hidden { " (hidden)" } else { "" }),
            TypeSource::Library(library) => format!("library {library}"),
            TypeSource::LibraryValue(library) => format!("library value {library}"),
            TypeSource::Untyped => "untyped".to_owned(),
            TypeSource::NotWritten => "not written".to_owned(),
        };
        format!("{} {} -> {defined}", one.line, one.name)
    })
    .collect()
}

/// 알아내지 못한 곳을 `파일:줄 까닭`으로 줄인 것.
pub(super) fn unresolved(list: &UseList) -> Vec<String> {
    let line = |line: Option<NonZeroU32>| line.map_or_else(String::new, |line| format!(":{line}"));
    list.unresolved.iter().map(|one| format!("{}{} {}", one.file, line(one.line), one.reason)).collect()
}
