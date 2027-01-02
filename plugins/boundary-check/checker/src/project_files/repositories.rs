//! 프로젝트와 그 안에 있는 git 저장소에 관해 git에 묻는 일.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::project_files::files::FileError;

/// git에 저장소가 어디인지 알려 주는 환경 변수. git 훅에서 실행하면 그 훅의 저장소가 적혀 있어, 디렉터리의 위치로 저장소를 찾지
/// 못한다.
const REPOSITORY_VARIABLES: [&str; 4] = ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];

/// 저장소의 자료가 있는 디렉터리.
struct RepositoryData {
    /// 이 작업 디렉터리의 자료(예: 지금 커밋)가 있는 곳.
    own: PathBuf,
    /// 같은 저장소의 작업 디렉터리가 함께 쓰는 자료(예: 커밋한 내용)가 있는 곳.
    shared: PathBuf,
}

impl RepositoryData {
    /// `git worktree add`로 더한 작업 디렉터리인지. 저장소를 만들거나 clone한 디렉터리와 submodule에서는 두 자료가 한곳에 있다.
    fn is_of_added_worktree(&self) -> bool {
        self.own != self.shared
    }
}

/// git 저장소의 맨 위 디렉터리인지. worktree와 submodule에서는 `.git`이 파일이다.
pub(super) fn is_repository(directory: &Path) -> bool {
    let place = directory.join(".git");
    place.is_file() || place.join("HEAD").is_file()
}

/// git 저장소 안의 디렉터리 `directory`에서 git이 관리하는 파일의 위치. 디스크에서 지운 파일도 나온다.
pub(super) fn tracked_files(directory: &Path) -> Result<Vec<PathBuf>, FileError> {
    let answer = ask_git(directory, &["ls-files", "--cached", "-z"])?;
    let names = answer.split(|byte| *byte == 0).filter(|name| !name.is_empty());
    let place = |name: &[u8]| {
        let unwritable = || FileError::NameNotUtf8(directory.join(String::from_utf8_lossy(name).as_ref()));
        std::str::from_utf8(name).map(|name| directory.join(name)).map_err(|_| unwritable())
    };
    names.map(place).collect()
}

/// `nested` 가운데, 프로젝트에 이미 있는 저장소에 `git worktree add`로 더한 작업 디렉터리. `nested`는 프로젝트 안에서 찾은 저장소의 맨
/// 위 디렉터리이고, `project`는 프로젝트가 저장소 안에 있을 때의 프로젝트 디렉터리다.
pub(super) fn added_worktrees(project: Option<&Path>, nested: &[PathBuf]) -> Result<Vec<PathBuf>, FileError> {
    // 더한 작업 디렉터리에서는 `.git`이 언제나 파일이므로, 그런 것이 없으면 git에 물을 것도 없다.
    if !nested.iter().any(|directory| directory.join(".git").is_file()) {
        return Ok(Vec::new());
    }
    let (mut in_project, mut added) = (BTreeSet::new(), Vec::new());
    if let Some(project) = project {
        in_project.insert(repository_data(project)?.shared);
    }
    for directory in nested {
        let data = repository_data(directory)?;
        if data.is_of_added_worktree() {
            added.push((directory, data.shared));
        } else {
            in_project.insert(data.shared);
        }
    }
    // 프로젝트에 없는 저장소의 것이면 모두 둔다. 그 코드는 더한 작업 디렉터리에만 있고, 둘 이상이어도 어느 것이 이 프로젝트에서 고치는
    // 코드인지 알 수 없다.
    Ok(added.into_iter().filter(|(_, shared)| in_project.contains(shared)).map(|(place, _)| place.clone()).collect())
}

/// git 저장소 안의 디렉터리 `directory`에서, 그 저장소의 자료가 있는 곳을 묻는다.
fn repository_data(directory: &Path) -> Result<RepositoryData, FileError> {
    let answer = ask_git(directory, &["rev-parse", "--git-dir", "--git-common-dir"])?;
    let answer = String::from_utf8(answer).map_err(|_| FileError::NameNotUtf8(directory.to_owned()))?;
    let Some((own, shared)) = answer.trim_end().split_once('\n') else {
        let reason = format!("unexpected answer about where its data is: {answer}");
        return Err(FileError::Git { directory: directory.to_owned(), reason });
    };
    // git은 `directory`를 기준으로 한 상대 경로로 답하기도 한다.
    let place = |written: &str| {
        let path = directory.join(written);
        fs::canonicalize(&path).map_err(|source| FileError::Disk { path, source })
    };
    Ok(RepositoryData { own: place(own)?, shared: place(shared)? })
}

/// 지금 커밋과 `revision`이 갈라진 커밋의 이름. `revision`이 지금 커밋의 앞에 있으면 바로 그 커밋이다.
pub(super) fn merge_base(directory: &Path, revision: &str) -> Result<String, FileError> {
    // git은 찾지 못했을 때 까닭을 적지 않고 끝나기도 한다.
    let ask = |arguments: &[&str], unfound: &str| match ask_git(directory, arguments) {
        Err(FileError::Git { directory, reason }) if reason.is_empty() => {
            let missing =
                if is_shallow(&directory) { "; this clone is shallow, so it lacks older commits" } else { "" };
            Err(FileError::Git { directory, reason: format!("`{revision}` {unfound}{missing}") })
        }
        answer => answer.map(|answer| String::from_utf8_lossy(&answer).trim_end().to_owned()),
    };
    let commit = ask(&["rev-parse", "--verify", "--quiet", &format!("{revision}^{{commit}}")], "names no commit")?;
    ask(&["merge-base", &commit, "HEAD"], "has no commit in common with the current one")
}

/// 최근 커밋만 내려받은 저장소인지.
fn is_shallow(directory: &Path) -> bool {
    ask_git(directory, &["rev-parse", "--is-shallow-repository"]).is_ok_and(|answer| answer.starts_with(b"true"))
}

/// `directory`에서 git을 실행할 명령.
pub(super) fn git_in(directory: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(directory);
    for variable in REPOSITORY_VARIABLES {
        command.env_remove(variable);
    }
    command
}

/// `directory`에서 git을 실행하고, 출력한 것을 돌려준다.
pub(super) fn ask_git(directory: &Path, arguments: &[&str]) -> Result<Vec<u8>, FileError> {
    let failed = |reason: String| FileError::Git { directory: directory.to_owned(), reason };
    let answer =
        git_in(directory).args(arguments).output().map_err(|error| failed(format!("git did not run: {error}")))?;
    if !answer.status.success() {
        return Err(failed(String::from_utf8_lossy(&answer.stderr).trim().to_owned()));
    }
    Ok(answer.stdout)
}
