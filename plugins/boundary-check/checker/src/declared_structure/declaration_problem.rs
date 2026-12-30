//! 선언(인터페이스 파일과 검사 설정)에서 찾은 문제. 종류마다 알리는 글은 `violations/messages.json`에 있다.

use serde::Serialize;

use crate::project_files::project_path::ProjectPath;

/// 선언 파일 하나에서 찾은 문제.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclarationProblem {
    /// 문제가 있는 선언 파일.
    pub file: ProjectPath,
    /// 무엇이 잘못됐는지.
    pub kind: ProblemKind,
}

/// 선언이 잘못된 방식. 필드는 알리는 글을 채울 값이다.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[serde(tag = "code", rename_all = "snake_case")]
#[allow(missing_docs, reason = "필드의 이름이 뜻을 말한다")]
pub enum ProblemKind {
    /// TOML로 읽을 수 없다. 이 파일에 적힌 것은 하나도 쓰지 못한다.
    TomlInvalid { reason: String },
    /// 정해지지 않은 키가 있다.
    KeyUnknown { key: String },
    /// 꼭 적어야 하는 키가 없다.
    KeyMissing { key: String },
    /// 값이 빈 글이거나 글이 아니다.
    ValueNotText { key: String },
    /// 표로 적어야 하는 자리에 다른 것이 있다.
    TableExpected { key: String },
    /// 경로로 쓸 수 없다.
    PathInvalid { key: String, entry: String, reason: String },
    /// 파일을 하나씩 적어야 하는 자리에 `*`를 썼다.
    WildcardNotAllowed { key: String, entry: String },
    /// 함께 적을 수 없는 두 항목에 같은 파일을 적었다.
    ListedTwice { path: String, first: String, second: String },
    /// 관계 선언의 형식이 틀렸다.
    RelationInvalid { entry: String },
    /// 숨은 관계의 형식이 틀렸다.
    HiddenRelationInvalid { entry: String },
    /// 적은 파일이 없다.
    FileMissing { key: String, entry: String },
    /// 파일을 적어야 하는 자리에 디렉터리를 적었다.
    DirectoryNotAllowed { key: String, entry: String },
    /// 다른 경계에 속한 파일을 자기 것으로 적었다.
    FileOfOtherBoundary { key: String, entry: String, owner: String },
    /// 어느 경계에도 속하지 않는 파일을 자기 것으로 적었다.
    FileOfNoBoundary { key: String, entry: String },
    /// 적은 경계가 없다.
    BoundaryUnknown { key: String, entry: String, boundary: String },
    /// 쓰이는 쪽이 바로 하위가 아니다.
    RelationTargetNotChild { entry: String, used: String },
    /// 쓰는 쪽이 하위가 아니거나, 쓰이는 쪽과 같거나 그 안에 있다.
    RelationUserMisplaced { entry: String, user: String },
    /// 숨은 관계의 한쪽이 다른 쪽을 담고 있다. 상위는 하위의 공개 파일을 쓸 수 있으므로 코드로 드러낼 수 있다.
    HiddenRelationNested { entry: String },
    /// 숨은 관계를 공통 상위가 아닌 곳에 적었다.
    HiddenRelationMisplaced { entry: String, belongs_in: String },
    /// 바로 하위가 공개하지 않은 파일을 재공개했다.
    RepublishedNotExposed { entry: String },
    /// 경계 사이에 순환이 생긴다.
    Cycle { path: String },
    /// 한 상태나 전용 라이브러리를 두 경계가 맡는다.
    OwnedTwice { key: String, name: String, other: String },
    /// 인터페이스 파일의 이름이 틀렸다.
    InterfaceNameWrong { expected: String },
    /// 최상위 경계 밖에 인터페이스 파일이 있다.
    InterfaceOutsideTop { top: String },
    /// 최상위 경계 안에 별도의 검사 설정이 있다.
    NestedSettings { top: String },
    /// 검사 설정에 적은 경로가 없다.
    PathMissing { key: String, entry: String },
    /// 경계의 디렉터리를 통째로 다른 경계에 속하게 적었다.
    BoundaryAssigned { entry: String },
    /// 고치지 못한 위반에 쓰이는 것을 적지 않았거나 둘 다 적었다.
    ViolationTargetUnclear { number: String },
    /// 목록에 적은 위반이 경계 사이의 순환을 만든다.
    ListedViolationCycle { user: String, used: String },
    /// 구조 기록이 없다.
    RecordMissing {},
    /// 구조 기록이 인터페이스 파일과 다르다.
    RecordStale {},
    /// 예정으로 적은 파일이 생겼다.
    PlannedFileExists { entry: String },
    /// 패턴에 맞는 파일이 없다.
    PatternUnmatched { key: String, pattern: String },
}
