//! 목록의 형식을 확인하는 테스트.

use super::uses::{TypeSource, UseList};

const LIST: &str = r#"{
  "version": 1,
  "read_files": ["app/a.py"],
  "uses": [{"user": "app/a.py", "line": 3, "name": "run", "used": "app/x/b.py", "hidden": false}],
  "libraries": [{"user": "app/a.py", "line": 1, "library": "requests"}],
  "exposed_types": [
    {"file": "app/a.py", "line": 5, "name": "load", "defined": {"file": "app/x/b.py"}, "hidden": false, "raised": true},
    {"file": "app/a.py", "line": 6, "name": "send", "defined": {"library": "requests"}, "hidden": false, "raised": false},
    {"file": "app/a.py", "line": 7, "name": "dump", "defined": "untyped", "hidden": false, "raised": false}
  ],
  "unresolved": [{"file": "app/a.py", "line": 9, "reason": "the module name is built at run time"}]
}"#;

#[test]
fn a_list_reads_back_as_it_was_written() {
    let list = UseList::from_json(LIST).unwrap();
    assert_eq!(list.exposed_types[2].defined, TypeSource::Untyped);
    assert_eq!(UseList::from_json(&list.to_json().unwrap()).unwrap(), list);
}

#[test]
fn a_list_in_another_form_is_refused() {
    for (from, to) in [
        ("\"version\": 1", "\"version\": 2"),
        ("\"version\": 1,", ""),
        ("\"line\": 3", "\"lines\": 3"),
        ("app/x/b.py\", \"hidden", "/tmp/b.py\", \"hidden"),
        ("\"untyped\"", "\"unknown\""),
    ] {
        let text = LIST.replace(from, to);
        assert_ne!(text, LIST, "{from}");
        assert!(UseList::from_json(&text).is_err(), "{to}");
    }
}
