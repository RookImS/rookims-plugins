//! 타입을 적는 자리와, 거기에 글로 적은 타입을 읽는다. 어디에 타입을 적는지는 typing 명세의 'Type and annotation expressions' 절이 정한다.

use std::num::NonZeroU32;

use ruff_python_ast::relocate::relocate_expr;
use ruff_python_ast::visitor::{Visitor, walk_expr};
use ruff_python_ast::{Arguments, Expr, ExprSubscript};
use ruff_python_parser::{Parsed, parse_expression};
use ruff_text_size::Ranged;

use crate::actual_uses::python::names::definitions::Target;
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::scopes::Named;
use crate::actual_uses::python::usage::type_arguments::{TypeArguments, type_arguments};

/// 타입에 쓰는 것을 담은 모듈. 뒤의 것은 새로 생긴 것을 옛 버전에서도 쓰게 하는 라이브러리라, 담은 것의 이름이 같다.
const TYPING_MODULES: [&str; 2] = ["typing", "typing_extensions"];

impl CodeWalk<'_> {
    /// 따옴표 안에 적은 글.
    pub(super) fn string(&mut self, text: &str, line: NonZeroU32) {
        match self.place {
            Place::Value | Place::Inspected => self.text(text, line),
            Place::Type => self.type_text(text, line),
            Place::PerhapsType => {
                self.text(text, line);
                self.perhaps_type_text(text, line);
            }
        }
    }

    /// 글로 적은 타입을 식으로 읽는다.
    fn type_text(&mut self, text: &str, line: NonZeroU32) {
        match parse_type(text) {
            Some(parsed) => {
                let before = self.text_line.replace(line);
                self.visit_expr(&parsed);
                self.text_line = before;
            }
            None => self.recorder.unresolved(line, format!("the type `{text}` is not valid Python")),
        }
    }

    /// 타입인지 알 수 없는 글. 불러온 모듈의 이름을 끝까지 적었을 때만(예: `"payment_service.Receipt"`) 그 이름을 쓰는 것으로 본다.
    fn perhaps_type_text(&mut self, text: &str, line: NonZeroU32) {
        let Some(parsed) = text.contains('.').then(|| parse_type(text)).flatten() else { return };
        let mut found = DottedNames::default();
        found.visit_expr(&parsed);
        for named in found.0.into_iter().map(|names| self.find(names)).collect::<Vec<_>>() {
            let is_defined = |target: &Target| matches!(target, Target::Defined { .. });
            if !named.targets.is_empty() && named.targets.iter().all(is_defined) {
                self.name(named, line);
            }
        }
    }

    /// `X[…]`. `Literal`의 안은 값이고, `Annotated`의 둘째부터는 타입이 아니다.
    pub(super) fn subscript(&mut self, subscript: &ExprSubscript) {
        let inside = if self.place == Place::Type { Place::Type } else { Place::PerhapsType };
        let generic = self.named(&subscript.value);
        let form = generic.as_ref().and_then(Named::typing_form).map(str::to_owned);
        match generic {
            Some(generic) => {
                let line = self.line(subscript.value.start());
                if self.place == Place::Type {
                    self.show(&generic.names, line, false);
                }
                self.name(generic, line);
            }
            None => self.visit_expr(&subscript.value),
        }
        match (form.as_deref(), &*subscript.slice) {
            (Some("Literal"), slice) => self.literal(slice),
            (Some("Annotated"), Expr::Tuple(tuple)) => {
                for (at, one) in tuple.elts.iter().enumerate() {
                    self.visit_in(if at == 0 { inside } else { Place::Value }, one);
                }
            }
            (_, slice) => self.visit_in(inside, slice),
        }
    }

    /// `Literal`의 안에 적은 값. 이름은 열거형의 값이라(예: `Color.RED`) 그 열거형이 드러난다.
    fn literal(&mut self, value: &Expr) {
        match value {
            Expr::Tuple(tuple) => tuple.elts.iter().for_each(|one| self.literal(one)),
            Expr::Name(_) | Expr::Attribute(_) | Expr::Subscript(_) => self.visit_expr(value),
            _ => {}
        }
    }

    /// 함수를 부르는 식의 인자. `types`에 있는 것은 타입이고, 나머지는 `others`에 놓인 것이다.
    pub(super) fn arguments(&mut self, arguments: &Arguments, types: Option<&TypeArguments>, others: Place) {
        for (at, argument) in arguments.args.iter().enumerate() {
            match types {
                Some(types) if types.holds_fields(at) => self.fields(argument),
                Some(types) if types.holds(at) => self.visit_in(Place::Type, argument),
                _ => self.visit_in(others, argument),
            }
        }
        for keyword in &arguments.keywords {
            let is_type = types.zip(keyword.arg.as_ref()).is_some_and(|(types, name)| types.holds_named(name));
            self.visit_in(if is_type { Place::Type } else { others }, &keyword.value);
        }
    }

    /// 필드의 이름과 타입을 짝지어 적은 표나 목록.
    fn fields(&mut self, fields: &Expr) {
        match fields {
            Expr::Dict(table) => {
                for item in &table.items {
                    item.key.iter().for_each(|name| self.visit_in(Place::Value, name));
                    self.visit_in(Place::Type, &item.value);
                }
            }
            Expr::List(list) => list.elts.iter().for_each(|pair| self.field(pair)),
            Expr::Tuple(tuple) => tuple.elts.iter().for_each(|pair| self.field(pair)),
            other => self.visit_in(Place::Value, other),
        }
    }

    fn field(&mut self, pair: &Expr) {
        match pair.as_tuple_expr().map(|pair| &pair.elts[..]) {
            Some([name, one]) => {
                self.visit_in(Place::Value, name);
                self.visit_in(Place::Type, one);
            }
            _ => self.visit_in(Place::Value, pair),
        }
    }

    /// 대입한 것이 타입의 별칭이라고 밝히는 어노테이션인지.
    pub(super) fn is_type_alias(&self, annotation: &Expr) -> bool {
        self.named(annotation).is_some_and(|named| named.typing_name() == Some("TypeAlias"))
    }
}

impl Named {
    /// `typing`에서 온 것이면 거기에서의 이름. 다른 이름으로 불러왔어도(예: `from typing import cast as c`) 같다.
    pub(super) fn typing_name(&self) -> Option<&str> {
        self.targets.iter().find_map(|target| match target {
            Target::Library(library) => {
                let (module, name) = library.split_once('.')?;
                TYPING_MODULES.contains(&module).then_some(name)
            }
            // 의존 목록에 적지 않은 라이브러리는 최상위 이름만 안다.
            Target::Unlisted(module) if TYPING_MODULES.contains(&&**module) => self.names.last().map(String::as_str),
            _ => None,
        })
    }

    /// 대괄호의 안을 읽는 방법을 정하는 이름(예: `Literal`). `typing`의 것을 다시 내보내는 라이브러리도 있으므로(예:
    /// `airflow.typing_compat.Literal`), 프로젝트에 정의한 것이 아니면 이름만 본다.
    fn typing_form(&self) -> Option<&str> {
        // 이 파일에 정의한 이름이면 `targets`가 비어 있다.
        let is_own = |target: &Target| matches!(target, Target::Defined { .. });
        let is_given = !self.targets.is_empty() && !self.targets.iter().any(is_own);
        self.typing_name().or_else(|| self.names.last().filter(|_| is_given).map(String::as_str))
    }

    /// `typing`의 함수이면, 타입을 적는 인자.
    pub(super) fn type_arguments(&self) -> Option<&'static TypeArguments> {
        type_arguments(self.typing_name()?)
    }
}

/// 글로 적은 타입의 식. 여러 줄에 걸쳐 적은 것도 괄호로 감싼 것처럼 읽는다. 글이 주석으로 끝날 수 있어, 닫는 괄호는 다음 줄에 둔다.
fn parse_type(text: &str) -> Option<Expr> {
    parse_expression(&format!("({text}\n)")).ok().map(Parsed::into_expr)
}

/// 적힌 타입 `annotation`의 식. 문자열로 적었으면 그 안의 식이고, 문자열을 적은 자리에 있는 것으로 본다.
pub(super) fn unquoted(annotation: &Expr) -> Expr {
    let text = annotation.as_string_literal_expr().and_then(|text| parse_type(text.value.to_str()));
    let Some(mut inside) = text else { return annotation.clone() };
    relocate_expr(&mut inside, annotation.range());
    inside
}

/// 적힌 타입 `annotation`에 나오는 이름. 문자열로 적은 타입의 안에 나오는 것까지다.
pub(super) fn names_in_type(annotation: &Expr) -> Vec<Vec<String>> {
    let mut found = DottedNames::default();
    found.visit_expr(annotation);
    found.0
}

/// 식에 나오는, 점으로 이은 이름.
#[derive(Default)]
struct DottedNames(Vec<Vec<String>>);

impl<'a> Visitor<'a> for DottedNames {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match (dotted(expr), expr) {
            (Some(names), _) => self.0.push(names),
            (None, Expr::StringLiteral(text)) => {
                self.0.extend(parse_type(text.value.to_str()).iter().flat_map(names_in_type));
            }
            (None, _) => walk_expr(self, expr),
        }
    }
}
