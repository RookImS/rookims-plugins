//! 프로젝트의 Python 파일을 모듈의 이름으로 찾는다.

use std::collections::{BTreeSet, HashMap, HashSet};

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

/// 이름 하나의 모듈을 바로 담은 디렉터리. 그 이름을 불러올 때 기준으로 삼을 만한 곳이다.
#[derive(Clone)]
pub(super) struct Holder {
    pub(super) directory: ProjectPath,
    /// 그 디렉터리에 `__init__.py`가 있는지. 패키지의 안은 보통 기준이 아니다.
    pub(super) is_package: bool,
    pub(super) module: Module,
}

/// 프로젝트의 Python 파일을 모듈의 이름으로 찾는 색인.
pub(in crate::actual_uses::python) struct ModuleFiles {
    files: BTreeSet<ProjectPath>,
    /// 디렉터리마다, 바로 있는 모듈의 이름과 모듈.
    children: HashMap<ProjectPath, HashMap<String, Module>>,
    /// 최상위 이름마다, 그 이름의 모듈을 바로 담은 디렉터리.
    holders: HashMap<String, Vec<Holder>>,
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
                let holder = Holder { directory: directory.clone(), is_package, module: module.clone() };
                holders.entry(name.clone()).or_default().push(holder);
            }
        }
        // 같은 것이 여럿일 때 언제나 같은 차례로 알린다.
        for found in holders.values_mut() {
            found.sort_by(|one, other| one.directory.cmp(&other.directory));
        }
        Self { files: own, children, holders }
    }

    /// `directory`를 기준으로 `path`가 끝까지 맞으면, 거기까지 가면서 지나는 패키지의 디렉터리.
    pub(super) fn packages_through(&self, directory: &ProjectPath, path: &[String]) -> Option<Vec<ProjectPath>> {
        let mut inside = Some(directory.clone());
        let mut passed = Vec::new();
        for name in path {
            inside = submodules(&self.child(&inside?, name)?);
            passed.extend(inside.clone());
        }
        Some(passed)
    }

    /// `directory`에 `__init__.py`가 있는지.
    pub(super) fn has_package_file(&self, directory: &ProjectPath) -> bool {
        self.files.contains(&directory.file(PACKAGE_FILES[0]))
    }

    /// 이름이 `first`인 모듈 하나의 경로.
    pub(in crate::actual_uses::python) fn namesake(&self, first: &str) -> Option<&ProjectPath> {
        self.holders(first).first().map(|holder| match &holder.module {
            Module::File(path) | Module::Folder(path) => path,
        })
    }

    /// 이름이 `first`인 모듈을 바로 담은 디렉터리.
    pub(super) fn holders(&self, first: &str) -> &[Holder] {
        self.holders.get(first).map_or(&[], Vec::as_slice)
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
}

/// 하위 모듈이 있는 디렉터리. 패키지가 아닌 모듈에는 하위 모듈이 없다.
pub(in crate::actual_uses::python) fn submodules(module: &Module) -> Option<ProjectPath> {
    match module {
        Module::File(file) => file.parent().filter(|_| is_package_file(file)),
        Module::Folder(folder) => Some(folder.clone()),
    }
}

/// 타입만 적은 파일인지. Python은 이런 파일을 불러오지 않으므로, 실행할 코드는 라이브러리나 다른 언어로 만든 모듈에 있다.
pub(super) fn is_stub(file: &ProjectPath) -> bool {
    file.extension() == Some(STUB)
}

fn is_python(file: &ProjectPath) -> bool {
    matches!(file.extension(), Some("py" | "pyw" | "pyi"))
}

pub(super) fn is_package_file(file: &ProjectPath) -> bool {
    module_name(file) == "__init__"
}

fn module_name(file: &ProjectPath) -> &str {
    let name = file.file_name();
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}
