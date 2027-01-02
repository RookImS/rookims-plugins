//! `typing`의 함수 가운데 타입을 인자로 받는 것. 함수와 인자는 `type_arguments.json`에 있다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;

/// 함수 하나에서 타입을 적는 인자.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct TypeArguments {
    position: Option<usize>,
    /// `position`의 뒤에 차례로 적은 인자도 모두 타입인지.
    and_after: bool,
    keywords: BTreeSet<String>,
    /// 필드의 이름과 타입을 함께 적는 인자의 차례.
    fields: Option<usize>,
    /// 부르면 타입 변수를 만드는지.
    pub(super) makes_parameter: bool,
    /// 부르면 타입이 아니라, 넘긴 값을 돌려주는지.
    pub(super) gives_value: bool,
}

impl TypeArguments {
    /// 차례로 적은 `at`번째 인자가 타입인지.
    pub(super) fn holds(&self, at: usize) -> bool {
        self.position.is_some_and(|position| at == position || self.and_after && at > position)
    }

    /// `keyword`라는 이름을 붙여 적은 인자가 타입인지.
    pub(super) fn holds_named(&self, keyword: &str) -> bool {
        self.keywords.contains(keyword)
    }

    /// 차례로 적은 `at`번째 인자에 필드의 이름과 타입을 함께 적는지.
    pub(super) fn holds_fields(&self, at: usize) -> bool {
        self.fields == Some(at)
    }
}

#[derive(Default, Deserialize)]
struct KnownFunctions {
    functions: BTreeMap<String, TypeArguments>,
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static KNOWN: LazyLock<KnownFunctions> =
    LazyLock::new(|| serde_json::from_str(include_str!("type_arguments.json")).unwrap_or_default());

/// `typing`의 `function`에서 타입을 적는 인자. 타입을 받지 않는 함수면 `None`.
pub(super) fn type_arguments(function: &str) -> Option<&'static TypeArguments> {
    KNOWN.functions.get(function)
}
