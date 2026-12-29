//! 디스크에서 무엇을 프로젝트의 파일로 보는지.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

const MARKER: &str = "marker.toml";

fn project(files: &[(&str, &str)]) -> TempDir {
    let directory = TempDir::new().unwrap();
    for (name, text) in files {
        let place = directory.path().join(name);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }
    directory
}

fn listed(files: &ProjectFiles) -> Vec<String> {
    files.iter().map(ToString::to_string).collect()
}

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

#[test]
fn files_left_out_of_version_control_are_not_listed_but_still_exist() {
    let directory = project(&[
        (".gitignore", "generated/\n"),
        (".git/config", ""),
        (".github/ci.yml", ""),
        ("app/main.py", ""),
        ("generated/client.py", ""),
    ]);
    let files = ProjectFiles::scan(directory.path(), MARKER).unwrap();
    assert_eq!(listed(&files), [".github/ci.yml", ".gitignore", "app/main.py"]);
    assert!(files.has_file(&path("generated/client.py")));
    assert!(files.has_directory(&path("generated")));
}

#[test]
fn a_name_must_match_letter_for_letter() {
    let directory = project(&[("app/Order.py", "")]);
    let files = ProjectFiles::scan(directory.path(), MARKER).unwrap();
    assert!(files.has_file(&path("app/Order.py")));
    assert!(!files.has_file(&path("app/order.py")));
    assert!(!files.has_file(&path("App/Order.py")));
    assert!(!files.has_file(&path("app")));
    assert!(!files.has_directory(&path("app/Order.py")));
}

#[test]
fn a_directory_with_its_own_marker_is_another_project() {
    let directory =
        project(&[(MARKER, ""), ("app/main.py", ""), ("examples/shop/marker.toml", ""), ("examples/shop/a/b.py", "")]);
    let files = ProjectFiles::scan(directory.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py", MARKER]);
    assert_eq!(files.separate_projects().collect::<Vec<_>>(), [&path("examples/shop")]);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_not_files() {
    let directory = project(&[("app/payment/fee.py", "")]);
    std::os::unix::fs::symlink(directory.path().join("app/payment/fee.py"), directory.path().join("app/fee.py"))
        .unwrap();
    let files = ProjectFiles::scan(directory.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/payment/fee.py"]);
    assert!(!files.has_file(&path("app/fee.py")));
    assert_eq!(files.locate(Path::new("app/fee.py")), Some(path("app/payment/fee.py")));
}

#[test]
fn text_is_read_and_written_inside_the_project() {
    let directory = project(&[("app/main.py", "print()")]);
    let files = ProjectFiles::scan(directory.path(), MARKER).unwrap();
    assert_eq!(files.read_text(&path("app/main.py")).unwrap(), "print()");
    files.write_text(&path("app/record.toml"), "a = 1\n").unwrap();
    assert_eq!(files.read_text(&path("app/record.toml")).unwrap(), "a = 1\n");
    assert!(files.read_text(&path("app/missing.py")).unwrap_err().to_string().contains("missing.py"));
}

#[test]
fn a_missing_project_directory_is_an_error() {
    let directory = project(&[]);
    assert!(ProjectFiles::scan(&directory.path().join("nowhere"), MARKER).is_err());
}
