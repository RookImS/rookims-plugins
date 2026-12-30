//! 테스트에서 구조를 짧게 적는 방법.

use std::collections::BTreeMap;

use crate::declared_structure::access::structure::Structure;
use crate::declared_structure::declaration_files::interface::Interface;
use crate::declared_structure::declaration_files::settings::SETTINGS_FILE;
use crate::declared_structure::declaration_problem::ProblemKind;
use crate::declared_structure::declarations::Declarations;
use crate::declared_structure::overview::structure_record;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

pub(super) fn path(text: &str) -> ProjectPath {
    ProjectPath::parse(text).unwrap()
}

/// 형식이 맞는 인터페이스 파일을 읽는다.
pub(super) fn interface(directory: &str, text: &str) -> Interface {
    let (interface, problems) = Interface::parse(&path(directory), text).unwrap();
    assert_eq!(problems, [], "{directory}");
    interface
}

/// (디렉터리, 인터페이스 파일의 글)로 구조를 만든다. 첫 번째가 최상위 경계다.
pub(super) fn structure(interfaces: &[(&str, &str)]) -> Structure {
    let top = path(interfaces[0].0);
    let read = interfaces.iter().map(|(directory, text)| (path(directory), interface(directory, text))).collect();
    Structure::new(top, read, BTreeMap::new())
}

/// `user` 파일에서 `used` 파일을 쓸 수 있는지.
pub(super) fn allows(structure: &Structure, user: &ProjectPath, used: &ProjectPath) -> bool {
    structure.refusal(structure.owner(user).unwrap(), used).is_none()
}

/// 디스크에 만든 임시 프로젝트. 버려지면 지워진다.
pub(super) struct Project {
    directory: tempfile::TempDir,
}

impl Project {
    pub(super) fn new(files: &[(&str, &str)]) -> Self {
        let project = Self { directory: tempfile::tempdir().unwrap() };
        for (file, text) in files {
            project.write(file, text);
        }
        project
    }

    pub(super) fn write(&self, file: &str, text: &str) {
        let place = self.directory.path().join(file);
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        std::fs::write(place, text).unwrap();
    }

    pub(super) fn remove(&self, file: &str) {
        std::fs::remove_file(self.directory.path().join(file)).unwrap();
    }

    pub(super) fn declarations(&self) -> Declarations {
        let files = ProjectFiles::scan(self.directory.path(), SETTINGS_FILE).unwrap();
        Declarations::read(&files).unwrap()
    }

    /// 구조 기록을 지금의 인터페이스 파일에 맞춘다.
    pub(super) fn write_record(&self) {
        let structure = self.declarations().structure;
        self.write(&structure_record::path(&structure).to_string(), &structure_record::render(&structure).unwrap());
    }

    /// 찾은 문제를 (파일, 문제의 코드)로 줄인 것.
    pub(super) fn problems(&self) -> Vec<(String, String)> {
        let problems = self.declarations().problems.into_iter();
        problems.map(|problem| (problem.file.to_string(), code(&problem.kind))).collect()
    }
}

/// 문제의 종류를 나타내는 코드.
pub(super) fn code(problem: &ProblemKind) -> String {
    serde_json::to_value(problem).unwrap()["code"].as_str().unwrap().to_owned()
}

/// 도구가 붙이는 설명을 뺀 글. `comment`는 설명이 시작하는 글자다.
pub(super) fn without_comments(text: &str, comment: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|line| !line.starts_with(comment)).collect();
    lines.join("\n") + "\n"
}
