//! 함수가 부른 쪽에 무엇을 돌려주고 어떤 예외를 내는지, 본문에서 찾는다.

use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtFunctionDef};

use crate::actual_uses::python::source::bound_names::dotted;

/// 본문에서 찾은, 부른 쪽이 받는 것.
#[derive(Default)]
pub(in crate::actual_uses::python) struct FunctionResults<'a> {
    /// `return`에 적은 값. `None`만 돌려주는 것은 넣지 않는다.
    pub(in crate::actual_uses::python) returned: Vec<&'a Expr>,
    /// `raise`에 적은 예외. 잡은 예외를 그대로 다시 내는 것(`raise`만 적은 것)은 넣지 않는다.
    pub(in crate::actual_uses::python) raised: Vec<&'a Expr>,
    /// `yield`로 하나씩 내주는지.
    pub(in crate::actual_uses::python) is_generator: bool,
}

impl<'a> FunctionResults<'a> {
    pub(in crate::actual_uses::python) fn of(function: &'a StmtFunctionDef) -> Self {
        let mut found = Self::default();
        found.visit_body(&function.body);
        found
    }
}

impl<'a> Visitor<'a> for FunctionResults<'a> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            // 안쪽에 정의한 함수가 돌려주거나 내는 것은 이 함수의 것이 아니다.
            Stmt::FunctionDef(_) => return,
            Stmt::Return(one) => {
                self.returned.extend(one.value.as_deref().filter(|value| !value.is_none_literal_expr()));
            }
            Stmt::Raise(one) => self.raised.extend(one.exc.as_deref()),
            _ => {}
        }
        walk_stmt(self, stmt);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Lambda(_) => {}
            Expr::Yield(_) | Expr::YieldFrom(_) => self.is_generator = true,
            _ => walk_expr(self, expr),
        }
    }
}

/// 하위 클래스나 다른 언어의 코드가 구현하게 둔 함수라, 본문만 보아서는 무엇을 돌려주는지 알 수 없는지.
pub(in crate::actual_uses::python) fn is_left_to_others(function: &StmtFunctionDef) -> bool {
    let ends_with =
        |expr: &Expr, name: &str| dotted(expr).is_some_and(|names| names.last().is_some_and(|last| last == name));
    let is_not_implemented =
        |raised: &Expr| ends_with(raised.as_call_expr().map_or(raised, |call| &call.func), "NotImplementedError");
    let is_empty = |stmt: &Stmt| match stmt {
        // 설명이나 `...`.
        Stmt::Expr(one) => one.value.is_string_literal_expr() || one.value.is_ellipsis_literal_expr(),
        Stmt::Raise(one) => one.exc.as_deref().is_some_and(is_not_implemented),
        _ => false,
    };
    let is_abstract = function.decorator_list.iter().any(|one| ends_with(&one.expression, "abstractmethod"));
    is_abstract || function.body.iter().all(is_empty)
}
