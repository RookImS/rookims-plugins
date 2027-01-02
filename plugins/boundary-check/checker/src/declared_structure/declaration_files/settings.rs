//! 검사 설정에 적힌 내용. 무엇을 어떻게 적는지는 규칙 문서의 2.4절에 있다.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use crate::declared_structure::declaration_files::path_pattern::PathPattern;
use crate::declared_structure::declaration_files::toml_table::TomlTable;
use crate::declared_structure::declaration_problem::ProblemKind;
use crate::project_files::project_path::ProjectPath;

/// 검사 설정의 이름. 이 파일이 있는 디렉터리가 프로젝트 디렉터리다.
pub const SETTINGS_FILE: &str = "boundary-check.toml";

/// 규칙을 어느 파일에 어떻게 적용할지.
#[derive(Clone, Debug)]
pub struct Settings {
    /// 최상위 경계의 디렉터리.
    pub top: ProjectPath,
    /// 경계의 디렉터리 밖에 있는 파일이나 디렉터리와, 그것이 속하는 경계.
    pub belongs_to: BTreeMap<ProjectPath, ProjectPath>,
    /// 우선 묶어 둔 경계와, 나중에 어떻게 나눌지.
    pub split_later: BTreeMap<ProjectPath, String>,
    /// 아직 고치지 못한 위반.
    pub violations: Vec<KnownViolation>,
    patterns: Vec<(FileClass, PathPattern, String)>,
}

/// 규칙을 다르게 적용하는 코드의 분류(규칙 3.7절). 한 파일이 여러 분류에 해당할 수 있고, 그러면 모두 적용한다(규칙 2.4절).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileClass {
    /// 실험용 코드. 규칙을 따르지 않아도 되지만 다른 코드가 쓸 수 없다.
    Experiment,
    /// 드러나지 않는 관계를 확인하는 테스트. 다른 경계의 비공개 파일도 읽을 수 있다.
    HiddenRelationTest,
    /// 그 밖의 테스트.
    Test,
    /// 직접 고치지 않는 코드. 무엇을 쓰고 밖에 무엇을 드러내는지는 일반 코드와 같게 판정한다.
    DoNotEdit,
}

impl FileClass {
    const ALL: [Self; 4] = [Self::Experiment, Self::HiddenRelationTest, Self::Test, Self::DoNotEdit];

    /// 검사 설정에서 이 분류의 패턴을 적는 표의 이름.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Experiment => "experiments",
            Self::HiddenRelationTest => "hidden_relation_tests",
            Self::Test => "tests",
            Self::DoNotEdit => "do_not_edit",
        }
    }
}

/// 고치지 못한 위반 하나(규칙 9.2절).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownViolation {
    /// 쓰는 파일.
    pub user: ProjectPath,
    /// 쓰이는 파일이나 라이브러리.
    pub used: UsedThing,
    /// 왜 지금 고치지 못하는지.
    pub reason: String,
    /// 어떤 조건이 되면 고칠지.
    pub fix_when: String,
}

/// 위반이 쓰는 것.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UsedThing {
    /// 프로젝트의 파일.
    File(ProjectPath),
    /// 외부 라이브러리.
    Library(String),
}

impl Settings {
    /// 검사 설정을 읽는다. 형식이 틀린 항목은 빼고, 설명이나 까닭만 빠진 항목은 그것만 비운 채로 두고 문제로 돌려준다.
    ///
    /// # Errors
    /// TOML이 아니거나 최상위 경계를 알 수 없으면, 아무것도 검사할 수 없으므로 문제만 돌려준다.
    pub fn parse(text: &str) -> Result<(Self, Vec<ProblemKind>), Vec<ProblemKind>> {
        let mut table = TomlTable::parse(text).map_err(|problem| vec![problem])?;
        let top = table.required_text("top").and_then(|entry| path(&mut table, "top", &entry));
        let settings = Self {
            top: top.clone().unwrap_or_default(),
            belongs_to: belongs_to(&mut table),
            split_later: paths(&mut table, "split_later"),
            violations: violations(&mut table),
            patterns: patterns(&mut table),
        };
        let problems = table.finish();
        if top.is_some() { Ok((settings, problems)) } else { Err(problems) }
    }

    /// 실험용 코드인지.
    #[must_use]
    pub fn is_experiment(&self, file: &ProjectPath) -> bool {
        self.is_in(FileClass::Experiment, file)
    }

    /// 테스트인지. 드러나지 않는 관계를 확인하는 테스트도 테스트다.
    #[must_use]
    pub fn is_test(&self, file: &ProjectPath) -> bool {
        self.is_in(FileClass::Test, file) || self.is_hidden_relation_test(file)
    }

    /// 드러나지 않는 관계를 확인하는 테스트인지.
    #[must_use]
    pub fn is_hidden_relation_test(&self, file: &ProjectPath) -> bool {
        self.is_in(FileClass::HiddenRelationTest, file)
    }

    /// 다른 경계의 파일을 선언한 대로만 쓸 수 있는 코드인지. 테스트와 실험용 코드는 그렇지 않다.
    #[must_use]
    pub fn is_implementation(&self, file: &ProjectPath) -> bool {
        !self.is_test(file) && !self.is_experiment(file)
    }

    fn is_in(&self, class: FileClass, file: &ProjectPath) -> bool {
        self.classes(file).any(|(found, ..)| found == class)
    }

    /// 파일의 분류와, 파일에 맞는 패턴, 그 옆에 적은 설명. 여러 패턴에 맞으면 모두 나온다.
    pub fn classes(&self, file: &ProjectPath) -> impl Iterator<Item = (FileClass, &str, &str)> {
        let matched = self.patterns.iter().filter(move |(_, pattern, _)| pattern.matches(file));
        matched.map(|(class, pattern, note)| (*class, pattern.as_str(), note.as_str()))
    }

    /// 적힌 패턴 가운데 `files`의 어느 파일에도 맞지 않는 것. (분류의 표 이름, 패턴)으로 돌려준다.
    pub(in crate::declared_structure) fn unmatched_patterns<'a>(
        &self,
        files: impl Iterator<Item = &'a ProjectPath>,
    ) -> Vec<(String, String)> {
        let mut left: Vec<_> = self.patterns.iter().collect();
        for file in files {
            left.retain(|(_, pattern, _)| !pattern.matches(file));
        }
        left.into_iter().map(|(class, pattern, _)| (class.key().to_owned(), pattern.as_str().to_owned())).collect()
    }
}

fn path(table: &mut TomlTable, key: &str, entry: &str) -> Option<ProjectPath> {
    match ProjectPath::parse(entry.strip_suffix('/').unwrap_or(entry)) {
        Ok(path) => Some(path),
        Err(error) => {
            let (key, entry) = (key.to_owned(), entry.to_owned());
            table.report(ProblemKind::PathInvalid { key, entry, reason: error.to_string() });
            None
        }
    }
}

/// 경로를 하나씩 적은 표. 같은 곳을 다르게 적은 줄이 있으면 어느 쪽이 맞는지 알 수 없으므로 알린다.
fn paths(table: &mut TomlTable, key: &str) -> BTreeMap<ProjectPath, String> {
    let mut found = BTreeMap::new();
    for (entry, note) in table.entries(key) {
        let Some(place) = path(table, key, &entry) else { continue };
        match found.entry(place) {
            Entry::Vacant(empty) => {
                empty.insert(note);
            }
            Entry::Occupied(written) => {
                let (first, second) = (key.to_owned(), key.to_owned());
                table.report(ProblemKind::ListedTwice { path: written.key().to_string(), first, second });
            }
        }
    }
    found
}

/// 소속은 값도 경로다. 값이 빈 줄은 `entries`가 이미 알렸고 어디에 속하는지 알 수 없으므로 뺀다.
fn belongs_to(table: &mut TomlTable) -> BTreeMap<ProjectPath, ProjectPath> {
    let assigned = paths(table, "belongs_to").into_iter().filter(|(_, boundary)| !boundary.is_empty());
    assigned.filter_map(|(file, boundary)| Some((file, path(table, "belongs_to", &boundary)?))).collect()
}

fn patterns(table: &mut TomlTable) -> Vec<(FileClass, PathPattern, String)> {
    let mut found = Vec::new();
    for class in FileClass::ALL {
        for (text, note) in table.entries(class.key()) {
            match PathPattern::parse(&text) {
                Ok(pattern) => found.push((class, pattern, note)),
                Err(reason) => {
                    table.report(ProblemKind::PathInvalid { key: class.key().to_owned(), entry: text, reason });
                }
            }
        }
    }
    found
}

fn violations(table: &mut TomlTable) -> Vec<KnownViolation> {
    let mut found = Vec::new();
    for (index, mut one) in table.repeated("violations").into_iter().enumerate() {
        let user = one.required_text("user").and_then(|entry| path(&mut one, "violations.user", &entry));
        let file = one.text("used").and_then(|entry| path(&mut one, "violations.used", &entry));
        let library = one.text("library");
        let reason = one.required_text("reason").unwrap_or_default();
        let fix_when = one.required_text("fix_when").unwrap_or_default();
        let used = match (file, library) {
            (Some(file), None) => Some(UsedThing::File(file)),
            (None, Some(library)) => Some(UsedThing::Library(library)),
            _ => {
                one.report(ProblemKind::ViolationTargetUnclear { number: (index + 1).to_string() });
                None
            }
        };
        one.finish().into_iter().for_each(|problem| table.report(problem));
        if let (Some(user), Some(used)) = (user, used) {
            found.push(KnownViolation { user, used, reason, fix_when });
        }
    }
    found
}
