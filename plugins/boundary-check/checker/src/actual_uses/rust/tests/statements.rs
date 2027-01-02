//! 여러 줄에 걸친 문장이 몇째 줄부터 몇째 줄까지인지.

use crate::actual_uses::rust::tests::support::found_with;

const CODE: &str = "\
/// 시작한다.
#[must_use]
pub fn start() -> u32 {
    fn inner() {
        1;
    }
    1
}

struct Shop {
    size: u32,
}

impl Shop {
    fn open(&self) {
        2;
    }
    fn close(&self) {}
}

trait Door {
    fn lock(&self) {
        self.close();
    }
    fn close(&self);
}

mod inside {
    const NAMES: [u32; 2] = [
        1,
        2,
    ];
    fn short() {}
}

thread_local! {
    static CACHE: u32 = 1;
}
mod outside;
";

#[test]
fn a_function_is_one_statement_and_what_holds_others_is_listed_by_what_it_holds() {
    let list = found_with(&[("Cargo.toml", "[package]\nname = \"shop\""), ("src/lib.rs", CODE)], &[]);
    let here = list.statements.iter().filter(|one| one.file.to_string() == "src/lib.rs");
    let found: Vec<_> = here.map(|one| (one.first_line.get(), one.last_line.get())).collect();
    assert_eq!(found, [(1, 8), (10, 12), (15, 17), (22, 24), (29, 32), (36, 38)]);
}
