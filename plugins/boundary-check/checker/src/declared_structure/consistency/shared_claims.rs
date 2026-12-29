//! 여러 인터페이스 파일을 함께 보아야 알 수 있는 문제. 순환과, 두 경계가 함께 맡는다고 적은 것을 찾는다.

use std::collections::BTreeMap;

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::{INTERFACE_FILE, library_key};
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::project_files::project_path::ProjectPath;

pub(super) fn problems(structure: &Structure) -> Vec<DeclarationProblem> {
    let cycles = structure.cycles().into_iter().map(|(boundary, path)| {
        let path = path.iter().map(ToString::to_string).collect::<Vec<_>>().join(" -> ");
        (boundary, ProblemKind::Cycle { path })
    });
    let states = structure
        .boundaries()
        .flat_map(|(boundary, interface)| interface.owned_state.keys().map(move |name| (boundary, name, name.clone())));
    let libraries = structure.boundaries().flat_map(|(boundary, interface)| {
        interface.private_libraries.keys().map(move |name| (boundary, name, library_key(name)))
    });
    cycles
        .chain(owned_twice("owned_state", states))
        .chain(owned_twice("private_libraries", libraries))
        .map(|(boundary, kind)| DeclarationProblem { file: boundary.file(INTERFACE_FILE), kind })
        .collect()
}

/// 앞에서 다른 경계가 맡는다고 적은 것을 다시 적은 곳. `claims`는 (경계, 적은 이름, 같은 것인지 비교할 이름)이다.
fn owned_twice<'a>(
    key: &str,
    claims: impl Iterator<Item = (&'a ProjectPath, &'a String, String)>,
) -> Vec<(&'a ProjectPath, ProblemKind)> {
    let mut first: BTreeMap<String, &ProjectPath> = BTreeMap::new();
    let mut found = Vec::new();
    for (boundary, name, same) in claims {
        if let Some(other) = first.get(&same) {
            let (key, name, other) = (key.to_owned(), name.clone(), other.to_string());
            found.push((boundary, ProblemKind::OwnedTwice { key, name, other }));
        } else {
            first.insert(same, boundary);
        }
    }
    found
}
