//! 코드가 실제로 쓰는 것의 목록. 경로는 모두 심볼릭 링크를 풀어, 프로젝트 디렉터리를 기준으로 적는다.
//! 언어마다 코드에서 무엇을 뽑아야 하는지는 `docs/languages/README.ko.md`에 있다.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::project_files::project_path::ProjectPath;

/// 코드를 읽어 찾은 것. 읽은 파일에서 찾지 못한 것이 있으면 `unresolved`에 적으므로, 적히지 않은 것은 쓰지 않는 것이다.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseList {
    /// 목록의 형식.
    pub version: FormatVersion,
    /// 읽은 코드 파일.
    pub read_files: BTreeSet<ProjectPath>,
    /// 다른 파일을 쓰는 곳.
    pub uses: Vec<FileUse>,
    /// 외부 라이브러리를 쓰는 곳.
    pub libraries: Vec<LibraryUse>,
    /// 파일이 밖에 드러내는 타입.
    pub exposed_types: Vec<ExposedType>,
    /// 무엇을 쓰는지 코드만 읽어서는 알 수 없는 곳.
    pub unresolved: Vec<Unresolved>,
}

/// 한 파일이 다른 파일의 것을 쓰는 곳.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileUse {
    /// 쓰는 파일.
    pub user: ProjectPath,
    /// 쓰는 파일의 줄. 첫 줄이 1이다.
    pub line: u32,
    /// 쓰이는 함수나 타입의 이름. 경로로 열 때처럼 파일을 통째로 쓰면 없다.
    pub name: Option<String>,
    /// 그 이름이 정의된 파일. 이름을 다시 내보내는 파일을 거쳤으면, 거친 파일이 아니라 정의한 파일이다.
    pub used: ProjectPath,
    /// 언어의 관례로 숨긴 이름인지(예: 밑줄로 시작하는 Python 함수).
    pub hidden: bool,
}

/// 외부 라이브러리를 쓰는 곳.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryUse {
    /// 쓰는 파일.
    pub user: ProjectPath,
    /// 쓰는 파일의 줄.
    pub line: u32,
    /// 라이브러리의 이름.
    pub library: String,
}

/// 파일의 함수나 타입에 드러나는 타입 하나. 인자, 반환값, 필드, 상속한 타입, 직접 내는 예외가 해당한다(규칙 3.4절).
/// 언어의 관례로 숨긴 함수나 타입에 드러나는 것은 넣지 않는다. 공개 파일에 있어도 공개한 것이 아니다(규칙 2.1절).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExposedType {
    /// 드러내는 파일.
    pub file: ProjectPath,
    /// 드러내는 파일의 줄.
    pub line: u32,
    /// 드러내는 함수나 타입의 이름.
    pub name: String,
    /// 드러난 타입이 정의된 곳.
    pub defined: TypeSource,
    /// 드러난 타입이 언어의 관례로 숨긴 타입인지(예: 밑줄로 시작하는 Python 클래스).
    pub hidden: bool,
    /// 함수의 형태에는 나오지 않고, 함수 안에서 직접 내는 예외인지.
    pub raised: bool,
}

/// 타입이 정의된 곳.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypeSource {
    /// 프로젝트의 파일.
    File(ProjectPath),
    /// 외부 라이브러리.
    Library(String),
    /// `any`나 구조를 정하지 않은 `dict`처럼, 어느 타입인지 적지 않았다.
    Untyped,
}

/// 무엇을 쓰는지 알 수 없는 곳.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    /// 쓰는 파일.
    pub file: ProjectPath,
    /// 쓰는 파일의 줄.
    pub line: u32,
    /// 알 수 없는 까닭. 사용자에게 그대로 보여 주므로 영어로 쓴다.
    pub reason: String,
}

/// 이 코드가 읽고 쓰는 목록의 형식. 다른 번호로 적힌 목록은 읽지 않는다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct FormatVersion;

impl FormatVersion {
    /// 형식을 바꾸면 올리는 번호.
    const NUMBER: u32 = 1;
}

impl TryFrom<u32> for FormatVersion {
    type Error = String;

    fn try_from(number: u32) -> Result<Self, String> {
        if number == Self::NUMBER {
            Ok(Self)
        } else {
            Err(format!("version {number} is not supported; expected {}", Self::NUMBER))
        }
    }
}

impl From<FormatVersion> for u32 {
    fn from(_: FormatVersion) -> Self {
        FormatVersion::NUMBER
    }
}

impl UseList {
    /// JSON으로 적힌 목록을 읽는다.
    ///
    /// # Errors
    /// 형식이 다르거나, 프로젝트의 경로로 쓸 수 없는 글이 있으면 까닭을 돌려준다.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// 목록을 JSON으로 적는다.
    ///
    /// # Errors
    /// JSON으로 적지 못하면 까닭을 돌려준다.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
