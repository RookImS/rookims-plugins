//! 정의와 `use`를 읽어, 범위마다 어떤 이름이 있는지 모은다.

use std::collections::BTreeSet;

use syn::ext::IdentExt as _;
use syn::spanned::Spanned as _;
use syn::visit::Visit as _;
use syn::{Block, Fields, Generics, Ident, Item, ItemExternCrate, ItemFn, ItemMod, Signature, UseTree};

use crate::actual_uses::rust::source::attributes::{self, ItemAttributes, is_undocumented, of_item};
use crate::actual_uses::rust::source::code_walk::{CodeWalk, named_type};
use crate::actual_uses::rust::source::file_code::{
    CodePath, Definition, DefinitionKind, FileModule, Import, ImportedNames, Space, Spaces, Visibility,
};
use crate::actual_uses::rust::source::macro_tokens::line_of;
use crate::actual_uses::rust::source::shown_types::{generic_names, visibility};

/// 정의에 붙은 속성.
fn attributes_of(item: &Item) -> &[syn::Attribute] {
    match item {
        Item::Const(one) => &one.attrs,
        Item::Enum(one) => &one.attrs,
        Item::ExternCrate(one) => &one.attrs,
        Item::Fn(one) => &one.attrs,
        Item::ForeignMod(one) => &one.attrs,
        Item::Impl(one) => &one.attrs,
        Item::Macro(one) => &one.attrs,
        Item::Mod(one) => &one.attrs,
        Item::Static(one) => &one.attrs,
        Item::Struct(one) => &one.attrs,
        Item::Trait(one) => &one.attrs,
        Item::TraitAlias(one) => &one.attrs,
        Item::Type(one) => &one.attrs,
        Item::Union(one) => &one.attrs,
        Item::Use(one) => &one.attrs,
        _ => &[],
    }
}

impl CodeWalk<'_> {
    /// 정의 하나. 함수 안에 적은 정의는 그 함수의 변수, 타입 인자, `Self`를 쓰지 못한다.
    pub(super) fn item(&mut self, item: &Item) {
        let read = attributes::read(attributes_of(item));
        let about = of_item(&read);
        let outside = (
            std::mem::take(&mut self.variables),
            std::mem::take(&mut self.generics),
            self.self_type.take(),
            (self.is_test_only, self.is_undocumented, self.is_in_macro_input),
        );
        self.is_test_only |= about.is_test_only;
        self.is_undocumented = about.is_undocumented;
        let is_received = self.attributes_of_item(&read);
        self.is_in_macro_input |= is_received;
        let defined = self.scope().definitions.len();
        self.read_item(item, &about);
        if is_received {
            self.scope().calls_unknown_macro = true;
            self.note_macro_input(defined);
        }
        (
            self.variables,
            self.generics,
            self.self_type,
            (self.is_test_only, self.is_undocumented, self.is_in_macro_input),
        ) = outside;
    }

    fn read_item(&mut self, item: &Item, about: &ItemAttributes) {
        let types = Spaces::from(Space::Type);
        match item {
            Item::Const(one) => {
                self.define(&one.ident, Space::Value.into(), &one.vis, about, DefinitionKind::Constant);
                self.expose(self.exposer(&one.ident, &one.vis), &one.generics, |shown| shown.visit_type(&one.ty));
                self.visit_type(&one.ty);
                self.visit_expr(&one.expr);
            }
            Item::Static(one) => {
                self.define(&one.ident, Space::Value.into(), &one.vis, about, DefinitionKind::Constant);
                self.offer(&one.ident, about);
                let none = Generics::default();
                self.expose(self.exposer(&one.ident, &one.vis), &none, |shown| shown.visit_type(&one.ty));
                self.visit_type(&one.ty);
                self.visit_expr(&one.expr);
            }
            Item::Enum(one) => {
                let variants = one.variants.iter().map(|one| one.ident.unraw().to_string()).collect();
                self.define(&one.ident, types, &one.vis, about, DefinitionKind::Enum { variants });
                self.expose(self.exposer(&one.ident, &one.vis), &one.generics, |shown| {
                    shown.visit_generics(&one.generics);
                    let shown_variants = one.variants.iter().filter(|one| !is_undocumented(&one.attrs));
                    shown_variants.flat_map(|one| &one.fields).for_each(|field| shown.visit_type(&field.ty));
                });
                self.with_generics(&one.generics, |walk| {
                    one.variants.iter().for_each(|one| walk.visit_variant(one));
                });
            }
            Item::Struct(one) => {
                // 이름 있는 필드가 있는 구조체의 이름은 값으로 쓸 수 없다.
                let (spaces, kind) = match &one.fields {
                    Fields::Named(_) => (types, DefinitionKind::Other),
                    Fields::Unnamed(_) => (types | Space::Value.into(), DefinitionKind::Other),
                    Fields::Unit => (types | Space::Value.into(), DefinitionKind::Constant),
                };
                self.define(&one.ident, spaces, &one.vis, about, kind);
                self.expose_fields(&one.ident, &one.vis, &one.generics, one.fields.iter());
                self.with_generics(&one.generics, |walk| walk.visit_fields(&one.fields));
            }
            Item::Union(one) => {
                self.define(&one.ident, types, &one.vis, about, DefinitionKind::Other);
                self.expose_fields(&one.ident, &one.vis, &one.generics, one.fields.named.iter());
                self.with_generics(&one.generics, |walk| walk.visit_fields_named(&one.fields));
            }
            Item::Type(one) => {
                self.define(&one.ident, types, &one.vis, about, DefinitionKind::Alias(named_type(&one.ty)));
                self.expose(self.exposer(&one.ident, &one.vis), &one.generics, |shown| {
                    shown.visit_generics(&one.generics);
                    shown.visit_type(&one.ty);
                });
                self.with_generics(&one.generics, |walk| walk.visit_type(&one.ty));
            }
            Item::TraitAlias(one) => {
                self.define(&one.ident, types, &one.vis, about, DefinitionKind::Other);
                self.expose(self.exposer(&one.ident, &one.vis), &one.generics, |shown| {
                    shown.visit_generics(&one.generics);
                    one.bounds.iter().for_each(|bound| shown.visit_type_param_bound(bound));
                });
                self.with_generics(&one.generics, |walk| {
                    one.bounds.iter().for_each(|bound| walk.visit_type_param_bound(bound));
                });
            }
            Item::Fn(one) => self.free_function(one, about),
            Item::ForeignMod(one) => self.foreign(one),
            Item::Impl(one) => self.implementation(one),
            Item::Trait(one) => self.trait_item(one, about),
            Item::Mod(one) => self.module(one, about),
            Item::Macro(one) => match &one.ident {
                Some(name) => {
                    let kind = DefinitionKind::Macro { is_exported: about.is_exported_macro };
                    self.define(name, Space::Macro.into(), &syn::Visibility::Inherited, about, kind);
                    self.transcribers(one.mac.tokens.clone());
                }
                None => self.item_macro(&one.mac),
            },
            Item::Use(one) => {
                let start = CodePath { is_global: one.leading_colon.is_some(), names: Vec::new() };
                self.imports(&one.tree, &start, &visibility(&one.vis));
            }
            Item::ExternCrate(one) => self.outside_crate(one, about),
            Item::Verbatim(tokens) => self.unread_item(tokens.clone()),
            _ => {}
        }
    }

    pub(super) fn define(
        &mut self,
        name: &Ident,
        spaces: Spaces,
        visible: &syn::Visibility,
        about: &ItemAttributes,
        kind: DefinitionKind,
    ) {
        let (line, order, is_test_only) = (line_of(name.span()), self.next_order(), self.is_test_only);
        let name = name.unraw().to_string();
        self.state_name(&name, line);
        let scope = self.scope();
        scope.by_name.entry(name.clone()).or_default().push(scope.definitions.len());
        if about.leaks_macros {
            scope.leaking_modules.push(scope.definitions.len());
        }
        scope.definitions.push(Definition {
            name,
            spaces,
            visibility: visibility(visible),
            is_undocumented: about.is_undocumented,
            is_conditional: about.is_conditional,
            is_test_only,
            order,
            line,
            kind,
        });
    }

    /// `generics`의 이름이 보이는 동안 `inside`를 훑는다.
    pub(super) fn with_generics(&mut self, generics: &Generics, inside: impl FnOnce(&mut Self)) {
        self.generics.push(generic_names(generics));
        self.visit_generics(generics);
        inside(self);
        self.generics.pop();
    }

    /// `impl`이나 `trait`에 적지 않은 함수.
    fn free_function(&mut self, one: &ItemFn, about: &ItemAttributes) {
        let spaces = Spaces::from(Space::Value);
        let spaces = if about.is_macro_function { spaces | Space::Macro.into() } else { spaces };
        self.define(&one.sig.ident, spaces, &one.vis, about, DefinitionKind::Other);
        if let Some(name) = &about.derive_macro {
            let name = Ident::new(name, one.sig.ident.span());
            self.define(&name, Space::Macro.into(), &one.vis, about, DefinitionKind::Other);
        }
        self.offer(&one.sig.ident, about);
        let none = Generics::default();
        self.expose(self.exposer(&one.sig.ident, &one.vis), &none, |shown| shown.signature(&one.sig));
        self.function(&one.sig, Some(&one.block));
    }

    pub(super) fn function(&mut self, signature: &Signature, block: Option<&Block>) {
        self.with_generics(&signature.generics, |walk| {
            walk.variables.push(BTreeSet::new());
            signature.inputs.iter().for_each(|input| walk.visit_fn_arg(input));
            walk.visit_return_type(&signature.output);
            if let Some(block) = block {
                walk.visit_block(block);
            }
            walk.variables.pop();
        });
    }

    /// `extern crate`로 부르는 크레이트.
    fn outside_crate(&mut self, one: &ItemExternCrate, about: &ItemAttributes) {
        let name = one.ident.unraw().to_string();
        let bound = one.rename.as_ref().map_or_else(|| name.clone(), |(_, rename)| rename.unraw().to_string());
        let import = Import {
            path: CodePath { is_global: false, names: vec![name] },
            names: ImportedNames::One(bound),
            spaces: Space::Type.into(),
            visibility: visibility(&one.vis),
            is_crate: true,
            leaks_macros: about.leaks_macros,
            order: self.next_order(),
            line: line_of(one.ident.span()),
            is_test_only: self.is_test_only,
        };
        self.scope().imports.push(import);
    }

    fn module(&mut self, one: &ItemMod, about: &ItemAttributes) {
        let kind = match &one.content {
            Some((_, items)) => {
                let scope = self.within_scope(false, |walk| items.iter().for_each(|item| walk.item(item)));
                let directory = about.paths.first().map(|(path, _)| path.clone());
                DefinitionKind::Module { scope, directory }
            }
            None => DefinitionKind::FileModule(FileModule {
                paths: about.paths.iter().map(|(path, _)| path.clone()).collect(),
                by_name: about.paths.iter().all(|(_, is_conditional)| *is_conditional),
            }),
        };
        self.define(&one.ident, Space::Type.into(), &one.vis, about, kind);
    }

    fn imports(&mut self, tree: &UseTree, before: &CodePath, visible: &Visibility) {
        let with = |name: &Ident| CodePath {
            is_global: before.is_global,
            names: before.names.iter().cloned().chain([name.unraw().to_string()]).collect(),
        };
        let (name, bound, line) = match tree {
            UseTree::Path(path) => return self.imports(&path.tree, &with(&path.ident), visible),
            UseTree::Group(group) => {
                return group.items.iter().for_each(|item| self.imports(item, before, visible));
            }
            UseTree::Name(name) => (Some(&name.ident), None, line_of(name.span())),
            UseTree::Rename(name) => (Some(&name.ident), Some(name.rename.unraw().to_string()), line_of(name.span())),
            UseTree::Glob(star) => (None, None, line_of(star.span())),
        };
        // `a::{self}`는 `a`를 가져온다. 앞에 아무것도 없는 `self`는 지금 모듈이다.
        let is_before = name.is_some_and(|name| name == "self") && !before.names.is_empty();
        let path = name.filter(|_| !is_before).map_or_else(|| before.clone(), with);
        // 이렇게 적은 것과 모듈을 뜻하는 낱말은 타입의 이름공간에만 있다.
        let is_module = is_before
            || path.names.last().is_some_and(|name| matches!(name.as_str(), "self" | "super" | "crate" | "$crate"));
        let names = match (name, bound) {
            (None, _) => ImportedNames::All,
            (Some(_), Some(bound)) => ImportedNames::One(bound),
            (Some(_), None) => ImportedNames::One(path.names.last().cloned().unwrap_or_default()),
        };
        self.path_states(&path, line);
        let import = Import {
            path,
            names,
            spaces: if is_module { Space::Type.into() } else { Spaces::ALL },
            visibility: visible.clone(),
            is_crate: false,
            leaks_macros: false,
            order: self.next_order(),
            line,
            is_test_only: self.is_test_only,
        };
        self.scope().imports.push(import);
    }
}
