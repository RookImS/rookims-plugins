//! 소유하는 상태의 이름을 어디에서 찾는지.

use crate::actual_uses::python::tests::support::found_with;

/// `code`에서 `state`의 이름이 나오는 줄들.
fn lines_of(state: &str, code: &str) -> Vec<u32> {
    let sessions = ("app/user/sessions.py", "SESSIONS = {}\n");
    let list = found_with(&[sessions, ("app/main.py", code), ("requirements.txt", "boto3")], &[state]);
    let mentions = list.states.iter().filter(|one| one.file.to_string() == "app/main.py");
    let lines = mentions.map(|one| {
        assert_eq!(one.state, state);
        one.line.get()
    });
    lines.collect()
}

/// `code`에서 `state`의 이름이 처음 나오는 줄.
fn line_of(state: &str, code: &str) -> Option<u32> {
    lines_of(state, code).first().copied()
}

#[test]
fn every_line_with_the_name_is_listed() {
    let code = "open('data/cache.json')\n\ndef f():\n    open('data/cache.json')\n    return 'data/cache.json', 'data/cache.json'";
    assert_eq!(lines_of("file: data/cache.json", code), [1, 4, 5]);
}

#[test]
fn a_name_that_is_also_a_word_is_looked_for_where_a_sentence_is_unlikely() {
    for (code, expected) in [
        ("class Order(Base):\n    __tablename__ = 'orders'", Some(2)),
        ("class Line(Base):\n    order = Column(ForeignKey('orders.id'))", Some(2)),
        ("run('SELECT id FROM orders WHERE id = 1')", Some(1)),
        ("run('select id from orders')", Some(1)),
        ("run(f'SELECT {columns} FROM orders')", Some(1)),
        ("query = start\nquery += ' LEFT JOIN orders ON true'", Some(2)),
        ("orders = Table('x', meta)\n\ndef f(): return orders", Some(1)),
        ("print('Show all orders')", None),
        ("print(f'{count} orders')", None),
        ("update('Update orders')", None),
        ("get('/orders')", None),
        ("def f():\n    orders = []\n    return orders", None),
        ("def f():\n    \"orders\"", None),
        ("run('SELECT id FROM orders_old JOIN reorders')", None),
    ] {
        assert_eq!(line_of("table: orders", code), expected, "{code}");
    }
}

#[test]
fn a_name_that_is_no_word_is_looked_for_in_every_text() {
    for (state, code, expected) in [
        ("file: data/cache.json", "open(f'{root}/data/cache.json')", Some(1)),
        ("file: data/cache.json", "log('cannot read data/cache.json yet')", Some(1)),
        ("file: data/cache.json", "open('metadata/cache.json')", None),
        ("key: session:", "get(f'session:{user}')", Some(1)),
        ("key: session:", "get(b'session:' + user)", Some(1)),
        ("table: order_items", "log('order_items is empty')", Some(1)),
    ] {
        assert_eq!(line_of(state, code), expected, "{state}: {code}");
    }
}

#[test]
fn names_in_the_code_are_looked_at_too() {
    for (state, code, expected) in [
        ("object: SESSIONS", "from app.user.sessions import SESSIONS", Some(1)),
        ("object: SESSIONS", "from app.user import sessions\nsessions.SESSIONS.clear()", Some(2)),
        ("object: SESSIONS", "def f(SESSIONS): return SESSIONS", None),
        ("model: Order", "\nclass Order(Model): ...", Some(2)),
        ("env: os.environ", "import os\nos.environ['HOME']", Some(2)),
        ("bucket: boto3.client", "from boto3 import client as connect", Some(1)),
    ] {
        assert_eq!(line_of(state, code), expected, "{state}: {code}");
    }
}
