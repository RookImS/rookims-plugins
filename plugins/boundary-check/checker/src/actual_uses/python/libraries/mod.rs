//! 불러온 이름이 외부 라이브러리인지 알려고, 프로젝트가 의존을 적어 둔 파일을 읽는 것.

mod file_formats;
pub(super) mod known_libraries;
mod requirement;
mod setup_script;
