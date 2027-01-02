//! 식에 적힌 것만 보고, 그 값이 어떤 타입인지 알아낸다(규칙 3.4절).

use std::collections::HashMap;
use std::rc::Rc;

use ruff_python_ast::{Comprehension, Expr, Operator, StmtFunctionDef};
use ruff_text_size::TextSize;

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::assignments::LocalAssignments;
use crate::actual_uses::python::source::bound_names::{BoundNames, dotted};
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::recorder::Recorder;
use crate::actual_uses::python::usage::type_texts::names_in_type;
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_types::{ValueSource, ValueTypes};

/// 한 범위에 놓인 값을 읽는다. 이름을 찾고 적힌 타입을 읽는 것은 그 범위에 놓은 `walk`가 한다.
pub(in crate::actual_uses::python::usage) struct ValueReader<'a> {
    pub(in crate::actual_uses::python::usage) walk: CodeWalk<'a>,
    /// 값이 놓인 함수. 모듈이나 클래스의 본문을 보고 있으면 없다.
    pub(super) function: Option<FunctionHere<'a>>,
    /// 그 함수의 인자와 지역 변수에서, 읽는 자리마다 이미 알아낸 것.
    pub(super) locals: HashMap<(String, Option<TextSize>), Option<ValueTypes>>,
    /// 지금 읽는 값을 적은 자리.
    pub(super) at: Option<TextSize>,
    /// 값을 적은 차례대로 읽는지. 안쪽 함수에 적은 값은 언제 읽는지 알 수 없다.
    pub(super) is_ordered: bool,
}

/// 지금 보는 함수.
#[derive(Clone)]
pub(super) struct FunctionHere<'a> {
    pub(super) function: &'a StmtFunctionDef,
    /// 메서드이면, 그 첫 인자가 가리키는 클래스.
    pub(super) class: Option<DefinedName>,
    /// 이 함수의 범위가 놓인 깊이.
    pub(super) depth: usize,
    pub(super) assignments: Rc<LocalAssignments<'a>>,
}

impl<'a> ValueReader<'a> {
    /// `walk`가 보는 범위에 놓는다.
    fn new(walk: CodeWalk<'a>) -> Self {
        Self { walk, function: None, locals: HashMap::new(), at: None, is_ordered: true }
    }

    /// `walk`의 파일에서, `path`를 정의한 클래스나 모듈의 안에 놓는다.
    pub(in crate::actual_uses::python::usage) fn at(mut walk: CodeWalk<'a>, path: &str) -> Self {
        walk.enter_class_of(path);
        Self::new(walk)
    }

    /// `walk`의 파일에서, 클래스 `path`의 안에 놓는다.
    pub(in crate::actual_uses::python::usage) fn in_class(mut walk: CodeWalk<'a>, path: &str) -> Self {
        walk.enter_class(path);
        Self::new(walk)
    }

    /// `path`에 정의한 `function`의 안에 놓는다.
    pub(in crate::actual_uses::python::usage) fn inside(
        walk: CodeWalk<'a>,
        path: &str,
        function: &'a StmtFunctionDef,
    ) -> Self {
        let mut reader = Self::at(walk, path);
        let class = path.rsplit_once('.').filter(|_| reader.walk.is_method(function)).map(|(class, _)| class);
        let class = class.map(|class| reader.named_here(class));
        let (depth, assignments) = (reader.walk.scopes.len(), Rc::new(LocalAssignments::of(function)));
        reader.walk.enter(BoundNames::of_function(Some(&function.parameters), &function.body));
        reader.function = Some(FunctionHere { function, class, depth, assignments });
        reader
    }

    /// 값 `expr`에서 바로 알 수 있는 것. 이름을 따라가 보아야 아는 것은 어디인지만 적는다.
    pub(super) fn value(&mut self, expr: &Expr) -> Option<ValueTypes> {
        match expr {
            _ if self.is_plain(expr) => Some(ValueTypes::plain()),
            Expr::NoneLiteral(_) => Some(ValueTypes::default()),
            Expr::UnaryOp(one) => self.value(&one.operand)?.worked_on(),
            Expr::BinOp(_) | Expr::Subscript(_) if self.names_type(expr) => Some(self.written(expr)),
            Expr::BinOp(one) => self.all([&*one.left, &*one.right])?.worked_on(),
            // 둘 가운데 하나이므로, 한쪽이 무엇을 담는지 알면 다른 쪽도 안다(예: `names or []`).
            Expr::BoolOp(one) => self.all_alike(&one.values, |_, _| true),
            Expr::If(one) => self.all_alike([&*one.body, &*one.orelse], |_, _| true),
            Expr::List(one) if one.elts.is_empty() => Some(ValueTypes::empty()),
            Expr::Dict(one) if one.items.is_empty() => Some(ValueTypes::empty()),
            Expr::List(one) => self.elements(&one.elts),
            Expr::Set(one) => self.elements(&one.elts),
            Expr::Tuple(one) => self.elements(&one.elts),
            Expr::Dict(one) => self.elements(one.items.iter().flat_map(|item| item.key.iter().chain([&item.value]))),
            Expr::Starred(one) => self.value(&one.value),
            Expr::Named(one) => self.value(&one.value),
            Expr::Await(one) => self.value(&one.value),
            Expr::ListComp(one) => self.each(&one.generators, [&*one.elt]),
            Expr::SetComp(one) => self.each(&one.generators, [&*one.elt]),
            Expr::Generator(one) => self.each(&one.generators, [&*one.elt]),
            Expr::DictComp(one) => self.each(&one.generators, one.key.iter().chain([&one.value]).map(|one| &**one)),
            Expr::Call(call) => self.call(call),
            Expr::Subscript(one) => self.value(&one.value)?.worked_on(),
            Expr::Attribute(one) if dotted(expr).is_none() => self.value(&one.value)?.worked_on(),
            Expr::Name(_) | Expr::Attribute(_) => self.name(expr),
            _ => None,
        }
    }

    fn all<'e>(&mut self, values: impl IntoIterator<Item = &'e Expr>) -> Option<ValueTypes> {
        let mut found = ValueTypes::default();
        for value in values {
            found.merge(self.value(value)?);
        }
        Some(found)
    }

    /// 컨테이너 하나에 적은 원소 `values`. 무엇을 담는지 아는 컨테이너가 있으면, 빈 컨테이너도 같은 것을 담는다(예: `[["a"], []]`).
    fn elements<'e>(&mut self, values: impl IntoIterator<Item = &'e Expr>) -> Option<ValueTypes> {
        self.all_alike(values, Self::makes_container)
    }

    /// `values`를 모두 더한 것. `is_alike`인 것 가운데 무엇을 담는지 아는 것이 있으면, 빈 컨테이너도 그것과 같은 것을 담는 것으로 본다.
    fn all_alike<'e>(
        &mut self,
        values: impl IntoIterator<Item = &'e Expr>,
        is_alike: impl Fn(&Self, &Expr) -> bool,
    ) -> Option<ValueTypes> {
        let (mut all, mut is_known) = (ValueTypes::default(), false);
        for value in values {
            let found = self.value(value)?;
            is_known |= found.tells_all() && is_alike(self, value);
            all.merge(found);
        }
        Some(if is_known { all.filled() } else { all })
    }

    /// `generators`로 하나씩 꺼내며 만드는 값들.
    fn each<'e>(
        &mut self,
        generators: &[Comprehension],
        values: impl IntoIterator<Item = &'e Expr>,
    ) -> Option<ValueTypes> {
        self.walk.enter(BoundNames::of_comprehension(generators));
        let found = self.all(values);
        self.walk.leave();
        found
    }

    /// 프로젝트의 타입의 이름이 있어, 값이 아니라 타입을 적은 식인지(예: `Money | None`, `Repository[Order]`).
    pub(in crate::actual_uses::python::usage) fn names_type(&self, expr: &Expr) -> bool {
        match expr {
            Expr::BinOp(one) => {
                one.op == Operator::BitOr && (self.names_type(&one.left) || self.names_type(&one.right))
            }
            // 언어나 라이브러리의 이름에 프로젝트의 타입을 붙인 것도 타입이다(예: `list[Order]`).
            Expr::Subscript(one) => {
                let inside = one.slice.as_tuple_expr().map_or(std::slice::from_ref(&*one.slice), |all| &all.elts);
                self.names_type(&one.value)
                    || self.is_from_outside(&one.value) && inside.iter().any(|one| self.names_type(one))
            }
            _ => self.find(expr).iter().any(|one| one.rest.is_empty() && matches!(one.meaning, Meaning::Class(_))),
        }
    }

    /// 언어나 라이브러리의 이름인지.
    pub(super) fn is_from_outside(&self, expr: &Expr) -> bool {
        let is_outside = |one: &Meaning| matches!(one, Meaning::Language | Meaning::Library(_));
        self.find(expr).iter().any(|one| is_outside(&one.meaning))
    }

    /// 점으로 이은 이름으로 적은 `expr`의 값.
    fn name(&mut self, expr: &Expr) -> Option<ValueTypes> {
        let mut found = ValueTypes::default();
        for one in self.find(expr) {
            let value = self.meaning(one.meaning, one.class)?;
            found.merge(if one.rest.is_empty() { value } else { value.worked_on()? });
        }
        Some(found)
    }

    /// 이름이 가리키는 것의 값. `class`는 이름을 적어 그 멤버를 찾은 클래스다.
    pub(super) fn meaning(&self, meaning: Meaning, class: Option<DefinedName>) -> Option<ValueTypes> {
        match meaning {
            Meaning::Local(name) => Some(ValueTypes::from(ValueSource::Local(name, self.at), None)),
            Meaning::Own { .. } => Some(ValueTypes::own()),
            Meaning::Variable(variable) => Some(self.defined_by(variable, class)),
            Meaning::Class(class) | Meaning::EnumValue(class) => Some(ValueTypes::of([self.walk.file(class)])),
            Meaning::Library(name) => Some(ValueTypes::library(name)),
            Meaning::Language => Some(ValueTypes::plain()),
            // 함수나 모듈을 값으로 쓰면, 그 안에 드러난 타입이 모두 드러난다.
            Meaning::Function(_) | Meaning::Module | Meaning::Unread(_) | Meaning::Unknown => None,
        }
    }

    /// 프로젝트의 함수 `name`이 돌려주는 것이나, 변수나 필드 `name`에 담은 것.
    pub(super) fn defined_by(&self, name: DefinedName, class: Option<DefinedName>) -> ValueTypes {
        ValueTypes::from(ValueSource::Defined(name), class.map(|class| self.walk.file(class)))
    }

    /// 적힌 타입 `annotation`.
    pub(super) fn written(&mut self, annotation: &Expr) -> ValueTypes {
        let walk = &mut self.walk;
        let recorder = std::mem::replace(&mut walk.recorder, Recorder::new(&walk.source.path, walk.project));
        let shown = std::mem::replace(&mut walk.showing.shown, vec![String::new()]);
        walk.visit_in(Place::Type, annotation);
        walk.showing.shown = shown;
        let (exposed, aliases) = std::mem::replace(&mut walk.recorder, recorder).shown();
        let types = ValueTypes::of(exposed.into_iter().map(|one| one.defined)).with_aliases(aliases);
        let is_self = |names: Vec<String>| walk.find(names).typing_name() == Some("Self");
        if names_in_type(annotation).into_iter().any(is_self) { types.with_self() } else { types }
    }
}
