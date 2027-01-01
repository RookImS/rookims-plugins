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

/// 저장소 `repository`의 파일을 모두 커밋한다. 커밋한 것이 있어야 worktree를 더할 수 있다.
fn commit(project: &SampleProject, repository: &str) {
    project.git(&["-C", repository, "add", "-A"]);
    // 개발자의 git 설정에 따라 달라지지 않게 한다.
    let settings = ["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgSign=false"];
    project.git(&[&["-C", repository], &settings[..], &["commit", "-q", "--no-verify", "-m", "add"]].concat());
}

/// 저장소 `repository`에서 갈라져 나온 worktree를 `place`에 만든다. `place`는 저장소의 디렉터리를 기준으로 적는다.
fn add_worktree(project: &SampleProject, repository: &str, place: &str) {
    project.git(&["-C", repository, "worktree", "add", "-q", "--detach", place]);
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
fn a_file_git_tracks_is_listed_though_a_pattern_matches_it() {
    let project = SampleProject::new(&[
        (".gitignore", "lib/\n"),
        ("app/lib/tracked.py", ""),
        ("app/lib/untracked.py", ""),
        ("app/lib/removed.py", ""),
        ("env/lib/api.py", ""),
        ("env/pyvenv.cfg", ""),
    ]);
    project.git(&["init", "-q"]);
    project.git(&["add", "-f", "app/lib/tracked.py", "app/lib/removed.py", "env/lib/api.py"]);
    project.remove("app/lib/removed.py");
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), [".gitignore", "app/lib/tracked.py"]);
    // 저장소의 아래쪽 디렉터리가 프로젝트여도 같다.
    let files = ProjectFiles::scan(&project.path().join("app"), MARKER).unwrap();
    assert_eq!(listed(&files), ["lib/tracked.py"]);
}

#[test]
fn each_repository_inside_the_project_has_its_own_files() {
    let project = SampleProject::new(&[
        (".gitignore", "build/\n"),
        ("shop/.gitignore", "lib/\n"),
        ("shop/build/made.py", ""),
        ("shop/lib/tracked.py", ""),
        ("shop/lib/untracked.py", ""),
    ]);
    project.git(&["init", "-q", "shop"]);
    project.git(&["-C", "shop", "add", "-f", "lib/tracked.py"]);
    let found = || listed(&ProjectFiles::scan(project.path(), MARKER).unwrap());
    assert_eq!(found(), [".gitignore", "shop/.gitignore", "shop/lib/tracked.py"]);
    // 저장소의 패턴은 그 안에 따로 있는 저장소에 적용되지 않는다.
    project.git(&["init", "-q"]);
    assert_eq!(found(), [".gitignore", "shop/.gitignore", "shop/build/made.py", "shop/lib/tracked.py"]);
}

#[test]
fn the_data_of_a_repository_may_be_elsewhere() {
    // worktree와 submodule처럼 `.git`은 저장소의 위치를 적은 파일이다.
    let (project, elsewhere) =
        (SampleProject::new(&[(".gitignore", "lib/\n"), ("lib/tracked.py", "")]), SampleProject::new(&[]));
    let data = elsewhere.path().join("data");
    project.git(&["init", "-q", "--separate-git-dir", data.to_str().unwrap()]);
    project.git(&["add", "-f", "."]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), [".gitignore", "lib/tracked.py"]);
}

#[test]
fn another_worktree_of_the_repository_is_not_part_of_the_project() {
    let project = SampleProject::new(&[("app/main.py", "")]);
    project.git(&["init", "-q"]);
    commit(&project, ".");
    add_worktree(&project, ".", ".trees/before");
    project.write(MARKER, "");
    commit(&project, ".");
    add_worktree(&project, ".", ".trees/after");
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py", MARKER]);
    assert_eq!(files.separate_projects().count(), 0);
    assert_eq!(files.locate(Path::new(".trees/before/app/main.py")), None);
    assert_eq!(files.vacant(Path::new(".trees/before/app/fee.py")), None);
    // worktree에서 작업할 때는 그 worktree가 프로젝트다.
    add_worktree(&project, ".trees/after", ".trees/inner");
    let files = ProjectFiles::scan(&project.path().join(".trees/after"), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py", MARKER]);
}

#[test]
fn the_project_may_be_a_directory_inside_the_repository() {
    let project = SampleProject::new(&[("shop/app/main.py", ""), ("docs/guide.md", "")]);
    project.git(&["init", "-q"]);
    commit(&project, ".");
    add_worktree(&project, ".", "shop/.trees/fix");
    let files = ProjectFiles::scan(&project.path().join("shop"), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py"]);
}

#[test]
fn a_worktree_of_a_repository_inside_the_project_is_left_out() {
    let project = SampleProject::new(&[("shop/main.py", "")]);
    project.git(&["init", "-q", "shop"]);
    commit(&project, "shop");
    add_worktree(&project, "shop", ".trees/inside");
    add_worktree(&project, "shop", "../a-worktree-beside");
    let found = || listed(&ProjectFiles::scan(project.path(), MARKER).unwrap());
    assert_eq!(found(), ["shop/main.py"]);
    // 프로젝트가 다른 저장소에 있어도 같다.
    project.git(&["init", "-q"]);
    assert_eq!(found(), ["shop/main.py"]);
}

#[test]
fn a_repository_from_outside_the_project_stays() {
    let library = SampleProject::new(&[("library.py", "")]);
    library.git(&["init", "-q"]);
    commit(&library, ".");
    let project = SampleProject::new(&[("main.py", "")]);
    project.git(&["init", "-q"]);
    let source = library.path().to_str().unwrap();
    project.git(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", source, "vendor/submodule"]);
    commit(&project, ".");
    // 같은 저장소의 것이 둘이어도, 어느 것이 이 프로젝트의 코드인지 알 수 없다.
    for place in ["vendor/new", "vendor/old"] {
        add_worktree(&library, ".", project.path().join(place).to_str().unwrap());
    }
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    let vendored = ["vendor/new/library.py", "vendor/old/library.py", "vendor/submodule/library.py"];
    assert_eq!(listed(&files), [&[".gitmodules", "main.py"], &vendored[..]].concat());
}

#[test]
fn a_repository_git_cannot_read_is_an_error() {
    let project = SampleProject::new(&[(".git/HEAD", ""), ("main.py", "")]);
    let error = ProjectFiles::scan(project.path(), MARKER).unwrap_err().to_string();
    assert!(error.contains("git cannot tell which files it tracks"), "{error}");
}

#[test]
fn the_settings_of_a_search_tool_leave_no_file_out() {
    let project = SampleProject::new(&[(".ignore", "lib/\n"), ("lib/helper.py", "")]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), [".ignore", "lib/helper.py"]);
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
    assert_eq!(files.locate(Path::new("examples/shop/a/b.py")), None);
    assert_eq!(files.vacant(Path::new("examples/shop/a/c.py")), None);
}

#[test]
fn installed_libraries_are_not_the_files_of_the_project() {
    let project = SampleProject::new(&[
        ("app/main.py", ""),
        ("env/pyvenv.cfg", ""),
        ("env/lib/requests/api.py", ""),
        ("vendor/README.md", ""),
        ("vendor/serde/.cargo-checksum.json", "{}"),
        ("vendor/serde/src/lib.rs", ""),
    ]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(listed(&files), ["app/main.py", "vendor/README.md"]);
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
fn a_place_with_nothing_in_it_can_become_a_file_of_the_project() {
    let project = SampleProject::new(&[("app/main.py", "")]);
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    let vacant = |place: &str| files.vacant(Path::new(place));
    assert_eq!(vacant("app/order/place.py"), Some(path("app/order/place.py")));
    assert_eq!(vacant("app/order/../user/./find.py"), Some(path("app/user/find.py")));
    assert_eq!(vacant(project.path().join("find.py").to_str().unwrap()), Some(path("find.py")));
    for taken_or_outside in ["app/main.py", "app", "", "app/main.py/find.py", "app/none/../../../find.py", "/find.py"] {
        assert_eq!(vacant(taken_or_outside), None, "{taken_or_outside}");
    }
}

#[cfg(unix)]
#[test]
fn a_vacant_place_is_named_by_where_it_really_is() {
    let project = SampleProject::new(&[("app/payment/fee.py", "")]);
    std::os::unix::fs::symlink(project.path().join("app/payment"), project.path().join("pay")).unwrap();
    std::os::unix::fs::symlink(project.path().join("gone.py"), project.path().join("app/broken.py")).unwrap();
    let files = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!(files.vacant(Path::new("pay/refund.py")), Some(path("app/payment/refund.py")));
    assert_eq!(files.vacant(Path::new("app/broken.py")), None, "가리키는 곳이 없어도 심볼릭 링크가 이미 있다");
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
