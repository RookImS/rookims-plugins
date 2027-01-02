//! 여러 줄에 걸친 문장이 몇째 줄부터 몇째 줄까지인지.

use std::num::NonZeroU32;

use syn::Item;
use syn::spanned::Spanned;

/// `items`에서 여러 줄에 걸친 문장의 첫 줄과 끝 줄. 붙인 속성과 설명까지 넣는다.
pub(super) fn statements(items: &[Item]) -> Vec<[NonZeroU32; 2]> {
    let mut found = Vec::new();
    add(items, &mut found);
    found
}

/// 안에 다른 항목을 담는 것은 안의 항목마다 따로 더한다.
fn add(items: &[Item], found: &mut Vec<[NonZeroU32; 2]>) {
    for item in items {
        match item {
            Item::Mod(module) => add(module.content.as_ref().map_or(&[], |(_, items)| items), found),
            Item::Impl(one) => found.extend(one.items.iter().filter_map(lines)),
            Item::Trait(one) => found.extend(one.items.iter().filter_map(lines)),
            one => found.extend(lines(one)),
        }
    }
}

/// 여러 줄에 걸쳤으면 첫 줄과 끝 줄.
fn lines(one: &impl Spanned) -> Option<[NonZeroU32; 2]> {
    let place = one.span();
    let line = |line| u32::try_from(line).ok().and_then(NonZeroU32::new);
    let (first, last) = (line(place.start().line)?, line(place.end().line)?);
    (first < last).then_some([first, last])
}
