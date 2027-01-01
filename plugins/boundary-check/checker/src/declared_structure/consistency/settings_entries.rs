//! 검사 설정에 적은 경로와 경계가 실제로 있는지 본다.

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::settings::{KnownViolation, SETTINGS_FILE, Settings, UsedThing};
use crate::declared_structure::declaration_problem::{DeclarationProblem, ProblemKind};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

pub(super) fn problems(files: &ProjectFiles, settings: &Settings, structure: &Structure) -> Vec<DeclarationProblem> {
    let mut found = Vec::new();
    if !files.has_directory(&settings.top) {
        found.push(ProblemKind::PathMissing { key: "top".to_owned(), entry: settings.top.to_string() });
    }
    for (place, boundary) in &settings.belongs_to {
        found.extend(belongs_to(files, structure, place, boundary));
    }
    found.extend(
        settings.split_later.keys().filter_map(|boundary| unknown(structure, "split_later", boundary, boundary)),
    );
    found.extend(settings.violations.iter().flat_map(|violation| missing_files(files, violation)));
    let unmatched = settings.unmatched_patterns(files.iter()).into_iter();
    found.extend(unmatched.map(|(key, pattern)| ProblemKind::PatternUnmatched { key, pattern }));
    let file = ProjectPath::project().file(SETTINGS_FILE);
    found.into_iter().map(|kind| DeclarationProblem { file: file.clone(), kind }).collect()
}

fn unknown(structure: &Structure, key: &str, entry: &ProjectPath, boundary: &ProjectPath) -> Option<ProblemKind> {
    structure.interface(boundary).is_none().then(|| ProblemKind::BoundaryUnknown {
        key: key.to_owned(),
        entry: entry.to_string(),
        boundary: boundary.to_string(),
    })
}

fn belongs_to(
    files: &ProjectFiles,
    structure: &Structure,
    place: &ProjectPath,
    boundary: &ProjectPath,
) -> Option<ProblemKind> {
    if !files.has_file(place) && !files.has_directory(place) {
        return Some(ProblemKind::PathMissing { key: "belongs_to".to_owned(), entry: place.to_string() });
    }
    // 경계의 디렉터리에 있는 파일은 그 경계에 속하므로, 이렇게 적은 것은 효과가 없다.
    if structure.interface(place).is_some() {
        return Some(ProblemKind::BoundaryAssigned { entry: place.to_string() });
    }
    unknown(structure, "belongs_to", place, boundary)
}

/// 목록에 적은 위반의 파일 가운데 실제로 없는 것.
fn missing_files(files: &ProjectFiles, violation: &KnownViolation) -> impl Iterator<Item = ProblemKind> {
    let used = match &violation.used {
        UsedThing::File(used) => Some(("violations.used", used)),
        UsedThing::Library(_) => None,
    };
    let written = [("violations.user", &violation.user)].into_iter().chain(used);
    written
        .filter(|(_, file)| !files.has_file(file))
        .map(|(key, file)| ProblemKind::PathMissing { key: key.to_owned(), entry: file.to_string() })
}
