//! 파일 하나에서 읽은 것을 담는 모양. 구문 트리는 스레드 사이에 넘길 수 없으므로, 이름을 찾는 데 필요한 것만 여기에 옮긴다.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::NonZeroU32;
use std::ops::BitOr;

use crate::project_files::project_path::ProjectPath;

/// 이름이 속하는 이름공간. 같은 이름이 이름공간마다 다른 것을 가리킬 수 있다(Rust Reference의 'Namespaces').
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::rust) enum Space {
    Type,
    Value,
    Macro,
}

/// 이름공간의 묶음.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::rust) struct Spaces(u8);

impl Spaces {
    pub(in crate::actual_uses::rust) const ALL: Self = Self(0b111);

    pub(in crate::actual_uses::rust) fn holds(self, space: Space) -> bool {
        self.0 & Self::from(space).0 != 0
    }

    pub(in crate::actual_uses::rust) fn iter(self) -> impl Iterator<Item = Space> {
        [Space::Type, Space::Value, Space::Macro].into_iter().filter(move |space| self.holds(*space))
    }
}

impl From<Space> for Spaces {
    fn from(space: Space) -> Self {
        Self(1 << space as u8)
    }
}

impl BitOr for Spaces {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// 코드에 적힌 경로. `crate`, `self`, `super`와, 매크로가 정의된 크레이트를 가리키는 `$crate`도 이름으로 담는다.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::rust) struct CodePath {
    /// `::`로 시작하는지.
    pub(in crate::actual_uses::rust) is_global: bool,
    pub(in crate::actual_uses::rust) names: Vec<String>,
}

/// 접근 범위.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::rust) enum Visibility {
    /// 적힌 모듈 안에서만 보인다.
    Inherited,
    /// `pub(crate)`, `pub(super)`, `pub(in 경로)`에 적힌 모듈 안에서 보인다.
    Within(CodePath),
    Public,
}

/// 이름을 찾는 범위. 모듈이거나, 안에 정의나 `use`가 있는 블록이다.
#[derive(Debug, Default)]
pub(in crate::actual_uses::rust) struct Scope {
    /// 이 범위를 담은 범위의 번호. 파일의 모듈에는 없다.
    pub(in crate::actual_uses::rust) parent: Option<usize>,
    /// 파일에서 이 범위가 나오는 차례.
    pub(in crate::actual_uses::rust) order: usize,
    pub(in crate::actual_uses::rust) is_block: bool,
    pub(in crate::actual_uses::rust) definitions: Vec<Definition>,
    /// 이름마다, `definitions`에서의 자리. 조건마다 다르게 정의하면 여럿이다.
    pub(in crate::actual_uses::rust) by_name: HashMap<String, Vec<usize>>,
    /// `#[macro_use]`로 그 안의 매크로를 바깥에서도 쓰게 한 모듈의, `definitions`에서의 자리.
    pub(in crate::actual_uses::rust) leaking_modules: Vec<usize>,
    pub(in crate::actual_uses::rust) imports: Vec<Import>,
    /// 정의가 올 자리에서 부른 매크로의 인자에 적힌 이름. 매크로가 이 이름으로 무엇을 정의할 수 있다.
    pub(in crate::actual_uses::rust) macro_words: BTreeSet<String>,
    /// 언어가 주지 않은 속성이나 `derive`를 붙인 정의의 이름을 `joined_words`로 바꾼 것. 매크로가 이 이름을 넣은 새 이름(예:
    /// `OrderBuilder`)을 만들 수 있다.
    pub(in crate::actual_uses::rust) macro_inputs: BTreeSet<String>,
    /// 어떤 이름을 정의할지 알 수 없는 매크로를, 정의가 올 자리에서 부르거나 정의에 붙이는지.
    pub(in crate::actual_uses::rust) calls_unknown_macro: bool,
    pub(in crate::actual_uses::rust) included: Vec<Inclusion>,
}

/// `include!`로 넣은 파일.
#[derive(Debug)]
pub(in crate::actual_uses::rust) struct Inclusion {
    pub(in crate::actual_uses::rust) file: LoadedFile,
    /// 넣은 차례.
    pub(in crate::actual_uses::rust) order: usize,
    /// 정의가 올 자리에 넣어, 그 파일의 정의가 이 범위의 것이 되는지.
    pub(in crate::actual_uses::rust) defines: bool,
}

/// 이름을 정의하는 곳.
#[derive(Debug)]
pub(in crate::actual_uses::rust) struct Definition {
    pub(in crate::actual_uses::rust) name: String,
    pub(in crate::actual_uses::rust) spaces: Spaces,
    pub(in crate::actual_uses::rust) visibility: Visibility,
    /// `#[doc(hidden)]`을 붙였는지.
    pub(in crate::actual_uses::rust) is_undocumented: bool,
    /// 조건에 따라 컴파일되지 않을 수 있는지.
    pub(in crate::actual_uses::rust) is_conditional: bool,
    /// 테스트할 때만 컴파일되는지.
    pub(in crate::actual_uses::rust) is_test_only: bool,
    pub(in crate::actual_uses::rust) order: usize,
    pub(in crate::actual_uses::rust) line: NonZeroU32,
    pub(in crate::actual_uses::rust) kind: DefinitionKind,
}

#[derive(Debug)]
pub(in crate::actual_uses::rust) enum DefinitionKind {
    /// 이 파일에 적은 모듈. 그 안의 범위 번호를 담는다.
    Module {
        scope: usize,
        directory: Option<String>,
    },
    /// 다른 파일에 있는 모듈.
    FileModule(FileModule),
    Enum {
        variants: BTreeSet<String>,
    },
    /// 다른 타입에 붙인 이름. 경로로 적은 타입이 아니면 비어 있다.
    Alias(Option<CodePath>),
    Trait {
        functions: BTreeSet<String>,
    },
    /// 상수, 정적 변수, 값이 하나뿐인 구조체. 패턴에 적은 이름은 이런 것을 가리키고, 없으면 새 변수가 된다.
    Constant,
    /// `macro_rules!`로 만든 매크로.
    Macro {
        is_exported: bool,
    },
    Other,
}

/// `mod 이름;`이 가리키는 파일을 찾는 데 필요한 것.
#[derive(Debug)]
pub(in crate::actual_uses::rust) struct FileModule {
    /// `#[path]`로 적은 경로. 조건마다 다르게 적었으면 여럿이다.
    pub(in crate::actual_uses::rust) paths: Vec<String>,
    /// 이름대로 정해지는 자리에서도 찾는지. 조건 없이 `#[path]`를 적으면 거기에서만 찾는다.
    pub(in crate::actual_uses::rust) by_name: bool,
}

/// `use`나 `extern crate`로 가져온 이름.
#[derive(Debug)]
pub(in crate::actual_uses::rust) struct Import {
    pub(in crate::actual_uses::rust) path: CodePath,
    pub(in crate::actual_uses::rust) names: ImportedNames,
    /// `use a::{self}`는 타입의 이름공간에서만 가져온다.
    pub(in crate::actual_uses::rust) spaces: Spaces,
    pub(in crate::actual_uses::rust) visibility: Visibility,
    /// `extern crate`로 가져왔는지. 그러면 경로는 크레이트의 이름 하나다.
    pub(in crate::actual_uses::rust) is_crate: bool,
    /// `#[macro_use]`로 그 크레이트의 매크로를 모두 가져오는지.
    pub(in crate::actual_uses::rust) leaks_macros: bool,
    pub(in crate::actual_uses::rust) order: usize,
    pub(in crate::actual_uses::rust) line: NonZeroU32,
    pub(in crate::actual_uses::rust) is_test_only: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::actual_uses::rust) enum ImportedNames {
    /// 이름 하나. `trait`의 메서드만 쓰게 하는 `as _`이면 `_`이고, 경로에는 이런 이름을 적을 수 없다.
    One(String),
    All,
}

impl Import {
    /// 이름을 적어 `space`에 `name`을 가져오는지.
    pub(in crate::actual_uses::rust) fn brings(&self, name: &str, space: Space) -> bool {
        self.spaces.holds(space) && matches!(&self.names, ImportedNames::One(own) if own == name)
    }
}

/// 경로로 무엇을 가리키는 자리인지.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) enum Expected {
    Type,
    Value,
    Macro,
    /// 패턴에 적은 이름 하나. 상수이거나 새 변수의 이름이다.
    Pattern,
    /// 타입 인자. `Buffer<SIZE>`의 `SIZE`처럼 상수일 수도 있다.
    TypeArgument,
    /// 매크로의 인자처럼 무엇이 올 자리인지 모른다.
    Anywhere,
}

/// 경로를 얼마나 확실하게 읽었는지. 찾지 못했을 때 알릴지가 달라진다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) enum Certainty {
    /// 구문으로 읽었다.
    Code,
    /// 매크로가 받는 글자에서 읽었거나, 아직 안정되지 않은 언어의 속성일 수 있는 이름이다. 경로가 아닐 수 있다.
    Tokens,
    /// 매크로를 정의하는 글자에서 읽었다. 정의한 곳이 아니라 부른 곳에 있는 이름일 수 있다.
    MacroBody,
    /// 속성의 이름이나 속성에 적은 문자열이다. 도우미 속성의 이름이거나 보통 글일 수 있다.
    Loose,
    /// 경로의 끝이 매크로가 받는 것에 달렸다. 적힌 데까지만 안다.
    Open,
}

/// 코드에 경로가 적힌 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) struct Mention {
    pub(in crate::actual_uses::rust) scope: usize,
    pub(in crate::actual_uses::rust) path: CodePath,
    pub(in crate::actual_uses::rust) expected: Expected,
    pub(in crate::actual_uses::rust) certainty: Certainty,
    pub(in crate::actual_uses::rust) is_test_only: bool,
}

/// 함수나 타입 하나가 밖에 드러내는 타입들.
#[derive(Debug, Default)]
pub(in crate::actual_uses::rust) struct Exposer {
    pub(in crate::actual_uses::rust) scope: usize,
    pub(in crate::actual_uses::rust) name: String,
    /// 모두 보여야 드러나는 것들의 접근 범위(예: 구조체와 그 필드).
    pub(in crate::actual_uses::rust) visibilities: Vec<Visibility>,
    /// `impl`이나 `trait`에 적은 것이면 그 타입이나 `trait`. 이것도 보여야 드러난다.
    pub(in crate::actual_uses::rust) owner: Option<CodePath>,
    /// 다른 `trait`을 구현한 것이면 그 `trait`.
    pub(in crate::actual_uses::rust) implemented: Option<CodePath>,
    pub(in crate::actual_uses::rust) types: BTreeSet<(NonZeroU32, ShownType)>,
    pub(in crate::actual_uses::rust) is_test_only: bool,
}

/// 드러난 타입이나 `trait`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) struct ShownType {
    pub(in crate::actual_uses::rust) path: CodePath,
    pub(in crate::actual_uses::rust) place: ShownPlace,
}

/// 드러난 이름이 적힌 자리.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) enum ShownPlace {
    Type,
    /// 타입이 갖출 제약(예: `T: Trait`, `impl Trait`)이거나, 모양을 읽지 못한 곳이다.
    Bound,
    /// 타입의 자리에서 부른 매크로다.
    Macro,
}

/// `impl` 하나가 타입에 더하는 이름.
#[derive(Debug)]
pub(in crate::actual_uses::rust) struct Implementation {
    pub(in crate::actual_uses::rust) scope: usize,
    pub(in crate::actual_uses::rust) owner: CodePath,
    /// `trait`을 구현한 것이 아니라, 타입이 스스로 가진 것인지.
    pub(in crate::actual_uses::rust) is_own: bool,
    /// 더하는 이름마다, 테스트할 때만 컴파일되는 것뿐인지.
    pub(in crate::actual_uses::rust) members: BTreeMap<String, bool>,
}

/// 매크로나 속성이 불러오는 파일.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::rust) enum LoadedFile {
    /// 적은 파일의 디렉터리를 기준으로 한 경로.
    Beside(String),
    /// 패키지의 디렉터리를 기준으로 한 경로.
    InPackage(String),
    /// 패키지의 실행 파일의 이름.
    Program(String),
    /// 코드만 읽어서는 알 수 없는 까닭.
    Unknown(&'static str),
}

/// 파일에 나온 것마다, 테스트할 때만 컴파일되는 코드에 있는지와 처음 나오는 줄.
pub(in crate::actual_uses::rust) type Lines<T> = BTreeMap<(T, bool), NonZeroU32>;

/// `found`가 처음 나오는 줄만 남긴다.
pub(in crate::actual_uses::rust) fn keep_first<T: Ord>(
    lines: &mut BTreeMap<T, NonZeroU32>,
    found: T,
    line: NonZeroU32,
) {
    lines.entry(found).and_modify(|known| *known = line.min(*known)).or_insert(line);
}

/// 파일 하나에서 읽은 것.
#[derive(Debug, Default)]
pub(in crate::actual_uses::rust) struct FileCode {
    pub(in crate::actual_uses::rust) path: ProjectPath,
    /// 첫 번째가 파일의 모듈이고, 담은 것이 담긴 것보다 앞에 온다.
    pub(in crate::actual_uses::rust) scopes: Vec<Scope>,
    /// 적힌 경로마다 처음 나오는 (줄, 차례).
    pub(in crate::actual_uses::rust) mentions: BTreeMap<Mention, (NonZeroU32, usize)>,
    pub(in crate::actual_uses::rust) exposers: Vec<Exposer>,
    pub(in crate::actual_uses::rust) implementations: Vec<Implementation>,
    /// 불러오는 파일.
    pub(in crate::actual_uses::rust) loads: Lines<LoadedFile>,
    /// 점을 찍어 부른 메서드의 이름.
    pub(in crate::actual_uses::rust) methods: Lines<String>,
    /// 다른 언어에서 부르도록 정한 이름과, 그렇게 한 함수나 정적 변수의 이름.
    pub(in crate::actual_uses::rust) exported_symbols: BTreeMap<String, String>,
    /// `extern` 블록에 적어 쓰는 이름.
    pub(in crate::actual_uses::rust) foreign_symbols: Lines<String>,
    /// 이름이 나온 상태와, 나오는 줄.
    pub(in crate::actual_uses::rust) states: BTreeSet<(String, NonZeroU32)>,
    /// 여러 줄에 걸친 문장의 첫 줄과 끝 줄.
    pub(in crate::actual_uses::rust) statements: Vec<[NonZeroU32; 2]>,
}
