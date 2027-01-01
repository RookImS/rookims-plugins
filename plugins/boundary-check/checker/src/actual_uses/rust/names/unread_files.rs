//! 이름을 두지만 읽지 않은 파일. 안에 무엇이 정의되어 있는지 모르므로, 다른 데에서 찾지 못한 이름은 거기에 있는 것으로 본다.

use crate::actual_uses::rust::names::answers::Target;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

#[derive(Clone, Debug)]
pub(super) struct UnreadFile {
    /// 거기에 있을 이름을 이 파일의 것으로 본다.
    path: ProjectPath,
    /// 프로젝트의 파일인데 읽지 못했는지. 아니면 읽지 않는 것이 맞는 파일이라, 이름을 찾지 못해도 알리지 않는다.
    is_broken: bool,
}

impl UnreadFile {
    /// 디스크에 있는 `path`. 버전 관리에서 뺀 파일(예: 생성한 코드)은 프로젝트의 파일이 아니다.
    pub(super) fn new(project: &ProjectFiles, path: ProjectPath) -> Self {
        let is_broken = project.iter().any(|one| *one == path);
        Self { path, is_broken }
    }

    /// 빌드할 때 만드는 파일처럼 프로젝트에 없는 파일. 그 이름은 넣은 파일 `includer`의 것으로 본다.
    pub(super) fn outside_project(includer: &ProjectPath) -> Self {
        Self { path: includer.clone(), is_broken: false }
    }

    pub(super) fn path(&self) -> &ProjectPath {
        &self.path
    }

    /// 거기에 있을 이름 `name`.
    pub(super) fn holding(&self, name: &str) -> Target {
        let file = self.path.clone();
        if self.is_broken {
            let reason = format!("`{file}` could not be read, so where `{name}` is defined is unknown");
            Target::Unknown { file: Some(file), reason: Some(reason) }
        } else {
            Target::Unseen { file, name: name.to_owned() }
        }
    }
}
