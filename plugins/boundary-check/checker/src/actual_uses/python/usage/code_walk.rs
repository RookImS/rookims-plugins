//! 파일을 처음부터 끝까지 훑으며, 다른 파일이나 라이브러리를 쓰는 곳을 찾는다.

use std::borrow::Cow;
use std::collections::{BTreeSet, HashSet};
use std::num::NonZeroU32;

use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt, walk_type_param};
use ruff_python_ast::{
    Comprehension, Expr, FStringPartRef, InterpolatedStringElement, Stmt, StmtAssign, StmtClassDef, StmtFunctionDef,
    TypeParam,
};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::names::definitions::{Definitions, Target};
use crate::actual_uses::python::names::module_files::{Module, ModuleFiles};
use crate::actual_uses::python::source::bound_names::{BoundNames, ModuleName, Origin, dotted};
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::usage::recorder::{FileFindings, Recorder};
use crate::actual_uses::python::usage::state_names::StateNames;
use crate::actual_uses::python::usage::type_texts::Place;

/// 픽스처를 함께 쓰려고 pytest가 스스로 불러오는 파일.
const SHARED_FIXTURES: &str = "conftest.py";
/// 다른 이름을 대입한 이름을 따라가는 깊이. `x = x.y`처럼 자기를 가리키는 것에서 멈추게 한다.
pub(super) const ALIAS_DEPTH: usize = 8;

/// `source`에서 쓰는 것과, `state_names`가 나오는 곳을 모두 찾는다.
pub(in crate::actual_uses::python) fn findings<'a>(
    source: &'a SourceFile,
    modules: &'a ModuleFiles,
    definitions: &'a Definitions<'a>,
    state_names: &'a StateNames<'a>,
) -> FileFindings {
    let mut walk = CodeWalk {
        source,
        modules,
        definitions,
        recorder: Recorder::new(&source.path, definitions, state_names),
        scopes: Vec::new(),
        module_names: HashSet::new(),
        place: Place::Value,
        text_line: None,
    };
    if let Some(names) = definitions.names(&source.path) {
        walk.scopes.push(Scope { names: Cow::Borrowed(names), is_class: false });
    }
    walk.visit_body(source.body());
    if let Some(at) = definitions.unreadable_exports(&source.path) {
        let reason = "which names `__all__` holds is decided at run time";
        walk.recorder.unresolved(source.line(at), reason.to_owned());
    }
    walk.recorder.finish()
}

struct Scope<'a> {
    names: Cow<'a, BoundNames>,
    /// 클래스의 몸에서 묶은 이름은 그 안의 함수에서 보이지 않는다.
    is_class: bool,
}

pub(super) struct CodeWalk<'a> {
    pub(super) source: &'a SourceFile,
    pub(super) modules: &'a ModuleFiles,
    pub(super) definitions: &'a Definitions<'a>,
    pub(super) recorder: Recorder<'a>,
    /// 바깥 범위부터 안쪽 범위까지.
    scopes: Vec<Scope<'a>>,
    /// 지금까지 나온 임포트 문이 프로젝트의 모듈에 붙인 이름.
    module_names: HashSet<String>,
    /// 지금 보는 식이 놓인 자리.
    pub(super) place: Place,
    /// 글로 적은 타입을 읽는 동안, 그 글이 있는 줄.
    pub(super) text_line: Option<NonZeroU32>,
}

/// 점으로 이은 이름과, 그 이름이 가리키는 것.
pub(super) struct Named {
    pub(super) names: Vec<String>,
    pub(super) targets: BTreeSet<Target>,
}

impl CodeWalk<'_> {
    pub(super) fn line(&self, offset: TextSize) -> NonZeroU32 {
        self.text_line.unwrap_or_else(|| self.source.line(offset))
    }

    pub(super) fn record(&mut self, line: NonZeroU32, targets: BTreeSet<Target>) {
        for target in targets {
            self.recorder.target(line, &target);
        }
    }

    /// 안쪽 범위부터 찾은, `name`을 묶은 범위의 깊이와 출처. 모듈의 범위는 깊이가 0이다.
    fn binding(&self, name: &str) -> Option<(usize, &[Origin])> {
        let innermost = self.scopes.len().checked_sub(1)?;
        let visible = self.scopes.iter().enumerate().rev().filter(|(at, scope)| !scope.is_class || *at == innermost);
        visible.into_iter().find_map(|(at, scope)| Some((at, scope.names.get(name)?)))
    }

    pub(super) fn is_bound(&self, name: &str) -> bool {
        self.binding(name).is_some()
    }

    /// 점으로 이은 이름이 가리키는 것. 이 파일의 값이나 내장된 이름이면 비어 있다.
    pub(super) fn resolve(&self, names: &[String], depth: usize) -> BTreeSet<Target> {
        let Some((first, rest)) = names.split_first() else { return BTreeSet::new() };
        let own = Module::File(self.source.path.clone());
        let targets: BTreeSet<Target> = match self.binding(first) {
            Some((_, origins)) => {
                let imported = |origin: &Origin| match origin {
                    Origin::Module(_) | Origin::Member { .. } => {
                        self.definitions.imported(&self.source.path, first, origin)
                    }
                    Origin::Alias(names) if depth > 0 => self.resolve(names, depth - 1),
                    Origin::Code | Origin::Value | Origin::Alias(_) => BTreeSet::new(),
                };
                origins.iter().flat_map(imported).collect()
            }
            None if self.has_stars() => {
                let found = self.definitions.member(&own, first).into_iter();
                found.filter(|target| !matches!(target, Target::Unknown { .. })).collect()
            }
            None => BTreeSet::new(),
        };
        targets.into_iter().flat_map(|target| self.definitions.attributes(target, rest)).collect()
    }

    fn has_stars(&self) -> bool {
        self.definitions.names(&self.source.path).is_some_and(|names| !names.stars.is_empty())
    }

    /// 이름이나 `a.b.c`처럼 점으로 이은 이름이면, 그 이름과 가리키는 것.
    pub(super) fn named(&self, expr: &Expr) -> Option<Named> {
        dotted(expr).map(|names| self.find(names))
    }

    pub(super) fn find(&self, names: Vec<String>) -> Named {
        let targets = self.resolve(&names, ALIAS_DEPTH);
        Named { names, targets }
    }

    /// 이름이나 `a.b.c`를 쓰는 곳. 임포트한 이름을 그대로 쓰는 것은 임포트 문에서 이미 적었다.
    pub(super) fn name(&mut self, Named { names, targets }: Named, line: NonZeroU32) {
        // 모듈의 이름만 적은 것은 그 모듈을 값으로 쓰는 것이다.
        if names.len() > 1 || !self.is_bound(&names[0]) || self.module_names.contains(&names[0]) {
            if targets.iter().any(|target| !matches!(target, Target::Library(_))) {
                self.pass_modules(&names);
            }
            self.record(line, targets);
        }
        self.own_name(&names[0], line);
    }

    /// 이 파일이 정의한 이름이면, 소유하는 상태의 이름인지 본다.
    fn own_name(&mut self, name: &str, line: NonZeroU32) {
        let is_own = |origin: &Origin| matches!(origin, Origin::Code | Origin::Value | Origin::Alias(_));
        if self.binding(name).is_some_and(|(depth, origins)| depth == 0 && origins.iter().any(is_own)) {
            self.recorder.name(line, name);
        }
    }

    /// `a.b.c`에서 `c`에 이르려고 거친 모듈을 적는다.
    fn pass_modules(&mut self, names: &[String]) {
        for length in 1..names.len() {
            for target in self.resolve(&names[..length], ALIAS_DEPTH) {
                if let Target::Module(Module::File(file)) = target {
                    self.recorder.pass(file);
                }
            }
        }
    }

    /// 임포트 문이 `targets`에 `name`이라는 이름을 붙인다고 적는다.
    fn import(&mut self, line: NonZeroU32, name: &str, targets: BTreeSet<Target>) {
        for target in targets {
            if matches!(target, Target::Module(_)) {
                self.module_names.insert(name.to_owned());
            }
            self.recorder.import(line, &target);
        }
    }

    fn function(&mut self, function: &StmtFunctionDef) {
        self.own_name(&function.name, self.line(function.name.start()));
        function.decorator_list.iter().for_each(|one| self.visit_decorator(one));
        // 인자의 타입과 기본값, 반환 타입은 함수의 바깥에서 계산한다.
        self.visit_parameters(&function.parameters);
        if let Some(returns) = &function.returns {
            self.visit_annotation(returns);
        }
        if let Some(parameters) = &function.type_params {
            self.visit_type_params(parameters);
        }
        let is_fixture = function.decorator_list.iter().any(|one| {
            let called = one.expression.as_call_expr().map_or(&one.expression, |call| &*call.func);
            dotted(called).is_some_and(|names| names.last().is_some_and(|last| last == "fixture"))
        });
        if is_fixture || function.name.starts_with("test") {
            for parameter in &*function.parameters {
                self.fixture(parameter.name(), self.line(parameter.start()));
            }
        }
        self.inside(BoundNames::of_function(Some(&function.parameters), &function.body), false, |walk| {
            walk.visit_body(&function.body);
        });
    }

    fn class(&mut self, class: &StmtClassDef) {
        self.own_name(&class.name, self.line(class.name.start()));
        class.decorator_list.iter().for_each(|one| self.visit_decorator(one));
        if let Some(parameters) = &class.type_params {
            self.visit_type_params(parameters);
        }
        if let Some(arguments) = &class.arguments {
            self.visit_arguments(arguments);
        }
        self.inside(BoundNames::of_class(&class.body), true, |walk| walk.visit_body(&class.body));
    }

    /// `x = a.b`처럼 이름만 새로 붙이는 대입이면, 붙인 것의 이름. `x`를 쓰는 곳에서 따라간다. 클래스 안에서 붙인 이름은 `self.x`로 쓰므로
    /// 따라갈 수 없다.
    fn alias(&self, assign: &StmtAssign) -> Option<Named> {
        let in_class = self.scopes.last().is_some_and(|scope| scope.is_class);
        if in_class || !assign.targets.iter().all(Expr::is_name_expr) { None } else { self.named(&assign.value) }
    }

    /// 부르거나 비교하는 것처럼, 그 자리에서만 쓰고 다른 곳에 넘기지 않는 식.
    fn visit_in_place(&mut self, expr: &Expr) {
        match self.named(expr) {
            Some(named) => self.name(named, self.line(expr.start())),
            None => self.visit_expr(expr),
        }
    }

    fn comprehension(&mut self, generators: &[Comprehension], expr: &Expr) {
        // 첫 대상은 바깥에서 계산한다.
        if let Some(first) = generators.first() {
            self.visit_expr(&first.iter);
        }
        self.inside(BoundNames::of_comprehension(generators), false, |walk| walk_expr(walk, expr));
    }

    fn inside(&mut self, names: BoundNames, is_class: bool, walk: impl FnOnce(&mut Self)) {
        self.scopes.push(Scope { names: Cow::Owned(names), is_class });
        walk(self);
        self.scopes.pop();
    }

    /// 테스트나 픽스처의 인자로 받는 픽스처. 이 파일에 없으면, 위쪽 디렉터리의 `conftest.py` 가운데 가장 가까운 것에서 온다.
    pub(super) fn fixture(&mut self, name: &str, line: NonZeroU32) {
        let in_file = self.definitions.names(&self.source.path);
        if in_file.is_some_and(|names| names.fixture(name).is_some() || names.get(name).is_some()) {
            return;
        }
        for directory in self.source.path.ancestors() {
            let file = directory.file(SHARED_FIXTURES);
            let Some(names) = self.definitions.names(&file) else { continue };
            let defined = names.fixture(name).map_or(name, |function| function);
            if names.get(defined).is_some() {
                let targets = self.definitions.member(&Module::File(file), defined).into_iter();
                let targets = targets.filter(|target| matches!(target, Target::Defined { .. })).collect();
                return self.record(line, targets);
            }
        }
    }
}

impl<'ast> Visitor<'ast> for CodeWalk<'_> {
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        match stmt {
            Stmt::FunctionDef(function) => self.function(function),
            Stmt::ClassDef(class) => self.class(class),
            Stmt::Import(import) => {
                for alias in &import.names {
                    let target = self.definitions.module(&self.source.path, &ModuleName::absolute(&alias.name));
                    // `import a.b`는 `a`에 이름을 붙인다.
                    let top = alias.name.split_once('.').map_or(&*alias.name, |(top, _)| top);
                    let bound = alias.asname.as_ref().map_or(top, |name| name.as_str());
                    self.import(self.line(alias.start()), bound, [target].into());
                }
            }
            Stmt::ImportFrom(import) => {
                let from = ModuleName::of(import);
                for alias in &import.names {
                    let line = self.line(alias.start());
                    if &alias.name == "*" {
                        let target = self.definitions.module(&self.source.path, &from);
                        self.recorder.target(line, &target);
                    } else {
                        let origin = Origin::Member { from: from.clone(), name: alias.name.to_string() };
                        let targets = self.definitions.imported(&self.source.path, &alias.name, &origin);
                        self.import(line, alias.asname.as_ref().unwrap_or(&alias.name), targets);
                    }
                }
            }
            Stmt::Assign(assign) if let Some(named) = self.alias(assign) => {
                assign.targets.iter().for_each(|target| self.visit_expr(target));
                self.name(named, self.line(assign.value.start()));
            }
            Stmt::TypeAlias(alias) => {
                self.visit_in(Place::Type, &alias.value);
                alias.type_params.iter().for_each(|parameters| self.visit_type_params(parameters));
                self.visit_expr(&alias.name);
            }
            Stmt::AnnAssign(assign) if self.is_type_alias(&assign.annotation) => {
                self.visit_expr(&assign.target);
                self.visit_annotation(&assign.annotation);
                assign.value.iter().for_each(|value| self.visit_in(Place::Type, value));
            }
            // 문자열만 있는 문장은 설명이라 아무것도 쓰지 않는다.
            Stmt::Expr(one) if one.value.is_string_literal_expr() => {}
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_annotation(&mut self, expr: &'ast Expr) {
        self.visit_in(Place::Type, expr);
    }

    fn visit_type_param(&mut self, parameter: &'ast TypeParam) {
        let before = std::mem::replace(&mut self.place, Place::Type);
        walk_type_param(self, parameter);
        self.place = before;
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        let line = self.line(expr.start());
        if let Some(named) = self.named(expr) {
            if self.place != Place::Type && is_read(expr) {
                self.loader_as_value(&named, line);
            }
            return self.name(named, line);
        }
        match expr {
            Expr::StringLiteral(text) => self.string(text.value.to_str(), line),
            Expr::FString(text) => {
                let parts = text.value.iter().map(|part| match part {
                    FStringPartRef::Literal(literal) => literal.value.to_string(),
                    FStringPartRef::FString(one) => with_gaps(&one.elements),
                });
                self.recorder.text(line, &parts.collect::<String>());
                walk_expr(self, expr);
            }
            Expr::TString(text) => {
                let parts = text.value.iter().map(|one| with_gaps(&one.elements));
                self.recorder.text(line, &parts.collect::<String>());
                walk_expr(self, expr);
            }
            Expr::Subscript(subscript) => self.subscript(subscript),
            Expr::Call(call) => {
                let function = self.named(&call.func);
                let types = function.as_ref().and_then(Named::type_arguments);
                match function {
                    Some(function) => {
                        self.call(call, &function);
                        self.name(function, line);
                    }
                    None => self.visit_expr(&call.func),
                }
                self.arguments(&call.arguments, types);
            }
            Expr::Compare(comparison) => comparison.operands.iter().for_each(|one| self.visit_in_place(one)),
            Expr::Lambda(lambda) => {
                self.inside(BoundNames::of_function(lambda.parameters.as_deref(), &[]), false, |walk| {
                    walk_expr(walk, expr);
                });
            }
            Expr::ListComp(one) => self.comprehension(&one.generators, expr),
            Expr::SetComp(one) => self.comprehension(&one.generators, expr),
            Expr::DictComp(one) => self.comprehension(&one.generators, expr),
            Expr::Generator(one) => self.comprehension(&one.generators, expr),
            _ => walk_expr(self, expr),
        }
    }
}

/// 이름이나 속성에 대입하거나 지우는 것이 아니라, 거기에 든 값을 읽는지.
fn is_read(expr: &Expr) -> bool {
    match expr {
        Expr::Name(name) => name.ctx.is_load(),
        Expr::Attribute(attribute) => attribute.ctx.is_load(),
        _ => true,
    }
}

/// 값을 끼워 넣는 문자열에서, 끼워 넣는 자리를 `{}`로 바꾼 글.
fn with_gaps(elements: &[InterpolatedStringElement]) -> String {
    let text = |element: &InterpolatedStringElement| match element {
        InterpolatedStringElement::Literal(literal) => literal.value.to_string(),
        InterpolatedStringElement::Interpolation(_) => "{}".to_owned(),
    };
    elements.iter().map(text).collect()
}
