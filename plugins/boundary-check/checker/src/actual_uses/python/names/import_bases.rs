//! 점 없이 적은 이름을 어느 디렉터리를 기준으로 불러오는지 찾는다.
//!
//! Python은 `sys.path`에 있는 디렉터리를 기준으로 모듈을 찾는데, 어느 디렉터리가 거기에 들어가는지는 실행하는 방법에 달려 있어 코드에
//! 나오지 않는다. 그래서 프로젝트의 디렉터리 가운데, 그곳을 기준으로 하면 모듈의 이름과 거기에서 가져가는 이름까지 맞는 곳을 찾는다.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::actual_uses::python::libraries::known_libraries::{KnownLibraries, LibraryKind};
use crate::actual_uses::python::names::module_contents::{Fit, ModuleContents};
use crate::actual_uses::python::names::module_files::{Holder, Module, ModuleFiles, is_package_file, is_stub};
use crate::actual_uses::python::source::bound_names::{BoundNames, ModuleName, imported_modules};
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::actual_uses::python::source::taken_names::TakenNames;
use crate::project_files::project_path::ProjectPath;

/// 모듈의 이름으로 찾은 것.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Found {
    One(Module),
    /// 맞는 곳이 여럿이라, 실행하는 방법을 알아야 하나로 정할 수 있다.
    Several(Vec<Module>),
    /// 이름의 앞부분은 프로젝트에 있는데 끝까지 맞는 곳이 없다.
    OnlyBeginning,
    Nowhere,
}

/// 이름이 끝까지 맞는 곳 하나.
struct Place {
    holder: Holder,
    module: Module,
}

/// 점 없이 적은 이름 하나를 찾을 때, 불러오는 파일과 상관없이 정해지는 것.
struct Sought {
    /// 라이브러리의 이름이기도 하면, 어떤 라이브러리인지.
    library: Option<LibraryKind>,
    places: Vec<Place>,
}

pub(in crate::actual_uses::python) struct ImportBases<'a> {
    modules: &'a ModuleFiles,
    libraries: &'a KnownLibraries,
    contents: ModuleContents<'a>,
    /// 파일마다 모듈에서 가져가는 이름.
    taken: HashMap<&'a ProjectPath, &'a TakenNames>,
    /// 패키지로 쓰인 디렉터리. `__init__.py`가 없어도 패키지일 수 있다.
    packages: HashSet<ProjectPath>,
    /// 라이브러리일 수 없는 이름을 불러올 때 기준이 된 디렉터리. 실제로 `sys.path`에 있는 곳으로 볼 수 있다.
    in_use: HashSet<ProjectPath>,
    sought: RefCell<HashMap<Vec<String>, Rc<Sought>>>,
}

impl<'a> ImportBases<'a> {
    /// `taken`은 `sources`와 같은 차례로, 파일마다 모듈에서 가져가는 이름이다.
    pub(in crate::actual_uses::python) fn new(
        modules: &'a ModuleFiles,
        libraries: &'a KnownLibraries,
        names: &'a HashMap<ProjectPath, BoundNames>,
        sources: &'a [SourceFile],
        taken: &'a [TakenNames],
    ) -> Self {
        let imports: Vec<(&ProjectPath, ModuleName)> = sources
            .iter()
            .flat_map(|source| imported_modules(source.body()).into_iter().map(|name| (&source.path, name)))
            .collect();
        let mut bases = Self {
            modules,
            libraries,
            contents: ModuleContents::new(modules, names, sources),
            taken: sources.iter().map(|source| &source.path).zip(taken).collect(),
            packages: packages(modules, &imports),
            in_use: HashSet::new(),
            sought: RefCell::default(),
        };
        // 어느 디렉터리가 패키지인지 모두 안 뒤에 볼 수 있다.
        bases.in_use = bases.find_in_use(&imports);
        bases
    }

    /// 패키지인 디렉터리인지. `__init__.py`가 없어도 패키지로 쓰이면 패키지다. 패키지의 안은 보통 기준이 아니다.
    pub(super) fn is_package(&self, directory: &ProjectPath) -> bool {
        self.packages.contains(directory) || self.modules.has_package_file(directory)
    }

    /// `importer`에서 점 없이 적은 `path`로 불러오는 프로젝트의 모듈.
    pub(super) fn find(&self, importer: &ProjectPath, path: &[String]) -> Found {
        let sought = self.sought(path);
        let is_ours = |place: &Place, fit| self.is_ours(path, &place.holder, sought.library, fit);
        let mut found: Vec<Module> =
            self.closest(importer, path, &sought, is_ours).into_iter().map(|place| place.module.clone()).collect();
        match (found.pop(), &found[..]) {
            (Some(module), []) => Found::One(module),
            (Some(module), _) => {
                found.push(module);
                Found::Several(found)
            }
            (None, _)
                if path.len() > 1 && self.sought(&path[..1]).places.iter().any(|one| self.is_base(&one.holder)) =>
            {
                Found::OnlyBeginning
            }
            (None, _) => Found::Nowhere,
        }
    }

    /// `path`가 끝까지 맞는 모듈이 프로젝트에 있는지. 그곳이 기준인지는 따지지 않는다.
    pub(super) fn has_module(&self, path: &[String]) -> bool {
        !self.sought(path).places.is_empty()
    }

    /// `importer`에 글로 적은 `path`가 가리킬 수 있는 프로젝트의 모듈. 기준으로 볼 근거가 없는 패키지의 안에서도 찾되, 라이브러리의 이름일
    /// 수도 있으면 찾지 않는다.
    pub(super) fn find_anywhere(&self, importer: &ProjectPath, path: &[String]) -> Option<Module> {
        let sought = self.sought(path);
        let found = self.closest(importer, path, &sought, |_, _| sought.library.is_none());
        if let [place] = found[..] { Some(place.module.clone()) } else { None }
    }

    /// `importer`에서 불러오는 `path`를 프로젝트의 모듈로 본다면 고를 곳. 똑같이 알맞은 곳이 여럿이면 모두 돌려준다. 어느 쪽인지 확인하라고
    /// 알릴 때 쓰므로, `importer` 자신은 뺀다.
    pub(super) fn namesakes(&self, importer: &ProjectPath, path: &[String]) -> Vec<Module> {
        let sought = self.sought(path);
        let is_other = |place: &Place, _| !matches!(&place.module, Module::File(file) if file == importer);
        self.closest(importer, path, &sought, is_other).into_iter().map(|place| place.module.clone()).collect()
    }

    /// 라이브러리일 수 없는 이름을 찾은 결과에서, 기준으로 쓰이는 디렉터리를 모은다.
    fn find_in_use(&self, imports: &[(&ProjectPath, ModuleName)]) -> HashSet<ProjectPath> {
        let mut in_use = HashSet::new();
        let mut seen = HashSet::new();
        for (importer, name) in imports.iter().filter(|(_, name)| name.level == 0) {
            let sought = self.sought(&name.path);
            let is_known = sought.places.iter().all(|place| in_use.contains(&place.holder.directory));
            if sought.library.is_some() || is_known || !seen.insert((*importer, &name.path)) {
                continue;
            }
            let fits = |place: &Place, fit| self.fits(&place.holder, fit);
            if let [place] = self.closest(importer, &name.path, &sought, fits)[..] {
                in_use.insert(place.holder.directory.clone());
            }
        }
        in_use
    }

    /// 프로젝트의 모듈로 볼 근거가 있는지. 라이브러리의 이름은 라이브러리일 때가 많으므로 더 분명한 근거가 있어야 한다.
    fn is_ours(&self, path: &[String], holder: &Holder, library: Option<LibraryKind>, fit: Fit) -> bool {
        let is_in_use = self.in_use.contains(&holder.directory);
        let may_be_ours = self.is_base(holder) && self.fits(holder, fit);
        match (library, &holder.module) {
            // 한 낱말짜리 이름은 우연히 이름만 같은 모듈과도 맞는다. 여러 낱말로 된 이름이 끝까지 맞으면, 그 모듈에 없는 이름을 가져온 것이다.
            (None, _) => is_in_use || may_be_ours || self.is_base(holder) && path.len() > 1,
            // 표준 라이브러리와 이름이 같은 모듈은, 그 디렉터리를 기준으로 불러오는 것이 확실할 때만 프로젝트의 것이다. 예를 들어
            // `app/logging/`이 있어도, 프로젝트 디렉터리를 기준으로만 불러오면 `import logging`은 표준 라이브러리다.
            (Some(LibraryKind::Standard), Module::File(_)) => is_in_use && may_be_ours,
            (Some(LibraryKind::Standard), Module::Folder(_)) => false,
            // 저장소 안의 다른 패키지도 의존 목록에 적힌다. 타입만 적은 파일이면 라이브러리의 타입을 적어 둔 것이다.
            (Some(LibraryKind::Listed), Module::File(file)) => may_be_ours && !is_stub(file),
            // Python은 `__init__.py`가 없는 폴더보다 설치한 라이브러리를 먼저 고른다. 그 안의 모듈을 불러오는 곳이 있으면 패키지다.
            (Some(LibraryKind::Listed), Module::Folder(folder)) => may_be_ours && self.packages.contains(folder),
        }
    }

    /// 가져가는 이름까지 맞는지. 알 수 없으면 패키지가 아닌 디렉터리에서만 맞는 것으로 본다. 패키지의 안은 보통 기준이 아니다.
    fn fits(&self, holder: &Holder, fit: Fit) -> bool {
        fit == Fit::Has || fit == Fit::Unknown && !self.is_package(&holder.directory)
    }

    /// `sys.path`에 있는 곳으로 볼 만한 디렉터리인지.
    fn is_base(&self, holder: &Holder) -> bool {
        !self.is_package(&holder.directory) || self.in_use.contains(&holder.directory)
    }

    fn sought(&self, path: &[String]) -> Rc<Sought> {
        if let Some(known) = self.sought.borrow().get(path) {
            return Rc::clone(known);
        }
        let holders = path.first().map_or(&[][..], |first| self.modules.holders(first));
        let place = |holder: &Holder| {
            let module = self.contents.importable(&holder.directory, path)?;
            Some(Place { holder: holder.clone(), module })
        };
        let places: Vec<Place> = holders.iter().filter_map(place).collect();
        // 프로젝트에 이름이 같은 모듈이 없으면, 라이브러리인지는 여기에서 볼 일이 없다.
        let library = if places.is_empty() { None } else { self.libraries.kind(path) };
        let sought = Rc::new(Sought { library, places });
        self.sought.borrow_mut().insert(path.to_vec(), Rc::clone(&sought));
        sought
    }

    /// `accepts`가 받아들이는 곳 가운데 기준으로 삼기에 가장 알맞은 곳. 똑같이 알맞은 곳이 여럿이면 모두 돌려준다.
    fn closest<'s>(
        &self,
        importer: &ProjectPath,
        path: &[String],
        sought: &'s Sought,
        accepts: impl Fn(&Place, Fit) -> bool,
    ) -> Vec<&'s Place> {
        // 패키지가 아닌 파일이 자기 이름을 불러오면, 자기가 아니라 이름이 같은 다른 것을 불러오는 것이다.
        let is_itself = |place: &Place| {
            path.len() == 1
                && !is_package_file(importer)
                && matches!(&place.module, Module::File(file) if file == importer)
        };
        let mut best = None;
        let mut closest = Vec::new();
        for place in sought.places.iter().filter(|place| !is_itself(place)) {
            let Holder { directory, is_package, module } = &place.holder;
            let taken = self.taken.get(importer).into_iter().flat_map(|taken| taken.of(path));
            let fit = self.contents.fit(directory, &path[0], &place.module, taken);
            if !accepts(place, fit) {
                continue;
            }
            let is_above = directory.contains(importer);
            let shared = if is_above { 0 } else { importer.ancestors().filter(|one| one.contains(directory)).count() };
            let rank = Some((fit, !is_package, is_above, shared, matches!(module, Module::File(_))));
            if rank > best {
                (best, closest) = (rank, Vec::new());
            }
            if rank == best {
                closest.push(place);
            }
        }
        closest
    }
}

/// 어느 디렉터리가 패키지로 쓰이는지를 프로젝트의 모든 임포트에서 알아낸다.
fn packages(modules: &ModuleFiles, imports: &[(&ProjectPath, ModuleName)]) -> HashSet<ProjectPath> {
    let mut packages = HashSet::new();
    let mut seen = HashSet::new();
    for (importer, name) in imports {
        // 점으로 시작하는 이름은 패키지 안에서만 쓸 수 있고, 어디에서 찾을지도 정해져 있다.
        if name.level > 0 {
            if seen.insert((importer.parent(), name)) {
                let level = usize::try_from(name.level).unwrap_or(usize::MAX);
                let above: Vec<ProjectPath> = importer.ancestors().take(level).collect();
                let passed = above.last().and_then(|directory| modules.packages_through(directory, &name.path));
                packages.extend(above.into_iter().chain(passed.into_iter().flatten()));
            }
        // 한 낱말짜리 이름은 우연히 이름만 같은 폴더와도 맞는다.
        } else if name.path.len() > 1 && seen.insert((None, name)) {
            let holders = modules.holders(&name.path[0]).iter();
            let passed = holders.filter_map(|holder| modules.packages_through(&holder.directory, &name.path));
            packages.extend(passed.flatten());
        }
    }
    packages
}
