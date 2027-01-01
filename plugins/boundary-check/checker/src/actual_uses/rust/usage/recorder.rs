//! 파일 하나에서 찾은 것을 사용 목록의 모양으로 모은다.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use crate::actual_uses::rust::names::answers::{Resolved, Target};
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::keep_first;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{FileUse, LibraryUse, StateMention, Unresolved, UseList, UsedItem};
use crate::project_files::project_path::ProjectPath;

/// 무엇을 쓰는 곳.
#[derive(Clone, Copy)]
pub(super) struct Place {
    pub(super) line: NonZeroU32,
    /// 테스트할 때만 컴파일되는 코드인지.
    pub(super) is_test: bool,
}

/// 쓰는 쪽과 쓰이는 쪽이 테스트할 때만 컴파일되는지.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct InTests {
    user: bool,
    used: bool,
}

pub(super) struct Recorder<'a> {
    user: &'a ProjectPath,
    names: &'a NameSearch<'a>,
    state_names: &'a StateNames<'a>,
    /// 쓰는 이름마다 처음 나오는 줄.
    items: BTreeMap<(ProjectPath, UsedItem, InTests), NonZeroU32>,
    /// 어느 이름을 쓰는지 모르는 채로 쓰는 파일마다 처음 나오는 줄.
    whole: BTreeMap<(ProjectPath, InTests), NonZeroU32>,
    /// 경로로 불러온 파일마다 처음 나오는 줄.
    loaded: BTreeMap<(ProjectPath, InTests), NonZeroU32>,
    /// `use`로 가져온 모듈의 파일마다 처음 나오는 줄.
    imported: BTreeMap<(ProjectPath, InTests), NonZeroU32>,
    /// 그 안의 이름을 쓰려고 거쳐 간 모듈의 파일과, 거쳐 간 코드가 테스트인지.
    passed: BTreeSet<(ProjectPath, bool)>,
    libraries: BTreeMap<String, NonZeroU32>,
    /// 이름이 나온 상태마다 처음 나오는 줄.
    states: BTreeMap<String, NonZeroU32>,
    unlisted: BTreeMap<String, NonZeroU32>,
    /// 알아내지 못한 까닭마다 처음 나오는 줄.
    unresolved: BTreeMap<String, NonZeroU32>,
}

/// 파일 하나에서 찾은 것.
pub(in crate::actual_uses::rust) struct FileFindings {
    pub(in crate::actual_uses::rust) list: UseList,
    /// 프로젝트에도 의존에도 없는 크레이트의 이름과, 처음 나오는 줄.
    pub(in crate::actual_uses::rust) unlisted: BTreeMap<String, NonZeroU32>,
}

impl<'a> Recorder<'a> {
    pub(super) fn new(user: &'a ProjectPath, names: &'a NameSearch<'a>, state_names: &'a StateNames<'a>) -> Self {
        Self {
            user,
            names,
            state_names,
            items: BTreeMap::new(),
            whole: BTreeMap::new(),
            loaded: BTreeMap::new(),
            imported: BTreeMap::new(),
            passed: BTreeSet::new(),
            libraries: BTreeMap::new(),
            states: BTreeMap::new(),
            unlisted: BTreeMap::new(),
            unresolved: BTreeMap::new(),
        }
    }

    /// `place`에서, `node`에 적힌 경로가 `found`를 가리킨다고 적는다.
    pub(super) fn resolved(&mut self, place: Place, node: usize, found: &Resolved) {
        self.pass(place, found);
        found.along.iter().chain(&found.targets).for_each(|target| self.target(place, node, target));
    }

    /// 거쳐 간 모듈만 적는다.
    pub(super) fn pass(&mut self, place: Place, found: &Resolved) {
        found.passed.iter().for_each(|module| self.pass_module(place, *module));
    }

    /// `module`을 거쳐 그 안의 이름을 쓴다고 적는다.
    pub(super) fn pass_module(&mut self, place: Place, module: usize) {
        self.passed.extend(self.names.tree.file_of(module).map(|file| (file.clone(), place.is_test)));
    }

    /// `place`의 `use`가 모듈을 가져온다고 적는다. 그 안의 이름을 쓰지 않을 때만 모듈의 파일을 쓰는 것으로 본다.
    pub(super) fn imported_module(&mut self, place: Place, module: usize) {
        if let Some(file) = self.names.tree.file_of(module) {
            let in_tests = self.in_tests(place, file, false);
            keep_first(&mut self.imported, (file.clone(), in_tests), place.line);
        }
    }

    /// `place`에서 `file`의 것을 쓸 때, 양쪽이 테스트인지. `is_test_item`은 쓰이는 것이 테스트할 때만 컴파일되는 곳에 정의되었는지다.
    /// 그런 것을 쓰는 코드도 테스트할 때만 컴파일된다(예: 문장에 붙인 `#[cfg(test)]`, 조건마다 다르게 정의한 것).
    fn in_tests(&self, place: Place, file: &ProjectPath, is_test_item: bool) -> InTests {
        let used = is_test_item || self.names.tree.is_only_for_tests(file);
        InTests { user: place.is_test || used, used }
    }

    /// `place`에서 `target`을 쓴다고 적는다.
    pub(super) fn target(&mut self, place: Place, node: usize, target: &Target) {
        let files = &self.names.tree.files;
        let line = place.line;
        match target {
            Target::Item { at, node: defined } => {
                let definition = self.names.tree.definition(*at);
                let is_visible = self.names.is_visible(self.names.reach_of(*at, *defined), Some(node));
                let hidden = definition.is_undocumented || !is_visible;
                let item = UsedItem { name: definition.name.clone(), hidden };
                self.item(place, files[at.file].path.clone(), item, definition.is_test_only);
            }
            Target::Member { owner, file, name, is_test_only } => {
                let name = format!("{}::{name}", self.names.tree.definition(*owner).name);
                self.item(place, files[*file].path.clone(), UsedItem { name, hidden: false }, *is_test_only);
            }
            Target::Unseen { file, name } => {
                self.item(place, file.clone(), UsedItem { name: name.clone(), hidden: false }, false);
            }
            Target::Module(module) => {
                if let Some(file) = self.names.tree.file_of(*module) {
                    self.whole_file(place, file.clone());
                }
            }
            Target::Library(library) => {
                for name in library_names(library) {
                    self.state_name(line, name);
                    keep_first(&mut self.libraries, name.to_owned(), line);
                }
            }
            Target::Given => {}
            Target::Unlisted(name) => keep_first(&mut self.unlisted, name.clone(), line),
            Target::Unknown { file, reason } => {
                // 다른 파일의 모듈을 이어 주는 파일이면, 없는 이름은 없어진 모듈일 수도 있어 그 파일을 쓰는 것인지 알 수 없다.
                if let Some(file) = file.as_ref().filter(|file| !self.names.tree.leads_to_files(file)) {
                    self.whole_file(place, file.clone());
                }
                if let Some(reason) = reason {
                    self.unresolved(line, reason.clone());
                }
            }
        }
    }

    fn item(&mut self, place: Place, file: ProjectPath, item: UsedItem, is_test_item: bool) {
        let in_tests = self.in_tests(place, &file, is_test_item);
        keep_first(&mut self.items, (file, item, in_tests), place.line);
    }

    fn whole_file(&mut self, place: Place, file: ProjectPath) {
        let in_tests = self.in_tests(place, &file, false);
        keep_first(&mut self.whole, (file, in_tests), place.line);
    }

    /// `place`에서 `file`을 경로로 불러온다고 적는다.
    pub(super) fn loaded(&mut self, place: Place, file: ProjectPath) {
        let in_tests = self.in_tests(place, &file, false);
        keep_first(&mut self.loaded, (file, in_tests), place.line);
    }

    /// 파일 `file`에 정의된 `name`을 쓴다고 적는다.
    pub(super) fn named(&mut self, place: Place, file: usize, name: &str) {
        let item = UsedItem { name: name.to_owned(), hidden: false };
        self.item(place, self.names.tree.files[file].path.clone(), item, false);
    }

    /// `line`에 나온 이름 `name`이 소유하는 상태의 이름이면 적는다.
    pub(super) fn state_name(&mut self, line: NonZeroU32, name: &str) {
        for state in self.state_names.named(name) {
            keep_first(&mut self.states, state.to_owned(), line);
        }
    }

    pub(super) fn state(&mut self, line: NonZeroU32, state: &str) {
        keep_first(&mut self.states, state.to_owned(), line);
    }

    pub(super) fn unresolved(&mut self, line: NonZeroU32, reason: String) {
        keep_first(&mut self.unresolved, reason, line);
    }

    pub(super) fn finish(mut self) -> FileFindings {
        let user = self.user;
        let mut list = UseList::default();
        let file_use = |used, item, line, in_tests: InTests| {
            let (user_is_test, used_is_test) = (in_tests.user, in_tests.used);
            FileUse { user_is_test, used_is_test, ..FileUse::new(user.clone(), line, used, item) }
        };
        let named: BTreeSet<(ProjectPath, bool)> =
            self.items.keys().map(|(used, _, in_tests)| (used.clone(), in_tests.user)).collect();
        for ((used, item, in_tests), line) in self.items {
            list.uses.insert(file_use(used, Some(item), line, in_tests));
        }
        // 가져온 모듈을 거쳐 이름을 썼으면 쓴 것은 그 이름이다. 그런 이름이 없으면 모듈을 통째로 쓴 것으로 본다.
        for ((module, in_tests), line) in self.imported {
            let key = (module, in_tests.user);
            if !self.passed.contains(&key) {
                keep_first(&mut self.whole, (key.0, in_tests), line);
            }
        }
        // 그 파일의 이름을 쓴 곳이 있으면, 무엇을 쓰는지 이미 적었다.
        self.whole.retain(|(used, in_tests), _| !named.contains(&(used.clone(), in_tests.user)));
        // 불러오는 것은 이름을 쓰는 것과 따로 적는다. 그래야 불러온 줄을 알릴 수 있다.
        for (loaded, line) in self.loaded {
            keep_first(&mut self.whole, loaded, line);
        }
        for ((used, in_tests), line) in self.whole {
            list.uses.insert(file_use(used, None, line, in_tests));
        }
        list.uses.retain(|one| one.used != *user);
        let libraries = self.libraries.into_iter();
        list.libraries = libraries.map(|(library, line)| LibraryUse { user: user.clone(), line, library }).collect();
        list.states =
            self.states.into_iter().map(|(state, line)| StateMention { file: user.clone(), line, state }).collect();
        let unresolved = self.unresolved.into_iter();
        list.unresolved =
            unresolved.map(|(reason, line)| Unresolved { file: user.clone(), line: Some(line), reason }).collect();
        FileFindings { list, unlisted: self.unlisted }
    }
}

/// 인터페이스 파일에 `serde::de`처럼 어느 깊이로 적어도 맞게, 라이브러리의 이름을 앞부분마다 하나씩 돌려준다.
pub(super) fn library_names(library: &str) -> impl Iterator<Item = &str> {
    library.match_indices("::").map(|(at, _)| at).chain([library.len()]).map(|end| &library[..end])
}
