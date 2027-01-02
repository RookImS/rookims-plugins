//! 커밋에 담긴 프로젝트를, 디스크에 있는 프로젝트와 같은 방법으로 읽을 수 있는지 확인한다.

use std::thread;

use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::tests::sample_project::SampleProject;

const MARKER: &str = "marker.toml";

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

fn listed(files: &ProjectFiles) -> Vec<String> {
    files.iter().map(ToString::to_string).collect()
}

/// `files`를 커밋하고, 그 커밋을 `before`라는 이름으로 적어 둔 저장소.
fn committed(files: &[(&str, &str)]) -> SampleProject {
    let project = SampleProject::new(files);
    project.git(&["init", "-q"]);
    project.commit(".");
    project.git(&["tag", "before"]);
    project
}

/// `directory`에 있는 프로젝트를 `revision`에서 읽은 것.
fn then(project: &SampleProject, directory: &str, revision: &str) -> ProjectFiles {
    let now = ProjectFiles::scan(&project.path().join(directory), MARKER).unwrap();
    now.at_merge_base(revision, MARKER).unwrap()
}

#[test]
fn a_commit_keeps_what_has_changed_since() {
    let project = committed(&[("app/a.py", "A = 1\n"), ("app/old/b.py", "B = 1\n"), ("top.py", "")]);
    project.write("app/a.py", "A = 2\n");
    project.write("app/new/c.py", "C = 1\n");
    project.remove("app/old/b.py");
    for is_committed in [false, true] {
        if is_committed {
            project.commit(".");
        }
        let before = then(&project, ".", "before");
        assert_eq!(listed(&before), ["app/a.py", "app/old/b.py", "top.py"]);
        assert_eq!(before.read_text(&path("app/a.py")).unwrap(), "A = 1\n");
        assert_eq!(before.read_text(&path("app/old/b.py")).unwrap(), "B = 1\n");
        assert!(before.read_text(&path("app/new/c.py")).is_err());
        assert!(before.has_file(&path("app/old/b.py")) && before.has_directory(&path("app/old")));
        assert!(!before.has_file(&path("app/new/c.py")) && !before.has_directory(&path("app/new")));
        assert!(!before.has_file(&path("app/old")) && !before.has_directory(&path("app/a.py")));
        assert!(before.has_directory(&ProjectPath::project()));
        assert_eq!(before.names_in(&path("app")), ["a.py", "old"].map(str::to_owned).into());
    }
}

#[test]
fn what_another_branch_changed_since_they_parted_does_not_count() {
    let project = committed(&[("a.py", "A = 1\n")]);
    project.git(&["branch", "other"]);
    project.write("a.py", "A = 2\n");
    project.commit(".");
    project.git(&["checkout", "-q", "other"]);
    project.write("b.py", "");
    project.commit(".");
    project.git(&["tag", "ahead"]);
    project.git(&["checkout", "-q", "-"]);
    let before = then(&project, ".", "ahead");
    assert_eq!(
        (listed(&before), before.read_text(&path("a.py")).unwrap()),
        (vec!["a.py".to_owned()], "A = 1\n".to_owned())
    );
}

#[test]
fn what_git_ignores_was_there_before_but_a_new_file_was_not() {
    let project = committed(&[(".gitignore", "made/\n*.so\n"), ("app/a.py", "")]);
    for file in ["made/client.py", "app/fast.so", "app/new.py", "app/fresh/b.py"] {
        project.write(file, "");
    }
    let before = then(&project, ".", "before");
    assert_eq!(listed(&before), [".gitignore", "app/a.py"]);
    assert!(before.has_file(&path("made/client.py")) && before.has_directory(&path("made")));
    assert!(before.has_file(&path("app/fast.so")));
    assert!(!before.has_file(&path("app/new.py")) && !before.has_directory(&path("app/fresh")));
    assert_eq!(before.names_in(&path("app")), ["a.py", "fast.so"].map(str::to_owned).into());
}

#[test]
fn a_project_below_the_top_of_the_repository_has_only_its_own_files() {
    let project = committed(&[("shop/app/a.py", "A = 1\n"), ("other.py", "")]);
    project.write("shop/app/a.py", "");
    let before = then(&project, "shop", "before");
    assert_eq!(listed(&before), ["app/a.py"]);
    assert_eq!(before.read_text(&path("app/a.py")).unwrap(), "A = 1\n");
    // 그 커밋에 아직 없던 디렉터리이면 파일도 없다.
    project.write("new/b.py", "");
    assert_eq!(listed(&then(&project, "new", "before")), [""; 0]);
}

#[test]
fn the_same_directories_are_left_out_as_on_disk() {
    let project = committed(&[
        ("a.py", ""),
        ("env/pyvenv.cfg", ""),
        ("env/library.py", ""),
        ("other/marker.toml", ""),
        ("other/b.py", ""),
    ]);
    project.remove("other/marker.toml");
    let before = then(&project, ".", "before");
    assert_eq!(listed(&before), ["a.py"]);
    assert_eq!(before.separate_projects().map(ToString::to_string).collect::<Vec<_>>(), ["other"]);
}

#[cfg(unix)]
#[test]
fn symbolic_links_are_not_files_of_a_commit() {
    let project = SampleProject::new(&[("a.py", "")]);
    std::os::unix::fs::symlink("a.py", project.path().join("link.py")).unwrap();
    project.git(&["init", "-q"]);
    project.commit(".");
    assert_eq!(listed(&then(&project, ".", "HEAD")), ["a.py"]);
}

/// `library`를 서브모듈 `vendor/library`로 더한다.
fn add_submodule(project: &SampleProject, library: &SampleProject) {
    let source = library.path().to_str().unwrap();
    project.git(&["-c", "protocol.file.allow=always", "submodule", "add", "-q", source, "vendor/library"]);
}

/// 커밋에서 어떤 상태였는지 알 수 없는 저장소.
fn unknown(files: &ProjectFiles) -> Vec<String> {
    files.unknown_repositories().map(ToString::to_string).collect()
}

#[test]
fn a_submodule_is_read_at_the_commit_written_for_it() {
    let library = committed(&[("library.py", "VERSION = 1\n")]);
    let project = SampleProject::new(&[("a.py", "")]);
    project.git(&["init", "-q"]);
    add_submodule(&project, &library);
    project.commit(".");
    project.git(&["tag", "before"]);
    project.write("vendor/library/library.py", "VERSION = 2\n");
    project.commit("vendor/library");
    project.commit(".");
    let before = then(&project, ".", "before");
    assert_eq!(listed(&before), [".gitmodules", "a.py", "vendor/library/library.py"]);
    assert_eq!(before.read_text(&path("vendor/library/library.py")).unwrap(), "VERSION = 1\n");
    assert_eq!(unknown(&before), [""; 0]);
}

#[test]
fn a_repository_that_the_commit_does_not_tell_about_is_unknown() {
    let project = committed(&[("a.py", "")]);
    project.write("vendor/own/library.py", "");
    project.git(&["init", "-q", "vendor/own"]);
    project.commit("vendor/own");
    let now = ProjectFiles::scan(project.path(), MARKER).unwrap();
    assert_eq!((listed(&now).len(), unknown(&now).len()), (2, 0));
    assert_eq!(unknown(&now.at_merge_base("before", MARKER).unwrap()), ["vendor/own"]);
}

#[test]
fn a_submodule_that_lost_the_commit_written_for_it_is_unknown() {
    let project = SampleProject::new(&[("a.py", ""), ("vendor/own/library.py", "")]);
    let commit_own = || {
        project.git(&["init", "-q", "vendor/own"]);
        project.commit("vendor/own");
    };
    commit_own();
    project.git(&["init", "-q"]);
    project.commit(".");
    std::fs::remove_dir_all(project.path().join("vendor/own/.git")).unwrap();
    project.write("vendor/own/library.py", "REMADE = 1\n");
    commit_own();
    let before = then(&project, ".", "HEAD");
    assert_eq!(listed(&before), ["a.py"]);
    assert_eq!(unknown(&before), ["vendor/own"]);
}

#[test]
fn a_submodule_added_since_was_not_there() {
    let library = committed(&[("library.py", "")]);
    let project = committed(&[("a.py", "")]);
    add_submodule(&project, &library);
    for is_committed in [false, true] {
        if is_committed {
            project.commit(".");
        }
        let before = then(&project, ".", "before");
        assert_eq!((listed(&before), unknown(&before)), (vec!["a.py".to_owned()], vec![]));
    }
}

#[test]
fn a_submodule_is_unknown_when_only_the_commit_lacks_its_files() {
    let library = committed(&[("library.py", "")]);
    let project = committed(&[("a.py", "")]);
    add_submodule(&project, &library);
    project.commit(".");
    project.git(&["tag", "with-library"]);
    // 지금도 내려받지 않았으면 두 시점 모두 모르므로, 비교한 결과가 달라지지 않는다.
    let fresh = SampleProject::new(&[]);
    fresh.git(&["clone", "-q", project.path().to_str().unwrap(), "."]);
    assert_eq!(unknown(&then(&fresh, ".", "with-library")), [""; 0]);
    // 지웠으면 지금은 없다는 것을 알지만, 그때 무엇이 있었는지는 모른다.
    project.git(&["rm", "-q", "vendor/library"]);
    assert_eq!(unknown(&then(&project, ".", "with-library")), ["vendor/library"]);
}

#[test]
fn a_commit_that_was_not_cloned_is_told_apart() {
    let whole = committed(&[("a.py", "")]);
    whole.write("a.py", "A = 1\n");
    whole.commit(".");
    let shallow = SampleProject::new(&[]);
    let source = format!("file://{}", whole.path().display());
    shallow.git(&["clone", "-q", "--depth", "1", &source, "."]);
    let reason = |project: &SampleProject, revision: &str| {
        let now = ProjectFiles::scan(project.path(), MARKER).unwrap();
        now.at_merge_base(revision, MARKER).unwrap_err().to_string()
    };
    assert!(reason(&shallow, "HEAD~1").contains("`HEAD~1` names no commit; this clone is shallow"));
    assert!(!reason(&whole, "HEAD~2").contains("shallow"));
}

#[test]
fn a_commit_that_cannot_be_found_is_an_error() {
    let project = committed(&[("a.py", "")]);
    project.git(&["checkout", "-q", "--orphan", "apart"]);
    project.write("a.py", "APART = 1\n"); // 내용까지 같으면 같은 커밋이 된다
    project.commit(".");
    let now = ProjectFiles::scan(project.path(), MARKER).unwrap();
    for (revision, reason) in [("nothing", "`nothing` names no commit"), ("before", "`before` has no commit in common")]
    {
        let error = now.at_merge_base(revision, MARKER).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
    }
    let outside = SampleProject::new(&[("a.py", "")]);
    let now = ProjectFiles::scan(outside.path(), MARKER).unwrap();
    assert!(now.at_merge_base("HEAD", MARKER).unwrap_err().to_string().contains("not a git repository"));
}

#[test]
fn a_commit_is_read_by_several_threads_and_never_written() {
    let many: Vec<(String, String)> =
        (0..200).map(|number| (format!("{number}.py"), format!("{number}\n\n").repeat(number))).collect();
    let project = committed(&many.iter().map(|(file, text)| (&**file, &**text)).collect::<Vec<_>>());
    let before = then(&project, ".", "before");
    let read = &|part: &[(String, String)]| {
        for (file, text) in part {
            assert_eq!(before.read_text(&path(file)).unwrap(), *text);
        }
    };
    thread::scope(|scope| {
        for part in many.chunks(25) {
            scope.spawn(move || read(part));
        }
    });
    assert!(before.write_text(&path("1.py"), "").is_err());
    assert_eq!(before.read_text(&path("1.py")).unwrap(), "1\n\n");
}

#[test]
fn what_is_not_text_is_told_the_same_as_on_disk() {
    let project = SampleProject::new(&[("a.py", "")]);
    std::fs::write(project.path().join("a.py"), [0xff, 0xfe]).unwrap();
    project.git(&["init", "-q"]);
    project.commit(".");
    let now = ProjectFiles::scan(project.path(), MARKER).unwrap();
    let errors = [&now, &now.at_merge_base("HEAD", MARKER).unwrap()]
        .map(|files| files.read_text(&path("a.py")).unwrap_err().to_string());
    assert_eq!(errors[0], errors[1]);
}
