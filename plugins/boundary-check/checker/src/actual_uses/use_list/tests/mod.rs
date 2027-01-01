//! 목록의 형식을 확인하는 테스트.

use super::uses::{TypeSource, UseList};

const LIST: &str = r#"{
  "version": 2,
  "read_files": ["app/a.py"],
  "uses": [
    {"user": "app/a.py", "line": 3, "used": "app/x/b.py", "item": {"name": "run", "hidden": false}},
    {"user": "app/a.py", "line": 20, "used": "app/x/b.py", "item": null, "user_is_test": true, "used_is_test": true}
  ],
  "mentioned_files": [
    {"file": "app/a.py", "line": 4, "mentioned": "app/x/c.py"},
    {"file": "app/a.py", "line": 5, "mentioned": "app/x/c.py", "user_is_test": true}
  ],
  "libraries": [{"user": "app/a.py", "line": 1, "library": "requests"}],
  "exposed_types": [
    {"file": "app/a.py", "line": 5, "name": "load", "defined": {"file": {"path": "app/x/b.py", "hidden": false}}, "raised": true},
    {"file": "app/a.py", "line": 6, "name": "send", "defined": {"library": "requests"}, "raised": false},
    {"file": "app/a.py", "line": 7, "name": "dump", "defined": "untyped", "raised": false}
  ],
  "states": [{"file": "app/a.py", "line": 8, "state": "table: orders"}],
  "unresolved": [
    {"file": "app/a.py", "line": 9, "reason": "the module name is built at run time"},
    {"file": "app/c.py", "line": null, "reason": "it is not UTF-8"}
  ]
}"#;

#[test]
fn a_list_reads_back_as_it_was_written() {
    let list = UseList::from_json(LIST).unwrap();
    assert_eq!(list.exposed_types.last().unwrap().defined, TypeSource::Untyped);
    let in_tests: Vec<(bool, bool)> = list.uses.iter().map(|one| (one.user_is_test, one.used_is_test)).collect();
    assert_eq!(in_tests, [(false, false), (true, true)]);
    assert_eq!(UseList::from_json(&list.to_json().unwrap()).unwrap(), list);
}

#[test]
fn the_example_in_the_readme_is_a_list() {
    let (_, after) = include_str!("../../../../../README.ko.md").split_once("```json\n").unwrap();
    let (example, _) = after.split_once("```").unwrap();
    UseList::from_json(example).unwrap();
}

#[test]
fn the_order_and_the_repeats_of_a_list_mean_nothing() {
    let list = UseList::from_json(LIST).unwrap();
    let again = LIST.replace(
        "\"unresolved\": [",
        "\"unresolved\": [\n    {\"file\": \"app/c.py\", \"line\": null, \"reason\": \"it is not UTF-8\"},",
    );
    assert_ne!(again, LIST);
    assert_eq!(UseList::from_json(&again).unwrap(), list);
}

#[test]
fn a_list_in_another_form_is_refused() {
    for (from, to) in [
        ("\"version\": 2", "\"version\": 1"),
        ("\"version\": 2,", ""),
        ("\"line\": 3", "\"lines\": 3"),
        // 줄은 1부터 센다. 0부터 세는 도구의 값을 그대로 적으면 첫 줄에서 드러난다.
        ("\"line\": 3", "\"line\": 0"),
        ("{\"path\": \"app/x/b.py\", \"hidden\": false}", "\"app/x/b.py\""),
        ("\"path\"", "\"name\": \"b\", \"path\""),
        ("app/x/b.py\", \"item", "/tmp/b.py\", \"item"),
        ("\"untyped\"", "\"unknown\""),
    ] {
        let text = LIST.replace(from, to);
        assert_ne!(text, LIST, "{from}");
        assert!(UseList::from_json(&text).is_err(), "{to}");
    }
}
