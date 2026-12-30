//! 관계 선언이 누구에게 무엇을 여는지 펼친다(규칙 3.2절).

use std::collections::BTreeSet;

use crate::declared_structure::access::graph::{Edges, shortest_path};
use crate::declared_structure::declaration_files::interface::{Interface, Relation, RelationUser};
use crate::project_files::project_path::ProjectPath;

/// 선언 하나가 여는 범위. `used`가 공개한 파일을 `user`에 속한 파일이 쓸 수 있다.
#[derive(Clone, Debug)]
pub(super) struct Opening {
    /// 인터페이스 파일의 `relations`에서 몇 번째 선언인지.
    pub(super) relation: usize,
    pub(super) user: ProjectPath,
    pub(super) used: ProjectPath,
    pub(super) includes_descendants: bool,
}

impl Opening {
    /// `boundary`에 속한 파일이 이 선언으로 쓸 수 있는지.
    pub(super) fn covers(&self, boundary: &ProjectPath) -> bool {
        if self.includes_descendants { self.user.contains(boundary) } else { self.user == *boundary }
    }
}

/// `directory`의 인터페이스 파일에 적은 선언을 모두 펼친다. `children`은 바로 하위의 경계, `is_boundary`는 경계인지 답하는
/// 함수다. 없는 경계를 적었거나, 쓰는 쪽과 쓰이는 쪽의 자리가 맞지 않는 선언은 아무것도 열지 않는다.
pub(super) fn openings(
    directory: &ProjectPath,
    interface: &Interface,
    children: &BTreeSet<ProjectPath>,
    is_boundary: impl Fn(&ProjectPath) -> bool,
) -> Vec<Opening> {
    let below = |user: &ProjectPath, used: &ProjectPath| {
        user != directory && directory.contains(user) && !used.contains(user) && is_boundary(user)
    };
    let valid: Vec<(usize, &Relation)> = interface
        .relations
        .iter()
        .enumerate()
        .filter(|(_, relation)| children.contains(&relation.used))
        .filter(|(_, relation)| match &relation.user {
            RelationUser::Everyone => true,
            RelationUser::Boundary(user) | RelationUser::Subtree(user) => below(user, &relation.used),
        })
        .collect();
    let mut found = Vec::new();
    for (index, relation) in &valid {
        let open = |user: &ProjectPath, includes_descendants| Opening {
            relation: *index,
            user: user.clone(),
            used: relation.used.clone(),
            includes_descendants,
        };
        match &relation.user {
            RelationUser::Everyone => {
                found.extend(everyone(children, &valid, &relation.used).into_iter().map(|user| open(user, true)));
            }
            RelationUser::Boundary(user) => found.push(open(user, false)),
            RelationUser::Subtree(user) => found.push(open(user, true)),
        }
    }
    found
}

/// `*`가 `used`를 열어 주는 형제. 열면 순환이 생기는 형제는 뺀다.
///
/// `*`로 연 경계끼리는 서로 열지 않는다. 나머지 형제는 `used`에서 선언을 따라가 닿으면 뺀다. 닿는지 따질 때 나머지 형제가
/// `*`로 연 경계를 모두 쓴다고 보아, `*`가 둘 이상이어도 펼치는 순서에 따라 결과가 달라지지 않게 한다.
fn everyone<'a>(
    children: &'a BTreeSet<ProjectPath>,
    valid: &[(usize, &Relation)],
    used: &ProjectPath,
) -> Vec<&'a ProjectPath> {
    let is_star = |relation: &Relation| relation.user == RelationUser::Everyone;
    let star_targets: BTreeSet<ProjectPath> =
        valid.iter().filter(|(_, relation)| is_star(relation)).map(|(_, relation)| relation.used.clone()).collect();
    let others: Vec<&ProjectPath> = children.iter().filter(|child| !star_targets.contains(child)).collect();
    let mut edges: Edges = others.iter().map(|child| ((*child).clone(), star_targets.clone())).collect();
    for (_, relation) in valid {
        if let RelationUser::Boundary(user) | RelationUser::Subtree(user) = &relation.user
            && let Some(child) = child_containing(children, user)
        {
            edges.entry(child.clone()).or_default().insert(relation.used.clone());
        }
    }
    others.into_iter().filter(|child| shortest_path(&edges, used, child).is_none()).collect()
}

/// 바로 하위 가운데 `inside`이거나 `inside`를 담은 경계.
pub(super) fn child_containing<'a>(
    children: &'a BTreeSet<ProjectPath>,
    inside: &ProjectPath,
) -> Option<&'a ProjectPath> {
    children.iter().find(|child| child.contains(inside))
}
