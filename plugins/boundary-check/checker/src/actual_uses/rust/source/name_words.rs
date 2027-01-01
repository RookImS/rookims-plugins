//! 이름을 낱말로 나눠, 한 이름에서 다른 이름을 만들었는지 본다. 매크로가 만든 이름은 코드에 나오지 않으므로, 매크로가 받은
//! 이름으로 짐작하는 데 쓴다.

use std::collections::BTreeSet;

/// `name`의 낱말을 소문자로 바꿔 `_`로 이은 것. 낱말은 `_`와, 소문자나 숫자 뒤에 오는 대문자에서 나뉜다(예: `OrderId`는
/// `order_id`).
pub(super) fn joined_words(name: &str) -> String {
    let mut joined = String::new();
    let mut was_lower = false;
    for one in name.chars() {
        let starts = one == '_' || one.is_uppercase() && was_lower;
        if starts && !joined.is_empty() && !joined.ends_with('_') {
            joined.push('_');
        }
        if one != '_' {
            joined.extend(one.to_lowercase());
        }
        was_lower = one.is_lowercase() || one.is_numeric();
    }
    joined.truncate(joined.trim_end_matches('_').len());
    joined
}

/// 모듈이나 크레이트의 이름일 수 있는지. 타입, 변형, 상수의 이름과 달리 대문자를 쓰지 않는다(컴파일러의 린트 `non_snake_case`).
pub(in crate::actual_uses::rust) fn may_name_module(name: &str) -> bool {
    !name.contains(char::is_uppercase)
}

/// `name`이 `inputs` 가운데 하나에서 만든 이름인지. 다른 낱말을 더하거나(예: `order_id`에서 만든 `OrderIdBuilder`), 적는 방법만 바꾼
/// 것(예: `Order`에서 만든 모듈 `order`)이다. `inputs`에는 `joined_words`로 바꾼 이름이 들어 있다.
pub(in crate::actual_uses::rust) fn is_named_after(name: &str, inputs: &BTreeSet<String>) -> bool {
    if inputs.is_empty() {
        return false;
    }
    let joined = joined_words(name);
    let breaks = || joined.match_indices('_').map(|(at, _)| at);
    let starts = [0].into_iter().chain(breaks().map(|at| at + 1));
    let mut parts = starts.flat_map(|start| {
        let ends = breaks().filter(move |end| *end > start).chain([joined.len()]);
        ends.map(move |end| (start, end))
    });
    parts.any(|(start, end)| inputs.contains(&joined[start..end]))
}
