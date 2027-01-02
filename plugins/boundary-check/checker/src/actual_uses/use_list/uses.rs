//! 코드가 실제로 쓰는 것의 목록. 언어마다 코드를 읽어 이 모양으로 적으면, 판정은 모든 언어가 함께 쓴다. 언어마다 코드에서
//! 무엇을 뽑아야 하는지는 `docs/languages/README.ko.md`에 있다.
//!
//! 경로는 모두 심볼릭 링크를 풀어, 프로젝트 디렉터리를 기준으로 적는다. 여러 파일이 한 단위를 이루면(예: C++의 헤더와 소스)
//! 쓰이는 파일과 타입을 드러내는 파일은, 인터페이스 파일에 적을 대표 파일로 바꿔 적는다. 판정하는 쪽은 어느 파일이 한 단위인지
//! 모른다. 적은 차례에는 뜻이 없고, 같은 것을 두 번 적어도 하나로 본다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::ops::Not;

use serde::{Deserialize, Serialize};

use crate::project_files::project_path::ProjectPath;

/// 코드를 읽어 찾은 것. 적히지 않은 것은 쓰지 않는 것으로 판정하므로, 읽은 파일에서 무엇을 쓰는지 알아내지 못한 곳은 모두
/// `unresolved`에 적는다.
///
/// 받은 값의 필드나 메서드를 쓰는 것은 예외다. 정의된 파일을 알아낼 수 있으면 `uses`에 적고, 알아내지 못하면 적지 않는다. 그
/// 타입을 쓸 수 있는지는 값을 넘긴 쪽이 적은 `exposed_types`로 판정한다(규칙 3.4절).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UseList {
    /// 목록의 형식.
    pub version: FormatVersion,
    /// 읽은 파일. 읽지 못한 파일은 넣지 않고 `unresolved`에 적는다.
    pub read_files: BTreeSet<ProjectPath>,
    /// 다른 파일을 쓰는 곳.
    pub uses: BTreeSet<FileUse>,
    /// 다른 파일의 이름이 글로 나오지만, 그 파일을 정말 쓰는지는 알 수 없는 곳.
    pub mentioned_files: BTreeSet<FileMention>,
    /// 외부 라이브러리를 쓰는 곳.
    pub libraries: BTreeSet<LibraryUse>,
    /// 파일이 밖에 드러내는 타입. 공개한 파일인지는 판정할 때 가리므로, 읽은 파일 모두에서 적는다.
    pub exposed_types: BTreeSet<ExposedType>,
    /// 소유하는 상태의 이름이 나오는 곳.
    pub states: BTreeSet<StateMention>,
    /// 무엇을 쓰는지 코드만 읽어서는 알 수 없는 곳.
    pub unresolved: BTreeSet<Unresolved>,
    /// 읽은 파일에서 여러 줄에 걸친 문장. 판정하지 못한 곳이 새로 생긴 것인지 가려낼 때, 그 줄이 있는 문장의 코드가 그대로인지 본다.
    /// 적지 않은 줄은 문장 하나가 한 줄인 것으로 본다. 넘겨받은 목록으로 검사할 때는 새로 생긴 것을 가려내지 않으므로 JSON에는 적지 않는다.
    #[serde(skip)]
    pub statements: BTreeSet<Statement>,
}

/// 여러 줄에 걸친 문장 하나. 함수는 안의 코드까지 문장 하나로 본다. 안에 다른 문장을 담는 것은(예: 클래스) 안의 문장마다 따로 적는다.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Statement {
    /// 문장이 있는 파일.
    pub file: ProjectPath,
    /// 첫 줄. 문장에 붙인 것(예: 데코레이터, 속성)까지 넣는다.
    pub first_line: NonZeroU32,
    /// 끝 줄.
    pub last_line: NonZeroU32,
}

/// 한 파일이 다른 파일의 것을 쓰는 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileUse {
    /// 쓰는 파일.
    pub user: ProjectPath,
    /// 쓰는 파일의 줄. 첫 줄이 1이다. 같은 것을 여러 곳에서 쓰면 처음 나오는 줄만 적어도 된다.
    pub line: NonZeroU32,
    /// 쓰이는 파일. 함수나 타입을 쓰면 그것이 정의된 파일이다. 이름을 다시 내보내는 파일을 거쳤으면, 거친 파일이 아니라 정의한
    /// 파일을 적는다.
    pub used: ProjectPath,
    /// 그 파일에서 쓰는 함수나 타입. 경로로 열 때처럼 파일을 통째로 쓸 때만 없다. 무엇을 쓰는지 알아내지 못했으면 `unresolved`에
    /// 적는다.
    pub item: Option<UsedItem>,
    /// 쓰는 코드가 구현 파일 안에 함께 적은 테스트인지(규칙 3.7절). 적지 않으면 일반 코드로 본다. 파일 전체가 테스트인지는 검사
    /// 설정으로 정하므로 적지 않아도 된다.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub user_is_test: bool,
    /// 쓰이는 것이 구현 파일 안에 함께 적은 테스트에 정의된 것인지. 적지 않으면 일반 코드에 정의된 것으로 본다.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub used_is_test: bool,
}

impl FileUse {
    /// 일반 코드가 일반 코드에 정의된 것을 쓰는 곳.
    #[must_use]
    pub fn new(user: ProjectPath, line: NonZeroU32, used: ProjectPath, item: Option<UsedItem>) -> Self {
        Self { user, line, used, item, user_is_test: false, used_is_test: false }
    }
}

/// 쓰이는 함수나 타입.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsedItem {
    /// 정의된 이름.
    pub name: String,
    /// 언어의 관례로 숨긴 것인지(예: 밑줄로 시작하는 Python 함수).
    pub hidden: bool,
}

/// 다른 파일의 이름이 글로 나오는 곳(예: 프레임워크의 함수에 넘긴 `"app.payment.urls"`). 이름만 보고 찾으므로, 그 글로 파일을
/// 불러오는지는 알 수 없다. 불러오는 것이 확실하면 `uses`에 적고, 불러오지 않는 것이 확실하면(예: 로거의 이름) 적지 않는다. 설명에 적은
/// 예시 코드처럼, 실행하는지 알 수 없는 코드가 쓰는 파일도 여기에 적는다.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileMention {
    /// 이름이 나오는 파일.
    pub file: ProjectPath,
    /// 그 파일의 줄. 여러 곳에 나오면 곳마다 하나씩 적는다.
    pub line: NonZeroU32,
    /// 이름이 가리키는 파일.
    pub mentioned: ProjectPath,
    /// 이름을 적은 코드가 구현 파일 안에 함께 적은 테스트인지. `FileUse`의 것과 같다. 이름은 파일 전체를 가리키므로, 쓰이는 쪽이
    /// 그런 테스트인지는 적지 않는다.
    #[serde(default, skip_serializing_if = "Not::not")]
    pub user_is_test: bool,
}

/// 외부 라이브러리를 쓰는 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryUse {
    /// 쓰는 파일.
    pub user: ProjectPath,
    /// 쓰는 파일의 줄. 여러 곳에서 쓰면 처음 나오는 줄만 적어도 된다.
    pub line: NonZeroU32,
    /// 코드에서 라이브러리를 불러오는 이름. 인터페이스 파일에 적은 전용 라이브러리의 이름과 비교한다.
    pub library: String,
}

/// 파일의 함수나 타입에 드러나는 타입 하나. 인자, 반환값, 필드, 상속한 타입, 직접 내는 예외가 해당하고(규칙 3.4절), 그 안에 담긴
/// 타입(예: 목록의 원소)도 하나씩 적는다. 언어의 관례로 숨긴 함수나 타입에 드러나는 것은 넣지 않는다. 공개 파일에 있어도 공개한
/// 것이 아니다(규칙 2.1절). 구현 파일 안에 함께 적은 테스트에 드러나는 것도 넣지 않는다.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExposedType {
    /// 드러내는 파일.
    pub file: ProjectPath,
    /// 드러내는 파일의 줄.
    pub line: NonZeroU32,
    /// 드러내는 함수나 타입의 이름.
    pub name: String,
    /// 드러난 타입이 정의된 곳.
    pub defined: TypeSource,
    /// 함수의 형태에는 나오지 않고, 함수 안에서 직접 내는 예외인지.
    pub raised: bool,
}

/// 타입이 정의된 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TypeSource {
    /// 프로젝트의 파일.
    File {
        /// 정의된 파일.
        path: ProjectPath,
        /// 언어의 관례로 숨긴 타입인지(예: 밑줄로 시작하는 Python 클래스).
        hidden: bool,
    },
    /// 외부 라이브러리. 이름은 `LibraryUse`와 같은 것을 쓴다.
    Library(String),
    /// 타입을 적지 않은 것에, 이 라이브러리로 만든 값이 들어 있다. 그 라이브러리의 타입일 수도 있고, 문자열이나 숫자일 수도 있다. 이름은
    /// `Library`와 같은 것을 쓴다.
    LibraryValue(String),
    /// `any`나 구조를 정하지 않은 `dict`처럼, 어떤 값이든 담도록 언어가 만들어 둔 타입. 라이브러리에 있는 그런 타입은 `Library`로
    /// 적는다.
    Untyped,
    /// 타입을 적지 않았고 값을 보아도 알 수 없어, 무엇이 드러나는지 모른다. 함수는 인자와 반환값을 묶어 하나만 적고, 필드와 변수,
    /// 직접 내는 예외는 저마다 적는다.
    NotWritten,
}

/// 소유하는 상태의 이름이 나오는 곳(규칙 3.6절). 이름만 보고 찾으므로, 그 상태를 정말 다루는지는 알 수 없다.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateMention {
    /// 이름이 나오는 파일.
    pub file: ProjectPath,
    /// 그 파일의 줄. 여러 곳에 나오면 곳마다 하나씩 적는다.
    pub line: NonZeroU32,
    /// 상태의 이름. 인터페이스 파일의 `[owned_state]`에 적힌 글 그대로다(예: `table: orders`).
    pub state: String,
}

/// 무엇을 쓰는지 알 수 없는 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unresolved {
    /// 쓰는 파일.
    pub file: ProjectPath,
    /// 쓰는 파일의 줄. 파일 전체를 읽지 못했으면 없다.
    pub line: Option<NonZeroU32>,
    /// 알 수 없는 까닭. 사용자에게 그대로 보여 주므로 영어로 쓴다.
    pub reason: String,
}

/// 이 코드가 읽고 쓰는 목록의 형식. 다른 번호로 적힌 목록은 읽지 않는다.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct FormatVersion;

impl FormatVersion {
    /// 형식을 바꾸면 올리는 번호.
    const NUMBER: u32 = 2;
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
    /// `other`에 적힌 것을 더한다. 언어마다 따로 만든 목록을 하나로 합칠 때 쓴다.
    pub fn extend(&mut self, other: Self) {
        let Self {
            version: _,
            read_files,
            uses,
            mentioned_files,
            libraries,
            exposed_types,
            states,
            unresolved,
            statements,
        } = other;
        self.read_files.extend(read_files);
        self.uses.extend(uses);
        self.mentioned_files.extend(mentioned_files);
        self.libraries.extend(libraries);
        self.exposed_types.extend(exposed_types);
        self.states.extend(states);
        self.unresolved.extend(unresolved);
        self.statements.extend(statements);
    }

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
