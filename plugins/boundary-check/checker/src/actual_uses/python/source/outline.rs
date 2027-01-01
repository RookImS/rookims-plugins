//! 파일의 모듈과 클래스에 정의한 이름마다, 무엇으로 정의했는지.

use std::collections::BTreeMap;

use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtClassDef, StmtFunctionDef};
use ruff_text_size::{Ranged, TextSize};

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
pub(in crate::actual_uses::python) struct Outline<'a>(BTreeMap<String, Vec<Definition<'a>>>);

impl<'a> Outline<'a> {
    pub(in crate::actual_uses::python) fn of(body: &'a [Stmt]) -> Self {
        let mut reader = Reader::default();
        reader.visit_body(body);
        reader.outline
    }

    /// `path`를 정의한 것. 조건에 따라 다르게 정의하면 여럿이다.
    pub(in crate::actual_uses::python) fn get(&self, path: &str) -> &[Definition<'a>] {
        self.0.get(path).map_or(&[], Vec::as_slice)
    }

    /// `path`가 클래스이면 그 정의.
    pub(in crate::actual_uses::python) fn class(&self, path: &str) -> Option<&'a StmtClassDef> {
        self.get(path).iter().find_map(|one| if let Definition::Class(class) = one { Some(*class) } else { None })
    }

    /// `path`에 대입한 식.
    pub(in crate::actual_uses::python) fn values(&self, path: &str) -> Vec<&'a Expr> {
        let value = |one: &Definition<'a>| if let Definition::Value(value) = one { Some(*value) } else { None };
        self.get(path).iter().filter_map(value).collect()
    }

    pub(in crate::actual_uses::python) fn definitions(&self) -> impl Iterator<Item = Definition<'a>> {
        self.0.values().flatten().copied()
    }

    pub(in crate::actual_uses::python) fn paths(&self) -> impl Iterator<Item = &str> {
        self.0.keys().map(String::as_str)
    }
}

#[derive(Default)]
struct Reader<'a> {
    outline: Outline<'a>,
    /// 지금 보는 클래스.
    within: Vec<&'a str>,
}

impl<'a> Reader<'a> {
    fn define(&mut self, name: &'a str, definition: Definition<'a>) {
        let path = [&self.within[..], &[name]].concat().join(".");
        self.outline.0.entry(path).or_default().push(definition);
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
            Stmt::FunctionDef(function) => self.define(&function.name, Definition::Function(function)),
            Stmt::ClassDef(class) => {
                self.define(&class.name, Definition::Class(class));
                self.within.push(&class.name);
                self.visit_body(&class.body);
                self.within.pop();
            }
            Stmt::Assign(assign) => assign.targets.iter().for_each(|target| self.assign(target, &assign.value)),
            Stmt::AnnAssign(assign) if is_type_alias(&assign.annotation) => {
                assign.value.iter().for_each(|value| self.assign(&assign.target, value));
            }
            Stmt::TypeAlias(alias) => self.assign(&alias.name, &alias.value),
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, _: &'a Expr) {}
}

/// 대입한 것이 타입이라고 밝히는 어노테이션인지.
fn is_type_alias(annotation: &Expr) -> bool {
    dotted(annotation).is_some_and(|names| names.last().is_some_and(|name| name == "TypeAlias"))
}
