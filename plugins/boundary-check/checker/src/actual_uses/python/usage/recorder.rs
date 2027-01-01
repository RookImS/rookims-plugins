//! 파일 하나에서 찾은 것을 사용 목록의 모양으로 모은다.

use std::collections::{BTreeMap, BTreeSet};
use std::num::NonZeroU32;

use crate::actual_uses::python::names::definitions::{DefinedName, Definitions, Target};
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{
    ExposedType, FileMention, FileUse, LibraryUse, StateMention, TypeSource, Unresolved, UseList, UsedItem,
};
use crate::project_files::project_path::ProjectPath;

pub(super) struct Recorder<'a> {
    user: &'a ProjectPath,
    definitions: &'a Definitions<'a>,
    state_names: &'a StateNames<'a>,
    /// 쓰는 이름마다 처음 나오는 줄.
    items: BTreeMap<(ProjectPath, UsedItem), NonZeroU32>,
    /// 통째로 쓴 모듈의 파일마다 처음 나오는 줄.
    whole: BTreeMap<ProjectPath, NonZeroU32>,
    /// 임포트 문에 적은 모듈의 파일마다 처음 나오는 줄.
    imported: BTreeMap<ProjectPath, NonZeroU32>,
    /// 그 안의 이름을 쓰려고 거쳐 간 모듈의 파일.
    passed: BTreeSet<ProjectPath>,
    /// 글로 이름만 적은 모듈의 파일마다 처음 나오는 줄.
    mentioned: BTreeMap<ProjectPath, NonZeroU32>,
    libraries: BTreeMap<String, NonZeroU32>,
    /// 이름이 나온 상태마다 처음 나오는 줄.
    states: BTreeMap<String, NonZeroU32>,
    unlisted: BTreeMap<String, NonZeroU32>,
    exposed: BTreeSet<ExposedType>,
    pub(super) type_variables: BTreeSet<DefinedName>,
    unresolved: Vec<Unresolved>,
}

/// 파일 하나에서 찾은 것.
pub(in crate::actual_uses::python) struct FileFindings {
    pub(in crate::actual_uses::python) list: UseList,
    /// 프로젝트에도 라이브러리의 목록에도 없는 최상위 이름과, 처음 나오는 줄.
    pub(in crate::actual_uses::python) unlisted: BTreeMap<String, NonZeroU32>,
    /// 타입으로 쓴 변수(예: `Cost = dict[str, Money]`). 어느 변수가 타입인지는 쓰는 곳을 모두 보아야 알므로, 그 변수가 드러내는 타입은
    /// 파일을 모두 본 뒤에 찾는다.
    pub(in crate::actual_uses::python) type_variables: BTreeSet<DefinedName>,
}

impl<'a> Recorder<'a> {
    pub(super) fn new(user: &'a ProjectPath, project: &'a Project<'a>) -> Self {
        Self {
            user,
            definitions: project.definitions,
            state_names: project.state_names,
            items: BTreeMap::new(),
            whole: BTreeMap::new(),
            imported: BTreeMap::new(),
            passed: BTreeSet::new(),
            mentioned: BTreeMap::new(),
            libraries: BTreeMap::new(),
            states: BTreeMap::new(),
            unlisted: BTreeMap::new(),
            exposed: BTreeSet::new(),
            type_variables: BTreeSet::new(),
            unresolved: Vec::new(),
        }
    }

    /// `line`의 임포트 문이 `target`을 가져온다고 적는다.
    pub(super) fn import(&mut self, line: NonZeroU32, target: &Target) {
        match target {
            Target::Module(Module::File(file)) => first(&mut self.imported, file.clone(), line),
            other => self.target(line, other),
        }
    }

    /// `file`의 모듈을 거쳐 그 안의 이름을 쓴다고 적는다.
    pub(super) fn pass(&mut self, file: ProjectPath) {
        self.passed.insert(file);
    }

    /// `line`에 모듈 `module`의 이름을 글로 적었다고 적는다.
    pub(super) fn mention(&mut self, line: NonZeroU32, module: Module) {
        match module {
            Module::File(file) => first(&mut self.mentioned, file, line),
            // 불러와도 실행되는 파일이 없다.
            Module::Folder(_) => {}
        }
    }

    /// `line`에서 `target`을 쓴다고 적는다.
    pub(super) fn target(&mut self, line: NonZeroU32, target: &Target) {
        match target {
            Target::Defined { file, name, .. } => {
                self.name(line, name);
                let item = UsedItem { name: name.clone(), hidden: self.definitions.hides(file, name) };
                first(&mut self.items, (file.clone(), item), line);
            }
            Target::Module(Module::File(file)) => first(&mut self.whole, file.clone(), line),
            // 불러와도 실행되는 파일이 없다.
            Target::Module(Module::Folder(_)) => {}
            // 인터페이스 파일에 `google.cloud`처럼 어느 깊이로 적어도 맞게, 앞부분마다 하나씩 적는다.
            Target::Library(library) => {
                let ends = library.match_indices('.').map(|(at, _)| at).chain([library.len()]);
                for name in ends.map(|end| &library[..end]) {
                    self.name(line, name);
                    first(&mut self.libraries, name.to_owned(), line);
                }
            }
            Target::Unlisted(name) => first(&mut self.unlisted, name.clone(), line),
            Target::Unknown { reason, file } => {
                if let Some(file) = file {
                    first(&mut self.whole, file.clone(), line);
                }
                self.unresolved(line, reason.clone());
            }
        }
    }

    /// `line`에 나온 이름 `name`이 소유하는 상태의 이름이면 적는다.
    pub(super) fn name(&mut self, line: NonZeroU32, name: &str) {
        for state in self.state_names.named(name) {
            first(&mut self.states, state.to_owned(), line);
        }
    }

    /// `line`에서 시작하는 문자열 `text`에 소유하는 상태의 이름이 나오면 적는다.
    pub(super) fn text(&mut self, line: NonZeroU32, text: &str) {
        for state in self.state_names.written_in(text) {
            first(&mut self.states, state.to_owned(), line);
        }
    }

    /// `line`에서 `name`이 `defined`의 타입을 드러낸다고 적는다. `raised`는 직접 내는 예외인지다.
    pub(super) fn expose(&mut self, line: NonZeroU32, name: &str, defined: TypeSource, raised: bool) {
        let (file, name) = (self.user.clone(), name.to_owned());
        self.exposed.insert(ExposedType { file, line, name, defined, raised });
    }

    /// 지금까지 찾은, 드러난 타입과 타입으로 쓴 변수.
    pub(super) fn shown(self) -> (BTreeSet<ExposedType>, BTreeSet<DefinedName>) {
        (self.exposed, self.type_variables)
    }

    pub(super) fn unresolved(&mut self, line: NonZeroU32, reason: String) {
        self.unresolved.push(Unresolved { file: self.user.clone(), line: Some(line), reason });
    }

    pub(super) fn finish(mut self) -> FileFindings {
        let user = self.user;
        let mut list = UseList::default();
        for ((used, item), line) in self.items {
            list.uses.insert(FileUse::new(user.clone(), line, used, Some(item)));
        }
        // 임포트한 모듈을 거쳐 이름을 썼으면 쓴 것은 그 이름이다. 그런 이름이 없으면 모듈을 통째로 쓴 것으로 본다.
        for (module, line) in self.imported.into_iter().filter(|(module, _)| !self.passed.contains(module)) {
            first(&mut self.whole, module, line);
        }
        for (used, line) in self.whole {
            // 그 모듈의 이름을 쓴 곳이 있으면, 무엇을 쓰는지 이미 적었다.
            if !list.uses.iter().any(|one| one.used == used) {
                list.uses.insert(FileUse::new(user.clone(), line, used, None));
            }
        }
        list.uses.retain(|one| one.used != *user);
        let mentioned = self.mentioned.into_iter().filter(|(mentioned, _)| mentioned != user);
        list.mentioned_files = mentioned
            .map(|(mentioned, line)| FileMention { file: user.clone(), line, mentioned, user_is_test: false })
            .collect();
        list.libraries = self
            .libraries
            .into_iter()
            .map(|(library, line)| LibraryUse { user: user.clone(), line, library })
            .collect();
        list.states =
            self.states.into_iter().map(|(state, line)| StateMention { file: user.clone(), line, state }).collect();
        list.exposed_types = self.exposed;
        list.unresolved = self.unresolved.into_iter().collect();
        FileFindings { list, unlisted: self.unlisted, type_variables: self.type_variables }
    }
}

impl FileFindings {
    /// `file`의 docstring에 적은 예시에서 찾은 `examples`를 더한다. 예시를 테스트로 실행하는지, 설명으로만 적었는지는 코드만 보아서는 알 수
    /// 없으므로, 예시가 쓰는 파일은 테스트가 글로 이름만 적은 파일로 본다. 상태의 이름 말고는 더 넣지 않는다. 설명에는 지어낸 이름도 적어,
    /// 찾지 못한 것까지 알리면 대부분 틀린다.
    pub(super) fn with_examples(mut self, file: &ProjectPath, examples: UseList) -> Self {
        let used = examples.uses.into_iter().map(|one| (one.used, one.line));
        let mentioned = examples.mentioned_files.into_iter().map(|one| (one.mentioned, one.line));
        let mut lines = BTreeMap::new();
        for (mentioned, line) in used.chain(mentioned) {
            first(&mut lines, mentioned, line);
        }
        self.list.mentioned_files.extend(lines.into_iter().map(|(mentioned, line)| FileMention {
            file: file.clone(),
            line,
            mentioned,
            user_is_test: true,
        }));
        self.list.states.extend(examples.states);
        self
    }
}

/// `key`가 처음 나오는 줄만 남긴다.
fn first<K: Ord>(lines: &mut BTreeMap<K, NonZeroU32>, key: K, line: NonZeroU32) {
    lines.entry(key).and_modify(|known| *known = line.min(*known)).or_insert(line);
}
