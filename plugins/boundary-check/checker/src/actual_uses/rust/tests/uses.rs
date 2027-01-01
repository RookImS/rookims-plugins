//! 코드가 다른 파일을 쓰는 여러 모양에서, 쓰는 것을 정의한 파일과 이름을 찾는지.

use crate::actual_uses::rust::tests::support::{found, libraries_of, unresolved, used_by};

const CIRCLE: &str = "src/shape/circle.rs";

/// `src/user.rs`에 `code`를 적은 프로젝트에서, 그 파일이 쓰는 것과 알아내지 못한 곳.
fn uses_of(code: &str) -> (Vec<String>, Vec<String>) {
    let list = found(&[
        ("src/lib.rs", "mod shape;\nmod user;\n"),
        (
            "src/shape/mod.rs",
            "pub mod circle;\npub mod units;\npub use circle::Circle;\npub(crate) use circle::area as surface;\npub use units::*;\n",
        ),
        (
            CIRCLE,
            "pub struct Circle { pub size: f64 }\npub enum Color { Red, Mixed(u8) }\npub struct Point(pub f64);\npub struct Unit;\n\
             pub const PI: f64 = 3.1;\npub trait Draw { fn draw(&self) {} }\npub trait Move: Draw { type Path; }\n\
             pub fn area(_: f64) -> f64 { PI }\npub type Round = Circle;\nimpl Circle { pub fn new() -> Self { todo!() } }\n",
        ),
        ("src/shape/units.rs", "pub struct Meter;\nfn secret() {}\n"),
        ("src/user.rs", code),
    ]);
    (used_by(&list, "src/user.rs"), unresolved(&list))
}

/// `code`마다, 그 코드가 쓰는 것이 `줄 파일 이름`으로 적은 것과 같고 알아내지 못한 곳이 없는지.
fn assert_uses(cases: &[(&str, &[&str])]) {
    for (code, expected) in cases {
        assert_eq!(uses_of(code), (expected.iter().map(ToString::to_string).collect(), vec![]), "{code}");
    }
}

#[test]
fn an_imported_name_belongs_to_the_file_that_defines_it() {
    assert_uses(&[
        ("use crate::shape::circle::Circle;", &["1 src/shape/circle.rs Circle"]),
        ("use super::shape::circle::Circle as Round;", &["1 src/shape/circle.rs Circle"]),
        ("use crate::shape::Circle;", &["1 src/shape/circle.rs Circle"]),
        ("use crate::shape::surface;", &["1 src/shape/circle.rs area"]),
        ("use crate::shape::Meter;", &["1 src/shape/units.rs Meter"]),
        ("use crate::shape::circle::Draw as _;", &["1 src/shape/circle.rs Draw"]),
        (
            "use crate::shape::{\n    circle::Color,\n    units::Meter,\n};",
            &["2 src/shape/circle.rs Color", "3 src/shape/units.rs Meter"],
        ),
        (
            "use crate::shape::circle::{self, Color};\nfn f() { circle::area(1.0); }",
            &["1 src/shape/circle.rs Color", "2 src/shape/circle.rs area"],
        ),
        ("use crate::shape as s;\nfn f() { s::circle::area(1.0); }", &["2 src/shape/circle.rs area"]),
        ("use super as s;\nfn f() { s::shape::circle::area(1.0); }", &["2 src/shape/circle.rs area"]),
        (
            "use self as s;\nuse crate::shape::circle;\nfn f() { s::circle::area(1.0); }",
            &["3 src/shape/circle.rs area"],
        ),
        (
            "use crate::shape::*;\nfn f(_: Circle, _: Meter) {}",
            &["2 src/shape/circle.rs Circle", "2 src/shape/units.rs Meter"],
        ),
        ("use crate::shape::*;\nuse circle::area;\nfn f() { area(1.0); }", &["2 src/shape/circle.rs area"]),
        ("use crate::shape::circle::Color::*;\nfn f() { let _ = Red; }", &["1 src/shape/circle.rs Color"]),
        ("fn f() {\n    use crate::shape::circle::area;\n    area(1.0);\n}", &["2 src/shape/circle.rs area"]),
        (
            "mod inside {\n    use crate::shape::circle::area;\n    pub fn f() { area(1.0); }\n}",
            &["2 src/shape/circle.rs area"],
        ),
    ]);
}

#[test]
fn a_name_in_an_expression_belongs_to_the_file_that_defines_it() {
    assert_uses(&[
        ("fn f() { crate::shape::circle::area(1.0); }", &["1 src/shape/circle.rs area"]),
        ("fn f() { super::shape::Circle::new(); }", &["1 src/shape/circle.rs Circle"]),
        ("fn f() { let _ = self::super::shape::circle::Color::Red; }", &["1 src/shape/circle.rs Color"]),
        ("fn f() { let _ = crate::shape::Circle { size: 1.0 }; }", &["1 src/shape/circle.rs Circle"]),
        ("const X: f64 = crate::shape::circle::PI;", &["1 src/shape/circle.rs PI"]),
        ("static X: f64 = crate::shape::circle::PI;", &["1 src/shape/circle.rs PI"]),
        ("const X: [u8; crate::shape::circle::PI as usize] = [];", &["1 src/shape/circle.rs PI"]),
        (
            "struct A<const N: usize>;\nfn f(_: A<{ crate::shape::circle::PI as usize }>) {}",
            &["2 src/shape/circle.rs PI"],
        ),
        ("use crate::shape::circle::*;\nfn f() { size_of::<PI>(); }", &["2 src/shape/circle.rs PI"]),
        (
            "fn f() { loop { while true { for x in [crate::shape::circle::area(1.0)] {} } } }",
            &["1 src/shape/circle.rs area"],
        ),
        (
            "fn f() { if false {} else if let 1.0 = crate::shape::circle::area(1.0) {} }",
            &["1 src/shape/circle.rs area"],
        ),
        (
            "fn f() { let _ = |x: crate::shape::Circle| -> crate::shape::circle::Color { todo!() }; }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/circle.rs Color"],
        ),
        ("fn f(x: &str) { x.parse::<crate::shape::circle::Unit>(); }", &["1 src/shape/circle.rs Unit"]),
        ("enum A { B = crate::shape::circle::PI as isize }", &["1 src/shape/circle.rs PI"]),
        ("fn f() { become crate::shape::circle::area(1.0); }", &["1 src/shape/circle.rs area"]),
        // 다른 타입에 붙인 이름을 거치면 둘 다 쓰는 것이다.
        (
            "fn f() { crate::shape::circle::Round::new(); }",
            &["1 src/shape/circle.rs Circle::new", "1 src/shape/circle.rs Round"],
        ),
    ]);
}

#[test]
fn a_name_in_a_type_belongs_to_the_file_that_defines_it() {
    assert_uses(&[
        (
            "fn f(_: &[crate::shape::Circle]) -> Option<crate::shape::circle::Color> { None }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/circle.rs Color"],
        ),
        ("struct A { b: Vec<crate::shape::Circle> }", &["1 src/shape/circle.rs Circle"]),
        (
            "enum A { B(crate::shape::Circle), C { d: crate::shape::Meter } }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/units.rs Meter"],
        ),
        ("union A { b: crate::shape::Circle }", &["1 src/shape/circle.rs Circle"]),
        (
            "type A = fn(crate::shape::Circle) -> crate::shape::Meter;",
            &["1 src/shape/circle.rs Circle", "1 src/shape/units.rs Meter"],
        ),
        ("fn f(_: impl crate::shape::circle::Draw) {}", &["1 src/shape/circle.rs Draw"]),
        ("fn f(_: &dyn crate::shape::circle::Draw) {}", &["1 src/shape/circle.rs Draw"]),
        ("fn f<T: crate::shape::circle::Draw>() {}", &["1 src/shape/circle.rs Draw"]),
        ("fn f<T>() where T: Fn(crate::shape::Circle) {}", &["1 src/shape/circle.rs Circle"]),
        (
            "trait A: crate::shape::circle::Draw { type B: crate::shape::circle::Move; const C: crate::shape::Meter; }",
            &["1 src/shape/circle.rs Draw", "1 src/shape/circle.rs Move", "1 src/shape/units.rs Meter"],
        ),
        ("trait A { fn b(&self) { crate::shape::circle::area(1.0); } }", &["1 src/shape/circle.rs area"]),
        (
            "trait A { type B = crate::shape::Circle; const C: f64 = crate::shape::circle::PI; }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/circle.rs PI"],
        ),
        ("struct A;\nimpl crate::shape::circle::Draw for A {}", &["2 src/shape/circle.rs Draw"]),
        (
            "struct A;\nimpl A { const B: f64 = crate::shape::circle::PI; fn c(_: crate::shape::Circle) {} }",
            &["2 src/shape/circle.rs Circle", "2 src/shape/circle.rs PI"],
        ),
        (
            "impl<T> From<T> for crate::shape::Circle { type A = crate::shape::Meter; }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/units.rs Meter"],
        ),
        ("fn f() { <u8 as crate::shape::circle::Draw>::draw(&1); }", &["1 src/shape/circle.rs Draw"]),
        ("fn f() { <crate::shape::Circle>::new(); }", &["1 src/shape/circle.rs Circle"]),
        ("fn f(_: <u8 as crate::shape::circle::Move>::Path) {}", &["1 src/shape/circle.rs Move"]),
        // 아직 안정되지 않아 `syn`이 읽지 못하는 구문.
        ("fn f(_: unsafe<'a> &'a crate::shape::Circle) {}", &["1 src/shape/circle.rs Circle"]),
        ("fn f<T: const crate::shape::circle::Draw>(_: T) {}", &["1 src/shape/circle.rs Draw"]),
        ("struct A;\nimpl A { const B<T>: f64 = crate::shape::circle::PI; }", &["2 src/shape/circle.rs PI"]),
        ("trait A { const B<T>: f64 = crate::shape::circle::PI; }", &["1 src/shape/circle.rs PI"]),
        ("unsafe extern \"C\" { type A: crate::shape::circle::Draw; }", &["1 src/shape/circle.rs Draw"]),
        (
            "unsafe extern \"C\" { fn a(_: crate::shape::Circle); static B: crate::shape::Meter; }",
            &["1 src/shape/circle.rs Circle", "1 src/shape/units.rs Meter"],
        ),
    ]);
}

#[test]
fn a_name_in_a_pattern_belongs_to_the_file_that_defines_it() {
    assert_uses(&[
        (
            "fn f() { let crate::shape::circle::Point(_) = x() else { return }; }\nfn x() {}",
            &["1 src/shape/circle.rs Point"],
        ),
        ("fn f() { let crate::shape::Circle { size } = x(); }\nfn x() {}", &["1 src/shape/circle.rs Circle"]),
        ("fn f() { match 1.0 { crate::shape::circle::PI => {} _ => {} } }", &["1 src/shape/circle.rs PI"]),
        ("fn f(crate::shape::circle::Point(_): u8) {}", &["1 src/shape/circle.rs Point"]),
        (
            "fn f() { match 1 { _ if crate::shape::circle::area(1.0) > 0.0 => {} _ => {} } }",
            &["1 src/shape/circle.rs area"],
        ),
        ("use crate::shape::circle::*;\nfn f() { match 1.0 { PI => {} _ => {} } }", &["2 src/shape/circle.rs PI"]),
        (
            "use crate::shape::circle::*;\nfn f() { match x() { Unit => {} } }\nfn x() {}",
            &["2 src/shape/circle.rs Unit"],
        ),
        // 줄여 적은 필드의 이름도, 같은 이름의 상수가 있으면 그 상수를 가리킨다.
        (
            "use crate::shape::circle::*;\nstruct A { PI: f64 }\nfn f(a: A) { match a { A { PI } => {} _ => {} } }",
            &["3 src/shape/circle.rs PI"],
        ),
        ("fn f() { let box crate::shape::circle::Point(_) = x(); }\nfn x() {}", &["1 src/shape/circle.rs Point"]),
    ]);
}

#[test]
fn naming_a_module_is_not_a_use_by_itself() {
    assert_uses(&[
        // 하위 모듈을 두는 것과, 접근 범위에 적은 모듈.
        ("pub(in crate::shape) fn f() {}\npub(super) struct A { pub(in crate::shape::circle) b: u8 }", &[]),
        // 거치기만 한 모듈은 쓰는 것이 아니다.
        ("use crate::shape::circle;\nfn f() { circle::area(1.0); }", &["2 src/shape/circle.rs area"]),
        // 가져왔는데 그 안의 이름을 쓰는 곳이 보이지 않으면, 모듈을 통째로 쓴 것으로 본다.
        ("use crate::shape::circle;", &["1 src/shape/circle.rs"]),
        ("use crate::shape::circle::*;", &["1 src/shape/circle.rs"]),
    ]);
    let list = found(&[("src/lib.rs", "mod a;\nmod b { pub mod c; }\n"), ("src/a.rs", ""), ("src/b/c.rs", "")]);
    assert_eq!((list.uses.len(), unresolved(&list)), (0, vec![]));
}

#[test]
fn a_name_made_in_the_function_hides_the_imported_one() {
    let import = "use crate::shape::circle::*;";
    for code in [
        "fn f(area: u8) -> u8 { area }",
        "fn f() { let area = 1; { area; } }",
        "fn f() { let _ = |area| area; }",
        "fn f() { for area in 0..3 { area; } }",
        "fn f() { if let Some(area) = Some(1) { area; } }",
        "fn f() { while let Some(area) = None { area; } }",
        "fn f() { if let Some(area) = Some(1) && area > 0 {} }",
        "fn f() { match Some(1) { Some(area) => area, _ => 0 }; }",
        "fn f() { match 1 { area @ 1 => area, _ => 0 }; }",
        "struct A { area: u8 }\nfn f(a: A) { let A { area } = a; area; }",
        "struct A { area: u8 }\nfn f(a: A) { let A { area: ref area } = a; area; }",
        "fn f() { let area = 1; println!(\"{}\", area); println!(\"{area}\"); vec![area; 3]; }",
        "fn f<Circle>(_: Circle) -> Option<Circle> { None }",
        "struct A<Circle>(Circle);\nimpl<Circle> A<Circle> { fn f(_: Circle) {} }",
        "trait A<Circle> { fn f(_: Circle); }",
        "fn f<const PI: usize>(_: [u8; PI]) -> usize { PI }",
        "struct S;\nimpl S { const PI: f64 = 1.0; fn f() -> f64 { Self::PI } }",
        "trait T { const PI: f64; fn f() -> f64 { Self::PI } }",
    ] {
        let expected = (vec!["1 src/shape/circle.rs".to_owned()], vec![]);
        assert_eq!(uses_of(&format!("{import}\n{code}")), expected, "{code}");
    }
    // 새 변수는 자기 값을 정하는 식과, 그 블록의 밖에서는 보이지 않는다.
    for code in [
        "fn f() { let area = area(1.0); }",
        "fn f() { { let area = 1; } area(1.0); }",
        "fn f() { if let Some(area) = Some(1) {} else { area(1.0); } }",
        "fn f() { for area in [area(1.0)] {} }",
        "fn f() { while let Some(area) = Some(area(1.0)) {} }",
        "fn f() { let area = 1; fn g() { area(1.0); } }",
        "fn f() { let _ = |area: u8| area; area(1.0); }",
        "fn f() { for area in 0..3 {} area(1.0); }",
        "fn f() { match 1 { area => {} } area(1.0); }",
    ] {
        let expected = (vec!["2 src/shape/circle.rs area".to_owned()], vec![]);
        assert_eq!(uses_of(&format!("{import}\n{code}")), expected, "{code}");
    }
}

#[test]
fn a_name_that_cannot_be_found_is_reported() {
    for (code, used, reason) in [
        (
            "use crate::shape::circle::Square;",
            "1 src/shape/circle.rs",
            "`Square` is not defined in `src/shape/circle.rs`",
        ),
        (
            "fn f() { crate::shape::circle::square(); }",
            "1 src/shape/circle.rs",
            "`square` is not defined in `src/shape/circle.rs`",
        ),
        // 다른 파일의 모듈을 이어 주는 파일에 없는 이름은 없어진 모듈일 수도 있어, 그 파일을 쓰는 것으로 보지 않는다.
        ("fn f() { crate::shape::square(); }", "", "`square` is not defined in `src/shape/mod.rs`"),
        ("use crate::nowhere::Square;", "", "`nowhere` is not defined in `src/lib.rs`"),
        ("use super::super::shape;", "", "`super` leads above the crate"),
        ("fn f() { square(); }", "", "`square` is not defined where this code can see it"),
        ("fn f(_: Square) {}", "", "`Square` is not defined where this code can see it"),
        ("fn f() { square!(); }", "", "`square` is not defined where this code can see it"),
    ] {
        let used: Vec<String> = Some(used).filter(|used| !used.is_empty()).map(ToOwned::to_owned).into_iter().collect();
        assert_eq!(uses_of(code), (used, vec![format!("src/user.rs:1 {reason}")]), "{code}");
    }
    // 가져오지 못한 이름은 가져온 곳에서만 알린다.
    let (_, reported) = uses_of("use crate::shape::circle::Square;\nfn f(_: Square) { Square::new(); }");
    assert_eq!(reported, ["src/user.rs:1 `Square` is not defined in `src/shape/circle.rs`"]);
}

#[test]
fn a_library_is_named_by_every_leading_part() {
    for (code, expected) in [
        ("use serde::de::Error;", &["serde", "serde::de", "serde::de::Error"][..]),
        (
            "use serde::{Serialize, de};\nfn f() { de::value(); }",
            &["serde", "serde::Serialize", "serde::de", "serde::de::value"],
        ),
        ("fn f() { acme_pay::pay(); }", &["acme_pay", "acme_pay::pay"]),
        ("fn f() { ::acme_pay::pay(); }", &["acme_pay", "acme_pay::pay"]),
        ("extern crate acme_pay as pay;\nfn f() { pay::pay(); }", &["acme_pay", "acme_pay::pay"]),
        // 매크로를 만드는 크레이트에서는 `extern crate`로 선언하지 않고도 부른다.
        ("use proc_macro::TokenStream;", &["proc_macro", "proc_macro::TokenStream"]),
        ("use std::fs;\nfn f() { fs::read(\"a\"); }", &["std", "std::fs", "std::fs::read"]),
        // 크레이트와 이름이 같은 매크로나 함수를 가져와도, 뒤에 이름이 이어지면 크레이트를 가리킨다.
        (
            "use acme_pay::acme_pay;\nfn f(_: acme_pay::Client) { acme_pay!(); }",
            &["acme_pay", "acme_pay::acme_pay", "acme_pay::Client"],
        ),
        // 언어가 처음부터 주는 이름은 라이브러리를 쓰는 것으로 적지 않는다.
        ("fn f(_: Vec<String>) -> Option<u8> { println!(); String::from_utf8(vec![]); u8::MAX; None }", &[]),
    ] {
        let list = found(&[("src/lib.rs", "mod user;\n"), ("src/user.rs", code)]);
        assert_eq!(
            (libraries_of(&list, "src/user.rs"), unresolved(&list)),
            (expected.iter().map(ToString::to_string).collect(), vec![]),
            "{code}"
        );
    }
    // 프로젝트가 다시 내보낸 라이브러리의 이름은 라이브러리의 것이다.
    let list = found(&[
        ("src/lib.rs", "mod user;\nmod pay;\n"),
        ("src/pay.rs", "pub use acme_pay::Client;\npub use serde::*;\n"),
        ("src/user.rs", "use crate::pay::Client;\nuse crate::pay::Serialize;\n"),
    ]);
    let expected = ["acme_pay", "acme_pay::Client", "serde", "serde::Serialize"];
    assert_eq!(
        (libraries_of(&list, "src/user.rs"), used_by(&list, "src/user.rs")),
        (expected.map(str::to_owned).to_vec(), vec![])
    );
}
