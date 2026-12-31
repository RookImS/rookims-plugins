//! 의존 목록 파일을 형식대로 읽어, 표와 목록으로 된 값으로 바꾼다.

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::actual_uses::python::libraries::setup_script::setup_arguments;

/// 의존 목록 파일의 형식.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Format {
    /// `setup.cfg`.
    Ini,
    Json,
    /// `setup.py`.
    Python,
    /// pip의 requirements 파일.
    Requirements,
    Toml,
    Yaml,
}

impl Format {
    /// `text`를 읽은 값. 형식에 맞지 않으면 그 까닭.
    pub(super) fn read(self, text: &str) -> Result<Value, String> {
        match self {
            Self::Ini => Ok(ini(text)),
            Self::Json => serde_json::from_str(text).map_err(|error| error.to_string()),
            Self::Python => setup_arguments(text),
            Self::Requirements => Ok(requirement_lines(text)),
            Self::Toml => toml::from_str(text).map_err(|error| error.message().to_owned()),
            Self::Yaml => serde_saphyr::from_str(text).map_err(|error| first_line(&error.to_string())),
        }
    }
}

/// 절의 이름은 점으로 나눠 안에 넣고(예: `options.extras_require`), 항목의 값은 목록으로 만든다. 값은 항목의 아래에 들여 써서 줄마다
/// 하나씩 적거나, 같은 줄에 `;`로 나눠 적는다.
fn ini(text: &str) -> Value {
    let mut root = Value::Null;
    let (mut section, mut key) = (String::new(), None);
    for line in text.lines() {
        let content = line.trim();
        if content.is_empty() || content.starts_with(['#', ';']) {
            continue;
        }
        let items: Vec<&str> = if key.is_some() && line.starts_with(char::is_whitespace) {
            vec![content]
        } else if let Some((name, _)) = content.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
            (section, key) = (name.to_owned(), None);
            continue;
        } else if let Some((name, value)) = content.split_once(['=', ':']) {
            key = Some(name.trim().to_owned());
            value.split(';').map(str::trim).filter(|item| !item.is_empty()).collect()
        } else {
            continue;
        };
        let names = section.split('.').chain(key.as_deref());
        let place = names.fold(&mut root, |table, name| at_name(table, name));
        let items = items.into_iter().map(Value::from);
        match place {
            Value::Array(list) => list.extend(items),
            other => *other = items.collect(),
        }
    }
    root
}

/// `table`에서 `name`의 자리. 표가 아니면 빈 표로 바꾼다.
fn at_name<'t>(table: &'t mut Value, name: &str) -> &'t mut Value {
    if !table.is_object() {
        *table = Value::Object(Map::new());
    }
    &mut table[name]
}

/// 줄마다 하나씩 적은 것의 목록. 줄의 처음이나 빈칸 뒤의 `#`부터는 주석이고, `\`로 끝난 줄은 다음 줄에 이어진다.
fn requirement_lines(text: &str) -> Value {
    let is_comment =
        |(at, _): &(usize, &str), line: &str| line[..*at].chars().next_back().is_none_or(char::is_whitespace);
    let without_comment = |line: &str| {
        let comment = line.match_indices('#').find(|found| is_comment(found, line));
        line[..comment.map_or(line.len(), |(at, _)| at)].trim().to_owned()
    };
    text.replace("\r\n", "\n").replace("\\\n", "").lines().map(without_comment).map(Value::from).collect()
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}
