//! 어긋난 곳을 맡은 경계. 공개하는 파일은 `_interface.toml`에 있다.

pub mod check;
mod comparison;
pub mod finding;
mod judgement;
mod message_templates;

#[cfg(test)]
mod tests;
