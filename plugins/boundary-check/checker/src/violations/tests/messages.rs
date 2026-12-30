//! 문제의 종류마다 알리는 글이 있고, 글이 가리키는 값을 그 문제가 담고 있는지 본다.

use std::collections::BTreeSet;

use serde::Serialize;
use strum::IntoEnumIterator as _;

use crate::declared_structure::declaration_files::interface::INTERFACE_FILE;
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declaration_problem::ProblemKind;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::UseProblem;
use crate::violations::message_templates::Templates;

/// 값이 모두 빈 문제로 글을 만들어 보고, 그 문제의 코드를 돌려준다.
fn code_of(problem: &impl Serialize) -> String {
    let finding = Templates::load().unwrap().finding(ProjectPath::project(), None, problem).unwrap();
    assert!(!finding.message.contains('{') && !finding.fix.contains('{'), "{finding:?}");
    finding.code
}

#[test]
fn every_kind_of_problem_has_text_and_no_text_is_left_over() {
    let from_declarations = ProblemKind::iter().map(|problem| code_of(&problem));
    let used: BTreeSet<String> = from_declarations.chain(UseProblem::iter().map(|problem| code_of(&problem))).collect();
    let written: BTreeSet<String> = Templates::load().unwrap().codes().cloned().collect();
    assert_eq!(used, written);
}

#[test]
fn a_problem_in_the_settings_points_to_the_section_about_the_settings() {
    let problem = ProblemKind::KeyMissing { key: "top".to_owned() };
    let rule_at = |file: &'static str| {
        let file = ProjectPath::project().file(file);
        Templates::load().unwrap().finding(file, None, &problem).unwrap().rule
    };
    assert_eq!([rule_at(INTERFACE_FILE), rule_at(SETTINGS_FILE)], ["2.2", "2.4"]);
}

#[test]
fn braces_inside_a_value_stay_as_they_are() {
    let problem = UseProblem::NotPublished { thing: "`{owner}.py`".to_owned(), owner: "app/order".to_owned() };
    let finding = Templates::load().unwrap().finding(ProjectPath::project(), Some(3), &problem).unwrap();
    assert_eq!(finding.message, "Uses `{owner}.py`, a private file of `app/order`.");
    assert_eq!(finding.line, Some(3));
}
