//! 속성에서, 정의가 언제 컴파일되고 이름이 어디까지 보이는지 읽는다. 언어가 주는 속성의 모양은 Rust Reference의 'Attributes'를
//! 따른다.

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::{Attribute, Expr, Lit, Meta, Token};

/// 속성 하나.
pub(super) struct ReadAttribute {
    pub(super) meta: Meta,
    /// `cfg_attr`로 조건을 붙였는지.
    is_conditional: bool,
}

/// 정의에 붙은 속성에서 알 수 있는 것.
#[derive(Default)]
#[expect(clippy::struct_excessive_bools, reason = "저마다 다른 속성이 정하는, 서로 상관없는 값이다")]
pub(super) struct ItemAttributes {
    pub(super) is_conditional: bool,
    pub(super) is_test_only: bool,
    pub(super) is_undocumented: bool,
    /// `#[macro_use]`.
    pub(super) leaks_macros: bool,
    /// `#[macro_export]`.
    pub(super) is_exported_macro: bool,
    /// `#[proc_macro]`나 `#[proc_macro_attribute]`를 붙여 매크로가 된 함수인지.
    pub(super) is_macro_function: bool,
    /// `#[proc_macro_derive(이름)]`으로 만든 매크로의 이름.
    pub(super) derive_macro: Option<String>,
    /// `#[path]`로 적은 경로와, 조건을 붙였는지.
    pub(super) paths: Vec<(String, bool)>,
    /// 다른 언어에서 부를 이름. `#[no_mangle]`이면 정의한 이름 그대로다.
    pub(super) symbol: Option<Symbol>,
}

pub(super) enum Symbol {
    AsDefined,
    Named(String),
}

/// 적힌 속성을 읽는다. `cfg_attr`와 `unsafe`는 풀어서 그 안의 속성을 담는다.
pub(super) fn read<'a>(attributes: impl IntoIterator<Item = &'a Attribute>) -> Vec<ReadAttribute> {
    let mut found = Vec::new();
    for attribute in attributes {
        unwrap(attribute.meta.clone(), false, &mut found);
    }
    found
}

fn unwrap(meta: Meta, is_conditional: bool, found: &mut Vec<ReadAttribute>) {
    let Meta::List(list) = &meta else {
        found.push(ReadAttribute { meta, is_conditional });
        return;
    };
    let is_condition = list.path.is_ident("cfg_attr");
    if !is_condition && !list.path.is_ident("unsafe") {
        found.push(ReadAttribute { meta, is_conditional });
        return;
    }
    // `cfg_attr`의 첫 인자는 속성이 아니라 조건이다.
    let inside = split_commas(list.tokens.clone()).into_iter().skip(usize::from(is_condition));
    for one in inside.filter_map(|tokens| syn::parse2::<Meta>(tokens).ok()) {
        unwrap(one, is_conditional || is_condition, found);
    }
}

/// `attributes`가 붙은 정의에 대해 알 수 있는 것.
pub(super) fn of_item(attributes: &[ReadAttribute]) -> ItemAttributes {
    let mut item = ItemAttributes::default();
    for attribute in attributes {
        let meta = &attribute.meta;
        let Some(name) = meta.path().segments.last().map(|one| one.ident.to_string()) else { continue };
        // `#[tokio::test]`처럼 다른 크레이트의 매크로가 만드는 테스트도 이름이 `test`로 끝난다.
        if name == "test" {
            item.is_test_only = true;
        }
        if meta.path().segments.len() > 1 {
            continue;
        }
        match (name.as_str(), meta) {
            ("cfg", Meta::List(list)) => {
                item.is_conditional = true;
                item.is_test_only |= needs_test(list.tokens.clone());
            }
            ("doc", Meta::List(list)) => {
                item.is_undocumented |= split_commas(list.tokens.clone()).iter().any(|one| one.to_string() == "hidden");
            }
            ("macro_use", _) => item.leaks_macros = true,
            ("macro_export", _) => item.is_exported_macro = true,
            ("proc_macro" | "proc_macro_attribute", _) => item.is_macro_function = true,
            ("proc_macro_derive", Meta::List(list)) => {
                item.derive_macro = split_commas(list.tokens.clone()).first().map(ToString::to_string);
            }
            ("path", Meta::NameValue(pair)) => {
                item.paths.extend(text_of(&pair.value).map(|path| (path, attribute.is_conditional)));
            }
            // 둘을 함께 붙이면 이름을 적은 쪽을 따른다.
            ("no_mangle", _) if item.symbol.is_none() => item.symbol = Some(Symbol::AsDefined),
            ("export_name" | "link_name", Meta::NameValue(pair)) => {
                item.symbol = text_of(&pair.value).map(Symbol::Named);
            }
            _ => {}
        }
    }
    item
}

/// `attributes`에 `#[doc(hidden)]`이 있는지.
pub(super) fn is_undocumented(attributes: &[Attribute]) -> bool {
    of_item(&read(attributes)).is_undocumented
}

/// 테스트할 때만 참이 되는 조건인지. 조건의 모양은 Rust Reference의 'Conditional compilation'에 있다.
fn needs_test(predicate: TokenStream) -> bool {
    let mut tokens = predicate.into_iter();
    let Some(TokenTree::Ident(name)) = tokens.next() else { return false };
    match tokens.next() {
        None => name == "test",
        Some(TokenTree::Group(group)) if group.delimiter() == Delimiter::Parenthesis => {
            let mut inside = split_commas(group.stream()).into_iter().map(needs_test).peekable();
            match name.to_string().as_str() {
                "all" => inside.any(|one| one),
                "any" => inside.peek().is_some() && inside.all(|one| one),
                _ => false,
            }
        }
        Some(_) => false,
    }
}

/// 괄호 밖의 쉼표로 나눈 것.
pub(super) fn split_commas(tokens: TokenStream) -> Vec<TokenStream> {
    let mut parts: Vec<TokenStream> = vec![TokenStream::new()];
    for token in tokens {
        match (&token, parts.last_mut()) {
            (TokenTree::Punct(comma), _) if comma.as_char() == ',' => parts.push(TokenStream::new()),
            (_, Some(part)) => part.extend([token]),
            (_, None) => {}
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

/// 문자열로 적은 값.
pub(super) fn text_of(value: &Expr) -> Option<String> {
    match value {
        Expr::Lit(one) => match &one.lit {
            Lit::Str(text) => Some(text.value()),
            _ => None,
        },
        Expr::Group(group) => text_of(&group.expr),
        _ => None,
    }
}

/// `tokens`를 `이름 = 값`처럼 속성 안에 적는 모양의 목록으로 읽는다.
pub(super) fn nested(tokens: TokenStream) -> Option<Vec<Meta>> {
    let read = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(tokens).ok()?;
    Some(read.into_iter().collect())
}
