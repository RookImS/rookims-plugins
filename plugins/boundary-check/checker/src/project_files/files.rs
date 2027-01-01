//! 프로젝트에 있는 파일의 목록과, 그 파일을 읽고 쓰는 함수.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use ignore::WalkBuilder;
use serde::Deserialize;

use crate::project_files::project_path::ProjectPath;
use crate::project_files::repositories::{added_worktrees, is_repository, tracked_files};

/// 프로젝트 안에 설치한 라이브러리를 알아보는 방법. 형식이 틀리면 비어 있게 되는데, 그러지 않는지는 테스트가 본다.
#[derive(Default, Deserialize)]
struct InstalledLibraries {
    /// 라이브러리를 설치한 도구와, 그 도구가 라이브러리의 디렉터리에 남기는 파일의 이름.
    markers: BTreeMap<String, String>,
}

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
    /// git 저장소인데, git이 어떤 파일을 관리하는지 알아내지 못했다.
    Git {
        /// git에 물은 디렉터리.
        directory: PathBuf,
        /// git이 알렸거나 git을 실행하지 못한 까닭.
        reason: String,
    },
}

impl fmt::Display for FileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disk { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::NameNotUtf8(path) => write!(formatter, "{}: the name is not UTF-8", path.display()),
            Self::Git { directory, reason } => {
                write!(formatter, "{}: git cannot tell which files it tracks ({reason})", directory.display())
            }
        }
    }
}

impl std::error::Error for FileError {}

/// 프로젝트 하나의 파일. 버전 관리에서 뺀 파일, `.git`, 심볼릭 링크는 목록에 넣지 않는다. `.gitignore`의 패턴은 git이 아직 관리하지
/// 않는 파일에만 적용되므로, 패턴에 맞아도 이미 관리하는 파일은 목록에 있다.
#[derive(Debug)]
pub struct ProjectFiles {
    project: PathBuf,
    listed: BTreeSet<ProjectPath>,
    /// 프로젝트 안에 있지만 이 프로젝트에서 고치는 코드가 아닌 디렉터리. 별도의 프로젝트, 설치한 라이브러리, 프로젝트에 이미 있는
    /// 저장소의 다른 worktree다.
    left_out: BTreeSet<ProjectPath>,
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

/// 프로젝트 디렉터리를 훑어 찾은 것.
struct Walked {
    /// `.gitignore`의 패턴에 맞지 않는 파일.
    files: BTreeSet<ProjectPath>,
    /// 프로젝트가 저장소 안에 있는지.
    in_repository: bool,
    /// 프로젝트 안에 따로 있는 저장소의 맨 위 디렉터리.
    nested_repositories: Vec<PathBuf>,
}

/// 프로젝트 디렉터리를 훑는다.
fn walk(project: &Path) -> Result<Walked, FileError> {
    let in_repository = project.ancestors().any(is_repository);
    let mut walked = Walked { files: BTreeSet::new(), in_repository, nested_repositories: Vec::new() };
    // git 저장소가 아니어도 `.gitignore`를 따른다. 점으로 시작하는 파일도 프로젝트의 파일이다. `.ignore`는 검색 도구의 설정이라 따르지
    // 않는다.
    let entries = WalkBuilder::new(project)
        .hidden(false)
        .ignore(false)
        .require_git(in_repository)
        .filter_entry(|entry| entry.file_name() != ".git")
        .build();
    for entry in entries {
        let entry = entry.map_err(|error| FileError::Disk {
            path: project.to_owned(),
            source: error.into_io_error().unwrap_or_else(|| io::Error::other("cannot be read")),
        })?;
        let Some(kind) = entry.file_type() else { continue };
        if kind.is_file() {
            walked.files.insert(path_in(project, entry.path())?);
        } else if kind.is_dir() && entry.depth() > 0 && is_repository(entry.path()) {
            walked.nested_repositories.push(entry.into_path());
        }
    }
    Ok(walked)
}

/// 디스크의 위치를 프로젝트의 경로로 바꾼다. 이름이 UTF-8이 아니면 알린다.
fn path_in(project: &Path, place: &Path) -> Result<ProjectPath, FileError> {
    ProjectPath::from_disk(project, place).ok_or_else(|| FileError::NameNotUtf8(place.to_owned()))
}

/// `path`가 `directories` 가운데 하나이거나 그 안에 있는지.
fn is_inside(path: &ProjectPath, directories: &BTreeSet<ProjectPath>) -> bool {
    path.ancestors().any(|above| directories.contains(&above))
}

impl ProjectFiles {
    /// `project` 디렉터리를 훑는다. 아래쪽 디렉터리에 이름이 `project_marker`인 파일이 있으면 별도의 프로젝트로 보고,
    /// 그 디렉터리의 파일은 목록에 넣지 않는다.
    ///
    /// # Errors
    /// 디렉터리를 읽지 못하거나, 이름이 UTF-8이 아닌 파일이 있거나, git 저장소인데 git에 물을 수 없으면 알린다.
    pub fn scan(project: &Path, project_marker: &str) -> Result<Self, FileError> {
        let project =
            fs::canonicalize(project).map_err(|source| FileError::Disk { path: project.to_owned(), source })?;
        let Walked { files: listed, in_repository, mut nested_repositories } = walk(&project)?;
        let mut files = Self { project, listed, left_out: BTreeSet::new(), separate_projects: BTreeSet::new() };
        let own_repository = in_repository.then(|| files.project.clone());
        let worktrees = added_worktrees(own_repository.as_deref(), &nested_repositories)?;
        nested_repositories.retain(|directory| !worktrees.iter().any(|worktree| directory.starts_with(worktree)));
        // 아래에서 표시로 삼는 파일의 사본이 worktree에도 있으므로 먼저 뺀다.
        files.leave_out(worktrees.iter().map(|worktree| path_in(&files.project, worktree)).collect::<Result<_, _>>()?);
        for repository in own_repository.iter().chain(&nested_repositories) {
            for place in tracked_files(repository)? {
                let path = path_in(&files.project, &place)?;
                if files.has_file(&path) {
                    files.listed.insert(path);
                }
            }
        }
        let below = |markers: &[&str]| -> BTreeSet<ProjectPath> {
            let marked =
                files.iter().filter(|path| markers.contains(&path.file_name())).filter_map(ProjectPath::parent);
            marked.filter(|directory| *directory != ProjectPath::project()).collect()
        };
        let installed: InstalledLibraries =
            serde_json::from_str(include_str!("installed_libraries.json")).unwrap_or_default();
        let installed: Vec<&str> = installed.markers.values().map(String::as_str).collect();
        let (separate_projects, libraries) = (below(&[project_marker]), below(&installed));
        files.leave_out(&separate_projects | &libraries);
        files.separate_projects = separate_projects;
        Ok(files)
    }

    /// 이 프로젝트에서 고치는 코드가 아닌 디렉터리를 뺀다.
    fn leave_out(&mut self, directories: BTreeSet<ProjectPath>) {
        self.left_out.extend(directories);
        let left_out = &self.left_out;
        self.listed.retain(|path| !is_inside(path, left_out));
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
    /// 프로젝트의 파일이 아니면 `None`.
    #[must_use]
    pub fn locate(&self, path: &Path) -> Option<ProjectPath> {
        let place = fs::canonicalize(self.project.join(path)).ok()?;
        self.own_path(&place).filter(|found| self.has_file(found))
    }

    /// 명령줄에 적은 경로에 아직 아무것도 없으면, 거기에 만들 파일의 경로. 이미 무엇이 있거나, 만들어도 프로젝트의 파일이 아니면
    /// `None`.
    #[must_use]
    pub fn vacant(&self, path: &Path) -> Option<ProjectPath> {
        let place = self.project.join(path);
        // 있는 디렉터리까지는 디스크에서 실제 위치를 찾고, 그 아래는 적은 대로 읽는다.
        let (written, mut found) =
            place.ancestors().skip(1).find_map(|above| Some((above, fs::canonicalize(above).ok()?)))?;
        for part in place.strip_prefix(written).ok()?.components() {
            match part {
                Component::Normal(name) => found.push(name),
                Component::ParentDir => {
                    found.pop();
                }
                Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
            }
        }
        let is_free = fs::symlink_metadata(&found).is_err_and(|error| error.kind() == ErrorKind::NotFound);
        is_free.then(|| self.own_path(&found)).flatten()
    }

    /// 디스크의 위치를 프로젝트의 경로로 바꾼다. 프로젝트 밖이거나 프로젝트에서 뺀 디렉터리 안이면 `None`.
    fn own_path(&self, place: &Path) -> Option<ProjectPath> {
        ProjectPath::from_disk(&self.project, place).filter(|path| !is_inside(path, &self.left_out))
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
