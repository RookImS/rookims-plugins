//! 파일이 점 없이 적은 모듈마다 어떤 이름을 가져가는지 모은다.

use std::collections::{BTreeSet, HashMap, HashSet};

use ruff_python_ast::visitor::{Visitor, walk_except_handler, walk_expr, walk_parameter, walk_pattern, walk_stmt};
use ruff_python_ast::{ExceptHandler, Expr, Identifier, Parameter, Pattern, Stmt};

use crate::actual_uses::python::source::bound_names::{ModuleName, captured_name, dotted};

/// 점 없이 적은 모듈의 이름마다, 거기에서 가져가는 이름. `from a import b`의 `b`와, `import a`로 불러온 모듈의 속성 `a.b`의 `b`다.
#[derive(Default)]
pub(in crate::actual_uses::python) struct TakenNames(HashMap<Vec<String>, BTreeSet<String>>);

impl TakenNames {
    pub(in crate::actual_uses::python) fn of_module(body: &[Stmt]) -> Self {
        let mut found = Collector::default();
        found.visit_body(body);
        found.finish()
    }

    /// `module`에서 가져가는 이름.
    pub(in crate::actual_uses::python) fn of(&self, module: &[String]) -> impl Iterator<Item = &str> {
        self.0.get(module).into_iter().flatten().map(String::as_str)
    }
}

#[derive(Default)]
struct Collector<'a> {
    taken: TakenNames,
    /// `import`로 모듈에 붙인 이름.
    modules: HashMap<&'a str, Vec<String>>,
    /// 다른 것에도 붙인 이름. 범위마다 나누지 않고 모으므로, 이런 이름의 속성은 무엇의 속성인지 알 수 없다.
    others: HashSet<&'a str>,
    /// `a.b.c`처럼 이름에서 시작하는 속성.
    attributes: Vec<&'a Expr>,
}

impl Collector<'_> {
    fn finish(mut self) -> TakenNames {
        for names in self.attributes.into_iter().filter_map(dotted) {
            if self.others.contains(&*names[0]) {
                continue;
            }
            let Some(mut from) = self.modules.get(&*names[0]).cloned() else { continue };
            for name in &names[1..] {
                self.taken.0.entry(from.clone()).or_default().insert(name.clone());
                from.push(name.clone());
            }
        }
        self.taken
    }
}

impl<'a> Visitor<'a> for Collector<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(import) => {
                for alias in &import.names {
                    let path = ModuleName::absolute(&alias.name).path;
                    // `import a.b`는 `a`에 이름을 붙인다.
                    let (name, module) = match &alias.asname {
                        Some(name) => (name.as_str(), path),
                        None => (alias.name.split('.').next().unwrap_or_default(), path[..1].to_vec()),
                    };
                    if self.modules.get(name).is_some_and(|known| *known != module) {
                        self.others.insert(name);
                    }
                    self.modules.insert(name, module);
                }
            }
            Stmt::ImportFrom(import) => {
                for alias in import.names.iter().filter(|alias| &alias.name != "*") {
                    self.others.insert(alias.asname.as_ref().unwrap_or(&alias.name));
                    if import.level == 0 {
                        let taken = self.taken.0.entry(ModuleName::of(import).path).or_default();
                        taken.insert(alias.name.to_string());
                    }
                }
            }
            Stmt::FunctionDef(function) => {
                self.others.insert(&function.name);
            }
            Stmt::ClassDef(class) => {
                self.others.insert(&class.name);
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) if !name.ctx.is_load() => {
                self.others.insert(&name.id);
            }
            Expr::Attribute(attribute) if attribute.ctx.is_load() && starts_with_name(&attribute.value) => {
                self.attributes.push(expr);
            }
            _ => walk_expr(self, expr),
        }
    }

    fn visit_parameter(&mut self, parameter: &'a Parameter) {
        self.others.insert(&parameter.name);
        walk_parameter(self, parameter);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(one) = handler;
        self.others.extend(one.name.iter().map(Identifier::as_str));
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        self.others.extend(captured_name(pattern).map(Identifier::as_str));
        walk_pattern(self, pattern);
    }
}

/// `a`나 `a.b`처럼 이름과 속성만으로 된 식인지.
fn starts_with_name(expr: &Expr) -> bool {
    match expr {
        Expr::Name(_) => true,
        Expr::Attribute(attribute) => starts_with_name(&attribute.value),
        _ => false,
    }
}
