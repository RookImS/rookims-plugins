//! 프로젝트에 없는 이름이 라이브러리인지 가린다. 의존을 적는 파일과 항목은 `dependency_files.json`에 있다.

use std::collections::{BTreeMap, BTreeSet};

use ruff_python_stdlib::builtins::is_python_builtin;
use ruff_python_stdlib::sys::is_known_standard_library;
use serde::Deserialize;
use serde_json::Value;

use crate::actual_uses::python::libraries::file_formats::Format;
use crate::actual_uses::python::libraries::requirement::{names_in_import_comments, requirement_name};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 표준 라이브러리의 모듈과 내장된 이름을 찾아볼 Python 3의 버전. 나중에 없어지거나 새로 생긴 것도 있어 여러 버전을 함께 본다.
const MINOR_VERSIONS: std::ops::RangeInclusive<u8> = 7..=15;
/// pip의 requirements 파일은 이름이 정해져 있지 않지만, 파일이나 디렉터리의 이름에 이 말을 넣는 것이 관례다.
const REQUIREMENTS: &str = "requirements";

/// 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 의존 목록을 읽는 테스트가 본다.
#[derive(Default, Deserialize)]
struct ListingRules {
    files: BTreeMap<String, DependencyFile>,
    requirements_files: Option<DependencyFile>,
    requirements_extensions: BTreeSet<String>,
    whole_forms: Vec<String>,
    leading_forms: Vec<String>,
}

/// 의존 목록 파일 하나를 읽는 방법. 항목은 이름을 점으로 이어 적고, `*`는 그 자리의 모든 것이다.
#[derive(Deserialize)]
struct DependencyFile {
    format: Format,
    dependencies: Vec<String>,
    #[serde(default)]
    own_name: Vec<String>,
}

/// 이름이 어떤 라이브러리의 것인지.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::python) enum LibraryKind {
    Standard,
    /// 의존 목록에 적힌 라이브러리.
    Listed,
}

/// 의존 목록에 적힌 라이브러리.
pub(in crate::actual_uses::python) struct KnownLibraries {
    listed: BTreeSet<String>,
    /// 프로젝트 자신의 이름.
    own: BTreeSet<String>,
    unreadable: Vec<(ProjectPath, String)>,
    rules: ListingRules,
}

impl KnownLibraries {
    pub(in crate::actual_uses::python) fn read(files: &ProjectFiles) -> Self {
        let rules: ListingRules = serde_json::from_str(include_str!("dependency_files.json")).unwrap_or_default();
        let (mut listed, mut own, mut unreadable) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
        for file in files.iter() {
            let Some(list) = rules.list_in(file) else { continue };
            let read = files.read_text(file).map_err(|error| error.to_string());
            match read.and_then(|text| Ok((list.format.read(&text)?, text))) {
                Ok((content, text)) => {
                    let places = list.dependencies.iter();
                    let here: BTreeSet<String> = places.flat_map(|place| libraries_at(&content, place)).collect();
                    let is_here = |name: &str| here.contains(&normalized(name));
                    listed.extend(names_in_import_comments(&text, is_here).map(normalized));
                    listed.extend(here);
                    own.extend(list.own_name.iter().flat_map(|place| libraries_at(&content, place)));
                }
                Err(reason) => unreadable.push((file.clone(), reason)),
            }
        }
        listed.retain(|name| !own.contains(name));
        Self { listed, own, unreadable, rules }
    }

    /// 형식에 맞지 않아 읽지 못한 의존 목록 파일과 그 까닭.
    pub(in crate::actual_uses::python) fn unreadable(&self) -> &[(ProjectPath, String)] {
        &self.unreadable
    }

    /// `path`가 라이브러리의 이름일 수 있으면, 어떤 라이브러리인지. 프로젝트에 이름이 같은 모듈이 있는지는 보지 않는다.
    pub(in crate::actual_uses::python) fn kind(&self, path: &[String]) -> Option<LibraryKind> {
        if path.first().is_some_and(|first| is_standard(first)) {
            Some(LibraryKind::Standard)
        } else {
            self.lists(path).then_some(LibraryKind::Listed)
        }
    }

    /// `path`나 그 앞부분이 의존 목록에 있는지. 프로젝트 자신의 이름은, 그 이름이나 비슷한 이름(예: `shop`과 `shop-plugin`)이 적혀
    /// 있어도 라이브러리가 아니다.
    pub(in crate::actual_uses::python) fn lists(&self, path: &[String]) -> bool {
        let is_own = path.first().is_some_and(|first| self.own.contains(&normalized(first)));
        !is_own && (1..=path.len()).any(|length| self.lists_whole(&path[..length]))
    }

    /// `path`가 통째로 의존 목록에 있는지. 배포하는 이름은 불러오는 이름보다 길거나(예: `google-cloud-storage`와 `google.cloud`,
    /// `psycopg2-binary`와 `psycopg2`), Python임을 밝히는 말이 붙어 있을 때가 많다(예: `PyYAML`과 `yaml`).
    pub(in crate::actual_uses::python) fn lists_whole(&self, path: &[String]) -> bool {
        let name = normalized(&path.join("."));
        let in_form = |form: &String| form.replace("{}", &name);
        let begins_one = |start: String| {
            let longer = format!("{start}-");
            self.listed.range(longer.clone()..).next().is_some_and(|listed| listed.starts_with(&longer))
        };
        let ListingRules { whole_forms, leading_forms, .. } = &self.rules;
        whole_forms.iter().chain(leading_forms).any(|form| self.listed.contains(&in_form(form)))
            || leading_forms.iter().map(in_form).any(begins_one)
    }
}

impl ListingRules {
    /// `file`이 의존 목록이면, 읽는 방법.
    fn list_in(&self, file: &ProjectPath) -> Option<&DependencyFile> {
        let is_part = file.extension().is_some_and(|extension| self.requirements_extensions.contains(extension));
        let in_requirements = file.parent().is_some_and(|directory| directory.file_name().contains(REQUIREMENTS));
        let is_requirements = is_part && (file.file_name().contains(REQUIREMENTS) || in_requirements);
        self.files.get(file.file_name()).or_else(|| self.requirements_files.as_ref().filter(|_| is_requirements))
    }
}

/// `content`의 `place`에 적은 이름. 글이면 줄마다 의존 하나, 목록이면 글마다 하나, 표이면 이름마다 하나다.
fn libraries_at(content: &Value, place: &str) -> Vec<String> {
    let found = place
        .split('.')
        .fold(vec![content], |found, name| found.into_iter().flat_map(|outer| inside(outer, name)).collect());
    let in_text = |text: &str| text.lines().filter_map(requirement_name).map(normalized).collect::<Vec<_>>();
    let names = |one: &Value| match one {
        Value::String(text) => in_text(text),
        Value::Array(items) => items.iter().filter_map(Value::as_str).flat_map(in_text).collect(),
        Value::Object(table) => table.keys().map(|name| normalized(name)).collect(),
        _ => Vec::new(),
    };
    found.into_iter().flat_map(names).collect()
}

/// `outer`의 바로 안에 `name`으로 적은 것. `*`이면 모두다.
fn inside<'v>(outer: &'v Value, name: &str) -> Vec<&'v Value> {
    match outer {
        Value::Object(table) if name == "*" => table.values().collect(),
        Value::Object(table) => table.get(name).into_iter().collect(),
        Value::Array(items) if name == "*" => items.iter().collect(),
        _ => Vec::new(),
    }
}

/// 표준 라이브러리의 모듈인지. `name`은 최상위 이름이다. `__future__`와 `__main__`도 표준 라이브러리에 있지만 분석기의 목록에는 없다.
pub(in crate::actual_uses::python) fn is_standard(name: &str) -> bool {
    matches!(name, "__future__" | "__main__")
        || MINOR_VERSIONS.into_iter().any(|version| is_known_standard_library(version, name))
}

/// 불러오지 않아도 쓸 수 있는, 언어에 내장된 이름인지(예: `filter`).
pub(in crate::actual_uses::python) fn is_builtin(name: &str) -> bool {
    MINOR_VERSIONS.into_iter().any(|version| is_python_builtin(name, version, false))
}

/// 대소문자와 `-`, `_`, `.`을 구분하지 않게 바꾼 이름. 패키지 저장소도 이렇게 이름을 비교한다.
fn normalized(name: &str) -> String {
    let words: Vec<&str> = name.trim().split(['-', '_', '.']).filter(|word| !word.is_empty()).collect();
    words.join("-").to_ascii_lowercase()
}
