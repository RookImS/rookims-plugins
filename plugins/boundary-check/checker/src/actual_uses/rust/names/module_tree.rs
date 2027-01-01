//! `mod`로 이어진 파일을 따라가, 크레이트마다 모듈과 블록이 어떻게 놓여 있는지 안다.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::num::NonZeroU32;

use crate::actual_uses::rust::names::module_directory::ModuleDirectory;
use crate::actual_uses::rust::names::unread_files::UnreadFile;
use crate::actual_uses::rust::packages::project_packages::{Extern, Package, ProjectPackages};
use crate::actual_uses::rust::source::file_code::{
    Definition, DefinitionKind, FileCode, FileModule, LoadedFile, Scope,
};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 정의가 적힌 자리.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::rust) struct DefinitionAt {
    /// 파일의 번호.
    pub(in crate::actual_uses::rust) file: usize,
    /// 그 파일에서 범위의 번호.
    pub(in crate::actual_uses::rust) scope: usize,
    /// 그 범위에서 정의의 번호.
    pub(in crate::actual_uses::rust) index: usize,
}

/// 이름을 찾는 자리 하나. 모듈이거나 블록이다. 같은 파일을 크레이트 여럿이 불러오면 크레이트마다 따로 있다.
pub(in crate::actual_uses::rust) struct Node<'a> {
    /// `mod`에 적은 이름. 크레이트가 시작하는 자리와 블록이면 비어 있다.
    pub(super) name: &'a str,
    /// 크레이트의 번호.
    pub(super) krate: usize,
    pub(super) parent: Option<usize>,
    /// 이 자리를 담은 모듈. 모듈이면 자신이다.
    pub(super) module: usize,
    /// 바깥의 파일에서 이 자리가 나오는 차례.
    pub(super) order: usize,
    /// 이 자리에 이름을 두는 (파일, 범위). `include!`로 넣은 파일이 있으면 여럿이다.
    pub(super) parts: Vec<(usize, usize)>,
    /// 하위 모듈의 파일이 있는 디렉터리. 프로젝트 밖이면 `None`.
    pub(super) folder: Option<ProjectPath>,
    /// 모듈의 정의마다, 그 모듈의 자리.
    pub(super) modules: HashMap<DefinitionAt, Vec<usize>>,
    /// 이 자리에 이름을 두지만 읽지 않은 파일.
    pub(super) unread: Vec<UnreadFile>,
}

pub(in crate::actual_uses::rust) struct Crate<'a> {
    /// 크레이트가 시작하는 자리.
    pub(in crate::actual_uses::rust) root: usize,
    pub(in crate::actual_uses::rust) package: Option<&'a Package>,
    is_build_script: bool,
    /// 어느 크레이트에서도 `mod`로 이어지지 않아, 파일 하나를 크레이트로 보고 읽는 것인지.
    pub(in crate::actual_uses::rust) is_detached: bool,
    /// `#[macro_export]`를 붙여 크레이트의 시작 자리에 놓인 매크로와, 정의한 자리.
    pub(super) exported_macros: HashMap<&'a str, Vec<(DefinitionAt, usize)>>,
}

impl Crate<'_> {
    /// 이 크레이트에서 `name`으로 부르는 크레이트.
    pub(super) fn outside(&self, name: &str) -> Option<&Extern> {
        let package = self.package?;
        if self.is_build_script { package.build_externs.get(name) } else { package.externs.get(name) }
    }
}

/// 크레이트 하나에 들어간 파일 하나.
pub(in crate::actual_uses::rust) struct Instance {
    pub(in crate::actual_uses::rust) file: usize,
    pub(in crate::actual_uses::rust) krate: usize,
    /// 파일의 범위마다 그 자리.
    pub(in crate::actual_uses::rust) nodes: Vec<usize>,
    /// 테스트할 때만 불러오는 파일인지.
    pub(in crate::actual_uses::rust) is_test_only: bool,
}

/// `mod`를 적은 곳에서 알게 된 것.
pub(in crate::actual_uses::rust) struct ModuleNote<T> {
    pub(in crate::actual_uses::rust) file: usize,
    pub(in crate::actual_uses::rust) line: NonZeroU32,
    pub(in crate::actual_uses::rust) found: T,
    pub(in crate::actual_uses::rust) is_test_only: bool,
}

pub(in crate::actual_uses::rust) struct ModuleTree<'a> {
    project: &'a ProjectFiles,
    pub(in crate::actual_uses::rust) files: &'a [FileCode],
    numbers: HashMap<&'a ProjectPath, usize>,
    pub(in crate::actual_uses::rust) crates: Vec<Crate<'a>>,
    /// 크레이트가 시작하는 파일마다 그 자리.
    roots: HashMap<usize, usize>,
    pub(super) nodes: Vec<Node<'a>>,
    pub(in crate::actual_uses::rust) instances: Vec<Instance>,
    /// 가리키는 파일이 없는 `mod`와 그 까닭.
    pub(in crate::actual_uses::rust) missing: Vec<ModuleNote<String>>,
    /// `#[path]`로, 이름대로라면 갈 수 없는 자리의 파일을 불러온 곳.
    pub(in crate::actual_uses::rust) loaded_by_path: Vec<ModuleNote<ProjectPath>>,
    /// 코드로 불러오지만 `files`에 없는 파일. 읽지 못했거나, 확장자만 보고는 코드인지 몰라 읽지 않은 것이다.
    pub(in crate::actual_uses::rust) not_read: BTreeSet<ProjectPath>,
    /// 지금 읽고 있는 파일. 서로를 불러오는 파일에서 멈추게 한다.
    open: Vec<usize>,
    /// 테스트가 아닐 때도 불러오는 파일.
    always_loaded: HashSet<usize>,
}

/// 파일 하나를 놓을 자리.
struct Start {
    krate: usize,
    parent: Option<usize>,
    order: usize,
    directory: ModuleDirectory,
    is_test_only: bool,
}

impl<'a> ModuleTree<'a> {
    pub(in crate::actual_uses::rust) fn new(
        project: &'a ProjectFiles,
        packages: &'a ProjectPackages,
        files: &'a [FileCode],
    ) -> Self {
        let mut tree = Self {
            project,
            files,
            numbers: files.iter().enumerate().map(|(number, file)| (&file.path, number)).collect(),
            crates: Vec::new(),
            roots: HashMap::new(),
            nodes: Vec::new(),
            instances: Vec::new(),
            missing: Vec::new(),
            loaded_by_path: Vec::new(),
            not_read: BTreeSet::new(),
            open: Vec::new(),
            always_loaded: HashSet::new(),
        };
        for package in packages.iter() {
            let usual = package.library.iter().chain(package.programs.values()).chain(&package.others);
            let usual: BTreeSet<&ProjectPath> = usual.collect();
            for file in usual {
                tree.add_crate(file, Some(package), false, false);
            }
            for file in &package.build_scripts {
                tree.add_crate(file, Some(package), true, false);
            }
        }
        tree.add_detached(packages);
        tree.always_loaded = tree.instances.iter().filter(|one| !one.is_test_only).map(|one| one.file).collect();
        tree
    }

    /// 어느 크레이트에서도 닿지 않은 파일을 하나씩 크레이트로 읽는다.
    fn add_detached(&mut self, packages: &'a ProjectPackages) {
        let files = self.files;
        let mut reached: HashSet<usize> = self.instances.iter().map(|one| one.file).collect();
        let mut alone: HashMap<usize, usize> = HashMap::new();
        let mut dropped = HashSet::new();
        for (number, file) in files.iter().enumerate() {
            if reached.contains(&number) {
                continue;
            }
            let (krate, before) = (self.crates.len(), self.instances.len());
            self.add_crate(&file.path, packages.of(&file.path), false, true);
            let inside: Vec<usize> = self.instances[before..].iter().map(|one| one.file).collect();
            // 앞에서 따로 읽은 파일이 이 크레이트의 모듈이면, 그 파일은 크레이트가 시작하는 파일이 아니다.
            dropped.extend(inside.iter().filter_map(|file| alone.remove(file)));
            reached.extend(inside);
            alone.insert(number, krate);
        }
        self.instances.retain(|one| !dropped.contains(&one.krate));
    }

    fn add_crate(
        &mut self,
        file: &ProjectPath,
        package: Option<&'a Package>,
        is_build_script: bool,
        is_detached: bool,
    ) {
        let Some(&number) = self.numbers.get(file) else {
            self.not_read.insert(file.clone());
            return;
        };
        let krate = self.crates.len();
        self.crates.push(Crate { root: 0, package, is_build_script, is_detached, exported_macros: HashMap::new() });
        let directory = ModuleDirectory::beside(file);
        let start = Start { krate, parent: None, order: 0, directory, is_test_only: false };
        if let Some(root) = self.add_file(number, start, None) {
            self.crates[krate].root = root;
            self.roots.entry(number).or_insert(root);
        }
    }

    /// `file`에서 시작하는 라이브러리 크레이트의 자리. 읽지 못한 파일이면 `None`.
    pub(super) fn library_root(&self, file: &ProjectPath) -> Option<usize> {
        self.roots.get(self.numbers.get(file)?).copied()
    }

    fn add_node(&mut self, krate: usize, parent: Option<usize>, order: usize, is_block: bool) -> usize {
        let number = self.nodes.len();
        self.nodes.push(Node {
            name: "",
            krate,
            parent,
            module: parent.filter(|_| is_block).map_or(number, |outer| self.nodes[outer].module),
            order,
            parts: Vec::new(),
            folder: None,
            modules: HashMap::new(),
            unread: Vec::new(),
        });
        number
    }

    /// 파일의 범위마다 자리를 만들고, 파일의 모듈이 놓인 자리를 돌려준다. `into`가 있으면 파일의 모듈을 새로 만들지 않고 그
    /// 자리에 더한다. 이미 읽고 있는 파일이면 `None`.
    fn add_file(&mut self, file: usize, start: Start, into: Option<usize>) -> Option<usize> {
        if self.open.contains(&file) {
            return None;
        }
        self.open.push(file);
        let code = &self.files[file];
        let mut nodes: Vec<usize> = Vec::with_capacity(code.scopes.len());
        for (index, scope) in code.scopes.iter().enumerate() {
            let node = match (scope.parent, into) {
                (None, Some(node)) => node,
                (None, None) => self.add_node(start.krate, start.parent, start.order, false),
                (Some(outer), _) => self.add_node(start.krate, Some(nodes[outer]), scope.order, scope.is_block),
            };
            self.nodes[node].parts.push((file, index));
            nodes.push(node);
        }
        let mut directories: Vec<Option<ModuleDirectory>> = vec![None; code.scopes.len()];
        directories[0] = Some(start.directory);
        for (index, scope) in code.scopes.iter().enumerate() {
            let outer = scope.parent.and_then(|outer| directories[outer].clone());
            let in_block = || outer.map(ModuleDirectory::in_block);
            let Some(directory) = directories[index].clone().or_else(in_block) else { continue };
            if scope.parent.is_some() || into.is_none() {
                self.nodes[nodes[index]].folder = directory.for_names();
            }
            for (number, definition) in scope.definitions.iter().enumerate() {
                let at = DefinitionAt { file, scope: index, index: number };
                match &definition.kind {
                    DefinitionKind::Module { scope: inner, directory: written, .. } => {
                        directories[*inner] = Some(directory.inside(&definition.name, written.as_deref()));
                        self.nodes[nodes[*inner]].name = &definition.name;
                        self.nodes[nodes[index]].modules.insert(at, vec![nodes[*inner]]);
                    }
                    DefinitionKind::FileModule(module) => {
                        let start = Start {
                            krate: start.krate,
                            parent: Some(nodes[index]),
                            order: definition.order,
                            directory: directory.clone(),
                            is_test_only: start.is_test_only || definition.is_test_only,
                        };
                        let found = self.add_file_module(file, definition, module, &start);
                        for module in &found {
                            self.nodes[*module].name = &definition.name;
                        }
                        self.nodes[nodes[index]].modules.insert(at, found);
                    }
                    DefinitionKind::Macro { is_exported: true } => {
                        let exported = self.crates[start.krate].exported_macros.entry(&definition.name).or_default();
                        exported.push((at, nodes[index]));
                    }
                    _ => {}
                }
            }
            self.include(file, scope, nodes[index], start.krate, start.is_test_only);
            directories[index] = Some(directory);
        }
        self.instances.push(Instance {
            file,
            krate: start.krate,
            nodes: nodes.clone(),
            is_test_only: start.is_test_only,
        });
        self.open.pop();
        nodes.first().copied()
    }

    /// `include!`로 넣은 파일을 `node`에 더한다. 그 파일의 정의는 `node`의 것이 되고, 그 코드는 `node`에서 보이는 이름을 쓴다.
    fn include(&mut self, file: usize, scope: &Scope, node: usize, krate: usize, is_test_only: bool) {
        for one in &scope.included {
            let path = self.loaded(&one.file, file, krate).filter(|path| self.project.has_file(path));
            if let Some((path, &number)) = path.as_ref().and_then(|path| Some((path, self.numbers.get(path)?))) {
                let directory = ModuleDirectory::beside(path);
                let start = Start { krate, parent: None, order: one.order, directory, is_test_only };
                self.add_file(number, start, Some(node));
                continue;
            }
            self.not_read.extend(path.clone());
            if one.defines {
                let includer = || UnreadFile::outside_project(&self.files[file].path);
                let unread = path.map_or_else(includer, |path| UnreadFile::new(self.project, path));
                self.nodes[node].unread.push(unread);
            }
        }
    }

    /// `file`에서 불러오는 파일의 경로. 프로젝트 밖이거나, 코드만 읽어서는 알 수 없으면 `None`.
    pub(in crate::actual_uses::rust) fn loaded(
        &self,
        loaded: &LoadedFile,
        file: usize,
        krate: usize,
    ) -> Option<ProjectPath> {
        let package = self.crates[krate].package;
        match loaded {
            LoadedFile::Beside(path) => self.files[file].path.parent()?.join_loosely(path),
            LoadedFile::InPackage(path) => package?.directory.join_loosely(path),
            LoadedFile::Program(name) => package?.programs.get(name).cloned(),
            LoadedFile::Unknown(_) => None,
        }
    }

    /// `file`에 적은 `mod 이름;`이 가리키는 모듈의 자리.
    fn add_file_module(
        &mut self,
        file: usize,
        definition: &Definition,
        module: &FileModule,
        start: &Start,
    ) -> Vec<usize> {
        let (line, is_test_only) = (definition.line, start.is_test_only);
        let mut tried = Vec::new();
        let mut found = Vec::new();
        let mut reached = Vec::new();
        for written in &module.paths {
            let Some(path) = start.directory.written(written) else {
                tried.push(format!("`{written}`"));
                continue;
            };
            tried.push(format!("`{path}`"));
            if self.add_module_at(&path, &ModuleDirectory::beside(&path), start, &mut found) {
                reached.push(path);
            }
        }
        if module.by_name {
            let places = start.directory.by_name(&definition.name);
            tried.extend(places.iter().map(|(path, _)| format!("`{path}`")));
            // 두 자리에 모두 있으면 컴파일되지 않으므로, 찾았으면 나머지는 보지 않는다.
            let mut places = places.into_iter();
            let place = places.find(|(path, directory)| self.add_module_at(path, directory, start, &mut found));
            reached.extend(place.map(|(path, _)| path));
        }
        if reached.is_empty() {
            let tried = if tried.is_empty() {
                "its directory is outside the project".to_owned()
            } else {
                format!("tried {}", tried.join(", "))
            };
            let reason = format!("`mod {};` leads to no file in the project ({tried})", definition.name);
            self.missing.push(ModuleNote { file, line, found: reason, is_test_only });
        }
        let moved = reached.into_iter().filter(|path| !start.directory.reaches_by_name(path));
        self.loaded_by_path.extend(moved.map(|found| ModuleNote { file, line, found, is_test_only }));
        found
    }

    /// `path`에 있는 모듈의 자리를 `found`에 더한다. 파일이 있으면 참을 돌려준다. 이미 읽고 있는 파일이면 더하지 않는다.
    fn add_module_at(
        &mut self,
        path: &ProjectPath,
        directory: &ModuleDirectory,
        start: &Start,
        found: &mut Vec<usize>,
    ) -> bool {
        if let Some(&number) = self.numbers.get(path) {
            found.extend(self.add_file(number, Start { directory: directory.clone(), ..*start }, None));
            return true;
        }
        let is_unread = self.project.has_file(path);
        if is_unread {
            let node = self.add_node(start.krate, start.parent, start.order, false);
            self.nodes[node].unread.push(UnreadFile::new(self.project, path.clone()));
            self.not_read.insert(path.clone());
            found.push(node);
        }
        is_unread
    }

    pub(in crate::actual_uses::rust) fn definition(&self, at: DefinitionAt) -> &'a Definition {
        &self.files[at.file].scopes[at.scope].definitions[at.index]
    }

    /// `file`이 테스트할 때만 불러오는 코드인지.
    pub(in crate::actual_uses::rust) fn is_only_for_tests(&self, file: &ProjectPath) -> bool {
        self.numbers.get(file).is_some_and(|number| !self.always_loaded.contains(number))
    }

    /// `node`에 이름을 두는 범위.
    pub(super) fn scopes(&self, node: usize) -> impl Iterator<Item = (usize, usize, &'a Scope)> {
        self.nodes[node].parts.iter().map(|(file, scope)| (*file, *scope, &self.files[*file].scopes[*scope]))
    }

    /// `file`이 다른 파일의 모듈을 이어 주는지. 읽지 못한 파일이면 거짓이다.
    pub(in crate::actual_uses::rust) fn leads_to_files(&self, file: &ProjectPath) -> bool {
        let scopes = self.numbers.get(file).into_iter().flat_map(|number| &self.files[*number].scopes);
        scopes.flat_map(|scope| &scope.definitions).any(|one| matches!(one.kind, DefinitionKind::FileModule(_)))
    }

    /// 모듈이 적힌 파일.
    pub(in crate::actual_uses::rust) fn file_of(&self, module: usize) -> Option<&ProjectPath> {
        let node = &self.nodes[module];
        let read = node.parts.first().map(|(file, _)| &self.files[*file].path);
        read.or_else(|| node.unread.first().map(UnreadFile::path))
    }
}
