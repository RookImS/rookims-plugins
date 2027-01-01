//! `mod`로 부르는 파일이 있을 자리를 안다. 자리는 Rust Reference의 'Modules'를 따른다.

use crate::project_files::project_path::ProjectPath;

const MODULE_FILE: &str = "mod.rs";

/// 하위 모듈의 파일을 찾기 시작하는 자리.
#[derive(Clone, Debug)]
pub(super) struct ModuleDirectory {
    /// 파일이 있는 디렉터리. `#[path]`로 적은 파일은 여기에서부터 찾는다.
    pub(super) folder: ProjectPath,
    /// `a.rs`처럼 디렉터리의 이름을 쓰지 않는 파일이면 그 이름. 이름만 적은 하위 모듈은 그 이름의 디렉터리에 있다.
    stem: Option<String>,
}

impl ModuleDirectory {
    /// 크레이트가 시작하는 파일이나 `#[path]`로 불러온 파일처럼, 하위 모듈이 바로 옆에 있는 파일의 자리.
    pub(super) fn beside(file: &ProjectPath) -> Self {
        Self { folder: file.parent().unwrap_or_default(), stem: None }
    }

    /// 이름만 적은 하위 모듈이 있는 디렉터리.
    pub(super) fn for_names(&self) -> ProjectPath {
        self.stem.as_ref().and_then(|stem| self.folder.join(stem).ok()).unwrap_or_else(|| self.folder.clone())
    }

    /// 같은 파일에 적은 모듈 `name`의 자리.
    pub(super) fn inside(&self, name: &str, written: Option<&str>) -> Self {
        let folder = written.map_or_else(|| self.for_names().join(name), |path| self.folder.join_loosely(path));
        Self { folder: folder.unwrap_or_else(|_| self.folder.clone()), stem: None }
    }

    /// 블록 안의 자리. 여기에 적은 모듈은 파일의 이름을 붙이지 않은 디렉터리에서 찾는다.
    pub(super) fn in_block(self) -> Self {
        Self { folder: self.folder, stem: None }
    }

    /// 이름대로 찾을 때 `name`의 파일이 있을 수 있는 자리.
    pub(super) fn by_name(&self, name: &str) -> impl Iterator<Item = (ProjectPath, Self)> {
        let above = self.for_names();
        let file = above.join(&format!("{name}.rs")).ok();
        let folder = above.join(name).ok();
        let file = file.map(|file| (file, Self { folder: above, stem: Some(name.to_owned()) }));
        file.into_iter().chain(folder.map(|folder| (folder.file(MODULE_FILE), Self { folder, stem: None })))
    }

    /// 이름만 적어도 갈 수 있는 자리의 파일인지. 모듈의 이름은 파일과 다를 수 있다.
    pub(super) fn reaches_by_name(&self, file: &ProjectPath) -> bool {
        let folder = self.for_names();
        let above = file.parent();
        above.as_ref() == Some(&folder)
            || file.file_name() == MODULE_FILE && above.and_then(|above| above.parent()).as_ref() == Some(&folder)
    }
}
