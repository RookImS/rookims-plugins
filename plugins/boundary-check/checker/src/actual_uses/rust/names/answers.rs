//! 이름이 가리키는 것과, 이름을 찾은 결과를 담는 모양.

use std::collections::BTreeSet;

use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::project_files::project_path::ProjectPath;

/// 이름이 가리키는 것.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(in crate::actual_uses::rust) enum Target {
    /// 프로젝트의 파일에 정의된 것.
    Item { at: DefinitionAt, node: usize },
    /// 타입 `owner`에 `file`의 `impl`이 더한 것. `is_test_only`이면 테스트할 때만 컴파일된다.
    Member { owner: DefinitionAt, file: usize, name: String, is_test_only: bool },
    /// 모듈의 자리.
    Module(usize),
    /// 라이브러리의 것. `serde::de::Error`처럼 크레이트의 이름부터 적는다.
    Library(String),
    /// 언어나 표준 라이브러리의 prelude가 준 것이거나, 이미 찾은 타입의 일부라 따로 적을 것이 없다.
    Given,
    /// 정의를 직접 보지 못했지만 `file`에 있을 이름. 거기에서 부른 매크로가 만들었거나, 읽지 않은 파일에 있다.
    Unseen { file: ProjectPath, name: String },
    /// 프로젝트에도 의존에도 없는 크레이트의 이름.
    Unlisted(String),
    /// 알 수 없다. `reason`이 없으면 까닭을 다른 곳에서 이미 알렸다. 파일까지는 알면 `file`에 담는다.
    Unknown { file: Option<ProjectPath>, reason: Option<String> },
}

impl Target {
    pub(super) fn is_known(&self) -> bool {
        !matches!(self, Self::Unknown { .. } | Self::Unlisted(_))
    }

    /// 가리키는 것은 같되, 다른 곳에서 이미 알려 다시 알리지 않는 것.
    pub(super) fn reported(&self) -> Self {
        match self {
            Self::Unknown { file, .. } => Self::Unknown { file: file.clone(), reason: None },
            Self::Unlisted(_) => Self::Unknown { file: None, reason: None },
            known => known.clone(),
        }
    }
}

/// 정의를 직접 보지 못한 이름이 어디에서 왔을지 짐작한 근거. 앞의 것일수록 그럴듯하다.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Guess {
    /// 정의가 올 자리에서 부른 매크로가 받은 이름이다.
    WrittenInMacro,
    /// 매크로가 받은 정의의 이름이 들어 있다.
    NamedAfterInput,
    /// 라이브러리나 읽지 않은 파일처럼, 안에 무엇이 있는지 모르는 것에 있을 이름이다.
    InUnknown,
    /// 무엇을 정의할지 알 수 없는 매크로를 부르거나 정의에 붙인다.
    MadeByMacro,
}

/// 한 자리에서 이름 하나를 찾은 결과.
#[derive(Default)]
pub(super) struct Found {
    /// 정의하거나 가져오는 곳을 찾은 것.
    pub(super) bound: BTreeSet<Bound>,
    pub(super) guesses: BTreeSet<(Guess, Target)>,
}

/// 한 자리에서 이름에 묶인 것.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Bound {
    pub(super) target: Target,
    /// 이름을 가져오는 곳은 찾았지만, 가져온 것이 무엇인지는 짐작했으면 그 근거.
    pub(super) guess: Option<Guess>,
}

/// 이름 하나가 가리키는 것.
#[derive(Default)]
pub(super) struct Answer {
    pub(super) targets: Vec<Target>,
    /// 정의를 직접 보지 못하고 짐작했으면 그 근거.
    pub(super) guess: Option<Guess>,
    /// 쓰는 곳에서 보이지 않는 것만 찾았는지.
    pub(super) is_hidden: bool,
}

/// 경로 하나를 따라간 결과.
#[derive(Default)]
pub(in crate::actual_uses::rust) struct Resolved {
    /// 경로가 끝에 가리키는 것. 조건마다 다르게 정의했으면 여럿이다.
    pub(in crate::actual_uses::rust) targets: Vec<Target>,
    /// 경로의 첫 이름이 가리키는 것.
    pub(in crate::actual_uses::rust) first: Vec<Target>,
    /// 끝에 이르기 전에 나온, 모듈이 아닌 것(예: `타입::함수`의 타입).
    pub(in crate::actual_uses::rust) along: Vec<Target>,
    /// 거쳐 간 모듈.
    pub(in crate::actual_uses::rust) passed: Vec<usize>,
    /// 정의를 직접 보지 못하고 짐작했으면, 거쳐 온 것 가운데 가장 약한 근거.
    pub(super) guess: Option<Guess>,
    /// 끝에 가리키는 것이, 경로를 적은 곳에서는 보이지 않는 것뿐인지.
    pub(super) is_hidden: bool,
    /// 서로를 가져오는 모듈을 따라가다 멈춰, 덜 찾은 것일 수 있는지.
    pub(super) is_partial: bool,
}

impl Resolved {
    /// 가리키는 것을 하나라도 찾았는지.
    pub(in crate::actual_uses::rust) fn is_known(&self) -> bool {
        self.targets.iter().any(Target::is_known)
    }

    /// 이름이 적힌 곳은 찾지 못하고, 매크로가 만들었거나 라이브러리에 있으리라고만 짐작한 것인지.
    pub(in crate::actual_uses::rust) fn is_supposed(&self) -> bool {
        self.guess > Some(Guess::WrittenInMacro)
    }

    /// 경로를 적은 곳에서 보이는 것을, 짐작하지 않고 찾았는지.
    pub(in crate::actual_uses::rust) fn is_seen(&self) -> bool {
        self.is_known() && self.guess.is_none() && !self.is_hidden
    }
}

impl Bound {
    pub(super) fn seen(target: Target) -> Self {
        Self { target, guess: None }
    }
}

impl Found {
    /// 정의하거나 가져오는 곳을 찾은 것.
    pub(super) fn answer(&self) -> Answer {
        let mut targets: Vec<Target> = self.bound.iter().map(|one| one.target.clone()).collect();
        targets.dedup();
        Answer { targets, guess: self.bound.iter().map(|one| one.guess).min().flatten(), is_hidden: false }
    }

    /// 정의하거나 가져오는 곳을 찾은 것. 없으면 가장 그럴듯하게 짐작한 것.
    pub(super) fn likely(&self) -> Answer {
        if self.bound.is_empty() { likeliest(&self.guesses) } else { self.answer() }
    }
}

impl From<Target> for Answer {
    fn from(target: Target) -> Self {
        vec![target].into()
    }
}

impl From<Vec<Target>> for Answer {
    fn from(targets: Vec<Target>) -> Self {
        Self { targets, guess: None, is_hidden: false }
    }
}

/// 짐작한 것 가운데 가장 그럴듯한 것. `guesses`는 그럴듯한 차례로 있다.
pub(super) fn likeliest<'a>(guesses: impl IntoIterator<Item = &'a (Guess, Target)>) -> Answer {
    let mut guesses = guesses.into_iter().peekable();
    let guess = guesses.peek().map(|(guess, _)| *guess);
    let likely = guesses.take_while(|(one, _)| Some(*one) == guess);
    let mut targets: Vec<Target> = likely.map(|(_, target)| target.clone()).collect();
    // 이름이 적힌 근거도 없이, 매크로를 부르는 파일이 여럿이면 어느 파일의 것인지 알 수 없다.
    if guess == Some(Guess::MadeByMacro)
        && let [Target::Unseen { name, .. }, _, ..] = &targets[..]
    {
        let reason = format!(
            "`{name}` is not defined where this code can see it, and macros called in several files may make it"
        );
        targets = vec![Target::Unknown { file: None, reason: Some(reason) }];
    }
    Answer { targets, guess, is_hidden: false }
}
