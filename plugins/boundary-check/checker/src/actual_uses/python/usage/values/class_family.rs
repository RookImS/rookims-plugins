//! 클래스가 무엇을 상속했는지, 프로젝트에 정의한 클래스이면 그 위까지 따라가 찾는다.

use std::collections::BTreeSet;
use std::rc::Rc;

use ruff_python_ast::Expr;

use crate::actual_uses::python::libraries::known_libraries::is_standard;
use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::assignments::Held;
use crate::actual_uses::python::source::function_results::FunctionResults;
use crate::actual_uses::python::usage::values::value_names::Meaning;
use crate::actual_uses::python::usage::values::value_reader::ValueReader;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;

/// 열거형으로 만드는 표준 라이브러리의 모듈.
const ENUM_MODULE: &str = "enum.";

/// 그 모듈의 클래스 가운데, 문자열이나 숫자의 열거형을 만드는 것.
const PLAIN_ENUMS: [&str; 4] = ["enum.Flag", "enum.IntEnum", "enum.IntFlag", "enum.StrEnum"];

/// 클래스 하나와 그것이 상속한 것.
#[derive(Default)]
pub(in crate::actual_uses::python::usage) struct Family {
    /// 그 클래스와, 상속한 프로젝트의 클래스. 멤버를 찾는 차례대로다.
    pub(in crate::actual_uses::python::usage) classes: Vec<DefinedName>,
    /// 상속한 라이브러리의 클래스.
    libraries: BTreeSet<String>,
    /// 내장된 클래스(예: `str`)를 상속했는지.
    has_builtin: bool,
}

impl Family {
    pub(super) fn is_enum(&self) -> bool {
        self.libraries.iter().any(|name| name.starts_with(ENUM_MODULE))
    }

    /// 문자열이나 숫자의 열거형인지(예: `StrEnum`, `class Kind(str, Enum)`). 본문에서 담은 값은 문자열이나 숫자로 바뀐다.
    pub(in crate::actual_uses::python::usage) fn is_plain_enum(&self) -> bool {
        self.is_enum() && (self.has_builtin || PLAIN_ENUMS.iter().any(|name| self.libraries.contains(*name)))
    }

    /// 프레임워크처럼 표준 라이브러리가 아닌 라이브러리의 클래스를 상속했는지.
    fn has_framework(&self) -> bool {
        self.libraries.iter().any(|name| !is_standard(name.split('.').next().unwrap_or(name)))
    }
}

impl ValueReader<'_> {
    /// 클래스 `class`나 그것을 담은 클래스가 프레임워크의 클래스를 상속했는지(예: Django의 모델과, 그 안의 `class Meta`). 그런 클래스의 본문에
    /// 담은 것이 무엇을 뜻하는지는 프레임워크가 정한다.
    pub(in crate::actual_uses::python::usage) fn belongs_to_framework(&self, class: &DefinedName) -> bool {
        let ends = class.path.match_indices('.').map(|(at, _)| at).chain([class.path.len()]);
        let named = |end: usize| DefinedName { file: class.file.clone(), path: class.path[..end].to_owned() };
        ends.map(named).any(|class| self.family(&class).has_framework())
    }

    /// 클래스 `class`의 본문에 담은 `held`를 속성으로 읽으면 나오는 것. `held`에서는 `types`를 알아냈다.
    ///
    /// 담은 객체에 `__get__`이 있으면(디스크립터) 그것이 돌려주는 것이 나온다. 라이브러리의 코드가 정하는 것이면 무엇이 나올지 알 수 없다.
    pub(super) fn read_from_class(&self, class: &DefinedName, held: Held<'_>, types: ValueTypes) -> Option<ValueTypes> {
        let Held::Value(made @ Expr::Call(call)) = held else { return Some(types) };
        if self.is_plain(made) || self.is_container(&call.func) {
            return Some(types);
        }
        if self.belongs_to_framework(class) {
            return None;
        }
        let found = self.find(&call.func).into_iter();
        let own = found.filter(|one| one.rest.is_empty()).find_map(|one| match one.meaning {
            Meaning::Class(class) => Some(class),
            _ => None,
        });
        let Some(own) = own else { return Some(types) };
        match self.class_member(&own, "__get__") {
            Some(get) => Some(self.defined_by(get, Some(own))),
            None => (!self.family(&own).has_framework()).then_some(types),
        }
    }

    pub(in crate::actual_uses::python::usage) fn family(&self, class: &DefinedName) -> Rc<Family> {
        let families = &self.walk.project.families;
        if let Some(known) = families.borrow().get(class) {
            return known.clone();
        }
        let mut family = Family::default();
        self.add_family(class, &mut family);
        let family = Rc::new(family);
        // 다른 이름을 따라가는 도중이면, 거기에서 멈춰 다 찾지 못한 것일 수 있다.
        if self.walk.showing.following.is_empty() {
            families.borrow_mut().insert(class.clone(), family.clone());
        }
        family
    }

    fn add_family(&self, class: &DefinedName, family: &mut Family) {
        let Some((_, outline)) = self.walk.definitions.source(&class.file) else { return };
        // 자기를 상속한 것으로 적은 클래스에서는 더 나오는 것이 없다.
        let Some(walk) = self.elsewhere(class) else { return };
        if family.classes.contains(class) {
            return;
        }
        family.classes.push(class.clone());
        let reader = ValueReader::at(walk, &class.path);
        for class in outline.classes(&class.path) {
            class.bases().iter().for_each(|base| reader.add_base(base, family));
        }
    }

    /// 상속하는 자리에 적은 `base`를 더한다.
    fn add_base(&self, base: &Expr, family: &mut Family) {
        match base {
            Expr::Subscript(generic) => self.add_base(&generic.value, family),
            // 라이브러리의 함수가 만든 클래스이면(예: `declarative_base()`) 그 라이브러리의 것이다.
            Expr::Call(call) => self.add_base(&call.func, family),
            _ => {
                for found in self.find(base) {
                    match found.meaning {
                        Meaning::Class(class) => self.add_family(&class, family),
                        Meaning::Library(name) => _ = family.libraries.insert(name),
                        Meaning::Function(made) | Meaning::Variable(made) => self.add_made_base(&made, family),
                        Meaning::Language => family.has_builtin = true,
                        Meaning::Local(_)
                        | Meaning::Own { .. }
                        | Meaning::EnumValue(_)
                        | Meaning::Module
                        | Meaning::Unread(_)
                        | Meaning::Unknown => {}
                    }
                }
            }
        }
    }

    /// 변수에 담았거나 함수가 돌려주는 클래스를 상속한 것.
    fn add_made_base(&self, made: &DefinedName, family: &mut Family) {
        let Some((_, outline)) = self.walk.definitions.source(&made.file) else { return };
        let Some(walk) = self.elsewhere(made) else { return };
        let reader = ValueReader::at(walk, &made.path);
        outline.values(&made.path).iter().for_each(|value| reader.add_base(value, family));
        for function in outline.functions(&made.path) {
            let Some(walk) = self.elsewhere(made) else { return };
            let reader = ValueReader::inside(walk, &made.path, function);
            FunctionResults::of(function).returned.iter().for_each(|value| reader.add_base(value, family));
        }
    }
}
