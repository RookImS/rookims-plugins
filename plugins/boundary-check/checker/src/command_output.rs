//! 명령의 결과를 글이나 JSON으로 만든다. 글의 틀은 `command_output.json`에 있다.

use std::collections::BTreeMap;
use std::path::Path;

use boundary_check::declared_structure::access::structure::Structure;
use boundary_check::declared_structure::declaration_files::interface::INTERFACE_FILE;
use boundary_check::declared_structure::declaration_files::settings::FileClass;
use boundary_check::declared_structure::declarations::Declarations;
use boundary_check::declared_structure::overview::structure_record;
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
    more_of_kind: String,
    no_kind: String,
    left_out: String,
    repository_unknown: String,
    declarations_unreadable: String,
    summary: String,
    no_owner: String,
    no_owner_yet: String,
    owner: String,
    owner_yet: String,
    note: String,
    read_first: String,
    structure_record: String,
    usable_files: String,
    none: String,
    line: String,
    line_with_note: String,
    granted: String,
    scope_public: String,
    scope_private: String,
    scope_assigned: String,
    scope_tests: String,
    notes: NoteTexts,
}

/// 파일을 고치기 전에 알릴 글. 검사 설정이나 인터페이스 파일에서, 알릴 것을 적어 둔 표의 이름으로 나눈다.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteTexts {
    tests: NoteText,
    hidden_relation_tests: NoteText,
    experiments: NoteText,
    do_not_edit: NoteText,
    split_later: NoteText,
    hidden_relations: NoteText,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoteText {
    /// 규칙 문서의 절.
    rule: String,
    message: String,
}

impl NoteText {
    fn note(&self, code: &'static str, about: &str, values: &[(&str, &str)]) -> Note<'_> {
        Note { code, rule: &self.rule, about: about.to_owned(), message: fill(&self.message, values) }
    }
}

/// 정한 모양으로 결과를 만드는 것.
pub struct Output {
    format: Format,
    text: Text,
}

/// 고치기 전에 읽을 것과 쓸 수 있는 것.
#[derive(Default, Serialize)]
struct Usable<'a> {
    file: String,
    /// 거짓이면 아직 만들지 않은 파일이다. 프로젝트의 파일이 아니면 확인하지 않으므로 없다.
    exists: Option<bool>,
    boundary: Option<&'a ProjectPath>,
    notes: Vec<Note<'a>>,
    read_first: Vec<ProjectPath>,
    /// 계산이나 처리를 새로 작성하기 전에, 이미 맡은 경계가 있는지 찾아볼 구조 기록. 아직 만들지 않았으면 없다.
    structure_record: Option<ProjectPath>,
    /// 선언에 따라 쓸 수 있는 파일. 어느 경계에도 속하지 않는 파일과, 선언한 대로만 쓰지 않아도 되는 코드(예: 테스트)에는 없다.
    /// 그런 코드가 무엇을 쓸 수 있는지는 `notes`에 있다.
    files: Option<Vec<UsableFile<'a>>>,
}

/// 고치기 전에 알아야 할 것 하나.
#[derive(Serialize)]
struct Note<'a> {
    /// 이것을 적어 둔 표의 이름(예: `do_not_edit`).
    code: &'static str,
    rule: &'a str,
    /// 무엇에 관한 것인지. 검사 설정에 적은 패턴이나 경계다.
    about: String,
    message: String,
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

    /// 찾은 것의 종류에 `code`가 없다는 것.
    pub fn no_kind(&self, code: &str) -> String {
        fill(&self.text.no_kind, &[("code", code)])
    }

    /// `commit` 뒤에 생긴 것만 보여 줄 때, 전부터 있던 것을 몇 개 뺐는지 알리는 줄. 뺀 것이 없거나 JSON이면 빈 문자열이다.
    pub fn left_out(&self, count: usize, commit: Option<&str>) -> String {
        match commit {
            Some(commit) if count > 0 && self.format == Format::Text => {
                fill(&self.text.left_out, &[("count", &count.to_string()), ("commit", commit)])
            }
            _ => String::new(),
        }
    }

    /// 프로젝트 안에 따로 있는 저장소가 `commit`에서 어떤 상태였는지 알 수 없다는 메시지.
    pub fn repository_unknown(&self, place: &ProjectPath, commit: &str) -> String {
        fill(&self.text.repository_unknown, &[("place", &place.to_string()), ("commit", commit)])
    }

    /// `commit`의 선언을 읽을 수 없어, 전부터 있던 것까지 보여 준다는 메시지.
    pub fn declarations_unreadable(&self, commit: &str) -> String {
        fill(&self.text.declarations_unreadable, &[("commit", commit)])
    }

    /// 선언에 문제가 있어 답이 틀릴 수 있다는 것.
    pub fn declaration_problems(&self) -> &str {
        &self.text.declaration_problems
    }

    /// 검사에서 찾은 것. 글에서는 판정하지 못한 것을 종류마다 첫 번째 것과 나머지의 수로 모은다. 수백 개가 되기도 해, 하나씩 모두
    /// 보이면 위반이 묻힌다.
    pub fn findings(&self, findings: &[Finding]) -> Result<String, serde_json::Error> {
        if self.format == Format::Json {
            return json(&findings);
        }
        let mut left: BTreeMap<&str, usize> = BTreeMap::new();
        for finding in findings.iter().filter(|one| one.kind == FindingKind::Unjudged) {
            *left.entry(&finding.code).or_default() += 1;
        }
        let mut text = String::new();
        for finding in findings {
            let more = match finding.kind {
                FindingKind::Unjudged => match left.remove(finding.code.as_str()) {
                    Some(count) => count - 1,
                    // 이 종류의 첫 번째 것을 이미 보였다.
                    None => continue,
                },
                FindingKind::Violation | FindingKind::Notice => 0,
            };
            text.push_str(&self.finding(finding));
            if more > 0 {
                let values = [("count", &*more.to_string()), ("code", &finding.code)];
                text.push_str(&fill(&self.text.more_of_kind, &values));
            }
            text.push('\n');
        }
        Ok(text + &self.summary(findings))
    }

    /// 찾은 것을 모으지 않고 하나씩 모두.
    pub fn each_finding(&self, findings: &[Finding]) -> Result<String, serde_json::Error> {
        if self.format == Format::Json {
            return json(&findings);
        }
        let text: String = findings.iter().map(|finding| self.finding(finding) + "\n").collect();
        Ok(text + &self.summary(findings))
    }

    fn finding(&self, finding: &Finding) -> String {
        let kind = match finding.kind {
            FindingKind::Violation => "violation",
            FindingKind::Unjudged => "unjudged",
            FindingKind::Notice => "notice",
        };
        let place = finding.line.map_or_else(|| finding.file.to_string(), |line| format!("{}:{line}", finding.file));
        fill(
            &self.text.finding,
            &[
                ("kind", kind),
                ("place", &place),
                ("code", &finding.code),
                ("rule", &finding.rule),
                ("message", &finding.message),
                ("fix", &finding.fix),
            ],
        )
    }

    fn summary(&self, findings: &[Finding]) -> String {
        let count = |kind| findings.iter().filter(|finding| finding.kind == kind).count().to_string();
        fill(
            &self.text.summary,
            &[
                ("violations", &count(FindingKind::Violation)),
                ("unjudged", &count(FindingKind::Unjudged)),
                ("notices", &count(FindingKind::Notice)),
            ],
        )
    }

    /// 물은 파일마다, 고치기 전에 알아야 할 것과 읽을 인터페이스 파일, 그 파일이 쓸 수 있는 다른 경계의 파일. `asked`는 물은 경로와,
    /// 프로젝트의 파일이면 그 위치다. 프로젝트의 파일이 아니면 어느 경계에도 속하지 않는다.
    pub fn usable(
        &self,
        files: &ProjectFiles,
        declarations: &Declarations,
        asked: &[(&Path, Option<ProjectPath>)],
    ) -> Result<String, serde_json::Error> {
        let answer = |(given, place): &'_ (&Path, Option<ProjectPath>)| match place {
            Some(file) => self.usable_by(files, declarations, file),
            None => Usable { file: given.display().to_string(), ..Usable::default() },
        };
        let found: Vec<Usable<'_>> = asked.iter().map(answer).collect();
        if self.format == Format::Json {
            return json(&found);
        }
        let text = |((given, place), found): (&(&Path, Option<ProjectPath>), &Usable<'_>)| match place {
            Some(_) => self.usable_text(found),
            None => self.no_file(given) + "\n",
        };
        Ok(asked.iter().zip(&found).map(text).collect::<Vec<_>>().join("\n"))
    }

    fn usable_by<'a>(
        &'a self,
        files: &'a ProjectFiles,
        declarations: &'a Declarations,
        file: &ProjectPath,
    ) -> Usable<'a> {
        let structure = &declarations.structure;
        let (boundary, exists) = (structure.owner(file), files.has_file(file));
        let interfaces = boundary.into_iter().flat_map(|boundary| structure.chain(boundary));
        Usable {
            file: file.to_string(),
            exists: Some(exists),
            boundary,
            notes: self.notes(declarations, file),
            // 최상위 경계에는 인터페이스 파일이 없을 수도 있다.
            read_first: interfaces.map(|one| one.file(INTERFACE_FILE)).filter(|one| files.has_file(one)).collect(),
            structure_record: boundary.map(|_| structure_record::path(structure)).filter(|one| files.has_file(one)),
            files: boundary
                .filter(|_| declarations.settings.is_implementation(file))
                .map(|boundary| usable_files(files, structure, boundary)),
        }
    }

    fn usable_text(&self, found: &Usable<'_>) -> String {
        let owner = found.boundary.map_or_default(ToString::to_string);
        let head = match (found.boundary, found.exists) {
            (Some(_), Some(false)) => &self.text.owner_yet,
            (Some(_), _) => &self.text.owner,
            (None, Some(false)) => &self.text.no_owner_yet,
            (None, _) => &self.text.no_owner,
        };
        let mut text = fill(head, &[("file", &found.file), ("boundary", &owner)]);
        for note in &found.notes {
            text.push_str(&fill(&self.text.note, &[("message", &note.message), ("rule", note.rule)]));
        }
        if found.boundary.is_none() {
            return text;
        }
        text.push_str(&self.text.read_first);
        text.extend(found.read_first.iter().map(|path| self.line(path, None)));
        if found.read_first.is_empty() {
            text.push_str(&self.text.none);
        }
        if let Some(record) = &found.structure_record {
            text.push_str(&fill(&self.text.structure_record, &[("file", &record.to_string())]));
        }
        let Some(opened) = &found.files else { return text };
        text.push_str(&self.text.usable_files);
        for one in opened {
            let granted = one.relations.first().map(|granting| {
                let boundary = granting.boundary.to_string();
                fill(&self.text.granted, &[("relation", granting.relation), ("boundary", &boundary)])
            });
            text.push_str(&self.line(one.file, granted));
        }
        if opened.is_empty() {
            text.push_str(&self.text.none);
        }
        text
    }

    /// 검사 설정과 인터페이스 파일에 적어 둔 것 가운데, 파일을 고치기 전에 알아야 할 것.
    fn notes(&self, declarations: &Declarations, file: &ProjectPath) -> Vec<Note<'_>> {
        let (settings, structure, texts) = (&declarations.settings, &declarations.structure, &self.text.notes);
        let mut found: Vec<Note<'_>> = Vec::new();
        for (class, pattern, note) in settings.classes(file) {
            let text = match class {
                FileClass::Test => &texts.tests,
                FileClass::HiddenRelationTest => &texts.hidden_relation_tests,
                FileClass::Experiment => &texts.experiments,
                FileClass::DoNotEdit => &texts.do_not_edit,
            };
            let note = text.note(class.key(), pattern, &[("note", note)]);
            // 같은 분류의 패턴 여럿에 맞는 파일도 있다.
            if found.iter().all(|one| one.message != note.message) {
                found.push(note);
            }
        }
        // 구현 코드가 아니면(예: 테스트), 고쳐도 경계를 나누는 일이나 숨은 관계의 다른 쪽에는 영향이 없다.
        if let Some(boundary) = structure.owner(file).filter(|_| settings.is_implementation(file)) {
            if let Some(plan) = settings.split_later.get(boundary) {
                let boundary = boundary.to_string();
                let values = [("boundary", &*boundary), ("note", plan)];
                found.push(texts.split_later.note("split_later", &boundary, &values));
            }
            for (this, other, reason) in structure.hidden_relations(boundary) {
                let values = [("other", &*other.to_string()), ("note", reason)];
                found.push(texts.hidden_relations.note("hidden_relations", &this.to_string(), &values));
            }
        }
        found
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

/// `boundary`의 구현 코드가 쓸 수 있는 다른 경계의 파일. 디렉터리로 적은 것은 그 안의 파일로 풀어 보여 준다.
fn usable_files<'a>(
    files: &'a ProjectFiles,
    structure: &'a Structure,
    boundary: &'a ProjectPath,
) -> Vec<UsableFile<'a>> {
    let inside = |entry: &ProjectPath| {
        files.iter().filter(|one| entry.contains(one) && structure.refusal(boundary, one).is_none()).collect()
    };
    let opened = structure
        .usable(boundary)
        .into_iter()
        .flat_map(|entry| if files.has_directory(entry) { inside(entry) } else { vec![entry] });
    let granted = |file| {
        let relations = structure.granting_relations(boundary, file);
        relations.map(|(boundary, relation)| Granting { boundary, relation: &relation.entry }).collect()
    };
    opened.map(|file| UsableFile { file, relations: granted(file) }).collect()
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
