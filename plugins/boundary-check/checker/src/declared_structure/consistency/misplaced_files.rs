//! 규칙이 닿지 않는 자리에 있거나 이름이 틀려, 적은 내용이 쓰이지 않는 선언 파일을 찾는다.

use crate::declared_structure::declaration_files::interface::{INTERFACE_FILE, Interface};
use crate::declared_structure::declaration_files::settings::{SETTINGS_FILE, Settings};
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 다른 형식으로 쓴 인터페이스 파일을 알아볼 확장자.
const OTHER_FORMATS: [&str; 3] = ["json", "yaml", "yml"];

/// 실험용 코드의 안은 보지 않으므로(규칙 3.7절), 거기에 있는 것은 알리지 않는다.
pub(super) fn problems(files: &ProjectFiles, settings: &Settings) -> Vec<DeclarationProblem> {
    let checked = |file: &ProjectPath| !settings.is_experiment(file);
    let of_other_tool = |file: &ProjectPath| files.read_text(file).is_ok_and(|text| Interface::is_other_content(&text));
    // 이름이 많이 달라도, 경계에 있는 파일의 내용이 인터페이스 파일이면 이름을 잘못 적은 것이다.
    let is_misnamed = |file: &ProjectPath| {
        file.file_name() != INTERFACE_FILE
            && file.extension() == Some("toml")
            && settings.top.contains(file)
            && files.read_text(file).is_ok_and(|text| Interface::is_content(&text))
    };
    let mut found = Vec::new();
    for file in files.iter().filter(|file| checked(file)) {
        if file.file_name() == INTERFACE_FILE && !settings.top.contains(file) {
            let kind = ProblemKind::InterfaceOutsideTop { top: settings.top.to_string() };
            found.push(DeclarationProblem { file: file.clone(), kind });
        }
        if is_wrong_interface_name(file.file_name()) && !of_other_tool(file) || is_misnamed(file) {
            let kind = ProblemKind::InterfaceNameWrong { expected: INTERFACE_FILE.to_owned() };
            found.push(DeclarationProblem { file: file.clone(), kind });
        }
    }
    let nested = files.separate_projects().filter(|directory| settings.top.contains(directory));
    for file in nested.map(|directory| directory.file(SETTINGS_FILE)).filter(checked) {
        let kind = ProblemKind::NestedSettings { top: settings.top.to_string() };
        found.push(DeclarationProblem { file, kind });
    }
    found
}

/// 인터페이스 파일로 쓰려 한 것으로 보이는 이름인지. 한 글자가 다르거나, 대소문자가 다르거나, 다른 형식의 확장자를 붙인
/// 이름이 그렇다.
fn is_wrong_interface_name(name: &str) -> bool {
    if name == INTERFACE_FILE {
        return false;
    }
    let name = name.to_lowercase();
    let (stem, _) = INTERFACE_FILE.rsplit_once('.').unwrap_or((INTERFACE_FILE, ""));
    let other_format = name.strip_prefix(stem).and_then(|rest| rest.strip_prefix('.'));
    differs_at_most_once(&name, INTERFACE_FILE) || other_format.is_some_and(|format| OTHER_FORMATS.contains(&format))
}

/// 두 글이 같거나, 한 글자를 더하거나 빼거나 바꾸면 같아지는지.
fn differs_at_most_once(left: &str, right: &str) -> bool {
    let (left, right): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
    let same_start = left.iter().zip(&right).take_while(|(one, other)| one == other).count();
    let (left, right) = (&left[same_start..], &right[same_start..]);
    let same_end = left.iter().rev().zip(right.iter().rev()).take_while(|(one, other)| one == other).count();
    left.len() - same_end <= 1 && right.len() - same_end <= 1
}
