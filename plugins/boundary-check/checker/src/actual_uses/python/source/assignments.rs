//! 코드가 이름과 속성에 무엇을 담는지 모은다.

use std::cell::LazyCell;

use ruff_python_ast::visitor::{Visitor, walk_except_handler, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{ExceptHandler, Expr, Identifier, Pattern, Stmt, StmtFunctionDef};
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::actual_uses::python::source::bound_names::{BoundNames, captured_name, dotted};
use crate::actual_uses::python::source::direct_run::is_run_directly;

/// 언어의 컨테이너가 받은 것을 안에 넣는 메서드. Python 문서의 'Built-in Types'와 `collections`의 것이다.
const FILLING_METHODS: [&str; 8] =
    ["add", "append", "appendleft", "extend", "extendleft", "insert", "setdefault", "update"];

/// 언어의 컨테이너가 안에 든 것을 그대로 꺼내 주는 메서드. 꺼낸 것에 넣으면 그 컨테이너에 넣은 것이다.
const TAKING_METHODS: [&str; 2] = ["get", "setdefault"];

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
    /// 이미 담은 컨테이너에 넣은 것(예: `orders.append(order)`, `orders[key] = order`). 컨테이너에서 꺼낸 것에 넣은 것(예:
    /// `orders[key].append(order)`)도 그 컨테이너에 넣은 것이다. 담은 것이 컨테이너가 아니면 다른 뜻이다.
    PutInto(&'a Expr),
    /// 이미 담은 것에 더해 다시 담은 것(예: `total += price`). 담은 것이 컨테이너이면 안에 넣는 것이다.
    AddedTo(&'a Expr),
    /// 여기에 정의한 함수.
    Function(&'a StmtFunctionDef),
    /// 무엇인지 알 수 없는 것.
    Unclear,
}

/// 담는 것 하나.
#[derive(Clone, Copy)]
pub(in crate::actual_uses::python) struct Assignment<'a> {
    pub(in crate::actual_uses::python) holder: Holder<'a>,
    pub(in crate::actual_uses::python) held: Held<'a>,
    /// 담는 문장이 시작하는 자리.
    at: TextSize,
    /// 언제나 이것을 실행한 다음에 오는 자리. 보통은 같은 블록에서 이 문장보다 뒤다. 담은 것을 바꾸지 않으면 비어 있다.
    reaches: TextRange,
}

/// `body`가 담는 것을 모두, 적은 차례로. 안쪽에 정의한 함수와 클래스의 안은 범위가 달라 넣지 않는다.
pub(in crate::actual_uses::python) fn assignments(body: &[Stmt]) -> Vec<Assignment<'_>> {
    Collector::of(body).found
}

/// 어노테이션이 타입을 적지 않고, 담은 값이 정하게 두는지(예: `LIMIT: Final = 3`).
pub(in crate::actual_uses::python) fn leaves_type_to_value(annotation: &Expr) -> bool {
    dotted(annotation).is_some_and(|names| names.last().is_some_and(|name| name == "Final" || name == "ClassVar"))
}

/// 함수의 안에서, 함수의 밖에 있는 것에 담는 것 하나. 메서드가 첫 인자의 속성에 담거나(예: `self.total = 0`), 함수가 모듈의 변수에
/// 담거나 넣는다(예: `global`로 밝힌 이름, `HANDLERS[name] = handler`).
pub(in crate::actual_uses::python) struct HeldInFunction<'a> {
    pub(in crate::actual_uses::python) held: Held<'a>,
    pub(in crate::actual_uses::python) function: &'a StmtFunctionDef,
    /// 그 함수의 안에 정의한 함수에서 담으면, 그 함수를 바깥부터 적은 것.
    pub(in crate::actual_uses::python) within: Vec<&'a StmtFunctionDef>,
}

/// 함수가 밖에 담은 곳.
pub(super) enum Outside<'a> {
    /// 메서드의 첫 인자의 속성.
    Field(&'a str),
    /// 모듈의 변수.
    Variable(&'a str),
}

/// `function`이 함수의 밖에 담는 것을 모두. `instance`는 메서드이면 그 첫 인자의 이름이다.
pub(super) fn held_outside<'a>(
    function: &'a StmtFunctionDef,
    instance: Option<&'a str>,
) -> Vec<(Outside<'a>, HeldInFunction<'a>)> {
    let mut found = Vec::new();
    add_outside(&[function], instance, &mut found);
    found
}

/// `functions`는 안쪽에 정의한 함수까지 바깥부터 적은 것이고, 그 마지막 것의 본문을 본다.
fn add_outside<'a>(
    functions: &[&'a StmtFunctionDef],
    instance: Option<&str>,
    found: &mut Vec<(Outside<'a>, HeldInFunction<'a>)>,
) {
    let [function, within @ ..] = functions else { return };
    let body = functions.last().map_or(&function.body, |one| &one.body);
    let is_own = LazyCell::new(|| {
        let bound: Vec<BoundNames> =
            functions.iter().map(|one| BoundNames::of_function(Some(&one.parameters), &one.body)).collect();
        move |name: &str| bound.iter().any(|names| names.get(name).is_some())
    });
    for Assignment { holder, held, .. } in assignments(body) {
        let outside = match holder {
            Holder::Attribute { object, name } => (Some(object) == instance).then_some(Outside::Field(name)),
            Holder::Name(name) => (!is_own(name)).then_some(Outside::Variable(name)),
        };
        if let Some(outside) = outside {
            found.push((outside, HeldInFunction { held, function, within: within.to_vec() }));
        }
        if let Held::Function(inner) = held {
            // 안쪽 함수에 이름이 같은 인자나 변수가 있으면, 거기에서는 바깥 메서드의 첫 인자를 쓸 수 없다.
            let names = BoundNames::of_function(Some(&inner.parameters), &inner.body);
            add_outside(&[functions, &[inner]].concat(), instance.filter(|name| names.get(name).is_none()), found);
        }
    }
}

/// 함수 하나가 자기 이름에 담는 것.
pub(in crate::actual_uses::python) struct LocalAssignments<'a> {
    found: Vec<Assignment<'a>>,
    /// 반복문이 놓인 자리. 다음 차례에 다시 실행되므로, 뒤에 적은 것이 앞에 담겨 있을 수 있다.
    loops: Vec<TextRange>,
}

impl<'a> LocalAssignments<'a> {
    pub(in crate::actual_uses::python) fn of(function: &'a StmtFunctionDef) -> Self {
        let Collector { mut found, loops, .. } = Collector::of(&function.body);
        let inner: Vec<_> =
            found.iter().filter_map(|one| if let Held::Function(one) = one.held { Some(one) } else { None }).collect();
        // 안쪽 함수가 바깥의 이름에 담거나 넣는 것(예: `nonlocal`)은 언제 실행될지 알 수 없다.
        for function in inner {
            let bound = BoundNames::of_function(Some(&function.parameters), &function.body);
            let outside = Self::of(function).found.into_iter();
            let outside = outside.filter(|one| matches!(one.holder, Holder::Name(name) if bound.get(name).is_none()));
            found.extend(outside.map(|one| Assignment { held: Held::Unclear, reaches: TextRange::default(), ..one }));
        }
        Self { found, loops }
    }

    /// `name`에 적은 타입.
    pub(in crate::actual_uses::python) fn written(&self, name: &str) -> Option<&'a Expr> {
        self.of_name(name)
            .find_map(|one| if let Held::Written(annotation) = one.held { Some(annotation) } else { None })
    }

    /// `name`에 다시 담는 것이 있는지. 담아 둔 컨테이너에 넣는 것은 아니다.
    pub(in crate::actual_uses::python) fn rebinds(&self, name: &str) -> bool {
        self.of_name(name).any(|one| !matches!(one.held, Held::PutInto(_)))
    }

    /// `at`에서 읽는 `name`에 담겨 있을 수 있는 것과, 함수를 시작할 때 있던 것(예: 인자로 받은 것)이 남아 있을 수 있는지. `at`을 모르면 담는
    /// 것을 모두 본다.
    pub(in crate::actual_uses::python) fn reaching(&self, name: &str, at: Option<TextSize>) -> (Vec<Held<'a>>, bool) {
        let last = at.and_then(|at| self.of_name(name).filter(|one| one.reaches.contains(at)).max_by_key(|one| one.at));
        let (Some(last), Some(at)) = (last, at) else {
            return (self.of_name(name).map(|one| one.held).collect(), true);
        };
        let repeated = self.loops.iter().filter(|one| one.contains(at) && one.start() > last.at).map(Ranged::end);
        let until = repeated.max().unwrap_or(at);
        let between = self.of_name(name).filter(|one| last.at <= one.at && one.at < until);
        (between.map(|one| one.held).collect(), false)
    }

    fn of_name(&self, name: &str) -> impl Iterator<Item = &Assignment<'a>> {
        self.found.iter().filter(move |one| matches!(one.holder, Holder::Name(holder) if holder == name))
    }
}

#[derive(Default)]
struct Collector<'a> {
    found: Vec<Assignment<'a>>,
    loops: Vec<TextRange>,
    /// 지금 보는 문장이 시작하는 자리.
    at: TextSize,
    /// 같은 블록에서 지금 보는 문장보다 뒤.
    after: TextRange,
}

impl<'a> Collector<'a> {
    fn of(body: &'a [Stmt]) -> Self {
        let mut found = Self::default();
        found.visit_body(body);
        found
    }

    fn push(&mut self, holder: Holder<'a>, held: Held<'a>, reaches: TextRange) {
        self.found.push(Assignment { holder, held, at: self.at, reaches });
    }

    fn hold(&mut self, target: &'a Expr, held: Held<'a>, reaches: TextRange) {
        match target {
            Expr::Name(one) => self.push(Holder::Name(&one.id), held, reaches),
            Expr::Attribute(one) if let Expr::Name(object) = &*one.value => {
                self.push(Holder::Attribute { object: &object.id, name: &one.attr }, held, reaches);
            }
            _ => {}
        }
    }

    /// `container`나, `container`를 꺼낸 바깥 컨테이너에 `value`를 넣는다.
    fn put(&mut self, mut container: &'a Expr, value: &'a Expr) {
        while let Some(outer) = taken_from(container) {
            container = outer;
        }
        self.hold(container, Held::PutInto(value), TextRange::default());
    }

    fn assign(&mut self, target: &'a Expr, value: &'a Expr) {
        if let Expr::Subscript(container) = target {
            self.put(&container.value, &container.slice);
            return self.put(&container.value, value);
        }
        let Some(targets) = elements(target) else { return self.hold(target, Held::Value(value), self.after) };
        let has_star = |all: &[Expr]| all.iter().any(Expr::is_starred_expr);
        match elements(value).filter(|values| !has_star(values) && !has_star(targets)) {
            Some(values) => targets.iter().zip(values).for_each(|(target, value)| self.assign(target, value)),
            None => self.take(target, Held::PartOf(value), self.after),
        }
    }

    /// 나누거나 꺼낸 것을 `target`에 담는다.
    fn take(&mut self, target: &'a Expr, held: Held<'a>, reaches: TextRange) {
        match target {
            Expr::Starred(one) => self.take(&one.value, held, reaches),
            _ if let Some(targets) = elements(target) => targets.iter().for_each(|one| self.take(one, held, reaches)),
            _ => self.hold(target, held, reaches),
        }
    }

    fn name(&mut self, name: &'a Identifier, held: Held<'a>, reaches: TextRange) {
        self.push(Holder::Name(name), held, reaches);
    }
}

/// `expr`이 컨테이너에서 꺼낸 것이면(예: `orders[key]`, `orders.setdefault(key, [])`) 그 컨테이너.
fn taken_from(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::Subscript(one) => Some(&one.value),
        Expr::Call(call) => {
            let method = call.func.as_attribute_expr()?;
            TAKING_METHODS.contains(&method.attr.as_str()).then_some(&method.value)
        }
        _ => None,
    }
}

/// `body`가 놓인 자리.
fn range_of(body: &[Stmt]) -> TextRange {
    body.first().zip(body.last()).map_or_else(TextRange::default, |(first, last)| first.range().cover(last.range()))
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
    fn visit_body(&mut self, body: &'a [Stmt]) {
        let (at, after) = (self.at, self.after);
        for stmt in body {
            (self.at, self.after) = (stmt.start(), TextRange::new(stmt.end(), range_of(body).end()));
            self.visit_stmt(stmt);
        }
        (self.at, self.after) = (at, after);
    }

    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(one) => return self.name(&one.name, Held::Function(one), self.after),
            Stmt::ClassDef(one) => return self.name(&one.name, Held::Unclear, self.after),
            // 불러온 쪽에는 나타나지 않는다.
            Stmt::If(one) if is_run_directly(&one.test) => {
                return one.elif_else_clauses.iter().for_each(|clause| self.visit_elif_else_clause(clause));
            }
            Stmt::Assign(one) => one.targets.iter().for_each(|target| self.assign(target, &one.value)),
            Stmt::AugAssign(one) => self.hold(&one.target, Held::AddedTo(&one.value), TextRange::default()),
            Stmt::AnnAssign(one) if leaves_type_to_value(&one.annotation) => {
                one.value.iter().for_each(|value| self.hold(&one.target, Held::Value(value), self.after));
            }
            Stmt::AnnAssign(one) => self.hold(&one.target, Held::Written(&one.annotation), self.after),
            Stmt::For(one) => {
                self.loops.push(one.range());
                self.take(&one.target, Held::TakenFrom(&one.iter), range_of(&one.body));
            }
            Stmt::While(one) => self.loops.push(one.range()),
            Stmt::With(one) => {
                let reaches = range_of(&one.body).cover(self.after);
                for item in &one.items {
                    let held = Held::TakenFrom(&item.context_expr);
                    item.optional_vars.iter().for_each(|target| self.take(target, held, reaches));
                }
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Lambda(_) => return,
            Expr::Named(one) => self.hold(&one.target, Held::Value(&one.value), TextRange::default()),
            Expr::Call(call) => {
                if let Expr::Attribute(method) = &*call.func
                    && FILLING_METHODS.contains(&method.attr.as_str())
                {
                    let keywords = call.arguments.keywords.iter().map(|one| &one.value);
                    let given = call.arguments.args.iter().chain(keywords);
                    given.for_each(|one| self.put(&method.value, one));
                }
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(one) = handler;
        if let Some(name) = &one.name {
            let held = one.type_.as_deref().map_or(Held::Unclear, Held::Caught);
            self.name(name, held, range_of(&one.body));
        }
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = captured_name(pattern) {
            self.name(name, Held::Unclear, TextRange::default());
        }
        walk_pattern(self, pattern);
    }
}
