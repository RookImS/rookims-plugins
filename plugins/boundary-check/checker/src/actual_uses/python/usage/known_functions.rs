//! 어떤 코드를 불러올지 정하는 함수. 이름은 `known_functions.json`에 있다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use serde::Deserialize;

/// 함수가 하는 일.
#[derive(Clone, Copy, Debug)]
pub(super) enum Effect {
    /// 첫 인자에 글로 적은 모듈이나 이름을 불러온다.
    LoadByName(&'static NamedCode),
    /// 부르는 곳만 보아서는 무엇을 불러오는지 알 수 없다.
    CannotTell,
    /// 첫 인자의 속성을, 둘째 인자에 글로 적은 이름으로 고른다. 두 인자의 이름을 담는다.
    NameAttribute(&'static [String; 2]),
    /// 인자에 글로 적은 이름의 픽스처를 쓴다.
    NameFixtures,
    /// 받은 것을 살펴보거나 이름으로만 쓰고, 그것으로 코드를 불러오지 않는다.
    Inspects,
}

/// 불러올 코드의 이름을 받는 방법.
#[derive(Debug, Deserialize)]
pub(super) struct NamedCode {
    /// 이름을 받는 첫 인자.
    pub(super) parameter: String,
    /// 그런 코드가 있는지 알아보는 데도 쓰는지. 없는 이름을 적어도 잘못이 아니다.
    #[serde(default)]
    pub(super) may_be_absent: bool,
    /// 이름 대신 객체를 넘겨도 되는지.
    #[serde(default)]
    pub(super) or_object: bool,
}

#[derive(Deserialize)]
struct KnownFunctions {
    load_by_name: BTreeMap<String, NamedCode>,
    cannot_tell: BTreeSet<String>,
    name_attribute: BTreeMap<String, [String; 2]>,
    name_fixtures: BTreeSet<String>,
    inspects: BTreeSet<String>,
    inspecting_methods: BTreeSet<String>,
    import_machinery: ImportMachinery,
}

/// 표준 라이브러리에서 코드를 불러오려고 있는 모듈.
#[derive(Deserialize)]
struct ImportMachinery {
    modules: BTreeSet<String>,
    /// 그 모듈에 있지만 코드를 불러오지 않는 것. 나머지는 코드를 불러온다.
    loads_nothing: BTreeSet<String>,
}

impl ImportMachinery {
    /// `function`이 코드를 불러오는지. 이름이 더 길면(예: `importlib.machinery.PathFinder.find_spec`) 모듈에 바로 있는 것
    /// (`PathFinder`)이 그러는지 본다.
    fn loads(&self, function: &str) -> bool {
        let ends = function.match_indices('.').map(|(at, _)| at).chain([function.len()]);
        let mut names = ends.map(|end| &function[..end]).filter(|name| !self.modules.contains(*name));
        let is_member = |name: &&str| name.rsplit_once('.').is_some_and(|(module, _)| self.modules.contains(module));
        names.find(is_member).is_some_and(|name| !self.loads_nothing.contains(name))
    }
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static KNOWN: LazyLock<Option<KnownFunctions>> =
    LazyLock::new(|| serde_json::from_str(include_str!("known_functions.json")).ok());

/// 불러오는 이름이 `function`인 함수가 하는 일. 어떤 코드를 불러올지 정하는 함수가 아니면 `None`.
pub(super) fn effect(function: &str) -> Option<Effect> {
    let known = KNOWN.as_ref()?;
    if let Some(named) = known.load_by_name.get(function) {
        return Some(Effect::LoadByName(named));
    }
    if let Some(parameters) = known.name_attribute.get(function) {
        return Some(Effect::NameAttribute(parameters));
    }
    if known.name_fixtures.contains(function) {
        return Some(Effect::NameFixtures);
    }
    if known.inspects.contains(function) {
        return Some(Effect::Inspects);
    }
    let loads = known.cannot_tell.contains(function) || known.import_machinery.loads(function);
    loads.then_some(Effect::CannotTell)
}

/// 무엇인지 모르는 객체의 메서드 `name`이 하는 일. 메서드의 이름만 보고 정한다.
pub(super) fn method_effect(name: &str) -> Option<Effect> {
    KNOWN.as_ref()?.inspecting_methods.contains(name).then_some(Effect::Inspects)
}
