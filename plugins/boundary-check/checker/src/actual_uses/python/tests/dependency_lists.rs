//! 의존 목록에서 라이브러리의 이름을 고르는지.

use std::collections::BTreeSet;

use crate::actual_uses::python::names::dependency_lines::dependency_lines;
use crate::actual_uses::python::tests::support::{found, libraries_of, unresolved, used_by};

#[test]
fn a_name_in_the_settings_of_a_tool_is_not_a_library() {
    let ignored = (".gitignore", "generated/");
    let code = "from app import order\nimport requests\nfrom generated.api import Client\nfrom app.generated.api import Client";
    let (main, order) = (("app/main.py", code), ("app/order.py", ""));
    for (file, listed, setting) in [
        ("pyproject.toml", "[project]\ndependencies = ['requests']", "[tool.ruff]\nextend-exclude = ['generated']"),
        ("pyproject.toml", "[project]\ndependencies = ['requests']", "[tool.mypy]\nexclude = 'generated/'"),
        (
            "pyproject.toml",
            "[tool.poetry.dependencies]\nrequests = '^2'",
            "[tool.coverage.run]\nomit = ['generated/*']",
        ),
        (
            "pyproject.toml",
            "[dependency-groups]\ndev = ['requests']",
            "[[tool.mypy.overrides]]\nmodule = ['generated.*', 'app.generated.*']",
        ),
        ("setup.cfg", "[options]\ninstall_requires =\n    requests", "[flake8]\nexclude = generated"),
    ] {
        let lists = (file, &*format!("{listed}\n{setting}\n"));
        // 생성한 코드가 디스크에 있으면 그 파일이고, 아직 없으면 찾지 못한 것이다.
        let made = [("generated/api.py", "class Client: ..."), ("app/generated/api.py", "class Client: ...")];
        let list = found(&[&[ignored, lists, main, order][..], &made].concat());
        assert_eq!(unresolved(&list), Vec::<String>::new(), "{setting}");
        let used = ["1 app/order.py", "3 generated/api.py Client", "4 app/generated/api.py Client"];
        assert_eq!(used_by(&list, "app/main.py").into_iter().collect::<BTreeSet<_>>(), used.map(String::from).into());
        assert_eq!(libraries_of(&list, "app/main.py"), ["requests"], "{setting}");
        let list = found(&[ignored, lists, main, order]);
        assert_eq!(list.unresolved.len(), 2, "{setting}: {:?}", unresolved(&list));
        assert_eq!(libraries_of(&list, "app/main.py"), ["requests"], "{setting}");
    }
}

#[test]
fn a_word_beside_a_dependency_is_not_a_library() {
    let code = "import idna\nimport packaging\nimport cv2\nimport client";
    for lists in [
        // 잠금 파일에는 라이브러리마다 설명하는 글이 있다.
        &[(
            "poetry.lock",
            "# Made by the client\n[[package]]\nname = 'packaging'\ndescription = 'HTTP client'\nfiles = [\n  \
             {file = 'client.whl'},\n]\n[package.dependencies]\nidna = '*'\ncv2 = '*'",
        )][..],
        // 주석은 의존의 옆에 이름만 적은 것을 센다.
        &[("requirements.txt", "# client\nidna\npackaging  # for the client\nopencv-python>=4  # cv2")],
        &[(
            "setup.py",
            "setup(\n    name='shop',\n    packages=['client'],\n    install_requires=['idna', 'packaging', 'cv2'],\n)",
        )],
        &[("setup.py", "setup(install_requires=['idna', 'packaging', 'cv2'])\nprint('client')")],
        // 도구의 설정에 적은 이름은 프로젝트의 이름이 아니다.
        &[(
            "pyproject.toml",
            "[project]\nname = 'shop'\ndependencies = ['idna', 'packaging', 'cv2']\n[tool.notes]\ntypes = [{ name = 'Packaging' }]\n\
             filename = 'idna'\n[[tool.notes.type]]\nname = 'cv2 and others'",
        )],
        &[(
            "Pipfile",
            "[scripts]\nmake = 'client'\n[packages]\nidna = '*'\npackaging = '*'\n[dev-packages]\ncv2 = '*'",
        )],
    ] {
        let list = found(&[lists, &[("main.py", code)]].concat());
        assert_eq!(libraries_of(&list, "main.py"), ["idna", "packaging", "cv2"], "{lists:?}");
        let [unlisted] = &unresolved(&list)[..] else { panic!("{lists:?}: {:?}", unresolved(&list)) };
        assert!(unlisted.starts_with("main.py:4 `client` is not in the project"), "{lists:?}: {unlisted}");
    }
}

#[test]
fn a_file_left_out_of_version_control_is_ours_unless_it_was_installed() {
    let files = [
        (".gitignore", "/client/"),
        ("requirements.txt", "client"),
        ("client/__init__.py", "def f(): ..."),
        ("main.py", "from client import f"),
    ];
    assert_eq!(used_by(&found(&files), "main.py"), ["1 client/__init__.py f"]);
    // `pip install --target .`은 설치한 것의 기록을 옆에 남긴다. 프로젝트 자신을 설치할 때 생기는 `*.egg-info`는 근거가 아니다.
    let list = found(&[&files[..], &[("client-1.0.dist-info/METADATA", "")]].concat());
    assert_eq!(libraries_of(&list, "main.py"), ["client", "client.f"]);
    // 설치한 곳에 함께 있어도, 의존 목록에 없는 이름이면 설치한 것이 아니다.
    let made =
        [(".gitignore", "/made/"), ("x.dist-info/METADATA", ""), ("made/api.py", ""), ("main.py", "import made.api")];
    assert_eq!(used_by(&found(&made), "main.py"), ["1 made/api.py"]);
    let list = found(&[&files[..], &[("client.egg-info/PKG-INFO", "")]].concat());
    assert_eq!(used_by(&list, "main.py"), ["1 client/__init__.py f"]);
    let list = found(&[(".gitignore", "/logging/"), ("logging/__init__.py", ""), ("main.py", "import logging")]);
    assert_eq!(libraries_of(&list, "main.py"), ["logging"]);
}

#[test]
fn the_lines_about_dependencies_are_told_from_other_settings() {
    let marks = ["dependenc", "require"].map(String::from).into();
    let toml = r#"
[build-system]
requires = ["hatchling"]
[project]
name = "shop"
readme = {text = """
[link] It's a "shop".
requires = "nothing"
""", content-type = "text/markdown"}
urls."Docs: guide" = """\
  [guide
"""
"docs/a.py" = [
  "requires = 1",
]
dependencies = [
    "uvicorn[standard]>=0.1",  # in brackets
    # another
    "tomli; python_version < '3.11'",
]
# after the list
scripts = { shop = "app.main:run" }
optional-dependencies = { test = ["pytest"] }
readme = "README.md"
  [tool.poetry.dependencies]
  python = "^3.11"
[tool.poetry.dependencies.pandas]
version = "^2"
[tool.poetry.dependencies."zope.event"]
version = "^5"
[tool.ruff]
exclude = ["[\"a", '[\', "generated"]
required-version = "1"
line-length = 100
[[tool.mypy.overrides]]
module = "app.*"
"#;
    let found: Vec<&str> = dependency_lines(toml, &marks).map(str::trim).collect();
    let wanted = [
        "requires = [\"hatchling\"]",
        "dependencies = [",
        "\"uvicorn[standard]>=0.1\",  # in brackets",
        "# another",
        "\"tomli; python_version < '3.11'\",",
        "]",
        "optional-dependencies = { test = [\"pytest\"] }",
        "python = \"^3.11\"",
        "pandas]",
        "version = \"^2\"",
        "\"zope.event\"]",
        "version = \"^5\"",
        "required-version = \"1\"",
    ];
    assert_eq!(found, wanted);
    let ini = "\
[metadata]
description = It's a shop
[options]
packages = find:
install_requires =
    requests[security]>=2
    numpy==1.0

# between
    attrs
python_files = generated
[options.extras_require]
test =
    pytest
[flake8]
exclude = generated";
    let found: Vec<&str> = dependency_lines(ini, &marks).map(str::trim).filter(|line| !line.is_empty()).collect();
    let wanted = ["install_requires =", "requests[security]>=2", "numpy==1.0", "attrs", "test =", "pytest"];
    assert_eq!(found, wanted);
}
