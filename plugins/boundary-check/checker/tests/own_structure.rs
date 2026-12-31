//! 검사기 자신의 코드가 규칙을 지키는지, 검사기로 확인한다. Rust 코드를 읽는 추출기는 아직 없으므로, 여기서 `use`와 경로를
//! 읽어 사용 목록을 만들고, 소유하는 상태의 이름은 문자열과 경로에서 찾는다. 이름이 정의된 파일은 모듈 경로가 가리키는 파일로 본다. 다시 내보낸 이름은 정의된 곳까지 따라가지
//! 않으므로, `pub use`가 있으면 알아내지 못한 곳으로 적어 통과하지 않게 한다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};

use boundary_check::actual_uses::use_list::uses::{
    ExposedType, FileUse, LibraryUse, StateMention, TypeSource, Unresolved, UseList, UsedItem,
};
use boundary_check::declared_structure::declaration_files::settings::SETTINGS_FILE;
use boundary_check::declared_structure::declarations::Declarations;
use boundary_check::project_files::files::ProjectFiles;
use boundary_check::project_files::project_path::ProjectPath;
use boundary_check::violations::check::{CheckedUses, check};
use boundary_check::violations::finding::FindingKind;
use proc_macro2::Span;
use quote::ToTokens;
use syn::spanned::Spanned as _;
use syn::visit::{self, Visit};
use syn::{Expr, Macro, UseTree};

fn line_of(place: Span) -> NonZeroU32 {
    NonZeroU32::try_from(u32::try_from(place.start().line).unwrap()).unwrap()
}

/// 파일 하나에 적힌 경로와 문자열.
#[derive(Default)]
struct Paths {
    /// 처음 이름부터 마지막 이름까지와 줄.
    found: Vec<(Vec<String>, NonZeroU32)>,
    /// 가져온 이름을 다시 내보내는 줄.
    passed_on: Vec<NonZeroU32>,
    /// 문자열과 줄.
    texts: Vec<(String, NonZeroU32)>,
}

impl Paths {
    fn add(&mut self, names: Vec<String>, place: Span) {
        self.found.push((names, line_of(place)));
    }

    fn add_use(&mut self, before: &[String], tree: &UseTree) {
        let with = |name: &syn::Ident| [before, &[name.to_string()]].concat();
        match tree {
            UseTree::Path(path) => self.add_use(&with(&path.ident), &path.tree),
            UseTree::Group(group) => group.items.iter().for_each(|item| self.add_use(before, item)),
            UseTree::Name(name) => self.add(with(&name.ident), name.span()),
            UseTree::Rename(name) => self.add(with(&name.ident), name.span()),
            UseTree::Glob(star) => self.add(before.to_vec(), star.span()),
        }
    }
}

impl<'ast> Visit<'ast> for Paths {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        if !matches!(item.vis, syn::Visibility::Inherited) {
            self.passed_on.push(line_of(item.span()));
        }
        self.add_use(&[], &item.tree);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.add(path.segments.iter().map(|segment| segment.ident.to_string()).collect(), path.span());
        visit::visit_path(self, path);
    }

    /// 설명하는 주석은 문자열이 아니다.
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}

    fn visit_lit_str(&mut self, text: &'ast syn::LitStr) {
        self.texts.push((text.value(), line_of(text.span())));
    }

    /// 매크로의 인자는 구문으로 읽히지 않으므로, 쉼표로 나눈 식으로 읽히는 것만 본다.
    fn visit_macro(&mut self, one: &'ast Macro) {
        let arguments = one.parse_body_with(syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated);
        for argument in arguments.iter().flatten() {
            self.visit_expr(argument);
        }
        visit::visit_macro(self, one);
    }
}

/// 밖에서 보이는 함수, 필드, 변형, 별칭, 상수에 적힌 타입의 경로를 모은다. `trait`을 구현한 것은 그 `trait`이 정한 모양이므로 뺀다.
#[derive(Default)]
struct Exposed(Vec<(Vec<String>, NonZeroU32)>);

impl Exposed {
    fn add(&mut self, node: &impl ToTokens) {
        let mut paths = Paths::default();
        paths.visit_type(&syn::parse2(node.to_token_stream()).unwrap());
        self.0.extend(paths.found);
    }

    fn add_visible(&mut self, visibility: &syn::Visibility, node: &impl ToTokens) {
        if matches!(visibility, syn::Visibility::Public(_)) {
            self.add(node);
        }
    }

    fn add_signature(&mut self, signature: &syn::Signature) {
        for input in &signature.inputs {
            if let syn::FnArg::Typed(argument) = input {
                self.add(&argument.ty);
            }
        }
        if let syn::ReturnType::Type(_, output) = &signature.output {
            self.add(output);
        }
    }

    fn add_fields(&mut self, fields: &syn::Fields, always: bool) {
        for field in fields.iter().filter(|field| always || matches!(field.vis, syn::Visibility::Public(_))) {
            self.add(&field.ty);
        }
    }
}

impl<'ast> Visit<'ast> for Exposed {
    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        if matches!(item.vis, syn::Visibility::Public(_)) {
            self.add_signature(&item.sig);
        }
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        for one in item.items.iter().filter(|_| item.trait_.is_none()) {
            if let syn::ImplItem::Fn(function) = one
                && matches!(function.vis, syn::Visibility::Public(_))
            {
                self.add_signature(&function.sig);
            }
        }
    }

    fn visit_item_type(&mut self, item: &'ast syn::ItemType) {
        self.add_visible(&item.vis, &item.ty);
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.add_visible(&item.vis, &item.ty);
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        self.add_fields(&item.fields, false);
    }

    fn visit_item_enum(&mut self, item: &'ast syn::ItemEnum) {
        if matches!(item.vis, syn::Visibility::Public(_)) {
            item.variants.iter().for_each(|variant| self.add_fields(&variant.fields, true));
        }
    }
}

fn plugin() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()
}

/// 모듈 경로가 가리키는 파일. 경로의 뒤쪽은 그 파일에 정의된 이름이므로, 파일이 있는 가장 긴 앞부분을 찾는다.
fn file_of(files: &ProjectFiles, modules: &[String]) -> Option<ProjectPath> {
    (1..=modules.len()).rev().find_map(|length| {
        let place = format!("checker/src/{}", modules[..length].join("/"));
        let candidates = [format!("{place}.rs"), format!("{place}/mod.rs")];
        candidates.iter().filter_map(|text| ProjectPath::parse(text).ok()).find(|path| files.has_file(path))
    })
}

/// `file`에 적힌 글 `text`에서 찾은 사용 목록. 이 크레이트의 파일을 쓰는 것, 외부 라이브러리를 쓰는 것, 드러내는 타입, 다시
/// 내보내 정의된 곳을 알 수 없는 것을 담는다.
fn uses_of(files: &ProjectFiles, file: &ProjectPath, text: &str) -> UseList {
    let name = file.to_string();
    let inside = name.strip_prefix("checker/src/").unwrap_or("").trim_end_matches(".rs");
    let module: Vec<String> = inside.split('/').filter(|part| *part != "mod").map(str::to_owned).collect();
    let mut paths = Paths::default();
    paths.visit_file(&syn::parse_file(text).unwrap());
    let mut list = UseList { exposed_types: exposed_by(files, file, text), ..UseList::default() };
    let reason = "names passed on by `pub use` are not followed to where they are defined";
    let passed_on = paths.passed_on.into_iter();
    list.unresolved.extend(passed_on.map(|line| Unresolved {
        file: file.clone(),
        line: Some(line),
        reason: reason.to_owned(),
    }));
    for (names, line) in paths.found {
        let above = names.iter().take_while(|name| *name == "super").count();
        let modules = match names[0].as_str() {
            "crate" | "boundary_check" => names[1..].to_vec(),
            "super" => [&module[..module.len() - above], &names[above..]].concat(),
            _ => {
                if names.len() > 1 {
                    list.libraries.insert(LibraryUse { user: file.clone(), line, library: names[0].clone() });
                }
                continue;
            }
        };
        if let Some(used) = file_of(files, &modules) {
            let item = names.last().map(|name| UsedItem { name: name.clone(), hidden: false });
            list.uses.insert(FileUse { user: file.clone(), line, used, item });
        }
    }
    list
}

/// `file`이 밖에 드러내는 타입. 파일 앞의 `use`로 가져온 이름을 따라가 정의된 곳을 찾는다.
fn exposed_by(files: &ProjectFiles, file: &ProjectPath, text: &str) -> BTreeSet<ExposedType> {
    let code = syn::parse_file(text).unwrap();
    let mut imports = Paths::default();
    for item in &code.items {
        if let syn::Item::Use(one) = item {
            imports.visit_item_use(one);
        }
    }
    let mut exposed = Exposed::default();
    exposed.visit_file(&code);
    let mut found = BTreeSet::new();
    for (names, line) in exposed.0 {
        let imported = imports.found.iter().map(|(full, _)| full).find(|full| full.last() == names.first());
        let full = imported.map_or_else(|| names.clone(), |full| [&full[..], &names[1..]].concat());
        let defined = match full[0].as_str() {
            "crate" => file_of(files, &full[1..]).map(|path| TypeSource::File { path, hidden: false }),
            "std" | "core" | "alloc" => None,
            library if full.len() > 1 => Some(TypeSource::Library(library.to_owned())),
            _ => None,
        };
        let name = names.join("::");
        found.extend(defined.map(|defined| ExposedType { file: file.clone(), line, name, defined, raised: false }));
    }
    found
}

/// `file`에서 `states`의 이름이 나오는 곳. `file: _interface.toml`처럼 종류 뒤에 적은 이름을 찾는다.
fn states_in(file: &ProjectPath, text: &str, states: &BTreeSet<String>) -> BTreeSet<StateMention> {
    let mut paths = Paths::default();
    paths.visit_file(&syn::parse_file(text).unwrap());
    let written = paths.found.into_iter().map(|(names, line)| (names.join("::"), line)).chain(paths.texts);
    let mentions = written.flat_map(|(text, line)| {
        let named =
            states.iter().filter(move |state| state.split_once(": ").is_some_and(|(_, name)| text.contains(name)));
        named.map(move |state| StateMention { file: file.clone(), line, state: state.clone() })
    });
    mentions.collect()
}

fn owned_states(declarations: &Declarations) -> BTreeSet<String> {
    declarations.structure.boundaries().flat_map(|(_, interface)| interface.owned_state.keys().cloned()).collect()
}

fn code_files(files: &ProjectFiles) -> BTreeSet<ProjectPath> {
    let is_rust =
        |path: &&ProjectPath| Path::new(&path.to_string()).extension().is_some_and(|extension| extension == "rs");
    files.iter().filter(is_rust).cloned().collect()
}

#[test]
fn the_checker_follows_the_rules_it_checks() {
    let files = ProjectFiles::scan(&plugin(), SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    let states = owned_states(&declarations);
    let mut list = UseList { read_files: code_files(&files), ..UseList::default() };
    for file in &list.read_files {
        let text = files.read_text(file).unwrap();
        let one = uses_of(&files, file, &text);
        list.states.extend(states_in(file, &text, &states));
        list.uses.extend(one.uses);
        list.libraries.extend(one.libraries);
        list.exposed_types.extend(one.exposed_types);
        list.unresolved.extend(one.unresolved);
    }
    assert!(list.exposed_types.len() > 50, "드러난 타입을 거의 찾지 못했다: {}", list.exposed_types.len());
    assert!(list.uses.len() > 100, "사용을 거의 찾지 못했으면 확인한 것이 없다: {}", list.uses.len());
    let mut found = check(&files, &declarations, CheckedUses::Listed(&list)).unwrap();
    // 테스트는 검사할 프로젝트를 만들려고 선언 파일과 디스크를 직접 다룬다.
    let is_test = |file: &ProjectPath| declarations.settings.is_test(file);
    found.retain(|finding| !(finding.code == "state_named_elsewhere" && is_test(&finding.file)));
    // 선언과 글의 틀을 담은 파일은 다른 파일을 쓰지 않아 읽지 않는다.
    found.retain(|finding| finding.code != "kinds_not_read");
    assert_eq!(found, []);
}

#[test]
fn a_forbidden_use_in_this_code_would_be_found() {
    let files = ProjectFiles::scan(&plugin(), SETTINGS_FILE).unwrap();
    let declarations = Declarations::read(&files).unwrap();
    let file = ProjectPath::parse("checker/src/violations/check.rs").unwrap();
    for (text, expected) in [
        ("use crate::declared_structure::access::graph::cycles;", "not_published"),
        ("fn f() { crate::declared_structure::access::graph::cycles(); }", "not_published"),
        ("fn f() { assert!(crate::declared_structure::access::graph::cycles()); }", "not_published"),
        ("use super::super::declared_structure::access::openings::Opening;", "not_published"),
        ("use toml::Table;", "private_library_used"),
        ("use crate::violations::message_templates::Templates;\npub fn f() -> Templates {}", "type_not_usable"),
        ("pub struct S { pub cycles: Vec<crate::violations::judgement::use_problem::FoundUse> }", "type_not_usable"),
        ("pub enum E { Bad(toml::de::Error) }", "private_library_exposed"),
        ("pub type Alias = crate::violations::judgement::use_problem::FoundUse;", "type_not_usable"),
        ("fn f() { std::fs::read_dir(\".\"); }", "state_named_elsewhere"),
        ("fn f() { find(\"app/_interface.toml\"); }", "state_named_elsewhere"),
        // 공개 파일이 비공개 이름을 다시 내보내면, 그 공개 파일을 쓰는 것처럼 보인다.
        ("pub use crate::violations::judgement::use_problem::FoundUse;", "unresolved"),
        ("pub(crate) use crate::violations::judgement::use_problem::{FoundUse as Other};", "unresolved"),
    ] {
        let states = states_in(&file, text, &owned_states(&declarations));
        let mut list = UseList { read_files: code_files(&files), states, ..uses_of(&files, &file, text) };
        // 타입을 드러내는 것만 보려고, 그 파일이 라이브러리를 쓴다는 것은 뺀다.
        let exposing = !list.exposed_types.is_empty();
        list.libraries.retain(|_| !exposing);
        // 다른 파일이 쓰는 것은 적지 않았으므로, 아무도 쓰지 않는다는 알림은 뺀다.
        let mut found = check(&files, &declarations, CheckedUses::Listed(&list)).unwrap();
        found.retain(|finding| finding.kind != FindingKind::Notice);
        let codes: Vec<&str> = found.iter().map(|finding| finding.code.as_str()).collect();
        assert_eq!(codes, [expected], "{text}");
    }
}
