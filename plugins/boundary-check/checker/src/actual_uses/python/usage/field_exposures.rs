//! 타입을 적지 않은 필드가 밖에 드러내는 타입을, 거기에 담은 값을 보고 적는다(규칙 3.4절).

use crate::actual_uses::python::source::assignments::Held;
use crate::actual_uses::python::source::bound_names::is_dunder;
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::recorder::Recorder;
use crate::actual_uses::python::usage::showing::is_hidden_member;
use crate::actual_uses::python::usage::value_exposures::{ValueExposures, tell};
use crate::actual_uses::python::usage::values::held_values::{HeldTypes, is_defined_elsewhere};
use crate::actual_uses::python::usage::values::value_reader::ValueReader;

impl ValueExposures<'_> {
    /// `path`가 클래스이면, 그 필드에 담은 것.
    pub(super) fn fields(&self, path: &str, recorder: &mut Recorder<'_>) {
        let names = self.walk().class_names(path);
        if self.outline.class(path).is_none() || names.is_empty() {
            return;
        }
        let mut reader = ValueReader::in_class(self.walk(), path);
        let class = reader.named_here(path);
        let family = reader.family(&class);
        if family.is_plain_enum() || reader.belongs_to_framework(&class) {
            return;
        }
        let has_type = |name: &str| {
            family.classes.iter().any(|class| {
                let source = self.project.definitions.source(&class.file);
                source.is_some_and(|(_, outline)| has_type(outline, &format!("{}.{name}", class.path)))
            })
        };
        for name in self.outline.fields_of(path) {
            let field = format!("{path}.{name}");
            // 언어가 뜻을 정한 이름(예: `__slots__`)은 필드가 아니다.
            let is_field = !is_hidden_member(name) && !is_dunder(name) && !self.outline.is_gone(&field);
            if is_field && !has_type(name) {
                let held = reader.held_by_variable(&field);
                // 이 파일의 함수에 이름을 붙인 것이면 이 이름으로 그 함수의 서명을 보고, 클래스를 만든 것이면 쓰는 곳에서 본다.
                let is_code = |value| reader.names_function_here(value) || reader.makes_class(&self.source.path, value);
                if is_defined_elsewhere(&held) || held.iter().filter_map(HeldTypes::assigned_in_body).any(is_code) {
                    continue;
                }
                let unknown: Vec<String> = names.iter().map(|class| format!("{class}.{name}")).collect();
                tell(recorder, &names, &unknown, self.settled(&mut reader, held));
            }
        }
    }
}

/// `outline`의 `member`에 타입을 적었거나, 그것이 메서드나 클래스인지.
fn has_type(outline: &Outline<'_>, member: &str) -> bool {
    !outline.annotations(member).is_empty()
        || outline.class(member).is_some()
        || outline.functions(member).next().is_some()
        || outline.held_in_functions(member).iter().any(|(_, one)| matches!(one.held, Held::Written(_)))
}
