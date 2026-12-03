use agt_domain::kernel::ParseError;
use agt_domain::vcs::BranchName;
use agt_domain::work::{AttemptId, TaskTitle};

const MAX_SLUG_LEN: usize = 40;
const SUFFIX_LEN: usize = 8;

fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars() {
        if slug.len() >= MAX_SLUG_LEN {
            break;
        }
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "task".to_owned()
    } else {
        slug.to_owned()
    }
}

/// `agt/<slug of the title>-<end of the attempt id>`. The suffix keeps two
/// attempts at the same task on different branches.
pub(crate) fn branch_for(title: &TaskTitle, attempt: &AttemptId) -> Result<BranchName, ParseError> {
    let id = attempt.as_str();
    let suffix: String = id
        .chars()
        .rev()
        .filter(char::is_ascii_alphanumeric)
        .take(SUFFIX_LEN)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    BranchName::try_from(format!("agt/{}-{suffix}", slug(title.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn branch(title: &str, attempt: &str) -> String {
        let title = TaskTitle::try_from(title).unwrap();
        let attempt = AttemptId::try_from(attempt).unwrap();
        branch_for(&title, &attempt).unwrap().to_string()
    }

    #[test]
    fn branches_are_readable_and_unique_per_attempt() {
        let id = "00000000-0000-4000-8000-0000000000a1";
        assert_eq!(
            branch("Add CONTRIBUTING.md", id),
            "agt/add-contributing-md-000000a1"
        );
        assert_eq!(
            branch("  Fix: login/logout ~ flow?? ", id),
            "agt/fix-login-logout-flow-000000a1"
        );
        assert_eq!(branch("日本語", id), "agt/task-000000a1");
        assert_ne!(
            branch("x", id),
            branch("x", "00000000-0000-4000-8000-0000000000a2")
        );
    }

    #[test]
    fn long_titles_are_cut_without_a_trailing_dash() {
        let name = branch(&"word ".repeat(30), "a1");
        assert_eq!(name, "agt/word-word-word-word-word-word-word-word-a1");
    }
}
