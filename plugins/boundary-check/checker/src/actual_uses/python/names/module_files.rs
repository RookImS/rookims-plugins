//! 모듈의 이름이 가리키는 파일을 찾는다.
//!
//! Python은 `sys.path`에 있는 디렉터리를 기준으로 모듈을 찾는데, 어느 디렉터리가 거기에 들어가는지는 실행하는 방법에 달려 있어 코드에
//! 나오지 않는다. 그래서 프로젝트의 디렉터리 가운데 그곳을 기준으로 하면 이름이 끝까지 맞는 곳을 찾는다.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::actual_uses::python::libraries::known_libraries::KnownLibraries;
use crate::actual_uses::python::source::bound_names::ModuleName;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 패키지를 불러올 때 실행되는 파일과, 그 타입만 적은 파일.
const PACKAGE_FILES: [&str; 2] = ["__init__.py", "__init__.pyi"];

/// 타입만 적은 파일의 확장자. 이름이 같은 코드의 옆에 두면, 타입 검사기는 그 모듈의 타입을 이 파일에서만 읽는다(typing 명세의 'Stub
/// files').
const STUB: &str = "pyi";

/// 프로젝트의 모듈 하나.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::python) enum Module {
    /// 파일로 된 모듈이나, `__init__.py`가 있는 패키지. 경로는 불러올 때 실행되는 파일이다.
    File(ProjectPath),
    /// `__init__.py`가 없는 패키지. 불러와도 실행되는 파일이 없다.
    Folder(ProjectPath),
}

/// 모듈의 이름으로 찾은 것.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::python) enum Found {
    One(Module),
    /// 맞는 곳이 여럿이라, 실행하는 방법을 알아야 하나로 정할 수 있다.
    Several(Vec<Module>),
    /// 이름의 앞부분은 프로젝트에 있는데 끝까지 맞는 곳이 없다.
    OnlyBeginning,
    Nowhere,
}

/// 이름 하나의 모듈을 바로 담은 디렉터리. 그 이름을 불러올 때 기준으로 삼을 만한 곳이다.
struct Holder {
    directory: ProjectPath,
    /// 그 디렉터리에 `__init__.py`가 있는지. 패키지의 안은 보통 기준이 아니다.
    is_package: bool,
    /// 모듈이 파일이나 `__init__.py`가 있는 패키지인지.
    is_regular: bool,
}

/// 프로젝트의 Python 파일을 모듈의 이름으로 찾는 색인.
pub(in crate::actual_uses::python) struct ModuleFiles {
    files: BTreeSet<ProjectPath>,
    /// 디렉터리마다, 바로 있는 모듈의 이름과 모듈.
    children: HashMap<ProjectPath, HashMap<String, Module>>,
    /// 최상위 이름마다, 그 이름의 모듈을 바로 담은 디렉터리.
    holders: HashMap<String, Vec<Holder>>,
    /// 패키지로 쓰인 디렉터리. `__init__.py`가 없어도 패키지일 수 있다.
    packages: HashSet<ProjectPath>,
    /// 라이브러리일 수 없는 이름을 불러올 때 기준이 된 디렉터리. 실제로 `sys.path`에 있는 곳으로 볼 수 있다.
    bases_in_use: HashSet<ProjectPath>,
}

impl ModuleFiles {
    /// 프로젝트의 Python 파일을 모두 모은다.
    pub(in crate::actual_uses::python) fn new(files: &ProjectFiles) -> Self {
        let own: BTreeSet<ProjectPath> = files.iter().filter(|file| is_python(file)).cloned().collect();
        let folders: BTreeSet<ProjectPath> = own.iter().flat_map(ProjectPath::ancestors).collect();
        let mut children: HashMap<ProjectPath, HashMap<String, Module>> = HashMap::new();
        for folder in folders {
            let Some(above) = folder.parent() else { continue };
            let package = PACKAGE_FILES.map(|name| folder.file(name)).into_iter().find(|file| own.contains(file));
            let name = folder.file_name().to_owned();
            children.entry(above).or_default().insert(name, package.map_or(Module::Folder(folder), Module::File));
        }
        // 이름이 같으면 Python처럼 패키지, 파일, 폴더의 차례로 고른다. 타입만 적은 파일은 코드를 담은 파일이 없을 때만 고른다.
        let (stubs, code): (Vec<_>, Vec<_>) =
            own.iter().filter(|file| !is_package_file(file)).partition(|file| is_stub(file));
        for file in code.into_iter().chain(stubs) {
            let siblings = children.entry(file.parent().unwrap_or_default()).or_default();
            if !matches!(siblings.get(module_name(file)), Some(Module::File(_))) {
                siblings.insert(module_name(file).to_owned(), Module::File(file.clone()));
            }
        }
        // 타입만 적은 파일뿐인 디렉터리(예: `typings/`)는 라이브러리의 타입을 적어 둔 곳이라, 거기를 기준으로 불러오지 않는다.
        let with_code: HashSet<ProjectPath> =
            own.iter().filter(|file| !is_stub(file)).flat_map(ProjectPath::ancestors).collect();
        let mut holders: HashMap<String, Vec<Holder>> = HashMap::new();
        for (directory, modules) in children.iter().filter(|(directory, _)| with_code.contains(directory)) {
            let is_package = own.contains(&directory.file(PACKAGE_FILES[0]));
            for (name, module) in modules {
                let is_regular = matches!(module, Module::File(_));
                let holder = Holder { directory: directory.clone(), is_package, is_regular };
                holders.entry(name.clone()).or_default().push(holder);
            }
        }
        // 같은 것이 여럿일 때 언제나 같은 차례로 알린다.
        for found in holders.values_mut() {
            found.sort_by(|one, other| one.directory.cmp(&other.directory));
        }
        Self { files: own, children, holders, packages: HashSet::new(), bases_in_use: HashSet::new() }
    }

    /// 파일만 보아서는 알 수 없는 것을 프로젝트의 모든 임포트에서 알아 둔다. 어느 디렉터리가 패키지로 쓰이는지와, 어느 디렉터리를
    /// 기준으로 불러오는지다.
    pub(in crate::actual_uses::python) fn learn(
        &mut self,
        imports: &[(&ProjectPath, ModuleName)],
        libraries: &KnownLibraries,
    ) {
        let (mut packages, mut bases) = (HashSet::new(), HashSet::new());
        let (mut seen, mut followed) = (HashSet::new(), HashSet::new());
        for (importer, name) in imports {
            if !seen.insert((importer.parent(), name)) {
                continue;
            }
            // 점으로 시작하는 이름은 패키지 안에서만 쓸 수 있고, 어디에서 찾을지도 정해져 있다.
            if name.level > 0 {
                let level = usize::try_from(name.level).unwrap_or(usize::MAX);
                let above: Vec<ProjectPath> = importer.ancestors().take(level).collect();
                let passed = above.last().and_then(|directory| self.packages_through(directory, &name.path));
                packages.extend(above.into_iter().chain(passed.into_iter().flatten()));
                continue;
            }
            let Some(holders) = name.path.first().and_then(|first| self.holders.get(first)) else { continue };
            // 한 낱말짜리 이름은 우연히 이름만 같은 폴더와도 맞는다.
            if name.path.len() > 1 && followed.insert(&name.path) {
                let passed = holders.iter().filter_map(|holder| self.packages_through(&holder.directory, &name.path));
                packages.extend(passed.flatten());
            }
            if !libraries.may_be(&name.path) {
                bases.extend(self.closest(importer, &name.path, |_| true).0);
            }
        }
        (self.packages, self.bases_in_use) = (packages, bases);
    }

    /// `directory`를 기준으로 `path`가 끝까지 맞으면, 거기까지 가면서 지나는 패키지의 디렉터리.
    fn packages_through(&self, directory: &ProjectPath, path: &[String]) -> Option<Vec<ProjectPath>> {
        let mut inside = Some(directory.clone());
        let mut passed = Vec::new();
        for name in path {
            inside = submodules(&self.child(&inside?, name)?);
            passed.extend(inside.clone());
        }
        Some(passed)
    }

    /// 패키지인 디렉터리인지. `__init__.py`가 없어도 패키지로 쓰이면 패키지다. 패키지의 안은 보통 기준이 아니다.
    pub(in crate::actual_uses::python) fn is_package(&self, directory: &ProjectPath) -> bool {
        self.packages.contains(directory) || self.files.contains(&directory.file(PACKAGE_FILES[0]))
    }

    /// 이름이 `first`인 모듈을 담은 디렉터리가 하나라도 있는지.
    pub(in crate::actual_uses::python) fn has_top(&self, first: &str) -> bool {
        self.holders.contains_key(first)
    }

    /// 타입만 적은 파일마다, 같은 모듈의 코드를 담은 파일. 코드가 옆에 없으면 넣지 않는다.
    pub(in crate::actual_uses::python) fn code_beside_stubs(&self) -> HashMap<&ProjectPath, &ProjectPath> {
        let (stubs, code): (Vec<_>, Vec<_>) = self.files.iter().partition(|file| is_stub(file));
        let code: HashMap<_, _> = code.into_iter().map(|file| ((file.parent(), module_name(file)), file)).collect();
        let beside = |stub: &ProjectPath| code.get(&(stub.parent(), module_name(stub))).copied();
        stubs.into_iter().filter_map(|stub| Some((stub, beside(stub)?))).collect()
    }

    /// 프로젝트의 Python 파일인지.
    pub(in crate::actual_uses::python) fn has(&self, file: &ProjectPath) -> bool {
        self.files.contains(file)
    }

    /// 읽을 파일.
    pub(in crate::actual_uses::python) fn iter(&self) -> impl Iterator<Item = &ProjectPath> {
        self.files.iter()
    }

    /// `directory`에 바로 있는 모듈.
    pub(in crate::actual_uses::python) fn child(&self, directory: &ProjectPath, name: &str) -> Option<Module> {
        self.children.get(directory)?.get(name).cloned()
    }

    /// `file`이 패키지의 `__init__.py`이면, 그 패키지의 하위 모듈 `name`.
    pub(super) fn submodule(&self, file: &ProjectPath, name: &str) -> Option<Module> {
        is_package_file(file).then(|| self.child(&file.parent()?, name)).flatten()
    }

    /// `directory`를 기준으로 `path`가 끝까지 맞는 모듈. `path`가 비었으면 그 디렉터리의 패키지다.
    pub(in crate::actual_uses::python) fn under(&self, directory: &ProjectPath, path: &[String]) -> Option<Module> {
        let Some((first, rest)) = path.split_first() else {
            let package = directory.file(PACKAGE_FILES[0]);
            return Some(if self.files.contains(&package) {
                Module::File(package)
            } else {
                Module::Folder(directory.clone())
            });
        };
        let mut module = self.child(directory, first)?;
        for name in rest {
            module = self.child(&submodules(&module)?, name)?;
        }
        Some(module)
    }

    /// `importer`에서 점 없이 적은 이름으로 불러오는 모듈. 라이브러리일 수 없는 이름에 쓴다.
    pub(in crate::actual_uses::python) fn absolute(&self, importer: &ProjectPath, path: &[String]) -> Found {
        self.closest(importer, path, |_| true).1
    }

    /// 의존 목록에도 있는 이름의 모듈. 라이브러리의 이름을 붙인 파일이나 폴더일 때가 많으므로, 프로젝트의 것으로 볼 근거가 있을 때만
    /// 찾는다.
    ///
    /// - 패키지의 안에 있으면, 그곳을 기준으로 다른 이름도 불러와야 한다.
    /// - `__init__.py`가 없는 폴더이면, 그 안의 모듈을 불러오는 곳이 있어야 한다. Python은 그런 폴더보다 설치한 라이브러리를 먼저 고른다.
    /// - 타입만 적은 파일이면 라이브러리의 타입을 적어 둔 것이다. Python은 그런 파일을 불러오지 않는다.
    pub(in crate::actual_uses::python) fn beside_library(&self, importer: &ProjectPath, path: &[String]) -> Found {
        let is_base =
            |holder: &Holder| !self.is_package(&holder.directory) || self.bases_in_use.contains(&holder.directory);
        let is_ours = |holder: &Holder| match path.first().and_then(|first| self.child(&holder.directory, first)) {
            Some(Module::Folder(folder)) => self.packages.contains(&folder),
            Some(Module::File(file)) => !is_stub(&file),
            None => false,
        };
        self.closest(importer, path, |holder| is_base(holder) && is_ours(holder)).1
    }

    /// 표준 라이브러리와 이름이 같은 모듈. 다른 이름도 그 디렉터리를 기준으로 불러오는 곳이 있을 때만 프로젝트의 것이다.
    /// 예를 들어 `app/logging/`이 있어도, 프로젝트 디렉터리를 기준으로만 불러오면 `import logging`은 표준 라이브러리다.
    pub(in crate::actual_uses::python) fn shadowing(&self, importer: &ProjectPath, path: &[String]) -> Found {
        self.closest(importer, path, |holder| holder.is_regular && self.bases_in_use.contains(&holder.directory)).1
    }

    /// `accepts`가 받아들이는 곳 가운데 기준으로 삼기에 가장 알맞은 디렉터리와, 그곳을 기준으로 찾은 모듈. 똑같이 알맞은 곳이 여럿이면
    /// 고르지 않는다.
    fn closest(
        &self,
        importer: &ProjectPath,
        path: &[String],
        accepts: impl Fn(&Holder) -> bool,
    ) -> (Option<ProjectPath>, Found) {
        let above: Vec<ProjectPath> = importer.ancestors().collect();
        let mut ranked: BTreeMap<_, Vec<&ProjectPath>> = BTreeMap::new();
        let holders = path.first().and_then(|first| self.holders.get(first)).into_iter().flatten();
        for Holder { directory, is_package, is_regular } in holders.filter(|holder| accepts(holder)) {
            let is_above = above.contains(directory);
            let shared = if is_above { 0 } else { above.iter().filter(|one| one.contains(directory)).count() };
            ranked.entry((!is_package, is_above, shared, *is_regular)).or_default().push(directory);
        }
        // 패키지가 아닌 파일이 자기 이름을 불러오면, 자기가 아니라 이름이 같은 다른 것을 불러오는 것이다.
        let itself = (path.len() == 1 && !is_package_file(importer)).then(|| Module::File(importer.clone()));
        for bases in ranked.into_values().rev() {
            let matching = bases.into_iter().filter_map(|base| Some((base.clone(), self.under(base, path)?)));
            let mut found: Vec<_> = matching.filter(|(_, module)| Some(module) != itself.as_ref()).collect();
            if found.len() > 1 {
                return (None, Found::Several(found.into_iter().map(|(_, module)| module).collect()));
            }
            if let Some((base, module)) = found.pop() {
                return (Some(base), Found::One(module));
            }
        }
        let has_beginning = path.len() > 1 && path.first().is_some_and(|first| self.has_top(first));
        (None, if has_beginning { Found::OnlyBeginning } else { Found::Nowhere })
    }
}

/// 하위 모듈이 있는 디렉터리. 패키지가 아닌 모듈에는 하위 모듈이 없다.
pub(in crate::actual_uses::python) fn submodules(module: &Module) -> Option<ProjectPath> {
    match module {
        Module::File(file) => file.parent().filter(|_| is_package_file(file)),
        Module::Folder(folder) => Some(folder.clone()),
    }
}

/// 타입만 적은 파일인지. Python은 이런 파일을 불러오지 않으므로, 실행할 코드는 라이브러리나 다른 언어로 만든 모듈에 있다.
fn is_stub(file: &ProjectPath) -> bool {
    file.extension() == Some(STUB)
}

fn is_python(file: &ProjectPath) -> bool {
    matches!(file.extension(), Some("py" | "pyw" | "pyi"))
}

fn is_package_file(file: &ProjectPath) -> bool {
    module_name(file) == "__init__"
}

fn module_name(file: &ProjectPath) -> &str {
    let name = file.file_name();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}
