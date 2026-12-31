//! 글로 적은 이름을 쓰는 곳을 찾는다. 이름으로 코드를 불러오는 함수에 넘긴 글과, 그 밖의 글 가운데 프로젝트의 이름을 적은 것이다.

use std::num::NonZeroU32;

use ruff_python_ast::{Expr, ExprCall};
use ruff_text_size::Ranged;

use crate::actual_uses::python::libraries::known_libraries::is_standard;
use crate::actual_uses::python::names::definitions::Target;
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::{ModuleName, dotted};
use crate::actual_uses::python::usage::code_walk::{ALIAS_DEPTH, CodeWalk};
use crate::actual_uses::python::usage::known_functions::{Effect, effect};

impl CodeWalk<'_> {
    /// 인자에 따라 불러오는 코드가 정해지는 함수를 부르는 곳.
    pub(super) fn call(&mut self, call: &ExprCall) {
        let Some(names) = dotted(&call.func) else { return };
        let is_builtin = names.len() == 1 && !self.is_bound(&names[0]);
        let mut called: Vec<String> = self.resolve(&names, ALIAS_DEPTH).into_iter().filter_map(library_name).collect();
        if is_builtin {
            called.push(format!("builtins.{}", names[0]));
        }
        let Some((function, effect)) = called.into_iter().find_map(|name| effect(&name).map(|effect| (name, effect)))
        else {
            return;
        };
        let line = self.line(call.start());
        let arguments = &call.arguments.args;
        let text = |at: usize| arguments.get(at).and_then(Expr::as_string_literal_expr).map(|one| one.value.to_str());
        match effect {
            Effect::CannotTell => {
                let function = function.trim_start_matches("builtins.");
                self.recorder.unresolved(line, format!("`{function}` loads or runs code that is not named here"));
            }
            Effect::LoadByName => match text(0) {
                Some(name) if name.starts_with('.') => self.load_relative(name, line),
                Some(name) => self.load(name, line),
                None => self.recorder.unresolved(line, "the name of the code to load is built at run time".to_owned()),
            },
            Effect::NameAttribute => {
                let Some(mut names) = arguments.first().and_then(dotted) else { return };
                let is_module = |target: &Target| matches!(target, Target::Module(_));
                if !self.resolve(&names, ALIAS_DEPTH).iter().any(is_module) {
                    return;
                }
                if let Some(name) = text(1) {
                    names.push(name.to_owned());
                    self.name(&names, line);
                } else {
                    let module = names.join(".");
                    self.recorder.unresolved(line, format!("which name of `{module}` it uses is decided at run time"));
                }
            }
            Effect::NameFixtures => {
                for name in (0..arguments.len()).filter_map(text) {
                    self.fixture(name, line);
                }
            }
        }
    }

    /// 글로 적은 이름을 불러온다. 모듈까지 적은 것도, 모듈 안의 이름까지 적은 것도 있다.
    fn load(&mut self, text: &str, line: NonZeroU32) {
        let names: Vec<String> = text.split(['.', ':']).map(str::to_owned).collect();
        let targets = self.named_module(&names).map_or_else(
            || [self.definitions.module(&self.source.path, &ModuleName { level: 0, path: names.clone() })].into(),
            |(module, rest)| self.definitions.attributes(Target::Module(module), rest),
        );
        self.record(line, targets);
    }

    /// `import_module(".a", package=…)`. 패키지를 이 파일의 것으로 적는 것이 보통이지만, 그런지는 확인하지 않고 알린다.
    fn load_relative(&mut self, text: &str, line: NonZeroU32) {
        self.recorder.unresolved(line, format!("the package that `{text}` starts from is given separately"));
    }

    /// `names`의 앞부분 가운데 프로젝트의 모듈을 가리키는 가장 긴 것과, 나머지 이름.
    fn named_module<'n>(&self, names: &'n [String]) -> Option<(Module, &'n [String])> {
        (1..=names.len()).rev().find_map(|length| {
            Some((self.definitions.own_module(&self.source.path, &names[..length])?, &names[length..]))
        })
    }

    /// 어디에 쓰는지 모르는 글. `app.order.Order`나 `app.main:app`처럼 프로젝트의 이름을 끝까지 적었으면 그 이름을 쓰는 것으로 본다.
    /// 모듈까지만 적은 글은 로거의 이름일 때가 많아 세지 않는다.
    pub(super) fn text(&mut self, text: &str, line: NonZeroU32) {
        self.recorder.text(line, text);
        let names: Vec<String> = text.split(['.', ':']).map(str::to_owned).collect();
        let is_name = |name: &String| {
            let mut letters = name.chars();
            letters.next().is_some_and(|one| one.is_alphabetic() || one == '_')
                && letters.all(|one| one.is_alphanumeric() || one == '_')
        };
        if names.len() < 2 || !self.modules.has_top(&names[0]) || !names.iter().all(is_name) || is_standard(&names[0]) {
            return;
        }
        let Some((module, rest)) = self.named_module(&names) else { return };
        let targets = self.definitions.attributes(Target::Module(module), rest);
        if targets.iter().all(|target| matches!(target, Target::Defined { .. })) {
            self.record(line, targets);
        }
    }
}

fn library_name(target: Target) -> Option<String> {
    match target {
        Target::Library(name) => Some(name),
        _ => None,
    }
}
