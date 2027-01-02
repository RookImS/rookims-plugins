//! 프로젝트의 Rust 파일을 모두 읽어, 쓰는 것을 사용 목록으로 돌려준다.

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::panic::resume_unwind;
use std::thread::{self, Scope, ScopedJoinHandle};

use crate::actual_uses::rust::names::module_tree::{Instance, ModuleTree};
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::packages::project_packages::ProjectPackages;
use crate::actual_uses::rust::source::file_code::FileCode;
use crate::actual_uses::rust::source::language_names::LanguageNames;
use crate::actual_uses::rust::source::source_file::{self, Unreadable};
use crate::actual_uses::rust::usage::file_findings::Project;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{Statement, Unresolved, UseList};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

const EXTENSION: &str = "rs";
/// 코드를 읽고 이름을 찾는 스레드의 스택. 괄호가 깊이 겹친 코드나 이름을 여러 번 이어서 다시 내보낸 코드에서 넘치지 않게 넉넉히
/// 잡는다. 쓰는 만큼만 메모리를 차지한다.
const STACK_BYTES: usize = 256 * 1024 * 1024;

/// 스택이 넉넉한 스레드에서 `work`를 시작한다.
fn start<'scope, T: Send + 'scope>(
    scope: &'scope Scope<'scope, '_>,
    work: impl FnOnce() -> T + Send + 'scope,
) -> io::Result<ScopedJoinHandle<'scope, T>> {
    thread::Builder::new().stack_size(STACK_BYTES).spawn_scoped(scope, work)
}

fn finish<T>(running: ScopedJoinHandle<'_, T>) -> T {
    running.join().unwrap_or_else(|panic| resume_unwind(panic))
}

/// 파일을 스레드마다 나눠 읽는다. 파일끼리 상관없이 읽을 수 있고, 걸리는 시간의 많은 부분이 여기에 들기 때문이다.
fn read_all(
    files: &ProjectFiles,
    paths: &[ProjectPath],
    language: &LanguageNames,
    state_names: &StateNames,
) -> Vec<Result<FileCode, Unreadable>> {
    let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let share = paths.len().div_ceil(workers).max(1);
    let read = |part: &[ProjectPath]| {
        part.iter().map(|path| source_file::read(files, path, language, state_names)).collect::<Vec<_>>()
    };
    thread::scope(|scope| {
        let running: Vec<_> = paths.chunks(share).map(|part| (part, start(scope, move || read(part)))).collect();
        // 스레드를 더 만들 수 없으면 여기에서 읽는다.
        running.into_iter().flat_map(|(part, one)| one.map_or_else(|_| read(part), finish)).collect()
    })
}

/// `files`의 Rust 코드가 쓰는 파일과 라이브러리, 밖에 드러내는 타입, 그리고 `states`에 적은 상태의 이름이 나오는 곳. 읽지 못한
/// 파일과 무엇을 쓰는지 알아내지 못한 곳은 까닭과 함께 `unresolved`에 적는다.
#[must_use]
pub fn uses(files: &ProjectFiles, states: &BTreeSet<String>) -> UseList {
    let find = || find_uses(files, states);
    thread::scope(|scope| start(scope, find).map_or_else(|_| find(), finish))
}

/// 프로젝트의 Rust 코드를 모두 읽는다. 읽은 파일과 읽지 못한 파일은 `list`에 적는다.
fn read_code(
    files: &ProjectFiles,
    packages: &ProjectPackages,
    language: &LanguageNames,
    state_names: &StateNames,
    list: &mut UseList,
) -> Vec<FileCode> {
    let mut read = Vec::new();
    let mut tried: BTreeSet<ProjectPath> = BTreeSet::new();
    let mut to_read: Vec<ProjectPath> =
        files.iter().filter(|path| path.extension() == Some(EXTENSION)).cloned().collect();
    while !to_read.is_empty() {
        for (path, result) in to_read.iter().zip(read_all(files, &to_read, language, state_names)) {
            match result {
                Ok(code) => {
                    list.read_files.insert(path.clone());
                    let statement = |[first_line, last_line]: &[NonZeroU32; 2]| Statement {
                        file: path.clone(),
                        first_line: *first_line,
                        last_line: *last_line,
                    };
                    list.statements.extend(code.statements.iter().map(statement));
                    read.push(code);
                }
                Err(Unreadable { line, reason }) => {
                    list.unresolved.insert(Unresolved { file: path.clone(), line, reason });
                }
            }
        }
        tried.extend(to_read);
        // `include!`나 `#[path]`로 불러온 파일은 확장자가 무엇이든 코드다. 그 파일이 또 다른 파일을 불러올 수 있다.
        let loaded = ModuleTree::new(files, packages, &read).not_read;
        to_read = files.iter().filter(|path| loaded.contains(path) && !tried.contains(path)).cloned().collect();
    }
    read
}

fn find_uses(files: &ProjectFiles, states: &BTreeSet<String>) -> UseList {
    let language = LanguageNames::load();
    let state_names = StateNames::new(states);
    let mut list = UseList::default();
    let packages = ProjectPackages::read(files);
    for (file, reason) in packages.problems() {
        list.unresolved.insert(Unresolved { file: file.clone(), line: None, reason: reason.clone() });
    }
    let read = read_code(files, &packages, &language, &state_names, &mut list);
    let tree = ModuleTree::new(files, &packages, &read);
    for note in &tree.missing {
        let file = read[note.file].path.clone();
        list.unresolved.insert(Unresolved { file, line: Some(note.line), reason: note.found.clone() });
    }
    let names = NameSearch::new(tree, &language);
    let project = Project::new(files, &names, &state_names);
    let mut by_file: BTreeMap<usize, Vec<&Instance>> = BTreeMap::new();
    for instance in &names.tree.instances {
        by_file.entry(instance.file).or_default().push(instance);
    }
    let mut unlisted: BTreeMap<String, (ProjectPath, NonZeroU32)> = BTreeMap::new();
    for (number, instances) in by_file {
        let found = project.findings(number, &instances);
        list.extend(found.list);
        for (name, line) in found.unlisted {
            unlisted.entry(name).or_insert_with(|| (read[number].path.clone(), line));
        }
    }
    for (name, (file, line)) in unlisted {
        let reason = format!(
            "`{name}` is not in the project, the standard library or the dependencies in `Cargo.toml` (if a package \
             provides it under another name, list it as `{name} = {{ package = \"...\" }}`)"
        );
        list.unresolved.insert(Unresolved { file, line: Some(line), reason });
    }
    list
}
