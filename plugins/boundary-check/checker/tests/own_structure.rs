//! 검사기 자신의 코드가 규칙을 지키는지, 검사기로 확인한다.

use std::path::Path;

use boundary_check::actual_uses::code_uses::uses_in_code;
use boundary_check::declared_structure::declaration_files::settings::SETTINGS_FILE;
use boundary_check::declared_structure::declarations::Declarations;
use boundary_check::project_files::files::ProjectFiles;
use boundary_check::violations::check::check;
use boundary_check::violations::finding::{Finding, FindingKind};

/// 상태의 이름이 나오지만 그 상태를 다루지는 않는 일반 코드의 파일. 앞의 것은 명령의 도움말에 검사 설정의 이름을 적는다. 뒤의 것은
/// 훅이 볼 프로젝트를 찾으려고 검사 설정이 있는지만 보고, 내용은 읽지 않는다.
const ONLY_NAMES_A_STATE: [&str; 2] = ["checker/src/main.rs", "hooks/project_files/projects.py"];

#[test]
fn the_checker_follows_the_rules_it_checks() {
    let files = ProjectFiles::scan(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap(), SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    let interfaces = declarations.structure.boundaries().map(|(_, interface)| interface);
    let states = interfaces.flat_map(|interface| interface.owned_state.keys().cloned()).collect();
    let uses = uses_in_code(&files, &states);
    assert!(uses.uses.len() > 500, "사용을 거의 찾지 못했으면 확인한 것이 없다: {}", uses.uses.len());
    assert!(uses.exposed_types.len() > 50, "드러난 타입을 거의 찾지 못했다: {}", uses.exposed_types.len());
    let mut found = check(&files, &declarations, Some(&uses)).unwrap();
    found.retain(|one| one.kind != FindingKind::Notice);
    // 테스트는 검사할 프로젝트를 만들려고 선언 파일의 이름을 적는다.
    let is_only_named = |one: &Finding| {
        declarations.settings.is_test(&one.file) || ONLY_NAMES_A_STATE.contains(&&*one.file.to_string())
    };
    found.retain(|one| !(one.code == "state_named_elsewhere" && is_only_named(one)));
    assert_eq!(found, []);
}
