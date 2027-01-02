//! 모듈, 함수, 클래스가 저마다 묶은 이름과, 그 이름이 어디에서 왔는지.
//!
//! Python은 한 범위 안의 어디에서 묶었든 그 범위 전체에서 같은 이름으로 보므로, 쓰는 곳을 보기 전에 범위마다 먼저 모은다.

use std::collections::{BTreeSet, HashMap};

use ruff_python_ast::visitor::{Visitor, walk_except_handler, walk_expr, walk_pattern, walk_stmt};
use ruff_python_ast::{
    Comprehension, Decorator, ExceptHandler, Expr, Identifier, Parameters, Pattern, Stmt, StmtFunctionDef, StmtImport,
    StmtImportFrom,
};
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::actual_uses::python::source::exported_names::ExportedNames;

/// 코드에 적은 모듈의 이름. `from ..a.b import c`이면 `level`은 2, `path`는 `a`, `b`다.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(in crate::actual_uses::python) struct ModuleName {
    /// 앞에 적은 점의 수. 0이면 기준 디렉터리에서 찾는다.
    pub(in crate::actual_uses::python) level: u32,
    pub(in crate::actual_uses::python) path: Vec<String>,
}

/// 이름이 가리키는 것이 어디에서 왔는지.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::python) enum Origin {
    /// 여기에서 `def`나 `class`로 정의했다.
    Code,
    /// 여기에서 만든 값.
    Value,
    /// 모듈을 불러왔다.
    Module(ModuleName),
    /// 모듈에서 이름을 가져왔다.
    Member { from: ModuleName, name: String },
    /// `x = a.b`처럼, 점으로 이은 다른 이름을 그대로 대입했다. `at`은 그 이름을 적은 자리다.
    Alias { names: Vec<String>, at: TextSize },
}

/// 한 범위에서 묶은 이름.
#[derive(Clone, Debug, Default)]
pub(in crate::actual_uses::python) struct BoundNames {
    origins: HashMap<String, Vec<Origin>>,
    /// 이름마다, 처음 바인딩하는 문장에서 그 이름을 아직 쓸 수 없는 범위. 문장의 안쪽을 본 뒤에 바인딩하는 이름이면(예: `except … as
    /// error`), 안쪽의 마지막 문장의 범위다.
    binding: HashMap<String, TextRange>,
    /// `from a import *`로 이름을 모두 가져온 모듈.
    pub(in crate::actual_uses::python) stars: Vec<ModuleName>,
    /// 모듈이 `__all__`로 내보내는 이름.
    pub(in crate::actual_uses::python) exported: ExportedNames,
    /// 픽스처의 이름과 그것을 정의한 함수의 이름.
    fixtures: HashMap<String, String>,
}

impl BoundNames {
    pub(in crate::actual_uses::python) fn of_module(body: &[Stmt]) -> Self {
        let mut found = Collector::default();
        found.visit_body(body);
        // 함수 안에서 `global`로 묶은 이름은 모듈의 이름이다.
        for name in std::mem::take(&mut found.globals_in_functions) {
            found.names.origins.entry(name).or_insert_with(|| vec![Origin::Value]);
        }
        found.names.exported = ExportedNames::of_module(body);
        found.names
    }

    pub(in crate::actual_uses::python) fn of_function(parameters: Option<&Parameters>, body: &[Stmt]) -> Self {
        let mut found = Collector::default();
        for parameter in parameters.into_iter().flat_map(Parameters::iter) {
            found.bind(parameter.name(), Origin::Value);
        }
        found.visit_body(body);
        found.finish()
    }

    pub(in crate::actual_uses::python) fn of_class(body: &[Stmt]) -> Self {
        let mut found = Collector::default();
        found.visit_body(body);
        found.finish()
    }

    /// docstring 하나에 적은 예시들이 차례로 묶는 이름.
    pub(in crate::actual_uses::python) fn of_examples<'c>(examples: impl Iterator<Item = &'c [Stmt]>) -> Self {
        let mut found = Collector::default();
        examples.for_each(|body| found.visit_body(body));
        found.finish()
    }

    pub(in crate::actual_uses::python) fn of_comprehension(generators: &[Comprehension]) -> Self {
        let mut found = Collector::default();
        for generator in generators {
            found.bind_target(&generator.target);
        }
        found.names
    }

    pub(in crate::actual_uses::python) fn get(&self, name: &str) -> Option<&[Origin]> {
        self.origins.get(name).map(Vec::as_slice)
    }

    /// `name`을 처음 바인딩하는 문장에서, 그 이름을 아직 쓸 수 없는 범위.
    pub(in crate::actual_uses::python) fn binding(&self, name: &str) -> Option<TextRange> {
        self.binding.get(name).copied()
    }

    /// `name`이라는 픽스처를 정의한 함수의 이름.
    pub(in crate::actual_uses::python) fn fixture(&self, name: &str) -> Option<&str> {
        self.fixtures.get(name).map(String::as_str)
    }
}

/// `__name__`처럼 앞뒤가 밑줄 둘인 이름. 언어가 뜻을 정한 이름이라 숨긴 것이 아니다.
pub(in crate::actual_uses::python) fn is_dunder(name: &str) -> bool {
    name.len() > 4 && name.starts_with("__") && name.ends_with("__")
}

/// `a.b.c`처럼 이름과 속성만으로 된 식을 낱말로 나눈 것.
pub(in crate::actual_uses::python) fn dotted(expr: &Expr) -> Option<Vec<String>> {
    match expr {
        Expr::Name(name) => Some(vec![name.id.to_string()]),
        Expr::Attribute(attribute) => {
            let mut names = dotted(&attribute.value)?;
            names.push(attribute.attr.to_string());
            Some(names)
        }
        _ => None,
    }
}

#[derive(Default)]
struct Collector {
    names: BoundNames,
    /// `global`이나 `nonlocal`로, 바깥 범위의 것이라고 밝힌 이름.
    outer: BTreeSet<String>,
    globals_in_functions: BTreeSet<String>,
    /// 지금 보는 문장에서, 바인딩하는 이름을 아직 쓸 수 없는 범위.
    binding: TextRange,
}

impl Collector {
    fn finish(mut self) -> BoundNames {
        for name in &self.outer {
            self.names.origins.remove(name);
        }
        self.names
    }

    fn bind(&mut self, name: &str, origin: Origin) {
        self.names.binding.entry(name.to_owned()).or_insert(self.binding);
        let origins = self.names.origins.entry(name.to_owned()).or_default();
        if !origins.contains(&origin) {
            origins.push(origin);
        }
    }

    /// 대입하는 자리에 적은 이름을 모두 묶는다. 속성이나 원소에 대입하는 것은 이름을 묶지 않는다.
    fn bind_target(&mut self, target: &Expr) {
        match target {
            Expr::Name(name) => self.bind(&name.id, Origin::Value),
            Expr::Starred(starred) => self.bind_target(&starred.value),
            Expr::Tuple(tuple) => tuple.elts.iter().for_each(|one| self.bind_target(one)),
            Expr::List(list) => list.elts.iter().for_each(|one| self.bind_target(one)),
            _ => {}
        }
    }

    /// `target = value`를 묶는다.
    fn assign(&mut self, target: &Expr, value: &Expr) {
        match (target, dotted(value)) {
            (Expr::Name(name), Some(names)) => self.bind(&name.id, Origin::Alias { names, at: value.start() }),
            _ => self.bind_target(target),
        }
    }

    fn import(&mut self, import: &StmtImport) {
        for alias in &import.names {
            let path: Vec<String> = alias.name.split('.').map(str::to_owned).collect();
            match &alias.asname {
                Some(name) => self.bind(name, Origin::Module(ModuleName { level: 0, path })),
                // `import a.b`는 `a`만 묶는다.
                None => self.bind(&path[0].clone(), Origin::Module(ModuleName { level: 0, path: path[..1].to_vec() })),
            }
        }
    }

    fn import_from(&mut self, import: &StmtImportFrom) {
        let from = ModuleName::of(import);
        for alias in &import.names {
            if &alias.name == "*" {
                self.names.stars.push(from.clone());
            } else {
                let name = alias.name.to_string();
                self.bind(alias.asname.as_ref().unwrap_or(&alias.name), Origin::Member { from: from.clone(), name });
            }
        }
    }

    fn function(&mut self, function: &StmtFunctionDef) {
        self.bind(&function.name, Origin::Code);
        if let Some(name) = function.decorator_list.iter().find_map(|one| fixture_name(one, &function.name)) {
            self.names.fixtures.insert(name, function.name.to_string());
        }
        let mut inside = Globals::default();
        inside.visit_body(&function.body);
        self.globals_in_functions.extend(inside.0);
    }
}

impl ModuleName {
    pub(in crate::actual_uses::python) fn of(import: &StmtImportFrom) -> Self {
        let path = import.module.as_ref().map_or_else(Vec::new, |name| name.split('.').map(str::to_owned).collect());
        Self { level: import.level, path }
    }

    /// 이 모듈의 하위 모듈 `name`.
    fn member(&self, name: &str) -> Self {
        Self {
            level: self.level,
            path: self.path.iter().map(String::as_str).chain([name]).map(str::to_owned).collect(),
        }
    }

    pub(in crate::actual_uses::python) fn absolute(text: &str) -> Self {
        Self { level: 0, path: text.split('.').map(str::to_owned).collect() }
    }
}

/// 안쪽 함수와 클래스는 이름만 묶고 들어가지 않는다. 그 안의 이름은 다른 범위의 것이다.
impl<'a> Visitor<'a> for Collector {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        self.binding = until_bound(stmt);
        match stmt {
            Stmt::FunctionDef(function) => return self.function(function),
            Stmt::ClassDef(class) => return self.bind(&class.name, Origin::Code),
            Stmt::Import(import) => self.import(import),
            Stmt::ImportFrom(import) => self.import_from(import),
            Stmt::Global(global) => self.outer.extend(global.names.iter().map(ToString::to_string)),
            Stmt::Nonlocal(nonlocal) => self.outer.extend(nonlocal.names.iter().map(ToString::to_string)),
            Stmt::Assign(assign) => assign.targets.iter().for_each(|target| self.assign(target, &assign.value)),
            Stmt::AnnAssign(assign) => match &assign.value {
                Some(value) => self.assign(&assign.target, value),
                None => self.bind_target(&assign.target),
            },
            Stmt::TypeAlias(alias) => self.assign(&alias.name, &alias.value),
            Stmt::For(one) => self.bind_target(&one.target),
            Stmt::With(with) => {
                with.items
                    .iter()
                    .filter_map(|item| item.optional_vars.as_deref())
                    .for_each(|one| self.bind_target(one));
            }
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Named(named) => self.assign(&named.target, &named.value),
            Expr::Lambda(_) => return,
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_except_handler(&mut self, handler: &'a ExceptHandler) {
        let ExceptHandler::ExceptHandler(one) = handler;
        if let Some(name) = &one.name {
            self.bind(name, Origin::Value);
        }
        walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        if let Some(name) = captured_name(pattern) {
            self.bind(name, Origin::Value);
        }
        walk_pattern(self, pattern);
    }
}

/// `stmt`가 바인딩하는 이름을 아직 쓸 수 없는 범위. 문장이 끝나야 쓸 수 있고, 본문이 딸린 문장이면 본문에서부터 쓸 수 있다. 함수와 클래스의
/// 이름은 정의를 마쳐야 쓸 수 있다.
fn until_bound(stmt: &Stmt) -> TextRange {
    let body = match stmt {
        Stmt::For(one) => one.body.first(),
        Stmt::While(one) => one.body.first(),
        Stmt::If(one) => one.body.first(),
        Stmt::With(one) => one.body.first(),
        Stmt::Match(one) => one.cases.first().and_then(|case| case.body.first()),
        _ => None,
    };
    TextRange::new(stmt.start(), body.map_or_else(|| stmt.end(), Ranged::start))
}

/// `case` 문의 패턴이 바로 묶는 이름. 안쪽의 패턴이 묶는 것은 넣지 않는다.
pub(super) fn captured_name(pattern: &Pattern) -> Option<&Identifier> {
    match pattern {
        Pattern::MatchAs(one) => one.name.as_ref(),
        Pattern::MatchStar(one) => one.name.as_ref(),
        Pattern::MatchMapping(one) => one.rest(),
        _ => None,
    }
}

/// 함수 안에서 `global`로 밝힌 이름.
#[derive(Default)]
struct Globals(BTreeSet<String>);

impl<'a> Visitor<'a> for Globals {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        if let Stmt::Global(global) = stmt {
            self.0.extend(global.names.iter().map(ToString::to_string));
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, _: &'a Expr) {}
}

/// 픽스처로 만드는 데코레이터면 픽스처의 이름. `name`을 따로 적지 않으면 함수의 이름이다.
fn fixture_name(decorator: &Decorator, function: &str) -> Option<String> {
    let (called, named) = match &decorator.expression {
        Expr::Call(call) => (&*call.func, call.arguments.find_keyword("name")),
        other => (other, None),
    };
    if dotted(called)?.last()? != "fixture" {
        return None;
    }
    let written = named.and_then(|keyword| keyword.value.as_string_literal_expr());
    Some(written.map_or_else(|| function.to_owned(), |text| text.value.to_str().to_owned()))
}

/// `body`의 어디에서든 불러오는 모듈의 이름. `from a import b`의 `b`도 모듈일 수 있으므로 `a.b`까지 돌려준다.
pub(in crate::actual_uses::python) fn imported_modules(body: &[Stmt]) -> Vec<ModuleName> {
    let mut found = Imports::default();
    found.visit_body(body);
    found.0
}

#[derive(Default)]
struct Imports(Vec<ModuleName>);

impl<'a> Visitor<'a> for Imports {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Import(import) => self.0.extend(import.names.iter().map(|alias| ModuleName::absolute(&alias.name))),
            Stmt::ImportFrom(import) => {
                let from = ModuleName::of(import);
                let members = import.names.iter().filter(|alias| &alias.name != "*");
                self.0.extend(members.map(|alias| from.member(&alias.name)));
                self.0.push(from);
            }
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_expr(&mut self, _: &'a Expr) {}
}
