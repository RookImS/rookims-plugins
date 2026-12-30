//! 프로젝트의 선언을 모두 읽고, 서로 맞는지까지 본 결과.

use std::collections::BTreeMap;
use std::fmt;

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::consistency;
use crate::declared_structure::declaration_files::interface::{INTERFACE_FILE, Interface};
use crate::declared_structure::declaration_files::settings::{SETTINGS_FILE, Settings};
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::{FileError, ProjectFiles};
use crate::project_files::project_path::ProjectPath;

/// 검사 설정과 모든 인터페이스 파일에서 읽은 것.
#[derive(Debug)]
pub struct Declarations {
    /// 검사 설정.
    pub settings: Settings,
    /// 인터페이스 파일에 적힌 구조. 형식이 틀린 항목은 빠져 있다.
    pub structure: Structure,
    /// 선언에서 찾은 문제.
    pub problems: Vec<DeclarationProblem>,
}

/// 선언을 읽지 못해 아무것도 검사할 수 없는 까닭.
#[derive(Debug)]
pub enum DeclarationError {
    /// 선언 파일을 디스크에서 읽지 못했다.
    File(FileError),
    /// 검사 설정에서 최상위 경계를 알아내지 못했다.
    Settings(Vec<DeclarationProblem>),
}

impl fmt::Display for DeclarationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(error) => write!(formatter, "{error}"),
            Self::Settings(problems) => write!(formatter, "{SETTINGS_FILE}: {} problems", problems.len()),
        }
    }
}

impl std::error::Error for DeclarationError {}

impl Declarations {
    /// `files`에 있는 선언을 모두 읽는다.
    ///
    /// # Errors
    /// 선언 파일을 읽지 못했거나, 검사 설정에서 최상위 경계를 알 수 없으면 알린다.
    pub fn read(files: &ProjectFiles) -> Result<Self, DeclarationError> {
        let settings_file = ProjectPath::project().file(SETTINGS_FILE);
        let at_settings = |kinds: Vec<ProblemKind>| -> Vec<DeclarationProblem> {
            kinds.into_iter().map(|kind| DeclarationProblem { file: settings_file.clone(), kind }).collect()
        };
        let text = files.read_text(&settings_file).map_err(DeclarationError::File)?;
        let (settings, kinds) =
            Settings::parse(&text).map_err(|kinds| DeclarationError::Settings(at_settings(kinds)))?;
        let mut problems = at_settings(kinds);
        let interfaces = read_interfaces(files, &settings, &mut problems)?;
        let structure = Structure::new(settings.top.clone(), interfaces, settings.belongs_to.clone());
        let unread: Vec<ProjectPath> = unreadable(&problems).filter_map(|problem| problem.file.parent()).collect();
        problems.extend(consistency::problems(files, &settings, &structure, &unread));
        // 읽지 못한 인터페이스 파일이 있으면 기록과 다를 수밖에 없으므로, 그 파일을 고친 뒤에 비교한다.
        if unreadable(&problems).next().is_none() {
            problems.extend(structure_record::problem(files, &structure).map_err(DeclarationError::File)?);
        }
        Ok(Self { settings, structure, problems })
    }

    /// TOML로 읽을 수 없는 인터페이스 파일의 문제. 하나라도 있으면 `structure`는 실제 구조의 일부일 뿐이다.
    pub fn unreadable(&self) -> impl Iterator<Item = &DeclarationProblem> {
        unreadable(&self.problems)
    }
}

fn unreadable(problems: &[DeclarationProblem]) -> impl Iterator<Item = &DeclarationProblem> {
    problems.iter().filter(|problem| matches!(problem.kind, ProblemKind::TomlInvalid { .. }))
}

/// 최상위 경계와 그 아래의 인터페이스 파일을 읽어 디렉터리마다 담는다. 실험용 코드의 안에 있는 것은 읽지 않는다(규칙 3.7절).
/// 읽을 수 없는 인터페이스 파일이 있는 디렉터리도 경계이므로, 내용이 빈 것으로 담는다.
fn read_interfaces(
    files: &ProjectFiles,
    settings: &Settings,
    problems: &mut Vec<DeclarationProblem>,
) -> Result<BTreeMap<ProjectPath, Interface>, DeclarationError> {
    let mut found = BTreeMap::new();
    for file in files.iter().filter(|file| file.file_name() == INTERFACE_FILE) {
        let Some(directory) = file.parent().filter(|directory| settings.top.contains(directory)) else { continue };
        if settings.is_experiment(file) {
            continue;
        }
        let text = files.read_text(file).map_err(DeclarationError::File)?;
        let (interface, kinds) =
            Interface::parse(&directory, &text).unwrap_or_else(|kind| (Interface::default(), vec![kind]));
        problems.extend(kinds.into_iter().map(|kind| DeclarationProblem { file: file.clone(), kind }));
        found.insert(directory, interface);
    }
    Ok(found)
}
