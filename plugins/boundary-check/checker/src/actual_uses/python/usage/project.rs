//! 파일 하나를 볼 때 함께 쓰는, 프로젝트 전체에서 알아낸 것.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use ruff_python_ast::StmtClassDef;

use crate::actual_uses::python::names::definitions::{DefinedName, Definitions};
use crate::actual_uses::python::names::module_files::ModuleFiles;
use crate::actual_uses::python::source::bound_names::BoundNames;
use crate::actual_uses::python::usage::showing::{OutsideNames, outside_names_of};
use crate::actual_uses::python::usage::values::class_family::Family;
use crate::actual_uses::python::usage::values::value_types::ValueTypes;
use crate::actual_uses::state_names::named_states::StateNames;
use crate::project_files::project_path::ProjectPath;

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
    /// 클래스마다 본문에서 바인딩한 이름.
    class_names: RefCell<HashMap<DefinedName, Rc<BoundNames>>>,
    /// 파일마다, 숨긴 것이 밖에 보이는 이름.
    outside_names: RefCell<HashMap<ProjectPath, Rc<OutsideNames>>>,
    /// 타입만 적은 파일마다, 같은 모듈의 코드를 담은 파일.
    code_beside_stubs: HashMap<&'a ProjectPath, &'a ProjectPath>,
    /// 코드를 담은 파일마다, 그 타입만 적은 파일.
    stubs: HashMap<&'a ProjectPath, &'a ProjectPath>,
}

impl<'a> Project<'a> {
    pub(in crate::actual_uses::python) fn new(
        modules: &'a ModuleFiles,
        definitions: &'a Definitions<'a>,
        state_names: &'a StateNames<'a>,
    ) -> Self {
        let code_beside_stubs = modules.code_beside_stubs();
        Self {
            stubs: code_beside_stubs.iter().map(|(stub, code)| (*code, *stub)).collect(),
            code_beside_stubs,
            modules,
            definitions,
            state_names,
            known_values: RefCell::default(),
            generics: RefCell::default(),
            families: RefCell::default(),
            class_names: RefCell::default(),
            outside_names: RefCell::default(),
        }
    }

    /// `name`으로 정의한 `class`의 본문에서 바인딩한 이름.
    pub(super) fn names_of_class(&self, name: DefinedName, class: &StmtClassDef) -> Rc<BoundNames> {
        let mut known = self.class_names.borrow_mut();
        known.entry(name).or_insert_with(|| Rc::new(BoundNames::of_class(&class.body))).clone()
    }

    /// `file`의 숨긴 것이 밖에 보이는 이름.
    pub(super) fn names_given_to_hidden(&self, file: &ProjectPath) -> Rc<OutsideNames> {
        if let Some(known) = self.outside_names.borrow().get(file) {
            return known.clone();
        }
        let found = Rc::new(outside_names_of(file, self.definitions));
        self.outside_names.borrow_mut().insert(file.clone(), found.clone());
        found
    }

    /// 타입만 적은 `file`의 옆에 있는, 같은 모듈의 코드를 담은 파일.
    pub(super) fn code_of(&self, file: &ProjectPath) -> Option<&'a ProjectPath> {
        self.code_beside_stubs.get(file).copied()
    }

    /// 코드를 담은 `file`의 옆에 있는, 그 타입만 적은 파일.
    pub(super) fn stub_of(&self, file: &ProjectPath) -> Option<&'a ProjectPath> {
        self.stubs.get(file).copied()
    }
}
