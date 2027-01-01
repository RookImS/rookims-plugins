//! `mod`로 부르는 파일이 있을 자리를 안다. 자리는 Rust Reference의 'Modules'를 따른다.

use crate::project_files::project_path::ProjectPath;

const MODULE_FILE: &str = "mod.rs";

/// 하위 모듈의 파일을 찾기 시작하는 자리.
#[derive(Clone, Debug)]
pub(super) struct ModuleDirectory {
    /// 파일이 있는 디렉터리. `#[path]`로 적은 파일은 여기에서부터 찾는다. 프로젝트 밖이면 `None`이고, 그 안의 파일은 찾지 못한다.
    folder: Option<ProjectPath>,
    /// `a.rs`처럼 디렉터리의 이름을 쓰지 않는 파일이면 그 이름. 이름만 적은 하위 모듈은 그 이름의 디렉터리에 있다.
    stem: Option<String>,
    /// 같은 파일에 적은 모듈에 붙인 `#[path]` 때문에, 이름대로라면 가지 않을 디렉터리인지.
    is_moved: bool,
}

impl ModuleDirectory {
    /// 크레이트가 시작하는 파일이나 `#[path]`로 불러온 파일처럼, 하위 모듈이 바로 옆에 있는 파일의 자리.
    pub(super) fn beside(file: &ProjectPath) -> Self {
        Self { folder: file.parent(), stem: None, is_moved: false }
    }

    /// 이름만 적은 하위 모듈이 있는 디렉터리.
    pub(super) fn for_names(&self) -> Option<ProjectPath> {
        let folder = self.folder.as_ref()?;
        self.stem.as_ref().map_or_else(|| Some(folder.clone()), |stem| folder.join(stem).ok())
    }

    /// `#[path]`에 적은 `path`가 가리키는 자리.
    pub(super) fn written(&self, path: &str) -> Option<ProjectPath> {
        self.folder.as_ref()?.join_loosely(path)
    }

    /// 같은 파일에 적은 모듈 `name`의 자리.
    pub(super) fn inside(&self, name: &str, written: Option<&str>) -> Self {
        let named = self.for_names().and_then(|above| above.join(name).ok());
        let folder = written.map_or_else(|| named.clone(), |path| self.written(path));
        Self { is_moved: self.is_moved || folder != named, folder, stem: None }
    }

    /// 블록 안의 자리. 여기에 적은 모듈은 파일의 이름을 붙이지 않은 디렉터리에서 찾는다.
    pub(super) fn in_block(self) -> Self {
        Self { stem: None, ..self }
    }

    /// 이름대로 찾을 때 `name`의 파일이 있을 수 있는 자리.
    pub(super) fn by_name(&self, name: &str) -> Vec<(ProjectPath, Self)> {
        let Some(above) = self.for_names() else { return vec![] };
        let mut places = Vec::new();
        if let Ok(file) = above.join(&format!("{name}.rs")) {
            places.push((file, Self { folder: Some(above.clone()), stem: Some(name.to_owned()), is_moved: false }));
        }
        if let Ok(folder) = above.join(name) {
            let file = folder.file(MODULE_FILE);
            let directory = Self::beside(&file);
            places.push((file, directory));
        }
        places
    }

    /// 이름만 적어도 갈 수 있는 자리의 파일인지. 모듈의 이름은 파일과 다를 수 있다.
    pub(super) fn reaches_by_name(&self, file: &ProjectPath) -> bool {
        let Some(folder) = self.for_names().filter(|_| !self.is_moved) else { return false };
        let above = file.parent();
        above.as_ref() == Some(&folder)
            || file.file_name() == MODULE_FILE && above.and_then(|above| above.parent()).as_ref() == Some(&folder)
    }
}
