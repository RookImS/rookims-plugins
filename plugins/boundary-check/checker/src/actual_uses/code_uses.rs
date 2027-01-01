//! 검사기가 읽을 수 있는 언어의 코드를 모두 읽어, 쓰는 것을 목록 하나로 돌려준다.

use std::collections::BTreeSet;

use crate::actual_uses::python::python_uses;
use crate::actual_uses::rust::rust_uses;
use crate::actual_uses::use_list::uses::UseList;
use crate::project_files::files::ProjectFiles;

/// `files`의 코드가 쓰는 것. `states`는 이름이 나오는 곳을 찾을 상태로, 인터페이스 파일에 소유한다고 적은 글 그대로 넘긴다.
/// 읽지 못하는 언어의 파일은 `read_files`에 나오지 않는다.
#[must_use]
pub fn uses_in_code(files: &ProjectFiles, states: &BTreeSet<String>) -> UseList {
    let mut list = python_uses::uses(files, states);
    list.extend(rust_uses::uses(files, states));
    list
}
