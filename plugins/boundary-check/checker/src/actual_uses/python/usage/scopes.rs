//! 지금 보는 범위에서, 코드에 적은 이름이 가리키는 것을 찾는다.

use std::borrow::Cow;
use std::collections::BTreeSet;

use ruff_python_ast::Expr;

use crate::actual_uses::python::names::definitions::Target;
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::{BoundNames, Origin, dotted};
use crate::actual_uses::python::usage::code_walk::CodeWalk;

/// 다른 이름을 대입한 이름을 따라가는 깊이. `x = x.y`처럼 자기를 가리키는 것에서 멈추게 한다.
pub(super) const ALIAS_DEPTH: usize = 8;

pub(super) struct Scope<'a> {
    pub(super) names: Cow<'a, BoundNames>,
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

    /// 안쪽 범위를 본다.
    pub(super) fn inside(&mut self, names: BoundNames, is_class: bool, walk: impl FnOnce(&mut Self)) {
        self.scopes.push(Scope { names: Cow::Owned(names), is_class });
        walk(self);
        self.scopes.pop();
    }

    /// 이 파일의 `path`를 정의한 클래스의 안을 보고 있는 것으로 한다.
    pub(super) fn enter_class_of(&mut self, path: &str) {
        let Some((_, outline)) = self.definitions.source(&self.source.path) else { return };
        for (end, _) in path.match_indices('.') {
            let Some(class) = outline.class(&path[..end]) else { return };
            self.scopes.push(Scope { names: Cow::Owned(BoundNames::of_class(&class.body)), is_class: true });
            self.showing.within.iter_mut().for_each(|within| within.push(class.name.to_string()));
        }
    }
}
