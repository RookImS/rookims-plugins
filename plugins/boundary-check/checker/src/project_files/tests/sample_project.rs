//! 테스트가 검사할 프로젝트를 디스크에 만드는 방법. 디스크를 맡은 경계에 하나만 두고, 다른 경계의 테스트도 이것을 쓴다(규칙 3.7절).
//!
//! `checker/tests/`의 테스트는 라이브러리의 테스트 코드를 불러올 수 없어, 이 파일을 경로로 불러온다. 그래서 이 파일은 크레이트의
//! 다른 코드를 쓰지 않는다.

use std::fs;
use std::path::Path;

use tempfile::TempDir;

/// 디스크에 만든 임시 프로젝트. 버려지면 지워진다.
pub(crate) struct SampleProject {
    directory: TempDir,
}

impl SampleProject {
    /// (프로젝트 디렉터리를 기준으로 한 경로, 글)마다 파일을 만든다.
    pub(crate) fn new(files: &[(&str, &str)]) -> Self {
        let project = Self { directory: tempfile::tempdir().unwrap() };
        for (file, text) in files {
            project.write(file, text);
        }
        project
    }

    /// 프로젝트 디렉터리의 위치.
    pub(crate) fn path(&self) -> &Path {
        self.directory.path()
    }

    /// 파일을 쓴다. 필요한 디렉터리도 만들고, 있던 파일이면 덮어쓴다.
    pub(crate) fn write(&self, file: &str, text: &str) {
        let place = self.path().join(file);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(place, text).unwrap();
    }

    pub(crate) fn remove(&self, file: &str) {
        fs::remove_file(self.path().join(file)).unwrap();
    }
}
