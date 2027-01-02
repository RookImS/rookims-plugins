//! 어느 디렉터리를 기준으로 찾은 모듈이, 불러오는 쪽이 가져가는 이름을 담고 있는지 본다.

use std::collections::HashMap;

use ruff_python_ast::Stmt;

use crate::actual_uses::python::names::module_files::{Module, ModuleFiles, is_package_file, is_stub, submodules};
use crate::actual_uses::python::source::bound_names::{BoundNames, ModuleName, Origin, is_dunder};
use crate::actual_uses::python::source::source_file::SourceFile;
use crate::project_files::project_path::ProjectPath;

/// 가져가는 이름이 모듈에 있는 정도. 뒤에 적은 것일수록 잘 맞는다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fit {
    /// 없는 이름이 있는 이름보다 적지 않다. 돌아가는 코드라면 다른 모듈을 불러오는 것이다.
    Lacks,
    /// 가져가는 이름이 없거나, 모듈에 있는지 알 수 없다.
    Unknown,
    /// 있는 이름이 더 많다.
    Has,
}

/// 읽은 파일의 내용 가운데, 불러올 수 있는 모듈인지와 이름을 담고 있는지를 아는 데 쓰는 것.
pub(super) struct ModuleContents<'a> {
    modules: &'a ModuleFiles,
    /// 파일마다 모듈의 범위에서 묶은 이름.
    names: &'a HashMap<ProjectPath, BoundNames>,
    /// 불러오면 반드시 실행되는 상대 임포트가 있는 파일마다, 그 가운데 가장 많이 적은 점의 수.
    dots: HashMap<&'a ProjectPath, usize>,
}

impl<'a> ModuleContents<'a> {
    pub(super) fn new(
        modules: &'a ModuleFiles,
        names: &'a HashMap<ProjectPath, BoundNames>,
        sources: &'a [SourceFile],
    ) -> Self {
        let dots = sources.iter().filter_map(|source| Some((&source.path, most_dots(source.body())?))).collect();
        Self { modules, names, dots }
    }

    /// `base`를 기준으로 `path`가 끝까지 맞으면 그 모듈. 그곳을 기준으로는 불러올 수 없는 모듈이면 `None`이다.
    ///
    /// Python은 상대 임포트가 최상위 패키지의 위로 올라가면 `ImportError`를 낸다. 그래서 지나는 파일의 상대 임포트가 `base`까지
    /// 올라가면, 그 파일은 더 위의 디렉터리를 기준으로만 불러올 수 있다.
    pub(super) fn importable(&self, base: &ProjectPath, path: &[String]) -> Option<Module> {
        let mut found = None;
        let mut inside = Some(base.clone());
        for (depth, name) in path.iter().enumerate() {
            let module = self.modules.child(&inside?, name)?;
            if let Module::File(file) = &module {
                // 패키지의 `__init__.py`는 점 하나로 자기 디렉터리를, 모듈의 파일은 자기를 담은 디렉터리를 가리킨다.
                let packages = depth + usize::from(is_package_file(file));
                if self.dots.get(file).is_some_and(|dots| *dots > packages) {
                    return None;
                }
            }
            inside = submodules(&module);
            found = Some(module);
        }
        found
    }

    /// `base`를 기준으로 찾은 `module`이 `taken`을 담고 있는 정도. `top`은 불러오는 이름의 첫 낱말이다.
    pub(super) fn fit<'n>(
        &self,
        base: &ProjectPath,
        top: &str,
        module: &Module,
        taken: impl Iterator<Item = &'n str>,
    ) -> Fit {
        let (mut has, mut lacks) = (0, 0);
        for name in taken {
            match self.gives(base, top, module, name, &mut Vec::new()) {
                Some(true) => has += 1,
                Some(false) => lacks += 1,
                None => {}
            }
        }
        match (has, lacks) {
            (0, 0) => Fit::Unknown,
            _ if has > lacks => Fit::Has,
            _ => Fit::Lacks,
        }
    }

    /// `module`에 `name`이 있는지. 실행해야 정해지거나 프로젝트 밖의 모듈을 보아야 알 수 있으면 `None`이다.
    ///
    /// 이름이 `top`에서 시작하는 모듈에서 가져온 것은, 그 모듈도 `base`를 기준으로 찾을 수 있을 때만 있는 것으로 본다. 감싸는 라이브러리의
    /// 이름을 붙인 `redis.py`의 `from redis import Redis`가 가져오는 것은 이 파일의 이름이 아니라 라이브러리의 이름이다.
    fn gives(
        &self,
        base: &ProjectPath,
        top: &str,
        module: &Module,
        name: &str,
        seen: &mut Vec<ProjectPath>,
    ) -> Option<bool> {
        if submodules(module).is_some_and(|directory| self.modules.child(&directory, name).is_some()) {
            return Some(true);
        }
        // `__init__.py`가 없는 패키지는 다른 곳에도 나눠 둘 수 있다.
        let Module::File(file) = module else { return None };
        let names = self.names.get(file).filter(|_| !is_dunder(name) && !seen.contains(file))?;
        seen.push(file.clone());
        let is_named_like_top = |from: &ModuleName| from.level == 0 && from.path.first().is_some_and(|one| one == top);
        let elsewhere = |from: &ModuleName| self.importable(base, &from.path).filter(|found| found != module);
        let is_here = |origin: &Origin| match origin {
            Origin::Module(from) | Origin::Member { from, .. } => !is_named_like_top(from) || elsewhere(from).is_some(),
            Origin::Code | Origin::Value | Origin::Alias { .. } => true,
        };
        if names.get(name).is_some_and(|origins| origins.iter().any(is_here)) {
            return Some(true);
        }
        let mut is_certain = names.get("__getattr__").is_none() && !is_stub(file);
        for star in &names.stars {
            let from = if star.level > 0 {
                let above = usize::try_from(star.level - 1).unwrap_or(usize::MAX);
                file.ancestors().nth(above).and_then(|directory| self.modules.under(&directory, &star.path))
            } else if is_named_like_top(star) {
                // 찾지 못하면 이름이 같은 라이브러리의 것이라, 이 모듈의 이름이 아니다.
                let Some(from) = elsewhere(star) else { continue };
                Some(from)
            } else {
                None
            };
            match from.and_then(|from| self.gives(base, top, &from, name, seen)) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => is_certain = false,
            }
        }
        is_certain.then_some(false)
    }
}

/// 파일을 불러오면 반드시 실행되는 상대 임포트 가운데 가장 많이 적은 점의 수. `if`나 `try`의 안에 적은 것은, 불러오는 방법에 따라 다른
/// 쪽을 고르려는 것일 수 있어 세지 않는다.
fn most_dots(body: &[Stmt]) -> Option<usize> {
    let dots = body.iter().filter_map(|stmt| stmt.as_import_from_stmt()).map(|import| import.level);
    dots.max().filter(|dots| *dots > 0).and_then(|dots| usize::try_from(dots).ok())
}
