//! 무작위로 만든 구조에서, 하나씩 확인할 수 없는 성질을 본다.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use fastrand::Rng;

use super::support::{path, structure};
use crate::declared_structure::access::structure::Structure;
use crate::project_files::project_path::ProjectPath;

const STRUCTURES: usize = 3000;

/// `*`가 열리지 않는 경우의 예(규칙 3.2절). 경계마다 파일을 하나씩 공개한다.
#[test]
fn a_star_stays_closed_where_it_would_make_a_cycle() {
    let names = ["auth", "config", "logging", "order", "user"];
    let both = ["* -> logging", "* -> config"];
    let chained = ["* -> logging", "* -> config", "logging -> config"];
    for (relations, user, used, expected) in [
        (&["* -> auth", "auth -> user"][..], "user", "auth", false),
        (&["* -> auth", "auth -> user"], "auth", "user", true),
        (&["* -> auth", "auth -> user"], "order", "auth", true),
        (&["* -> logging", "logging -> config"], "config", "logging", false),
        (&["* -> logging", "logging -> config"], "logging", "config", true),
        (&["* -> logging", "logging -> config"], "order", "logging", true),
        (&["* -> logging", "logging -> config"], "order", "config", false),
        (&both, "logging", "config", false),
        (&both, "config", "logging", false),
        (&both, "order", "config", true),
        (&chained, "logging", "config", true),
        (&chained, "config", "logging", false),
    ] {
        let mut top = "role = \"r\"\n[relations]\n".to_owned();
        for one in relations {
            writeln!(top, "\"{one}\" = \"d\"").unwrap();
        }
        let directories = names.map(|name| format!("app/{name}"));
        let mut interfaces = vec![("app", top.as_str())];
        interfaces
            .extend(directories.iter().map(|name| (name.as_str(), "role = \"r\"\n[public]\n\"file.py\" = \"d\"\n")));
        let made = structure(&interfaces);
        let allowed = made.refusal(&path(&format!("app/{user}")), &path(&format!("app/{used}/file.py"))).is_none();
        assert_eq!(allowed, expected, "{relations:?}: {user} -> {used}");
        assert!(made.cycles().is_empty(), "{relations:?}");
    }
}

/// 경계마다 파일을 하나 공개하고, 선언에는 순환이 없는 구조. 이름을 적은 선언은 뒤의 경계가 앞의 경계를 쓰는 것뿐이고,
/// `*`는 아무 경계나 연다.
fn random_structure(random: &mut Rng) -> Structure {
    let mut paths = vec!["r".to_owned()];
    for number in 0..random.usize(4..=14) {
        paths.push(format!("{}/b{number}", paths[random.usize(..paths.len())]));
    }
    let children = |parent: &str| -> Vec<String> {
        let below = paths.iter().filter_map(|other| other.strip_prefix(parent)?.strip_prefix('/'));
        below.filter(|name| !name.contains('/')).map(str::to_owned).collect()
    };
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut opened: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut deepest_first = paths.clone();
    deepest_first.sort_by_key(|one| std::cmp::Reverse(one.len()));
    for parent in &deepest_first {
        let mut names = children(parent);
        random.shuffle(&mut names);
        let mut text = "role = \"r\"\n[public]\n\"file.py\" = \"d\"\n[republished]\n".to_owned();
        let mut open = vec![format!("{parent}/file.py")];
        for file in names.iter().flat_map(|name| opened[&format!("{parent}/{name}")].clone()) {
            if random.f64() < 0.3 {
                writeln!(text, "\"{}\" = \"d\"", &file[parent.len() + 1..]).unwrap();
                open.push(file);
            }
        }
        opened.insert(parent.clone(), open);
        text.push_str("[relations]\n");
        let stars = random.usize(0..=3).min(names.len());
        let star_targets = random.choose_multiple(names.clone(), stars);
        for (index, used) in names.iter().enumerate() {
            if star_targets.contains(used) {
                writeln!(text, "\"* -> {used}\" = \"d\"").unwrap();
            }
            for name in &names[index + 1..] {
                let top = format!("{parent}/{name}");
                let inside: Vec<&String> =
                    paths.iter().filter(|one| **one == top || one.starts_with(&format!("{top}/"))).collect();
                if random.f64() < 0.4 {
                    let user = &inside[random.usize(..inside.len())][parent.len() + 1..];
                    writeln!(text, "\"{user}{} -> {used}\" = \"d\"", if random.bool() { "/**" } else { "" }).unwrap();
                }
            }
        }
        texts.insert(parent.clone(), text);
    }
    let interfaces: Vec<(&str, &str)> = texts.iter().map(|(place, text)| (place.as_str(), text.as_str())).collect();
    structure(&interfaces)
}

/// 인터페이스 파일마다 선언에 순환이 없으면 전체에도 순환이 없고(규칙 3.5절), 쓸 수 있는 곳은 모두 찾을 범위 안에
/// 있는지(규칙 5.4절) 본다.
#[test]
fn local_checks_cover_the_whole_structure() {
    let mut random = Rng::with_seed(0);
    let mut uses = 0;
    for number in 0..STRUCTURES {
        let made = random_structure(&mut random);
        assert!(made.cycles().is_empty(), "{number}: 선언에 순환이 있으면 확인할 수 없다");
        let mut pairs: Vec<(ProjectPath, ProjectPath)> = Vec::new();
        for (boundary, _) in made.boundaries() {
            for file in made.usable(boundary) {
                let owner = made.owner(file).unwrap();
                assert!(made.refusal(boundary, file).is_none(), "{number}: {boundary} -> {file}");
                assert!(made.scope(file).unwrap().boundary.contains(boundary), "{number}: {boundary} -> {file}");
                pairs.push((boundary.clone(), owner.clone()));
            }
        }
        uses += pairs.len();
        assert!(!made.closing_cycles(&pairs).contains(&true), "{number}: 전체에 순환이 있다");
    }
    assert!(uses > 10 * STRUCTURES, "경계를 넘는 사용이 너무 적으면 확인한 것이 없다: {uses}");
}
