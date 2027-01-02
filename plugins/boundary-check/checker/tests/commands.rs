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
        r#"{{"version": 2, "read_files": ["app/view.ts"],
        "uses": [{{"user": "app/view.ts", "line": 7, "used": "{used}", "item": {{"name": "find", "hidden": false}}}}],
        "mentioned_files": [], "libraries": [], "exposed_types": [], "states": [], "unresolved": [{unresolved}]}}"#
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
    assert!(text.starts_with("unjudged  app/view.ts  file_not_read (rule 3)\n"), "{text}");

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
fn what_cannot_be_judged_is_gathered_by_kind() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    project.write("app/user/profile.py", "import absent\ndef one(a): ...\ndef two(a): ...\ndef three(a): ...\n");
    run(at, &["record", "--write"], "");
    let (code, text) = run(at, &["check"], "");
    assert_eq!(code, 3);
    assert_eq!(text.matches("type_not_written (rule").count(), 1, "{text}");
    assert!(text.contains("app/user/profile.py:2  type_not_written"), "{text}");
    assert!(text.contains("And 2 more of this kind: add `--only type_not_written`"), "{text}");
    assert!(text.contains("app/user/profile.py:1  unresolved"), "{text}");
    assert_eq!(text.matches("more of this kind").count(), 1, "하나뿐이면 더 있다고 하지 않는다: {text}");
    assert!(text.ends_with("violations: 0, not judged: 4, notices: 0\n"), "{text}");

    // 위반은 모으지 않는다.
    project.write("app/main.py", "from app.user.password import find\n");
    project.write("app/other.py", "from app.user.password import find\n");
    let (code, text) = run(at, &["check"], "");
    assert_eq!((code, text.matches("not_published (rule").count()), (1, 2), "{text}");
}

#[test]
fn one_kind_of_finding_is_shown_place_by_place() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    project.write("app/user/profile.py", "import absent\ndef one(a): ...\ndef two(a): ...\n");
    project.write("app/main.py", "from app.user.password import find\n");
    run(at, &["record", "--write"], "");
    let (code, text) = run(at, &["check", "--only", "type_not_written"], "");
    assert_eq!(code, 3, "보인 것만으로 정한다");
    assert!(
        text.contains("profile.py:2  type_not_written") && text.contains("profile.py:3  type_not_written"),
        "{text}"
    );
    assert!(text.ends_with("violations: 0, not judged: 2, notices: 0\n"), "{text}");
    assert_eq!(run(at, &["check", "--only", "cycle"], "").0, 0);
    assert!(run(at, &["check"], "").1.contains("And 1 more of this kind: add `--only type_not_written`"));

    let codes = |arguments: &[&str]| {
        let found: Vec<serde_json::Value> = serde_json::from_str(&run(at, arguments, "").1).unwrap();
        found.iter().map(|one| one["code"].as_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    // 비어 있는 `password.py`에는 `find`가 없어 `unresolved`도 나온다.
    let all = ["not_published", "unresolved", "unresolved", "type_not_written", "type_not_written"];
    assert_eq!(codes(&["check", "--format", "json"]), all, "JSON에는 하나씩 모두 있다");
    assert_eq!(codes(&["check", "--format", "json", "--only", "type_not_written"]), all[3..]);
    // 읽을 수 없는 선언이 있으면 나머지를 판정하지 않으므로, 어떤 종류를 골랐든 그 문제를 보여 준다.
    project.write("app/user/_interface.toml", "public = [");
    let (code, text) = run(at, &["check", "--only", "type_not_written"], "");
    assert_eq!((code, &text), (1, &run(at, &["check"], "").1));
    assert!(text.contains("app/user/_interface.toml"), "{text}");

    let wrong = output(at, &["check", "--only", "type_not"], "");
    assert_eq!(wrong.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("`type_not`"), "{wrong:?}");
}

#[test]
fn what_cannot_run_is_not_a_pass() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    assert_eq!(run(at, &["check", "--uses", "missing.json"], "").0, 2);
    assert_eq!(run(at, &["check", "--uses", "-"], "{}").0, 2);
    assert_eq!(run(at, &["scope", "app/none.py"], "").0, 2, "아직 없는 파일에는 바꿀 약속도 없다");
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
    repository.git(&["init", "-q"]);
    repository.git(&["add", "-f", "."]);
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
    let usable = &json(&["usable", "app/main.py"])[0];
    assert_eq!(usable["read_first"], serde_json::json!(["app/_interface.toml"]));
    assert_eq!(usable["structure_record"], serde_json::Value::Null, "아직 만들지 않았다");
    assert_eq!(usable["files"], serde_json::json!([{"file": "app/user/profile.py", "relations": []}]));

    project.write("app/_structure.toml", "");
    assert_eq!(json(&["usable", "app/main.py"])[0]["structure_record"], "app/_structure.toml");
    assert_eq!(
        json(&["usable", "notes.md"])[0]["structure_record"],
        serde_json::Value::Null,
        "맡은 일이 없는 파일이다"
    );
    let text = run(at, &["usable", "app/main.py"], "").1;
    assert!(
        text.contains("look in `app/_structure.toml` for a boundary that already does it.\nFiles of other"),
        "{text}"
    );
    project.remove("app/_structure.toml");

    let folder = "role = 'members'\n[public]\n'profile.py' = 'd'\n[public.entry_points]\n'pages/' = 'd'\n";
    project.write("app/user/_interface.toml", folder);
    project.write("app/user/pages/me/page.py", "");
    let opened = &json(&["usable", "app/main.py"])[0];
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
    assert_eq!(json(&["usable", "app/main.py"])[0]["read_first"], serde_json::json!([]), "없는 파일은 읽을 수 없다");

    let findings = json(&["check", "--declarations-only"]);
    assert_eq!(findings[0]["code"], "record_missing");
    assert!(run(at, &["diagram"], "").1.contains("subgraph b0[\"app\"]"));
}

#[test]
fn a_file_that_is_not_there_yet_is_answered_for_the_place_it_will_have() {
    let project = SampleProject::new(&FILES);
    let at = project.path();
    let usable = |file: &str| run(at, &["usable", file], "");
    let (code, text) = usable("app/user/rules/age.py");
    assert_eq!(code, 0);
    assert!(text.starts_with("`app/user/rules/age.py` is not there yet. It will belong to `app/user`.\n"), "{text}");
    assert!(text.contains("  app/user/_interface.toml\n  app/_interface.toml\n"), "{text}");
    let absolute = at.join("app/rules/../user/age.py");
    assert!(usable(absolute.to_str().unwrap()).1.starts_with("`app/user/age.py` is not there yet."));
    assert_eq!(usable("notes.md").1, "`notes.md` is not there yet. It will belong to no boundary.\n");

    let exists = |file: &str| -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(&run(at, &["--format", "json", "usable", file], "").1).unwrap()[0]
            ["exists"]
            .clone()
    };
    assert_eq!((exists("app/main.py"), exists("app/age.py")), (true.into(), false.into()));
    for not_a_file in ["app/user", "app/main.py/age.py", "../age.py", "/age.py"] {
        assert_eq!(usable(not_a_file), (0, format!("{not_a_file}: not a file of this project\n")));
    }

    assert_eq!(run(at, &["usable"], "").0, 2, "아무것도 묻지 않으면 잘못 적은 것이다");

    // 여럿을 물으면 물은 차례대로 답한다.
    let (_, text) = run(at, &["usable", "app/main.py", "../age.py", "app/age.py"], "");
    let heads: Vec<&str> = text.split("\n\n").map(|one| one.lines().next().unwrap()).collect();
    assert_eq!(
        heads,
        [
            "`app/main.py` belongs to `app`.",
            "../age.py: not a file of this project",
            "`app/age.py` is not there yet. It will belong to `app`."
        ]
    );
    let (_, text) = run(at, &["--format", "json", "usable", "app/main.py", "../age.py"], "");
    let found: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!((&found[0]["boundary"], &found[1]["file"]), (&"app".into(), &"../age.py".into()));
    assert_eq!((&found[1]["boundary"], &found[1]["read_first"]), (&serde_json::Value::Null, &serde_json::json!([])));
    assert_eq!(found[1]["exists"], serde_json::Value::Null, "프로젝트 밖의 파일은 있는지 보지 않는다");
}

/// 규칙을 다르게 적용하는 코드와, 경계 사이의 숨은 관계를 적어 둔 프로젝트.
const MARKED: [(&str, &str); 14] = [
    (
        "boundary-check.toml",
        "top = 'app'\n[tests]\n'**/tests/' = 'pytest'\n'app/ship/tests/*.py' = 'labels'\n[hidden_relation_tests]\n'app/checks/' = 'the queue'\n\
         [experiments]\n'app/lab/' = 'not decided'\n[do_not_edit]\n'**/*_pb2.py' = 'protoc makes it from a.proto'\n\
         [split_later]\n'app/old' = 'one boundary for each screen'\n",
    ),
    (
        "app/_interface.toml",
        "role = 'shop'\n[hidden_relations]\n'old <-> ship' = 'the name of the queue'\n\
         'ship <-> billing:app/invoice' = 'the format of the invoice'\n",
    ),
    ("app/main.py", ""),
    ("app/old/_interface.toml", "role = 'screens'\n"),
    ("app/old/cart.py", ""),
    ("app/ship/_interface.toml", "role = 'shipping'\n"),
    ("app/ship/label.py", ""),
    ("app/ship/label_pb2.py", ""),
    ("app/ship/tests/test_label.py", ""),
    ("app/ship/box/_interface.toml", "role = 'boxes'\n"),
    ("app/ship/box/size.py", ""),
    ("app/checks/test_queue.py", ""),
    ("app/lab/drone.py", ""),
    ("notes.md", ""),
];

#[test]
fn what_to_know_before_editing_a_file_is_shown() {
    let project = SampleProject::new(&MARKED);
    let told = |file: &str, key: &str| -> Vec<String> {
        let (code, text) = run(project.path(), &["--format", "json", "usable", file], "");
        assert_eq!(code, 0, "{text}");
        let found: serde_json::Value = serde_json::from_str(&text).unwrap();
        found[0]["notes"].as_array().unwrap().iter().map(|note| note[key].as_str().unwrap().to_owned()).collect()
    };
    let notes = |file: &str| told(file, "code").into_iter().zip(told(file, "message")).collect::<Vec<_>>();
    let codes = |file: &str| told(file, "code");
    let is_told = |file: &str, code: &str, words: &[&str]| {
        let found = notes(file);
        let is_it = |(one, message): &(String, String)| one == code && words.iter().all(|word| message.contains(word));
        assert!(found.iter().any(is_it), "{file} {code} {words:?}: {found:?}");
    };

    assert_eq!(codes("app/main.py"), Vec::<String>::new());
    assert_eq!(codes("app/old/cart.py"), ["split_later", "hidden_relations"]);
    is_told("app/old/cart.py", "split_later", &["`app/old`", "one boundary for each screen"]);
    is_told("app/old/cart.py", "hidden_relations", &["`app/ship`", "the name of the queue"]);
    // 하위의 파일을 고치는 것도 그 경계를 고치는 것이다.
    for file in ["app/ship/label.py", "app/ship/box/size.py", "app/ship/box/weight.py"] {
        assert_eq!(codes(file), ["hidden_relations", "hidden_relations"], "{file}");
        is_told(file, "hidden_relations", &["`app/old`", "the name of the queue"]);
        is_told(file, "hidden_relations", &["`billing:app/invoice`", "the format of the invoice"]);
    }
    assert_eq!(codes("app/ship/label_pb2.py"), ["do_not_edit", "hidden_relations", "hidden_relations"]);
    is_told("app/ship/label_pb2.py", "do_not_edit", &["by hand", "protoc makes it from a.proto"]);
    // 테스트를 고쳐도 숨은 관계는 어긋나지 않는다. 패턴 둘에 맞아도 같은 말은 한 번만 한다.
    assert_eq!(codes("app/ship/tests/test_label.py"), ["tests"]);
    is_told("app/ship/tests/test_label.py", "tests", &["published files", "tests of every boundary"]);
    assert_eq!(codes("app/checks/test_queue.py"), ["hidden_relation_tests"]);
    is_told("app/checks/test_queue.py", "hidden_relation_tests", &["private"]);
    assert_eq!(codes("app/lab/drone.py"), ["experiments"]);
    assert_eq!(codes("notes.md"), Vec::<String>::new());

    // 무엇에 관한 것인지도 적는다. 검사 설정의 패턴이거나, 숨은 관계나 나눌 계획을 적은 경계다.
    assert_eq!(told("app/old/cart.py", "about"), ["app/old", "app/old"]);
    assert_eq!(told("app/ship/box/size.py", "about"), ["app/ship", "app/ship"]);
    assert_eq!(told("app/ship/label_pb2.py", "about"), ["**/*_pb2.py", "app/ship", "app/ship"]);
    assert_eq!(told("app/ship/tests/test_label.py", "about"), ["**/tests/"]);
    assert_eq!(told("app/lab/drone.py", "about"), ["app/lab/"]);

    // 선언한 대로만 쓰지 않아도 되는 코드에는, 선언에 따라 쓸 수 있는 파일을 보이지 않는다.
    let lists_files =
        |file: &str| run(project.path(), &["usable", file], "").1.contains("Files of other boundaries it may use:");
    assert!(lists_files("app/ship/label.py") && lists_files("app/ship/label_pb2.py"));
    for file in ["app/ship/tests/test_label.py", "app/checks/test_queue.py", "app/lab/drone.py"] {
        assert!(!lists_files(file), "{file}");
    }

    let (_, text) = run(project.path(), &["usable", "app/old/cart.py"], "");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "`app/old/cart.py` belongs to `app/old`.");
    assert!(lines[1].contains("one boundary for each screen") && lines[1].ends_with("(rule 9.1)"), "{text}");
    assert!(lines[2].contains("`app/ship`") && lines[2].ends_with("(rule 8)"), "{text}");
    assert_eq!(lines[3], "Read these before editing it:");
}
