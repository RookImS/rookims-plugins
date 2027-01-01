//! `macro_rules!`로 만든 매크로를 이름만으로 부를 때 찾는다. 이런 매크로는 다른 정의와 달리 적힌 차례대로 보이고, 하위 모듈에서도
//! 보인다(Rust Reference의 'Textual Scope').

use std::cmp::Reverse;

use crate::actual_uses::rust::names::answers::Target;
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::DefinitionKind;

impl NameSearch<'_> {
    /// `node`의 `order` 앞에서 보이는 매크로 `name`. 조건마다 다르게 정의했으면 여럿이다.
    pub(super) fn textual_macro(&self, node: usize, name: &str, order: usize) -> Vec<Target> {
        let mut found = Vec::new();
        let (mut at, mut limit) = (Some(node), order);
        while let Some(node) = at {
            if self.last_macro(node, name, limit, &mut found) {
                break;
            }
            (at, limit) = (self.tree.nodes[node].parent, self.tree.nodes[node].order);
        }
        found
    }

    /// `node`의 `limit` 앞에 있는 매크로 `name`을 뒤에서부터 찾아 더한다. 늘 있는 것을 찾으면 그 앞의 것은 가려지므로 참을 돌려준다.
    fn last_macro(&self, node: usize, name: &str, limit: usize, found: &mut Vec<Target>) -> bool {
        let one = &self.tree.nodes[node];
        // 다른 파일을 `include!`로 넣은 자리에서는 파일마다 차례를 따로 세므로 모두 본다.
        let limit = if one.parts.len() > 1 { usize::MAX } else { limit };
        let mut places: Vec<DefinitionAt> = Vec::new();
        for (file, scope, code) in self.tree.scopes(node) {
            let named = code.by_name.get(name).into_iter().flatten();
            let is_macro = |index: &&usize| matches!(code.definitions[**index].kind, DefinitionKind::Macro { .. });
            let indexes = named.filter(is_macro).chain(&code.leaking_modules);
            places.extend(indexes.map(|index| DefinitionAt { file, scope, index: *index }));
        }
        places.retain(|at| self.tree.definition(*at).order < limit);
        places.sort_by_key(|at| Reverse(self.tree.definition(*at).order));
        for at in places {
            let definition = self.tree.definition(at);
            let is_found = if let Some(modules) = one.modules.get(&at) {
                // `#[macro_use]`를 붙인 모듈의 끝에서 보이는 매크로는 바깥에서도 보인다.
                let inside = modules.iter().filter(|module| self.last_macro(**module, name, usize::MAX, found));
                inside.count() > 0
            } else {
                found.push(Target::Item { at, node });
                true
            };
            if is_found && !definition.is_conditional {
                return true;
            }
        }
        false
    }
}
