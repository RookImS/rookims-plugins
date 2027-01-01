//! 타입의 자리에 적은 이름이 어디에 정의한 무엇인지 찾아, 드러난 타입으로 적는다(규칙 3.4절).

use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::rc::Rc;

use ruff_python_ast::Expr;

use crate::actual_uses::python::names::definitions::{DefinedName, Definitions, Target};
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::source::outline::Definition;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::scopes::{ALIAS_DEPTH, Named};
use crate::actual_uses::python::usage::showing::{Heirs, heirs};
use crate::actual_uses::python::usage::type_arguments::type_arguments;
use crate::actual_uses::python::usage::untyped_types::{holds_anything, is_builtin_container};
use crate::actual_uses::state_names::named_states::StateNames;
use crate::actual_uses::use_list::uses::{ExposedType, TypeSource};
use crate::project_files::project_path::ProjectPath;

/// 타입의 자리에 적은 이름이 가리키는 것.
enum TypeName {
    Class(DefinedName),
    /// 타입을 대입한 변수(예: `Cost = dict[str, Money]`).
    Variable(DefinedName),
    Library(String),
}

/// 타입으로 쓰는 변수가 무엇인지.
enum VariableKind {
    /// 타입 변수(예: `T = TypeVar("T")`). 쓰는 쪽이 받는 타입이 아니다.
    Parameter,
    /// 대입한 타입에 이름만 붙인 것(예: `Cost = dict[str, Money]`).
    Alias,
    /// 함수를 불러 만든 타입이거나(예: `UserId = NewType("UserId", int)`), 무엇을 대입했는지 모르는 것.
    Made,
}

/// 타입으로 쓴 변수 `variables`에 대입한 식에 드러나는 타입. 그 식에서 타입으로 쓴 다른 변수까지 따라간다.
pub(in crate::actual_uses::python) fn shown_by_variables(
    variables: BTreeSet<DefinedName>,
    modules: &ModuleFiles,
    definitions: &Definitions<'_>,
    state_names: &StateNames<'_>,
) -> BTreeSet<ExposedType> {
    let (mut left, mut seen, mut found) = (variables, BTreeSet::new(), BTreeSet::new());
    while let Some(variable) = left.pop_first() {
        let Some((source, outline)) = definitions.source(&variable.file) else { continue };
        if !seen.insert(variable.clone()) {
            continue;
        }
        let heirs = Rc::new(heirs(outline, |name| definitions.hides(&variable.file, name)));
        let mut walk = CodeWalk::new(source, modules, definitions, state_names, heirs);
        walk.enter_class_of(&variable.path);
        for value in outline.values(&variable.path) {
            walk.inherit(walk.outside_names(&variable.path), value, true);
        }
        let (exposed, variables) = walk.recorder.shown();
        found.extend(exposed);
        left.extend(variables);
    }
    found
}

impl CodeWalk<'_> {
    /// 타입의 자리에 적은 `names`를 드러난 타입으로 적는다. `is_bare`는 타입 인자를 적지 않았는지다.
    pub(super) fn show(&mut self, names: &[String], line: NonZeroU32, is_bare: bool) {
        if self.showing.shown.is_empty() {
            return;
        }
        let types = self.types(names);
        if is_bare && types.is_empty() && names.len() == 1 && is_builtin_container(&names[0]) {
            self.expose(line, &TypeSource::Untyped);
        }
        for one in types {
            match one {
                TypeName::Library(name) if holds_anything(&name, is_bare) => self.expose(line, &TypeSource::Untyped),
                TypeName::Library(name) => library(&name).iter().for_each(|source| self.expose(line, source)),
                TypeName::Class(class) => self.expose(line, &self.file(class)),
                TypeName::Variable(variable) => self.show_variable(variable, line),
            }
        }
    }

    fn expose(&mut self, line: NonZeroU32, source: &TypeSource) {
        for name in &self.showing.shown {
            self.recorder.expose(line, name, source.clone(), false);
        }
    }

    fn show_variable(&mut self, variable: DefinedName, line: NonZeroU32) {
        let source = self.file(variable.clone());
        let is_hidden = matches!(source, TypeSource::File { hidden: true, .. });
        let is_seen_through = match self.kind(&variable) {
            VariableKind::Parameter => true,
            // 숨긴 이름이라 쓰는 쪽에는 대입한 타입만 보인다.
            VariableKind::Alias => is_hidden && variable.file == self.source.path,
            VariableKind::Made => false,
        };
        if is_seen_through {
            self.written_in(&variable).iter().for_each(|source| self.expose(line, source));
            return;
        }
        self.expose(line, &source);
        if !is_hidden {
            self.recorder.type_variables.insert(variable);
        }
    }

    /// 예외로 내는 `names`가 정의된 곳. 변수이면 대입한 것을 본다.
    pub(super) fn sources(&mut self, names: &[String]) -> Vec<TypeSource> {
        let mut found = Vec::new();
        for one in self.types(names) {
            match one {
                TypeName::Library(name) => found.extend(library(&name)),
                TypeName::Class(class) => found.push(self.file(class)),
                TypeName::Variable(variable) => found.extend(self.written_in(&variable)),
            }
        }
        found
    }

    fn file(&self, DefinedName { file, path }: DefinedName) -> TypeSource {
        let is_own = file == self.source.path;
        let hidden = if is_own { self.outside_names(&path).is_empty() } else { self.definitions.hides(&file, &path) };
        TypeSource::File { path: file, hidden }
    }

    /// 타입으로 적은 `names`가 가리키는 것. 내장된 이름이거나 찾지 못하면 비어 있다.
    fn types(&self, names: &[String]) -> Vec<TypeName> {
        let inner_scope = self.binding(&names[0]).filter(|(depth, _)| *depth > 0).map(|(depth, _)| &self.scopes[depth]);
        if let Some(scope) = inner_scope {
            let imported = self.named_types(self.resolve(names, ALIAS_DEPTH));
            let found = if imported.is_empty() { self.inner_type(&names[0]).into_iter().collect() } else { imported };
            // 클래스의 안에 이름이 같은 필드나 메서드만 있으면(예: `date: date`), 타입은 바깥의 것이다.
            if !found.is_empty() || !scope.is_class {
                return found;
            }
        }
        self.named_types(self.definitions.in_module(&self.source.path, names))
    }

    fn named_types(&self, targets: BTreeSet<Target>) -> Vec<TypeName> {
        let named = targets.into_iter().filter_map(|target| match target {
            Target::Defined { file, name, .. } => self.defined(DefinedName { file, path: name }),
            Target::Library(name) => Some(TypeName::Library(name)),
            Target::Module(_) | Target::Unlisted(_) | Target::Unknown { .. } => None,
        });
        named.collect()
    }

    /// 지금 보는 클래스의 안에 정의한 타입 `name`.
    fn inner_type(&self, name: &str) -> Option<TypeName> {
        let path = self.path(name)?;
        let (_, outline) = self.definitions.source(&self.source.path)?;
        let is_defined = !outline.get(&path).is_empty();
        is_defined.then(|| self.defined(DefinedName { file: self.source.path.clone(), path })).flatten()
    }

    /// `name`이 타입일 수 있으면, 무엇인지. 함수의 이름은 타입이 아니고, 읽지 않은 파일의 것은 클래스로 본다.
    fn defined(&self, name: DefinedName) -> Option<TypeName> {
        let source = self.definitions.source(&name.file);
        let definitions = source.map_or(&[][..], |(_, outline)| outline.get(&name.path));
        let is_class = source.is_none() || definitions.iter().any(|one| matches!(one, Definition::Class(_)));
        let is_function =
            !definitions.is_empty() && definitions.iter().all(|one| matches!(one, Definition::Function(_)));
        if is_class { Some(TypeName::Class(name)) } else { (!is_function).then_some(TypeName::Variable(name)) }
    }

    fn kind(&self, variable: &DefinedName) -> VariableKind {
        let source = self.definitions.source(&variable.file);
        let values = source.map_or_else(Vec::new, |(_, outline)| outline.values(&variable.path));
        let makers: Vec<&Expr> = values.iter().filter_map(|one| one.as_call_expr()).map(|call| &*call.func).collect();
        if makers.iter().any(|maker| self.makes_parameter(&variable.file, maker)) {
            VariableKind::Parameter
        } else if values.is_empty() || !makers.is_empty() {
            VariableKind::Made
        } else {
            VariableKind::Alias
        }
    }

    /// `file`에 적은 `maker`를 부르면 타입 변수를 만드는지.
    fn makes_parameter(&self, file: &ProjectPath, maker: &Expr) -> bool {
        let Some(names) = dotted(maker) else { return false };
        let targets = self.definitions.in_module(file, &names);
        let maker = Named { names, targets };
        maker.typing_form().and_then(type_arguments).is_some_and(|arguments| arguments.makes_parameter)
    }

    /// `variable`에 대입한 식에 적힌 타입.
    fn written_in(&mut self, variable: &DefinedName) -> BTreeSet<TypeSource> {
        let source = self.definitions.source(&variable.file);
        let Some((source, outline)) = source.filter(|_| !self.showing.following.contains(variable)) else {
            return BTreeSet::new();
        };
        let heirs = if variable.file == self.source.path { self.showing.heirs.clone() } else { Rc::new(Heirs::new()) };
        let (modules, definitions, state_names) = (self.modules, self.definitions, self.recorder.state_names);
        let mut walk = CodeWalk::new(source, modules, definitions, state_names, heirs);
        walk.enter_class_of(&variable.path);
        walk.showing.following = [&self.showing.following[..], std::slice::from_ref(variable)].concat();
        walk.showing.shown = vec![variable.path.clone()];
        for value in outline.values(&variable.path) {
            walk.visit_in(Place::Type, value);
        }
        let (exposed, variables) = walk.recorder.shown();
        self.recorder.type_variables.extend(variables);
        exposed.into_iter().map(|one| one.defined).collect()
    }
}

/// `LibraryUse`처럼 이름의 앞부분마다 하나씩 적는다.
fn library(name: &str) -> Vec<TypeSource> {
    let ends = name.match_indices('.').map(|(at, _)| at).chain([name.len()]);
    ends.map(|end| TypeSource::Library(name[..end].to_owned())).collect()
}
