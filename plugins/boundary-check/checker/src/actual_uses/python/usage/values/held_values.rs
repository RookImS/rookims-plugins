//! 이름이나 필드 하나에 담거나 넣은 것을 모두 보고, 무엇이 담겨 있는지 알아낸다(규칙 3.4절).

use ruff_python_ast::Expr;
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::assignments::{Held, HeldInFunction};
use crate::actual_uses::python::source::bound_names::{BoundNames, dotted};
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::untyped_types::{holds_anything, is_builtin_container};
use crate::actual_uses::python::usage::values::plain_values::is_text;
use crate::actual_uses::python::usage::values::value_calls::is_class_name;
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::{Role, ValueTypes};

/// 이름에 담아 둔 것. 거기에 넣거나 더하는 것(예: `a.add(b)`, `a += b`)이 무엇을 뜻하는지는 담아 둔 것이 정한다.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kept {
    /// 언어의 컨테이너. 넣은 것이 그 안에 든다.
    Container,
    /// 문자열. 무엇을 더해도 문자열이다.
    Text,
    /// 프로젝트의 클래스로 만든 객체. 넣는 것이 아니라 그 객체에 일을 시키는 것이다.
    OwnObject,
    /// 라이브러리의 클래스로 만든 객체.
    LibraryObject,
    /// 그 밖의 것이거나, 무엇인지 모르는 것.
    Other,
}

/// 변수나 필드 하나에 담거나 넣은 것 하나와, 거기에서 알아낸 것.
pub(in crate::actual_uses::python::usage) struct HeldTypes<'a> {
    held: Held<'a>,
    /// 함수의 안에서 담았으면 그것과 함수의 이름.
    pub(in crate::actual_uses::python::usage) in_function: Option<&'a (String, HeldInFunction<'a>)>,
    /// 대입한 것이 아니라, 담아 둔 컨테이너에 넣은 것인지.
    is_put_in: bool,
    /// 알 수 없으면 `None`이다.
    pub(in crate::actual_uses::python::usage) types: Option<ValueTypes>,
}

impl<'a> HeldTypes<'a> {
    /// 변수나 필드를 정의하는 것이면 그 값. 본문의 `for`나 `with`로 잠깐 담는 것은 변수를 정의하려는 것이 아니다.
    pub(in crate::actual_uses::python::usage) fn defining(&self) -> Option<&'a Expr> {
        match self.held {
            Held::Value(value) | Held::PartOf(value) | Held::PutInto(value) | Held::AddedTo(value) => Some(value),
            Held::TakenFrom(value) => self.in_function.map(|_| value),
            Held::Written(_) | Held::Caught(_) | Held::Function(_) | Held::Unclear => None,
        }
    }

    /// 모듈이나 클래스의 본문에서 대입한 것이면 그 값.
    pub(in crate::actual_uses::python::usage) fn assigned_in_body(&self) -> Option<&'a Expr> {
        if let (Held::Value(value), None) = (self.held, self.in_function) { Some(value) } else { None }
    }

    /// `types`를 알아낸 것으로 한다.
    pub(in crate::actual_uses::python::usage) fn with(self, types: Option<ValueTypes>) -> Self {
        Self { types, ..self }
    }
}

/// 이름 하나에 담은 `held`가, 이미 담아 둔 것에 넣거나 더한 것뿐인지. 그러면 이름을 정의한 곳은 따로 있다(예: 상속한 클래스).
pub(in crate::actual_uses::python::usage) fn is_defined_elsewhere(held: &[HeldTypes<'_>]) -> bool {
    held.iter().all(|one| matches!(one.held, Held::PutInto(_) | Held::AddedTo(_)))
}

/// 변수나 필드 하나에 담은 `held`를 모두 보고 알아낸 것. 대입한 것 가운데 아는 것이 있으면 그것으로 알고, 비워 둔 값만 대입했으면 거기에 넣은
/// 것으로 안다.
pub(in crate::actual_uses::python::usage) fn gathered(held: &[HeldTypes<'_>]) -> Option<ValueTypes> {
    let (put_in, assigned): (Vec<_>, Vec<_>) = held.iter().partition(|one| one.is_put_in);
    let tells = |all: &[&HeldTypes<'_>]| all.iter().any(|one| one.types.as_ref().is_some_and(ValueTypes::tells_all));
    let is_known = tells(&assigned) || tells(&put_in) && assigned.iter().all(|one| one.types.is_some());
    is_known.then(|| {
        let mut all = ValueTypes::default();
        held.iter().filter_map(|one| one.types.clone()).for_each(|types| all.merge(types));
        all.filled()
    })
}

impl<'a> ValueReader<'a> {
    /// 이 파일의 변수나 필드 `path`에 담거나 넣은 것마다, 거기에서 알아낸 것. 적힌 타입이 있으면 그것만 본다.
    pub(in crate::actual_uses::python::usage) fn held_by_variable(&mut self, path: &str) -> Vec<HeldTypes<'a>> {
        let Some((_, outline)) = self.walk.definitions.source(&self.walk.source.path) else { return vec![] };
        let in_functions = outline.held_in_functions(path);
        let in_body = outline.held(path).iter().map(|one| (one.held, None));
        // 함수를 정의한 것은 담은 것이 아니다.
        let all = in_body.chain(in_functions.iter().map(|one| (one.1.held, Some(one))));
        let all: Vec<_> = all.filter(|one| !matches!(one.0, Held::Function(_))).collect();
        let (written, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|one| matches!(one.0, Held::Written(_)));
        let all = if written.is_empty() { others } else { written };
        let kept = self.kept(all.iter().map(|one| one.0));
        let class = path.rsplit_once('.').map(|(class, _)| self.named_here(class));
        let types = |(held, in_function): (Held<'a>, Option<&'a (String, HeldInFunction<'a>)>)| {
            let types = match in_function {
                Some((function, one)) => self.held_in_function(function, one, kept),
                None => self.held(held, kept).and_then(|types| match &class {
                    Some(class) => self.read_from_class(class, held, types),
                    None => Some(types),
                }),
            };
            HeldTypes { held, in_function, is_put_in: is_put_in(held, kept), types }
        };
        all.into_iter().map(types).collect()
    }

    /// 이 파일의 `path`.
    pub(in crate::actual_uses::python::usage) fn named_here(&self, path: &str) -> DefinedName {
        DefinedName { file: self.walk.source.path.clone(), path: path.to_owned() }
    }

    /// 함수 `function`의 안에서 변수나 필드에 담은 것.
    fn held_in_function(&self, function: &str, one: &HeldInFunction<'a>, kept: Kept) -> Option<ValueTypes> {
        let walk = CodeWalk::new(self.walk.source, self.walk.project);
        let mut reader = ValueReader::inside(walk, function, one.function);
        reader.is_ordered = one.within.is_empty();
        for inner in &one.within {
            reader.walk.enter(BoundNames::of_function(Some(&inner.parameters), &inner.body));
        }
        let found = reader.held(one.held, kept);
        one.within.iter().for_each(|_| reader.walk.leave());
        found.and_then(|found| reader.without_locals(found))
    }

    /// 지금 보는 함수의 인자나 지역 변수 `name`에, `at`에서 담겨 있는 것.
    pub(super) fn held_by_local(&mut self, name: &str, at: Option<TextSize>) -> Option<ValueTypes> {
        let local = self.function.clone()?;
        // 적힌 타입이 있으면, 거기에 담거나 넣는 것은 모두 그 타입에 맞는 것이다.
        if let Some(written) = local.assignments.written(name) {
            return Some(self.written(written));
        }
        let parameter = local.function.parameters.iter().find(|one| one.name() == name);
        let (held, is_from_start) = local.assignments.reaching(name, at);
        // 여기에서 담는 것이 보이지 않으면 무엇인지 알 수 없다.
        if parameter.is_none() && held.is_empty() {
            return None;
        }
        let mut found = match parameter.filter(|_| is_from_start) {
            Some(parameter) => self.written(parameter.annotation()?),
            None => ValueTypes::default(),
        };
        // 담은 것 가운데 무엇을 담는지 아는 것이 있으면, 비워 둔 것에도 같은 것이 든다(예: `if names is None: names = []`).
        let mut is_known = found.tells_all();
        let kept = self.kept(held.iter().copied());
        for one in held {
            let types = self.held(one, kept)?;
            is_known |= types.tells_all();
            found.merge(types);
        }
        (!found.has_empty || is_known).then(|| found.filled())
    }

    /// 이름이나 필드 하나에 담은 `held`가 무엇인지.
    fn kept<'e>(&self, held: impl Iterator<Item = Held<'e>>) -> Kept {
        let values: Vec<&Expr> =
            held.filter_map(|one| if let Held::Value(value) = one { Some(value) } else { None }).collect();
        if values.iter().any(|value| self.makes_container(value)) {
            return Kept::Container;
        }
        if !values.is_empty() && values.iter().all(|value| is_text(value)) {
            return Kept::Text;
        }
        let called = values.iter().filter_map(|value| value.as_call_expr()).map(|call| &*call.func);
        let called: Vec<&Expr> = called.filter(|function| is_class_name(function)).collect();
        let is_own = |function: &&Expr| self.find(function).iter().any(|one| matches!(one.meaning, Meaning::Class(_)));
        match &called[..] {
            [] => Kept::Other,
            called if called.iter().any(is_own) => Kept::OwnObject,
            _ => Kept::LibraryObject,
        }
    }

    /// 언어의 컨테이너를 만드는 식인지.
    pub(super) fn makes_container(&self, expr: &Expr) -> bool {
        match expr {
            Expr::List(_)
            | Expr::Dict(_)
            | Expr::Set(_)
            | Expr::Tuple(_)
            | Expr::ListComp(_)
            | Expr::DictComp(_)
            | Expr::SetComp(_) => true,
            // 컨테이너를 잇거나 되풀이한 것(예: `[None] * 3`).
            Expr::BinOp(one) => self.makes_container(&one.left) || self.makes_container(&one.right),
            Expr::BoolOp(one) => one.values.iter().any(|one| self.makes_container(one)),
            Expr::If(one) => self.makes_container(&one.body) || self.makes_container(&one.orelse),
            Expr::Call(call) => self.is_container(&call.func),
            _ => false,
        }
    }

    /// 부르면 언어의 컨테이너를 만드는 것인지(예: `dict`, `dict.fromkeys`, `collections.deque`).
    pub(super) fn is_container(&self, maker: &Expr) -> bool {
        let Some(names) = dotted(maker) else { return false };
        self.find(maker).iter().any(|one| match &one.meaning {
            Meaning::Language => is_builtin_container(&names[0]),
            Meaning::Library(name) => holds_anything(name, true),
            _ => false,
        })
    }

    /// 이름이나 속성에 담거나 넣은 것. 담아 둔 것이 `kept`다.
    pub(super) fn held(&mut self, held: Held<'_>, kept: Kept) -> Option<ValueTypes> {
        match (held, kept) {
            // 새로 담기는 것이 없다. 프로젝트의 객체에 더한 것(예: `total += price`)도 같은 클래스의 객체로 본다.
            (Held::PutInto(_) | Held::AddedTo(_), Kept::OwnObject) | (Held::AddedTo(_), Kept::Text) => {
                Some(ValueTypes::default())
            }
            (Held::PutInto(value) | Held::AddedTo(value), Kept::Container)
            | (Held::Value(value) | Held::Caught(value), _) => self.value_here(value),
            // 나머지에 프로젝트의 타입을 넣거나 더하면, 무엇이 될지는 그 타입의 코드나 라이브러리를 보아야 안다.
            (Held::PutInto(value), Kept::LibraryObject) => match self.value_here(value) {
                Some(types) => types.used_as(Role::GivenToClass),
                None => Some(ValueTypes::default()),
            },
            (Held::PutInto(value), _) => self.value_here(value)?.used_as(Role::Given),
            (Held::AddedTo(value) | Held::PartOf(value) | Held::TakenFrom(value), _) => {
                self.value_here(value)?.worked_on()
            }
            (Held::Written(annotation), _) => Some(self.written(annotation)),
            (Held::Function(_) | Held::Unclear, _) => None,
        }
    }

    /// 여기에 적은 값 `expr`. 지역 변수에는 `expr`을 적은 자리에서 담겨 있는 것이 들어 있다.
    pub(super) fn value_here(&mut self, expr: &Expr) -> Option<ValueTypes> {
        self.at = self.is_ordered.then(|| expr.start());
        self.value(expr)
    }
}

/// 담아 둔 컨테이너에 넣는 것인지.
fn is_put_in(held: Held<'_>, kept: Kept) -> bool {
    matches!((held, kept), (Held::PutInto(_), _) | (Held::AddedTo(_), Kept::Container))
}
