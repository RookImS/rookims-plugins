//! 커밋에 담긴 파일의 목록과 내용을 git에서 읽는다. 디스크의 파일은 읽지도 바꾸지도 않는다.

use std::collections::BTreeMap;
use std::io::{self, BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};
use std::sync::{Mutex, PoisonError};

use crate::project_files::files::FileError;
use crate::project_files::project_path::ProjectPath;
use crate::project_files::repositories::{ask_git, git_in};

/// 커밋 하나에 담긴 파일. 서브모듈의 파일도 그 커밋에 적힌 대로 담는다.
#[derive(Debug)]
pub(super) struct CommitFiles {
    files: BTreeMap<ProjectPath, Content>,
    stores: Vec<ContentStore>,
    /// 커밋에 적힌 서브모듈의 디렉터리마다, 그 파일을 아는지. 커밋이 가리키는 서브모듈의 커밋을 내려받지 않았으면 모른다.
    submodules: BTreeMap<ProjectPath, bool>,
}

/// 파일의 내용이 있는 곳.
#[derive(Debug)]
struct Content {
    /// 몇 번째 저장소에 있는지.
    store: usize,
    /// 그 저장소에서 내용을 가리키는 이름.
    id: String,
}

/// 저장소 하나에서 파일의 내용을 읽는 `git cat-file --batch` 프로세스. 파일마다 git을 새로 실행하면 몇 ms씩 걸리므로, 하나를 계속
/// 실행해 두고 여러 스레드가 번갈아 쓴다.
#[derive(Debug)]
struct ContentStore {
    directory: PathBuf,
    running: Mutex<Running>,
}

#[derive(Debug)]
struct Running {
    git: Child,
    /// 닫으면 git이 끝난다.
    questions: Option<ChildStdin>,
    answers: BufReader<ChildStdout>,
}

impl CommitFiles {
    /// `project` 디렉터리에서 `commit`에 담긴 파일. 심볼릭 링크는 디스크를 훑을 때처럼 넣지 않는다.
    pub(super) fn read(project: &Path, commit: &str) -> Result<Self, FileError> {
        let mut found = Self { files: BTreeMap::new(), stores: Vec::new(), submodules: BTreeMap::new() };
        found.add(project, project, commit)?;
        Ok(found)
    }

    /// 저장소 안의 디렉터리 `directory`에서 `commit`에 담긴 것을 더한다.
    fn add(&mut self, project: &Path, directory: &Path, commit: &str) -> Result<(), FileError> {
        let store = self.stores.len();
        self.stores.push(ContentStore::open(directory)?);
        let answer = ask_git(directory, &["ls-tree", "-r", "-z", commit])?;
        for entry in answer.split(|byte| *byte == 0).filter(|entry| !entry.is_empty()) {
            let entry = String::from_utf8_lossy(entry);
            let unexpected = || FileError::Git {
                directory: directory.to_owned(),
                reason: format!("unexpected answer about the files of a commit: {entry}"),
            };
            // `<모드> <종류> <이름>\t<경로>`. 모드가 100으로 시작하면 파일, 120이면 심볼릭 링크, 160이면 서브모듈이다.
            let (about, name) = entry.split_once('\t').ok_or_else(unexpected)?;
            let [mode, _, id] = about.split(' ').collect::<Vec<_>>()[..] else { return Err(unexpected()) };
            let place = directory.join(name);
            let path = ProjectPath::from_disk(project, &place)
                .filter(|_| !name.contains(char::REPLACEMENT_CHARACTER))
                .ok_or_else(|| FileError::NameNotUtf8(place.clone()))?;
            if mode.starts_with("100") {
                self.files.insert(path, Content { store, id: id.to_owned() });
            } else if mode.starts_with("160") {
                let is_known = has_commit(&place, id);
                if is_known {
                    self.add(project, &place, id)?;
                }
                self.submodules.insert(path, is_known);
            }
        }
        Ok(())
    }

    pub(super) fn paths(&self) -> impl Iterator<Item = &ProjectPath> {
        self.files.keys()
    }

    pub(super) fn has(&self, path: &ProjectPath) -> bool {
        self.files.contains_key(path)
    }

    /// 커밋에 적힌 서브모듈의 디렉터리마다, 그 파일을 아는지.
    pub(super) fn submodules(&self) -> &BTreeMap<ProjectPath, bool> {
        &self.submodules
    }

    /// 파일의 내용. 커밋에 없거나 UTF-8이 아니면, 디스크에서 읽을 때와 같은 오류를 돌려준다.
    pub(super) fn read_text(&self, path: &ProjectPath, place: &Path) -> Result<String, FileError> {
        let failed = |source: io::Error| FileError::Disk { path: place.to_owned(), source };
        let Some(Content { store, id }) = self.files.get(path) else { return Err(failed(ErrorKind::NotFound.into())) };
        io::read_to_string(self.stores[*store].read(id)?.as_slice()).map_err(failed)
    }
}

/// `directory`의 저장소에 `commit`이 있는지.
fn has_commit(directory: &Path, commit: &str) -> bool {
    ask_git(directory, &["cat-file", "-e", &format!("{commit}^{{commit}}")]).is_ok()
}

impl ContentStore {
    fn open(directory: &Path) -> Result<Self, FileError> {
        let mut git = git_in(directory)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| failed(directory, format!("git did not run: {error}")))?;
        let (questions, Some(answers)) = (git.stdin.take(), git.stdout.take()) else {
            return Err(failed(directory, "git did not open its input and output".to_owned()));
        };
        let running = Running { git, questions, answers: BufReader::new(answers) };
        Ok(Self { directory: directory.to_owned(), running: Mutex::new(running) })
    }

    fn read(&self, id: &str) -> Result<Vec<u8>, FileError> {
        // 다른 스레드가 읽다가 멈춰 답이 밀렸으면, 답에 적힌 이름이 달라 아래에서 오류가 된다.
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        running.ask(id).map_err(|error| failed(&self.directory, format!("the content `{id}` cannot be read: {error}")))
    }
}

impl Running {
    /// 이름을 한 줄로 넘기면 git이 `<이름> blob <길이>`, 내용, 줄바꿈을 차례로 출력한다.
    fn ask(&mut self, id: &str) -> io::Result<Vec<u8>> {
        let questions = self.questions.as_mut().ok_or(ErrorKind::BrokenPipe)?;
        writeln!(questions, "{id}")?;
        questions.flush()?;
        let mut about = String::new();
        self.answers.read_line(&mut about)?;
        let length = about.trim_end().strip_prefix(id).and_then(|rest| rest.strip_prefix(" blob ")?.parse().ok());
        let length: usize = length.ok_or_else(|| io::Error::other(format!("git answered `{}`", about.trim_end())))?;
        let mut content = vec![0; length + 1];
        self.answers.read_exact(&mut content)?;
        content.pop();
        Ok(content)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.questions = None;
        // 이미 끝났거나 기다릴 수 없어도, 읽은 내용은 달라지지 않는다.
        let _ = self.git.wait();
    }
}

fn failed(directory: &Path, reason: String) -> FileError {
    FileError::Git { directory: directory.to_owned(), reason }
}
