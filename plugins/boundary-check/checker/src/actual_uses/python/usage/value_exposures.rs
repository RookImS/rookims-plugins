//! 타입을 적지 않은 변수, 반환값과 함수가 내는 예외가 밖에 드러내는 타입을, 거기에 적힌 값을 보고 적는다(규칙 3.4절).

use std::num::NonZeroU32;

use ruff_python_ast::{Expr, StmtFunctionDef};
use ruff_text_size::Ranged;

use crate::actual_uses::python::source::assignments::LocalAssignments;
use crate::actual_uses::python::source::bound_names::{Origin, is_dunder};
use crate::actual_uses::python::source::function_results::{FunctionResults, is_left_to_others};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::python::usage::recorder::Recorder;
use crate::actual_uses::python::usage::special_methods::is_fixed_by_language;
use crate::actual_uses::python::usage::type_names::beginnings;
use crate::actual_uses::python::usage::values::decorators::Wrapped;
use crate::actual_uses::python::usage::values::held_values::{HeldTypes, gathered, is_defined_elsewhere};
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;
use crate::actual_uses::use_list::uses::TypeSource;

/// 객체를 만드는 특수 메서드. 부르는 쪽이 받는 것은 언제나 그 클래스의 객체다.
const CONSTRUCTORS: [&str; 2] = ["__init__", "__new__"];

/// 파일 하나를 볼 때 필요한 것.
pub(super) struct ValueExposures<'a> {
    pub(super) source: &'a SourceFile,
    pub(super) outline: &'a Outline<'a>,
    pub(super) project: &'a Project<'a>,
}

impl<'a> ValueExposures<'a> {
    /// 찾은 것을 `recorder`에 적는다.
    pub(super) fn record(&self, recorder: &mut Recorder<'_>) {
        self.variables(recorder);
        for path in self.outline.paths() {
            self.functions(path, recorder);
            self.fields(path, recorder);
        }
    }

    pub(super) fn walk(&self) -> CodeWalk<'a> {
        CodeWalk::new(self.source, self.project)
    }

    /// 모듈에 바로 정의한 변수에 담은 것.
    fn variables(&self, recorder: &mut Recorder<'_>) {
        for name in self.outline.variables() {
            let Some(is_code) = self.is_variable(name) else { continue };
            let mut reader = ValueReader::at(self.walk(), name);
            let held = reader.held_by_variable(name);
            // 클래스를 만들거나, 클래스, 함수, 타입에 다른 이름을 붙인 것은, 그 이름을 쓰는 곳에서 본다.
            let is_name = |value: &Expr| {
                reader.names_type(value) || reader.names_code(value) || reader.makes_class(&self.source.path, value)
            };
            if is_defined_elsewhere(&held) || held.iter().filter_map(HeldTypes::assigned_in_body).any(is_name) {
                continue;
            }
            let names = [name.to_owned()];
            // 함수나 클래스를 정의한 이름이면, 모르는 것을 다시 담았어도 거기에 적힌 타입이 있다.
            let unknown = if is_code { &[][..] } else { &names[..] };
            tell(recorder, &names, unknown, self.settled(&mut reader, held));
        }
    }

    /// 밖에서 보이고, 타입을 적지 않은 변수이면, 함수나 클래스를 정의하기도 한 이름인지. 언어가 뜻을 정한 이름(예: `__all__`)은 아니다.
    fn is_variable(&self, name: &str) -> Option<bool> {
        let names = self.project.definitions.names(&self.source.path);
        let origins = names.and_then(|names| names.get(name)).unwrap_or_default();
        let is_imported = |origin: &Origin| matches!(origin, Origin::Module(_) | Origin::Member { .. });
        let is_typed = !self.outline.annotations(name).is_empty();
        let is_seen = || !self.walk().outside_names(name).is_empty();
        (!origins.iter().any(is_imported) && !is_typed && !is_dunder(name) && is_seen())
            .then(|| origins.iter().any(|origin| matches!(origin, Origin::Code)))
    }

    /// `held`에서 변수나 필드를 정의하는 것마다, 담은 줄과 거기에서 끝까지 따라가 알아낸 것.
    pub(super) fn settled(
        &self,
        reader: &mut ValueReader<'a>,
        held: Vec<HeldTypes<'a>>,
    ) -> Vec<(NonZeroU32, HeldTypes<'a>)> {
        let settled = |mut one: HeldTypes<'a>| {
            let value = one.defining()?;
            let types = if self.is_shown_by_signature(&one, value) {
                Some(ValueTypes::plain())
            } else {
                one.types.take().and_then(|types| reader.settled(types))
            };
            Some((self.source.line(value.start()), one.with(types)))
        };
        held.into_iter().filter_map(settled).collect()
    }

    /// 밖에서 보이는 함수의 인자를 그대로 담은 것인지. 그 타입은 서명에서 이미 보았다.
    fn is_shown_by_signature(&self, held: &HeldTypes<'_>, value: &Expr) -> bool {
        let Some((path, one)) = held.in_function else { return false };
        one.within.is_empty() && is_parameter(one.function, value) && !self.walk().outside_names(path).is_empty()
    }

    /// `path`에 정의한 함수가 돌려주는 것과 내는 예외.
    fn functions(&self, path: &str, recorder: &mut Recorder<'_>) {
        let names = self.walk().outside_names(path);
        if names.is_empty() {
            return;
        }
        let reader = ValueReader::at(self.walk(), path);
        let called = reader.called_functions(self.outline, path);
        for function in self.outline.functions(path) {
            let results = FunctionResults::of(function);
            self.raised(path, function, &results, &names, recorder);
            let is_called = called.iter().any(|one| std::ptr::eq(*one, function));
            if is_fixed_by_language(&function.name) || !is_called {
                continue;
            }
            let is_known = function.returns.is_some()
                || CONSTRUCTORS.contains(&&*function.name)
                || self.returned(path, function, &results, &names, recorder);
            if !is_known || !reader.walk.writes_parameters(function) {
                expose(recorder, &names, self.source.line(function.name.start()), &TypeSource::NotWritten, false);
            }
        }
    }

    /// 반환 타입을 적지 않은 `function`이 돌려주는 값의 타입을 적는다. 돌려주는 것을 모두 알아냈는지를 답한다.
    fn returned(
        &self,
        path: &str,
        function: &'a StmtFunctionDef,
        results: &FunctionResults<'_>,
        names: &[String],
        recorder: &mut Recorder<'_>,
    ) -> bool {
        let wrapped = ValueReader::at(self.walk(), path).wrapped(function);
        if let Some(Wrapped { has_body, types }) = &wrapped {
            show(recorder, names, self.source.line(function.name.start()), types);
            if !has_body {
                return true;
            }
        }
        let mut reader = ValueReader::inside(self.walk(), path, function);
        let found: Vec<Option<ValueTypes>> = results.returned.iter().map(|value| reader.types_of(value)).collect();
        for (value, types) in results.returned.iter().zip(&found) {
            let line = self.source.line(value.start());
            if let Some(types) = types {
                show(recorder, names, line, types);
            }
        }
        // 비워 둔 값(예: `[]`)만 돌려주면 무엇을 담을지 알 수 없다.
        let is_told = found.is_empty() || found.iter().flatten().any(|one| one.is_told);
        let is_written_here = wrapped.is_some() && !results.is_generator && !is_left_to_others(function);
        is_written_here && is_told && found.iter().all(Option::is_some)
    }

    /// `function`이 직접 내는 예외의 타입을 적는다.
    fn raised(
        &self,
        path: &str,
        function: &'a StmtFunctionDef,
        results: &FunctionResults<'_>,
        names: &[String],
        recorder: &mut Recorder<'_>,
    ) {
        let mut reader = ValueReader::inside(self.walk(), path, function);
        for raised in &results.raised {
            let line = self.source.line(raised.start());
            let Some(found) = reader.raised(raised) else {
                expose(recorder, names, line, &TypeSource::NotWritten, true);
                continue;
            };
            for source in found.shown {
                // `Any`로 받은 예외를 내는 것이면, 무엇을 내는지 적지 않은 것이다.
                let source = if source == TypeSource::Untyped { TypeSource::NotWritten } else { source };
                expose(recorder, names, line, &source, true);
            }
            for library in found.libraries.iter().flat_map(|name| beginnings(name)) {
                expose(recorder, names, line, &TypeSource::Library(library), true);
            }
        }
    }
}

impl ValueReader<'_> {
    /// 프로젝트의 클래스, 함수, 모듈을 이름으로 가리키기만 하는 식인지.
    fn names_code(&self, expr: &Expr) -> bool {
        let is_code = |meaning: &Meaning| matches!(meaning, Meaning::Class(_) | Meaning::Function(_) | Meaning::Module);
        self.find(expr).iter().any(|one| one.rest.is_empty() && is_code(&one.meaning))
    }

    /// 이 파일에 정의한 함수를 이름으로 가리키기만 하는 식인지.
    pub(super) fn names_function_here(&self, expr: &Expr) -> bool {
        let is_here =
            |meaning: &Meaning| matches!(meaning, Meaning::Function(name) if name.file == self.walk.source.path);
        self.find(expr).iter().any(|one| one.rest.is_empty() && is_here(&one.meaning))
    }
}

/// `value`가 `function`의 인자의 이름뿐이고, 그 인자에 다른 것을 다시 담지 않는지.
fn is_parameter(function: &StmtFunctionDef, value: &Expr) -> bool {
    let Some(name) = value.as_name_expr().map(|one| one.id.as_str()) else { return false };
    function.parameters.iter().any(|one| one.name() == name) && !LocalAssignments::of(function).rebinds(name)
}

/// 이름이나 필드 하나에 담은 `held`마다, 그 줄에서 드러나는 타입을 `names`가 드러낸다고 적는다. 무엇을 담는지 알 수 없으면, `unknown`의 타입을
/// 알 수 없다고 처음 담은 줄에 한 번 적는다.
pub(super) fn tell(
    recorder: &mut Recorder<'_>,
    names: &[String],
    unknown: &[String],
    held: Vec<(NonZeroU32, HeldTypes<'_>)>,
) {
    let (lines, held): (Vec<NonZeroU32>, Vec<HeldTypes<'_>>) = held.into_iter().unzip();
    for (line, one) in lines.iter().zip(&held) {
        if let Some(types) = &one.types {
            show(recorder, names, *line, types);
        }
    }
    if let Some(line) = lines.into_iter().min().filter(|_| gathered(&held).is_none()) {
        expose(recorder, unknown, line, &TypeSource::NotWritten, false);
    }
}

/// 값에서 알아낸 `types`를 `names`가 드러낸다고 적는다.
fn show(recorder: &mut Recorder<'_>, names: &[String], line: NonZeroU32, types: &ValueTypes) {
    types.shown.iter().for_each(|source| expose(recorder, names, line, source, false));
    recorder.type_variables.extend(types.aliases.iter().cloned());
    for library in types.libraries.iter().flat_map(|name| beginnings(name)) {
        expose(recorder, names, line, &TypeSource::LibraryValue(library), false);
    }
}

fn expose(recorder: &mut Recorder<'_>, names: &[String], line: NonZeroU32, source: &TypeSource, raised: bool) {
    for name in names {
        recorder.expose(line, name, source.clone(), raised);
    }
}
