//! 타입을 적지 않은 변수와 반환값이 드러내는 타입을, 코드에 적힌 값에서 알아내는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::{MADE, MADE_CODE, PAY, check, exposed, exposed_with_libraries};
use crate::actual_uses::python::tests::support::{exposed_by, found};

/// 값 하나에서 알아내야 하는 것.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Found {
    /// 프로젝트의 타입이 없는 것이 분명하다.
    Clear,
    Money,
    Own,
    Untyped,
    Unknown,
}

const VALUES: &[(&str, Found)] = &[
    ("1", Found::Clear),
    ("-1", Found::Clear),
    ("'text'", Found::Clear),
    ("b'text'", Found::Clear),
    ("f'{x}'", Found::Clear),
    ("True", Found::Clear),
    ("...", Found::Clear),
    ("x == 1", Found::Clear),
    ("not x", Found::Clear),
    ("1 + 2", Found::Clear),
    ("'%s' % x", Found::Clear),
    ("[1, 'a']", Found::Clear),
    ("{'a': 1}", Found::Clear),
    ("[1 for a in x]", Found::Clear),
    ("re.compile('a')", Found::Clear),
    ("re.compile('a').pattern", Found::Clear),
    ("re.compile('a').match('b')[0]", Found::Clear),
    ("re.I", Found::Clear),
    ("', '.join(['a'])", Found::Clear),
    ("', '.join(x)", Found::Clear),
    ("'-' * x", Found::Clear),
    ("'a' / x", Found::Unknown),
    ("__file__", Found::Clear),
    ("m.__name__", Found::Clear),
    ("Path(__file__).parent / 'a'", Found::Clear),
    ("int('1')", Found::Clear),
    ("int", Found::Clear),
    ("m.count()", Found::Clear),
    ("m.COUNT", Found::Clear),
    ("Money.rate", Found::Clear),
    ("ValueError(x)", Found::Clear),
    ("m.again(1)", Found::Clear),
    // 타입 변수를 쓰는 함수와 클래스에서는, 넘긴 것이 무엇이 나올지 정한다.
    ("m.same(1)", Found::Clear),
    ("m.same(Money())", Found::Unknown),
    ("m.first([1])", Found::Clear),
    ("m.first([Money()])", Found::Unknown),
    ("m.pick(1)", Found::Clear),
    ("m.pick(Money())", Found::Unknown),
    ("m.pick(dict[str, Money])", Found::Unknown),
    ("m.Box(1)", Found::Money),
    ("m.Box(A())", Found::Unknown),
    ("m.Slot(A())", Found::Unknown),
    ("m.load(Money)", Found::Unknown),
    ("m.Pair.same(Money())", Found::Unknown),
    ("m.priced({'a': Money()})", Found::Money),
    ("m.Box[int]", Found::Money),
    ("m.Box[int]()", Found::Money),
    ("m.either('1')", Found::Money),
    ("Money.new()", Found::Money),
    ("Money.quoted()", Found::Money),
    ("Money.made()", Found::Money),
    ("Money.root", Found::Money),
    // 라이브러리의 클래스를 부르면, 무엇을 넘겼는지 몰라도 그 클래스의 객체다.
    ("Path(x)", Found::Clear),
    ("Path(make())", Found::Unknown),
    ("Path(x.y, [Money()])", Found::Unknown),
    ("x.Path(1)", Found::Unknown),
    ("Money.Gone(x)", Found::Unknown),
    // 무엇이든 담는 객체에서 꺼낸 것은, 담은 코드를 보아야 안다.
    ("types.SimpleNamespace(a=1).a", Found::Unknown),
    ("[].a(1)", Found::Unknown),
    ("[].a(m.count())", Found::Unknown),
    ("[].a(m.count()).b", Found::Unknown),
    ("gone", Found::Unknown),
    // 모르는 것이 섞이면 나머지를 알아도 전체가 모르는 것이다.
    ("[gone, 1]", Found::Unknown),
    ("[m.PUT, 1]", Found::Unknown),
    ("[m.LOOP, 1]", Found::Unknown),
    ("[m.each(), 1]", Found::Unknown),
    ("[m.left(), 1]", Found::Unknown),
    ("Money()", Found::Money),
    ("m.Money()", Found::Money),
    ("Money", Found::Money),
    ("(y := Money())", Found::Money),
    ("[Money()]", Found::Money),
    ("(1, *[Money()])", Found::Money),
    ("{1: Money()}", Found::Money),
    ("{Money(): 1}", Found::Money),
    ("{**{1: Money()}}", Found::Money),
    ("[Money() for a in x]", Found::Money),
    ("{1: Money() for a in x}", Found::Money),
    ("{Money(): 1 for a in x}", Found::Money),
    ("{Money() for a in x}", Found::Money),
    ("(Money() for a in x)", Found::Money),
    ("None or Money()", Found::Money),
    ("Money() if x else None", Found::Money),
    ("None if x else Money()", Found::Money),
    ("make()", Found::Money),
    ("m.make()", Found::Money),
    ("m.chain()", Found::Money),
    ("m.LIMIT", Found::Money),
    ("m.TYPED", Found::Money),
    ("m.FINAL", Found::Money),
    ("m.Kind.CASH", Found::Money),
    ("m.Kind.CASH()", Found::Unknown),
    ("m.FILLED", Found::Money),
    ("m.ADDED", Found::Money),
    ("m.GROWN", Found::Clear),
    ("m.Cash()", Found::Money),
    ("m.Cash.rate", Found::Clear),
    ("m.ANY_CLASS()", Found::Unknown),
    ("m.maybe()", Found::Unknown),
    ("m.COUNT()", Found::Unknown),
    ("Money.limit", Found::Money),
    ("list[Money]", Found::Money),
    ("t.List[Money]", Found::Money),
    ("t.cast(Money, x)", Found::Money),
    ("t.cast('list[Money]', x)", Found::Money),
    ("t.assert_type(x, Money)", Found::Unknown),
    ("A()", Found::Own),
    ("m.anything()", Found::Untyped),
    ("x", Found::Unknown),
    ("x.y", Found::Unknown),
    ("x()", Found::Unknown),
    ("m.unclear(1)", Found::Unknown),
    ("m.make", Found::Unknown),
    ("Money() + 1", Found::Unknown),
    ("Money + 1", Found::Unknown),
    ("-Money()", Found::Unknown),
    ("[Money()][0]", Found::Unknown),
    ("list([Money()])", Found::Unknown),
    ("m.FILLED[Money]", Found::Unknown),
    ("Money.gone", Found::Unknown),
    ("Money().price", Found::Unknown),
    ("make().price()", Found::Unknown),
    ("sorted([Money()])", Found::Unknown),
    ("re.sub('a', x, 'b')", Found::Unknown),
    ("re.compile(pattern=Money())", Found::Unknown),
    ("[x]", Found::Unknown),
    ("x or Money()", Found::Unknown),
    ("lambda: 1", Found::Unknown),
];

/// `line`의 값이 드러내는 것. 아는 타입은 `name`의 이름으로, 모르는 것은 `unknown`의 이름으로 적는다.
fn told(line: u32, name: &str, unknown: &str, found: Found) -> Vec<String> {
    match found {
        Found::Clear => vec![],
        Found::Money => vec![format!("{line} {name} -> MADE")],
        Found::Own => vec![format!("{line} {name} -> PAY")],
        Found::Untyped => vec![format!("{line} {name} -> untyped")],
        Found::Unknown => vec![format!("{line} {unknown} -> not written")],
    }
}

#[test]
fn a_field_shows_the_type_of_its_value() {
    for &(value, found) in VALUES {
        let method = format!("class A:\n    def _b(self, x=1) -> None:\n        self.c = {value}");
        assert_eq!(exposed(&method), told(3, "A", "A.c", found), "{value}");
    }
}

#[test]
fn a_variable_shows_the_type_of_its_value() {
    for &(value, found) in VALUES.iter().filter(|(value, _)| !value.contains('x') && !value.contains(":=")) {
        // 다른 이름을 붙이기만 한 것은 쓰는 곳에서 본다.
        let is_name = ["Money", "m.make", "list[Money]", "t.List[Money]", "m.Box[int]"].contains(&value);
        let expected = if is_name { vec![] } else { told(2, "B", "B", found) };
        assert_eq!(exposed(&format!("class A: ...\nB = {value}")), expected, "{value}");
    }
}

#[test]
fn a_function_shows_the_type_of_what_it_returns() {
    for &(value, found) in VALUES {
        let code = format!("class A: ...\ndef f():\n    x = lambda: 1\n    return {value}");
        // 모르는 것이 있으면 함수의 줄에 적는다.
        let expected =
            if found == Found::Unknown { vec!["2 f -> not written".into()] } else { told(4, "f", "f", found) };
        assert_eq!(exposed(&code), expected, "{value}");
    }
}

#[test]
fn what_is_put_in_a_variable_is_read_together() {
    check(&[
        ("A = None", &["1 A -> not written"]),
        ("A = None\nA = Money()", &["2 A -> MADE"]),
        ("A = m.unclear(1)\nA = 1", &[]),
        ("if t.TYPE_CHECKING:\n    A = Money()", &["2 A -> MADE"]),
        ("A, B = 1, Money()", &["1 B -> MADE"]),
        ("A: t.Final = Money()", &["1 A -> MADE"]),
        ("A, B = re.split('a', 'b')", &[]),
        ("A, B = make()", &["1 A -> not written", "1 B -> not written"]),
        ("A = B = Money()", &["1 A -> MADE", "1 B -> MADE"]),
        ("[A, B] = 1, Money()", &["1 B -> MADE"]),
        ("A, *B = 1, Money()", &["1 A -> not written", "1 B -> not written"]),
        ("A, B = 1, *[Money()]", &["1 A -> not written", "1 B -> not written"]),
        ("def input(): return Money()\nA = input()", &["1 input -> MADE", "2 A -> MADE"]),
        // 함수가 인자의 속성에 담은 것은, 이름이 같은 모듈의 변수에 담은 것이 아니다.
        ("def _f(a: object) -> None: a._B = Money()\n_B = 1\nA = [_B]", &[]),
        // 비워 둔 컨테이너는, 나중에 넣은 것을 보아야 무엇을 담는지 안다.
        ("A = []", &["1 A -> not written"]),
        ("A = dict()", &["1 A -> not written"]),
        ("A = []\nA.append(Money())", &["2 A -> MADE"]),
        ("A = {}\nA['b'] = Money()", &["2 A -> MADE"]),
        ("A = {}\nA['b'] = Money", &["2 A -> MADE"]),
        ("A = [1]\nA += [Money()]", &["2 A -> MADE"]),
        ("A = {}\nA[Money()] = 1", &["2 A -> MADE"]),
        ("A = {}\nA.update(b=Money())", &["2 A -> MADE"]),
        ("A = dict()\nA['b'] = Money()", &["2 A -> MADE"]),
        ("A = dict.fromkeys([1])\nA['b'] = Money()", &["2 A -> MADE"]),
        ("import collections\nA = collections.deque()\nA.append(Money())", &["3 A -> MADE"]),
        ("A = [m.unclear(1)]\nA.append(Money())", &["1 A -> not written", "2 A -> MADE"]),
        ("A = []\nA.append(m.unclear(1))", &["1 A -> not written"]),
        // 컨테이너가 아니면 넣는 것이 아니라 일을 시키는 것이다.
        ("A = re.compile('a')\nA.add(Money())", &[]),
    ]);
}

#[test]
fn a_name_that_is_not_a_plain_variable_shows_nothing() {
    check(&[
        ("_A = Money()", &[]),
        ("__author__ = Money()", &[]),
        ("__all__ = ['B']\nA = Money()\nB = 1", &[]),
        ("A: int = 1\nA = m.unclear(1)", &[]),
        ("def A() -> None: ...\nif m.COUNT:\n    A = m.unclear(1)", &[]),
        ("try:\n    from app.order.made import count\nexcept ImportError:\n    count = None", &[]),
        ("for A in [Money()]: ...", &[]),
        ("with make() as A: ...", &[]),
        // 클래스, 함수, 모듈, 타입에 이름을 붙인 것은 그 이름을 쓰는 곳에서 본다.
        ("A = Money", &[]),
        ("A = make", &[]),
        ("A = m", &[]),
        ("A = Money | None", &[]),
        ("A = list[Money]", &[]),
        ("A = t.TypeVar('A', bound=Money)", &[]),
        ("A = t.NewType('A', Money)", &[]),
        ("A = t.cast(Money, 1)", &["1 A -> MADE"]),
    ]);
}

#[test]
fn what_a_function_returns_is_followed() {
    check(&[
        ("def f():\n    a = []\n    a.append(Money())\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = []\n    return a", &["1 f -> not written"]),
        ("def f():\n    if m.COUNT: return []\n    return [Money()]", &["3 f -> MADE"]),
        ("def f():\n    if m.COUNT: return Money()\n    return m.unclear(1)", &["1 f -> not written", "2 f -> MADE"]),
        ("def f():\n    for a in [1]: return a", &[]),
        ("def f():\n    for a in [Money()]: return a", &["1 f -> not written"]),
        ("def f():\n    with open('a') as a: return a", &[]),
        ("def f():\n    a, b = 1, Money()\n    return a", &[]),
        ("def f():\n    a: Money = m.unclear(1)\n    return a", &["3 f -> MADE"]),
        ("def f():\n    def a() -> None: ...\n    return a", &["1 f -> not written"]),
        ("def f():\n    a = Money()\n    b = a\n    a = b\n    return b", &["5 f -> MADE"]),
        ("def f():\n    a = 1\n    return [a for a in [Money()]]", &["1 f -> not written"]),
        ("def f(): return super", &[]),
        ("def f():\n    a = m.Status.PAID\n    return a", &[]),
        ("def f():\n    a = Money\n    return a()", &["3 f -> MADE"]),
        ("def f():\n    a = a\n    return a", &["1 f -> not written"]),
        ("def f():\n    if (a := Money()): return a", &["2 f -> MADE"]),
        ("def f():\n    from app.order.made import make as a\n    return a()", &["3 f -> MADE"]),
        ("def f(a: type): return a()", &["1 f -> not written"]),
        ("def f():\n    type A = list[Money]\n    return [A, 1]", &["1 f -> not written"]),
        ("def f():\n    a = [1]\n    _b = lambda a: a.append(Money())\n    return a", &[]),
        ("def f():\n    yield from [1]", &["1 f -> not written"]),
        ("async def f(): return await m.fetch()", &["1 f -> MADE"]),
        ("import threading\n_A = threading.local()\ndef f(): return _A.b", &["3 f -> not written"]),
        ("def f(): return globals()['a']", &["1 f -> not written"]),
        ("import importlib\ndef f(): return importlib.import_module('re')", &["2 f -> not written"]),
    ]);
}

#[test]
fn a_name_that_may_hold_something_else_is_not_known() {
    let others = [
        "class a: ...",
        "def a() -> None: ...",
        "for a in [Money()]: ...",
        "with make() as a: ...",
        "match b:\n        case a: ...",
        "global a",
    ];
    for other in others {
        let code = format!("def f(b: int):\n    a = 1\n    {other}\n    return a");
        assert_eq!(exposed(&code), ["1 f -> not written"], "{other}");
    }
}

#[test]
fn a_value_made_with_a_library_names_the_library() {
    for value in ["acme.make()", "acme.make(1).b[0]", "[acme.make()]", "m.count() or acme.make()", "acme.make"] {
        let shown = exposed_with_libraries(&format!("import acme\nA = {value}"));
        assert_eq!(shown, ["2 A -> library value acme", "2 A -> library value acme.make"], "{value}");
    }
    // 적힌 타입이면 그 라이브러리의 타입이 분명하다.
    let shown = exposed_with_libraries("import acme\ndef _f() -> acme.Pay: ...\nA = _f()");
    assert_eq!(shown, ["3 A -> library acme", "3 A -> library acme.Pay"]);
}

#[test]
fn members_of_the_class_are_followed() {
    check(&[
        // 메서드를 부른 쪽은 그 객체를 이미 가지고 있다.
        ("class A:\n    def b(self): return self", &[]),
        ("class A:\n    def b(self): return self.__class__()", &[]),
        ("class A:\n    @classmethod\n    def b(cls): return cls()", &[]),
        ("class A:\n    def b(self): return [self]", &[]),
        ("class A:\n    def _b(self) -> t.Self: ...\n    def c(self): return self._b()", &[]),
        ("class _A:\n    def b(self): return self\nclass B(_A): ...", &[]),
        ("class A:\n    def b(self): return self + 1", &["2 A.b -> not written"]),
        ("class A:\n    def b(self): return self()", &["2 A.b -> not written"]),
        ("class A:\n    @staticmethod\n    def b(a: Money):\n        return a", &["3 A.b -> MADE", "4 A.b -> MADE"]),
        // 클래스의 이름으로 부르면 그 클래스의 객체가 나온다.
        ("class A(Money): ...\nB = A.new()", &["1 A -> MADE", "2 B -> PAY"]),
        ("class A(Money): ...\nB = A.made()", &["1 A -> MADE", "2 B -> PAY"]),
        (
            "class A:\n    @classmethod\n    def b(cls): return cls._c()\n    @classmethod\n    def _c(cls): return cls()\nB = A.b()",
            &["6 B -> PAY"],
        ),
        (
            "class A:\n    @classmethod\n    def b(cls): return Money.new()\nB = A.b()",
            &["3 A.b -> MADE", "4 B -> MADE"],
        ),
        ("class A(Money):\n    def b(self): return self.itself()", &["1 A -> MADE"]),
        ("class A(Money):\n    def b(self): return super().itself()", &["1 A -> MADE"]),
        // 메서드에서 다시 담은 필드는, 본문에서 담은 것만으로는 알 수 없다.
        (
            "_none = object()\nclass A:\n    _b = _none\n    def _c(self) -> None: self._b = Money()\n    def d(self): return self._b",
            &["5 A.d -> MADE"],
        ),
        (
            "class A:\n    def __init__(self) -> None: self._b = Money()\n    def c(self): return self._b",
            &["3 A.c -> MADE"],
        ),
        ("class A:\n    _b: Money\n    def c(self): return self._b", &["3 A.c -> MADE"]),
        // 타입을 적었으면 담은 것이 무엇이든 그 타입이다.
        (
            "class A:\n    def __init__(self) -> None:\n        self._b: int = 1\n        self._b = Money()\n    def c(self): return self._b",
            &[],
        ),
        (
            "class A:\n    def __init__(self) -> None:\n        self._b = re.compile('a')\n        self._b.add(Money())\n    def c(self): return self._b",
            &[],
        ),
        ("class A:\n    Money = Money()\n    def b(self): return self.Money", &["2 A -> MADE", "3 A.b -> MADE"]),
        ("class A:\n    _b = [1]\n    _b.append(Money())\n    def c(self): return self._b", &["4 A.c -> MADE"]),
        ("class A:\n    _b = re.compile('a')\n    _b.add(Money())\n    def c(self): return self._b", &[]),
        (
            "import functools\nclass A:\n    @functools.cached_property\n    def _b(self): return Money()\n    def c(self): return self._b",
            &["5 A.c -> MADE"],
        ),
        (
            "import enum\nclass A(enum.Enum):\n    B = 1\n    def _c(self) -> int: ...\n    def d(self): return self._c()",
            &[],
        ),
        (
            "class A:\n    @property\n    def _b(self): return Money()\n    def c(self): return self._b",
            &["4 A.c -> MADE"],
        ),
        ("class A:\n    def _b(self): return Money()\n    def c(self): return self._b()", &["3 A.c -> MADE"]),
        ("class A:\n    def _b(self): return Money()\n    def c(self): return self._b", &["3 A.c -> not written"]),
        ("class A(Money):\n    def b(self): return self.limit", &["1 A -> MADE", "2 A.b -> MADE"]),
        ("class A(Money):\n    def b(self): return self.rate", &["1 A -> MADE"]),
        ("class A(Money):\n    def b(self): return self.__class__.limit", &["1 A -> MADE", "2 A.b -> MADE"]),
        ("class A:\n    def b(self): return self.gone", &["2 A.b -> not written"]),
        ("class A:\n    def b(self): return self.b.c", &["2 A.b -> not written"]),
        // `super()`는 상속한 클래스의 것이다.
        (
            "class _B:\n    def _c(self) -> Money: ...\nclass A(_B):\n    def _c(self) -> int: ...\n    def d(self): return super()._c()",
            &["5 A.d -> MADE"],
        ),
        ("class A:\n    def b(self): return super().b()", &["2 A.b -> not written"]),
        ("class A(Money):\n    def b(self): return super(A, self).itself()", &["1 A -> MADE", "2 A.b -> not written"]),
        ("class A(Money):\n    def b(self): return make().itself()", &["1 A -> MADE", "2 A.b -> not written"]),
        // 서로를 가리키는 이름이 있어도, 먼저 본 것에 따라 달라지지 않는다.
        (
            "class A(_M.N):\n    class B: ...\n    def c(self): return self.limit\nclass _M:\n    N = A.B\n    N = Money\nD = _M.N()",
            &["1 A -> PAY (hidden)", "3 A.c -> MADE", "7 D -> MADE", "7 D -> PAY"],
        ),
        // 서로 부르거나 담아도 멈춘다.
        (
            "class A:\n    def b(self): return self.c()\n    def c(self): return self.b()",
            &["2 A.b -> not written", "3 A.c -> not written"],
        ),
    ]);
}

#[test]
fn a_type_with_another_name_is_followed_from_a_value() {
    let alias = ("app/order/costs.py", "from app.order.made import Money\nCosts = dict[str, Money]\n");
    let pay = (PAY, "from app.order.costs import Costs\ndef _costs() -> Costs: ...\ndef f(): return _costs()\n");
    let list = found(&[(MADE, MADE_CODE), alias, pay, ("requirements.txt", "acme\n")]);
    assert_eq!(exposed_by(&list, PAY), ["3 f -> app/order/costs.py"]);
    assert_eq!(exposed_by(&list, "app/order/costs.py"), ["2 Costs -> app/order/made.py"]);
}
