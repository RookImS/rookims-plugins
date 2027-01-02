//! 다른 파일을 쓰는 것이 규칙에 맞는지 판정한다(규칙 3.1절, 3.7절).

use std::collections::{BTreeMap, BTreeSet};

use crate::actual_uses::use_list::uses::{FileMention, FileUse, UseList};
use crate::declared_structure::access::structure::{Refusal, Structure};
use crate::declared_structure::declaration_files::settings::Settings;
use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::Place;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 한 파일이 다른 한 파일을 쓰는 것. 여러 곳에서 써도 하나로 묶되, 테스트에는 다른 규칙을 적용하므로(규칙 3.7절) 구현 파일 안에
/// 테스트가 있으면 나머지 코드와 나눠 묶는다.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct UsedPair<'a> {
    user: &'a ProjectPath,
    used: &'a ProjectPath,
    user_is_test: bool,
    used_is_test: bool,
}

/// 규칙에 맞지 않는 것과, 그때 쓰이는 파일. 함께 묶은 것은 한 번만 알린다.
pub(in crate::violations) fn problems(
    uses: &BTreeSet<FileUse>,
    settings: &Settings,
    structure: &Structure,
) -> Vec<(ProjectPath, FoundUse)> {
    let mut listed_as_test: BTreeMap<&ProjectPath, bool> = BTreeMap::new();
    let mut is_listed = |file| *listed_as_test.entry(file).or_insert_with(|| settings.is_test(file));
    let mut pairs: BTreeMap<UsedPair<'_>, Vec<&FileUse>> = BTreeMap::new();
    for one in uses.iter().filter(|one| one.user != one.used) {
        let FileUse { user, used, .. } = one;
        let (user_is_test, used_is_test) = (one.user_is_test || is_listed(user), one.used_is_test || is_listed(used));
        pairs.entry(UsedPair { user, used, user_is_test, used_is_test }).or_default().push(one);
    }
    pairs
        .into_iter()
        .filter_map(|(pair, places)| {
            let (problem, wrong_places) = pair.problem(places, settings, structure)?;
            let place = |one: &&FileUse| Place { line: one.line.get(), thing: thing(&[one], pair.used) };
            let places: Vec<Place> = wrong_places.iter().map(place).collect();
            let line = places.first().map(|place| place.line);
            Some((pair.used.clone(), FoundUse { file: pair.user.clone(), line, places, problem }))
        })
        .collect()
}

/// 글로 이름만 적은 파일을, 그 글로 통째로 불러오는 것으로 친 사용. 같은 두 파일 사이에 확실한 사용이 있으면 그것으로 판정하므로
/// 뺀다. 다만 테스트가 쓸 수 있는 파일도 일반 코드는 쓸 수 없을 수 있어, 일반 코드가 적은 이름은 일반 코드의 사용이 있을 때만 뺀다.
pub(in crate::violations) fn if_loaded(uses: &UseList) -> BTreeSet<FileUse> {
    let certain: BTreeSet<_> = uses.uses.iter().map(|one| (&one.user, &one.used, one.user_is_test)).collect();
    let is_used_by = |one: &FileMention, is_test| certain.contains(&(&one.file, &one.mentioned, is_test));
    let is_certain = |one: &FileMention| is_used_by(one, false) || one.user_is_test && is_used_by(one, true);
    let loaded = |one: &FileMention| {
        let FileMention { file, line, mentioned, user_is_test } = one.clone();
        FileUse { user_is_test, ..FileUse::new(file, line, mentioned, None) }
    };
    uses.mentioned_files.iter().filter(|one| !is_certain(one)).map(loaded).collect()
}

impl UsedPair<'_> {
    /// `places`에서 쓰는 것이 규칙에 어긋나면 그 까닭과, `places` 가운데 어긋난 곳.
    fn problem<'a>(
        &self,
        places: Vec<&'a FileUse>,
        settings: &Settings,
        structure: &Structure,
    ) -> Option<(UseProblem, Vec<&'a FileUse>)> {
        // 파일을 쓸 수 없으면 쓰는 곳이 모두 어긋난 곳이다.
        let thing = thing(&places, self.used);
        if settings.is_experiment(self.user) {
            return None;
        }
        if settings.is_experiment(self.used) {
            return Some((UseProblem::UsesExperiment { thing }, places));
        }
        if self.used_is_test {
            return (!self.user_is_test).then_some((UseProblem::UsesTest { thing }, places));
        }
        let (user_owner, owner) = match (structure.owner(self.user), structure.owner(self.used)) {
            (None, None) => return None,
            (Some(user_owner), Some(owner)) => (user_owner, owner),
            (None, Some(_)) => return Some((owner_unknown(thing, self.user), places)),
            (Some(_), None) => return Some((owner_unknown(thing, self.used), places)),
        };
        if user_owner == owner || settings.is_hidden_relation_test(self.user) {
            return None;
        }
        let refused = if self.user_is_test {
            // 테스트는 다른 경계가 공개한 것을 선언 없이 쓴다.
            let private = !structure.is_published(self.used);
            private.then(|| UseProblem::TestUsesPrivate { thing, owner: owner.to_string() })
        } else {
            let refusal = structure.refusal(user_owner, self.used);
            refusal.map(|refusal| refused(thing, structure, user_owner, owner, refusal))
        };
        match refused {
            Some(problem) => Some((problem, places)),
            None => self.hidden_name_used(places, owner),
        }
    }

    /// 쓸 수 있는 파일에서 숨긴 이름을 쓰면, 그 문제와 그 이름을 쓴 곳.
    fn hidden_name_used<'a>(
        &self,
        mut places: Vec<&'a FileUse>,
        owner: &ProjectPath,
    ) -> Option<(UseProblem, Vec<&'a FileUse>)> {
        places.retain(|place| place.item.as_ref().is_some_and(|item| item.hidden));
        let problem = || UseProblem::HiddenNameUsed { thing: thing(&places, self.used), owner: owner.to_string() };
        (!places.is_empty()).then(problem).map(|problem| (problem, places))
    }
}

/// 경계 `user_owner`가 경계 `owner`에 속한 `thing`을 쓸 수 없는 까닭 `refusal`을, 알릴 문제로 바꾼다.
fn refused(
    thing: String,
    structure: &Structure,
    user_owner: &ProjectPath,
    owner: &ProjectPath,
    refusal: Refusal,
) -> UseProblem {
    let owner = owner.to_string();
    let cycles = |opens: &ProjectPath| structure.closing_cycles(&[(user_owner.clone(), opens.clone())]) == [true];
    match refusal {
        Refusal::BelongsAbove => UseProblem::UsesAbove { thing, owner },
        Refusal::NotPublished => UseProblem::NotPublished { thing, owner },
        Refusal::NotRepublished { by } => UseProblem::NotRepublished { thing, owner, by: by.to_string() },
        Refusal::NotDeclared { opens, .. } if cycles(&opens) => UseProblem::NotDeclarable { thing, owner },
        Refusal::NotDeclared { declare_in, relation, .. } => {
            UseProblem::NotDeclared { thing, owner, declare_in: declare_in.to_string(), relation }
        }
    }
}

fn owner_unknown(thing: String, unowned: &ProjectPath) -> UseProblem {
    UseProblem::OwnerUnknown { thing, unowned: unowned.to_string() }
}

/// 쓰는 이름들과 파일을 함께 적은 글. 파일을 통째로 쓰는 곳이 있으면 파일만 적는다.
fn thing(places: &[&FileUse], used: &ProjectPath) -> String {
    let names: Option<Vec<&str>> =
        places.iter().map(|place| place.item.as_ref().map(|item| item.name.as_str())).collect();
    match names {
        Some(mut names) => {
            names.sort_unstable();
            names.dedup();
            format!("`{}` in `{used}`", names.join("`, `"))
        }
        None => format!("`{used}`"),
    }
}
