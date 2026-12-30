//! TOML 표를 읽으면서 형식이 틀린 곳을 모은다. 읽은 키는 표에서 빼고, 끝까지 남은 키를 모르는 키로 알린다.

use toml::{Table, Value};

use crate::declared_structure::declaration_problem::ProblemKind;

/// 읽는 중인 표 하나.
pub(super) struct TomlTable {
    /// 문제를 알릴 때 키 앞에 붙일 위치. 최상위 표이면 비어 있다.
    place: String,
    table: Table,
    problems: Vec<ProblemKind>,
}

impl TomlTable {
    /// 글 전체를 표로 읽는다. TOML이 아니면 까닭을 돌려준다.
    pub(super) fn parse(text: &str) -> Result<Self, ProblemKind> {
        match text.parse::<Table>() {
            Ok(table) => Ok(Self { place: String::new(), table, problems: Vec::new() }),
            Err(error) => {
                let line = error.span().map(|span| text[..span.start].matches('\n').count() + 1);
                let place = line.map_or_else(String::new, |line| format!("line {line}: "));
                Err(ProblemKind::TomlInvalid { reason: format!("{place}{}", error.message()) })
            }
        }
    }

    /// 아직 읽지 않은 키.
    pub(super) fn keys(&self) -> Vec<String> {
        self.table.keys().cloned().collect()
    }

    /// 없어도 되는 글.
    pub(super) fn text(&mut self, key: &str) -> Option<String> {
        let value = self.table.remove(key)?;
        self.non_empty(key, value)
    }

    /// 꼭 있어야 하는 글.
    pub(super) fn required_text(&mut self, key: &str) -> Option<String> {
        if !self.table.contains_key(key) {
            self.problems.push(ProblemKind::KeyMissing { key: self.named(key) });
        }
        self.text(key)
    }

    /// `이름 = 설명`을 한 줄에 하나씩 적은 표. 설명이 빈 줄은 문제로 알리되, 설명만 비운 채로 돌려준다. 이름까지 빼면 거기에
    /// 적은 파일을 쓰는 곳이 모두 어긋난 것으로 나온다.
    pub(super) fn entries(&mut self, key: &str) -> Vec<(String, String)> {
        let Some(mut table) = self.nested(key) else { return Vec::new() };
        let entries = table.remaining_entries();
        table.finish().into_iter().for_each(|problem| self.report(problem));
        entries
    }

    /// 이 표 안에 있는 표 하나. 읽다가 찾은 문제는 그 표에 따로 모이므로, 다 읽으면 [`Self::finish`]로 꺼내 이 표에 알린다.
    pub(super) fn nested(&mut self, key: &str) -> Option<Self> {
        let value = self.table.remove(key)?;
        let place = format!("{}.", self.named(key));
        let Value::Table(table) = value else {
            self.problems.push(ProblemKind::TableExpected { key: self.named(key) });
            return None;
        };
        Some(Self { place, table, problems: Vec::new() })
    }

    /// 아직 읽지 않은 줄을 모두 `이름 = 설명`으로 읽는다. 그 자리에 표가 있으면 정해지지 않은 키이므로 남겨 둔다.
    pub(super) fn remaining_entries(&mut self) -> Vec<(String, String)> {
        let (unread, lines): (Table, Table) =
            std::mem::take(&mut self.table).into_iter().partition(|(_, value)| value.is_table());
        self.table = unread;
        lines
            .into_iter()
            .filter_map(|(name, value)| {
                let blank = value.is_str().then(String::new);
                let note = self.non_empty(&format!("\"{name}\""), value).or(blank)?;
                Some((name, note))
            })
            .collect()
    }

    /// `[[키]]`로 되풀이해 적은 표들.
    pub(super) fn repeated(&mut self, key: &str) -> Vec<Self> {
        let Some(value) = self.table.remove(key) else { return Vec::new() };
        let tables: Option<Vec<Table>> = match value {
            Value::Array(values) => values.into_iter().map(|value| Table::try_from(value).ok()).collect(),
            _ => None,
        };
        let Some(tables) = tables else {
            self.problems.push(ProblemKind::TableExpected { key: self.named(key) });
            return Vec::new();
        };
        let place = |number: usize| format!("{key}[{number}].");
        tables
            .into_iter()
            .enumerate()
            .map(|(index, table)| Self { place: place(index + 1), table, problems: Vec::new() })
            .collect()
    }

    /// 읽으면서 찾은 문제를 더한다.
    pub(super) fn report(&mut self, problem: ProblemKind) {
        self.problems.push(problem);
    }

    /// 다 읽었을 때 부른다. 남은 키까지 문제로 더해 돌려준다.
    pub(super) fn finish(mut self) -> Vec<ProblemKind> {
        let unknown: Vec<String> = self.table.keys().map(|key| self.named(key)).collect();
        self.problems.extend(unknown.into_iter().map(|key| ProblemKind::KeyUnknown { key }));
        self.problems
    }

    fn named(&self, key: &str) -> String {
        format!("{}{key}", self.place)
    }

    fn non_empty(&mut self, key: &str, value: Value) -> Option<String> {
        match value {
            Value::String(text) if !text.trim().is_empty() => Some(text),
            _ => {
                self.problems.push(ProblemKind::ValueNotText { key: self.named(key) });
                None
            }
        }
    }
}
