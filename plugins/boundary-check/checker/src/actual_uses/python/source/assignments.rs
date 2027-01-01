//! 코드가 이름과 속성에 무엇을 담는지 모은다.

use ruff_python_ast::visitor::{Visitor, walk_except_handler, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{ExceptHandler, Expr, Identifier, Pattern, Stmt, StmtFunctionDef};

use crate::actual_uses::python::source::bound_names::{BoundNames, captured_name, dotted};

/// 언어의 컨테이너가 받은 것을 안에 넣는 메서드. Python 문서의 'Built-in Types'와 `collections`의 것이다.
const FILLING_METHODS: [&str; 8] =
    ["add", "append", "appendleft", "extend", "extendleft", "insert", "setdefault", "update"];

/// 담은 곳.
#[derive(Clone, Copy)]
pub(in crate::actual_uses::python) enum Holder<'a> {
    Name(&'a str),
    /// 이름의 속성(예: `self.total`).
    Attribute {
        object: &'a str,
        name: &'a str,
    },
}

/// 담은 것.
#[derive(Clone, Copy)]
pub(in crate::actual_uses::python) enum Held<'a> {
    /// 대입한 값.
    Value(&'a Expr),
    /// 대입한 값에서 나눠 담은 것(예: `a, b = pair`).
    PartOf(&'a Expr),
    /// 적어 둔 타입.
    Written(&'a Expr),
    /// `except`로 잡은 예외의 클래스.
    Caught(&'a Expr),
    /// 이 값에서 꺼낸 것(예: `for`로 하나씩 꺼낸 것, `with`가 돌려준 것).
    TakenFrom(&'a Expr),
    /// 이미 담은 컨테이너에 넣은 것(예: `orders.append(order)`, `orders[key] = order`). 담은 것이 컨테이너가 아니면 다른 뜻이다.
    PutInto(&'a Expr),
    /// 여기에 정의한 함수.
    Function(&'a StmtFunctionDef),
    /// 무엇인지 알 수 없는 것.
    Unclear,
}

/// `body`가 담는 것을 모두, 적은 차례로. 안쪽에 정의한 함수와 클래스의 안은 범위가 달라 넣지 않는다.
pub(in crate::actual_uses::python) fn assignments(body: &[Stmt]) -> Vec<(Holder<'_>, Held<'_>)> {
    let mut found = Collector::default();
    found.visit_body(body);
    found.0
}

/// 메서드가 첫 인자의 속성에 담는 것 하나(예: `self.total = 0`).
pub(in crate::actual_uses::python) struct FieldAssignment<'a> {
    pub(in crate::actual_uses::python) name: &'a str,
    pub(in crate::actual_uses::python) held: Held<'a>,
    pub(in crate::actual_uses::python) method: &'a StmtFunctionDef,
    /// 메서드의 안에 정의한 함수에서 담으면, 그 함수를 바깥부터 적은 것.
    pub(in crate::actual_uses::python) within: Vec<&'a StmtFunctionDef>,
}

/// `method`가 첫 인자의 속성에 담는 것을 모두.
pub(in crate::actual_uses::python) fn field_assignments(method: &StmtFunctionDef) -> Vec<FieldAssignment<'_>> {
    let mut found = Vec::new();
    if let Some(instance) = method.parameters.iter().next() {
        add_fields(method, &method.body, instance.name(), &[], &mut found);
    }
    found
}

fn add_fields<'a>(
    method: &'a StmtFunctionDef,
    body: &'a [Stmt],
    instance: &str,
    within: &[&'a StmtFunctionDef],
    found: &mut Vec<FieldAssignment<'a>>,
) {
    for (holder, held) in assignments(body) {
        match (holder, held) {
            (Holder::Attribute { object, name }, _) if object == instance => {
                found.push(FieldAssignment { name, held, method, within: within.to_vec() });
            }
            // 안쪽 함수에 이름이 같은 인자나 변수가 있으면, 거기에서는 바깥 메서드의 첫 인자를 쓸 수 없다.
            (_, Held::Function(inner))
                if BoundNames::of_function(Some(&inner.parameters), &inner.body).get(instance).is_none() =>
            {
                add_fields(method, &inner.body, instance, &[within, &[inner]].concat(), found);
            }
            _ => {}
        }
    }
}

#[derive(Default)]
struct Collector<'a>(Vec<(Holder<'a>, Held<'a>)>);

impl<'a> Collector<'a> {
    fn hold(&mut self, target: &'a Expr, held: Held<'a>) {
        let holder = match target {
            Expr::Name(one) => Holder::Name(&one.id),
            Expr::Attribute(one) if let Expr::Name(object) = &*one.value => {
                Holder::Attribute { object: &object.id, name: &one.attr }
            }
            _ => return,
        };
        self.0.push((holder, held));
    }

    fn name(&mut self, name: &'a Identifier, held: Held<'a>) {
        self.0.push((Holder::Name(name), held));
    }

    fn assign(&mut self, target: &'a Expr, value: &'a Expr) {
        if let Expr::Subscript(container) = target {
            self.hold(&container.value, Held::PutInto(&container.slice));
            return self.hold(&container.value, Held::PutInto(value));
        }
        let Some(targets) = elements(target) else { return self.hold(target, Held::Value(value)) };
        let has_star = |all: &[Expr]| all.iter().any(Expr::is_starred_expr);
        match elements(value).filter(|values| !has_star(values) && !has_star(targets)) {
            Some(values) => targets.iter().zip(values).for_each(|(target, value)| self.assign(target, value)),
            None => self.take(target, Held::PartOf(value)),
        }
    }

    /// 나누거나 꺼낸 것을 `target`에 담는다.
    fn take(&mut self, target: &'a Expr, held: Held<'a>) {
        match target {
            Expr::Starred(one) => self.take(&one.value, held),
            _ if let Some(targets) = elements(target) => targets.iter().for_each(|one| self.take(one, held)),
            _ => self.hold(target, held),
        }
    }
}

/// 어노테이션이 타입을 적지 않고, 담은 값이 정하게 두는지(예: `LIMIT: Final = 3`).
pub(in crate::actual_uses::python) fn leaves_type_to_value(annotation: &Expr) -> bool {
    dotted(annotation).is_some_and(|names| names.last().is_some_and(|name| name == "Final" || name == "ClassVar"))
}

/// 목록이나 튜플이면 그 안에 적은 것.
fn elements(expr: &Expr) -> Option<&[Expr]> {
    match expr {
        Expr::Tuple(one) => Some(&one.elts),
        Expr::List(one) => Some(&one.elts),
        _ => None,
    }
}

impl<'a> Visitor<'a> for Collector<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(one) => return self.name(&one.name, Held::Function(one)),
            Stmt::ClassDef(one) => return self.name(&one.name, Held::Unclear),
            Stmt::Assign(one) => one.targets.iter().for_each(|target| self.assign(target, &one.value)),
            Stmt::AugAssign(one) => self.hold(&one.target, Held::PutInto(&one.value)),
            Stmt::AnnAssign(one) if leaves_type_to_value(&one.annotation) => {
                one.value.iter().for_each(|value| self.hold(&one.target, Held::Value(value)));
            }
            Stmt::AnnAssign(one) => self.hold(&one.target, Held::Written(&one.annotation)),
            Stmt::For(one) => self.take(&one.target, Held::TakenFrom(&one.iter)),
            Stmt::With(one) => {
                for item in &one.items {
                    item.optional_vars.iter().for_each(|target| self.take(target, Held::TakenFrom(&item.context_expr)));
                }
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Lambda(_) => return,
            Expr::Named(one) => self.hold(&one.target, Held::Value(&one.value)),
            Expr::Call(call) => {
                if let Expr::Attribute(method) = &*call.func
                    && FILLING_METHODS.contains(&method.attr.as_str())
                {
                    let keywords = call.arguments.keywords.iter().map(|one| &one.value);
                    let given = call.arguments.args.iter().chain(keywords);
                    given.for_each(|one| self.hold(&method.value, Held::PutInto(one)));
                }
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(one) = handler;
        if let Some(name) = &one.name {
            self.name(name, one.type_.as_deref().map_or(Held::Unclear, Held::Caught));
        }
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = captured_name(pattern) {
            self.name(name, Held::Unclear);
        }
        walk_pattern(self, pattern);
    }
}
