//! 여러 파일을 한꺼번에 가리키는 패턴. 문법은 규칙 문서의 2.4절에 있다.

use globset::{GlobBuilder, GlobMatcher};

use crate::project_files::project_path::{PathError, ProjectPath};

/// `*`는 이름 하나 안에서, `**`는 여러 디렉터리에 걸쳐 아무 글자나 가리킨다. 끝의 `/`는 그 아래 전체를 뜻한다.
/// 다른 글자는 적힌 그대로 읽으므로, 이름에 대괄호가 든 파일도 그대로 적으면 된다.
#[derive(Clone, Debug)]
pub(super) struct PathPattern {
    text: String,
    matcher: GlobMatcher,
}

impl PathPattern {
    /// 적은 글을 읽는다. 프로젝트 안의 경로로 쓸 수 없는 글이면 까닭을 돌려준다.
    pub(super) fn parse(text: &str) -> Result<Self, String> {
        let directory = text.strip_suffix('/');
        let path = ProjectPath::parse(directory.unwrap_or(text)).map_err(|error: PathError| error.to_string())?;
        let mut glob = String::new();
        for letter in path.to_string().chars() {
            if matches!(letter, '?' | '[' | ']' | '{' | '}' | '\\') {
                glob.push('\\');
            }
            glob.push(letter);
        }
        // 라이브러리는 이름 전체가 `**`일 때만 여러 디렉터리에 걸치게 한다. 이름의 일부이면 두 경우를 나란히 적는다.
        let part = |name: &str| if name == "**" { name.to_owned() } else { name.replace("**", "{*,*/**/*}") };
        let mut glob = glob.split('/').map(part).collect::<Vec<_>>().join("/");
        if directory.is_some() {
            glob.push_str("/**");
        }
        let built = GlobBuilder::new(&glob).literal_separator(true).backslash_escape(true).build();
        let matcher = built.map_err(|error| error.kind().to_string())?.compile_matcher();
        Ok(Self { text: text.to_owned(), matcher })
    }

    /// 적은 그대로의 글.
    pub(super) fn as_str(&self) -> &str {
        &self.text
    }

    /// 파일이 패턴에 맞는지.
    pub(super) fn matches(&self, file: &ProjectPath) -> bool {
        self.matcher.is_match(file.to_string())
    }
}
