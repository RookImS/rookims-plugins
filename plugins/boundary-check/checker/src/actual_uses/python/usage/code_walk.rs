//! 파일을 처음부터 끝까지 훑으며, 다른 파일이나 라이브러리를 쓰는 곳을 찾는다.

use std::collections::{BTreeSet, HashSet};
use std::num::NonZeroU32;

use ruff_python_ast::visitor::{Visitor, walk_body, walk_expr, walk_stmt, walk_type_param};
use ruff_python_ast::{
    Comprehension, ElifElseClause, Expr, MatchCase, Stmt, StmtAssign, StmtClassDef, StmtFunctionDef, TypeParam, UnaryOp,
};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::names::definitions::{Definitions, Target};
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::{BoundNames, ModuleName, Origin};
use crate::actual_uses::python::source::doc_examples::doc_examples;
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::python::usage::recorder::{FileFindings, Recorder};
use crate::actual_uses::python::usage::scopes::{ALIAS_DEPTH, Named, Scope, ScopeNames};
use crate::actual_uses::python::usage::showing::Showing;
use crate::actual_uses::python::usage::text_names::text_naming_no_code;
use crate::actual_uses::python::usage::value_exposures::ValueExposures;

/// `source`에서 쓰는 것과, 소유하는 상태의 이름이 나오는 곳을 모두 찾는다.
pub(in crate::actual_uses::python) fn findings<'a>(source: &'a SourceFile, project: &'a Project<'a>) -> FileFindings {
    let definitions = project.definitions;
    let outline = definitions.source(&source.path).map(|(_, outline)| outline);
    let docstrings = outline.map_or_else(Vec::new, |outline| doc_examples(source, outline));
    let mut walk = CodeWalk::new(source, project);
    walk.visit_body(source.body());
    if let Some(at) = definitions.unreadable_exports(&source.path) {
        let reason = "which names `__all__` holds is decided at run time";
        walk.recorder.unresolved(source.line(at), reason.to_owned());
    }
    if let Some(outline) = outline {
        ValueExposures { source, outline, project }.record(&mut walk.recorder);
    }
    let in_code = std::mem::replace(&mut walk.recorder, Recorder::new(&source.path, project));
    for examples in &docstrings {
        walk.doc_examples(examples);
    }
    in_code.finish().with_examples(&source.path, walk.recorder.finish().list)
}

pub(super) struct CodeWalk<'a> {
    pub(super) source: &'a SourceFile,
    pub(super) project: &'a Project<'a>,
    pub(super) definitions: &'a Definitions<'a>,
    pub(super) recorder: Recorder<'a>,
    /// 바깥 범위부터 안쪽 범위까지.
    pub(super) scopes: Vec<Scope<'a>>,
    /// 지금까지 나온 임포트 문이 프로젝트의 모듈에 붙인 이름.
    module_names: HashSet<String>,
    /// 지금 보는 식이 놓인 자리.
    pub(super) place: Place,
    /// 지금 보는 문장이 시작하는 자리. 문장을 차례로 보고 있지 않으면 없다.
    pub(super) at: Option<TextSize>,
    /// 글로 적은 타입을 읽는 동안, 그 글이 있는 줄.
    pub(super) text_line: Option<NonZeroU32>,
    /// 지금 보는 것이 밖에 무엇을 드러내는지.
    pub(super) showing: Showing,
}

impl<'a> CodeWalk<'a> {
    pub(super) fn new(source: &'a SourceFile, project: &'a Project<'a>) -> Self {
        let definitions = project.definitions;
        let module = definitions.names(&source.path).map(ScopeNames::Module);
        Self {
            source,
            project,
            definitions,
            recorder: Recorder::new(&source.path, project),
            scopes: module.into_iter().map(|names| Scope { names, is_class: false }).collect(),
            module_names: HashSet::new(),
            place: Place::Value,
            at: None,
            text_line: None,
            showing: Showing::new(),
        }
    }

    pub(super) fn line(&self, offset: TextSize) -> NonZeroU32 {
        self.text_line.unwrap_or_else(|| self.source.line(offset))
    }

    pub(super) fn record(&mut self, line: NonZeroU32, targets: BTreeSet<Target>) {
        for target in targets {
            self.recorder.target(line, &target);
        }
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
        let is_own = |origin: &Origin| matches!(origin, Origin::Code | Origin::Value | Origin::Alias { .. });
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
        self.signature(function);
        self.requested_fixtures(function);
        self.function_body(function, |walk| {
            walk.inside(BoundNames::of_function(Some(&function.parameters), &function.body), false, |walk| {
                walk.visit_body(&function.body);
            });
        });
    }

    fn class(&mut self, class: &StmtClassDef) {
        self.own_name(&class.name, self.line(class.name.start()));
        class.decorator_list.iter().for_each(|one| self.visit_decorator(one));
        let names = self.bases(class);
        self.class_body(class, names, |walk| {
            walk.inside(BoundNames::of_class(&class.body), true, |walk| walk.visit_body(&class.body));
        });
    }

    /// `x = a.b`처럼 이름만 새로 붙이는 대입이면, 붙인 것의 이름. `x`를 쓰는 곳에서 따라간다. 클래스 안에서 붙인 이름은 `self.x`로 쓰므로
    /// 따라갈 수 없다.
    fn alias(&self, assign: &StmtAssign) -> Option<Named> {
        if self.is_in_class() || !assign.targets.iter().all(Expr::is_name_expr) {
            None
        } else {
            self.named(&assign.value)
        }
    }

    fn comprehension(&mut self, generators: &[Comprehension], expr: &Expr) {
        // 첫 대상은 바깥에서 계산한다.
        if let Some(first) = generators.first() {
            self.visit_expr(&first.iter);
        }
        self.inside(BoundNames::of_comprehension(generators), false, |walk| walk_expr(walk, expr));
    }
}

impl<'ast> Visitor<'ast> for CodeWalk<'_> {
    fn visit_body(&mut self, body: &'ast [Stmt]) {
        // 안쪽의 문장을 모두 보고 나오면, 지금 보는 것은 다시 바깥의 문장이다.
        let at = self.at;
        walk_body(self, body);
        self.at = at;
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        self.at = Some(stmt.start());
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
            Stmt::TypeAlias(alias) => self.type_alias(alias),
            Stmt::AnnAssign(assign) => self.typed_variable(assign, self.is_type_alias(&assign.annotation)),
            Stmt::If(one) => {
                self.visit_in(Place::Inspected, &one.test);
                self.visit_body(&one.body);
                one.elif_else_clauses.iter().for_each(|clause| self.visit_elif_else_clause(clause));
            }
            Stmt::While(one) => {
                self.visit_in(Place::Inspected, &one.test);
                self.visit_body(&one.body);
                self.visit_body(&one.orelse);
            }
            Stmt::Assert(one) => {
                self.visit_in(Place::Inspected, &one.test);
                one.msg.iter().for_each(|message| self.visit_expr(message));
            }
            // 문자열만 있는 문장은 설명이라 아무것도 쓰지 않는다.
            Stmt::Expr(one) if one.value.is_string_literal_expr() => {}
            Stmt::Expr(one) => self.visit_in(Place::Inspected, &one.value),
            _ => walk_stmt(self, stmt),
        }
    }

    fn visit_annotation(&mut self, expr: &'ast Expr) {
        self.annotation(|walk| walk.visit_in(Place::Type, expr));
    }

    fn visit_type_param(&mut self, parameter: &'ast TypeParam) {
        self.annotation(|walk| walk.placed(Place::Type, |walk| walk_type_param(walk, parameter)));
    }

    fn visit_elif_else_clause(&mut self, clause: &'ast ElifElseClause) {
        clause.test.iter().for_each(|test| self.visit_in(Place::Inspected, test));
        self.visit_body(&clause.body);
    }

    fn visit_match_case(&mut self, case: &'ast MatchCase) {
        // 패턴은 같은 값인지, 어떤 타입인지만 본다.
        self.placed(Place::Inspected, |walk| walk.visit_pattern(&case.pattern));
        case.guard.iter().for_each(|guard| self.visit_in(Place::Inspected, guard));
        self.visit_body(&case.body);
    }

    fn visit_comprehension(&mut self, one: &'ast Comprehension) {
        self.visit_expr(&one.iter);
        self.visit_expr(&one.target);
        one.ifs.iter().for_each(|test| self.visit_in(Place::Inspected, test));
    }

    fn visit_expr(&mut self, expr: &'ast Expr) {
        // 클래스의 본문에서 담는 이름은, 아직 바인딩하지 않았어도 바깥의 것이 아니다.
        if self.is_in_class() && matches!(expr, Expr::Name(name) if !name.ctx.is_load()) {
            return;
        }
        let line = self.line(expr.start());
        if let Some(named) = self.named(expr) {
            if matches!(self.place, Place::Value | Place::PerhapsType) && is_read(expr) {
                self.loader_as_value(&named, line);
            }
            if self.place == Place::Type {
                self.show(&named.names, line, true);
            }
            return self.name(named, line);
        }
        if let Expr::StringLiteral(text) = expr {
            return self.string(text.value.to_str(), line);
        }
        let inside = self.place.inside(expr);
        if inside != self.place {
            return self.visit_in(inside, expr);
        }
        if let Some(text) = text_naming_no_code(expr) {
            self.recorder.text(line, &text);
        }
        match expr {
            Expr::FString(_) => self.placed(Place::Inspected, |walk| walk_expr(walk, expr)),
            Expr::Subscript(subscript) => self.subscript(subscript),
            Expr::Call(call) => {
                let function = self.named(&call.func);
                let types = function.as_ref().and_then(Named::type_arguments);
                let mut place = Place::Value;
                match function {
                    Some(function) => {
                        place = self.call(call, &function);
                        self.name(function, line);
                    }
                    None => self.visit_expr(&call.func),
                }
                self.arguments(&call.arguments, types, place);
            }
            Expr::Compare(one) => one.operands.iter().for_each(|one| self.visit_in(Place::Inspected, one)),
            Expr::UnaryOp(one) if one.op == UnaryOp::Not => self.visit_in(Place::Inspected, &one.operand),
            Expr::If(one) => {
                self.visit_in(Place::Inspected, &one.test);
                self.visit_expr(&one.body);
                self.visit_expr(&one.orelse);
            }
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
