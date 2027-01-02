//! 값이 나온 곳을 따라가, 지역 변수와 필드에 담은 것과 함수가 돌려주는 것에서 타입을 알아낸다(규칙 3.4절).

use ruff_python_ast::{Expr, StmtFunctionDef};
use ruff_text_size::TextSize;

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::function_results::{FunctionResults, is_left_to_others};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::values::held_values::gathered;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::{ValueSource, ValueTypes};

impl<'a> ValueReader<'a> {
    /// 값 `expr`에서 알아낸 것. 프로젝트의 함수와 변수까지 모두 따라간다.
    pub(in crate::actual_uses::python::usage) fn types_of(&mut self, expr: &Expr) -> Option<ValueTypes> {
        let found = self.value_here(expr)?;
        self.settled(found)
    }

    /// `found`의 값이 나온 곳을 모두 따라간 것.
    pub(in crate::actual_uses::python::usage) fn settled(&mut self, found: ValueTypes) -> Option<ValueTypes> {
        found.follow(|_| true, |source| self.look(source))
    }

    /// `found`의 값이 나온 지역 변수를 모두 따라간 것. 지역 변수는 그 함수의 밖에서 따라갈 수 없다.
    pub(super) fn without_locals(&mut self, found: ValueTypes) -> Option<ValueTypes> {
        found.follow(|source| matches!(source, ValueSource::Local(..)), |source| self.look(source))
    }

    fn look(&mut self, source: &ValueSource) -> Option<ValueTypes> {
        match source {
            ValueSource::Local(name, at) => self.local(name, *at),
            ValueSource::Defined(name) => self.defined(name),
        }
    }

    /// 지금 보는 함수의 인자나 지역 변수 `name`에, `at`에서 담겨 있는 것.
    fn local(&mut self, name: &str, at: Option<TextSize>) -> Option<ValueTypes> {
        let key = (name.to_owned(), at);
        if let Some(known) = self.locals.get(&key) {
            return known.clone();
        }
        let found = self.held_by_local(name, at);
        self.locals.insert(key, found.clone());
        found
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
        // 타입만 적은 파일이 옆에 있으면, 타입 검사기는 거기에 적은 것만 본다.
        let stub = self.walk.project.stub_of(&name.file).and_then(|stub| self.walk.definitions.source(stub));
        let stub = stub.filter(|(_, outline)| outline.has(&name.path));
        let (source, outline) = stub.or_else(|| self.walk.definitions.source(&name.file))?;
        let walk = || CodeWalk::new(source, self.walk.project);
        let mut reader = ValueReader::at(walk(), &name.path);
        let held = reader.held_by_variable(&name.path);
        let mut found = if held.is_empty() { ValueTypes::default() } else { gathered(&held)? };
        for function in reader.called_functions(outline, &name.path) {
            if let Some(returns) = &function.returns {
                found.merge(reader.written(returns));
                continue;
            }
            let wrapped = reader.wrapped(function)?;
            found.merge(wrapped.types);
            if wrapped.has_body {
                found.merge(ValueReader::inside(walk(), &name.path, function).given_back()?);
            }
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

    /// 지금 보는 함수가 돌려주는 것.
    fn given_back(&mut self) -> Option<ValueTypes> {
        let function = self.function.as_ref()?.function;
        let results = FunctionResults::of(function);
        if results.is_generator || is_left_to_others(function) {
            return None;
        }
        let mut found = ValueTypes::default();
        for value in results.returned {
            found.merge(self.value_here(value)?);
        }
        self.without_locals(found)
    }
}
