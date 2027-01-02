//! 정의한 것을 밖에서 부르는 이름을 찾는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::check;

#[test]
fn a_hidden_name_with_another_name_is_seen_by_it() {
    check(&[
        ("def _a() -> Money: ...\nb = _a", &["1 b -> MADE"]),
        ("def _a(): return Money()\nb = _a", &["1 b -> MADE"]),
        ("class _A: ...\nB = _A\ndef c(): return B()", &["3 c -> PAY"]),
        ("class _A: ...\nB = _A\ndef c() -> _A: ...", &["3 c -> PAY"]),
        ("class _A: ...\nclass B(_A): ...\ndef c(): return _A()", &["3 c -> PAY (hidden)"]),
        ("class A:\n    def _b(self) -> Money: ...\n    c = _b", &["2 A.c -> MADE"]),
        ("class A:\n    b = Money()\nclass B(A): ...", &["2 A -> MADE", "3 B -> PAY"]),
        (
            "def _a(b: t.Any) -> Money: ...\nclass A:\n    __repr__ = _a\n    __add__ = _a",
            &["1 A.__add__ -> MADE", "1 A.__add__ -> untyped"],
        ),
        // 숨긴 클래스에서 물려받은 것은, 다른 메서드를 거쳐도 물려받은 쪽의 것이다.
        (
            "class _A:\n    class B: ...\n    def _c(self): return self.B()\nclass D(_A):\n    def e(self): return self.B()\n    def f(self): return self._c()",
            &["5 D.e -> PAY", "6 D.f -> PAY"],
        ),
    ]);
}

#[test]
fn names_that_importing_the_module_does_not_give_are_not_seen() {
    check(&[
        ("if __name__ == '__main__':\n    a = Money()", &[]),
        ("if '__main__' == __name__ and m.COUNT:\n    a = Money()", &[]),
        ("if __name__ == '__main__':\n    def a(): return Money()", &[]),
        ("if __name__ == '__main__':\n    class A:\n        b = Money()", &[]),
        ("if __name__ == '__main__':\n    a = 1\nelse:\n    b = Money()", &["4 b -> MADE"]),
        ("a = 1\nif __name__ == '__main__':\n    a = Money()", &[]),
        ("a = Money()\nif __name__ == '__main__':\n    a = 1", &["1 a -> MADE"]),
        ("if __name__ == '__main__': ...\nelse:\n    def a(): return Money()", &["3 a -> MADE"]),
        ("if __name__ == '__main__' or m.COUNT:\n    a = Money()", &["2 a -> MADE"]),
        ("if __name__ == 'app':\n    a = Money()", &["2 a -> MADE"]),
        ("if __name__ == '__main__':\n    a = 1\na = Money()", &["3 a -> MADE"]),
        ("if __name__ != '__main__':\n    a = Money()", &["2 a -> MADE"]),
        ("a = Money()\ndel a", &[]),
        ("a = Money()\ndel a\na = Money()", &["1 a -> MADE", "3 a -> MADE"]),
        ("class A:\n    b = Money()\n    del b", &[]),
    ]);
}
