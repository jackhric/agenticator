const MAX_BRANCH_LEN: usize = 244;
const FORBIDDEN_BRANCH_CHARS: &[char] = &[' ', '~', '^', ':', '?', '*', '[', '\\'];

crate::newtype! {
    pub struct BranchName,
    validate = validate_branch
}

crate::newtype! {
    pub struct CommitSha,
    validate = |s| {
        let hex = s.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c));
        if hex && (s.len() == 40 || s.len() == 64) {
            Ok(())
        } else {
            Err(format!("{s:?} is not a full lowercase hex object id"))
        }
    }
}

crate::newtype! {
    pub struct RepoRelPath,
    validate = |s| {
        if s.contains('\0') || s.contains('\\') {
            return Err(format!("{s:?} contains NUL or a backslash"));
        }
        if s.split('/').any(|part| part.is_empty() || part == "." || part == "..") {
            return Err(format!("{s:?} is not a normalised relative path"));
        }
        Ok(())
    }
}

fn validate_branch(s: &str) -> Result<(), String> {
    let reject = |why: &str| Err(format!("{s:?} {why}"));
    if s.is_empty() || s.len() > MAX_BRANCH_LEN {
        return reject("must be 1 to 244 bytes");
    }
    if s.starts_with('-') || s == "@" || s.contains("..") || s.contains("@{") {
        return reject("is not a valid git branch name");
    }
    if s.chars()
        .any(|c| c.is_ascii_control() || FORBIDDEN_BRANCH_CHARS.contains(&c))
    {
        return reject("contains a character git forbids in ref names");
    }
    let bad_part = |part: &str| {
        part.is_empty()
            || part.starts_with('.')
            || part.ends_with('.')
            || part.strip_suffix(".lock").is_some()
    };
    if s.split('/').any(bad_part) {
        return reject("has an empty, dotted or .lock path component");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;

    #[test]
    fn branch_names_follow_git_ref_rules() {
        for ok in ["main", "agt/fix-login", "feature/a.b", "v1.2", "a@b"] {
            assert!(BranchName::from_str(ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "-x",
            "@",
            "a..b",
            "a b",
            "a~1",
            "a^",
            "a:b",
            "a?",
            "a*",
            "a[",
            "a\\b",
            "/a",
            "a/",
            "a//b",
            ".a",
            "a/.b",
            "a.",
            "a.lock",
            "a/b.lock/c",
            "a@{1}",
            "a\tb",
        ] {
            assert!(BranchName::from_str(bad).is_err(), "{bad:?}");
        }
        assert!(BranchName::try_from("x".repeat(245)).is_err());
    }

    #[test]
    fn commit_shas_are_full_lowercase_hex() {
        assert!(CommitSha::try_from("a".repeat(40)).is_ok());
        assert!(CommitSha::try_from("0".repeat(64)).is_ok());
        assert!(CommitSha::try_from("a".repeat(39)).is_err());
        assert!(CommitSha::try_from("A".repeat(40)).is_err());
        assert!(CommitSha::try_from("g".repeat(40)).is_err());
    }

    #[test]
    fn repo_rel_paths_are_normalised_and_relative() {
        for ok in ["a", "src/lib.rs", "a/b/c", ".github/workflows"] {
            assert!(RepoRelPath::from_str(ok).is_ok(), "{ok}");
        }
        for bad in ["", "/a", "a/", "a//b", "./a", "a/../b", "..", "a\\b", "a\0"] {
            assert!(RepoRelPath::from_str(bad).is_err(), "{bad:?}");
        }
    }
}
