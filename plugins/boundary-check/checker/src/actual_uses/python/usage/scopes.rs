//! 지금 보는 범위에서, 코드에 적은 이름이 가리키는 것을 찾는다.

use std::collections::BTreeSet;
use std::ops::Deref;
use std::rc::Rc;

use ruff_python_ast::Expr;

use crate::actual_uses::python::libraries::known_libraries::is_builtin;
use crate::actual_uses::python::names::definitions::{DefinedName, Target};
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::{BoundNames, Origin, dotted};
use crate::actual_uses::python::usage::code_walk::CodeWalk;

/// 다른 이름을 대입한 이름을 따라가는 깊이. `x = x.y`처럼 자기를 가리키는 것에서 멈추게 한다.
pub(super) const ALIAS_DEPTH: usize = 8;

/// 범위 하나에서 바인딩한 이름. 모듈의 것은 파일을 읽을 때 만들어 둔 것이다.
pub(super) enum ScopeNames<'a> {
    Module(&'a BoundNames),
    Inner(Rc<BoundNames>),
}

impl Deref for ScopeNames<'_> {
    type Target = BoundNames;

    fn deref(&self) -> &BoundNames {
        match self {
            Self::Module(names) => names,
            Self::Inner(names) => names,
        }
    }
}

pub(super) struct Scope<'a> {
    pub(super) names: ScopeNames<'a>,
    /// 클래스의 몸에서 묶은 이름은 그 안의 함수에서 보이지 않는다.
    pub(super) is_class: bool,
}

/// 점으로 이은 이름과, 그 이름이 가리키는 것.
pub(super) struct Named {
    pub(super) names: Vec<String>,
    pub(super) targets: BTreeSet<Target>,
}

impl CodeWalk<'_> {
    /// 안쪽 범위부터 찾은, `name`을 묶은 범위의 깊이와 출처. 모듈의 범위는 깊이가 0이다.
    pub(super) fn binding(&self, name: &str) -> Option<(usize, &[Origin])> {
        let innermost = self.scopes.len().checked_sub(1)?;
        let visible = self.scopes.iter().enumerate().rev().filter(|(at, scope)| !scope.is_class || *at == innermost);
        visible.into_iter().find_map(|(at, scope)| Some((at, scope.names.get(name)?)))
    }

    pub(super) fn is_in_module(&self) -> bool {
        self.scopes.len() == 1
    }

    pub(super) fn is_in_class(&self) -> bool {
        self.scopes.last().is_some_and(|scope| scope.is_class)
    }

    pub(super) fn is_bound(&self, name: &str) -> bool {
        self.binding(name).is_some()
    }

    /// 모듈의 범위에서 `name`을 바인딩했거나, 프로젝트의 모듈에서 `import *`로 가져왔는지.
    pub(super) fn is_bound_in_module(&self, name: &str) -> bool {
        let is_written = self.definitions.names(&self.source.path).is_some_and(|names| names.get(name).is_some());
        let is_defined = |target: &Target| matches!(target, Target::Defined { .. });
        is_written || self.unbound(name, None).iter().any(is_defined)
    }

    /// 점으로 이은 이름이 가리키는 것. 이 파일의 값이나 내장된 이름이면 비어 있다.
    pub(super) fn resolve(&self, names: &[String], depth: usize) -> BTreeSet<Target> {
        let Some((first, rest)) = names.split_first() else { return BTreeSet::new() };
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
            None => self.unbound(first, rest.first()),
        };
        targets.into_iter().flat_map(|target| self.definitions.attributes(target, rest)).collect()
    }

    /// 이름을 밝혀 묶은 범위가 없는 `name`이 가리키는 것. `attribute`는 거기에서 가져가는 이름이다.
    ///
    /// 내장된 이름(예: `filter`)이면, 이름이 같은 하위 모듈이 있어도 내장된 것을 쓴 것일 수 있다. 그래서 그 모듈에 있는 이름을 가져갈 때만
    /// 모듈로 본다.
    fn unbound(&self, name: &str, attribute: Option<&String>) -> BTreeSet<Target> {
        let stars = self.scopes.iter().flat_map(|scope| &scope.names.stars);
        let mut found = self.definitions.unbound(&self.source.path, stars, name);
        let gives_attribute = |module: &Module| match module {
            Module::File(file) => {
                let names = self.definitions.names(file).zip(attribute);
                names.is_some_and(|(names, attribute)| names.get(attribute).is_some())
            }
            Module::Folder(_) => false,
        };
        found.retain(|target| match target {
            Target::Module(module) => !is_builtin(name) || gives_attribute(module),
            _ => true,
        });
        found
    }

    /// 이름이나 `a.b.c`처럼 점으로 이은 이름이면, 그 이름과 가리키는 것.
    pub(super) fn named(&self, expr: &Expr) -> Option<Named> {
        dotted(expr).map(|names| self.find(names))
    }

    pub(super) fn find(&self, names: Vec<String>) -> Named {
        let targets = self.resolve(&names, ALIAS_DEPTH);
        Named { names, targets }
    }

    /// `names`를 바인딩한 함수나 내포식의 범위로 들어간다.
    pub(super) fn enter(&mut self, names: BoundNames) {
        self.scopes.push(Scope { names: ScopeNames::Inner(Rc::new(names)), is_class: false });
    }

    /// `enter`로 들어간 범위에서 나온다.
    pub(super) fn leave(&mut self) {
        self.scopes.pop();
    }

    /// 안쪽 범위를 본다.
    pub(super) fn inside(&mut self, names: BoundNames, is_class: bool, walk: impl FnOnce(&mut Self)) {
        self.scopes.push(Scope { names: ScopeNames::Inner(Rc::new(names)), is_class });
        walk(self);
        self.scopes.pop();
    }

    /// 이 파일의 `path`를 정의한 클래스의 안을 보고 있는 것으로 한다.
    pub(super) fn enter_class_of(&mut self, path: &str) {
        if let Some((class, _)) = path.rsplit_once('.') {
            self.enter_class(class);
        }
    }

    /// 이 파일의 클래스 `path`의 안을 보고 있는 것으로 한다.
    pub(super) fn enter_class(&mut self, path: &str) {
        let Some((_, outline)) = self.definitions.source(&self.source.path) else { return };
        for end in path.match_indices('.').map(|(at, _)| at).chain([path.len()]) {
            let Some(class) = outline.class(&path[..end]) else { return };
            let name = DefinedName { file: self.source.path.clone(), path: path[..end].to_owned() };
            let names = self.project.names_of_class(name, class);
            self.scopes.push(Scope { names: ScopeNames::Inner(names), is_class: true });
            self.showing.within.iter_mut().for_each(|within| within.push(class.name.to_string()));
        }
    }
}
