//! 목록이 알아내지 못했거나 빠뜨린 것을 조용히 통과시키지 않는지 본다.

use crate::actual_uses::use_list::uses::UseList;
use crate::violations::tests::example_project::{codes, file_use, findings, path, sound, unresolved};

#[test]
fn what_cannot_be_judged_is_never_passed_silently() {
    let mut list = sound();
    list.unresolved.extend([unresolved("app/order/order_service.py", 8), unresolved("app/lab/new_order.py", 8)]);
    let found = findings(&list, "");
    assert_eq!((codes(&found), found[0].line), (vec!["unresolved"], Some(8)));

    // 읽지 못한 파일은 읽은 파일에 넣지 않고, 줄 없이 까닭만 적는다. 읽지 않은 파일로 또 알리지 않는다.
    let mut broken = sound();
    broken.read_files.remove(&path("app/app_main.py"));
    broken.unresolved.insert(unresolved("app/app_main.py", 0));
    let found = findings(&broken, "");
    assert_eq!((codes(&found), found[0].line), (vec!["unresolved"], None));
}

#[test]
fn a_file_the_list_does_not_cover_is_reported() {
    let codes_after = |change: fn(&mut UseList)| {
        let mut list = sound();
        change(&mut list);
        let found = findings(&list, "");
        (codes(&found).join(" "), found.first().map_or_else(String::new, |one| one.message.clone()))
    };
    let (code, message) = codes_after(|list| {
        list.read_files = [path("app/order/order_service.py")].into();
    });
    assert_eq!(code, "files_not_read");
    assert!(message.contains("`app/api.py`, `app/app_main.py`") && message.contains(" and 20 more"), "{message}");

    // 다른 종류의 파일만 읽었으면, 코드는 읽지 않은 종류로 알린다.
    let (code, message) = codes_after(|list| {
        list.read_files = [path("app/order/page.html")].into();
    });
    assert_eq!(code, "listed_files_missing kinds_not_read");
    assert!(message.contains("`app/order/page.html`"), "{message}");

    // 읽은 파일이 하나도 없으면 목록이 없는 것과 같다.
    let (code, _) = codes_after(|list| *list = UseList::default());
    assert_eq!(code, "uses_not_checked");

    // 다른 디렉터리를 기준으로 적은 목록이면, 쓰는 쪽도 쓰이는 쪽도 프로젝트에 없어 판정할 것이 없다.
    let (code, _) = codes_after(|list| {
        list.uses = [file_use("src/app/app_main.py", 1, Some("fee"), "src/app/order/payment/fee_calculator.py")].into();
    });
    assert_eq!(code, "listed_files_missing");

    // 규칙을 적용하지 않는 파일은 읽지 않아도 된다.
    let (code, _) = codes_after(|list| {
        list.read_files.remove(&path("app/lab/new_order.py"));
        list.read_files.remove(&path("scripts/run.py"));
    });
    assert_eq!(code, "");
}
