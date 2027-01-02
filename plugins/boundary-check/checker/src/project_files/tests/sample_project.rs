//! 테스트가 검사할 프로젝트를 디스크에 만드는 방법. 디스크를 맡은 경계에 하나만 두고, 다른 경계의 테스트도 이것을 쓴다(규칙 3.7절).
//!
//! `checker/tests/`의 테스트는 라이브러리의 테스트 코드를 불러올 수 없어, 이 파일을 경로로 불러온다. 그래서 이 파일은 크레이트의
//! 다른 코드를 쓰지 않는다.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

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

    /// 프로젝트 디렉터리에서 git 명령을 실행한다. git 훅에서 테스트를 돌리면 그 훅의 저장소가 환경 변수에 적혀 있으므로, 개발자의 저장소를
    /// 고치지 않게 git의 환경 변수를 모두 지운다.
    pub(crate) fn git(&self, arguments: &[&str]) {
        let mut command = Command::new("git");
        command.arg("-C").arg(self.path()).args(arguments);
        for (name, _) in env::vars_os().filter(|(name, _)| name.to_string_lossy().starts_with("GIT_")) {
            command.env_remove(name);
        }
        let done = command.output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }

    /// 저장소 `repository`에 지금 있는 것을 모두 커밋한다.
    pub(crate) fn commit(&self, repository: &str) {
        self.git(&["-C", repository, "add", "-A"]);
        // 개발자의 git 설정에 따라 달라지지 않게 한다.
        let settings = ["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgSign=false"];
        self.git(&[&["-C", repository], &settings[..], &["commit", "-q", "--no-verify", "-m", "change"]].concat());
    }
}
