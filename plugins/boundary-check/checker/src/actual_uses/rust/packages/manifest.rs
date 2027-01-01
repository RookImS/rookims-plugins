//! `Cargo.toml`에서 이름을 찾는 데 필요한 것만 읽는다. 키의 이름과 모양은 Cargo 책의 'The Manifest Format', 'Specifying
//! Dependencies', 'Workspaces', 'Overriding Dependencies'에 있는 것이다.

use std::collections::BTreeMap;

use serde::Deserialize;

pub(super) type Dependencies = BTreeMap<String, Dependency>;

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub(super) struct Manifest {
    #[serde(alias = "project")]
    pub(super) package: Option<PackageTable>,
    pub(super) workspace: Option<WorkspaceTable>,
    pub(super) lib: Option<TargetTable>,
    pub(super) bin: Vec<TargetTable>,
    pub(super) test: Vec<TargetTable>,
    pub(super) example: Vec<TargetTable>,
    pub(super) bench: Vec<TargetTable>,
    pub(super) dependencies: Dependencies,
    #[serde(alias = "dev_dependencies")]
    pub(super) dev_dependencies: Dependencies,
    #[serde(alias = "build_dependencies")]
    pub(super) build_dependencies: Dependencies,
    /// 플랫폼마다 따로 적은 의존.
    pub(super) target: BTreeMap<String, PlatformTable>,
    /// 레지스트리마다, 거기에서 받을 패키지 대신 쓸 것.
    pub(super) patch: BTreeMap<String, Dependencies>,
    /// `이름:버전`마다 대신 쓸 것.
    pub(super) replace: Dependencies,
}

impl Manifest {
    /// 종류와 플랫폼을 가리지 않은 모든 의존과 그 이름.
    pub(super) fn all_dependencies(&self) -> impl Iterator<Item = (&String, &Dependency)> {
        let usual = [&self.dependencies, &self.dev_dependencies, &self.build_dependencies];
        let of_platforms =
            self.target.values().flat_map(|one| [&one.dependencies, &one.dev_dependencies, &one.build_dependencies]);
        usual.into_iter().chain(of_platforms).flatten()
    }
}

#[derive(Deserialize)]
pub(super) struct PackageTable {
    pub(super) name: String,
    #[serde(default)]
    pub(super) edition: Option<Inherited>,
    #[serde(default)]
    pub(super) build: Option<BuildScript>,
    /// 워크스페이스의 디렉터리. 없으면 위의 디렉터리에서 찾는다.
    #[serde(default)]
    pub(super) workspace: Option<String>,
    #[serde(flatten)]
    pub(super) discovery: Discovery,
}

/// 적지 않은 타깃도 정해진 자리에서 찾을지. 타깃의 종류마다 적는다.
#[derive(Deserialize)]
pub(super) struct Discovery {
    #[serde(rename = "autolib")]
    pub(super) library: Option<bool>,
    #[serde(rename = "autobins")]
    pub(super) programs: Option<bool>,
    #[serde(rename = "autotests")]
    pub(super) tests: Option<bool>,
    #[serde(rename = "autoexamples")]
    pub(super) examples: Option<bool>,
    #[serde(rename = "autobenches")]
    pub(super) benches: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WorkspaceTable {
    pub(super) package: WorkspacePackage,
    pub(super) dependencies: Dependencies,
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct WorkspacePackage {
    pub(super) edition: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct TargetTable {
    pub(super) name: Option<String>,
    pub(super) path: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "kebab-case", default)]
pub(super) struct PlatformTable {
    pub(super) dependencies: Dependencies,
    #[serde(alias = "dev_dependencies")]
    pub(super) dev_dependencies: Dependencies,
    #[serde(alias = "build_dependencies")]
    pub(super) build_dependencies: Dependencies,
}

/// 직접 적거나, 워크스페이스에 적은 것을 물려받는 값.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Inherited {
    Here(String),
    Workspace {
        #[expect(dead_code, reason = "모양을 가리는 데만 쓴다")]
        workspace: bool,
    },
}

/// 빌드 스크립트. `false`이면 `build.rs`가 있어도 쓰지 않는다.
#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum BuildScript {
    Enabled(bool),
    Path(String),
    Paths(Vec<String>),
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Dependency {
    Version(#[expect(dead_code, reason = "모양을 가리는 데만 쓴다")] String),
    Detailed(DetailedDependency),
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct DetailedDependency {
    pub(super) path: Option<String>,
    /// 코드에서 부르는 이름과 다른, 패키지의 이름.
    pub(super) package: Option<String>,
    /// 워크스페이스의 `[workspace.dependencies]`에 적은 것을 쓰는지.
    pub(super) workspace: bool,
}

impl Dependency {
    pub(super) fn path(&self) -> Option<&str> {
        self.detailed()?.path.as_deref()
    }

    /// 이름을 바꿔 부르면, 패키지의 원래 이름.
    pub(super) fn renamed_from(&self) -> Option<&str> {
        self.detailed()?.package.as_deref()
    }

    pub(super) fn is_inherited(&self) -> bool {
        self.detailed().is_some_and(|one| one.workspace)
    }

    fn detailed(&self) -> Option<&DetailedDependency> {
        match self {
            Self::Version(_) => None,
            Self::Detailed(detailed) => Some(detailed),
        }
    }
}
