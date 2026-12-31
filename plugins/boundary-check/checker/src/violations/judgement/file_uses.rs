//! 다른 파일을 쓰는 것이 규칙에 맞는지 판정한다(규칙 3.1절, 3.7절).

use std::collections::{BTreeMap, BTreeSet};

use crate::actual_uses::use_list::uses::{FileMention, FileUse, UseList};
use crate::declared_structure::access::structure::{Refusal, Structure};
use crate::declared_structure::declaration_files::settings::Settings;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 한 파일이 다른 한 파일을 쓰는 것. 여러 곳에서 써도 하나로 묶는다.
struct UsedPair<'a> {
    user: &'a ProjectPath,
    used: &'a ProjectPath,
    places: Vec<&'a FileUse>,
}

/// 규칙에 맞지 않는 것과, 그때 쓰이는 파일. 같은 두 파일 사이의 것은 한 번만 알린다.
pub(in crate::violations) fn problems(
    uses: &BTreeSet<FileUse>,
    settings: &Settings,
    structure: &Structure,
) -> Vec<(ProjectPath, FoundUse)> {
    let mut pairs: BTreeMap<(&ProjectPath, &ProjectPath), Vec<&FileUse>> = BTreeMap::new();
    for one in uses.iter().filter(|one| one.user != one.used) {
        pairs.entry((&one.user, &one.used)).or_default().push(one);
    }
    pairs
        .into_iter()
        .map(|((user, used), places)| UsedPair { user, used, places })
        .filter_map(|pair| {
            let problem = pair.problem(settings, structure)?;
            let line = pair.places.iter().map(|place| place.line.get()).min();
            Some((pair.used.clone(), FoundUse { file: pair.user.clone(), line, problem }))
        })
        .collect()
}

/// 글로 이름만 적은 파일을, 그 글로 통째로 불러오는 것으로 친 사용. 같은 두 파일 사이에 확실한 사용이 있으면 그것으로 판정하므로 뺀다.
pub(in crate::violations) fn if_loaded(uses: &UseList) -> BTreeSet<FileUse> {
    let certain: BTreeSet<_> = uses.uses.iter().map(|one| (&one.user, &one.used)).collect();
    let only_named = uses.mentioned_files.iter().filter(|one| !certain.contains(&(&one.file, &one.mentioned)));
    only_named
        .map(|FileMention { file, line, mentioned }| FileUse {
            user: file.clone(),
            line: *line,
            used: mentioned.clone(),
            item: None,
        })
        .collect()
}

impl UsedPair<'_> {
    fn problem(&self, settings: &Settings, structure: &Structure) -> Option<UseProblem> {
        if settings.is_experiment(self.user) {
            return None;
        }
        if settings.is_experiment(self.used) {
            return Some(UseProblem::UsesExperiment { thing: self.thing() });
        }
        let is_test = settings.is_test(self.user);
        if settings.is_test(self.used) {
            return (!is_test).then(|| UseProblem::UsesTest { thing: self.thing() });
        }
        let (user_owner, owner) = match (structure.owner(self.user), structure.owner(self.used)) {
            (None, None) => return None,
            (Some(user_owner), Some(owner)) => (user_owner, owner),
            (None, Some(_)) => return Some(self.owner_unknown(self.user)),
            (Some(_), None) => return Some(self.owner_unknown(self.used)),
        };
        if user_owner == owner || settings.is_hidden_relation_test(self.user) {
            return None;
        }
        let refused = if is_test {
            // 테스트는 다른 경계가 공개한 것을 선언 없이 쓴다.
            let private = !structure.is_published(self.used);
            private.then(|| UseProblem::TestUsesPrivate { thing: self.thing(), owner: owner.to_string() })
        } else {
            structure.refusal(user_owner, self.used).map(|refusal| self.refused(structure, user_owner, owner, refusal))
        };
        refused.or_else(|| self.hidden_name_used(owner))
    }

    fn refused(
        &self,
        structure: &Structure,
        user_owner: &ProjectPath,
        owner: &ProjectPath,
        refusal: Refusal,
    ) -> UseProblem {
        let (thing, owner) = (self.thing(), owner.to_string());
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

    fn hidden_name_used(&self, owner: &ProjectPath) -> Option<UseProblem> {
        let is_hidden = |place: &&FileUse| place.item.as_ref().is_some_and(|item| item.hidden);
        let hidden: Vec<&FileUse> = self.places.iter().copied().filter(is_hidden).collect();
        (!hidden.is_empty())
            .then(|| UseProblem::HiddenNameUsed { thing: thing(&hidden, self.used), owner: owner.to_string() })
    }

    fn owner_unknown(&self, unowned: &ProjectPath) -> UseProblem {
        UseProblem::OwnerUnknown { thing: self.thing(), unowned: unowned.to_string() }
    }

    fn thing(&self) -> String {
        thing(&self.places, self.used)
    }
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
