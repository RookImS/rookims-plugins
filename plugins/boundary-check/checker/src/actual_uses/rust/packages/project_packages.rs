//! 프로젝트의 패키지마다 크레이트가 어느 파일에서 시작하고, 어느 크레이트의 이름을 쓸 수 있는지 안다.

use std::collections::{BTreeMap, BTreeSet};

use crate::actual_uses::rust::packages::manifest::{
    BuildScript, Dependencies, Dependency, Inherited, Manifest, PackageTable, TargetTable,
};
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

const MANIFEST_FILE: &str = "Cargo.toml";
const LIBRARY_FILE: &str = "src/lib.rs";
const PROGRAM_FILE: &str = "src/main.rs";
const PROGRAMS_FOLDER: &str = "src/bin";
const TESTS_FOLDER: &str = "tests";
const EXAMPLES_FOLDER: &str = "examples";
const BENCHES_FOLDER: &str = "benches";
const BUILD_SCRIPT_FILE: &str = "build.rs";
/// `edition`을 적지 않은 패키지의 에디션이자, `use`의 경로를 크레이트의 시작 파일에서부터 읽는 에디션.
const FIRST_EDITION: &str = "2015";

/// 코드에서 크레이트를 부르는 이름이 가리키는 것.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::actual_uses::rust) enum Extern {
    /// 프로젝트의 라이브러리 크레이트가 시작하는 파일.
    Project(ProjectPath),
    Library,
}

pub(in crate::actual_uses::rust) struct Package {
    /// `Cargo.toml`이 있는 디렉터리.
    pub(in crate::actual_uses::rust) directory: ProjectPath,
    pub(in crate::actual_uses::rust) is_first_edition: bool,
    /// 라이브러리 크레이트가 시작하는 파일.
    pub(in crate::actual_uses::rust) library: Option<ProjectPath>,
    /// 실행 파일의 이름과, 그 크레이트가 시작하는 파일.
    pub(in crate::actual_uses::rust) programs: BTreeMap<String, ProjectPath>,
    /// 테스트, 예시, 벤치마크의 크레이트가 시작하는 파일.
    pub(in crate::actual_uses::rust) others: BTreeSet<ProjectPath>,
    pub(in crate::actual_uses::rust) build_scripts: BTreeSet<ProjectPath>,
    /// 부를 수 있는 크레이트의 이름.
    pub(in crate::actual_uses::rust) externs: BTreeMap<String, Extern>,
    /// 빌드 스크립트에서 부를 수 있는 크레이트의 이름.
    pub(in crate::actual_uses::rust) build_externs: BTreeMap<String, Extern>,
}

/// 프로젝트에 있는 패키지.
#[derive(Default)]
pub(in crate::actual_uses::rust) struct ProjectPackages {
    /// 디렉터리의 순서로 적는다.
    packages: Vec<Package>,
    /// `Cargo.toml`과, 거기에서 알아내지 못한 것.
    problems: Vec<(ProjectPath, String)>,
}

impl ProjectPackages {
    pub(in crate::actual_uses::rust) fn read(files: &ProjectFiles) -> Self {
        let mut manifests: BTreeMap<ProjectPath, Manifest> = BTreeMap::new();
        let mut problems = Vec::new();
        for file in files.iter().filter(|file| file.file_name() == MANIFEST_FILE) {
            let read = files.read_text(file).map_err(|error| error.to_string());
            match (
                file.parent(),
                read.and_then(|text| toml::from_str(&text).map_err(|error| error.message().to_owned())),
            ) {
                (Some(directory), Ok(manifest)) => {
                    manifests.insert(directory, manifest);
                }
                (_, Err(reason)) => problems.push((file.clone(), format!("the package cannot be read ({reason})"))),
                (None, Ok(_)) => {}
            }
        }
        let known = Manifests { files, manifests: &manifests };
        let packages = manifests
            .iter()
            .filter_map(|(directory, manifest)| Some(known.package(directory, manifest, manifest.package.as_ref()?)))
            .collect();
        for (directory, manifest) in &manifests {
            let lost = known.lost_dependencies(directory, manifest).into_iter();
            problems.extend(lost.map(|reason| (directory.file(MANIFEST_FILE), reason)));
        }
        Self { packages, problems }
    }

    /// `file`이 속하는 패키지. 위의 디렉터리에서 가장 가까운 것이다.
    pub(in crate::actual_uses::rust) fn of(&self, file: &ProjectPath) -> Option<&Package> {
        file.ancestors().find_map(|above| {
            let found = self.packages.binary_search_by(|one| one.directory.cmp(&above)).ok()?;
            self.packages.get(found)
        })
    }

    pub(in crate::actual_uses::rust) fn iter(&self) -> impl Iterator<Item = &Package> {
        self.packages.iter()
    }

    /// `Cargo.toml`과, 거기에서 알아내지 못한 것.
    pub(in crate::actual_uses::rust) fn problems(&self) -> impl Iterator<Item = &(ProjectPath, String)> {
        self.problems.iter()
    }
}

struct Manifests<'a> {
    files: &'a ProjectFiles,
    manifests: &'a BTreeMap<ProjectPath, Manifest>,
}

impl Manifests<'_> {
    fn package(&self, directory: &ProjectPath, manifest: &Manifest, table: &PackageTable) -> Package {
        let root = self.workspace_root(directory, table);
        let is_first_edition = match &table.edition {
            None => true,
            Some(Inherited::Here(edition)) => edition == FIRST_EDITION,
            // 워크스페이스의 `Cargo.toml`이 프로젝트에 없으면 첫 에디션이 아니라고 본다. 물려받는 기능은 2022년(Cargo 1.64)에 생겼다.
            Some(Inherited::Workspace { .. }) => {
                let inherited = root.as_ref().and_then(|(_, root)| root.workspace.as_ref()?.package.edition.as_deref());
                inherited == Some(FIRST_EDITION)
            }
        };
        let library = self.library(directory);
        let platforms = || manifest.target.values();
        let mut externs = BTreeMap::new();
        let usual = [&manifest.dependencies, &manifest.dev_dependencies];
        let of_platforms = platforms().flat_map(|one| [&one.dependencies, &one.dev_dependencies]);
        for (name, dependency) in usual.into_iter().chain(of_platforms).flatten() {
            let (name, called) = self.dependency(directory, root.as_ref(), name, dependency);
            externs.insert(name, called);
        }
        if let Some((name, file)) = &library {
            externs.insert(name.clone(), Extern::Project(file.clone()));
        }
        let mut build_externs = BTreeMap::new();
        let of_platforms = platforms().map(|one| &one.build_dependencies);
        for (name, dependency) in [&manifest.build_dependencies].into_iter().chain(of_platforms).flatten() {
            let (name, called) = self.dependency(directory, root.as_ref(), name, dependency);
            build_externs.insert(name, called);
        }
        let targets = |folder, written: &[TargetTable], finds: Option<bool>| {
            self.targets(directory, folder, written, finds.unwrap_or(!is_first_edition || written.is_empty()))
        };
        let main = directory.join(PROGRAM_FILE).ok().filter(|file| self.files.has_file(file));
        let programs = targets(PROGRAMS_FOLDER, &manifest.bin, table.discovery.programs);
        let others = [
            targets(TESTS_FOLDER, &manifest.test, table.discovery.tests),
            targets(EXAMPLES_FOLDER, &manifest.example, table.discovery.examples),
            targets(BENCHES_FOLDER, &manifest.bench, table.discovery.benches),
        ];
        Package {
            directory: directory.clone(),
            is_first_edition,
            library: library.map(|(_, file)| file),
            programs: main.map(|file| (table.name.clone(), file)).into_iter().chain(programs).collect(),
            others: others.into_iter().flatten().map(|(_, file)| file).collect(),
            build_scripts: self.build_scripts(directory, table),
            externs,
            build_externs,
        }
    }

    /// 워크스페이스의 디렉터리와 그 `Cargo.toml`.
    fn workspace_root(&self, directory: &ProjectPath, table: &PackageTable) -> Option<(ProjectPath, &Manifest)> {
        let has_workspace = |directory: ProjectPath| {
            let manifest = self.manifests.get(&directory).filter(|one| one.workspace.is_some())?;
            Some((directory, manifest))
        };
        match &table.workspace {
            Some(written) => has_workspace(directory.join_loosely(written)?),
            None => [directory.clone()].into_iter().chain(directory.ancestors()).find_map(has_workspace),
        }
    }

    /// 라이브러리 크레이트를 부르는 이름과 시작하는 파일.
    fn library(&self, directory: &ProjectPath) -> Option<(String, ProjectPath)> {
        let manifest = self.manifests.get(directory)?;
        let written = manifest.lib.as_ref();
        if written.is_none() && manifest.package.as_ref()?.discovery.library == Some(false) {
            return None;
        }
        let path = written.and_then(|one| one.path.as_deref()).unwrap_or(LIBRARY_FILE);
        let file = directory.join_loosely(path).filter(|file| self.files.has_file(file))?;
        let name =
            written.and_then(|one| one.name.as_deref()).or_else(|| Some(manifest.package.as_ref()?.name.as_str()))?;
        Some((crate_name(name), file))
    }

    /// `folder`에 두는 종류의 타깃마다 이름과 크레이트가 시작하는 파일. `finds`이면 `written`에 적지 않은 것도 찾는다. 찾는 자리는
    /// Cargo 책의 'Target auto-discovery'에 있다.
    fn targets(
        &self,
        directory: &ProjectPath,
        folder: &str,
        written: &[TargetTable],
        finds: bool,
    ) -> Vec<(String, ProjectPath)> {
        let file_at = |path: &str| directory.join_loosely(path).filter(|file| self.files.has_file(file));
        let by_name = |name: &str| {
            file_at(&format!("{folder}/{name}.rs")).or_else(|| file_at(&format!("{folder}/{name}/main.rs")))
        };
        let listed = written.iter().filter_map(|one| {
            let name = one.name.clone().unwrap_or_default();
            let file = one.path.as_ref().map_or_else(|| by_name(&name), |path| file_at(path))?;
            Some((name, file))
        });
        let names = directory.join(folder).ok().filter(|_| finds).map_or_default(|folder| self.files.names_in(&folder));
        let found = names.iter().filter_map(|name| {
            let name = name.strip_suffix(".rs").unwrap_or(name);
            Some((name.to_owned(), by_name(name)?))
        });
        found.chain(listed).collect()
    }

    fn build_scripts(&self, directory: &ProjectPath, table: &PackageTable) -> BTreeSet<ProjectPath> {
        let paths = match &table.build {
            Some(BuildScript::Enabled(false)) => vec![],
            None | Some(BuildScript::Enabled(true)) => vec![BUILD_SCRIPT_FILE.to_owned()],
            Some(BuildScript::Path(path)) => vec![path.clone()],
            Some(BuildScript::Paths(paths)) => paths.clone(),
        };
        let files = paths.iter().filter_map(|path| directory.join_loosely(path));
        files.filter(|file| self.files.has_file(file)).collect()
    }

    /// `directory`의 패키지가 의존하는 것을 코드에서 부르는 이름과, 그 이름이 가리키는 것.
    fn dependency(
        &self,
        directory: &ProjectPath,
        root: Option<&(ProjectPath, &Manifest)>,
        name: &str,
        dependency: &Dependency,
    ) -> (String, Extern) {
        let found = written(directory, root, name, dependency).and_then(|written| {
            let (own_name, file) = self.library(&written.place(root, name)?)?;
            // 이름을 바꾸지 않았으면, 그 라이브러리가 스스로 정한 이름으로 부른다.
            let called = if written.dependency.renamed_from().is_some() { crate_name(name) } else { own_name };
            Some((called, Extern::Project(file)))
        });
        found.unwrap_or_else(|| (crate_name(name), Extern::Library))
    }

    /// `directory`의 패키지가 의존하는 것 가운데, 프로젝트의 크레이트일 수 있는데 어느 것인지 알아내지 못한 까닭. 알리지 않으면 그
    /// 크레이트를 외부 라이브러리로 보게 된다.
    fn lost_dependencies(&self, directory: &ProjectPath, manifest: &Manifest) -> BTreeSet<String> {
        let Some(table) = &manifest.package else { return BTreeSet::new() };
        let root = self.workspace_root(directory, table);
        let mut reasons = BTreeSet::new();
        let mut unlisted = BTreeSet::new();
        for (name, dependency) in manifest.all_dependencies() {
            let Some(written) = written(directory, root.as_ref(), name, dependency) else {
                unlisted.insert(format!("`{name}`"));
                continue;
            };
            if let Some(place) = written.place(root.as_ref(), name).filter(|place| self.library(place).is_none()) {
                let reason = format!("the dependency `{name}` is in `{place}`, where the project has no library crate");
                reasons.insert(reason);
            }
        }
        if !unlisted.is_empty() {
            let names = unlisted.into_iter().collect::<Vec<_>>().join(", ");
            let reason =
                format!("no workspace in the project lists these dependencies, so what they are is unknown: {names}");
            reasons.insert(reason);
        }
        reasons
    }
}

/// 의존과, 그것을 적은 디렉터리.
struct Written<'a> {
    directory: &'a ProjectPath,
    dependency: &'a Dependency,
}

/// `directory`의 패키지에 `dependency`로 적은 `name`. 워크스페이스에 적은 것을 물려받으면 그것이고, 프로젝트에서 그것을 찾지 못하면
/// `None`이다.
fn written<'a>(
    directory: &'a ProjectPath,
    root: Option<&'a (ProjectPath, &Manifest)>,
    name: &str,
    dependency: &'a Dependency,
) -> Option<Written<'a>> {
    if !dependency.is_inherited() {
        return Some(Written { directory, dependency });
    }
    let (root, manifest) = root?;
    let dependency = manifest.workspace.as_ref()?.dependencies.get(name)?;
    Some(Written { directory: root, dependency })
}

impl Written<'_> {
    /// 의존 `name`을 받아 오지 않고 쓰도록 적은 디렉터리. 적지 않았거나 프로젝트 밖이면 `None`.
    fn place(&self, root: Option<&(ProjectPath, &Manifest)>, name: &str) -> Option<ProjectPath> {
        match self.dependency.path() {
            Some(path) => self.directory.join_loosely(path),
            None => overridden(root?, self.dependency.renamed_from().unwrap_or(name)),
        }
    }
}

/// 패키지 `name` 대신 쓰라고 워크스페이스에 적은 디렉터리.
fn overridden((root, manifest): &(ProjectPath, &Manifest), name: &str) -> Option<ProjectPath> {
    let is_named = |(key, one): &(&String, &Dependency)| one.renamed_from().unwrap_or(key) == name;
    let patched = manifest.patch.values().flat_map(Dependencies::iter).filter(is_named);
    let replaced = manifest.replace.iter().filter(|(key, _)| key.split(':').next() == Some(name));
    let path = patched.chain(replaced).find_map(|(_, one)| one.path())?;
    root.join_loosely(path)
}

/// 패키지의 이름을 코드에서 부르는 이름으로 바꾼다.
fn crate_name(name: &str) -> String {
    name.replace('-', "_")
}
