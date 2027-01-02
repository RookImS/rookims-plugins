//! 데코레이터로 감싼 함수에서 부르는 쪽이 받는 것을 알아내는지(규칙 3.4절).

use crate::actual_uses::python::tests::made_types::{check, exposed};

#[test]
fn a_function_wrapped_by_the_project_gives_what_the_wrapper_decides() {
    check(&[
        ("def _a(b: t.Any) -> Money: ...\n@_a\ndef c(): return 1", &["3 c -> MADE"]),
        ("def _a(b: t.Any): ...\n@_a\ndef c(): return 1", &["3 c -> not written"]),
        ("def _a(b: t.Any) -> t.Any: ...\n@_a(1)\ndef _c(): return 1\nd = _c()", &["4 d -> not written"]),
        ("@Money\ndef a(): return 1", &["2 a -> MADE"]),
        // 적힌 타입은 그대로 믿는다.
        ("def _a(b: t.Any) -> Money: ...\n@_a\ndef c() -> int: ...", &[]),
        ("import functools\n@functools.cache\ndef a(): return 1", &[]),
        ("import functools\n_a = functools.lru_cache(maxsize=1)\n@_a\ndef b(): return 1", &[]),
        ("_a = m.unclear(1)\n@_a\ndef b(): return 1", &["3 b -> not written"]),
        ("_a = Money()\n@_a\ndef b(): return 1", &["3 b -> not written"]),
        ("_a = 1\n@_a\ndef b(): return 1", &["3 b -> not written"]),
        ("_a: object\n@_a\ndef b(): return 1", &["3 b -> not written"]),
        (
            "import functools\n_a = functools.cache(m.make)\n_a = Money()\n@_a\ndef b(): return 1",
            &["5 b -> not written"],
        ),
        // 서로를 감싸거나 불러도 멈춘다.
        ("_a = b()\n@_a\ndef b(): return c()\n@_a\ndef c(): return b()", &["3 b -> not written", "5 c -> not written"]),
        ("def _a_property(b): ...\nclass A:\n    @_a_property\n    def c(self): return 1", &[]),
        (
            "class A:\n    @property\n    def b(self): return 1\n    @b.setter\n    def b(self, c: int): self._c = c",
            &[],
        ),
        // 함수에 다시 담은 것도 본다. 모르는 것이면, 함수에 적힌 타입이 있으므로 알리지 않는다.
        ("def a() -> int: ...\na = Money()", &["2 a -> MADE"]),
        ("def a() -> int: ...\na = m.unclear(a)", &[]),
    ]);
}

#[test]
fn a_wrapper_that_writes_a_type_variable_gives_what_the_function_gives() {
    let start = "import collections.abc as c\nT = t.TypeVar('T')\nF = t.TypeVar('F', bound=c.Callable[..., t.Any])\nclass _W: ...\n";
    let check = |rest: &str, expected: &[&str]| assert_eq!(exposed(&format!("{start}{rest}")), expected, "{rest}");
    // `_a`를 데코레이터로 쓰면 1을 돌려주던 함수에서 나오는 것.
    let wrapped = |definition: &str, decorator: &str, expected: &[&str]| {
        check(&format!("{definition}\n@{decorator}\ndef f(): return 1"), expected);
    };
    let kept: [(&str, &str); 9] = [
        ("def _a(b: F) -> F: ...", "_a"),
        ("def _a(b: c.Callable[..., T]) -> c.Callable[..., T]: ...", "_a"),
        ("def _a[**P, R](b: c.Callable[P, R]) -> c.Callable[P, R]: ...", "_a"),
        ("def _a(b: int) -> c.Callable[[F], F]: ...", "_a(1)"),
        // 타입을 문자열로 적어도 같다.
        ("def _a(b: c.Callable[..., T]) -> 'c.Callable[..., T]': ...", "_a"),
        ("def _a(b: int) -> 'c.Callable[[F], F]': ...", "_a(1)"),
        ("def _a(b: int) -> c.Callable[[F], 'c.Callable[..., T]']: ...", "_a(1)"),
        ("class _B:\n    def __call__(self, b: F) -> F: ...", "_B()"),
        ("class _B:\n    def __call__(self, b: F) -> F: ...\ndef _a(b: int) -> _B: ...", "_a(1)"),
    ];
    for (definition, decorator) in kept {
        wrapped(definition, decorator, &[]);
        check(
            &format!("{definition}\n@{decorator}\ndef _f(): return Money()\ng = _f()"),
            &[&format!("{} g -> MADE", definition.lines().count() + 7)],
        );
    }
    // 함께 적은 타입은 본문이 돌려주는 것과 함께 나온다.
    wrapped("def _a(b: c.Callable[..., T]) -> c.Callable[..., T | Money]: ...", "_a", &["7 f -> MADE"]);
    check(
        "def _a(b: c.Callable[..., T]) -> c.Callable[..., T | _W]: ...\n@_a\ndef _f(): return 1\ng = _f()",
        &["8 g -> PAY (hidden)"],
    );
    // 비워 둔 값만 돌려주면 함께 나오는 타입을 알아도 무엇을 담을지 모른다.
    check(
        "def _a(b: c.Callable[..., T]) -> c.Callable[..., T | Money]: ...\n@_a\ndef f(): return []",
        &["7 f -> MADE", "7 f -> not written"],
    );
    check(
        "def _a(b: c.Callable[..., T]) -> c.Callable[..., T | Money]: ...\n@_a\ndef _f(): return None\ng = _f()",
        &["8 g -> MADE", "8 g -> not written"],
    );
    // 타입 변수를 쓰지 않으면, 본문이 무엇을 돌려주든 적힌 타입이 나온다.
    wrapped("def _a(b: object) -> dict[Money, int]: ...", "_a", &["7 f -> MADE"]);
    for (definition, decorator) in [
        ("def _a(b: object) -> Money: ...", "_a"),
        ("def _a[**P](b: c.Callable[P, object]) -> c.Callable[P, Money]: ...", "_a"),
        ("def _a(b: int) -> c.Callable[[c.Callable[..., object]], c.Callable[..., Money]]: ...", "_a(1)"),
        ("class _B:\n    def __call__(self, b: object) -> Money: ...", "_B()"),
        (
            "class _B:\n    class _C:\n        def __call__(self) -> Money: ...\n    def __call__(self, b: object) -> '_C': ...",
            "_B()",
        ),
    ] {
        let line = definition.lines().count() + 6;
        check(&format!("{definition}\n@{decorator}\ndef f(): return A()"), &[&format!("{line} f -> MADE")]);
        check(
            &format!("{definition}\n@{decorator}\ndef _f(): yield 1\ng = _f()"),
            &[&format!("{} g -> MADE", line + 1)],
        );
    }
    // 감싼 자리에 놓인 객체가 함수를 대신하면 그 메서드가, 아니면 객체가 그대로 나온다.
    wrapped("class _B: ...", "_B", &["7 f -> PAY (hidden)"]);
    wrapped("class _B: ...\ndef _a(b: F) -> _B: ...", "_a", &["8 f -> PAY (hidden)"]);
    for method in ["__call__", "__get__"] {
        let object = |given: &str| format!("class _B:\n    def {method}(self, *b: t.Any){given}: ...");
        wrapped(&object(" -> Money"), "_B", &["8 f -> MADE"]);
        wrapped(&object(" -> int"), "_B", &[]);
        wrapped(&object(" -> T"), "_B", &[]);
        wrapped(&object(""), "_B", &["8 f -> not written"]);
        wrapped(&format!("{}\ndef _a(b: F) -> _B: ...", object(" -> Money")), "_a", &["9 f -> MADE"]);
        wrapped(&format!("{}\ndef _a(b: F) -> _B: ...", object("")), "_a", &["9 f -> not written"]);
        wrapped(&format!("{}\ndef _a(b: F) -> '_B': ...", object(" -> Money")), "_a", &["9 f -> MADE"]);
    }
    // 그 객체를 불러 나온 것은, 부를 수 있는 객체여도 그대로 나온다.
    wrapped("class _B:\n    def __call__(self, b: object) -> '_B': ...", "_B()", &["8 f -> PAY (hidden)"]);
    let object = "class _C:\n    def __call__(self) -> Money: ...\nclass _B:\n    def __call__(self) -> _C: ...";
    wrapped(&format!("{object}\ndef _a(b: object) -> _B: ..."), "_a", &["11 f -> PAY (hidden)"]);
    for given in ["_C", "'_C'"] {
        let maker = format!("{object}\ndef _a(b: int) -> c.Callable[[F], {given}]: ...");
        wrapped(&maker, "_a(1)", &["11 f -> MADE"]);
    }
    // 여럿이 감싸면 가장 바깥의 것이 정한다.
    let two = "def _a(b: object) -> Money: ...\ndef _b(b: object) -> c.Callable[..., int]: ...\ndef _c(b: F) -> F: ...";
    wrapped(two, "_a\n@_b", &["10 f -> MADE"]);
    wrapped(two, "_b\n@_a", &[]);
    wrapped(two, "_c\n@_a", &["10 f -> MADE"]);
    let unknown = [
        ("def _a(b: c.Callable[..., t.Any]) -> c.Callable[..., t.Any]: ...", "_a"),
        ("def _a(b: c.Callable[..., T]) -> c.Callable[..., T | t.Any]: ...", "_a"),
        ("def _a(b: F): return b", "_a"),
        ("class _B: ...", "_B()"),
        ("class _B:\n    __call__ = lambda a, b: b", "_B()"),
        ("def _a(b: int) -> int: ...", "_a(1)"),
    ];
    for (definition, decorator) in unknown {
        wrapped(definition, decorator, &[&format!("{} f -> not written", definition.lines().count() + 6)]);
    }
    // 알 수 없어도, 본문이 돌려주는 것 가운데 아는 것은 적는다.
    check("def _a(b: F): return b\n@_a\ndef f(): return Money()", &["7 f -> MADE", "7 f -> not written"]);
}
