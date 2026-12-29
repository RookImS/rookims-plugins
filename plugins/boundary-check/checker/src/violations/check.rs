//! 선언에서 규칙에 어긋난 곳을 모두 찾는다.

use crate::declared_structure::declaration_problem::DeclarationProblem;
use crate::violations::finding::{Finding, MessageError};
use crate::violations::message_templates::Templates;

/// 선언에서 찾은 문제를 알리는 글로 바꾼다. 막을 것, 알릴 것의 차례로, 그 안에서는 파일의 차례로 돌려준다.
///
/// # Errors
/// 알리는 글을 만들지 못하면 까닭을 돌려준다.
pub fn declaration_findings(problems: &[DeclarationProblem]) -> Result<Vec<Finding>, MessageError> {
    let templates = Templates::load()?;
    let found = problems.iter().map(|problem| templates.finding(problem.file.clone(), None, &problem.kind));
    let mut found = found.collect::<Result<Vec<_>, _>>()?;
    found.sort();
    Ok(found)
}
