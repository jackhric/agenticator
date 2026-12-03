use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use crate::workspace::Workspace;

const GLOBAL_FILES: &[&str] = &[
    "Cargo.lock",
    "Cargo.toml",
    "rust-toolchain.toml",
    "clippy.toml",
    "deny.toml",
    "rustfmt.toml",
    ".cargo/config.toml",
    ".config/nextest.toml",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    All,
    Crates(BTreeSet<String>),
}

impl Selection {
    pub fn flags(&self) -> String {
        match self {
            Self::All => "--workspace".to_owned(),
            Self::Crates(names) => names
                .iter()
                .map(|n| format!("-p {n}"))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn normalize(path: &Path) -> PathBuf {
    path.components()
        .filter(|c| !matches!(c, Component::CurDir))
        .collect()
}

pub fn select(ws: &Workspace, changed: &[PathBuf]) -> Selection {
    let mut direct = BTreeSet::new();
    for path in changed {
        let path = normalize(path);
        if GLOBAL_FILES.iter().any(|g| path == Path::new(g)) {
            return Selection::All;
        }
        let owner = ws
            .members
            .iter()
            .filter(|(_, m)| path.starts_with(&m.dir))
            .max_by_key(|(_, m)| m.dir.components().count());
        if let Some((name, _)) = owner {
            direct.insert(name.clone());
        }
    }

    let mut affected = direct.clone();
    let mut frontier: Vec<String> = direct.into_iter().collect();
    while let Some(current) = frontier.pop() {
        for (name, member) in &ws.members {
            let depends = member.deps.contains(&current) || member.dev_deps.contains(&current);
            if depends && affected.insert(name.clone()) {
                frontier.push(name.clone());
            }
        }
    }
    Selection::Crates(affected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Member;

    fn ws() -> Workspace {
        let member = |dir: &str, deps: &[&str], dev: &[&str]| Member {
            dir: dir.into(),
            deps: deps.iter().map(|d| (*d).to_owned()).collect(),
            dev_deps: dev.iter().map(|d| (*d).to_owned()).collect(),
        };
        Workspace {
            members: [
                ("agt-domain", member("crates/agt-domain", &[], &[])),
                (
                    "agt-protocol",
                    member("crates/agt-protocol", &["agt-domain"], &[]),
                ),
                ("agt-core", member("crates/agt-core", &["agt-domain"], &[])),
                (
                    "agt-testkit",
                    member("crates/agt-testkit", &["agt-core"], &[]),
                ),
                (
                    "agt-store",
                    member("crates/agt-store", &["agt-core"], &["agt-testkit"]),
                ),
                ("xtask", member("xtask", &["agt-protocol"], &[])),
            ]
            .into_iter()
            .map(|(n, m)| (n.to_owned(), m))
            .collect(),
        }
    }

    fn paths(p: &[&str]) -> Vec<PathBuf> {
        p.iter().map(PathBuf::from).collect()
    }

    fn crates(names: &[&str]) -> Selection {
        Selection::Crates(names.iter().map(|n| (*n).to_owned()).collect())
    }

    #[test]
    fn leaf_crate_selects_only_itself() {
        let sel = select(&ws(), &paths(&["crates/agt-store/src/lib.rs"]));
        assert_eq!(sel, crates(&["agt-store"]));
        assert_eq!(sel.flags(), "-p agt-store");
    }

    #[test]
    fn domain_change_selects_reverse_dependencies_transitively() {
        let sel = select(&ws(), &paths(&["crates/agt-domain/src/lib.rs"]));
        assert_eq!(
            sel,
            crates(&[
                "agt-core",
                "agt-domain",
                "agt-protocol",
                "agt-store",
                "agt-testkit",
                "xtask"
            ])
        );
    }

    #[test]
    fn dev_dependencies_count_as_reverse_dependencies() {
        let sel = select(&ws(), &paths(&["crates/agt-testkit/src/lib.rs"]));
        assert_eq!(sel, crates(&["agt-store", "agt-testkit"]));
    }

    #[test]
    fn global_files_select_everything() {
        for file in [
            "Cargo.lock",
            "rust-toolchain.toml",
            "Cargo.toml",
            "./Cargo.toml",
            "clippy.toml",
        ] {
            let sel = select(&ws(), &paths(&["crates/agt-store/src/lib.rs", file]));
            assert_eq!(sel.flags(), "--workspace", "{file}");
        }
    }

    #[test]
    fn crate_manifest_is_not_global() {
        let sel = select(&ws(), &paths(&["crates/agt-store/Cargo.toml"]));
        assert_eq!(sel, crates(&["agt-store"]));
    }

    #[test]
    fn unrelated_paths_select_nothing() {
        let sel = select(&ws(), &paths(&["docs/README.md", "packages/ui/src/a.ts"]));
        assert_eq!(sel, crates(&[]));
        assert_eq!(sel.flags(), "");
    }

    #[test]
    fn sibling_directory_with_common_prefix_does_not_match() {
        let sel = select(&ws(), &paths(&["crates/agt-domain-extra/src/lib.rs"]));
        assert_eq!(sel, crates(&[]));
    }

    #[test]
    fn xtask_changes_select_xtask() {
        let sel = select(&ws(), &paths(&["xtask/src/main.rs"]));
        assert_eq!(sel, crates(&["xtask"]));
    }
}
