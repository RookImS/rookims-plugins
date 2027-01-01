//! 언어가 주는 이름의 데이터가 읽히는지.

use crate::actual_uses::rust::source::language_names::LanguageNames;

#[test]
fn the_names_given_by_the_language_are_read() {
    let language = LanguageNames::load();
    assert!(language.has_crate("std") && !language.has_crate("proc_macro") && !language.has_crate("serde"));
    assert!(language.offers_crate("proc_macro") && !language.offers_crate("serde"));
    for name in ["Vec", "Some", "println", "drop", "u8", "derive", "Debug"] {
        assert!(language.is_given(name), "{name}");
    }
    assert!(!language.is_given("HashMap"));
    assert!(language.is_type("str") && !language.is_type("String"));
    assert!(language.is_attribute("inline") && !language.is_attribute("serde"));
    assert!(language.is_tool("rustfmt") && !language.is_tool("serde"));
}
