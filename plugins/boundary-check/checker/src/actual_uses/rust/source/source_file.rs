//! Rust 파일 하나를 읽는다.

use std::num::NonZeroU32;

use syn::parse::Parser as _;
use syn::visit::Visit as _;
use syn::{Block, File};

use crate::actual_uses::rust::source::attributes::{self, of_item};
use crate::actual_uses::rust::source::code_walk::CodeWalk;
use crate::actual_uses::rust::source::file_code::{Certainty, FileCode, Scope};
use crate::actual_uses::rust::source::language_names::LanguageNames;
use crate::actual_uses::rust::source::macro_tokens::line_of;
use crate::actual_uses::rust::source::statements::statements;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 읽지 못한 까닭.
pub(in crate::actual_uses::rust) struct Unreadable {
    /// 문법이 틀린 줄. 글로도 읽지 못했으면 없다.
    pub(in crate::actual_uses::rust) line: Option<NonZeroU32>,
    pub(in crate::actual_uses::rust) reason: String,
}

/// `path`의 파일에서 이름을 찾는 데 필요한 것을 읽는다. `state_names`가 나오는 곳도 함께 찾는다.
pub(in crate::actual_uses::rust) fn read(
    files: &ProjectFiles,
    path: &ProjectPath,
    language: &LanguageNames,
    state_names: &StateNames,
) -> Result<FileCode, Unreadable> {
    let text = files
        .read_text(path)
        .map_err(|error| Unreadable { line: None, reason: format!("the file cannot be read ({error})") })?;
    let code = FileCode { path: path.clone(), scopes: vec![Scope::default()], ..FileCode::default() };
    let mut walk = CodeWalk::new(language, state_names, code);
    match syn::parse_file(&text) {
        Ok(file) => read_file(&mut walk, &file),
        Err(error) => {
            // `include!`로 식의 자리에 넣는 파일에는 정의가 아니라 식이 적혀 있다.
            let Ok(statements) = Block::parse_within.parse_str(&text) else {
                let reason = format!("the file is not valid Rust ({error})");
                return Err(Unreadable { line: Some(line_of(error.span())), reason });
            };
            // 넣은 자리의 변수도 쓸 수 있으므로, 이름이 모두 경로인지는 확실하지 않다.
            walk.with_certainty(Certainty::Tokens, |walk| {
                for statement in &statements {
                    walk.visit_stmt(statement);
                }
            });
        }
    }
    Ok(walk.code)
}

fn read_file(walk: &mut CodeWalk, file: &File) {
    let read = attributes::read(&file.attrs);
    walk.is_test_only = of_item(&read).is_test_only;
    walk.attributes(&read, Certainty::Loose);
    file.items.iter().for_each(|item| walk.item(item));
    walk.code.statements = statements(&file.items);
}
