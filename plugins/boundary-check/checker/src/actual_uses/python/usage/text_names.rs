//! 글로 적은 이름을 쓰는 곳을 찾는다. 이름으로 코드를 불러오는 함수에 넘긴 글과, 그 밖의 글 가운데 프로젝트의 이름을 적은 것이다.

use std::collections::BTreeSet;
use std::num::NonZeroU32;

use ruff_python_ast::{Expr, ExprCall, FStringPartRef, InterpolatedStringElement, InterpolatedStringElements};
use ruff_text_size::Ranged;

use crate::actual_uses::python::libraries::known_libraries::is_standard;
use crate::actual_uses::python::names::definitions::Target;
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::ModuleName;
use crate::actual_uses::python::usage::code_walk::CodeWalk;
use crate::actual_uses::python::usage::known_functions::{Effect, effect, method_effect};
use crate::actual_uses::python::usage::places::Place;
use crate::actual_uses::python::usage::scopes::Named;

impl CodeWalk<'_> {
    /// 어떤 코드를 불러올지 정하는 함수를 부르는 곳. 인자가 놓이는 자리를 돌려준다.
    pub(super) fn call(&mut self, call: &ExprCall, function: &Named) -> Place {
        let Some((function, effect)) = self.effect_of(function) else { return Place::Value };
        let line = self.line(call.start());
        let arguments = &call.arguments;
        let text = |argument: Option<&'_ Expr>| argument?.as_string_literal_expr().map(|one| one.value.to_string());
        match effect {
            Effect::CannotTell => self.loads_unnamed(line, &function, "loads or runs code that is not named here"),
            Effect::LoadByName(named) => {
                let argument = arguments.find_argument_value(&named.parameter, 0);
                match text(argument) {
                    Some(name) if name.starts_with('.') => self.load_relative(&name, line),
                    Some(name) => self.load(&name, line, named.may_be_absent),
                    // 객체를 넘긴 것이면, 무엇을 넘겼는지는 그 식에서 본다.
                    None if named.or_object && argument.is_some_and(|one| !makes_text(one)) => {}
                    None => {
                        self.recorder.unresolved(line, "the name of the code to load is built at run time".to_owned());
                    }
                }
            }
            Effect::NameAttribute([object, attribute]) => {
                let object = arguments.find_argument_value(object, 0).and_then(|object| self.named(object));
                let is_module = |target: &Target| matches!(target, Target::Module(_));
                let Some(Named { names, .. }) = object.filter(|object| object.targets.iter().any(is_module)) else {
                    return Place::Value;
                };
                if let Some(name) = text(arguments.find_argument_value(attribute, 1)) {
                    let attribute = self.find(names.into_iter().chain([name]).collect());
                    self.name(attribute, line);
                } else {
                    let module = names.join(".");
                    self.recorder.unresolved(line, format!("which name of `{module}` it uses is decided at run time"));
                }
            }
            Effect::NameFixtures => {
                for name in arguments.args.iter().filter_map(|one| text(Some(one))) {
                    self.fixture(&name, line);
                }
            }
            Effect::Inspects => return Place::Inspected,
        }
        Place::Value
    }

    /// 코드를 불러오는 함수를 부르지 않고 값으로 적은 곳(예: `map(importlib.import_module, names)`). 무엇을 불러올지는 나중에 정해진다.
    pub(super) fn loader_as_value(&mut self, value: &Named, line: NonZeroU32) {
        if let Some((function, Effect::LoadByName(_) | Effect::CannotTell)) = self.effect_of(value) {
            self.loads_unnamed(
                line,
                &function,
                "is passed on instead of being called, so what it loads is not named here",
            );
        }
    }

    fn loads_unnamed(&mut self, line: NonZeroU32, function: &str, what: &str) {
        let function = function.trim_start_matches("builtins.");
        self.recorder.unresolved(line, format!("`{function}` {what}"));
    }

    /// 점으로 이은 이름이 어떤 코드를 불러올지 정하는 함수를 가리키면, 그 함수의 이름과 하는 일.
    fn effect_of(&self, Named { names, targets }: &Named) -> Option<(String, Effect)> {
        let library = |target: &Target| match target {
            Target::Library(name) => Some(name.clone()),
            Target::Defined { file, name, is_code: false } => self.definitions.library_behind(file, name),
            _ => None,
        };
        let is_builtin = names.len() == 1 && !self.is_bound(&names[0]);
        let builtin = is_builtin.then(|| format!("builtins.{}", names[0]));
        let mut functions = targets.iter().filter_map(library).chain(builtin);
        functions.find_map(|name| effect(&name).map(|effect| (name, effect))).or_else(|| {
            // 무엇인지 모르는 객체의 메서드.
            let method = names.last().filter(|_| names.len() > 1 && targets.is_empty())?;
            method_effect(method).map(|effect| (names.join("."), effect))
        })
    }

    /// 글로 적은 이름을 불러온다. 모듈까지 적은 것도, 모듈 안의 이름까지 적은 것도 있다. `may_be_absent`이면 찾지 못해도 알리지 않는다.
    fn load(&mut self, text: &str, line: NonZeroU32, may_be_absent: bool) {
        let names: Vec<String> = text.split(['.', ':']).map(str::to_owned).collect();
        let own = longest_module(&names, |path| self.definitions.own_module(&self.source.path, path));
        let mut targets: BTreeSet<Target> = own.map_or_else(
            || [self.definitions.module(&self.source.path, &ModuleName { level: 0, path: names.clone() })].into(),
            |(module, rest)| self.definitions.attributes(Target::Module(module), rest),
        );
        if may_be_absent {
            targets.retain(|target| !matches!(target, Target::Unlisted(_) | Target::Unknown { .. }));
        }
        self.record(line, targets);
    }

    /// `import_module(".a", package=…)`. 패키지를 이 파일의 것으로 적는 것이 보통이지만, 그런지는 확인하지 않고 알린다.
    fn load_relative(&mut self, text: &str, line: NonZeroU32) {
        self.recorder.unresolved(line, format!("the package that `{text}` starts from is given separately"));
    }

    /// 어디에 쓰는지 모르는 글. `app.order.Order`나 `app.main:app`처럼 프로젝트의 이름을 끝까지 적었으면 그 이름을 쓰는 것으로 본다.
    /// 모듈까지만 적은 글은 로거의 이름처럼 이름으로만 쓸 때도 있고, 무엇을 기준으로 적었는지 알 수 없는 글은 설정의 이름이 우연히 맞은
    /// 것일 수도 있어, 파일의 이름이 나왔다고만 적는다.
    pub(super) fn text(&mut self, text: &str, line: NonZeroU32) {
        self.recorder.text(line, text);
        let names: Vec<String> = text.split(['.', ':']).map(str::to_owned).collect();
        let is_name = |name: &String| {
            let mut letters = name.chars();
            letters.next().is_some_and(|one| one.is_alphabetic() || one == '_')
                && letters.all(|one| one.is_alphanumeric() || one == '_')
        };
        if names.len() < 2
            || !self.project.modules.has_top(&names[0])
            || !names.iter().all(is_name)
            || is_standard(&names[0])
        {
            return;
        }
        let (file, definitions) = (&self.source.path, self.definitions);
        let own = longest_module(&names, |path| definitions.own_module(file, path));
        let is_certain = own.is_some();
        let found = own.or_else(|| longest_module(&names, |path| definitions.perhaps_module(file, path)));
        let Some((module, rest)) = found else { return };
        // 살펴보고 끝나는 글로는 코드를 불러올 수 없다.
        let may_load = self.place != Place::Inspected;
        if rest.is_empty() {
            // 쌍점의 뒤에는 모듈이 아니라 모듈 안의 이름을 적는다(entry point 명세).
            if may_load && !text.contains(':') {
                self.recorder.mention(line, module);
            }
            return;
        }
        let targets = definitions.attributes(Target::Module(module), rest);
        // 라이브러리의 이름은 뒤에 적은 것이 있는지 확인할 수 없어, 점으로 이은 보통 글까지 걸린다(예: `event.settings.general`).
        if !targets.iter().all(|target| matches!(target, Target::Defined { .. } | Target::Module(_))) {
            return;
        }
        if is_certain {
            return self.record(line, targets);
        }
        for target in targets.into_iter().filter(|_| may_load) {
            match target {
                Target::Defined { file, .. } => self.recorder.mention(line, Module::File(file)),
                Target::Module(module) => self.recorder.mention(line, module),
                Target::Library(_) | Target::Unlisted(_) | Target::Unknown { .. } => {}
            }
        }
    }
}

/// `names`의 앞부분 가운데 `find`가 모듈을 찾는 가장 긴 것과, 나머지 이름.
fn longest_module(names: &[String], find: impl Fn(&[String]) -> Option<Module>) -> Option<(Module, &[String])> {
    (1..=names.len()).rev().find_map(|length| Some((find(&names[..length])?, &names[length..])))
}

/// 코드의 이름은 적지 않지만 상태의 이름은 적을 수 있는 글. 실행해야 정해지는 것과 바이트 문자열이며, 값을 끼워 넣는 자리는 `{}`로
/// 바꾼다.
pub(super) fn text_naming_no_code(expr: &Expr) -> Option<String> {
    let with_gaps = |elements: &InterpolatedStringElements| -> String {
        let text = |element: &InterpolatedStringElement| match element {
            InterpolatedStringElement::Literal(literal) => literal.value.to_string(),
            InterpolatedStringElement::Interpolation(_) => "{}".to_owned(),
        };
        elements.iter().map(text).collect()
    };
    match expr {
        Expr::FString(text) => {
            let part = |part: FStringPartRef| match part {
                FStringPartRef::Literal(literal) => literal.value.to_string(),
                FStringPartRef::FString(one) => with_gaps(&one.elements),
            };
            Some(text.value.iter().map(part).collect())
        }
        Expr::TString(text) => Some(text.value.iter().map(|one| with_gaps(&one.elements)).collect()),
        Expr::BytesLiteral(text) => {
            let bytes: Vec<u8> = text.value.bytes().collect();
            Some(String::from_utf8_lossy(&bytes).into_owned())
        }
        _ => None,
    }
}

/// 실행하면서 글을 만드는 식인지.
fn makes_text(expr: &Expr) -> bool {
    matches!(expr, Expr::FString(_) | Expr::BinOp(_))
}
