//! 코드를 훑는 동안, 지금 보는 것이 밖에 타입을 드러내는지와, 그것을 밖에서 부르는 이름(예: `Order.total`).

use std::collections::{HashMap, HashSet};

use ruff_python_ast::Expr;

use crate::actual_uses::python::names::definitions::{DefinedName, Definitions};
use crate::actual_uses::python::source::bound_names::{dotted, is_dunder};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::project::Project;
use crate::actual_uses::python::usage::scopes::ALIAS_DEPTH;
use crate::actual_uses::python::usage::special_methods::is_fixed_by_language;
use crate::project_files::project_path::ProjectPath;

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
    /// `@overload`를 붙여 정의한 함수.
    pub(super) overloaded: HashSet<String>,
    /// 대입한 식을 따라가고 있는 변수. 서로를 가리키는 변수에서 멈추게 한다.
    pub(super) following: Vec<DefinedName>,
}

/// 파일 하나에서, 언어의 관례로는 숨긴 것이 밖에 보이는 이름.
#[derive(Default)]
pub(super) struct OutsideNames {
    /// 숨긴 클래스마다, 그 멤버를 물려받아 밖에 드러내는 것(예: `class Order(_Base)`의 `Order`).
    heirs: HashMap<String, Vec<String>>,
    /// 숨긴 클래스나 함수마다, 같은 파일에서 거기에 붙인 밖에서 보이는 이름(예: `Order = _Order`의 `Order`).
    aliases: HashMap<String, Vec<String>>,
}

impl Showing {
    pub(super) fn new() -> Self {
        Self {
            within: Some(Vec::new()),
            annotated: Vec::new(),
            shown: Vec::new(),
            instance: None,
            overloaded: HashSet::new(),
            following: Vec::new(),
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
        self.project.outside_names(&self.source.path, path)
    }

    /// 이 파일의 클래스 `path`의 멤버를 밖에서 부를 때 쓰는 클래스의 이름.
    pub(super) fn class_names(&self, path: &str) -> Vec<String> {
        self.project.class_names(&self.source.path, path)
    }

    /// 여기에서 `names`로 적은 것이 이 파일의 숨긴 클래스인지.
    pub(super) fn is_hidden_class(&self, names: &[String]) -> bool {
        let Some((_, outline)) = self.definitions.source(&self.source.path) else { return false };
        let within = self.showing.within.as_ref().map_or_else(String::new, |within| within.join("."));
        let hides = |name: &str| hides(self.definitions, &self.source.path, name);
        let behind = code_behind(outline, &within, names, ALIAS_DEPTH);
        behind.is_some_and(|path| outline.class(&path).is_some() && is_hidden(&path, hides))
    }
}

impl Project<'_> {
    /// `file`의 `path`를 밖에서 부르는 이름. 밖에서 보이지 않으면 비어 있다. 클래스의 안에 정의한 것은 `__all__`에 적지 않으므로, 밑줄로
    /// 시작하는지만 본다.
    pub(super) fn outside_names(&self, file: &ProjectPath, path: &str) -> Vec<String> {
        let names = match path.rsplit_once('.') {
            Some((_, name)) if is_hidden_member(name) => vec![],
            Some((class, name)) => {
                self.class_names(file, class).into_iter().map(|class| format!("{class}.{name}")).collect()
            }
            None if hides(self.definitions, file, path) => vec![],
            None => vec![path.to_owned()],
        };
        if names.is_empty() {
            self.names_given_to_hidden(file).aliases.get(path).cloned().unwrap_or_default()
        } else {
            names
        }
    }

    /// `file`의 클래스 `path`의 멤버를 밖에서 부를 때 쓰는 클래스의 이름.
    pub(super) fn class_names(&self, file: &ProjectPath, path: &str) -> Vec<String> {
        let names = self.names_given_to_hidden(file);
        self.outside_names(file, path).into_iter().chain(names.heirs.get(path).into_iter().flatten().cloned()).collect()
    }
}

/// `file`의 모듈에 바로 정의한 `name`을 밖에서 볼 수 없는지.
fn hides(definitions: &Definitions<'_>, file: &ProjectPath, name: &str) -> bool {
    definitions.hides(file, name) || definitions.source(file).is_some_and(|(_, outline)| outline.is_gone(name))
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

/// `file`의 숨긴 클래스와 함수마다, 밖에서 그것을 쓸 수 있는 이름을 찾는다.
pub(super) fn outside_names_of(file: &ProjectPath, definitions: &Definitions<'_>) -> OutsideNames {
    let mut found = OutsideNames::default();
    let Some((_, outline)) = definitions.source(file) else { return found };
    let hides = |name: &str| hides(definitions, file, name);
    for path in outline.paths().filter(|path| !is_hidden(path, hides)) {
        // 언어가 모양을 정한 특수 메서드에 이름을 붙인 것은(예: `__repr__ = _text`) 드러내는 것이 없다.
        let is_fixed = is_fixed_by_language(path.rsplit('.').next().unwrap_or(path));
        let named = if is_fixed { vec![] } else { named_by(outline, path) };
        let mut left: Vec<String> = named.iter().cloned().chain(bases(outline, path)).collect();
        let mut seen = HashSet::new();
        while let Some(hidden) = left.pop() {
            if is_hidden(&hidden, hides) && seen.insert(hidden.clone()) {
                left.extend(bases(outline, &hidden));
                let names = if named.contains(&hidden) { &mut found.aliases } else { &mut found.heirs };
                names.entry(hidden).or_default().push(path.to_owned());
            }
        }
    }
    found
}

/// 이 파일의 클래스 가운데 `path`의 클래스가 상속한 것.
fn bases(outline: &Outline<'_>, path: &str) -> Vec<String> {
    let bases = outline.class(path).map_or(&[][..], |class| class.bases()).iter();
    bases.filter_map(|base| written_in(outline, path, base)).collect()
}

/// 이 파일의 클래스와 함수 가운데 변수 `path`가 이름을 붙인 것.
fn named_by(outline: &Outline<'_>, path: &str) -> Vec<String> {
    outline.values(path).into_iter().filter_map(|value| written_in(outline, path, value)).collect()
}

/// `path`를 정의하며 적은 `expr`이 이 파일의 클래스나 함수이면 그 이름.
fn written_in(outline: &Outline<'_>, path: &str, expr: &Expr) -> Option<String> {
    code_behind(outline, enclosing(path), &dotted(without_arguments(expr))?, ALIAS_DEPTH)
}

/// 클래스 `within`의 본문에 `names`로 적은, 이 파일의 클래스나 함수. 거기에 이름을 붙인 변수이면 `depth`번까지 따라간다.
fn code_behind(outline: &Outline<'_>, within: &str, names: &[String], depth: usize) -> Option<String> {
    let written = names.join(".");
    let inside = (!within.is_empty()).then(|| format!("{within}.{written}"));
    let path = inside.into_iter().chain([written]).find(|path| !outline.get(path).is_empty())?;
    if outline.class(&path).is_some() || outline.functions(&path).next().is_some() {
        return Some(path);
    }
    let depth = depth.checked_sub(1)?;
    let named = |value: &Expr| code_behind(outline, enclosing(&path), &dotted(without_arguments(value))?, depth);
    outline.values(&path).into_iter().find_map(named)
}

/// `path`를 정의한 클래스. 모듈에 바로 정의했으면 비어 있다.
fn enclosing(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(class, _)| class)
}
