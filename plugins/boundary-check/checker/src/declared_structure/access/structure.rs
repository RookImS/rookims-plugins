//! 인터페이스 파일에 적힌 것으로 구조를 계산한다. 파일이 어느 경계에 속하고, 누가 무엇을 쓸 수 있는지 답한다.

use std::collections::{BTreeMap, BTreeSet};

use crate::declared_structure::access::graph::{Edges, cycles, shortest_path};
use crate::declared_structure::access::openings::{Opening, child_containing, openings};
use crate::declared_structure::declaration_files::interface::{HiddenSide, Interface, PublicList, Relation};
use crate::project_files::project_path::ProjectPath;

/// 최상위 경계와 그 아래의 모든 경계.
#[derive(Debug)]
pub struct Structure {
    top: ProjectPath,
    interfaces: BTreeMap<ProjectPath, Interface>,
    assigned: BTreeMap<ProjectPath, ProjectPath>,
    parents: BTreeMap<ProjectPath, ProjectPath>,
    children: BTreeMap<ProjectPath, BTreeSet<ProjectPath>>,
    exposed: BTreeMap<ProjectPath, Exposed>,
    openings: BTreeMap<ProjectPath, Vec<Opening>>,
}

/// 경계 하나가 공개했거나 재공개한 것.
#[derive(Debug)]
struct Exposed {
    /// 인터페이스 파일에 적은 경로.
    listed: BTreeSet<ProjectPath>,
    /// 그 가운데 디렉터리일 수 있는 것. 디렉터리이면 그 아래에 있고 이 경계에 속한 파일을 모두 공개한 것이다.
    directories: BTreeSet<ProjectPath>,
}

/// 파일을 쓸 수 없는 까닭(규칙 3.1절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 상위에 속한 파일이다.
    BelongsAbove,
    /// 그 파일이 속한 경계가 공개하지 않았다.
    NotPublished,
    /// `by`가 재공개하지 않아 그 위로 열리지 않았다.
    NotRepublished {
        /// 재공개해야 하는 중간 경계.
        by: ProjectPath,
    },
    /// 공개했지만 이쪽에서 쓸 수 있게 하는 관계가 없다.
    NotDeclared {
        /// 관계를 선언해야 하는 경계.
        declare_in: ProjectPath,
        /// 그 관계로 열어야 하는 경계. 재공개한 파일이면, 파일이 속한 경계가 아니라 재공개한 경계다.
        opens: ProjectPath,
        /// 거기에 적을 선언.
        relation: String,
    },
}

/// 파일을 쓸 수 있는 범위(규칙 5.4절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    /// 쓸 수 있는 경계.
    pub boundary: ProjectPath,
    /// 그 경계의 하위에 속한 파일도 쓸 수 있는지.
    pub includes_descendants: bool,
}

impl Structure {
    /// `interfaces`는 디렉터리마다의 인터페이스 파일, `assigned`는 경계의 디렉터리 밖에 있는 파일이 속하는 경계다.
    /// 최상위 경계에는 인터페이스 파일이 없어도 된다. 최상위 밖의 인터페이스 파일은 넣지 않는다.
    #[must_use]
    pub fn new(
        top: ProjectPath,
        mut interfaces: BTreeMap<ProjectPath, Interface>,
        assigned: BTreeMap<ProjectPath, ProjectPath>,
    ) -> Self {
        interfaces.retain(|directory, _| top.contains(directory));
        interfaces.entry(top.clone()).or_default();
        let mut children: BTreeMap<_, BTreeSet<_>> =
            interfaces.keys().map(|directory| (directory.clone(), BTreeSet::new())).collect();
        let mut parents = BTreeMap::new();
        for directory in interfaces.keys() {
            if let Some(parent) = directory.ancestors().find(|above| interfaces.contains_key(above)) {
                children.entry(parent.clone()).or_default().insert(directory.clone());
                parents.insert(directory.clone(), parent);
            }
        }
        let openings = interfaces
            .iter()
            .map(|(directory, interface)| {
                let found = openings(directory, interface, &children[directory], |path| interfaces.contains_key(path));
                (directory.clone(), found)
            })
            .collect();
        let mut structure = Self { top, interfaces, assigned, parents, children, exposed: BTreeMap::new(), openings };
        // 상위의 경로는 하위의 경로의 앞부분이라, 순서를 거꾸로 하면 하위가 먼저 나온다.
        let deepest_first: Vec<ProjectPath> = structure.interfaces.keys().rev().cloned().collect();
        for boundary in deepest_first {
            let exposed = structure.exposed_by(&boundary);
            structure.exposed.insert(boundary, exposed);
        }
        structure
    }

    /// 경계가 공개했거나 재공개한 것. 재공개는 바로 하위가 연 파일만 인정하므로, 하위의 것을 먼저 구해 두어야 한다.
    fn exposed_by(&self, boundary: &ProjectPath) -> Exposed {
        let interface = &self.interfaces[boundary];
        let own = || interface.public.iter().filter(|(path, _)| self.owner(path) == Some(boundary));
        let below = |file: &&ProjectPath| self.children(boundary).any(|child| self.exposes(child, file));
        let republished = interface.republished.keys().filter(below);
        Exposed {
            listed: own().map(|(path, _)| path).chain(republished).cloned().collect(),
            directories: own().filter(|(_, one)| one.list.takes_directories()).map(|(path, _)| path.clone()).collect(),
        }
    }

    /// 최상위 경계.
    #[must_use]
    pub fn top(&self) -> &ProjectPath {
        &self.top
    }

    /// 모든 경계와 인터페이스 파일의 내용. 경로의 순서로 나온다.
    pub fn boundaries(&self) -> impl Iterator<Item = (&ProjectPath, &Interface)> {
        self.interfaces.iter()
    }

    /// 경계의 인터페이스 파일. 경계가 아니면 `None`.
    #[must_use]
    pub fn interface(&self, boundary: &ProjectPath) -> Option<&Interface> {
        self.interfaces.get(boundary)
    }

    /// 바로 상위의 경계. 최상위 경계이거나 경계가 아니면 `None`.
    #[must_use]
    pub fn parent(&self, boundary: &ProjectPath) -> Option<&ProjectPath> {
        self.parents.get(boundary)
    }

    /// 바로 하위의 경계들.
    pub fn children(&self, boundary: &ProjectPath) -> impl Iterator<Item = &ProjectPath> {
        self.children.get(boundary).into_iter().flatten()
    }

    /// 경계 자신부터 최상위 경계까지.
    pub fn chain<'a>(&'a self, boundary: &'a ProjectPath) -> impl Iterator<Item = &'a ProjectPath> {
        std::iter::successors(Some(boundary), |path| self.parent(path))
    }

    /// 파일이 속한 경계. 최상위 경계 밖에 있고 어디에 속하는지도 적혀 있지 않으면 `None`.
    #[must_use]
    pub fn owner(&self, file: &ProjectPath) -> Option<&ProjectPath> {
        self.assigned_boundary(file).or_else(|| self.owner_inside(&file.parent()?))
    }

    /// 디렉터리에 바로 둔 파일이 속하는 경계. 위로 올라가며 경계의 디렉터리와, 소속을 따로 적은 디렉터리 가운데 먼저
    /// 나오는 쪽을 따른다. 한 디렉터리가 둘 다이면 경계가 앞선다.
    #[must_use]
    pub fn owner_inside(&self, directory: &ProjectPath) -> Option<&ProjectPath> {
        std::iter::once(directory.clone()).chain(directory.ancestors()).find_map(|place| {
            let own = self.interfaces.get_key_value(&place).map(|(boundary, _)| boundary);
            own.or_else(|| self.assigned_boundary(&place))
        })
    }

    /// 파일이나 디렉터리에 소속을 따로 적어 둔 경계.
    fn assigned_boundary(&self, place: &ProjectPath) -> Option<&ProjectPath> {
        self.interfaces.get_key_value(self.assigned.get(place)?).map(|(boundary, _)| boundary)
    }

    /// 경계가 공개했거나 재공개한 파일인지.
    #[must_use]
    pub fn exposes(&self, boundary: &ProjectPath, file: &ProjectPath) -> bool {
        self.exposed.get(boundary).is_some_and(|exposed| {
            let inside = || file.ancestors().any(|above| exposed.directories.contains(&above));
            exposed.listed.contains(file)
                || (!exposed.directories.is_empty() && inside() && self.owner(file) == Some(boundary))
        })
    }

    /// 파일이 속한 경계가 그 파일을 직접 공개했는지.
    #[must_use]
    pub fn is_published(&self, file: &ProjectPath) -> bool {
        self.owner(file).is_some_and(|owner| self.exposes(owner, file))
    }

    /// 파일을 연 경계들. 공개한 경계부터, 차례로 재공개한 상위까지 나온다. 공개하지 않았으면 없다.
    pub fn opened_by<'a>(&'a self, file: &'a ProjectPath) -> impl Iterator<Item = &'a ProjectPath> {
        let owner = self.owner(file).into_iter();
        owner.flat_map(|owner| self.chain(owner)).take_while(|above| self.exposes(above, file))
    }

    /// 파일이 진입점인지. 진입점으로 적은 디렉터리 아래의 파일도 진입점이다.
    #[must_use]
    pub fn is_entry_point(&self, file: &ProjectPath) -> bool {
        let owner = self.owner(file).and_then(|owner| self.interface(owner));
        owner.is_some_and(|interface| {
            interface.public.iter().any(|(entry, one)| one.list == PublicList::EntryPoints && entry.contains(file))
        })
    }

    /// 경계에 속한 파일이 다른 경계에서 쓸 수 있는 것. 인터페이스 파일에 적은 그대로라, 진입점은 디렉터리일 수 있다.
    #[must_use]
    pub fn usable(&self, boundary: &ProjectPath) -> BTreeSet<&ProjectPath> {
        self.usable_boundaries(boundary).flat_map(|used| &self.exposed[used].listed).collect()
    }

    /// 경계에 속한 파일이 공개한 것을 쓸 수 있는 다른 경계. 바로 하위와, 관계로 열린 경계다.
    fn usable_boundaries(&self, boundary: &ProjectPath) -> impl Iterator<Item = &ProjectPath> {
        self.children(boundary).chain(self.openings_for(boundary).map(|(_, opening)| &opening.used))
    }

    /// `boundary`에 속한 파일이 `file`을 쓸 수 없으면 그 까닭. 쓸 수 있거나 `file`이 속한 경계가 없으면 `None`.
    #[must_use]
    pub fn refusal(&self, boundary: &ProjectPath, file: &ProjectPath) -> Option<Refusal> {
        let owner = self.owner(file)?;
        if owner == boundary || self.usable_boundaries(boundary).any(|used| self.exposes(used, file)) {
            return None;
        }
        if owner.contains(boundary) {
            return Some(Refusal::BelongsAbove);
        }
        if !self.exposes(owner, file) {
            return Some(Refusal::NotPublished);
        }
        // 두 경계를 모두 담은 가장 가까운 경계의 바로 하위까지는 저마다 파일을 열어야 그 위에서 관계를 선언할 수 있다.
        let declare_in = self.chain(owner).find(|above| above.contains(boundary))?;
        let used = child_containing(&self.children[declare_in], owner)?;
        if let Some(by) =
            self.chain(owner).take_while(|above| *above != declare_in).find(|above| !self.exposes(above, file))
        {
            return Some(Refusal::NotRepublished { by: by.clone() });
        }
        let relation = format!("{} -> {}", boundary.relative_to(declare_in)?, used.relative_to(declare_in)?);
        Some(Refusal::NotDeclared { declare_in: declare_in.clone(), opens: used.clone(), relation })
    }

    /// `boundary`에 속한 파일이 `file`을 쓸 수 있게 여는 선언들. 선언한 경계와 그 선언을 함께 돌려준다.
    pub fn granting_relations<'a>(
        &'a self,
        boundary: &'a ProjectPath,
        file: &'a ProjectPath,
    ) -> impl Iterator<Item = (&'a ProjectPath, &'a Relation)> {
        self.openings_for(boundary)
            .filter(|(_, opening)| self.exposes(&opening.used, file))
            .map(|(directory, opening)| (directory, &self.interfaces[directory].relations[opening.relation]))
    }

    /// `boundary`에 속한 코드를 바꿀 때 확인할 숨은 관계. 이쪽 경계와 함께 확인할 다른 쪽, 적어 둔 이유를 돌려준다. 하위에 속한
    /// 코드를 바꾸는 것은 상위가 맡은 일을 바꾸는 것이기도 하므로, 상위가 가진 숨은 관계도 나온다.
    pub fn hidden_relations<'a>(
        &'a self,
        boundary: &'a ProjectPath,
    ) -> impl Iterator<Item = (&'a ProjectPath, &'a HiddenSide, &'a str)> {
        let this = |side: &'a HiddenSide| match side {
            HiddenSide::Boundary(one) if one.contains(boundary) => Some(one),
            _ => None,
        };
        self.interfaces.values().flat_map(|interface| &interface.hidden_relations).filter_map(move |relation| {
            let [first, second] = &relation.sides;
            let (this, other) = this(first).map(|one| (one, second)).or_else(|| Some((this(second)?, first)))?;
            Some((this, other, relation.reason.as_str()))
        })
    }

    /// 인터페이스 파일마다 선언한 관계 사이의 순환. 선언한 경계와, 한 바퀴 도는 길을 돌려준다.
    ///
    /// 하위가 상위의 코드를 쓰지 않으므로, 바로 하위끼리의 관계에 순환이 없으면 전체에도 없다. 무작위 구조로 확인한다.
    #[must_use]
    pub fn cycles(&self) -> Vec<(&ProjectPath, Vec<ProjectPath>)> {
        self.openings
            .iter()
            .flat_map(|(directory, found)| {
                let children = &self.children[directory];
                let mut edges = Edges::new();
                for opening in found {
                    if let Some(child) = child_containing(children, &opening.user) {
                        edges.entry(child.clone()).or_default().insert(opening.used.clone());
                    }
                }
                cycles(&edges).into_iter().map(move |path| (directory, path))
            })
            .collect()
    }

    /// `uses`(쓰는 경계, 쓰이는 경계)를 모두 더했을 때, 그 가운데 순환에 끼는 것이 있는지를 차례대로 답한다.
    #[must_use]
    pub fn closing_cycles(&self, uses: &[(ProjectPath, ProjectPath)]) -> Vec<bool> {
        let mut edges = Edges::new();
        for boundary in self.interfaces.keys() {
            edges.insert(boundary.clone(), self.usable_boundaries(boundary).cloned().collect());
        }
        for (user, used) in uses {
            edges.entry(user.clone()).or_default().insert(used.clone());
        }
        uses.iter().map(|(user, used)| user != used && shortest_path(&edges, used, user).is_some()).collect()
    }

    /// 파일을 쓸 수 있는 범위. 공개한 경계의 바로 상위와 그 하위 전체이고, 재공개했으면 가장 위에서 재공개한 경계의
    /// 바로 상위까지 넓어진다. 공개하지 않았으면 그 파일이 속한 경계뿐이다. 속한 경계가 없으면 `None`.
    #[must_use]
    pub fn scope(&self, file: &ProjectPath) -> Option<Scope> {
        let owner = self.owner(file)?;
        Some(match self.opened_by(file).last() {
            None => Scope { boundary: owner.clone(), includes_descendants: false },
            Some(highest) => {
                Scope { boundary: self.parent(highest).unwrap_or(highest).clone(), includes_descendants: true }
            }
        })
    }

    /// 상위의 경계들이 선언한 관계 가운데 `boundary`에 열린 것. 선언한 경계와 함께 돌려준다.
    fn openings_for(&self, boundary: &ProjectPath) -> impl Iterator<Item = (&ProjectPath, &Opening)> {
        let above = std::iter::successors(self.parent(boundary), |path| self.parent(path));
        above.flat_map(move |directory| {
            self.openings[directory]
                .iter()
                .filter(|opening| opening.covers(boundary))
                .map(move |found| (directory, found))
        })
    }
}
