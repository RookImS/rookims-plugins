//! `impl`이 타입에 더한 이름이 어느 파일에 있는지 안다. 타입과 다른 파일에서 더한 함수를 `타입::함수`로 쓰면, 그 파일도 쓰는
//! 것이다.

use std::collections::{BTreeMap, HashMap};

use crate::actual_uses::rust::names::answers::Target;
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::Space;

#[derive(Default)]
pub(in crate::actual_uses::rust) struct Associated<'a> {
    /// 타입마다, 더한 이름과 그 이름을 더한 `impl`이 있는 파일의 번호.
    files: HashMap<DefinitionAt, HashMap<&'a str, Providers>>,
}

/// 파일의 번호마다, 거기에서 더한 것이 테스트할 때만 컴파일되는 것뿐인지.
type Files = BTreeMap<usize, bool>;

#[derive(Default)]
struct Providers {
    own: Files,
    from_traits: Files,
}

impl<'a> Associated<'a> {
    /// 프로젝트의 모든 `impl`에서 읽는다.
    pub(in crate::actual_uses::rust) fn read(names: &NameSearch<'a>) -> Self {
        let mut associated = Self::default();
        for instance in &names.tree.instances {
            for one in &names.tree.files[instance.file].implementations {
                let owner = names.resolve(instance.nodes[one.scope], &one.owner, Space::Type, usize::MAX);
                for at in owner.targets.into_iter().filter_map(|target| names.underlying(target)) {
                    let known = associated.files.entry(at).or_default();
                    for (member, is_test_only) in &one.members {
                        let providers = known.entry(member).or_default();
                        let files = if one.is_own { &mut providers.own } else { &mut providers.from_traits };
                        *files.entry(instance.file).or_insert(true) &= is_test_only;
                    }
                }
            }
        }
        associated
    }

    /// 타입 `owner`의 `name`이 있는 파일. `trait`마다 같은 이름을 더할 수 있으므로, 그럴 때는 어느 것인지 알 수 없어 비워 둔다.
    pub(super) fn files(&self, owner: DefinitionAt, name: &str) -> Files {
        let Some(providers) = self.files.get(&owner).and_then(|members| members.get(name)) else { return Files::new() };
        if !providers.own.is_empty() {
            return providers.own.clone();
        }
        if providers.from_traits.len() == 1 { providers.from_traits.clone() } else { Files::new() }
    }
}

impl NameSearch<'_> {
    /// `target`이 다른 타입에 붙인 이름이면 원래 타입까지 따라간다.
    fn underlying(&self, target: Target) -> Option<DefinitionAt> {
        match self.unaliased(target) {
            Target::Item { at, .. } => Some(at),
            _ => None,
        }
    }
}
