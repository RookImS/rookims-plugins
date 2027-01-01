//! 매크로가 받거나 만드는 글자는 매크로마다 뜻이 달라 구문으로 읽을 수 없으므로, 글자의 모양만 보고 경로를 찾는다. 경로가 아닌
//! 것도 섞여 나오므로, 쓰는 쪽은 프로젝트에 있는 이름일 때만 쓰는 것으로 본다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use proc_macro2::{Delimiter, Group, Span, TokenStream, TokenTree};
use syn::ext::IdentExt as _;
use syn::{Ident, Lit};

use crate::actual_uses::rust::source::file_code::CodePath;

/// 뒤에 새로 정의하는 이름이 오는 낱말.
const DEFINING_WORDS: [&str; 12] =
    ["fn", "struct", "enum", "union", "trait", "mod", "type", "const", "static", "let", "ref", "macro_rules"];

/// 글자에서 찾은 것 하나.
#[derive(Debug)]
pub(super) enum Piece {
    Path {
        path: CodePath,
        /// 매크로가 받는 것이 경로의 뒤에 이어지는지.
        is_open: bool,
    },
    /// 매크로를 부르는 곳. 이름과, 그 매크로가 받는 것.
    Call {
        path: CodePath,
        is_open: bool,
        received: TokenStream,
    },
    /// 이름만 나오고, 경로인지 새로 정의하는 이름인지 알 수 없는 것.
    Word(String),
    Text(String),
    /// 바이트 문자열이나 C 문자열.
    Bytes(Vec<u8>),
}

/// `tokens`에서 찾은 것과 줄.
pub(super) fn pieces(tokens: TokenStream) -> Vec<(Piece, NonZeroU32)> {
    let mut scan = Scan::default();
    scan.tokens(tokens, &CodePath::default());
    scan.found
}

/// `tokens`에 경로 없이 나오는 이름.
pub(super) fn words(tokens: TokenStream) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (piece, _) in pieces(tokens) {
        match piece {
            Piece::Word(word) => {
                found.insert(word);
            }
            Piece::Path { path, .. } if path.names.len() == 1 => found.extend(path.names),
            Piece::Call { received, .. } => found.extend(words(received)),
            Piece::Path { .. } | Piece::Text(_) | Piece::Bytes(_) => {}
        }
    }
    found
}

/// 구문 트리에서 읽은 자리의 줄.
pub(super) fn line_of(place: Span) -> NonZeroU32 {
    u32::try_from(place.start().line).ok().and_then(NonZeroU32::new).unwrap_or(NonZeroU32::MIN)
}

#[derive(Default)]
struct Scan {
    found: Vec<(Piece, NonZeroU32)>,
}

impl Scan {
    /// `before`는 `a::{b, c}`의 `b`와 `c` 앞에 이어 붙일 경로다.
    fn tokens(&mut self, tokens: TokenStream, before: &CodePath) {
        let tokens: Vec<TokenTree> = tokens.into_iter().collect();
        let mut at = 0;
        while at < tokens.len() {
            at = self.one(&tokens, at, before);
        }
    }

    /// `at`에 있는 것을 읽고, 다음에 읽을 자리를 돌려준다.
    fn one(&mut self, tokens: &[TokenTree], at: usize, before: &CodePath) -> usize {
        match &tokens[at] {
            TokenTree::Group(group) if is_visibility(tokens, at, group) => at + 1,
            TokenTree::Group(group) => {
                self.tokens(group.stream(), &CodePath::default());
                at + 1
            }
            TokenTree::Literal(literal) => {
                let piece = match Lit::new(literal.clone()) {
                    Lit::Str(text) => Some(Piece::Text(text.value())),
                    Lit::ByteStr(text) => Some(Piece::Bytes(text.value())),
                    Lit::CStr(text) => Some(Piece::Bytes(text.value().into_bytes())),
                    _ => None,
                };
                self.found.extend(piece.map(|piece| (piece, line_of(literal.span()))));
                at + 1
            }
            // 수명의 이름은 경로가 아니다.
            TokenTree::Punct(quote) if quote.as_char() == '\'' => at + 2,
            TokenTree::Punct(_) if is_separator(tokens, at) => {
                let continues = at > 0 && matches!(&tokens[at - 1], TokenTree::Punct(one) if one.as_char() == '>');
                self.path(tokens, at + 2, CodePath { is_global: true, names: Vec::new() }, !continues)
            }
            TokenTree::Punct(dollar) if dollar.as_char() == '$' => match tokens.get(at + 1) {
                Some(TokenTree::Ident(name)) if name == "crate" => {
                    let start = CodePath { is_global: false, names: vec!["$crate".to_owned()] };
                    if is_separator(tokens, at + 2) { self.path(tokens, at + 4, start, true) } else { at + 2 }
                }
                // 매크로가 받는 것으로 시작하는 경로는 부르는 쪽에 적힌 것을 쓴다.
                Some(TokenTree::Ident(_)) if is_separator(tokens, at + 2) => {
                    self.path(tokens, at + 4, CodePath::default(), false)
                }
                Some(TokenTree::Ident(_)) => at + 2,
                _ => at + 1,
            },
            TokenTree::Punct(star) if star.as_char() == '*' && !before.names.is_empty() => {
                let piece = Piece::Path { path: before.clone(), is_open: false };
                self.found.push((piece, line_of(star.span())));
                at + 1
            }
            TokenTree::Punct(_) => at + 1,
            TokenTree::Ident(word) if word == "self" && !before.names.is_empty() => {
                let piece = Piece::Path { path: before.clone(), is_open: false };
                self.found.push((piece, line_of(word.span())));
                at + 1
            }
            // `a::{b as c}`의 `c`는 새로 붙이는 이름이다.
            TokenTree::Ident(word) if word == "as" && !before.names.is_empty() => at + 2,
            TokenTree::Ident(_) => {
                let after_dot = at > 0
                    && matches!(&tokens[at - 1], TokenTree::Punct(dot) if dot.as_char() == '.')
                    && !(at > 1 && matches!(&tokens[at - 2], TokenTree::Punct(dot) if dot.as_char() == '.'));
                self.path(tokens, at, before.clone(), !after_dot)
            }
        }
    }

    /// `at`부터 `::`로 이어지는 이름을 `path`에 이어 붙인다. `counts`가 아니면 읽고 지나가기만 한다.
    fn path(&mut self, tokens: &[TokenTree], mut at: usize, mut path: CodePath, counts: bool) -> usize {
        let start = at;
        let Some(line) = tokens.get(at).map(|one| line_of(one.span())) else { return at };
        let mut is_open = false;
        loop {
            match tokens.get(at) {
                Some(TokenTree::Ident(name)) if is_path_name(name, path.names.is_empty()) => {
                    path.names.push(name.unraw().to_string());
                    at += 1;
                }
                Some(TokenTree::Punct(dollar)) if dollar.as_char() == '$' => {
                    is_open = true;
                    at += 2;
                }
                Some(TokenTree::Group(group)) if at > start && group.delimiter() == Delimiter::Brace => {
                    if counts {
                        self.tokens(group.stream(), &path);
                    }
                    return at + 1;
                }
                Some(TokenTree::Punct(star)) if at > start && star.as_char() == '*' => {
                    at += 1;
                    break;
                }
                // 낱말이거나, `Vec::<T>`처럼 이름 뒤에 타입 인자가 온다.
                _ if at == start => return at + 1,
                _ => break,
            }
            if is_open || !is_separator(tokens, at) {
                break;
            }
            at += 2;
        }
        if !counts || path.names.is_empty() {
            return at;
        }
        let is_mark = |at: usize| matches!(tokens.get(at), Some(TokenTree::Punct(one)) if one.as_char() == '!');
        match tokens.get(at + 1) {
            Some(TokenTree::Group(received)) if is_mark(at) => {
                self.found.push((Piece::Call { path, is_open, received: received.stream() }, line));
                at + 2
            }
            _ => {
                self.add(tokens, start, at, path, is_open, line);
                at
            }
        }
    }

    /// `start`부터 `end` 앞까지 적힌 경로를, 앞뒤에 무엇이 오는지 보고 담는다.
    fn add(&mut self, tokens: &[TokenTree], start: usize, end: usize, path: CodePath, is_open: bool, line: NonZeroU32) {
        let is_single = !path.is_global && path.names.len() == 1;
        let is_defined = start > 0
            && matches!(&tokens[start - 1], TokenTree::Ident(word) if DEFINING_WORDS.iter().any(|one| word == one));
        // `이름: 값`의 이름은 필드나 인자의 이름이다.
        let is_label = matches!(tokens.get(end), Some(TokenTree::Punct(one)) if one.as_char() == ':')
            && !is_separator(tokens, end);
        let piece = match path.names.first() {
            Some(name) if is_single && (is_defined || is_label) => Piece::Word(name.clone()),
            Some(name) if is_single && matches!(name.as_str(), "crate" | "self" | "super" | "Self" | "$crate") => {
                return;
            }
            _ => Piece::Path { path, is_open },
        };
        self.found.push((piece, line));
    }
}

/// `at`에 `::`가 있는지.
fn is_separator(tokens: &[TokenTree], at: usize) -> bool {
    let is_colon = |at: usize| matches!(tokens.get(at), Some(TokenTree::Punct(one)) if one.as_char() == ':');
    is_colon(at) && is_colon(at + 1)
}

/// `pub(in a::b)`처럼 접근 범위를 적은 괄호인지.
fn is_visibility(tokens: &[TokenTree], at: usize, group: &Group) -> bool {
    let after_pub = at > 0 && matches!(&tokens[at - 1], TokenTree::Ident(word) if word == "pub");
    let first = group.stream().into_iter().next();
    after_pub
        && group.delimiter() == Delimiter::Parenthesis
        && matches!(first, Some(TokenTree::Ident(word)) if ["crate", "self", "super", "in"].iter().any(|one| word == one))
}

/// 경로를 이루는 이름인지. 언어가 정한 낱말 가운데서는 경로의 앞에 적는 것만 해당한다.
fn is_path_name(name: &Ident, is_first: bool) -> bool {
    let is_keyword = syn::parse2::<Ident>(TokenTree::Ident(name.clone()).into()).is_err();
    !is_keyword || is_first && ["crate", "self", "Self"].iter().any(|one| name == one) || name == "super"
}

/// 서식 문자열 `text`가 이름으로 끼워 넣는 변수(예: `{name}`, `{:width$}`). 모양은 `std::fmt` 문서의 'Syntax'에 있다.
pub(super) fn captured_names(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        if let Some(escaped) = rest.strip_prefix('{') {
            rest = escaped;
            continue;
        }
        let Some(close) = rest.find('}') else { break };
        let (name, format) = rest[..close].split_once(':').unwrap_or((&rest[..close], ""));
        names.push(name.trim());
        let parts: Vec<&str> = format.split('$').collect();
        let sizes = parts.iter().take(parts.len().saturating_sub(1));
        names.extend(sizes.filter_map(|part| part.rsplit(|one: char| !one.is_alphanumeric() && one != '_').next()));
        rest = &rest[close + 1..];
    }
    names.retain(|name| syn::parse_str::<Ident>(name).is_ok());
    names.into_iter().map(ToOwned::to_owned).collect()
}
