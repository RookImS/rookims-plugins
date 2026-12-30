//! 인터페이스 파일마다, 적은 파일과 경계가 실제로 있고 맞는 자리에 적혔는지 본다.

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::{
    HiddenRelation, INTERFACE_FILE, Interface, PublicList, Relation, RelationUser,
};
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 경계 하나를 확인하는 데 필요한 것.
struct Place<'a> {
    files: &'a ProjectFiles,
    structure: &'a Structure,
    /// 인터페이스 파일을 읽을 수 없는 경계.
    unread: &'a [ProjectPath],
    boundary: &'a ProjectPath,
}

pub(super) fn problems(files: &ProjectFiles, structure: &Structure, unread: &[ProjectPath]) -> Vec<DeclarationProblem> {
    let mut found = Vec::new();
    for (boundary, interface) in structure.boundaries() {
        let kinds = Place { files, structure, unread, boundary }.problems(interface);
        found.extend(kinds.into_iter().map(|kind| DeclarationProblem { file: boundary.file(INTERFACE_FILE), kind }));
    }
    found
}

/// 폴더로 적은 것의 아래에 있어, 하나씩 적지 않아도 이미 그 목록에 들어 있는 파일을 또 적었는지.
fn listed_by_directory(interface: &Interface, list: PublicList, path: &ProjectPath) -> Option<ProblemKind> {
    let above = |entry: &ProjectPath| entry != path && entry.contains(path);
    let (_, first) = interface.public.iter().find(|(entry, one)| one.list.takes_directories() && above(entry))?;
    let (first, second) = (first.list.key().to_owned(), list.key().to_owned());
    Some(ProblemKind::ListedTwice { path: path.to_string(), first, second })
}

impl Place<'_> {
    fn problems(&self, interface: &Interface) -> Vec<ProblemKind> {
        let mut found = Vec::new();
        found.extend(interface.public.iter().filter_map(|(entry, public)| self.public(interface, public.list, entry)));
        found.extend(interface.republished.keys().filter_map(|file| self.republished(file)));
        found.extend(interface.relations.iter().filter_map(|relation| self.relation(relation)));
        found.extend(interface.hidden_relations.iter().filter_map(|relation| self.hidden_relation(relation)));
        found
    }

    /// 인터페이스 파일에 적은 것처럼, 그 디렉터리를 기준으로 쓴 경로. 디렉터리 밖이면 프로젝트의 경로를 그대로 쓴다.
    fn entry(&self, path: &ProjectPath) -> String {
        path.relative_to(self.boundary).map_or_else(|| path.to_string(), str::to_owned)
    }

    /// 이 경계가 공개한 것 하나. 예정으로 적은 것은 아직 없어도 되고, 생겼으면 옮길 때가 되었는지 알린다.
    fn public(&self, interface: &Interface, list: PublicList, path: &ProjectPath) -> Option<ProblemKind> {
        let (key, entry) = (list.key().to_owned(), self.entry(path));
        let is_directory = self.files.has_directory(path);
        let exists = is_directory || self.files.has_file(path);
        if is_directory && !list.takes_directories() {
            return Some(ProblemKind::DirectoryNotAllowed { key, entry });
        }
        if !exists && list != PublicList::Planned {
            return Some(ProblemKind::FileMissing { key, entry });
        }
        let done =
            (exists && list == PublicList::Planned).then(|| ProblemKind::PlannedFileExists { entry: entry.clone() });
        self.misowned(key, entry, path).or_else(|| listed_by_directory(interface, list, path)).or(done)
    }

    /// `path`에 적은 것이 이 경계에 속하지 않으면 알린다. 디렉터리이면 그 안에 둔 파일이 속하는 경계를 본다.
    fn misowned(&self, key: String, entry: String, path: &ProjectPath) -> Option<ProblemKind> {
        let is_directory = self.files.has_directory(path);
        let owner = if is_directory { self.structure.owner_inside(path) } else { self.structure.owner(path) };
        match owner {
            Some(owner) if owner == self.boundary => None,
            Some(owner) => Some(ProblemKind::FileOfOtherBoundary { key, entry, owner: owner.to_string() }),
            None => Some(ProblemKind::FileOfNoBoundary { key, entry }),
        }
    }

    fn republished(&self, file: &ProjectPath) -> Option<ProblemKind> {
        if self.files.has_directory(file) {
            return Some(ProblemKind::DirectoryNotAllowed { key: "republished".to_owned(), entry: self.entry(file) });
        }
        let opened = self.structure.children(self.boundary).any(|child| self.structure.exposes(child, file));
        // 그 파일을 담은 하위의 인터페이스 파일을 읽을 수 없으면, 공개했는지 알 수 없다.
        let unread = self.unread.iter().any(|below| self.boundary.contains(below) && below.contains(file));
        (!opened && !unread).then(|| ProblemKind::RepublishedNotExposed { entry: self.entry(file) })
    }

    fn unknown(&self, key: &str, entry: &str, boundary: &ProjectPath) -> Option<ProblemKind> {
        self.structure.interface(boundary).is_none().then(|| ProblemKind::BoundaryUnknown {
            key: key.to_owned(),
            entry: entry.to_owned(),
            boundary: boundary.to_string(),
        })
    }

    fn relation(&self, relation: &Relation) -> Option<ProblemKind> {
        let Relation { entry, user, used, .. } = relation;
        let user = match user {
            RelationUser::Everyone => None,
            RelationUser::Boundary(user) | RelationUser::Subtree(user) => Some(user),
        };
        for side in user.into_iter().chain([used]) {
            if let Some(problem) = self.unknown("relations", entry, side) {
                return Some(problem);
            }
        }
        if self.structure.parent(used) != Some(self.boundary) {
            return Some(ProblemKind::RelationTargetNotChild { entry: entry.clone(), used: used.to_string() });
        }
        let below = |user: &ProjectPath| user != self.boundary && self.boundary.contains(user) && !used.contains(user);
        let user = user.filter(|user| !below(user))?;
        Some(ProblemKind::RelationUserMisplaced { entry: entry.clone(), user: user.to_string() })
    }

    fn hidden_relation(&self, relation: &HiddenRelation) -> Option<ProblemKind> {
        let here: Vec<&ProjectPath> = relation.boundaries().collect();
        if let Some(problem) = here.iter().find_map(|side| self.unknown("hidden_relations", &relation.entry, side)) {
            return Some(problem);
        }
        if relation.is_nested() {
            return Some(ProblemKind::HiddenRelationNested { entry: relation.entry.clone() });
        }
        let first = here.first()?;
        let mut above = self.structure.chain(first);
        let belongs_in = if here.len() > 1 {
            above.find(|above| here.iter().all(|side| above.contains(side)))?
        } else if above.any(|above| above == self.boundary) {
            // 다른 쪽이 다른 저장소에 있으면, 이쪽을 담은 경계이기만 하면 된다.
            self.boundary
        } else {
            self.structure.parent(first).unwrap_or(first)
        };
        (belongs_in != self.boundary).then(|| ProblemKind::HiddenRelationMisplaced {
            entry: relation.entry.clone(),
            belongs_in: belongs_in.to_string(),
        })
    }
}
