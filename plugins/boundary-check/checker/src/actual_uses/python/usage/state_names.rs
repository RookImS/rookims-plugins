//! 소유하는 상태의 이름이 코드에 나오는지 본다(규칙 3.6절).

use std::collections::BTreeSet;

use serde::Deserialize;

/// 인터페이스 파일에 소유한다고 적은 상태와, 코드에서 찾을 이름. `table: orders`이면 `orders`를 찾는다.
pub(in crate::actual_uses::python) struct StateNames<'a> {
    states: Vec<(&'a str, &'a str)>,
    sql: SqlKeywords,
}

/// 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
#[derive(Default, Deserialize)]
struct SqlKeywords {
    keywords: BTreeSet<String>,
}

impl<'a> StateNames<'a> {
    pub(in crate::actual_uses::python) fn new(states: &'a BTreeSet<String>) -> Self {
        let name = |state: &'a String| state.split_once(": ").map_or(state.as_str(), |(_, name)| name).trim();
        Self {
            states: states.iter().map(|state| (state.as_str(), name(state))).collect(),
            sql: serde_json::from_str(include_str!("sql_keywords.json")).unwrap_or_default(),
        }
    }

    /// 코드의 이름 `name`이 가리키는 상태.
    pub(super) fn named(&self, name: &str) -> impl Iterator<Item = &'a str> {
        self.states.iter().filter(move |(_, one)| *one == name).map(|(state, _)| *state)
    }

    /// 문자열 `text`에 이름이 나오는 상태. `orders`처럼 보통 낱말이기도 한 이름은 화면에 보여 주는 문장에도 나오므로, 문장이 아닌
    /// 글에서만 찾는다.
    pub(super) fn written_in(&self, text: &str) -> impl Iterator<Item = &'a str> {
        self.states
            .iter()
            .filter(move |(_, name)| {
                let is_word = name.chars().all(char::is_alphabetic);
                holds(text, name) && (!is_word || is_reference(text, name) || self.sql.is_in(text))
            })
            .map(|(state, _)| *state)
    }
}

impl SqlKeywords {
    /// SQL에서 쓰는 말이 대문자로 나오거나, 그런 말로 시작하면서 하나 더 나오는지.
    fn is_in(&self, text: &str) -> bool {
        let mut words = text.split(|one: char| !is_word_letter(one)).filter(|word| !word.is_empty()).peekable();
        let is_keyword = |word: &&str| self.keywords.contains(&word.to_ascii_lowercase());
        let starts = words.peek().is_some_and(is_keyword);
        let found: Vec<&str> = words.filter(is_keyword).collect();
        starts && found.len() > 1 || found.iter().any(|word| word.chars().all(|one| one.is_ascii_uppercase()))
    }
}

/// `public.orders`나 `orders:12`처럼, 이름만 점이나 쌍점으로 이어 적은 글인지.
fn is_reference(text: &str, name: &str) -> bool {
    !text.contains(char::is_whitespace) && text.split(['.', ':']).any(|part| part == name)
}

/// `name`이 더 긴 이름의 일부가 아닌 채로 `text`에 나오는지.
fn holds(text: &str, name: &str) -> bool {
    let continues = |inside: Option<char>, outside: Option<char>| {
        inside.is_some_and(is_word_letter) && outside.is_some_and(is_word_letter)
    };
    text.match_indices(name).any(|(at, _)| {
        let (before, after) = (text[..at].chars().next_back(), text[at + name.len()..].chars().next());
        !continues(name.chars().next(), before) && !continues(name.chars().next_back(), after)
    })
}

fn is_word_letter(one: char) -> bool {
    one.is_alphanumeric() || one == '_'
}
