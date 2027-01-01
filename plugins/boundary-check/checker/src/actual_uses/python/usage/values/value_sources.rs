//! 값이 나온 곳을 따라가, 지역 변수와 필드에 담은 것과 함수가 돌려주는 것에서 타입을 알아낸다(규칙 3.4절).

use std::rc::Rc;

use ruff_python_ast::{Expr, StmtFunctionDef};

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::assignments::{FieldAssignment, Held, Holder, assignments};
use crate::actual_uses::python::source::bound_names::{BoundNames, dotted};
use crate::actual_uses::python::source::function_results::{FunctionResults, is_left_to_others};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::untyped_types::{holds_anything, is_builtin_container};
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::{ValueSource, ValueTypes};

/// 이름이나 필드 하나에 담은 것과, 거기에서 알아낸 것.
pub(in crate::actual_uses::python::usage) struct HeldTypes {
    /// 대입한 것이 아니라, 담아 둔 컨테이너에 넣은 것인지.
    is_put_in: bool,
    /// 알 수 없으면 `None`이다.
    pub(in crate::actual_uses::python::usage) types: Option<ValueTypes>,
}

impl HeldTypes {
    pub(in crate::actual_uses::python::usage) fn new(held: Held<'_>, types: Option<ValueTypes>) -> Self {
        Self { is_put_in: matches!(held, Held::PutInto(_)), types }
    }

    fn is_known(&self) -> bool {
        self.types.as_ref().is_some_and(|types| !types.is_empty())
    }
}

/// 이름이나 필드 하나에 담은 `held`를 모두 보고 알아낸 것. 대입한 것 가운데 아는 것이 있으면 그것으로 알고, 비워 둔 값만 대입했으면 컨테이너에
/// 넣은 것으로 안다.
pub(in crate::actual_uses::python::usage) fn gathered(held: &[HeldTypes]) -> Option<ValueTypes> {
    let (put_in, assigned): (Vec<_>, Vec<_>) = held.iter().partition(|one| one.is_put_in);
    let is_emptied = assigned.iter().all(|one| one.types.is_some());
    let is_filled = put_in.is_empty() || put_in.iter().any(|one| one.is_known());
    (assigned.iter().any(|one| one.is_known()) || is_emptied && is_filled).then(|| {
        let mut all = ValueTypes::default();
        held.iter().filter_map(|one| one.types.clone()).for_each(|types| all.merge(types));
        all
    })
}

impl<'a> ValueReader<'a> {
    /// 값 `expr`에서 알아낸 것. 프로젝트의 함수와 변수까지 모두 따라간다.
    pub(in crate::actual_uses::python::usage) fn types_of(&mut self, expr: &Expr) -> Option<ValueTypes> {
        let found = self.value(expr)?;
        self.settled(found)
    }

    /// `found`의 값이 나온 곳을 모두 따라간 것.
    pub(in crate::actual_uses::python::usage) fn settled(&mut self, found: ValueTypes) -> Option<ValueTypes> {
        found.follow(|_| true, |source| self.look(source))
    }

    /// `found`의 값이 나온 지역 변수를 모두 따라간 것. 지역 변수는 그 함수의 밖에서 따라갈 수 없다.
    fn without_locals(&mut self, found: ValueTypes) -> Option<ValueTypes> {
        found.follow(|source| matches!(source, ValueSource::Local(_)), |source| self.look(source))
    }

    fn look(&mut self, source: &ValueSource) -> Option<ValueTypes> {
        match source {
            ValueSource::Local(name) => self.local(name),
            ValueSource::Defined(name) => self.defined(name),
        }
    }

    /// 지금 보는 함수의 인자나 지역 변수 `name`에 담은 것.
    fn local(&mut self, name: &str) -> Option<ValueTypes> {
        if let Some(known) = self.locals.get(name) {
            return known.clone();
        }
        let found = self.held_by_local(name);
        self.locals.insert(name.to_owned(), found.clone());
        found
    }

    fn held_by_local(&mut self, name: &str) -> Option<ValueTypes> {
        let (function, _) = self.function.clone()?;
        let parameter = function.parameters.iter().find(|one| one.name() == name);
        let is_here = |holder: &Holder<'_>| matches!(holder, Holder::Name(holder) if *holder == name);
        let held = assignments(&function.body).into_iter().filter(|(holder, _)| is_here(holder));
        let held: Vec<Held<'_>> = held.map(|(_, held)| held).collect();
        // 여기에서 담는 것이 보이지 않으면(예: `global`로 바인딩한 이름) 무엇인지 알 수 없다.
        if parameter.is_none() && held.is_empty() {
            return None;
        }
        let mut found = ValueTypes::default();
        if let Some(parameter) = parameter {
            found.merge(self.written(parameter.annotation()?));
        }
        for one in self.without_other_uses(held) {
            found.merge(self.held(one)?);
        }
        Some(found)
    }

    /// 이름이나 필드 하나에 담은 `held`에서, 담은 것이 컨테이너가 아니면 컨테이너에 넣은 것을 뺀다. `cart.add(order)`의 `cart`가 프로젝트나
    /// 라이브러리의 객체이면, 담는 것이 아니라 그 객체에 일을 시키는 것이다.
    pub(in crate::actual_uses::python::usage) fn without_other_uses<'e>(&self, held: Vec<Held<'e>>) -> Vec<Held<'e>> {
        if self.holds_container(&held) {
            return held;
        }
        held.into_iter().filter(|one| !matches!(one, Held::PutInto(_))).collect()
    }

    /// 담은 것 가운데 언어의 컨테이너가 있는지.
    pub(in crate::actual_uses::python::usage) fn holds_container(&self, held: &[Held<'_>]) -> bool {
        held.iter().any(|one| matches!(one, Held::Value(value) if self.makes_container(value)))
    }

    /// 언어의 컨테이너를 만드는 식인지.
    fn makes_container(&self, expr: &Expr) -> bool {
        match expr {
            Expr::List(_) | Expr::Dict(_) | Expr::Set(_) | Expr::ListComp(_) | Expr::DictComp(_) | Expr::SetComp(_) => {
                true
            }
            Expr::Call(call) => self.is_container(&call.func),
            _ => false,
        }
    }

    /// 부르면 언어의 컨테이너를 만드는 것인지(예: `dict`, `dict.fromkeys`, `collections.deque`).
    pub(super) fn is_container(&self, maker: &Expr) -> bool {
        let Some(names) = dotted(maker) else { return false };
        self.find(&names).iter().any(|one| match &one.meaning {
            Meaning::Language => is_builtin_container(&names[0]),
            Meaning::Library(name) => holds_anything(name, true),
            _ => false,
        })
    }

    /// 이름이나 속성에 담은 것.
    pub(in crate::actual_uses::python::usage) fn held(&mut self, held: Held<'_>) -> Option<ValueTypes> {
        match held {
            Held::Value(value) | Held::Caught(value) | Held::PutInto(value) => self.value(value),
            Held::Written(annotation) => Some(self.written(annotation)),
            Held::PartOf(value) | Held::TakenFrom(value) => self.value(value)?.worked_on(),
            Held::Function(_) | Held::Unclear => None,
        }
    }

    /// 프로젝트의 함수 `name`이 돌려주는 것이나, 변수나 필드 `name`에 담은 것.
    fn defined(&self, name: &DefinedName) -> Option<ValueTypes> {
        let known = &self.walk.project.known_values;
        if let Some(known) = known.borrow().get(name) {
            return known.clone();
        }
        let found = self.held_by_defined(name);
        known.borrow_mut().insert(name.clone(), found.clone());
        found
    }

    fn held_by_defined(&self, name: &DefinedName) -> Option<ValueTypes> {
        let (source, outline) = self.walk.definitions.source(&name.file)?;
        let walk = || CodeWalk::new(source, self.walk.project, Rc::default());
        let mut reader = ValueReader::at(walk(), &name.path);
        let mut found = gathered(&reader.held_by_variable(&name.path))?;
        for function in reader.called_functions(outline, &name.path) {
            found.merge(match &function.returns {
                Some(returns) => reader.written(returns),
                None => ValueReader::inside(walk(), &name.path, function).given_back()?,
            });
        }
        Some(found)
    }

    /// `path`에 정의한 함수 가운데 부르는 쪽에 보이는 것. `@overload`를 붙인 것이 따로 있으면, 붙이지 않은 구현은 보이지 않는다.
    pub(in crate::actual_uses::python::usage) fn called_functions(
        &self,
        outline: &Outline<'a>,
        path: &str,
    ) -> Vec<&'a StmtFunctionDef> {
        let (overloads, others): (Vec<_>, Vec<_>) =
            outline.functions(path).partition(|function| self.walk.is_overload(function));
        if overloads.is_empty() { others } else { overloads }
    }

    /// 이 파일의 변수나 필드 `path`에 담은 것마다, 거기에서 알아낸 것. 적힌 타입이 있으면 그것만 본다.
    fn held_by_variable(&mut self, path: &str) -> Vec<HeldTypes> {
        let Some((_, outline)) = self.walk.definitions.source(&self.walk.source.path) else { return vec![] };
        let in_methods = outline.fields(path);
        let written =
            in_methods.iter().filter_map(|one| if let Held::Written(one) = one.held { Some(one) } else { None });
        let written: Vec<&Expr> = outline.annotations(path).iter().copied().chain(written).collect();
        if !written.is_empty() {
            let types = |annotation: &Expr| HeldTypes::new(Held::Written(annotation), Some(self.written(annotation)));
            return written.into_iter().map(types).collect();
        }
        let put_in = outline.put_in(path).iter().copied().map(Held::PutInto);
        let here: Vec<Held<'_>> = outline.values(path).into_iter().map(Held::Value).chain(put_in).collect();
        let all: Vec<Held<'_>> = here.iter().copied().chain(in_methods.iter().map(|one| one.held)).collect();
        let is_container = self.holds_container(&all);
        let is_held = |held: &Held<'_>| is_container || !matches!(held, Held::PutInto(_));
        self.walk.leave_unbound(path.rsplit_once('.').map_or(path, |(_, name)| name));
        let here: Vec<_> = here.into_iter().filter(is_held).map(|held| HeldTypes::new(held, self.held(held))).collect();
        let in_methods = in_methods.iter().filter(|one| is_held(&one.held));
        here.into_iter().chain(in_methods.map(|one| HeldTypes::new(one.held, self.held_by_method(path, one)))).collect()
    }

    /// 메서드에서 필드 `path`에 담은 것.
    pub(in crate::actual_uses::python::usage) fn held_by_method(
        &self,
        path: &str,
        field: &FieldAssignment<'_>,
    ) -> Option<ValueTypes> {
        let class = path.rsplit_once('.').map_or("", |(class, _)| class);
        let walk = CodeWalk::new(self.walk.source, self.walk.project, self.walk.showing.heirs.clone());
        let mut reader = ValueReader::inside(walk, &format!("{class}.{}", field.method.name), field.method);
        for inner in &field.within {
            reader.walk.enter(BoundNames::of_function(Some(&inner.parameters), &inner.body));
        }
        let found = reader.held(field.held);
        field.within.iter().for_each(|_| reader.walk.leave());
        found.and_then(|found| reader.without_locals(found))
    }

    /// 지금 보는 함수가 돌려주는 것.
    fn given_back(&mut self) -> Option<ValueTypes> {
        let (function, _) = self.function.as_ref()?;
        let results = FunctionResults::of(function);
        if results.is_generator || is_left_to_others(function) {
            return None;
        }
        let found = self.all(results.returned)?;
        self.without_locals(found)
    }
}
