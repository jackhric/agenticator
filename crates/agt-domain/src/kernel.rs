use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub use crate::newtype;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid {type_name}: {reason}")]
pub struct ParseError {
    pub type_name: &'static str,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Auth,
    Unsupported,
    Transient,
    Internal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(transparent)]
#[ts(type = "number")]
pub struct Timestamp(i64);

impl Timestamp {
    #[must_use]
    pub const fn from_unix_millis(millis: i64) -> Self {
        Self(millis)
    }

    #[must_use]
    pub const fn unix_millis(self) -> i64 {
        self.0
    }
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize, TS,
)]
#[serde(transparent)]
#[ts(type = "number")]
pub struct Seq(pub u64);

pub const MAX_ID_LEN: usize = 64;

pub fn validate_id(s: &str) -> Result<(), String> {
    if s.is_empty() || s.len() > MAX_ID_LEN {
        return Err(format!("must be 1 to {MAX_ID_LEN} characters"));
    }
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(())
    } else {
        Err(format!(
            "{s:?} has characters other than A-Z, a-z, 0-9, '-' and '_'"
        ))
    }
}

#[macro_export]
macro_rules! newtype {
    ($(#[$meta:meta])* $vis:vis struct $name:ident, validate = $validate:expr $(,)?) => {
        $(#[$meta])*
        #[derive(
            Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord,
            ::serde::Serialize, ::serde::Deserialize, ::ts_rs::TS,
        )]
        #[serde(try_from = "String")]
        #[ts(type = "string")]
        $vis struct $name(String);

        impl $name {
            #[must_use]
            $vis fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl ::core::convert::TryFrom<String> for $name {
            type Error = $crate::kernel::ParseError;

            fn try_from(value: String) -> ::core::result::Result<Self, Self::Error> {
                let validate: fn(&str) -> ::core::result::Result<(), String> = $validate;
                validate(&value).map_err(|reason| $crate::kernel::ParseError {
                    type_name: ::core::stringify!($name),
                    reason,
                })?;
                Ok(Self(value))
            }
        }

        impl ::core::convert::TryFrom<&str> for $name {
            type Error = $crate::kernel::ParseError;

            fn try_from(value: &str) -> ::core::result::Result<Self, Self::Error> {
                Self::try_from(value.to_owned())
            }
        }

        impl ::core::str::FromStr for $name {
            type Err = $crate::kernel::ParseError;

            fn from_str(s: &str) -> ::core::result::Result<Self, Self::Err> {
                Self::try_from(s)
            }
        }

        impl ::core::convert::From<$name> for String {
            fn from(value: $name) -> Self {
                value.0
            }
        }

        impl ::core::fmt::Display for $name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl ::core::convert::AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use proptest::prelude::*;

    use super::ParseError;

    crate::newtype! {
        struct Slug,
        validate = |s| {
            if !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
                Ok(())
            } else {
                Err(format!("{s:?} is not a lowercase slug"))
            }
        }
    }

    #[test]
    fn accepts_valid_values() {
        let slug = Slug::from_str("my-task").unwrap();
        assert_eq!(slug.as_str(), "my-task");
        assert_eq!(slug.to_string(), "my-task");
    }

    #[test]
    fn rejects_invalid_values_with_type_name() {
        let err = Slug::from_str("Nope").unwrap_err();
        assert_eq!(err.type_name, "Slug");
        assert!(err.to_string().starts_with("invalid Slug: "));
        assert!(Slug::try_from(String::new()).is_err());
    }

    #[test]
    fn serde_round_trips_as_plain_string() {
        let slug = Slug::from_str("abc").unwrap();
        let json = serde_json::to_string(&slug).unwrap();
        assert_eq!(json, "\"abc\"");
        assert_eq!(serde_json::from_str::<Slug>(&json).unwrap(), slug);
    }

    #[test]
    fn deserialize_validates() {
        let err = serde_json::from_str::<Slug>("\"BAD\"").unwrap_err();
        assert!(err.to_string().contains("invalid Slug"));
    }

    #[test]
    fn into_string_returns_inner() {
        let slug = Slug::from_str("x").unwrap();
        assert_eq!(String::from(slug), "x");
    }

    #[test]
    fn ts_type_is_string() {
        use ts_rs::TS as _;
        assert_eq!(Slug::inline(&ts_rs::Config::new()), "string");
    }

    #[test]
    fn parse_error_is_comparable() {
        let a = Slug::from_str("A").unwrap_err();
        assert_eq!(
            a,
            ParseError {
                type_name: "Slug",
                reason: "\"A\" is not a lowercase slug".into()
            }
        );
    }

    proptest! {
        #[test]
        fn parse_display_round_trip(s in "[a-z-]{1,24}") {
            let slug = Slug::from_str(&s).unwrap();
            let shown = slug.to_string();
            prop_assert_eq!(&shown, &s);
            prop_assert_eq!(Slug::from_str(&shown).unwrap(), slug);
        }

        #[test]
        fn invalid_strings_never_parse(s in "[A-Z0-9 ]{1,24}") {
            prop_assert!(Slug::from_str(&s).is_err());
        }
    }
}
