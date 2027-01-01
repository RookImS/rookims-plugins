//! 타입을 적지 않은 것이 드러내는 타입을 보는 테스트가 함께 쓰는 프로젝트.

use crate::actual_uses::python::tests::support::{exposed_by, found, unresolved};

pub(super) const PAY: &str = "app/order/pay.py";
pub(super) const MADE: &str = "app/order/made.py";
const IMPORTS: &str = "import re\nimport types\nimport typing as t\nfrom pathlib import Path\nfrom app.order import made as m\nfrom app.order.made import Money, make\n";
pub(super) const MADE_CODE: &str = "\
from enum import Enum
import typing as t
import acme.base
T = t.TypeVar('T')
class Money:
    limit: 'Money'
    root: t.Self
    rate = 3
    @classmethod
    def new(cls) -> t.Self: ...
    @classmethod
    def quoted(cls) -> 't.Self': ...
    @classmethod
    def made(cls): return cls()
    def itself(self): return self
class Box(t.Generic[T]): ...
class Slot[P]: ...
class Pair:
    K = t.TypeVar('K')
    @staticmethod
    def same(a: K): return a
class NotEnough(Exception): ...
class Kind(Enum):
    CASH = 1
class Status:
    PAID = 'paid'
class Framework(acme.base.Model): ...
def make() -> Money: ...
async def fetch() -> Money: ...
def count() -> int: ...
def anything() -> dict: ...
def chain(): return make()
def unclear(a): return a
def again(a): return 1 if a else again(a)
def error() -> NotEnough: ...
def same(a: T): return a
def first(a: 'list[T]') -> T: ...
def pick[P](a: P) -> P: ...
def load(kind) -> T: ...
Costs = dict[str, Money]
def priced(a: Costs) -> Money: ...
def each(): yield 1
def left(): ...
@t.overload
def either(a: int) -> int: ...
@t.overload
def either(a: str) -> Money: ...
def either(a): return a
LIMIT = Money()
TYPED: Money = make()
FINAL: t.Final = Money()
COUNT = 3
LOOP = LOOP2
LOOP2 = LOOP
Cash = Money
ANY_CLASS: t.Any
ANY_CLASS = Money
def maybe() -> int: ...
if COUNT:
    maybe = None
FILLED = []
FILLED.append(make())
ADDED = [1]
ADDED.append(Money())
PUT = []
PUT.append(unclear(1))
GROWN = [1]
GROWN = GROWN + [2]
";

/// `app/order/pay.py`에 `code`를 적었을 때 그 파일이 드러내는 타입.
pub(super) fn exposed_with_libraries(code: &str) -> Vec<String> {
    let list = found(&[(MADE, MADE_CODE), (PAY, &format!("{code}\n{IMPORTS}")), ("requirements.txt", "acme\n")]);
    assert_eq!(unresolved(&list), Vec::<String>::new(), "{code}");
    exposed_by(&list, PAY).into_iter().map(|one| one.replace(MADE, "MADE").replace(PAY, "PAY")).collect()
}

/// `exposed_with_libraries`에서 라이브러리를 뺀 것.
pub(super) fn exposed(code: &str) -> Vec<String> {
    exposed_with_libraries(code).into_iter().filter(|one| !one.contains("-> library")).collect()
}

pub(super) fn check(cases: &[(&str, &[&str])]) {
    for (code, expected) in cases {
        assert_eq!(exposed(code), *expected, "{code}");
    }
}
