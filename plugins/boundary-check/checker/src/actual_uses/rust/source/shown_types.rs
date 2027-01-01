//! 함수의 형태나 필드에 드러나는 타입과 `trait`을 모은다. 무엇이 드러나는지는 컴파일러의 린트 `private_interfaces`와
//! `private_bounds`가 인터페이스로 보는 것을 따른다. 제약(`T: Trait`)과 상위 `trait`도 해당한다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use proc_macro2::TokenStream;
use syn::ext::IdentExt as _;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Expr, FnArg, GenericParam, Generics, Ident, Macro, Signature, TraitBound, Type, TypeParamBound, TypePath};

use crate::actual_uses::rust::source::attributes::is_undocumented;
use crate::actual_uses::rust::source::code_walk::{CodeWalk, code_path};
use crate::actual_uses::rust::source::file_code::{CodePath, Exposer, ShownPlace, ShownType, Visibility};
use crate::actual_uses::rust::source::macro_tokens::{Piece, line_of, pieces};

impl CodeWalk<'_> {
    /// 지금 범위에 정의한 `name`. 드러내는 타입은 비워 둔다.
    pub(super) fn exposer(&self, name: &Ident, visible: &syn::Visibility) -> Exposer {
        Exposer {
            scope: self.scope,
            name: name.unraw().to_string(),
            visibilities: vec![visibility(visible)],
            owner: None,
            implemented: None,
            types: BTreeSet::new(),
            is_test_only: self.is_test_only,
        }
    }

    /// `exposer`가 드러내는 타입을 `read`로 모아 담는다. 문서에서 숨긴 것은 공개한 것이 아니므로 담지 않는다.
    pub(super) fn expose(&mut self, exposer: Exposer, generics: &Generics, read: impl FnOnce(&mut ShownTypes)) {
        if self.is_undocumented {
            return;
        }
        let mut shown = ShownTypes::new(&self.generics, generics);
        read(&mut shown);
        if !shown.found.is_empty() {
            self.code.exposers.push(Exposer { types: shown.found, ..exposer });
        }
    }

    pub(super) fn expose_fields<'a>(
        &mut self,
        name: &Ident,
        visible: &syn::Visibility,
        generics: &Generics,
        fields: impl Iterator<Item = &'a syn::Field>,
    ) {
        self.expose(self.exposer(name, visible), generics, |shown| shown.visit_generics(generics));
        for field in fields.filter(|field| !is_undocumented(&field.attrs)) {
            let mut exposer = self.exposer(name, visible);
            exposer.visibilities.push(visibility(&field.vis));
            self.expose(exposer, generics, |shown| shown.visit_type(&field.ty));
        }
    }
}

/// 적힌 접근 범위.
pub(super) fn visibility(written: &syn::Visibility) -> Visibility {
    match written {
        syn::Visibility::Public(_) => Visibility::Public,
        syn::Visibility::Restricted(restricted) => Visibility::Within(code_path(&restricted.path)),
        syn::Visibility::Inherited => Visibility::Inherited,
    }
}

pub(super) struct ShownTypes<'a> {
    /// 바깥에서 받은 타입 인자의 이름.
    outside: &'a [BTreeSet<String>],
    /// 함수나 타입이 스스로 받는 타입 인자의 이름.
    own: BTreeSet<String>,
    pub(super) found: BTreeSet<(NonZeroU32, ShownType)>,
}

impl<'a> ShownTypes<'a> {
    pub(super) fn new(outside: &'a [BTreeSet<String>], generics: &Generics) -> Self {
        Self { outside, own: generic_names(generics), found: BTreeSet::new() }
    }

    pub(super) fn signature(&mut self, signature: &Signature) {
        self.own.extend(generic_names(&signature.generics));
        self.visit_generics(&signature.generics);
        for input in &signature.inputs {
            match input {
                FnArg::Typed(argument) => self.visit_type(&argument.ty),
                FnArg::Receiver(receiver) => self.visit_receiver(receiver),
            }
        }
        self.visit_return_type(&signature.output);
    }

    fn path(&mut self, path: &syn::Path, place: ShownPlace) {
        self.add(code_path(path), place, line_of(path.span()));
        visit::visit_path(self, path);
    }

    fn add(&mut self, path: CodePath, place: ShownPlace, line: NonZeroU32) {
        let first = path.names.first().map_or("", String::as_str);
        let is_generic = !path.is_global
            && (first == "Self" || self.own.contains(first) || self.outside.iter().any(|names| names.contains(first)));
        if !is_generic {
            self.found.insert((line, ShownType { path, place }));
        }
    }

    /// `syn`이 모양을 모르는 구문이나 매크로가 받은 것에서는 글자에서 경로를 찾는다.
    fn unread(&mut self, tokens: TokenStream) {
        for (piece, line) in pieces(tokens) {
            match piece {
                Piece::Path { path, .. } => self.add(path, ShownPlace::Bound, line),
                Piece::Call { path, received, .. } => self.made(path, received, line),
                Piece::Word(_) | Piece::Text(_) | Piece::Bytes(_) => {}
            }
        }
    }

    /// 매크로가 만드는 타입. 매크로와, 매크로가 받은 타입을 담는다.
    fn made(&mut self, path: CodePath, received: TokenStream, line: NonZeroU32) {
        self.add(path, ShownPlace::Macro, line);
        self.unread(received);
    }
}

/// 타입 인자와 상수 인자의 이름.
pub(super) fn generic_names(generics: &Generics) -> BTreeSet<String> {
    let name = |one: &GenericParam| match one {
        GenericParam::Type(one) => Some(one.ident.unraw().to_string()),
        GenericParam::Const(one) => Some(one.ident.unraw().to_string()),
        GenericParam::Lifetime(_) => None,
    };
    generics.params.iter().filter_map(name).collect()
}

impl<'ast> Visit<'ast> for ShownTypes<'_> {
    fn visit_type_path(&mut self, written: &'ast TypePath) {
        written.qself.iter().for_each(|one| self.visit_qself(one));
        self.path(&written.path, ShownPlace::Type);
    }

    fn visit_trait_bound(&mut self, bound: &'ast TraitBound) {
        self.path(&bound.path, ShownPlace::Bound);
    }

    fn visit_type_trait_object(&mut self, object: &'ast syn::TypeTraitObject) {
        for bound in &object.bounds {
            match bound {
                TypeParamBound::Trait(bound) => self.path(&bound.path, ShownPlace::Type),
                other => self.visit_type_param_bound(other),
            }
        }
    }

    fn visit_type(&mut self, written: &'ast Type) {
        if let Type::Verbatim(tokens) = written {
            self.unread(tokens.clone());
        }
        visit::visit_type(self, written);
    }

    fn visit_type_param_bound(&mut self, written: &'ast TypeParamBound) {
        if let TypeParamBound::Verbatim(tokens) = written {
            self.unread(tokens.clone());
        }
        visit::visit_type_param_bound(self, written);
    }

    /// 배열의 길이처럼 타입 안에 적은 식은 타입이 아니다.
    fn visit_expr(&mut self, _: &'ast Expr) {}

    fn visit_macro(&mut self, call: &'ast Macro) {
        self.made(code_path(&call.path), call.tokens.clone(), line_of(call.path.span()));
    }

    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
}
