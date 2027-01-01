//! 프로젝트의 Python 파일을 모두 읽어, 쓰는 것을 사용 목록으로 돌려준다.

use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroUsize};
use std::panic::resume_unwind;
use std::thread;

use crate::actual_uses::python::libraries::known_libraries::KnownLibraries;
use crate::actual_uses::python::names::definitions::Definitions;
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::python::source::bound_names::{ModuleName, imported_modules};
use crate::actual_uses::python::source::source_file::{SourceFile, Unreadable};
use crate::actual_uses::python::usage::code_walk::findings;
use crate::actual_uses::python::usage::stub_types::shown_by_code;
use crate::actual_uses::python::usage::type_names::shown_by_variables;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{Unresolved, UseList};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 파일을 스레드마다 나눠 읽는다. 파일끼리 상관없이 읽을 수 있고, 걸리는 시간의 많은 부분이 여기에 들기 때문이다.
fn read_all<'a>(
    files: &ProjectFiles,
    paths: &[&'a ProjectPath],
) -> Vec<(&'a ProjectPath, Result<SourceFile, Unreadable>)> {
    let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let share = paths.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let read = |part: &[&'a ProjectPath]| {
            part.iter().map(|path| (*path, SourceFile::read(files, path))).collect::<Vec<_>>()
        };
        let running: Vec<_> = paths.chunks(share).map(|part| scope.spawn(move || read(part))).collect();
        running.into_iter().flat_map(|one| one.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// `files`의 Python 코드가 쓰는 파일과 라이브러리, 밖에 드러내는 타입, 그리고 `states`에 적은 상태의 이름이 나오는 곳. 읽지 못한 파일과
/// 무엇을 쓰는지 알아내지 못한 곳은 까닭과 함께 `unresolved`에 적는다.
#[must_use]
pub fn uses(files: &ProjectFiles, states: &BTreeSet<String>) -> UseList {
    let mut modules = ModuleFiles::new(files);
    let mut list = UseList::default();
    let mut sources = Vec::new();
    for (path, read) in read_all(files, &modules.iter().collect::<Vec<_>>()) {
        match read {
            Ok(source) => {
                list.read_files.insert(path.clone());
                sources.push(source);
            }
            Err(error) => {
                list.unresolved.insert(Unresolved { file: path.clone(), line: error.line, reason: error.reason });
            }
        }
    }
    // 라이브러리와 이름이 같은 모듈을 가리려면, 어느 디렉터리를 기준으로 무엇을 불러오는지 먼저 모두 보아야 한다.
    let imports: Vec<(&ProjectPath, ModuleName)> = sources
        .iter()
        .flat_map(|source| imported_modules(source.body()).into_iter().map(|name| (&source.path, name)))
        .collect();
    let libraries = KnownLibraries::read(files);
    for (file, reason) in libraries.unreadable() {
        let reason = format!("the list of dependencies cannot be read ({reason})");
        list.unresolved.insert(Unresolved { file: file.clone(), line: None, reason });
    }
    modules.learn(&imports, &libraries);
    let definitions = Definitions::new(files, &modules, libraries, &sources);
    let state_names = StateNames::new(states);
    let mut unlisted: BTreeMap<String, (ProjectPath, NonZeroU32)> = BTreeMap::new();
    let mut type_variables = BTreeSet::new();
    for source in &sources {
        let found = findings(source, &modules, &definitions, &state_names);
        list.extend(found.list);
        type_variables.extend(found.type_variables);
        for (name, line) in found.unlisted {
            unlisted.entry(name).or_insert_with(|| (source.path.clone(), line));
        }
    }
    list.exposed_types.extend(shown_by_variables(type_variables, &modules, &definitions, &state_names));
    list.exposed_types = shown_by_code(list.exposed_types, &modules, &definitions);
    for (name, (file, line)) in unlisted {
        let reason = format!(
            "`{name}` is not in the project, the standard library or a list of dependencies such as `pyproject.toml` \
             (if it is a library listed under another name, add the comment `# import {name}` to the line that lists it)"
        );
        list.unresolved.insert(Unresolved { file, line: Some(line), reason });
    }
    list
}
