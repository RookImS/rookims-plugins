//! 선언과 실제 사용에서 규칙에 어긋난 곳을 모두 찾는다.

use std::num::NonZeroU32;

use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declaration_problem::DeclarationProblem;
use crate::declared_structure::declarations::Declarations;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::{Finding, MessageError};
use crate::violations::judgement::library_uses::PrivateLibraries;
use crate::violations::judgement::listed_violations::ListedViolations;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};
use crate::violations::judgement::{exposed_types, file_uses, library_uses, list_coverage, states};
use crate::violations::message_templates::Templates;

/// 코드가 실제로 쓰는 것을 어떻게 볼지.
#[derive(Clone, Copy, Debug)]
pub enum CheckedUses<'a> {
    /// 이 목록에 있는 것을 판정한다.
    Listed(&'a UseList),
    /// 선언만 보기로 했다.
    NotAsked,
    /// 목록이 없어 판정하지 못한다. 판정하지 못했다고 알린다.
    Missing,
}

/// 어긋난 곳을 모두 찾는다. 막을 것, 판정하지 못한 것, 알릴 것의 차례로, 그 안에서는 파일과 줄의 차례로 돌려준다.
///
/// 읽을 수 없는 선언 파일이 있으면 선언의 문제만 돌려준다. 거기에 적힌 것을 모르는 채로 사용을 판정하면, 그 파일만 고치면
/// 없어질 것까지 어긋난 것으로 나오기 때문이다.
///
/// # Errors
/// 알리는 글을 만들지 못하면 까닭을 돌려준다.
pub fn check(
    files: &ProjectFiles,
    declarations: &Declarations,
    uses: CheckedUses<'_>,
) -> Result<Vec<Finding>, MessageError> {
    let mut found = declaration_findings(&declarations.problems)?;
    if declarations.unreadable().next().is_none() {
        let problems = match uses {
            CheckedUses::Listed(uses) => use_problems(files, declarations, uses),
            CheckedUses::NotAsked => Vec::new(),
            CheckedUses::Missing => {
                let file = ProjectPath::project().file(SETTINGS_FILE);
                vec![FoundUse { file, line: None, problem: UseProblem::UsesNotChecked {} }]
            }
        };
        let templates = Templates::load()?;
        for one in problems {
            found.push(templates.finding(one.file, one.line, &one.problem)?);
        }
    }
    found.sort();
    Ok(found)
}

/// 선언에서 찾은 문제만 알리는 글로 바꾼다. 검사 설정을 읽지 못해 검사를 시작할 수 없을 때도 쓴다.
///
/// # Errors
/// 알리는 글을 만들지 못하면 까닭을 돌려준다.
pub fn declaration_findings(problems: &[DeclarationProblem]) -> Result<Vec<Finding>, MessageError> {
    let templates = Templates::load()?;
    problems.iter().map(|problem| templates.finding(problem.file.clone(), None, &problem.kind)).collect()
}

/// 실제 사용에서 찾은 문제. 목록에 적어 둔 위반은 뺀다.
fn use_problems(files: &ProjectFiles, declarations: &Declarations, uses: &UseList) -> Vec<FoundUse> {
    let Declarations { settings, structure, .. } = declarations;
    let private = PrivateLibraries::new(structure);
    let mut listed = ListedViolations::new(&settings.violations);
    let mut found = Vec::new();
    for (used, problem) in file_uses::problems(&uses.uses, settings, structure) {
        if !listed.covers_file(&problem.file, &used) {
            found.push(problem);
        }
    }
    for (library, problem) in library_uses::problems(&uses.libraries, settings, structure, &private) {
        if !listed.covers_library(&problem.file, &library) {
            found.push(problem);
        }
    }
    for (defined, problem) in exposed_types::problems(uses, settings, structure, &private) {
        if !listed.covers_type(&problem.file, defined) {
            found.push(problem);
        }
    }
    found.extend(states::problems(uses, settings, structure));
    let unresolved = uses.unresolved.iter().filter(|one| !settings.is_experiment(&one.file));
    found.extend(unresolved.map(|one| FoundUse {
        file: one.file.clone(),
        line: one.line.map(NonZeroU32::get),
        problem: UseProblem::Unresolved { reason: one.reason.clone() },
    }));
    found.extend(list_coverage::problems(uses, files, settings, structure));
    found.extend(listed.gone(uses, files));
    found.extend(private.unused(uses, structure));
    found
}
