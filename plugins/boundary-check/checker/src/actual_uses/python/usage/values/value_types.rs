//! 타입을 적지 않은 값에서 알아낸 것(규칙 3.4절).

use std::collections::BTreeSet;

use ruff_text_size::TextSize;

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::usage::type_names::beginnings;
use crate::actual_uses::use_list::uses::TypeSource;

/// 값을 보고 알아낸 것. 알 수 없는 것이 섞인 값에서는 이것 대신 `None`을 얻는다. 처음에는 아무것도 알아내지 못한 것이고, `None`에서
/// 알아낸 것도 이와 같다.
#[derive(Clone, Debug, Default)]
pub(in crate::actual_uses::python::usage) struct ValueTypes {
    /// 값에 드러나는 타입.
    pub(in crate::actual_uses::python::usage) shown: BTreeSet<TypeSource>,
    /// 값의 타입으로 적은 별칭. 별칭이 드러내는 타입은 별칭을 정의한 곳에서 본다.
    pub(in crate::actual_uses::python::usage) aliases: BTreeSet<DefinedName>,
    /// 값을 만드는 데 쓴 라이브러리. 그 라이브러리의 타입일 수도 있고, 문자열이나 숫자일 수도 있다.
    pub(in crate::actual_uses::python::usage) libraries: BTreeSet<String>,
    /// 메서드를 부른 객체나 그 클래스(예: `self`, `cls()`, `Self`)가 들어 있는지. 어떤 클래스인지는 부르는 쪽이 안다.
    has_self: bool,
    /// 값이 나온 곳이라, 더 따라가 보아야 하는 것.
    left: BTreeSet<Lead>,
    /// 무엇인지 알려 주는 값이 있었는지. 비워 둔 값(예: `None`, `[]`)만 있으면 무엇을 담을지 알 수 없다.
    pub(in crate::actual_uses::python::usage) is_told: bool,
    /// 빈 컨테이너가 들어 있는지. 이름에 담아 두면 나중에 무엇을 넣을지 알 수 없다.
    pub(super) has_empty: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Lead {
    source: ValueSource,
    /// 이름을 적어 멤버를 찾은 클래스(예: `Order.create()`의 `Order`). 메서드가 자기 객체를 돌려주면 이 클래스의 것이다.
    class: Option<TypeSource>,
    role: Role,
}

/// 거기에서 나온 것이 값을 만드는 데 하는 일. 둘이 겹치면(예: 라이브러리의 함수에 넘겨 받은 것의 속성) 뒤의 것이 된다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    /// 그대로 값이다.
    Same,
    /// 언어나 라이브러리가 다시 다룬 것이 값이다(예: 더한 것, 속성).
    WorkedOn,
    /// 값을 만드는 데 넘긴 것이라, 무엇이 나오는지를 알려 주지는 않는다.
    Given,
    /// 라이브러리의 클래스를 부르며 넘긴 것이다. 무엇을 넘겼는지 알 수 없어도, 나오는 것은 그 클래스의 객체다.
    GivenToClass,
}

/// 값이 나온 곳.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum ValueSource {
    /// 지금 보는 함수의 인자나 지역 변수와, 그것을 읽는 자리. 여러 번 담은 이름은 읽는 자리에 따라 담긴 것이 다르다. 안쪽 함수에서 읽으면
    /// 언제 읽는지 알 수 없어 자리를 적지 않는다.
    Local(String, Option<TextSize>),
    /// 프로젝트의 함수가 돌려주는 것이나, 모듈이나 클래스의 변수에 담은 것.
    Defined(DefinedName),
}

impl ValueTypes {
    /// 언어의 타입인 것이 분명한 값(예: 문자열, 숫자).
    pub(in crate::actual_uses::python::usage) fn plain() -> Self {
        Self { is_told: true, ..Self::default() }
    }

    /// 빈 컨테이너.
    pub(super) fn empty() -> Self {
        Self::default().with_empty()
    }

    pub(in crate::actual_uses::python::usage) fn of(shown: impl IntoIterator<Item = TypeSource>) -> Self {
        Self { shown: shown.into_iter().collect(), ..Self::plain() }
    }

    /// 라이브러리의 `name`이 주는 값. 그 라이브러리의 타입인지, 문자열이나 숫자인지는 알 수 없다.
    pub(super) fn library(name: String) -> Self {
        Self { libraries: [name].into(), ..Self::plain() }
    }

    /// 라이브러리의 클래스 `class`로 만든 객체.
    pub(super) fn library_object(class: &str) -> Self {
        Self::of(beginnings(class).map(TypeSource::Library))
    }

    /// 메서드를 부른 객체나 그 클래스.
    pub(super) fn own() -> Self {
        Self::plain().with_self()
    }

    pub(super) fn with_aliases(self, aliases: BTreeSet<DefinedName>) -> Self {
        Self { aliases, ..self }
    }

    /// 메서드를 부른 객체나 그 클래스까지 더한 것.
    pub(super) fn with_self(self) -> Self {
        Self { has_self: true, ..self }
    }

    /// `source`에서 나온 것. `class`는 이름을 적어 그것을 찾은 클래스다.
    pub(super) fn from(source: ValueSource, class: Option<TypeSource>) -> Self {
        Self { left: [Lead { source, class, role: Role::Same }].into(), ..Self::default() }
    }

    /// 빈 컨테이너까지 더한 것.
    pub(super) fn with_empty(self) -> Self {
        Self { has_empty: true, ..self }
    }

    /// 빈 컨테이너에 넣은 것까지 모두 본 것.
    pub(super) fn filled(self) -> Self {
        Self { has_empty: false, ..self }
    }

    /// 다른 것과 함께 나오는 것. 이것만으로는 함께 나오는 것이 무엇인지 알 수 없다.
    pub(super) fn untold(self) -> Self {
        Self { is_told: false, ..self }
    }

    /// 무엇인지와, 컨테이너이면 무엇을 담을지까지 알려 주는지. 더 따라가 보아야 하는 것이 있으면, 거기에서 알 수 있다.
    pub(super) fn tells_all(&self) -> bool {
        (self.is_told || !self.left.is_empty()) && !self.has_empty
    }

    /// `other`에서 알아낸 것을 더한다.
    pub(super) fn merge(&mut self, other: Self) {
        self.shown.extend(other.shown);
        self.aliases.extend(other.aliases);
        self.libraries.extend(other.libraries);
        self.has_self |= other.has_self;
        self.left.extend(other.left);
        self.is_told |= other.is_told;
        self.has_empty |= other.has_empty;
    }

    /// 언어나 라이브러리가 다시 다룬 것(예: 더한 것, 속성).
    pub(super) fn worked_on(self) -> Option<Self> {
        self.used_as(Role::WorkedOn)
    }

    /// 언어나 라이브러리가 이것을 `role`로 써서 만든 것. 프로젝트의 타입이 들어 있으면, 무엇이 나오는지는 그 타입의 코드나 라이브러리를
    /// 보아야 안다.
    pub(super) fn used_as(self, role: Role) -> Option<Self> {
        if role == Role::Same {
            return Some(self);
        }
        if self.has_self {
            return None;
        }
        let library = |one| if let TypeSource::Library(name) = one { Some(name) } else { None };
        let mut libraries = self.shown.into_iter().map(library).collect::<Option<BTreeSet<String>>>()?;
        libraries.extend(self.libraries);
        let left = self.left.into_iter().map(|one| Lead { role: one.role.max(role), ..one }).collect();
        let is_kept = role == Role::WorkedOn;
        let (is_told, has_empty) = (self.is_told && is_kept, self.has_empty && is_kept);
        Some(Self { libraries, left, is_told, has_empty, ..Self::default() })
    }

    /// 메서드를 부른 객체의 클래스가 `class`인 것으로 본다.
    fn called_on(mut self, class: Option<&TypeSource>) -> Self {
        let Some(class) = class else { return self };
        if self.has_self {
            self.shown.insert(class.clone());
        }
        let left = std::mem::take(&mut self.left);
        let of_class = |one: Lead| Lead { class: one.class.or_else(|| Some(class.clone())), ..one };
        Self { left: left.into_iter().map(of_class).collect(), ..self }
    }

    /// 값이 나온 곳 가운데 `is_here`인 것을 `look`으로 모두 따라가, 거기에서 알아낸 것까지 더한다. 같은 곳은 한 번만 본다.
    pub(super) fn follow(
        mut self,
        is_here: impl Fn(&ValueSource) -> bool,
        mut look: impl FnMut(&ValueSource) -> Option<Self>,
    ) -> Option<Self> {
        let (mut left, mut seen) = (std::mem::take(&mut self.left), BTreeSet::new());
        while let Some(lead) = left.pop_first() {
            if !is_here(&lead.source) {
                self.left.insert(lead);
            } else if seen.insert(lead.clone()) {
                let found = look(&lead.source);
                if found.is_none() && lead.role == Role::GivenToClass {
                    continue;
                }
                let mut found = found?.called_on(lead.class.as_ref()).used_as(lead.role)?;
                left.append(&mut found.left);
                self.merge(found);
            }
        }
        Some(self)
    }
}
