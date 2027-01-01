//! 사용 목록이 지금의 프로젝트를 빠짐없이 읽고 만든 것인지 본다. 읽지 않은 파일은 쓰는 것이 없는 파일이 아니라, 무엇을 쓰는지 모르는
//! 파일이다.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use crate::actual_uses::use_list::uses::{TypeSource, UseList};
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::INTERFACE_FILE;
use crate::declared_structure::declaration_files::settings::{SETTINGS_FILE, Settings};
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 알리는 글에 경로까지 적는 파일의 수. 나머지는 몇 개인지만 적는다.
const NAMED_FILES: usize = 5;

/// 코드 파일의 확장자. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
#[derive(Default, Deserialize)]
struct CodeExtensions {
    languages: BTreeMap<String, BTreeSet<String>>,
}

impl CodeExtensions {
    fn has(&self, file: &ProjectPath) -> bool {
        let extension = file.extension().map(str::to_ascii_lowercase);
        extension.is_some_and(|extension| self.languages.values().any(|known| known.contains(&extension)))
    }
}

/// 목록이 다루지 못한 것. 목록을 다시 만들면 한꺼번에 풀리므로, 파일마다 나누지 않고 종류마다 하나로 알린다.
pub(in crate::violations) fn problems(
    uses: &UseList,
    files: &ProjectFiles,
    settings: &Settings,
    structure: &Structure,
) -> Vec<FoundUse> {
    let missing: BTreeSet<&ProjectPath> = listed_files(uses).filter(|file| !files.has_file(file)).collect();
    let unread = unread_files(uses, files, settings, structure);
    let read_kinds: BTreeSet<&str> = uses.read_files.iter().map(kind).collect();
    let extensions: CodeExtensions = serde_json::from_str(include_str!("code_extensions.json")).unwrap_or_default();
    let mut unread_code = BTreeSet::new();
    let mut other_kinds: BTreeMap<&str, usize> = BTreeMap::new();
    for file in unread {
        if extensions.has(file) || read_kinds.contains(kind(file)) {
            unread_code.insert(file);
        } else {
            *other_kinds.entry(kind(file)).or_default() += 1;
        }
    }
    let mut found = Vec::new();
    if !missing.is_empty() {
        found.push(UseProblem::ListedFilesMissing { files: names(&missing) });
    }
    if !unread_code.is_empty() {
        found.push(UseProblem::FilesNotRead { files: names(&unread_code) });
    }
    if !other_kinds.is_empty() {
        // 코드로 보이는 파일이 하나도 없으면, 이 가운데 무엇이 코드인지 모르는 것이다.
        found.push(if read_kinds.is_empty() && unread_code.is_empty() {
            UseProblem::UsesNotChecked {}
        } else {
            let kinds: Vec<String> = other_kinds.iter().map(|(kind, count)| format!("`{kind}` ({count})")).collect();
            UseProblem::KindsNotRead { kinds: kinds.join(", ") }
        });
    }
    let at_settings = |problem| FoundUse { file: ProjectPath::project().file(SETTINGS_FILE), line: None, problem };
    found.into_iter().map(at_settings).collect()
}

/// `boundary`나 그 하위에 읽은 파일이 있는지. 없으면 그 안의 코드에 무엇이 없다고 말할 수 없다.
pub(in crate::violations) fn has_read_code(boundary: &ProjectPath, uses: &UseList, structure: &Structure) -> bool {
    uses.read_files.iter().filter_map(|file| structure.owner(file)).any(|owner| boundary.contains(owner))
}

/// 목록에 적힌 모든 파일.
fn listed_files(uses: &UseList) -> impl Iterator<Item = &ProjectPath> {
    let defined = uses.exposed_types.iter().filter_map(|one| match &one.defined {
        TypeSource::File { path, .. } => Some(path),
        TypeSource::Library(_) | TypeSource::LibraryValue(_) | TypeSource::Untyped | TypeSource::NotWritten => None,
    });
    uses.read_files
        .iter()
        .chain(uses.uses.iter().flat_map(|one| [&one.user, &one.used]))
        .chain(uses.mentioned_files.iter().flat_map(|one| [&one.file, &one.mentioned]))
        .chain(uses.libraries.iter().map(|one| &one.user))
        .chain(uses.exposed_types.iter().map(|one| &one.file))
        .chain(defined)
        .chain(uses.states.iter().map(|one| &one.file))
        .chain(uses.unresolved.iter().map(|one| &one.file))
}

/// 규칙을 적용할 파일 가운데 목록이 읽었다고도, 읽지 못했다고도 적지 않은 것. 검사기가 직접 읽는 선언 파일은 뺀다.
fn unread_files<'a>(
    uses: &UseList,
    files: &'a ProjectFiles,
    settings: &Settings,
    structure: &Structure,
) -> Vec<&'a ProjectPath> {
    let could_not_read: BTreeSet<&ProjectPath> = uses.unresolved.iter().map(|one| &one.file).collect();
    let record = structure_record::path(structure);
    let is_declaration =
        |file: &ProjectPath| [INTERFACE_FILE, SETTINGS_FILE].contains(&file.file_name()) || *file == record;
    files
        .iter()
        .filter(|file| structure.owner(file).is_some() && !settings.is_experiment(file) && !is_declaration(file))
        .filter(|file| !uses.read_files.contains(*file) && !could_not_read.contains(file))
        .collect()
}

/// 파일의 종류. 확장자로 나누고, 확장자가 없으면 이름 전체로 본다.
fn kind(file: &ProjectPath) -> &str {
    let name = file.file_name();
    name.rfind('.').filter(|dot| *dot > 0).map_or(name, |dot| &name[dot..])
}

fn names(files: &BTreeSet<&ProjectPath>) -> String {
    let named: Vec<String> = files.iter().take(NAMED_FILES).map(|file| format!("`{file}`")).collect();
    match files.len() - named.len() {
        0 => named.join(", "),
        more => format!("{} and {more} more", named.join(", ")),
    }
}
