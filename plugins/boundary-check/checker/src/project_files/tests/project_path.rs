//! 경로를 읽고 비교하는 방법.

use crate::project_files::project_path::{PathError, ProjectPath};

fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

#[test]
fn different_spellings_of_one_place_are_equal() {
    assert_eq!(path("app/./order/../user"), path("app/user"));
    assert_eq!(path("app/order").join("../user/profile.py"), Ok(path("app/user/profile.py")));
    assert_eq!(path("."), ProjectPath::project());
    assert_eq!(ProjectPath::project().to_string(), ".");
}

#[test]
fn text_that_cannot_point_inside_the_project_is_refused() {
    for (text, reason) in [
        ("", PathError::Empty),
        ("/app", PathError::Absolute),
        ("~/app", PathError::Absolute),
        ("app\\order", PathError::Backslash),
        ("app//order", PathError::EmptySegment),
        ("app/", PathError::EmptySegment),
        ("app/../..", PathError::OutsideProject),
    ] {
        assert_eq!(ProjectPath::parse(text), Err(reason), "{text:?}");
    }
}

#[test]
fn text_written_for_other_tools_is_read_as_the_system_reads_it() {
    let app = path("app");
    for text in ["order/", "order//", ".//order", "../app//order/", "order/./", "order\\", "..\\app/order"] {
        assert_eq!(app.join_loosely(text), Some(path("app/order")), "{text:?}");
    }
    for text in ["", ".", "./", ".\\"] {
        assert_eq!(app.join_loosely(text), Some(app.clone()), "{text:?}");
    }
    // `~`를 홈 디렉터리로 바꾸는 것은 셸이다.
    assert_eq!(app.join_loosely("~/order"), Some(path("app/~/order")));
    for outside in ["/order/", "\\order", "../../order", "..\\..\\order"] {
        assert_eq!(app.join_loosely(outside), None, "{outside:?}");
    }
}

#[test]
fn containment_follows_whole_names() {
    assert!(path("app/order").contains(&path("app/order")));
    assert!(path("app/order").contains(&path("app/order/payment/fee.py")));
    assert!(!path("app/order").contains(&path("app/order_store/fee.py")));
    assert!(ProjectPath::project().contains(&path("app")));
    assert!(!path("app/order").contains(&path("app")));
}

#[test]
fn parents_end_at_the_project_directory() {
    let above: Vec<String> = path("app/order/fee.py").ancestors().map(String::from).collect();
    assert_eq!(above, ["app/order", "app", "."]);
    assert_eq!(ProjectPath::project().parent(), None);
}

#[test]
fn relative_text_starts_at_the_given_directory() {
    let file = path("app/order/fee.py");
    assert_eq!(file.relative_to(&path("app")), Some("order/fee.py"));
    assert_eq!(file.relative_to(&ProjectPath::project()), Some("app/order/fee.py"));
    assert_eq!(file.relative_to(&path("app/ord")), None);
    assert_eq!(file.relative_to(&file), None);
    assert_eq!(file.file_name(), "fee.py");
}

#[test]
fn an_extension_is_what_follows_the_last_dot_of_a_name() {
    for (text, expected) in [
        ("app/fee.py", Some("py")),
        ("app.d/types.d.ts", Some("ts")),
        ("app.d/Makefile", None),
        ("app/.gitignore", None),
    ] {
        assert_eq!(path(text).extension(), expected, "{text}");
    }
}
