//! 함수, 클래스, 변수가 밖에 드러내는 타입을 찾는다(규칙 3.4절).

use ruff_python_ast::visitor::Visitor;
use ruff_python_ast::{Expr, StmtAnnAssign, StmtClassDef, StmtFunctionDef, StmtTypeAlias};
use ruff_text_size::Ranged;

use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::source::outline::is_static;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::scopes::Named;
use crate::actual_uses::python::usage::showing::{is_hidden_member, without_arguments};

impl CodeWalk<'_> {
    /// 지금 보는 모듈이나 클래스에 정의한 `name`을 밖에서 부르는 이름.
    fn names_here(&self, name: &str) -> Vec<String> {
        self.path(name).map_or_else(Vec::new, |path| self.outside_names(&path))
    }

    /// 함수의 인자와 반환값에 드러나는 타입을 본다.
    pub(super) fn signature(&mut self, function: &StmtFunctionDef) {
        let path = self.path(&function.name);
        let is_overload = self.is_overload(function);
        // `@overload`를 붙인 것이 따로 있으면, 붙이지 않은 구현은 부르는 쪽에 보이지 않는다.
        let is_implementation = !is_overload && path.iter().any(|path| self.showing.overloaded.contains(path));
        let names = if is_implementation { vec![] } else { self.names_here(&function.name) };
        if is_overload {
            self.showing.overloaded.extend(path);
        }
        let bound = self.bound_parameters(function);
        for (at, parameter) in function.parameters.iter().enumerate() {
            parameter.default().iter().for_each(|default| self.visit_expr(default));
            let names = if at < bound { vec![] } else { names.clone() };
            self.annotating(names, |walk| walk.visit_parameter(parameter.as_parameter()));
        }
        self.annotating(names, |walk| {
            function.returns.iter().for_each(|returns| walk.visit_annotation(returns));
            function.type_params.iter().for_each(|parameters| walk.visit_type_params(parameters));
        });
    }

    /// 부르는 쪽이 넘기지 않는 앞쪽 인자의 수. 메서드의 첫 인자에는 인스턴스나 클래스가 저절로 들어간다.
    fn bound_parameters(&self, function: &StmtFunctionDef) -> usize {
        usize::from(self.is_method(function))
    }

    /// 부르는 쪽이 넘기는 인자의 타입을 모두 적었는지.
    pub(super) fn writes_parameters(&self, function: &StmtFunctionDef) -> bool {
        function.parameters.iter().skip(self.bound_parameters(function)).all(|one| one.annotation().is_some())
    }

    /// `@overload`를 붙인 함수인지.
    pub(super) fn is_overload(&self, function: &StmtFunctionDef) -> bool {
        let is_overload = |named: Named| named.typing_name() == Some("overload");
        function.decorator_list.iter().any(|one| self.named(&one.expression).is_some_and(is_overload))
    }

    /// 첫 인자로 인스턴스나 클래스를 받는 함수인지.
    pub(super) fn is_method(&self, function: &StmtFunctionDef) -> bool {
        self.is_in_class() && !is_static(function)
    }

    /// 함수의 본문을 본다.
    pub(super) fn function_body(&mut self, function: &StmtFunctionDef, walk: impl FnOnce(&mut Self)) {
        let first = function.parameters.iter().next().filter(|_| self.is_method(function));
        let instance = first.map(|one| (one.name().to_string(), self.showing.annotated.clone()));
        let outer = self.showing.instance.take();
        // 안쪽에 정의한 함수에서도 바깥 메서드의 첫 인자를 쓸 수 있다.
        self.showing.instance = instance.or_else(|| outer.clone());
        let (annotated, within) = (std::mem::take(&mut self.showing.annotated), self.showing.within.take());
        walk(self);
        (self.showing.annotated, self.showing.within) = (annotated, within);
        self.showing.instance = outer;
    }

    /// 클래스가 상속한 타입을 본다. 이 클래스의 멤버를 밖에서 부를 때 쓰는 클래스의 이름을 돌려준다.
    pub(super) fn bases(&mut self, class: &StmtClassDef) -> Vec<String> {
        let names = self.path(&class.name).map_or_else(Vec::new, |path| self.class_names(&path));
        self.annotating(names.clone(), |walk| {
            class.type_params.iter().for_each(|parameters| walk.visit_type_params(parameters));
        });
        if let Some(arguments) = &class.arguments {
            arguments.args.iter().for_each(|base| self.inherit(names.clone(), base, false));
            arguments.keywords.iter().for_each(|keyword| self.visit_expr(&keyword.value));
        }
        names
    }

    /// `names`로 부르는 클래스가 상속한 것이나, `names`로 부르는 변수에 대입한 타입 `given`을 본다. `is_bare`는 타입 인자를 적지 않은
    /// 컨테이너이면 무엇을 담는지 모르는 것으로 볼지다.
    pub(super) fn inherit(&mut self, names: Vec<String>, given: &Expr, is_bare: bool) {
        let class = dotted(without_arguments(given));
        self.showing_types(names, |walk| match class {
            // 이 파일의 숨긴 클래스이면, 그 멤버를 물려받은 쪽의 것으로 본다.
            Some(class) if walk.is_hidden_class(&class) => {
                walk.visit_expr(without_arguments(given));
                given.as_subscript_expr().iter().for_each(|generic| walk.visit_in(Place::Type, &generic.slice));
            }
            Some(class) if !is_bare && !given.is_subscript_expr() => {
                walk.show(&class, walk.line(given.start()), false);
                walk.visit_expr(given);
            }
            _ => walk.visit_in(Place::Type, given),
        });
    }

    /// 클래스의 몸을 본다. `names`는 멤버를 밖에서 부를 때 쓰는 클래스의 이름이다.
    pub(super) fn class_body(&mut self, class: &StmtClassDef, names: Vec<String>, walk: impl FnOnce(&mut Self)) {
        let inside = self.showing.within.as_ref().map(|outer| [&outer[..], &[class.name.to_string()]].concat());
        let outer = std::mem::replace(&mut self.showing.within, inside);
        self.annotating(names, walk);
        self.showing.within = outer;
    }

    /// 타입을 적은 변수나 필드. `holds_type`은 대입한 것이 타입인지다.
    pub(super) fn typed_variable(&mut self, assign: &StmtAnnAssign, holds_type: bool) {
        self.visit_expr(&assign.target);
        let names = match &*assign.target {
            Expr::Name(name) if self.is_in_class() && !is_hidden_member(&name.id) => self.showing.annotated.clone(),
            Expr::Name(name) if self.is_in_module() => self.names_here(&name.id),
            Expr::Attribute(field) if !is_hidden_member(&field.attr) => match (&self.showing.instance, &*field.value) {
                (Some((instance, classes)), Expr::Name(name)) if name.id == instance.as_str() => classes.clone(),
                _ => vec![],
            },
            _ => vec![],
        };
        self.annotating(names, |walk| walk.visit_annotation(&assign.annotation));
        match (&assign.value, assign.target.as_name_expr()) {
            (Some(value), Some(name)) if holds_type => self.inherit(self.names_here(&name.id), value, true),
            (Some(value), _) => self.visit_expr(value),
            (None, _) => {}
        }
    }

    /// `type X = …`에 드러나는 타입을 본다.
    pub(super) fn type_alias(&mut self, alias: &StmtTypeAlias) {
        let names = alias.name.as_name_expr().map_or_else(Vec::new, |name| self.names_here(&name.id));
        self.annotating(names.clone(), |walk| {
            alias.type_params.iter().for_each(|parameters| walk.visit_type_params(parameters));
        });
        self.inherit(names, &alias.value, true);
        self.visit_expr(&alias.name);
    }

    /// `walk`가 만나는 어노테이션의 타입을 `names`가 드러내는 것으로 본다.
    fn annotating(&mut self, names: Vec<String>, walk: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.showing.annotated, names);
        walk(self);
        self.showing.annotated = before;
    }

    /// 어노테이션에 적은 타입을 본다.
    pub(super) fn annotation(&mut self, walk: impl FnOnce(&mut Self)) {
        self.showing_types(self.showing.annotated.clone(), walk);
    }

    fn showing_types(&mut self, names: Vec<String>, walk: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.showing.shown, names);
        walk(self);
        self.showing.shown = before;
    }
}
