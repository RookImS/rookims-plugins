//! 속성에 적힌 매크로의 이름과, 그 매크로가 받는 것을 읽는다.

use std::num::NonZeroU32;

use proc_macro2::TokenStream;
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Expr, Meta, Token, Type};

use crate::actual_uses::rust::source::attributes::{ReadAttribute, nested, split_commas, text_of};
use crate::actual_uses::rust::source::code_walk::{CodeWalk, code_path};
use crate::actual_uses::rust::source::file_code::{Certainty, CodePath, DefinitionKind, Expected, LoadedFile};
use crate::actual_uses::rust::source::macro_tokens::{Piece, line_of, pieces};
use crate::actual_uses::rust::source::macro_walk::last_name;
use crate::actual_uses::rust::source::name_words::joined_words;

impl CodeWalk<'_> {
    /// 정의에 붙은 속성을 훑는다. 매크로가 이 정의를 받는지를 돌려준다.
    pub(super) fn attributes_of_item(&mut self, attributes: &[ReadAttribute]) -> bool {
        // `derive`나 이 정의를 받는 바깥의 매크로는, 이름 하나만 적은 속성을 도우미로 읽고 없앨 수 있다.
        let may_be_helper = self.is_in_macro_input
            || self.certainty != Certainty::Code
            || attributes.iter().any(|one| one.meta.path().is_ident("derive"));
        self.attributes(attributes, if may_be_helper { Certainty::Loose } else { Certainty::Tokens });
        self.may_generate(attributes)
    }

    /// 속성에 적힌 매크로의 이름과, 그 매크로가 받는 것을 훑는다. 언어가 주는 속성은 받는 것의 뜻이 정해져 있다. `alone`은 이름
    /// 하나만 적은 속성이 매크로인지 얼마나 확실한지다.
    pub(super) fn attributes(&mut self, attributes: &[ReadAttribute], alone: Certainty) {
        let mut is_after_macro = false;
        for ReadAttribute { meta, .. } in attributes {
            let path = code_path(meta.path());
            let line = line_of(meta.path().span());
            let name = path.names.first().map_or("", String::as_str);
            let is_given = path.names.len() == 1 && self.language.is_attribute(name);
            if self.language.is_tool(name) {
                continue;
            }
            match (name, meta) {
                ("derive", Meta::List(list)) if is_given => {
                    let derived = Punctuated::<syn::Path, Token![,]>::parse_terminated.parse2(list.tokens.clone());
                    for derived in derived.iter().flatten() {
                        self.mention(code_path(derived), Expected::Macro, line_of(derived.span()));
                    }
                }
                // 설명으로 넣거나 디버거에 넘길 파일을 불러올 수 있다.
                ("doc", Meta::NameValue(pair)) if matches!(pair.value, Expr::Macro(_)) => self.visit_expr(&pair.value),
                ("debugger_visualizer", Meta::List(list)) => {
                    for one in nested(list.tokens.clone()).unwrap_or_default() {
                        if let Meta::NameValue(pair) = &one
                            && let Some(file) = text_of(&pair.value)
                        {
                            self.load(LoadedFile::Beside(file), line);
                        }
                    }
                }
                _ if is_given => {}
                _ => {
                    // 앞에 다른 매크로가 있으면, 그 매크로가 읽고 없애는 속성일 수 있다.
                    let certainty = match path.names.len() {
                        _ if is_after_macro => Certainty::Loose,
                        1 => alone,
                        _ => Certainty::Code,
                    };
                    self.with_certainty(certainty, |walk| walk.mention(path, Expected::Macro, line));
                    self.attribute_arguments(meta);
                    is_after_macro = true;
                }
            }
        }
    }

    /// 매크로인 속성이 받는 것. 문자열로 적은 경로(예: `with = "crate::a::b"`)도 코드가 될 수 있다.
    fn attribute_arguments(&mut self, meta: &Meta) {
        match meta {
            Meta::Path(_) => {}
            Meta::List(list) => self.attribute_tokens(list.tokens.clone()),
            Meta::NameValue(pair) => match text_of(&pair.value) {
                Some(text) => self.attribute_text(&text, line_of(pair.value.span())),
                None => self.with_certainty(Certainty::Tokens, |walk| walk.visit_expr(&pair.value)),
            },
        }
    }

    fn attribute_tokens(&mut self, tokens: TokenStream) {
        for (piece, line) in pieces(tokens) {
            match piece {
                Piece::Word(word) => self.state_name(&word, line),
                Piece::Text(text) => self.attribute_text(&text, line),
                Piece::Bytes(bytes) => self.bytes(&bytes, line),
                Piece::Path { path, .. } => {
                    self.with_certainty(Certainty::Loose, |walk| walk.mention(path, Expected::Anywhere, line));
                }
                Piece::Call { path, received, .. } => {
                    let name = path.names.last().cloned().unwrap_or_default();
                    self.with_certainty(Certainty::Loose, |walk| walk.mention(path, Expected::Macro, line));
                    if !self.known_macro(&name, &received, line, false) {
                        self.attribute_tokens(received);
                    }
                }
            }
        }
    }

    fn attribute_text(&mut self, text: &str, line: NonZeroU32) {
        self.text(text, line);
        if let Ok(written) = syn::parse_str::<Type>(text) {
            self.with_certainty(Certainty::Loose, |walk| walk.written_type(&written, line));
        } else if let Ok(tokens) = syn::parse_str::<TokenStream>(text) {
            self.with_certainty(Certainty::Loose, |walk| walk.written_tokens(tokens, line));
        }
    }

    /// 제약(예: `bound = "T: crate::a::B"`)이나 식일 수도 있고 보통 글일 수도 있는 문자열. 낱말 하나는 보통 글과 구분할 수 없으므로,
    /// `::`로 이은 경로만 찾는다.
    fn written_tokens(&mut self, tokens: TokenStream, line: NonZeroU32) {
        for (piece, _) in pieces(tokens) {
            let (path, expected, received) = match piece {
                Piece::Path { path, .. } => (path, Expected::Anywhere, TokenStream::new()),
                Piece::Call { path, received, .. } => (path, Expected::Macro, received),
                Piece::Word(_) | Piece::Text(_) | Piece::Bytes(_) => continue,
            };
            if path.names.len() > 1 {
                self.mention(path, expected, line);
            }
            self.written_tokens(received, line);
        }
    }

    /// 문자열로 적은 타입이나 함수의 경로. 문자열 안의 줄은 쓸모가 없으므로 문자열이 있는 줄을 적는다.
    fn written_type(&mut self, written: &Type, line: NonZeroU32) {
        struct Paths(Vec<CodePath>);
        impl<'ast> Visit<'ast> for Paths {
            fn visit_path(&mut self, path: &'ast syn::Path) {
                self.0.push(code_path(path));
                visit::visit_path(self, path);
            }
        }
        let mut paths = Paths(Vec::new());
        paths.visit_type(written);
        for path in paths.0 {
            self.mention(path, Expected::Anywhere, line);
        }
    }

    /// 붙인 매크로가 정의를 더할 수 있는지. 언어가 주는 속성과 `derive`는 새 이름을 만들지 않는다.
    pub(super) fn may_generate(&self, read: &[ReadAttribute]) -> bool {
        read.iter().any(|one| {
            let name = last_name(one.meta.path());
            match &one.meta {
                Meta::List(list) if name == "derive" => {
                    let last = |tokens: TokenStream| tokens.into_iter().last().map(|one| one.to_string());
                    let derived = split_commas(list.tokens.clone()).into_iter().filter_map(last);
                    derived.into_iter().any(|name| !self.language.is_given(&name))
                }
                _ => !self.language.is_attribute(&name),
            }
        })
    }

    /// 이 범위의 `defined`번째부터 있는 정의를 매크로가 받았다고 적는다. 모듈을 받았으면 그 안에 무엇이든 더할 수 있다.
    pub(super) fn note_macro_input(&mut self, defined: usize) {
        let scope = &mut self.code.scopes[self.scope];
        let received = &scope.definitions[defined.min(scope.definitions.len())..];
        let modules: Vec<usize> = received
            .iter()
            .filter_map(|one| match one.kind {
                DefinitionKind::Module { scope, .. } => Some(scope),
                _ => None,
            })
            .collect();
        scope.macro_inputs.extend(received.iter().map(|one| joined_words(&one.name)));
        for module in modules {
            self.code.scopes[module].calls_unknown_macro = true;
        }
    }
}
