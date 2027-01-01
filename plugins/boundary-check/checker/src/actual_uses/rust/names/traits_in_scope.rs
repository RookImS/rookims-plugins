//! 모듈의 이름을 `*`로 모두 가져올 때 함께 보이는 `trait`을 찾는다. `trait`이 보이면 그 함수를 메서드로 부를 수 있는데, 그때
//! `trait`의 이름은 코드에 나오지 않는다.

use crate::actual_uses::rust::names::answers::{Bound, Target};
use crate::actual_uses::rust::names::memory::Wanted;
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::{DefinitionKind, ImportedNames, Space};

impl NameSearch<'_> {
    /// `module`에 정의했거나 거기에서 다시 내보낸 `trait` 가운데 `node`에서 보이는 것.
    pub(in crate::actual_uses::rust) fn traits_in(&self, module: usize, node: usize) -> Vec<(DefinitionAt, Target)> {
        let found = self.seen_in(Some(node), module, Wanted::Traits, false);
        let defined = |one: &Bound| match one.target {
            Target::Item { at, .. } => Some((at, one.target.clone())),
            _ => None,
        };
        found.bound.iter().filter_map(defined).collect()
    }

    /// `node`에 정의하거나 이름을 적어 가져온 `trait` 가운데 `seen_from`에서 보이는 것.
    pub(super) fn own_traits(&self, node: usize, seen_from: Option<usize>) -> Vec<Bound> {
        let mut found = Vec::new();
        for (file, scope, code) in self.tree.scopes(node) {
            for (index, one) in code.definitions.iter().enumerate() {
                let is_trait = matches!(one.kind, DefinitionKind::Trait { .. });
                if is_trait && self.is_visible(self.reach(node, &one.visibility), seen_from) {
                    found.push(Bound::seen(Target::Item { at: DefinitionAt { file, scope, index }, node }));
                }
            }
            let named = code.imports.iter().filter(|one| one.names != ImportedNames::All);
            for import in named.filter(|one| self.is_visible(self.reach(node, &one.visibility), seen_from)) {
                let targets = self.resolve_import(node, import, Space::Type).targets.into_iter();
                found.extend(targets.filter(|target| self.is_trait(target)).map(Bound::seen));
            }
        }
        found
    }

    fn is_trait(&self, target: &Target) -> bool {
        matches!(target, Target::Item { at, .. } if matches!(self.tree.definition(*at).kind, DefinitionKind::Trait { .. }))
    }
}
