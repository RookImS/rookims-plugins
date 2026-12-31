//! 프로젝트에 없는 이름이 라이브러리인지 가린다. 의존 목록을 적는 방법은 `known_libraries.json`에 있다.

use std::collections::{BTreeMap, BTreeSet};

use ruff_python_stdlib::sys::is_known_standard_library;
use serde::Deserialize;

use crate::actual_uses::python::names::dependency_lines::dependency_lines;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 표준 라이브러리의 모듈을 찾아볼 Python 3의 버전. 나중에 없어지거나 새로 생긴 모듈도 있어 여러 버전을 함께 본다.
const MINOR_VERSIONS: std::ops::RangeInclusive<u8> = 7..=15;
/// 의존 목록을 나눠 적을 때 파일이나 디렉터리의 이름에 넣는 말.
const REQUIREMENTS: &str = "requirements";
/// 의존을 적는 자리를 따로 찾지 않고 파일의 모든 줄을 읽게 하는 빈 목록.
static WHOLE_FILE: BTreeSet<String> = BTreeSet::new();

/// 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 의존 목록을 읽는 테스트가 본다.
#[derive(Default, Deserialize)]
struct ListingStyle {
    dependency_files: BTreeMap<String, BTreeSet<String>>,
    self_describing_files: BTreeSet<String>,
    requirements_extensions: BTreeSet<String>,
    language_prefixes: BTreeSet<String>,
    language_suffixes: BTreeSet<String>,
}

/// 의존 목록에 나오는 이름. 목록의 형식은 도구마다 다르므로, 형식을 읽지 않고 의존을 적는 자리의 낱말만 모은다. 프로젝트 자신의 이름은
/// 뺀다.
pub(in crate::actual_uses::python) struct KnownLibraries {
    listed: BTreeSet<String>,
}

impl KnownLibraries {
    pub(in crate::actual_uses::python) fn read(files: &ProjectFiles) -> Self {
        let style: ListingStyle = serde_json::from_str(include_str!("known_libraries.json")).unwrap_or_default();
        let lists = files.iter().filter_map(|file| Some((file, style.marks_in(file)?)));
        let (mut listed, mut own) = (BTreeSet::new(), BTreeSet::new());
        for (file, marks, text) in lists.filter_map(|(file, marks)| Some((file, marks, files.read_text(file).ok()?))) {
            let mut add = |line| listed.extend(listed_words(line).map(normalized).filter(|word| !word.is_empty()));
            if marks.is_empty() {
                text.lines().for_each(&mut add);
            } else {
                dependency_lines(&text, marks).for_each(&mut add);
            }
            if style.self_describing_files.contains(file.file_name()) {
                own.extend(names_given(&text).map(normalized));
            }
        }
        let shorter: Vec<String> = listed.iter().flat_map(|word| style.without_language(word)).collect();
        listed.extend(shorter);
        listed.retain(|word| !own.contains(word));
        Self { listed }
    }

    /// 프로젝트에 이름이 같은 모듈이 있어도 라이브러리일 수 있는 이름인지.
    pub(in crate::actual_uses::python) fn may_be(&self, path: &[String]) -> bool {
        path.first().is_some_and(|first| is_standard(first)) || self.lists(path)
    }

    /// `path`나 그 앞부분이 의존 목록에 있는지.
    pub(in crate::actual_uses::python) fn lists(&self, path: &[String]) -> bool {
        (1..=path.len()).any(|length| self.lists_whole(&path[..length]))
    }

    /// `path`가 통째로 의존 목록에 있는지. 배포하는 이름은 `google-cloud-storage`와 `google.cloud`, `psycopg2-binary`와 `psycopg2`처럼
    /// 불러오는 이름보다 길 때가 많으므로, 앞부분이 맞으면 같은 것으로 본다.
    pub(in crate::actual_uses::python) fn lists_whole(&self, path: &[String]) -> bool {
        let name = normalized(&path.join("."));
        let longer = format!("{name}-");
        self.listed.contains(&name)
            || self.listed.range(longer.clone()..).next().is_some_and(|word| word.starts_with(&longer))
    }
}

impl ListingStyle {
    /// `file`이 의존 목록이면, 의존을 적는 자리의 이름에 들어가는 말.
    fn marks_in(&self, file: &ProjectPath) -> Option<&BTreeSet<String>> {
        let is_part = file.extension().is_some_and(|extension| self.requirements_extensions.contains(extension));
        let in_requirements = file.parent().is_some_and(|directory| directory.file_name().contains(REQUIREMENTS));
        let is_requirements = is_part && (file.file_name().contains(REQUIREMENTS) || in_requirements);
        self.dependency_files.get(file.file_name()).or_else(|| is_requirements.then_some(&WHOLE_FILE))
    }

    /// `word`에서 Python임을 밝히는 말을 뗀 이름.
    fn without_language(&self, word: &str) -> Vec<String> {
        let starts = self.language_prefixes.iter().filter_map(|start| word.strip_prefix(start.as_str()));
        let ends = self.language_suffixes.iter().filter_map(|end| word.strip_suffix(end.as_str()));
        starts.chain(ends).filter(|rest| !rest.is_empty()).map(str::to_owned).collect()
    }
}

/// 의존을 적은 `line`의 낱말. 주석은 의존의 옆에 이름만 적은 것(예: `opencv-python  # cv2`)일 때만 본다. 문장으로 쓴 주석에는 라이브러리의
/// 이름이 아닌 낱말도 나오기 때문이다.
fn listed_words(line: &str) -> impl Iterator<Item = &str> {
    let (listing, comment) = line.split_once('#').unwrap_or((line, ""));
    let only_names = comment.split(',').all(|name| name.split_whitespace().count() <= 1);
    words(listing).chain(words(if only_names && !listing.trim().is_empty() { comment } else { "" }))
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|one: char| !(one.is_ascii_alphanumeric() || "-_.".contains(one)))
}

/// `text`에서 `name = "shop"`이나 `module-name = "shop"`처럼 붙인 이름. 표 안에 적은 이름(예: `{ name = "build" }`)과 여러 낱말로 된
/// 이름은 도구의 설정에 나오는 것이다.
fn names_given(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices("name").filter_map(|(at, key)| {
        let before = text[..at].rsplit('\n').next()?;
        let value = text[at + key.len()..].trim_start().strip_prefix('=')?;
        let value = value.trim_start_matches([' ', '"', '\'']).split(['"', '\'', ',', ')', '\n']).next()?;
        let is_own = !before.contains('{') && !before.ends_with(char::is_alphanumeric);
        let mut names = words(value);
        names.next().filter(|_| is_own && names.next().is_none())
    })
}

/// 표준 라이브러리의 모듈인지. `name`은 최상위 이름이다. `__future__`도 표준 라이브러리에 있지만 분석기의 목록에는 없다.
pub(in crate::actual_uses::python) fn is_standard(name: &str) -> bool {
    name == "__future__" || MINOR_VERSIONS.into_iter().any(|version| is_known_standard_library(version, name))
}

/// 대소문자와 `-`, `_`, `.`을 구분하지 않게 바꾼 이름. 패키지 저장소도 이렇게 이름을 비교한다.
fn normalized(name: &str) -> String {
    let words: Vec<&str> = name.split(['-', '_', '.']).filter(|word| !word.is_empty()).collect();
    words.join("-").to_ascii_lowercase()
}
