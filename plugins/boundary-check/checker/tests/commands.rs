//! 만든 실행 파일을 셸이나 훅이 부르듯 실행해, 출력과 종료 코드를 확인한다.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

const FILES: [(&str, &str); 7] = [
    ("boundary-check.toml", "top = 'app'\n[belongs_to]\n'tests/user/' = 'app/user'\n[tests]\n'tests/' = 'pytest'\n"),
    ("app/_interface.toml", "role = 'shop'\n"),
    ("app/main.py", ""),
    ("app/user/_interface.toml", "role = 'members'\n[public]\n'profile.py' = 'd'\n"),
    ("app/user/profile.py", ""),
    ("app/user/password.py", ""),
    ("tests/user/test_profile.py", ""),
];

fn project() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    for (file, text) in FILES {
        let place = directory.path().join(file);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, text).unwrap();
    }
    directory
}

/// `directory`에서 명령을 실행하고 (종료 코드, 표준 출력)을 돌려준다.
fn run(directory: &Path, arguments: &[&str], input: &str) -> (i32, String) {
    let Output { status, stdout, .. } = output(directory, arguments, input);
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

fn output(directory: &Path, arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_boundary-check"))
        .args(arguments)
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

/// `app/main.py`가 `used`를 쓰는 목록.
fn list(used: &str, unresolved: &str) -> String {
    format!(
        r#"{{"version": 1, "read_files": ["app/main.py", "app/user/profile.py", "app/user/password.py", "tests/user/test_profile.py"],
        "uses": [{{"user": "app/main.py", "line": 7, "used": "{used}", "item": {{"name": "find", "hidden": false}}}}],
        "libraries": [], "exposed_types": [], "states": [], "unresolved": [{unresolved}]}}"#
    )
}

#[test]
fn the_exit_code_tells_whether_to_stop() {
    let project = project();
    let at = project.path();
    let (code, text) = run(at, &["check", "--declarations-only"], "");
    assert_eq!(code, 1);
    assert!(text.contains("record_missing"), "{text}");

    assert_eq!(run(at, &["record", "--write"], ""), (0, "app/_structure.toml\n".to_owned()));
    assert_eq!(run(at, &["check", "--declarations-only"], "").0, 0);
    assert_eq!(run(at, &["check"], "").0, 3, "코드를 보지 않았으면 통과가 아니다");

    assert_eq!(run(at, &["check", "--uses", "-"], &list("app/user/profile.py", "")).0, 0);
    let (code, text) = run(at, &["check", "--uses", "-"], &list("app/user/password.py", ""));
    assert_eq!(code, 1);
    assert!(text.starts_with("violation  app/main.py:7  not_published (rule 3.1)\n"), "{text}");
    let unresolved = r#"{"file": "app/main.py", "line": 9, "reason": "built at run time"}"#;
    assert_eq!(run(at, &["check", "--uses", "-"], &list("app/user/profile.py", unresolved)).0, 3);
}

#[test]
fn what_cannot_run_is_not_a_pass() {
    let project = project();
    let at = project.path();
    assert_eq!(run(at, &["check", "--uses", "missing.json"], "").0, 2);
    assert_eq!(run(at, &["check", "--uses", "-"], "{}").0, 2);
    assert_eq!(run(at, &["usable", "app/none.py"], "").0, 2);
    assert_eq!(run(at, &["check", "--uses", "-", "--declarations-only"], "").0, 2);
    std::fs::write(at.join("boundary-check.toml"), "").unwrap();
    let (code, text) = run(at, &["check"], "");
    assert_eq!(code, 2);
    assert!(text.contains("key_missing"), "{text}");
    std::fs::remove_file(at.join("boundary-check.toml")).unwrap();
    assert_eq!(run(at, &["check"], "").0, 2);
}

#[test]
fn the_structure_is_not_shown_while_a_part_of_it_is_unknown() {
    let project = project();
    let at = project.path();
    std::fs::write(at.join("app/user/_interface.toml"), "role = 'members").unwrap();
    for arguments in
        [&["record", "--write"][..], &["diagram"], &["usable", "app/main.py"], &["scope", "app/user/profile.py"]]
    {
        let (code, text) = run(at, arguments, "");
        assert_eq!(code, 2, "{arguments:?}");
        assert!(text.contains("toml_invalid"), "{text}");
    }
    assert!(!at.join("app/_structure.toml").exists());
}

#[test]
fn problems_in_the_declarations_are_mentioned_beside_the_structure() {
    let project = project();
    let at = project.path();
    let mentioned = || !output(at, &["usable", "app/main.py"], "").stderr.is_empty();
    assert!(!mentioned(), "구조 기록이 없는 것은 답을 틀리게 하지 않는다");
    std::fs::write(at.join("app/_interface.toml"), "role = 'shop'\n[relations]\n'user->order' = 'r'\n").unwrap();
    assert!(mentioned());
}

#[test]
fn help_does_not_show_comments_of_the_code() {
    for command in ["check", "record", "diagram", "usable", "scope"] {
        let (code, text) = run(Path::new("/"), &[command, "--help"], "");
        assert_eq!(code, 0);
        assert!(text.is_ascii(), "도움말은 영어로 쓴다: {text}");
    }
}

#[test]
fn the_project_is_found_from_any_directory_inside_it() {
    let project = project();
    let inside = project.path().join("app/user");
    let (_, here) = run(&inside, &["record"], "");
    let (_, named) = run(Path::new("/"), &["--project", project.path().to_str().unwrap(), "record"], "");
    assert!(here.contains("\"app/user\" = \"members\""), "{here}");
    assert_eq!(here, named);
}

#[test]
fn files_are_shown_with_what_opens_them() {
    let project = project();
    let at = project.path();
    let json = |arguments: &[&str]| -> serde_json::Value {
        serde_json::from_str(&run(at, &[&["--format", "json"], arguments].concat(), "").1).unwrap()
    };
    let usable = json(&["usable", "app/main.py"]);
    assert_eq!(usable["read_first"], serde_json::json!(["app/_interface.toml"]));
    assert_eq!(usable["files"], serde_json::json!([{"file": "app/user/profile.py", "relations": []}]));

    let folder = "role = 'members'\n[public]\n'profile.py' = 'd'\n[public.entry_points]\n'pages/' = 'd'\n";
    std::fs::write(at.join("app/user/_interface.toml"), folder).unwrap();
    std::fs::create_dir_all(at.join("app/user/pages/me")).unwrap();
    std::fs::write(at.join("app/user/pages/me/page.py"), "").unwrap();
    let opened = json(&["usable", "app/main.py"]);
    let names: Vec<&str> =
        opened["files"].as_array().unwrap().iter().map(|one| one["file"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["app/user/pages/me/page.py", "app/user/profile.py"],
        "폴더로 적은 것은 그 안의 파일로 보여 준다"
    );

    let open = json(&["scope", "app/user/profile.py"]);
    assert_eq!((&open["boundary"], &open["includes_descendants"]), (&"app".into(), &true.into()));
    let assigned = serde_json::json!({"path": "tests/user", "belongs_to": "app/user"});
    assert_eq!(open["places"], serde_json::json!([{"path": "app", "belongs_to": null}, assigned]));
    let private = json(&["scope", "app/user/password.py"]);
    assert_eq!((&private["boundary"], &private["includes_descendants"]), (&"app/user".into(), &false.into()));

    std::fs::remove_file(at.join("app/_interface.toml")).unwrap();
    assert_eq!(json(&["usable", "app/main.py"])["read_first"], serde_json::json!([]), "없는 파일은 읽을 수 없다");

    let findings = json(&["check", "--declarations-only"]);
    assert_eq!(findings[0]["code"], "record_missing");
    assert!(run(at, &["diagram"], "").1.contains("subgraph b0[\"app\"]"));
}
