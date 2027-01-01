//! 식, 타입, 패턴을 훑으며 적힌 경로를 모은다. 정의는 `item_walk.rs`에서 읽는다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use proc_macro2::TokenStream;
use syn::ext::IdentExt as _;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Expr, GenericArgument, Macro, Pat, QSelf, Stmt, Type, TypeParamBound, TypePath};

use crate::actual_uses::rust::source::attributes;
use crate::actual_uses::rust::source::file_code::{
    Certainty, CodePath, Expected, FileCode, LoadedFile, Mention, Scope, keep_first,
};
use crate::actual_uses::rust::source::language_names::LanguageNames;
use crate::actual_uses::rust::source::macro_tokens::{line_of, words};
use crate::actual_uses::state_names::named_states::StateNames;

/// 파일 하나를 처음부터 끝까지 훑으며 `code`를 채운다.
pub(super) struct CodeWalk<'a> {
    pub(super) language: &'a LanguageNames,
    pub(super) state_names: &'a StateNames<'a>,
    pub(super) code: FileCode,
    /// 지금 있는 범위의 번호.
    pub(super) scope: usize,
    /// 함수 안에서 만든 변수와 인자의 이름. 안쪽 블록의 것이 뒤에 온다.
    pub(super) variables: Vec<BTreeSet<String>>,
    /// 지금 보이는 타입 인자와 상수 인자의 이름.
    pub(super) generics: Vec<BTreeSet<String>>,
    /// `Self`가 가리키는 타입.
    pub(super) self_type: Option<CodePath>,
    pub(super) is_test_only: bool,
    /// 지금 읽는 정의에 `#[doc(hidden)]`을 붙였는지.
    pub(super) is_undocumented: bool,
    /// 지금 있는 곳을 담은 정의를 매크로가 받는지. 그러면 안에 적은 것을 그 매크로가 고칠 수 있다.
    pub(super) is_in_macro_input: bool,
    pub(super) certainty: Certainty,
    order: usize,
}

impl<'a> CodeWalk<'a> {
    pub(super) fn new(language: &'a LanguageNames, state_names: &'a StateNames<'a>, code: FileCode) -> Self {
        Self {
            language,
            state_names,
            code,
            scope: 0,
            variables: Vec::new(),
            generics: Vec::new(),
            self_type: None,
            is_test_only: false,
            is_undocumented: false,
            is_in_macro_input: false,
            certainty: Certainty::Code,
            order: 0,
        }
    }

    /// 파일에서 다음에 나오는 것의 차례.
    pub(super) fn next_order(&mut self) -> usize {
        self.order += 1;
        self.order
    }

    /// 지금 범위 안에 새 범위를 열고 `inside`를 훑는다. 새 범위의 번호를 돌려준다.
    pub(super) fn within_scope(&mut self, is_block: bool, inside: impl FnOnce(&mut Self)) -> usize {
        let opened = self.code.scopes.len();
        let order = self.next_order();
        self.code.scopes.push(Scope { parent: Some(self.scope), order, is_block, ..Scope::default() });
        let outside = std::mem::replace(&mut self.scope, opened);
        inside(self);
        self.scope = outside;
        opened
    }

    pub(super) fn scope(&mut self) -> &mut Scope {
        &mut self.code.scopes[self.scope]
    }

    fn within_variables(&mut self, inside: impl FnOnce(&mut Self)) {
        self.variables.push(BTreeSet::new());
        inside(self);
        self.variables.pop();
    }

    /// 매크로가 받은 것처럼, 읽은 것이 정말 경로인지 확실하지 않은 곳을 훑는다.
    pub(super) fn with_certainty(&mut self, certainty: Certainty, inside: impl FnOnce(&mut Self)) {
        let outside = self.certainty;
        self.certainty = certainty.max(outside);
        inside(self);
        self.certainty = outside;
    }

    /// `line`에 이름 `name`이 나온다. 소유하는 상태의 이름이면 적는다.
    pub(super) fn state_name(&mut self, name: &str, line: NonZeroU32) {
        for state in self.state_names.named(name) {
            keep_first(&mut self.code.states, state.to_owned(), line);
        }
    }

    /// `line`에 경로 `path`가 나온다.
    pub(super) fn path_states(&mut self, path: &CodePath, line: NonZeroU32) {
        for name in &path.names {
            self.state_name(name, line);
        }
    }

    /// `line`에 문자열 `text`가 나온다.
    pub(super) fn text(&mut self, text: &str, line: NonZeroU32) {
        for state in self.state_names.written_in(text) {
            keep_first(&mut self.code.states, state.to_owned(), line);
        }
    }

    /// `line`에 바이트 문자열이나 C 문자열이 나온다.
    pub(super) fn bytes(&mut self, bytes: &[u8], line: NonZeroU32) {
        self.text(&String::from_utf8_lossy(bytes), line);
    }

    pub(super) fn load(&mut self, file: LoadedFile, line: NonZeroU32) {
        keep_first(&mut self.code.loads, (file, self.is_test_only), line);
    }

    /// `line`에 적힌 경로를 담는다. 함수 안에서 만든 이름이면 다른 파일의 것이 아니므로 넘긴다.
    pub(super) fn mention(&mut self, mut path: CodePath, expected: Expected, line: NonZeroU32) {
        let Some(first) = path.names.first().cloned() else { return };
        let is_single = path.names.len() == 1 && !path.is_global;
        if !path.is_global {
            let is_variable = !matches!(expected, Expected::Type | Expected::Macro)
                && is_single
                && self.variables.iter().any(|names| names.contains(&first));
            let is_generic = expected != Expected::Macro && self.generics.iter().any(|names| names.contains(&first));
            if is_variable || is_generic || is_single && matches!(first.as_str(), "self" | "Self") {
                return;
            }
            if first == "Self" {
                let Some(owner) = &self.self_type else { return };
                path = CodePath {
                    is_global: owner.is_global,
                    names: owner.names.iter().chain(&path.names[1..]).cloned().collect(),
                };
            }
        }
        // 패턴에 적은 이름은 새 변수의 이름일 수 있다.
        if expected != Expected::Pattern {
            self.path_states(&path, line);
        }
        let order = self.next_order();
        let (scope, is_test_only, certainty) = (self.scope, self.is_test_only, self.certainty);
        self.code.mentions.entry(Mention { scope, path, expected, certainty, is_test_only }).or_insert((line, order));
    }

    /// `<T as Trait>::name`이나 `a::b::<T>`처럼 타입이 섞인 경로.
    pub(super) fn path(&mut self, qself: Option<&QSelf>, path: &syn::Path, expected: Expected) {
        for segment in &path.segments {
            self.visit_path_arguments(&segment.arguments);
        }
        let mut written = code_path(path);
        if let Some(qself) = qself {
            self.visit_type(&qself.ty);
            if qself.position == 0 {
                let Some(owner) = named_type(&qself.ty) else { return };
                written = CodePath { is_global: owner.is_global, names: [owner.names, written.names].concat() };
            }
        }
        self.mention(written, expected, line_of(path.span()));
    }

    pub(super) fn statements(&mut self, statements: &[Stmt]) {
        // 안에 정의가 있거나, 정의를 더할 수 있는 매크로를 부르는 블록만 이름을 찾는 범위가 된다.
        let has_definitions = statements.iter().any(|one| match one {
            Stmt::Item(_) => true,
            Stmt::Macro(one) => self.may_define(&one.mac),
            Stmt::Local(_) | Stmt::Expr(..) => false,
        });
        let inside = |walk: &mut Self| {
            walk.within_variables(|walk| statements.iter().for_each(|one| walk.visit_stmt(one)));
        };
        if has_definitions {
            self.within_scope(true, inside);
        } else {
            inside(self);
        }
    }
}

/// 타입 인자를 뺀 경로.
pub(super) fn code_path(path: &syn::Path) -> CodePath {
    let names = path.segments.iter().map(|segment| segment.ident.unraw().to_string()).collect();
    CodePath { is_global: path.leading_colon.is_some(), names }
}

/// 경로로 적은 타입이면 그 경로.
pub(super) fn named_type(written: &Type) -> Option<CodePath> {
    match written {
        Type::Path(TypePath { qself: None, path, .. }) => Some(code_path(path)),
        Type::Paren(inside) => named_type(&inside.elem),
        Type::Group(inside) => named_type(&inside.elem),
        Type::Reference(inside) => named_type(&inside.elem),
        _ => None,
    }
}

/// 쓰는 것으로 볼 경로가 올 자리만 따로 읽는다. 접근 범위에 적은 모듈(`pub(in crate::a)`)은 쓰는 것이 아니므로 읽지 않는다.
impl<'ast> Visit<'ast> for CodeWalk<'_> {
    fn visit_item(&mut self, item: &'ast syn::Item) {
        self.item(item);
    }

    /// 필드처럼 정의가 아닌 것에 붙은 속성. 이런 자리에 이름 하나만 적은 것은 도우미 속성이다.
    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        self.attributes(&attributes::read([attribute]), Certainty::Loose);
    }

    fn visit_block(&mut self, block: &'ast Block) {
        self.statements(&block.stmts);
    }

    fn visit_stmt_macro(&mut self, statement: &'ast syn::StmtMacro) {
        statement.attrs.iter().for_each(|one| self.visit_attribute(one));
        if self.may_define(&statement.mac) {
            self.statement_macro(&statement.mac);
        } else {
            self.macro_call(&statement.mac);
        }
    }

    fn visit_macro(&mut self, call: &'ast Macro) {
        self.macro_call(call);
    }

    fn visit_type_path(&mut self, written: &'ast TypePath) {
        self.path(written.qself.as_ref(), &written.path, Expected::Type);
    }

    fn visit_trait_bound(&mut self, bound: &'ast syn::TraitBound) {
        self.path(None, &bound.path, Expected::Type);
    }

    fn visit_generic_argument(&mut self, argument: &'ast GenericArgument) {
        match argument {
            GenericArgument::Type(Type::Path(written)) => {
                self.path(written.qself.as_ref(), &written.path, Expected::TypeArgument);
            }
            _ => visit::visit_generic_argument(self, argument),
        }
    }

    fn visit_expr_path(&mut self, written: &'ast syn::ExprPath) {
        self.path(written.qself.as_ref(), &written.path, Expected::Value);
    }

    fn visit_expr_struct(&mut self, written: &'ast syn::ExprStruct) {
        self.path(written.qself.as_ref(), &written.path, Expected::Type);
        written.fields.iter().for_each(|field| self.visit_expr(&field.expr));
        written.rest.iter().for_each(|rest| self.visit_expr(rest));
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = (call.method.unraw().to_string(), self.is_test_only);
        keep_first(&mut self.code.methods, method, line_of(call.method.span()));
        visit::visit_expr_method_call(self, call);
    }

    fn visit_pat_tuple_struct(&mut self, written: &'ast syn::PatTupleStruct) {
        self.path(written.qself.as_ref(), &written.path, Expected::Value);
        written.elems.iter().for_each(|one| self.visit_pat(one));
    }

    fn visit_pat_struct(&mut self, written: &'ast syn::PatStruct) {
        self.path(written.qself.as_ref(), &written.path, Expected::Type);
        // `A { x }`의 `x`도 다른 패턴의 이름과 같다. 같은 이름의 상수가 있으면 그 상수이고, 없으면 새 변수다.
        written.fields.iter().for_each(|field| self.visit_pat(&field.pat));
    }

    fn visit_pat_ident(&mut self, written: &'ast syn::PatIdent) {
        if written.by_ref.is_none() && written.mutability.is_none() && written.subpat.is_none() {
            let path = CodePath { is_global: false, names: vec![written.ident.unraw().to_string()] };
            self.mention(path, Expected::Pattern, line_of(written.ident.span()));
        }
        self.bind(&written.ident);
        visit::visit_pat_ident(self, written);
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        local.attrs.iter().for_each(|one| self.visit_attribute(one));
        // 새 변수는 값을 정하는 식에서 보이지 않는다.
        local.init.iter().for_each(|init| self.visit_local_init(init));
        self.visit_pat(&local.pat);
    }

    fn visit_expr_let(&mut self, condition: &'ast syn::ExprLet) {
        self.visit_expr(&condition.expr);
        self.visit_pat(&condition.pat);
    }

    fn visit_expr_if(&mut self, condition: &'ast syn::ExprIf) {
        self.within_variables(|walk| {
            walk.visit_expr(&condition.cond);
            walk.visit_block(&condition.then_branch);
        });
        condition.else_branch.iter().for_each(|(_, other)| self.visit_expr(other));
    }

    fn visit_expr_while(&mut self, repeated: &'ast syn::ExprWhile) {
        self.within_variables(|walk| {
            walk.visit_expr(&repeated.cond);
            walk.visit_block(&repeated.body);
        });
    }

    fn visit_expr_for_loop(&mut self, repeated: &'ast syn::ExprForLoop) {
        self.visit_expr(&repeated.expr);
        self.within_variables(|walk| {
            walk.visit_pat(&repeated.pat);
            walk.visit_block(&repeated.body);
        });
    }

    fn visit_expr_closure(&mut self, closure: &'ast syn::ExprClosure) {
        self.within_variables(|walk| visit::visit_expr_closure(walk, closure));
    }

    fn visit_arm(&mut self, arm: &'ast syn::Arm) {
        self.within_variables(|walk| visit::visit_arm(walk, arm));
    }

    fn visit_lit_str(&mut self, text: &'ast syn::LitStr) {
        self.literal(&text.value(), line_of(text.span()));
    }

    fn visit_lit_byte_str(&mut self, text: &'ast syn::LitByteStr) {
        self.bytes(&text.value(), line_of(text.span()));
    }

    fn visit_lit_cstr(&mut self, text: &'ast syn::LitCStr) {
        self.bytes(text.value().as_bytes(), line_of(text.span()));
    }

    fn visit_expr(&mut self, written: &'ast Expr) {
        if let Expr::Verbatim(tokens) = written {
            self.unread(tokens);
        }
        visit::visit_expr(self, written);
    }

    fn visit_type(&mut self, written: &'ast Type) {
        if let Type::Verbatim(tokens) = written {
            self.unread(tokens);
        }
        visit::visit_type(self, written);
    }

    fn visit_type_param_bound(&mut self, written: &'ast TypeParamBound) {
        if let TypeParamBound::Verbatim(tokens) = written {
            self.unread(tokens);
        }
        visit::visit_type_param_bound(self, written);
    }

    fn visit_pat(&mut self, written: &'ast Pat) {
        if let Pat::Verbatim(tokens) = written {
            self.unread(tokens);
        }
        visit::visit_pat(self, written);
        // 매크로는 받은 이름으로 새 변수를 만들 수 있다.
        if let Pat::Macro(call) = written
            && let Some(names) = self.variables.last_mut()
        {
            names.extend(words(call.mac.tokens.clone()));
        }
    }
}

impl CodeWalk<'_> {
    /// 아직 안정되지 않은 문법처럼, `syn`이 모양을 모르는 구문.
    fn unread(&mut self, tokens: &TokenStream) {
        self.with_certainty(Certainty::Tokens, |walk| walk.tokens(tokens.clone()));
    }

    fn bind(&mut self, name: &syn::Ident) {
        if let Some(names) = self.variables.last_mut() {
            names.insert(name.unraw().to_string());
        }
    }
}
