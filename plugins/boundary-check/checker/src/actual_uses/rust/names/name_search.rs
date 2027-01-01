//! 경로에 적힌 이름이 어느 파일에 정의된 것인지 찾는다. 이름을 찾는 차례는 Rust Reference의 'Name resolution', 'Paths', 'Use
//! declarations', 'Preludes'를 따른다.

use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::actual_uses::rust::names::answers::{Answer, Guess, Resolved, Target, likeliest};
use crate::actual_uses::rust::names::associated::Associated;
use crate::actual_uses::rust::names::memory::Memory;
use crate::actual_uses::rust::names::module_tree::{DefinitionAt, ModuleTree};
use crate::actual_uses::rust::names::reach::Reach;
use crate::actual_uses::rust::source::file_code::{CodePath, Import, Space};
use crate::actual_uses::rust::source::language_names::LanguageNames;
use crate::actual_uses::rust::source::name_words::may_name_module;

pub(in crate::actual_uses::rust) struct NameSearch<'a> {
    pub(in crate::actual_uses::rust) tree: ModuleTree<'a>,
    pub(in crate::actual_uses::rust) language: &'a LanguageNames,
    pub(super) associated: Associated<'a>,
    pub(super) memory: Memory<'a>,
    /// 지금 원래 타입을 찾고 있는 별칭. 자기를 가리키는 것에서 멈추게 한다.
    pub(super) open_aliases: RefCell<Vec<DefinitionAt>>,
}

impl<'a> NameSearch<'a> {
    pub(in crate::actual_uses::rust) fn new(tree: ModuleTree<'a>, language: &'a LanguageNames) -> Self {
        let mut names = Self {
            tree,
            language,
            associated: Associated::default(),
            memory: Memory::default(),
            open_aliases: RefCell::default(),
        };
        names.associated = Associated::read(&names);
        names
    }

    pub(super) fn root_of(&self, node: usize) -> usize {
        self.tree.crates[self.tree.nodes[node].krate].root
    }

    /// 바로 바깥의 모듈.
    pub(super) fn module_above(&self, module: usize) -> Option<usize> {
        self.tree.nodes[module].parent.map(|parent| self.tree.nodes[parent].module)
    }

    /// `node`에 적힌 `path`를 따라간다. `order`는 그 경로가 나오는 차례다.
    pub(in crate::actual_uses::rust) fn resolve(
        &self,
        node: usize,
        path: &'a CodePath,
        space: Space,
        order: usize,
    ) -> Resolved {
        self.follow_code(node, path, space, |first| self.first_name(node, path, first, order, false))
    }

    /// `resolve`와 같되, 매크로가 받은 경로를 따라간다. 매크로는 받은 것을 스스로 만드는 모듈 안에 놓을 수 있다(예:
    /// `diesel::table!`). 그러면 `super`는 `node`의 모듈이다.
    pub(in crate::actual_uses::rust) fn resolve_received(
        &self,
        node: usize,
        path: &'a CodePath,
        space: Space,
        order: usize,
    ) -> Resolved {
        self.follow_code(node, path, space, |first| {
            let mut found = self.first_name(node, path, first, order, false);
            if path.names.first().is_some_and(|name| name == "super") {
                found.targets.push(Target::Module(self.tree.nodes[node].module));
            }
            found
        })
    }

    /// `use`가 아닌 곳에 적은 `path`를, `first_name`이 돌려주는 것부터 따라간다.
    fn follow_code(
        &self,
        node: usize,
        path: &'a CodePath,
        space: Space,
        first_name: impl FnOnce(Space) -> Answer,
    ) -> Resolved {
        let found = self.follow(node, path, space, first_name);
        // 기본 타입과 이름이 같은 모듈에 없는 이름은 기본 타입의 것이다(예: `use rayon::*`와 `str::from_utf8`).
        let is_type = path.names.len() > 1 && path.names.first().is_some_and(|name| self.language.is_type(name));
        if is_type && !found.is_known() {
            return Resolved { targets: vec![Target::Given], ..Resolved::default() };
        }
        found
    }

    /// `node`의 `import`가 가져오는 것. 이름을 가져오지 않고 그 안의 것을 모두 가져오면, 그것을 담은 모듈이나 타입이다.
    pub(in crate::actual_uses::rust) fn resolve_import(
        &self,
        node: usize,
        import: &'a Import,
        space: Space,
    ) -> Resolved {
        self.memory.follow(node, import, || self.follow_import(node, import, space))
    }

    /// `node`의 `import`가 이름공간마다 가져오는 것. 보이지 않거나 짐작한 것은 그것밖에 없을 때만, 아무것도 찾지 못했으면 그 까닭을
    /// 하나만 돌려준다.
    pub(in crate::actual_uses::rust) fn brought_by(&self, node: usize, import: &'a Import) -> Vec<(Space, Resolved)> {
        let mut found: Vec<(Space, Resolved)> =
            import.spaces.iter().map(|space| (space, self.resolve_import(node, import, space))).collect();
        if found.iter().any(|(_, one)| one.is_seen()) {
            found.retain(|(_, one)| one.is_seen());
        } else if found.iter().any(|(_, one)| one.is_known()) {
            found.retain(|(_, one)| one.is_known());
        } else {
            found.truncate(1);
        }
        found
    }

    pub(super) fn follow_import(&self, node: usize, import: &'a Import, space: Space) -> Resolved {
        let root = self.root_of(node);
        let first_name = |space: Space| {
            let name = import.path.names.first().map_or("", String::as_str);
            if import.is_crate {
                return if name == "self" { Target::Module(root) } else { self.outside_or_unlisted(node, name) }.into();
            }
            let is_relative = matches!(name, "crate" | "$crate" | "self" | "super");
            // 첫 에디션의 `use`는 크레이트의 시작 파일에서부터 적는다.
            if self.is_first_edition(node) && !is_relative {
                return self.name_at_root(node, name, space);
            }
            match self.first_name(node, &import.path, space, import.order, true) {
                found if found.targets.is_empty() => Target::Unlisted(name.to_owned()).into(),
                found => found,
            }
        };
        if import.path.names.is_empty() {
            return Resolved { targets: vec![Target::Module(root)], ..Resolved::default() };
        }
        self.follow(node, &import.path, space, first_name)
    }

    fn is_first_edition(&self, node: usize) -> bool {
        let package = self.tree.crates[self.tree.nodes[node].krate].package;
        package.is_some_and(|package| package.is_first_edition)
    }

    /// 첫 이름이 가리키는 것부터 시작해, 나머지 이름을 차례로 따라간다. `node`는 경로가 적힌 자리다.
    fn follow(
        &self,
        node: usize,
        path: &'a CodePath,
        space: Space,
        first_name: impl FnOnce(Space) -> Answer,
    ) -> Resolved {
        let mut found = Resolved::default();
        let last = path.names.len().saturating_sub(1);
        // 마지막 이름 앞에는 모듈이나 타입만 올 수 있다.
        let space_at = |index: usize| if index == last { space } else { Space::Type };
        Answer { targets: found.targets, guess: found.guess, is_hidden: found.is_hidden } = first_name(space_at(0));
        found.first.clone_from(&found.targets);
        if found.targets.is_empty()
            && let Some(name) = path.names.first()
        {
            found.targets.push(if last > 0 {
                Target::Unlisted(name.clone())
            } else {
                let reason = format!("`{name}` is not defined where this code can see it");
                Target::Unknown { file: None, reason: Some(reason) }
            });
        }
        for (index, name) in path.names.iter().enumerate().skip(1) {
            let mut answers = Vec::new();
            for target in self.alternatives(node, &path.names[index - 1], std::mem::take(&mut found.targets)) {
                answers.push(self.member(node, &target, name, space_at(index)));
                match target {
                    Target::Unlisted(_) | Target::Unknown { .. } => {}
                    Target::Module(module) => found.passed.push(module),
                    other => found.along.push(other),
                }
            }
            // 조건마다 다른 모듈 가운데 정의를 본 것이 있으면, 근거 없이 짐작한 것은 뺀다.
            if answers.iter().any(|one| one.guess.is_none() && one.targets.iter().any(Target::is_known)) {
                answers.retain(|one| one.guess != Some(Guess::MadeByMacro));
            }
            found.guess = found.guess.max(answers.iter().map(|one| one.guess).min().flatten());
            found.is_hidden = answers.iter().all(|one| one.is_hidden);
            found.targets = answers.into_iter().flat_map(|one| one.targets).collect();
            found.targets.sort();
            found.targets.dedup();
        }
        if let Some(name) = path.names.last() {
            found.targets = self.alternatives(node, name, found.targets);
        }
        found
    }

    /// 조건마다 다르게 정의한 `name` 가운데 `node`에서 쓸 수 있는 것.
    fn alternatives(&self, node: usize, name: &str, targets: Vec<Target>) -> Vec<Target> {
        if targets.len() < 2 {
            return targets;
        }
        // 한 조건에서만 찾았으면 그것을 쓴다.
        let is_any_known = targets.iter().any(Target::is_known);
        let mut left: Vec<Target> = targets.into_iter().filter(|one| !is_any_known || one.is_known()).collect();
        // 이름이 같은 모듈은 함께 컴파일되지 않으므로, 그 가운데 하나에 적힌 코드에서는 그 모듈만 보인다.
        let is_own = |target: &Target| match target {
            Target::Module(module) => {
                self.tree.nodes[*module].name == name && self.is_visible(Reach::Within(*module), Some(node))
            }
            _ => false,
        };
        if left.iter().any(is_own) {
            left.retain(is_own);
        }
        left
    }

    /// 경로의 첫 이름이 가리키는 것. 찾지 못하면 비어 있다. `is_import`는 `use`에 적은 경로인지다.
    fn first_name(&self, node: usize, path: &'a CodePath, space: Space, order: usize, is_import: bool) -> Answer {
        let Some(name) = path.names.first() else { return Answer::default() };
        let own = self.tree.nodes[node].module;
        match name.as_str() {
            "crate" | "$crate" => Target::Module(self.root_of(node)).into(),
            "self" => Target::Module(own).into(),
            "super" => self.above(own).into(),
            name if path.is_global && self.is_first_edition(node) => self.name_at_root(node, name, space),
            name if path.is_global => self.outside_or_unlisted(node, name).into(),
            name => {
                let may_be_crate = (is_import || path.names.len() > 1) && may_name_module(name);
                let found = match self.lexical(node, name, space, order, is_import) {
                    Ok(found) => found,
                    // 크레이트의 이름일 수도 있으면, 매크로를 부른다는 것만으로는 그 매크로가 만든 이름으로 볼 수 없다.
                    Err(guessed) if may_be_crate && guessed.guess == Some(Guess::MadeByMacro) => Answer::default(),
                    Err(guessed) => guessed,
                };
                // 라이브러리의 이름은 어느 이름공간에 있는지 모른다. 크레이트와 이름이 같은 것(예: `use anyhow::anyhow`)은 대개
                // 매크로나 함수이므로, 뒤에 이름이 이어지면 크레이트로 본다.
                let is_named_as_crate = path.names.len() > 1
                    && matches!(&found.targets[..], [Target::Library(one)] if *one == format!("{name}::{name}"));
                match self.outside(node, name).filter(|_| is_named_as_crate) {
                    Some(krate) => krate.into(),
                    None => found,
                }
            }
        }
    }

    /// 크레이트가 시작하는 자리의 이름이거나, 크레이트의 이름.
    fn name_at_root(&self, node: usize, name: &'a str, space: Space) -> Answer {
        let found = self.names_in(self.root_of(node), name, space).answer();
        if found.targets.is_empty() { self.outside_or_unlisted(node, name).into() } else { found }
    }

    pub(super) fn above(&self, module: usize) -> Target {
        self.module_above(module).map_or_else(
            || Target::Unknown { file: None, reason: Some("`super` leads above the crate".to_owned()) },
            Target::Module,
        )
    }

    /// 경로 없이 적은 이름이 `node`에서 가리키는 것. `is_import`는 `use`에 적은 경로의 이름인지다.
    ///
    /// # Errors
    /// 이름을 정의하거나 가져오는 곳을 찾지 못하면 짐작한 것을 돌려준다.
    fn lexical(
        &self,
        node: usize,
        name: &'a str,
        space: Space,
        order: usize,
        is_import: bool,
    ) -> Result<Answer, Answer> {
        if space == Space::Macro {
            let targets = self.textual_macro(node, name, order);
            if !targets.is_empty() {
                return Ok(targets.into());
            }
        }
        // `use`의 경로에서는, `*`로 가져온 이름이 바깥에 있는 같은 이름과 다른 것이면 컴파일되지 않는다. 그러므로 `*`를 따라가지
        // 않고도 아는 것부터 본다.
        if is_import {
            let mut written = self.places_around(node).map(|at| self.written_in(at, name, space));
            if let Some(found) = written.find(|found| !found.bound.is_empty()) {
                return Ok(found.answer());
            }
            if space == Space::Type
                && let Some(krate) = self.known_crate(node, name)
            {
                return Ok(krate.into());
            }
        }
        let mut guesses = BTreeSet::new();
        for at in self.places_around(node) {
            let found = self.names_in(at, name, space);
            if !found.bound.is_empty() {
                return Ok(found.answer());
            }
            guesses.extend(found.guesses.iter().cloned());
        }
        if space == Space::Type
            && let Some(outside) = self.outside(node, name)
        {
            return Ok(outside.into());
        }
        if self.language.is_given(name) {
            return Ok(Target::Given.into());
        }
        if space == Space::Macro {
            guesses.extend(self.macros_of_crates(node, name));
        }
        Err(likeliest(&guesses))
    }

    /// `node`에서 경로 없이 쓸 수 있는 이름이 있는 자리. 안쪽부터 돌려준다. 블록에서는 바깥 블록과 모듈의 이름도 보이지만,
    /// 모듈에서는 바깥 모듈의 이름이 보이지 않는다.
    fn places_around(&self, node: usize) -> impl Iterator<Item = usize> {
        std::iter::successors(Some(node), |at| {
            let one = &self.tree.nodes[*at];
            one.parent.filter(|_| one.module != *at)
        })
    }
}
