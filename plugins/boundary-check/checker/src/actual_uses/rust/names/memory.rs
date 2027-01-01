//! 찾은 답을 남겨 같은 것을 다시 찾지 않게 한다.
//!
//! 모듈은 서로를 가져올 수 있어서, 답을 찾다가 아직 찾고 있는 것을 다시 물을 수 있다. 이때 얻은 답은 덜 찾은 것일 수 있으므로,
//! 먼저 물은 것의 답이 나올 때까지 따로 두고 그동안에만 쓴다. `*`로 서로를 가져오는 모듈끼리는 있는 이름이 같으므로, 먼저 물은
//! 것의 답이 나오면 함께 답한 것으로 본다. 이렇게 맞물린 것을 한 번에 답하는 방법은 Tarjan의 강한 연결 요소 알고리즘을 따른다.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ptr;
use std::rc::Rc;

use crate::actual_uses::rust::names::answers::{Found, Resolved, Target};
use crate::actual_uses::rust::source::file_code::{Import, Space};

/// 자리 하나에서 찾는 것.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Wanted<'a> {
    Name(&'a str, Space),
    /// `Name`과 같되, `*`로 가져온 것은 보지 않고 이름을 적어 정의하거나 가져온 것만 찾는다.
    Written(&'a str, Space),
    /// 이름이 무엇이든, 거기에 있는 `trait` 모두.
    Traits,
}

/// 자리 하나에 무엇이 있는지 묻는 것.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Question<'a> {
    pub(super) node: usize,
    /// 묻는 쪽과 `node`를 함께 담은 가장 안쪽의 자리. 여기에서 보이지 않는 이름은 답에 넣지 않는다. 다른 크레이트에서 물으면
    /// 없다.
    pub(super) seen_from: Option<usize>,
    pub(super) wanted: Wanted<'a>,
    /// 지금 따라가고 있는 `use` 가운데 `node`에 이 이름을 가져오는 것의 수. `use self::Order`처럼 자기가 가져오는 이름을 따라갈
    /// 때는 그 `use`를 뺀 답이 필요하므로, 빼지 않은 답과 나눠서 기억한다.
    skipped: usize,
}

/// `use`와, 그것이 적힌 자리.
#[derive(Clone, Copy)]
struct ImportAt<'a> {
    node: usize,
    import: &'a Import,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked<'a> {
    Name(Question<'a>),
    /// `use`의 경로가 가리키는 것.
    Import(ImportAt<'a>),
}

/// 아직 답을 찾고 있는 것.
struct Open<'a> {
    asked: Asked<'a>,
    /// 바로 앞에 물은 것이 `*`로 가져오는 모듈이라서 물은 것인지. 아니면 경로를 따라가려고 물은 것이다.
    is_through_glob: bool,
    dependence: Dependence,
}

/// 앞서 물은 것의 답에 달려 있는 정도.
#[derive(Clone, Copy)]
struct Dependence {
    /// 달려 있는 것 가운데 가장 먼저 물은 것의 차례.
    on: usize,
    /// 거기까지 `*`로만 이어져 있는지. 그러면 둘의 답이 같다.
    is_through_globs: bool,
}

/// 덜 찾았을 수 있는 답.
struct Waiting<'a> {
    question: Question<'a>,
    found: Rc<Found>,
    dependence: Dependence,
}

/// 물은 것의 답을 어디까지 찾았는지.
enum Answered<'a> {
    /// 모두 찾았다. 답이 같아서 함께 답한 것을 담는다.
    Fully(Vec<Question<'a>>),
    /// 앞서 물은 것의 답에 달려 있다.
    Partly(Dependence),
}

#[derive(Default)]
pub(super) struct Memory<'a> {
    answers: RefCell<HashMap<Question<'a>, Rc<Found>>>,
    /// `*`로 모두 가져오는 `use`가 가리키는 모듈이나 타입.
    globs: RefCell<HashMap<ImportAt<'a>, Rc<Vec<Target>>>>,
    /// 물은 차례대로 적는다.
    open: RefCell<Vec<Open<'a>>>,
    waiting: RefCell<Vec<Waiting<'a>>>,
    /// `waiting`에서의 차례.
    waiting_at: RefCell<HashMap<Question<'a>, usize>>,
}

impl PartialEq for ImportAt<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node && ptr::eq(self.import, other.import)
    }
}

impl Eq for ImportAt<'_> {}

impl Hash for ImportAt<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.node, ptr::from_ref(self.import)).hash(state);
    }
}

impl Dependence {
    const NONE: Self = Self { on: usize::MAX, is_through_globs: true };

    fn and(self, other: Self) -> Self {
        Self { on: self.on.min(other.on), is_through_globs: self.is_through_globs && other.is_through_globs }
    }
}

impl<'a> Memory<'a> {
    /// `node`에 있는 것 가운데 `seen_from`에서 보이는 `wanted`를 묻는 것.
    pub(super) fn question(&self, node: usize, seen_from: Option<usize>, wanted: Wanted<'a>) -> Question<'a> {
        let skipped = match wanted {
            Wanted::Name(name, space) | Wanted::Written(name, space) => {
                let is_skipped = |one: &&Open| match one.asked {
                    Asked::Import(at) => at.node == node && at.import.brings(name, space),
                    Asked::Name(_) => false,
                };
                self.open.borrow().iter().filter(is_skipped).count()
            }
            Wanted::Traits => 0,
        };
        Question { node, seen_from, wanted, skipped }
    }

    /// `question`의 답. 아직 찾지 않았으면 `search`로 찾는다.
    pub(super) fn answer(
        &self,
        question: Question<'a>,
        is_through_glob: bool,
        search: impl FnOnce() -> Found,
    ) -> Rc<Found> {
        if let Some(found) = self.answers.borrow().get(&question) {
            return Rc::clone(found);
        }
        if let Some(&at) = self.waiting_at.borrow().get(&question) {
            let waiting = self.waiting.borrow();
            let one = &waiting[at];
            let is_through_globs = is_through_glob && one.dependence.is_through_globs;
            self.depend(Dependence { on: one.dependence.on, is_through_globs });
            return Rc::clone(&one.found);
        }
        if let Some(on) = self.position(&Asked::Name(question)) {
            self.depend(Dependence { on, is_through_globs: is_through_glob });
            return Rc::default();
        }
        let (found, answered) = self.ask(Asked::Name(question), is_through_glob, search);
        let found = Rc::new(found);
        match answered {
            Answered::Fully(shared) => {
                let same = shared.into_iter().chain([question]).map(|one| (one, Rc::clone(&found)));
                self.answers.borrow_mut().extend(same);
            }
            Answered::Partly(dependence) => {
                let mut waiting = self.waiting.borrow_mut();
                self.waiting_at.borrow_mut().insert(question, waiting.len());
                waiting.push(Waiting { question, found: Rc::clone(&found), dependence });
            }
        }
        found
    }

    /// `node`의 `import`가 `*`로 모두 가져오는 모듈이나 타입. 아직 찾지 않았으면 `search`로 찾는다. 덜 찾은 답이면 알 수 없는 것은
    /// 뺀다. 더 찾으면 알게 될 수 있기 때문이다.
    pub(super) fn glob(
        &self,
        node: usize,
        import: &'a Import,
        search: impl FnOnce() -> Vec<Target>,
    ) -> Rc<Vec<Target>> {
        let at = ImportAt { node, import };
        if let Some(found) = self.globs.borrow().get(&at) {
            return Rc::clone(found);
        }
        let (mut found, answered) = self.ask(Asked::Import(at), false, search);
        match answered {
            Answered::Fully(_) => {
                let found = Rc::new(found);
                self.globs.borrow_mut().insert(at, Rc::clone(&found));
                found
            }
            Answered::Partly(_) => {
                found.retain(Target::is_known);
                Rc::new(found)
            }
        }
    }

    /// `node`의 `import`가 가리키는 것을 `search`로 찾는다.
    pub(super) fn follow(&self, node: usize, import: &'a Import, search: impl FnOnce() -> Resolved) -> Resolved {
        let (found, answered) = self.ask(Asked::Import(ImportAt { node, import }), false, search);
        Resolved { is_partial: matches!(answered, Answered::Partly(_)), ..found }
    }

    /// `node`의 `import`가 가리키는 것을 찾는 중인지. 그 `use`가 가져온 이름으로 그 `use`의 경로를 찾을 수는 없다.
    pub(super) fn is_followed(&self, node: usize, import: &'a Import) -> bool {
        let at = self.position(&Asked::Import(ImportAt { node, import }));
        if let Some(on) = at {
            self.depend(Dependence { on, is_through_globs: false });
        }
        at.is_some()
    }

    fn position(&self, asked: &Asked<'a>) -> Option<usize> {
        self.open.borrow().iter().position(|one| one.asked == *asked)
    }

    /// 마지막에 물은 것의 답이 `dependence`만큼 앞서 물은 것에 달려 있다고 적는다.
    fn depend(&self, dependence: Dependence) {
        if let Some(last) = self.open.borrow_mut().last_mut() {
            last.dependence = last.dependence.and(dependence);
        }
    }

    /// `asked`의 답을 `search`로 찾는다.
    fn ask<T>(&self, asked: Asked<'a>, is_through_glob: bool, search: impl FnOnce() -> T) -> (T, Answered<'a>) {
        let own = self.open.borrow().len();
        let waiting_before = self.waiting.borrow().len();
        self.open.borrow_mut().push(Open { asked, is_through_glob, dependence: Dependence::NONE });
        let found = search();
        let closed = self.open.borrow_mut().pop();
        let mut dependence = closed.map_or(Dependence::NONE, |one| one.dependence);
        if dependence.on >= own {
            let ended = self.waiting.borrow_mut().split_off(waiting_before);
            let mut waiting_at = self.waiting_at.borrow_mut();
            for one in &ended {
                waiting_at.remove(&one.question);
            }
            let shared = ended.into_iter().filter(|one| one.dependence.is_through_globs);
            return (found, Answered::Fully(shared.map(|one| one.question).collect()));
        }
        let is_linked =
            is_through_glob && self.open.borrow()[dependence.on + 1..].iter().all(|one| one.is_through_glob);
        dependence.is_through_globs &= is_linked;
        if !dependence.is_through_globs {
            for one in &mut self.waiting.borrow_mut()[waiting_before..] {
                one.dependence.is_through_globs = false;
            }
        }
        self.depend(dependence);
        (found, Answered::Partly(dependence))
    }
}
