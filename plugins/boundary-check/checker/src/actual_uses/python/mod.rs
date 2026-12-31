//! Python 코드가 쓰는 것을 맡은 경계. 공개하는 파일은 `_interface.toml`에 있다.

mod libraries;
mod names;
pub mod python_uses;
mod source;
mod usage;

#[cfg(test)]
mod tests;
