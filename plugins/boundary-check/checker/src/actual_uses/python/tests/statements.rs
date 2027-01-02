//! 여러 줄에 걸친 문장이 몇째 줄부터 몇째 줄까지인지.

use crate::actual_uses::python::tests::support::found_with;

/// `code`에서 여러 줄에 걸친 문장의 첫 줄과 끝 줄.
fn statements(code: &str) -> Vec<(u32, u32)> {
    let list = found_with(&[("app/main.py", code)], &[]);
    let here = list.statements.iter().filter(|one| one.file.to_string() == "app/main.py");
    here.map(|one| (one.first_line.get(), one.last_line.get())).collect()
}

#[test]
fn a_function_is_one_statement_with_what_is_attached_to_it() {
    let code = "\
@cached
@app.route('/')
def page():
    def inner():
        return [
            1,
        ]

    return inner

async def open():
    pass
def short(): ...
";
    assert_eq!(statements(code), [(1, 9), (11, 12)]);
}

#[test]
fn what_holds_other_statements_is_listed_by_what_it_holds() {
    let code = "\
class Shop(
    Base[
        Order
    ],
):
    '''A
    shop.'''
    size = 1
    names = [
        'a',
    ]

    def open(self):
        pass

if (
    debug
):
    LEVEL = {
        'a': 1,
    }
elif other(
    1,
):
    pass
for one in (
    1,
):
    def chosen():
        pass
while True:
    a = (
        1)
with open(
    'a',
) as f:
    b = (
        1)
try:
    c = (
        1)
except (
    A,
):
    d = (
        1)
match one:
    case [
        1,
    ]:
        e = (
            1)
";
    let expected = [
        (2, 4),
        (6, 7),
        (9, 11),
        (13, 14),
        (19, 21),
        (22, 24),
        (26, 28),
        (29, 30),
        (32, 33),
        (34, 36),
        (37, 38),
        (40, 41),
        (42, 44),
        (45, 46),
        (48, 50),
        (51, 52),
    ];
    assert_eq!(statements(code), expected);
}
