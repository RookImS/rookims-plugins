//! 모듈이 밖에 내보내는 이름. 다른 모듈의 `__all__`을 더한 것이면 그 모듈까지 따라간다.

use std::collections::BTreeSet;
use std::rc::Rc;

use ruff_text_size::TextSize;

use crate::actual_uses::python::names::definitions::{Definitions, Target};
use crate::actual_uses::python::names::module_files::Module;
use crate::actual_uses::python::source::bound_names::is_dunder;
use crate::actual_uses::python::source::exported_names::{EXPORTS, ExportStep, ExportedNames};
use crate::project_files::project_path::ProjectPath;

/// 모듈이 `__all__`로 내보내는 이름. `__all__`이 없거나, 실행해 보아야 무엇이 들어 있는지 알 수 있으면 없다.
pub(super) type Exported = Option<Rc<BTreeSet<String>>>;

impl Definitions<'_> {
    /// 언어의 관례로 숨긴 이름인지(규칙 2.1절). `__all__`이 있으면 거기에 없는 이름이고, 없으면 밑줄로 시작하는 이름이다.
    pub(in crate::actual_uses::python) fn hides(&self, file: &ProjectPath, name: &str) -> bool {
        !is_dunder(name) && self.exported(file).map_or(name.starts_with('_'), |exported| !exported.contains(name))
    }

    /// `file`의 `__all__`에 무엇이 들어 있는지 알 수 없게 만든 자리. 더한 다른 모듈의 `__all__`을 알 수 없는 것이면, 그 모듈에서 알린다.
    pub(in crate::actual_uses::python) fn unreadable_exports(&self, file: &ProjectPath) -> Option<TextSize> {
        let steps = match &self.names.get(file)?.exported {
            ExportedNames::NotWritten => return None,
            ExportedNames::DecidedAtRunTime(at) => return Some(*at),
            ExportedNames::Written(steps) => steps,
        };
        let is_other = |target: Target| match target {
            Target::Defined { name, .. } => name != EXPORTS,
            Target::Module(_) => true,
            Target::Library(_) | Target::Unlisted(_) | Target::Unknown { .. } => false,
        };
        steps.iter().find_map(|step| match step {
            ExportStep::AddList { names, at } => self.in_module(file, names).into_iter().any(is_other).then_some(*at),
            ExportStep::Add(_) | ExportStep::Remove(_) => None,
        })
    }

    fn exported(&self, file: &ProjectPath) -> Exported {
        if let Some(known) = self.exported.borrow().get(file) {
            return known.clone();
        }
        // 서로의 `__all__`을 더하는 모듈에서 끝없이 돌지 않게, 따라가는 동안에는 알 수 없는 것으로 적어 둔다.
        self.exported.borrow_mut().insert(file.clone(), None);
        let found = self.follow_exports(file).map(Rc::new);
        self.exported.borrow_mut().insert(file.clone(), found.clone());
        found
    }

    fn follow_exports(&self, file: &ProjectPath) -> Option<BTreeSet<String>> {
        let ExportedNames::Written(steps) = &self.names.get(file)?.exported else { return None };
        let mut found = BTreeSet::new();
        for step in steps {
            match step {
                ExportStep::Add(name) => {
                    found.insert(name.clone());
                }
                ExportStep::Remove(name) => {
                    found.remove(name);
                }
                ExportStep::AddList { names, .. } => {
                    for target in self.in_module(file, names) {
                        match target {
                            Target::Defined { file: other, name, .. } if name == EXPORTS => {
                                if other != *file {
                                    found.extend(self.exported(&other)?.iter().cloned());
                                }
                            }
                            // 라이브러리가 내보내는 이름은 프로젝트에 정의된 이름이 아니다.
                            Target::Library(_) => {}
                            _ => return None,
                        }
                    }
                }
            }
        }
        Some(found)
    }

    /// `from 모듈 import *`로 가져갈 수 있는 이름인지.
    pub(super) fn exports(&self, module: &Module, name: &str) -> bool {
        match module {
            Module::File(file) => {
                self.names.contains_key(file)
                    && self.exported(file).map_or(!name.starts_with('_'), |exported| exported.contains(name))
            }
            Module::Folder(_) => false,
        }
    }
}
