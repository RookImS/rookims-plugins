//! 정의하거나 가져오지 않아도 쓸 수 있는, Rust가 주는 이름.

use std::collections::BTreeSet;

use serde::Deserialize;

/// 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::actual_uses::rust) struct LanguageNames {
    /// 의존으로 적지 않아도 부를 수 있는 크레이트.
    crates: BTreeSet<String>,
    /// 의존으로 적지 않아도 되지만 `extern crate`로 선언해야 하는 크레이트. `proc_macro`는 매크로를 만드는 크레이트에서만 선언하지
    /// 않아도 된다.
    crates_to_declare: BTreeSet<String>,
    /// 표준 라이브러리의 prelude에 있는 이름. 에디션마다 다르지만, 없는 이름을 쓰면 컴파일되지 않으므로 모두 모아 둔다.
    prelude: BTreeSet<String>,
    types: BTreeSet<String>,
    /// 어떤 값이든 담도록 언어가 만들어 둔 타입. 라이브러리에 있는 그런 타입(예: `serde_json::Value`)은 넣지 않는다. 까닭은
    /// `docs/implementation-record.ko.md`의 '판정에서 정한 것'에 있다.
    types_for_any_value: BTreeSet<String>,
    attributes: BTreeSet<String>,
    /// `#[rustfmt::skip]`처럼 속성의 앞에 적는 도구의 이름.
    tools: BTreeSet<String>,
    /// 받은 파일의 내용을 넣는 매크로.
    loading_macros: BTreeSet<String>,
    /// 환경 변수의 값을 넣는 매크로.
    environment_macros: BTreeSet<String>,
    /// 받은 코드를 그 자리에서 쓰지 않고, 다른 곳에 넣을 글자로 돌려주는 매크로.
    quoting_macros: BTreeSet<String>,
}

impl LanguageNames {
    pub(in crate::actual_uses::rust) fn load() -> Self {
        serde_json::from_str(include_str!("language_names.json")).unwrap_or_default()
    }

    pub(in crate::actual_uses::rust) fn has_crate(&self, name: &str) -> bool {
        self.crates.contains(name)
    }

    /// 선언하면 부를 수 있는 크레이트인지.
    pub(in crate::actual_uses::rust) fn offers_crate(&self, name: &str) -> bool {
        self.crates_to_declare.contains(name)
    }

    /// 어디에서나 경로 없이 쓸 수 있는 이름인지.
    pub(in crate::actual_uses::rust) fn is_given(&self, name: &str) -> bool {
        self.prelude.contains(name) || self.types.contains(name) || self.attributes.contains(name)
    }

    pub(in crate::actual_uses::rust) fn is_type(&self, name: &str) -> bool {
        self.types.contains(name)
    }

    pub(in crate::actual_uses::rust) fn holds_any_value(&self, name: &str) -> bool {
        self.types_for_any_value.contains(name)
    }

    pub(in crate::actual_uses::rust) fn is_attribute(&self, name: &str) -> bool {
        self.attributes.contains(name)
    }

    pub(in crate::actual_uses::rust) fn is_tool(&self, name: &str) -> bool {
        self.tools.contains(name)
    }

    pub(super) fn loads_file(&self, name: &str) -> bool {
        self.loading_macros.contains(name)
    }

    pub(super) fn reads_environment(&self, name: &str) -> bool {
        self.environment_macros.contains(name)
    }

    pub(super) fn quotes_code(&self, name: &str) -> bool {
        self.quoting_macros.contains(name)
    }
}
