//! Tool allowlist for observation filtering.

/// Tools whose observations are stored in memory.
///
/// Mutation tools only — discovery tools (Read, Grep, etc.) are excluded
/// to reduce storage noise and improve search quality.
const ALLOWED_TOOLS: &[&str] = &["Edit", "Write", "NotebookEdit", "Bash"];

/// Returns true if the tool name is in the allowed set for observation storage.
///
/// Uses exact, case-sensitive string comparison against a hardcoded constant.
#[must_use]
pub fn is_tool_allowed(tool_name: &str) -> bool {
    ALLOWED_TOOLS.contains(&tool_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Allowed tools

    #[test]
    fn edit_is_allowed() {
        assert!(is_tool_allowed("Edit"));
    }

    #[test]
    fn write_is_allowed() {
        assert!(is_tool_allowed("Write"));
    }

    #[test]
    fn notebook_edit_is_allowed() {
        assert!(is_tool_allowed("NotebookEdit"));
    }

    #[test]
    fn bash_is_allowed() {
        assert!(is_tool_allowed("Bash"));
    }

    // Excluded tools

    #[test]
    fn read_is_not_allowed() {
        assert!(!is_tool_allowed("Read"));
    }

    #[test]
    fn grep_is_not_allowed() {
        assert!(!is_tool_allowed("Grep"));
    }

    #[test]
    fn glob_is_not_allowed() {
        assert!(!is_tool_allowed("Glob"));
    }

    #[test]
    fn web_fetch_is_not_allowed() {
        assert!(!is_tool_allowed("WebFetch"));
    }

    #[test]
    fn web_search_is_not_allowed() {
        assert!(!is_tool_allowed("WebSearch"));
    }

    #[test]
    fn notebook_read_is_not_allowed() {
        assert!(!is_tool_allowed("NotebookRead"));
    }

    // Edge cases

    #[test]
    fn unknown_tool_is_not_allowed() {
        assert!(!is_tool_allowed("SomeFutureTool"));
    }

    #[test]
    fn empty_string_is_not_allowed() {
        assert!(!is_tool_allowed(""));
    }

    #[test]
    fn case_sensitive_edit_lowercase_not_allowed() {
        assert!(!is_tool_allowed("edit"));
    }
}
