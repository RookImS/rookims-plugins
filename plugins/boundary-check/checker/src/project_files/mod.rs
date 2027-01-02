//! 프로젝트의 파일을 맡은 경계. 공개하는 파일은 `_interface.toml`에 있다.

mod commit_files;
pub mod files;
pub mod project_path;
mod repositories;

#[cfg(test)]
pub(crate) mod tests;
