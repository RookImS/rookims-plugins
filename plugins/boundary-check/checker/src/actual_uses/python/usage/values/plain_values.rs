//! 안에 쓴 것이 무엇이든, 언어의 타입(문자열, 숫자, 참과 거짓)인 것이 분명한 식을 가려낸다(규칙 3.4절). 함수의 이름은 `plain_values.json`에 있다.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use ruff_python_ast::{Expr, ExprCall, Operator, UnaryOp};
use ruff_text_size::Ranged;
use serde::Deserialize;

use crate::actual_uses::python::usage::values::value_reader::ValueReader;

/// 나중에 담는 클래스에서, 무엇을 담을지를 만들 때 알려 줄 수 있는 인자의 이름과 자리. 그런 인자가 없는 것도 있다.
#[derive(Deserialize)]
pub(super) struct FilledLater(Option<(String, usize)>);

#[derive(Default, Deserialize)]
struct PlainValues {
    always_plain: BTreeSet<String>,
    decided_by_code: BTreeSet<String>,
    makes_class: BTreeSet<String>,
    filled_later: BTreeMap<String, FilledLater>,
}

/// 실행 파일에 담긴 데이터라 바뀌지 않으므로 한 번만 읽어 함께 쓴다. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
static VALUES: LazyLock<PlainValues> =
    LazyLock::new(|| serde_json::from_str(include_str!("plain_values.json")).unwrap_or_default());

/// 내장 함수나 라이브러리의 `function`이 돌려주는 것을, 넘긴 인자가 아니라 부르는 자리의 코드나 나중에 거기에 담는 코드가 정하는지.
pub(super) fn is_decided_by_code(function: &str) -> bool {
    VALUES.decided_by_code.contains(function)
}

/// 라이브러리의 `function`을 부르면 클래스가 나오는지(예: `collections.namedtuple`).
pub(super) fn makes_class(function: &str) -> bool {
    VALUES.makes_class.contains(function)
}

/// 라이브러리의 `class`가, 무엇을 담을지 알려 주지 않고도 만들어 나중에 담는 것이면(예: `queue.Queue`) 그것.
pub(super) fn filled_later(class: &str) -> Option<&'static FilledLater> {
    VALUES.filled_later.get(class)
}

impl FilledLater {
    /// `call`로 만들면서 넘긴, 담을 것.
    pub(super) fn contents<'e>(&self, call: &'e ExprCall) -> Option<&'e Expr> {
        let (name, at) = self.0.as_ref()?;
        call.arguments.find_argument_value(name, *at)
    }
}

impl ValueReader<'_> {
    /// `expr`이 언어의 타입인 것이 분명한지. 문자열과 숫자의 속성과 메서드가 주는 것도 언어의 타입이다(예: `", ".join(names)`).
    pub(super) fn is_plain(&self, expr: &Expr) -> bool {
        match expr {
            Expr::NumberLiteral(_)
            | Expr::StringLiteral(_)
            | Expr::BytesLiteral(_)
            | Expr::BooleanLiteral(_)
            | Expr::EllipsisLiteral(_)
            | Expr::FString(_)
            | Expr::Compare(_) => true,
            Expr::UnaryOp(one) => one.op == UnaryOp::Not,
            Expr::BinOp(_) => is_text(expr),
            Expr::Attribute(one) => self.is_plain(&one.value),
            Expr::Call(one) => match &*one.func {
                Expr::Name(name) => {
                    VALUES.always_plain.contains(name.id.as_str()) && self.is_language_name(&name.id, name.start())
                }
                method => method.is_attribute_expr() && self.is_plain(method),
            },
            _ => false,
        }
    }
}

/// 문자열이나, 문자열에 무엇을 잇거나 끼워 넣거나 그것을 되풀이한 것인지(예: `"order " + name`, `"%s" % order`, `"-" * width`).
pub(super) fn is_text(expr: &Expr) -> bool {
    match expr {
        Expr::StringLiteral(_) | Expr::FString(_) => true,
        Expr::BinOp(one) => matches!(one.op, Operator::Add | Operator::Mod | Operator::Mult) && is_text(&one.left),
        _ => false,
    }
}
