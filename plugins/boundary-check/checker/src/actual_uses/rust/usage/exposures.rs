//! 파일의 함수나 타입이 밖에 드러내는 타입이 어디에 정의된 것인지 찾는다(규칙 3.4절).

use std::collections::{BTreeSet, HashSet};

use crate::actual_uses::rust::names::answers::Target;
use crate::actual_uses::rust::names::module_tree::{DefinitionAt, Instance};
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::{
    DefinitionKind, Exposer, FileCode, ImportedNames, ShownPlace, ShownType, Space, Visibility,
};
use crate::actual_uses::rust::usage::recorder::library_names;
use crate::actual_uses::use_list::uses::{ExposedType, TypeSource};
use crate::project_files::project_path::ProjectPath;

pub(super) struct Exposures<'a> {
    names: &'a NameSearch<'a>,
    /// 다시 내보낸 정의.
    passed_on: HashSet<DefinitionAt>,
    /// 안의 것을 모두 다시 내보낸 모듈의 자리.
    opened: HashSet<usize>,
}

impl<'a> Exposures<'a> {
    pub(super) fn new(names: &'a NameSearch<'a>) -> Self {
        let (mut passed_on, mut opened) = (HashSet::new(), HashSet::new());
        for instance in &names.tree.instances {
            for (scope, node) in names.tree.files[instance.file].scopes.iter().zip(&instance.nodes) {
                for import in scope.imports.iter().filter(|one| one.visibility != Visibility::Inherited) {
                    for target in names.brought_by(*node, import).into_iter().flat_map(|(_, found)| found.targets) {
                        match target {
                            Target::Item { at, .. } => {
                                passed_on.insert(at);
                            }
                            Target::Module(module) if import.names == ImportedNames::All => {
                                opened.insert(module);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        Self { names, passed_on, opened }
    }

    /// `instance`의 파일에서 테스트가 아닌 코드가 드러내는 타입.
    pub(super) fn of(&self, instance: &Instance) -> BTreeSet<ExposedType> {
        let code = &self.names.tree.files[instance.file];
        let Some(folder) = code.path.parent() else { return BTreeSet::new() };
        let mut found = BTreeSet::new();
        let exposers = code.exposers.iter().filter(|one| !one.is_test_only);
        for exposer in exposers.filter(|one| self.is_shown(instance, code, one, &folder)) {
            for (line, shown) in &exposer.types {
                for defined in self.sources(instance.nodes[exposer.scope], shown, &folder) {
                    let (file, name) = (code.path.clone(), exposer.name.clone());
                    found.insert(ExposedType { file, line: *line, name, defined, raised: false });
                }
            }
        }
        found
    }

    /// `exposer`가 파일이 있는 디렉터리의 밖에서 보이는지.
    fn is_shown(&self, instance: &Instance, code: &'a FileCode, exposer: &'a Exposer, folder: &ProjectPath) -> bool {
        let node = instance.nodes[exposer.scope];
        let leaves = |visibility| self.names.leaves(self.names.reach(node, visibility), folder);
        if !exposer.visibilities.iter().all(leaves) || !self.is_own_contract(instance, exposer) {
            return false;
        }
        let definition = match &exposer.owner {
            None => code.scopes[exposer.scope]
                .by_name
                .get(&exposer.name)
                .and_then(|found| found.first())
                .map(|index| DefinitionAt { file: instance.file, scope: exposer.scope, index: *index }),
            // `impl`에 적은 것은 그 타입이 보여야 보인다.
            Some(owner) => {
                let owner = self.names.resolve(node, owner, Space::Type, usize::MAX).targets.into_iter().next();
                match owner {
                    Some(Target::Item { at, node }) => {
                        let is_undocumented = self.names.tree.definition(at).is_undocumented;
                        if is_undocumented || !self.names.leaves(self.names.reach_of(at, node), folder) {
                            return false;
                        }
                        Some(at)
                    }
                    _ => None,
                }
            }
        };
        self.is_in_shown_module(instance, code, exposer.scope, definition, folder)
    }

    /// `trait`을 구현하며 정한 연관 타입은, 그 `trait`이 라이브러리의 것이거나 같은 파일에 있을 때만 이 파일이 드러내는 것으로
    /// 본다. 다른 파일의 `trait`이면 그 파일이 약속을 정한다.
    fn is_own_contract(&self, instance: &Instance, exposer: &'a Exposer) -> bool {
        let Some(path) = &exposer.implemented else { return true };
        let found = self.names.resolve(instance.nodes[exposer.scope], path, Space::Type, usize::MAX);
        found.targets.iter().all(|target| match target {
            Target::Item { at, .. } => at.file == instance.file,
            _ => true,
        })
    }

    /// `scope`를 담은, 같은 파일의 모듈이 모두 밖에서 보이는지. 안의 것을 다시 내보냈으면 모듈이 보이지 않아도 된다.
    fn is_in_shown_module(
        &self,
        instance: &Instance,
        code: &'a FileCode,
        scope: usize,
        definition: Option<DefinitionAt>,
        folder: &ProjectPath,
    ) -> bool {
        if definition.is_some_and(|at| self.passed_on.contains(&at)) {
            return true;
        }
        let mut inside = scope;
        while let Some(outer) = code.scopes[inside].parent {
            if self.opened.contains(&instance.nodes[inside]) {
                return true;
            }
            let is_this =
                |kind: &DefinitionKind| matches!(kind, DefinitionKind::Module { scope, .. } if *scope == inside);
            // 함수 안의 범위이면 모듈이 없다. 거기에 적은 정의는 밖에서 부를 수 없다.
            let module = code.scopes[outer].definitions.iter().find(|one| is_this(&one.kind));
            let reach = module.map(|one| self.names.reach(instance.nodes[outer], &one.visibility));
            if !reach.is_some_and(|reach| self.names.leaves(reach, folder)) {
                return false;
            }
            inside = outer;
        }
        true
    }

    /// 드러난 타입이 정의된 곳.
    fn sources(&self, node: usize, shown: &'a ShownType, folder: &ProjectPath) -> Vec<TypeSource> {
        let space = if shown.place == ShownPlace::Macro { Space::Macro } else { Space::Type };
        let found = self.names.resolve(node, &shown.path, space, usize::MAX);
        let mut sources = Vec::new();
        for target in found.along.into_iter().chain(found.targets) {
            match target {
                // 프로젝트의 매크로가 스스로 만드는 타입은 매크로를 펼쳐야 안다.
                Target::Item { .. } | Target::Unseen { .. } if shown.place == ShownPlace::Macro => {}
                Target::Item { at, node } => {
                    let is_undocumented = self.names.tree.definition(at).is_undocumented;
                    sources.push(TypeSource::File {
                        path: self.names.tree.files[at.file].path.clone(),
                        hidden: is_undocumented || !self.names.leaves(self.names.reach_of(at, node), folder),
                    });
                }
                Target::Unseen { file, .. } => sources.push(TypeSource::File { path: file, hidden: false }),
                Target::Library(name)
                    if shown.place == ShownPlace::Type && self.names.language.holds_any_value(&name) =>
                {
                    sources.push(TypeSource::Untyped);
                }
                Target::Library(library) => {
                    sources.extend(library_names(&library).map(|name| TypeSource::Library(name.to_owned())));
                }
                _ => {}
            }
        }
        sources
    }
}
