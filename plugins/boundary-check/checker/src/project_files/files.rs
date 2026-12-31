//! 프로젝트에 있는 파일의 목록과, 그 파일을 읽고 쓰는 함수. 디스크는 이 파일에서만 다룬다.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

use crate::project_files::project_path::ProjectPath;

/// Python의 가상 환경을 담은 디렉터리에 있는 파일. 그 디렉터리의 코드는 설치한 라이브러리다.
const ENVIRONMENT_FILE: &str = "pyvenv.cfg";

/// 디스크에서 읽거나 쓰지 못한 까닭.
#[derive(Debug)]
pub enum FileError {
    /// 운영체제가 알린 오류.
    Disk {
        /// 다루려던 위치.
        path: PathBuf,
        /// 운영체제의 오류.
        source: io::Error,
    },
    /// 이름이 UTF-8이 아니라 글로 적을 수 없는 파일.
    NameNotUtf8(PathBuf),
}

impl fmt::Display for FileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disk { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::NameNotUtf8(path) => write!(formatter, "{}: the name is not UTF-8", path.display()),
        }
    }
}

impl std::error::Error for FileError {}

/// 프로젝트 하나의 파일. 버전 관리에서 뺀 파일(`.gitignore`), `.git`, Python의 가상 환경, 심볼릭 링크는 목록에 넣지 않는다.
#[derive(Debug)]
pub struct ProjectFiles {
    project: PathBuf,
    listed: BTreeSet<ProjectPath>,
    separate_projects: BTreeSet<ProjectPath>,
}

/// `start`부터 위로 올라가며, 이름이 `project_marker`인 파일이 있는 가장 가까운 디렉터리를 찾는다.
#[must_use]
pub fn find_project(start: &Path, project_marker: &str) -> Option<PathBuf> {
    let start = fs::canonicalize(start).ok()?;
    start.ancestors().find(|directory| directory.join(project_marker).is_file()).map(Path::to_owned)
}

/// 명령줄에 적은 위치의 글을 읽는다. 프로젝트의 파일이 아니어도 된다.
///
/// # Errors
/// 파일이 없거나 UTF-8 글이 아니면 알린다.
pub fn read_text_at(place: &Path) -> Result<String, FileError> {
    fs::read_to_string(place).map_err(|source| FileError::Disk { path: place.to_owned(), source })
}

impl ProjectFiles {
    /// `project` 디렉터리를 훑는다. 아래쪽 디렉터리에 이름이 `project_marker`인 파일이 있으면 별도의 프로젝트로 보고,
    /// 그 디렉터리의 파일은 목록에 넣지 않는다.
    ///
    /// # Errors
    /// 디렉터리를 읽지 못하거나, 이름이 UTF-8이 아닌 파일이 있으면 알린다.
    pub fn scan(project: &Path, project_marker: &str) -> Result<Self, FileError> {
        let project =
            fs::canonicalize(project).map_err(|source| FileError::Disk { path: project.to_owned(), source })?;
        let mut listed = BTreeSet::new();
        // git 저장소가 아니어도 `.gitignore`를 따른다. 점으로 시작하는 파일도 프로젝트의 파일이다.
        let walk = WalkBuilder::new(&project)
            .hidden(false)
            .require_git(false)
            .filter_entry(|entry| entry.file_name() != ".git")
            .build();
        for entry in walk {
            let entry = entry.map_err(|error| FileError::Disk {
                path: project.clone(),
                source: error.into_io_error().unwrap_or_else(|| io::Error::other("cannot be read")),
            })?;
            if entry.file_type().is_some_and(|kind| kind.is_file()) {
                let path = ProjectPath::from_disk(&project, entry.path())
                    .ok_or_else(|| FileError::NameNotUtf8(entry.path().to_owned()))?;
                listed.insert(path);
            }
        }
        let below = |marker: &str| -> BTreeSet<ProjectPath> {
            let marked = listed.iter().filter(|path| path.file_name() == marker).filter_map(ProjectPath::parent);
            marked.filter(|directory| *directory != ProjectPath::project()).collect()
        };
        let (separate_projects, environments) = (below(project_marker), below(ENVIRONMENT_FILE));
        let is_left_out =
            |directory: &ProjectPath| separate_projects.contains(directory) || environments.contains(directory);
        listed.retain(|path| !path.ancestors().any(|above| is_left_out(&above)));
        Ok(Self { project, listed, separate_projects })
    }

    /// 목록에 있는 파일. 경로의 순서로 나온다.
    pub fn iter(&self) -> impl Iterator<Item = &ProjectPath> {
        self.listed.iter()
    }

    /// 별도의 프로젝트로 보아 들어가지 않은 디렉터리.
    pub fn separate_projects(&self) -> impl Iterator<Item = &ProjectPath> {
        self.separate_projects.iter()
    }

    /// 파일이 있는지. 버전 관리에서 뺀 파일도 디스크에 있으면 있는 것으로 본다. 심볼릭 링크는 파일로 치지 않는다.
    #[must_use]
    pub fn has_file(&self, path: &ProjectPath) -> bool {
        self.listed.contains(path) || self.exact_entry(path).is_some_and(|kind| kind.is_file())
    }

    /// 디렉터리가 있는지. 심볼릭 링크는 디렉터리로 치지 않는다.
    #[must_use]
    pub fn has_directory(&self, path: &ProjectPath) -> bool {
        *path == ProjectPath::project() || self.exact_entry(path).is_some_and(|kind| kind.is_dir())
    }

    /// 디렉터리에 바로 있는 것의 이름. 버전 관리에서 뺀 것도 넣는다. 디렉터리가 없으면 비어 있다.
    #[must_use]
    pub fn names_in(&self, directory: &ProjectPath) -> BTreeSet<String> {
        let entries = fs::read_dir(directory.on_disk(&self.project)).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.file_name().into_string().ok()).collect()
    }

    /// 파일의 글을 읽는다.
    ///
    /// # Errors
    /// 파일이 없거나 UTF-8 글이 아니면 알린다.
    pub fn read_text(&self, path: &ProjectPath) -> Result<String, FileError> {
        read_text_at(&path.on_disk(&self.project))
    }

    /// 파일의 글을 새로 쓴다. 있던 파일이면 덮어쓴다.
    ///
    /// # Errors
    /// 쓰지 못하면 알린다.
    pub fn write_text(&self, path: &ProjectPath, text: &str) -> Result<(), FileError> {
        let place = path.on_disk(&self.project);
        fs::write(&place, text).map_err(|source| FileError::Disk { path: place, source })
    }

    /// 명령줄에 적은 파일의 경로를 프로젝트의 경로로 바꾼다. 상대 경로는 프로젝트 디렉터리를 기준으로 읽는다.
    /// 프로젝트 안에 있는 파일이 아니면 `None`.
    #[must_use]
    pub fn locate(&self, path: &Path) -> Option<ProjectPath> {
        let place = fs::canonicalize(self.project.join(path)).ok()?;
        ProjectPath::from_disk(&self.project, &place).filter(|found| self.has_file(found))
    }

    /// 디스크에 그 이름 그대로 있는 것의 종류. 대소문자를 구분하지 않는 디스크에서 다르게 적은 이름을 거르려고,
    /// 위의 디렉터리들이 담은 이름과 비교한다.
    fn exact_entry(&self, path: &ProjectPath) -> Option<fs::FileType> {
        let above = path.parent()?;
        if above != ProjectPath::project() && !self.exact_entry(&above)?.is_dir() {
            return None;
        }
        let entries = fs::read_dir(above.on_disk(&self.project)).ok()?;
        let found = entries.flatten().find(|entry| entry.file_name().to_str() == Some(path.file_name()))?;
        found.file_type().ok()
    }
}
