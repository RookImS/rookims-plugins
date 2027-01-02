//! 파일의 함수, 클래스, 변수가 밖에 드러내는 타입을 찾는지(규칙 3.4절).

use crate::actual_uses::python::tests::support::{exposed_by, found, unresolved, used_by};

const PAY: &str = "app/order/pay.py";
const MONEY: &str = "app/order/money.py";
const IMPORTS: &str = "import typing as t\nfrom app.order import money as m\nfrom app.order.money import Money\n";

/// `app/order/pay.py`에 `code`를 적었을 때 그 파일이 드러내는 타입. 줄은 `code`의 첫 줄이 1이고, 표준 라이브러리는 뺀다.
fn exposed(code: &str) -> Vec<String> {
    let money = "class Money: ...\nclass _Secret: ...\nclass NotEnough(Exception): ...\nimport typing as t\nT = t.TypeVar('T')\nLimited = t.TypeVar('Limited', bound=Money)\n";
    let list = found(&[(MONEY, money), (PAY, &format!("{code}\n{IMPORTS}"))]);
    assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
    exposed_by(&list, PAY).into_iter().filter(|one| !one.contains("-> library")).collect()
}

fn check(cases: &[(&str, &[&str])]) {
    for (code, expected) in cases {
        let expected: Vec<String> =
            expected.iter().map(|one| one.replace("MONEY", MONEY).replace("PAY", PAY)).collect();
        assert_eq!(exposed(code), expected, "{code}");
    }
}

#[test]
fn every_place_of_the_interface_shows_its_types() {
    check(&[
        ("def f(a: Money) -> None: ...", &["1 f -> MONEY"]),
        ("def f() -> Money: ...", &["1 f -> MONEY"]),
        ("async def f() -> Money: ...", &["1 f -> MONEY"]),
        ("def f(*a: Money) -> None: ...", &["1 f -> MONEY"]),
        ("def f(**a: Money) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: int, /, *, b: Money = x) -> None: ...", &["1 f -> MONEY"]),
        ("def f[T: Money](a: T) -> T: ...", &["1 f -> MONEY"]),
        ("def f[T = Money](a: T) -> T: ...", &["1 f -> MONEY"]),
        ("class A(Money): ...", &["1 A -> MONEY"]),
        ("class A(m.Money, t.Generic[T]): ...\nT = t.TypeVar('T')", &["1 A -> MONEY"]),
        ("class A(list[Money]): ...", &["1 A -> MONEY"]),
        ("class A(list['Money']): ...", &["1 A -> MONEY"]),
        ("class A[T: Money]: ...", &["1 A -> MONEY"]),
        ("class A(t.NamedTuple('B', [('c', Money)])): ...", &["1 A -> MONEY"]),
        ("class A:\n    b: Money", &["2 A -> MONEY"]),
        ("class A:\n    b: t.ClassVar[Money] = x", &["2 A -> MONEY"]),
        ("class A:\n    def b(self) -> Money: ...", &["2 A.b -> MONEY"]),
        ("class A:\n    @property\n    def b(self) -> Money: ...", &["3 A.b -> MONEY"]),
        ("class A:\n    def __init__(self, b: Money) -> None: ...", &["2 A.__init__ -> MONEY"]),
        ("class A:\n    def __getitem__(self, b: int) -> Money: ...", &["2 A.__getitem__ -> MONEY"]),
        ("class A:\n    def b(self) -> None:\n        self.c: Money = x", &["3 A -> MONEY"]),
        ("class A:\n    def _b(me) -> None:\n        me.c: Money = x", &["3 A -> MONEY"]),
        ("class A:\n    def b(self) -> None:\n        def c(d: int) -> None: self.e: Money = d", &["3 A -> MONEY"]),
        ("class A:\n    class B:\n        c: Money", &["3 A.B -> MONEY"]),
        ("class A:\n    class B: ...\n    def c(self, d: B) -> None: ...", &["3 A.c -> PAY"]),
        ("class A:\n    B = Money\n    def c(self) -> B: ...", &["2 A -> MONEY", "3 A.c -> MONEY"]),
        // 필드나 메서드의 이름이 타입의 이름과 같으면, 어노테이션의 이름은 바깥의 타입이다.
        ("class A:\n    Money: Money", &["2 A -> MONEY"]),
        ("class A:\n    Money: Money | None = None", &["2 A -> MONEY"]),
        ("class A:\n    def m(self) -> m.Money: ...", &["2 A.m -> MONEY"]),
        ("A: Money = x", &["1 A -> MONEY"]),
        ("type A = list[Money]", &["1 A -> MONEY"]),
        ("type A[T: Money] = list[T]", &["1 A -> MONEY"]),
        ("A: t.TypeAlias = 'list[Money]'", &["1 A -> MONEY"]),
        ("if t.TYPE_CHECKING:\n    def f() -> Money: ...", &["2 f -> MONEY"]),
        ("try:\n    A: Money = x\nexcept E:\n    pass", &["2 A -> MONEY"]),
    ]);
}

#[test]
fn a_type_is_found_however_it_is_written() {
    check(&[
        ("def f(a: 'Money') -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: m.Money) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: 'm.Money | None') -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: t.Optional[dict[str, Money]]) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: t.Callable[[Money], None]) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: t.Annotated[int, Money]) -> None: ...", &[]),
        ("def f(a: t.Annotated[Money, 1]) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: t.Literal['Money']) -> None: ...", &[]),
        ("def f(a: t.Literal[1, m.Money.KRW]) -> None: ...", &["1 f -> MONEY"]),
        ("def f(a: int = t.cast(Money, x)) -> None: ...", &[]),
        ("def f(a: m._Secret) -> None: ...", &["1 f -> MONEY (hidden)"]),
        ("class A: ...\ndef f() -> A: ...", &["2 f -> PAY"]),
        ("class _A: ...\ndef f() -> _A: ...", &["2 f -> PAY (hidden)"]),
        ("A = Money\ndef f(a: A) -> None: ...", &["2 f -> MONEY"]),
        // 함수의 이름은 타입이 아니다.
        ("def f() -> g: ...\ndef g() -> None: ...", &[]),
    ]);
}

#[test]
fn a_hidden_name_for_a_type_is_followed() {
    check(&[
        ("_A = dict[str, Money]\ndef f() -> _A: ...", &["2 f -> MONEY"]),
        ("_A = t.Union['Money', int]\ndef f() -> _A: ...", &["2 f -> MONEY"]),
        ("_A: t.TypeAlias = list[Money]\ndef f() -> _A: ...", &["2 f -> MONEY"]),
        ("type _A = list[Money]\ndef f() -> _A: ...", &["2 f -> MONEY"]),
        ("def f() -> '_A': ...\n_A = list[Money]", &["1 f -> MONEY"]),
        ("_A = list['_B']\n_B = dict[str, '_A | Money']\ndef f() -> _A: ...", &["3 f -> MONEY"]),
        ("_A = t.Any\ndef f() -> _A: ...", &["2 f -> untyped"]),
        ("if x:\n    _A = list[Money]\ndef f() -> _A: ...", &["3 f -> MONEY"]),
        ("class A:\n    _B = list[Money]\n    def c(self) -> _B: ...", &["3 A.c -> MONEY"]),
        (
            "class _A:\n    class B: ...\n    _C = list[B]\n    def d(self) -> _C: ...\nclass E(_A): ...",
            &["4 E.d -> PAY"],
        ),
        ("_A = list['B']\nB = dict[str, Money]\ndef f() -> _A: ...", &["2 B -> MONEY", "3 f -> PAY"]),
        ("class _A: ...\n_B = list[_A]\ndef f() -> _B: ...", &["3 f -> PAY (hidden)"]),
        // 쓰는 곳이 없으면 드러나지 않는다.
        ("_A = dict[str, Money]", &[]),
        ("type _A = list[Money]", &[]),
    ]);
}

#[test]
fn a_name_for_a_type_shows_what_it_stands_for() {
    check(&[
        ("A = list[Money]\ndef f() -> A: ...", &["1 A -> MONEY", "2 f -> PAY"]),
        ("A = int | Money\ndef f() -> A: ...", &["1 A -> MONEY", "2 f -> PAY"]),
        ("A = dict\ndef f() -> A: ...", &["1 A -> untyped", "2 f -> PAY"]),
        (
            "A = list['B']\nB = dict[str, 'A | Money']\ndef f() -> A: ...",
            &["1 A -> PAY", "2 B -> MONEY", "2 B -> PAY", "3 f -> PAY"],
        ),
        (
            "class A:\n    B = list[Money]\n    def c(self) -> B: ...",
            &["2 A -> MONEY", "2 A.B -> MONEY", "3 A.c -> PAY"],
        ),
        (
            "class A:\n    class B: ...\n    C = list[B]\n    def d(self) -> C: ...",
            &["3 A -> PAY", "3 A.C -> PAY", "4 A.d -> PAY"],
        ),
        // 타입으로 쓰는 곳이 없으면 타입인지 알 수 없다.
        ("A = list[Money]", &[]),
    ]);
    // 다른 파일의 것은 정의한 파일에 적는다.
    let list = found(&[
        (
            "app/order/kinds.py",
            "import typing as t\nfrom app.order import pay\nJson = dict[str, t.Any]\nLoop = list['pay.Back']\n_Id = int\n",
        ),
        (
            PAY,
            "from app.order import kinds as k\nBack = dict[str, k.Loop]\ndef f(a: k.Json, b: k.Loop) -> k._Id: ...\n",
        ),
    ]);
    assert_eq!(unresolved(&list), Vec::<String>::new());
    let kinds = "app/order/kinds.py";
    assert_eq!(exposed_by(&list, kinds), ["3 Json -> untyped".to_owned(), format!("4 Loop -> {PAY}")]);
    let expected = ["2 Back -> KINDS", "3 f -> KINDS", "3 f -> KINDS (hidden)"].map(|one| one.replace("KINDS", kinds));
    assert_eq!(exposed_by(&list, PAY), expected);
}

#[test]
fn a_type_parameter_shows_only_its_limits() {
    check(&[
        ("T = t.TypeVar('T', bound=Money)\ndef f(a: T) -> T: ...", &["2 f -> MONEY"]),
        ("T = t.TypeVar('T', int, str)\ndef f(a: T) -> T: ...", &[]),
        ("P = t.ParamSpec('P')\ndef f(*a: P.args, **b: P.kwargs) -> None: ...", &[]),
        ("def f(a: m.T) -> m.T: ...", &[]),
        ("def f(a: m.Limited) -> m.Limited: ...", &["1 f -> MONEY"]),
    ]);
}

#[test]
fn a_type_made_by_a_call_is_a_type_of_its_file() {
    check(&[
        ("A = t.NewType('A', Money)\ndef f() -> A: ...", &["1 A -> MONEY", "2 f -> PAY"]),
        ("A = t.TypedDict('A', {'b': Money})\ndef f() -> A: ...", &["1 A -> MONEY", "2 f -> PAY"]),
        ("_A = t.NewType('_A', int)\ndef f() -> _A: ...", &["2 f -> PAY (hidden)"]),
        ("_A = make()\ndef f() -> _A: ...", &["2 f -> PAY (hidden)"]),
        // 무엇을 대입했는지 모르는 것도 같다.
        ("with x as _A: ...\ndef f() -> _A: ...", &["2 f -> PAY (hidden)"]),
    ]);
}

#[test]
fn what_is_not_seen_from_outside_shows_nothing() {
    check(&[
        ("def _f(a: Money) -> None: ...", &[]),
        ("class _A:\n    b: Money\n    def c(self) -> Money: ...", &[]),
        ("class A:\n    _b: Money\n    def _c(self, d: Money) -> None: ...\n    def __d(self) -> Money: ...", &[]),
        (
            "class A:\n    def b(self) -> None:\n        self._c: Money = x\n        other.d: Money = x\n        e: Money = x",
            &[],
        ),
        ("class A:\n    @staticmethod\n    def b(c: int) -> None:\n        c.d: Money = x", &[]),
        // 메서드의 첫 인자는 부르는 쪽이 넘기지 않는다.
        ("class A:\n    def b(self: Money) -> None: ...", &[]),
        ("class A:\n    @classmethod\n    def b(cls: t.Any) -> None: ...", &[]),
        ("class A:\n    @staticmethod\n    def b(c: Money) -> None: ...", &["3 A.b -> MONEY"]),
        ("def f() -> None:\n    def g(a: Money) -> Money: ...\n    class H:\n        b: Money\n    i: Money", &[]),
        ("_A: Money = x", &[]),
        // `__all__`은 모듈에 바로 정의한 이름만 정한다.
        (
            "__all__ = ['A']\nclass A:\n    class B: ...\n    class _C: ...\n    def d(self, e: B) -> _C: ...",
            &["5 A.d -> PAY", "5 A.d -> PAY (hidden)"],
        ),
        // `__all__`에 없으면 밑줄로 시작하지 않아도 숨긴 것이다.
        ("__all__ = ['f']\ndef f(a: Money) -> None: ...\ndef g(a: Money) -> None: ...", &["2 f -> MONEY"]),
        ("__all__ = ['A']\nclass A(Money): ...", &["2 A -> MONEY"]),
    ]);
}

#[test]
fn members_of_a_hidden_base_belong_to_the_class_seen_from_outside() {
    let base = "class _A:\n    b: Money\n    def c(self) -> Money: ...\n";
    check(&[
        (&format!("{base}class D(_A): ..."), &["2 D -> MONEY", "3 D.c -> MONEY"]),
        (&format!("{base}class _D(_A): ...\nclass E(_D): ..."), &["2 E -> MONEY", "3 E.c -> MONEY"]),
        (
            &format!("{base}class D(_A): ...\nclass E(_A): ..."),
            &["2 D -> MONEY", "2 E -> MONEY", "3 D.c -> MONEY", "3 E.c -> MONEY"],
        ),
        (&format!("{base}class _D(_A): ..."), &[]),
        (&format!("{base}class D(_A[int]): ..."), &["2 D -> MONEY", "3 D.c -> MONEY"]),
        (&format!("{base}class D(list[_A]): ..."), &["4 D -> PAY (hidden)"]),
        ("class _A: ...\nclass D(_A[Money]): ...", &["2 D -> MONEY"]),
        (&format!("{base}class D:\n    class E(_A): ..."), &["2 D.E -> MONEY", "3 D.E.c -> MONEY"]),
        ("class D:\n    class _A:\n        b: Money\n    class E(_A): ...", &["3 D.E -> MONEY"]),
        (
            "class _A:\n    class B:\n        c: Money\n    def d(self) -> B: ...\nclass E(_A): ...",
            &["3 E.B -> MONEY", "4 E.d -> PAY"],
        ),
        ("class _A:\n    class B:\n        c: Money\nclass D(_A):\n    class B(_A.B): ...", &["3 D.B -> MONEY"]),
        // 밖에서 보이는 이름을 붙이면 그 이름으로 드러난다.
        (&format!("{base}D = _A\ndef f() -> D: ..."), &["2 D -> MONEY", "3 D.c -> MONEY", "5 f -> PAY"]),
        (&format!("{base}_B = _A\nclass D(_B): ..."), &["2 D -> MONEY", "3 D.c -> MONEY"]),
        // 상속하지 않고 넘기면 숨긴 타입이 드러난다.
        (&format!("{base}def f() -> _A: ..."), &["4 f -> PAY (hidden)"]),
        // 다른 파일의 숨긴 클래스는 그 파일을 쓸 수 있는지부터 본다.
        ("class D(m._Secret): ...", &["1 D -> MONEY (hidden)"]),
    ]);
}

#[test]
fn a_type_that_holds_anything_is_untyped() {
    for (code, expected) in [
        ("t.Any", true),
        ("list[t.Any]", true),
        ("dict", true),
        ("list", true),
        ("set", true),
        ("frozenset", true),
        ("tuple", true),
        ("t.Dict", true),
        ("t.Callable", true),
        ("t.Callable[..., int]", false),
        ("dict[str, list]", true),
        ("dict[str, int]", false),
        ("list[int]", false),
        ("object", false),
        ("int", false),
        ("type", false),
    ] {
        let untyped = if expected { vec!["1 f -> untyped".to_owned()] } else { vec![] };
        assert_eq!(exposed(&format!("def f(a: {code}) -> None: ...")), untyped, "{code}");
    }
    check(&[
        ("from collections.abc import Mapping\ndef f(a: Mapping) -> None: ...", &["2 f -> untyped"]),
        ("import collections\ndef f(a: collections.deque) -> None: ...", &["2 f -> untyped"]),
        // 상속한 컨테이너에 무엇을 담는지는 따지지 않고, 이름이 같은 이 파일의 것은 컨테이너가 아니다.
        ("class A(dict): ...", &[]),
        ("class list: ...\ndef f(a: list) -> None: ...", &["2 f -> PAY"]),
    ]);
}

#[test]
fn any_of_the_library_that_backs_typing_is_the_same() {
    let list = found(&[
        ("pyproject.toml", "[project]\nname = 'shop'\ndependencies = ['typing_extensions']\n"),
        (PAY, "from typing_extensions import Any\ndef f(a: Any) -> None: ...\n"),
    ]);
    assert_eq!((exposed_by(&list, PAY), unresolved(&list)), (vec!["2 f -> untyped".to_owned()], vec![]));
}

#[test]
fn forms_of_an_unlisted_library_that_backs_typing_are_known_by_name() {
    let code = "from typing_extensions import Annotated, TypeVar\nT = TypeVar('T')\ndef f(a: T, b: Annotated[int, 'two words']) -> None: ...\n";
    let list = found(&[(PAY, code)]);
    assert_eq!((exposed_by(&list, PAY), unresolved(&list).len()), (vec![], 1), "{:?}", unresolved(&list));
}

#[test]
fn a_function_that_does_not_write_its_types_is_told_once() {
    for (code, expected) in [
        ("def f(a, b: int, c): ...", true),
        ("def f(*a) -> None: ...", true),
        ("def f(**a) -> None: ...", true),
        ("def f(*, a) -> None: ...", true),
        ("def f(a: int): return a", false),
        ("def f(a: int): return a.b", false),
        ("def f():\n    if x: yield 1", true),
        ("def f(): x = yield", true),
        ("def f() -> int: return 1", false),
        ("def f(): print(1)", false),
        ("def f(): return", false),
        ("def f(): return None", false),
        ("def f():\n    def g(): return 1\n    h = lambda: 1", false),
        ("def f(): g = lambda: (yield 1)", false),
        ("def f(): pass", false),
        // 본문을 다른 곳에서 구현하면 무엇을 돌려주는지 알 수 없다.
        ("def f(): ...", true),
        ("def f():\n    'x'\n    raise NotImplementedError('x')", true),
        ("def f(): raise ValueError('x')", false),
        ("def _f(a): return a", false),
        ("f = lambda a: a", true),
    ] {
        let told = if expected { vec!["1 f -> not written".to_owned()] } else { vec![] };
        assert_eq!(exposed(code), told, "{code}");
    }
    for (method, expected) in [
        ("def b(self): pass", false),
        ("def b(self, c): pass", true),
        ("@classmethod\n    def b(cls): pass", false),
        ("@staticmethod\n    def b(c): ...", true),
        ("@abc.abstractmethod\n    def b(self): pass", true),
        ("@abc.abstractmethod\n    def b(self) -> None: pass", false),
        ("def __init__(self, c): ...", true),
        ("def __init__(self, c: int): ...", false),
        ("def __new__(cls): return 1", false),
        // 언어가 부르더라도 무엇을 주고받을지는 클래스가 정하는 특수 메서드가 많다.
        ("def __call__(self, c: int): return c.d()", false),
        ("def __call__(self, c: int): return self.gone", true),
        ("def __getitem__(self, c: int): return self.gone", true),
        ("def __getitem__(self, c) -> int: ...", true),
        ("def __add__(self, c: int): return self.gone", true),
        ("def __enter__(self): return self.gone", true),
        ("def __iter__(self): yield 1", true),
        ("def __setitem__(self, c: int, d: int): self.e = d", false),
        // 언어가 정하는 것이면 적지 않아도 안다.
        ("def __eq__(self, c): return True", false),
        ("def __str__(self): return ''", false),
        ("def __exit__(self, kind, error, trace): return None", false),
    ] {
        let found = exposed(&format!("class A:\n    {method}"));
        assert_eq!(found.iter().any(|one| one.ends_with("not written")), expected, "{method} {found:?}");
    }
}

#[test]
fn only_the_overloads_of_a_function_are_seen_from_outside() {
    let overloads = "@t.overload\ndef f(a: int) -> int: ...\n@t.overload\ndef f(a: Money) -> Money: ...\n";
    check(&[
        (&format!("{overloads}def f(a: t.Any) -> t.Any: ..."), &["4 f -> MONEY"]),
        (&format!("{overloads}def f(a): return a"), &["4 f -> MONEY"]),
        (
            "class A:\n    @t.overload\n    def b(self) -> int: ...\n    def b(self) -> t.Any: ...\nclass C:\n    def b(self) -> t.Any: ...",
            &["6 C.b -> untyped"],
        ),
    ]);
}

#[test]
fn an_error_a_function_raises_itself_is_shown() {
    check(&[
        ("def f() -> None: raise m.NotEnough('x')", &["1 f -> MONEY raised"]),
        ("def f() -> None: raise m.NotEnough", &["1 f -> MONEY raised"]),
        ("def f() -> None:\n    try: ...\n    except E as e: raise m.NotEnough() from e", &["3 f -> MONEY raised"]),
        ("class A:\n    def b(self) -> None: raise m.NotEnough", &["2 A.b -> MONEY raised"]),
        ("class _E(Exception): ...\ndef f() -> None: raise _E", &["2 f -> PAY (hidden) raised"]),
        ("E = m.NotEnough\ndef f() -> None: raise E()", &["2 f -> MONEY raised"]),
        ("E = (m.NotEnough)\nclass E2(E): ...\ndef f() -> None: raise E2", &["2 E2 -> MONEY", "3 f -> PAY raised"]),
        // 함수가 돌려준 것이나 담아 둔 것을 내면, 그 값을 따라간다.
        ("def f() -> None: raise g()\ndef g() -> m.NotEnough: ...", &["1 f -> MONEY raised", "2 g -> MONEY"]),
        ("E = m.NotEnough()\ndef f() -> None: raise E", &["1 E -> MONEY", "2 f -> MONEY raised"]),
        ("def f() -> None:\n    e = m.NotEnough()\n    raise e", &["3 f -> MONEY raised"]),
        (
            "def f() -> None:\n    try: ...\n    except (ValueError, m.NotEnough) as e: raise e",
            &["3 f -> MONEY raised"],
        ),
        ("def f(a: m.NotEnough) -> None: raise a", &["1 f -> MONEY", "1 f -> MONEY raised"]),
        ("def f(a: int) -> None: raise m.NotEnough(a.b)", &["1 f -> MONEY raised"]),
        // 알 수 없으면 알 수 없다고 적는다.
        ("def f(a: Money) -> None: raise a.b", &["1 f -> MONEY", "1 f -> not written raised"]),
        ("def f(a: t.Iterator[m.NotEnough]) -> None: raise next(a)", &["1 f -> MONEY", "1 f -> not written raised"]),
        ("def f() -> None: raise Money.Gone()", &["1 f -> not written raised"]),
        // 클래스의 본문은 함수가 실행되는 동안 실행된다.
        ("def f() -> None:\n    class A: raise m.NotEnough", &["2 f -> MONEY raised"]),
        (
            "def f() -> None:\n    Money = g()\n    raise Money.Missing\ndef g() -> Money: ...",
            &["3 f -> not written raised", "4 g -> MONEY"],
        ),
        // `Any`로 받은 것을 내면, 무엇을 내는지 적지 않은 것이다.
        ("def _g() -> t.Any: ...\ndef f() -> None: raise _g()", &["2 f -> not written raised"]),
        ("def f(a: int) -> None: raise a", &[]),
        // 예외의 클래스를 부르면, 알 수 없는 인자를 넘겨도 그 예외다.
        ("def f(a: Money) -> None: raise ValueError(a.b)", &["1 f -> MONEY"]),
        // `@overload`가 따로 있어도, 예외는 구현이 낸다.
        ("@t.overload\ndef f(a: int) -> int: ...\ndef f(a): raise m.NotEnough", &["3 f -> MONEY raised"]),
        ("def f() -> None: raise ValueError('x')", &[]),
        ("def f() -> None:\n    try: ...\n    except E as e: raise", &[]),
        ("def f() -> None:\n    def g() -> None: raise m.NotEnough", &[]),
        ("def _f() -> None: raise m.NotEnough", &[]),
        ("raise m.NotEnough", &[]),
    ]);
}

#[test]
fn a_name_brought_in_with_all_others_hides_the_one_of_the_language() {
    let money = "class ConnectionError(Exception): ...\ndef len(a: int): return ConnectionError()\n";
    let code = "from app.order.money import *\ndef f() -> None: raise ConnectionError\ndef g(): return len(1)\ndef h(): return str(1)\n";
    let list = found(&[(MONEY, money), (PAY, code)]);
    assert_eq!(exposed_by(&list, PAY), [format!("2 f -> {MONEY} raised"), format!("3 g -> {MONEY}")]);
    // 라이브러리의 이름은 모두 알 수 없으므로, 내장된 이름이면 내장된 것으로 본다.
    let list = found(&[(PAY, "from tkinter import *\ndef f(): return len([1])\n")]);
    assert_eq!(exposed_by(&list, PAY), Vec::<String>::new());
}

#[test]
fn a_class_inside_another_is_hidden_by_its_own_name() {
    let money = "__all__ = ['Money']\nclass Money:\n    class Gone(Exception): ...\n    class _Lost(Exception): ...\n";
    let code =
        "from app.order.money import Money\ndef f() -> None: raise Money.Gone()\ndef g(): return Money._Lost()\n";
    let list = found(&[(MONEY, money), (PAY, code)]);
    assert_eq!(exposed_by(&list, PAY), [format!("2 f -> {MONEY} raised"), format!("3 g -> {MONEY} (hidden)")]);
}

#[test]
fn a_type_of_a_file_left_out_of_version_control_is_known_by_its_file() {
    let code = "from made.api import Lost\ndef f() -> Lost: raise Lost\n";
    let list = found(&[(".gitignore", "made/"), ("made/api.py", "class Lost(Exception): ..."), (PAY, code)]);
    assert_eq!(exposed_by(&list, PAY), ["2 f -> made/api.py", "2 f -> made/api.py raised"]);
}

#[test]
fn a_type_of_a_library_is_written_like_its_use() {
    let code = "import json\ndef f(a: str) -> None: raise json.JSONDecodeError(a.b)";
    let expected = ["1 f -> library json raised", "1 f -> library json.JSONDecodeError raised"];
    assert_eq!(exposed_by(&found(&[(PAY, code)]), PAY), expected.map(|one| one.replacen('1', "2", 1)));
    let code = "import datetime as dt\nfrom os import PathLike\ndef f(a: dt.datetime, b: PathLike[str]) -> None: ...\n";
    let list = found(&[(PAY, code)]);
    let expected = ["library datetime", "library datetime.datetime", "library os", "library os.PathLike"]
        .map(|one| format!("3 f -> {one}"));
    assert_eq!(exposed_by(&list, PAY), expected);
}

#[test]
fn showing_a_type_does_not_change_what_is_used() {
    let code =
        "from app.order.money import Money\n_A = list['Money']\ndef f() -> _A: ...\nclass B(list['Money']): ...\n";
    let list = found(&[(MONEY, "class Money: ...\n"), (PAY, code)]);
    assert_eq!(used_by(&list, PAY), [format!("1 {MONEY} Money")]);
}
