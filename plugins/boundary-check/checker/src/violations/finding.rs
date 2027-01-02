//! 검사에서 찾은 것 하나와, 그것을 알리는 글로 바꾸지 못한 까닭.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::project_files::project_path::ProjectPath;

/// 찾은 것을 어떻게 다뤄야 하는지. 먼저 볼 것부터 적는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    /// 규칙에 어긋난 것이 확실해 고쳐야 한다.
    Violation,
    /// 규칙에 맞는지 도구가 정할 수 없어, 규칙 문서를 보고 판단해야 한다.
    Unjudged,
    /// 어긋난 것은 아니지만 살펴볼 것이다.
    Notice,
}

/// 찾은 것 하나.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Finding {
    /// 어떻게 다뤄야 하는지.
    pub kind: FindingKind,
    /// 찾은 파일.
    pub file: ProjectPath,
    /// 찾은 줄. 파일 전체에 관한 것이면 없다.
    pub line: Option<u32>,
    /// 한 번에 묶어 알리는 것이 나오는 모든 곳. 줄의 차례로 담고, `line` 하나뿐이면 비어 있다.
    #[serde(skip)]
    pub places: Vec<Place>,
    /// 무엇을 찾았는지 나타내는 이름.
    pub code: String,
    /// 규칙 문서의 절.
    pub rule: String,
    /// 무엇이 왜 어긋났는지.
    pub message: String,
    /// 어떻게 푸는지.
    pub fix: String,
}

/// 한 번에 묶어 알리는 것이 나오는 곳 하나.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// 그 줄.
    pub line: u32,
    /// 그 줄에서 쓰거나 이름을 적은 것.
    pub thing: String,
}

/// 글을 만들지 못한 까닭. 테스트가 모든 종류를 확인하므로, 나온다면 이 프로그램의 버그다.
#[derive(Debug)]
pub enum MessageError {
    /// `messages.json`이나 문제를 JSON으로 다루지 못했다.
    Json(serde_json::Error),
    /// 문제의 종류에 맞는 글이 없다.
    TemplateMissing(String),
    /// 글이 가리키는 값을 문제가 담고 있지 않다.
    ValueMissing {
        /// 문제의 종류.
        code: String,
        /// 글에 적힌 이름.
        name: String,
    },
}

impl fmt::Display for MessageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(error) => write!(formatter, "messages.json: {error}"),
            Self::TemplateMissing(code) => write!(formatter, "messages.json has no text for `{code}`"),
            Self::ValueMissing { code, name } => {
                write!(formatter, "messages.json uses {{{name}}}, which `{code}` does not have")
            }
        }
    }
}

impl std::error::Error for MessageError {}

impl From<serde_json::Error> for MessageError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}
