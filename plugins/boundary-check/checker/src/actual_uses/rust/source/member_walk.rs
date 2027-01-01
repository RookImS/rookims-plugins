//! `impl`, `trait`, `extern` 블록에 적은 정의를 읽는다.

use std::collections::BTreeMap;

use syn::ext::IdentExt as _;
use syn::visit::Visit as _;
use syn::{ForeignItem, Generics, Ident, ImplItem, ItemForeignMod, ItemImpl, ItemTrait, TraitItem};

use crate::actual_uses::rust::source::attributes::{self, ItemAttributes, Symbol, of_item};
use crate::actual_uses::rust::source::code_walk::{CodeWalk, code_path, named_type};
use crate::actual_uses::rust::source::file_code::{
    CodePath, DefinitionKind, Expected, Exposer, Implementation, Space, keep_first,
};
use crate::actual_uses::rust::source::macro_tokens::line_of;

impl CodeWalk<'_> {
    pub(super) fn implementation(&mut self, one: &ItemImpl) {
        self.with_generics(&one.generics, |walk| {
            let implemented = one.trait_.as_ref().map(|(path, _)| path);
            if let Some(path) = implemented {
                walk.path(None, path, Expected::Type);
            }
            walk.visit_type(&one.self_ty);
            // `impl<T> 이름 for T`의 `T`는 타입의 이름이 아니다.
            let is_generic = |path: &CodePath| walk.generics.iter().any(|names| names.contains(&path.names[0]));
            let owner = named_type(&one.self_ty).filter(|path| !is_generic(path));
            walk.self_type.clone_from(&owner);
            let mut members = BTreeMap::new();
            for item in &one.items {
                let (attributes, name) = match item {
                    ImplItem::Fn(item) => (&item.attrs[..], Some(&item.sig.ident)),
                    ImplItem::Const(item) => (&item.attrs[..], Some(&item.ident)),
                    ImplItem::Type(item) => (&item.attrs[..], Some(&item.ident)),
                    ImplItem::Macro(item) => (&item.attrs[..], None),
                    _ => (&[][..], None),
                };
                walk.member(attributes, |walk, about| {
                    if let Some(name) = name {
                        *members.entry(name.unraw().to_string()).or_insert(true) &= walk.is_test_only;
                    }
                    walk.impl_member(item, implemented, about);
                });
            }
            let Some(owner) = owner else { return };
            let (scope, is_own) = (walk.scope, implemented.is_none());
            if is_own {
                let name = owner.names.last().cloned().unwrap_or_default();
                let is_test_only = walk.is_test_only;
                let exposer = Exposer { scope, name, owner: Some(owner.clone()), is_test_only, ..Exposer::default() };
                walk.expose(exposer, &Generics::default(), |shown| shown.visit_generics(&one.generics));
            }
            walk.code.implementations.push(Implementation { scope, owner, is_own, members });
        });
    }

    fn impl_member(&mut self, item: &ImplItem, implemented: Option<&syn::Path>, about: &ItemAttributes) {
        let none = Generics::default();
        let is_own = implemented.is_none();
        let owner = self.self_type.clone();
        match item {
            ImplItem::Fn(one) => {
                // 다른 `trait`의 함수는 그 `trait`이 정한 모양이다.
                if is_own {
                    let exposer = self.member_exposer(owner, &one.sig.ident, &one.vis);
                    self.expose(exposer, &none, |shown| shown.signature(&one.sig));
                }
                self.offer(&one.sig.ident, about);
                self.function(&one.sig, Some(&one.block));
            }
            ImplItem::Const(one) => {
                if is_own {
                    let exposer = self.member_exposer(owner, &one.ident, &one.vis);
                    self.expose(exposer, &none, |shown| shown.visit_type(&one.ty));
                }
                self.visit_type(&one.ty);
                self.visit_expr(&one.expr);
            }
            ImplItem::Type(one) => {
                let mut exposer = self.member_exposer(owner, &one.ident, &one.vis);
                if let Some(implemented) = implemented {
                    exposer.visibilities.clear();
                    exposer.implemented = Some(code_path(implemented));
                }
                self.expose(exposer, &one.generics, |shown| shown.visit_type(&one.ty));
                self.with_generics(&one.generics, |walk| walk.visit_type(&one.ty));
            }
            ImplItem::Macro(one) => self.macro_call(&one.mac),
            ImplItem::Verbatim(tokens) => self.arguments(tokens.clone()),
            _ => {}
        }
    }

    pub(super) fn trait_item(&mut self, one: &ItemTrait, about: &ItemAttributes) {
        let functions = one.items.iter().filter_map(|item| match item {
            TraitItem::Fn(item) => Some(item.sig.ident.unraw().to_string()),
            _ => None,
        });
        let kind = DefinitionKind::Trait { functions: functions.collect() };
        self.define(&one.ident, Space::Type.into(), &one.vis, about, kind);
        self.expose(self.exposer(&one.ident, &one.vis), &one.generics, |shown| {
            shown.visit_generics(&one.generics);
            one.supertraits.iter().for_each(|bound| shown.visit_type_param_bound(bound));
        });
        self.with_generics(&one.generics, |walk| {
            one.supertraits.iter().for_each(|bound| walk.visit_type_param_bound(bound));
            for item in &one.items {
                let attributes = match item {
                    TraitItem::Fn(item) => &item.attrs[..],
                    TraitItem::Const(item) => &item.attrs[..],
                    TraitItem::Type(item) => &item.attrs[..],
                    TraitItem::Macro(item) => &item.attrs[..],
                    _ => &[],
                };
                walk.member(attributes, |walk, _| walk.trait_member(item, one));
            }
        });
    }

    fn trait_member(&mut self, item: &TraitItem, owner: &ItemTrait) {
        let none = Generics::default();
        let path = CodePath { is_global: false, names: vec![owner.ident.unraw().to_string()] };
        match item {
            TraitItem::Fn(one) => {
                let exposer = self.member_exposer(Some(path), &one.sig.ident, &owner.vis);
                self.expose(exposer, &none, |shown| shown.signature(&one.sig));
                self.function(&one.sig, one.default.as_ref());
            }
            TraitItem::Const(one) => {
                let exposer = self.member_exposer(Some(path), &one.ident, &owner.vis);
                self.expose(exposer, &none, |shown| shown.visit_type(&one.ty));
                self.visit_type(&one.ty);
                one.default.iter().for_each(|(_, value)| self.visit_expr(value));
            }
            TraitItem::Type(one) => {
                let exposer = self.member_exposer(Some(path), &one.ident, &owner.vis);
                self.expose(exposer, &one.generics, |shown| {
                    one.bounds.iter().for_each(|bound| shown.visit_type_param_bound(bound));
                });
                self.with_generics(&one.generics, |walk| {
                    one.bounds.iter().for_each(|bound| walk.visit_type_param_bound(bound));
                    one.default.iter().for_each(|(_, value)| walk.visit_type(value));
                });
            }
            TraitItem::Macro(one) => self.macro_call(&one.mac),
            TraitItem::Verbatim(tokens) => self.arguments(tokens.clone()),
            _ => {}
        }
    }

    /// 타입이나 `trait`인 `owner`에 적은 `name`. 드러내는 타입은 비워 둔다.
    fn member_exposer(&self, owner: Option<CodePath>, name: &Ident, visible: &syn::Visibility) -> Exposer {
        let mut exposer = self.exposer(name, visible);
        if let Some(owner) = owner.as_ref().and_then(|owner| owner.names.last()) {
            exposer.name = format!("{owner}::{}", exposer.name);
        }
        exposer.owner = owner;
        exposer
    }

    /// 다른 언어로 만든 함수나, 다른 크레이트가 정한 이름으로 내보낸 함수를 쓰려고 적은 블록.
    pub(super) fn foreign(&mut self, block: &ItemForeignMod) {
        for item in &block.items {
            let (attributes, name, visible, space) = match item {
                ForeignItem::Fn(one) => (&one.attrs, &one.sig.ident, &one.vis, Space::Value),
                ForeignItem::Static(one) => (&one.attrs, &one.ident, &one.vis, Space::Value),
                ForeignItem::Type(one) => (&one.attrs, &one.ident, &one.vis, Space::Type),
                ForeignItem::Macro(one) => {
                    self.item_macro(&one.mac);
                    continue;
                }
                ForeignItem::Verbatim(tokens) => {
                    self.unread_item(tokens.clone());
                    continue;
                }
                _ => continue,
            };
            let about = of_item(&attributes::read(attributes));
            self.define(name, space.into(), visible, &about, DefinitionKind::Other);
            if space == Space::Value {
                let own = name.unraw().to_string();
                let symbol = about.symbol.as_ref().map_or_else(|| own.clone(), |symbol| symbol_name(symbol, &own));
                let is_test_only = self.is_test_only || about.is_test_only;
                keep_first(&mut self.code.foreign_symbols, (symbol, is_test_only), line_of(name.span()));
            }
            let none = Generics::default();
            self.member(attributes, |walk, _| match item {
                ForeignItem::Fn(one) => {
                    walk.expose(walk.exposer(name, visible), &none, |shown| shown.signature(&one.sig));
                    walk.function(&one.sig, None);
                }
                ForeignItem::Static(one) => {
                    walk.expose(walk.exposer(name, visible), &none, |shown| shown.visit_type(&one.ty));
                    walk.visit_type(&one.ty);
                }
                _ => {}
            });
        }
    }

    /// `impl`이나 `trait` 안의 정의 하나를, 거기에 붙은 속성과 함께 훑는다.
    fn member(&mut self, attributes: &[syn::Attribute], inside: impl FnOnce(&mut Self, &ItemAttributes)) {
        let read = attributes::read(attributes);
        let about = of_item(&read);
        let outside = (self.is_test_only, self.is_undocumented, self.is_in_macro_input);
        self.is_test_only |= about.is_test_only;
        self.is_undocumented |= about.is_undocumented;
        let is_received = self.attributes_of_item(&read);
        self.is_in_macro_input |= is_received;
        inside(self, &about);
        (self.is_test_only, self.is_undocumented, self.is_in_macro_input) = outside;
    }

    /// 다른 언어에서도 부를 수 있게 한 `name`을 적는다. 함수와 정적 변수만 그렇게 할 수 있다.
    pub(super) fn offer(&mut self, name: &Ident, about: &ItemAttributes) {
        let Some(symbol) = &about.symbol else { return };
        let name = name.unraw().to_string();
        let owner = self.self_type.as_ref().and_then(|owner| owner.names.last());
        let shown = owner.map_or_else(|| name.clone(), |owner| format!("{owner}::{name}"));
        self.code.exported_symbols.insert(symbol_name(symbol, &name), shown);
    }
}

/// 다른 언어에서 부르는 이름. `defined`는 정의에 적은 이름이다.
fn symbol_name(symbol: &Symbol, defined: &str) -> String {
    match symbol {
        Symbol::AsDefined => defined.to_owned(),
        Symbol::Named(name) => name.clone(),
    }
}
