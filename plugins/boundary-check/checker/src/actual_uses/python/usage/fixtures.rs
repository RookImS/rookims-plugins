//! pytest의 픽스처를 쓰는 곳. 테스트나 픽스처는 쓸 픽스처의 이름을 인자의 이름으로 적는다.

use std::num::NonZeroU32;

use ruff_python_ast::StmtFunctionDef;
use ruff_text_size::Ranged;

use crate::actual_uses::python::names::definitions::Target;
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::dotted;
use crate::actual_uses::python::usage::code_walk::CodeWalk;

/// 픽스처를 함께 쓰려고 pytest가 스스로 불러오는 파일.
const SHARED_FIXTURES: &str = "conftest.py";

impl CodeWalk<'_> {
    /// 테스트나 픽스처이면, 인자로 받는 픽스처를 쓴다.
    pub(super) fn requested_fixtures(&mut self, function: &StmtFunctionDef) {
        let is_fixture = function.decorator_list.iter().any(|one| {
            let called = one.expression.as_call_expr().map_or(&one.expression, |call| &*call.func);
            dotted(called).is_some_and(|names| names.last().is_some_and(|last| last == "fixture"))
        });
        if is_fixture || function.name.starts_with("test") {
            for parameter in &*function.parameters {
                self.fixture(parameter.name(), self.line(parameter.start()));
            }
        }
    }

    /// 이름이 `name`인 픽스처. 이 파일에 없으면, 위쪽 디렉터리의 `conftest.py` 가운데 가장 가까운 것에서 온다.
    pub(super) fn fixture(&mut self, name: &str, line: NonZeroU32) {
        let in_file = self.definitions.names(&self.source.path);
        if in_file.is_some_and(|names| names.fixture(name).is_some() || names.get(name).is_some()) {
            return;
        }
        for directory in self.source.path.ancestors() {
            let file = directory.file(SHARED_FIXTURES);
            let Some(names) = self.definitions.names(&file) else { continue };
            let defined = names.fixture(name).map_or(name, |function| function);
            if names.get(defined).is_some() {
                let targets = self.definitions.member(&Module::File(file), defined).into_iter();
                let targets = targets.filter(|target| matches!(target, Target::Defined { .. })).collect();
                return self.record(line, targets);
            }
        }
    }
}
