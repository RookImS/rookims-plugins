//! 만든 실행 파일을 셸이나 훅이 부르듯 실행하는 방법과, 검사할 프로젝트를 만드는 방법.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output, Stdio};

#[allow(dead_code, reason = "테스트 파일마다 쓰는 방법이 다르다")]
#[path = "../../src/project_files/tests/sample_project.rs"]
pub mod sample_project;

/// `directory`에서 명령을 실행하고 (종료 코드, 표준 출력)을 돌려준다.
pub fn run(directory: &Path, arguments: &[&str], input: &str) -> (i32, String) {
    let Output { status, stdout, .. } = output(directory, arguments, input);
    (status.code().unwrap(), String::from_utf8(stdout).unwrap())
}

/// `directory`에서 `input`을 표준 입력으로 주고 명령을 실행한다.
pub fn output(directory: &Path, arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_boundary-check"))
        .args(arguments)
        .current_dir(directory)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}
