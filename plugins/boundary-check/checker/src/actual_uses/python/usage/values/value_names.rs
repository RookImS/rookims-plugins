//! 값으로 쓴 이름이 무엇을 가리키는지 찾는다(규칙 3.4절).

use ruff_python_ast::Expr;
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::libraries::known_libraries::is_builtin;
use crate::actual_uses::python::names::definitions::{DefinedName, Target};
use crate::actual_uses::python::source::bound_names::{Origin, dotted, is_dunder};
use crate::actual_uses::python::source::outline::{Definition, Outline};
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::scopes::ALIAS_DEPTH;
use crate::actual_uses::python::usage::values::decorators::is_property;
use crate::actual_uses::python::usage::values::plain_values::makes_class;
use crate::actual_uses::python::usage::values::value_reader::{FunctionHere, ValueReader};
use crate::project_files::project_path::ProjectPath;

/// 이름이 가리키는 것.
pub(in crate::actual_uses::python::usage) enum Meaning {
    /// 지금 보는 함수의 인자나 지역 변수.
    Local(String),
    /// 지금 보는 메서드를 부른 객체나, 그 클래스.
    Own {
        is_class: bool,
    },
    Class(DefinedName),
    /// 이 클래스의 객체인 열거형의 값(예: `Status.PAID`).
    EnumValue(DefinedName),
    Function(DefinedName),
    /// 모듈이나 클래스에 정의한 변수.
    Variable(DefinedName),
    Module,
    Library(String),
    /// 읽지 않은 파일(예: 버전 관리에서 뺀 생성한 코드)에 정의한 것.
    Unread(DefinedName),
    /// 언어가 만들어 둔 이름(예: `int`, `__file__`).
    Language,
    Unknown,
}

/// 이름에서 찾은 것과, 그 뒤에 남은 속성(예: `order.total`에서 지역 변수 `order`를 찾았으면 `total`).
pub(in crate::actual_uses::python::usage) struct FoundName {
    pub(in crate::actual_uses::python::usage) meaning: Meaning,
    pub(in crate::actual_uses::python::usage) rest: Vec<String>,
    /// 클래스의 이름을 적어 그 멤버를 찾았으면(예: `Order.create`) 그 클래스.
    pub(in crate::actual_uses::python::usage) class: Option<DefinedName>,
}

impl FoundName {
    fn new(meaning: Meaning, rest: &[String]) -> Self {
        Self { meaning, rest: rest.to_vec(), class: None }
    }
}

/// 메서드의 첫 인자가 가리키는 것.
struct Instance {
    class: DefinedName,
    /// 그 클래스의 객체가 아니라 클래스인지.
    is_class: bool,
}

/// 첫 인자로 클래스를 받는 특수 메서드. `@classmethod`를 붙이지 않아도 그렇다.
const CLASS_METHODS: [&str; 3] = ["__class_getitem__", "__init_subclass__", "__new__"];

impl ValueReader<'_> {
    /// 점으로 이은 이름으로 적은 `expr`이 가리키는 것. 조건에 따라 다르게 정의하면 여럿이고, 찾지 못하면 `Unknown` 하나다. 이름으로 적은 것이
    /// 아니면 비어 있다.
    pub(in crate::actual_uses::python::usage) fn find(&self, expr: &Expr) -> Vec<FoundName> {
        dotted(expr).map_or_else(Vec::new, |names| self.find_names(&names, expr.start()))
    }

    /// `at`에 적은 `names`가 가리키는 것.
    fn find_names(&self, names: &[String], at: TextSize) -> Vec<FoundName> {
        let found = self.find_here(names, at, ALIAS_DEPTH).into_iter().flat_map(|one| self.behind_alias(one));
        let found: Vec<FoundName> = found.collect();
        if found.is_empty() { vec![FoundName::new(Meaning::Unknown, &[])] } else { found }
    }

    /// `depth`는 이름만 담은 지역 변수를 따라갈 수 있는 깊이다.
    fn find_here(&self, names: &[String], written_at: TextSize, depth: usize) -> Vec<FoundName> {
        let (first, rest) = (&names[0], &names[1..]);
        let Some((at, origins)) = self.inner_binding(first, written_at) else {
            if self.is_language_name(first, written_at) {
                return vec![FoundName::new(Meaning::Language, rest)];
            }
            let file = self.walk.source.path.clone();
            return self.follow(names, |walk, names| walk.definitions.in_module(&file, names).into_iter().collect());
        };
        let imported = |walk: &CodeWalk<'_>, names: &[String]| walk.resolve(names, 0).into_iter().collect::<Vec<_>>();
        if !imported(&self.walk, &names[..1]).is_empty() {
            return self.follow(names, imported);
        }
        if self.walk.scopes[at].is_class {
            let path = self.walk.path(first).unwrap_or_default();
            return vec![self.member(DefinedName { file: self.walk.source.path.clone(), path }, rest)];
        }
        if self.function.as_ref().is_none_or(|function| function.depth != at) {
            return vec![FoundName::new(Meaning::Unknown, rest)];
        }
        if let Some(instance) = self.instance(first) {
            return vec![self.own_member(instance, rest)];
        }
        // 이름만 담은 지역 변수는 그 이름이 가리키는 것이다.
        let alias = |origin: &Origin| if let Origin::Alias(names) = origin { Some(names.clone()) } else { None };
        match (origins.iter().map(alias).collect::<Option<Vec<_>>>(), depth.checked_sub(1)) {
            (Some(aliases), Some(depth)) => {
                aliases.iter().flat_map(|names| self.find_here(&[names, rest].concat(), written_at, depth)).collect()
            }
            _ => vec![FoundName::new(Meaning::Local(first.clone()), rest)],
        }
    }

    /// 모듈보다 안쪽 범위에서 `written_at`에 적은 `name`을 바인딩했으면, 그 범위의 깊이와 출처. 클래스의 본문에서는, 아직 정의하지 않은 이름은
    /// 바깥의 것이다(예: `date = date(2027, 1, 2)`의 값에 적은 `date`).
    fn inner_binding(&self, name: &str, written_at: TextSize) -> Option<(usize, &[Origin])> {
        let is_later = || {
            let source = self.walk.definitions.source(&self.walk.source.path).zip(self.walk.path(name));
            source.is_some_and(|((_, outline), path)| outline.is_later(&path, written_at))
        };
        self.walk.binding(name).filter(|(at, _)| *at > 0 && !(self.walk.scopes[*at].is_class && is_later()))
    }

    /// `written_at`에 적은 `name`이 언어가 만들어 둔 이름인지(예: `int`).
    pub(super) fn is_language_name(&self, name: &str, written_at: TextSize) -> bool {
        is_builtin(name) && self.inner_binding(name, written_at).is_none() && !self.walk.is_bound_in_module(name)
    }

    /// 메서드의 첫 인자의 `rest`.
    fn own_member(&self, Instance { class, is_class }: Instance, rest: &[String]) -> FoundName {
        match rest {
            [] => FoundName::new(Meaning::Own { is_class }, &[]),
            [name] if name == "__class__" => FoundName::new(Meaning::Own { is_class: true }, &[]),
            [name, rest @ ..] if name == "__class__" => FoundName { class: None, ..self.member(class, rest) },
            _ => FoundName { class: None, ..self.member(class, rest) },
        }
    }

    /// `name`이 지금 보는 메서드의 첫 인자이면(예: `self`, `cls`), 그것이 가리키는 것.
    fn instance(&self, name: &str) -> Option<Instance> {
        let FunctionHere { function, class, assignments, .. } = self.function.as_ref()?;
        let is_first = function.parameters.iter().next().is_some_and(|one| one.name() == name);
        let class = class.clone().filter(|_| is_first && !assignments.rebinds(name))?;
        let is_class_method = |expr: &Expr| dotted(expr).is_some_and(|names| names == ["classmethod"]);
        let is_class = CLASS_METHODS.contains(&&*function.name)
            || function.decorator_list.iter().any(|one| is_class_method(&one.expression));
        Some(Instance { class, is_class })
    }

    /// 클래스 `class`나 그것이 상속한 프로젝트의 클래스에서, 멤버 `name`을 정의했거나 담은 곳.
    pub(super) fn class_member(&self, class: &DefinedName, name: &str) -> Option<DefinedName> {
        let family = self.family(class);
        let members = family
            .classes
            .iter()
            .map(|one| DefinedName { file: one.file.clone(), path: format!("{}.{name}", one.path) });
        let is_there =
            |one: &DefinedName| self.walk.definitions.source(&one.file).is_some_and(|(_, file)| file.has(&one.path));
        members.into_iter().find(is_there)
    }

    /// 모듈을 지나 정의한 것이 나올 때까지, `names`를 앞에서부터 하나씩 늘려 가며 찾는다.
    fn follow(&self, names: &[String], targets: impl Fn(&CodeWalk<'_>, &[String]) -> Vec<Target>) -> Vec<FoundName> {
        let is_defined = |target: &Target| matches!(target, Target::Defined { .. });
        let lengths = 1..=names.len();
        let reached = lengths.map(|length| (length, targets(&self.walk, &names[..length])));
        let found = reached.into_iter().find(|(length, found)| *length == names.len() || found.iter().any(is_defined));
        let Some((length, targets)) = found else { return vec![] };
        let rest = &names[length..];
        let meaning = |target| match target {
            Target::Defined { file, name, .. } => self.member(DefinedName { file, path: name }, rest),
            // 의존 목록에 없는 이름은 따로 알리므로, 여기에서는 라이브러리로 본다.
            Target::Library(name) | Target::Unlisted(name) => FoundName::new(Meaning::Library(name), rest),
            Target::Module(_) => FoundName::new(Meaning::Module, rest),
            Target::Unknown { .. } => FoundName::new(Meaning::Unknown, rest),
        };
        targets.into_iter().map(meaning).collect()
    }

    /// 프로젝트에 정의한 `start`에서, 클래스의 멤버를 가리키는 이름을 `rest`에서 차례로 따라간 것.
    pub(super) fn member(&self, start: DefinedName, rest: &[String]) -> FoundName {
        let (mut at, mut left, mut class) = (start, rest, None);
        while let [name, after @ ..] = left
            && self.walk.definitions.source(&at.file).is_some_and(|(_, outline)| outline.class(&at.path).is_some())
            && let Some(member) = self.class_member(&at, name)
        {
            let source = self.walk.definitions.source(&member.file);
            if source.is_some_and(|(_, outline)| !outline.values(&member.path).is_empty()) && self.family(&at).is_enum()
            {
                return FoundName::new(Meaning::EnumValue(at), after);
            }
            (class, at, left) = (Some(at), member, after);
        }
        let meaning = match self.walk.definitions.source(&at.file) {
            Some((_, outline)) => self.meaning_of(outline, at),
            None => Meaning::Unread(at),
        };
        FoundName { class, ..FoundName::new(meaning, left) }
    }

    /// 클래스 `class`가 상속한 클래스에서 찾은 멤버 `name`.
    pub(super) fn inherited(&self, class: &DefinedName, name: &str) -> FoundName {
        let family = self.family(class);
        let found = family.classes.iter().skip(1).find_map(|one| self.class_member(one, name));
        found.map_or_else(|| FoundName::new(Meaning::Unknown, &[]), |member| self.member(member, &[]))
    }

    /// 다른 이름만 붙인 변수이면(예: `Error = PaymentError`) 그 이름이 가리키는 것.
    fn behind_alias(&self, found: FoundName) -> Vec<FoundName> {
        let Meaning::Variable(variable) = &found.meaning else { return vec![found] };
        let Some((_, outline)) = self.walk.definitions.source(&variable.file) else { return vec![found] };
        let named = |value: &Expr| Some((dotted(value)?, value.start()));
        let aliases: Option<Vec<_>> = outline.values(&variable.path).into_iter().map(named).collect();
        let is_only_name =
            || outline.annotations(&variable.path).is_empty() && outline.held_in_functions(&variable.path).is_empty();
        let aliases = aliases.filter(|names| !names.is_empty() && is_only_name());
        let Some(aliases) = aliases else { return vec![found] };
        // 서로를 가리키는 변수에서는 더 나오는 것이 없다.
        let Some(walk) = self.elsewhere(variable) else { return vec![] };
        let reader = ValueReader::at(walk, &variable.path);
        aliases.into_iter().flat_map(|(names, at)| reader.find_names(&[&names[..], &found.rest].concat(), at)).collect()
    }

    /// `name`을 정의한 파일을 보는 `CodeWalk`. `name`을 이미 따라가고 있으면 없다.
    pub(super) fn elsewhere(&self, name: &DefinedName) -> Option<CodeWalk<'_>> {
        let following = &self.walk.showing.following;
        let (source, _) = self.walk.definitions.source(&name.file).filter(|_| !following.contains(name))?;
        let mut other = CodeWalk::new(source, self.walk.project);
        other.showing.following = [&following[..], std::slice::from_ref(name)].concat();
        Some(other)
    }

    /// 프로젝트에 정의한 `name`이 무엇인지.
    fn meaning_of(&self, outline: &Outline<'_>, name: DefinedName) -> Meaning {
        let is_function = |one: &Definition<'_>| matches!(one, Definition::Function(one) if !is_property(one));
        let definitions = outline.get(&name.path);
        let values = outline.values(&name.path);
        let is_made = !values.is_empty() && values.iter().all(|value| self.makes_class(&name.file, value));
        if outline.class(&name.path).is_some() || is_made {
            Meaning::Class(name)
        } else if !definitions.is_empty() && definitions.iter().all(is_function) {
            Meaning::Function(name)
        } else if outline.has(&name.path) {
            Meaning::Variable(name)
        } else if is_dunder(&name.path) {
            Meaning::Language
        } else {
            // `for`로 바인딩한 것처럼, 담은 값이 적혀 있지 않다.
            Meaning::Unknown
        }
    }

    /// `file`에 적은 `value`가 클래스를 만드는 함수를 부른 것인지.
    pub(in crate::actual_uses::python::usage) fn makes_class(&self, file: &ProjectPath, value: &Expr) -> bool {
        let Some(call) = value.as_call_expr() else { return false };
        let Some(names) = dotted(&call.func) else { return false };
        // `type`은 인자를 하나만 넘기면 클래스를 만들지 않고, 그 객체의 클래스를 돌려준다.
        let is_type = names == ["type"] && call.arguments.args.len() > 1;
        let makes = |target: &Target| matches!(target, Target::Library(name) if makes_class(name));
        is_type || self.walk.definitions.in_module(file, &names).iter().any(makes)
    }
}
