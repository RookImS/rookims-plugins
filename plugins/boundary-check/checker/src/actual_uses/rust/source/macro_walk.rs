//! 매크로를 부르거나 정의하는 곳에서, 매크로가 받거나 만드는 글자에 적힌 것을 읽는다.

use std::num::NonZeroU32;

use proc_macro2::{Delimiter, Punct, Spacing, TokenStream, TokenTree};
use syn::ext::IdentExt as _;
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;
use syn::visit::Visit as _;
use syn::{Block, Expr, Item, Macro, Token};

use crate::actual_uses::rust::source::code_walk::{CodeWalk, code_path};
use crate::actual_uses::rust::source::file_code::{Certainty, CodePath, Expected, Inclusion};
use crate::actual_uses::rust::source::file_loads::{loaded_by_caller, loaded_file, program};
use crate::actual_uses::rust::source::macro_tokens::{Piece, captured_names, line_of, pieces, words};

/// 불러온 파일을 글이나 바이트가 아니라 코드로 넣는 매크로.
const INCLUDING_MACRO: &str = "include";

impl CodeWalk<'_> {
    /// 매크로를 부른다.
    pub(super) fn macro_call(&mut self, call: &Macro) {
        let line = line_of(call.path.span());
        self.mention(code_path(&call.path), Expected::Macro, line);
        if !self.known_macro(&last_name(&call.path), &call.tokens, line, false) {
            self.arguments(call.tokens.clone());
        }
    }

    /// 받는 것의 뜻이 정해져 있는 매크로 `name`이면, `received`를 그 뜻대로 읽고 참을 돌려준다. `defines`는 정의가 올 자리에서
    /// 불렀는지다.
    pub(super) fn known_macro(&mut self, name: &str, received: &TokenStream, line: NonZeroU32, defines: bool) -> bool {
        if self.language.loads_file(name) {
            let is_in_macro_body = self.certainty == Certainty::MacroBody;
            let file = if is_in_macro_body { loaded_by_caller(received) } else { loaded_file(received) };
            self.load(file.clone(), line);
            // `include!`로 넣은 코드는 넣은 자리에서 보이는 이름을 쓴다.
            if name == INCLUDING_MACRO {
                let order = self.next_order();
                self.scope().included.push(Inclusion { file, order, defines });
            }
        } else if self.language.reads_environment(name)
            && let Some(program) = program(received)
        {
            self.load(program, line);
        } else if !self.language.quotes_code(name) {
            return false;
        }
        self.written_states(received.clone());
        true
    }

    /// 불러올 파일의 경로나 다른 곳에 놓일 코드처럼, 적힌 이름을 이 자리에서 쓰지 않는 글자. 그래도 상태의 이름이 있으면 이 파일에
    /// 나온 것이다.
    fn written_states(&mut self, tokens: TokenStream) {
        for (piece, line) in pieces(tokens) {
            match piece {
                Piece::Word(word) => self.state_name(&word, line),
                Piece::Text(text) => self.text(&text, line),
                Piece::Bytes(bytes) => self.bytes(&bytes, line),
                Piece::Path { path, .. } => self.path_states(&path, line),
                Piece::Call { path, received, .. } => {
                    self.path_states(&path, line);
                    self.written_states(received);
                }
            }
        }
    }

    /// 문장 자리에서 부른 매크로. 받은 이름으로 그 뒤에서 쓸 변수나 함수를 정의할 수 있다.
    pub(super) fn statement_macro(&mut self, call: &Macro) {
        if items_in(&call.tokens).unwrap_or_default().is_empty() {
            self.scope().macro_words.extend(words(call.tokens.clone()));
            self.macro_call(call);
        } else {
            self.item_macro(call);
        }
    }

    /// 문장 자리에서 부른 매크로가 이름을 정의할 수 있는지. 표준 매크로 가운데서는 정의를 받는 것만 그렇다.
    pub(super) fn may_define(&self, call: &Macro) -> bool {
        !self.is_given_macro(call) || !items_in(&call.tokens).unwrap_or_default().is_empty()
    }

    fn is_given_macro(&self, call: &Macro) -> bool {
        call.path.get_ident().is_some_and(|name| self.language.is_given(&name.to_string()))
    }

    /// 정의가 올 자리에서 부른 매크로. 받은 것에 정의가 적혀 있으면 이 범위의 정의로 본다(예: `cfg_if!`, `thread_local!`).
    pub(super) fn item_macro(&mut self, call: &Macro) {
        let line = line_of(call.path.span());
        let name = last_name(&call.path);
        self.mention(code_path(&call.path), Expected::Macro, line);
        if !self.known_macro(&name, &call.tokens, line, true) {
            self.unread_items(call.tokens.clone());
            // 표준 매크로는 받은 정의를 둘 뿐이다. 다른 매크로는 받은 것과 상관없는 이름도 만들 수 있다.
            let is_given = self.is_given_macro(call);
            self.scope().calls_unknown_macro |= !is_given;
        }
    }

    /// 매크로가 받은 것에서 정의를 읽는다.
    fn unread_items(&mut self, tokens: TokenStream) {
        let defined = self.scope().definitions.len();
        let mut items = Vec::new();
        let mut rest = TokenStream::new();
        if let Some(received) = items_in(&tokens) {
            items = received;
        } else {
            for token in tokens {
                let inside = match &token {
                    TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => items_in(&group.stream()),
                    _ => None,
                };
                match inside {
                    Some(inside) => items.extend(inside),
                    None => rest.extend([token]),
                }
            }
        }
        let outside = std::mem::replace(&mut self.is_in_macro_input, true);
        for item in &items {
            self.item(item);
        }
        self.is_in_macro_input = outside;
        self.note_macro_input(defined);
        self.unread_item(rest);
    }

    /// 아직 `syn`이 모르는 모양의 정의. 어느 것이 정의하는 이름인지 모르므로, 매크로가 받은 글자처럼 본다.
    pub(super) fn unread_item(&mut self, tokens: TokenStream) {
        self.scope().macro_words.extend(words(tokens.clone()));
        self.tokens(tokens);
    }

    /// `macro_rules!`가 만드는 글자. `(받는 모양) => {만드는 글자};`가 이어진다.
    pub(super) fn transcribers(&mut self, rules: TokenStream) {
        let groups = rules.into_iter().filter_map(|token| match token {
            TokenTree::Group(group) => Some(group),
            _ => None,
        });
        self.with_certainty(Certainty::MacroBody, |walk| {
            for made in groups.skip(1).step_by(2) {
                walk.tokens(made.stream());
            }
        });
    }

    /// 매크로가 받은 것. 식의 목록이나 문장으로 읽히면 그렇게 훑고, 아니면 글자에서 경로를 찾는다.
    pub(super) fn arguments(&mut self, tokens: TokenStream) {
        self.with_certainty(Certainty::Tokens, |walk| {
            let list = Punctuated::<Expr, Token![,]>::parse_terminated;
            if let Ok(arguments) = list.parse2(tokens.clone()) {
                arguments.iter().for_each(|argument| walk.visit_expr(argument));
            } else if let Ok(statements) = Block::parse_within.parse2(tokens.clone()) {
                walk.statements(&statements);
            } else {
                walk.mixed_arguments(tokens);
            }
        });
    }

    /// 매크로가 정한 모양 안에 문장이 섞인 것(예: `select!`의 갈래). 문장으로 읽히는 중괄호는 블록으로 훑는다.
    fn mixed_arguments(&mut self, tokens: TokenStream) {
        let mut rest = TokenStream::new();
        for token in tokens {
            let block = match &token {
                TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                    Block::parse_within.parse2(group.stream()).ok()
                }
                _ => None,
            };
            match block {
                Some(statements) => self.statements(&statements),
                None => rest.extend([token]),
            }
        }
        self.tokens(rest);
    }

    /// 구문으로 읽히지 않는 글자에서 경로와 문자열을 찾는다.
    pub(super) fn tokens(&mut self, tokens: TokenStream) {
        for (piece, line) in pieces(tokens) {
            match piece {
                Piece::Word(word) => self.state_name(&word, line),
                Piece::Text(text) => self.literal(&text, line),
                Piece::Bytes(bytes) => self.bytes(&bytes, line),
                Piece::Path { path, is_open } => self.token_path(path, Expected::Anywhere, is_open, line),
                Piece::Call { path, is_open, received } => {
                    let name = path.names.last().cloned().unwrap_or_default();
                    self.token_path(path, Expected::Macro, is_open, line);
                    if !self.known_macro(&name, &received, line, false) {
                        self.tokens(received);
                    }
                }
            }
        }
    }

    fn token_path(&mut self, path: CodePath, expected: Expected, is_open: bool, line: NonZeroU32) {
        let certainty = if is_open { Certainty::Open } else { Certainty::Tokens };
        self.with_certainty(certainty, |walk| walk.mention(path, expected, line));
    }

    /// 문자열. 매크로가 받은 것이면 서식 문자열일 수 있으므로, 끼워 넣는 변수의 이름도 본다.
    pub(super) fn literal(&mut self, text: &str, line: NonZeroU32) {
        self.text(text, line);
        if self.certainty >= Certainty::Tokens {
            for name in captured_names(text) {
                let path = CodePath { is_global: false, names: vec![name] };
                self.with_certainty(Certainty::Tokens, |walk| walk.mention(path, Expected::Value, line));
            }
        }
    }
}

/// `tokens`가 정의로만 이루어져 있으면 그 정의들. 매크로에 넘길 때는 마지막 `;`을 적지 않아도 된다.
fn items_in(tokens: &TokenStream) -> Option<Vec<Item>> {
    let ended = [tokens.clone(), TokenTree::from(Punct::new(';', Spacing::Alone)).into()].into_iter().collect();
    let read = syn::parse2::<syn::File>(tokens.clone()).or_else(|_| syn::parse2::<syn::File>(ended));
    read.ok().map(|file| file.items)
}

/// 경로의 마지막 이름.
pub(super) fn last_name(path: &syn::Path) -> String {
    path.segments.last().map_or_else(String::new, |one| one.ident.unraw().to_string())
}
