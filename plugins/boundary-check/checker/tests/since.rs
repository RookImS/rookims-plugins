//! `check --since <커밋>`을 실행해, 그 커밋 뒤에 생긴 것만 알리는지 확인한다.

use support::sample_project::SampleProject;
use support::{output, run};

mod support;

const USER: &str = "role = 'members'\n[public]\n'profile.py' = 'd'\n";
const FILES: [(&str, &str); 6] = [
    ("boundary-check.toml", "top = 'app'\n"),
    ("app/_interface.toml", "role = 'shop'\n"),
    ("app/main.py", "from app.user.password import find\n"),
    ("app/user/_interface.toml", USER),
    ("app/user/profile.py", "def one(a): ...\n"),
    ("app/user/password.py", "def find() -> None: ...\ndef reset() -> None: ...\n"),
];

/// 위반 하나와 판정하지 못하는 곳 하나가 있는 채로 커밋한 프로젝트.
fn committed() -> SampleProject {
    let project = SampleProject::new(&FILES);
    run(project.path(), &["record", "--write"], "");
    project.git(&["init", "-q"]);
    project.commit(".");
    assert_eq!(run(project.path(), &["check"], "").0, 1);
    project
}

/// 표준 오류에 나온 메시지.
fn told(project: &SampleProject, arguments: &[&str]) -> String {
    String::from_utf8(output(project.path(), arguments, "").stderr).unwrap()
}

#[test]
fn only_what_is_new_is_shown_and_decides_the_exit_code() {
    let project = committed();
    let at = project.path();
    let since = |more: &[&str]| run(at, &[&["check", "--since", "HEAD"], more].concat(), "");
    let (code, text) = since(&[]);
    let left_out = "Left out 2 that were there before (`--since HEAD`).\n";
    assert_eq!((code, text), (0, format!("violations: 0, not judged: 0, notices: 0\n{left_out}")));

    project.write("app/user/profile.py", "def one(a): ...\ndef two(a): ...\n");
    let (code, text) = since(&[]);
    assert_eq!(code, 3, "{text}");
    assert!(text.starts_with("unjudged  app/user/profile.py:2  type_not_written (rule 3.4)\n"), "{text}");
    assert!(text.ends_with(&format!("violations: 0, not judged: 1, notices: 0\n{left_out}")), "{text}");

    project.write("app/other.py", "from app.user.password import reset\n");
    let (code, text) = since(&[]);
    assert_eq!((code, text.matches("not_published").count()), (1, 1), "{text}");
    let (code, text) = since(&["--only", "type_not_written"]);
    assert_eq!(code, 3, "보인 것만으로 정한다");
    assert!(
        text.ends_with("Left out 1 that were there before (`--since HEAD`).\n"),
        "그 종류에서 뺀 것만 센다: {text}"
    );
    let (code, json) = since(&["--format", "json"]);
    let found: serde_json::Value = serde_json::from_str(&json).unwrap();
    let files: Vec<_> = found.as_array().unwrap().iter().map(|one| one["file"].as_str().unwrap()).collect();
    assert_eq!((code, files), (1, vec!["app/other.py", "app/user/profile.py"]));
}

#[test]
fn the_declarations_can_be_compared_alone() {
    let project = committed();
    let since = || run(project.path(), &["check", "--declarations-only", "--since", "HEAD"], "");
    project.write("app/other.py", "from app.user.password import reset\n");
    assert_eq!(since(), (0, "violations: 0, not judged: 0, notices: 0\n".to_owned()));
    project.write("app/user/_interface.toml", &format!("{USER}'gone.py' = 'd'\n"));
    let (code, text) = since();
    assert!(code == 1 && text.starts_with("violation  app/user/_interface.toml  file_missing"), "{text}");
    assert!(text.ends_with("violations: 1, not judged: 0, notices: 0\n"), "{text}");
}

#[test]
fn a_branch_is_compared_from_where_it_parted() {
    let project = committed();
    project.git(&["branch", "base"]);
    project.write("app/other.py", "from app.user.password import reset\n");
    project.commit(".");
    project.git(&["checkout", "-q", "base"]);
    project.write("app/main.py", "");
    project.commit(".");
    project.git(&["checkout", "-q", "-"]);
    let (code, text) = run(project.path(), &["check", "--since", "base"], "");
    assert_eq!((code, text.matches("not_published").count()), (1, 1), "{text}");
    assert!(text.starts_with("violation  app/other.py:1") && text.ends_with("(`--since base`).\n"), "{text}");
}

#[test]
fn everything_is_new_to_a_commit_without_settings() {
    let project = SampleProject::new(&FILES[2..]);
    project.git(&["init", "-q"]);
    project.commit(".");
    for (file, text) in &FILES[..2] {
        project.write(file, text);
    }
    run(project.path(), &["record", "--write"], "");
    let all = run(project.path(), &["check"], "");
    assert_eq!((all.0, run(project.path(), &["check", "--since", "HEAD"], "")), (1, all));
    assert_eq!(told(&project, &["check", "--since", "HEAD"]), "");
}

#[test]
fn it_says_when_it_cannot_know_everything_that_was_there_before() {
    for (file, text) in [("boundary-check.toml", "top = "), ("app/user/_interface.toml", "role = ")] {
        let project = SampleProject::new(&FILES);
        project.write(file, text);
        project.git(&["init", "-q"]);
        project.commit(".");
        let (_, good) = FILES.iter().find(|(name, _)| *name == file).unwrap();
        project.write(file, good);
        run(project.path(), &["record", "--write"], "");
        let all = run(project.path(), &["check"], "");
        assert_eq!((all.0, run(project.path(), &["check", "--since", "HEAD"], "")), (1, all), "{file}");
        let reason = told(&project, &["check", "--since", "HEAD"]);
        assert!(reason.contains("the declarations at `HEAD` cannot be read"), "{file}: {reason}");
    }

    let project = committed();
    project.write("app/apart/a.py", "");
    project.git(&["init", "-q", "app/apart"]);
    project.commit("app/apart");
    let reason = told(&project, &["check", "--since", "HEAD"]);
    assert!(reason.contains("the repository in `app/apart`"), "{reason}");
}

#[test]
fn what_cannot_be_compared_is_not_a_pass() {
    let project = committed();
    let wrong = output(project.path(), &["check", "--since", "nowhere"], "");
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("`nowhere` names no commit"), "{wrong:?}");
    // 넘겨받은 목록은 지금 코드의 것이라, 그 커밋의 코드가 무엇을 썼는지 알 수 없다.
    assert_eq!(run(project.path(), &["check", "--since", "HEAD", "--uses", "-"], "{}").0, 2);
}
