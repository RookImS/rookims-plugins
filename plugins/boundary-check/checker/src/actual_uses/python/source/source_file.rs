//! Python 파일 하나를 구문 트리로 읽는다.

use std::num::NonZeroU32;

use ruff_python_ast::{ModModule, Stmt};
use ruff_python_parser::{Parsed, parse_module};
use ruff_source_file::LineIndex;
use ruff_text_size::TextSize;

use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 구문 트리로 읽은 파일.
pub(in crate::actual_uses::python) struct SourceFile {
    pub(in crate::actual_uses::python) path: ProjectPath,
    parsed: Parsed<ModModule>,
    lines: LineIndex,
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
        let lines = LineIndex::from_source_text(&text);
        let parsed = parse_module(&text).map_err(|error| Unreadable {
            line: Some(line_at(&lines, error.location.start())),
            reason: format!("the file is not valid Python ({})", error.error),
        })?;
        Ok(Self { path: path.clone(), parsed, lines })
    }

    pub(in crate::actual_uses::python) fn body(&self) -> &[Stmt] {
        self.parsed.suite()
    }

    /// `offset`이 있는 줄.
    pub(in crate::actual_uses::python) fn line(&self, offset: TextSize) -> NonZeroU32 {
        line_at(&self.lines, offset)
    }
}

fn line_at(lines: &LineIndex, offset: TextSize) -> NonZeroU32 {
    let line = lines.line_index(offset).get();
    // 파일의 크기를 32비트로 세는 분석기라, 줄의 수도 32비트를 넘지 않는다.
    u32::try_from(line).ok().and_then(NonZeroU32::new).unwrap_or(NonZeroU32::MIN)
}
