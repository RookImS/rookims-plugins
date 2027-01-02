//! 공개 파일에 드러나는 타입을, 그 파일을 쓰는 쪽도 쓸 수 있는지 판정한다(규칙 3.4절).

use std::collections::BTreeSet;

use crate::actual_uses::use_list::uses::{ExposedType, FileUse, TypeSource, UseList};
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::settings::Settings;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::library_uses::PrivateLibraries;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 규칙에 맞지 않는 것과, 그때 드러난 타입이 정의된 곳.
pub(in crate::violations) fn problems<'a>(
    uses: &'a UseList,
    settings: &Settings,
    structure: &Structure,
    private: &PrivateLibraries<'_>,
) -> Vec<(&'a TypeSource, FoundUse)> {
    // 테스트와 실험용 코드에는 3.4절을 적용하지 않는다. 직접 고치지 않는 코드는 무엇을 쓰고 밖에 무엇을 드러내는지 본다(규칙 3.7절).
    let judged = |file: &ProjectPath| !settings.is_experiment(file) && !settings.is_test(file);
    let used_now: Vec<&FileUse> = uses.uses.iter().filter(|one| judged(&one.user) && !one.user_is_test).collect();
    uses.exposed_types
        .iter()
        .filter(|exposed| structure.is_published(&exposed.file) && judged(&exposed.file))
        .filter_map(|exposed| {
            let users = boundaries_receiving(exposed, &used_now, structure);
            // 프로젝트 안에서 아무도 쓰지 않는 진입점이면, 드러난 타입을 받는 경계가 없다.
            if users.is_empty() && structure.is_entry_point(&exposed.file) {
                return None;
            }
            let problem = problem(exposed, &users, structure, private)?;
            let found =
                FoundUse { file: exposed.file.clone(), line: Some(exposed.line.get()), places: Vec::new(), problem };
            Some((&exposed.defined, found))
        })
        .collect()
}

/// `exposed`의 타입을 받는 경계. 그 파일을 쓰는 경계이고, 쓰면 안 되는데 쓰는 경계는 그 사용을 따로 알리므로 넣지 않는다. 파일을 연
/// 경계(공개했거나 재공개한 경계)의 바로 상위는 언제든 쓸 수 있으므로, 지금 쓰지 않아도 넣는다.
///
/// 진입점은 밖에서 부르는 것이라, 그 타입을 드러내는 것을 지금 쓰는 경계만 본다. 시작 코드가 등록하려고 `router`만 가져다 쓰면, 요청을
/// 처리하는 함수와 주고받는 타입은 받지 않는다.
fn boundaries_receiving<'a>(
    exposed: &'a ExposedType,
    uses: &[&'a FileUse],
    structure: &'a Structure,
) -> BTreeSet<&'a ProjectPath> {
    let file = &exposed.file;
    let Some(owner) = structure.owner(file) else { return BTreeSet::new() };
    let is_entry_point = structure.is_entry_point(file);
    let users = uses.iter().filter(|one| one.used == *file && (!is_entry_point || receives(one, exposed)));
    let now = users.filter_map(|one| structure.owner(&one.user)).filter(|user| structure.refusal(user, file).is_none());
    let above = structure.opened_by(file).filter_map(|opened| structure.parent(opened));
    let always = above.filter(|_| !is_entry_point);
    now.chain(always).filter(|boundary| *boundary != owner).collect()
}

/// `one`이 쓰는 것이, `exposed`의 타입을 드러내는 것이거나 그것을 담은 타입인지. 파일을 통째로 쓰면 모두 쓰는 것으로 본다.
fn receives(one: &FileUse, exposed: &ExposedType) -> bool {
    let continues = |rest: &str| rest.starts_with(|next: char| next.is_alphanumeric() || next == '_');
    one.item.as_ref().is_none_or(|item| exposed.name.strip_prefix(&item.name).is_some_and(|rest| !continues(rest)))
}

fn problem(
    exposed: &ExposedType,
    users: &BTreeSet<&ProjectPath>,
    structure: &Structure,
    private: &PrivateLibraries<'_>,
) -> Option<UseProblem> {
    match &exposed.defined {
        TypeSource::Untyped => Some(UseProblem::UntypedExposed { name: exposed.name.clone() }),
        TypeSource::NotWritten => Some(UseProblem::TypeNotWritten { name: exposed.name.clone() }),
        TypeSource::Library(library) | TypeSource::LibraryValue(library) => {
            library_type_problem(exposed, library, private.owner(library)?, users, structure)
        }
        TypeSource::File { path, hidden } => file_type_problem(exposed, path, *hidden, users, structure),
    }
}

fn library_type_problem(
    exposed: &ExposedType,
    library: &str,
    owner: &ProjectPath,
    users: &BTreeSet<&ProjectPath>,
    structure: &Structure,
) -> Option<UseProblem> {
    // 맡은 경계가 연 파일은 그 밖에서도 쓴다. 최상위 경계이면 쓰는 쪽이 프로젝트 밖에 있어 `users`에 나오지 않는다.
    let opened = structure.exposes(owner, &exposed.file) && !structure.is_entry_point(&exposed.file);
    if !opened && users.iter().all(|user| owner.contains(user)) {
        return None;
    }
    let (name, library, owner) = (exposed.name.clone(), library.to_owned(), owner.to_string());
    Some(if exposed.raised {
        UseProblem::RaisedTypeNotUsable { name, what: format!("a type of `{library}`, a private library of `{owner}`") }
    } else if matches!(exposed.defined, TypeSource::LibraryValue(_)) {
        UseProblem::PrivateLibraryValueExposed { name, library, owner }
    } else {
        UseProblem::PrivateLibraryExposed { name, library, owner }
    })
}

fn file_type_problem(
    exposed: &ExposedType,
    defined_in: &ProjectPath,
    hidden: bool,
    users: &BTreeSet<&ProjectPath>,
    structure: &Structure,
) -> Option<UseProblem> {
    let name = exposed.name.clone();
    let Some(owner) = structure.owner(defined_in) else {
        let thing = format!("a type defined in `{defined_in}`, shown by `{name}`");
        return (!users.is_empty()).then(|| UseProblem::OwnerUnknown { thing, unowned: defined_in.to_string() });
    };
    let refused = |user: &ProjectPath| structure.refusal(user, defined_in).is_some();
    // 숨긴 타입은 공개 파일에 있어도 그 경계 밖에서 쓰지 않는다(규칙 3.1절). 파일부터 쓸 수 없으면 그것만 알린다.
    let only_hidden = hidden && !users.iter().any(|user| refused(user));
    let unable = users.iter().filter(|user| if only_hidden { **user != owner } else { refused(user) });
    let unable: Vec<String> = unable.map(|user| format!("`{user}`")).collect();
    if unable.is_empty() {
        return None;
    }
    let (defined_in, users) = (defined_in.to_string(), unable.join(", "));
    Some(match (exposed.raised, only_hidden) {
        (true, true) => UseProblem::RaisedTypeNotUsable { name, what: format!("a type that `{defined_in}` hides") },
        (true, false) => UseProblem::RaisedTypeNotUsable { name, what: format!("a type defined in `{defined_in}`") },
        (false, true) => UseProblem::HiddenTypeExposed { name, defined_in, users },
        (false, false) => UseProblem::TypeNotUsable { name, defined_in, users },
    })
}
