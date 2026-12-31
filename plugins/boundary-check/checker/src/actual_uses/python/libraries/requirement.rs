//! 의존을 적은 글에서 이름을 읽는다.

/// 의존 하나를 적은 글에서 라이브러리의 이름.
///
/// 이름은 맨 앞에 오고, 그 뒤에는 선택 기능, 버전, 조건, 주소만 올 수 있다(PEP 508). conda는 이름의 앞에 채널을
/// 붙인다(`conda-forge::numpy`). pip은 이름 없이 주소만 적은 것의 이름을 `#egg=`로 적는다.
pub(super) fn requirement_name(text: &str) -> Option<&str> {
    let text = text.split(['#', '&']).find_map(|part| part.strip_prefix("egg=")).unwrap_or(text);
    let text = text.rsplit("::").next()?.trim();
    let end = text.find(|one: char| !is_name_letter(one)).unwrap_or(text.len());
    let (name, rest) = text.split_at(end);
    let is_name = name.starts_with(|one: char| one.is_ascii_alphanumeric());
    let ends = rest.chars().next().is_none_or(|one| one.is_whitespace() || "[(<>=!~;@".contains(one));
    (is_name && ends).then_some(name)
}

/// 의존을 적은 줄에 `# import cv2`처럼 적은 이름. 배포하는 이름과 불러오는 이름이 전혀 다른 라이브러리를 이렇게 적는다.
/// `is_listed`는 의존으로 적은 라이브러리의 이름인지 가린다.
///
/// 보통 주석이 라이브러리의 이름이 되지 않게, `import`까지 적은 것만 보고(예: `uvicorn  # server`는 보지 않는다), 의존이 없는 줄은
/// 보지 않는다(예: 린터의 규칙을 고르는 `"I",  # import sorting`).
pub(super) fn names_in_import_comments(text: &str, is_listed: impl Fn(&str) -> bool) -> impl Iterator<Item = &str> {
    let commented = text.lines().filter_map(move |line| {
        let (code, comment) = line.rsplit_once('#')?;
        let names = comment.trim().strip_prefix("import ")?;
        code.split(|one: char| !is_name_letter(one)).any(&is_listed).then_some(names)
    });
    commented.flat_map(|names| names.split(','))
}

/// 라이브러리의 이름에 쓸 수 있는 글자인지.
fn is_name_letter(one: char) -> bool {
    one.is_ascii_alphanumeric() || "-_.".contains(one)
}
