//! 타입이나 `trait` 안의 이름(예: `Order::new`)이 어디에 있는지 찾는다. 다른 타입에 붙인 이름이면 원래 타입에서 찾는다.

use crate::actual_uses::rust::names::answers::{Answer, Target};
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::{DefinitionKind, Space};

impl<'a> NameSearch<'a> {
    /// `from`에서 찾은, `target` 안에 있는 `name`.
    pub(super) fn member(&self, from: usize, target: &Target, name: &'a str, space: Space) -> Answer {
        match target {
            Target::Module(module) => self.in_module(from, *module, name, space),
            Target::Library(library) => Target::Library(format!("{library}::{name}")).into(),
            Target::Item { at, node } => match &self.tree.definition(*at).kind {
                DefinitionKind::Alias(_) => match self.original(*at, *node) {
                    Some(original) => self.member_of_original(from, &original, name, space),
                    None => Target::Given.into(),
                },
                _ => self.associated_with(*at, name, false),
            },
            Target::Unlisted(_) | Target::Unknown { .. } => target.clone().into(),
            Target::Member { .. } | Target::Unseen { .. } | Target::Given => Target::Given.into(),
        }
    }

    /// 다른 타입에 붙인 이름으로 쓴 `name`. 붙인 이름과 원래 타입이 다른 파일에 있을 수 있으므로, `name`이 있는 파일도 적는다.
    fn member_of_original(&self, from: usize, original: &Target, name: &'a str, space: Space) -> Answer {
        match original {
            Target::Item { at, .. } => match &self.tree.definition(*at).kind {
                DefinitionKind::Enum { variants } if variants.contains(name) => original.clone().into(),
                _ => self.associated_with(*at, name, true),
            },
            _ => self.member(from, original, name, space),
        }
    }

    /// `impl`이 타입 `owner`에 더한 `name`. `counts_own`이 아니면, 타입과 같은 파일에서 더한 것은 따로 적지 않는다.
    fn associated_with(&self, owner: DefinitionAt, name: &str, counts_own: bool) -> Answer {
        let files = self.associated.files(owner, name).into_iter();
        let files = files.filter(|(file, _)| counts_own || *file != owner.file);
        let added = |(file, is_test_only)| Target::Member { owner, file, name: name.to_owned(), is_test_only };
        let targets: Vec<Target> = files.map(added).collect();
        if targets.is_empty() { Target::Given.into() } else { targets.into() }
    }

    /// 별칭 `at`의 원래 타입. 경로로 적은 타입이 아니거나 자기를 가리키면 `None`.
    fn original(&self, at: DefinitionAt, node: usize) -> Option<Target> {
        let DefinitionKind::Alias(Some(path)) = &self.tree.definition(at).kind else { return None };
        if self.open_aliases.borrow().contains(&at) {
            return None;
        }
        self.open_aliases.borrow_mut().push(at);
        let named = self.resolve(node, path, Space::Type, usize::MAX).targets.into_iter().next();
        let original = named.map(|named| self.unaliased(named));
        self.open_aliases.borrow_mut().pop();
        original.filter(|original| !self.is_alias(original))
    }

    fn is_alias(&self, target: &Target) -> bool {
        matches!(target, Target::Item { at, .. } if matches!(self.tree.definition(*at).kind, DefinitionKind::Alias(Some(_))))
    }

    /// 다른 타입에 붙인 이름이면 원래 타입.
    pub(super) fn unaliased(&self, target: Target) -> Target {
        match target {
            Target::Item { at, node } => self.original(at, node).unwrap_or(target),
            _ => target,
        }
    }
}
