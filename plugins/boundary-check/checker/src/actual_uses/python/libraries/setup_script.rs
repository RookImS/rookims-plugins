//! `setup.py`에서 `setup()`에 넘긴 인자를 읽는다. 실행하지 않으므로 코드에 그대로 적은 것만 안다.

use std::collections::BTreeMap;

use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Expr, ExprCall, FStringPartRef, InterpolatedStringElement, Operator, Stmt};
use ruff_python_parser::parse_module;
use serde_json::{Map, Value};

use crate::actual_uses::python::source::bound_names::dotted;

/// f-string에서 실행해야 알 수 있는 부분. 라이브러리의 이름에 쓸 수 없는 글자라, 이름이 끝까지 적혀 있지 않으면 읽지 않게 된다.
const UNKNOWN_PART: &str = "\u{fffd}";
/// 다른 이름으로 옮겨 적은 값을 따라가는 횟수. 자기를 가리키는 값에서 멈추게 한다.
const FOLLOWED_NAMES: usize = 8;

/// `setup()`을 부르는 곳의 인자를 이름마다 적은 표. Python 문법에 맞지 않으면 그 까닭.
pub(super) fn setup_arguments(text: &str) -> Result<Value, String> {
    let parsed = parse_module(text).map_err(|error| error.error.to_string())?;
    let mut assigned = BTreeMap::new();
    for statement in parsed.suite() {
        if let Stmt::Assign(one) = statement
            && let [Expr::Name(name)] = &one.targets[..]
        {
            assigned.insert(name.id.as_str(), &*one.value);
        }
    }
    let mut calls = SetupCalls::default();
    calls.visit_body(parsed.suite());
    let keywords = calls.found.iter().flat_map(|call| &call.arguments.keywords);
    let arguments = keywords
        .filter_map(|one| Some((one.arg.as_ref()?.to_string(), written(&one.value, &assigned, FOLLOWED_NAMES))));
    Ok(Value::Object(arguments.collect()))
}

#[derive(Default)]
struct SetupCalls<'a> {
    found: Vec<&'a ExprCall>,
}

impl<'a> Visitor<'a> for SetupCalls<'a> {
    fn visit_expr(&mut self, expression: &'a Expr) {
        if let Expr::Call(call) = expression
            && dotted(&call.func).is_some_and(|names| names.last().is_some_and(|name| name == "setup"))
        {
            self.found.push(call);
        }
        walk_expr(self, expression);
    }
}

/// 코드에 그대로 적은 글, 목록, 표. 모듈의 최상위에서 이름에 대입한 것과 `+`로 이은 것도 따라간다. 그 밖의 것은 실행해야 알 수 있어
/// `Null`이다.
fn written(expression: &Expr, assigned: &BTreeMap<&str, &Expr>, names_left: usize) -> Value {
    let inner = |one: &Expr| written(one, assigned, names_left);
    match expression {
        Expr::StringLiteral(text) => Value::from(text.value.to_str()),
        Expr::FString(text) => {
            let element = |one: &InterpolatedStringElement| match one {
                InterpolatedStringElement::Literal(literal) => literal.value.to_string(),
                InterpolatedStringElement::Interpolation(_) => UNKNOWN_PART.to_owned(),
            };
            let part = |one: FStringPartRef| match one {
                FStringPartRef::Literal(literal) => literal.value.to_string(),
                FStringPartRef::FString(inner) => inner.elements.iter().map(element).collect(),
            };
            Value::from(text.value.iter().map(part).collect::<String>())
        }
        Expr::List(list) => list.elts.iter().map(inner).collect(),
        Expr::Tuple(tuple) => tuple.elts.iter().map(inner).collect(),
        Expr::Dict(table) => {
            let entries = table.items.iter().filter_map(|item| Some((inner(item.key.as_ref()?), inner(&item.value))));
            Value::Object(
                entries.filter_map(|(key, value)| Some((key.as_str()?.to_owned(), value))).collect::<Map<_, _>>(),
            )
        }
        Expr::BinOp(sum) if sum.op == Operator::Add => {
            let parts = [inner(&sum.left), inner(&sum.right)];
            parts.into_iter().flat_map(|part| if let Value::Array(items) = part { items } else { Vec::new() }).collect()
        }
        Expr::Name(name) => names_left
            .checked_sub(1)
            .and_then(|left| assigned.get(name.id.as_str()).map(|value| written(value, assigned, left)))
            .unwrap_or_default(),
        _ => Value::Null,
    }
}
