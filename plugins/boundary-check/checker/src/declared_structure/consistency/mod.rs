//! 선언이 서로 맞고 실제 파일과도 맞는지 본다. 선언 파일 하나만 읽어서는 알 수 없는 문제를 찾는다.

mod interface_entries;
mod misplaced_files;
mod settings_entries;
mod shared_claims;

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::settings::Settings;
use crate::declared_structure::declaration_problem::DeclarationProblem;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 모든 선언에서 찾은 문제. `unread`는 인터페이스 파일을 읽을 수 없는 경계다. 거기에 무엇을 적었는지 알아야 판단할 수 있는 것은
/// 알리지 않는다.
pub(super) fn problems(
    files: &ProjectFiles,
    settings: &Settings,
    structure: &Structure,
    unread: &[ProjectPath],
) -> Vec<DeclarationProblem> {
    let mut found = misplaced_files::problems(files, settings);
    found.extend(settings_entries::problems(files, settings, structure));
    found.extend(interface_entries::problems(files, structure, unread));
    found.extend(shared_claims::problems(structure));
    found
}
