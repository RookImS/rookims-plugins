//! 함수나 클래스를 불러 받는 값이 어떤 타입인지 알아낸다(규칙 3.4절).

use std::rc::Rc;

use ruff_python_ast::{AnyParameterRef, Expr, ExprCall};

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::known_functions::{Effect, effect};
use crate::actual_uses::python::usage::type_texts::names_in_type;
use crate::actual_uses::python::usage::values::plain_values::is_decided_by_code;
use crate::actual_uses::python::usage::values::value_names::{FoundName, Meaning};
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::{Role, ValueTypes};

impl ValueReader<'_> {
    /// 부르는 식 `call`이 돌려주는 값.
    pub(super) fn call(&mut self, call: &ExprCall) -> Option<ValueTypes> {
        if let Some(function) = self.walk.named(&call.func)
            && let Some(types) = function.type_arguments()
        {
            return match call.arguments.find_argument_value("typ", 0) {
                Some(written) if function.typing_name() == Some("cast") => Some(self.written(written)),
                // 타입을 만드는 함수이면(예: `NewType`), 만든 타입은 그것을 쓰는 곳에서 본다.
                _ if !types.gives_value => Some(ValueTypes::plain()),
                _ => None,
            };
        }
        // 타입 인자를 적은 클래스(예: `Repository[Order]()`).
        if call.func.is_subscript_expr() && self.names_type(&call.func) {
            return Some(self.written(&call.func));
        }
        let found = match (self.called(&call.func), &*call.func) {
            (Some(found), _) => found,
            (None, Expr::Attribute(method)) => {
                let object = self.value(&method.value)?;
                return self.with_arguments(call, object);
            }
            (None, _) => return None,
        };
        let mut all = ValueTypes::default();
        for one in found {
            all.merge(self.given_by(call, one)?);
        }
        Some(all)
    }

    /// 부르는 것 `function`이 가리키는 것. 이름으로 적지 않았으면 없다.
    fn called(&self, function: &Expr) -> Option<Vec<FoundName>> {
        if let Some(names) = dotted(function) {
            return Some(self.find(&names));
        }
        // `super().method`는 상속한 클래스의 메서드다.
        let method = function.as_attribute_expr()?;
        let is_super = method.value.as_call_expr().is_some_and(|call| {
            call.arguments.is_empty() && call.func.as_name_expr().is_some_and(|name| name.id == "super")
        });
        let (_, class) = self.function.as_ref().filter(|_| is_super)?;
        Some(vec![self.inherited(class.as_ref()?, &method.attr)])
    }

    /// `found`를 `call`의 인자로 부르면 돌려주는 값.
    fn given_by(&mut self, call: &ExprCall, FoundName { meaning, rest, class }: FoundName) -> Option<ValueTypes> {
        if rest.is_empty() && self.is_container(&call.func) {
            // 무엇을 담는지는 넘긴 것이 정한다.
            return self.all(given(call))?.worked_on();
        }
        match meaning {
            Meaning::Own { is_class: true } if rest.is_empty() => Some(ValueTypes::own()),
            Meaning::Class(made) if rest.is_empty() => {
                let made_object = ValueTypes::of([self.walk.file(made.clone())]);
                self.made_by(call, &made, made_object)
            }
            Meaning::Function(function) if rest.is_empty() => {
                let returned = self.defined_by(function.clone(), class);
                self.made_by(call, &function, returned)
            }
            // 담아 둔 것을 부르면 무엇이 나오는지 알 수 없다.
            Meaning::Own { .. } | Meaning::Local(_) | Meaning::Variable(_) if rest.is_empty() => None,
            Meaning::Language if call.func.as_name_expr().is_some_and(|name| is_decided_by_code(&name.id)) => None,
            Meaning::Library(name) if loads_code(&name) || is_decided_by_code(&name) => None,
            // 프로젝트의 타입을 넘긴 것이 보이면, 그것을 담는 객체일 수 있다.
            Meaning::Library(_) | Meaning::Language if is_class_name(&call.func) => {
                let mut made = self.meaning(meaning, class)?;
                for found in given(call).filter_map(|one| self.value(one)) {
                    made.merge(found.used_as(Role::GivenToClass)?);
                }
                Some(made)
            }
            other => {
                let object = self.meaning(other, class)?;
                self.with_arguments(call, object)
            }
        }
    }

    /// 프로젝트의 함수나 클래스 `name`을 `call`의 인자로 불러 받은 `made`. 타입 변수를 쓰면, 넘긴 것이 무엇이 나올지 정한다.
    fn made_by(&mut self, call: &ExprCall, name: &DefinedName, mut made: ValueTypes) -> Option<ValueTypes> {
        if self.is_generic(name) {
            made.merge(self.all(given(call))?.used_as(Role::Given)?);
        }
        Some(made)
    }

    /// 프로젝트의 함수나 클래스 `name`이 타입 변수를 쓰는지(예: `def first(items: list[T]) -> T`, `class Box(Generic[T])`).
    fn is_generic(&self, name: &DefinedName) -> bool {
        let known = &self.walk.project.generics;
        if let Some(known) = known.borrow().get(name) {
            return *known;
        }
        let found = self.uses_type_parameter(name);
        known.borrow_mut().insert(name.clone(), found);
        found
    }

    fn uses_type_parameter(&self, name: &DefinedName) -> bool {
        let Some((source, outline)) = self.walk.definitions.source(&name.file) else { return false };
        let mut walk = CodeWalk::new(source, self.walk.project, Rc::default());
        walk.enter_class_of(&name.path);
        let has_parameter = |written: &Expr| names_in_type(written).iter().any(|names| walk.is_type_parameter(names));
        let in_functions = outline.functions(&name.path).any(|one| {
            let parameters = one.parameters.iter().filter_map(AnyParameterRef::annotation);
            one.type_params.is_some() || parameters.chain(one.returns.as_deref()).any(has_parameter)
        });
        let in_classes =
            outline.classes(&name.path).any(|one| one.type_params.is_some() || one.bases().iter().any(has_parameter));
        in_functions || in_classes
    }

    /// 언어나 라이브러리의 `object`에 `call`의 인자를 넘겨 받은 것.
    fn with_arguments(&mut self, call: &ExprCall, object: ValueTypes) -> Option<ValueTypes> {
        let mut found = object.worked_on()?;
        found.merge(self.all(given(call))?.used_as(Role::Given)?);
        Some(found)
    }

    /// 예외로 내는 `raised`의 타입. 클래스를 적거나 부른 것이면, 인자와 상관없이 그 클래스의 예외다.
    pub(in crate::actual_uses::python::usage) fn raised(&mut self, raised: &Expr) -> Option<ValueTypes> {
        let class = raised.as_call_expr().map_or(raised, |call| &call.func);
        if let Some(names) = dotted(class).filter(|_| is_class_name(class)) {
            let mut found = ValueTypes::default();
            for one in self.find(&names) {
                let is_class = matches!(
                    one.meaning,
                    Meaning::Class(_) | Meaning::Library(_) | Meaning::Language | Meaning::Unread(_)
                );
                if !is_class || !one.rest.is_empty() {
                    return self.types_of(raised);
                }
                found.merge(match one.meaning {
                    // 읽지 않은 파일의 것도, 예외로 내면 거기에 정의한 클래스다.
                    Meaning::Unread(class) => ValueTypes::of([self.walk.file(class)]),
                    meaning => self.meaning(meaning, None)?,
                });
            }
            return Some(found);
        }
        self.types_of(raised)
    }
}

fn given(call: &ExprCall) -> impl Iterator<Item = &Expr> {
    call.arguments.args.iter().chain(call.arguments.keywords.iter().map(|one| &one.value))
}

/// 클래스의 이름인지. Python의 이름 규칙(PEP 8)에서 함수의 이름은 소문자로 시작한다.
fn is_class_name(function: &Expr) -> bool {
    dotted(function).is_some_and(|names| names.last().is_some_and(|name| name.starts_with(char::is_uppercase)))
}

/// 라이브러리의 `function`이, 문자열로 적은 이름의 코드를 불러오는지.
fn loads_code(function: &str) -> bool {
    matches!(effect(function), Some(Effect::LoadByName(_) | Effect::CannotTell))
}
