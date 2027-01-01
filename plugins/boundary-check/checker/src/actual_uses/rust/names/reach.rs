//! 접근 범위에 적은 것이 어디까지 보이는지. 적는 방법은 Rust Reference의 'Visibility and Privacy'를 따른다.

use crate::actual_uses::rust::names::answers::Target;
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::{CodePath, DefinitionKind, Visibility};
use crate::project_files::project_path::ProjectPath;

/// 이름이 보이는 곳.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::rust) enum Reach {
    Everywhere,
    /// 이 모듈과 그 하위 모듈.
    Within(usize),
}

impl NameSearch<'_> {
    /// `node`에 적은 `visibility`가 닿는 곳.
    pub(in crate::actual_uses::rust) fn reach(&self, node: usize, visibility: &Visibility) -> Reach {
        let own = self.tree.nodes[node].module;
        match visibility {
            Visibility::Public => Reach::Everywhere,
            Visibility::Inherited => Reach::Within(own),
            Visibility::Within(path) => Reach::Within(self.module_around(own, path).unwrap_or(own)),
        }
    }

    /// 접근 범위에 적은 `path`가 가리키는 모듈. 거기에는 `own`을 담은 모듈만 적을 수 있으므로, 그 가운데에서 찾는다. 조건마다
    /// 다른 모듈이 이름이 같아도 이렇게 하면 틀리지 않는다.
    fn module_around(&self, own: usize, path: &CodePath) -> Option<usize> {
        let mut names = path.names.iter().peekable();
        let is_relative = names.peek().is_some_and(|name| matches!(name.as_str(), "self" | "super"));
        // 첫 에디션에서는 `crate`를 적지 않고 크레이트의 시작 파일에서부터 적는다.
        let start = if is_relative { own } else { self.root_of(own) };
        names.try_fold(start, |module, name| match name.as_str() {
            "crate" | "self" => Some(module),
            "super" => self.module_above(module),
            name => {
                let is_next =
                    |one: &usize| self.module_above(*one) == Some(module) && self.tree.nodes[*one].name == name;
                self.outward(own).find(is_next)
            }
        })
    }

    /// `node`에 정의한 `at`이 보이는 곳. `macro_rules!`로 만든 것은 접근 범위를 적지 않으므로, 어디에서나 보이는 것으로 본다.
    pub(in crate::actual_uses::rust) fn reach_of(&self, at: DefinitionAt, node: usize) -> Reach {
        let definition = self.tree.definition(at);
        match definition.kind {
            DefinitionKind::Macro { .. } => Reach::Everywhere,
            _ => self.reach(node, &definition.visibility),
        }
    }

    /// `target`을 `written`까지 보이게 다시 내보냈을 때 보이는 곳. 정의한 쪽이 정한 것보다 넓어지지 않는다. 이름공간마다 다른 것을
    /// 함께 내보낼 때는, 그 가운데 하나보다 넓게 적어도 컴파일된다.
    pub(super) fn reach_passed_on(&self, target: &Target, written: Reach) -> Reach {
        let Target::Item { at, node } = target else { return written };
        match self.reach_of(*at, *node) {
            defined @ Reach::Within(module) if self.is_visible(written, Some(module)) => defined,
            _ => written,
        }
    }

    /// `from`에서 보이는지. 다른 크레이트에서 보면 `from`이 없다.
    pub(in crate::actual_uses::rust) fn is_visible(&self, reach: Reach, from: Option<usize>) -> bool {
        match reach {
            Reach::Everywhere => true,
            Reach::Within(module) => from.is_some_and(|from| self.outward(from).any(|node| node == module)),
        }
    }

    /// 두 자리를 함께 담은 가장 안쪽의 자리. 크레이트가 다르면 없다.
    pub(super) fn common(&self, one: usize, other: usize) -> Option<usize> {
        self.outward(one).find(|node| self.outward(other).any(|above| above == *node))
    }

    /// `node`부터, 그것을 담은 자리를 안쪽에서 바깥으로 차례대로 돌려준다.
    fn outward(&self, node: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(node), |node| self.tree.nodes[*node].parent)
    }

    /// `folder`에 있는 파일에 적은 것이 그 디렉터리의 밖에서도 보이는지. 디렉터리 안에서만 보이는 것은 그 파일을 공개해도 다른
    /// 경계가 쓸 수 없다.
    pub(in crate::actual_uses::rust) fn leaves(&self, reach: Reach, folder: &ProjectPath) -> bool {
        match reach {
            Reach::Everywhere => true,
            Reach::Within(module) => {
                self.tree.nodes[module].folder.as_ref().is_some_and(|inside| !folder.contains(inside))
            }
        }
    }
}
