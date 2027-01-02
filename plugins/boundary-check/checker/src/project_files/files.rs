//! 프로젝트에 있는 파일의 목록과, 그 파일을 읽고 쓰는 함수.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};

use ignore::WalkBuilder;
use serde::Deserialize;

use crate::project_files::commit_files::CommitFiles;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::repositories::{added_worktrees, is_repository, merge_base, tracked_files};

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
    /// git이 어떤 파일을 관리하는지, 또는 커밋에 무엇이 담겼는지 알아내지 못했다.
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
                write!(formatter, "{}: git cannot tell which files there are ({reason})", directory.display())
            }
        }
    }
}

impl std::error::Error for FileError {}

/// 프로젝트 하나의 파일. 버전 관리에서 뺀 파일, `.git`, 심볼릭 링크는 목록에 넣지 않는다. `.gitignore`의 패턴은 git이 아직 관리하지
/// 않는 파일에만 적용되므로, 패턴에 맞아도 이미 관리하는 파일은 목록에 있다.
///
/// 지금 디스크에 있는 파일이거나, 커밋 하나에 담긴 파일이다. 어느 쪽이든 쓰는 방법은 같다.
#[derive(Debug)]
pub struct ProjectFiles {
    project: PathBuf,
    listed: BTreeSet<ProjectPath>,
    /// 프로젝트 안에 있지만 이 프로젝트에서 고치는 코드가 아닌 디렉터리. 별도의 프로젝트, 설치한 라이브러리, 프로젝트에 이미 있는
    /// 저장소의 다른 worktree다.
    left_out: BTreeSet<ProjectPath>,
    separate_projects: BTreeSet<ProjectPath>,
    /// 프로젝트 안에 따로 있는 저장소의 맨 위 디렉터리. 서브모듈도 내려받았으면 여기에 있다.
    nested_repositories: BTreeSet<ProjectPath>,
    /// 지금 서브모듈로 적혀 있는 디렉터리. 내려받지 않은 것도 있다.
    submodules: BTreeSet<ProjectPath>,
    /// 커밋에서 읽으면 그 커밋. 없으면 디스크에서 읽는다.
    past: Option<Past>,
}

/// 프로젝트를 커밋에서 읽을 때만 쓰는 것.
#[derive(Debug)]
struct Past {
    commit: CommitFiles,
    directories: Directories,
    /// 지금의 목록. 디스크에 있는데 여기에 없으면 버전 관리에서 뺀 파일이다. 그런 파일은 커밋에 담기지 않으므로, 그 커밋에서도 있던
    /// 것으로 본다.
    listed_now: BTreeSet<ProjectPath>,
    directories_now: Directories,
    /// 이 커밋에서 어떤 상태였는지 알 수 없는 저장소.
    unknown_repositories: BTreeSet<ProjectPath>,
}

/// 파일 목록에 있는 디렉터리마다, 그 안에 바로 있는 것의 이름.
#[derive(Debug)]
struct Directories(BTreeMap<ProjectPath, BTreeSet<String>>);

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

impl Directories {
    fn of<'a>(files: impl Iterator<Item = &'a ProjectPath>) -> Self {
        let mut found: BTreeMap<ProjectPath, BTreeSet<String>> = BTreeMap::new();
        for file in files {
            let mut below = file.clone();
            for above in file.ancestors() {
                let is_known = found.contains_key(&above);
                found.entry(above.clone()).or_default().insert(below.file_name().to_owned());
                if is_known {
                    break; // 그 위의 디렉터리에는 이미 적었다
                }
                below = above;
            }
        }
        Self(found)
    }

    fn has(&self, directory: &ProjectPath) -> bool {
        self.0.contains_key(directory)
    }

    fn names(&self, directory: &ProjectPath) -> impl Iterator<Item = &String> {
        self.0.get(directory).into_iter().flatten()
    }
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
        let mut files = Self::new(project, listed);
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
                } else if files.has_directory(&path) {
                    files.submodules.insert(path); // git이 관리하는 디렉터리는 서브모듈뿐이다
                }
            }
        }
        for repository in &nested_repositories {
            files.nested_repositories.insert(path_in(&files.project, repository)?);
        }
        files.leave_out_marked(project_marker);
        Ok(files)
    }

    /// 지금 커밋과 `revision`이 갈라진 커밋에 담긴 프로젝트. `revision`이 지금 커밋의 앞에 있으면 바로 그 커밋이다. 디스크는 바꾸지
    /// 않는다.
    ///
    /// # Errors
    /// git 저장소가 아니거나, 그런 커밋이 없거나, 이름이 UTF-8이 아닌 파일이 있으면 알린다.
    pub fn at_merge_base(&self, revision: &str, project_marker: &str) -> Result<Self, FileError> {
        let commit = CommitFiles::read(&self.project, &merge_base(&self.project, revision)?)?;
        let mut files = Self::new(self.project.clone(), commit.paths().cloned().collect());
        files.past = Some(Past {
            unknown_repositories: self.unknown_at(&commit),
            directories: Directories::of(commit.paths()),
            commit,
            listed_now: self.listed.clone(),
            directories_now: Directories::of(self.listed.iter()),
        });
        files.leave_out_marked(project_marker);
        Ok(files)
    }

    fn new(project: PathBuf, listed: BTreeSet<ProjectPath>) -> Self {
        let (left_out, separate_projects) = (BTreeSet::new(), BTreeSet::new());
        let (nested_repositories, submodules) = (BTreeSet::new(), BTreeSet::new());
        Self { project, listed, left_out, separate_projects, nested_repositories, submodules, past: None }
    }

    /// `commit`에서 어떤 상태였는지 알 수 없는 저장소.
    fn unknown_at(&self, commit: &CommitFiles) -> BTreeSet<ProjectPath> {
        let recorded = commit.submodules();
        let is_unknown = |place: &&ProjectPath| {
            let is_submodule_now = self.submodules.contains(*place);
            match recorded.get(*place) {
                // 지금도 내려받지 않은 서브모듈이면, 두 시점 모두 몰라서 비교한 결과가 달라지지 않는다.
                Some(is_known) => !is_known && (!is_submodule_now || self.nested_repositories.contains(*place)),
                // 저장소는 서브모듈일 때만 커밋에 적힌다. 지금 서브모듈이면 그 커밋 뒤에 더한 것이라, 그때는 없었다.
                None => !is_submodule_now,
            }
        };
        recorded.keys().chain(&self.nested_repositories).filter(is_unknown).cloned().collect()
    }

    /// 목록에 있는 파일의 이름으로, 별도의 프로젝트와 설치한 라이브러리를 찾아 뺀다.
    fn leave_out_marked(&mut self, project_marker: &str) {
        let below = |markers: &[&str]| -> BTreeSet<ProjectPath> {
            let marked = self.iter().filter(|path| markers.contains(&path.file_name())).filter_map(ProjectPath::parent);
            marked.filter(|directory| *directory != ProjectPath::project()).collect()
        };
        let installed: InstalledLibraries =
            serde_json::from_str(include_str!("installed_libraries.json")).unwrap_or_default();
        let installed: Vec<&str> = installed.markers.values().map(String::as_str).collect();
        let (separate_projects, libraries) = (below(&[project_marker]), below(&installed));
        self.leave_out(&separate_projects | &libraries);
        self.separate_projects = separate_projects;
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

    /// 프로젝트 안에 따로 있는 저장소 가운데, 어떤 상태였는지 몰라 지금과 비교한 결과가 틀릴 수 있는 것. 디스크에서 읽을 때는 없다.
    /// 커밋에서 읽을 때는 서브모듈이 아닌 저장소와, 그때의 파일을 모르는 서브모듈이다. 서브모듈은 그 뒤에 지웠어도 넣고, 지금도
    /// 내려받지 않았으면 넣지 않는다.
    pub fn unknown_repositories(&self) -> impl Iterator<Item = &ProjectPath> {
        self.past.iter().flat_map(|past| &past.unknown_repositories)
    }

    /// 파일이 있는지. 버전 관리에서 뺀 파일도 디스크에 있으면 있는 것으로 본다. 심볼릭 링크는 파일로 치지 않는다.
    #[must_use]
    pub fn has_file(&self, path: &ProjectPath) -> bool {
        let is_on_disk = || self.exact_entry(path).is_some_and(|kind| kind.is_file());
        match &self.past {
            None => self.listed.contains(path) || is_on_disk(),
            Some(past) => past.commit.has(path) || (!past.listed_now.contains(path) && is_on_disk()),
        }
    }

    /// 디렉터리가 있는지. 심볼릭 링크는 디렉터리로 치지 않는다.
    #[must_use]
    pub fn has_directory(&self, path: &ProjectPath) -> bool {
        let is_on_disk = || self.exact_entry(path).is_some_and(|kind| kind.is_dir());
        *path == ProjectPath::project()
            || match &self.past {
                None => is_on_disk(),
                Some(past) => past.directories.has(path) || (!past.directories_now.has(path) && is_on_disk()),
            }
    }

    /// 디렉터리에 바로 있는 것의 이름. 버전 관리에서 뺀 것도 넣는다. 디렉터리가 없으면 비어 있다.
    #[must_use]
    pub fn names_in(&self, directory: &ProjectPath) -> BTreeSet<String> {
        let entries = fs::read_dir(directory.on_disk(&self.project)).into_iter().flatten().flatten();
        let mut names: BTreeSet<String> = entries.filter_map(|entry| entry.file_name().into_string().ok()).collect();
        if let Some(past) = &self.past {
            past.directories_now.names(directory).for_each(|name| {
                names.remove(name);
            });
            names.extend(past.directories.names(directory).cloned());
        }
        names
    }

    /// 파일의 글을 읽는다.
    ///
    /// # Errors
    /// 파일이 없거나 UTF-8 글이 아니면 알린다.
    pub fn read_text(&self, path: &ProjectPath) -> Result<String, FileError> {
        let place = path.on_disk(&self.project);
        match &self.past {
            None => read_text_at(&place),
            Some(past) => past.commit.read_text(path, &place),
        }
    }

    /// 파일의 글을 새로 쓴다. 있던 파일이면 덮어쓴다.
    ///
    /// # Errors
    /// 쓰지 못하면 알린다. 커밋에서 읽은 프로젝트에는 쓸 수 없다.
    pub fn write_text(&self, path: &ProjectPath, text: &str) -> Result<(), FileError> {
        let place = path.on_disk(&self.project);
        let written =
            if self.past.is_some() { Err(ErrorKind::ReadOnlyFilesystem.into()) } else { fs::write(&place, text) };
        written.map_err(|source| FileError::Disk { path: place, source })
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
