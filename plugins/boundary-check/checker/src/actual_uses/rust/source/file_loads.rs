//! `include_str!`처럼 컴파일할 때 파일을 불러오는 매크로의 인자에서, 어느 파일인지 읽는다.

use proc_macro2::TokenStream;
use syn::parse::Parser as _;
use syn::punctuated::Punctuated;
use syn::{Expr, Lit, Macro, Token};

use crate::actual_uses::rust::source::attributes::text_of;
use crate::actual_uses::rust::source::file_code::LoadedFile;

/// Cargo가 테스트를 컴파일할 때, 실행 파일의 위치를 담는 환경 변수의 앞부분.
const PROGRAM_VARIABLE: &str = "CARGO_BIN_EXE_";
/// Cargo가 패키지의 디렉터리를 담는 환경 변수.
const PACKAGE_VARIABLE: &str = "CARGO_MANIFEST_DIR";
/// Cargo가 빌드 스크립트가 파일을 만들 디렉터리를 담는 환경 변수.
const BUILD_VARIABLE: &str = "OUT_DIR";

/// 경로가 식의 모양이 아닌 까닭.
const UNREADABLE: &str = "the path of the file it loads cannot be read";

/// 경로를 이루는 글. 앞에 패키지의 디렉터리가 올 수 있다.
#[derive(Default)]
struct Written {
    starts_at_package: bool,
    text: String,
}

/// 매크로의 본문에서 `arguments`를 받은 매크로가 불러오는 파일. 상대 경로는 매크로를 정의한 파일이 아니라 부른 파일에서부터 찾는다.
pub(super) fn loaded_by_caller(arguments: &TokenStream) -> LoadedFile {
    match loaded_file(arguments) {
        LoadedFile::Beside(_) | LoadedFile::Unknown(UNREADABLE) => {
            LoadedFile::Unknown("the file it loads depends on where the macro is called and what it receives")
        }
        file => file,
    }
}

/// `arguments`를 받은 매크로가 불러오는 파일.
pub(super) fn loaded_file(arguments: &TokenStream) -> LoadedFile {
    let parsed = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(arguments.clone());
    let Some(path) = parsed.ok().and_then(|parsed| parsed.into_iter().next()) else {
        return LoadedFile::Unknown(UNREADABLE);
    };
    let mut written = Written::default();
    match written.add(&path) {
        Err(reason) => LoadedFile::Unknown(reason),
        // 패키지의 디렉터리에 글을 그대로 이어 붙인 것이므로, 그 디렉터리를 `.`으로 적으면 거기에서부터의 경로가 된다.
        Ok(()) if written.starts_at_package => LoadedFile::InPackage(format!(".{}", written.text)),
        Ok(()) => LoadedFile::Beside(written.text),
    }
}

/// `arguments`를 받아 환경 변수를 읽는 매크로가 실행 파일을 가리키면, 그 실행 파일.
pub(super) fn program(arguments: &TokenStream) -> Option<LoadedFile> {
    let name = variable(arguments)?.strip_prefix(PROGRAM_VARIABLE)?.to_owned();
    Some(LoadedFile::Program(name))
}

fn variable(arguments: &TokenStream) -> Option<String> {
    let parsed = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(arguments.clone()).ok()?;
    text_of(parsed.first()?)
}

impl Written {
    fn add(&mut self, part: &Expr) -> Result<(), &'static str> {
        match part {
            Expr::Lit(one) => {
                self.text.push_str(&match &one.lit {
                    Lit::Str(text) => text.value(),
                    Lit::Char(one) => one.value().to_string(),
                    Lit::Int(number) => number.base10_digits().to_owned(),
                    _ => return Err("the path of the file it loads is computed"),
                });
                Ok(())
            }
            Expr::Group(group) => self.add(&group.expr),
            Expr::Paren(inside) => self.add(&inside.expr),
            Expr::Macro(call) => self.add_macro(&call.mac),
            _ => Err("the path of the file it loads is computed"),
        }
    }

    fn add_macro(&mut self, call: &Macro) -> Result<(), &'static str> {
        let name = call.path.segments.last().map_or_default(|one| one.ident.to_string());
        match name.as_str() {
            "concat" => {
                let parts = Punctuated::<Expr, Token![,]>::parse_terminated.parse2(call.tokens.clone());
                parts.map_err(|_| UNREADABLE)?.iter().try_for_each(|one| self.add(one))
            }
            "env" => match variable(&call.tokens).as_deref() {
                Some(PACKAGE_VARIABLE) if self.text.is_empty() => {
                    self.starts_at_package = true;
                    Ok(())
                }
                Some(BUILD_VARIABLE) => Err("the file it loads is made while the package is built"),
                _ => Err("the path of the file it loads depends on an environment variable"),
            },
            _ => Err("the path of the file it loads is computed"),
        }
    }
}
