//! 파일 하나를 볼 때 함께 쓰는, 프로젝트 전체에서 알아낸 것.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::actual_uses::python::names::definitions::{DefinedName, Definitions};
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::python::usage::values::class_family::Family;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;
use crate::actual_uses::state_names::named_states::StateNames;

pub(in crate::actual_uses::python) struct Project<'a> {
    pub(super) modules: &'a ModuleFiles,
    pub(super) definitions: &'a Definitions<'a>,
    pub(super) state_names: &'a StateNames<'a>,
    /// 함수가 돌려주는 것과 변수에 담은 것에서 알아낸 것. 알 수 없으면 `None`이다. 쓰는 곳마다 다시 보지 않게 한다.
    pub(super) known_values: RefCell<HashMap<DefinedName, Option<ValueTypes>>>,
    /// 함수나 클래스가 타입 변수를 쓰는지.
    pub(super) generics: RefCell<HashMap<DefinedName, bool>>,
    /// 클래스마다 상속한 것.
    pub(super) families: RefCell<HashMap<DefinedName, Rc<Family>>>,
}

impl<'a> Project<'a> {
    pub(in crate::actual_uses::python) fn new(
        modules: &'a ModuleFiles,
        definitions: &'a Definitions<'a>,
        state_names: &'a StateNames<'a>,
    ) -> Self {
        Self {
            modules,
            definitions,
            state_names,
            known_values: RefCell::default(),
            generics: RefCell::default(),
            families: RefCell::default(),
        }
    }
}
