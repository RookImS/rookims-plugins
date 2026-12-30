//! 구조 기록과 구조도의 글.

use super::support::{structure, without_comments};
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::overview::{structure_diagram, structure_record};

fn shop() -> Structure {
    structure(&[
        (
            "app",
            "role = 'shop'\n[relations]\n'* -> logging' = 'r'\n'order -> user' = 'r'\n'order/shipping/** -> user' = 'r'\n\
             [hidden_relations]\n'user <-> billing-server:app/invoice' = 'r'\n",
        ),
        ("app/logging", "role = 'logs'"),
        ("app/user", "role = 'members'\n[owned_state]\n'table: users' = 'd'\n"),
        ("app/order", "role = 'takes \"orders\"'\n[hidden_relations]\n'payment <-> shipping' = 'r'\n"),
        (
            "app/order/payment",
            "role = 'payments'\n[public.contracts]\n'port.py' = 'd'\n[private_libraries]\nacme-pay = 'd'\n",
        ),
        ("app/order/shipping", "role = 'ships'"),
    ])
}

#[test]
fn the_record_gathers_what_only_one_boundary_may_hold() {
    let text = structure_record::render(&shop()).unwrap();
    let expected = r#"
[roles]
app = "shop"
"app/logging" = "logs"
"app/order" = 'takes "orders"'
"app/order/payment" = "payments"
"app/order/shipping" = "ships"
"app/user" = "members"

[owned_state]
"table: users" = "app/user"

[private_libraries]
acme-pay = "app/order/payment"
"#;
    assert_eq!(without_comments(&text, "#"), expected);
}

#[test]
fn the_diagram_tells_the_kinds_of_relations_apart() {
    let text = structure_diagram::render(&shop()).unwrap();
    let expected = r#"flowchart TD
  subgraph b0["app"]
    b1(["logging *"])
    subgraph b2["order"]
      subgraph b3["payment"]
        b3c0{{"port.py"}}
      end
      b4["shipping"]
    end
    b5["user"]
  end
  b2 --> b5
  b4 -- "**" --> b5
  o0[/"billing-server:app/invoice"/]
  b5 -.- o0
  b3 -.- b4
"#;
    assert_eq!(without_comments(&text, "%%"), expected);
}
