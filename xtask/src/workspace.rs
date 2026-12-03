use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use cargo_metadata::{DependencyKind, MetadataCommand};

#[derive(Debug, Clone, Default)]
pub struct Member {
    pub dir: PathBuf,
    pub deps: BTreeSet<String>,
    pub dev_deps: BTreeSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Workspace {
    pub members: BTreeMap<String, Member>,
}

impl Workspace {
    pub fn dependency_graph(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.members
            .iter()
            .map(|(name, m)| (name.clone(), m.deps.clone()))
            .collect()
    }
}

pub fn load() -> Result<Workspace> {
    let metadata = MetadataCommand::new()
        .no_deps()
        .exec()
        .context("running cargo metadata")?;
    let root = metadata.workspace_root.as_std_path();
    let mut members = BTreeMap::new();
    for package in metadata.workspace_packages() {
        let manifest_dir = package
            .manifest_path
            .as_std_path()
            .parent()
            .context("manifest path has no parent")?;
        let dir = manifest_dir
            .strip_prefix(root)
            .context("member outside workspace")?
            .to_path_buf();
        let mut member = Member {
            dir,
            ..Member::default()
        };
        for dep in &package.dependencies {
            let target = if dep.kind == DependencyKind::Development {
                &mut member.dev_deps
            } else {
                &mut member.deps
            };
            target.insert(dep.name.clone());
        }
        members.insert(package.name.to_string(), member);
    }
    Ok(Workspace { members })
}
