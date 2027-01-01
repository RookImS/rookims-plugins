//! 코드와 타입을 따로 적은 모듈(예: `pay.py`와 `pay.pyi`)의 드러난 타입을, 그 모듈을 대표하는 코드의 것으로 모은다.

use std::collections::{BTreeSet, HashSet};
use std::num::NonZeroU32;

use crate::actual_uses::python::names::definitions::Definitions;
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::use_list::uses::{ExposedType, TypeSource};
use crate::project_files::project_path::ProjectPath;

/// 타입 검사기는 `.pyi`가 있으면 그 모듈의 타입을 거기에서만 읽으므로, 코드에 적은 것은 뺀다. 예외를 내는 것은 코드에만 있어 그대로 둔다.
pub(in crate::actual_uses::python) fn shown_by_code(
    exposed: BTreeSet<ExposedType>,
    modules: &ModuleFiles,
    definitions: &Definitions<'_>,
) -> BTreeSet<ExposedType> {
    let code_of = modules.code_beside_stubs();
    let typed_elsewhere: HashSet<&ProjectPath> = code_of.values().copied().collect();
    let in_code = |one: ExposedType| {
        if let Some(code) = code_of.get(&one.file) {
            let line = line_of(&one.name, code, definitions);
            let defined = match one.defined {
                TypeSource::File { path, hidden } if path == one.file => {
                    TypeSource::File { path: (*code).clone(), hidden }
                }
                other => other,
            };
            Some(ExposedType { file: (*code).clone(), line, defined, ..one })
        } else {
            (one.raised || !typed_elsewhere.contains(&one.file)).then_some(one)
        }
    };
    exposed.into_iter().filter_map(in_code).collect()
}

/// `file`에서 `name`을 정의한 줄. 거기에 없으면 그것을 담은 클래스의 줄이나 첫 줄이다.
fn line_of(name: &str, file: &ProjectPath, definitions: &Definitions<'_>) -> NonZeroU32 {
    let Some((source, outline)) = definitions.source(file) else { return NonZeroU32::MIN };
    let ends = [name.len()].into_iter().chain(name.rmatch_indices('.').map(|(at, _)| at));
    let found = ends.into_iter().find_map(|end| outline.get(&name[..end]).first());
    found.map_or(NonZeroU32::MIN, |one| source.line(one.start()))
}
