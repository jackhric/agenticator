use ts_rs::{Config, ExportError, TS};

#[expect(
    clippy::disallowed_types,
    reason = "ts-rs derive output on structs and enums names PathBuf in output_path()"
)]
mod wire {
    use serde::{Deserialize, Serialize};
    use ts_rs::TS;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
    pub struct ProtocolVersion {
        pub major: u16,
        pub minor: u16,
    }

    impl ProtocolVersion {
        pub const CURRENT: Self = Self { major: 0, minor: 1 };
    }
}

pub use wire::ProtocolVersion;

pub fn export_all(cfg: &Config) -> Result<Vec<String>, ExportError> {
    let mut names = Vec::new();
    export_type::<ProtocolVersion>(cfg, &mut names)?;
    names.sort();
    Ok(names)
}

fn export_type<T: TS + 'static>(cfg: &Config, names: &mut Vec<String>) -> Result<(), ExportError> {
    T::export_all(cfg)?;
    names.push(T::ident(cfg));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_serializes_as_object() {
        let json = serde_json::to_string(&ProtocolVersion::CURRENT).unwrap();
        assert_eq!(json, r#"{"major":0,"minor":1}"#);
    }

    #[test]
    fn exports_declare_version_type() {
        let decl = ProtocolVersion::decl(&Config::new());
        assert!(decl.contains("type ProtocolVersion"));
        assert!(decl.contains("major: number"));
    }
}
