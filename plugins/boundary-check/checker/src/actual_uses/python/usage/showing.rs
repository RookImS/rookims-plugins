//! 코드를 훑는 동안, 지금 보는 것이 밖에 타입을 드러내는지와, 그것을 밖에서 부르는 이름(예: `Order.total`).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ruff_python_ast::Expr;

use crate::actual_uses::python::names::definitions::DefinedName;
use crate::actual_uses::python::source::bound_names::{dotted, is_dunder};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::scopes::ALIAS_DEPTH;

/// 밖에서 부르는 이름을 담는 곳은, 지금 보는 것이 밖에서 보이지 않으면 비어 있다.
pub(super) struct Showing {
    /// 지금 보는 클래스를 바깥부터 적은 것. 모듈을 보고 있으면 비어 있고, 함수의 안이면 없다.
    pub(super) within: Option<Vec<String>>,
    /// 지금 만나는 어노테이션의 타입을 드러내는 것.
    pub(super) annotated: Vec<String>,
    /// 타입의 식을 보는 동안, 거기에 적힌 타입을 드러내는 것.
    pub(super) shown: Vec<String>,
    /// 메서드의 본문을 보는 동안, 첫 인자의 이름과 그 클래스.
    pub(super) instance: Option<(String, Vec<String>)>,
    /// 지금 보는 본문에서 내는 예외를 드러내는 함수.
    pub(super) raising: Vec<String>,
    /// `@overload`를 붙여 정의한 함수.
    pub(super) overloaded: HashSet<String>,
    /// 대입한 식을 따라가고 있는 변수. 서로를 가리키는 변수에서 멈추게 한다.
    pub(super) following: Vec<DefinedName>,
    pub(super) heirs: Rc<Heirs>,
}

/// 숨긴 클래스마다, 그 멤버를 물려받아 밖에 드러내는 것. 그 클래스를 상속한 클래스이거나(예: `class Order(_Base)`), 그 클래스에 밖에서
/// 보이는 이름을 붙인 변수다(예: `Order = _Order`).
pub(super) type Heirs = HashMap<String, Vec<String>>;

impl Showing {
    pub(super) fn new(heirs: Rc<Heirs>) -> Self {
        Self {
            within: Some(Vec::new()),
            annotated: Vec::new(),
            shown: Vec::new(),
            instance: None,
            raising: Vec::new(),
            overloaded: HashSet::new(),
            following: Vec::new(),
            heirs,
        }
    }
}

impl CodeWalk<'_> {
    /// 지금 보는 모듈이나 클래스에 정의한 `name`을, 바깥 클래스부터 점으로 이은 것. 함수의 안이면 없다.
    pub(super) fn path(&self, name: &str) -> Option<String> {
        let within = self.showing.within.as_ref()?.iter().map(String::as_str);
        Some(within.chain([name]).collect::<Vec<_>>().join("."))
    }

    /// 이 파일의 `path`를 밖에서 부르는 이름.
    pub(super) fn outside_names(&self, path: &str) -> Vec<String> {
        match path.rsplit_once('.') {
            Some((_, name)) if is_hidden_member(name) => vec![],
            Some((class, name)) => self.class_names(class).into_iter().map(|class| format!("{class}.{name}")).collect(),
            None if self.definitions.hides(&self.source.path, path) => vec![],
            None => vec![path.to_owned()],
        }
    }

    /// 이 파일의 클래스 `path`의 멤버를 밖에서 부를 때 쓰는 클래스의 이름.
    pub(super) fn class_names(&self, path: &str) -> Vec<String> {
        let heirs = self.showing.heirs.get(path).into_iter().flatten().cloned();
        self.outside_names(path).into_iter().chain(heirs).collect()
    }

    /// 여기에서 `names`로 적은 것이 이 파일의 숨긴 클래스인지.
    pub(super) fn is_hidden_class(&self, names: &[String]) -> bool {
        let Some((_, outline)) = self.definitions.source(&self.source.path) else { return false };
        let within = self.showing.within.as_ref().map_or_else(String::new, |within| within.join("."));
        let hides = |name: &str| self.definitions.hides(&self.source.path, name);
        class_behind(outline, &within, names, ALIAS_DEPTH).is_some_and(|class| is_hidden(&class, hides))
    }
}

/// 밑줄로 시작해 클래스의 밖에서 쓰지 않는 멤버인지(규칙 2.1절).
pub(super) fn is_hidden_member(name: &str) -> bool {
    name.starts_with('_') && !is_dunder(name)
}

/// 모듈의 `path`가 숨긴 것이거나 숨긴 클래스의 안에 있는지. `hides`는 모듈에 바로 정의한 이름을 숨겼는지다.
fn is_hidden(path: &str, hides: impl Fn(&str) -> bool) -> bool {
    let mut names = path.split('.');
    names.next().is_some_and(hides) || names.any(is_hidden_member)
}

/// 타입 인자를 뺀 식(예: `Box[int]`의 `Box`).
pub(super) fn without_arguments(expr: &Expr) -> &Expr {
    if let Expr::Subscript(generic) = expr { &generic.value } else { expr }
}

/// `hides`는 모듈에 바로 정의한 이름을 숨겼는지다.
pub(super) fn heirs(outline: &Outline<'_>, hides: impl Fn(&str) -> bool) -> Heirs {
    let mut heirs = Heirs::new();
    for path in outline.paths().filter(|path| !is_hidden(path, &hides)) {
        let mut seen = HashSet::new();
        let mut left = inherited(outline, path);
        while let Some(class) = left.pop() {
            if is_hidden(&class, &hides) && seen.insert(class.clone()) {
                left.extend(inherited(outline, &class));
                heirs.entry(class).or_default().push(path.to_owned());
            }
        }
    }
    heirs
}

/// 이 파일의 클래스 가운데, `path`의 클래스가 상속했거나 변수가 이름을 붙인 것.
fn inherited(outline: &Outline<'_>, path: &str) -> Vec<String> {
    let bases = outline.class(path).map_or(&[][..], |class| class.bases()).iter();
    let taken = bases.chain(outline.values(path)).filter_map(|one| dotted(without_arguments(one)));
    taken.filter_map(|names| class_behind(outline, enclosing(path), &names, ALIAS_DEPTH)).collect()
}

/// 클래스 `within`의 몸에 `names`로 적은, 이 파일의 클래스. 클래스에 이름을 붙인 변수이면 `depth`번까지 따라간다.
fn class_behind(outline: &Outline<'_>, within: &str, names: &[String], depth: usize) -> Option<String> {
    let written = names.join(".");
    let inside = (!within.is_empty()).then(|| format!("{within}.{written}"));
    let path = inside.into_iter().chain([written]).find(|path| !outline.get(path).is_empty())?;
    if outline.class(&path).is_some() {
        return Some(path);
    }
    let depth = depth.checked_sub(1)?;
    let named = |value: &Expr| class_behind(outline, enclosing(&path), &dotted(without_arguments(value))?, depth);
    outline.values(&path).into_iter().find_map(named)
}

/// `path`를 정의한 클래스. 모듈에 바로 정의했으면 비어 있다.
fn enclosing(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(class, _)| class)
}
