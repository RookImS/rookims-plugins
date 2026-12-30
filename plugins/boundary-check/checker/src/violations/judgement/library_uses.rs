//! 전용 라이브러리를 맡은 경계와 그 하위에서만 쓰는지 판정한다(규칙 3.6절).

use std::collections::{BTreeMap, BTreeSet};

use crate::actual_uses::use_list::uses::{LibraryUse, UseList};
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::{INTERFACE_FILE, library_key};
use crate::declared_structure::declaration_files::settings::Settings;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 전용으로 적은 라이브러리마다, 적은 이름과 맡은 경계.
pub(in crate::violations) struct PrivateLibraries<'a>(BTreeMap<String, (&'a str, &'a ProjectPath)>);

impl<'a> PrivateLibraries<'a> {
    pub(in crate::violations) fn new(structure: &'a Structure) -> Self {
        let mut found = BTreeMap::new();
        for (boundary, interface) in structure.boundaries() {
            for name in interface.private_libraries.keys() {
                found.entry(library_key(name)).or_insert((name.as_str(), boundary));
            }
        }
        Self(found)
    }

    /// 라이브러리를 맡은 경계. 전용이 아니면 `None`.
    pub(in crate::violations) fn owner(&self, library: &str) -> Option<&'a ProjectPath> {
        self.0.get(&library_key(library)).map(|(_, boundary)| *boundary)
    }

    /// 읽은 파일이 있는 경계가 전용으로 적었는데 아무도 쓰지 않는 라이브러리. 이름을 틀리게 적었을 수 있다.
    pub(in crate::violations) fn unused(&self, uses: &UseList, structure: &Structure) -> Vec<FoundUse> {
        let used: BTreeSet<String> = uses.libraries.iter().map(|one| library_key(&one.library)).collect();
        let read = |boundary: &ProjectPath| {
            uses.read_files.iter().filter_map(|file| structure.owner(file)).any(|owner| boundary.contains(owner))
        };
        self.0
            .iter()
            .filter(|(key, (_, boundary))| !used.contains(*key) && read(boundary))
            .map(|(_, (name, boundary))| FoundUse {
                file: boundary.file(INTERFACE_FILE),
                line: None,
                problem: UseProblem::PrivateLibraryUnused { library: (*name).to_owned() },
            })
            .collect()
    }
}

/// 규칙에 맞지 않는 것과, 그때 쓰인 라이브러리. 한 파일이 같은 라이브러리를 여러 곳에서 써도 한 번만 알린다.
pub(in crate::violations) fn problems(
    uses: &[LibraryUse],
    settings: &Settings,
    structure: &Structure,
    private: &PrivateLibraries<'_>,
) -> Vec<(String, FoundUse)> {
    let mut first: BTreeMap<(&ProjectPath, String), &LibraryUse> = BTreeMap::new();
    for one in uses.iter().filter(|one| !settings.is_experiment(&one.user)) {
        let place = first.entry((&one.user, library_key(&one.library))).or_insert(one);
        if one.line < place.line {
            *place = one;
        }
    }
    first
        .into_values()
        .filter_map(|one| {
            let owner = private.owner(&one.library)?;
            let problem = match structure.owner(&one.user) {
                Some(user) if owner.contains(user) => return None,
                Some(_) => UseProblem::PrivateLibraryUsed { library: one.library.clone(), owner: owner.to_string() },
                None => UseProblem::OwnerUnknown {
                    thing: format!("the library `{}`", one.library),
                    unowned: one.user.to_string(),
                },
            };
            Some((one.library.clone(), FoundUse { file: one.user.clone(), line: Some(one.line), problem }))
        })
        .collect()
}
