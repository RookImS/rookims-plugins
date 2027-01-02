//! 글로 적은 타입을 어디에서 읽는지. 자리는 typing 명세의 'Type and annotation expressions' 절에 있는 것이다.

use crate::actual_uses::python::tests::support::{found, unresolved, used_by};

const SERVICE: (&str, &str) = ("app/payment/service.py", "class _Secret: ...\n");
const IMPORTS: &str = "import typing as t\nfrom app.payment import service as ps\n";

/// `code`에서 쓰는 것과, 알아내지 못한 곳.
fn main_uses(code: &str) -> (Vec<String>, Vec<String>) {
    let list = found(&[SERVICE, ("app/main.py", &format!("{IMPORTS}{code}"))]);
    (used_by(&list, "app/main.py"), unresolved(&list))
}

#[test]
fn text_is_a_type_wherever_the_specification_places_one() {
    for code in [
        "x: 'ps._Secret'",
        "t.cast('ps._Secret', x)",
        "t.cast(typ='ps._Secret', val=x)",
        "t.assert_type(x, 'ps._Secret')",
        "T = t.TypeVar('T', bound='ps._Secret')",
        "T = t.TypeVar('T', int, str, 'ps._Secret')",
        "T = t.TypeVar('T', default='ps._Secret')",
        "P = t.ParamSpec('P', default=['ps._Secret'])",
        "Ts = t.TypeVarTuple('Ts', default='ps._Secret')",
        "A = t.TypeAliasType('A', 'ps._Secret')",
        "A = t.TypeAliasType('A', value='ps._Secret')",
        "N = t.NewType('N', 'ps._Secret')",
        "N = t.NewType('N', tp='ps._Secret')",
        "D = t.TypedDict('D', {'a': 'ps._Secret'})",
        "D = t.TypedDict('D', {}, extra_items='ps._Secret')",
        "R = t.NamedTuple('R', [('a', 'ps._Secret')])",
        "R = t.NamedTuple('R', (('a', 'ps._Secret'),))",
        "type A = 'ps._Secret'",
        "A: t.TypeAlias = 'ps._Secret'",
        "def f[X: 'ps._Secret'](): ...",
        "class C[X = 'ps._Secret']: ...",
        // `X[…]`의 `X`가 무엇인지는 몰라도, 안에 적은 이름을 끝까지 찾을 수 있다.
        "class C(Base['ps._Secret']): ...",
        "c = Stack['ps._Secret']()",
        "A = dict[str, list['ps._Secret | None']]",
        // 여러 줄에 적은 타입은 괄호로 감싼 것처럼 읽는다.
        "x: '''\n    ps._Secret |\n    None\n'''",
        "x: 'ps._Secret  # 비밀'",
    ] {
        let expected = ["3 app/payment/service.py _Secret (hidden)".to_owned()];
        assert_eq!(main_uses(code), (expected.to_vec(), Vec::new()), "{code}");
    }
    let renamed = main_uses("from typing import cast as c\nc('ps._Secret', x)");
    assert_eq!(renamed.0, ["4 app/payment/service.py _Secret (hidden)"]);
}

#[test]
fn other_text_is_not_a_type() {
    for code in [
        "run('ps._Secret')",
        "t.cast(list, 'ps._Secret')",
        "t.assert_type('ps._Secret', str)",
        "T = t.TypeVar('ps._Secret')",
        "R = t.NamedTuple('ps._Secret', [('ps._Secret', int)])",
        "D = t.TypedDict('D', {'ps._Secret': int}, total='ps._Secret')",
        "x: t.Literal['ps._Secret']",
        "A = t.Literal['ps._Secret']",
        "x: t.Annotated[int, 'ps._Secret']",
        "A = t.Annotated[int, 'ps._Secret']",
        "x: 'str' = 'ps._Secret'",
        // 부르는 함수의 인자는 어노테이션 안에서도 값이다.
        "def f(x: matching(pattern='^ps._Secret$')): ...",
        "def f(x: matching('ps._Secret')): ...",
        // 타입인지 알 수 없는 글은 타입으로 읽히지 않아도 알리지 않는다.
        "x = table['what is ps._Secret?']",
        "x = table['ps.nothing']",
        "from typing import Literal as L\nx: L['two words']",
    ] {
        assert_eq!(main_uses(code), (vec!["2 app/payment/service.py".to_owned()], Vec::new()), "{code}");
    }
}

#[test]
fn text_that_cannot_be_a_type_is_reported_where_a_type_belongs() {
    for code in ["x: 'two words'", "t.cast('two words', x)", "A: t.TypeAlias = list['two words']"] {
        assert_eq!(main_uses(code).1, ["app/main.py:3 the type `two words` is not valid Python"], "{code}");
    }
}

#[test]
fn forms_that_a_library_gives_again_are_known_by_name() {
    let code = "from acme.compat import Annotated, Literal\ndef f(a: Literal['in progress'], b: Annotated[int, 'in progress']) -> None: ...";
    let list = found(&[("app/main.py", code), ("requirements.txt", "acme\n")]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    // 프로젝트에 정의한 것이면 이름만 같은 것이다.
    let own = main_uses("class Literal(t.Generic[t.AnyStr]): ...\nx: Literal['ps._Secret']");
    assert_eq!(own.0, ["4 app/payment/service.py _Secret (hidden)"]);
    let compat = ("app/compat.py", "class Literal: ...");
    let code = "from app.payment import service as ps\nfrom app.compat import Literal\nx: Literal['ps._Secret']";
    let list = found(&[SERVICE, compat, ("app/main.py", code)]);
    assert!(used_by(&list, "app/main.py").contains(&"3 app/payment/service.py _Secret (hidden)".to_owned()));
}
