use crate::github::checks::{Check, CheckStatus, Conclusion};

pub fn print_pr_checks(pr_number: u64, sha: &str, checks: &[Check]) {
    print!("{}", format_pr_checks(pr_number, sha, checks));
}

pub fn print_sha_checks(repo: &str, sha: &str, checks: &[Check]) {
    print!("{}", format_sha_checks(repo, sha, checks));
}

fn format_pr_checks(pr_number: u64, sha: &str, checks: &[Check]) -> String {
    let short_sha = &sha[..sha.len().min(7)];
    let mut out = String::new();
    out.push_str(&format!("PR #{} (sha: {})\n\n", pr_number, short_sha));
    append_checks_block(&mut out, checks);
    out
}

fn format_sha_checks(repo: &str, sha: &str, checks: &[Check]) -> String {
    let short_sha = &sha[..sha.len().min(7)];
    let mut out = String::new();
    out.push_str(&format!("{} (sha: {})\n\n", repo, short_sha));
    append_checks_block(&mut out, checks);
    out
}

fn append_checks_block(out: &mut String, checks: &[Check]) {
    if checks.is_empty() {
        out.push_str("  (no checks found)\n");
        return;
    }

    for check in checks {
        let icon = status_icon(check);
        let conclusion_str = conclusion_display(check.conclusion.as_ref());
        let status_str = status_display(&check.status);
        out.push_str(&format!(
            "  {} {:<45} {:<14} ({})",
            icon, check.name, conclusion_str, status_str
        ));
        out.push('\n');
    }

    let total = checks.len();
    let completed = checks.iter().filter(|c| c.is_completed()).count();
    let in_progress = checks
        .iter()
        .filter(|c| matches!(c.status, CheckStatus::InProgress))
        .count();
    let queued = checks
        .iter()
        .filter(|c| matches!(c.status, CheckStatus::Queued))
        .count();
    let failures = checks.iter().filter(|c| c.is_failure()).count();

    out.push('\n');
    out.push_str(&format!(
        "{} total, {} completed, {} in_progress, {} queued, {} failure\n",
        total, completed, in_progress, queued, failures
    ));

    let successful_links: Vec<(&str, &str)> = checks
        .iter()
        .filter_map(
            |check| match (&check.conclusion, check.details_url.as_deref()) {
                (Some(Conclusion::Success), Some(url)) => Some((check.name.as_str(), url)),
                _ => None,
            },
        )
        .collect();

    if !successful_links.is_empty() {
        out.push('\n');
        out.push_str("Successful CI links:\n");
        for (name, url) in successful_links {
            out.push_str(&format!("  - {}: {}\n", name, url));
        }
    }
}

fn status_icon(check: &Check) -> char {
    match &check.conclusion {
        Some(Conclusion::Success) => '✓',
        Some(Conclusion::Skipped) | Some(Conclusion::Neutral) => '-',
        Some(Conclusion::Failure)
        | Some(Conclusion::TimedOut)
        | Some(Conclusion::Cancelled)
        | Some(Conclusion::ActionRequired) => '✗',
        None => match check.status {
            CheckStatus::InProgress => '●',
            CheckStatus::Queued => '○',
            _ => '?',
        },
        _ => '?',
    }
}

fn conclusion_display(conclusion: Option<&Conclusion>) -> &'static str {
    match conclusion {
        Some(Conclusion::Success) => "success",
        Some(Conclusion::Failure) => "failure",
        Some(Conclusion::Cancelled) => "cancelled",
        Some(Conclusion::Skipped) => "skipped",
        Some(Conclusion::Neutral) => "neutral",
        Some(Conclusion::TimedOut) => "timed_out",
        Some(Conclusion::ActionRequired) => "action_required",
        Some(Conclusion::Unknown(_)) => "?",
        None => "-",
    }
}

fn status_display(status: &CheckStatus) -> &'static str {
    match status {
        CheckStatus::Queued => "queued",
        CheckStatus::InProgress => "in_progress",
        CheckStatus::Completed => "completed",
        CheckStatus::Unknown(_) => "?",
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::format_pr_checks;
    use crate::github::checks::{Check, CheckStatus, Conclusion, Provider};

    fn sample_check(
        name: &str,
        status: CheckStatus,
        conclusion: Option<Conclusion>,
        details_url: Option<&str>,
    ) -> Check {
        Check {
            provider: Provider::Actions,
            name: name.to_string(),
            status,
            conclusion,
            details_url: details_url.map(ToString::to_string),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
        }
    }

    #[test]
    fn includes_successful_ci_links_when_success_checks_have_urls() {
        let checks = vec![
            sample_check(
                "test",
                CheckStatus::Completed,
                Some(Conclusion::Success),
                Some("https://ci.example/test"),
            ),
            sample_check(
                "lint",
                CheckStatus::Completed,
                Some(Conclusion::Failure),
                Some("https://ci.example/lint"),
            ),
        ];

        let output = format_pr_checks(42, "0123456789abcdef", &checks);

        assert!(output.contains("Successful CI links:\n"));
        assert!(output.contains("  - test: https://ci.example/test\n"));
        assert!(!output.contains("  - lint: https://ci.example/lint\n"));
    }

    #[test]
    fn omits_successful_ci_links_when_success_check_has_no_url() {
        let checks = vec![sample_check(
            "test",
            CheckStatus::Completed,
            Some(Conclusion::Success),
            None,
        )];

        let output = format_pr_checks(42, "0123456789abcdef", &checks);

        assert!(!output.contains("Successful CI links:\n"));
    }

    #[test]
    fn omits_successful_ci_links_when_no_success_checks() {
        let checks = vec![
            sample_check(
                "test",
                CheckStatus::Completed,
                Some(Conclusion::Failure),
                Some("https://ci.example/test"),
            ),
            sample_check("build", CheckStatus::InProgress, None, None),
        ];

        let output = format_pr_checks(42, "0123456789abcdef", &checks);

        assert!(!output.contains("Successful CI links:\n"));
    }

    #[test]
    fn keeps_summary_counts_unchanged() {
        let checks = vec![
            sample_check(
                "test",
                CheckStatus::Completed,
                Some(Conclusion::Success),
                Some("https://ci.example/test"),
            ),
            sample_check("build", CheckStatus::InProgress, None, None),
            sample_check("lint", CheckStatus::Queued, None, None),
            sample_check(
                "e2e",
                CheckStatus::Completed,
                Some(Conclusion::Failure),
                Some("https://ci.example/e2e"),
            ),
        ];

        let output = format_pr_checks(42, "0123456789abcdef", &checks);

        assert!(output.contains("4 total, 2 completed, 1 in_progress, 1 queued, 1 failure\n"));
    }
}
