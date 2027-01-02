//! 이름이 정의된 파일을 찾는다. 다른 파일이 다시 내보낸 이름이면, 정의한 파일이 나올 때까지 따라간다(규칙 3절).

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};

use crate::actual_uses::python::libraries::known_libraries::{KnownLibraries, is_standard};
use crate::actual_uses::python::names::exports::Exported;
use crate::actual_uses::python::names::import_bases::{Found, ImportBases};
use crate::actual_uses::python::names::module_files::{Module, ModuleFiles, submodules};
use crate::actual_uses::python::source::bound_names::{BoundNames, ModuleName, Origin, is_dunder};
use crate::actual_uses::python::source::outline::Outline;
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 설치 도구가 라이브러리의 옆에 남기는 기록의 이름이 끝나는 글. `*.egg-info`는 프로젝트 자신을 설치할 때도 생기므로 넣지 않는다.
const INSTALL_RECORD: &str = ".dist-info";

/// 이름이 가리키는 것.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::actual_uses::python) enum Target {
    /// 프로젝트의 파일에 정의된 이름.
    Defined {
        file: ProjectPath,
        name: String,
        /// `def`나 `class`로 정의했는지. 아니면 값이다.
        is_code: bool,
    },
    /// 프로젝트의 모듈.
    Module(Module),
    /// 라이브러리의 모듈이나, 거기에서 가져온 이름. 불러오는 이름을 점으로 이은 글이다.
    Library(String),
    /// 프로젝트에도, 표준 라이브러리에도, 의존 목록에도 없는 최상위 이름.
    Unlisted(String),
    /// 찾지 못한 것.
    Unknown {
        reason: String,
        /// 이름이 어디에서 왔는지는 몰라도, 코드가 지정한 것이 확실한 파일.
        file: Option<ProjectPath>,
    },
}

/// 프로젝트의 파일에 정의한 이름. 클래스의 안에 정의했으면 클래스의 이름부터 점으로 잇는다(예: `Order.Status`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::python) struct DefinedName {
    pub(in crate::actual_uses::python) file: ProjectPath,
    pub(in crate::actual_uses::python) path: String,
}

/// 여러 파일을 함께 보아야 아는 것. 이름이 정의된 곳을 답한다.
pub(in crate::actual_uses::python) struct Definitions<'a> {
    files: &'a ProjectFiles,
    modules: &'a ModuleFiles,
    libraries: &'a KnownLibraries,
    bases: ImportBases<'a>,
    /// 읽은 파일마다 모듈의 범위에서 묶은 이름.
    pub(super) names: &'a HashMap<ProjectPath, BoundNames>,
    sources: HashMap<&'a ProjectPath, (&'a SourceFile, Outline<'a>)>,
    /// (불러오는 파일, 점 없이 적은 이름)마다 찾은 것. 이름이 같은 모듈이 프로젝트에 없으면 같은 디렉터리의 파일에서는 언제나 같은 것을
    /// 가리키므로, 파일 대신 디렉터리로 적어 한 번만 찾는다.
    found: RefCell<HashMap<(ProjectPath, String), Target>>,
    /// 디렉터리마다 디스크에 있는 이름. 파일마다 디스크를 다시 읽지 않게 한다.
    on_disk: RefCell<HashMap<ProjectPath, BTreeSet<String>>>,
    /// 파일마다 `__all__`로 내보내는 이름. 쓰는 이름마다 다시 따라가지 않게 한다.
    pub(super) exported: RefCell<HashMap<ProjectPath, Exported>>,
}

/// 따라가는 동안 이미 본 이름. 서로를 불러오는 모듈에서 끝없이 돌지 않게 한다.
type Seen = BTreeSet<(Module, String)>;

impl<'a> Definitions<'a> {
    /// `sources`는 읽은 파일이고, `names`는 그 파일마다 모듈의 범위에서 묶은 이름이다.
    pub(in crate::actual_uses::python) fn new(
        files: &'a ProjectFiles,
        modules: &'a ModuleFiles,
        libraries: &'a KnownLibraries,
        bases: ImportBases<'a>,
        names: &'a HashMap<ProjectPath, BoundNames>,
        sources: &'a [SourceFile],
    ) -> Self {
        let sources = sources.iter().map(|one| (&one.path, (one, Outline::of(one.body())))).collect();
        let (found, on_disk, exported) = (RefCell::default(), RefCell::default(), RefCell::default());
        Self { files, modules, libraries, bases, names, sources, found, on_disk, exported }
    }

    /// `importer`에 적은 모듈의 이름이 가리키는 것.
    pub(in crate::actual_uses::python) fn module(&self, importer: &ProjectPath, name: &ModuleName) -> Target {
        let text = name.path.join(".");
        if name.level > 0 {
            let above = usize::try_from(name.level - 1).unwrap_or(usize::MAX);
            let directory = importer.ancestors().nth(above);
            let found = directory.and_then(|directory| self.modules.under(&directory, &name.path));
            let dots = ".".repeat(above.saturating_add(1).min(8));
            return found.map_or_else(|| not_in_project(&format!("{dots}{text}")), Target::Module);
        }
        let Some(first) = name.path.first() else { return not_in_project(&text) };
        let from = if self.modules.has_top(first) { importer.clone() } else { importer.parent().unwrap_or_default() };
        let key = (from, text);
        if let Some(found) = self.found.borrow().get(&key) {
            return found.clone();
        }
        let found = self.absolute(importer, &name.path, first, &key.1);
        self.found.borrow_mut().insert(key, found.clone());
        found
    }

    /// 점 없이 적은 이름 `path`가 가리키는 프로젝트의 모듈. 하나로 정할 수 없으면 `None`.
    pub(in crate::actual_uses::python) fn own_module(&self, importer: &ProjectPath, path: &[String]) -> Option<Module> {
        match self.bases.find(importer, path) {
            Found::One(module) => Some(module),
            Found::Several(_) | Found::OnlyBeginning | Found::Nowhere => None,
        }
    }

    /// 글로 적은 이름 `path`가 가리킬 수 있는 프로젝트의 모듈. `own_module`과 달리, 무엇을 기준으로 적은 이름인지 알 수 없는 것까지
    /// 찾는다.
    pub(in crate::actual_uses::python) fn perhaps_module(
        &self,
        importer: &ProjectPath,
        path: &[String],
    ) -> Option<Module> {
        self.bases.find_anywhere(importer, path)
    }

    /// `importer`에서 불러오는 `path`와 이름이 같아, 그것을 가리키는지 확인해 보아야 하는 프로젝트의 모듈.
    pub(in crate::actual_uses::python) fn namesakes(&self, importer: &ProjectPath, path: &[String]) -> Vec<Module> {
        self.bases.namesakes(importer, path)
    }

    /// 점 없이 적은 이름이 가리키는 것. `text`는 `path`를 점으로 이은 글, `first`는 그 첫 이름이다.
    fn absolute(&self, importer: &ProjectPath, path: &[String], first: &str, text: &str) -> Target {
        let found = self.bases.find(importer, path);
        match found {
            Found::One(module) => Target::Module(module),
            Found::Several(modules) => unknown(format!("`{text}` can be any of {}", listed(&modules))),
            Found::OnlyBeginning | Found::Nowhere => match self.left_out(importer, path, first) {
                Some(module) => Target::Module(module),
                None if self.rest_is_library(importer, path) => Target::Library(text.to_owned()),
                None if found == Found::Nowhere => Target::Unlisted(first.to_owned()),
                None if self.bases.has_module(path) => {
                    unknown(format!("the module `{text}` in the project does not have the names taken from it"))
                }
                None => not_in_project(text),
            },
        }
    }

    /// 프로젝트에 통째로는 없는 `path`가 라이브러리의 것인지.
    ///
    /// Python은 앞부분을 찾은 패키지 안에서만 나머지를 찾으므로, 앞부분이 프로젝트의 것이면 라이브러리일 수 없다. 다만 `__init__.py`가
    /// 없는 패키지는 라이브러리와 나눠 쓰는 것일 수 있다.
    fn rest_is_library(&self, importer: &ProjectPath, path: &[String]) -> bool {
        let beginnings = (1..path.len()).rev().map(|length| (length, self.bases.find(importer, &path[..length])));
        match beginnings.into_iter().find(|(_, found)| matches!(found, Found::One(_) | Found::Several(_))) {
            Some((length, Found::One(Module::Folder(folder)))) => self.library_part(&folder, &path[length]).is_some(),
            Some(_) => false,
            None => self.libraries.kind(path).is_some(),
        }
    }

    /// `folder`에 없는 `name`이 라이브러리의 것이면, 그것을 불러오는 이름. `__init__.py`가 없는 패키지는 여러 곳에 나눠 둘 수 있어,
    /// 프로젝트에 없는 부분이 의존 목록에 나오면 라이브러리다. 불러오는 이름이 경로의 어디부터인지는 정해져 있지 않으므로 차례로 본다.
    fn library_part(&self, folder: &ProjectPath, name: &str) -> Option<String> {
        let place = folder.join(name).ok()?.to_string();
        let path: Vec<String> = place.split('/').map(str::to_owned).collect();
        let names = (0..path.len().saturating_sub(1)).rev().map(|start| &path[start..]);
        names.into_iter().find(|names| self.libraries.lists_whole(names)).map(|names| names.join("."))
    }

    /// `module`의 `name`이 가리키는 것. 조건에 따라 다르게 묶는 이름이면 여럿이다.
    pub(in crate::actual_uses::python) fn member(&self, module: &Module, name: &str) -> BTreeSet<Target> {
        self.find(module, name, &mut Seen::new())
    }

    /// `file`에 적은 임포트가 묶은 것. `name`은 묶은 이름이다.
    pub(in crate::actual_uses::python) fn imported(
        &self,
        file: &ProjectPath,
        name: &str,
        origin: &Origin,
    ) -> BTreeSet<Target> {
        self.follow(file, name, origin, &mut Seen::new())
    }

    /// 읽은 파일의 모듈 범위에서 묶은 이름.
    pub(in crate::actual_uses::python) fn names(&self, file: &ProjectPath) -> Option<&BoundNames> {
        self.names.get(file)
    }

    /// 읽은 파일과, 거기에 정의한 것.
    pub(in crate::actual_uses::python) fn source(&self, file: &ProjectPath) -> Option<(&'a SourceFile, &Outline<'a>)> {
        self.sources.get(file).map(|(source, outline)| (*source, outline))
    }

    fn find(&self, module: &Module, name: &str, seen: &mut Seen) -> BTreeSet<Target> {
        if !seen.insert((module.clone(), name.to_owned())) {
            return BTreeSet::new();
        }
        let file = match module {
            Module::File(file) => file,
            Module::Folder(folder) => {
                let child = self.modules.child(folder, name).map(Target::Module);
                let library = || self.library_part(folder, name).map(Target::Library);
                return [child.or_else(library).unwrap_or_else(|| undefined(name, module))].into();
            }
        };
        let Some(names) = self.names.get(file) else {
            return [self.in_unread_file(file, name)].into();
        };
        let mut found = BTreeSet::new();
        for origin in names.get(name).unwrap_or_default() {
            found.extend(self.follow(file, name, origin, seen));
        }
        if found.is_empty() {
            found = self.unnamed(file, &names.stars, name, seen);
        }
        if found.is_empty() {
            found.insert(if names.get("__getattr__").is_some() {
                let reason = format!("`{file}` decides at run time what `{name}` is");
                Target::Unknown { reason, file: Some(file.clone()) }
            } else if is_dunder(name) {
                Target::Defined { file: file.clone(), name: name.to_owned(), is_code: false }
            } else {
                undefined(name, module)
            });
        }
        found
    }

    fn follow(&self, file: &ProjectPath, name: &str, origin: &Origin, seen: &mut Seen) -> BTreeSet<Target> {
        let here = |is_code| Target::Defined { file: file.clone(), name: name.to_owned(), is_code };
        match origin {
            Origin::Code => [here(true)].into(),
            Origin::Value => [here(false)].into(),
            Origin::Module(module) => [self.module(file, module)].into(),
            Origin::Member { from, name } => {
                let from = self.module(file, from);
                match self.own_submodule(file, &from, name) {
                    Some(module) => [Target::Module(module)].into(),
                    None => self.step(from, name, seen),
                }
            }
            Origin::Alias { names, .. } => {
                let mut targets = self.find(&Module::File(file.clone()), &names[0], seen);
                for attribute in &names[1..] {
                    targets = targets.into_iter().flat_map(|target| self.step(target, attribute, seen)).collect();
                }
                // 다른 파일의 함수나 클래스에 이름만 새로 붙인 것은 다시 내보낸 것이다. 그 밖의 것은 이 파일이 정의한 값이다.
                let is_reexport = |target: &Target| match target {
                    Target::Module(_) => true,
                    Target::Defined { file: defined, is_code, .. } => *is_code && defined != file,
                    Target::Library(_) | Target::Unlisted(_) | Target::Unknown { .. } => false,
                };
                targets.retain(is_reexport);
                if targets.is_empty() { [here(false)].into() } else { targets }
            }
        }
    }

    /// 패키지의 파일 `file`이 자기 하위 모듈에 다른 이름만 붙인 것이면(예: `from . import calc as _calc`) 그 하위 모듈. 붙인 이름은, 하위
    /// 모듈의 이름을 나중에 `import *`로 다시 묶어도 그대로다.
    fn own_submodule(&self, file: &ProjectPath, from: &Target, name: &str) -> Option<Module> {
        let is_own = matches!(from, Target::Module(Module::File(from)) if from == file);
        let is_named = self.names(file).is_some_and(|names| names.get(name).is_some());
        self.modules.submodule(file, name).filter(|_| is_own && !is_named)
    }

    /// `target`의 속성 `name`이 가리키는 것. 값의 속성은 이름을 따라가서 알 수 있는 것이 아니므로 그 값 그대로 둔다.
    fn step(&self, target: Target, name: &str, seen: &mut Seen) -> BTreeSet<Target> {
        match target {
            Target::Module(module) => self.find(&module, name, seen),
            Target::Library(library) => [Target::Library(format!("{library}.{name}"))].into(),
            other => [other].into(),
        }
    }

    /// `file`의 값 `name`이 라이브러리의 것에 이름만 새로 붙인 것이면(예: `load = importlib.import_module`), 그 라이브러리의 이름.
    pub(in crate::actual_uses::python) fn library_behind(&self, file: &ProjectPath, name: &str) -> Option<String> {
        let origins = self.names.get(file)?.get(name)?.iter();
        let aliases =
            origins.filter_map(|origin| if let Origin::Alias { names, .. } = origin { Some(names) } else { None });
        let library = |target| if let Target::Library(library) = target { Some(library) } else { None };
        aliases.flat_map(|names| self.in_module(file, names)).find_map(library)
    }

    /// `file`의 모듈 범위에서, 점으로 이은 `names`가 가리키는 것.
    pub(in crate::actual_uses::python) fn in_module(&self, file: &ProjectPath, names: &[String]) -> BTreeSet<Target> {
        self.attributes(Target::Module(Module::File(file.clone())), names)
    }

    /// 모듈을 가리키는 `target`에서 속성을 차례로 따라간다. 모듈이 아닌 것에 닿으면 거기에서 멈춘다.
    pub(in crate::actual_uses::python) fn attributes(&self, target: Target, names: &[String]) -> BTreeSet<Target> {
        let mut targets: BTreeSet<Target> = [target].into();
        for name in names {
            targets = targets.into_iter().flat_map(|one| self.step(one, name, &mut Seen::new())).collect();
        }
        targets
    }

    /// `file`에 적었지만 이름을 밝혀 묶은 범위가 없는 `name`이 가리키는 것. `stars`는 거기에서 볼 수 있는 `import *`의 모듈이다.
    pub(in crate::actual_uses::python) fn unbound<'n>(
        &self,
        file: &ProjectPath,
        stars: impl IntoIterator<Item = &'n ModuleName>,
        name: &str,
    ) -> BTreeSet<Target> {
        self.unnamed(file, stars, name, &mut Seen::new())
    }

    /// `file`이 이름을 밝히지 않고 묶은 `name`이 가리키는 것. 패키지의 하위 모듈이거나, `import *`로 가져온 모듈이 내보내는 이름이다. 하위
    /// 모듈을 불러오면 Python이 그 이름을 패키지에 묶는다.
    ///
    /// 둘의 이름이 같으면 나중에 묶은 것이 남는다. 하위 모듈의 안에서 가져온 것은 언제나 하위 모듈을 불러온 다음에 묶이므로 그것을 고른다. 다른
    /// 모듈에서 가져온 것은 어느 쪽이 나중인지 여기에서 알 수 없어 하위 모듈을 고른다.
    fn unnamed<'n>(
        &self,
        file: &ProjectPath,
        stars: impl IntoIterator<Item = &'n ModuleName>,
        name: &str,
        seen: &mut Seen,
    ) -> BTreeSet<Target> {
        let submodule = self.modules.submodule(file, name);
        let is_last = |module: &Module| submodule.as_ref().is_none_or(|submodule| submodule.contains(module));
        let mut found = BTreeSet::new();
        let mut from_libraries = BTreeSet::new();
        for star in stars {
            match self.module(file, star) {
                Target::Module(module) if is_last(&module) && self.exports(&module, name) => {
                    let targets = self.find(&module, name, seen).into_iter();
                    found.extend(targets.filter(|target| !matches!(target, Target::Unknown { .. })));
                }
                Target::Library(library) => {
                    from_libraries.insert(Target::Library(format!("{library}.{name}")));
                }
                _ => {}
            }
        }
        match submodule {
            Some(module) if found.is_empty() => [Target::Module(module)].into(),
            None if found.is_empty() => from_libraries,
            _ => found,
        }
    }

    /// 버전 관리에서 뺀 파일(예: 생성한 코드)은 목록에 없지만 디스크에 있을 수 있다. 위쪽 디렉터리를 기준으로, 패키지가
    /// 아닌 곳부터 찾아본다.
    ///
    /// 라이브러리를 코드 옆에 설치해 두고 버전 관리에서 빼기도 한다(예: `pip install --target`). 의존 목록에 있는 이름이고 그 디렉터리에
    /// 설치한 기록이 있으면 그런 것이므로 찾지 않는다. 표준 라이브러리의 이름도 찾지 않는다.
    fn left_out(&self, importer: &ProjectPath, path: &[String], first: &str) -> Option<Module> {
        if is_standard(first) {
            return None;
        }
        let is_listed = self.libraries.lists(path);
        let (path, as_file) = (path.join("/"), format!("{first}.py"));
        let mut on_disk = self.on_disk.borrow_mut();
        let (packages, others): (Vec<_>, Vec<_>) = importer.ancestors().partition(|base| self.bases.is_package(base));
        let bases = others.into_iter().chain(packages).filter(|base| {
            let names = on_disk.entry(base.clone()).or_insert_with(|| self.files.names_in(base));
            let is_there = names.contains(first) || names.contains(&as_file);
            is_there && !(is_listed && names.iter().any(|name| name.ends_with(INSTALL_RECORD)))
        });
        let places = bases.flat_map(|base| {
            [format!("{path}.py"), format!("{path}/__init__.py")]
                .into_iter()
                .filter_map(move |file| base.join(&file).ok())
        });
        places.into_iter().find(|file| !self.modules.has(file) && self.files.has_file(file)).map(Module::File)
    }

    /// 읽지 않은 파일의 이름. 버전 관리에서 뺀 파일이면 거기에 정의된 것으로 본다.
    fn in_unread_file(&self, file: &ProjectPath, name: &str) -> Target {
        if self.modules.has(file) {
            let reason = format!("`{file}` could not be read, so where `{name}` is defined is unknown");
            Target::Unknown { reason, file: Some(file.clone()) }
        } else {
            Target::Defined { file: file.clone(), name: name.to_owned(), is_code: true }
        }
    }
}

fn unknown(reason: String) -> Target {
    Target::Unknown { reason, file: None }
}

fn not_in_project(module: &str) -> Target {
    unknown(format!("the module `{module}` is not in the project"))
}

/// `module`에 `name`이 없다. 패키지이면 `name`이 그 안의 없어진 모듈일 수도 있어, 패키지의 파일을 쓴 것인지 알 수 없다.
fn undefined(name: &str, module: &Module) -> Target {
    let (Module::File(place) | Module::Folder(place)) = module;
    let file = submodules(module).is_none().then(|| place.clone());
    Target::Unknown { reason: format!("`{name}` is not defined in `{place}`"), file }
}

pub(in crate::actual_uses::python) fn listed(modules: &[Module]) -> String {
    let place = |module: &Module| {
        let (Module::File(place) | Module::Folder(place)) = module;
        format!("`{place}`")
    };
    modules.iter().map(place).collect::<Vec<_>>().join(", ")
}
