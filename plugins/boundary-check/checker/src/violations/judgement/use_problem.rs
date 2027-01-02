//! 코드가 실제로 쓰는 것에서 찾은 문제. 종류마다 알리는 글은 `violations/messages.json`에 있다.

use serde::Serialize;

use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::Place;

/// 파일의 한 곳에서 찾은 문제.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::violations) struct FoundUse {
    pub(in crate::violations) file: ProjectPath,
    pub(in crate::violations) line: Option<u32>,
    /// 한 번에 묶어 알리는 것이 나오는 모든 곳. 줄의 차례로 담고, `line` 하나뿐이면 비워 둔다.
    pub(in crate::violations) places: Vec<Place>,
    pub(in crate::violations) problem: UseProblem,
}

/// 문제의 종류. 필드는 알리는 글을 채울 값이고, `thing`은 쓰는 이름과 파일을 함께 적은 글이다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[serde(tag = "code", rename_all = "snake_case")]
pub(in crate::violations) enum UseProblem {
    /// 상위에 속한 파일을 쓴다.
    UsesAbove { thing: String, owner: String },
    /// 다른 경계가 공개하지 않은 파일을 쓴다.
    NotPublished { thing: String, owner: String },
    /// 중간 경계가 재공개하지 않은 파일을 쓴다.
    NotRepublished { thing: String, owner: String, by: String },
    /// 쓸 수 있게 하는 관계가 선언되어 있지 않다.
    NotDeclared { thing: String, owner: String, declare_in: String, relation: String },
    /// 관계가 없고, 선언하면 순환이 된다.
    NotDeclarable { thing: String, owner: String },
    /// 공개 파일 안에서 언어의 관례로 숨긴 것을 쓴다.
    HiddenNameUsed { thing: String, owner: String },
    /// 테스트가 다른 경계의 비공개 파일을 쓴다.
    TestUsesPrivate { thing: String, owner: String },
    /// 일반 코드가 테스트를 쓴다.
    UsesTest { thing: String },
    /// 다른 코드가 실험용 코드를 쓴다.
    UsesExperiment { thing: String },
    /// 글로 이름을 적은 파일 `named`를, 그 글로 불러온다면 문제가 된다. `problem`과 `fix`는 그때의 문제를 알리는 글이고, `rule`은
    /// 그 문제의 절이다.
    NamedFileNotUsable { named: String, rule: String, problem: String, fix: String },
    /// 다른 경계의 전용 라이브러리를 쓴다.
    PrivateLibraryUsed { library: String, owner: String },
    /// 공개 파일에 드러난 타입을, 그 파일을 쓰는 쪽은 쓸 수 없다.
    TypeNotUsable { name: String, defined_in: String, users: String },
    /// 공개 파일에 언어의 관례로 숨긴 타입이 드러난다.
    HiddenTypeExposed { name: String, defined_in: String, users: String },
    /// 공개 파일에서 직접 내는 예외의 타입을, 그 파일을 쓰는 쪽은 쓸 수 없다. 안에서 잡는 예외일 수도 있다.
    RaisedTypeNotUsable { name: String, what: String },
    /// 공개 파일에 전용 라이브러리의 타입이 드러난다.
    PrivateLibraryExposed { name: String, library: String, owner: String },
    /// 공개 파일에서 타입을 적지 않은 것에, 전용 라이브러리로 만든 값이 들어 있다. 그 라이브러리의 타입이 아닐 수도 있다.
    PrivateLibraryValueExposed { name: String, library: String, owner: String },
    /// 공개 파일이 어느 타입인지 적지 않고 넘긴다.
    UntypedExposed { name: String },
    /// 공개 파일의 함수, 필드, 변수가 타입을 적지 않았고 값을 보아도 알 수 없어, 무엇이 드러나는지 모른다.
    TypeNotWritten { name: String },
    /// 어느 경계에도 속하지 않는 파일과 경계에 속한 파일 사이의 사용이라 판정할 수 없다.
    OwnerUnknown { thing: String, unowned: String },
    /// 상태를 소유하지 않은 경계의 코드에 그 이름이 나온다. 이름만 같을 수도 있다.
    StateNamedElsewhere { state: String, owner: String },
    /// 어느 경계도 소유한다고 적지 않은 상태의 이름이 나온다.
    StateNotOwned { state: String },
    /// 소유한다고 적은 상태의 이름이 코드에 나오지 않는다.
    StateNotFound { state: String },
    /// 무엇을 쓰는지 코드만 읽어서는 알 수 없다.
    Unresolved { reason: String },
    /// 파일이 있는데 코드로 읽은 것이 하나도 없다.
    UsesNotChecked {},
    /// 사용 목록에 적힌 파일이 프로젝트에 없다. 옛 코드나 다른 디렉터리를 기준으로 만든 목록이다.
    ListedFilesMissing { files: String },
    /// 코드를 담은 파일인데 읽지 않았다.
    FileNotRead {},
    /// 이런 종류의 파일은 하나도 읽지 않았다. 코드가 아닐 수 있다.
    KindsNotRead { kinds: String },
    /// 목록에 적은 위반이 경계 사이에 순환을 만든다.
    ListedViolationCycle { user: String, used: String },
    /// 목록에 적은 위반이 더는 없다.
    ListedViolationGone { user: String, used: String },
    /// 전용으로 적은 라이브러리를 아무도 쓰지 않는다.
    PrivateLibraryUnused { library: String },
}
