//! 파일을 바로 실행할 때만 실행되는 코드를 가려낸다. 모듈을 불러온 쪽에는 거기에서 정의한 이름이 없다.

use ruff_python_ast::{BoolOp, CmpOp, Expr};

/// 파일을 바로 실행할 때만 참인 조건인지(예: `__name__ == "__main__"`).
pub(super) fn is_run_directly(test: &Expr) -> bool {
    let is_name = |expr: &Expr| expr.as_name_expr().is_some_and(|name| name.id == "__name__");
    let is_main = |expr: &Expr| expr.as_string_literal_expr().is_some_and(|text| text.value.to_str() == "__main__");
    match test {
        Expr::BoolOp(one) => one.op == BoolOp::And && one.values.iter().any(is_run_directly),
        Expr::Compare(one) => {
            *one.ops == [CmpOp::Eq] && one.operands.iter().any(is_name) && one.operands.iter().any(is_main)
        }
        _ => false,
    }
}
