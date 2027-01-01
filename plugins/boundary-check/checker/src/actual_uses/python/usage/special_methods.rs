//! 주고받는 것을 언어가 정하는 특수 메서드를 가려낸다(규칙 3.4절). 이름은 `special_methods.json`에 있다.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Default, Deserialize)]
struct SpecialMethods {
    fixed_by_language: BTreeSet<String>,
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static METHODS: LazyLock<SpecialMethods> =
    LazyLock::new(|| serde_json::from_str(include_str!("special_methods.json")).unwrap_or_default());

/// `name`이 인자와 반환값을 모두 언어가 정하는 특수 메서드인지(예: `__eq__`). `__getitem__`처럼 부르는 것만 언어가 하고 무엇을 주고받을지는
/// 클래스가 정하는 것은 아니다.
pub(super) fn is_fixed_by_language(name: &str) -> bool {
    METHODS.fixed_by_language.contains(name)
}
