//! 검사 설정의 목록에 적은 위반(규칙 9.2절)이 경계 사이에 순환을 만드는지 본다. 순환은 목록에 적어도 허용하지 않는다(규칙 3.5절).

use std::collections::BTreeMap;

use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::settings::{SETTINGS_FILE, Settings, UsedThing};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::judgement::use_problem::{FoundUse, UseProblem};

/// 목록에 적은 위반을 모두 쓸 수 있다고 쳤을 때 순환에 끼는 것. 테스트가 다른 경계를 쓰는 것은 순환으로 치지 않는다. `uses`가
/// 없거나 거기에 쓰는 곳이 없으면, 구현 파일 안에 적은 테스트의 위반인지 알 수 없어 일반 코드의 위반으로 본다.
pub(in crate::violations) fn problems(
    uses: Option<&UseList>,
    files: &ProjectFiles,
    settings: &Settings,
    structure: &Structure,
) -> Vec<FoundUse> {
    // 없는 파일을 적은 것은 선언의 문제로 따로 알린다. 순환이 되는지는 파일을 맞게 적은 뒤에 본다.
    let exists = |file: &ProjectPath| files.has_file(file);
    let listed = settings.violations.iter().filter_map(|one| match &one.used {
        UsedThing::File(used) if exists(&one.user) && exists(used) => Some((&one.user, used)),
        UsedThing::File(_) | UsedThing::Library(_) => None,
    });
    let mut only_by_tests: BTreeMap<_, Option<bool>> = listed.map(|pair| (pair, None)).collect();
    if let Some(uses) = uses {
        let used = uses.uses.iter().map(|one| ((&one.user, &one.used), one.user_is_test));
        let named = uses.mentioned_files.iter().map(|one| ((&one.file, &one.mentioned), one.user_is_test));
        for (pair, is_test) in used.chain(named) {
            if let Some(only) = only_by_tests.get_mut(&pair) {
                *only = Some(is_test && only.unwrap_or(true));
            }
        }
    }
    let by_code = only_by_tests.iter().filter(|((user, _), only)| **only != Some(true) && !settings.is_test(user));
    let owners = |user, used| Some((structure.owner(user)?.clone(), structure.owner(used)?.clone()));
    let (pairs, owners): (Vec<_>, Vec<_>) =
        by_code.filter_map(|((user, used), _)| Some(((user, used), owners(user, used)?))).unzip();
    let closing = pairs.into_iter().zip(structure.closing_cycles(&owners)).filter(|(_, closes)| *closes);
    closing
        .map(|((user, used), _)| FoundUse {
            file: ProjectPath::project().file(SETTINGS_FILE),
            line: None,
            places: Vec::new(),
            problem: UseProblem::ListedViolationCycle { user: user.to_string(), used: used.to_string() },
        })
        .collect()
}
