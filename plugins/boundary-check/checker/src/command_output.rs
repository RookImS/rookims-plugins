//! 명령의 결과를 글이나 JSON으로 만든다. 글의 틀은 `command_output.json`에 있다.

use std::path::Path;

use boundary_check::declared_structure::access::structure::Structure;
use boundary_check::declared_structure::declaration_files::interface::INTERFACE_FILE;
use boundary_check::declared_structure::declarations::Declarations;
use boundary_check::project_files::files::ProjectFiles;
use boundary_check::project_files::project_path::ProjectPath;
use boundary_check::violations::finding::{Finding, FindingKind};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};

const TEXT: &str = include_str!("command_output.json");

/// 결과를 내보내는 모양.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// 사람과 에이전트가 읽는 글.
    #[default]
    #[value(help = "Text for people and agents")]
    Text,
    /// 다른 프로그램이 읽는 JSON.
    #[value(help = "JSON for other programs")]
    Json,
}

/// 글의 틀. `{이름}`은 코드가 채운다.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    no_project: String,
    no_file: String,
    declaration_problems: String,
    finding: String,
    summary: String,
    no_owner: String,
    usable_head: String,
    usable_files: String,
    none: String,
    line: String,
    line_with_note: String,
    granted: String,
    scope_public: String,
    scope_private: String,
    scope_assigned: String,
    scope_tests: String,
}

/// 정한 모양으로 결과를 만드는 것.
pub struct Output {
    format: Format,
    text: Text,
}

/// 고치기 전에 읽을 것과 쓸 수 있는 것.
#[derive(Serialize)]
struct Usable<'a> {
    file: &'a ProjectPath,
    boundary: Option<&'a ProjectPath>,
    read_first: Vec<ProjectPath>,
    files: Vec<UsableFile<'a>>,
}

#[derive(Serialize)]
struct UsableFile<'a> {
    file: &'a ProjectPath,
    /// 쓸 수 있게 하는 선언. 바로 하위의 파일이면 선언이 없어도 쓸 수 있으므로 비어 있다.
    relations: Vec<Granting<'a>>,
}

#[derive(Serialize)]
struct Granting<'a> {
    boundary: &'a ProjectPath,
    relation: &'a str,
}

/// 약속을 바꿀 때 찾아볼 범위.
#[derive(Serialize)]
struct SearchScope<'a> {
    file: &'a ProjectPath,
    boundary: Option<ProjectPath>,
    includes_descendants: bool,
    places: Vec<SearchPlace<'a>>,
}

#[derive(Serialize)]
struct SearchPlace<'a> {
    path: ProjectPath,
    /// 경계의 디렉터리 밖에 있는 곳이면, 그곳이 속하는 경계.
    belongs_to: Option<&'a ProjectPath>,
}

impl Output {
    pub fn new(format: Format) -> Result<Self, serde_json::Error> {
        Ok(Self { format, text: serde_json::from_str(TEXT)? })
    }

    pub fn no_project(&self) -> String {
        self.text.no_project.clone()
    }

    pub fn no_file(&self, file: &Path) -> String {
        fill(&self.text.no_file, &[("file", &file.display().to_string())])
    }

    /// 선언에 문제가 있어 답이 틀릴 수 있다는 것.
    pub fn declaration_problems(&self) -> &str {
        &self.text.declaration_problems
    }

    /// 검사에서 찾은 것.
    pub fn findings(&self, findings: &[Finding]) -> Result<String, serde_json::Error> {
        if self.format == Format::Json {
            return json(&findings);
        }
        let mut text = String::new();
        for finding in findings {
            let kind = match finding.kind {
                FindingKind::Violation => "violation",
                FindingKind::Unjudged => "unjudged",
                FindingKind::Notice => "notice",
            };
            let place =
                finding.line.map_or_else(|| finding.file.to_string(), |line| format!("{}:{line}", finding.file));
            text.push_str(&fill(
                &self.text.finding,
                &[
                    ("kind", kind),
                    ("place", &place),
                    ("code", &finding.code),
                    ("rule", &finding.rule),
                    ("message", &finding.message),
                    ("fix", &finding.fix),
                ],
            ));
        }
        let count = |kind| findings.iter().filter(|finding| finding.kind == kind).count().to_string();
        text.push_str(&fill(
            &self.text.summary,
            &[
                ("violations", &count(FindingKind::Violation)),
                ("unjudged", &count(FindingKind::Unjudged)),
                ("notices", &count(FindingKind::Notice)),
            ],
        ));
        Ok(text)
    }

    /// 파일을 고치기 전에 읽을 인터페이스 파일과, 그 파일이 쓸 수 있는 다른 경계의 파일.
    pub fn usable(
        &self,
        files: &ProjectFiles,
        structure: &Structure,
        file: &ProjectPath,
    ) -> Result<String, serde_json::Error> {
        let boundary = structure.owner(file);
        let mut found = Usable { file, boundary, read_first: Vec::new(), files: Vec::new() };
        if let Some(boundary) = boundary {
            // 최상위 경계에는 인터페이스 파일이 없을 수도 있다.
            let interfaces = structure.chain(boundary).map(|above| above.file(INTERFACE_FILE));
            found.read_first = interfaces.filter(|path| files.has_file(path)).collect();
            // 디렉터리로 적은 것은 그 안의 파일로 풀어 보여 준다.
            let inside = |entry: &ProjectPath| {
                files.iter().filter(|one| entry.contains(one) && structure.refusal(boundary, one).is_none()).collect()
            };
            let opened = structure
                .usable(boundary)
                .into_iter()
                .flat_map(|entry| if files.has_directory(entry) { inside(entry) } else { vec![entry] });
            for used in opened {
                let relations = structure
                    .granting_relations(boundary, used)
                    .map(|(boundary, relation)| Granting { boundary, relation: &relation.entry })
                    .collect();
                found.files.push(UsableFile { file: used, relations });
            }
        }
        if self.format == Format::Json {
            return json(&found);
        }
        let file = file.to_string();
        let Some(boundary) = boundary else { return Ok(fill(&self.text.no_owner, &[("file", &file)])) };
        let mut text = fill(&self.text.usable_head, &[("file", &file), ("boundary", &boundary.to_string())]);
        text.extend(found.read_first.iter().map(|path| self.line(path, None)));
        if found.read_first.is_empty() {
            text.push_str(&self.text.none);
        }
        text.push_str(&self.text.usable_files);
        for one in &found.files {
            let granted = one.relations.first().map(|granting| {
                let boundary = granting.boundary.to_string();
                fill(&self.text.granted, &[("relation", granting.relation), ("boundary", &boundary)])
            });
            text.push_str(&self.line(one.file, granted));
        }
        if found.files.is_empty() {
            text.push_str(&self.text.none);
        }
        Ok(text)
    }

    /// 파일에 적은 약속을 바꿀 때, 영향을 받는 코드를 찾아볼 곳(규칙 5.4절).
    pub fn scope(&self, declarations: &Declarations, file: &ProjectPath) -> Result<String, serde_json::Error> {
        let scope = declarations.structure.scope(file);
        let mut found = SearchScope { file, boundary: None, includes_descendants: false, places: Vec::new() };
        if let Some(scope) = scope {
            let inside = |boundary: &ProjectPath| {
                *boundary == scope.boundary || (scope.includes_descendants && scope.boundary.contains(boundary))
            };
            let assigned = declarations.settings.belongs_to.iter().filter(|(_, boundary)| inside(boundary));
            found.places.push(SearchPlace { path: scope.boundary.clone(), belongs_to: None });
            found.places.extend(
                assigned.map(|(place, boundary)| SearchPlace { path: place.clone(), belongs_to: Some(boundary) }),
            );
            found.includes_descendants = scope.includes_descendants;
            found.boundary = Some(scope.boundary);
        }
        if self.format == Format::Json {
            return json(&found);
        }
        let file = file.to_string();
        let Some(boundary) = &found.boundary else { return Ok(fill(&self.text.no_owner, &[("file", &file)])) };
        let head = if found.includes_descendants { &self.text.scope_public } else { &self.text.scope_private };
        let mut text = fill(head, &[("file", &file), ("boundary", &boundary.to_string())]);
        for place in &found.places {
            let note = place
                .belongs_to
                .map(|boundary| fill(&self.text.scope_assigned, &[("boundary", &boundary.to_string())]));
            text.push_str(&self.line(&place.path, note));
        }
        if found.includes_descendants {
            text.push_str(&self.text.scope_tests);
        }
        Ok(text)
    }

    fn line(&self, path: &ProjectPath, note: Option<String>) -> String {
        let path = path.to_string();
        match note {
            Some(note) => fill(&self.text.line_with_note, &[("path", &path), ("note", &note)]),
            None => fill(&self.text.line, &[("path", &path)]),
        }
    }
}

/// 다른 프로그램이 읽을 JSON. 글처럼 줄바꿈으로 끝낸다.
fn json(value: &impl Serialize) -> Result<String, serde_json::Error> {
    Ok(serde_json::to_string_pretty(value)? + "\n")
}

/// 틀의 `{이름}`을 앞에서부터 한 번만 훑으며 채운다. 채운 값 안의 괄호는 다시 채우지 않는다.
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut filled = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        filled.push_str(before);
        let known = after
            .split_once('}')
            .and_then(|(name, after)| values.iter().find(|(key, _)| *key == name).map(|(_, value)| (*value, after)));
        let (value, after) = known.unwrap_or(("{", after));
        filled.push_str(value);
        rest = after;
    }
    filled + rest
}
