//! 타입을 적지 않은 필드가 밖에 드러내는 타입을, 거기에 담은 값을 보고 적는다(규칙 3.4절).

use std::collections::BTreeMap;
use std::num::NonZeroU32;

use ruff_python_ast::{Expr, StmtFunctionDef};
use ruff_text_size::Ranged;

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::assignments::{FieldAssignment, Held, Holder, assignments};
use crate::actual_uses::python::source::bound_names::is_dunder;
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::recorder::Recorder;
use crate::actual_uses::python::usage::showing::is_hidden_member;
use crate::actual_uses::python::usage::value_exposures::{ValueExposures, assigned, tell};
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_sources::HeldTypes;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;

impl ValueExposures<'_> {
    /// `path`가 클래스이면, 그 필드에 담은 것.
    pub(super) fn fields(&self, path: &str, recorder: &mut Recorder<'_>) {
        let names = self.walk().class_names(path);
        if self.outline.class(path).is_none() || names.is_empty() || self.belongs_to_framework(path) {
            return;
        }
        let family = ValueReader::at(self.walk(), "").family(&self.class_named(path));
        if family.is_plain_enum() {
            return;
        }
        let has_type = |name: &str| {
            family.classes.iter().any(|class| {
                let source = self.project.definitions.source(&class.file);
                source.is_some_and(|(_, outline)| has_type(outline, &format!("{}.{name}", class.path)))
            })
        };
        // 언어가 뜻을 정한 이름(예: `__slots__`)은 필드가 아니다.
        let is_field = |name: &str| !is_hidden_member(name) && !is_dunder(name) && !has_type(name);
        let mut in_body: BTreeMap<&str, Vec<Held<'_>>> = BTreeMap::new();
        for (holder, held) in self.outline.classes(path).flat_map(|class| assignments(&class.body)) {
            if let Holder::Name(name) = holder {
                in_body.entry(name).or_default().push(held);
            }
        }
        for name in self.outline.fields_of(path) {
            in_body.entry(name).or_default();
        }
        for (name, in_body) in in_body.into_iter().filter(|(name, _)| is_field(name)) {
            let unknown: Vec<String> = names.iter().map(|class| format!("{class}.{name}")).collect();
            tell(recorder, &names, &unknown, self.held_by_field(path, name, &in_body));
        }
    }

    /// 프레임워크의 클래스를 상속한 클래스이거나, 그 안에 정의한 클래스인지(예: Django의 `class Meta`). 그런 클래스의 필드는 무엇을 뜻하는지를
    /// 프레임워크가 정한다.
    fn belongs_to_framework(&self, path: &str) -> bool {
        let ends = path.match_indices('.').map(|(at, _)| at).chain([path.len()]);
        let reader = ValueReader::at(self.walk(), "");
        ends.map(|end| self.class_named(&path[..end])).any(|class| reader.family(&class).has_framework())
    }

    fn class_named(&self, path: &str) -> DefinedName {
        DefinedName { file: self.source.path.clone(), path: path.to_owned() }
    }

    /// 클래스 `path`의 본문에서 필드 `name`에 담은 `in_body`와, 메서드에서 담은 것.
    fn held_by_field(&self, path: &str, name: &str, in_body: &[Held<'_>]) -> Vec<(NonZeroU32, HeldTypes)> {
        let field = format!("{path}.{name}");
        let mut reader = ValueReader::in_class(self.walk(), path);
        let in_methods = self.outline.fields(&field);
        let all: Vec<Held<'_>> = in_body.iter().copied().chain(in_methods.iter().map(|one| one.held)).collect();
        let is_container = reader.holds_container(&all);
        reader.walk.leave_unbound(name);
        let mut found = Vec::new();
        for held in in_body {
            if let Some(value) = assigned(*held).filter(|_| is_container || !matches!(held, Held::PutInto(_))) {
                let types = reader.held(*held).and_then(|types| reader.settled(types));
                found.push((self.source.line(value.start()), HeldTypes::new(*held, types)));
            }
        }
        for one in in_methods {
            if let Some(value) = value_held(one.held).filter(|_| is_container || !matches!(one.held, Held::PutInto(_)))
            {
                let types = self.held_in_method(path, &field, one, value);
                found.push((self.source.line(value.start()), HeldTypes::new(one.held, types)));
            }
        }
        found
    }

    /// 클래스 `class`의 메서드에서 필드 `field`에 담은 `value`.
    fn held_in_method(&self, class: &str, field: &str, one: &FieldAssignment<'_>, value: &Expr) -> Option<ValueTypes> {
        let is_seen = || !self.walk().outside_names(&format!("{class}.{}", one.method.name)).is_empty();
        // 밖에서 보이는 메서드의 인자를 그대로 담은 것이면, 그 타입은 서명에서 이미 보았다.
        if one.within.is_empty() && is_parameter(one.method, value) && is_seen() {
            return Some(ValueTypes::plain());
        }
        let mut reader = ValueReader::in_class(self.walk(), class);
        let found = reader.held_by_method(field, one)?;
        reader.settled(found)
    }
}

/// 필드에 담은 값. 타입을 적은 것이면 없다.
fn value_held(held: Held<'_>) -> Option<&Expr> {
    if let Held::TakenFrom(value) = held { Some(value) } else { assigned(held) }
}

/// `value`가 `method`의 인자의 이름뿐이고, 그 인자에 다른 것을 다시 담지 않는지.
fn is_parameter(method: &StmtFunctionDef, value: &Expr) -> bool {
    let Some(name) = value.as_name_expr().map(|one| one.id.as_str()) else { return false };
    let is_rebound = |holder: &Holder<'_>| matches!(holder, Holder::Name(one) if *one == name);
    method.parameters.iter().any(|one| one.name() == name)
        && !assignments(&method.body).iter().any(|(holder, _)| is_rebound(holder))
}

/// `outline`의 `member`에 타입을 적었거나, 그것이 메서드나 클래스인지.
fn has_type(outline: &Outline<'_>, member: &str) -> bool {
    !outline.annotations(member).is_empty()
        || outline.class(member).is_some()
        || outline.functions(member).next().is_some()
        || outline.fields(member).iter().any(|one| matches!(one.held, Held::Written(_)))
}
