//! 소유하는 상태를, 소유한 경계에 속한 코드만 직접 다루는지 살핀다(규칙 3.6절).

use std::collections::{BTreeMap, BTreeSet};

use crate::actual_uses::use_list::uses::{StateMention, UseList};
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::INTERFACE_FILE;
use crate::declared_structure::declaration_files::settings::Settings;
use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::Place;
use crate::violations::judgement::list_coverage::has_read_code;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 살펴볼 곳. 목록만 보아서는 이름이 나오는 곳이 그 상태를 정말 다루는지 알 수 없으므로 막지 않는다. 한 파일에 같은 이름이 여러
/// 번 나와도 한 번만 알린다.
pub(in crate::violations) fn problems(uses: &UseList, settings: &Settings, structure: &Structure) -> Vec<FoundUse> {
    let mut owners: BTreeMap<&str, &ProjectPath> = BTreeMap::new();
    for (boundary, interface) in structure.boundaries() {
        for state in interface.owned_state.keys() {
            owners.entry(state).or_insert(boundary);
        }
    }
    // 목록은 파일과 줄의 차례로 나오므로, 처음 나온 것이 가장 앞줄이다.
    let mut by_file: BTreeMap<(&ProjectPath, &str), Vec<&StateMention>> = BTreeMap::new();
    for one in uses.states.iter().filter(|one| !settings.is_experiment(&one.file)) {
        by_file.entry((&one.file, &one.state)).or_default().push(one);
    }
    let outside = by_file.into_values().filter_map(|mentions| {
        let one = mentions.first()?;
        let state = one.state.clone();
        let problem = match owners.get(one.state.as_str()) {
            Some(owner) if structure.owner(&one.file) == Some(*owner) => return None,
            Some(owner) => UseProblem::StateNamedElsewhere { state, owner: owner.to_string() },
            None => UseProblem::StateNotOwned { state },
        };
        let places = mentions.iter().map(|one| Place { line: one.line.get(), thing: one.state.clone() }).collect();
        Some(FoundUse { file: one.file.clone(), line: Some(one.line.get()), places, problem })
    });
    let named: BTreeSet<&str> = uses.states.iter().map(|one| one.state.as_str()).collect();
    let unnamed =
        owners.iter().filter(|(state, owner)| !named.contains(*state) && has_read_code(owner, uses, structure));
    let never = unnamed.map(|(state, owner)| FoundUse {
        file: owner.file(INTERFACE_FILE),
        line: None,
        places: Vec::new(),
        problem: UseProblem::StateNotFound { state: (*state).to_owned() },
    });
    outside.chain(never).collect()
}
