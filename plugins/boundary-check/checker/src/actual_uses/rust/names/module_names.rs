//! 모듈이나 블록 하나에 어떤 이름이 있는지 찾는다. 정의한 것, `use`로 가져온 것, `*`로 모두 가져온 것, 매크로가 만들었을 것을 본다.

use std::rc::Rc;

use crate::actual_uses::rust::names::answers::{Answer, Bound, Found, Guess, Target, likeliest};
use crate::actual_uses::rust::names::memory::{Question, Wanted};
use crate::actual_uses::rust::names::module_tree::DefinitionAt;
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::names::reach::Reach;
use crate::actual_uses::rust::source::file_code::{DefinitionKind, Import, ImportedNames, Scope, Space, Spaces};
use crate::actual_uses::rust::source::name_words::{is_named_after, may_name_module};

impl<'a> NameSearch<'a> {
    /// `module` 안에 있는 `name`. `from`에서 보이는 것부터 찾고, 없으면 보이지 않는 것이라도 돌려준다.
    pub(super) fn in_module(&self, from: usize, module: usize, name: &'a str, space: Space) -> Answer {
        match name {
            "self" => return Target::Module(module).into(),
            "super" => return self.above(module).into(),
            _ => {}
        }
        let seen = self.seen_in(Some(from), module, Wanted::Name(name, space), false);
        if !seen.bound.is_empty() {
            return seen.answer();
        }
        // 혼자 읽는 파일이 정말 크레이트의 시작이 아니면, 이름이 적힌 근거도 없이 거기에 있다고 볼 수 없다.
        let krate = &self.tree.crates[self.tree.nodes[module].krate];
        let is_alone = krate.is_detached && krate.root == module;
        let is_likely = |(guess, _): &&(Guess, Target)| !is_alone || *guess < Guess::InUnknown;
        let guessed = likeliest(seen.guesses.iter().filter(is_likely));
        let file = self.tree.file_of(module).cloned();
        // 다른 파일의 모듈을 이어 주는 파일에 없는 이름은, 매크로가 만든 것이 아니라 없어진 모듈일 수도 있다.
        let may_be_gone = guessed.guess == Some(Guess::MadeByMacro)
            && may_name_module(name)
            && file.as_ref().is_some_and(|file| self.tree.leads_to_files(file));
        if !may_be_gone && !guessed.targets.is_empty() {
            return guessed;
        }
        let hidden = self.names_in(module, name, space);
        if !hidden.bound.is_empty() {
            return Answer { is_hidden: true, ..hidden.answer() };
        }
        let shown = file.as_ref().map_or_default(ToString::to_string);
        let reason = format!("`{name}` is not defined in `{shown}`");
        Target::Unknown { file, reason: Some(reason) }.into()
    }

    /// `node`에 있는 이름 `name`. 바깥 자리의 이름은 보지 않는다.
    pub(super) fn names_in(&self, node: usize, name: &'a str, space: Space) -> Rc<Found> {
        self.seen_in(Some(node), node, Wanted::Name(name, space), false)
    }

    /// `node`에 이름을 적어 정의하거나 가져온 `name`. `*`로 가져온 것은 보지 않는다.
    pub(super) fn written_in(&self, node: usize, name: &'a str, space: Space) -> Rc<Found> {
        self.seen_in(Some(node), node, Wanted::Written(name, space), false)
    }

    /// `module`에 있는 것 가운데 `from`에서 보이는 것. `is_through_glob`은 `module`의 이름을 `*`로 모두 가져와서 묻는 것인지다.
    pub(super) fn seen_in(
        &self,
        from: Option<usize>,
        module: usize,
        wanted: Wanted<'a>,
        is_through_glob: bool,
    ) -> Rc<Found> {
        let seen_from = from.and_then(|from| self.common(from, module));
        let question = self.memory.question(module, seen_from, wanted);
        self.memory.answer(question, is_through_glob, || self.search(question))
    }

    fn search(&self, Question { node, seen_from, wanted, .. }: Question<'a>) -> Found {
        let mut found = Found::default();
        match wanted {
            Wanted::Name(name, space) | Wanted::Written(name, space) => {
                // 이름을 적어 정의하거나 가져온 것이 `*`로 가져온 것을 가린다.
                let named = self.named(node, name, space);
                if named.is_some() || matches!(wanted, Wanted::Written(..)) {
                    let named = named.into_iter().flatten();
                    let visible = named.filter(|(_, reach)| self.is_visible(*reach, seen_from));
                    found.bound.extend(visible.map(|(bound, _)| bound));
                    return found;
                }
            }
            Wanted::Traits => found.bound.extend(self.own_traits(node, seen_from)),
        }
        for (_, _, code) in self.tree.scopes(node) {
            for import in code.imports.iter().filter(|one| one.names == ImportedNames::All) {
                if self.is_visible(self.reach(node, &import.visibility), seen_from)
                    && !self.memory.is_followed(node, import)
                {
                    self.add_from_glob((node, import), seen_from, wanted, &mut found);
                }
            }
        }
        if let Wanted::Name(name, space) = wanted
            && found.bound.is_empty()
        {
            self.add_made_beside((node, name, space), seen_from, &mut found);
            let guesses = self.tree.scopes(node).filter_map(|(file, _, code)| {
                let guess = guess_origin(name, code)?;
                Some((guess, Target::Unseen { file: self.tree.files[file].path.clone(), name: name.to_owned() }))
            });
            let unread = self.tree.nodes[node].unread.iter().map(|file| (Guess::InUnknown, file.holding(name)));
            found.guesses.extend(guesses.chain(unread));
        }
        found
    }

    /// `node`에 이름을 적어 정의하거나 가져온 `name`과, 그 이름이 보이는 범위. 그 이름이 적혀 있지 않으면 `None`이고, 적혀 있지만
    /// 가리키는 것을 아직 모르면 비어 있다.
    fn named(&self, node: usize, name: &'a str, space: Space) -> Option<Vec<(Bound, Reach)>> {
        let mut found = Vec::new();
        let mut is_pending = false;
        for (file, scope, code) in self.tree.scopes(node) {
            self.add_defined(node, (file, scope), code, name, space, &mut found);
            let imports = code.imports.iter().filter(|one| one.brings(name, space));
            for import in imports.filter(|one| !self.memory.is_followed(node, one)) {
                is_pending |= self.add_imported(node, import, space, &mut found);
            }
        }
        if space == Space::Macro && self.root_of(node) == node {
            let exported = self.tree.crates[self.tree.nodes[node].krate].exported_macros.get(name);
            let items = exported.into_iter().flatten().map(|(at, node)| Target::Item { at: *at, node: *node });
            found.extend(items.map(|item| (Bound::seen(item), Reach::Everywhere)));
        }
        (is_pending || !found.is_empty()).then_some(found)
    }

    fn add_defined(
        &self,
        node: usize,
        (file, scope): (usize, usize),
        code: &'a Scope,
        name: &str,
        space: Space,
        found: &mut Vec<(Bound, Reach)>,
    ) {
        for &index in code.by_name.get(name).into_iter().flatten() {
            let at = DefinitionAt { file, scope, index };
            let definition = &code.definitions[index];
            // `macro_rules!`로 만든 것은 적힌 차례대로 보이므로 따로 찾는다.
            if !definition.spaces.holds(space) || matches!(definition.kind, DefinitionKind::Macro { .. }) {
                continue;
            }
            let reach = self.reach(node, &definition.visibility);
            match self.tree.nodes[node].modules.get(&at) {
                // 파일이 없는 `mod`는 그 자리에서 이미 알렸다.
                Some(modules) if modules.is_empty() => {
                    found.push((Bound::seen(Target::Unknown { file: None, reason: None }), reach));
                }
                Some(modules) => {
                    found.extend(modules.iter().map(|module| (Bound::seen(Target::Module(*module)), reach)));
                }
                None => found.push((Bound::seen(Target::Item { at, node }), reach)),
            }
        }
    }

    /// `import`가 가져오는 것을 `found`에 더한다. 서로를 가져오는 모듈을 따라가다 멈춰 아직 알 수 없으면 참을 돌려준다.
    fn add_imported(&self, node: usize, import: &'a Import, space: Space, found: &mut Vec<(Bound, Reach)>) -> bool {
        let resolved = self.resolve_import(node, import, space);
        let mut others = Spaces::ALL.iter().filter(|other| *other != space && import.spaces.holds(*other));
        // 다른 이름공간에서 보이는 정의를 찾았으면, 이 이름공간에서는 아무것도 가져오지 않는다.
        if !resolved.is_seen() && others.any(|other| self.resolve_import(node, import, other).is_seen()) {
            return false;
        }
        if resolved.is_partial && !resolved.is_known() {
            return true;
        }
        let written = self.reach(node, &import.visibility);
        let (guess, is_hidden) = (resolved.guess, resolved.is_hidden);
        // 찾지 못한 것은 가져오는 곳에서 이미 알린다.
        found.extend(resolved.targets.iter().map(Target::reported).map(|target| {
            let reach = if is_hidden { written } else { self.reach_passed_on(&target, written) };
            (Bound { target, guess }, reach)
        }));
        false
    }

    /// `node`의 `use`가 `name`을 다른 이름공간에서만 가져오면, 그 정의에 붙은 매크로가 `space`에도 같은 이름을 만들었을 수 있다(예:
    /// 함수와 이름이 같은 타입). 그런 것을 짐작한 것으로 `found`에 더한다.
    fn add_made_beside(
        &self,
        (node, name, space): (usize, &'a str, Space),
        seen_from: Option<usize>,
        found: &mut Found,
    ) {
        let imports = self.tree.scopes(node).flat_map(|(_, _, code)| &code.imports);
        for import in imports.filter(|one| one.brings(name, space) && !self.memory.is_followed(node, one)) {
            if self.is_visible(self.reach(node, &import.visibility), seen_from) {
                let made = self.resolve_import(node, import, space);
                let targets = made.targets.into_iter().filter(Target::is_known);
                found
                    .guesses
                    .extend(made.guess.into_iter().flat_map(|guess| targets.clone().map(move |one| (guess, one))));
            }
        }
    }

    /// `node`에서 `*`로 모두 가져오는 `import`에, `seen_from`에서 보이는 `wanted`가 있으면 `found`에 더한다.
    fn add_from_glob(
        &self,
        (node, import): (usize, &'a Import),
        seen_from: Option<usize>,
        wanted: Wanted<'a>,
        found: &mut Found,
    ) {
        let follow = || {
            let targets = self.follow_import(node, import, Space::Type).targets;
            targets.into_iter().map(|target| self.unaliased(target)).collect()
        };
        for target in self.memory.glob(node, import, follow).iter() {
            if let Target::Module(module) = target {
                let inside = self.seen_in(seen_from, *module, wanted, true);
                found.bound.extend(inside.bound.iter().cloned());
                found.guesses.extend(inside.guesses.iter().map(|(guess, target)| (*guess, target.reported())));
            }
            if let Wanted::Name(name, _) = wanted {
                self.add_from_unseen(target, name, found);
            }
        }
    }

    /// `*`로 모두 가져온 `target`이 모듈이 아닐 때, 거기에서 `name`이 왔을 수 있으면 `found`에 더한다.
    fn add_from_unseen(&self, target: &Target, name: &str, found: &mut Found) {
        let guessed = match target {
            Target::Item { at, .. } => {
                let kind = &self.tree.definition(*at).kind;
                if matches!(kind, DefinitionKind::Enum { variants } if variants.contains(name)) {
                    found.bound.insert(Bound::seen(target.clone()));
                }
                return;
            }
            Target::Library(library) => Target::Library(format!("{library}::{name}")),
            Target::Unseen { file, .. } => Target::Unseen { file: file.clone(), name: name.to_owned() },
            Target::Unknown { .. } | Target::Unlisted(_) => target.reported(),
            Target::Module(_) | Target::Given | Target::Member { .. } => return,
        };
        found.guesses.insert((Guess::InUnknown, guessed));
    }

    /// `found`를 가리키는 `name`이, `node`에서 `*`로 모두 가져온 `module`에서 온 것인지.
    pub(in crate::actual_uses::rust) fn is_brought(
        &self,
        node: usize,
        module: usize,
        name: &'a str,
        space: Space,
        found: &[Target],
    ) -> bool {
        // 이름을 적어 정의하거나 가져온 것이 있으면 `*`로 가져온 것을 가린다.
        if !self.written_in(node, name, space).bound.is_empty() {
            return false;
        }
        let brought = self.seen_in(Some(node), module, Wanted::Name(name, space), false).likely();
        brought.targets.iter().any(|one| found.contains(one))
    }
}

/// `code`에서 정의를 찾지 못한 `name`을, 거기에서 부른 매크로가 만들었을 수 있는지.
fn guess_origin(name: &str, code: &Scope) -> Option<Guess> {
    if code.macro_words.contains(name) {
        Some(Guess::WrittenInMacro)
    } else if is_named_after(name, &code.macro_inputs) {
        Some(Guess::NamedAfterInput)
    } else {
        code.calls_unknown_macro.then_some(Guess::MadeByMacro)
    }
}
