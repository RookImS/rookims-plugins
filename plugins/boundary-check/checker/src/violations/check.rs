//! 선언과 실제 사용에서 규칙에 어긋난 곳을 모두 찾는다.

use std::num::NonZeroU32;

use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::declaration_problem::DeclarationProblem;
use crate::declared_structure::declarations::Declarations;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::comparison::{Found, new_findings};
use crate::violations::finding::{Finding, MessageError};
use crate::violations::judgement::library_uses::PrivateLibraries;
use crate::violations::judgement::listed_violations::ListedViolations;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};
use crate::violations::judgement::{exposed_types, file_uses, library_uses, list_coverage, listed_cycles, states};
use crate::violations::message_templates::Templates;

/// 어긋난 곳을 모두 찾는다. 막을 것, 판정하지 못한 것, 알릴 것의 차례로, 그 안에서는 파일과 줄의 차례로 돌려준다. `uses`가
/// 없으면 선언만 본다.
///
/// 읽을 수 없는 선언 파일이 있으면 선언의 문제만 돌려준다. 거기에 적힌 것을 모르는 채로 사용을 판정하면, 그 파일만 고치면
/// 없어질 것까지 어긋난 것으로 나오기 때문이다.
///
/// # Errors
/// 알리는 글을 만들지 못하면 까닭을 돌려준다.
pub fn check(
    files: &ProjectFiles,
    declarations: &Declarations,
    uses: Option<&UseList>,
) -> Result<Vec<Finding>, MessageError> {
    let mut found = declaration_findings(&declarations.problems)?;
    if declarations.unreadable().next().is_none() {
        let templates = Templates::load()?;
        let Declarations { settings, structure, .. } = declarations;
        let mut problems = listed_cycles::problems(uses, files, settings, structure);
        if let Some(uses) = uses {
            problems.extend(use_problems(files, declarations, uses, &templates)?);
        }
        for one in problems {
            let finding = templates.finding(one.file, one.line, &one.problem)?;
            found.push(Finding { places: one.places, ..finding });
        }
    }
    found.sort();
    Ok(found)
}

/// 한 시점의 프로젝트.
#[derive(Clone, Copy)]
pub struct Snapshot<'a> {
    /// 그 시점의 파일.
    pub files: &'a ProjectFiles,
    /// 그 시점의 선언.
    pub declarations: &'a Declarations,
    /// 그 시점의 코드가 쓰는 것. 없으면 선언만 본다.
    pub uses: Option<&'a UseList>,
}

impl<'a> Snapshot<'a> {
    fn found(self, findings: Vec<Finding>) -> Found<'a> {
        Found { findings, files: self.files, structure: &self.declarations.structure, uses: self.uses }
    }
}

/// `now`의 검사 결과 `found` 가운데 `before`에는 없던 것을 `check`와 같은 차례로 돌려준다. `before`의 선언에 읽을 수 없는 파일이
/// 있으면, 전부터 있던 위반을 다 알 수 없으므로 아무것도 빼지 않는다.
///
/// # Errors
/// 메시지를 만들지 못하면 까닭을 돌려준다.
pub fn new_since(found: Vec<Finding>, now: Snapshot<'_>, before: Snapshot<'_>) -> Result<Vec<Finding>, MessageError> {
    if before.declarations.unreadable().next().is_some() {
        return Ok(found);
    }
    let known = check(before.files, before.declarations, before.uses)?;
    let mut new = new_findings(now.found(found), before.found(known));
    new.sort(); // 새로 생긴 곳을 가리키도록 줄을 바꾼 결과가 있다
    Ok(new)
}

/// 선언에서 찾은 문제만 알리는 글로 바꾼다. 검사 설정을 읽지 못해 검사를 시작할 수 없을 때도 쓴다.
///
/// # Errors
/// 알리는 글을 만들지 못하면 까닭을 돌려준다.
pub fn declaration_findings(problems: &[DeclarationProblem]) -> Result<Vec<Finding>, MessageError> {
    let templates = Templates::load()?;
    problems.iter().map(|problem| templates.finding(problem.file.clone(), None, &problem.kind)).collect()
}

/// 찾은 것의 `code`로 쓰는 이름에 `code`가 있는지.
///
/// # Errors
/// 알리는 글을 읽지 못하면 까닭을 돌려준다.
pub fn is_finding_code(code: &str) -> Result<bool, MessageError> {
    Ok(Templates::load()?.codes().any(|known| known == code))
}

/// 실제 사용에서 찾은 문제. 목록에 적어 둔 위반은 뺀다.
fn use_problems(
    files: &ProjectFiles,
    declarations: &Declarations,
    uses: &UseList,
    templates: &Templates,
) -> Result<Vec<FoundUse>, MessageError> {
    let Declarations { settings, structure, .. } = declarations;
    let private = PrivateLibraries::new(structure);
    let mut listed = ListedViolations::new(&settings.violations);
    let mut found = Vec::new();
    for (used, problem) in file_uses::problems(&uses.uses, settings, structure) {
        if !listed.covers_file(&problem.file, &used) {
            found.push(problem);
        }
    }
    for (used, problem) in file_uses::problems(&file_uses::if_loaded(uses), settings, structure) {
        if !listed.covers_file(&problem.file, &used) {
            found.push(only_if_loaded(problem, &used, templates)?);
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
        places: Vec::new(),
        problem: UseProblem::Unresolved { reason: one.reason.clone() },
    }));
    found.extend(list_coverage::problems(uses, files, settings, structure));
    found.extend(listed.gone(uses, files));
    found.extend(private.unused(uses, structure));
    Ok(found)
}

/// 글로 이름만 적은 파일 `named`를 쓰는 것으로 치고 찾은 문제를, 그 글로 파일을 불러올 때만 문제가 된다고 알리는 것으로 바꾼다.
fn only_if_loaded(found: FoundUse, named: &ProjectPath, templates: &Templates) -> Result<FoundUse, MessageError> {
    let Finding { rule, message, fix, .. } = templates.finding(found.file.clone(), found.line, &found.problem)?;
    let problem = UseProblem::NamedFileNotUsable { named: named.to_string(), rule, problem: message, fix };
    Ok(FoundUse { problem, ..found })
}
