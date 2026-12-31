//! 만든 실행 파일을 셸이나 훅이 부르듯 실행해, 출력과 종료 코드를 확인한다.

use std::path::Path;
use std::process::Command;

use support::sample_project::SampleProject;
use support::{output, run};

mod support;

const FILES: [(&str, &str); 7] = [
    ("boundary-check.toml", "top = 'app'\n[belongs_to]\n'tests/user/' = 'app/user'\n[tests]\n'tests/' = 'pytest'\n"),
    ("app/_interface.toml", "role = 'shop'\n"),
    ("app/main.py", ""),
    ("app/user/_interface.toml", "role = 'members'\n[public]\n'profile.py' = 'd'\n"),
    ("app/user/profile.py", ""),
    ("app/user/password.py", ""),
    ("tests/user/test_profile.py", ""),
];

/// 검사기가 읽지 못하는 `app/view.ts`가 `used`를 쓰는 목록.
fn list(used: &str, unresolved: &str) -> String {
    format!(
        r#"{{"version": 1, "read_files": ["app/view.ts"],
        "uses": [{{"user": "app/view.ts", "line": 7, "used": "{used}", "item": {{"name": "find", "hidden": false}}}}],
        "libraries": [], "exposed_types": [], "states": [], "unresolved": [{unresolved}]}}"#
    )
}

#[test]
fn the_exit_code_tells_whether_to_stop() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    let (code, text) = run(at, &["check", "--declarations-only"], "");
    assert_eq!(code, 1);
    assert!(text.contains("record_missing"), "{text}");

    assert_eq!(run(at, &["record", "--write"], ""), (0, "app/_structure.toml\n".to_owned()));
    assert_eq!(run(at, &["check", "--declarations-only"], "").0, 0);
    assert_eq!(run(at, &["check"], "").0, 0);

    project.write("app/main.py", "\nfrom app.user.password import find\n");
    let (code, text) = run(at, &["check"], "");
    assert_eq!(code, 1);
    assert!(text.starts_with("violation  app/main.py:2  not_published (rule 3.1)\n"), "{text}");
    assert_eq!(run(at, &["check", "--declarations-only"], "").0, 0);
}

#[test]
fn a_list_fills_in_for_the_languages_the_checker_does_not_read() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    project.write("app/view.ts", "");
    run(at, &["record", "--write"], "");
    let (code, text) = run(at, &["check"], "");
    assert_eq!(code, 3, "읽지 않은 코드가 있으면 통과가 아니다");
    assert!(text.contains("files_not_read") && text.contains("`app/view.ts`"), "{text}");

    let with = |used: &str, unresolved: &str| run(at, &["check", "--uses", "-"], &list(used, unresolved));
    assert_eq!(with("app/user/profile.py", "").0, 0);
    let (code, text) = with("app/user/password.py", "");
    assert_eq!(code, 1);
    assert!(text.starts_with("violation  app/view.ts:7  not_published (rule 3.1)\n"), "{text}");
    let unresolved = r#"{"file": "app/view.ts", "line": 9, "reason": "built at run time"}"#;
    assert_eq!(with("app/user/profile.py", unresolved).0, 3);

    // 목록을 넘겨도 Python 코드는 검사기가 읽는다.
    project.write("app/main.py", "from app.user.password import find\n");
    assert!(with("app/user/profile.py", "").1.contains("app/main.py:1  not_published"));
}

#[test]
fn what_cannot_run_is_not_a_pass() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    assert_eq!(run(at, &["check", "--uses", "missing.json"], "").0, 2);
    assert_eq!(run(at, &["check", "--uses", "-"], "{}").0, 2);
    assert_eq!(run(at, &["usable", "app/none.py"], "").0, 2);
    assert_eq!(run(at, &["check", "--uses", "-", "--declarations-only"], "").0, 2);
    project.write("boundary-check.toml", "");
    let (code, text) = run(at, &["check"], "");
    assert_eq!(code, 2);
    assert!(text.contains("key_missing"), "{text}");
    project.remove("boundary-check.toml");
    assert_eq!(run(at, &["check"], "").0, 2);
}

#[test]
fn a_git_hook_does_not_change_which_files_are_checked() {
    let repository = SampleProject::new(&[(".gitignore", "lib/\n")]);
    for (file, text) in FILES {
        repository.write(&format!("shop/{file}"), text);
    }
    repository.write("shop/app/lib/helper.py", "from app.user.password import find\n");
    let at = repository.path().join("shop");
    run(&at, &["record", "--write"], "");
    for arguments in [["init", "-q"].as_slice(), &["add", "-f", "."]] {
        assert!(Command::new("git").arg("-C").arg(repository.path()).args(arguments).status().unwrap().success());
    }
    // 연결된 worktree의 훅에서는 git이 저장소의 위치를 알려 준다. 그대로 두면 프로젝트 디렉터리를 저장소의 맨 위로 본다.
    let mut command = Command::new(env!("CARGO_BIN_EXE_boundary-check"));
    let git_directory = repository.path().join(".git");
    let checked = command.current_dir(&at).arg("check").env("GIT_DIR", git_directory).output().unwrap();
    let text = String::from_utf8(checked.stdout).unwrap();
    assert!(text.starts_with("violation  app/lib/helper.py:1  not_published"), "{text}");
}

#[test]
fn the_structure_is_not_shown_while_a_part_of_it_is_unknown() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    project.write("app/user/_interface.toml", "role = 'members");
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
    let project = SampleProject::new(&FILES);
    let at = project.path();
    let mentioned = || !output(at, &["usable", "app/main.py"], "").stderr.is_empty();
    assert!(!mentioned(), "구조 기록이 없는 것은 답을 틀리게 하지 않는다");
    project.write("app/_interface.toml", "role = 'shop'\n[relations]\n'user->order' = 'r'\n");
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
    let project = SampleProject::new(&FILES);
    let inside = project.path().join("app/user");
    let (_, here) = run(&inside, &["record"], "");
    let (_, named) = run(Path::new("/"), &["--project", project.path().to_str().unwrap(), "record"], "");
    assert!(here.contains("\"app/user\" = \"members\""), "{here}");
    assert_eq!(here, named);
}

#[test]
fn files_are_shown_with_what_opens_them() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    let json = |arguments: &[&str]| -> serde_json::Value {
        serde_json::from_str(&run(at, &[&["--format", "json"], arguments].concat(), "").1).unwrap()
    };
    let usable = json(&["usable", "app/main.py"]);
    assert_eq!(usable["read_first"], serde_json::json!(["app/_interface.toml"]));
    assert_eq!(usable["files"], serde_json::json!([{"file": "app/user/profile.py", "relations": []}]));

    let folder = "role = 'members'\n[public]\n'profile.py' = 'd'\n[public.entry_points]\n'pages/' = 'd'\n";
    project.write("app/user/_interface.toml", folder);
    project.write("app/user/pages/me/page.py", "");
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

    project.remove("app/_interface.toml");
    assert_eq!(json(&["usable", "app/main.py"])["read_first"], serde_json::json!([]), "없는 파일은 읽을 수 없다");

    let findings = json(&["check", "--declarations-only"]);
    assert_eq!(findings[0]["code"], "record_missing");
    assert!(run(at, &["diagram"], "").1.contains("subgraph b0[\"app\"]"));
}
