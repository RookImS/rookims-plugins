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
    ("re.compile([])", Found::Clear),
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
        ("def f(str: type): return str(1)", &["1 f -> not written"]),
        (
            "if m.COUNT:\n    _a = Money()\nelse:\n    def _a() -> int: ...\ndef b(): return _a()",
            &["5 b -> not written"],
        ),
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
fn a_class_made_by_a_call_is_a_type_of_its_file() {
    for maker in
        ["enum.Enum('A', 'B')", "collections.namedtuple('A', 'b')", "type('A', (), {})", "t.NamedTuple('A', [])"]
    {
        let code = format!("import collections, enum\nA = {maker}\ndef f(): return A(1)\ndef g(): return A.B");
        assert_eq!(exposed(&code), ["3 f -> PAY", "4 g -> not written"], "{maker}");
    }
    check(&[
        ("A = type(1)\ndef f(): return A(1)", &["2 f -> not written"]),
        (
            "import collections\n_A = collections.namedtuple('_A', 'b')\nif m.COUNT:\n    _A = Money()\ndef f(): return _A(1)",
            &["5 f -> not written"],
        ),
        // 만드는 데 넘긴 것을 몰라도 클래스다.
        ("import collections\nA = collections.namedtuple('A', [*gone])", &[]),
        ("import collections\nclass A:\n    B = collections.namedtuple('B', [*gone])", &[]),
    ]);
}

#[test]
fn a_value_made_with_a_library_names_the_library() {
    for value in ["acme.make()", "acme.make(1).b[0]", "[acme.make()]", "m.count() or acme.make()", "acme.make"] {
        let shown = exposed_with_libraries(&format!("import acme\nA = {value}"));
        assert_eq!(shown, ["2 A -> library value acme", "2 A -> library value acme.make"], "{value}");
    }
    // 클래스를 불렀으면 그 라이브러리의 타입이 분명하다. 거기에서 꺼낸 것은 다시 알 수 없다.
    for value in ["acme.Pay()", "[acme.Pay(1)]", "acme.Pay() if m.COUNT else None"] {
        let shown = exposed_with_libraries(&format!("import acme\nA = {value}"));
        assert_eq!(shown, ["2 A -> library acme", "2 A -> library acme.Pay"], "{value}");
    }
    let shown = exposed_with_libraries("import weakref\nA = weakref.WeakSet([1])");
    assert_eq!(shown, ["2 A -> library weakref", "2 A -> library weakref.WeakSet"]);
    let shown = exposed_with_libraries("import acme\nA = acme.Pay().total");
    assert_eq!(shown, ["2 A -> library value acme", "2 A -> library value acme.Pay"]);
    // 적힌 타입이면 그 라이브러리의 타입이 분명하다.
    let shown = exposed_with_libraries("import acme\ndef _f() -> acme.Pay: ...\nA = _f()");
    assert_eq!(shown, ["3 A -> library acme", "3 A -> library acme.Pay"]);
}

#[test]
fn a_type_with_another_name_is_followed_from_a_value() {
    let alias = ("app/order/costs.py", "from app.order.made import Money\nCosts = dict[str, Money]\n");
    let pay = (PAY, "from app.order.costs import Costs\ndef _costs() -> Costs: ...\ndef f(): return _costs()\n");
    let list = found(&[(MADE, MADE_CODE), alias, pay, ("requirements.txt", "acme\n")]);
    assert_eq!(exposed_by(&list, PAY), ["3 f -> app/order/costs.py"]);
    assert_eq!(exposed_by(&list, "app/order/costs.py"), ["2 Costs -> app/order/made.py"]);
}
