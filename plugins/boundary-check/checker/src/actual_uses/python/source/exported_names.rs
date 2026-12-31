//! 모듈이 `__all__`로 내보내는 이름. `__all__`을 만드는 모양 가운데 코드만 읽어 알 수 있는 것은 typing 명세의 'Library interface' 절에
//! 있다.

use ruff_python_ast::visitor::{Visitor, walk_expr, walk_stmt};
use ruff_python_ast::{Expr, Operator, Stmt};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::source::bound_names::dotted;

/// 모듈이 내보내는 이름을 적어 두는 변수.
pub(in crate::actual_uses::python) const EXPORTS: &str = "__all__";

/// 목록에 든 것을 바꾸는 메서드.
const CHANGING_METHODS: [&str; 6] = ["append", "clear", "extend", "insert", "pop", "remove"];

/// `__all__`을 만드는 한 단계. 적힌 차례로 적용한다.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::python) enum ExportStep {
    Add(String),
    Remove(String),
    /// 점으로 이은 이름이 가리키는 목록을 더한다. 다른 모듈의 `__all__`이면 무엇이 들어 있는지 알 수 있다.
    AddList {
        names: Vec<String>,
        at: TextSize,
    },
}

/// 모듈의 `__all__`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(in crate::actual_uses::python) enum ExportedNames {
    /// 적지 않았다.
    #[default]
    NotWritten,
    Written(Vec<ExportStep>),
    /// 실행해 보아야 무엇이 들어 있는지 알 수 있다. 그렇게 만든 자리를 담는다.
    DecidedAtRunTime(TextSize),
}

impl ExportedNames {
    pub(in crate::actual_uses::python) fn of_module(body: &[Stmt]) -> Self {
        let mut reader = Reader::default();
        reader.visit_body(body);
        reader.exported
    }
}

/// 모듈을 훑으며 `__all__`을 만들거나 고치는 곳을 읽는다.
#[derive(Default)]
struct Reader {
    exported: ExportedNames,
    /// 조건문처럼, 안의 문장이 실행되지 않을 수도 있는 것의 안인지.
    may_be_skipped: bool,
    /// 함수나 클래스의 안인지. 여기에서 대입하는 `__all__`은 모듈의 것이 아니다.
    in_definition: bool,
}

impl Reader {
    /// `__all__`에 새 목록을 대입한다. 조건에 따라 다른 목록을 대입하면, 어느 쪽에든 있는 이름을 모두 내보내는 것으로 본다.
    fn assign(&mut self, steps: Option<Vec<ExportStep>>, at: TextSize) {
        let known = std::mem::take(&mut self.exported);
        let Some(steps) = steps else {
            self.exported = ExportedNames::DecidedAtRunTime(at);
            return;
        };
        let names_itself = |step: &ExportStep| matches!(step, ExportStep::AddList { names, .. } if matches!(&names[..], [name] if name == EXPORTS));
        if self.may_be_skipped || steps.iter().any(names_itself) {
            self.exported = known;
        }
        self.change(Some(steps.into_iter().filter(|step| !names_itself(step)).collect()), at);
    }

    /// 지금까지의 `__all__`에 `steps`를 더한다. 읽을 수 없는 것이면 `None`이다.
    fn change(&mut self, steps: Option<Vec<ExportStep>>, at: TextSize) {
        let is_sure = |step: &ExportStep| !(self.may_be_skipped && matches!(step, ExportStep::Remove(_)));
        self.exported = match (std::mem::take(&mut self.exported), steps) {
            (ExportedNames::DecidedAtRunTime(at), _) => ExportedNames::DecidedAtRunTime(at),
            (_, None) => ExportedNames::DecidedAtRunTime(at),
            (ExportedNames::NotWritten, Some(steps)) => ExportedNames::Written(steps),
            (ExportedNames::Written(known), Some(steps)) => {
                ExportedNames::Written(known.into_iter().chain(steps.into_iter().filter(is_sure)).collect())
            }
        };
    }
}

impl<'a> Visitor<'a> for Reader {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        let at = stmt.start();
        if self.in_definition {
            if matches!(stmt, Stmt::Global(global) if global.names.iter().any(|name| name == EXPORTS)) {
                self.exported = ExportedNames::DecidedAtRunTime(at);
            }
            return walk_stmt(self, stmt);
        }
        match stmt {
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {
                self.in_definition = true;
                walk_stmt(self, stmt);
                self.in_definition = false;
            }
            Stmt::Assign(assign) if assign.targets.iter().any(is_exports) => self.assign(listed(&assign.value), at),
            Stmt::AnnAssign(assign) if is_exports(&assign.target) => {
                if let Some(value) = &assign.value {
                    self.assign(listed(value), at);
                }
            }
            // 목록에 목록을 이어 붙이는 연산은 `+=`뿐이다.
            Stmt::AugAssign(assign) if is_exports(&assign.target) => self.change(listed(&assign.value), at),
            // 다른 모듈의 `__all__`을 그대로 가져와 쓴다.
            Stmt::ImportFrom(import) => {
                if import.names.iter().any(|alias| alias.asname.as_ref().unwrap_or(&alias.name) == EXPORTS) {
                    if !self.may_be_skipped {
                        self.exported = ExportedNames::default();
                    }
                    self.change(Some(vec![ExportStep::AddList { names: vec![EXPORTS.to_owned()], at }]), at);
                }
            }
            Stmt::Expr(one) if method_of_exports(&one.value).is_some() => {
                let steps = method_of_exports(&one.value).and_then(|(method, argument)| match (method, argument) {
                    ("append", Some(Expr::StringLiteral(name))) => Some(vec![ExportStep::Add(name.value.to_string())]),
                    ("remove", Some(Expr::StringLiteral(name))) => {
                        Some(vec![ExportStep::Remove(name.value.to_string())])
                    }
                    ("extend", Some(list)) => listed(list),
                    // 차례만 바뀐다.
                    ("reverse" | "sort", _) => Some(Vec::new()),
                    _ => None,
                });
                self.change(steps, at);
            }
            _ => {
                let before = std::mem::replace(&mut self.may_be_skipped, true);
                walk_stmt(self, stmt);
                self.may_be_skipped = before;
            }
        }
    }

    /// 위에서 읽은 문장이 아닌 곳에서 `__all__`을 바꾸는지 본다.
    fn visit_expr(&mut self, expr: &'a Expr) {
        let changes = match expr {
            Expr::Name(name) => name.id == EXPORTS && !name.ctx.is_load() && !self.in_definition,
            Expr::Subscript(part) => is_exports(&part.value) && !part.ctx.is_load(),
            _ => method_of_exports(expr).is_some_and(|(method, _)| CHANGING_METHODS.contains(&method)),
        };
        if changes {
            self.exported = ExportedNames::DecidedAtRunTime(expr.start());
        }
        walk_expr(self, expr);
    }
}

fn is_exports(expr: &Expr) -> bool {
    matches!(expr, Expr::Name(name) if name.id == EXPORTS)
}

/// `__all__`의 메서드를 부르는 식이면, 메서드의 이름과 하나뿐인 인자.
fn method_of_exports(expr: &Expr) -> Option<(&str, Option<&Expr>)> {
    let call = expr.as_call_expr()?;
    let method = call.func.as_attribute_expr().filter(|method| is_exports(&method.value))?;
    let argument = if call.arguments.len() == 1 { call.arguments.args.first() } else { None };
    Some((&method.attr, argument))
}

/// 목록을 만드는 식에 든 것. 코드만 읽어서는 알 수 없으면 `None`.
fn listed(expr: &Expr) -> Option<Vec<ExportStep>> {
    let items = match expr {
        Expr::List(list) => &list.elts,
        Expr::Tuple(tuple) => &tuple.elts,
        Expr::BinOp(sum) if sum.op == Operator::Add => {
            return Some([listed(&sum.left)?, listed(&sum.right)?].concat());
        }
        _ => return dotted(expr).map(|names| vec![ExportStep::AddList { names, at: expr.start() }]),
    };
    let steps = items.iter().map(|item| match item {
        Expr::StringLiteral(name) => Some(vec![ExportStep::Add(name.value.to_string())]),
        Expr::Starred(list) => listed(&list.value),
        _ => None,
    });
    Some(steps.collect::<Option<Vec<_>>>()?.concat())
}
