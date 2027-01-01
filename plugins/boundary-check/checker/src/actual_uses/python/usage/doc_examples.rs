//! docstring에 적은 예시 코드가 무엇을 쓰는지 찾는다.

use ruff_python_ast::visitor::Visitor;

use crate::actual_uses::python::source::bound_names::BoundNames;
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::usage::code_walk::CodeWalk;

impl<'a> CodeWalk<'a> {
    /// docstring 하나에 적은 `examples`를 차례로 본다. 예시에서는 그 모듈의 이름과, 같은 docstring의 예시가 묶은 이름을 쓸 수 있다.
    pub(super) fn doc_examples(&mut self, examples: &'a [SourceFile]) {
        let names = BoundNames::of_examples(examples.iter().map(SourceFile::body));
        let source = self.source;
        self.inside(names, false, |walk| {
            for example in examples {
                walk.source = example;
                walk.visit_body(example.body());
            }
        });
        self.source = source;
    }
}
