use std::path::{Component, Path};

use agt_domain::agents::PermissionRequest;
use agt_domain::hosts::HostPath;
use serde_json::Value;

/// Tool names are the provider's. These are Claude Code's file-editing tools.
const EDIT_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit", "NotebookEdit"];
const PATH_KEYS: &[&str] = &["file_path", "notebook_path"];

/// The M0 policy: an edit to a file inside the attempt's worktree is allowed
/// without asking. Everything else goes to a person.
pub(crate) fn allows_without_asking(request: &PermissionRequest, worktree: &HostPath) -> bool {
    if !EDIT_TOOLS.contains(&request.tool.as_str()) {
        return false;
    }
    let Ok(input) = serde_json::from_str::<Value>(&request.input_json) else {
        return false;
    };
    let Some(target) = PATH_KEYS
        .iter()
        .find_map(|key| input.get(key).and_then(Value::as_str))
    else {
        return false;
    };
    let target = Path::new(target);
    target.is_absolute()
        && target
            .components()
            .all(|part| !matches!(part, Component::ParentDir))
        && target.starts_with(worktree.as_str())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    fn request(tool: &str, input: &str) -> PermissionRequest {
        PermissionRequest {
            request: "r1".to_owned().try_into().unwrap(),
            tool: tool.to_owned(),
            description: String::new(),
            input_json: input.to_owned(),
            tool_use: None,
        }
    }

    fn allowed(tool: &str, input: &str) -> bool {
        let worktree = HostPath::try_from("/data/worktrees/a1").unwrap();
        allows_without_asking(&request(tool, input), &worktree)
    }

    #[test]
    fn edits_inside_the_worktree_are_allowed() {
        assert!(allowed(
            "Write",
            r#"{"file_path":"/data/worktrees/a1/src/lib.rs","content":""}"#
        ));
        assert!(allowed(
            "Edit",
            r#"{"file_path":"/data/worktrees/a1/README.md"}"#
        ));
        assert!(allowed(
            "NotebookEdit",
            r#"{"notebook_path":"/data/worktrees/a1/n.ipynb"}"#
        ));
    }

    #[test]
    fn everything_else_is_asked() {
        assert!(!allowed("Write", r#"{"file_path":"/etc/passwd"}"#));
        assert!(!allowed(
            "Write",
            r#"{"file_path":"/data/worktrees/a1/../a2/x"}"#
        ));
        assert!(!allowed(
            "Write",
            r#"{"file_path":"/data/worktrees/a10/x"}"#
        ));
        assert!(!allowed("Write", r#"{"file_path":"relative/x"}"#));
        assert!(!allowed("Write", r#"{"content":"no path"}"#));
        assert!(!allowed("Write", "not json"));
        assert!(!allowed(
            "Bash",
            r#"{"command":"rm -rf /data/worktrees/a1"}"#
        ));
        assert!(!allowed("Read", r#"{"file_path":"/data/worktrees/a1/x"}"#));
    }
}
