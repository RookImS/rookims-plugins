//! 프로젝트의 Python 파일을 모두 읽어, 쓰는 것을 사용 목록으로 돌려준다.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::num::{NonZeroU32, NonZeroUsize};
use std::panic::resume_unwind;
use std::{slice, thread};

use crate::actual_uses::python::libraries::known_libraries::KnownLibraries;
use crate::actual_uses::python::names::definitions::{Definitions, listed};
use crate::actual_uses::python::names::import_bases::ImportBases;
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::python::source::bound_names::BoundNames;
use crate::actual_uses::python::source::source_file::{SourceFile, Unreadable};
use crate::actual_uses::python::source::statements::statements;
use crate::actual_uses::python::source::taken_names::TakenNames;
use crate::actual_uses::python::usage::code_walk::findings;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::python::usage::stub_types::shown_by_code;
use crate::actual_uses::python::usage::type_names::shown_by_variables;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{Unresolved, UseList};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 읽은 파일 하나와, 다른 파일을 보지 않고 알 수 있는 것.
struct ReadFile {
    source: SourceFile,
    names: BoundNames,
    taken: TakenNames,
}

impl ReadFile {
    fn open(files: &ProjectFiles, path: &ProjectPath) -> Result<Self, Unreadable> {
        let source = SourceFile::read(files, path)?;
        let (names, taken) = (BoundNames::of_module(source.body()), TakenNames::of_module(source.body()));
        Ok(Self { source, names, taken })
    }
}

/// 파일을 스레드마다 나눠 읽는다. 파일끼리 상관없이 읽을 수 있고, 걸리는 시간의 많은 부분이 여기에 들기 때문이다.
fn read_all<'a>(
    files: &ProjectFiles,
    paths: &[&'a ProjectPath],
) -> Vec<(&'a ProjectPath, Result<ReadFile, Unreadable>)> {
    let workers = thread::available_parallelism().map_or(1, NonZeroUsize::get);
    let share = paths.len().div_ceil(workers).max(1);
    thread::scope(|scope| {
        let read =
            |part: &[&'a ProjectPath]| part.iter().map(|path| (*path, ReadFile::open(files, path))).collect::<Vec<_>>();
        let running: Vec<_> = paths.chunks(share).map(|part| scope.spawn(move || read(part))).collect();
        running.into_iter().flat_map(|one| one.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
    })
}

/// `files`의 Python 코드가 쓰는 파일과 라이브러리, 밖에 드러내는 타입, 그리고 `states`에 적은 상태의 이름이 나오는 곳. 읽지 못한 파일과
/// 무엇을 쓰는지 알아내지 못한 곳은 까닭과 함께 `unresolved`에 적는다.
#[must_use]
pub fn uses(files: &ProjectFiles, states: &BTreeSet<String>) -> UseList {
    let modules = ModuleFiles::new(files);
    let mut list = UseList::default();
    let (mut sources, mut names, mut taken) = (Vec::new(), HashMap::new(), Vec::new());
    for (path, read) in read_all(files, &modules.iter().collect::<Vec<_>>()) {
        match read {
            Ok(read) => {
                list.read_files.insert(path.clone());
                list.statements.extend(statements(&read.source));
                sources.push(read.source);
                names.insert(path.clone(), read.names);
                taken.push(read.taken);
            }
            Err(error) => {
                list.unresolved.insert(Unresolved { file: path.clone(), line: error.line, reason: error.reason });
            }
        }
    }
    let libraries = KnownLibraries::read(files);
    for (file, reason) in libraries.unreadable() {
        let reason = format!("the list of dependencies cannot be read ({reason})");
        list.unresolved.insert(Unresolved { file: file.clone(), line: None, reason });
    }
    let bases = ImportBases::new(&modules, &libraries, &names, &sources, &taken);
    let definitions = Definitions::new(files, &modules, &libraries, bases, &names, &sources);
    let state_names = StateNames::new(states);
    let project = Project::new(&modules, &definitions, &state_names);
    let mut unlisted: BTreeMap<String, (ProjectPath, NonZeroU32)> = BTreeMap::new();
    let mut type_variables = BTreeSet::new();
    for source in &sources {
        let found = findings(source, &project);
        list.extend(found.list);
        type_variables.extend(found.type_variables);
        for (name, line) in found.unlisted {
            unlisted.entry(name).or_insert_with(|| (source.path.clone(), line));
        }
    }
    list.exposed_types.extend(shown_by_variables(type_variables, &project));
    list.exposed_types = shown_by_code(list.exposed_types, &modules, &definitions);
    for (name, (file, line)) in unlisted {
        let places = "the standard library or a list of dependencies such as `pyproject.toml`";
        let namesakes = definitions.namesakes(&file, slice::from_ref(&name));
        let any = if namesakes.len() > 1 { "any of " } else { "" };
        let absent = match &namesakes[..] {
            [] => format!("`{name}` is not in the project, {places}"),
            _ => format!(
                "`{name}` is not in {places}, and it is unclear whether it means {any}{} in the project",
                listed(&namesakes)
            ),
        };
        let reason = format!(
            "{absent} (if it is a library listed under another name, add the comment `# import {name}` to the line \
             that lists it)"
        );
        list.unresolved.insert(Unresolved { file, line: Some(line), reason });
    }
    list
}
