//! 파일의 모듈과 클래스에 정의한 이름마다, 무엇으로 정의했는지.

use std::collections::{BTreeMap, BTreeSet};

use ruff_python_ast::visitor::{Visitor, walk_elif_else_clause, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::source::assignments::{
    Assignment, HeldInFunction, Holder, Outside, assignments, held_outside, leaves_type_to_value,
};
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::source::direct_run::is_run_directly;

/// 이름을 정의한 것.
#[derive(Clone, Copy)]
pub(in crate::actual_uses::python) enum Definition<'a> {
    Class(&'a StmtClassDef),
    Function(&'a StmtFunctionDef),
    /// 이름에 대입한 식. 타입을 적은 변수와 필드(예: `total: Money = …`)에 대입한 것은 타입일 수 없어 넣지 않는다.
    Value(&'a Expr),
}

impl Definition<'_> {
    /// 정의한 자리.
    pub(in crate::actual_uses::python) fn start(&self) -> TextSize {
        match self {
            Self::Class(class) => class.name.start(),
            Self::Function(function) => function.name.start(),
            Self::Value(value) => value.start(),
        }
    }

    /// 정의가 끝나는 자리. 이름은 그다음부터 있다.
    fn end(&self) -> TextSize {
        match self {
            Self::Class(class) => class.end(),
            Self::Function(function) => function.end(),
            Self::Value(value) => value.end(),
        }
    }
}

/// 모듈과 클래스에 정의한 이름. 클래스의 안에 정의한 것은 클래스의 이름부터 점으로 잇는다(예: `Order.Status`). `if`나 `try`의 안에 적은
/// 것도 같은 범위에 정의한 것이고, 함수의 안에 정의한 것은 밖에서 부를 수 없어 넣지 않는다.
#[derive(Default)]
pub(in crate::actual_uses::python) struct Outline<'a> {
    definitions: BTreeMap<String, Vec<Definition<'a>>>,
    /// 타입을 적은 변수와 필드(예: `total: Money = …`)에 적은 타입.
    annotations: BTreeMap<String, Vec<&'a Expr>>,
    /// 모듈이나 클래스의 본문에서 변수와 필드에 담거나 넣은 것(예: `total = 0`, `totals["a"] = …`).
    held: BTreeMap<String, Vec<Assignment<'a>>>,
    /// 함수의 안에서 모듈의 변수나 클래스의 필드에 담은 것과, 그 함수의 이름. 필드의 이름은 클래스의 이름부터 점으로 잇는다.
    held_in_functions: BTreeMap<String, Vec<(String, HeldInFunction<'a>)>>,
    /// 모듈이나 클래스를 불러온 쪽에는 없는 이름. 파일을 바로 실행할 때만 정의하거나 `del`로 지운 것이다.
    gone: BTreeSet<String>,
}

impl<'a> Outline<'a> {
    pub(in crate::actual_uses::python) fn of(body: &'a [Stmt]) -> Self {
        let mut reader = Reader::default();
        reader.read(body);
        reader.outline
    }

    /// `path`를 정의한 것. 조건에 따라 다르게 정의하면 여럿이다.
    pub(in crate::actual_uses::python) fn get(&self, path: &str) -> &[Definition<'a>] {
        self.definitions.get(path).map_or(&[], Vec::as_slice)
    }

    /// 변수나 필드 `path`에 적은 타입.
    pub(in crate::actual_uses::python) fn annotations(&self, path: &str) -> &[&'a Expr] {
        self.annotations.get(path).map_or(&[], Vec::as_slice)
    }

    /// 변수나 필드 `path`에 본문에서 담거나 넣은 것.
    pub(in crate::actual_uses::python) fn held(&self, path: &str) -> &[Assignment<'a>] {
        self.held.get(path).map_or(&[], Vec::as_slice)
    }

    /// 변수나 필드 `path`에 함수의 안에서 담은 것과, 그 함수의 이름.
    pub(in crate::actual_uses::python) fn held_in_functions(&self, path: &str) -> &[(String, HeldInFunction<'a>)] {
        self.held_in_functions.get(path).map_or(&[], Vec::as_slice)
    }

    /// 모듈이나 클래스에 `path`라는 이름으로 정의하거나 담은 것이 있는지.
    pub(in crate::actual_uses::python) fn has(&self, path: &str) -> bool {
        !self.get(path).is_empty() || !self.annotations(path).is_empty() || !self.held_in_functions(path).is_empty()
    }

    /// `path`가 모듈이나 클래스를 불러온 쪽에는 없는 이름인지.
    pub(in crate::actual_uses::python) fn is_gone(&self, path: &str) -> bool {
        self.gone.contains(path)
    }

    /// 본문의 `at`에서는 `path`를 아직 정의하지 않았는지.
    pub(in crate::actual_uses::python) fn is_later(&self, path: &str, at: TextSize) -> bool {
        let defined = self.get(path).iter().map(Definition::end);
        let mut ends = defined.chain(self.annotations(path).iter().map(Ranged::end)).peekable();
        ends.peek().is_some() && ends.all(|end| end > at)
    }

    /// `path`가 클래스이면 그 정의.
    pub(in crate::actual_uses::python) fn class(&self, path: &str) -> Option<&'a StmtClassDef> {
        self.get(path).iter().find_map(|one| if let Definition::Class(class) = one { Some(*class) } else { None })
    }

    /// `path`에 정의한 클래스를 모두.
    pub(in crate::actual_uses::python) fn classes(&self, path: &str) -> impl Iterator<Item = &'a StmtClassDef> {
        self.get(path).iter().filter_map(|one| if let Definition::Class(class) = one { Some(*class) } else { None })
    }

    /// `path`에 정의한 함수를 모두.
    pub(in crate::actual_uses::python) fn functions(&self, path: &str) -> impl Iterator<Item = &'a StmtFunctionDef> {
        self.get(path).iter().filter_map(|one| if let Definition::Function(one) = one { Some(*one) } else { None })
    }

    /// `path`에 대입한 식.
    pub(in crate::actual_uses::python) fn values(&self, path: &str) -> Vec<&'a Expr> {
        let value = |one: &Definition<'a>| if let Definition::Value(value) = one { Some(*value) } else { None };
        self.get(path).iter().filter_map(value).collect()
    }

    pub(in crate::actual_uses::python) fn definitions(&self) -> impl Iterator<Item = Definition<'a>> {
        self.definitions.values().flatten().copied()
    }

    pub(in crate::actual_uses::python) fn paths(&self) -> impl Iterator<Item = &str> {
        self.definitions.keys().map(String::as_str)
    }

    /// 모듈에 바로 정의한 변수 가운데 담는 것이 보이는 것의 이름.
    pub(in crate::actual_uses::python) fn variables(&self) -> BTreeSet<&str> {
        let names = self.held.keys().chain(self.held_in_functions.keys());
        names.map(String::as_str).filter(|name| !name.contains('.')).collect()
    }

    /// 클래스 `path`의 본문이나 메서드에서 담은 필드의 이름.
    pub(in crate::actual_uses::python) fn fields_of(&self, path: &str) -> BTreeSet<&str> {
        let start = format!("{path}.");
        let (in_body, in_functions) = (self.held.range(start.clone()..), self.held_in_functions.range(start.clone()..));
        let in_body = in_body.map_while(|(name, _)| name.strip_prefix(&start));
        let in_functions = in_functions.map_while(|(name, _)| name.strip_prefix(&start));
        in_body.chain(in_functions).filter(|name| !name.contains('.')).collect()
    }
}

#[derive(Default)]
struct Reader<'a> {
    outline: Outline<'a>,
    /// 지금 보는 클래스.
    within: Vec<&'a str>,
    /// 파일을 바로 실행할 때만 실행되는 코드를 보고 있는지.
    is_run_directly: bool,
}

impl<'a> Reader<'a> {
    /// 모듈이나 클래스의 `body`를 읽는다.
    fn read(&mut self, body: &'a [Stmt]) {
        for one in assignments(body) {
            if let Holder::Name(name) = one.holder {
                self.outline.held.entry(self.path(name)).or_default().push(one);
            }
        }
        self.visit_body(body);
    }

    fn path(&self, name: &'a str) -> String {
        [&self.within[..], &[name]].concat().join(".")
    }

    fn define(&mut self, name: &'a str, definition: Definition<'a>) {
        self.leave(name);
        self.outline.definitions.entry(self.path(name)).or_default().push(definition);
    }

    /// 여기에서 정의하는 `name`이 불러온 쪽에도 있는지를 적는다.
    fn leave(&mut self, name: &'a str) {
        let path = self.path(name);
        if !self.is_run_directly {
            self.outline.gone.remove(&path);
        } else if !self.outline.has(&path) {
            self.outline.gone.insert(path);
        }
    }

    /// 함수의 안에서 모듈의 변수나 클래스의 필드에 담은 것을 적는다.
    fn read_function(&mut self, function: &'a StmtFunctionDef) {
        let is_method = !self.within.is_empty() && !is_static(function);
        let instance = function.parameters.iter().next().filter(|_| is_method).map(|one| one.name().as_str());
        for (place, held) in held_outside(function, instance) {
            let path = match place {
                Outside::Field(name) => self.path(name),
                Outside::Variable(name) => name.to_owned(),
            };
            let name = self.path(&function.name);
            self.outline.held_in_functions.entry(path).or_default().push((name, held));
        }
    }

    fn assign(&mut self, target: &'a Expr, value: &'a Expr) {
        if let Expr::Name(name) = target {
            self.define(&name.id, Definition::Value(value));
        }
    }
}

impl<'a> Visitor<'a> for Reader<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::FunctionDef(function) => {
                self.define(&function.name, Definition::Function(function));
                self.read_function(function);
            }
            Stmt::ClassDef(class) => {
                self.define(&class.name, Definition::Class(class));
                self.within.push(&class.name);
                self.read(&class.body);
                self.within.pop();
            }
            Stmt::Assign(assign) => assign.targets.iter().for_each(|target| self.assign(target, &assign.value)),
            Stmt::AnnAssign(assign)
                if is_type_alias(&assign.annotation) || leaves_type_to_value(&assign.annotation) =>
            {
                assign.value.iter().for_each(|value| self.assign(&assign.target, value));
            }
            Stmt::AnnAssign(assign) => {
                if let Expr::Name(name) = &*assign.target {
                    self.leave(&name.id);
                    self.outline.annotations.entry(self.path(&name.id)).or_default().push(&assign.annotation);
                }
            }
            Stmt::Delete(one) => {
                let names = one.targets.iter().filter_map(|target| target.as_name_expr());
                names.for_each(|name| _ = self.outline.gone.insert(self.path(&name.id)));
            }
            Stmt::If(one) if is_run_directly(&one.test) => {
                let before = std::mem::replace(&mut self.is_run_directly, true);
                self.visit_body(&one.body);
                self.is_run_directly = before;
                one.elif_else_clauses.iter().for_each(|clause| walk_elif_else_clause(self, clause));
            }
            Stmt::TypeAlias(alias) => self.assign(&alias.name, &alias.value),
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, _: &'a Expr) {}
}

/// 클래스에 정의했지만, 첫 인자로 인스턴스나 클래스를 받지 않는 함수인지.
pub(in crate::actual_uses::python) fn is_static(function: &StmtFunctionDef) -> bool {
    let is_static = |expr: &Expr| dotted(expr).is_some_and(|names| names == ["staticmethod"]);
    function.decorator_list.iter().any(|one| is_static(&one.expression))
}

/// 대입한 것이 타입이라고 밝히는 어노테이션인지.
fn is_type_alias(annotation: &Expr) -> bool {
    dotted(annotation).is_some_and(|names| names.last().is_some_and(|name| name == "TypeAlias"))
}
