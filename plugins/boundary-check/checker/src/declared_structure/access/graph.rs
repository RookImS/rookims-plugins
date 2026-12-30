//! 경계를 점으로, 쓸 수 있는 관계를 화살표로 본 그래프에서 닿는 곳과 순환을 찾는다.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::project_files::project_path::ProjectPath;

/// 경계마다, 그 경계가 쓸 수 있는 경계.
pub(super) type Edges = BTreeMap<ProjectPath, BTreeSet<ProjectPath>>;

/// `start`에서 `goal`까지 가는 가장 짧은 길. 처음과 끝을 모두 담는다. 둘이 같으면 한 바퀴 도는 길을 찾는다.
pub(super) fn shortest_path(edges: &Edges, start: &ProjectPath, goal: &ProjectPath) -> Option<Vec<ProjectPath>> {
    let mut came_from: BTreeMap<&ProjectPath, &ProjectPath> = BTreeMap::new();
    let mut waiting = VecDeque::from([start]);
    while let Some(here) = waiting.pop_front() {
        for next in edges.get(here).into_iter().flatten() {
            if came_from.contains_key(next) {
                continue;
            }
            came_from.insert(next, here);
            if next == goal {
                let mut path = vec![goal.clone()];
                let mut step = here;
                while step != start {
                    path.push(step.clone());
                    step = came_from.get(step)?;
                }
                path.push(start.clone());
                path.reverse();
                return Some(path);
            }
            waiting.push_back(next);
        }
    }
    None
}

/// 순환마다 한 바퀴 도는 길을 하나씩 찾는다. 서로 닿는 경계끼리는 순환 하나로 본다.
pub(super) fn cycles(edges: &Edges) -> Vec<Vec<ProjectPath>> {
    let mut covered: BTreeSet<&ProjectPath> = BTreeSet::new();
    let mut found = Vec::new();
    for start in edges.keys() {
        if covered.contains(start) {
            continue;
        }
        if let Some(path) = shortest_path(edges, start, start) {
            let together = |other: &&ProjectPath| {
                shortest_path(edges, start, other).is_some() && shortest_path(edges, other, start).is_some()
            };
            covered.extend(edges.keys().filter(together));
            found.push(path);
        }
    }
    found
}
