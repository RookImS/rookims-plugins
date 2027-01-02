//! 검사 설정에 적어 둔, 아직 고치지 못한 위반(규칙 9.2절)을 찾은 문제에서 가려낸다.

use std::collections::BTreeSet;

use crate::actual_uses::use_list::uses::{TypeSource, UseList};
use crate::declared_structure::declaration_files::interface::library_key;
use crate::declared_structure::declaration_files::settings::{KnownViolation, SETTINGS_FILE, UsedThing};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 목록에 적은 위반과, 그 가운데 실제로 있는 것.
pub(in crate::violations) struct ListedViolations<'a> {
    listed: &'a [KnownViolation],
    seen: BTreeSet<usize>,
}

impl<'a> ListedViolations<'a> {
    pub(in crate::violations) fn new(listed: &'a [KnownViolation]) -> Self {
        Self { listed, seen: BTreeSet::new() }
    }

    /// 파일을 쓰는 문제가 목록에 있는지.
    pub(in crate::violations) fn covers_file(&mut self, user: &ProjectPath, used: &ProjectPath) -> bool {
        self.covers(user, |thing| matches!(thing, UsedThing::File(file) if file == used))
    }

    /// 라이브러리를 쓰는 문제가 목록에 있는지.
    pub(in crate::violations) fn covers_library(&mut self, user: &ProjectPath, used: &str) -> bool {
        let same = |name: &str| library_key(name) == library_key(used);
        self.covers(user, |thing| matches!(thing, UsedThing::Library(library) if same(library)))
    }

    /// 타입을 드러내는 문제가 목록에 있는지. 드러내는 파일을 쓰는 쪽으로, 타입이 정의된 곳을 쓰이는 쪽으로 적는다.
    pub(in crate::violations) fn covers_type(&mut self, exposing: &ProjectPath, defined: &TypeSource) -> bool {
        match defined {
            TypeSource::File { path, .. } => self.covers_file(exposing, path),
            TypeSource::Library(library) | TypeSource::LibraryValue(library) => self.covers_library(exposing, library),
            TypeSource::Untyped | TypeSource::NotWritten => false,
        }
    }

    /// 목록에 맞는 항목이 있는지. 같은 위반을 두 번 적었을 수 있으므로, 맞는 항목은 모두 실제로 있는 것으로 적어 둔다.
    fn covers(&mut self, user: &ProjectPath, is_used: impl Fn(&UsedThing) -> bool) -> bool {
        let same = |one: &KnownViolation| one.user == *user && is_used(&one.used);
        let found: Vec<usize> =
            self.listed.iter().enumerate().filter(|(_, one)| same(one)).map(|(index, _)| index).collect();
        self.seen.extend(&found);
        !found.is_empty()
    }

    /// 목록에 있지만 더는 없는 위반. 쓰는 파일을 읽지 않았거나 그 안에 알아내지 못한 곳이 있으면, 없어졌는지 알 수 없으므로
    /// 알리지 않는다. 없는 파일을 적은 것은 경로를 틀리게 적은 것일 수 있어, 선언의 문제로 따로 알린다.
    pub(in crate::violations) fn gone(&self, uses: &UseList, files: &ProjectFiles) -> Vec<FoundUse> {
        let unclear: BTreeSet<&ProjectPath> = uses.unresolved.iter().map(|one| &one.file).collect();
        self.listed
            .iter()
            .enumerate()
            .filter(|(index, one)| {
                let used_exists = !matches!(&one.used, UsedThing::File(used) if !files.has_file(used));
                let known = uses.read_files.contains(&one.user) && !unclear.contains(&one.user);
                known && used_exists && !self.seen.contains(index)
            })
            .map(|(_, one)| {
                let used = match &one.used {
                    UsedThing::File(file) => format!("`{file}`"),
                    UsedThing::Library(library) => format!("the library `{library}`"),
                };
                let file = ProjectPath::project().file(SETTINGS_FILE);
                let problem = UseProblem::ListedViolationGone { user: one.user.to_string(), used };
                FoundUse { file, line: None, places: Vec::new(), problem }
            })
            .collect()
    }
}
