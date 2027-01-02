//! 클래스의 멤버를 따라가, 거기에서 나오는 것을 알아내는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::{check, exposed};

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
fn a_name_in_the_body_of_a_class_is_not_one_defined_later() {
    check(&[
        ("class A:\n    b = make()\n    def make(self) -> int: ...", &["2 A -> MADE"]),
        ("class A:\n    def make(self) -> int: ...\n    b = make(1)", &[]),
        ("class A:\n    b = str(1)\n    def str(self) -> Money: ...", &["3 A.str -> MADE"]),
        ("class A:\n    b = Money()\n    c = b\n    b = 1", &["2 A -> MADE", "3 A -> MADE"]),
        ("class A:\n    import json\n    b = json.loads('1')", &[]),
        // 바깥의 것과 이름이 같아도 마찬가지다.
        ("def total(a: object) -> int: ...\nclass A:\n    total = total\n    def b(self): return self.total()", &[]),
        ("class A:\n    Money = Money\ndef f(): return A.Money()", &["2 A -> MADE", "3 f -> MADE"]),
        ("_a = Money()\nclass A:\n    _a = None or _a\n    def b(self): return self._a", &["4 A.b -> MADE"]),
        (
            "class A:\n    def b(self) -> Money: ...\n    c = b\n    d = c\ndef f(): return A.d(1)",
            &["2 A.b -> MADE", "5 f -> MADE"],
        ),
        (
            "def total(a: object) -> Money: ...\nclass A:\n    @total\n    def total(self): return 1",
            &["1 total -> MADE", "4 A.total -> MADE"],
        ),
        // 메서드의 안에서는 클래스의 본문에서 정의한 이름이 보이지 않는다.
        ("class A:\n    def b(self, c: Money): return [c]\n    def c(self) -> int: ...", &["2 A.b -> MADE"]),
        ("class _A:\n    class Money(Money): ...\ndef f(): return _A.Money.made()", &["3 f -> PAY (hidden)"]),
    ]);
}

#[test]
fn an_object_kept_in_a_class_gives_what_its_get_method_gives() {
    let descriptor = "class _D:\n    def __get__(self, a: t.Any, b: t.Any = None) -> int: ...\n";
    let check = |rest: &str, expected: &[&str]| assert_eq!(exposed(&format!("{descriptor}{rest}")), expected, "{rest}");
    check("class A:\n    b = _D()", &[]);
    check("class A:\n    _b = _D()\n    def c(self): return self._b", &[]);
    check("class _E(_D): ...\nclass A:\n    b = _E()", &[]);
    check("class _e(_D): ...\nclass A:\n    _e = _e()\n    def b(self): return self._e", &[]);
    check(
        "class _E(_D):\n    def __get__(self, a: t.Any, b: t.Any = None) -> t.Self: ...\nclass A:\n    b = _E()",
        &["6 A -> PAY (hidden)"],
    );
    check(
        "class _E(_D):\n    def __get__(self, a: t.Any, b: t.Any = None) -> Money: ...\nclass A:\n    b = _E()",
        &["6 A -> MADE"],
    );
    check(
        "class _E(_D):\n    def __get__(self, a, b=None): return a.c\nclass A:\n    b = _E()",
        &["6 A.b -> not written"],
    );
    // 클래스의 본문이 아닌 곳에 담은 객체는 그대로 나온다.
    check("a = _D()", &["3 a -> PAY (hidden)"]);
    check("class A:\n    def __init__(self) -> None: self.b = _D()", &["4 A -> PAY (hidden)"]);
    // 라이브러리의 클래스를 상속한 것은 그 코드를 보아야 안다.
    check("class A:\n    b = m.Framework()", &["4 A.b -> not written"]);
}

#[test]
fn what_a_framework_makes_of_a_field_is_not_known() {
    check(&[
        (
            "import acme.base\nclass _A(acme.base.Model):\n    b = acme.base.make('c')\ndef d(e: _A): return e.b",
            &["4 d -> PAY (hidden)", "4 d -> not written"],
        ),
        (
            "import acme.base\nclass A(acme.base.Model):\n    b = acme.base.make('c')\n    def d(self): return self.b",
            &["4 A.d -> not written"],
        ),
        (
            "import acme.base\nclass A(acme.base.Model):\n    b = Money()\n    def d(self): return self.b",
            &["4 A.d -> not written"],
        ),
        ("import acme.base\nclass A(acme.base.Model):\n    b = 'c'\n    def d(self): return self.b", &[]),
        ("import acme.base\nclass A(acme.base.Model):\n    b = dict(c=1)\n    def d(self): return self.b", &[]),
        // 메서드에서 담은 것은 프레임워크가 바꾸지 않는다.
        (
            "import acme.base\nclass A(acme.base.Model):\n    def _b(self) -> None: self.c = Money()\n    def d(self): return self.c",
            &["4 A.d -> MADE"],
        ),
    ]);
}
