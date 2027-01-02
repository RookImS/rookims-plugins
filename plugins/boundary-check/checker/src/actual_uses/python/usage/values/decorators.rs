//! 함수를 감싼 데코레이터가, 부르는 쪽이 받는 것을 어떻게 바꾸는지 알아낸다(규칙 3.4절).

use ruff_python_ast::{Expr, StmtFunctionDef};

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::type_texts::{names_in_type, unquoted};
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;
use crate::actual_uses::use_list::uses::TypeSource;

/// 데코레이터로 감싼 함수를 부르면 나오는 것.
pub(in crate::actual_uses::python::usage) struct Wrapped {
    /// 본문이 돌려주는 것이 나오는지.
    pub(in crate::actual_uses::python::usage) has_body: bool,
    /// 데코레이터에 적힌 타입 가운데 나오는 것.
    pub(in crate::actual_uses::python::usage) types: ValueTypes,
}

/// 함수와 그 반환 타입을 보고, 거기에서 나온 것이 감싼 함수를 어떻게 바꾸는지 알아낸다.
type Look<'a> = fn(&mut ValueReader<'a>, &StmtFunctionDef, &Expr) -> Option<Wrapped>;

impl<'a> ValueReader<'a> {
    /// `function`을 부르면 나오는 것. 프로젝트의 데코레이터로 감싸, 무엇이 나오는지 알 수 없으면 `None`이다.
    ///
    /// 라이브러리의 데코레이터는 본문이 돌려주는 것을 그대로 내보내는 것으로 본다(예: `functools.cache`).
    pub(in crate::actual_uses::python::usage) fn wrapped(&self, function: &StmtFunctionDef) -> Option<Wrapped> {
        let mut all = Wrapped { has_body: true, types: ValueTypes::default() };
        // 가장 가까이 적은 것부터 감싼다.
        for decorator in decorators(function).rev().filter(|one| !makes_property(one)) {
            let call = decorator.as_call_expr();
            for found in self.find(call.map_or(decorator, |call| &call.func)) {
                let wrapped = match found.meaning {
                    _ if !found.rest.is_empty() => continue,
                    Meaning::Function(name) if call.is_some() => self.returned_by(&name, Self::used_to_wrap)?,
                    Meaning::Function(name) => self.returned_by(&name, Self::put_in_place)?,
                    Meaning::Class(class) if call.is_some() => self.wrapped_by_object(&class)?,
                    Meaning::Class(class) => self.given_by_object(&class)?,
                    Meaning::Variable(name) if self.is_given_by_library(&name) => continue,
                    Meaning::Variable(_) | Meaning::Unread(_) => return None,
                    _ => continue,
                };
                if wrapped.has_body {
                    all.types.merge(wrapped.types.untold());
                } else {
                    all = wrapped;
                }
            }
        }
        Some(all)
    }

    /// 프로젝트의 함수 `name`이 돌려주는 것의 타입을 `look`으로 보고, 감싼 함수를 부르면 나오는 것을 알아낸다.
    fn returned_by(&self, name: &DefinedName, look: Look<'a>) -> Option<Wrapped> {
        let (source, outline) = self.walk.definitions.source(&name.file)?;
        let mut reader = ValueReader::at(CodeWalk::new(source, self.walk.project), &name.path);
        let mut all = Wrapped { has_body: false, types: ValueTypes::default() };
        let functions = reader.called_functions(outline, &name.path);
        // 함수를 정의한 것이 아니라 변수에 담은 것이면(예: `__call__ = _call`) 무엇이 나오는지 모른다.
        if functions.is_empty() {
            return None;
        }
        for function in functions {
            let wrapped = look(&mut reader, function, &unquoted(function.returns.as_deref()?))?;
            all.has_body |= wrapped.has_body;
            all.types.merge(wrapped.types);
        }
        (!all.types.shown.contains(&TypeSource::Untyped)).then_some(all)
    }

    /// `function`을 불러 받은, 타입이 `given`인 것을 데코레이터로 쓴다.
    fn used_to_wrap(&mut self, function: &StmtFunctionDef, given: &Expr) -> Option<Wrapped> {
        match given_when_called(given) {
            Some(inner) => self.put_in_place(function, &inner),
            None => self.wrapped_by_object(&self.class_written_as(given)?),
        }
    }

    /// `function`이 돌려준, 타입이 `given`인 것이 감싼 함수의 자리에 놓인다.
    fn put_in_place(&mut self, function: &StmtFunctionDef, given: &Expr) -> Option<Wrapped> {
        match self.class_written_as(given) {
            Some(class) => self.given_by_object(&class),
            None => Some(self.given_as_written(function, given)),
        }
    }

    /// `function`이 돌려준, 타입이 `given`인 것이 그대로 나온다. 부를 수 있는 것이면 그것을 부른 결과가 나온다.
    ///
    /// 타입 변수를 쓰면(예: `-> Callable[P, R]`의 `R`) 감싼 함수의 본문이 돌려주는 것이 나온다.
    fn given_as_written(&mut self, function: &StmtFunctionDef, given: &Expr) -> Wrapped {
        let inner = given_when_called(given);
        let given = inner.as_ref().unwrap_or(given);
        let parameters = self.walk.type_parameters_in(given);
        let has_body = !parameters.is_empty() || uses_own_parameter(function, given);
        // 타입 변수의 한계로 적은 것(예: `bound=Callable[..., Any]`)은 나오는 것이 아니다.
        self.walk.showing.following = parameters;
        Wrapped { has_body, types: self.written(given) }
    }

    /// 프로젝트의 클래스 `class`의 객체를 데코레이터로 쓴다.
    fn wrapped_by_object(&self, class: &DefinedName) -> Option<Wrapped> {
        self.returned_by(&self.class_member(class, "__call__")?, Self::put_in_place)
    }

    /// 프로젝트의 클래스 `class`의 객체가 감싼 함수의 자리에 놓인다. 객체에 `__get__`이나 `__call__`이 있으면 함수를 대신하는 것이라 그
    /// 메서드가 돌려주는 것이 나오고, 없으면 객체가 그대로 나온다.
    fn given_by_object(&self, class: &DefinedName) -> Option<Wrapped> {
        match ["__get__", "__call__"].into_iter().find_map(|name| self.class_member(class, name)) {
            Some(method) => {
                self.returned_by(&method, |reader, method, given| Some(reader.given_as_written(method, given)))
            }
            None => Some(Wrapped { has_body: false, types: ValueTypes::of([self.walk.file(class.clone())]) }),
        }
    }

    /// 변수 `name`에 담은 것이 모두 라이브러리를 불러 받은 것인지(예: `verbose = click.option("--verbose")`).
    fn is_given_by_library(&self, name: &DefinedName) -> bool {
        let Some((source, outline)) = self.walk.definitions.source(&name.file) else { return false };
        let reader = ValueReader::at(CodeWalk::new(source, self.walk.project), &name.path);
        let values = outline.values(&name.path);
        let is_given = |value: &&Expr| value.as_call_expr().is_some_and(|call| reader.is_from_outside(&call.func));
        !values.is_empty() && values.iter().all(is_given)
    }

    /// 타입 `annotation`이 프로젝트의 클래스 하나이면 그 클래스.
    fn class_written_as(&self, annotation: &Expr) -> Option<DefinedName> {
        self.find(annotation).into_iter().find_map(|one| match one.meaning {
            Meaning::Class(class) if one.rest.is_empty() => Some(class),
            _ => None,
        })
    }
}

/// 부를 수 있는 것의 타입 `annotation`에서, 부르면 나오는 것의 타입(예: `Callable[[int], Money]`의 `Money`).
fn given_when_called(annotation: &Expr) -> Option<Expr> {
    let callable = annotation.as_subscript_expr()?;
    let is_callable = dotted(&callable.value)?.last().is_some_and(|name| name == "Callable");
    callable.slice.as_tuple_expr().filter(|_| is_callable)?.elts.last().map(unquoted)
}

/// 부르지 않고 값처럼 쓰는 메서드인지(예: `@property`, `@cached_property`).
pub(super) fn is_property(function: &StmtFunctionDef) -> bool {
    decorators(function).any(makes_property)
}

fn decorators(function: &StmtFunctionDef) -> impl DoubleEndedIterator<Item = &Expr> {
    function.decorator_list.iter().map(|one| &one.expression)
}

/// 메서드를 값처럼 쓰게 하는 데코레이터인지. 언어의 것이 아니어도 이름을 이렇게 붙인다.
fn makes_property(decorator: &Expr) -> bool {
    dotted(decorator).is_some_and(|names| names.last().is_some_and(|name| name.ends_with("property")))
}

/// `function`에 타입 변수를 바로 정의하고(예: `def timed[**P, R](…)`) 적힌 타입 `written`에 쓰는지.
fn uses_own_parameter(function: &StmtFunctionDef, written: &Expr) -> bool {
    let own: Vec<&str> =
        function.type_params.iter().flat_map(|all| &all.type_params).map(|one| one.name().as_str()).collect();
    names_in_type(written).iter().any(|names| own.contains(&names[0].as_str()))
}
