//! docstring에 적은 예시 코드를 찾아 읽는다. 어디에서 찾고 어떤 모양을 예시로 보는지는 표준 라이브러리 `doctest`의 `DocTestFinder`와
//! `DocTestParser`를 따른다.

use std::num::NonZeroU32;

use ruff_python_ast::{ExprStringLiteral, Stmt, StringLiteral};
use ruff_text_size::{Ranged, TextSize};

use crate::actual_uses::python::source::outline::{Definition, Outline};
use crate::actual_uses::python::source::source_file::SourceFile;

/// 예시의 첫 줄 앞에 적는 글.
const PROMPT: &str = ">>>";
/// 예시의 둘째 줄부터 앞에 적는 글.
const CONTINUED: &str = "...";

/// `source`의 docstring마다, 거기에 적은 예시를 차례로 읽은 것. `outline`은 `source`에 정의한 것이다. 실행되지 않는 것이 분명한 예시는
/// 뺀다. Python으로 읽히지 않는 것과, `# doctest: +SKIP`을 적은 것이다.
pub(in crate::actual_uses::python) fn doc_examples(source: &SourceFile, outline: &Outline<'_>) -> Vec<Vec<SourceFile>> {
    let bodies = outline.definitions().filter_map(|one| match one {
        Definition::Class(class) => Some(&class.body[..]),
        Definition::Function(function) => Some(&function.body[..]),
        Definition::Value(_) => None,
    });
    let docstrings = [source.body()].into_iter().chain(bodies).filter_map(docstring);
    docstrings.map(|one| read(source, one)).filter(|examples| !examples.is_empty()).collect()
}

/// 모듈, 클래스, 함수의 `body`에 적은 docstring.
fn docstring(body: &[Stmt]) -> Option<&ExprStringLiteral> {
    body.first()?.as_expr_stmt()?.value.as_string_literal_expr()
}

fn read(source: &SourceFile, docstring: &ExprStringLiteral) -> Vec<SourceFile> {
    let written = written(docstring.value.to_str());
    if written.is_empty() {
        return vec![];
    }
    let lines = prompt_lines(source, docstring);
    let run = written.into_iter().filter(|(_, code)| !is_skipped(code));
    run.filter_map(|(before, code)| {
        // `>`를 이스케이프로 적으면 파일에는 `>>>`가 없다.
        let line = lines.get(before).copied().unwrap_or_else(|| source.line(docstring.start()));
        SourceFile::parse(source.path.clone(), code, line).ok()
    })
    .collect()
}

/// `docstring`에 적은 예시마다, 그보다 앞에 나온 `>>>`의 수와 코드. `...`으로 시작하는 줄은 예시의 바로 아래에 있을 때만 이어지는 코드다.
/// 나머지는 실행한 결과나 설명이다.
fn written(docstring: &str) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = Vec::new();
    let mut before = 0;
    let mut is_open = false;
    for line in docstring.lines() {
        let line = line.trim_start();
        let more = if is_open { code_after(CONTINUED, line) } else { None };
        if let Some(code) = code_after(PROMPT, line) {
            found.push((before, code.to_owned()));
            is_open = true;
        } else if let (Some(code), Some((_, example))) = (more, found.last_mut()) {
            example.push('\n');
            example.push_str(code);
        } else {
            is_open = false;
        }
        before += line.matches(PROMPT).count();
    }
    found
}

/// `docstring`에 나오는 `>>>`마다, 파일의 몇째 줄에 있는지.
///
/// 값의 줄과 파일의 줄은 다를 수 있다. 줄 끝의 `\`는 값에서 줄을 잇고, `\n` 같은 이스케이프는 줄을 나눈다. 그래서 줄을 세지 않고, 값과 파일에서
/// 차례가 같은 `>>>`를 찾는다.
fn prompt_lines(source: &SourceFile, docstring: &ExprStringLiteral) -> Vec<NonZeroU32> {
    let parts = docstring.value.iter().map(StringLiteral::content_range);
    let prompts = parts.flat_map(|range| {
        let text = source.text(range);
        text.match_indices(PROMPT).map(move |(at, _)| range.start() + TextSize::of(&text[..at]))
    });
    prompts.map(|at| source.line(at)).collect()
}

/// `line`이 `prompt`로 시작하면, 그 뒤에 적은 코드. 둘 사이에는 빈칸을 하나 두어야 한다.
fn code_after<'t>(prompt: &str, line: &'t str) -> Option<&'t str> {
    let code = line.strip_prefix(prompt)?;
    if code.is_empty() { Some(code) } else { code.strip_prefix(' ') }
}

/// 실행하지 말라고 적은 예시인지.
fn is_skipped(code: &str) -> bool {
    let directives = code.lines().filter_map(|line| line.rsplit_once('#')?.1.trim_start().strip_prefix("doctest:"));
    directives.flat_map(|options| options.split([' ', ','])).any(|option| option == "+SKIP")
}
