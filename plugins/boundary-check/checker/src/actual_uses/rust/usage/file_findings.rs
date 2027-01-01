//! 파일에 적힌 경로가 무엇을 가리키는지 찾아, 쓰는 것으로 적는다.

use std::collections::{BTreeSet, HashMap};
use std::num::NonZeroU32;

use crate::actual_uses::rust::names::answers::{Resolved, Target};
use crate::actual_uses::rust::names::module_tree::{DefinitionAt, Instance, ModuleNote};
use crate::actual_uses::rust::names::name_search::NameSearch;
use crate::actual_uses::rust::source::file_code::{
    Certainty, CodePath, DefinitionKind, Expected, FileCode, Import, ImportedNames, LoadedFile, Mention, Space,
    Visibility,
};
use crate::actual_uses::rust::usage::exposures::Exposures;
use crate::actual_uses::rust::usage::recorder::{FileFindings, Place, Recorder};
use crate::actual_uses::state_names::named_states::StateNames;
use crate::project_files::files::ProjectFiles;
use crate::project_files::project_path::ProjectPath;

/// 모든 파일이 함께 보는 것.
pub(in crate::actual_uses::rust) struct Project<'a> {
    files: &'a ProjectFiles,
    names: &'a NameSearch<'a>,
    state_names: &'a StateNames<'a>,
    exposures: Exposures<'a>,
    /// 파일마다, `#[path]`로 불러온 파일과 줄.
    loaded_by_path: HashMap<usize, Vec<&'a ModuleNote<ProjectPath>>>,
    /// 다른 언어에서 부르도록 정한 이름마다, 정의한 파일의 번호와 함수나 정적 변수의 이름.
    exported_symbols: HashMap<&'a str, Vec<(usize, &'a str)>>,
    /// 함수의 이름마다, 그 함수를 가진 `trait`.
    traits_with: HashMap<&'a str, Vec<DefinitionAt>>,
}

impl<'a> Project<'a> {
    pub(in crate::actual_uses::rust) fn new(
        files: &'a ProjectFiles,
        names: &'a NameSearch<'a>,
        state_names: &'a StateNames<'a>,
    ) -> Self {
        let mut exported_symbols: HashMap<&str, Vec<(usize, &str)>> = HashMap::new();
        for (number, code) in names.tree.files.iter().enumerate() {
            for (symbol, name) in &code.exported_symbols {
                exported_symbols.entry(symbol).or_default().push((number, name));
            }
        }
        let mut loaded_by_path: HashMap<usize, Vec<_>> = HashMap::new();
        for note in &names.tree.loaded_by_path {
            loaded_by_path.entry(note.file).or_default().push(note);
        }
        Self {
            files,
            names,
            state_names,
            exposures: Exposures::new(names),
            loaded_by_path,
            exported_symbols,
            traits_with: traits_with(names.tree.files),
        }
    }

    /// 파일 `number`가 쓰는 것. `instances`는 그 파일이 크레이트마다 놓인 자리다.
    pub(in crate::actual_uses::rust) fn findings(&'a self, number: usize, instances: &[&Instance]) -> FileFindings {
        let code = &self.names.tree.files[number];
        let mut findings = Findings {
            project: self,
            code,
            mentioned: mentioned_names(code),
            globs: Vec::new(),
            recorder: Recorder::new(&code.path, self.names, self.state_names),
        };
        if !instances.is_empty() {
            findings.whole_file(number);
        }
        for instance in instances {
            findings.instance(instance);
        }
        let mut found = findings.recorder.finish();
        // 테스트에 드러나는 타입은 판정하지 않는다(규칙 3.7절).
        for instance in instances.iter().filter(|one| !one.is_test_only) {
            found.list.exposed_types.extend(self.exposures.of(instance));
        }
        found
    }
}

/// 함수의 이름마다, 그 함수를 가진 `trait`.
fn traits_with(files: &[FileCode]) -> HashMap<&str, Vec<DefinitionAt>> {
    let mut found: HashMap<&str, Vec<DefinitionAt>> = HashMap::new();
    for (file, code) in files.iter().enumerate() {
        for (scope, one) in code.scopes.iter().enumerate() {
            for (index, definition) in one.definitions.iter().enumerate() {
                if let DefinitionKind::Trait { functions } = &definition.kind {
                    for name in functions {
                        found.entry(name).or_default().push(DefinitionAt { file, scope, index });
                    }
                }
            }
        }
    }
    found
}

struct Findings<'a> {
    project: &'a Project<'a>,
    code: &'a FileCode,
    /// 이 파일에서 경로의 첫 이름으로 나오는 이름과, 그 자리의 이름공간.
    mentioned: BTreeSet<(&'a str, Space)>,
    /// `*`로 모두 가져온 모듈.
    globs: Vec<Glob>,
    recorder: Recorder<'a>,
}

/// `*`로 모두 가져온 모듈 하나.
#[derive(Clone, Copy)]
struct Glob {
    /// 가져온 자리.
    node: usize,
    module: usize,
    /// 테스트할 때만 가져오는지.
    is_test: bool,
}

impl Glob {
    /// `place`의 코드에서 이렇게 가져온 이름을 쓸 수 있는지. 일반 코드에서는 테스트할 때만 가져오는 이름을 쓸 수 없다.
    fn is_seen_at(self, place: Place) -> bool {
        place.is_test || !self.is_test
    }
}

/// 크레이트의 한 자리 `instance`에서, 파일의 `line`에 있는 곳.
fn place(instance: &Instance, line: NonZeroU32, is_test_only: bool) -> Place {
    Place { line, is_test: instance.is_test_only || is_test_only }
}

/// 경로가 `expected`에 적혔을 때, 이름을 찾을 이름공간. 앞의 것부터 찾는다.
fn spaces(expected: Expected) -> &'static [Space] {
    match expected {
        Expected::Type => &[Space::Type],
        Expected::Value | Expected::Pattern => &[Space::Value],
        Expected::Macro => &[Space::Macro],
        Expected::TypeArgument => &[Space::Type, Space::Value],
        Expected::Anywhere => &[Space::Value, Space::Type, Space::Macro],
    }
}

fn mentioned_names(code: &FileCode) -> BTreeSet<(&str, Space)> {
    let mut found = BTreeSet::new();
    for mention in code.mentions.keys() {
        match mention.path.names.as_slice() {
            [name] => found.extend(spaces(mention.expected).iter().map(|space| (name.as_str(), *space))),
            [name, ..] => {
                found.insert((name.as_str(), Space::Type));
            }
            [] => {}
        }
    }
    found
}

impl<'a> Findings<'a> {
    /// 파일 `number`가 어느 크레이트에 있든 같은 것.
    fn whole_file(&mut self, number: usize) {
        let (project, code) = (self.project, self.code);
        for (state, line) in &code.states {
            self.recorder.state(*line, state);
        }
        let is_test_file = project.names.tree.is_only_for_tests(&code.path);
        for ((symbol, is_test_only), line) in &code.foreign_symbols {
            let place = Place { line: *line, is_test: is_test_file || *is_test_only };
            for (file, name) in project.exported_symbols.get(symbol.as_str()).into_iter().flatten() {
                self.recorder.named(place, *file, name);
            }
        }
        for note in project.loaded_by_path.get(&number).into_iter().flatten() {
            let place = Place { line: note.line, is_test: note.is_test_only };
            self.recorder.loaded(place, note.found.clone());
        }
    }

    fn instance(&mut self, instance: &Instance) {
        let code = self.code;
        let scopes = || code.scopes.iter().zip(&instance.nodes);
        let imports = scopes().flat_map(|(scope, node)| scope.imports.iter().map(|import| (*node, import)));
        let (all, named): (Vec<_>, Vec<_>) = imports.partition(|(_, one)| one.names == ImportedNames::All);
        self.globs.clear();
        // 이름을 어느 `*`로 가져왔는지 알려면, `*`를 먼저 모두 보아야 한다.
        let brought: Vec<_> = all.iter().map(|(node, import)| self.import_all(instance, *node, import)).collect();
        for ((_, import), found) in all.iter().zip(&brought) {
            self.pass_globs(place(instance, import.line, import.is_test_only), &import.path, Space::Type, found);
        }
        self.traits_of_globs(instance);
        for (node, import) in named {
            self.import(instance, node, import);
        }
        for (mention, (line, order)) in &code.mentions {
            self.mention(instance, mention, *line, *order);
        }
        for ((loaded, is_test_only), line) in &code.loads {
            self.load(instance, loaded, place(instance, *line, *is_test_only));
        }
    }

    /// 그 안의 이름을 `*`로 모두 가져온다. 경로를 따라간 결과를 돌려준다.
    fn import_all(&mut self, instance: &Instance, node: usize, import: &'a Import) -> Resolved {
        let found = self.project.names.resolve_import(node, import, Space::Type);
        if self.is_unreached(instance, &import.path, import.line, &found) {
            return found;
        }
        let place = place(instance, import.line, import.is_test_only);
        self.recorder.pass(place, &found);
        for target in found.along.iter().chain(&found.targets) {
            self.imported(place, node, target);
            if let Target::Module(module) = target {
                self.globs.push(Glob { node, module: *module, is_test: place.is_test });
            }
        }
        found
    }

    fn import(&mut self, instance: &Instance, node: usize, import: &'a Import) {
        let mut brought = self.project.names.brought_by(node, import);
        let is_mentioned = |(space, _): &(Space, Resolved)| match &import.names {
            ImportedNames::One(name) => self.mentioned.contains(&(name.as_str(), *space)),
            ImportedNames::All => false,
        };
        // 같은 이름이 이름공간마다 다른 것이면, 이 파일에서 쓰는 쪽만 센다. 다시 내보내면 모두 쓰는 것이다.
        if import.visibility == Visibility::Inherited && brought.iter().any(is_mentioned) {
            brought.retain(is_mentioned);
        }
        let place = place(instance, import.line, import.is_test_only);
        for (space, found) in &brought {
            if self.is_unreached(instance, &import.path, import.line, found) {
                continue;
            }
            self.recorder.pass(place, found);
            self.pass_globs(place, &import.path, *space, found);
            for target in found.along.iter().chain(&found.targets) {
                self.imported(place, node, target);
            }
        }
    }

    fn imported(&mut self, place: Place, node: usize, target: &Target) {
        match target {
            Target::Module(module) => self.recorder.imported_module(place, *module),
            other => self.recorder.target(place, node, other),
        }
    }

    /// `*`로 모두 가져온 모듈의 `trait`은, 이름이 나오지 않아도 그 함수를 메서드로 부르면 쓰는 것이다. 같은 이름의 함수가 있는
    /// `trait`이 여럿이면, 값의 타입을 모르므로 어느 것인지 알 수 없다.
    fn traits_of_globs(&mut self, instance: &Instance) {
        let project = self.project;
        let mut brought: HashMap<DefinitionAt, Vec<(Target, Glob)>> = HashMap::new();
        for glob in &self.globs {
            for (at, target) in project.names.traits_in(glob.module, glob.node) {
                brought.entry(at).or_default().push((target, *glob));
            }
        }
        for ((method, is_test_only), line) in &self.code.methods {
            let place = place(instance, *line, *is_test_only);
            let with_method = project.traits_with.get(method.as_str()).into_iter().flatten();
            let seen = |at| brought.get(at).filter(|ways| ways.iter().any(|(_, glob)| glob.is_seen_at(place)));
            let mut found = with_method.filter_map(seen);
            if let (Some(ways), None) = (found.next(), found.next()) {
                for (target, glob) in ways.iter().filter(|(_, glob)| glob.is_seen_at(place)) {
                    self.recorder.target(place, glob.node, target);
                    self.recorder.pass_module(place, glob.module);
                }
            }
        }
    }

    /// `found`로 이어진 `path`의 첫 이름을 `*`로 가져왔으면, 그 모듈을 거쳐 쓰는 것으로 적는다.
    fn pass_globs(&mut self, place: Place, path: &'a CodePath, space: Space, found: &Resolved) {
        let Some(name) = path.names.first() else { return };
        let space = if path.names.len() > 1 { Space::Type } else { space };
        for glob in &self.globs {
            if self.project.names.is_brought(glob.node, glob.module, name, space, &found.first) {
                self.recorder.pass_module(place, glob.module);
            }
        }
    }

    fn mention(&mut self, instance: &Instance, mention: &'a Mention, line: NonZeroU32, order: usize) {
        let names = self.project.names;
        let node = instance.nodes[mention.scope];
        let place = place(instance, line, mention.is_test_only);
        // 매크로는 식의 자리에 적은 타입의 이름도 받는다.
        let is_type_possible = mention.expected == Expected::Value && mention.certainty != Certainty::Code;
        let expected = if is_type_possible { Expected::Anywhere } else { mention.expected };
        let mut best: Option<(Space, Resolved)> = None;
        for space in spaces(expected) {
            let found = if mention.certainty == Certainty::Code {
                names.resolve(node, &mention.path, *space, order)
            } else {
                names.resolve_received(node, &mention.path, *space, order)
            };
            let is_better = best
                .as_ref()
                .is_none_or(|(_, best)| !best.is_seen() && found.is_seen() || !best.is_known() && found.is_known());
            // 어디에서도 찾지 못했으면, 먼저 찾아본 이름공간에서 알아낸 까닭을 알린다.
            if is_better {
                best = Some((*space, found));
            }
        }
        let Some((space, found)) = best else { return };
        let is_single = mention.path.names.len() == 1;
        if is_single && !self.is_counted_alone(mention, &found) {
            return;
        }
        if found.is_known() {
            self.recorder.resolved(place, node, &found);
            self.pass_globs(place, &mention.path, space, &found);
            if mention.expected == Expected::Pattern {
                mention.path.names.iter().for_each(|name| self.recorder.state_name(line, name));
            }
            // 타입이나 라이브러리까지 알면, 그 안의 무엇을 쓰는지는 몰라도 된다.
            let is_module = found.targets.iter().any(|target| matches!(target, Target::Module(_)));
            if mention.certainty == Certainty::Open && is_module {
                let written = mention.path.names.join("::");
                let reason = format!("what follows `{written}::` depends on what the macro receives");
                self.recorder.unresolved(line, reason);
            }
            return;
        }
        let first = mention.path.names.first().map_or("", String::as_str);
        // 프로젝트의 모듈까지 따라갔으면, 매크로가 받은 글자라도 경로가 맞다.
        let is_path = match mention.certainty {
            Certainty::Code => true,
            // 앞의 매크로가 읽고 없애는 속성이다.
            Certainty::Loose if mention.expected == Expected::Macro => false,
            Certainty::Tokens | Certainty::Loose | Certainty::Open => {
                found.targets.iter().any(|target| matches!(target, Target::Unknown { file: Some(_), .. }))
            }
            Certainty::MacroBody => matches!(first, "crate" | "$crate"),
        };
        if !is_path {
            return;
        }
        if !self.is_unreached(instance, &mention.path, line, &found) {
            self.recorder.resolved(place, node, &found);
        }
    }

    /// `path`를 찾지 못한 것이, 이 파일로 이어지는 `mod`가 없어 `crate`와 `super`의 뜻을 모르기 때문인지. 그러면 그렇게 알린다.
    fn is_unreached(&mut self, instance: &Instance, path: &CodePath, line: NonZeroU32, found: &Resolved) -> bool {
        let is_unreached = !found.is_known()
            && self.project.names.tree.crates[instance.krate].is_detached
            && path.names.first().is_some_and(|name| matches!(name.as_str(), "crate" | "$crate" | "super"));
        if is_unreached {
            let reason =
                "no `mod` in the project leads to this file, so what `crate` and `super` mean in it is unknown";
            self.recorder.unresolved(line, reason.to_owned());
        }
        is_unreached
    }

    /// 이름 하나만 적은 곳을 쓰는 것으로 볼지.
    fn is_counted_alone(&self, mention: &Mention, found: &Resolved) -> bool {
        let definition = |target: &Target| match target {
            Target::Item { at, .. } => Some(&self.project.names.tree.definition(*at).kind),
            _ => None,
        };
        match mention.expected {
            // 패턴에 적은 이름은 상수나 변형이 아니면 새 변수의 이름이다.
            Expected::Pattern => found.targets.iter().any(|target| {
                matches!(definition(target), Some(DefinitionKind::Constant | DefinitionKind::Enum { .. }))
            }),
            // 매크로를 부르는 모양(`이름!`)이면 낱말일 수 없다.
            Expected::Macro if mention.certainty != Certainty::Loose => true,
            _ if mention.certainty == Certainty::Code => true,
            // 경로가 아니라 낱말일 수 있다. 모듈의 이름만으로는 값도 타입도 되지 않고, 이름이 적힌 곳을 찾지 못했으면 낱말로 본다.
            _ => !found.is_supposed() && !found.targets.iter().any(|target| matches!(target, Target::Module(_))),
        }
    }

    fn load(&mut self, instance: &Instance, loaded: &LoadedFile, place: Place) {
        let line = place.line;
        let path = self.project.names.tree.loaded(loaded, instance.file, instance.krate);
        match (loaded, path) {
            (LoadedFile::Unknown(reason), _) => self.recorder.unresolved(line, (*reason).to_owned()),
            (_, Some(path)) if self.project.files.has_file(&path) => self.recorder.loaded(place, path),
            (_, Some(path)) => {
                self.recorder.unresolved(line, format!("`{path}`, which it loads, is not in the project"));
            }
            (LoadedFile::Program(name), None) => {
                self.recorder.unresolved(line, format!("the package has no program named `{name}`"));
            }
            (LoadedFile::InPackage(_), None) if self.project.names.tree.crates[instance.krate].package.is_none() => {
                let reason =
                    "the file it loads is found from the package, but no `Cargo.toml` in the project is above it";
                self.recorder.unresolved(line, reason.to_owned());
            }
            // 프로젝트 밖의 파일이다.
            (LoadedFile::Beside(_) | LoadedFile::InPackage(_), None) => {}
        }
    }
}
