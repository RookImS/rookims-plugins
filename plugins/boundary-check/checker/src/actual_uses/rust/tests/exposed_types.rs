//! 파일의 함수나 타입이 밖에 드러내는 타입을 찾는지(규칙 3.4절).

use crate::actual_uses::rust::tests::support::{exposed_by, found};

const PAY: &str = "src/order/pay.rs";

/// `src/order/pay.rs`에 `code`를 적었을 때 그 파일이 드러내는 타입.
fn exposed(code: &str) -> Vec<String> {
    let list = found(&[
        ("src/lib.rs", "pub mod order;\n"),
        ("src/order/mod.rs", "pub mod pay;\npub mod fee;\n"),
        (
            "src/order/fee.rs",
            "pub struct Fee;\npub enum Kind { A }\npub trait Rate { type Unit; }\npub(crate) struct Wide;\npub(super) struct Near;\n#[doc(hidden)]\npub struct Unlisted;\npub type Cost = Fee;\n",
        ),
        (PAY, code),
    ]);
    exposed_by(&list, PAY)
}

const FEE: &str = "src/order/fee.rs";

#[test]
fn every_place_of_the_interface_shows_its_types() {
    for (code, expected) in [
        ("pub fn f(_: &[super::fee::Fee]) -> Result<super::fee::Kind, u8> { todo!() }", &[("f", FEE), ("f", FEE)][..]),
        ("pub struct A { pub b: super::fee::Fee }", &[("A", FEE)]),
        ("pub struct A(pub super::fee::Fee);", &[("A", FEE)]),
        ("pub enum A { B(super::fee::Fee), C { d: super::fee::Kind } }", &[("A", FEE)]),
        ("pub union A { pub b: super::fee::Fee }", &[("A", FEE)]),
        ("pub type A = Vec<super::fee::Cost>;", &[("A", FEE)]),
        ("pub const A: super::fee::Fee = todo!();", &[("A", FEE)]),
        ("pub static A: super::fee::Fee = todo!();", &[("A", FEE)]),
        ("pub fn f<T: super::fee::Rate>(_: T) {}", &[("f", FEE)]),
        ("pub fn f<T>(_: T) where T: super::fee::Rate {}", &[("f", FEE)]),
        ("pub fn f() -> impl super::fee::Rate {}", &[("f", FEE)]),
        ("pub fn f(_: Box<dyn super::fee::Rate>) {}", &[("f", FEE)]),
        ("pub fn f(_: fn(super::fee::Fee)) {}", &[("f", FEE)]),
        ("pub struct A<T: super::fee::Rate>(T);", &[("A", FEE)]),
        ("pub trait A: super::fee::Rate {}", &[("A", FEE)]),
        ("pub trait A { fn b(_: super::fee::Fee); }", &[("A::b", FEE)]),
        ("pub trait A { type B: super::fee::Rate; }", &[("A::B", FEE)]),
        ("pub trait A { const B: super::fee::Fee; }", &[("A::B", FEE)]),
        ("pub struct A;\nimpl A { pub fn b(&self) -> super::fee::Fee { todo!() } }", &[("A::b", FEE)]),
        ("pub struct A;\nimpl A { pub const B: super::fee::Fee = todo!(); }", &[("A::B", FEE)]),
        ("pub struct A<T>(T);\nimpl<T: super::fee::Rate> A<T> { fn b() {} }", &[("A", FEE)]),
        ("pub struct A;\nimpl Iterator for A { type Item = super::fee::Fee; }", &[("A::Item", FEE)]),
        ("unsafe extern \"C\" { pub fn a(_: super::fee::Fee); }", &[("a", FEE)]),
        ("pub fn f(_: unsafe<'a> &'a super::fee::Fee) {}", &[("f", FEE)]),
        ("pub fn f<T: const super::fee::Rate>(_: T) {}", &[("f", FEE)]),
        ("mod inside { pub fn f(_: crate::order::fee::Fee) {} }\npub use inside::f;", &[("f", FEE)]),
        ("mod inside { pub fn f(_: crate::order::fee::Fee) {} }\npub use inside::*;", &[("f", FEE)]),
        ("mod inside { pub trait A { fn b(_: crate::order::fee::Fee); } }\npub use inside::A;", &[("A::b", FEE)]),
        (
            "mod inside { pub struct A; impl A { pub fn b(_: crate::order::fee::Fee) {} } }\npub use inside::A;",
            &[("A::b", FEE)],
        ),
        ("pub mod inside { pub fn f(_: crate::order::fee::Fee) {} }", &[("f", FEE)]),
        // 밖에서 보이지 않는 것에는 무엇이 드러나도 된다.
        ("fn f(_: super::fee::Fee) {}", &[]),
        ("pub(super) fn f(_: super::fee::Fee) {}", &[]),
        ("pub(in crate::order) fn f(_: super::fee::Fee) {}", &[]),
        ("pub struct A { b: super::fee::Fee, pub(super) c: super::fee::Kind }", &[]),
        ("struct A;\nimpl A { pub fn b(_: super::fee::Fee) {} }", &[]),
        ("pub struct A;\nimpl A { fn b(_: super::fee::Fee) {} }", &[]),
        ("mod inside { pub fn f(_: crate::order::fee::Fee) {} }", &[]),
        ("#[path = \"../../../outside\"]\npub mod inside { fn f(_: crate::order::fee::Fee) {} }", &[]),
        ("pub fn f() { pub fn g(_: super::fee::Fee) {} }", &[]),
        ("pub fn f() { let _: super::fee::Fee; }", &[]),
        // 문서에서 숨긴 것은 공개한 것이 아니다.
        ("#[doc(hidden)]\npub fn f(_: super::fee::Fee) {}", &[]),
        ("#[doc(hidden)]\npub struct A(pub super::fee::Fee);\nimpl A { pub fn b(_: super::fee::Fee) {} }", &[]),
        ("pub struct A {\n    #[doc(hidden)]\n    pub b: super::fee::Fee,\n}", &[]),
        ("pub enum A {\n    B,\n    #[doc(hidden)]\n    C(super::fee::Fee),\n}", &[]),
        ("pub struct A;\nimpl A {\n    #[doc(hidden)]\n    pub fn b(_: super::fee::Fee) {}\n}", &[]),
        ("pub trait A {\n    #[doc(hidden)]\n    fn b(_: super::fee::Fee);\n}", &[]),
        ("#[doc(hidden)]\npub fn f() {}\npub fn g(_: super::fee::Fee) {}", &[("g", FEE)]),
        // 다른 `trait`을 구현한 함수의 모양은 그 `trait`이 정한다.
        ("pub struct A;\nimpl From<super::fee::Fee> for A { fn from(_: super::fee::Fee) -> Self { A } }", &[]),
        ("pub struct A;\nimpl super::fee::Rate for A { type Unit = super::fee::Fee; }", &[]),
        // 타입 인자의 이름과 언어가 주는 타입.
        ("use super::fee::Fee; pub fn f<Fee>(_: Fee) -> Option<Fee> { None }", &[]),
        ("use super::fee::Fee; pub struct A<Fee>(pub Fee); impl<Fee> A<Fee> { pub fn b(_: Fee) {} }", &[]),
        (
            "pub struct A<T>(pub T);\nimpl<T> A<T> { pub fn b(self) -> T { self.0 } pub fn c() -> Self { todo!() } }",
            &[],
        ),
        ("pub fn f(_: [u8; super::fee::SIZE]) {}", &[]),
        ("pub fn f(_: [u8; size_of::<super::fee::Fee>()]) {}", &[]),
    ] {
        let line = code.lines().count();
        let line = if code.contains("inside::") { 1 } else { line };
        let mut expected: Vec<String> =
            expected.iter().map(|(name, file)| format!("{line} {name} -> {file}")).collect();
        expected.dedup();
        assert_eq!(exposed(code), expected, "{code}");
    }
}

#[test]
fn where_the_shown_type_comes_from_is_told() {
    for (code, expected) in [
        ("struct A;\npub fn f() -> A { A }", &["2 f -> src/order/pay.rs (hidden)"][..]),
        ("pub struct A;\npub fn f() -> A { A }", &["2 f -> src/order/pay.rs"]),
        ("pub fn f(_: super::fee::Wide) {}", &["1 f -> src/order/fee.rs"]),
        ("pub fn f(_: super::fee::Near) {}", &["1 f -> src/order/fee.rs (hidden)"]),
        ("pub fn f(_: super::fee::Unlisted) {}", &["1 f -> src/order/fee.rs (hidden)"]),
        ("pub fn f(_: acme_pay::Client) {}", &["1 f -> library acme_pay", "1 f -> library acme_pay::Client"]),
        ("use std::any::Any;\npub fn f(_: Box<dyn Any + Send>) {}", &["2 f -> untyped"]),
        // `dyn`을 적지 않던 에디션에서는, 타입의 자리에 적은 `trait`이 같은 뜻이다.
        ("use std::any::Any;\npub fn f(_: Box<Any>) {}", &["2 f -> untyped"]),
        (
            "pub fn f(_: &dyn std::error::Error) {}",
            &["1 f -> library std", "1 f -> library std::error", "1 f -> library std::error::Error"],
        ),
        (
            "pub fn f<T: std::any::Any>(_: T) {}",
            &["1 f -> library std", "1 f -> library std::any", "1 f -> library std::any::Any"],
        ),
        ("acme_pay::id_type!(OrderId);\npub fn f(_: OrderId) {}", &["2 f -> src/order/pay.rs"]),
        ("pub fn f(_: <u8 as super::fee::Rate>::Unit) {}", &["1 f -> src/order/fee.rs"]),
        // 라이브러리의 매크로가 만드는 타입은 그 라이브러리의 것으로 보고, 매크로가 받은 타입도 드러난 것으로 본다.
        ("pub struct A { pub b: acme_pay::token![,] }", &["1 A -> library acme_pay", "1 A -> library acme_pay::token"]),
        (
            "use acme_pay::list;\npub fn f() -> Vec<list![super::fee::Fee, u8]> {}",
            &["2 f -> src/order/fee.rs", "2 f -> library acme_pay", "2 f -> library acme_pay::list"],
        ),
        (
            "macro_rules! many { ($a:ty) => { Vec<$a> } }\npub fn f(_: many!(super::fee::Fee)) {}",
            &["2 f -> src/order/fee.rs"],
        ),
        (
            "pub fn f(_: Vec<unsafe<'a> acme_pay::token![,]>) {}",
            &["1 f -> library acme_pay", "1 f -> library acme_pay::token"],
        ),
        ("acme_pay::id_type!(made);\npub fn f(_: made![u8]) {}", &[]),
    ] {
        assert_eq!(exposed(code), expected, "{code}");
    }
}

#[test]
fn a_macro_in_the_place_of_a_type_is_looked_for_among_macros() {
    let list = found(&[
        ("src/lib.rs", "#[macro_use]\nextern crate acme_pay;\npub mod order;\n"),
        ("src/order/mod.rs", "pub mod pay;\n"),
        (PAY, "pub struct Order(pub token![,]);\n"),
    ]);
    assert_eq!(exposed_by(&list, PAY), ["1 Order -> library acme_pay", "1 Order -> library acme_pay::token"]);
}

#[test]
fn what_a_whole_crate_can_see_is_shown_outside_the_directory() {
    let list = found(&[
        ("src/lib.rs", "mod order;\npub(crate) fn top(_: order::fee::Fee) {}\n"),
        ("src/order/mod.rs", "pub(crate) mod fee;\nmod pay;\n"),
        ("src/order/fee.rs", "pub(crate) struct Fee;\n"),
        (PAY, "pub(crate) fn f(_: super::fee::Fee) {}\npub(in crate::order) fn g(_: super::fee::Fee) {}\n"),
    ]);
    assert_eq!(exposed_by(&list, PAY), ["1 f -> src/order/fee.rs"]);
    // 크레이트가 시작하는 파일에서 `pub(crate)`는 그 디렉터리 안에서만 보인다.
    assert_eq!(exposed_by(&list, "src/lib.rs"), Vec::<String>::new());
}
