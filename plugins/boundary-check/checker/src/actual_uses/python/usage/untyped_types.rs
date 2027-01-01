//! 어떤 값이든 담을 수 있는 타입을 가려낸다(규칙 3.4절). 이름은 `untyped_types.json`에 있다.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Default, Deserialize)]
struct UntypedTypes {
    any: BTreeSet<String>,
    builtin_containers: BTreeSet<String>,
    containers: BTreeSet<String>,
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static TYPES: LazyLock<UntypedTypes> =
    LazyLock::new(|| serde_json::from_str(include_str!("untyped_types.json")).unwrap_or_default());

/// 표준 라이브러리에서 가져온 `name`이 어떤 값이든 담는지. `is_bare`는 타입 인자를 적지 않았는지다.
pub(super) fn holds_anything(name: &str, is_bare: bool) -> bool {
    TYPES.any.contains(name) || is_bare && TYPES.containers.contains(name)
}

/// 임포트하지 않고 쓰는 `name`이, 타입 인자를 적지 않으면 무엇을 담는지 알 수 없는 컨테이너인지.
pub(super) fn is_builtin_container(name: &str) -> bool {
    TYPES.builtin_containers.contains(name)
}
