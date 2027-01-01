//! Python 코드를 구문 트리로 읽는다.

use std::num::NonZeroU32;

use ruff_python_ast::{ModModule, Stmt};
use ruff_python_parser::{Parsed, parse_module};
use ruff_source_file::LineIndex;
use ruff_text_size::{TextRange, TextSize};

use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 구문 트리로 읽은 파일이나, 파일의 docstring에 적은 예시 하나.
pub(in crate::actual_uses::python) struct SourceFile {
    pub(in crate::actual_uses::python) path: ProjectPath,
    text: String,
    parsed: Parsed<ModModule>,
    lines: LineIndex,
    /// 이 코드의 첫 줄이 파일의 몇째 줄인지.
    first_line: NonZeroU32,
}

/// 읽지 못한 까닭.
pub(in crate::actual_uses::python) struct Unreadable {
    /// 문법이 틀린 줄. 글로도 읽지 못했으면 없다.
    pub(in crate::actual_uses::python) line: Option<NonZeroU32>,
    pub(in crate::actual_uses::python) reason: String,
}

impl SourceFile {
    pub(in crate::actual_uses::python) fn read(files: &ProjectFiles, path: &ProjectPath) -> Result<Self, Unreadable> {
        let text = files
            .read_text(path)
            .map_err(|error| Unreadable { line: None, reason: format!("the file cannot be read ({error})") })?;
        Self::parse(path.clone(), text, NonZeroU32::MIN)
    }

    /// 파일 `path`의 `first_line`째 줄부터 적힌 코드 `text`를 읽는다.
    pub(in crate::actual_uses::python) fn parse(
        path: ProjectPath,
        text: String,
        first_line: NonZeroU32,
    ) -> Result<Self, Unreadable> {
        let lines = LineIndex::from_source_text(&text);
        let parsed = parse_module(&text).map_err(|error| Unreadable {
            line: Some(line_at(&lines, error.location.start(), first_line)),
            reason: format!("the file is not valid Python ({})", error.error),
        })?;
        Ok(Self { path, text, parsed, lines, first_line })
    }

    pub(in crate::actual_uses::python) fn body(&self) -> &[Stmt] {
        self.parsed.suite()
    }

    /// `range`에 적힌 글.
    pub(in crate::actual_uses::python) fn text(&self, range: TextRange) -> &str {
        &self.text[range]
    }

    /// `offset`이 있는, 파일의 줄.
    pub(in crate::actual_uses::python) fn line(&self, offset: TextSize) -> NonZeroU32 {
        line_at(&self.lines, offset, self.first_line)
    }
}

fn line_at(lines: &LineIndex, offset: TextSize, first_line: NonZeroU32) -> NonZeroU32 {
    let before = lines.line_index(offset).to_zero_indexed();
    // 파일의 크기를 32비트로 세는 분석기라, 줄의 수도 32비트를 넘지 않는다.
    first_line.saturating_add(u32::try_from(before).unwrap_or_default())
}
