//! 선언한 구조를 맡은 경계. 공개하는 파일은 `_interface.toml`에 있다.

pub mod access;
mod consistency;
pub mod declaration_files;
pub mod declaration_problem;
pub mod declarations;
pub mod overview;

#[cfg(test)]
mod tests;
