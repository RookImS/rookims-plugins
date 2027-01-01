//! 식이 놓인 자리. 거기에 적은 글을 무엇으로 읽을지와, 적은 값이 다른 곳에 넘어가는지를 정한다.

use ruff_python_ast::Expr;
use ruff_python_ast::visitor::Visitor;

use crate::actual_uses::python::usage::code_walk::CodeWalk;

/// 식이 놓인 자리.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    /// 다른 곳에 넘기거나 담아 둘 수 있는 값.
    Value,
    /// 비교하거나 참인지 보는 것처럼 그 자리에서 살펴보고 끝나거나, 로거의 이름처럼 이름으로만 쓰는 값. 코드를 불러오는 데 쓰지 않는다.
    Inspected,
    Type,
    /// 값을 적는 자리에 있는 `X[…]`의 안. `X`가 제네릭 클래스이면 타입이고, 목록이나 표이면 값이다.
    PerhapsType,
}

impl Place {
    /// 이 자리에 놓인 `expr`의 안쪽이 놓이는 자리. 살펴보는 자리에서도, 값을 묶거나 고르기만 하는 식이 아니면 안쪽의 값을 다른 곳에 넘길 수
    /// 있다(예: `f(load) == x`, `if (y := load)`).
    pub(super) fn inside(self, expr: &Expr) -> Self {
        let gathers = matches!(
            expr,
            Expr::BinOp(_)
                | Expr::BoolOp(_)
                | Expr::If(_)
                | Expr::List(_)
                | Expr::Set(_)
                | Expr::Starred(_)
                | Expr::Tuple(_)
        );
        if self == Self::Inspected && !gathers { Self::Value } else { self }
    }
}

impl CodeWalk<'_> {
    /// `place`에 놓인 식을 본다.
    pub(super) fn visit_in(&mut self, place: Place, expr: &Expr) {
        self.placed(place, |walk| walk.visit_expr(expr));
    }

    /// `walk`가 보는 식들이 `place`에 놓인 것으로 본다.
    pub(super) fn placed(&mut self, place: Place, walk: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.place, place);
        walk(self);
        self.place = before;
    }
}
