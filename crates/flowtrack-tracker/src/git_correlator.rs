//! Local Git commit history correlator for timeline enrichment.

use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::error::TrackerError;

/// A single Git commit record parsed from `git log`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitCommitEntry {
    /// Full commit SHA hash.
    pub hash: String,
    /// Commit author name.
    pub author: String,
    /// Author timestamp in ISO-8601 format (`%aI`).
    pub timestamp: String,
    /// Commit subject line (`%s`).
    pub message: String,
    /// Repository directory name.
    pub repo_name: String,
}

/// Parses `git log --format=%H%x1f%an%x1f%aI%x1f%s` output into [`GitCommitEntry`] items.
///
/// Blank lines and malformed lines with fewer than 4 unit-separator (`\x1f`) fields are skipped.
#[must_use]
pub fn parse_git_log_output(stdout: &str, repo_name: &str) -> Vec<GitCommitEntry> {
    stdout
        .lines()
        .filter_map(|raw_line| {
            let line = raw_line.trim_end_matches('\r');
            if line.trim().is_empty() {
                return None;
            }
            let mut parts = line.splitn(4, '\x1f');
            let hash = parts.next()?.trim();
            let author = parts.next()?.trim();
            let timestamp = parts.next()?.trim();
            let message = parts.next()?.trim();

            if hash.is_empty() || timestamp.is_empty() {
                return None;
            }

            Some(GitCommitEntry {
                hash: hash.to_string(),
                author: author.to_string(),
                timestamp: timestamp.to_string(),
                message: message.to_string(),
                repo_name: repo_name.to_string(),
            })
        })
        .collect()
}

/// Scans a local Git repository at `repo_path` for commits within the last `since_days` days.
///
/// # Errors
///
/// Returns [`TrackerError::Git`] if `git` fails to spawn or exits with a non-zero status.
pub fn scan_local_git_commits(
    repo_path: impl AsRef<Path>,
    since_days: u32,
) -> Result<Vec<GitCommitEntry>, TrackerError> {
    let path = repo_path.as_ref();
    let repo_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown");

    let since_arg = format!("--since={since_days} days ago");
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .arg("log")
        .arg(&since_arg)
        .arg("--format=%H%x1f%an%x1f%aI%x1f%s")
        .output()
        .map_err(|err| TrackerError::Git(format!("failed to spawn git: {err}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(TrackerError::Git(if stderr.is_empty() {
            format!("git log exited with status {}", output.status)
        } else {
            stderr
        }));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(parse_git_log_output(&stdout, repo_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_git_log_lines() {
        let stdout = concat!(
            "abc123def456\x1fAlice\x1f2026-12-10T10:00:00+00:00\x1ffeat: add blocker\n",
            "7890fedcba98\x1fBob\x1f2026-12-09T18:30:00-05:00\x1ffix: handle edge case: colon\r\n"
        );
        let entries = parse_git_log_output(stdout, "PulseForge");
        assert_eq!(entries.len(), 2);
        assert_eq!(
            entries[0],
            GitCommitEntry {
                hash: "abc123def456".to_string(),
                author: "Alice".to_string(),
                timestamp: "2026-12-10T10:00:00+00:00".to_string(),
                message: "feat: add blocker".to_string(),
                repo_name: "PulseForge".to_string(),
            }
        );
        assert_eq!(entries[1].message, "fix: handle edge case: colon");
        assert_eq!(entries[1].repo_name, "PulseForge");
    }

    #[test]
    fn skips_blank_and_malformed_lines() {
        let stdout = "\n   \nonly_one_field\x1ftwo\nvalidhash\x1fDev\x1f2026-12-10T00:00:00Z\x1finit\n";
        let entries = parse_git_log_output(stdout, "demo");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].hash, "validhash");
    }

    #[test]
    fn scan_nonexistent_repo_returns_git_error() {
        let missing = std::env::temp_dir().join("pulseforge_nonexistent_repo_xyz_123");
        let err = scan_local_git_commits(&missing, 7).unwrap_err();
        assert!(matches!(err, TrackerError::Git(_)));
    }
}
