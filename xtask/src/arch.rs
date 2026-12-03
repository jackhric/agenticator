use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub type Graph = BTreeMap<String, BTreeSet<String>>;

const IO_CRATES: &[&str] = &[
    "tokio",
    "async-std",
    "smol",
    "reqwest",
    "hyper",
    "rusqlite",
    "iroh",
    "portable-pty",
    "nix",
    "windows-sys",
    "uuid",
];

const ADAPTER_NAMES: &[&str] = &[
    "agt-store",
    "agt-push-relay",
    "agt-transport",
    "agt-host",
    "agt-vcs-git",
    "agt-sandbox",
];
const ADAPTER_PREFIXES: &[&str] = &["agt-forge-", "agt-provider-"];

/// cargo-deny `wrappers` cannot express these: third-party crates also depend on
/// them, so every new transitive parent would need listing in deny.toml.
const OS_CRATES: &[&str] = &["windows-sys", "nix"];
const OS_CRATE_OWNER: &str = "agt-host";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layer {
    Domain,
    Protocol,
    Core,
    Adapter,
    Client,
    Testkit,
    Daemon,
    Binary,
    Tooling,
}

impl Layer {
    fn of(name: &str) -> Option<Self> {
        match name {
            "agt-domain" => Some(Self::Domain),
            "agt-protocol" => Some(Self::Protocol),
            "agt-core" => Some(Self::Core),
            "agt-client" => Some(Self::Client),
            "agt-testkit" => Some(Self::Testkit),
            "agt-daemon" => Some(Self::Daemon),
            "agt" => Some(Self::Binary),
            "xtask" => Some(Self::Tooling),
            _ if ADAPTER_NAMES.contains(&name)
                || ADAPTER_PREFIXES.iter().any(|p| name.starts_with(p)) =>
            {
                Some(Self::Adapter)
            }
            _ => None,
        }
    }

    fn allowed_internal(self) -> Option<&'static [Self]> {
        match self {
            Self::Domain => Some(&[]),
            Self::Protocol | Self::Core => Some(&[Self::Domain]),
            Self::Client => Some(&[Self::Domain, Self::Protocol]),
            Self::Adapter | Self::Testkit => Some(&[Self::Core, Self::Domain]),
            Self::Binary => Some(&[Self::Daemon, Self::Client, Self::Protocol, Self::Domain]),
            Self::Daemon | Self::Tooling => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    Unclassified { krate: String },
    ForbiddenInternal { krate: String, dep: String },
    ForbiddenExternal { krate: String, dep: String },
    DependsOnTooling { krate: String },
    OsCrateOutsideHost { krate: String, dep: String },
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unclassified { krate } => {
                write!(
                    f,
                    "{krate}: unknown agt-* crate, classify it in xtask/src/arch.rs"
                )
            }
            Self::ForbiddenInternal { krate, dep } => {
                write!(f, "{krate} may not depend on {dep}")
            }
            Self::ForbiddenExternal { krate, dep } => {
                write!(f, "{krate} may not depend on {dep} (IO/runtime crate)")
            }
            Self::DependsOnTooling { krate } => write!(f, "{krate} may not depend on xtask"),
            Self::OsCrateOutsideHost { krate, dep } => {
                write!(
                    f,
                    "{krate} may not depend on {dep}; only {OS_CRATE_OWNER} may"
                )
            }
        }
    }
}

pub fn check(graph: &Graph) -> Vec<Violation> {
    let mut violations = Vec::new();
    for (krate, deps) in graph {
        let Some(layer) = Layer::of(krate) else {
            violations.push(Violation::Unclassified {
                krate: krate.clone(),
            });
            continue;
        };
        for dep in deps {
            if dep == "xtask" {
                violations.push(Violation::DependsOnTooling {
                    krate: krate.clone(),
                });
                continue;
            }
            if krate != OS_CRATE_OWNER && OS_CRATES.contains(&dep.as_str()) {
                violations.push(Violation::OsCrateOutsideHost {
                    krate: krate.clone(),
                    dep: dep.clone(),
                });
            }
            if layer == Layer::Domain && IO_CRATES.contains(&dep.as_str()) {
                violations.push(Violation::ForbiddenExternal {
                    krate: krate.clone(),
                    dep: dep.clone(),
                });
            }
            if !graph.contains_key(dep) && !dep.starts_with("agt-") {
                continue;
            }
            let Some(dep_layer) = Layer::of(dep) else {
                violations.push(Violation::Unclassified { krate: dep.clone() });
                continue;
            };
            let allowed = layer
                .allowed_internal()
                .is_none_or(|allowed| allowed.contains(&dep_layer));
            let daemon_dep_ok = layer != Layer::Daemon || dep_layer != Layer::Binary;
            if !allowed || !daemon_dep_ok {
                violations.push(Violation::ForbiddenInternal {
                    krate: krate.clone(),
                    dep: dep.clone(),
                });
            }
        }
    }
    violations
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(edges: &[(&str, &[&str])]) -> Graph {
        edges
            .iter()
            .map(|(k, deps)| {
                (
                    (*k).to_owned(),
                    deps.iter().map(|d| (*d).to_owned()).collect(),
                )
            })
            .collect()
    }

    fn internal(krate: &str, dep: &str) -> Violation {
        Violation::ForbiddenInternal {
            krate: krate.into(),
            dep: dep.into(),
        }
    }

    #[test]
    fn os_crates_belong_to_the_host_adapter_only() {
        let g = graph(&[
            ("agt-host", &["agt-core", "windows-sys", "nix"]),
            ("agt-core", &["agt-domain"]),
            ("agt-domain", &[]),
            ("agt-store", &["agt-core", "nix"]),
        ]);
        assert_eq!(
            check(&g),
            vec![Violation::OsCrateOutsideHost {
                krate: "agt-store".into(),
                dep: "nix".into(),
            }]
        );
    }

    #[test]
    fn accepts_the_documented_graph() {
        let g = graph(&[
            ("agt-domain", &["serde", "thiserror", "ts-rs"]),
            ("agt-protocol", &["agt-domain", "serde"]),
            ("agt-core", &["agt-domain", "tokio"]),
            ("agt-client", &["agt-protocol", "agt-domain"]),
            ("agt-store", &["agt-core", "agt-domain", "rusqlite"]),
            ("agt-forge-github", &["agt-core", "agt-domain", "reqwest"]),
            ("agt-host", &["agt-core", "portable-pty"]),
            ("agt-testkit", &["agt-core", "agt-domain"]),
            (
                "agt-daemon",
                &[
                    "agt-core",
                    "agt-store",
                    "agt-host",
                    "agt-protocol",
                    "agt-forge-github",
                ],
            ),
            ("agt", &["agt-daemon", "agt-client", "clap", "anyhow"]),
            ("xtask", &["agt-protocol", "cargo_metadata"]),
        ]);
        assert_eq!(check(&g), vec![]);
    }

    #[test]
    fn rejects_adapter_depending_on_adapter() {
        let g = graph(&[
            ("agt-store", &["agt-forge-github"]),
            ("agt-forge-github", &[]),
        ]);
        assert_eq!(check(&g), vec![internal("agt-store", "agt-forge-github")]);
    }

    #[test]
    fn rejects_forge_adapters_depending_on_each_other() {
        let g = graph(&[
            ("agt-forge-github", &["agt-forge-forgejo"]),
            ("agt-forge-forgejo", &["agt-forge-github"]),
        ]);
        assert_eq!(check(&g).len(), 2);
    }

    #[test]
    fn rejects_domain_depending_on_agt_crates_or_io() {
        let g = graph(&[
            ("agt-domain", &["agt-protocol", "tokio"]),
            ("agt-protocol", &[]),
        ]);
        assert_eq!(
            check(&g),
            vec![
                internal("agt-domain", "agt-protocol"),
                Violation::ForbiddenExternal {
                    krate: "agt-domain".into(),
                    dep: "tokio".into()
                },
            ]
        );
    }

    #[test]
    fn rejects_protocol_and_core_depending_on_upward_layers() {
        let g = graph(&[
            ("agt-protocol", &["agt-core"]),
            ("agt-core", &["agt-protocol", "agt-store"]),
            ("agt-store", &[]),
        ]);
        assert_eq!(
            check(&g),
            vec![
                internal("agt-core", "agt-protocol"),
                internal("agt-core", "agt-store"),
                internal("agt-protocol", "agt-core"),
            ]
        );
    }

    #[test]
    fn rejects_adapter_depending_on_protocol_or_daemon() {
        let g = graph(&[("agt-host", &["agt-protocol", "agt-daemon"])]);
        assert_eq!(
            check(&g),
            vec![
                internal("agt-host", "agt-daemon"),
                internal("agt-host", "agt-protocol")
            ]
        );
    }

    #[test]
    fn rejects_binary_skipping_the_daemon_and_client() {
        let g = graph(&[("agt", &["agt-core", "agt-store"])]);
        assert_eq!(check(&g).len(), 2);
    }

    #[test]
    fn rejects_dependency_on_binary_and_on_xtask() {
        let g = graph(&[
            ("agt-daemon", &["agt"]),
            ("agt-core", &["xtask"]),
            ("agt", &[]),
            ("xtask", &[]),
        ]);
        assert_eq!(
            check(&g),
            vec![
                Violation::DependsOnTooling {
                    krate: "agt-core".into()
                },
                internal("agt-daemon", "agt"),
            ]
        );
    }

    #[test]
    fn flags_unclassified_agt_crates() {
        let g = graph(&[("agt-mystery", &[])]);
        assert_eq!(
            check(&g),
            vec![Violation::Unclassified {
                krate: "agt-mystery".into()
            }]
        );
    }

    #[test]
    fn io_crates_are_allowed_outside_the_domain() {
        let g = graph(&[("agt-core", &["agt-domain", "tokio"]), ("agt-domain", &[])]);
        assert_eq!(check(&g), vec![]);
    }
}
