//! 인자에 따라 불러오는 코드가 정해지는 함수. 이름은 `known_functions.json`에 있다.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::Deserialize;

/// 함수가 인자로 하는 일.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    /// 첫 인자에 글로 적은 모듈이나 이름을 불러온다.
    LoadByName,
    /// 부르는 곳만 보아서는 무엇을 불러오는지 알 수 없다.
    CannotTell,
    /// 첫 인자의 속성을, 둘째 인자에 글로 적은 이름으로 고른다.
    NameAttribute,
    /// 인자에 글로 적은 이름의 픽스처를 쓴다.
    NameFixtures,
}

#[derive(Deserialize)]
struct KnownFunctions {
    load_by_name: BTreeSet<String>,
    cannot_tell: BTreeSet<String>,
    name_attribute: BTreeSet<String>,
    name_fixtures: BTreeSet<String>,
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static KNOWN: LazyLock<Option<KnownFunctions>> =
    LazyLock::new(|| serde_json::from_str(include_str!("known_functions.json")).ok());

/// 불러오는 이름이 `function`인 함수가 하는 일. 모르는 함수면 `None`.
pub(super) fn effect(function: &str) -> Option<Effect> {
    let known = KNOWN.as_ref()?;
    let kinds = [
        (&known.load_by_name, Effect::LoadByName),
        (&known.cannot_tell, Effect::CannotTell),
        (&known.name_attribute, Effect::NameAttribute),
        (&known.name_fixtures, Effect::NameFixtures),
    ];
    kinds.into_iter().find(|(names, _)| names.contains(function)).map(|(_, effect)| effect)
}
