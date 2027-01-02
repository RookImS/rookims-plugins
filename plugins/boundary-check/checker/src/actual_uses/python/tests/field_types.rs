//! 타입을 적지 않은 필드가 드러내는 타입을, 거기에 담은 값에서 알아내는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::{check, exposed};

#[test]
fn what_is_put_in_a_field_is_read_together() {
    check(&[
        ("class A:\n    b = Money()", &["2 A -> MADE"]),
        ("class A:\n    b = None\n    def c(self) -> None: self.b = Money()", &["3 A -> MADE"]),
        ("class A:\n    b: t.ClassVar = Money()", &["2 A -> MADE"]),
        ("class A:\n    b: t.Final\n    def __init__(self) -> None: self.b = Money()", &["3 A -> MADE"]),
        ("class A:\n    def b(self) -> None: self.c: t.Final = Money()", &["2 A -> MADE"]),
        ("class A:\n    def c(self) -> None: self.b = None", &["2 A.b -> not written"]),
        ("class A:\n    b = []", &["2 A.b -> not written"]),
        ("class A:\n    def _c(self, d=1) -> None:\n        self.b = d\n        self.b = 1", &[]),
        (
            "class A:\n    def _c(self, d=1) -> None:\n        self.b = None\n        self.b = d",
            &["3 A.b -> not written"],
        ),
        ("class A:\n    def b(self) -> None: self.c, self.d = 1, Money()", &["2 A -> MADE"]),
        ("class A:\n    b, c = 1, Money()", &["2 A -> MADE"]),
        ("class A:\n    b, c = make()", &["2 A.b -> not written", "2 A.c -> not written"]),
        ("class A:\n    def b(self) -> None:\n        with make() as self.c: ...", &["3 A.c -> not written"]),
        ("class A:\n    b = {}\n    def c(self) -> None: self.b['d'] = Money()", &["3 A -> MADE"]),
        ("class A:\n    b = re.compile('a')\n    def c(self) -> None: self.b.add(Money())", &[]),
        ("class A:\n    b = re.compile('a')\n    b.add(Money())", &[]),
        ("class A:\n    def b(self, c: int) -> None: c.d = Money()", &[]),
        ("class A:\n    def __new__(cls): cls.b = cls()", &[]),
        ("class A:\n    class B:\n        def c(self) -> None: self.d = Money()", &["3 A.B -> MADE"]),
        // 안쪽에 정의한 함수에서 담은 것도 본다.
        ("class A:\n    def b(self) -> None:\n        def c() -> None: self.d = Money()", &["3 A -> MADE"]),
        ("class A:\n    def b(self) -> None:\n        def c(self: t.Any) -> None: self.d = Money()", &[]),
        (
            "class A:\n    def b(self) -> None:\n        e = Money()\n        def c() -> None: self.d = e",
            &["4 A -> MADE"],
        ),
        (
            "class A:\n    def b(self) -> None:\n        e = Money()\n        def c(e=1) -> None: self.d = e",
            &["4 A.d -> not written"],
        ),
        (
            "class A:\n    def b(self) -> None:\n        e = Money()\n        def c(e=1) -> None:\n            def f() -> None: self.g = e",
            &["5 A.g -> not written"],
        ),
        ("class A:\n    @staticmethod\n    def b(c: int) -> None: c.d = Money()", &[]),
        // 클래스의 본문에서 이름에 담는 값을 보는 동안, 그 이름은 아직 바깥의 것이다.
        ("class A:\n    m = [m.Money()]", &["2 A -> MADE"]),
        ("class A:\n    Money = Money()", &["2 A -> MADE"]),
        ("class A:\n    b = Money()\n    c = b", &["2 A -> MADE", "3 A -> MADE"]),
        (
            "class A:\n    def _c(self, d=1) -> None:\n        self.b = [d]\n        self.b.append(Money())",
            &["3 A.b -> not written", "4 A -> MADE"],
        ),
    ]);
}

#[test]
fn an_argument_kept_in_a_field_is_shown_by_the_signature() {
    check(&[
        ("class A:\n    def __init__(self, b: Money) -> None: self.b = b", &["2 A.__init__ -> MADE"]),
        ("class A:\n    def __init__(self, b) -> None: self.b = b", &["2 A.__init__ -> not written"]),
        ("class A:\n    def _c(self, b: Money) -> None: self.b = b", &["2 A -> MADE"]),
        (
            "class A:\n    def __init__(self, b: list[Money]) -> None:\n        b.append(make())\n        self.b = b",
            &["2 A.__init__ -> MADE"],
        ),
        (
            "class A:\n    def c(self, b: Money) -> None:\n        def d(b=1) -> None: self.b = b",
            &["2 A.c -> MADE", "3 A.b -> not written"],
        ),
        (
            "class A:\n    def c(self, b: Money) -> None:\n        b = make()\n        self.b = b",
            &["2 A.c -> MADE", "4 A -> MADE"],
        ),
    ]);
}

#[test]
fn a_field_that_has_a_type_is_not_read() {
    let unclear = "def _c(self, d=1) -> None: self.b = d";
    check(&[
        (&format!("class A:\n    b: int\n    {unclear}"), &[]),
        (&format!("class A:\n    {unclear}\n    def _e(self) -> None: self.b: int = 1"), &[]),
        (&format!("class A:\n    {unclear}\n    @property\n    def b(self) -> int: ..."), &[]),
        (&format!("class A:\n    {unclear}\n    class b: ..."), &[]),
        // 상속한 클래스가 적은 타입이면 그쪽에서 본다.
        ("class A(Money):\n    def _c(self, d=1) -> None: self.limit = d", &["1 A -> MADE"]),
        ("class A(Money):\n    def _c(self, d=1) -> None: self.rate = d", &["1 A -> MADE", "2 A.rate -> not written"]),
    ]);
}

#[test]
fn members_of_an_enumeration_of_text_or_numbers_show_nothing() {
    let members = "    b = m.Kind.CASH\n    c = m.unclear(1)";
    for bases in ["enum.StrEnum", "enum.IntEnum", "enum.Flag", "str, enum.Enum", "int, enum.Enum", "_Text"] {
        let code = format!("import enum\nclass _Text(enum.StrEnum): ...\nclass A({bases}):\n{members}");
        assert_eq!(exposed(&code), Vec::<String>::new(), "{bases}");
    }
    // 그 밖의 열거형에서는 담은 것을 `value`로 꺼낼 수 있다.
    let code = format!("import enum\n\nclass A(enum.Enum):\n{members}");
    assert_eq!(exposed(&code), ["4 A -> MADE", "5 A.c -> not written"]);
}

#[test]
fn a_field_that_is_not_seen_from_outside_shows_nothing() {
    check(&[
        ("class _A:\n    b = Money()", &[]),
        ("class A:\n    _b = Money()", &[]),
        ("class A:\n    __slots__ = [m.unclear(1)]", &[]),
        ("class _A:\n    b = Money()\nclass B(_A): ...", &["2 B -> MADE"]),
        ("def f() -> None:\n    class A:\n        b = Money()", &[]),
    ]);
}

#[test]
fn a_class_made_for_a_framework_is_not_read() {
    let fields = "    b = Money()\n    class Meta:\n        c = Money()";
    for base in ["acme.base.Model", "acme.base.Model[int]", "acme.base.make(1)", "Base", "_base()", "m.Framework"] {
        let code = format!(
            "import acme.base\nBase = acme.base.make()\ndef _base(): return acme.base.Model\nclass A({base}):\n{fields}"
        );
        let found: Vec<String> = exposed(&code).into_iter().filter(|one| !one.starts_with('4')).collect();
        assert_eq!(found, Vec::<String>::new(), "{base}");
    }
    for base in ["abc.ABC", "t.Generic[t.AnyStr]", "dict", "Exception", "_Loop"] {
        let code = format!("import abc\nclass _Loop(Exception): ...\nclass A({base}):\n{fields}");
        assert_eq!(exposed(&code), ["4 A -> MADE", "6 A.Meta -> MADE"], "{base}");
    }
}
