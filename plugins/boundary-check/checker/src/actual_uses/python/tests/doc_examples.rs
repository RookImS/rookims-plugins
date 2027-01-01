//! docstring에 적은 예시 코드(doctest)가 무엇을 쓰는 것으로 보는지.

use crate::actual_uses::python::tests::support::{
    exposed_by, found, found_with, libraries_of, mentioned_by, unresolved, used_by,
};

const API: (&str, &str) = ("app/user/api.py", "from app.user.profile import find\ndef save(): ...\n");
const PROFILE: (&str, &str) = ("app/user/profile.py", "def find(): ...\n");

/// `app/main.py`에 `code`를 적었을 때, 거기에 이름이 나오는 파일. 예시에 적은 것에는 `(test)`가 붙는다.
fn mentioned(code: &str) -> Vec<String> {
    let list = found(&[API, PROFILE, ("app/user/__init__.py", ""), ("app/main.py", code)]);
    mentioned_by(&list, "app/main.py")
}

#[test]
fn the_docstrings_doctest_looks_at_are_read() {
    let code = r#""""
>>> from app.a import x
"""
def function():
    """
    >>> from app.b import x
    """
    def inner():
        """
        >>> from app.not_looked_at import x
        """
class Class:
    """
    >>> from app.c import x
    """
    async def method(self):
        """>>> from app.d import x"""
    class Nested:
        """
        >>> from app.e import x
        """
if True:
    def conditional():
        """
        >>> from app.f import x
        """
LIMIT = 3
"""
>>> from app.not_looked_at import x
"""
"#;
    let modules = ["app/a.py", "app/b.py", "app/c.py", "app/d.py", "app/e.py", "app/f.py", "app/not_looked_at.py"];
    let list = found(&[&modules.map(|name| (name, "x = 1\n"))[..], &[("app/main.py", code)]].concat());
    let expected = ["2 app/a.py", "6 app/b.py", "14 app/c.py", "17 app/d.py", "20 app/e.py", "25 app/f.py"];
    assert_eq!(mentioned_by(&list, "app/main.py"), expected.map(|one| format!("{one} (test)")));
    assert_eq!(used_by(&list, "app/main.py"), Vec::<String>::new());
}

#[test]
fn only_code_that_doctest_would_run_is_read() {
    for (docstring, line) in [
        (">>> from app.user.profile import find", Some(2)),
        ("Example::\n\n    >>> from app.user.profile import find\n    >>> find()\n    3", Some(4)),
        (">>> if True:\n...     from app.user.profile import find\n...", Some(3)),
        (">>> if True:\n...\n...     from app.user.profile import find", Some(4)),
        (">>> 1\n1\n>>> from app.user.profile import find  # doctest: +ELLIPSIS", Some(4)),
        // `>>>`의 뒤에는 빈칸이 있어야 한다.
        (">>>from app.user.profile import find", None),
        (">>>> from app.user.profile import find", None),
        ("from app.user.profile import find", None),
        // 결과의 뒤에 나오는 `...`은 결과를 줄여 적은 것이다.
        (">>> 1\n1\n... from app.user.profile import find", None),
        ("... from app.user.profile import find", None),
        // Python으로 읽히지 않거나, 실행하지 말라고 적은 것이다.
        (">>> from app.user.profile import find find", None),
        (">>> from app.user.profile import find  # doctest: +SKIP", None),
        (">>> from app.user.profile import find  #doctest: +ELLIPSIS,+SKIP", None),
        (">>> find find\n>>> from app.user.profile import find", Some(3)),
    ] {
        let expected = line.map(|line| format!("{line} app/user/profile.py (test)"));
        assert_eq!(mentioned(&format!("\"\"\"\n{docstring}\n\"\"\"\n")), Vec::from_iter(expected), "{docstring}");
    }
}

#[test]
fn an_example_sees_the_names_of_its_module_and_its_docstring() {
    for (code, expected) in [
        ("'''\n>>> profile.find()\n'''\nfrom app.user import profile\nprofile.find()\n", vec!["2 app/user/profile.py"]),
        ("'''\n>>> from app.user import profile as one\n>>> one.find()\n'''\n", vec!["3 app/user/profile.py"]),
        ("'''\n>>> from app.user import profile as one\n>>> run(one)\n'''\n", vec!["2 app/user/profile.py"]),
        // 다른 docstring의 예시가 묶은 이름은 보이지 않는다.
        (
            "'''\n>>> from app.user import api as one\n'''\ndef f():\n    '''\n    >>> one.find()\n    '''\n",
            vec!["2 app/user/api.py"],
        ),
        // 모듈의 이름을 예시에서 새로 묶으면 그것을 쓴다.
        ("'''\n>>> profile = 3\n>>> profile.find()\n'''\nfrom app.user import profile\nprofile.find()\n", vec![]),
        ("'''\n>>> from app.user.api import *\n>>> find()\n'''\n", vec!["2 app/user/api.py", "3 app/user/profile.py"]),
        ("'''\n>>> load('app.user.profile')\n'''\n", vec!["2 app/user/profile.py"]),
    ] {
        let expected: Vec<String> = expected.into_iter().map(|one| format!("{one} (test)")).collect();
        assert_eq!(mentioned(code), expected, "{code}");
    }
    // 패키지의 예시에서는 하위 모듈의 이름도 쓸 수 있다.
    let list = found(&[API, PROFILE, ("app/user/__init__.py", "'''\n>>> profile.find()\n'''\nfrom . import api\n")]);
    assert_eq!(mentioned_by(&list, "app/user/__init__.py"), ["2 app/user/profile.py (test)"]);
}

#[test]
fn an_example_is_not_mixed_with_the_code() {
    let code = "'''\n>>> user.profile.find()\n>>> def shown(rows: dict): ...\n'''\nfrom app import user\n";
    let list = found(&[API, PROFILE, ("app/user/__init__.py", ""), ("app/main.py", code)]);
    assert_eq!(used_by(&list, "app/main.py"), ["5 app/user/__init__.py"]);
    assert_eq!(mentioned_by(&list, "app/main.py"), ["2 app/user/profile.py (test)"]);
    assert_eq!(exposed_by(&list, "app/main.py"), Vec::<String>::new());
}

#[test]
fn what_an_example_may_have_made_up_is_left_out() {
    let example = "'''\n>>> import json, made_up\n>>> from app.user.gone import x\n>>> from app.user.profile import gone\n>>> __import__(name)\n>>> run('SELECT * FROM orders')\n'''\n";
    let files = [API, PROFILE, ("app/user/__init__.py", ""), ("app/main.py", example)];
    let list = found_with(&files, &["table: orders"]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    assert_eq!(libraries_of(&list, "app/main.py"), Vec::<String>::new());
    assert_eq!(mentioned_by(&list, "app/main.py"), ["4 app/user/profile.py (test)"]);
    // 소유하는 상태의 이름은 코드에 나와도 살펴보라고만 한다.
    assert_eq!(list.states.iter().map(|one| one.line.get()).collect::<Vec<_>>(), [6]);
}

#[test]
fn the_line_is_where_the_example_is_written() {
    const EXAMPLE: &str = ">>> from app.user.profile import find";
    for (code, line) in [
        (format!("\"\"\"{EXAMPLE}\"\"\""), 1),
        (format!("\"\"\"\\\n{EXAMPLE}\n\"\"\""), 2),
        // `\`로 이은 줄은 한 줄이고, `\n`은 줄을 나눈다.
        (format!("\"\"\"One line \\\nin two.\n\n{EXAMPLE}\nEnd.\n\"\"\""), 4),
        (format!("\"\"\"Two\\nlines in one.\n{EXAMPLE}\nEnd.\n\"\"\""), 2),
        (format!("\"\"\"Two\\x0alines in one.\n{EXAMPLE}\nEnd.\n\"\"\""), 2),
        (format!("\"\"\"Ends with \\\\\nhere.\n{EXAMPLE}\nEnd.\n\"\"\""), 3),
        (format!("\"\"\"One line \\\r\nin two.\r\n{EXAMPLE}\r\nEnd.\r\n\"\"\""), 3),
        ("\"\"\"\n>>> from app.user.profile \\\nimport find\nEnd.\n\"\"\"".to_owned(), 2),
        // raw 문자열에서는 `\`에 뜻이 없다.
        (format!("r\"\"\"One line with \\n.\n{EXAMPLE}\nEnd.\n\"\"\""), 2),
        (format!("r\"\"\"Two lines \\\nin two.\n{EXAMPLE}\nEnd.\n\"\"\""), 3),
        // 나눠 적은 문자열은 한 글이다.
        (format!("\"\"\"A\nB\n\"\"\" \\\n\"{EXAMPLE}\""), 4),
        ("\"\"\"\n>>> from app.user\"\"\" \\\n\".profile import find\"".to_owned(), 2),
        (format!("\"\"\"\n>>> if True:\n...     pass\n...     {}\n\"\"\"", &EXAMPLE[4..]), 4),
        // `>>>`는 설명에도 나온다.
        (format!("\"\"\"After `>>>` or\n>>>, write code.\n\n{EXAMPLE}\n\"\"\""), 4),
        // `>`를 이스케이프로 적으면 어느 줄인지 찾지 못하고, docstring의 첫 줄을 알린다.
        (format!("\"\"\"\n\n\\x3e{}\n\"\"\"", &EXAMPLE[1..]), 1),
    ] {
        assert_eq!(mentioned(&code), [format!("{line} app/user/profile.py (test)")], "{code}");
    }
}
