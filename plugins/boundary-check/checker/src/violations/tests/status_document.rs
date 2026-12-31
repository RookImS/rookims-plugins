//! 구현 현황 문서에 기준 문서의 항목과 검사기가 알리는 종류가 빠짐없이 있는지 본다. 적힌 내용이 맞는지는 알 수 없다.

use std::collections::BTreeSet;

use crate::violations::message_templates::Templates;

const CHECKS: &str = include_str!("../../../../docs/who-checks.ko.md");
const STATUS: &str = include_str!("../../../../docs/implementation-status.ko.md");

/// `section` 제목부터 다음 큰 제목 전까지의 줄.
fn lines<'a>(document: &'a str, section: &str) -> Vec<&'a str> {
    let from_section = document.lines().skip_while(|line| *line != section).skip(1);
    from_section.take_while(|line| !line.starts_with("## ")).collect()
}

/// `section` 제목 아래의 목록에서 항목마다 굵게 적은 첫머리.
fn names<'a>(document: &'a str, section: &str) -> Vec<&'a str> {
    let items = lines(document, section).into_iter().filter_map(|line| line.strip_prefix("- **"));
    items.filter_map(|item| Some(item.split_once("**")?.0.trim_end_matches(':'))).collect()
}

/// `section` 제목 아래에 있는 표의 행마다, 바로 위의 제목과 첫 칸에 적은 글. 표의 머리글은 뺀다.
fn rows<'a>(document: &'a str, section: &str) -> Vec<(&'a str, &'a str)> {
    let lines = lines(document, section);
    let mut heading = "";
    let mut found = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with('#') {
            heading = line;
        }
        let is_head = lines.get(index + 1).is_some_and(|next| next.starts_with("|--"));
        let first = line.strip_prefix("| ").and_then(|cells| cells.split_once(" |"));
        if let Some((first, _)) = first.filter(|_| !is_head) {
            found.push((heading, first));
        }
    }
    found
}

#[test]
fn the_status_has_a_row_for_each_thing_to_check() {
    let checks = rows(CHECKS, "## 확인할 것과 대응 방법");
    assert!(checks.len() > 1, "기준 문서의 표를 찾지 못했다");
    assert_eq!(rows(STATUS, "## 항목마다 구현한 것"), checks);
}

#[test]
fn the_status_has_a_row_for_each_principle_and_each_means() {
    for (listed_in, shown_in) in [
        ("## 모든 항목에 함께 적용하는 원칙", "## 모든 항목에 함께 적용하는 원칙"),
        ("## 대응하는 수단", "## 수단마다 구현한 것"),
    ] {
        let listed = names(CHECKS, listed_in);
        assert!(listed.len() > 1, "기준 문서의 목록을 찾지 못했다: {listed_in}");
        let shown: Vec<&str> = rows(STATUS, shown_in).into_iter().map(|(_, first)| first).collect();
        assert_eq!(shown, listed);
    }
}

#[test]
fn the_status_names_every_kind_of_finding_and_no_other() {
    let templates = Templates::load().unwrap();
    let kinds: BTreeSet<&str> = templates.codes().map(String::as_str).collect();
    // '언어마다 구현한 것'에 적은 이름은 그 언어의 코드에 나오는 이름이다.
    let (findings, _) = STATUS.split_once("\n## 언어마다 구현한 것\n").unwrap();
    // 홀수 번째 조각이 백틱 안의 글이다.
    let named: BTreeSet<&str> = findings.split('`').skip(1).step_by(2).collect();
    let is_kind = |name: &&&str| name.contains('_') && name.chars().all(|one| one.is_ascii_lowercase() || one == '_');
    assert_eq!(kinds.difference(&named).collect::<Vec<_>>(), Vec::<&&str>::new(), "문서에 없는 종류");
    let unknown: Vec<&&str> = named.iter().filter(is_kind).filter(|name| !kinds.contains(**name)).collect();
    assert_eq!(unknown, Vec::<&&str>::new(), "검사기에 없는 종류");
}
