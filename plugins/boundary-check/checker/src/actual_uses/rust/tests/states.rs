//! 소유하는 상태의 이름을 어디에서 찾는지. 이름과 글을 비교하는 방법은 언어마다 같다(`state_names/`).

use crate::actual_uses::rust::tests::support::found_with;

/// `code`에서 `state`의 이름이 처음 나오는 줄.
fn line_of(state: &str, code: &str) -> Option<u32> {
    let sessions = ("src/sessions.rs", "pub static SESSIONS: u8 = 1;\n");
    let list = found_with(&[("src/lib.rs", "mod sessions;\nmod user;\n"), sessions, ("src/user.rs", code)], &[state]);
    let mentions = list.states.iter().filter(|one| one.file.to_string() == "src/user.rs");
    let mut lines = mentions.map(|one| {
        assert_eq!(one.state, state);
        one.line.get()
    });
    let first = lines.next();
    assert_eq!(lines.next(), None, "처음 나오는 줄만 적는다: {code}");
    first
}

#[test]
fn a_state_is_looked_for_in_text_wherever_it_is_written() {
    for (code, expected) in [
        ("fn f() { run(\"SELECT id FROM orders\"); }", Some(1)),
        ("fn f() {\n    acme_pay::query!(\"SELECT id FROM orders WHERE id = ?\", 1);\n}", Some(2)),
        ("fn f() {\n    acme_pay::ask!(a => \"orders\");\n}", Some(2)),
        ("\n#[acme_pay(table_name = \"orders\")]\nstruct Order;", Some(2)),
        ("\n#[table = \"orders\"]\nstruct Order;", Some(2)),
        ("\n#[acme_pay(query = \"SELECT id FROM orders\")]\nstruct Order;", Some(2)),
        ("const A: &str = r#\"\nDELETE FROM orders\"#;", Some(1)),
        ("fn f() {\n    run(b\"SELECT id FROM orders\");\n}", Some(2)),
        ("fn f() {\n    run(c\"SELECT id FROM orders\");\n}", Some(2)),
        ("fn f() {\n    acme_pay::ask!(a => b\"orders\");\n}", Some(2)),
        ("fn f() {\n    acme_pay::ask!(a => c\"orders\");\n}", Some(2)),
        ("\n#[acme_pay(table_name = b\"orders\")]\nstruct Order;", Some(2)),
        ("fn f() { run(b\"Show all orders\"); }", None),
        ("fn f() {\n    include_str!(\"orders\");\n}", Some(2)),
        ("fn f() {\n    quote! { run(\"SELECT id FROM orders\") };\n}", Some(2)),
        ("fn f() {\n    quote! { run(b\"orders\") };\n}", Some(2)),
        ("fn f() {\n    quote! { run!(a => \"orders\") };\n}", Some(2)),
        ("fn f() { println!(\"Show all orders\"); }", None),
        ("/// orders\nfn f() {}", None),
        ("// orders\nfn f() {}", None),
        ("#[doc = \"orders\"]\nfn f() {}", None),
    ] {
        assert_eq!(line_of("table: orders", code), expected, "{code}");
    }
}

#[test]
fn a_state_is_looked_for_in_the_names_of_the_code() {
    for (state, code, expected) in [
        ("object: SESSIONS", "use crate::sessions::SESSIONS;", Some(1)),
        ("object: SESSIONS", "use crate::sessions::*;\nfn f() { SESSIONS; }", Some(2)),
        ("object: SESSIONS", "fn f() {\n    let SESSIONS = 1;\n    SESSIONS;\n}", None),
        ("object: SESSIONS", "use crate::sessions::*;\nfn f() {\n    match 1 { SESSIONS => {} _ => {} }\n}", Some(3)),
        ("table: orders", "acme_pay::table! {\n    orders (id) { id -> Integer, }\n}", Some(2)),
        ("table: orders", "#[acme_pay(table_name = orders)]\nstruct Order;", Some(1)),
        ("table: orders", "fn f() {\n    quote! { acme_pay::orders::table };\n}", Some(2)),
        ("table: orders", "fn f() {\n    quote! { acme_pay::orders!() };\n}", Some(2)),
        ("table: orders", "fn f() {\n    quote! { type orders = u8; };\n}", Some(2)),
        ("table: orders", "mod orders {}", Some(1)),
        ("model: Order", "\nstruct Order;", Some(2)),
        ("client: acme_pay::Client", "use acme_pay::Client as C;", Some(1)),
        ("env: std::env", "fn f() { std::env::var(\"HOME\"); }", Some(1)),
        ("table: orders", "fn f(orders: u8) { orders; }", None),
        ("table: orders", "struct A { orders: u8 }\nfn f(a: A) { a.orders; }", None),
    ] {
        assert_eq!(line_of(state, code), expected, "{state}: {code}");
    }
}
