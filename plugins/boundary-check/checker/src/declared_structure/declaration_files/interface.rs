//! 인터페이스 파일 하나에 적힌 내용. 항목의 뜻은 규칙 문서의 2.2절에 있다.

use std::collections::BTreeMap;
use std::fmt;

use crate::declared_structure::declaration_files::toml_table::TomlTable;
use crate::declared_structure::declaration_problem::ProblemKind;
use crate::project_files::project_path::ProjectPath;

/// 인터페이스 파일의 이름.
pub const INTERFACE_FILE: &str = "_interface.toml";

/// 경계 하나의 인터페이스 파일. 파일과 경계는 모두 프로젝트 디렉터리를 기준으로 한 경로로 바꿔 담는다.
#[derive(Clone, Debug, Default)]
#[allow(missing_docs, reason = "규칙 문서 2.2절의 항목과 이름이 같다")]
pub struct Interface {
    pub role: String,
    pub hides: Option<String>,
    pub public: BTreeMap<ProjectPath, PublicEntry>,
    pub republished: BTreeMap<ProjectPath, String>,
    pub relations: Vec<Relation>,
    pub hidden_relations: Vec<HiddenRelation>,
    pub owned_state: BTreeMap<String, String>,
    pub private_libraries: BTreeMap<String, String>,
}

/// 공개한 것 하나. 어느 목록에 적었든 밖에서 쓸 수 있다(규칙 2.2절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicEntry {
    /// 적은 목록.
    pub list: PublicList,
    /// 적어 둔 설명.
    pub note: String,
}

/// 공개한 것을 성격에 따라 나눠 적는 목록.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublicList {
    /// 아래의 목록에 해당하지 않는 파일.
    Files,
    /// 프레임워크나 외부 시스템이 부르는 것.
    EntryPoints,
    /// 구현을 다른 쪽에서 넘겨받는 계약(규칙 7절).
    Contracts,
    /// 아직 구현하지 않은 것.
    Planned,
}

/// 관계 선언 하나(규칙 3.2절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    /// 적은 그대로의 글.
    pub entry: String,
    /// 쓰는 쪽.
    pub user: RelationUser,
    /// 쓰이는 쪽의 경계.
    pub used: ProjectPath,
    /// 적어 둔 이유.
    pub reason: String,
}

/// 관계의 쓰는 쪽을 적는 네 가지 방법. 경로로 적는 두 가지는 [`RelationUser::Boundary`] 하나로 담는다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RelationUser {
    /// `*`: 쓰이는 쪽을 뺀 모든 형제와 그 하위 전체.
    Everyone,
    /// `order`, `order/shipping`: 그 경계에 속한 파일.
    Boundary(ProjectPath),
    /// `order/**`: 그 경계와 하위 전체에 속한 파일.
    Subtree(ProjectPath),
}

/// 코드에 드러나지 않는 관계 하나(규칙 8절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenRelation {
    /// 적은 그대로의 글.
    pub entry: String,
    /// 관계를 가진 두 쪽.
    pub sides: [HiddenSide; 2],
    /// 적어 둔 이유.
    pub reason: String,
}

/// 숨은 관계의 한쪽.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HiddenSide {
    /// 이 프로젝트의 경계.
    Boundary(ProjectPath),
    /// 다른 저장소의 경계. `저장소 이름:경계의 경로`로 적는다.
    OtherRepository(String),
}

impl fmt::Display for HiddenSide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boundary(path) => path.fmt(formatter),
            Self::OtherRepository(name) => name.fmt(formatter),
        }
    }
}

/// 라이브러리의 이름을 비교할 때 쓰는 글. 적는 곳마다 달라질 수 있는 대소문자와 `-`, `_`를 구분하지 않는다.
#[must_use]
pub fn library_key(name: &str) -> String {
    name.to_lowercase().replace('_', "-")
}

impl PublicList {
    /// 인터페이스 파일에 적는 키.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Files => "public",
            Self::EntryPoints => "public.entry_points",
            Self::Contracts => "public.contracts",
            Self::Planned => "public.planned",
        }
    }

    /// 디렉터리로도 적을 수 있는지. 진입점은 프레임워크가 디렉터리째 읽기도 하고, 예정에는 그런 진입점도 미리 적는다.
    #[must_use]
    pub fn takes_directories(self) -> bool {
        matches!(self, Self::EntryPoints | Self::Planned)
    }
}

impl HiddenRelation {
    /// 이 프로젝트의 경계인 쪽들.
    pub fn boundaries(&self) -> impl Iterator<Item = &ProjectPath> {
        self.sides.iter().filter_map(|side| match side {
            HiddenSide::Boundary(path) => Some(path),
            HiddenSide::OtherRepository(_) => None,
        })
    }

    /// 한쪽이 다른 쪽을 담고 있는지.
    #[must_use]
    pub fn is_nested(&self) -> bool {
        matches!(&self.sides, [HiddenSide::Boundary(left), HiddenSide::Boundary(right)]
            if left.contains(right) || right.contains(left))
    }
}

impl Interface {
    /// 인터페이스 파일을 읽는다. `directory`는 그 파일이 있는 디렉터리다. 형식이 틀린 항목은 빼고, 설명만 빠진 항목은 설명을 비운
    /// 채로 두고 문제로 돌려준다.
    ///
    /// # Errors
    /// TOML이 아니면 까닭을 돌려준다.
    pub fn parse(directory: &ProjectPath, text: &str) -> Result<(Self, Vec<ProblemKind>), ProblemKind> {
        let mut table = TomlTable::parse(text)?;
        let interface = Self {
            role: table.required_text("role").unwrap_or_default(),
            hides: table.text("hides"),
            public: public(&mut table, directory),
            republished: republished(&mut table, directory),
            relations: relations(&mut table, directory),
            hidden_relations: hidden_relations(&mut table, directory),
            owned_state: table.entries("owned_state").into_iter().collect(),
            private_libraries: table.entries("private_libraries").into_iter().collect(),
        };
        Ok((interface, table.finish()))
    }

    /// 이름과 상관없이 인터페이스 파일의 내용인지. TOML로 읽히고, 역할이 있으며, 인터페이스 파일에 없는 항목이 없으면 그렇다.
    #[must_use]
    pub fn is_content(text: &str) -> bool {
        let has_role = TomlTable::parse(text).is_ok_and(|table| table.keys().iter().any(|key| key == "role"));
        let is_known = |problem: &ProblemKind| !matches!(problem, ProblemKind::KeyUnknown { .. });
        has_role && Self::parse(&ProjectPath::project(), text).is_ok_and(|(_, found)| found.iter().all(is_known))
    }

    /// 이름만 비슷한 다른 도구의 파일인지. TOML로 읽히고, 적힌 항목 가운데 인터페이스 파일의 것이 하나도 없으면 그렇다.
    /// 비었거나 읽을 수 없는 글은 가려낼 수 없으므로 거짓이다.
    #[must_use]
    pub fn is_other_content(text: &str) -> bool {
        let Ok(table) = TomlTable::parse(text) else { return false };
        let keys = table.keys();
        let Ok((_, problems)) = Self::parse(&ProjectPath::project(), text) else { return false };
        !keys.is_empty() && keys.into_iter().all(|key| problems.contains(&ProblemKind::KeyUnknown { key }))
    }
}

/// `[public]`와 그 안의 목록에 적은 것. 두 목록에 적은 것은 먼저 읽은 목록에 두고 문제로 알린다.
fn public(table: &mut TomlTable, directory: &ProjectPath) -> BTreeMap<ProjectPath, PublicEntry> {
    let mut found: BTreeMap<ProjectPath, PublicEntry> = BTreeMap::new();
    let Some(mut lists) = table.nested("public") else { return found };
    // 안의 목록을 먼저 꺼내야, 파일을 하나씩 적은 줄만 남는다.
    let nested = [PublicList::EntryPoints, PublicList::Contracts, PublicList::Planned];
    let mut written: Vec<(PublicList, Vec<(String, String)>)> = nested
        .into_iter()
        .filter_map(|list| Some((list, lists.entries(list.key().strip_prefix("public.")?))))
        .collect();
    written.push((PublicList::Files, lists.remaining_entries()));
    for (list, entries) in written {
        for (entry, note) in entries {
            let Some(path) = listed_path(&mut lists, directory, list.key(), entry, list.takes_directories()) else {
                continue;
            };
            if let Some(first) = found.get(&path) {
                let (first, second) = (first.list.key().to_owned(), list.key().to_owned());
                lists.report(ProblemKind::ListedTwice { path: path.to_string(), first, second });
            } else {
                found.insert(path, PublicEntry { list, note });
            }
        }
    }
    lists.finish().into_iter().for_each(|problem| table.report(problem));
    found
}

fn republished(table: &mut TomlTable, directory: &ProjectPath) -> BTreeMap<ProjectPath, String> {
    let entries = table.entries("republished");
    let read = entries
        .into_iter()
        .filter_map(|(entry, reason)| Some((listed_path(table, directory, "republished", entry, false)?, reason)));
    read.collect()
}

/// `key`에 적은 글 하나를 경로로 바꾼다. 경로로 쓸 수 없으면 문제로 알린다.
fn listed_path(
    table: &mut TomlTable,
    directory: &ProjectPath,
    key: &str,
    entry: String,
    takes_directories: bool,
) -> Option<ProjectPath> {
    let key = key.to_owned();
    if entry.contains('*') {
        table.report(ProblemKind::WildcardNotAllowed { key, entry });
        return None;
    }
    if entry.ends_with('/') && !takes_directories {
        table.report(ProblemKind::DirectoryNotAllowed { key, entry });
        return None;
    }
    let path = directory.join(entry.strip_suffix('/').unwrap_or(&entry));
    if let Err(error) = &path {
        table.report(ProblemKind::PathInvalid { key, reason: error.to_string(), entry });
    }
    path.ok()
}

/// 관계의 한쪽에 적은 경계의 경로. `*`나 화살표가 남아 있으면 경계 하나를 적은 것이 아니므로 `None`이다.
fn boundary(directory: &ProjectPath, text: &str) -> Option<ProjectPath> {
    if text.contains('*') || text.contains("->") { None } else { directory.join(text).ok() }
}

fn relations(table: &mut TomlTable, directory: &ProjectPath) -> Vec<Relation> {
    let mut found = Vec::new();
    for (entry, reason) in table.entries("relations") {
        let sides: Option<(RelationUser, ProjectPath)> = entry.split_once(" -> ").and_then(|(user, used)| {
            let user = match (user, user.strip_suffix("/**")) {
                ("*", _) => RelationUser::Everyone,
                (_, Some(top)) => RelationUser::Subtree(boundary(directory, top)?),
                (one, None) => RelationUser::Boundary(boundary(directory, one)?),
            };
            Some((user, boundary(directory, used)?))
        });
        match sides {
            Some((user, used)) => found.push(Relation { entry, user, used, reason }),
            None => table.report(ProblemKind::RelationInvalid { entry }),
        }
    }
    found
}

fn hidden_relations(table: &mut TomlTable, directory: &ProjectPath) -> Vec<HiddenRelation> {
    let side = |text: &str| match text.split_once(':') {
        Some((repository, path)) if !repository.is_empty() && boundary(&ProjectPath::project(), path).is_some() => {
            Some(HiddenSide::OtherRepository(text.to_owned()))
        }
        Some(_) => None,
        None => boundary(directory, text).map(HiddenSide::Boundary),
    };
    let mut found = Vec::new();
    for (entry, reason) in table.entries("hidden_relations") {
        match entry.split_once(" <-> ").and_then(|(left, right)| Some([side(left)?, side(right)?])) {
            Some([HiddenSide::OtherRepository(_), HiddenSide::OtherRepository(_)]) | None => {
                table.report(ProblemKind::HiddenRelationInvalid { entry });
            }
            Some(sides) => found.push(HiddenRelation { entry, sides, reason }),
        }
    }
    found
}
