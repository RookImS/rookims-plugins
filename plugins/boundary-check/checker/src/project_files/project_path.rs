//! 프로젝트 안의 파일이나 디렉터리를 가리키는 경로.

use std::fmt;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

/// 프로젝트 디렉터리를 기준으로 한 경로. `/`로 잇고 `.`과 `..`은 남기지 않으므로, 글이 같으면 같은 곳을 가리킨다.
/// 프로젝트 디렉터리 자신은 빈 글로 담고 `.`으로 보여 준다.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProjectPath(String);

/// 경로로 쓸 수 없는 글인 까닭.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathError {
    /// 빈 글이다.
    Empty,
    /// 프로젝트가 아니라 디스크나 홈 디렉터리를 기준으로 적었다.
    Absolute,
    /// `/` 대신 `\`를 썼다.
    Backslash,
    /// `/`가 겹치거나 끝에 있다.
    EmptySegment,
    /// `..`이 프로젝트 디렉터리 밖을 가리킨다.
    OutsideProject,
}

impl fmt::Display for PathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "it is empty",
            Self::Absolute => "it must be relative",
            Self::Backslash => "it must use `/`",
            Self::EmptySegment => "it has an empty part between or after `/`",
            Self::OutsideProject => "it points outside the project",
        })
    }
}

impl std::error::Error for PathError {}

impl ProjectPath {
    /// 프로젝트 디렉터리 자신.
    #[must_use]
    pub fn project() -> Self {
        Self::default()
    }

    /// 프로젝트 디렉터리를 기준으로 적은 글을 읽는다.
    ///
    /// # Errors
    /// 상대 경로가 아니거나 프로젝트 밖을 가리키면 그 까닭을 돌려준다.
    pub fn parse(text: &str) -> Result<Self, PathError> {
        Self::project().join(text)
    }

    /// 이 디렉터리를 기준으로 적은 글을 읽는다. 프로젝트 안이면 `..`으로 위를 가리켜도 된다.
    ///
    /// # Errors
    /// 상대 경로가 아니거나 프로젝트 밖을 가리키면 그 까닭을 돌려준다.
    pub fn join(&self, relative: &str) -> Result<Self, PathError> {
        if relative.is_empty() {
            return Err(PathError::Empty);
        }
        if relative.starts_with('/') || relative.starts_with("~/") {
            return Err(PathError::Absolute);
        }
        if relative.contains('\\') {
            return Err(PathError::Backslash);
        }
        if relative.split('/').any(str::is_empty) {
            return Err(PathError::EmptySegment);
        }
        self.follow(relative).ok_or(PathError::OutsideProject)
    }

    /// 이 디렉터리를 기준으로, 우리가 정하지 않은 글(예: 코드, 다른 도구의 설정 파일)에 적힌 경로를 읽는다. 프로젝트 밖이면
    /// `None`이다. 운영체제처럼, 겹쳐 적거나 끝에 붙인 `/`는 없는 것으로 본다. 빈 글은 이 디렉터리다(예: Cargo가 읽는 `path = ""`).
    /// `\`는 Windows에서 `/`와 같으므로 `/`로 읽는다.
    #[must_use]
    pub fn join_loosely(&self, written: &str) -> Option<Self> {
        let written = written.replace('\\', "/");
        if written.starts_with('/') { None } else { self.follow(&written) }
    }

    /// 이 디렉터리에서 `relative`에 적힌 이름을 차례로 따라간 곳. 프로젝트 밖이면 `None`.
    fn follow(&self, relative: &str) -> Option<Self> {
        let mut segments: Vec<&str> = self.0.split('/').filter(|segment| !segment.is_empty()).collect();
        for segment in relative.split('/') {
            match segment {
                "" | "." => {}
                ".." => {
                    segments.pop()?;
                }
                name => segments.push(name),
            }
        }
        Some(Self(segments.join("/")))
    }

    /// 이 디렉터리에 바로 둔 파일. `name`은 코드에 정해 둔 파일 이름이라 `/`가 없다.
    #[must_use]
    pub fn file(&self, name: &'static str) -> Self {
        Self(if self.0.is_empty() { name.to_owned() } else { format!("{}/{name}", self.0) })
    }

    /// 바로 위의 디렉터리. 프로젝트 디렉터리 자신이면 `None`.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        if self.0.is_empty() {
            return None;
        }
        Some(Self(self.0.rsplit_once('/').map_or_else(String::new, |(above, _)| above.to_owned())))
    }

    /// 위의 디렉터리들. 가까운 것부터 프로젝트 디렉터리까지이고, 자신은 넣지 않는다.
    pub fn ancestors(&self) -> impl Iterator<Item = Self> + use<> {
        std::iter::successors(self.parent(), Self::parent)
    }

    /// `other`가 이 경로와 같거나 그 아래에 있는지.
    #[must_use]
    pub fn contains(&self, other: &Self) -> bool {
        self == other || other.relative_to(self).is_some()
    }

    /// `base` 디렉터리를 기준으로 적은 글. `base`의 아래에 있지 않으면 `None`.
    #[must_use]
    pub fn relative_to(&self, base: &Self) -> Option<&str> {
        if base.0.is_empty() {
            return (!self.0.is_empty()).then_some(self.0.as_str());
        }
        self.0.strip_prefix(base.0.as_str())?.strip_prefix('/')
    }

    /// 경로의 마지막 이름. 프로젝트 디렉터리 자신이면 빈 글이다.
    #[must_use]
    pub fn file_name(&self) -> &str {
        self.0.rsplit_once('/').map_or(self.0.as_str(), |(_, name)| name)
    }

    /// 파일 이름에서 마지막 점의 뒤. `.gitignore`처럼 점으로 시작하기만 하는 이름에는 없다.
    #[must_use]
    pub fn extension(&self) -> Option<&str> {
        let (before, extension) = self.file_name().rsplit_once('.')?;
        (!before.is_empty()).then_some(extension)
    }

    /// 디스크의 위치. `project`는 프로젝트 디렉터리다.
    pub(super) fn on_disk(&self, project: &Path) -> PathBuf {
        if self.0.is_empty() { project.to_owned() } else { project.join(&self.0) }
    }

    /// 디스크의 위치에서 만든다. `project` 아래에 있지 않거나 UTF-8이 아닌 이름이 있으면 `None`.
    pub(super) fn from_disk(project: &Path, path: &Path) -> Option<Self> {
        let mut segments = Vec::new();
        for component in path.strip_prefix(project).ok()?.components() {
            match component {
                Component::Normal(name) => segments.push(name.to_str()?),
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
            }
        }
        Some(Self(segments.join("/")))
    }
}

impl fmt::Display for ProjectPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(if self.0.is_empty() { "." } else { &self.0 })
    }
}

impl TryFrom<String> for ProjectPath {
    type Error = PathError;

    fn try_from(text: String) -> Result<Self, PathError> {
        Self::parse(&text)
    }
}

impl From<ProjectPath> for String {
    fn from(path: ProjectPath) -> Self {
        path.to_string()
    }
}
