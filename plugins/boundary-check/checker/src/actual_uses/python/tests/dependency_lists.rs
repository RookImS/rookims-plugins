//! 의존 목록에서 라이브러리의 이름을 고르는지.

use std::collections::BTreeSet;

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
             {file = 'client.whl'},\n]\n[[package]]\nname = 'idna'\n[[package]]\nname = 'cv2'",
        )][..],
        // 주석은 `import`까지 적은 것만 센다.
        &[("requirements.txt", "# client\nidna\npackaging  # for the client\nopencv-python>=4  # import cv2")],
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
fn a_module_named_like_a_part_of_a_dependency_list_is_ours() {
    // 의존 목록의 항목과 묶음의 이름은 라이브러리의 이름이 아니다.
    let list = "[project]\ndependencies = ['requests']\n[project.optional-dependencies]\nserver = ['uvicorn']";
    let code = "from dependencies import get_db\nfrom server import start\nimport uvicorn";
    let files =
        [("pyproject.toml", list), ("app/__init__.py", ""), ("app/main.py", code), ("run.py", "import app.main")];
    let ours = [("app/dependencies.py", "def get_db(): ..."), ("app/server.py", "def start(): ...")];
    let list = found(&[&files[..], &ours].concat());
    assert_eq!(used_by(&list, "app/main.py"), ["1 app/dependencies.py get_db", "2 app/server.py start"]);
    assert_eq!(libraries_of(&list, "app/main.py"), ["uvicorn"]);
    assert_eq!(found(&files).unresolved.len(), 2);
}

#[test]
fn a_library_can_be_listed_under_a_longer_name() {
    let listed = "psycopg2-binary\nPyYAML\nGitPython\npython-telegram-bot\ngoogle-cloud-storage\npyproject-hooks\n";
    let code = "import psycopg2\nimport yaml\nimport git\nimport telegram\nimport google.cloud\nimport pyproject_hooks\nimport project";
    let list = found(&[("requirements.txt", listed), ("main.py", code)]);
    let libraries = ["git", "google", "google.cloud", "psycopg2", "pyproject_hooks", "telegram", "yaml"];
    assert_eq!(libraries_of(&list, "main.py").into_iter().collect::<BTreeSet<_>>(), libraries.map(String::from).into());
    // `py`를 붙인 이름은 통째로 같아야 한다. `pyproject-hooks`는 `project`가 아니다.
    let [unlisted] = &unresolved(&list)[..] else { panic!("{:?}", unresolved(&list)) };
    assert!(unlisted.starts_with("main.py:7 `project` is not in the project"), "{unlisted}");
}

/// 의존 목록 파일 하나만 있는 프로젝트에서 `names`를 불러올 때, 라이브러리로 본 것.
fn known<'n>(file: &str, text: &str, names: &[&'n str]) -> Vec<&'n str> {
    let code = format!("import {}", names.join("\nimport "));
    let list = found(&[(file, text), ("main.py", &code)]);
    let libraries = libraries_of(&list, "main.py");
    names.iter().copied().filter(|name| libraries.iter().any(|one| one == name)).collect()
}

#[test]
fn each_format_is_read_at_the_places_it_defines() {
    let names = ["idna", "attrs", "httpx", "numpy", "pandas", "pytest", "ruff", "uvicorn", "server", "docs", "version"];
    let project = r#"
[build-system]
requires = ["idna"]
[project]
name = "shop"
description = """
[project.optional-dependencies]
docs = ["docs"]
"""
dependencies = [
    "attrs>=2; python_version < '3.11'",  # 앞의 것
    "httpx[http2] @ https://example.com/httpx.whl",
]
[project.optional-dependencies]
server = ["uvicorn[standard]>=0.1"]
[dependency-groups]
dev = [{ include-group = "docs" }, "ruff"]
[tool.uv]
constraint-dependencies = ["version"]
[tool.ruff]
exclude = ["server"]
"#;
    assert_eq!(known("pyproject.toml", project, &names), ["idna", "attrs", "httpx", "ruff", "uvicorn"]);
    let poetry = r#"
[tool.poetry.dependencies]
python = "^3.11"
httpx = { version = "^1", extras = ["server"] }
numpy = [{ version = "^1", python = "3.9" }, { version = "^2", python = "3.12" }]
[tool.poetry.dependencies.pandas]
version = "^2"
[tool.poetry.group.dev.dependencies]
pytest = "*"
"#;
    assert_eq!(known("pyproject.toml", poetry, &names), ["httpx", "numpy", "pandas", "pytest"]);
    let lock = r#"
version = 1
[[package]]
name = "httpx"
version = "1.0"
source = { registry = "https://example.com/simple" }
dependencies = [{ name = "idna", extra = ["server"] }]
[package.optional-dependencies]
docs = [{ name = "attrs" }]
"#;
    for file in ["uv.lock", "poetry.lock", "pdm.lock"] {
        assert_eq!(known(file, lock, &names), ["httpx"], "{file}");
    }
    assert_eq!(known("pylock.toml", "[[packages]]\nname = 'idna'\n[[package]]\nname = 'attrs'", &names), ["idna"]);
    let pipfile = "[scripts]\nserver = 'server'\n[packages]\nidna = '*'\n[dev-packages]\nattrs = {version = '*'}";
    assert_eq!(known("Pipfile", pipfile, &names), ["idna", "attrs"]);
    let pipfile_lock = r#"{"_meta": {"server": {}}, "default": {"idna": {"version": "==2", "extras": ["docs"]}}, "develop": {"attrs": {}}}"#;
    assert_eq!(known("Pipfile.lock", pipfile_lock, &names), ["idna", "attrs"]);
    let conda = "name: server\nchannels: [docs]\ndependencies:\n- numpy=1.26=py312_0\n- other::pandas\n- version 1.0\n- pip:\n  - idna>=2";
    assert_eq!(known("environment.yml", conda, &names), ["idna", "numpy", "pandas", "version"]);
}

#[test]
fn a_setup_file_is_read_as_the_tool_reads_it() {
    let names = [
        "idna", "attrs", "httpx", "numpy", "pandas", "pytest", "ruff", "black", "uvicorn", "server", "docs", "options",
    ];
    let ini = "\
[metadata]
name = shop
[options]
packages = find:
install_requires =
    idna[more]>=2; python_version < '3.11'
# note: server
    ; docs

    attrs
setup_requires = httpx; numpy
tests_require: file: docs
python_requires = >=3.9
[options.extras_require]
server = pandas==1.0
test =
    pytest
[flake8]
exclude = server";
    assert_eq!(known("setup.cfg", ini, &names), ["idna", "attrs", "httpx", "numpy", "pandas", "pytest"]);
    let code = "\
from setuptools import setup
import server
BASE = ['idna', 'attrs']
EXTRA = {'server': 'uvicorn', 'docs': ['httpx>=1'], 'loop': LOOP}
LOOP = LOOP
if __name__ == '__main__':
    setup(name='shop', packages=['docs'], install_requires=BASE + ['numpy'], extras_require=EXTRA, tests_require='''
              idna
              black>=1''',
          setup_requires=('pandas', f'ruff>={VERSION}', f'pytest{VERSION}', *more()), **options)
other(install_requires=['docs'])";
    let wanted = ["idna", "attrs", "httpx", "numpy", "pandas", "ruff", "black", "uvicorn"];
    assert_eq!(known("setup.py", code, &names), wanted);
}

#[test]
fn a_requirements_file_is_read_line_by_line() {
    let names = ["idna", "attrs", "httpx", "numpy", "pandas", "pytest", "server", "docs", "base", "git", "shop", "r"];
    let lines = "\
# server
-r base.txt
idna; python_version < '3.11' and \\
    server == 'x'
attrs  # for the server
httpx@ https://example.com/server.whl
-e git+https://example.com/x/server.git#egg=numpy
git+https://example.com/x/server.git@main#subdirectory=docs&egg=pandas
./shop
pytest;extra=='docs'";
    for file in ["requirements.txt", "requirements-dev.in", "requirements/dev.txt"] {
        assert_eq!(known(file, lines, &names), ["idna", "attrs", "httpx", "numpy", "pandas", "pytest"], "{file}");
    }
    for file in ["notes.txt", "requirements.md"] {
        assert_eq!(known(file, lines, &names), Vec::<&str>::new(), "{file}");
    }
}

#[test]
fn a_library_under_another_name_is_given_in_an_import_comment() {
    let names = ["cv2", "PIL", "google.protobuf", "server", "images"];
    let listed = "opencv-python  # import cv2\nPillow  # import PIL, google.protobuf\nuvicorn  # server\nx  # import images for tests";
    assert_eq!(known("requirements.txt", listed, &names), ["cv2", "PIL", "google.protobuf"]);
    // 의존이 없는 줄의 주석은 라이브러리에 관한 것이 아니다.
    let project = "# import images\n[project]\ndependencies = [\n  'opencv_python>=4',  # import cv2\n]\n[tool.ruff.lint]\nselect = [\n  'I',  # import server\n]";
    assert_eq!(known("pyproject.toml", project, &names), ["cv2"]);
}

#[test]
fn a_list_that_cannot_be_read_is_reported() {
    let list = found(&[("pyproject.toml", "[project"), ("setup.py", "setup("), ("main.py", "import idna")]);
    let places = unresolved(&list);
    for file in ["pyproject.toml", "setup.py"] {
        let start = format!("{file} the list of dependencies cannot be read (");
        assert!(places.iter().any(|place| place.starts_with(&start)), "{file}: {places:?}");
    }
    assert!(places.iter().any(|place| place.starts_with("main.py:1 `idna` is not in the project")), "{places:?}");
}
