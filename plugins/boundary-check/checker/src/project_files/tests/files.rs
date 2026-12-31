//! 디스크에서 무엇을 프로젝트의 파일로 보는지.

use std::path::Path;

use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::tests::sample_project::SampleProject;

const MARKER: &str = "marker.toml";

fn listed(files: &ProjectFiles) -> Vec<String> {
    files.iter().map(ToString::to_string).collect()
}

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

#[test]
fn files_left_out_of_version_control_are_not_listed_but_still_exist() {
    let project = SampleProject::new(&[
        (".gitignore", "generated/\n"),
        (".git/config", ""),
        (".github/ci.yml", ""),
        ("app/main.py", ""),
        ("generated/client.py", ""),
    ]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), [".github/ci.yml", ".gitignore", "app/main.py"]);
    assert!(files.has_file(&path("generated/client.py")));
    assert!(files.has_directory(&path("generated")));
}

#[test]
fn a_name_must_match_letter_for_letter() {
    let project = SampleProject::new(&[("app/Order.py", "")]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert!(files.has_file(&path("app/Order.py")));
    assert!(!files.has_file(&path("app/order.py")));
    assert!(!files.has_file(&path("App/Order.py")));
    assert!(!files.has_file(&path("app")));
    assert!(!files.has_directory(&path("app/Order.py")));
}

#[test]
fn a_directory_with_its_own_marker_is_another_project() {
    let project = SampleProject::new(&[
        (MARKER, ""),
        ("app/main.py", ""),
        ("examples/shop/marker.toml", ""),
        ("examples/shop/a/b.py", ""),
    ]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py", MARKER]);
    assert_eq!(files.separate_projects().collect::<Vec<_>>(), [&path("examples/shop")]);
}

#[test]
fn installed_libraries_are_not_the_files_of_the_project() {
    let project = SampleProject::new(&[("app/main.py", ""), ("env/pyvenv.cfg", ""), ("env/lib/requests/api.py", "")]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py"]);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_not_files() {
    let project = SampleProject::new(&[("app/payment/fee.py", "")]);
    std::os::unix::fs::symlink(project.path().join("app/payment/fee.py"), project.path().join("app/fee.py")).unwrap();
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/payment/fee.py"]);
    assert!(!files.has_file(&path("app/fee.py")));
    assert_eq!(files.locate(Path::new("app/fee.py")), Some(path("app/payment/fee.py")));
}

#[test]
fn text_is_read_and_written_inside_the_project() {
    let project = SampleProject::new(&[("app/main.py", "print()")]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(files.read_text(&path("app/main.py")).unwrap(), "print()");
    files.write_text(&path("app/record.toml"), "a = 1\n").unwrap();
    assert_eq!(files.read_text(&path("app/record.toml")).unwrap(), "a = 1\n");
    assert!(files.read_text(&path("app/missing.py")).unwrap_err().to_string().contains("missing.py"));
}

#[test]
fn a_missing_project_directory_is_an_error() {
    let project = SampleProject::new(&[]);
    assert!(ProjectFiles::scan(&project.path().join("nowhere"), MARKER).is_err());
}
