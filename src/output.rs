use crate::github::checks::{Check, CheckStatus, Conclusion};

pub fn print_pr_checks(pr_number: u64, sha: &str, checks: &[Check]) {
    let short_sha = &sha[..sha.len().min(7)];
    println!("PR #{} (sha: {})\n", pr_number, short_sha);

    if checks.is_empty() {
        println!("  (no checks found)");
        return;
    }

    for check in checks {
        let icon = status_icon(check);
        let conclusion_str = conclusion_display(check.conclusion.as_ref());
        let status_str = status_display(&check.status);
        println!(
            "  {} {:<45} {:<14} ({})",
            icon, check.name, conclusion_str, status_str
        );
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

    println!();
    println!(
        "{} total, {} completed, {} in_progress, {} queued, {} failure",
        total, completed, in_progress, queued, failures
    );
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
