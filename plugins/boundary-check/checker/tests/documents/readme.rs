//! README에 적은 사용 목록의 예시가 검사기가 읽는 형식인지 본다.

use boundary_check::actual_uses::use_list::uses::UseList;

#[test]
fn the_example_in_the_readme_is_a_list() {
    let (_, after) = include_str!("../../../README.ko.md").split_once("```json\n").unwrap();
    let (example, _) = after.split_once("```").unwrap();
    UseList::from_json(example).unwrap();
}
