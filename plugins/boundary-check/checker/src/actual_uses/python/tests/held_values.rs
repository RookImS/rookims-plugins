//! 이름 하나에 담거나 넣은 것을 모두 보고, 거기에 담긴 것을 알아내는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::{check, exposed};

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
        ("A = []\nA.append([])", &["1 A -> not written"]),
        // 컨테이너가 아니면 넣는 것이 아니라 일을 시키는 것이다.
        ("A = re.compile('a')\nA.add(Money())", &[]),
        // 넣거나 더하기만 하면, 이름을 정의한 곳은 따로 있다.
        ("class A(_B):\n    def b(self) -> None: self.c.append(Money())", &[]),
        (
            "class A(_B):\n    def b(self) -> None:\n        self.c += Money()\n        self.d = Money()",
            &["4 A -> MADE"],
        ),
        ("def _f() -> None: A.append(Money())", &[]),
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
fn a_name_that_may_hold_something_else_is_not_known() {
    let others = [
        "class a: ...",
        "def a() -> None: ...",
        "for a in [Money()]: ...",
        "with make() as a: ...",
        "match b:\n        case a: ...",
        "def c() -> None:\n        nonlocal a\n        a = Money()",
        "def c() -> None:\n        def d() -> None:\n            nonlocal a\n            a = Money()",
    ];
    for other in others {
        let code = format!("def f(b: int):\n    a = 1\n    {other}\n    return a");
        assert_eq!(exposed(&code), ["1 f -> not written"], "{other}");
    }
}

#[test]
fn a_name_holds_what_was_last_put_in_it() {
    check(&[
        ("def f():\n    a = Money()\n    a = str(a)\n    return a", &[]),
        ("def f(a: t.Any):\n    a = str(a)\n    return a", &["1 f -> untyped"]),
        ("def f():\n    a = 1\n    a = Money()\n    return a", &["4 f -> MADE"]),
        // 조건에 따라 담은 것은 앞의 것을 지우지 않는다.
        ("def f():\n    a = Money()\n    if m.COUNT:\n        a = 1\n    return a", &["5 f -> MADE"]),
        ("def f():\n    a = Money()\n    if m.COUNT:\n        a = 1\n        return a", &[]),
        ("def f():\n    a = Money()\n    try: a = 1\n    except ValueError: return a", &["4 f -> MADE"]),
        ("def f():\n    a = Money()\n    with open('a') as a: ...\n    return a", &[]),
        ("def f():\n    a = Money()\n    with open('a') as a: return a", &[]),
        ("def f():\n    a = Money()\n    try: ...\n    except ValueError as a: return a", &[]),
        ("def f():\n    a = Money()\n    for a in [1]: return a", &[]),
        ("def f():\n    a = Money()\n    for a in [1]: ...\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = Money()\n    while (a := 1): ...\n    return a", &["4 f -> MADE"]),
        // 반복문의 안에서는, 뒤에 담은 것이 다음 차례에 나온다.
        ("def f():\n    a = None\n    for _b in [1]:\n        if a: return a\n        a = Money()", &["4 f -> MADE"]),
        (
            "def f():\n    a = None\n    while m.COUNT:\n        for _b in [1]: return a\n        a = Money()",
            &["4 f -> MADE"],
        ),
        ("def f():\n    for _b in [1]:\n        a = 1\n        if a: return a\n        a = Money()", &[]),
        // 다시 담기 전에 읽은 것은 그대로다.
        ("def f():\n    a = 1\n    b = [a]\n    a = Money()\n    return b", &[]),
        (
            "class A:\n    def _b(self, c=1) -> None:\n        d = Money()\n        self.e = d\n        d = c",
            &["4 A -> MADE"],
        ),
        // 안쪽 함수에 이름이 같은 변수가 있으면, 바깥의 것에 담는 것이 아니다.
        ("def f():\n    a = 1\n    def b() -> None:\n        a = Money()\n    return a", &[]),
        // 안쪽 함수에 적은 값은 언제 읽는지 알 수 없다.
        (
            "class A:\n    def b(self) -> None:\n        e = 1\n        def c() -> None: self.d = e\n        e = Money()",
            &["4 A -> MADE"],
        ),
        // 타입을 적었으면 모르는 것을 담아도 그 타입이다.
        ("def f():\n    a: Money = make()\n    a = m.unclear(1)\n    return a", &["4 f -> MADE"]),
        // 첫 인자에 다른 것을 다시 담으면 자기 객체가 아니다.
        (
            "class A:\n    @classmethod\n    def b(cls):\n        cls = Money\n        return cls()",
            &["3 A.b -> not written"],
        ),
    ]);
}

#[test]
fn what_a_function_puts_in_a_variable_of_the_module_is_read_together() {
    check(&[
        ("a = ''\ndef _f() -> None:\n    global a\n    a = Money()", &["4 a -> MADE"]),
        ("_a = ''\ndef _f() -> None:\n    global _a\n    _a = Money()\ndef g(): return _a", &["5 g -> MADE"]),
        ("def _f() -> None:\n    global a\n    a = Money()", &["3 a -> MADE"]),
        ("def f(b: int):\n    a = 1\n    global a\n    return a", &[]),
        ("class _B:\n    def c(self) -> None:\n        global a\n        a = Money()", &["4 a -> MADE"]),
        ("a = {}\ndef _f() -> None: a['b'] = Money()", &["2 a -> MADE"]),
        ("a = []\ndef _f() -> None:\n    def _g() -> None: a.append(Money())", &["3 a -> MADE"]),
        ("a = []\ndef f(b: Money) -> None: a.append(b)", &["2 f -> MADE"]),
        // 함수의 인자는, 모듈에 정의한 것과 이름이 같아도 그것이 아니다.
        ("def _b() -> None: ...\ndef _f(_b: Money) -> None:\n    global a\n    a = _b", &["4 a -> MADE"]),
        ("def _b() -> None: ...\nclass A:\n    def _c(self, _b: Money) -> None: self.d = _b", &["3 A -> MADE"]),
        // 이름이 같은 지역 변수에 담은 것은 모듈의 것이 아니다.
        ("a = 1\ndef _f() -> None:\n    a = []\n    a.append(Money())", &[]),
        ("a = 1\ndef _f() -> None:\n    a = []\n    def _g() -> None: a.append(Money())", &[]),
    ]);
}

#[test]
fn an_empty_container_kept_in_a_name_is_known_by_what_is_put_in_it() {
    check(&[
        // 이름에 담지 않은 빈 컨테이너는 정말 비어 있다.
        ("def f(): return {'a': [], 'b': 1}", &[]),
        ("def f():\n    a = {'b': [], 'c': 1}\n    return a", &["1 f -> not written"]),
        ("def f():\n    a = {'b': [], 'c': 1}\n    a['b'].append(Money())\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = {}\n    a.setdefault('b', []).append(Money())\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = {'b': {}}\n    a['b']['c'] = Money()\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = {'b': {}}\n    a.get('b').update(c=Money())\n    return a", &["4 f -> MADE"]),
        (
            "import collections\ndef f():\n    a = collections.defaultdict(list)\n    a[1].append(Money())\n    return a",
            &["5 f -> MADE"],
        ),
        ("import collections\nA = collections.defaultdict(list)", &["2 A -> not written"]),
        ("import collections\nA = collections.defaultdict(int)", &[]),
        ("import collections\nA = collections.deque(maxlen=3)", &["2 A -> not written"]),
        ("import collections\nA = collections.deque([1], maxlen=3)", &[]),
        ("A = {'b': []}", &["1 A -> not written"]),
        ("class A:\n    b = {'c': [], 'd': 1}", &["2 A.b -> not written"]),
        // 빈 것만 담은 이름을 다시 다루어도 무엇이 들었는지 알 수 없다.
        ("_a = []\ndef f(): return sorted(_a, key=id)", &["2 f -> not written"]),
        ("_a = []\ndef f(): return _a or 0", &["2 f -> not written"]),
        ("_a = []\ndef f(): return {'a': _a, 'b': 1}", &["2 f -> not written"]),
        (
            "_a = {}\ndef _f() -> None: _a['b'] = Money()\ndef g(): return sorted(_a.values(), key=id)",
            &["3 g -> not written"],
        ),
        ("def f(): return sorted([])", &[]),
        ("def f():\n    a = []\n    a.append([])\n    return {'b': a, 'c': 1}", &["1 f -> not written"]),
        ("def f():\n    a = []\n    a.append({'b': [], 'c': 1})\n    return a", &["1 f -> not written"]),
        ("A = []\nA.append({'b': [], 'c': 1})", &["1 A -> not written"]),
        (
            "class A:\n    def _b(self) -> None:\n        c = []\n        c.append(Money())\n        self.d = c",
            &["5 A -> MADE"],
        ),
        ("def f():\n    a = []\n    a += [Money()]\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = {1}\n    a.add(Money())\n    return a", &["4 f -> MADE"]),
        // 꺼낸 것이 아니라 새로 만든 것에 넣으면, 담아 둔 것에는 들지 않는다.
        ("def f():\n    a = [1]\n    a.copy().append(Money())\n    return a", &[]),
        ("A = {'b': {}, 'c': 1}", &["1 A -> not written"]),
        ("A = {'b': dict(), 'c': 1}", &["1 A -> not written"]),
        ("A = dict.fromkeys(['b'], [])", &["1 A -> not written"]),
        ("A = [[]] * 3", &["1 A -> not written"]),
        // 둘 가운데 하나이면, 한쪽이 무엇을 담는지 알면 다른 쪽도 안다.
        ("def f(a: list[int]):\n    b = a or []\n    return b", &[]),
        ("def f(a: list[int]):\n    b = a if a else []\n    return b", &[]),
        ("def f(a: list[int]):\n    b = a or []\n    b.append(Money())\n    return b", &["4 f -> MADE"]),
        ("def f(a: list[int]):\n    b = a if a else []\n    b.append(Money())\n    return b", &["4 f -> MADE"]),
        ("def f(a: int):\n    b = [] if a else {}\n    return b", &["1 f -> not written"]),
        ("def f(a: int):\n    b = [] if a else None\n    b.append(Money())\n    return b", &["4 f -> MADE"]),
        ("def f(a: list[int] | None = None):\n    if a is None: a = []\n    return a", &[]),
        ("def f(a: int):\n    b = []\n    if a: b = [Money()]\n    return b", &["4 f -> MADE"]),
        ("def f(a: int):\n    b = []\n    if a: b = {}\n    return [b, 1]", &["1 f -> not written"]),
        // 함께 담은 컨테이너도 서로 무엇을 담는지 알려 준다. 컨테이너가 아닌 것은 알려 주지 않는다.
        ("A = {'b': [], 'c': ['d']}", &[]),
        ("A = [[], [1]]", &[]),
        ("A = [[], 1]", &["1 A -> not written"]),
        ("A = [[], [[]]]", &["1 A -> not written"]),
    ]);
}

#[test]
fn an_object_of_a_library_that_is_filled_later_is_like_an_empty_container() {
    let queue = "import contextvars, queue, weakref\n";
    let check = |rest: &str, expected: &[&str]| assert_eq!(exposed(&format!("{queue}{rest}")), expected, "{rest}");
    check("A = queue.Queue(3)", &["2 A -> not written"]);
    check("_a = queue.Queue()\ndef _f() -> None: _a.put(Money())\ndef g(): return _a.get()", &["4 g -> not written"]);
    check("def f(): return queue.Queue()", &[]);
    check("def f():\n    a = queue.Queue()\n    return a", &["2 f -> not written"]);
    check("def f():\n    a = {'b': queue.Queue(), 'c': 1}\n    return a", &["2 f -> not written"]);
    check("import collections\nA = collections.defaultdict(queue.Queue)", &["3 A -> not written"]);
    // 담을 것을 만들 때 넘겼으면 그것으로 안다.
    check("A = contextvars.ContextVar('a')", &["2 A -> not written"]);
    check("A = contextvars.ContextVar('a', default=None)", &["2 A -> not written"]);
    check("A = contextvars.ContextVar('a', default=1)", &[]);
    check("A = contextvars.ContextVar('a', default=Money())", &["2 A -> not written"]);
    check("A = weakref.WeakSet()", &["2 A -> not written"]);
    check("A = weakref.WeakSet([1])", &[]);
    check("A = weakref.WeakSet(m.unclear(1))", &["2 A -> not written"]);
}

#[test]
fn what_is_added_to_a_value_is_read_with_it() {
    check(&[
        ("def f():\n    a = 0\n    a += 1\n    return a", &[]),
        ("def f():\n    a = 0\n    a += Money()\n    return a", &["1 f -> not written"]),
        ("def f():\n    a = ('b',)\n    a += (Money(),)\n    return a", &["4 f -> MADE"]),
        // 문자열에는 무엇을 더해도 문자열이다.
        ("def f(b: int):\n    a = ''\n    a += m.unclear(b)\n    return a", &[]),
        ("def f():\n    a = ''\n    if m.COUNT: a = 0\n    a += m.unclear(1)\n    return a", &["1 f -> not written"]),
        ("def f(a: str):\n    a += m.unclear(1)\n    return a", &["1 f -> not written"]),
        ("def f():\n    a = [None] * 3\n    a[0] = Money()\n    return a", &["4 f -> MADE"]),
        ("def f():\n    a = 3 * [None]\n    a[0] = Money()\n    return a", &["4 f -> MADE"]),
        // 컨테이너인지 알 수 없는 것에 프로젝트의 타입을 넣으면, 무엇이 되었는지 알 수 없다.
        ("def f():\n    a = sorted([1])\n    a.append(Money())\n    return a", &["1 f -> not written"]),
        ("def f():\n    a = sorted([1])\n    a.append(2)\n    return a", &[]),
        ("def f():\n    a = Path('b')\n    a.add(Money())\n    return a", &["1 f -> not written"]),
        ("def f(b: int):\n    a = Path('b')\n    a.add(m.unclear(b))\n    return a", &[]),
        ("def f():\n    a = Path('b')\n    a.add(gone)\n    return a", &[]),
        // 프로젝트의 객체이면 넣는 것이 아니라 일을 시키는 것이다.
        ("def f(b: int):\n    a = Money()\n    a.add(m.unclear(b))\n    return a", &["4 f -> MADE"]),
        ("def f(b: int):\n    a = Money()\n    a += m.unclear(b)\n    return a", &["4 f -> MADE"]),
    ]);
}
