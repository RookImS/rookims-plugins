//! 타입을 적지 않은 변수, 반환값과 함수가 내는 예외가 밖에 드러내는 타입을, 거기에 적힌 값을 보고 적는다(규칙 3.4절).

use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::rc::Rc;

use ruff_python_ast::{Expr, StmtFunctionDef};
use ruff_text_size::Ranged;

use crate::actual_uses::python::source::assignments::{Held, Holder, assignments};
use crate::actual_uses::python::source::bound_names::{Origin, dotted, is_dunder};
use crate::actual_uses::python::source::function_results::{FunctionResults, is_left_to_others};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::python::usage::recorder::Recorder;
use crate::actual_uses::python::usage::showing::Heirs;
use crate::actual_uses::python::usage::special_methods::is_fixed_by_language;
use crate::actual_uses::python::usage::type_names::beginnings;
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_sources::{HeldTypes, gathered};
use crate::actual_uses::python::usage::values::value_types::ValueTypes;
use crate::actual_uses::use_list::uses::TypeSource;

/// 객체를 만드는 특수 메서드. 부르는 쪽이 받는 것은 언제나 그 클래스의 객체다.
const CONSTRUCTORS: [&str; 2] = ["__init__", "__new__"];

/// 파일 하나를 볼 때 필요한 것.
pub(super) struct ValueExposures<'a> {
    pub(super) source: &'a SourceFile,
    pub(super) outline: &'a Outline<'a>,
    pub(super) project: &'a Project<'a>,
    pub(super) heirs: Rc<Heirs>,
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
        CodeWalk::new(self.source, self.project, self.heirs.clone())
    }

    /// 모듈에 바로 정의한 변수에 담은 것.
    fn variables(&self, recorder: &mut Recorder<'_>) {
        let mut reader = ValueReader::at(self.walk(), "");
        let mut variables: BTreeMap<&str, Vec<Held<'_>>> = BTreeMap::new();
        for (holder, held) in assignments(self.source.body()) {
            if let Holder::Name(name) = holder
                && self.is_plain_variable(name)
            {
                variables.entry(name).or_default().push(held);
            }
        }
        // 클래스나 함수에 다른 이름을 붙이거나 타입에 이름을 붙인 것은, 그 이름을 쓰는 곳에서 본다.
        let is_name = |held: &Held<'_>| matches!(held, Held::Value(value) if reader.names_type(value) || reader.names_code(value));
        variables.retain(|_, held| !held.iter().any(is_name));
        for (name, held) in variables {
            let held = reader.without_other_uses(held).into_iter().filter_map(|one| {
                let types = reader.held(one).and_then(|found| reader.settled(found));
                Some((self.source.line(assigned(one)?.start()), HeldTypes::new(one, types)))
            });
            let names = [name.to_owned()];
            tell(recorder, &names, &names, held.collect());
        }
    }

    /// 밖에서 보이고, 타입을 적지 않았으며, 대입한 값으로만 정의한 변수인지. 언어가 뜻을 정한 이름(예: `__all__`)은 아니다.
    fn is_plain_variable(&self, name: &str) -> bool {
        let names = self.project.definitions.names(&self.source.path);
        let origins = names.and_then(|names| names.get(name)).unwrap_or_default();
        let is_value = |origin: &Origin| matches!(origin, Origin::Value | Origin::Alias(_));
        origins.iter().all(is_value)
            && self.outline.annotations(name).is_empty()
            && !is_dunder(name)
            && !self.walk().outside_names(name).is_empty()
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
        !results.is_generator && !is_left_to_others(function) && is_told && found.iter().all(Option::is_some)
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
            let sources = reader.raised(raised).map_or_else(
                || vec![TypeSource::NotWritten],
                |found| {
                    found
                        .shown
                        .into_iter()
                        .chain(found.libraries.iter().flat_map(|name| beginnings(name).map(TypeSource::Library)))
                        .collect()
                },
            );
            let line = self.source.line(raised.start());
            for source in sources {
                expose(recorder, names, line, &source, true);
            }
        }
    }
}

impl ValueReader<'_> {
    /// 프로젝트의 클래스, 함수, 모듈을 이름으로 가리키기만 하는 식인지.
    fn names_code(&self, expr: &Expr) -> bool {
        let found = dotted(expr).map_or_else(Vec::new, |names| self.find(&names));
        let is_code = |meaning: &Meaning| matches!(meaning, Meaning::Class(_) | Meaning::Function(_) | Meaning::Module);
        found.iter().any(|one| one.rest.is_empty() && is_code(&one.meaning))
    }
}

/// 대입해서 담거나 컨테이너에 넣은 것이면 그 값. `for`나 `with`로 잠깐 담는 것은 변수를 정의하려는 것이 아니다.
pub(super) fn assigned(held: Held<'_>) -> Option<&Expr> {
    match held {
        Held::Value(value) | Held::PartOf(value) | Held::PutInto(value) => Some(value),
        Held::Written(_) | Held::Caught(_) | Held::TakenFrom(_) | Held::Function(_) | Held::Unclear => None,
    }
}

/// 이름이나 필드 하나에 담은 `held`마다, 그 줄에서 드러나는 타입을 `names`가 드러낸다고 적는다. 무엇을 담는지 알 수 없으면, `unknown`의 타입을
/// 알 수 없다고 처음 담은 줄에 한 번 적는다.
pub(super) fn tell(
    recorder: &mut Recorder<'_>,
    names: &[String],
    unknown: &[String],
    held: Vec<(NonZeroU32, HeldTypes)>,
) {
    let (lines, held): (Vec<NonZeroU32>, Vec<HeldTypes>) = held.into_iter().unzip();
    for (line, one) in lines.iter().zip(&held) {
        if let Some(types) = &one.types {
            show(recorder, names, *line, types);
        }
    }
    let is_told = gathered(&held).is_some_and(|found| found.is_told);
    if let Some(line) = lines.into_iter().min().filter(|_| !is_told) {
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
