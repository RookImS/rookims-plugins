//! 파일의 모듈과 클래스에 정의한 이름마다, 무엇으로 정의했는지.

use std::collections::BTreeMap;

use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::source::assignments::{
    FieldAssignment, Held, Holder, assignments, field_assignments, leaves_type_to_value,
};
use crate::actual_uses::python::source::bound_names::dotted;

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
}

/// 모듈과 클래스에 정의한 이름. 클래스의 안에 정의한 것은 클래스의 이름부터 점으로 잇는다(예: `Order.Status`). `if`나 `try`의 안에 적은
/// 것도 같은 범위에 정의한 것이고, 함수의 안에 정의한 것은 밖에서 부를 수 없어 넣지 않는다.
#[derive(Default)]
pub(in crate::actual_uses::python) struct Outline<'a> {
    definitions: BTreeMap<String, Vec<Definition<'a>>>,
    /// 타입을 적은 변수와 필드(예: `total: Money = …`)에 적은 타입.
    annotations: BTreeMap<String, Vec<&'a Expr>>,
    /// 변수와 필드에 담은 컨테이너에, 모듈이나 클래스의 본문에서 넣은 것(예: `totals["a"] = …`).
    put_in: BTreeMap<String, Vec<&'a Expr>>,
    /// 메서드에서 필드에 담은 것(예: `self.total = …`). 이름은 클래스의 이름부터 점으로 잇는다.
    fields: BTreeMap<String, Vec<FieldAssignment<'a>>>,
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

    /// 변수나 필드 `path`에 담은 컨테이너에, 본문에서 넣은 것. 담은 것이 컨테이너가 아니면 다른 뜻이다.
    pub(in crate::actual_uses::python) fn put_in(&self, path: &str) -> &[&'a Expr] {
        self.put_in.get(path).map_or(&[], Vec::as_slice)
    }

    /// 메서드에서 필드 `path`에 담은 것.
    pub(in crate::actual_uses::python) fn fields(&self, path: &str) -> &[FieldAssignment<'a>] {
        self.fields.get(path).map_or(&[], Vec::as_slice)
    }

    /// 모듈이나 클래스에 `path`라는 이름으로 정의하거나 담은 것이 있는지.
    pub(in crate::actual_uses::python) fn has(&self, path: &str) -> bool {
        !self.get(path).is_empty() || !self.annotations(path).is_empty() || !self.fields(path).is_empty()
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

    /// 클래스 `path`의 메서드에서 담은 필드의 이름.
    pub(in crate::actual_uses::python) fn fields_of(&self, path: &str) -> impl Iterator<Item = &str> {
        let start = format!("{path}.");
        let names = self.fields.range(start.clone()..).map(|(name, _)| name.as_str());
        let inside = names.map_while(move |name| name.strip_prefix(&start));
        inside.filter(|name| !name.contains('.'))
    }
}

#[derive(Default)]
struct Reader<'a> {
    outline: Outline<'a>,
    /// 지금 보는 클래스.
    within: Vec<&'a str>,
}

impl<'a> Reader<'a> {
    /// 모듈이나 클래스의 `body`를 읽는다.
    fn read(&mut self, body: &'a [Stmt]) {
        for (holder, held) in assignments(body) {
            if let (Holder::Name(name), Held::PutInto(value)) = (holder, held) {
                self.outline.put_in.entry(self.path(name)).or_default().push(value);
            }
        }
        self.visit_body(body);
    }

    fn path(&self, name: &'a str) -> String {
        [&self.within[..], &[name]].concat().join(".")
    }

    fn define(&mut self, name: &'a str, definition: Definition<'a>) {
        self.outline.definitions.entry(self.path(name)).or_default().push(definition);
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
                if !self.within.is_empty() && !is_static(function) {
                    for field in field_assignments(function) {
                        self.outline.fields.entry(self.path(field.name)).or_default().push(field);
                    }
                }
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
                    self.outline.annotations.entry(self.path(&name.id)).or_default().push(&assign.annotation);
                }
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
