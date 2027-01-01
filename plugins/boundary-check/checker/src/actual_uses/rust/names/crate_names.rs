//! 크레이트의 이름이 프로젝트의 크레이트인지, 라이브러리인지 찾는다.

use crate::actual_uses::rust::names::answers::{Guess, Target};
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::packages::project_packages::Extern;
use crate::actual_uses::rust::source::file_code::{ImportedNames, Space};

impl<'a> NameSearch<'a> {
    /// `node`에서 `name`으로 부르는 크레이트. 선언해야 부를 수 있는 크레이트를 선언하지 않았어도 돌려준다.
    pub(super) fn outside(&self, node: usize, name: &str) -> Option<Target> {
        let to_declare = || self.language.offers_crate(name).then(|| Target::Library(name.to_owned()));
        self.known_crate(node, name).or_else(to_declare)
    }

    /// `node`에서 `name`으로 부를 수 있는 것이 확실한 크레이트.
    pub(super) fn known_crate(&self, node: usize, name: &str) -> Option<Target> {
        let krate = &self.tree.crates[self.tree.nodes[node].krate];
        match krate.outside(name) {
            Some(Extern::Project(file)) => {
                let unread = Target::Unknown { file: Some(file.clone()), reason: None };
                return Some(self.tree.library_root(file).map_or(unread, Target::Module));
            }
            Some(Extern::Library) => return Some(Target::Library(name.to_owned())),
            None => {}
        }
        // 크레이트의 시작 자리에서 `extern crate`로 붙인 이름은 어디에서나 부를 수 있다.
        let bound = self.tree.scopes(krate.root).flat_map(|(_, _, scope)| &scope.imports);
        let bound = bound.filter(|one| one.is_crate && matches!(&one.names, ImportedNames::One(own) if own == name));
        for original in bound.filter_map(|one| one.path.names.first()) {
            if original == "self" {
                return Some(Target::Module(krate.root));
            }
            if original != name {
                return self.outside(node, original);
            }
        }
        self.language.has_crate(name).then(|| Target::Library(name.to_owned()))
    }

    pub(super) fn outside_or_unlisted(&self, node: usize, name: &str) -> Target {
        self.outside(node, name).unwrap_or_else(|| Target::Unlisted(name.to_owned()))
    }

    /// `#[macro_use] extern crate`로 매크로를 모두 가져온 크레이트의 매크로 `name`.
    pub(super) fn macros_of_crates(&self, node: usize, name: &'a str) -> Vec<(Guess, Target)> {
        let root = self.root_of(node);
        let leaking = self.tree.scopes(root).flat_map(|(_, _, scope)| &scope.imports).filter(|one| one.leaks_macros);
        let mut found = Vec::new();
        for original in leaking.filter_map(|one| one.path.names.first()) {
            match self.outside(node, original) {
                Some(Target::Library(library)) => {
                    found.push((Guess::InUnknown, Target::Library(format!("{library}::{name}"))));
                }
                Some(Target::Module(module)) => {
                    let macros = self.names_in(module, name, Space::Macro).answer().targets.into_iter();
                    found.extend(macros.map(|one| (Guess::WrittenInMacro, one)));
                }
                _ => {}
            }
        }
        found
    }
}
