//! 두 시점의 검사 결과를 비교해, 새로 생긴 것만 남긴다.
//!
//! 메시지에서는 이름을 백틱으로 감싸므로, 무엇에 관한 결과인지를 그 이름으로 구분한다. 훅도 같은 규칙으로
//! 짝짓는다(`hooks/checker_answers/finding.py`의 `pair_same`). 여기에서는 판정하지 못한 곳이면 판단할 때 볼 코드까지 비교한다.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::actual_uses::use_list::uses::UseList;
use crate::declared_structure::access::structure::Structure;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::{Finding, FindingKind};

/// 한 시점의 검사 결과와, 다른 시점의 결과와 비교할 때 쓰는 것.
pub(super) struct Found<'a> {
    pub(super) findings: Vec<Finding>,
    pub(super) files: &'a ProjectFiles,
    pub(super) structure: &'a Structure,
    pub(super) uses: Option<&'a UseList>,
}

/// `now`의 결과 가운데, `before`의 결과와 짝이 없는 것. `before`의 결과 하나는 한 번만 짝이 된다.
pub(super) fn new_findings(now: Found<'_>, before: Found<'_>) -> Vec<Finding> {
    let moved = moved_files(&now, &before);
    let mut code = Code::new(before.files, before.uses);
    let mut left: HashMap<(String, ProjectPath), Vec<Described>> = HashMap::new();
    for finding in before.findings {
        let code = code.judged_by(&finding);
        let old = Described::new(moved_finding(finding, &moved), code);
        left.entry(old.subject()).or_default().push(old);
    }
    let mut code = Code::new(now.files, now.uses);
    let describe = |finding| {
        let code = code.judged_by(&finding);
        Described::new(finding, code)
    };
    let mut found: Vec<Described> = now.findings.into_iter().map(describe).collect();
    // 줄까지 같은 짝부터 정한다. 그래야 같은 결과가 하나 더 생겼을 때 새로 생긴 쪽이 남는다.
    for is_same in [Described::is_equal, Described::adds_nothing_to] {
        found.retain(|new| {
            let Some(known) = left.get_mut(&new.subject()) else { return true };
            let pair = known.iter().position(|old| is_same(new, old) && new.judged_by_no_more_than(old));
            pair.map(|place| known.swap_remove(place)).is_none()
        });
    }
    let at_new_place = |new: Described| {
        let known = left.get(&new.subject()).map_or(&[][..], Vec::as_slice);
        new.at_first_new_place(known)
    };
    found.into_iter().map(at_new_place).collect()
}

/// 결과 하나와, 그 메시지에서 뽑은 것.
struct Described {
    finding: Finding,
    /// 메시지에 나오는 이름(예: 쓴 이름, 파일, 경계).
    names: BTreeSet<String>,
    /// 메시지에서 이름과 수를 뺀 나머지 낱말. 같은 것을 말하는 메시지이면, 나오는 이름의 수가 달라도 같다.
    wording: Vec<String>,
    /// 판정하지 못한 곳이면, 맞는지 판단할 때 보아야 하는 코드. 나오는 곳마다 하나다.
    code: Vec<String>,
}

impl Described {
    fn new(finding: Finding, code: Vec<String>) -> Self {
        // 백틱으로 나누면 이름과 이름이 아닌 것이 번갈아 나온다.
        let parts = finding.message.split('`');
        let names = parts.clone().skip(1).step_by(2).map(str::to_owned).collect();
        let words = parts.step_by(2).flat_map(|text| text.split(|letter: char| !letter.is_alphanumeric()));
        let wording = words.filter(|word| !word.is_empty() && word.parse::<usize>().is_err()).map(str::to_owned);
        Self { names, wording: wording.collect(), code, finding }
    }

    /// 어느 파일에서 나온 어떤 종류의 결과인지. 다르면 같은 결과일 수 없다.
    fn subject(&self) -> (String, ProjectPath) {
        (self.finding.code.clone(), self.finding.file.clone())
    }

    fn is_equal(&self, old: &Self) -> bool {
        self.finding == old.finding
    }

    /// 같은 것을 말하면서, `old`에 없던 이름은 나오지 않는지. 이름 여럿을 한 번에 알린 것 가운데 몇을 고치면 이름이 줄어든다.
    fn adds_nothing_to(&self, old: &Self) -> bool {
        self.wording == old.wording && self.names.is_subset(&old.names)
    }

    /// 판단할 때 보아야 하는 코드가 모두 `old`에도 그대로 있었는지.
    fn judged_by_no_more_than(&self, old: &Self) -> bool {
        self.new_places(old).next().is_none()
    }

    /// 판단할 때 보아야 하는 코드가 `old`에는 없던 곳의 차례. 같은 코드가 더 많이 나오면 늘어난 만큼 나온다.
    fn new_places(&self, old: &Self) -> impl Iterator<Item = usize> {
        let mut known: BTreeMap<&str, usize> = BTreeMap::new();
        old.code.iter().for_each(|code| *known.entry(code).or_default() += 1);
        self.code.iter().enumerate().filter_map(move |(place, code)| match known.get_mut(code.as_str()) {
            Some(count) if *count > 0 => {
                *count -= 1;
                None
            }
            _ => Some(place),
        })
    }

    /// 여러 곳에 나오는 결과이면, 옛 결과 `known`에는 없던 것이 처음 나오는 곳을 가리키게 한다. 모두 전부터 있던 것이면, 판단할 때
    /// 보아야 하는 코드가 전에는 없던 첫 번째 곳이다.
    fn at_first_new_place(mut self, known: &[Self]) -> Finding {
        let places = &self.finding.places;
        let things: BTreeSet<&str> = known.iter().flat_map(|old| &old.finding.places).map(|one| &*one.thing).collect();
        let by_code = || self.new_places(known.iter().find(|old| self.adds_nothing_to(old))?).next();
        let place = places.iter().position(|one| !things.contains(&*one.thing)).or_else(by_code);
        if let Some(line) = place.and_then(|place| places.get(place)).map(|one| one.line) {
            self.finding.line = Some(line);
        }
        self.finding
    }
}

/// 판단할 때 보아야 하는 코드를 읽는다.
struct Code<'a> {
    files: &'a ProjectFiles,
    /// 파일마다 여러 줄에 걸친 문장의 첫 줄과 끝 줄.
    statements: BTreeMap<&'a ProjectPath, Vec<(u32, u32)>>,
    read: HashMap<ProjectPath, Vec<String>>,
}

impl<'a> Code<'a> {
    fn new(files: &'a ProjectFiles, uses: Option<&'a UseList>) -> Self {
        let mut statements: BTreeMap<&ProjectPath, Vec<(u32, u32)>> = BTreeMap::new();
        for one in uses.into_iter().flat_map(|uses| &uses.statements) {
            statements.entry(&one.file).or_default().push((one.first_line.get(), one.last_line.get()));
        }
        Self { files, statements, read: HashMap::new() }
    }

    /// 판정하지 못한 곳이면, 나오는 곳마다 그 줄이 있는 문장의 코드. 함수는 통째로 문장 하나다. 앞에서 값을 정하는 코드만 바뀌어도 판단이
    /// 달라질 수 있기 때문이다. 줄이 없는 결과는 파일 전체에 관한 것이므로 파일 전체를 본다. 공백이 다른 것은 같은 코드로 본다.
    fn judged_by(&mut self, finding: &Finding) -> Vec<String> {
        if finding.kind != FindingKind::Unjudged {
            return Vec::new();
        }
        let (files, file) = (self.files, &finding.file);
        let lines = self.read.entry(file.clone()).or_insert_with(|| {
            let text = files.read_text(file).unwrap_or_default();
            text.lines().map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect()
        });
        let statements = self.statements.get(file).map_or(&[][..], Vec::as_slice);
        let code = |(first, last): (u32, u32)| {
            let part = lines.iter().skip(first as usize - 1).take((last - first) as usize + 1);
            part.filter(|line| !line.is_empty()).cloned().collect::<Vec<_>>().join("\n")
        };
        let around = |line: u32| {
            let holder = statements.iter().find(|(first, last)| (*first..=*last).contains(&line));
            code(holder.copied().unwrap_or((line, line)))
        };
        if !finding.places.is_empty() {
            return finding.places.iter().map(|place| around(place.line)).collect();
        }
        vec![finding.line.map_or_else(|| code((1, u32::MAX)), around)]
    }
}

/// 옮긴 파일을 찾을 때 비교하는 것(내용이나 이름). 비교할 수 없는 파일이면 `None`이다.
type Evidence = dyn Fn(&Found<'_>, &ProjectPath) -> Option<String>;

/// 같은 경계 안에서 옮긴 파일의 옛 경로마다 새 경로. 전에만 있던 파일과 지금만 있는 파일의 내용이나 이름이 같으면 옮긴 것으로 본다.
/// 짝이 될 파일이 여럿이면 어느 것인지 알 수 없으므로 넣지 않는다.
fn moved_files(now: &Found<'_>, before: &Found<'_>) -> BTreeMap<ProjectPath, ProjectPath> {
    let only_in = |one: &Found<'_>, other: &Found<'_>| -> Vec<ProjectPath> {
        let there: BTreeSet<&ProjectPath> = other.files.iter().collect();
        one.files.iter().filter(|file| !there.contains(file)).cloned().collect()
    };
    let (mut gone, mut came) = (only_in(before, now), only_in(now, before));
    let mut moved = BTreeMap::new();
    let content = |found: &Found<'_>, file: &ProjectPath| found.files.read_text(file).ok();
    let name = |_: &Found<'_>, file: &ProjectPath| Some(file.file_name().to_owned());
    for evidence in [&content as &Evidence, &name] {
        let group = |found: &Found<'_>, files: &[ProjectPath]| {
            let mut groups: BTreeMap<(ProjectPath, String), Vec<ProjectPath>> = BTreeMap::new();
            for file in files {
                if let (Some(owner), Some(known)) = (found.structure.owner(file), evidence(found, file)) {
                    groups.entry((owner.clone(), known)).or_default().push(file.clone());
                }
            }
            groups
        };
        let places = group(now, &came);
        for (key, old) in group(before, &gone) {
            if let ([old], Some([new])) = (&old[..], places.get(&key).map(Vec::as_slice)) {
                moved.insert(old.clone(), new.clone());
            }
        }
        gone.retain(|file| !moved.contains_key(file));
        came.retain(|file| !moved.values().any(|new| new == file));
    }
    moved
}

/// 옮긴 파일의 옛 경로를 새 경로로 바꾼다.
fn moved_finding(mut finding: Finding, moved: &BTreeMap<ProjectPath, ProjectPath>) -> Finding {
    if let Some(new) = moved.get(&finding.file) {
        finding.file = new.clone();
    }
    for (old, new) in moved {
        let renamed = |text: &str| text.replace(&format!("`{old}`"), &format!("`{new}`"));
        finding.message = renamed(&finding.message);
        for place in &mut finding.places {
            place.thing = renamed(&place.thing);
        }
    }
    finding
}
