//! 찾은 문제를 알리는 글로 바꾼다. 글의 틀은 `messages.json`에 있다.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::project_files::project_path::ProjectPath;
use crate::violations::finding::{Finding, FindingKind, MessageError};

const MESSAGES: &str = include_str!("messages.json");

/// 문제의 종류마다의 글. 글 안의 `{이름}`은 그 문제가 담은 값으로 채운다.
#[derive(Deserialize)]
struct Template {
    kind: FindingKind,
    rule: String,
    /// 검사 설정에서 찾은 문제일 때 `rule` 대신 가리킬 절.
    settings_rule: Option<String>,
    message: String,
    fix: String,
}

/// 모든 종류의 글.
pub(super) struct Templates(BTreeMap<String, Template>);

impl Templates {
    pub(super) fn load() -> Result<Self, MessageError> {
        let mut messages: BTreeMap<String, Value> = serde_json::from_str(MESSAGES)?;
        messages.remove("$comment");
        let templates = messages.into_iter().map(|(code, value)| Ok((code, serde_json::from_value(value)?)));
        Ok(Self(templates.collect::<Result<_, serde_json::Error>>()?))
    }

    /// 문제 하나를 알리는 글로 바꾼다. `problem`은 종류의 이름을 `code`에, 채울 값을 나머지 필드에 담은 것이다.
    pub(super) fn finding(
        &self,
        file: ProjectPath,
        line: Option<u32>,
        problem: &impl Serialize,
    ) -> Result<Finding, MessageError> {
        let values: BTreeMap<String, String> = serde_json::from_value(serde_json::to_value(problem)?)?;
        let code = values.get("code").cloned().unwrap_or_default();
        let template = self.0.get(&code).ok_or_else(|| MessageError::TemplateMissing(code.clone()))?;
        let fill =
            |text: &str| fill(text, &values).map_err(|name| MessageError::ValueMissing { code: code.clone(), name });
        let in_settings = template.settings_rule.as_ref().filter(|_| file.file_name() == SETTINGS_FILE);
        Ok(Finding {
            kind: template.kind,
            rule: in_settings.unwrap_or(&template.rule).clone(),
            file,
            line,
            places: Vec::new(),
            message: fill(&template.message)?,
            fix: fill(&template.fix)?,
            code: code.clone(),
        })
    }

    /// 글이 있는 종류의 이름.
    pub(super) fn codes(&self) -> impl Iterator<Item = &String> {
        self.0.keys()
    }
}

/// 글 안의 `{이름}`을 값으로 바꾼다. 채운 값 안에 있는 괄호는 다시 채우지 않는다. 값이 없는 이름이 있으면 그 이름을
/// 돌려준다.
fn fill(text: &str, values: &BTreeMap<String, String>) -> Result<String, String> {
    let mut filled = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        let Some((name, after)) = after.split_once('}') else { break };
        filled.push_str(before);
        filled.push_str(values.get(name).ok_or_else(|| name.to_owned())?);
        rest = after;
    }
    filled.push_str(rest);
    Ok(filled)
}
