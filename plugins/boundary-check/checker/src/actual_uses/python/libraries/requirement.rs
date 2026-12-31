//! 의존을 적은 글에서 이름을 읽는다.

/// 의존 하나를 적은 글에서 라이브러리의 이름.
///
/// 이름은 맨 앞에 오고, 그 뒤에는 선택 기능, 버전, 조건, 주소만 올 수 있다(PEP 508). conda는 이름의 앞에 채널을
/// 붙인다(`conda-forge::numpy`). pip은 이름 없이 주소만 적은 것의 이름을 `#egg=`로 적는다.
pub(super) fn requirement_name(text: &str) -> Option<&str> {
    let text = text.split(['#', '&']).find_map(|part| part.strip_prefix("egg=")).unwrap_or(text);
    let text = text.rsplit("::").next()?.trim();
    let end = text.find(|one: char| !(one.is_ascii_alphanumeric() || "-_.".contains(one))).unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let is_name = name.starts_with(|one: char| one.is_ascii_alphanumeric());
    let ends = rest.chars().next().is_none_or(|one| one.is_whitespace() || "[(<>=!~;@".contains(one));
    (is_name && ends).then_some(name)
}

/// 의존 목록 파일에 `# import cv2`처럼 적은 이름. 배포하는 이름과 불러오는 이름이 전혀 다른 라이브러리를 이렇게 적는다.
///
/// `import`까지 적은 주석만 본다. 이름만 적은 주석까지 보면 `uvicorn  # server` 같은 보통 주석이 라이브러리의 이름이 된다.
pub(super) fn names_in_import_comments(text: &str) -> impl Iterator<Item = &str> {
    let comments = text.lines().filter_map(|line| line.rsplit_once('#')?.1.trim().strip_prefix("import "));
    comments.flat_map(|names| names.split(','))
}
