//! 테스트에서 프로젝트를 만들어 쓰는 것을 뽑고, 비교하기 쉽게 줄이는 방법.

use crate::actual_uses::python::python_uses::uses;
use crate::actual_uses::use_list::uses::{TypeSource, UseList};
use crate::project_files::files::ProjectFiles;
use crate::project_files::tests::sample_project::SampleProject;

/// `files`로 만든 프로젝트에서 찾은 것.
pub(super) fn found(files: &[(&str, &str)]) -> UseList {
    found_with(files, &[])
}

/// `files`로 만든 프로젝트에서, `states`가 나오는 곳까지 찾은 것.
pub(super) fn found_with(files: &[(&str, &str)], states: &[&str]) -> UseList {
    let project = SampleProject::new(files);
    let states = states.iter().map(ToString::to_string).collect();
    uses(&ProjectFiles::scan(project.path(), "boundary-check.toml").unwrap(), &states)
}

/// `user`가 쓰는 것을 `줄 파일 이름`으로 줄인 것. 숨긴 이름에는 `(hidden)`을 붙이고, 통째로 쓰면 이름을 적지 않는다.
pub(super) fn used_by(list: &UseList, user: &str) -> Vec<String> {
    let own = list.uses.iter().filter(|one| one.user.to_string() == user);
    own.map(|one| match &one.item {
        Some(item) => format!("{} {} {}{}", one.line, one.used, item.name, if item.hidden { " (hidden)" } else { "" }),
        None => format!("{} {}", one.line, one.used),
    })
    .collect()
}

/// `file`에 이름이 나오는 파일을 `줄 파일`로 줄인 것. 구현 파일 안에 함께 적은 테스트에 나오면 `(test)`를 붙인다.
pub(super) fn mentioned_by(list: &UseList, file: &str) -> Vec<String> {
    let own = list.mentioned_files.iter().filter(|one| one.file.to_string() == file);
    own.map(|one| format!("{} {}{}", one.line, one.mentioned, if one.user_is_test { " (test)" } else { "" })).collect()
}

/// `user`가 쓰는 라이브러리의 이름.
pub(super) fn libraries_of(list: &UseList, user: &str) -> Vec<String> {
    list.libraries.iter().filter(|one| one.user.to_string() == user).map(|one| one.library.clone()).collect()
}

/// `file`이 드러내는 타입을 `줄 드러내는 이름 -> 정의된 곳`으로 줄인 것. 숨긴 타입에는 `(hidden)`을, 직접 내는 예외에는 `raised`를 붙인다.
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
        format!("{} {} -> {defined}{}", one.line, one.name, if one.raised { " raised" } else { "" })
    })
    .collect()
}

/// 알아내지 못한 곳을 `파일:줄 까닭`으로 줄인 것.
pub(super) fn unresolved(list: &UseList) -> Vec<String> {
    let line = |line: Option<std::num::NonZeroU32>| line.map_or_else(String::new, |line| format!(":{line}"));
    list.unresolved.iter().map(|one| format!("{}{} {}", one.file, line(one.line), one.reason)).collect()
}
