//! 의존 목록에 다른 내용도 함께 적는 파일에서, 의존을 적은 줄만 고른다.
//!
//! 그런 파일(예: `pyproject.toml`, `setup.cfg`, `poetry.lock`)은 `[절]`과 `이름 = 값`으로 되어 있고, `setup.py`의 인자도 같은 모양이다.
//! 설정에는 프로젝트의 패키지나 생성한 코드의 이름이(예: `known-first-party`, `exclude`), 잠금 파일에는 라이브러리마다 설명하는 글이 있어,
//! 파일 전체에 나오는 낱말을 라이브러리의 이름으로 볼 수 없다.

use std::collections::BTreeSet;

/// 글을 감싸는 따옴표. 세 개를 이어 적으면 글이 여러 줄에 걸칠 수 있다.
const QUOTES: [&str; 4] = ["\"\"\"", "'''", "\"", "'"];

/// `text`에서 의존을 적은 줄. 절이나 항목의 이름에 `marks` 가운데 하나가 들어 있으면 의존을 적은 것이다.
///
/// 항목의 값은 괄호나 글이 끝날 때까지, 그리고 들여 쓴 줄까지 이어진다. 라이브러리마다 절을 따로 두기도 하므로(예:
/// `[tool.poetry.dependencies.pandas]`), 절의 이름에서는 의존을 뜻하는 말의 뒤에 붙은 이름을 돌려준다.
pub(in crate::actual_uses::python) fn dependency_lines<'a>(
    text: &'a str,
    marks: &BTreeSet<String>,
) -> impl Iterator<Item = &'a str> {
    let mark_in = |name: &str| {
        let name = name.to_ascii_lowercase();
        marks.iter().find_map(|mark| name.find(mark))
    };
    let (mut in_section, mut in_entry, mut unclosed) = (false, false, Unclosed::default());
    text.lines().filter_map(move |line| {
        if let Some(name) = section_name(line).filter(|_| unclosed.quote.is_none()) {
            let mark = mark_in(name);
            (in_section, in_entry, unclosed) = (mark.is_some(), false, Unclosed::default());
            return mark.and_then(|at| name[at..].split_once('.')).map(|(_, library)| library);
        }
        let is_inside = !unclosed.is_empty();
        unclosed.pass(line);
        if !is_inside {
            if let Some(name) = entry_name(line) {
                in_entry = mark_in(name).is_some();
            } else if !line.is_empty() && !line.starts_with(char::is_whitespace) {
                // 값에 속하지 않는 줄이다. `setup.cfg`에서는 값의 중간에도 이런 주석을 둘 수 있다.
                in_entry = in_entry && line.starts_with('#');
                return in_section.then_some(line);
            }
        }
        (in_section || in_entry).then_some(line)
    })
}

/// `[이름]`이나 `[[이름]]`으로 시작하는 줄의, 괄호 뒤의 글.
fn section_name(line: &str) -> Option<&str> {
    let name = line.trim_start().strip_prefix('[')?.trim_start_matches('[');
    name.starts_with(|one: char| one.is_ascii_alphabetic()).then_some(name)
}

/// `이름 = 값`인 줄의 이름. `setup(name="shop")`처럼 부르는 줄이면 첫 인자의 이름이다. `requests>=2`나 `numpy==1.0`처럼 버전을 비교하는
/// 줄에는 없다.
fn entry_name(line: &str) -> Option<&str> {
    let (name, value) = line.split_once('=')?;
    let name = name.rsplit_once('(').map_or(name, |(_, argument)| argument);
    let is_name = |one: char| one.is_ascii_alphanumeric() || one.is_ascii_whitespace() || "-_.\"'".contains(one);
    (!value.starts_with('=') && name.chars().all(is_name)).then_some(name)
}

/// 지나온 줄에서 열고 아직 닫지 않은 것.
#[derive(Default)]
struct Unclosed {
    brackets: usize,
    quote: Option<&'static str>,
}

impl Unclosed {
    fn is_empty(&self) -> bool {
        self.brackets == 0 && self.quote.is_none()
    }

    /// `line`을 지난 뒤의 상태로 바꾼다. 따옴표로 감싼 글과 주석 안의 괄호는 세지 않는다.
    fn pass(&mut self, line: &str) {
        let mut rest = line;
        while let Some(one) = rest.chars().next() {
            let mut length = one.len_utf8();
            match self.quote {
                Some(quote) if rest.starts_with(quote) => (self.quote, length) = (None, quote.len()),
                // `\"`는 글을 끝내지 않는다. 작은따옴표로 감싼 글에는 그런 표시가 없다.
                Some(quote) if one == '\\' && quote.starts_with('"') => {
                    length += rest[length..].chars().next().map_or(0, char::len_utf8);
                }
                Some(_) => {}
                None => {
                    if let Some(quote) = QUOTES.into_iter().find(|quote| rest.starts_with(quote)) {
                        (self.quote, length) = (Some(quote), quote.len());
                    }
                    match one {
                        '#' => break,
                        '[' | '{' => self.brackets += 1,
                        ']' | '}' => self.brackets = self.brackets.saturating_sub(1),
                        _ => {}
                    }
                }
            }
            rest = &rest[length..];
        }
        self.quote = self.quote.filter(|quote| quote.len() > 1);
    }
}
