//! 여러 줄에 걸친 문장이 몇째 줄부터 몇째 줄까지인지.

use ruff_python_ast::visitor::{Visitor, walk_stmt};
use ruff_python_ast::{Expr, Pattern, Stmt};
use ruff_text_size::{Ranged, TextRange};

use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::use_list::uses::Statement;

/// `source`에서 여러 줄에 걸친 문장.
pub(in crate::actual_uses::python) fn statements(source: &SourceFile) -> Vec<Statement> {
    let mut walk = Walk { source, found: Vec::new() };
    source.body().iter().for_each(|statement| walk.visit_stmt(statement));
    walk.found
}

struct Walk<'a> {
    source: &'a SourceFile,
    found: Vec<Statement>,
}

impl Walk<'_> {
    fn add(&mut self, place: TextRange) {
        let (first_line, last_line) = (self.source.line(place.start()), self.source.line(place.end()));
        if first_line < last_line {
            self.found.push(Statement { file: self.source.path.clone(), first_line, last_line });
        }
    }
}

impl<'a> Visitor<'a> for Walk<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::ClassDef(_)
            | Stmt::If(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::With(_)
            | Stmt::Try(_)
            | Stmt::Match(_) => walk_stmt(self, statement),
            // 함수의 자리에는 데코레이터도 들어 있다.
            one => self.add(one.range()),
        }
    }

    /// 안에 문장을 담는 문장의 머리에 적은 식(예: 상속한 클래스).
    fn visit_expr(&mut self, expression: &'a Expr) {
        self.add(expression.range());
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        self.add(pattern.range());
    }
}
