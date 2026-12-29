//! 이 플러그인에 적어 둔 구조가 규칙에 맞는지, 검사기로 확인한다.

use std::path::Path;

use boundary_check::declared_structure::declaration_files::settings::SETTINGS_FILE;
use boundary_check::declared_structure::declarations::Declarations;
use boundary_check::project_files::files::ProjectFiles;
use boundary_check::violations::check::declaration_findings;

#[test]
fn the_declarations_of_this_plugin_follow_the_rules() {
    let plugin = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let files = ProjectFiles::scan(plugin, SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    assert_eq!(declaration_findings(&declarations.problems).unwrap(), []);
}
