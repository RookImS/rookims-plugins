//! 구조 기록. 프로젝트 전체에서 한 경계만 맡아야 하는 역할, 상태, 전용 라이브러리를 한 파일에 모은다(규칙 2.3절).

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::project_files::files::{FileError, ProjectFiles};
use crate::project_files::project_path::ProjectPath;

/// 구조 기록의 이름. 최상위 경계의 디렉터리에 둔다.
const RECORD_FILE: &str = "_structure.toml";

const HEADER: &str = "\
# Generated from the interface files by `boundary-check record --write`. Do not edit by hand.
# Boundaries are written as paths from the project directory.
";

/// 역할은 `경계 = 역할`로, 나머지는 `이름 = 맡은 경계`로 적는다.
#[derive(Default, Serialize)]
struct Record {
    roles: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    owned_state: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    private_libraries: BTreeMap<String, String>,
}

/// 구조 기록을 TOML로 적지 못한 까닭.
#[derive(Debug)]
pub struct RecordError(String);

impl fmt::Display for RecordError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "the structure record cannot be written as TOML: {}", self.0)
    }
}

impl std::error::Error for RecordError {}

/// 구조 기록을 두는 자리.
#[must_use]
pub fn path(structure: &Structure) -> ProjectPath {
    structure.top().file(RECORD_FILE)
}

/// 인터페이스 파일에서 구조 기록의 글을 만든다. 두 경계가 맡는다고 적은 것은 앞의 경계로 적는다.
///
/// # Errors
/// TOML로 적을 수 없는 이름이 있으면 까닭을 돌려준다.
pub fn render(structure: &Structure) -> Result<String, RecordError> {
    let mut record = Record::default();
    for (boundary, interface) in structure.boundaries() {
        if !interface.role.is_empty() {
            record.roles.insert(boundary.to_string(), interface.role.clone());
        }
        for (names, owners) in [
            (&interface.owned_state, &mut record.owned_state),
            (&interface.private_libraries, &mut record.private_libraries),
        ] {
            for name in names.keys() {
                owners.entry(name.clone()).or_insert_with(|| boundary.to_string());
            }
        }
    }
    let text = toml::to_string(&record).map_err(|error| RecordError(error.to_string()))?;
    Ok(format!("{HEADER}\n{text}"))
}

/// 저장해 둔 구조 기록이 없거나 인터페이스 파일과 맞지 않으면 알린다.
pub(in crate::declared_structure) fn problem(
    files: &ProjectFiles,
    structure: &Structure,
) -> Result<Option<DeclarationProblem>, FileError> {
    let file = path(structure);
    if !files.has_file(&file) {
        return Ok(Some(DeclarationProblem { file, kind: ProblemKind::RecordMissing {} }));
    }
    // git의 설정에 따라 줄바꿈이 바뀌어 저장될 수 있으므로 줄바꿈의 차이는 보지 않는다.
    let saved = files.read_text(&file)?.replace("\r\n", "\n");
    let same = render(structure).is_ok_and(|text| text == saved);
    Ok((!same).then_some(DeclarationProblem { file, kind: ProblemKind::RecordStale {} }))
}
